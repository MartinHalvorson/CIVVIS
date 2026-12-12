#!/usr/bin/env python3
"""Explain completed games per hour for finished continuous tournament batches.

    python3 tools/gene_batch_throughput.py publications/earlier publications/later

Pass publication directories in the desired order. Use the scheduler state and
rows from a completed goal or a sealed deadline. Keep the raw rows too if the
scheduler dropped a trailing record or blank lines. A deadline supplies a digest
to verify. For a completed goal the digest only identifies the rows read here.
Add --json for the per-mask and worker breakdown. The four ratios multiply
to the observed change in throughput. They describe the work that finished,
including the effect of startup and shared
hardware on effective cores. Opponents, strategies and revisions can all vary.
Use speed_ab.py --workload tournament to isolate a code change on the same seeds.
"""
from __future__ import annotations

import argparse
from collections import defaultdict
from datetime import datetime
import hashlib
import json
import math
from pathlib import Path
import sys

if __package__:
    from . import gene_replay_pairs as pairs, gene_replay_plan as plan
else:
    import gene_replay_pairs as pairs
    import gene_replay_plan as plan


def timestamp(value):
    at = datetime.fromisoformat(value.replace("Z", "+00:00"))
    pairs.require(at.tzinfo is not None, "missing time zone")
    return at


def clock(value):
    return type(value) in (int, float) and math.isfinite(value) and value > 0


def ledger(root, name):
    path = (root / name).resolve()
    pairs.require(path.is_relative_to(root), "rows outside publication")
    return path


def row_hash(path):
    digest = hashlib.sha256()
    with path.open("rb") as frozen:
        for chunk in iter(lambda: frozen.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def verify_rows(root, seal, path):
    """The scheduler hashes the raw ledger before dropping a partial final game."""
    expected = seal["raw_rows_sha256"]
    dropped = seal["dropped_trailing_records"]
    pairs.require(pairs.integer(dropped), "invalid dropped record count")
    digest = row_hash(path)
    if dropped or digest != expected:
        # snapshot_complete_prefix also omits blank lines. Check the original
        # bytes and match each retained record, without loading a second copy.
        full = hashlib.sha256()
        extra = 0
        with ledger(root, seal["raw_rows"]).open("rb") as raw, path.open("rb") as frozen:
            for line in raw:
                full.update(line)
                if not line.strip():
                    continue
                kept = frozen.readline()
                if kept:
                    pairs.require(kept == line and kept.endswith(b"\n"), "changed frozen record")
                else:
                    extra += 1
            pairs.require(not frozen.readline() and extra == dropped and full.hexdigest() == expected,
                          "frozen rows differ from deadline")
    return digest


def boundary(root, batch):
    """A whole batch may be handed off before analysis marks it frozen."""
    n = batch["complete_games"]
    pairs.require(pairs.integer(n) and n > 0 and n == batch["goal_completed_games"],
                  "expected the final scheduler game count")
    path = ledger(root, batch["rows"])
    seal = batch.get("deadline")
    if seal is not None and seal.get("cutoff_at") is not None:
        pairs.require(n == seal["actual_completed_games"] and batch["rows"] == seal["frozen_rows"],
                      "expected frozen rows and the final deadline game count")
        return path, seal["cutoff_at"], verify_rows(root, seal, path), seal["dropped_trailing_records"]
    # The last game can finish after a future cut was requested. Do not
    # mistake incomplete cutoff metadata for an ordinary goal.
    if seal is not None:
        pairs.require(not any(k in seal for k in ("raw_rows_sha256", "actual_completed_games",
                                                "dropped_trailing_records", "frozen_rows"))
                      and timestamp(batch["completed_at"]) <= timestamp(seal["deadline_at"]),
                      "incomplete deadline cutoff")
    status = batch["last_status"]
    pairs.require(batch.get("completed_at") and "raw_rows" not in batch
                  and path.name != "rows-deadline-cutoff.jsonl"
                  and all(q.get("returncode") is not None for q in batch["reservations"])
                  and status["header_records"] == len(batch["reservations"])
                  and status["complete_games"] == n and status["complete_seats"] == batch["complete_seats"],
                  "expected a completed goal with no active reservations")
    return path, batch["completed_at"], row_hash(path), None


def summary(games):
    n = len(games)
    cpu = math.fsum(g[0] for g in games)
    turns = sum(g[1] for g in games)
    units = sum(g[2] for g in games)
    pairs.require(n and units > 0, "no completed games or unit turns")
    return dict(games=n, cpu_seconds=cpu, turns=turns, unit_turns=units,
                cpu_per_game=cpu / n, turns_per_game=turns / n,
                unit_turns_per_turn=units / turns, cpu_ms_per_unit_turn=1000 * cpu / units)


def analyze(directory, *, include_legacy_counter=False):
    """One CPU reading per game, one unit-turn count per seat."""
    root = directory.resolve()
    batch = json.loads((root / "scheduler-state.json").read_bytes())["current"]
    n = batch["complete_games"]
    path, end, digest, dropped = boundary(root, batch)
    duration = (timestamp(end) - timestamp(batch["created_at"])).total_seconds()
    pairs.require(duration > 0, "invalid batch times")
    reservations = {x["seed_first"]: x for x in batch["reservations"]}
    pairs.require(len(reservations) == len(batch["reservations"]), "duplicate reservation")
    source = batch["source"]
    mask = batch.get("victory_mask", "")
    rotation = mask.removeprefix("cycle:").split(",") if mask else ["none"]
    pairs.require((mask == "" or mask.startswith("cycle:")) and all(rotation), "invalid victory rotation")

    settings = None
    seen = set()
    by_mask = defaultdict(list)
    by_worker = {}
    games = []
    extra = 0
    for header, rows in plan.workers([path]):
        start = header["start_seed"]
        if rows is None:
            fingerprint = pairs.worker(header)
            if settings is None:
                settings = fingerprint
            pairs.require(fingerprint == settings, "inconsistent worker settings")
            b = header["build"]
            pairs.require(b["binary_sha256"] == source["binary_sha256"]
                          and b["commit"] == source["commit"] and b["dirty"] is False,
                          "worker build differs from source or is dirty")
            pairs.require(header["victory_mask"] == mask and not header["rivals"]
                          and not header["difficulty_rotate"]
                          and pairs.integer(header["turns"]) and header["turns"] > 0,
                          "expected one difficulty and an all-seat tournament with the recorded mask")
            pairs.require(start in reservations and all(
                header["batch"][k] == reservations[start][k]
                for k in ("seed_last", "target_games", "target_seats")), "wrong reservation")
            by_worker[start] = []
            continue

        first = rows[0]
        seed, turn = first["seed"], first["turn"]
        pairs.require(seed not in seen, f"duplicate game {seed}")
        seen.add(seed)
        # Older binaries sometimes recorded the next turn on a final-round
        # win. Preserve the reported count and explicitly disclose each case.
        if include_legacy_counter and pairs.integer(turn) and turn == header["turns"] + 1:
            header = dict(header, turns=turn)
            extra += 1
        pairs.seats(header, first["game"], rows)
        tag = rotation[seed % len(rotation)]
        off = [] if tag == "none" else tag.split("+")
        allowed = header["victories"].split(",")
        pairs.require(first.get("victories_off", []) == off and first["victory"] not in off
                      and all(v in allowed for v in off)
                      and (first["winner"] is None or first["victory"] in allowed)
                      and first["difficulty"] == header["difficulty"], f"wrong rules on {seed}")
        cpu = first["cpu_secs"]
        pairs.require(all(clock(r["cpu_secs"]) and r["cpu_secs"] == cpu
                          and pairs.integer(r["unit_turns"]) for r in rows),
                      f"invalid CPU or unit-turn counts on {seed}")
        observation = cpu, turn, sum(r["unit_turns"] for r in rows)
        games.append(observation)
        by_mask[tag].append(observation)
        by_worker[start].append(observation)

    pairs.require(reservations.keys() == by_worker.keys(), "missing worker")
    lobby = json.loads(settings)
    players = lobby["players"]
    pairs.require(len(games) == n and n * players == batch["complete_seats"]
                  and (dropped is None or dropped <= players),
                  "rows differ from sealed totals")
    profile = {key: lobby[key] for key in
               ("players", "city_states", "turns", "speed", "map", "width", "height",
                "difficulty", "barbarian_difficulty", "player_contract", "randomize_civs",
                "victories", "victory_mask", "target_mix")}
    total = summary(games)
    return dict(batch=batch["id"], commit=source["commit"], binary=source["binary_sha256"],
                boundary="goal" if dropped is None else "deadline",
                start=batch["created_at"], cutoff=end, elapsed_seconds=duration,
                frozen_sha256=digest, profile=profile, total=total, games_per_hour=3600 * n / duration,
                effective_cores=total["cpu_seconds"] / duration, legacy_counters=extra,
                masks={k: summary(v) for k, v in by_mask.items()},
                workers={str(k): summary(v) if v else None for k, v in by_worker.items()})


def factors(before, after):
    """Return multipliers. A larger value in any column increases games per hour."""
    pairs.require(before["profile"] == after["profile"], "cannot compare different lobbies")
    left, right = before["total"], after["total"]
    return dict(cores=after["effective_cores"] / before["effective_cores"],
                length=left["turns_per_game"] / right["turns_per_game"],
                units=left["unit_turns_per_turn"] / right["unit_turns_per_turn"],
                cost=left["cpu_ms_per_unit_turn"] / right["cpu_ms_per_unit_turn"])


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("publications", nargs="+", type=Path)
    parser.add_argument("--json", action="store_true")
    parser.add_argument("--include-legacy-counter", action="store_true",
                        help="include and count older reports one turn past the cap, without adjusting them")
    args = parser.parse_args(argv)
    try:
        runs = [analyze(folder, include_legacy_counter=args.include_legacy_counter)
                for folder in args.publications]
        pairs.require(len({run["batch"] for run in runs}) == len(runs), "duplicate batch")
        for prev, run in zip(runs, runs[1:]):
            run["factors_from_previous"] = factors(prev, run)
    except (OSError, ValueError, TypeError, KeyError, AttributeError, IndexError, OverflowError) as error:
        parser.error(str(error))
    if args.json:
        print(json.dumps(runs, indent=2, sort_keys=True, allow_nan=False))
        return
    print("Batch                  Games  Games/h   Cores  CPU s/game  Turns/game  Units/turn  CPU ms/unit-turn")
    for run in runs:
        t = run["total"]
        print(f"{run['batch']:<22} {t['games']:5d} {run['games_per_hour']:8.1f} "
              f"{run['effective_cores']:7.2f} {t['cpu_per_game']:11.3f} {t['turns_per_game']:11.1f} "
              f"{t['unit_turns_per_turn']:11.1f} {t['cpu_ms_per_unit_turn']:17.4f}")
        if run["boundary"] == "goal":
            print("  Completed goal. Row digest computed locally without a deadline checksum.")
        if run["legacy_counters"]:
            print(f"  Reported turn counts one above the limit included in totals  {run['legacy_counters']}")
        if "factors_from_previous" in run:
            f = run["factors_from_previous"]
            print(f"  Throughput vs previous  {math.prod(f.values()):.4f}x = "
                  + " * ".join(f"{name} {number:.4f}" for name, number in f.items()))


if __name__ == "__main__":
    sys.exit(main())
