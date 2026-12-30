#!/usr/bin/env python3
"""The Tournaments page's record, read from the definitions and the run ledger.

    tournaments_page.py <source_tree>              print the record as JSON
    tournaments_page.py <source_tree> <page.html>  write it into the page

The Tournaments page (`beta/tournaments.html`, at `<lane>/charts/tournaments/`, the
address it states itself; it was Auto-Tourneys at `<lane>/auto-tourneys/`
from 2026-11-22 to 2026-11-24, and Experiments at `<lane>/experiments/` from
2026-11-25 to 2026-11-26: operator 2026-11-25, "rename tournaments to
experiments", and 2026-11-26, "change experiments back to tournaments")
is the site's page between Home and CIVVIS (operator 2026-11-21: "This is my
Simulator Experiments page essentially. I have an idea I want to run. I
schedule in a tournament for it. The AI models just keep working away at
games."). It carries one empty slot,
`<script type="application/json" id="tournaments-data">null</script>`, and
`beta/publish.sh` fills it with what this prints.

A tournament is one idea played out: a fixed number of verification games
under fixed conditions, our AI inside Civilization VI against the game's own
AI. Each series is "Tournament N" on the page; it was "Experiment N" while
the page was Experiments (operator 2026-11-25: "REplace tournament with
experiment inside experiments/. that is really what they are. isn't about
winning. trying to learn."). `data/tournaments.json` defines them, in the order they are to be
played, and the games are counted off the ledger's `results.jsonl` exactly
as `home_rankings.tournament_series` counts them for the live mirror's Mode
line. The record holds three lists of tournaments:

- **running**: a series that has games and no end yet. One since whose last
  game the agents have finished `RESTING_GAMES` others, or `RESTING_HOURS`
  have passed on the ledger, is `resting`: the agents have moved on to other games, so the page calls it
  paused and not being played. An `indefinite` series never ends, so having
  no end does not say it is being played.
- **scheduled**: a definition none of whose games has finished, in the order
  the file lists them. Scheduling a tournament is adding its definition.
- **finished**: every series that has ended, newest first.

The page draws the scheduled ones as a queue, and the other two in one row
that scrolls sideways (operator 2026-12-09: "civvis tournaments shoudl scroll
horizontally through the tournaments. default to the ongoing tournament(s),
which should be on the right end of the scroll"): the finished ones in the
order they began, by number, then the running ones, at the right end, where
the row opens.

and, beside them, the **benchmark** (operator 2026-11-25: "tourney 7 is
benchmark. please remove from experiments and make the official benchmark
for now"): the series of the definition marked `benchmark`, the Official
Benchmark, which stands apart from the tournaments. It has no number, and the
tournaments are numbered without it, from 1 in the order they began, so
the series `tournament_series` counts as 7 is the benchmark and the next
tournament scheduled is Tournament 7. The definitions file's `videos`,
`descriptions` and `hyperparameters` are listed by a tournament's number;
the benchmark carries its own `description` and `hyperparameters` on its
definition. It is never scheduled: it plays whenever no tournament does.

The benchmark's definition lists its **categories** (operator 2026-11-27:
"add a third category to the tournament for lv 8 deity no diplo no
religion"): games its conductor plays and tags as its own, told apart by the
victory switches their run summaries report (`victories`,
`home_rankings.played_with`). The benchmark's definition names the Religious
victory on and the category's names it off, so a game is in one of the two
and never both. A category is drawn under the benchmark, the `description`
of its own definition its title line, and like the benchmark it has no
number and is never scheduled. **kinds** is the chart over them: every kind of
game the benchmark and its categories hold, with its win rate at one level in
each period it was played (`kinds`).

Each series carries its games in the order they were played (the civ, how
the game ended, the turn), the wins by victory type, the losses by how they
were lost, and a record per level when its games were not all at one level.

A date is written `YYYY-MM-DD HH:MM`, on the 24-hour clock, with no `Z`
after it (operator 2026-11-21: "for all start and end dates, lets use
YYYY-MM-DD 24 hr time with no z"). It is still UTC, which the page says once.
A series also carries two durations (the same order: "add a wall time and
run time duration cols"). Its wall time is the clock time it took, from its
first game starting to its last game ending. Its run time is the time its
games were in play, each from its start to its result, added up; the time
between games (a restart, a wait, a night the machine was off) is in the
first and not in the second.

A tournament whose result video is on the CIVVIS YouTube channel links it
(operator 2026-11-21: "we can link to the youtube tournament result
videos"). The definitions file lists them under `videos`, by the
tournament's number as the page shows it, and a series carries its link as
`video`. Only a YouTube watch link is carried; anything else is left out and
said on stderr.

Every tournament has a short description, a few words on what it was
(operator 2026-11-21: "for each tournament, we should have a short
description ... the descriptions can be on the title line"). The
definitions file lists them under `descriptions`, by the tournament's
number like the videos, and a tournament carries its own as `description`;
the page writes it on the tournament's title line, "Tournament 4: 50 game
series". A definition may carry a `description` of its own, used when the
list has no line for its number.

Every tournament spells out its hyperparameters, the settings all its
games were played under (operator 2026-11-23: "please spell out the
tourney hyperparameters for each tourney clearly"): how many games, the
AI level, the players at the table, the victory types, how the civ and
its strategy were picked, the map, the game speed, the turn limit, the
ruleset, where the games were played, how a game ended and which build
of the agent played it. The definitions file lists them under
`hyperparameters`, by the tournament's number like the descriptions, and
a tournament carries them as `hyperparameters`, a list of `[name, value]`
pairs in the order of `HYPERPARAMETERS`, the same for every tournament so
two of them read side by side. A definition may carry its own, used when
the list has no line for its number.

A tournament whose tables seat several players, each an AI of its own,
counts its wins by player (operator 2026-12-06, T13: "lets track the total
wins by player"). Its definition says `by_player`, and each of its games'
run summaries on the ledger names who sat at the table and who won it
(`by_player`, written by `tools/civ6_t13.py`): the CIVVIS agents a seat each,
the Firaxis AI's test four. A series carries `players`, each player's wins,
the tables it sat at, its seats and its wins per seat, most wins first. A
player as strong as the rest wins a sixth of its seats at a six-seat table.

Like the home page's civ table this reads a branch every finished game
writes to, from inside the script that publishes the whole site. So a
definition or a line it cannot count costs the page its record, said on
stderr, and never costs the site its publish; the page then says it has no
record. A lane is filled by its own revision's copy of this script from its
own revision's definitions (`fill` in `beta/publish.sh`), and both lanes
count the games off the run ledger as of the build. So a tournament added on
main is listed on /test at once and on the front page once it is promoted,
while the games of a tournament the front page already lists keep counting
there.
"""

from __future__ import annotations

import datetime
import functools
import json
import math
import pathlib
import re
import sys

import elo_page
import home_rankings as ranks
import page_slot
import research_page

SLOT = page_slot.named("tournaments-data")

#: A result video is a video on YouTube, named by its eleven-character id in
#: either of the two addresses YouTube gives for one.
VIDEO = re.compile(r"https://(?:www\.youtube\.com/watch\?v=|youtu\.be/)([\w-]{11})(?:[?&#].*)?")


def video(videos: dict, number: int | None) -> str:
    """A tournament's result video as its YouTube watch page, or `""`.
    The benchmark has no number and so no video."""
    listed = videos.get(str(number)) if number is not None else None
    if not listed:
        return ""
    found = VIDEO.fullmatch(str(listed))
    if not found:
        print(f"tournaments_page: Tournament {number}'s video is not a YouTube link; left out", file=sys.stderr)
        return ""
    return f"https://www.youtube.com/watch?v={found[1]}"


def description(descriptions: dict, number: int | None, spec: dict) -> str:
    """A tournament's short description, the few words after its number on
    its title line, or `""`. The line listed for its number is the one
    shown; without one, its definition's own `description` is. The
    benchmark has no number: its definition's is its title line."""
    for listed in (descriptions.get(str(number)) if number is not None else None, spec.get("description")):
        if isinstance(listed, str) and listed.strip():
            return " ".join(listed.split())
    return ""


def idea(ideas: dict, number: int | None, spec: dict) -> str:
    """A tournament's idea blurb, letting a numbered series split out of a
    shared definition override the definition's own `idea`."""
    for listed in (ideas.get(str(number)) if number is not None else None, spec.get("idea")):
        if isinstance(listed, str) and listed.strip():
            return " ".join(listed.split())
    return ""


#: A tournament's hyperparameters, in the order the page lists them. A
#: name the definitions file adds outside this list follows them, in the
#: file's order.
HYPERPARAMETERS = (
    "Games",
    "AI level",
    "Players",
    "Victory types",
    "Civ",
    "Strategy",
    "Map",
    "Game speed",
    "Turn limit",
    "Ruleset",
    "Played in",
    "Game end",
    "CIVVIS agent",
)


def hyperparameters(listed: dict, number: int | None, spec: dict) -> list[list[str]]:
    """A tournament's hyperparameters as `[name, value]` pairs in the order
    of `HYPERPARAMETERS`, or `[]`. The ones listed for its number are the
    ones shown; without them, its definition's own are (the benchmark's,
    which has no number, always are). A name or a value that is not a few
    words is left out."""
    rank = {name: place for place, name in enumerate(HYPERPARAMETERS)}
    for given in (listed.get(str(number)) if number is not None else None, spec.get("hyperparameters")):
        if not isinstance(given, dict):
            continue
        pairs = [[" ".join(name.split()), " ".join(value.split())] for name, value in given.items()
                 if isinstance(name, str) and name.strip() and isinstance(value, str) and value.strip()]
        if pairs:
            return sorted(pairs, key=lambda pair: rank.get(pair[0], len(rank)))
    return []


#: A date as `home_rankings` writes one: `2026-11-19 18:45Z`.
STAMPED = re.compile(r"\d{4}-\d{2}-\d{2} \d{2}:\d{2}Z")

#: The moment a run tag names, to the second: `civvis-20261119T184500Z`.
TAGGED = re.compile(r"\d{8}T\d{6}Z")


def plain(stamp: str | None) -> str | None:
    """A date as the page shows it: `2026-11-19 18:45`, 24-hour, no `Z`.
    A start that is not a date (an old tag with no time in it) is left as
    it is, and a series with no end has none here either."""
    return stamp[:-1] if isinstance(stamp, str) and STAMPED.fullmatch(stamp) else stamp


def began(tag: str) -> datetime.datetime | None:
    """When a game started: the moment its tag names."""
    found = TAGGED.search(tag)
    try:
        return datetime.datetime.strptime(found[0], "%Y%m%dT%H%M%SZ") if found else None
    except ValueError:
        return None


def ended(result: dict) -> datetime.datetime | None:
    """When a game ended: the moment its result line was written."""
    try:
        return datetime.datetime.strptime(str(result.get("utc") or ""), "%Y-%m-%dT%H:%M:%SZ")
    except ValueError:
        return None


def lasted(seconds: float) -> str:
    """A duration in hours and minutes, `22h 03m`, or `46m` under an hour."""
    minutes = int(seconds // 60 + (seconds % 60 >= 30))
    return f"{minutes // 60}h {minutes % 60:02d}m" if minutes >= 60 else f"{minutes}m"


def durations(played: list) -> tuple[str, str]:
    """A series' wall time and run time, each `""` when no game of it has
    both a start and an end to measure.

    The wall time runs from the first game's start to the last game's end.
    The run time adds up each game's clocked play seconds (`seconds`) where
    recorded, falling back to start-to-end span for older rows without a clock.
    It is `""` where no game of the series could be timed: a game was played,
    so its time is not known, and is not 0."""
    spans = []
    run_seconds, timed = 0.0, 0
    for key, result in played:
        start, end = began(key), ended(result)
        if not (start and end and end >= start):
            continue
        spans.append((start, end))
        clocked = result.get("seconds")
        if isinstance(clocked, (int, float)) and not isinstance(clocked, bool) and clocked > 0:
            run_seconds += float(clocked)
            timed += 1
        else:
            span = (end - start).total_seconds()
            # Unclocked multi-run (-cont) tags spanning > 4h include crash/reload
            # downtime rather than play time, so only count them in wall time.
            if "-cont" not in str(result.get("tag") or "") or span <= 4 * 3600:
                run_seconds += span
                timed += 1
    if not spans:
        return "", ""
    wall = max(end for _, end in spans) - min(start for start, _ in spans)
    return lasted(wall.total_seconds()), lasted(run_seconds) if timed else ""


def ending(row: dict) -> tuple[bool, str]:
    """Whether a game was won, and how it ended in a few words."""
    victory = ranks.VICTORIES.get(row.get("victory"), "")
    outcome = row.get("outcome")
    if outcome == "win":
        return True, f"{victory} victory" if victory else "Victory"
    if outcome == "rival_victory":
        return False, f"Rival {victory} victory" if victory else "Rival victory"
    if outcome == "defeat":
        return False, "Eliminated"
    return False, "Conceded"


def game(row: dict, names: list[str]) -> dict:
    """One game as the page draws it. A table two CIVVIS agents sat at
    records both civs joined by `+`, and reads "Phoenicia & Australia"."""
    won, how = ending(row)
    civs = [ranks.civ_name(civ, names) for civ in str(row.get("civ") or "").split("+") if civ]
    turns = row.get("turns")
    return {
        "civ": " & ".join(civs),
        "won": won,
        "how": how,
        "turns": turns if isinstance(turns, int) else None,
        "level": ranks.level(row.get("difficulty")),
    }


def tally(labels: list[str]) -> list[list]:
    """Each label with its count, most first, then by name."""
    counts: dict[str, int] = {}
    for label in labels:
        counts[label] = counts.get(label, 0) + 1
    return [[label, count] for label, count in sorted(counts.items(), key=lambda item: (-item[1], item[0]))]


def wilson(wins: int, games: int, z: float = 1.96) -> list[int] | None:
    """The 95% range of a win rate, in whole percent (Wilson's interval,
    which stays honest at 0 or 100% and on a handful of games)."""
    if not games:
        return None
    p = wins / games
    d = 1 + z * z / games
    centre = (p + z * z / (2 * games)) / d
    half = z * math.sqrt(p * (1 - p) / games + z * z / (4 * games * games)) / d
    return [round(100 * max(0.0, centre - half)), round(100 * min(1.0, centre + half))]


def benchmark(played: list, days: int = 7, modded: frozenset | set = frozenset()) -> dict:
    """An indefinite series' win rate by level (operator 2026-11-22:
    "benchmark our win rates roughly for these games over time"): over every
    game, with its 95% range, and day by day (UTC, the day a game ended) over
    the last `days` days that had games. A level's day is `[wins, games]`.
    A game whose rivals played an AI mod (its run is in `modded`) says nothing
    of how strong a level of Firaxis' AI is: it is left out, and `mods` says
    how many are, where any is."""
    by_level: dict[int, list[tuple[str, bool]]] = {}
    met = 0
    for key, result in played:
        if key in modded or result.get("tag") in modded:
            met += 1
            continue
        lv = ranks.level(result.get("difficulty"))
        if lv:
            by_level.setdefault(lv, []).append((str(result.get("utc") or "")[:10], result.get("outcome") == "win"))
    recent = sorted({day for games in by_level.values() for day, _ in games if day})[-days:]
    levels = []
    for lv in sorted(by_level):
        games = by_level[lv]
        wins = sum(won for _, won in games)
        levels.append({
            "level": lv, "wins": wins, "games": len(games), "range": wilson(wins, len(games)),
            "days": [[sum(won for d, won in games if d == day), sum(1 for d, _ in games if d == day)] for day in recent],
        })
    return {"days": [day[5:] for day in recent], "levels": levels, **({"mods": met} if met else {})}


def by_player(played: list, seated: dict) -> dict | None:
    """Wins by player over a series' games, or `None` when none of its games'
    summaries names its players. `seated` answers each run's `by_player`
    block (who sat at the table: a name, its kind and its seats; and who
    won), asked of the run a game ended in and, where that one does not say,
    of its first. Each player, named in full (`elo_page.player_name`), with
    its tables, seats, wins, and wins per seat in percent, most wins first,
    then the better rate, then by name."""
    rows: dict[tuple, dict] = {}
    read = 0

    def sat(player: dict, result: dict) -> tuple:
        """Who the player is on the page: the level whose AI bonuses it got,
        a CIVVIS agent's its own (`cheat`), and its maker and AI."""
        if player.get("kind") == "civvis":
            name = elo_page.tournament_handle(player["name"])
            return elo_page.BASELINE_LEVEL + int(player.get("cheat") or 0), "CIVVIS " + name
        return ranks.level(result.get("difficulty")), "Firaxis" if player["name"] == "Firaxis AI" else player["name"]

    for key, result in played:
        block = seated.get(result.get("tag") or key) or seated.get(key)
        if not isinstance(block, dict) or not isinstance(block.get("players"), list):
            continue
        read += 1
        for player in block["players"]:
            if not isinstance(player, dict) or not isinstance(player.get("name"), str) or not player["name"]:
                continue
            seats = player.get("seats")
            row = rows.setdefault(sat(player, result), {"kind": player.get("kind") or "", "last": "",
                                                        "games": 0, "seats": 0, "wins": 0})
            row["last"] = max(row["last"], str(result.get("utc") or ""))
            row["games"] += 1
            row["seats"] += seats if isinstance(seats, int) and seats > 0 else 1
        won = next((player for player in block["players"] if isinstance(player, dict) and player.get("name")
                    and player["name"] == block.get("winner")), None)
        if won:
            rows[sat(won, result)]["wins"] += 1
    if not rows:
        return None
    for (level, who), row in rows.items():
        # A CIVVIS agent's version is the day of the newest game it sat at.
        last = row.pop("last")
        dated = elo_page.version(last) if row["kind"] == "civvis" else None
        row["name"] = elo_page.player_name(level, who, dated) if level else who
        row["share"] = round(100 * row["wins"] / row["seats"], 1) if row["seats"] else None
    ordered = sorted(rows.values(), key=lambda row: (-row["wins"], -(row["share"] or 0), row["name"]))
    return {"games": read, "players": ordered}


def series_view(row: dict, spec: dict, number: int | None, names: list[str], videos: dict, descriptions: dict,
                listed: dict, seated: dict | None = None, modded: frozenset | set = frozenset(),
                ideas: dict | None = None) -> dict:
    """A series as the page draws it: the table's row and its games.
    `number` is the tournament's, or `None` for the benchmark, and `modded`
    the runs whose rivals played an AI mod (`benchmark`)."""
    games = [game(result, names) for _, result in row["played"]]
    levels = sorted({g["level"] for g in games if g["level"]})
    wall, run = durations(row["played"])
    last = max((str(result.get("utc") or "") for _, result in row["played"]), default="")
    results_offset = 0
    kept_results = games
    if row["size"] is None and len(games) > 100:
        results_offset = len(games) - 100
        kept_results = games[-100:]
    return {
        "id": number,
        "description": description(descriptions, number, spec),
        "name": row["tournament"],
        "idea": idea(ideas or {}, number, spec),
        "hyperparameters": hyperparameters(listed, number, spec),
        "conditions": row["conditions"],
        "note": row["note"],
        "start": plain(row["start"]),
        "end": plain(row["end"]),
        # A running series' two durations run to its last finished game.
        "wall": wall,
        "run": run,
        # When its last game finished, as the page writes a date.
        "last": last[:16].replace("T", " ") if last else None,
        "video": video(videos, number),
        "games": row["games"],
        "size": row["size"],
        "wins": row["wins"],
        "losses": row["losses"],
        # "Diplomatic victory" is a win's ending; the tally names the victory.
        "victories": tally([g["how"].removesuffix(" victory") for g in games if g["won"]]),
        "endings": tally([g["how"] for g in games if not g["won"]]),
        # A record per level, lowest first, only when the games span levels.
        "levels": [
            [lv, sum(g["won"] for g in games if g["level"] == lv),
             sum(not g["won"] for g in games if g["level"] == lv)]
            for lv in levels
        ] if len(levels) > 1 else [],
        "results": kept_results,
        **({"results_offset": results_offset} if results_offset else {}),
        **({"benchmark": benchmark(row["played"], modded=modded)} if spec.get("indefinite") else {}),
        **({"players": by_player(row["played"], seated or {})} if spec.get("by_player") else {}),
    }


#: The level the benchmark's kinds of game are compared at, Lv 8 Deity: they
#: are dealt their levels in different shares (all Lv 8, half, four in five),
#: so over every game the kind with more easy games would read as stronger.
KIND_LEVEL = 8

#: The victories a game allows, as a kind of game is named, in the order the
#: kinds are listed.
RULES = ("every victory", "Diplomatic off", "Diplomatic and Religious off", "Domination and Score only")


def rule(on: dict) -> str | None:
    """Which of `RULES` a run's victories are (`research_page.victories`), or
    `None` for a set no kind has. One it does not name reads as on, as
    `home_rankings.played_with` reads it."""
    diplomatic, religious, science, culture = (
        on.get(name) is not False for name in ("diplomatic", "religious", "technology", "culture"))
    if not (diplomatic or religious or science or culture):
        return RULES[3]
    if not (science and culture) or (diplomatic and not religious):
        return None
    return RULES[0 if diplomatic else 1 if religious else 2]


def chance(wins: int, games: int, wins2: int, games2: int) -> float:
    """How often two records at least this far apart come of one win rate
    (Fisher's exact test, two-sided), for a comparison on a handful of wins."""
    total, won = games + games2, wins + wins2
    ways = [math.comb(games, k) * math.comb(games2, won - k) for k in range(max(0, won - games2), min(games, won) + 1)]
    seen = ways[wins - max(0, won - games2)]
    return sum(way for way in ways if way <= seen) / math.comb(total, won)


def kinds(series: list[tuple], said: dict, modded: frozenset | set = frozenset()) -> list[dict]:
    """The benchmark's kinds of game, each with its win rate at `KIND_LEVEL`
    period by period, oldest first: the players, the map and the victories
    allowed make a kind, and each series that played it is a period.

    `series` is `(games played, whose they are, the card they open)`. One bar
    a series set the benchmark's 17% beside kinds played weeks later, and that
    17% was two kinds in one: 33% with the Diplomatic victory allowed, and 3.7%
    with it off, which was 15% by 2026-12-16. `moved` is on a kind whose last
    period is further from its first than one win rate gives one time in
    twenty, shared among the kinds compared (Bonferroni's)."""
    found: dict[tuple, dict[int, list]] = {}
    for place, (played, _, _) in enumerate(series):
        for key, result in played:
            tag = result.get("tag") or key
            if ranks.level(result.get("difficulty")) != KIND_LEVEL or tag in modded or key in modded:
                continue
            allowed = rule(said.get(tag, said.get(key)) or {})
            players, board = result.get("players"), str(result.get("map") or "").removesuffix(".lua")
            if allowed and players and board:
                found.setdefault((-players, board, RULES.index(allowed)), {}).setdefault(place, []).append(result)
    out = []
    for (players, board, allowed), periods in sorted(found.items()):
        rows = []
        for place, results in periods.items():
            days = sorted(str(result.get("utc") or "")[:10] for result in results)
            wins = sum(result.get("outcome") == "win" for result in results)
            rows.append({"of": series[place][1], "card": series[place][2], "from": days[0], "to": days[-1],
                         "wins": wins, "games": len(results), "range": wilson(wins, len(results))})
        out.append({"name": f"{-players}P {board}, {RULES[allowed]}",
                    "periods": sorted(rows, key=lambda row: (row["from"], row["to"]))})
    compared = [kind for kind in out if len(kind["periods"]) > 1]
    for kind in compared:
        first, last = kind["periods"][0], kind["periods"][-1]
        if chance(first["wins"], first["games"], last["wins"], last["games"]) < 0.05 / len(compared):
            kind["moved"] = True
    return out


def unplaced(whole: list[tuple], drawn: list[dict], modded: frozenset | set = frozenset()) -> list[dict]:
    """The games at `KIND_LEVEL` that no kind in `drawn` (`kinds`) has, by
    whose they are. `whole` is each tournament that is dealt in kinds,
    `(games played, whose they are)`.

    A run's switches tell its kind, and some runs left none: 15 of Tournament
    8's games, so its line at Lv 8 was 42-299 and its kinds came to 42-284."""
    out = []
    for played, name in whole:
        keys = {key for key, result in played if ranks.level(result.get("difficulty")) == KIND_LEVEL
                and (result.get("tag") or key) not in modded and key not in modded}
        missing = len(keys) - sum(row["games"] for kind in drawn for row in kind["periods"] if row["of"] == name)
        if missing > 0:
            out.append({"of": name, "games": missing})
    return out


#: How far behind the ledger's newest game a series' last game is once the
#: series is not being played. A day: a series dealt in turn with others is
#: never this far behind, and one night's stop reads the same for all.
RESTING_HOURS = 24
#: And how many other games the agents finish in between before that. A series
#: is dealt in turn with others, so one or two mean nothing: of the 460 times
#: Tournament 8 went on to its next game by 2026-12-22, 148 were after another
#: game and 18 after five or more, each of them hours spent on something else.
#: On 2026-12-23 it stood as being played now, 22 games and 12 hours after
#: its last.
RESTING_GAMES = 5


def finished(rows: list[dict]) -> dict[str, str]:
    """Every finished game on the ledger and when it ended, by its root tag.
    Counted as `tournament_series` counts: a launch that never reached a
    board is not a game, and a resumed game is one."""
    ended: dict[str, str] = {}
    for row in rows:
        key = ranks.game_key(row)
        if key and row.get("outcome") in ranks.OUTCOMES and row["outcome"] != "unfinished":
            ended[key] = max(ended.get(key, ""), str(row.get("utc") or ""))
    return ended


def resting(last: str, newest: str, others: int = 0) -> bool:
    """Whether a series whose last game ended at `last` is not being played:
    the agents have finished `others` games since, `RESTING_GAMES` or more, or
    the newest of them, at `newest`, is `RESTING_HOURS` or more later."""
    try:
        gap = clock(newest) - clock(last)
    except ValueError:
        return False
    return others >= RESTING_GAMES or gap >= datetime.timedelta(hours=RESTING_HOURS)


def clock(utc: str) -> datetime.datetime:
    return datetime.datetime.strptime(utc[:16], "%Y-%m-%dT%H:%M")


def passed_over(spec: dict, rows: list[dict]) -> bool:
    """Whether a definition with no finished game has had its turn and lost it.

    Its `end` closes it once a game tagged at or past that end is played
    after the games that came before its `start`: the queue moved on without
    it. Tags alone cannot say so. The ledger holds runs from older tag
    families (`settler-`, `civvis-tinywar-`) that sort after any prefix a
    scheduled table owns, played months before it was defined, and they close
    nothing. `tournament_series` reads a cut-short series the same way.
    """
    end = str(spec.get("end") or "")
    if not end:
        return False
    start = str(spec.get("start") or "")
    played = [(ranks.game_key(row) or "", str(row.get("utc") or "")) for row in rows]
    before = max((utc for key, utc in played if key < start), default="")
    return any(key >= end and utc > before for key, utc in played)


def mod_test(rows: list[dict], spec: dict | None, names: list[str], modding) -> dict | None:
    """The games whose rivals played one of `spec`'s `mods`, as one series in
    the order played (`series_view`), or `None` without one. They carry plain
    tags, so the mod is what tells them: `modding` answers each run's
    `rival_mods`, asked of the runs recorded from `since` on, and a resumed
    game may name the published build in one run and the trial in the next, so
    a game is one of them when any of its runs is.

    Its civs are picked and not drawn. When one has played half the games or
    more the series says so in its note: 26 of the first 34 were Russia's."""
    if not isinstance(spec, dict) or not spec.get("mods"):
        return None
    recent = [row for row in rows if str(row.get("utc") or "") >= str(spec.get("since") or "") and ranks.game_key(row)]
    said = modding(sorted({row.get("tag") or ranks.game_key(row) for row in recent}))
    wanted = set(spec["mods"])
    keys = {ranks.game_key(row) for row in recent if wanted & set(said.get(row.get("tag") or ranks.game_key(row)) or ())}
    series = ranks.tournament_series([row for row in recent if ranks.game_key(row) in keys],
                                     [{**spec, "start": "", "match": {}, "indefinite": True}], detail=True)
    if not series:
        return None
    view = series_view(series[0], spec, None, names, {}, {}, {})
    civs = tally([game["civ"] for game in (game(result, names) for _, result in series[0]["played"]) if game["civ"]])
    if civs and view["games"] >= 5 and 2 * civs[0][1] >= view["games"]:
        view["note"] = f"{civs[0][0]} played {civs[0][1]} of the {view['games']} games, so this is not an even draw of civs"
    return view


def record(rows: list[dict], specs: list[dict], names: list[str], videos: dict | None = None,
           descriptions: dict | None = None, listed: dict | None = None, switches=lambda tags: {},
           seating=lambda tags: {}, modding=lambda tags: {}, tested: dict | None = None,
           ideas: dict | None = None) -> dict:
    """The page's three lists of tournaments, the benchmark and its
    categories, and the totals over every tournament's games. `videos`,
    `descriptions` and `listed` are the definitions file's own: a result
    video's address, a short description and the hyperparameters, by the
    number of their tournament. `switches` answers each run's victory
    switches (`research_page.victories_of`), which tell a category's games
    from the benchmark's (`home_rankings.tournament_series`), and `seating`
    each run's players and winner (`by_player`), for a definition that counts
    its wins by player. `modding` answers the AI mods each run's rivals played
    (`rival_mods`), asked of the series that rate Firaxis' AI by level: a
    definition that counts by player tests the mods and keeps every game.
    `tested` is the definition of the games against our own mod (`mod_test`)."""
    series = ranks.tournament_series(rows, specs, detail=True, switches=switches) or []
    started = {row["definition"] for row in series}
    videos = videos if isinstance(videos, dict) else {}
    descriptions = descriptions if isinstance(descriptions, dict) else {}
    ideas = ideas if isinstance(ideas, dict) else {}
    listed = listed if isinstance(listed, dict) else {}
    benched = lambda row: bool(specs[row["definition"]].get("benchmark")) or row["category"] is not None
    # A category's own definition, inside the one it is a category of.
    defined = lambda row: (specs[row["definition"]] if row["category"] is None
                           else specs[row["definition"]]["categories"][row["category"]])
    # The tournaments, numbered from 1 in the order they began, the
    # benchmark's series left out of the count (`series` is newest first).
    numbers = {row["id"]: place for place, row in enumerate(
        sorted((row for row in series if not benched(row)), key=lambda row: row["id"]), 1)}
    # The players of every game of a definition that counts wins by
    # player, read in one pass.
    asked = sorted({tag for row in series if not benched(row) and specs[row["definition"]].get("by_player")
                    for key, result in row["played"] for tag in (result.get("tag") or key, key)})
    seated = seating(asked) if asked else {}
    rated = sorted({tag for row in series if defined(row).get("indefinite") and not defined(row).get("by_player")
                    for key, result in row["played"] for tag in (result.get("tag") or key, key)})
    modded = {tag for tag, mods in (modding(rated) if rated else {}).items() if mods}
    met = lambda row: frozenset() if defined(row).get("by_player") else modded
    views = [series_view(row, specs[row["definition"]], numbers[row["id"]], names, videos, descriptions, listed,
                         seated, met(row), ideas)
             for row in series if not benched(row)]
    # The benchmark: its newest series (an indefinite definition has one).
    bench = next((series_view(row, specs[row["definition"]], None, names, videos, descriptions, listed, None, met(row))
                  for row in series if benched(row) and row["category"] is None), None)
    # Its categories, in the order its definition lists them, each its
    # newest series (`series` is newest first).
    newest: dict[tuple, dict] = {}
    for row in series:
        if row["category"] is not None:
            newest.setdefault((row["definition"], row["category"]), row)
    listed_kinds = [row for _, row in sorted(newest.items())]
    categories = [series_view(row, defined(row), None, names, videos, descriptions, listed, None, met(row))
                  for row in listed_kinds]
    # Each category's games are the benchmark's own or a tournament's.
    whose = {row["definition"]: f"Tournament {numbers[row['id']]}" for row in series if not benched(row)}
    drawn = [(row["played"], "Benchmark", None) for row in series if benched(row) and row["category"] is None][:1]
    drawn += [(row["played"], whose.get(row["definition"], "Benchmark"), place) for place, row in enumerate(listed_kinds)]
    told = sorted({tag for played, _, _ in drawn for key, result in played for tag in (result.get("tag") or key, key)})
    by_kind = kinds(drawn, switches(told) if told else {}, modded)
    dealt = [(row["played"], whose[row["definition"]]) for row in series
             if not benched(row) and specs[row["definition"]].get("categories")]
    number = len(numbers)
    scheduled = []
    for place, spec in enumerate(specs):
        # A definition with no finished game is still to be played, unless
        # the queue has moved on past its `end`. The benchmark is never
        # scheduled: it plays whenever no tournament does.
        if place in started or spec.get("benchmark") or passed_over(spec, rows):
            continue
        number += 1
        scheduled.append({
            "id": number,
            "description": description(descriptions, number, spec),
            "name": spec.get("name") or "",
            "idea": idea(ideas, number, spec),
            "hyperparameters": hyperparameters(listed, number, spec),
            "conditions": spec.get("conditions") or "",
            "note": spec.get("note") or "",
            "size": None if spec.get("indefinite") else int(spec.get("series_size") or 10),
        })
    last = max((str(result.get("utc") or "") for row in series for _, result in row["played"]), default="")
    # What the agents have played since: the games of no series listed here
    # that ended after the last one that is.
    ended = finished(rows)
    newest = max(ended.values(), default="")
    listed_games = {key for row in series for key, _ in row["played"]}
    since = sorted(utc for key, utc in ended.items() if key not in listed_games and utc > last) if last else []
    ours = mod_test(rows, tested, names, modding)
    for view in views + [bench] * bool(bench) + [ours] * bool(ours) + categories:
        ending = (view["last"] or "").replace(" ", "T")
        # To the minute, as `last` is: a game of the same minute is its own.
        view["resting"] = view["end"] is None and resting(ending, newest, sum(utc[:16] > ending for utc in ended.values()))
    return {
        "through": last[:16].replace("T", " ") if last else None,
        "elsewhere": {"games": len(since), "through": since[-1][:16].replace("T", " ")} if since else None,
        "running": [view for view in views if view["end"] is None],
        "scheduled": scheduled,
        "finished": [view for view in views if view["end"] is not None],
        "benchmark": bench,
        "mod_test": ours,
        "categories": categories,
        "kinds": {"level": KIND_LEVEL, "kinds": by_kind, "unplaced": unplaced(dealt, by_kind, modded)},
        "totals": {
            "tournaments": len(views),
            "games": sum(view["games"] for view in views),
            "wins": sum(view["wins"] for view in views),
            "losses": sum(view["losses"] for view in views),
            # The last of the tournaments' own games: the benchmark's
            # played since are not theirs.
            "through": max((view["last"] for view in views if view["last"]), default=None),
        },
    }


def tournaments(source: pathlib.Path) -> dict | None:
    """The page's record, or `None` without definitions or a ledger."""
    path = source / "data" / "tournaments.json"
    if not path.is_file():
        return None
    rows = ranks.results(source)
    if rows is None:
        return None
    try:
        defined = json.loads(path.read_text(encoding="utf-8"))
        specs = defined.get("tournaments") or []
        civs = source / "data" / "civs.json"
        names = list(json.loads(civs.read_text(encoding="utf-8"))) if civs.is_file() else []
        return record(rows, specs, names, defined.get("videos"), defined.get("descriptions"),
                      defined.get("hyperparameters"), lambda tags: research_page.victories_of(source, tags),
                      lambda tags: research_page.summaries(source, tags, lambda summary: summary.get("by_player")),
                      lambda tags: research_page.summaries(source, tags, lambda summary: summary.get("rival_mods")),
                      defined.get("mod_test"), defined.get("ideas"))
    except Exception as error:  # noqa: BLE001 - see the module's last paragraph
        print(f"tournaments_page: the tournaments could not be read ({error!r}); no record", file=sys.stderr)
        return None


#: The page with its slot filled, or `None` when it has no slot.
fill = functools.partial(page_slot.fill, SLOT)


def main(argv: list[str]) -> int:
    if len(argv) not in (2, 3):
        print(__doc__, file=sys.stderr)
        return 2
    data = tournaments(pathlib.Path(argv[1]))
    if len(argv) == 2:
        json.dump(data, sys.stdout, ensure_ascii=False, indent=2)
        print()
        return 0
    page = pathlib.Path(argv[2])
    filled = fill(page.read_text(encoding="utf-8"), data)
    if filled is None:
        print(f"tournaments_page: {page} has no tournaments slot; left as it is", file=sys.stderr)
        return 0
    page.write_text(filled, encoding="utf-8")
    if data is None:
        print(f"tournaments_page: no record to write into {page}", file=sys.stderr)
    else:
        print(
            f"tournaments_page: wrote {len(data['running'])} running, {len(data['scheduled'])} scheduled "
            f"and {len(data['finished'])} finished tournaments"
            f"{' and the benchmark' if data.get('benchmark') else ''}"
            f"{''.join(' and ' + view['description'] for view in data.get('categories') or [])} into {page}",
            file=sys.stderr,
        )
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
