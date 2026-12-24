#!/usr/bin/env python3
"""Keep the finished games of Civilization VI a machine recorded, and replay them for the fit.

    host_runs.py keep [--from RUNS] [--to KEPT] [LANE ...]
    host_runs.py replay BIN OUT JOBS [--kept KEPT] [RUN ...]

A lane's run folders (RUNS/LANE/RUN, with `summary.json` and `events.jsonl`) are cleared within
days. `keep` copies every run that ended in a victory to KEPT/civvis-civ6-runs__LANE__RUN: its
summary and its events, gzipped. A game that was resumed (RUN, RUN-cont1, ...) is kept once,
under its last part's name, with the events of every part in order, so a replay reads the
whole game. Runs already kept are passed over, so it can be run as often as games finish.

`replay` plays every kept game through the engine's mirror (BIN is a build's `odds_export`,
`--features developer-tools`; `--replay RUN --every 5 --clock-growth 1.5`), JOBS at a time,
and appends one JSON line a game to OUT: what `fit.py --mirror OUT` reads. Games already in
OUT, or named in OUT.failed, are passed over, so a run that was stopped is taken up again.

The mirror's fit is then made again without touching the fit of the engine's own games:

    fit.py --played-record tools/victory_clock_fit/clock_model.json --mirror OUT --write
"""
import concurrent.futures
import gzip
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import threading

RUNS = os.path.join("~", "civvis-civ6-runs")
KEPT = os.path.join("~", "civvis-score-tools", "clock-fit-runs")
LANES = ["control", "firaxis-selfplay"]


def parts_of(root, run):
    """The event files of a game that ended in `run`, first part first."""
    base = re.sub(r"-cont\d+$", "", run)
    last = int(run[len(base) + len("-cont"):]) if run != base else 0
    names = [base] + [f"{base}-cont{k}" for k in range(1, last + 1)]
    files = [os.path.join(root, name, "events.jsonl") for name in names]
    return [path for path in files if os.path.isfile(path) and os.path.getsize(path)]


def keep(runs, kept, lanes, log=print):
    """Copy every finished game of `lanes` not kept yet; returns the names added."""
    added = []
    for lane in lanes:
        root = os.path.join(runs, lane)
        if not os.path.isdir(root):
            continue
        for run in sorted(os.listdir(root)):
            folder = os.path.join(root, run)
            summary = os.path.join(folder, "summary.json")
            if not os.path.isfile(summary):
                continue
            try:
                with open(summary) as handle:
                    told = json.load(handle)
            except ValueError:
                continue
            if (told.get("outcome") or {}).get("kind") != "victory":
                continue
            name = f"civvis-civ6-runs__{lane}__{run}"
            out = os.path.join(kept, name)
            files = parts_of(root, run)
            # The last part is the one that saw the game end: without it there is no game.
            if os.path.exists(out) or not files or os.path.dirname(files[-1]) != folder:
                continue
            shutil.rmtree(out + ".part", ignore_errors=True)
            os.makedirs(out + ".part")
            shutil.copy(summary, os.path.join(out + ".part", "summary.json"))
            with gzip.open(os.path.join(out + ".part", "events.jsonl.gz"), "wb", compresslevel=6) as packed:
                for path in files:
                    with open(path, "rb") as handle:
                        shutil.copyfileobj(handle, packed, 1 << 20)
                    packed.write(b"\n")
            with open(os.path.join(out + ".part", "parts.txt"), "w") as handle:
                handle.write("".join(os.path.relpath(path, runs) + "\n" for path in files))
            os.rename(out + ".part", out)
            added.append(name)
            log(f"kept {lane} {run} ({len(files)} part{'s' if len(files) > 1 else ''})")
    return added


def pending(kept, out, only=()):
    """The kept games `out` has no line for yet and none failed on."""
    done = set()
    if os.path.exists(out):
        with open(out) as handle:
            done.update(json.loads(line)["run"] for line in handle if line.strip())
    if os.path.exists(out + ".failed"):
        with open(out + ".failed") as handle:
            done.update(line.strip() for line in handle)
    return [name for name in sorted(os.listdir(kept))
            if os.path.isfile(os.path.join(kept, name, "summary.json")) and name not in done
            and (not only or name in only)]


def replay(binary, kept, out, jobs, only=(), log=print):
    """Replay every pending game, `jobs` at a time; returns how many lines were added."""
    lock = threading.Lock()
    added = []

    def one(name):
        folder = os.path.join(kept, name)
        with tempfile.TemporaryDirectory(prefix="clock-host.") as scratch:
            work = os.path.join(scratch, name)
            os.makedirs(work)
            shutil.copy(os.path.join(folder, "summary.json"), work)
            packed = os.path.join(folder, "events.jsonl.gz")
            if os.path.exists(packed):
                with gzip.open(packed, "rb") as source, open(os.path.join(work, "events.jsonl"), "wb") as target:
                    shutil.copyfileobj(source, target, 1 << 20)
            else:
                shutil.copy(os.path.join(folder, "events.jsonl"), work)
            got = subprocess.run([binary, "--replay", work, "--every", "5", "--clock-growth", "1.5"],
                                 capture_output=True, text=True)
        line = got.stdout.strip()
        with lock:
            if got.returncode == 0 and line:
                with open(out, "a") as handle:
                    handle.write(line + "\n")
                added.append(name)
            else:
                with open(out + ".failed", "a") as handle:
                    handle.write(name + "\n")
                with open(out + ".err", "a") as handle:
                    handle.write(f"== {name}\n{got.stderr[-600:]}\n")
            log(f"{name}: {'replayed' if got.returncode == 0 and line else 'failed'}")

    with concurrent.futures.ThreadPoolExecutor(jobs) as pool:
        list(pool.map(one, pending(kept, out, only)))
    return len(added)


def taken(args, flag, default):
    """An option's value, taken out of `args`."""
    if flag not in args:
        return os.path.expanduser(default)
    at = args.index(flag)
    value = args[at + 1]
    del args[at:at + 2]
    return os.path.expanduser(value)


def main():
    args = sys.argv[1:]
    if not args or args[0] not in ("keep", "replay"):
        raise SystemExit(__doc__)
    if args[0] == "keep":
        runs, kept = taken(args, "--from", RUNS), taken(args, "--to", KEPT)
        os.makedirs(kept, exist_ok=True)
        print(f"{len(keep(runs, kept, args[1:] or LANES))} games added")
        return
    kept = taken(args, "--kept", KEPT)
    if len(args) < 4:
        raise SystemExit(__doc__)
    added = replay(args[1], kept, args[2], int(args[3]), set(args[4:]))
    print(f"{added} games replayed")


if __name__ == "__main__":
    main()
