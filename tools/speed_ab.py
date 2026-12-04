#!/usr/bin/env python3
"""WIP LAB STAND-IN -- NOT FOR MERGE. Restored from main before this PR is ready.

The paired-cost runner builds this PR's `gene_screen` and plays
`scout-scout-opening` on and off over the same worlds: the live T7 shape (six
majors, 74x46 Small, nine city-states, Online), five handicapped Deity
`firaxis-faithful` chairs, the measured seat playing the T7 seat's own
treatments (`docs/lab_scout_scout_treatments.txt`, the `why.log` header of
civvis-t7-20261204T053446Z). One LAB line per finished game, then paired means.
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
BUDGET = float(os.environ.get("LAB_BUDGET_S", 31 * 60))
GENE = "scout-scout-opening"
OUT = os.environ.get("LAB_OUT", "/tmp/lab")
BIN = os.environ.get("LAB_BIN", "target/ci/gene_screen")
GENOME = os.environ.get("LAB_GENOME", "docs/lab_scout_scout_treatments.txt")
TURNS = os.environ.get("LAB_TURNS", "150")
SHAPE = (
    "--players 6 --width 74 --height 46 --city-states 9 --map continents --speed online "
    "--difficulty deity --rivals firaxis-faithful --handicap rivals --rival-chairs 5 --trace "
    f"--turns {TURNS} " + os.environ.get("LAB_EXTRA", "")
).split()
ARMS = {"off": "0.0001", "on": "0.9999"}
FIRST_SEED = int(os.environ.get("LAB_FIRST_SEED", 82420000))
PAIRS = int(os.environ.get("LAB_PAIRS", 80))
WORKERS = int(os.environ.get("LAB_WORKERS", 4))
MARKS = (10, 20, 30, 40, 50, 60, 80, 100, 125, 150)
FIELDS = (
    ("cities", "cities"), ("pop", "population"), ("prod", "production"),
    ("science", "science"), ("culture", "culture"), ("gold", "gold"), ("faith", "faith"),
    ("techs", "techs"), ("civics", "civics"), ("districts", "districts"),
    ("majors", "met_majors"), ("minors", "met_minors"), ("suz", "suzerainties"),
    ("recon", "recon"), ("lost", "units_lost"), ("civlost", "civilians_lost"),
    ("alive", "alive"),
)


def log(*parts):
    print(*parts, flush=True)


def elapsed():
    return time.time() - T0


def play(seed, arm):
    tag = f"{seed}_{arm}"
    out = f"{OUT}/{tag}.jsonl"
    command = [
        BIN, "--games", "1", "--jobs", "1", "--start-seed", str(seed), "--genes", GENE,
        "--p-on", ARMS[arm], "--live-genome", GENOME, "--out", out, "--quiet",
    ] + SHAPE
    started = time.time()
    with open(f"{OUT}/{tag}.err", "w") as err:
        process = subprocess.Popen(command, stdout=err, stderr=err)
        try:
            code = process.wait(timeout=max(30.0, BUDGET - elapsed()))
        except subprocess.TimeoutExpired:
            process.kill()
            code = "timeout"
    took = time.time() - started
    DURATIONS.append(took)
    rows = []
    try:
        for line in open(out):
            row = json.loads(line)
            if "seat" not in row or "score" not in row:
                continue
            kept = {key: value for key, value in row.items() if len(json.dumps(value)) <= 60}
            for sample in row.get("trace") or []:
                if sample.get("turn") in MARKS:
                    for name, key in FIELDS:
                        kept[f"{name}@{sample['turn']}"] = sample.get(key)
            rows.append(kept)
    except (OSError, ValueError) as error:
        log("LABERR", tag, "rows", repr(error))
    if code != 0 or not rows:
        try:
            tail = open(f"{OUT}/{tag}.err").read()[-1500:]
        except OSError:
            tail = ""
        log("LABERR", tag, "exit", code, "secs", round(took), "stderr", json.dumps(tail))
    seat = seat_of(rows) if rows else {}
    log("LAB", json.dumps({"seed": seed, "arm": arm, "exit": code, "secs": round(took),
                           "seat": seat}, sort_keys=True))
    return rows


def seat_of(rows):
    """The measured seat's row: the one that is not a rival chair's."""
    return next((row for row in rows if row.get("kind") != "rival"), rows[0])


def worker():
    while True:
        try:
            seed, arm = TASKS.get_nowait()
        except queue.Empty:
            return
        typical = max(DURATIONS) if DURATIONS else 300.0
        if elapsed() + typical * 1.1 > BUDGET:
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
    listing = subprocess.run([BIN, "--list", "--live-genome", GENOME],
                             stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    log("LAB list:", listing.stderr.strip()[-600:])
    for line in listing.stdout.splitlines():
        if GENE in line:
            log("LAB gene row:", " ".join(line.split()))
    # The fires probe `tools/gene_fires.py` asks of a new gene: six default games.
    fires = subprocess.run(
        [BIN, "--games", "6", "--jobs", str(WORKERS), "--genes", GENE, "--start-seed", "99412040",
         "--out", f"{OUT}/fires.jsonl", "--quiet"],
        stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
    )
    log("LAB fires exit", fires.returncode, "after", round(elapsed()), "s", fires.stdout[-800:])
    analysis = subprocess.run(
        [BIN, "--analyze", f"{OUT}/fires.jsonl", "--json", f"{OUT}/fires.json"],
        stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
    )
    log("LAB fires analyze exit", analysis.returncode, analysis.stdout[-1500:])
    try:
        import base64
        import gzip
        blob = base64.b64encode(gzip.compress(open(f"{OUT}/fires.json", "rb").read())).decode()
        for at in range(0, len(blob), 4000):
            log(f"FIRES {at // 4000:04d} {blob[at:at + 4000]}")
        log("FIRES end", len(blob))
    except OSError as error:
        log("LABERR fires", repr(error))
    # Pairs in seed order, both arms of a seed back to back, so a cut run stays paired.
    for index in range(PAIRS):
        for arm in ARMS:
            TASKS.put((FIRST_SEED + index, arm))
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
        a_row, b_row = seat_of(on), seat_of(off)
        keys = ["win", "alive", "turn", "score", "score_share", "cities", "techs"]
        keys += [f"{name}@{mark}" for mark in MARKS for name, _ in FIELDS]
        for key in keys:
            a, b = a_row.get(key), b_row.get(key)
            if isinstance(a, bool):
                a, b = float(a), float(b) if isinstance(b, bool) else b
            if isinstance(a, (int, float)) and isinstance(b, (int, float)):
                summary[key].append((float(a), float(b)))
    for key, pairs in summary.items():
        n = len(pairs)
        mean_on = sum(a for a, _ in pairs) / n
        mean_off = sum(b for _, b in pairs) / n
        diffs = [a - b for a, b in pairs]
        mean = sum(diffs) / n
        sd = (sum((d - mean) ** 2 for d in diffs) / max(1, n - 1)) ** 0.5
        up = sum(1 for d in diffs if d > 0)
        down = sum(1 for d in diffs if d < 0)
        log(f"LABSUM {key}: pairs {n} on {mean_on:.3f} off {mean_off:.3f} "
            f"diff {mean:+.3f} se {sd / max(1, n) ** 0.5:.3f} up {up} down {down}")
    return 0


TASKS = queue.Queue()
RESULTS = {}
DURATIONS = []

if __name__ == "__main__":
    sys.exit(main())
