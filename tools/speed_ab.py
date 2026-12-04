#!/usr/bin/env python3
"""WIP LAB STAND-IN -- NOT FOR MERGE. Restored from main before this PR is ready.

The paired-cost runner builds this PR's `gene_screen` and plays one gene on and
off over the same worlds (the live duel shape against handicapped Deity
chairs, every other gene as the live seat plays it). One line per finished
game; a census of legal shots (`CIVVIS_FREE_SHOT_CENSUS`) rides along.
"""
import collections
import json
import os
import queue
import subprocess
import sys
import threading
import time

T0 = time.time()
BUDGET = float(os.environ.get("LAB_BUDGET_S", 32 * 60))
GENE = "free-shot-is-taken"
OUT = "/tmp/lab"
BIN = os.environ.get("LAB_BIN", "target/ci/gene_screen")
SHAPE = (
    "--players 3 --width 44 --height 26 --city-states 3 --map pangaea --speed online "
    "--victories domination,score --difficulty deity --rivals firaxis-faithful "
    "--handicap rivals --rival-chairs 2 --rival-war-pace 100 --trace "
    "--live-genome docs/lab_live_treatments.txt"
).split()
FIRST_SEED = 81204000
PAIRS = int(os.environ.get("LAB_PAIRS", 60))
WORKERS = 4


def log(*parts):
    print(*parts, flush=True)


def elapsed():
    return time.time() - T0


def census_of(path):
    """Counts by seat: outcome|health|kill, the steps of healthy misses, the gene's shots."""
    seats = collections.defaultdict(lambda: collections.defaultdict(collections.Counter))
    try:
        lines = open(path).read().splitlines()
    except OSError:
        return {}
    for line in lines:
        cell = line.split(",")
        if len(cell) < 8:
            continue
        pid, _turn, gene, outcome, step, kind, health, kill = cell[:8]
        seat = seats[pid]
        seat["gene"][gene] += 1
        if outcome == "gene_shot":
            seat["gene_shots"][f"{step}|{health}|{kill}"] += 1
            continue
        seat["outcomes"][f"{outcome}|{health}|{kill}"] += 1
        if outcome in ("spare", "walked", "held") and health == "healthy":
            seat["miss_steps"][f"{outcome}:{step}"] += 1
            seat["miss_kinds"][kind] += 1
    return {pid: {name: dict(count) for name, count in seat.items()} for pid, seat in seats.items()}


def play(seed, arm):
    tag = f"{seed}_{arm}"
    out = f"{OUT}/{tag}.jsonl"
    census = f"{OUT}/{tag}.census"
    command = [
        BIN, "--games", "1", "--jobs", "1", "--start-seed", str(seed), "--genes", GENE,
        "--p-on", "0.9999" if arm == "on" else "0.0001", "--out", out, "--quiet",
    ] + SHAPE
    env = dict(os.environ, CIVVIS_FREE_SHOT_CENSUS=census)
    started = time.time()
    with open(f"{OUT}/{tag}.err", "w") as err:
        process = subprocess.Popen(command, env=env, stdout=err, stderr=err)
        RUNNING[tag] = process
        try:
            code = process.wait(timeout=max(30.0, BUDGET - elapsed()))
        except subprocess.TimeoutExpired:
            process.kill()
            code = "timeout"
        RUNNING.pop(tag, None)
    took = time.time() - started
    DURATIONS.append(took)
    rows = []
    try:
        for line in open(out):
            row = json.loads(line)
            if "seat" not in row or "score" not in row:
                continue
            rows.append({key: value for key, value in row.items()
                         if len(json.dumps(value)) <= 60})
    except (OSError, ValueError) as error:
        log("LABERR", tag, "rows", repr(error))
    if code != 0 or not rows:
        try:
            tail = open(f"{OUT}/{tag}.err").read()[-1500:]
            shape = [sorted(json.loads(line))[:40] for line in open(out)][:3]
        except (OSError, ValueError):
            tail, shape = "", []
        log("LABERR", tag, "line keys", json.dumps(shape))
        log("LABERR", tag, "exit", code, "secs", round(took), "stderr", json.dumps(tail))
    log("LAB", json.dumps({"seed": seed, "arm": arm, "exit": code, "secs": round(took),
                           "rows": rows, "census": census_of(census)}, sort_keys=True))
    return rows


def worker():
    while True:
        try:
            seed, arm = TASKS.get_nowait()
        except queue.Empty:
            return
        typical = max(DURATIONS) if DURATIONS else 240.0
        if elapsed() + typical * 1.15 > BUDGET:
            return
        try:
            RESULTS[(seed, arm)] = play(seed, arm)
        except Exception as error:  # a lab must report, not die
            log("LABERR", seed, arm, repr(error))


def main():
    os.makedirs(OUT, exist_ok=True)
    log("LAB stand-in for tools/speed_ab.py; argv ignored:", " ".join(sys.argv[1:]))
    build = subprocess.run(
        ["true"] if os.environ.get("LAB_BIN") else
        ["cargo", "build", "--profile", "ci", "--locked", "--features", "developer-tools",
         "--bin", "gene_screen"],
        stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
    )
    log("LAB build exit", build.returncode, "after", round(elapsed()), "s")
    if build.returncode != 0:
        log(build.stdout[-6000:])
        return 1
    listing = subprocess.run([BIN, "--list", "--live-genome", "docs/lab_live_treatments.txt"],
                             stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    log("LAB list:", listing.stderr.strip()[-400:])
    for line in listing.stdout.splitlines():
        if GENE in line:
            log("LAB gene row:", " ".join(line.split()))
    for index in range(PAIRS):
        TASKS.put((FIRST_SEED + index, "on"))
        TASKS.put((FIRST_SEED + index, "off"))
    threads = [threading.Thread(target=worker) for _ in range(WORKERS)]
    for thread in threads:
        thread.start()
    for thread in threads:
        thread.join()
    log("LAB done after", round(elapsed()), "s;", len(RESULTS), "games;",
        "durations", sorted(round(value) for value in DURATIONS))
    summary = collections.defaultdict(list)
    for index in range(PAIRS):
        seed = FIRST_SEED + index
        on, off = RESULTS.get((seed, "on")), RESULTS.get((seed, "off"))
        if not on or not off:
            continue
        for key in ("win", "score", "score_share", "cities", "units_killed", "units_lost",
                    "units_lost_to_majors", "cities_taken_100", "cities_lost_100", "turn"):
            a, b = on[0].get(key), off[0].get(key)
            if isinstance(a, (int, float)) and isinstance(b, (int, float)):
                summary[key].append((float(a), float(b)))
    for key, pairs in summary.items():
        n = len(pairs)
        mean_on = sum(a for a, _ in pairs) / n
        mean_off = sum(b for _, b in pairs) / n
        diffs = [a - b for a, b in pairs]
        mean = sum(diffs) / n
        sd = (sum((d - mean) ** 2 for d in diffs) / max(1, n - 1)) ** 0.5
        log(f"LABSUM {key}: pairs {n} on {mean_on:.3f} off {mean_off:.3f} "
            f"diff {mean:+.3f} se {sd / max(1, n) ** 0.5:.3f}")
    return 0


TASKS = queue.Queue()
RESULTS = {}
RUNNING = {}
DURATIONS = []

if __name__ == "__main__":
    sys.exit(main())
