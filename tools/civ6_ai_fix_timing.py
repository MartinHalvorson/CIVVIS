#!/usr/bin/env python3
"""Which CIVVIS AI fix priorities did Civ VI keep? Read finished strength tests.

    python3 tools/civ6_ai_fix_timing.py native/firaxis-selfplay-... [more folders]
    python3 tools/civ6_ai_fix_timing.py --runs runs --json native/firaxis-selfplay-...

Each named folder holds AI_Victories.csv and Player_Stats.csv copied from
that game. Its basename selects the matching events.jsonl under --runs.
Use complete six-player Gathering Storm bench games at Online speed.
An eliminated player contributes no further samples. Stop comparing at
the last turn seen by all three recorders. At turn T, the latest completed
plan is the one each rival saved during T-1.

Following and Stopped are changes, not a vote each turn. Count half-open
intervals, including the start, excluding the stop. A priority still on at
the end has no measured lifetime. The time until the same priority returns
is a separate observation. A build can deliberately stack more than two
priorities. Counts describe what was active, without estimating win rates.
"""

from __future__ import annotations

import argparse
import csv
import json
import re
from collections import Counter, defaultdict
from dataclasses import dataclass, field
from pathlib import Path

from civ6_ai_fix_bench import RUNS, read_game
from civ6_control.rivals.priorities import PRIORITIES

# Empirical hypothesis for Online, checked against the native GUARD trace.
# This is a measurement only. No decision in the Workshop uses this value.
HOLD = 20


def require(ok, message):
    if not ok:
        raise ValueError(message)


def native_rows(path, header):
    with path.open(encoding="utf-8-sig", newline="") as stream:
        rows = csv.reader(stream, skipinitialspace=True, strict=True)
        fields = next(rows, [])
        require(fields[:len(header)] == header, f"unexpected {path.name} header")
        last = 0
        for row in rows:
            if not row:
                continue
            require(len(row) == len(fields) and row[0].isdigit(), f"incomplete {path.name} row")
            turn = int(row[0])
            require(turn >= last, f"{path.name} goes back in time")
            last = turn
            yield turn, [word.strip() for word in row[1:]]


def events_for(path):
    """Reject concatenated sessions and duplicate turns before the bench indexes by turn."""
    seat = auto = None
    outcome = False
    turn = 0
    with path.open(encoding="utf-8") as stream:
        for line in stream:
            row = json.loads(line)
            kind = row["kind"]
            if kind not in ("seat", "autoplay", "turn", "victory", "autoplay_end"):
                continue
            require(row["run"] == path.parent.name, "event belongs to another game")
            if kind == "victory":
                require(not outcome, "multiple recorded victories")
                outcome = True
            if kind == "seat":
                require(seat is None, "multiple seated games")
                seat = row
            if kind == "autoplay":
                require(auto is None, "multiple autoplay sessions")
                auto = row
            if kind == "turn" and row.get("self_play") is True:
                require(not outcome, "turn after recorded victory")
                turn += 1
                require(row["turn"] == turn, "need consecutive turns starting at 1")
                ids = [player["player"] for player in row["majors"]]
                require(len(set(ids)) == len(ids) and set(ids) <= set(range(6)), "invalid major IDs")
    require(seat and auto and turn >= 2, "missing complete self-play events")
    require(seat["players"] == 6 and seat["ruleset"] == "RULESET_EXPANSION_2"
            and seat["speed"] == "GAMESPEED_ONLINE", "expected six-player Gathering Storm at Online speed")
    game = read_game(path)
    require(game and game["winner"] is not None, "need an AI fix game with a recorded winner")
    require(not game["problem"], game["problem"])
    require(len(game["turns"]) == turn, "turn count changed while reading")
    # A trial can face stock or the published mod. With no trial, fix is Steam.
    players = {}
    for key, seats, trial, build in (
        ("fix", game["seats"], auto.get("ai_fix_trial"), game["build"]),
        ("fix_rest", game["rest"], False, auto.get("ai_fix_rest_build")),
    ):
        for i in seats:
            require(1 <= i <= 5 and i not in players, "invalid or overlapping deals")
            require(key != "fix_rest" or auto.get("ai_fix_trial"), "published comparison without a trial")
            require(re.fullmatch("[a-f0-9]{12}", build or ""), "missing build stamp")
            players[i] = (key, "CIVTRY_" if trial else "CIVVIS_", build)
    require(players, "no modded seats")
    return game["turns"], players


def coverage(folder, turns):
    first = []
    end = 0
    for end, row in native_rows(folder / "Player_Stats.csv", ["Game Turn", "Player", "Num Cities"]):
        if end == 1 and len(first) < 6:
            first.append(row[0])
    require(first == [turns[1][i]["civ"] for i in range(6)], "different starting civilizations")
    # A victory can fall between the final full turn and either logger flushing.
    require(abs(end - len(turns)) <= 2, "end turns disagree")
    return end


def priority_name(key, trial):
    # A private trial can introduce priorities before this checkout knows
    # them. Keep those visible. The separate lever screen is a different test.
    if key in PRIORITIES:
        return True
    return trial and not key.startswith("LEVER_") and re.fullmatch("[A-Z][A-Z0-9_]*", key) is not None


def changes(folder, players, end):
    by_seat = defaultdict(lambda: defaultdict(list))
    turn = 0
    for turn, (who, name, status) in native_rows(
            folder / "AI_Victories.csv", ["Game Turn", "Player", "Strategy", "Status"]):
        if not name.startswith(("CIVVIS_", "CIVTRY_")):
            continue
        seat = int(who)
        require(seat in players and name.startswith(players[seat][1]), "native strategy on wrong seat or build")
        key = name.removeprefix(players[seat][1])
        valid = priority_name(key, players[seat][1] == "CIVTRY_")
        require(1 <= turn <= end and valid and status in ("Following", "Stopped"),
                "unexpected strategy, status or turn")
        by_seat[seat][turn].append((key, status == "Following"))
    for seat in players:
        require(1 in by_seat[seat], f"no opening priorities for seat {seat}")
    # Strategy changes can stop before the stats file does. Never extend
    # the last observed choice to a later turn just because it did not stop.
    return by_seat, min(turn, end)


def guard_request(row, field, turn, trial):
    """The turn event is written before the opponents move. Read T's choice at T+1."""
    memory = (row.get(field) or "").split("|")
    require(len(memory) == 4 and all(x.isalpha() for x in memory[:2])
            and all(x.isdigit() for x in memory[2:]), "invalid AI fix memory")
    # Newer trial logs have the exact job/support too. Old logs have guardUntil
    # in Standard turns. Age is zero at T1 and advances by two on Online speed.
    job = row.get(field + "_job")
    if job is not None:
        name, support = job.split("/")
        require(priority_name(name, trial) and (support == "-" or priority_name(support, trial)),
                "unknown requested priority")
        return support == "GUARD", support
    return 2 * (turn - 1) < int(memory[3]), None


@dataclass
class Timing:
    games: int = 0
    seats: int = 0
    samples: int = 0
    explicit: int = 0
    requested: int = 0
    missed: int = 0
    outside: int = 0
    disagreement: int = 0
    over_two: int = 0
    guard_expand: int = 0
    held: Counter = field(default_factory=Counter)
    gaps: Counter = field(default_factory=Counter)
    open_at_end: int = 0
    asked: Counter = field(default_factory=Counter)
    missing: Counter = field(default_factory=Counter)
    active: Counter = field(default_factory=Counter)
    unfamiliar: set = field(default_factory=set)

    def measure(self, turns, seat, key, timeline, end, trial):
        self.seats += 1
        starts, stops = {}, {}
        predicted, unlocked = False, 1
        for turn in range(1, end + 1):
            for strategy, on in timeline.get(turn, ()):
                require(on != (strategy in starts), f"unpaired transition at turn {turn}, seat {seat}")
                if strategy not in PRIORITIES:
                    self.unfamiliar.add(strategy)
                if on:
                    if strategy in stops:
                        self.gaps[turn - stops.pop(strategy)] += 1
                    starts[strategy] = turn
                else:
                    self.held[turn - starts.pop(strategy)] += 1
                    stops[strategy] = turn
            # Never fill a missing tail from either recorder.
            row = turns.get(turn + 1, {}).get(seat)
            if row is None:
                continue
            self.active.update(starts.keys())
            want, support = guard_request(row, key, turn, trial)
            if support is not None:
                self.explicit += 1
                if support != "-":
                    self.asked[support] += 1
                    self.missing[support] += support not in starts
            if predicted != want and turn >= unlocked:
                predicted, unlocked = want, turn + HOLD
            active = "GUARD" in starts
            self.samples += 1
            self.requested += want
            self.missed += want and not active
            self.outside += active and not want
            self.disagreement += active != predicted
            self.over_two += len(starts) > 2
            self.guard_expand += active and "EXPAND" in starts
        self.open_at_end += len(starts)

    def summary(self):
        def durations(hist):
            return {"count": sum(hist.values()), "minimum": min(hist, default=None), "at_20": hist[HOLD]}

        return {"games": self.games, "seats": self.seats, "seat_turns": self.samples,
                "explicit_jobs": self.explicit, "inferred_from_memory": self.samples - self.explicit,
                "completed": durations(self.held), "open_at_end": self.open_at_end,
                "reactivations": durations(self.gaps), "over_two": self.over_two,
                "guard_and_expand": self.guard_expand, "guard_requested": self.requested,
                "guard_missing": self.missed, "guard_outside_request": self.outside,
                "active_turns": dict(sorted(self.active.items())), "new_trial_priorities": sorted(self.unfamiliar),
                "model_hold_turns": HOLD, "guard_model_mismatches": self.disagreement,
                "reported_support": {key: {"requests": n, "missing": self.missing[key]}
                                     for key, n in sorted(self.asked.items())}}


def report(folders, runs):
    totals = defaultdict(Timing)
    seen = set()
    for folder in folders:
        require(folder.name not in seen, "same run supplied twice")
        seen.add(folder.name)
        try:
            turns, players = events_for(runs / folder.name / "events.jsonl")
            end = coverage(folder, turns)
            timeline, end = changes(folder, players, end)
            for build in {item[2] for item in players.values()}:
                totals[build].games += 1
            for seat, (key, prefix, build) in players.items():
                totals[build].measure(turns, seat, key, timeline[seat], end, prefix == "CIVTRY_")
        except (OSError, csv.Error, ValueError, KeyError, TypeError, AttributeError) as exc:
            raise ValueError(f"{folder.name}: {exc}") from exc
    return {build: result.summary() for build, result in sorted(totals.items())}


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("folders", type=Path, nargs="+")
    parser.add_argument("--runs", type=Path, default=RUNS)
    parser.add_argument("--json", action="store_true")
    args = parser.parse_args(argv)
    try:
        data = report(args.folders, args.runs)
    except ValueError as exc:
        parser.error(str(exc))
    if args.json:
        print(json.dumps(data, indent=2))
        return
    for build, row in data.items():
        print(f"{build}   {row['games']} games, {row['seats']} seats, {row['seat_turns']} paired turns")
        for key in ("completed", "reactivations"):
            span = row[key]
            print(f"  {key}  {span['count']}, minimum {span['minimum']}, exactly 20 turns {span['at_20']}")
        print(f"  Still active at end {row['open_at_end']}, over two priorities {row['over_two']} turns")
        print(f"  GUARD requested {row['guard_requested']}, missing {row['guard_missing']}, "
              f"active outside request {row['guard_outside_request']}, alongside EXPAND {row['guard_and_expand']}")
        print(f"  GUARD model mismatches {row['guard_model_mismatches']} at {HOLD} turns on and off, "
              f"{row['inferred_from_memory']} turns inferred from memory")
        for name in row["new_trial_priorities"]:
            print(f"  Trial addition {name} active for {row['active_turns'].get(name, 0)} paired turns")
        for key, counts in row["reported_support"].items():
            print(f"  {key} missing on {counts['missing']} of {counts['requests']} explicit requests")


if __name__ == "__main__":
    main()
