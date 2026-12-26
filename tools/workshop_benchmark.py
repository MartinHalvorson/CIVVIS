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
import hashlib
import io
import json
import math
from pathlib import Path
from statistics import median
import subprocess
import tempfile
import time

import civ6_embedded_orders as worker
from civ6_control import solo

DRIVER = r"""
function include(name) dofile(name..".lua") end
local clock = os.clock
local start = clock()
include("CivvisPlanner")
print(clock() - start)
local ai, ticks
local function tick() ticks = ticks + 1 end
for line in io.lines() do
    local seat, length = line:match("^(%d+) (%d+)$")
    local request = assert(io.read(tonumber(length)))
    ticks = 0
    start = clock()
    ai = ai or CivvisPlanner.new(tonumber(seat), tick)
    local out = ai:decide(request, tick)
    local elapsed = clock() - start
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


def requests(events, agent, stream):
    stamps, digest = [], hashlib.sha256()
    for stamp, lines in worker.frames(events, 0):
        if stamps and stamp["seat"] != stamps[0]["seat"]:
            raise ValueError("replay one seat at a time")
        header = dict(stamp, plan="workshop:" + agent, format="tsv")
        message = json.dumps(header, separators=(",", ":")).encode() + b"\n" + lines
        frame = f"{stamp['seat']} {len(message)}\n".encode()
        stream.write(frame)
        stream.write(message)
        digest.update(frame)
        digest.update(message)
        stamps.append(stamp)
    return stamps, digest.hexdigest()


def measure(content, stream, stamps, expected):
    stream.seek(0)
    start = time.perf_counter()
    run = subprocess.run(["lua5.1", "-e", DRIVER], cwd=content, stdin=stream,
                         stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    wall = time.perf_counter() - start
    if run.returncode:
        raise ValueError(f"Lua planner exited {run.returncode}, check the stage in isolation")
    output = io.BytesIO(run.stdout)
    load = float(output.readline())
    answers, turns = [], {}
    ticks = 0
    kinds = Counter()
    for i, stamp in enumerate(stamps):
        cpu, count, size = output.readline().split()
        answer = output.read(int(size))
        if len(answer) != int(size) or (expected is not None and answer != expected[i]):
            raise ValueError(f"different planner reply on turn {stamp['turn']} frame {stamp['frame']}")
        kinds.update(worker.order_counts(worker.tsv_orders(answer, stamp)))
        answers.append(answer)
        ticks += int(count)
        turns[stamp["turn"]] = turns.get(stamp["turn"], 0.0) + float(cpu)
    if output.read() or kinds.keys() <= {"turn_verified", "order_verified", "order_failed", "combat_policy"}:
        raise ValueError("unexpected output or no orders in replay")
    times = list(turns.values())
    return answers, {
        "load_cpu_s": load, "decision_cpu_s": sum(times), "replay_wall_s": wall,
        "mean_turn_cpu_s": sum(times) / len(times), "max_turn_cpu_s": max(times),
        "p95_turn_cpu_s": sorted(times)[math.ceil(0.95 * len(times)) - 1],
        "checkpoints": ticks, "orders": sum(kinds.values()), "by_kind": dict(sorted(kinds.items())),
    }


def compare(old: Path, new: Path, events: Path, agent: str, pairs: int):
    if pairs <= 0:
        raise ValueError("need at least one pair")
    paths = {"before": old, "after": new}
    ids = {key: identity(path) for key, path in paths.items()}
    samples, expected = [], None
    with tempfile.TemporaryFile() as stream:
        stamps, digest = requests(events, agent, stream)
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
    return {**ids, "plan": agent, "requests_sha256": digest, "frames": len(stamps),
            "turns": len({s["turn"] for s in stamps}), "replans": sum(s["frame"] > 0 for s in stamps),
            "answers_sha256": hashlib.sha256(b"".join(expected)).hexdigest(),
            "median_paired_saving_percent": savings, "pairs": samples}


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("before", type=Path)
    ap.add_argument("after", type=Path)
    ap.add_argument("--events", type=Path, default=worker.FIXTURE)
    ap.add_argument("--agent", choices=sorted(solo.planner_lanes()), default="jack")
    ap.add_argument("--pairs", type=int, default=3)
    opts = ap.parse_args()
    print(json.dumps(compare(opts.before, opts.after, opts.events, opts.agent, opts.pairs), indent=2))


if __name__ == "__main__":
    main()
