#!/usr/bin/env python3
"""The computer control benchmark: how long one game takes with CIVVIS at the
controls of Civilization VI, end to end, day by day.

    control_times.py <source_tree>     print the record as JSON

Operator, 2026-11-24: "we should be benchmarking our civvis computer control
games time end to end and that number show flow through to a performance
chart (civvis comptuer control games speed over time) and be a top chart for
civvis performance". This is the number and its track. The CIVVIS Performance
page (`beta/performance.html`) opens on it as a chart: `performance_page.py`
puts the record in the page's slot under `control`. `docs/CONTROL_GAME_TIME.md`
is the write-up.

**What is timed.** A game of the verification games: CIVVIS playing the real
Civilization VI through its own controls against the game's AI. Its time is
end to end, everything the machine spends on the game: launching Civilization
VI, setting the game up, playing it to a victory, holding the final screen,
quitting, and writing the result.

**How.** Every run of the harness (`tools/civ6_play.py`) is one line of
`results.jsonl` on the `ledger` branch, and a game is the lines that share a
`game`: one, or several when a game was reloaded from its autosave.

- A run since 2026-11-24 carries `seconds`, read off the harness's own clock
  (`civ6_play.RUN_CLOCK`), with the part of it that was setup and the part
  that was play. A game whose every run has one is the sum of them: `clocked`.
- A run before that has no clock, and its time is read off two stamps: the
  moment in its tag, which is when it was launched, and the moment of its
  result. That holds for a game recorded in one run only, because a reloaded
  game's later runs carry the first run's stamp. A reloaded game from before
  the clock is left out.

**Which games.** The ones played to a victory, ours or a rival's. A game we
were eliminated from, one the harness conceded early and one somebody stopped
all end sooner than a game does, and would read as speed.

**Games against an AI mod** are apart (`mods`), with days and a reading of
their own: the mod decides how long Civilization VI takes over the other seats.
Like for like on the 705 games of 2026-12-06 to 12-24 a turn against RHAI v5.222
ran 35 to 58% longer than against Civilization VI's own AI, against RHAI v3.2.8
4 to 13%, Real Strategy 1 to 9%, and AI+ no longer. From 2026-12-13 nearly every
game is one, so a record without them had stopped. Those that count are against
one mod the ELO Rankings rate (`elo_page.MODS`).

**A busy computer.** A game that shared its computer with too much other work
(`BUSY`) times that work and not CIVVIS. It is on the chart, apart (`busy`),
and in none of the figures.

**The figures.** A day is the UTC day a game ended on. A day with at least
`MIN_GAMES` games is a point of the chart: the middle game's time and the
time one game in ten beats and one in ten runs past (`PERCENTILES`, nearest
rank on the games themselves, as the page's self-play times are), the same
three for the time of one turn (a game's seconds over the turn it ended on),
which does not move with how long the games happened to run, the middle
game's length in turns, and the Civilization VI levels played. The benchmark's
reading is the same summary over the last seven days, and over as many whole
days more as it takes to hold `WINDOW_GAMES` games (`week`), set against the
first seven days of the record (`first`).

Like every page's figures this is worked out when the site is published, from
the ledger as it stands then, so a finished game is on the chart with the
next publish and nothing here is committed as a copy.
"""

from __future__ import annotations

import bisect
import collections
import datetime
import json
import math
import pathlib
import re
import subprocess
import sys

#: The verification games' results, one JSON line per recorded run, as the
#: clone last fetched them (`home_rankings.RESULTS_REF`; a test holds the two
#: equal).
RESULTS_REF = "refs/remotes/origin/ledger:results.jsonl"

#: The readings the speed timeline keeps, for the seconds of a game played by
#: hand: its first stop is the one every other is measured against.
LEDGER = pathlib.Path("data/performance/speedup_timeline.json")

#: The work a computer had for each of its processors, at the median of a run
#: (`civ6_play.run_load`), from which it was too busy for the run to be a
#: reading of CIVVIS's speed. Of 282 recordings read on 2026-12-23, the 14
#: games at 2.0 to 2.5 ran at 5.0 s a turn, near the usual 4.2, and 12 of the 13
#: from 2.5 at 10.6 to 20.5.
BUSY = 2.5

#: The games that were, among those played before the harness noted the load on
#: the result line: read off the load rows in their recordings.
BUSY_GAMES = pathlib.Path("data/performance/busy_games.json")

#: The percentiles of a day: the time one game in ten beats, the middle game,
#: and the time one game in ten runs past.
PERCENTILES = [10, 50, 90]

#: A day is a point of the chart from this many games: under it, one slow
#: game is the day.
MIN_GAMES = 3

#: The days the benchmark's reading counts, back from the newest game's.
WINDOW_DAYS = 7

#: And the games it holds at least: in a week with fewer it reaches further
#: back, a whole day at a time. On 2026-12-22 the last seven days held twenty
#: games, seventeen of them of one day that ran at a third of the usual speed,
#: and the reading doubled from 13.3 to 27.6 minutes overnight.
WINDOW_GAMES = 50

#: How far back it reaches for them: games from before a long stop are not how
#: fast the lane plays now.
REACH_DAYS = 28

#: A week was slower than what came after it when its median is slower by more
#: than this part of it, and by more than luck gives (`STILL_Z`, the normal
#: score of a rank-sum test). Both, because five hundred games of a week tell
#: two parts in a hundred apart and eight games cannot tell ten.
STILL_PART, STILL_Z = 0.05, 2.5

#: The days a time has to have stood still before the page says it has.
STILL_DAYS = 21

#: How a game that counts ended: in a victory, ours or a rival's.
COMPLETE = {"win", "rival_victory"}

#: A recorded run's ending, best first (`home_rankings.OUTCOMES`): a game
#: reloaded from its autosave ended the best way any of its runs did.
OUTCOMES = ["win", "defeat", "rival_victory", "abandoned", "unfinished"]

#: Civilization VI's ladder, lowest first (`home_rankings.CIV6_RUNGS`): a
#: difficulty's place in it is its level number.
CIV6_RUNGS = ["settler", "chieftain", "warlord", "prince", "king", "emperor", "immortal", "deity"]

#: The moment a run was launched, in its tag: `civvis-t7-20261124T150035Z`.
STAMP = re.compile(r"(\d{4})(\d{2})(\d{2})T(\d{2})(\d{2})(\d{2})Z")

UTC = datetime.timezone.utc


def percentile(ordered: list[float], p: int) -> float:
    """The nearest-rank percentile of a sorted list
    (`performance_page.percentile`)."""
    rank = max(1, math.ceil(p * len(ordered) / 100))
    return ordered[min(len(ordered), rank) - 1]


def results(source: pathlib.Path) -> list[dict] | None:
    """The result lines (less `void_games.json`), or `None` when this clone holds no ledger."""
    import home_rankings

    return home_rankings.results(source)


def moment(stamp: object) -> datetime.datetime | None:
    """A result's `utc` as a moment: `2026-11-24T15:13:11Z`."""
    try:
        return datetime.datetime.strptime(str(stamp), "%Y-%m-%dT%H:%M:%SZ").replace(tzinfo=UTC)
    except ValueError:
        return None


def launched(tag: object) -> datetime.datetime | None:
    """The moment in a run's tag, which is when it was launched."""
    found = STAMP.search(str(tag))
    if not found:
        return None
    try:
        return datetime.datetime(*(int(part) for part in found.groups()), tzinfo=UTC)
    except ValueError:
        return None


def number(value: object) -> float | None:
    """A reading that is a real, positive time."""
    if isinstance(value, bool) or not isinstance(value, (int, float)) or not math.isfinite(value) or value <= 0:
        return None
    return float(value)


def level(difficulty: object) -> int | None:
    """A difficulty's level number: `DIFFICULTY_DEITY` is 8."""
    rung = str(difficulty or "").removeprefix("DIFFICULTY_").lower()
    return CIV6_RUNGS.index(rung) + 1 if rung in CIV6_RUNGS else None


def busy_games(source: pathlib.Path) -> frozenset[str]:
    """The games of `BUSY_GAMES`: none in a revision without the file."""
    try:
        return frozenset(json.loads((source / BUSY_GAMES).read_text(encoding="utf-8"))["games"])
    except (OSError, ValueError, KeyError, TypeError):
        return frozenset()


def game_key(row: dict) -> str | None:
    """The game a result line belongs to: its tag, without the `-contN` of a
    game that was reloaded."""
    name = row.get("game") or row.get("tag")
    return re.sub(r"-cont\d+$", "", name) if isinstance(name, str) else None


def mods_faced(rows: list[dict], told: dict[str, list]) -> dict[str, str]:
    """The games against one AI mod the ELO Rankings rate, each with that mod,
    off the result lines and what each run's summary names (`told`, by tag)."""
    import elo_page

    faced: dict[str, set[str]] = collections.defaultdict(set)
    for row in rows:
        key = game_key(row)
        if key:
            faced[key].update(row.get("rival_mods") or (), told.get(row.get("tag")) or ())
    return {key: next(iter(mods)) for key, mods in faced.items() if len(mods) == 1 and mods <= set(elo_page.MODS)}


def game_times(
    rows: list[dict], *, modded_tags: frozenset[str] = frozenset(), busy: frozenset[str] = frozenset(),
    against: dict[str, str] | None = None,
) -> tuple[list[dict], int]:
    """Every game played to a victory with a time, oldest first, and how many
    such games have none (reloaded games from before the clock). Against
    Civilization VI's own AI, or, given `against` (`mods_faced`), those games
    and no other.

    A game is `day` (the UTC day it ended), `seconds` end to end, `turns` (the
    turn it ended on, or `None`), `level`, `players`, `clocked` (timed by the
    harness's own clock and not read off two stamps), `busy` (a run of it had a
    computer at `BUSY`, or it is one of the games of `busy`) and, for a clocked game
    whose every run says its parts, `split`: the seconds of setup, of play
    and of the ending.
    """
    games: dict[str, list[dict]] = collections.defaultdict(list)
    for row in rows:
        key = game_key(row)
        if key and row.get("utc"):
            games[key].append(row)
    out, untimed = [], 0
    for key, runs in games.items():
        runs.sort(key=lambda row: str(row["utc"]))
        # Scope computer-control speed strictly to standard 6-player Continents
        # full-length single-seat games when those fields are recorded, so 2P
        # duels, hotseat tables, or short turn-limit tests never skew the
        # daily benchmark. A game against an AI mod is never among the rest.
        modded = any(
            row.get("rival_mods") or row.get("tag") in modded_tags or row.get("game") in modded_tags or key in modded_tags for row in runs
        )
        if modded if against is None else key not in against:
            continue
        if any(row.get("mode") == "hotseat" or "+" in str(row.get("civ") or "") for row in runs):
            continue
        if any(isinstance(row.get("players"), int) and not isinstance(row.get("players"), bool) and row["players"] != 6 for row in runs):
            continue
        if any(isinstance(row.get("map"), str) and row["map"] and row["map"] != "Continents.lua" for row in runs):
            continue
        if any(isinstance(row.get("max_turns"), int) and not isinstance(row.get("max_turns"), bool) and row["max_turns"] < 250 for row in runs):
            continue
        ending = min((str(row.get("outcome")) for row in runs), key=lambda o: OUTCOMES.index(o) if o in OUTCOMES else len(OUTCOMES))
        last = runs[-1]
        ended = moment(last["utc"])
        if ending not in COMPLETE or ended is None:
            continue
        clock = [number(row.get("seconds")) for row in runs]
        split = None
        if all(clock):
            seconds, clocked = sum(clock), True
            setup = [number(row.get("setup_seconds")) for row in runs]
            play = [number(row.get("play_seconds")) for row in runs]
            if all(setup) and all(play) and sum(setup) + sum(play) <= seconds:
                split = (sum(setup), sum(play), seconds - sum(setup) - sum(play))
        else:
            began = launched(last.get("tag")) if len(runs) == 1 else None
            seconds, clocked = (ended - began).total_seconds() if began else 0, False
        if not seconds > 0:
            untimed += 1
            continue
        turns = last.get("turns")
        players = last.get("players")
        out.append(
            {
                "day": ended.date().isoformat(),
                "seconds": seconds,
                "turns": turns if isinstance(turns, int) and not isinstance(turns, bool) and turns >= 1 else None,
                "level": level(last.get("difficulty")),
                "players": players if isinstance(players, int) and not isinstance(players, bool) else None,
                "clocked": clocked,
                "busy": key in busy or any((number(row.get("load")) or 0) >= BUSY for row in runs),
                "split": split,
            }
        )
    out.sort(key=lambda game: game["day"])
    return out, untimed


def summary(games: list[dict]) -> dict:
    """What the page shows of a set of games: how many, the three percentiles
    of a game's seconds (`p`) and of one turn's (`a_turn`), the middle game's
    length in `turns`, the `levels` played (lowest and highest), the number of
    `players` most of them had, how many were `clocked`, and from
    `MIN_GAMES` clocked games with their parts the middle `split` of one:
    setup, play, the ending, with `split_games`, how many games that is the
    middle of. While the clock is new that is far fewer than `games`, and the
    three parts need not add up to the middle game of them all."""
    seconds = sorted(game["seconds"] for game in games)
    a_turn = sorted(game["seconds"] / game["turns"] for game in games if game["turns"])
    turns = sorted(game["turns"] for game in games if game["turns"])
    levels = sorted(game["level"] for game in games if game["level"])
    players = collections.Counter(game["players"] for game in games if game["players"])
    out = {
        "games": len(games),
        "p": [round(percentile(seconds, p)) for p in PERCENTILES],
        "a_turn": [round(percentile(a_turn, p), 2) for p in PERCENTILES] if a_turn else None,
        "turns": int(percentile(turns, 50)) if turns else None,
        "levels": [levels[0], levels[-1]] if levels else None,
        "players": players.most_common(1)[0][0] if players else None,
        "clocked": sum(1 for game in games if game["clocked"]),
    }
    parts = [game["split"] for game in games if game["split"]]
    if len(parts) >= MIN_GAMES:
        out["split"] = [round(percentile(sorted(part[i] for part in parts), 50)) for i in range(3)]
        out["split_games"] = len(parts)
    return out


def reading(games: list[dict], day: str) -> list[dict]:
    """The games the benchmark's reading is of as it stood on `day`: those of
    the `WINDOW_DAYS` days to it, and of the days before them until there are
    `WINDOW_GAMES`, no more than `REACH_DAYS` back. `games` are in the order of
    their days. A day is in it whole or not at all."""
    held = [game for game in games if game["day"] <= day]
    back = lambda days: (datetime.date.fromisoformat(day) - datetime.timedelta(days=days - 1)).isoformat()
    since = back(WINDOW_DAYS)
    if held:
        since = min(since, max(back(REACH_DAYS), held[-min(len(held), WINDOW_GAMES)]["day"]))
    return [game for game in held if game["day"] >= since]


def _slower(week: list[float], later: list[float]) -> bool:
    """Whether a week's times are slower than those that came after it
    (`STILL_PART`, `STILL_Z`)."""
    if percentile(sorted(week), 50) <= (1 + STILL_PART) * percentile(sorted(later), 50):
        return False
    ordered, n, m = sorted(later), len(week), len(later)
    over = sum((bisect.bisect_left(ordered, one) + bisect.bisect_right(ordered, one)) / 2 for one in week)
    return over - n * m / 2 > STILL_Z * math.sqrt(n * m * (n + m + 1) / 12)


def still(times: list[tuple[str, float]]) -> dict | None:
    """How long a time has stood still: from when no week has been slower than
    the weeks after it, back from the newest reading. `times` are days and
    seconds, in any order.

    `since` is the first day of that stretch, and `low` and `high` the fastest
    and the slowest of its weeks, at their medians. A week under `MIN_GAMES`
    readings neither ends it nor counts. `None` where it is under `STILL_DAYS`
    long, or is the whole record, which then never got faster.

    A pace from the first week to the last says nothing of this: on 2026-12-23
    a computer control game read "2.9x faster in 20 weeks, halving every 13
    weeks", and none of it had come in the last six."""
    if not times:
        return None
    newest = datetime.date.fromisoformat(max(day for day, _ in times))
    weeks: dict[int, list[tuple[str, float]]] = collections.defaultdict(list)
    for day, seconds in times:
        weeks[(newest - datetime.date.fromisoformat(day)).days // 7].append((day, seconds))
    later: list[float] = []
    middles: list[float] = []
    since, ended = newest.isoformat(), False
    for back in sorted(weeks):
        held = [seconds for _, seconds in weeks[back]]
        if len(held) < MIN_GAMES:
            continue
        if later and _slower(held, later):
            ended = True
            break
        later += held
        middles.append(percentile(sorted(held), 50))
        since = min(day for day, _ in weeks[back])
    if not ended or (newest - datetime.date.fromisoformat(since)).days + 1 < STILL_DAYS:
        return None
    return {"since": since, "low": round(min(middles), 3), "high": round(max(middles), 3)}


def by_hand(source: pathlib.Path) -> float | None:
    """The seconds of one game played by hand: the newest reading of the
    speed timeline's first stop, the one every multiplier is measured
    against. `None` in a revision without those readings."""
    try:
        stop = json.loads((source / LEDGER).read_text(encoding="utf-8"))["stops"][0]
        return number(sorted(stop["readings"], key=lambda reading: reading["taken"])[-1]["seconds"])
    except (OSError, ValueError, KeyError, IndexError, TypeError):
        return None


def by_day(games: list[dict]) -> dict[str, list[dict]]:
    held: dict[str, list[dict]] = collections.defaultdict(list)
    for game in games:
        held[game["day"]].append(game)
    return held


def window(games: list[dict]) -> dict:
    """The `summary` of some games under the days they span."""
    return {"from": games[0]["day"], "to": games[-1]["day"], **summary(games)}


def days_of(games: list[dict], least: int = MIN_GAMES) -> list[dict]:
    """The days with `least` games or more, oldest first: each a `summary`
    with the benchmark's reading as it stood (`record`'s `lately`)."""
    def lately(day: str) -> list:
        held = reading(games, day)
        read = summary(held)
        spans = (datetime.date.fromisoformat(day) - datetime.date.fromisoformat(held[0]["day"])).days + 1
        return [read["games"], read["p"][1], read["a_turn"][1] if read["a_turn"] else None, spans]

    return [{"day": day, **summary(played), "lately": lately(day)}
            for day, played in sorted(by_day(games).items()) if len(played) >= least]


def record(
    rows: list[dict],
    hand: float | None = None,
    *,
    modded_tags: frozenset[str] = frozenset(),
    busy: frozenset[str] = frozenset(),
    against: dict[str, str] | None = None,
) -> dict | None:
    """The record the page draws, from the result lines: `None` when no game
    played to a victory has a time.

    `days` are the days with `MIN_GAMES` games or more, oldest first, each a
    `summary` under its `day`, with the benchmark's reading as it stood that
    day (`lately`: how many games it holds, the middle one's seconds and the
    middle one's seconds a turn, and the days it spans; see `reading`). `week`
    is that reading now, and `first` the summary of the first `WINDOW_DAYS`
    days of the record, each with the days it spans (`from`, `to`). `still` is
    since when neither has got faster (`still`): a `game`, and a `turn` of it.
    `all` counts every game, and the games left out for having no time
    (`untimed`). `by_hand` is the seconds of a game
    played by hand, for the multiplier. The games on a busy computer are in
    none of these: `busy` is the days that had any, each a `summary` of them.
    Nor are the games `against` an AI mod: `mods` is their own `days` and
    `week`, `None` under `MIN_GAMES` of them. The page draws their reading and
    not their days, so every day with such a game is there, and the line ends
    on the week's figure.
    """
    timed, untimed = game_times(rows, modded_tags=modded_tags, busy=busy)
    games = [game for game in timed if not game["busy"]]
    if not games:
        return None

    faced = [game for game in game_times(rows, busy=busy, against=against)[0] if not game["busy"]] if against else []
    oldest, newest = games[0]["day"], games[-1]["day"]
    span = datetime.timedelta(days=WINDOW_DAYS - 1)
    until = (datetime.date.fromisoformat(oldest) + span).isoformat()
    return {
        "percentiles": PERCENTILES,
        "min_games": MIN_GAMES,
        "window_days": WINDOW_DAYS,
        "window_games": WINDOW_GAMES,
        "by_hand": hand,
        "days": days_of(games),
        "mods": {"days": days_of(faced, 1), "week": window(reading(faced, faced[-1]["day"]))} if len(faced) >= MIN_GAMES else None,
        "busy": [{"day": day, **summary(played)} for day, played in sorted(by_day([game for game in timed if game["busy"]]).items())],
        "week": window(reading(games, newest)),
        "first": window([game for game in games if game["day"] <= until]),
        "still": {
            "game": still([(game["day"], game["seconds"]) for game in games]),
            "turn": still([(game["day"], game["seconds"] / game["turns"]) for game in games if game.get("turns")]),
        },
        "all": {"games": len(games), "from": oldest, "to": newest, "untimed": untimed, "clocked": sum(1 for game in games if game["clocked"])},
    }


def rivals(source: pathlib.Path, rows: list[dict]) -> tuple[frozenset[str], dict[str, str]]:
    """The runs whose rivals played an AI mod, by tag, and the games of them
    against one the ELO Rankings rate (`mods_faced`)."""
    import home_rankings
    import research_page

    tags = sorted({str(row["tag"]) for row in rows if isinstance(row.get("tag"), str)})
    modded_tags = home_rankings._modded_run_tags(source, tags)
    return modded_tags, mods_faced(rows, research_page.summaries(source, sorted(modded_tags), lambda summary: summary.get("rival_mods")))


def control(source: pathlib.Path) -> dict | None:
    """The record for a source tree, or `None` when its clone holds no
    ledger or the ledger no timed game."""
    rows = results(source)
    if rows is None:
        return None
    modded_tags, against = rivals(source, rows)
    return record(rows, by_hand(source), modded_tags=modded_tags, busy=busy_games(source), against=against)


def main(argv: list[str]) -> int:
    if len(argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    json.dump(control(pathlib.Path(argv[1])), sys.stdout, ensure_ascii=False, indent=2)
    print()
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
