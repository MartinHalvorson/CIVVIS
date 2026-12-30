"""Time two trusted Workshop planners on the same turn stream.

    python3 tools/workshop_benchmark.py OLD/content NEW/content --pairs 3

A fresh Lua 5.1 process loads each image. Pairs alternate order. Include every
replan in the time for its turn and reject changed answers, including changes
between repetitions. No game, app or compiler is needed. Only aggregate results
and hashes leave the replay. Use locally built scripts, as this runs their code.
"""
from __future__ import annotations

import argparse
from collections import Counter
import gzip
import hashlib
import io
import json
import math
from pathlib import Path
from statistics import median
import tempfile
import time

import civ6_embedded_orders as worker
from civ6_control import solo
from speed_ab import timed_command

DRIVER = worker.LUA_IO + r"""
function include(name) dofile(name..".lua") end
local clock = os.clock
local start = clock()
include("CivvisPlanner")
print(clock() - start)
local seats, ticks = {}, 0
local function tick() ticks = ticks + 1 end
for line in io.lines() do
    local seat, length = line:match("^(%d+) (%d+)$")
    local request = readBytes(tonumber(length))
    ticks = 0
    start = clock()
    local ai = seats[seat] or CivvisPlanner.new(tonumber(seat), tick)
    seats[seat] = ai
    local out = ai:decide(request, tick)
    local elapsed = clock() - start
    out = quoteReply(out)
    print(elapsed, ticks, #out)
    io.write(out)
end
"""


def identity(content: Path) -> dict:
    h, size = hashlib.sha256(), 0
    pages = sorted(content.glob("CivvisPlanner*.lua"))
    if content / "CivvisPlanner.lua" not in pages:
        raise ValueError("missing CivvisPlanner.lua")
    for script in pages:
        data = script.read_bytes()
        size += len(data)
        h.update(script.name.encode() + b"\0" + hashlib.sha256(data).digest())
    return {"scripts_sha256": h.hexdigest(), "script_bytes": size, "scripts": len(pages)}


def save_trial(log: Path, report: dict, path: Path) -> None:
    """Keep just the verified exchanges, in play order, inside a private directory."""
    import workshop_live_replay

    with path.open("xb") as raw, gzip.GzipFile(filename="", fileobj=raw, mode="wb",
                                             compresslevel=1, mtime=0) as data:
        def write(row):
            data.write(json.dumps(row, ensure_ascii=False, separators=(",", ":")).encode() + b"\n")

        write(dict(seats=report["seats"], frames=report["replay"]["frames"]))

        def append(seat, request, answer):
            write([seat, request.decode(), answer.decode()])

        streams = workshop_live_replay.capture(log, report["seats"], on_frame=append)
        if sum(map(len, streams.values())) != report["replay"]["frames"]:
            raise ValueError("incomplete game capture")


def trial_requests(path: Path, stream):
    stamps, digest = [], hashlib.sha256()
    plans, answers = {}, []
    lanes = solo.planner_lanes()
    allowed = set(lanes.values()) | {"workshop:" + name for name in lanes}
    with gzip.open(path, "rb") as data:
        header = json.loads(data.readline())
        for line in data:
            seat, request, answer = json.loads(line)
            stamp = json.loads(request.partition("\n")[0])
            if (type(seat) is not int or seat < 0 or stamp["seat"] != seat or stamp["format"] != "tsv"
                    or stamp["plan"] not in allowed or plans.setdefault(seat, stamp["plan"]) != stamp["plan"]):
                raise ValueError("inconsistent seat or plan in game capture")
            write_request(stream, digest, seat, request.encode())
            stamps.append(stamp)
            answers.append(answer.encode())
    if not stamps or len(stamps) != header["frames"] or sorted(plans) != sorted(header["seats"]):
        raise ValueError("incomplete game capture")
    return stamps, digest.hexdigest(), plans, answers


def write_request(stream, digest, seat, message):
    # Keep the receipt about the game bytes, before quoting for Lua.
    digest.update(f"{seat} {len(message)}\n".encode())
    digest.update(message)
    data = worker.lua_request(message)
    stream.write(f"{seat} {len(data)}\n".encode())
    stream.write(data)


def requests(events, agent, stream):
    stamps, digest = [], hashlib.sha256()
    for stamp, lines in worker.frames(events, 0):
        if stamps and stamp["seat"] != stamps[0]["seat"]:
            raise ValueError("replay one seat at a time")
        header = dict(stamp, plan="workshop:" + agent, format="tsv")
        message = json.dumps(header, separators=(",", ":")).encode() + b"\n" + lines
        write_request(stream, digest, stamp["seat"], message)
        stamps.append(stamp)
    return stamps, digest.hexdigest()


def measure(content, stream, stamps, expected):
    stream.seek(0)
    start = time.perf_counter()
    user, run = timed_command([worker.lua_command(), "-e", DRIVER], cwd=content, stdin=stream, text=False)
    wall = time.perf_counter() - start
    if run.returncode:
        raise ValueError(f"Lua planner exited {run.returncode}, check the stage in isolation")
    output = io.BytesIO(run.stdout)
    load = float(output.readline())
    answers, turns = [], {}
    ticks = 0
    kinds = Counter()
    for i, stamp in enumerate(stamps):
        elapsed, count, size = output.readline().split()
        data = output.read(int(size))
        answer = worker.lua_reply(data)
        if len(data) != int(size) or (expected is not None and answer != expected[i]):
            raise ValueError(f"different planner reply on turn {stamp['turn']} frame {stamp['frame']}")
        kinds.update(worker.order_counts(worker.tsv_orders(answer, stamp)))
        answers.append(answer)
        ticks += int(count)
        turns[stamp["turn"]] = turns.get(stamp["turn"], 0.0) + float(elapsed)
    if output.read() or kinds.keys() <= {"turn_verified", "order_verified", "order_failed", "combat_policy"}:
        raise ValueError("unexpected output or no orders in replay")
    times = list(turns.values())
    timer = worker.LUA_CLOCK
    return answers, {
        "replay_wall_s": wall, "replay_user_cpu_s": user,
        f"load_{timer}_s": load, f"decision_{timer}_s": sum(times),
        f"mean_turn_{timer}_s": sum(times) / len(times), f"max_turn_{timer}_s": max(times),
        f"p95_turn_{timer}_s": sorted(times)[math.ceil(0.95 * len(times)) - 1],
        "checkpoints": ticks, "orders": sum(kinds.values()), "by_kind": dict(sorted(kinds.items())),
    }


def compare(old: Path, new: Path, events: Path | None, agent: str | None, pairs: int, *,
            trial: Path | None = None):
    if pairs <= 0:
        raise ValueError("need at least one pair")
    paths = {"before": old, "after": new}
    ids = {key: identity(path) for key, path in paths.items()}
    samples, expected = [], None
    with tempfile.TemporaryFile() as stream:
        if trial is not None:
            if events is not None or agent is not None:
                raise ValueError("trial supplies both events and strategies")
            stamps, digest, plans, expected = trial_requests(trial, stream)
            selection = {"plans": plans}
        else:
            agent = agent or "jack"
            stamps, digest = requests(events or worker.FIXTURE, agent, stream)
            selection = {"plan": agent}
        for i in range(pairs):
            pair = {}
            for key in (list(reversed(paths)) if i % 2 else paths):
                expected, pair[key] = measure(paths[key], stream, stamps, expected)
            samples.append(pair)
    if any(identity(path) != ids[key] for key, path in paths.items()):
        raise ValueError("planner changed during comparison")
    savings = {}
    for name in samples[0]["before"]:
        if not name.endswith("_s"):
            continue
        if all(pair["before"][name] > 0 for pair in samples):
            savings[name] = round(100 * median(
                1 - pair["after"][name] / pair["before"][name] for pair in samples), 3)
    return {**ids, **selection, "requests_sha256": digest, "frames": len(stamps),
            "turns": len({s["turn"] for s in stamps}), "replans": sum(s["frame"] > 0 for s in stamps),
            "answers_sha256": hashlib.sha256(b"".join(expected)).hexdigest(),
            "median_paired_saving_percent": savings, "pairs": samples}


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("before", type=Path)
    ap.add_argument("after", type=Path)
    ap.add_argument("--trial", type=Path, help="private .jsonl.gz from workshop_trial.py --save-benchmark")
    ap.add_argument("--events", type=Path, help="one seat's events (default: bundled fixture)")
    ap.add_argument("--agent", choices=sorted(solo.planner_lanes()), help="single strategy (default: jack)")
    ap.add_argument("--pairs", type=int, default=3)
    opts = ap.parse_args()
    if opts.trial and (opts.events or opts.agent):
        ap.error("--trial already supplies both events and strategies")
    report = compare(opts.before, opts.after, opts.events, opts.agent, opts.pairs, trial=opts.trial)
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
