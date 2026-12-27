#!/usr/bin/env python3
"""What a war with live RHAI costs our seat, and whether the simulated chairs' wars cost as much.

`tools/rhai_war_fit.py` reads WHEN live RHAI opens a war on our seat. This reads
what the war then does to it, from the same pulled ledger, and puts the rows of
simulated games beside it:

    python3 tools/live_ledger.py pull                    # once, to have the games
    python3 tools/rhai_war_cost.py                       # the live tables
    python3 tools/rhai_war_cost.py --rows OUT.jsonl      # and `gene_screen` rows beside them
    python3 tools/rhai_war_cost.py --since 2026-12-23    # only games played from that day on

Games: Deity, six players, the rival mod `rhai-5`, 40 turns or more, logged from
their start (the selection of `rhai_war_fit.py`; a `<tag>-contN` continuation is
joined to its game).

What is counted, live:

- **The first war.** The first turn on which a major rival is at war with our
  seat. Then: whether the seat holds fewer cities 10 and 30 turns later than on
  that turn (a dead seat holds none), whether a `city_lost` event at war fell in
  those turns, whether the seat is dead within 40 turns, and how many of its
  units a major's unit killed in the 30 turns after.
- **Blows on our city centres** by a major's unit (`combat` events against us
  whose defender stands on the plot of a city of ours), through turns 60 and
  100, with the cities lost at war in the same turns. A city-state's or a
  barbarian's blow is left out: the chairs' census counts the chairs alone.
- **One blow.** The health and the walls a city centre lost to it, by whether
  walls stood, and the share of blows that ships landed.
- **A siege.** The blows on one city no more than `SIEGE_GAP` turns apart, and
  whether a `city_lost` event for that city fell inside it or within that many
  turns of its last blow.
- **Mending.** A city that begins a turn short of full health regains 20, unless
  it is under siege. Each such city-turn, and whether the city regained nothing:
  its damage at the first frame of the turn before, plus every blow logged on
  its centre since, against its damage at the first frame of this turn.

Simulated rows. A row has the turn each war opened (`war_starts`), the seat's
cities and `units_lost_to_majors` at the marks of `--trace` (every ten turns to
turn 100), and `cities_lost_100`. So the first-war lines are read at marks: the
cities at the last mark on or before the war against the first mark on or after
war + N. That span is longer than N, by nine turns at each end at most, which
gives the simulated seat more time to lose a city and more time to found one.

A row written since 2026-12-26 also has the city ledger (`city_blows`,
`src/game/city_blow_ledger.rs`), which the engine counts on these definitions:
majors' blows on the seat's City Centers by turn band, the health and walls
they took, the sieges opened, the cities lost to a major and the turns a
damaged city could not mend. With it every table has a simulated side. Two
lines differ in kind. A row knows how many sieges opened and how many cities
fell in a band, not which siege took which city, so both sides print cities
lost over sieges begun; the live side prints the siege-by-siege count as well.
Both sides print how many blows land together: blows over the city-turns struck.
And the engine keeps one "last struck" turn a city, whoever struck, where the
live sieges are majors' blows alone. A row from before the ledger gives the
chairs' strikes (`chair_tactics`) for the blows and nothing for one blow, a
siege or mending. The ships' share comes from `chair_tactics` either way.

⚠ It reads and prints. It starts no game and changes nothing.

⚠ The live games were played by many versions of our seat. `--since` keeps the
recent ones, at the price of a small sample.
"""

from __future__ import annotations

import argparse
import json
import re
import statistics
import sys
from collections import defaultdict
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import live_ledger  # noqa: E402
import rhai_war_fit  # noqa: E402

#: A first war "early" opens before this turn: later ones meet Walls on most cities.
EARLY = 60
#: Blows on one city this many turns apart or fewer are one siege.
SIEGE_GAP = 3
#: The UTC day in a run's tag.
DAY = re.compile(r"(\d{4})(\d{2})(\d{2})T\d{6}Z")
#: Words in the unit types that sail. A type with none of them fights on land.
SHIPS = ("GALLEY", "QUADRIREME", "CARAVEL", "FRIGATE", "IRONCLAD", "BATTLESHIP", "DESTROYER",
         "SUBMARINE", "PRIVATEER", "CRUISER", "CARRIER", "LONGSHIP", "BIREME", "DROMON", "NAU",
         "JONG", "GALLEASS", "ZEVEN", "MINAS", "SEA_DOG", "BARBARY", "U_BOAT")


def is_ship(kind: str) -> bool:
    return any(word in (kind or "") for word in SHIPS)


def day_of(tag: str) -> str | None:
    """`2026-12-24` out of a run's tag."""
    match = DAY.search(tag)
    return "-".join(match.groups()) if match else None


def games(root: Path, since: str | None = None) -> list[dict]:
    """Each wanted game logged from its start: what every turn's last frame held, the
    blows on its city centres, its units killed, the cities it lost and when it died."""
    segments: dict[str, list[tuple[int, Path, dict]]] = defaultdict(list)
    for run in live_ledger.run_dirs(root):
        try:
            summary = json.loads((run / "summary.json").read_text())
        except (OSError, ValueError):
            continue
        if not rhai_war_fit.wanted(summary) or live_ledger.events_path(run) is None:
            continue
        match = live_ledger.CONT.match(run.name)
        stem, index = (match["stem"], int(match["index"])) if match else (run.name, 0)
        segments[stem].append((index, run, summary))
    out = []
    for stem in sorted(segments):
        if since and (day_of(stem) or "") < since:
            continue
        frames: dict[int, dict] = {}
        majors: set[int] = set()
        centres: dict[tuple[int, int], int] = {}
        blows, killed, lost = [], [], []
        opening: dict[int, tuple[int, dict]] = {}
        struck: dict[tuple, list[tuple[int, int]]] = defaultdict(list)
        dead, over, order = None, False, 0
        for _, run, summary in sorted(segments[stem], key=lambda part: part[0]):
            over = isinstance(summary.get("outcome"), dict)
            with live_ledger.open_events(live_ledger.events_path(run)) as handle:
                for line in handle:
                    if not ('"state"' in line or '"combat"' in line or '"city_lost"' in line
                            or '"defeat"' in line):
                        continue
                    try:
                        event = json.loads(line)
                    except ValueError:
                        continue
                    kind, turn = event.get("kind"), event.get("turn")
                    if not isinstance(turn, int):
                        continue
                    order += 1
                    if kind == "state" and isinstance(event.get("rivals"), list):
                        rivals = [r for r in event["rivals"] if isinstance(r, dict)]
                        majors.update(r["player"] for r in rivals
                                      if isinstance(r.get("player"), int))
                        cities = [c for c in event.get("cities") or [] if isinstance(c, dict)]
                        for city in cities:
                            if isinstance(city.get("x"), int) and isinstance(city.get("y"), int):
                                centres[(city["x"], city["y"])] = city.get("id")
                        frames[turn] = {
                            "cities": len(cities), "military": event.get("military") or 0,
                            "wars": [r.get("military") or 0 for r in rivals if r.get("at_war")]}
                        if turn not in opening:
                            opening[turn] = (order, {
                                city.get("id"): (city["damage"], (city.get("x"), city.get("y")))
                                for city in cities
                                if isinstance(city.get("damage"), (int, float))})
                    elif kind == "combat" and event.get("against_us"):
                        attacker = event.get("attacker") or {}
                        defender = event.get("defender") or {}
                        spot = (defender.get("x"), defender.get("y"))
                        taken = _lost(defender.get("hp"), event.get("defender_hp_end"))
                        if defender.get("type") in ("city", "district") and taken:
                            struck[spot].append((order, taken))
                        if attacker.get("type") != "unit":
                            continue
                        if defender.get("type") in ("city", "district") and spot in centres:
                            blows.append({
                                "turn": turn, "by": attacker.get("player"),
                                "ship": is_ship(attacker.get("kind")), "city": centres[spot],
                                "health": _lost(defender.get("hp"), event.get("defender_hp_end")),
                                "walls": _lost(defender.get("wall_hp"),
                                               event.get("defender_wall_hp_end")),
                                "walled": (defender.get("wall_hp") or 0) > 0
                                if defender.get("hp") is not None else None})
                        elif defender.get("type") == "unit" and event.get("defender_killed"):
                            killed.append((turn, attacker.get("player")))
                    elif kind == "city_lost":
                        lost.append((turn, event.get("city"), bool(event.get("at_war_when_held"))))
                    elif kind == "defeat" and event.get("ours"):
                        dead = turn if dead is None else min(dead, turn)
        if not frames or max(frames) < 40 or min(frames) > 5:
            continue
        out.append({
            "tag": stem, "frames": frames, "last": max(frames), "dead": dead, "over": over,
            "blows": [blow for blow in blows if blow["by"] in majors],
            "killed": [turn for turn, by in killed if by in majors],
            "lost": lost, "mending": mending(opening, struck)})
    return out


def mending(opening: dict[int, tuple[int, dict]], struck: dict) -> list[tuple[int, bool]]:
    """Each turn a city began short of full health, and whether it regained anything:
    `opening` is the first frame of each turn (its place in the log and each city's
    damage and plot), `struck` every blow on a plot (its place and the health it took)."""
    out = []
    turns = sorted(opening)
    for before, turn in zip(turns, turns[1:]):
        if turn != before + 1:
            continue
        (start, was), (end, now) = opening[before], opening[turn]
        for city, (damage, spot) in was.items():
            if city not in now:
                continue
            short = damage + sum(taken for at, taken in struck.get(spot, ()) if start < at < end)
            if short > 0:
                out.append((turn, now[city][0] < short))
    return out


def _lost(before, after) -> int | None:
    """What a blow took, when the log holds both readings."""
    if isinstance(before, (int, float)) and isinstance(after, (int, float)):
        return int(before - after)
    return None


def first_war(game: dict) -> dict | None:
    """The first war on a live seat and what the next turns cost it. A line the log ends
    before, with the seat alive, is `None`: nobody saw it."""
    frames = game["frames"]
    start = next((turn for turn in sorted(frames) if frames[turn]["wars"]), None)
    if start is None:
        return None
    opening, dead, last = frames[start], game["dead"], game["last"]

    def cities_at(turn: int) -> int:
        return frames[max(t for t in frames if t <= turn)]["cities"]

    record = {"turn": start, "cities": opening["cities"],
              "power": max(opening["wars"]) / max(1.0, opening["military"])}
    for span in (10, 30):
        end = start + span
        gone = dead is not None and dead <= end
        seen = gone or last >= end
        record[f"fewer_{span}"] = (gone or cities_at(end) < opening["cities"]) if seen else None
        fell = any(start <= turn <= end and at_war for turn, _, at_war in game["lost"])
        record[f"lost_{span}"] = (gone or fell) if seen else None
    seen = (dead is not None and dead <= start + 40) or last >= start + 40
    record["dead_40"] = (dead is not None and dead <= start + 40) if seen else None
    seen = (dead is not None and dead <= start + 30) or last >= start + 30
    record["units_lost_30"] = sum(1 for turn in game["killed"]
                                  if start < turn <= start + 30) if seen else None
    return record


def simulated_first_war(row: dict) -> dict | None:
    """The same lines out of a `gene_screen` row, read at the marks of its trace."""
    starts = row.get("war_starts") or []
    marks = {mark["turn"]: mark for mark in row.get("trace") or [] if isinstance(mark, dict)}
    if not starts or not marks:
        return None
    start = starts[0]
    before = [turn for turn in marks if turn <= start]
    if not before or not marks[max(before)].get("alive"):
        return None
    opening = marks[max(before)]
    power = next((o.get("power") for o in row.get("rival_openings") or []
                  if o.get("turn") == start), None)
    record = {"turn": start, "cities": opening.get("cities") or 0, "power": power}

    def mark_after(turn: int) -> dict | None:
        later = [t for t in sorted(marks) if t >= turn]
        return marks[later[0]] if later and later[0] - turn <= 10 else None

    for span in (10, 30):
        mark = mark_after(start + span)
        fewer = mark is not None and (not mark.get("alive")
                                      or (mark.get("cities") or 0) < record["cities"])
        record[f"fewer_{span}"] = fewer if mark else None
        record[f"span_{span}"] = mark["turn"] - max(before) if mark else None
    mark = mark_after(start + 40)
    record["dead_40"] = (not mark.get("alive")) if mark else None
    mark = mark_after(start + 30)
    if mark and mark.get("units_lost_to_majors") is not None:
        gone = mark["units_lost_to_majors"] - (opening.get("units_lost_to_majors") or 0)
        record["units_lost_30"] = 30.0 * gone / (mark["turn"] - max(before))
    else:
        record["units_lost_30"] = None
    return record


def sieges(game: dict) -> list[dict]:
    """The blows on each city, cut where more than `SIEGE_GAP` turns pass without one."""
    by_city: dict = defaultdict(list)
    for blow in game["blows"]:
        by_city[blow["city"]].append(blow["turn"])
    out = []
    for city, turns in by_city.items():
        turns.sort()
        runs = [[turns[0]]]
        for turn in turns[1:]:
            if turn - runs[-1][-1] <= SIEGE_GAP:
                runs[-1].append(turn)
            else:
                runs.append([turn])
        for run in runs:
            taken = any(lost_city == city and at_war and run[0] <= turn <= run[-1] + SIEGE_GAP
                        for turn, lost_city, at_war in game["lost"])
            out.append({"start": run[0], "blows": len(run), "taken": taken})
    return out


def _share(hits: int, rows: int) -> str:
    return f"{hits:3d} of {rows:3d} = {100 * hits / rows:3.0f}%" if rows else "  0 of   0"


def _yes(records: list[dict], key: str) -> tuple[int, int]:
    seen = [record[key] for record in records if record.get(key) is not None]
    return sum(1 for value in seen if value), len(seen)


def _mean(values: list[float]) -> float | None:
    values = [value for value in values if value is not None]
    return sum(values) / len(values) if values else None


def _num(value: float | None, digits: int = 2) -> str:
    return "n/a" if value is None else f"{value:.{digits}f}"


def war_lines(records: list[dict]) -> dict:
    """The first-war table of one side, for the wars that opened before `EARLY`."""
    early = [record for record in records if record["turn"] < EARLY]
    out = {"wars": len(early),
           "cities": statistics.median(r["cities"] for r in early) if early else None,
           "power": statistics.median(r["power"] for r in early if r["power"] is not None)
           if any(r["power"] is not None for r in early) else None,
           "units_lost_30": _mean([r["units_lost_30"] for r in early])}
    for key in ("fewer_10", "fewer_30", "lost_10", "lost_30", "dead_40"):
        out[key] = _yes(early, key)
    return out


def live_report(played: list[dict]) -> dict:
    wars = [record for record in (first_war(game) for game in played) if record]
    lines = war_lines(wars)
    blows = {}
    for turn in (60, 100):
        there = [game for game in played if game["last"] >= turn or game["over"]
                 or game["dead"] is not None]
        struck = [blow for game in there for blow in game["blows"] if blow["turn"] <= turn]
        gone = sum(1 for game in there for at, _, at_war in game["lost"] if at_war and at <= turn)
        blows[turn] = {"games": len(there), "blows": len(struck), "cities_lost": gone,
                       "ships": sum(1 for blow in struck if blow["ship"])}
    one = {}
    for low, high in ((1, 60), (61, 100)):
        for walled in (False, True):
            part = [blow for game in played for blow in game["blows"]
                    if low <= blow["turn"] <= high and blow["health"] is not None
                    and blow["walled"] is walled]
            one[(low, high, walled)] = {
                "blows": len(part),
                "health": _mean([blow["health"] for blow in part]),
                "walls": _mean([blow["walls"] or 0 for blow in part])}
    laid = [siege for game in played for siege in sieges(game)]
    siege = {}
    for low, high in ((1, 60), (61, 100)):
        part = [s for s in laid if low <= s["start"] <= high]
        long = [s for s in part if s["blows"] >= 4]
        siege[(low, high)] = {
            "sieges": len(part), "blows": _mean([s["blows"] for s in part]),
            "taken": sum(1 for s in part if s["taken"]),
            "long": len(long), "long_taken": sum(1 for s in long if s["taken"]),
            "band_blows": sum(1 for game in played for blow in game["blows"]
                              if low <= blow["turn"] <= high),
            "struck_turns": len({(index, blow["city"], blow["turn"])
                                 for index, game in enumerate(played) for blow in game["blows"]
                                 if low <= blow["turn"] <= high}),
            "cities_lost": sum(1 for game in played for at, _, at_war in game["lost"]
                               if at_war and low <= at <= high)}
    mend = {}
    for low, high in ((1, 60), (61, 100)):
        part = [mended for game in played for turn, mended in game["mending"]
                if low <= turn <= high]
        mend[(low, high)] = (sum(1 for mended in part if not mended), len(part))
    return {"games": len(played), "war": lines, "blows": blows, "one": one, "siege": siege,
            "mend": mend}


def simulated_report(rows: list[dict]) -> dict:
    wars = [record for record in (simulated_first_war(row) for row in rows) if record]
    lines = war_lines(wars)
    early = [record for record in wars if record["turn"] < EARLY]
    lines["span_10"] = _mean([record.get("span_10") for record in early])
    lines["span_30"] = _mean([record.get("span_30") for record in early])
    blows = {}
    for turn in (60, 100):
        # A row whose chairs' census ran counts, also when it drew no strike by then.
        counted = [row for row in rows if row.get("chair_tactics")]
        struck = ships = 0.0
        for row in counted:
            naval, total = (row["chair_tactics"].get(
                f"naval share of city strikes through turn {turn}") or (0.0, 0.0))[:2]
            struck += total
            ships += naval
        blows[turn] = {"games": len(counted), "blows": struck, "ships": ships,
                       "strikes": struck,
                       "cities_lost": sum(row.get("cities_lost_100") or 0 for row in counted)
                       if turn == 100 else None}
    report = {"games": len(rows), "war": lines, "blows": blows}
    ledgers = [row["city_blows"] for row in rows if isinstance(row.get("city_blows"), dict)]
    if not ledgers:
        return report

    def total(name: str, band: int, column: int | None = None) -> int:
        cells = (ledger.get(name) or [[0] * 3] * 3 for ledger in ledgers)
        return sum(cell[band] if column is None else cell[band][column] for cell in cells)

    for turn, bands in ((60, (0,)), (100, (0, 1))):
        blows[turn].update(
            games=len(ledgers),
            blows=sum(total("open", band, 0) + total("walled", band, 0) for band in bands),
            cities_lost=sum(total("cities_lost", band) for band in bands))
    one, siege, mend = {}, {}, {}
    for band, span in enumerate(((1, 60), (61, 100))):
        for walled, name in ((False, "open"), (True, "walled")):
            count = total(name, band, 0)
            one[(*span, walled)] = {
                "blows": count,
                "health": total(name, band, 1) / count if count else None,
                "walls": total(name, band, 2) / count if walled and count else None}
        opened = total("sieges", band)
        siege[span] = {"sieges": opened,
                       "band_blows": total("open", band, 0) + total("walled", band, 0),
                       "struck_turns": total("struck_turns", band),
                       "cities_lost": total("cities_lost", band)}
        mend[span] = (total("mending", band, 1), total("mending", band, 0))
    report.update(ledgers=len(ledgers), one=one, siege=siege, mend=mend)
    return report


def read_rows(paths: list[Path]) -> list[dict]:
    rows = []
    for path in paths:
        with path.open() as handle:
            for line in handle:
                try:
                    row = json.loads(line)
                except ValueError:
                    continue
                if isinstance(row, dict) and row.get("kind") == "game":
                    rows.append(row)
    return rows


def _war_table(live: dict, chairs: dict | None) -> None:
    def cell(side: dict | None, key: str) -> str:
        if side is None:
            return ""
        value = side.get(key)
        if isinstance(value, tuple):
            return _share(*value) if value[1] else "not in the rows"
        if isinstance(value, int):
            return str(value)
        return _num(value).rstrip("0").rstrip(".") if value is not None else "n/a"

    print(f"The first war on our seat, opened before turn {EARLY}:")
    labels = (("wars", "wars read"), ("cities", "our cities when it opened (median)"),
              ("power", "its army over ours (median)"),
              ("fewer_10", "fewer cities 10 turns on"), ("fewer_30", "fewer cities 30 turns on"),
              ("lost_10", "a city lost at war within 10 turns"),
              ("lost_30", "a city lost at war within 30 turns"),
              ("dead_40", "seat dead within 40 turns"),
              ("units_lost_30", "our units a major killed in 30 turns"))
    for key, label in labels:
        line = f"  {label:38s} live {cell(live, key):>18s}"
        if chairs is not None:
            line += f"   chairs {cell(chairs, key):>18s}"
        print(line)
    if chairs is not None and chairs.get("span_10") is not None:
        print(f"  (the chairs' lines are read at trace marks: {chairs['span_10']:.0f} turns for "
              f"the 10 and {_num(chairs.get('span_30'), 0)} for the 30, on average)")


def _blow_table(live: dict, chairs: dict | None) -> None:
    print("\nBlows on our city centres by majors, a game:")
    for turn in (60, 100):
        mine = live[turn]
        games_ = max(1, mine["games"])
        line = (f"  through turn {turn:3d}: live {mine['blows'] / games_:5.1f} blows, "
                f"{mine['cities_lost'] / games_:4.2f} cities lost, "
                f"{mine['blows'] / max(1, mine['cities_lost']):5.1f} blows a city lost, "
                f"ships {100 * mine['ships'] / max(1, mine['blows']):3.0f}%")
        if chairs is not None and chairs[turn]["games"]:
            theirs = chairs[turn]
            line += f" | chairs {theirs['blows'] / theirs['games']:5.1f} blows"
            if theirs["cities_lost"] is not None:
                each = theirs["blows"] / max(1, theirs["cities_lost"])
                line += (f", {theirs['cities_lost'] / theirs['games']:4.2f} cities lost, "
                         f"{each:5.1f} blows a city lost")
            line += f", ships {100 * theirs['ships'] / max(1.0, theirs['strikes']):3.0f}%"
        print(line)


def report(root: Path, rows: list[Path] | None = None, since: str | None = None) -> dict:
    played = games(root, since)
    if not played:
        raise SystemExit(f"no six-player Deity game against RHAI under {root}"
                         f"{' since ' + since if since else ''}: "
                         "run `python3 tools/live_ledger.py pull` first")
    live = live_report(played)
    chairs = simulated_report(read_rows(rows)) if rows else None
    print(f"{live['games']} live six-player Deity games against RHAI logged from their start"
          f"{' since ' + since if since else ''}"
          + (f"; {chairs['games']} simulated rows" if chairs else "") + "\n")
    _war_table(live["war"], chairs["war"] if chairs else None)
    _blow_table(live["blows"], chairs["blows"] if chairs else None)
    ledger = chairs is not None and "one" in chairs
    print("\nOne blow on a city centre"
          + ("" if ledger else " (live: no row here holds the city ledger for the chairs)") + ":")
    for key, cell in live["one"].items():
        low, high, walled = key
        if not cell["blows"]:
            continue
        line = (f"  turns {low:3d}-{high:3d}, "
                f"{'walls standing' if walled else 'no walls standing'}: live {_one(cell, walled)}")
        if ledger and chairs["one"][key]["blows"]:
            line += f" | chairs {_one(chairs['one'][key], walled)}"
        print(line)
    print(f"\nA siege (blows on one city no more than {SIEGE_GAP} turns apart):")
    for key, cell in live["siege"].items():
        low, high = key
        if not cell["sieges"]:
            continue
        line = f"  begun turns {low:3d}-{high:3d}: live {_siege(cell, live['games'])}"
        if ledger and chairs["siege"][key]["sieges"]:
            line += f" | chairs {_siege(chairs['siege'][key], chairs['ledgers'])}"
        print(line)
        print(f"      live, siege by siege: {cell['blows']:.1f} blows each, the city taken in "
              f"{_share(cell['taken'], cell['sieges']).strip()}; with four blows or more "
              f"{_share(cell['long_taken'], cell['long']).strip()}")
    print("\nA city short of full health that regained none at its turn (it was under siege):")
    for key, (stuck, turns) in live["mend"].items():
        low, high = key
        if not turns:
            continue
        line = f"  turns {low:3d}-{high:3d}: live {_share(stuck, turns).strip()}"
        if ledger and chairs["mend"][key][1]:
            line += f" | chairs {_share(*chairs['mend'][key]).strip()}"
        print(line)
    return {"live": _plain(live), "chairs": _plain(chairs) if chairs else None}


def _one(cell: dict, walled: bool) -> str:
    """One blow of a side: how many there were and what each took."""
    text = f"{cell['blows']:5d} blows, {cell['health']:5.1f} health"
    return text + (f" and {cell['walls']:4.1f} of the walls" if walled else "") + " a blow"


def _siege(cell: dict, games_: int) -> str:
    """The sieges of a side by what a row can count: how many began, the blows of the
    band over them, and the cities lost in the band over them."""
    opened = cell["sieges"]
    together = cell["band_blows"] / max(1, cell["struck_turns"])
    return (f"{opened / max(1, games_):.1f} a game, {cell['band_blows'] / opened:.1f} blows a "
            f"siege, {together:.2f} a turn struck, cities lost over sieges "
            f"{_share(cell['cities_lost'], opened).strip()}")


def _plain(value):
    """Tuple keys and tuples, as JSON can hold them."""
    if isinstance(value, dict):
        return {(" ".join(str(part) for part in key) if isinstance(key, tuple) else str(key)):
                _plain(item) for key, item in value.items()}
    if isinstance(value, (list, tuple)):
        return [_plain(item) for item in value]
    return value


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", type=Path, default=live_ledger.CACHE_DEFAULT,
                        help="a pulled ledger cache or a folder of runs (default: the cache)")
    parser.add_argument("--rows", type=Path, nargs="+",
                        help="`gene_screen` row files to put beside the live games")
    parser.add_argument("--since",
                        help="only live games played on or after this UTC day, YYYY-MM-DD")
    parser.add_argument("--json", type=Path, help="also write the numbers here")
    args = parser.parse_args(argv)
    result = report(args.root, args.rows, args.since)
    if args.json:
        args.json.write_text(json.dumps(result, indent=1) + "\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
