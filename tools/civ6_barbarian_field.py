#!/usr/bin/env python3
"""What the Barbarians of live Civilization VI games know and how hard they press.

The Barbarians' technology is not theirs: `BARBARIAN_TECH_PERCENT`
(`Base/Assets/Gameplay/Data/GlobalParameters.xml`, Value 50) hands them a
technology once that share of the major civilizations knows it. On a Deity
table five of the six majors are the game's own AI, so the Barbarians our
seat meets fight with the AI field's technology, not ours. This tool reads
live runs (`runs/<tag>/events.jsonl[.gz]` of the `ledger` branch, or the
control directory on a seat) and prints three things:

* **the rule** -- every Barbarian military unit, at its first sighting, with
  how many majors knew its prerequisite technology. Counted only on turns when
  our seat had met every rival, so every major's technologies are on the row
  (`rivals[].tech_names`). Beside it, the share the rule the simulator carried
  until 2026-12-13 admits: the first half, in research order, of the leading
  major's technology count.
* **the field clock** -- per technology, the first Online-equivalent turn on
  which half of the rival majors on the rows knew it (pooled over every met
  rival of every run; a turn counts from 10 samples). In a five-AI field the
  Barbarians learn a technology when the third AI does, which in the median
  game is when half of the AIs know it. `--rust` prints it as the table
  `src/game/barbarians/deity_field.rs` carries.
* **the pressure** -- by turn bucket: Barbarian blows on our units and our
  units killed, their strikes on our cities and districts, and the new
  Barbarian units that came into sight, a game.

Usage::

    python3 tools/civ6_barbarian_field.py RUN_DIR [RUN_DIR ...]
    python3 tools/civ6_barbarian_field.py RUN_DIR ... --table     # the engine's table
    python3 tools/civ6_barbarian_field.py RUN_DIR ... --json out.json

Read only. Runs are not filtered here: pass the runs of one difficulty.
"""

from __future__ import annotations

import argparse
import gzip
import json
import statistics
import sys
from pathlib import Path
from typing import Any, Iterable, Iterator

sys.path.insert(0, str(Path(__file__).resolve().parent))

import civ6_edge_ledger as edge  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
TECHS = ROOT / "data" / "techs.json"

#: Shipped `BARBARIAN_TECH_PERCENT` (GlobalParameters.xml, Value="50").
BARBARIAN_TECH_PERCENT = 50
#: The share of the rival majors on the rows that must know a technology for
#: the field clock to read it as known: the median rival.
FIELD_SHARE = 0.5
#: A turn's pooled rival rows count from this many.
FIELD_MIN_SAMPLES = 10
#: Turn buckets of the pressure table, Online-equivalent, upper bound excluded.
BUCKETS = ((0, 25), (25, 50), (50, 75), (75, 100), (100, 150), (150, 10_000))
#: Civilization VI spells one technology with its article (`civ6_tech_name`).
TECH_ALIASES = {"the_wheel": "wheel"}


def tech_key(civ6_name: Any) -> str | None:
    """`TECH_THE_WHEEL` as the ruleset's `wheel`."""
    if not isinstance(civ6_name, str) or not civ6_name.startswith("TECH_"):
        return None
    key = civ6_name[len("TECH_"):].lower()
    return TECH_ALIASES.get(key, key)


def research_order(techs: dict[str, dict[str, Any]]) -> list[str]:
    """The tree as research walks it: era, then cost, then name. The order
    `Game::barbarian_tribe_pool` ranked by under the old rule."""
    return [name for name, _ in sorted(techs.items(), key=lambda row: (row[1]["era"], row[1]["cost"], row[0]))]


def bucket_of(turn: float) -> int:
    for index, (low, high) in enumerate(BUCKETS):
        if low <= turn < high:
            return index
    return len(BUCKETS) - 1


def open_events(run: Path) -> Iterator[bytes]:
    """The run's event log, plain or gzipped."""
    plain, packed = run / "events.jsonl", run / "events.jsonl.gz"
    if plain.is_file():
        with plain.open("rb") as handle:
            yield from handle
    elif packed.is_file():
        with gzip.open(packed, "rb") as handle:
            yield from handle


def read_run(run: Path, book: edge.UnitBook, techs: dict[str, dict[str, Any]]) -> dict[str, Any]:
    """One run: its sightings, its rivals' technologies by turn, its blows."""
    rank = {name: index + 1 for index, name in enumerate(research_order(techs))}
    cost = 0
    seen: set[int] = set()
    out: dict[str, Any] = {
        "run": run.name, "last_turn": 0, "sightings": [], "field": {},
        "blows": [], "city_hits": [], "unmapped_techs": set(), "speed": None,
    }

    def online(turn: int) -> float:
        return edge.online_turn(turn, cost) if cost else float(turn)

    for line in open_events(run):
        if b'"kind": "seat"' in line and len(line) < 20000 and not cost:
            try:
                event = json.loads(line)
            except ValueError:
                continue
            if event.get("kind") == "seat":
                out["speed"] = event.get("speed")
                cost = edge.SPEED_COST_PERCENT.get(str(event.get("speed") or ""), 0)
            continue
        if b'"kind": "combat"' in line and len(line) < 20000:
            try:
                event = json.loads(line)
            except ValueError:
                continue
            attacker, defender = event.get("attacker") or {}, event.get("defender") or {}
            if (event.get("kind") == "combat" and event.get("against_us")
                    and attacker.get("player") == edge.BARBARIAN_PLAYER):
                row = (online(int(event.get("turn") or 0)), bool(event.get("defender_killed")))
                (out["blows"] if defender.get("type") == "unit" else out["city_hits"]).append(row)
            continue
        if b'"kind": "state"' not in line:
            continue
        try:
            state = json.loads(line)
        except ValueError:
            continue
        if state.get("kind") != "state":
            continue
        turn = int(state.get("turn") or 0)
        out["last_turn"] = max(out["last_turn"], turn)
        majors: list[set[str]] = []
        for names in [state.get("techs")] + [rival.get("tech_names") for rival in state.get("rivals") or []]:
            known = set()
            for name in names or []:
                key = tech_key(name)
                if key in techs:
                    known.add(key)
                elif key is not None:
                    out["unmapped_techs"].add(name)
            majors.append(known)
        rivals = majors[1:]
        out["field"][turn] = {"online": online(turn), "rivals": [sorted(known) for known in rivals]}
        knowers: dict[str, int] = {}
        for known in majors:
            for key in known:
                knowers[key] = knowers.get(key, 0) + 1
        leader = max((len(known) for known in majors), default=0)
        for hostile in state.get("hostiles") or []:
            if hostile.get("player") != edge.BARBARIAN_PLAYER or hostile.get("id") in seen:
                continue
            seen.add(hostile.get("id"))
            unit = book.key(hostile.get("type"))
            spec = book.spec(unit)
            if spec.get("class") != "military":
                continue
            tech = spec.get("tech")
            out["sightings"].append({
                "turn": turn, "online": online(turn), "unit": unit, "tech": tech,
                "rank": rank.get(tech, 0) if tech else 0,
                "knowers": knowers.get(tech, 0) if tech else len(majors),
                "majors_read": len(majors), "leader_techs": leader,
            })
    out["unmapped_techs"] = sorted(out["unmapped_techs"])
    return out


def rule_check(runs: Iterable[dict[str, Any]], players: int) -> dict[str, Any]:
    """Sightings with a prerequisite technology, on rows that read every major."""
    rows = [row for run in runs for row in run["sightings"]
            if row["tech"] and row["majors_read"] == players]
    need = -(-players * BARBARIAN_TECH_PERCENT // 100)
    return {
        "sightings": len(rows),
        "players": players,
        "by_knowers": {k: sum(1 for row in rows if row["knowers"] >= k) for k in range(1, players + 1)},
        "half_of_majors": sum(1 for row in rows if row["knowers"] >= need),
        "half_of_majors_needs": need,
        "half_of_leader_count": sum(1 for row in rows if row["rank"] <= row["leader_techs"] * 50 // 100),
    }


def field_clock(runs: Iterable[dict[str, Any]], techs: dict[str, dict[str, Any]],
                horizon: float | None = None) -> dict[str, Any]:
    """Per technology, the first Online turn half the pooled rival rows know it.

    `horizon` stops the reading at a turn: past the median game's last turn
    the rows left are the slow games', which would date the late technologies
    by the tables that fell behind. A technology is never read before one it
    requires."""
    samples: dict[int, int] = {}
    know: dict[int, dict[str, int]] = {}
    counts: dict[int, list[int]] = {}
    for run in runs:
        for row in run["field"].values():
            turn = int(row["online"])
            for known in row["rivals"]:
                samples[turn] = samples.get(turn, 0) + 1
                counts.setdefault(turn, []).append(len(known))
                bucket = know.setdefault(turn, {})
                for key in known:
                    bucket[key] = bucket.get(key, 0) + 1
    turns = [turn for turn in sorted(samples)
             if samples[turn] >= FIELD_MIN_SAMPLES and (horizon is None or turn <= horizon)]
    clock: dict[str, int | None] = {}
    for name in research_order(techs):
        clock[name] = next(
            (turn for turn in turns if know[turn].get(name, 0) >= FIELD_SHARE * samples[turn]), None)
    changed = True
    while changed:
        changed = False
        for name, turn in clock.items():
            if turn is None:
                continue
            needed = [clock.get(req) for req in techs[name].get("requires", [])]
            floor = None if any(req is None for req in needed) else max(needed + [turn])
            if floor != turn:
                clock[name] = floor
                changed = True
    return {
        "clock": clock,
        "horizon": horizon,
        "samples": {turn: samples[turn] for turn in sorted(samples)},
        "median_techs": {turn: statistics.median(counts[turn]) for turn in sorted(counts)},
    }


def pressure(runs: list[dict[str, Any]]) -> list[dict[str, Any]]:
    """Per turn bucket and game still running: blows, deaths, city strikes, new units seen."""
    table = []
    for index, (low, high) in enumerate(BUCKETS):
        games = sum(1 for run in runs if run["last_turn"] >= low)
        row = {"from": low, "to": high, "games": games, "blows": 0, "killed": 0, "city_hits": 0,
               "seen": 0, "strength": []}
        for run in runs:
            for turn, killed in run["blows"]:
                if bucket_of(turn) == index:
                    row["blows"] += 1
                    row["killed"] += int(killed)
            row["city_hits"] += sum(1 for turn, _ in run["city_hits"] if bucket_of(turn) == index)
            row["seen"] += sum(1 for sighting in run["sightings"] if bucket_of(sighting["online"]) == index)
        table.append(row)
    return table


def table(clock: dict[str, int | None]) -> dict[str, int]:
    """The clock as `data/difficulties.json` carries it: research order, known technologies only."""
    return {name: turn for name, turn in clock.items() if turn is not None}


def render(report: dict[str, Any]) -> str:
    rule, clock = report["rule"], report["field"]
    out = [f"{report['runs']} run(s), last turn median {report['median_last_turn']}"]
    if rule["sightings"]:
        total = rule["sightings"]
        out.append(f"(1) the rule: {total} Barbarian military units with a prerequisite technology, "
                   f"first sighted with every one of {rule['players']} majors read")
        for knowers, count in rule["by_knowers"].items():
            out.append(f"    technology known by >= {knowers} majors: {count:5d}  {count / total:6.1%}")
        out.append(f"    BARBARIAN_TECH_PERCENT {BARBARIAN_TECH_PERCENT} (>= {rule['half_of_majors_needs']} majors): "
                   f"{rule['half_of_majors']} of {total} = {rule['half_of_majors'] / total:.1%}")
        out.append(f"    first half of the leader's technology count (the old rule): "
                   f"{rule['half_of_leader_count']} of {total} = {rule['half_of_leader_count'] / total:.1%}")
    else:
        out.append("(1) the rule: no sighting on a row that read every major")
    out.append("(2) the field clock: Online turn, rival rows, their median technology count")
    for turn in range(10, 251, 10):
        if turn in clock["samples"]:
            out.append(f"    t{turn:<4d} {clock['samples'][turn]:5d} rows  median {clock['median_techs'][turn]:5.1f}")
    known = [(name, turn) for name, turn in clock["clock"].items() if turn is not None]
    out.append(f"    {len(known)} of {len(clock['clock'])} technologies reach half the field by the median "
               f"game's last turn ({clock['horizon']:g}): "
               + ", ".join(f"{name} {turn}" for name, turn in known))
    out.append("(3) the pressure, a game still running in the bucket (Online turns):")
    out.append("    turns      games  blows  our units killed  city strikes  new units seen")
    for row in report["pressure"]:
        games = row["games"] or 1
        high = "+" if row["to"] >= 10_000 else f"-{row['to'] - 1}"
        out.append(f"    {str(row['from']) + high:9s} {row['games']:6d}  {row['blows'] / games:5.2f}  "
                   f"{row['killed'] / games:16.2f}  {row['city_hits'] / games:12.2f}  {row['seen'] / games:14.2f}")
    runs = report["runs"] or 1
    totals = {key: sum(row[key] for row in report["pressure"]) for key in ("blows", "killed", "city_hits", "seen")}
    out.append(f"    whole game: {totals['blows'] / runs:.1f} blows, {totals['killed'] / runs:.2f} of our units killed, "
               f"{totals['city_hits'] / runs:.1f} city strikes, {totals['seen'] / runs:.1f} units seen, a game")
    if report["unmapped_techs"]:
        out.append(f"unmapped technology names (counted nowhere): {', '.join(report['unmapped_techs'])}")
    return "\n".join(out)


def build_report(run_dirs: list[Path], players: int) -> dict[str, Any]:
    book = edge.UnitBook.load()
    techs = json.loads(TECHS.read_text())
    runs = [read_run(run, book, techs) for run in run_dirs]
    last = statistics.median(run["last_turn"] for run in runs) if runs else 0
    horizon = statistics.median(
        edge.online_turn(run["last_turn"], edge.SPEED_COST_PERCENT.get(str(run["speed"] or ""), 50))
        for run in runs) if runs else 0
    return {
        "runs": len(runs),
        "median_last_turn": last,
        "rule": rule_check(runs, players),
        "field": field_clock(runs, techs, horizon),
        "pressure": [{key: value for key, value in row.items() if key != "strength"} for row in pressure(runs)],
        "unmapped_techs": sorted({name for run in runs for name in run["unmapped_techs"]}),
    }


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("runs", nargs="+", type=Path, help="run directories holding events.jsonl or events.jsonl.gz")
    ap.add_argument("--players", type=int, default=6, help="majors at the table (default 6)")
    ap.add_argument("--table", action="store_true",
                    help="print the field clock as the Deity rung's `barb_field_techs`")
    ap.add_argument("--json", type=Path, help="write the report as JSON")
    args = ap.parse_args(argv)
    runs = [run for run in args.runs if (run / "events.jsonl").is_file() or (run / "events.jsonl.gz").is_file()]
    if not runs:
        print("no run with an events.jsonl or events.jsonl.gz", file=sys.stderr)
        return 2
    report = build_report(runs, args.players)
    if args.json:
        args.json.write_text(json.dumps(report, indent=1, sort_keys=True) + "\n")
    print(json.dumps(table(report["field"]["clock"]), indent=1) if args.table else render(report))
    return 0


if __name__ == "__main__":
    sys.exit(main())
