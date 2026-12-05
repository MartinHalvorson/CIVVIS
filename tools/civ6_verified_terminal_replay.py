#!/usr/bin/env python3
"""Qualify a complete native T9 replay without requiring a later decision row.

The terminal boundary comes from a pinned Git ledger, not from the local
capture's EOF. Reuse the original-binary ordered-read replay for qualification.
This is offline and never publishes new orders or computes a new result.
"""
from __future__ import annotations

import argparse
from dataclasses import dataclass
import gzip
import io
import json
import math
from pathlib import Path
import re

import civ6_captured_read_replay as replay
from civ6_decision_trace import exact_fact, validate_input_capture
import live_status
import live_t9_status
from native_city_route_replay import frame_key


@dataclass(frozen=True)
class TerminalHistory:
    tag: str
    ledger: str
    archive_sha256: str
    revision: str
    binary_sha256: str
    last_turn: int
    result: dict
    acknowledged: tuple[tuple[int, int], ...]


def inspect_history(row: dict, summary: dict, journal: bytes, ledger: str) -> TerminalHistory:
    """Require the archived seat, native terminal and exact acknowledged frames."""
    tag = row["tag"]
    match = live_t9_status.TAG.fullmatch(tag)
    if match is None or match[1] != tag or row["game"] != tag:
        raise ValueError("terminal replay requires a fresh T9 attempt with its opening history")
    if row["outcome"] not in live_t9_status.TERMINAL:
        raise ValueError("ledger has no terminal result")
    if (reason := live_t9_status.verify(row, summary)) is not None:
        raise ValueError(f"unverified published result: {reason}")
    revisions = summary.get("decider_revisions")
    if (not isinstance(revisions, list) or len(revisions) != 1
            or not isinstance(revisions[0], str) or not revisions[0]):
        raise ValueError("published terminal replay requires one original decider revision")
    binaries = summary.get("decider_binaries")
    if not isinstance(binaries, list) or len(binaries) != 1 or not isinstance(binaries[0], dict):
        raise ValueError("published terminal replay requires one original decider executable")
    binary = binaries[0]
    # The harness revision and the frozen decider revision can differ. Only
    # the publisher's executable identity pins actual planner bytes.
    revision = binary.get("binary_revision")
    digest = binary.get("binary_sha256")
    if (binary.get("revision") != revisions[0] or not isinstance(revision, str) or not revision
            or not isinstance(digest, str) or not re.fullmatch(r"[0-9a-f]{64}", digest)):
        raise ValueError("published original executable identity is incomplete or inconsistent")
    seat, terminal = False, None
    frames = []
    with gzip.GzipFile(fileobj=io.BytesIO(journal)) as stream:
        for raw in stream:
            event = json.loads(raw)
            if not isinstance(event, dict):
                raise ValueError("published journal event is not an object")
            if (event.get("ctx"), event.get("run")) != ("agent", tag):
                continue
            kind = event.get("kind")
            if kind == "seat":
                if seat or frames or terminal is not None or not exact_fact(event, summary["seat"]):
                    raise ValueError("published journal seat differs or is repeated")
                seat = True
            elif kind == "orders" and event.get("source") == "civvis":
                key = frame_key(event)
                if not seat or key is None or terminal is not None or (frames and frames[-1] >= key):
                    raise ValueError("invalid, unordered or post-terminal acknowledgement")
                frames.append(key)
            elif kind == "victory" or (kind == "defeat" and event.get("ours") is True):
                if not seat or terminal is not None or not exact_fact(event, summary["outcome"]):
                    raise ValueError("conflicting published native terminal events")
                terminal = event
    if terminal is None:
        raise ValueError("journal has no matching native terminal event")
    if not frames or not 1 <= frames[0][0] <= 5 or frames[-1][0] != row["turns"]:
        raise ValueError("journal does not acknowledge the opening through the last playable turn")
    return TerminalHistory(tag, ledger, replay.sha(journal), revision, digest, row["turns"], terminal, tuple(frames))


def load_history(repo: Path, ref: str, tag: str) -> TerminalHistory:
    match = live_t9_status.TAG.fullmatch(tag)
    if match is None or match[1] != tag:
        raise ValueError("use the original, canonical T9 attempt tag")
    # Freeze the ref once for the results, summary, and compressed journal.
    commit = live_status.resolve(repo, ref)
    if commit is None:
        raise ValueError("ledger ref does not resolve locally")
    results = live_status.show(repo, commit, live_status.RESULTS)
    summary = live_status.show(repo, commit, f"runs/{tag}/summary.json")
    journal = live_status.show(repo, commit, f"runs/{tag}/events.jsonl.gz")
    if not results or not summary or not journal:
        raise ValueError("pinned ledger is missing the results, native summary or event archive")
    rows = [row for row in live_status.parse_rows(results.decode("utf-8")) if row.get("tag") == tag]
    audited = live_t9_status.audit(rows, {"ref": commit, "source": ref}, repo)
    if len(audited["verified"]) != 1:
        raise ValueError("ledger does not verify the named terminal T9 attempt")
    return inspect_history(audited["verified"][0], json.loads(summary), journal, commit)


def select_terminal_records(path: Path, history: TerminalHistory, context: dict) -> tuple[list[dict], bool]:
    """Validate the entire local journal against the immutable native boundary."""
    processes = context.get("processes", [])
    provenance = context.get("provenance", {})
    if (len(processes) != 1 or not processes[0].get("argv")
            or provenance.get("revision") != history.revision):
        raise ValueError("observed process does not match the published original revision")
    if context.get("binary_sha256") != history.binary_sha256 or provenance.get("sha256") != history.binary_sha256:
        raise ValueError("observed bytes do not match the published original executable")
    original = processes[0]["argv"][0]
    selected = []
    orphan = False
    with path.open(encoding="utf-8") as stream:
        for index, raw in enumerate(stream):
            record = json.loads(raw)
            if not isinstance(record, dict) or record.get("run") != history.tag:
                raise ValueError("decision receipt belongs to a different run")
            if (record.get("binary") != original
                    or record.get("binary_on_disk_sha256") != history.binary_sha256):
                raise ValueError("decision receipt uses a different executable")
            unsigned = {k: v for k, v in record.items() if k != "sha256"}
            digest = replay.sha(json.dumps(unsigned, sort_keys=True, separators=(",", ":"), allow_nan=False).encode())
            if record.get("sha256") != digest:
                raise ValueError("decision receipt digest differs")
            key = frame_key(record)
            if index == len(history.acknowledged) and key == (history.last_turn + 1, 0):
                # Old controllers requested the post-Score scoreboard as if
                # it were playable. It received no native acknowledgement.
                score = history.result
                if (score.get("victory_type") == "VICTORY_SCORE" and score.get("turn") == key[0]
                        and score.get("turns_played") == history.last_turn):
                    orphan = True
                    continue
            if index >= len(history.acknowledged) or key != history.acknowledged[index]:
                raise ValueError("decision history differs from the native acknowledged frames")
            capture = record.get("input_capture")
            validate_input_capture(capture)
            if not capture["complete"] or not capture["reads"] or any("snapshot_id" not in r for r in capture["reads"]):
                raise ValueError("acknowledged decision has incomplete captured input")
            selected.append(record)
    if len(selected) != len(history.acknowledged):
        raise ValueError("decision history ends before the final acknowledged frame")
    return selected, orphan


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", type=Path, default=live_status.REPO)
    parser.add_argument("--ledger-ref", default="origin/ledger")
    parser.add_argument("--tag", required=True, help="original verified native T9 attempt tag")
    parser.add_argument("--context", type=Path, required=True)
    parser.add_argument("--decisions", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--request-timeout", type=float, default=30)
    parser.add_argument("--delivery", choices=("fifo", "hybrid", "hybrid-tail"), default="fifo")
    parser.add_argument("--compare-pins", type=Path,
                        help="optional paired-decider pins, using the same format as civ6_captured_read_replay")
    args = parser.parse_args(argv)
    if not math.isfinite(args.request_timeout) or args.request_timeout <= 0:
        parser.error("request timeout must be finite and positive")
    out = args.out.resolve()
    out.mkdir(parents=True, exist_ok=False)
    report = {"scope": "Exact terminal original-binary replay on recorded inputs, not a new native result.",
              "passed": False, "controls": [], "delivery": args.delivery}
    try:
        history = load_history(args.repo, args.ledger_ref, args.tag)
        context = json.loads(args.context.read_text(encoding="utf-8"))
        records, orphan = select_terminal_records(args.decisions, history, context)
        replay.replay_command(context, out / "preflight")
        groups = None
        if args.compare_pins:
            if not hasattr(replay, "comparison_contexts") or not hasattr(replay, "compare_pins"):
                raise ValueError("this checkout lacks paired-decider replay support")
            pins = json.loads(args.compare_pins.read_text(encoding="utf-8"))
            groups = replay.comparison_contexts(context, pins, args.compare_pins.resolve().parent)
            for arms in groups.values():
                for paired in arms.values():
                    replay.replay_command(paired, out / "preflight")
        report["terminal"] = {"tag": history.tag, "ledger": history.ledger, "archive_sha256": history.archive_sha256,
                              "revision": history.revision, "binary_sha256": history.binary_sha256,
                              "result": history.result, "last_turn": history.last_turn,
                              "last_ack": history.acknowledged[-1], "acknowledged_requests": len(records),
                              "ignored_legacy_scoreboard_request": orphan}
        (out / "observed-context.json").write_text(json.dumps(context, indent=2) + "\n", encoding="utf-8")
        native = "".join(json.dumps(r, sort_keys=True) + "\n" for r in records)
        (out / "native-decisions.jsonl").write_text(native, encoding="utf-8")
        report["native_decisions_sha256"] = replay.sha(native.encode())
        mapping, report["sealed_captures"] = replay.seal_captures(records, out)
        for i in range(2):
            run = replay.run_control(context, records, mapping, out / f"control-{i}", args.request_timeout, args.delivery)
            report["controls"].append(run)
            if not run["passed"]:
                break
        report["passed"] = len(report["controls"]) == 2 and all(run["passed"] for run in report["controls"])
        if groups is not None:
            report["native_controls_passed"] = report["passed"]
            if report["passed"]:
                report["passed"] = False
                report["comparison"] = replay.compare_pins(groups, records, mapping, out, args.request_timeout, args.delivery)
                report["passed"] = report["comparison"]["qualified"]
    except (KeyError, TypeError, ValueError, OSError, EOFError, RuntimeError) as error:
        report["error"] = f"{type(error).__name__}: {error}"
    (out / "qualification.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(json.dumps({"passed": report["passed"], "out": str(out), "controls": len(report["controls"]),
                      "error": report.get("error")}))
    return 0 if report["passed"] else 2


if __name__ == "__main__":
    raise SystemExit(main())
