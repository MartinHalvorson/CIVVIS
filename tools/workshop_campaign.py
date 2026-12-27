"""Compare a trusted Workshop package and native worker over one recorded seat.

Runs local Lua scripts and the supplied native executable. Optional --wasm
checks the exact pre-translation worker too. No game, app or network needed.
"""
from __future__ import annotations

import argparse
import contextlib
import gzip
import hashlib
import json
from pathlib import Path
import shutil
import tempfile

import civ6_embedded_orders as worker
from civ6_control import solo
import workshop_benchmark
import workshop_game
import workshop_planner


def digest(path: Path) -> str:
    with path.open("rb") as stream:
        h = hashlib.sha256()
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            h.update(chunk)
        return h.hexdigest()


def prepare(source: Path, copy: Path, late_seat: bool) -> dict:
    """Freeze one recording. Never move a game action ahead of a decision."""
    opening = None
    delayed = bytearray()
    with (gzip.open(source, "rb") if source.suffix == ".gz" else source.open("rb")) as src, copy.open("wb") as dst:
        for line in src:
            if b'"state"' in line or b'"seat"' in line:
                row = json.loads(line)
                if row.get("kind") == "state":
                    if opening is not None or not late_seat:
                        raise ValueError("missing seat setup before the board")
                    opening = row
                elif row.get("kind") == "seat":
                    if opening is not None and not (
                        opening.get("turn") == 1 and opening.get("frame", 0) == 0
                        and opening.get("run") and row.get("run") == opening["run"]
                    ):
                        raise ValueError("late seat must belong to the same opening")
                    seat = row.get("local_player")
                    if type(seat) is not int or seat < 0:
                        raise ValueError("missing seat number")
                    dst.write(line)
                    dst.write(delayed)
                    shutil.copyfileobj(src, dst)
                    break
            if opening is None:
                dst.write(line)
            else:
                delayed.extend(line)
        else:
            raise ValueError("missing seat setup")

    first = previous = None
    count = turns = 0
    for stamp, _ in worker.frames(copy, 0):
        turn, frame = stamp["turn"], stamp["frame"]
        if stamp["seat"] != seat:
            raise ValueError("recording contains multiple seats")
        if previous is None:
            if frame != 0:
                raise ValueError("begin with the first decision of a turn")
            first = turn
        elif (turn, frame) not in ((previous[0], previous[1] + 1), (previous[0] + 1, 0)):
            raise ValueError(f"missing decision before turn {turn} frame {frame}")
        turns += frame == 0
        previous = (turn, frame)
        count += 1
    if previous is None:
        raise ValueError("missing decisions")
    return dict(seat=seat, first=first, last=previous[0], frames=count, replans=count - turns,
                seat_moved=opening is not None, events_sha256=digest(copy))


class Packaged(worker.PackagedPlanner):
    """One pass through the events, including the genome and empty replies."""

    reference: worker.Instance | None = None

    def reset(self):
        super().reset()
        if self.reference:
            self.reference.reset()

    def ask(self, header: dict, events: bytes = b"") -> bytes:
        answer = super().ask(header, events)
        if self.reference and self.reference.ask(header, events) != answer:
            raise ValueError(f"Wasm and packaged Lua disagree at {header}")
        return answer


def check(content: Path, native: Path, events: Path, plans: list[str], *,
          wasm: Path | None = None, late_seat: bool = False) -> dict:
    def identity():
        image = workshop_game.IMAGE.findall((content / "CivvisPlanner.lua").read_text(encoding="utf-8"))
        if len(image) != 1 or (wasm and image[0] != digest(wasm)):
            raise ValueError("missing or different packaged worker ID")
        return dict(**workshop_benchmark.identity(content), native_sha256=digest(native),
                    worker_sha256=image[0], compared_wasm=wasm is not None)

    inputs = identity()
    with tempfile.TemporaryDirectory() as tmp:
        recording = Path(tmp) / "events.jsonl"
        timeline = prepare(events, recording, late_seat)
        sql = (content / "CivvisSetup.sql").read_text(encoding="utf-8")
        lanes = solo.planner_lanes()
        with Packaged(content) as lua, (worker.Instance(wasm) if wasm else contextlib.nullcontext()) as vm:
            lua.reference = vm
            available = workshop_planner.plans(lua.roster(), sql, lanes)
            if "CIVVIS_LIVE_RULES" in sql:
                available.extend(sorted(set(lanes.values())))
            selected = plans or available
            if set(selected) - set(available) or len(set(selected)) != len(selected):
                raise ValueError("select each available strategy at most once")
            rows = worker.verify_worker(lua, native, recording, selected, 0, "tsv")
            if set(rows) != set(selected) or any(
                row[key] != timeline[key] for row in rows.values() for key in ("frames", "replans")
            ):
                raise ValueError("incomplete campaign replay")
    if inputs != identity():
        raise ValueError("planner changed during the replay")
    return dict(**inputs, recording=timeline, profiles=rows)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("content", type=Path, help="trusted staged mod directory")
    parser.add_argument("native", type=Path, help="civvis_orders executable")
    parser.add_argument("events", type=Path, help="single seat's events.jsonl or events.jsonl.gz")
    parser.add_argument("--plan", action="append", default=[], help="repeat to restrict the default of every profile")
    parser.add_argument("--wasm", type=Path, help="also compare the standalone decision worker")
    parser.add_argument("--late-seat", action="store_true",
                        help="allow legacy setup metadata immediately after the opening board")
    args = parser.parse_args()
    print(json.dumps(check(args.content, args.native, args.events, args.plan,
                           wasm=args.wasm, late_seat=args.late_seat), indent=2))


if __name__ == "__main__":
    main()
