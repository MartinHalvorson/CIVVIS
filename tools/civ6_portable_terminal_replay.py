#!/usr/bin/env python3
"""Keep a selected verified T9 replay usable after its live run is pruned.

The packet carries the exact executable, original receipts and sealed inputs.
Replaying still needs a clone with the pinned published ledger and the same
platform for the executable. This is opt-in offline evidence, not retention or
native game automation.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import re
import shutil
import tempfile

import civ6_captured_read_replay as replay
from civ6_decision_trace import exact_fact
import live_status


def terminal_tools():
    try:
        import civ6_verified_terminal_replay as terminal
    except ModuleNotFoundError as error:
        if error.name != "civ6_verified_terminal_replay":
            raise
        raise ValueError("ledger-verified native terminal replay support is not installed") from error
    return terminal


def file_sha(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1048576), b""):
            digest.update(block)
    return digest.hexdigest()


def document(path: Path) -> dict:
    value = json.loads(path.read_bytes())
    if not isinstance(value, dict):
        raise ValueError(f"{path.name} must contain a JSON object")
    return value


def packet_member(root: Path, name: str, *, directory: bool = False) -> Path:
    item = root / name
    if item.is_symlink() or (not item.is_dir() if directory else not item.is_file()):
        raise ValueError(f"packet member is missing or not a local {'directory' if directory else 'file'}: {name}")
    return item


def capture_name(name: str) -> str:
    if not re.fullmatch(r"source-capture-[0-9]+", name):
        raise ValueError("invalid relative sealed capture name")
    return name


def observed_process(context: dict) -> dict:
    processes = context.get("processes") if isinstance(context, dict) else None
    if (not isinstance(processes, list) or len(processes) != 1 or not isinstance(processes[0], dict)
            or not isinstance(processes[0].get("argv"), list) or not processes[0]["argv"]
            or not all(isinstance(arg, str) for arg in processes[0]["argv"])
            or not Path(processes[0]["argv"][0]).is_absolute()):
        raise ValueError("exactly one observed command with an absolute executable is required")
    return processes[0]


def verify_packet(repo: Path, root: Path, manifest: dict, *, loaded_history=None):
    if type(manifest.get("schema")) is not int or manifest["schema"] != 1:
        raise ValueError("unsupported portable replay schema")
    evidence = manifest["terminal"]
    terminal = terminal_tools()
    history = loaded_history if loaded_history is not None else terminal.load_history(repo, evidence["ledger"], evidence["tag"])
    binary_sha = getattr(history, "binary_sha256", None)
    if not binary_sha:
        raise ValueError("terminal replay support must verify the ledger-published executable")
    if (evidence["ledger"] != history.ledger or evidence["tag"] != history.tag
            or evidence["archive_sha256"] != history.archive_sha256
            or evidence["revision"] != history.revision or evidence["binary_sha256"] != binary_sha
            or not exact_fact(evidence["last_turn"], history.last_turn)
            or not exact_fact(evidence["result"], history.result)
            or not exact_fact(evidence["last_ack"], list(history.acknowledged[-1]))
            or not exact_fact(evidence["acknowledged_requests"], len(history.acknowledged))):
        raise ValueError("packet terminal evidence differs from the pinned ledger")
    context_path = packet_member(root, "observed-context.json")
    decisions_path = packet_member(root, "native-decisions.jsonl")
    if file_sha(context_path) != manifest["context_sha256"] or file_sha(decisions_path) != manifest["native_decisions_sha256"]:
        raise ValueError("portable replay receipt bytes differ")
    context = document(context_path)
    observed_process(context)
    records, orphan = terminal.select_terminal_records(decisions_path, history, context)
    if orphan:
        raise ValueError("portable replay must contain only acknowledged decisions")
    binary = packet_member(root, "civvis_orders")
    if manifest["binary_sha256"] != binary_sha or file_sha(binary) != binary_sha:
        raise ValueError("copied executable differs from the ledger-published executable")
    mapping, names = {}, set()
    for item in manifest["sealed_captures"]:
        name = capture_name(item["label"])
        source = item["source"]
        if source in mapping or name in names:
            raise ValueError("duplicate sealed input name or source")
        location = packet_member(root, name, directory=True)
        archive = packet_member(location, "bytes.bin")
        index = packet_member(location, "snapshots.jsonl")
        if (archive.stat().st_size != item["archive_bytes"] or file_sha(archive) != item["archive_sha256"]
                or file_sha(index) != item["index_sha256"]):
            raise ValueError("sealed input bytes differ from the qualification")
        mapping[source] = location
        names.add(name)
    if set(mapping) != {record["input_capture"]["directory"] for record in records}:
        raise ValueError("sealed inputs do not cover the exact native requests")
    return history, context, records, binary, mapping


def export_packet(repo: Path, qualification: Path, out: Path) -> dict:
    proof = document(qualification / "qualification.json")
    controls = proof.get("controls", [])
    evidence = proof["terminal"]
    if (proof.get("passed") is not True or not isinstance(controls, list) or len(controls) != 2
            or any(not isinstance(control, dict) or control.get("passed") is not True
                   or len(control["requests"]) != evidence["acknowledged_requests"] for control in controls)):
        raise ValueError("export requires two completed original controls")
    context_path = qualification / "observed-context.json"
    context_raw = context_path.read_bytes()
    original = Path(observed_process(json.loads(context_raw))["argv"][0])
    terminal = terminal_tools()
    history = terminal.load_history(repo, evidence["ledger"], evidence["tag"])
    binary_sha = getattr(history, "binary_sha256", None)
    if not binary_sha:
        raise ValueError("terminal replay support must verify the ledger-published executable")
    # Earlier qualified runs did not write the executable digest in the
    # report. Bind it from the actual ledger, not from the saved context.
    if evidence.get("binary_sha256", binary_sha) != binary_sha:
        raise ValueError("qualification executable differs from the pinned ledger")
    evidence = {**evidence, "binary_sha256": binary_sha, "last_turn": history.last_turn}
    manifest = {"schema": 1, "terminal": evidence, "binary_sha256": binary_sha,
                "context_sha256": replay.sha(context_raw), "native_decisions_sha256": proof["native_decisions_sha256"],
                "sealed_captures": []}
    if out.exists() or out.is_symlink():
        raise FileExistsError(out)
    with tempfile.TemporaryDirectory(prefix=".native-replay-packet-", dir=out.parent) as tmp:
        stage = Path(tmp) / "packet"
        stage.mkdir()
        (stage / "observed-context.json").write_bytes(context_raw)
        shutil.copy2(qualification / "native-decisions.jsonl", stage / "native-decisions.jsonl")
        shutil.copy2(original, stage / "civvis_orders")
        for item in proof["sealed_captures"]:
            name = capture_name(Path(item["sealed_directory"]).name)
            (stage / name).mkdir()
            for filename in ("bytes.bin", "snapshots.jsonl"):
                shutil.copy2(qualification / name / filename, stage / name / filename)
            manifest["sealed_captures"].append({"label": name, **{k: item[k] for k in
                                                 ("source", "archive_bytes", "archive_sha256", "index_sha256")}})
        verify_packet(repo, stage, manifest, loaded_history=history)
        (stage / "packet.json").write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
        out.mkdir()
        try:
            os.replace(stage, out)
        except OSError:
            out.rmdir()
            raise
    return manifest


def replay_packet(repo: Path, root: Path, out: Path, timeout: float = 30, delivery: str = "hybrid-tail") -> dict:
    manifest = document(packet_member(root, "packet.json"))
    history, context, records, binary, mapping = verify_packet(repo, root, manifest)
    argv = observed_process(context)["argv"]
    out.mkdir()
    cwd = out / "isolated-working-directory"
    cwd.mkdir()
    relocated = {**context, "processes": [{"argv": [str(binary.resolve()), *argv[1:]], "cwd": str(cwd.resolve())}]}
    report = {"scope": "Exact original executable and recorded decisions, replayed offline.",
              "tag": history.tag, "ledger": history.ledger, "binary_sha256": history.binary_sha256,
              "original_executable_label": argv[0], "relocated_executable": str(binary.resolve()),
              "native_decisions_sha256": manifest["native_decisions_sha256"], "controls": [], "passed": False}
    for number in range(2):
        result = replay.run_control(relocated, records, mapping, out / f"control-{number}", timeout, delivery)
        report["controls"].append(result)
        if not result["passed"]:
            break
    report["passed"] = len(report["controls"]) == 2 and all(row["passed"] for row in report["controls"])
    (out / "portability.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    return report


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", type=Path, default=live_status.REPO)
    commands = parser.add_subparsers(dest="mode", required=True)
    export = commands.add_parser("export", help="copy a selected completed terminal qualification")
    export.add_argument("--qualification", type=Path, required=True)
    export.add_argument("--out", type=Path, required=True)
    run = commands.add_parser("replay", help="verify and replay a relocated packet")
    run.add_argument("--packet", type=Path, required=True)
    run.add_argument("--out", type=Path, required=True)
    run.add_argument("--delivery", choices=("fifo", "hybrid", "hybrid-tail"), default="hybrid-tail")
    run.add_argument("--request-timeout", type=float, default=30)
    args = parser.parse_args(argv)
    try:
        if args.mode == "export":
            manifest = export_packet(args.repo, args.qualification.resolve(), args.out.absolute())
            print(json.dumps({"packet": str(args.out), "tag": manifest["terminal"]["tag"]}))
            return 0
        if not math.isfinite(args.request_timeout) or args.request_timeout <= 0:
            raise ValueError("request timeout must be finite and positive")
        report = replay_packet(args.repo, args.packet.resolve(), args.out.absolute(), args.request_timeout, args.delivery)
        print(json.dumps({"out": str(args.out), "passed": report["passed"], "controls": len(report["controls"])}))
        return 0 if report["passed"] else 2
    except (KeyError, TypeError, ValueError, OSError, EOFError, RuntimeError) as error:
        print(json.dumps({"passed": False, "error": str(error)}))
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
