"""Bind each downloadable companion to the same decisions as the certified worker.

The platform job runs its own unpacked executable. The read-only comparison
job checks the executable in the ZIP and gives the publisher only a digest
of the exact set of archives that matched the release replay.
"""
from __future__ import annotations

import argparse
from collections import Counter
import hashlib
import json
import os
from pathlib import Path
import tempfile
import zipfile

from _common import sha256_file
import civ6_brain
from civ6_control import solo
import civ6_embedded_orders as worker
import civvis_hotseat_app as app
import hotseat_release_gate as gate
import package_hotseat as pack
import workshop_planner as planner


def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def read(path: Path) -> dict:
    return json.loads(path.read_bytes())


def replay(binary: Path, events: Path, name: str, victory: str) -> tuple[dict, dict, str]:
    """Ask the app's persistent decider, exposing each frame only when it arrives."""
    with tempfile.TemporaryDirectory() as tmp:
        run = Path(tmp)
        decider = civ6_brain.Decider(binary, run, "workshop:" + name, with_=[], explain=False)
        replies = []
        decider.start()
        server = decider.proc
        try:
            with (run / "events.jsonl").open("wb") as log:
                for stamp, prefix in worker.frames(events, 0):
                    log.write(prefix)
                    log.flush()
                    orders, note = decider.ask(stamp["turn"], frame=stamp["frame"])
                    if decider.proc is not server or server.poll() is not None:
                        raise ValueError(f"{name} failed on {events.name} {stamp}: {note}")
                    replies.append((stamp, orders))
        finally:
            decider.stop()
            server.stdout.close()
        if server.returncode != 0 or not any(rows for _, rows in replies):
            raise ValueError(f"{name} did not finish {events.name}")
        # Reuse the frozen app's exact receipt format, including the settings and
        # SQLite order hashes. Also compare the rest of the native genome.
        line = app._check_planner(run, name, victory, replies[-1][1])
        genome = json.loads((run / "planner.log").read_bytes().splitlines()[0])
        genome.pop("revision", None)
        stats = dict(frames=len(replies), replans=sum(s["frame"] > 0 for s, _ in replies),
                     orders=sum(len(rows) for _, rows in replies),
                     by_kind=dict(Counter(row[0] for _, rows in replies for row in rows)),
                     sha256=digest(json.dumps(replies, sort_keys=True, separators=(",", ":")).encode()))
        return stats, genome, line


def capture(binary: Path, selfcheck: Path | None = None) -> dict:
    """Include the app's SQLite smoke board and every certified replan."""
    targets = app._workshop_targets()
    if not targets or set(targets) != set(solo.planner_lanes()):
        raise ValueError("app and Workshop controller rosters differ")
    binary = binary.resolve(strict=True)
    agents = {}
    lines = []
    for name, victory in sorted(targets.items()):
        _, genome, line = replay(binary, app.FIXTURE, name, victory)
        lines.append(line)
        tags = sorted(genome["production_on"] + genome["treatments"])
        record = dict(settings=len(tags), sha256=digest(("\n".join(tags) + "\n").encode()),
                      genome=digest(json.dumps(genome, sort_keys=True).encode()), selfcheck=line, replay={})
        for event in planner.EVENTS:
            stats, observed, _ = replay(binary, event, name, victory)
            if observed != genome or not stats["replans"] or not planner.has_actions(stats):
                raise ValueError(f"{name} changed settings or omitted actions or replans on {event.name}")
            record["replay"][event.name] = stats
        agents[name] = record
    if selfcheck is not None:
        frozen = selfcheck.read_bytes().decode("utf-8", errors="replace").splitlines()
        if sorted(line for line in frozen if line.startswith("Workshop ")) != sorted(lines):
            raise ValueError("frozen app's settings or ordered SQLite decisions differ from its worker")
    return dict(revision=os.environ["GITHUB_SHA"], worker=sha256_file(binary), agents=agents)


def certify(reference: dict, parity: dict, certificate: dict) -> None:
    """Tie the reference to both reports from workshop-worker-ci.sh."""
    agents = reference["agents"]
    if (reference["worker"] != parity["orders_sha256"]
            or certificate["shared_sha256"] != parity["shared_sha256"]
            or set(agents) != set(certificate["roster"])):
        raise ValueError("wrong reference worker, shared sources or roster")
    expected = [dict(name=name, settings=row["settings"], sha256=row["sha256"])
                for name, row in sorted(agents.items())]
    if sorted(parity["agents"], key=lambda row: row["name"]) != expected:
        raise ValueError("reference settings differ from browser parity report")
    planner.validate_replay(certificate, ["workshop:" + name for name in agents])
    for name, row in agents.items():
        for event in planner.EVENTS:
            planned = certificate["replay"][event.name]["workshop:" + name]
            observed = row["replay"][event.name]
            if any(observed[key] != planned[key] for key in ("frames", "replans", "orders", "by_kind")):
                raise ValueError(f"reference coverage differs for {name} on {event.name}")


def members(asset: str) -> tuple[str, str]:
    if asset == gate.MACOS_ASSET:
        return ("CIVVIS.app/Contents/Frameworks/civvis_orders", "CIVVIS.app/Contents/Resources/bundle.json")
    return ("civvis-hotseat/_internal/civvis_orders.exe", "civvis-hotseat/_internal/bundle.json")


def check_worker(path: Path, receipt: dict, revision: str) -> None:
    worker_path, manifest_path = members(path.name)
    platform = path.stem.removeprefix("civvis-hotseat-")
    with zipfile.ZipFile(path) as archive:
        for member in (worker_path, manifest_path):
            if archive.namelist().count(member) != 1:
                raise ValueError(f"{path.name} needs one {member}")
        manifest = json.loads(archive.read(manifest_path))
        if (manifest["platform"] != platform or manifest["revision"] != revision
                or receipt["revision"] != revision):
            raise ValueError(f"{path.name} has wrong platform or revision")
        with archive.open(worker_path) as binary:
            actual = hashlib.file_digest(binary, "sha256").hexdigest()
        if actual != receipt["worker"] or actual != manifest["civvis_orders"]["packaged_sha256"]:
            raise ValueError(f"{path.name} does not contain the replayed worker")


def compare(folder: Path, revision: str, reference: dict | None) -> str:
    """Cross-check app builds on PRs. Only a certified comparison can authorize release."""
    assets = {p.name for p in folder.glob("*.zip")}
    if not set(gate.REQUIRED_ARCHIVE_ASSETS) <= assets <= set(gate.KNOWN_ARCHIVE_ASSETS):
        raise ValueError(f"missing or unexpected companion archive: {sorted(assets)}")
    if reference is not None and (reference["revision"] != revision or not reference["agents"]):
        raise ValueError("stale reference revision or missing roster")
    expected = None if reference is None else reference["agents"]
    checksums = []
    for asset in sorted(assets):
        path = folder / asset
        receipt = read(path.with_suffix(".json"))
        check_worker(path, receipt, revision)
        checksum = sha256_file(path)
        if checksum != receipt["archive"]:
            raise ValueError(f"{asset} changed after its selfcheck")
        checksums.append(f"{checksum}  {asset}\n")
        agents = receipt["agents"]
        if expected is None:
            expected = agents
        if not agents or agents != expected:
            different = sorted(k for k in agents.keys() | expected.keys() if agents.get(k) != expected.get(k))
            raise ValueError(f"{asset} differs in roster, settings or decisions: {different}")
        print(f"{asset}: {len(agents)} planners matched")
    return digest("".join(checksums).encode()) if reference is not None else ""


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    modes = parser.add_subparsers(required=True, dest="mode")
    bundle = modes.add_parser("capture")
    bundle.add_argument("platform")
    bundle.add_argument("player", type=Path)
    bundle.add_argument("selfcheck", type=Path)
    modes.add_parser("reference")
    check = modes.add_parser("compare")
    check.add_argument("release", choices=("draft", "publish", "none"))
    args = parser.parse_args()
    reports = Path("workshop-reports")
    if args.mode == "capture":
        archive = pack.DEFAULT_WORK / f"civvis-hotseat-{args.platform}.zip"
        output = archive.with_suffix(".json")
        data = capture(args.player / members(archive.name)[0], args.selfcheck)
        data["archive"] = sha256_file(archive)
    elif args.mode == "reference":
        output = reports / "reference.json"
        data = capture(worker.NATIVE)
        certify(data, read(reports / "parity.json"), read(reports / "planner.json"))
    else:
        reference = None
        if args.release != "none":
            reference = read(reports / "reference.json")
            certify(reference, read(reports / "parity.json"), read(reports / "planner.json"))
        checksum = compare(Path("archives"), os.environ["GITHUB_SHA"], reference)
        if checksum:
            with Path(os.environ["GITHUB_OUTPUT"]).open("a") as out:
                print("verified=" + checksum, file=out)
        return
    output.write_text(json.dumps(data, indent=2, sort_keys=True) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
