"""Compare a real lab seat's recorded orders with the packaged planner after the game.

Run from the same checkout used for the lab. The game and the native decision
worker have already exited. The only orders under test are those recorded at play.
"""

from __future__ import annotations

import argparse
import gzip
import hashlib
import json
import tempfile
from pathlib import Path

import civ6_embedded_orders as planner
from _common import sha256_file


def player_tags(binary: Path, lane: str) -> list[str]:
    """Use the same resolution as the game-facing lane comparison."""
    with tempfile.TemporaryDirectory() as tmp:
        tags = planner.live_profiles(binary, Path(tmp), [lane])[lane]
    if not tags or len(tags) != len(set(tags)):
        raise ValueError("expected a distinct, nonempty list of player settings")
    return tags


def check_profile(record: dict, binary: Path) -> str:
    if record.get("valid") is not True or record.get("player_profile") is not True:
        raise ValueError("need a valid lab game recorded with --player-profile")
    if record.get("binary_sha256") != sha256_file(binary):
        raise ValueError("native binary differs from the recorded worker")
    lane = record["victory"]
    if record.get("forced") != player_tags(binary, lane):
        raise ValueError("the checkout no longer resolves the recorded player settings")
    return lane


def unpack(source: Path, events: Path, label: str) -> None:
    """Keep the original bytes. The general replay reader defaults an absent seat to zero."""
    seated = False
    with gzip.open(source, "rb") as src, events.open("wb") as dst:
        for line in src:
            dst.write(line)
            if b'"state"' not in line and b'"seat"' not in line:
                continue
            row = json.loads(line)
            if row.get("kind") == "seat":
                pid = row.get("local_player")
                if seated or type(pid) is not int or pid != 0 or row.get("run") != label:
                    raise ValueError("expected one matching lab seat")
                seated = True
            elif row.get("kind") == "state":
                if not seated or row.get("run") != label:
                    raise ValueError("board does not belong to the recorded seat")
                if type(row.get("turn")) is not int or type(row.get("frame", 0)) is not int:
                    raise ValueError("invalid board number")
    if not seated:
        raise ValueError("no matching lab seat")


def compare(engine, events: Path, decisions: Path, record: dict) -> dict:
    """Preserve session history. Consume exactly one reply for each answered board."""
    engine.start_match(0)
    digest = hashlib.sha256()
    frames = replans = rows = 0
    turns = set()
    last = None
    with decisions.open(encoding="utf-8") as trace:
        for stamp, prefix in planner.frames(events, 0):
            turn, frame = stamp["turn"], stamp["frame"]
            if stamp["seat"] != 0 or type(turn) is not int or type(frame) is not int or turn < 1 or frame < 0:
                raise ValueError("invalid seat or board number")
            if frame == 0:
                turns.add(turn)
            elif turn not in turns:
                raise ValueError(f"no opening board for turn {turn}")
            line = trace.readline()
            if not line:
                raise ValueError(f"missing recorded decision on turn {turn}, frame {frame}")
            reply = json.loads(line)
            played = reply["decision"]
            if (reply["run"] != record["label"] or reply["binary_on_disk_sha256"] != record["binary_sha256"]
                    or type(played["turn"]) is not int or type(played["frame"]) is not int
                    or (played["turn"], played["frame"]) != (turn, frame)):
                raise ValueError(f"different worker, run or board on turn {turn}, frame {frame}")
            header = dict(stamp, plan=record["victory"], format="tsv")
            got = planner.tsv_orders(engine.ask(header, prefix), stamp)
            want = reply["orders"]
            if got != want:
                row = next((i for i, (a, b) in enumerate(zip(got, want)) if a != b), min(len(got), len(want)))
                raise ValueError(f"order mismatch on turn {turn}, frame {frame}, row {row + 1}")
            digest.update(json.dumps([turn, frame, got], sort_keys=True, separators=(",", ":")).encode() + b"\n")
            frames += 1
            replans += int(frame > 0)
            rows += len(got)
            last = turn
        if trace.read().strip():
            raise ValueError("unmatched recorded decision after the last board")
    # A result can interrupt the final turn before the host acknowledges it.
    # A winner's terminal scoreboard is skipped by planner.frames.
    played_turns = record["turns"]
    if (type(played_turns) is not int or played_turns < 1 or not rows or not last
            or turns != set(range(1, last + 1)) or last < played_turns or last > record["until"]):
        raise ValueError("incomplete lab decision history")
    if last != played_turns and (last != played_turns + 1 or (record.get("outcome") or {}).get("turn") != last):
        raise ValueError("unexplained decision beyond the played turns")
    return dict(turns=len(turns), frames=frames, replans=replans, orders=rows, orders_sha256=digest.hexdigest())


def verify(content: Path, run: Path, binary: Path) -> dict:
    from workshop_trial import tested_files
    record = json.loads((run / "seat.json").read_bytes())
    lane = check_profile(record, binary)
    inputs = tested_files(content, binary)
    decisions = run / "decisions.jsonl"
    with tempfile.TemporaryDirectory() as tmp:
        events = Path(tmp) / "events.jsonl"
        unpack(run / "events.jsonl.gz", events, record["label"])
        with planner.PackagedPlanner(content) as engine:
            result = compare(engine, events, decisions, record)
        inputs["events_sha256"] = sha256_file(events)
    return dict(result, profile=lane, tested=inputs, decisions_sha256=sha256_file(decisions))


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("content", type=Path, help="verified Workshop content directory")
    ap.add_argument("run", type=Path, help="completed private lab seat directory")
    ap.add_argument("--bin", type=Path, required=True, help="the original civvis_orders executable")
    args = ap.parse_args()
    print(json.dumps(verify(args.content, args.run, args.bin), sort_keys=True, indent=2))


if __name__ == "__main__":
    main()
