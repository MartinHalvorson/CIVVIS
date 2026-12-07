#!/usr/bin/env python3
"""The ELO Rankings page's figures: the Civ AI Agents and Civilization VI's
own AI on one Elo scale, now and over time.

    elo_page.py <source_tree>              print the record as JSON
    elo_page.py <source_tree> <page.html>  write it into the page

The ELO Rankings page (`beta/elo.html`, served at
`<lane>/charts/elo-rankings/`) is the second page under Charts/, after Win
Analytics (operator 2026-11-23: "add that to a new page: Charts/ELO
Rankings. this should be after win analytics in the ordering. at the top of
this page is the player straetgies, pulled from win analytics"). It answers
two requests of the same evening: "we should have our benchmarking games
update our elo ... so elo is always staying fresh" and "we should have a
running graph over time of the top 10 elo civvis ai agents, as well as our
elo estimations benchmarks for the lv 4 - 8 firaxis civ ai".

**The agents** are rated by `strategy_elo` in the simulator (`docs/ELO.md`):
`data/strategy_elo.json` is the newest fit and
`data/strategy_elo_history.json` every fit before it
(`tools/strategy_elo_history.py`). The graph draws the top `TOP_AGENTS` by
the newest fit, each as the step its ratings took from fit to fit.

**Civilization VI's own AI, Lv 4 Prince to Lv 8 Deity**, is rated from the
benchmark: every finished game of every tournament the Tournaments page lists, the
games the Win Analytics benchmark counts (`research_page.tournament_games`'s
set, through `home_rankings.tournament_series`), each game a table of six:
our one seat against five Firaxis AIs at the game's level. A table is fitted
on the model `strategy_elo` fits (`strategies::fit`): a seat wins with
probability proportional to `10^(elo / 400)`, so our seat wins a game against
five AIs rated `r` with probability `s / (s + 5 * 10^(r / 400))`, `s` being
our seat's strength.

Our seat in Civilization VI is the live decider playing one victory lane,
and the agent that plays that lane in the simulator is its twin
(`TWINS`: Science is MoonshotMaven, Religion HolyRoller, and so on; a seat
with no lane is JackOfAllTrades, the deployment genome). The twin's rating as
published when the game began (the history's point then in force) stands for
our seat. That one assumption, the twin plays in Civilization VI as it plays
in the simulator, is what puts the Firaxis levels on the agents' scale; the
spacing of the levels and our seat's distance to each is measured.

Because each Firaxis level meets only our seat, the joint fit of these
tables with the simulator's reduces to one equation per level, solved here:
the level's rating is the one at which our seat's expected wins equal its
wins, plus the pair of imaginary games `strategy_elo` gives every entrant (one
won and one lost against the window's average twin) so a level we have
always beaten, or never, still has a finite rating, shown as a bound. Its
95% margin is the fit's own (from the curvature of the likelihood) and the
twins' margins, added in quadrature.

The figure is read off the run ledger whenever the site is built, so it
moves with every finished game: no rating run is waited on. Each level is
fitted over the games of the last `WINDOW_DAYS` days back from the newest
benchmark game (its rating now), and once for each day the benchmark has
games (its line on the graph), a point when its window holds at least
`MIN_GAMES` games.

What the figure does not say: the simulator's own Difficulty dial is a
different thing, our stand-in agent with each level's handicap
(`civ6:<rung>` in `data/strategy_elo.json`, `strategies::monotone_ladder`).
The page shows that ladder beside the measurement, by name, and the game
keeps using it.

**Diplomatic victory on and off** (operator 2026-11-24: "add a second elo for
games with diplo off. we should maintain this because diplo on or off makes a
big difference"). Every figure above is kept twice: once for games played
with every victory on, once for games with the Diplomatic victory switched
off. The agents' second rating is `strategy_elo --no-diplo`'s own fit
(`data/strategy_elo_no_diplo.json`, its history
`data/strategy_elo_no_diplo_history.json`), played on the tournament host by
the same scheduled run as the first. The Firaxis levels' second reading is
the benchmark's diplo-off games, each rated against the diplo-off fit of our
seat's twin; a benchmark game's switch is its own run summary's
(`research_page.switches`, the split Win Analytics' two tables make), and a
game whose summary does not say is in neither reading. The record is the
stock reading at the top level and the diplo-off one under `off`, the same
fields in both.

**The agents in Civilization VI** (operator 2026-11-28: "we should also have
data on the player strategies playing firaxis civ 6. please fill that out
too"). The benchmark is those agents playing Civilization VI, so each one that
played has a rating measured there as well, beside the simulator's. An agent's
games are the ones its lane played (`TWINS` again: the Religion lane's games
are HolyRoller's), in the same window as the levels' rating now. Each is a
table of the agent and five Firaxis AIs at the game's level, the level at the
rating the benchmark gives it now, on the model above: the agent wins with
probability `s / (s + 5 * 10^(r / 400))`. Its rating is where its expected
wins equal its wins, with the imaginary pair against the average AI it met
(`fit_person`, the fit a person's games get: a benchmark game is that table
with five rivals of one rating). Its margin is the fit's own and the levels'
margins, in quadrature.

What it says and what it does not: the levels were placed by reading every
lane's agent at its simulator rating, so the agents' ratings in Civilization
VI average out near their simulator ratings by construction. What is measured
is how far each agent stands from the others there: one that wins more of its
games against the same levels than its simulator rating foretold stands above
it, and one that wins fewer stands below. An agent whose lane played no
benchmark game in the window has no figure.

**People** (operator 2026-11-27: "start posting elo on the website. use the
name dev for me"). A person who plays the agents in Civilization VI itself,
hot seat (`tools/civ6_hotseat.py --duel --name dev`), is rated on the same
scale and stands in the Player strategies list among them. Their games are
the people's record on the ledger branch (`people.jsonl`, written by
`tools/people_elo.py record` when a game ends), read whenever the site is
built. Each game is a table of the person and the agents they met, each agent
at its rating in the fit in force when the game began, on the model above:
the person wins with probability `s / (s + sum of the agents' strengths)`.
Their rating is where their expected wins equal their wins, with the same
imaginary pair (one game won and one lost against the average agent they
met), so a person who has only won, or only lost, has a finite rating shown
as a bound. Its margin is the fit's own and the agents' margins, in
quadrature. A game stands in the reading its Diplomatic victory switch puts
it in, against that reading's fit.

What a person's figure assumes is the twins' assumption turned round: an
agent plays in Civilization VI as it does in the simulator, where it was
rated at tables of four. A duel is a different table, and one game is one
game: the margin says how little it pins down.

**A game rates its own category** (operator 2026-12-05: "games from this
tourney should update the respective cateorgy for our elo scoring and win
rates"). The tournaments play four kinds of game, the four tables of win
rates on Home and Win Analytics (`research_page.rate_table`): 6P Continents
with the Diplomatic victory allowed (`on`), with it off (`off`), with the
Religious victory off as well (`religion_off`), and the 2P Pangaea duel for
Domination and Score (`duel`). Each kind is a reading of its own, so a level
has a rating in each: `on` and `off` are the two readings above, and the
other two stand under `control` (`CONTROL`), each read against the nearest
published fit of our seat's twin while no setup of its own is fitted: the
six-player Diplomatic-off fit for both victories off, and the two-player
Religion-off one for the duels. The setup with both victories off has a fit
of its own from 2026-12-06 (`continents6-no-diplo-religion`, operator: "a
third noncheating new table with 6P continents no diplo no religion"); once
it is published, that kind's games are read there, under `setups`, against
it. Before, a game
stood in a reading by its Diplomatic switch alone, so the duels (one AI,
another map) and the Religious-off games moved the 6P Continents Diplo off
rating. A game whose table is none of the four (T10's three players, a duel
set up otherwise) is in no reading.

**From the verification games alone** (operator 2026-12-07: "civvis elo
rankings on home/ should be based only on the verification games played
against firaxis. not on self play", and "lets make lv 4 prince firaxis ai
baseline at 1000. everything else works off of that"). Every figure above
that is measured in Civilization VI still leans on self-play: a level is
placed by reading our seat at its twin's simulator rating, and an agent is
rated against the levels so placed. Home ranks by a second reading, `verified`,
that uses no simulator figure at all. In each category, the agents (a lane's
games are its twin's, as above) and the levels are fitted together from the
benchmark games of the last `VERIFIED_DAYS` days, on the model above (our
seat wins a game against `k` AIs rated `r` with probability
`s / (s + k * 10^(r / 400))`), with Lv 4 Prince held at 1000
(`BASELINE_LEVEL`, `BASELINE`): Civilization VI hands its own AI no bonus
there, and every other figure is measured from it. Each other player has the
pair of imaginary games `strategy_elo` gives every entrant, one won and one
lost, here against a player at the baseline, so one never beaten or never a
winner still has a finite rating, shown as a bound. A margin is the fit's
own, from the curvature of the likelihood. A category with no game against
Prince in the window cannot be measured from it, and has no figures; a
player whose games never lead to Prince's, through the games of the others,
has none either. The window is longer than the levels' week above because
the games are all the fit has: most are at Deity, and Prince, where every
game is a win, is met only a few times a week.
"""

from __future__ import annotations

import bisect
import datetime
import json
import math
import pathlib
import re
import subprocess
import sys

import home_rankings as ranks
import research_page

SLOT = re.compile(r'(<script type="application/json" id="elo-data">)(.*?)(</script>)', re.S)

#: The fits of the strategy Elo, in the source tree: the stock game's, and
#: the one played with the Diplomatic victory off (`strategy_elo --no-diplo`).
HISTORY = pathlib.Path("data/strategy_elo_history.json")
PUBLISHED = pathlib.Path("data/strategy_elo.json")
NO_DIPLO_HISTORY = pathlib.Path("data/strategy_elo_no_diplo_history.json")
NO_DIPLO_PUBLISHED = pathlib.Path("data/strategy_elo_no_diplo.json")
#: The named setups (`strategy_elo --setup`), a column each on Tournaments
#: (operator 2026-11-27: "6p Continents Online (Diplo off, Diplo on, science,
#: culture, religion, diplomacy, domination, score) , 2P Pangaea (religion
#: off, religion on). we can elo for each"), each with its published fit and
#: history. The benchmark games are 6P Continents Online, so the Firaxis levels
#: and the people's hot seat games are read beside the two of those whose
#: Diplomatic victory matches theirs (`True`: on, `False`: off). The setup
#: with the Diplomatic and the Religious victory both off (operator
#: 2026-12-06: "a third noncheating new table with 6P continents no diplo no
#: religion") is a kind of game `CONTROL` names too: once its own fit is
#: published, its benchmark games are read there, against it.
SETUPS = {
    "continents6_no_diplo": False, "continents6": True, "continents6_no_diplo_religion": None,
    "continents6_science": None, "continents6_culture": None,
    "continents6_religion": None, "continents6_diplomacy": None, "continents6_domination": None,
    "continents6_score": None, "pangaea2_no_religion": None, "pangaea2": None,
}
#: The table of win rates (`research_page.rate_table`) whose games each
#: Diplomatic switch's reading holds: six-player Continents games with the
#: Religious victory on.
TABLES = {True: "on", False: "off"}
#: The kinds of game Civilization VI is played at beyond the two above, a
#: column each on ELO Rankings: the table of win rates whose games it holds,
#: and the published setup whose fit stands for our seat's twin there until
#: the kind has a fit of its own, the nearest one played (the same players
#: and map, the Diplomatic or the Religious victory off as the games have
#: it). A kind that is a setup with its fit published is read at that fit,
#: under `setups`, and not here.
CONTROL = {
    "continents6_no_diplo_religion": ("religion_off", "continents6_no_diplo"),
    "pangaea2_domination": ("duel", "pangaea2_no_religion"),
}

#: The people's record on the ledger branch (`tools/people_elo.py`).
PEOPLE_REF = "refs/remotes/origin/ledger:people.jsonl"
#: `winner` on a line of the record the person won.
PERSON = "person"

#: How many agents the graph draws (operator: "the top 10 elo civvis ai agents").
TOP_AGENTS = 10

#: The levels rated from the benchmark: the levels it deals.
LEVELS = [4, 5, 6, 7, 8]

#: Our seat's lane to the roster agent that plays it in the simulator.
TWINS = {
    "science": "moonshot",
    "culture": "tourist",
    "religious": "holy",
    "religion": "holy",
    "diplomatic": "swing",
    "diplomacy": "swing",
    "domination": "siege",
}
#: The twin of a seat with no lane, or a lane no agent plays.
ADAPTIVE = "jack"

#: The Firaxis AIs at a six-player benchmark table, the count a game whose
#: result line names no player count is read with. A game's own table holds
#: `players - 1` AIs (`rivals_of`): the 2P Pangaea duels (T9 from 2026-12-01,
#: T11 from 2026-12-04, operator: "1/2 2P Pangaea Domination duels") are one
#: AI against our seat, and read as five they put a level's duel losses at
#: five times their weight.
RIVALS = 5


def rivals_of(ending: dict) -> int:
    """The Firaxis AIs at a game's table: its players less our one seat."""
    try:
        players = int(ending.get("players") or 0)
    except (TypeError, ValueError):
        players = 0
    return players - 1 if players >= 2 else RIVALS

#: The window a level's rating is fitted over, in days back from the newest
#: benchmark game, and the fewest games a point on its line is drawn from.
WINDOW_DAYS = 7
MIN_GAMES = 3

#: The reading from the verification games alone (`verified`): the level
#: every figure there is measured from and its rating, the days back from
#: the newest benchmark game it is fitted over, and its categories, a key
#: each as ELO Rankings' Civilization VI columns are keyed, with the table
#: of win rates whose games each holds (`benchmark_games`' `table`), in the
#: order those columns stand.
BASELINE_LEVEL = 4
BASELINE = 1000.0
VERIFIED_DAYS = 30
VERIFIED = {
    "continents6_no_diplo": "off", "continents6": "on",
    "continents6_no_diplo_religion": "religion_off", "pangaea2_domination": "duel",
}

#: Half-width of the 95% interval in standard deviations (`strategies::MARGIN_Z`).
MARGIN_Z = 1.96

LN = math.log(10) / 400


def strength(elo: float) -> float:
    return 10 ** (elo / 400)


def history(source: pathlib.Path, published_path: pathlib.Path = PUBLISHED,
            kept: pathlib.Path = HISTORY) -> list[dict]:
    """Every published fit, oldest first, the published file last when the
    history does not end at it yet."""
    try:
        points = json.loads((source / kept).read_text(encoding="utf-8"))["points"]
    except (OSError, ValueError, KeyError, TypeError):
        points = []
    try:
        published = json.loads((source / published_path).read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return points
    newest = {
        key: [round(float(r["elo"]), 1), round(float(r.get("margin95", MARGIN_Z * float(r.get("sd") or 0)))),
              r.get("bound") or ""]
        for key, r in (published.get("ratings") or {}).items()
    }
    if not points or points[-1].get("ratings") != newest:
        at = points[-1]["at"] if points else ""
        points = [*points, {"at": at, "tables": published.get("tables"), "ratings": newest,
                            "ladder": published.get("ladder") or {}}]
    return points


def stamp(text: str) -> datetime.datetime | None:
    try:
        return datetime.datetime.strptime(text, "%Y-%m-%dT%H:%M:%SZ")
    except (TypeError, ValueError):
        return None


def in_force(points: list[dict], at: datetime.datetime) -> dict:
    """The fit published last before `at`: the first one for a game older than every fit."""
    times = [stamp(p.get("at")) or datetime.datetime.min for p in points]
    return points[max(0, bisect.bisect_right(times, at) - 1)]


def twin(target: object) -> str:
    return TWINS.get(str(target or "").lower(), ADAPTIVE)


def said_of(summary: dict) -> tuple:
    """A run's Diplomatic switch and its table of win rates, as its summary
    says them: one reading of the ledger for both."""
    return research_page.diplomatic(summary), research_page.rate_table(summary)


def benchmark_games(source: pathlib.Path, rows: list[dict] | None = None, switch=None, tables=None) -> list[dict]:
    """The benchmark's games at the levels rated: when each began, its level,
    whether our seat won, the twin of the lane it played, whether the
    Diplomatic victory was on (`diplo`; `None` when the game's run summary
    does not say), and the category it was played in (`table`, the table of
    win rates it stands in: `on`, `off`, `religion_off` or `duel`; `None`
    for a game that stands in none). `switch` answers each run's switch
    (`research_page.switches`) and `tables` its table
    (`research_page.tables_of`), asked of the run a game ended in and, where
    that one does not say, of its first, as Win Analytics asks it; with
    neither given both are read off the ledger in one pass, and with the
    switch alone a game is the six-player game of its switch (`TABLES`). A
    table with two of our agents at it (its row names both, `A+B`) is left
    out: either winning was a win there."""
    rows = ranks.results(source) if rows is None else rows
    if not rows:
        return []
    if switch is None and tables is None:
        read: dict[tuple, dict] = {}

        def both(tags: list[str]) -> dict:
            if tuple(tags) not in read:
                read[tuple(tags)] = research_page.summaries(source, tags, said_of)
            return read[tuple(tags)]

        switch = lambda tags: {tag: on for tag, (on, _) in both(tags).items() if on is not None}  # noqa: E731
        tables = lambda tags: {tag: name for tag, (_, name) in both(tags).items() if name}  # noqa: E731
    elif switch is None:
        switch = lambda tags: research_page.switches(source, tags)  # noqa: E731
    specs = json.loads((source / research_page.TOURNAMENTS).read_text(encoding="utf-8")).get("tournaments") or []
    games: dict[str, tuple] = {}
    # Asked with no switches, as Win Analytics asks (`tournament_games`): a
    # category told apart by its switches (the benchmark's duels) is held by
    # its tags and its table, and `tables` puts each game in its own.
    for series in ranks.tournament_series(rows, specs, detail=True, enforce_victories=False) or []:
        for key, ending in series["played"]:
            level = ranks.level(ending.get("difficulty"))
            at = research_page.started(key, ending)
            if level in LEVELS and at and "+" not in str(ending.get("civ") or ""):
                games[key] = (ending, {"at": at, "level": level, "won": ending["outcome"] == "win",
                                       "twin": twin(ending.get("target")), "rivals": rivals_of(ending)})
    asked = sorted({tag for key, (ending, _) in games.items() for tag in (ending.get("tag") or key, key)})
    known = switch(asked)
    stands = tables(asked) if tables is not None else None
    for key, (ending, game) in games.items():
        on = known.get(ending.get("tag") or key, known.get(key))
        game["diplo"] = bool(on) if on is not None else None
        game["table"] = (TABLES.get(game["diplo"]) if stands is None
                         else stands.get(ending.get("tag") or key, stands.get(key)))
    return sorted((game for _, game in games.values()), key=lambda g: g["at"])


def fit_level(games: list[tuple]) -> dict | None:
    """One level's rating from its games, each `(twin elo, twin margin, won,
    rivals)`: our seat against `rivals` AIs at the level (`RIVALS` when a
    game names none)."""
    if not games:
        return None
    games = [(g[0], g[1], g[2], g[3] if len(g) > 3 else RIVALS) for g in games]
    prior = sum(g[0] for g in games) / len(games)
    wins = sum(1 for g in games if g[2])

    def slope(r: float) -> float:
        # d(log likelihood)/dr, in units of ln(10)/400: expected wins less
        # wins, and the imaginary pair against the average twin.
        expected = sum(1 / (1 + k * strength(r - a)) for a, _, _, k in games)
        return expected - wins + (1 - strength(r - prior)) / (1 + strength(r - prior))

    low, high = prior - 2000, prior + 2000
    for _ in range(80):
        mid = (low + high) / 2
        if slope(mid) > 0:
            low = mid
        else:
            high = mid
    r = (low + high) / 2
    info = sum(q * (1 - q) for q in (1 / (1 + k * strength(r - a)) for a, _, _, k in games))
    pair = strength(r - prior)
    info += 2 * pair / (1 + pair) ** 2
    own = MARGIN_Z / (LN * math.sqrt(info))
    twins = sum(g[1] for g in games) / len(games)
    return {
        "elo": round(r, 1),
        "margin": round(math.hypot(own, twins)),
        "bound": "upper" if wins == len(games) else "lower" if wins == 0 else "",
        "games": len(games),
        "wins": wins,
    }


def people_games(source: pathlib.Path, text: str | None = None) -> list[dict] | None:
    """The people's games, oldest first: when each began, who played, the
    agents they met, whether the person won, and whether the Diplomatic
    victory was on (`None` when the line does not say). `None` when this
    clone's ledger holds no people's record. A line that names no person, no
    agent or no winner is not a game."""
    if text is None:
        try:
            shown = subprocess.run(["git", "-C", str(source), "show", PEOPLE_REF], capture_output=True, check=False)
        except OSError:
            return None
        if shown.returncode != 0:
            return None
        text = shown.stdout.decode("utf-8", "replace")
    games = []
    for line in text.splitlines():
        try:
            row = json.loads(line)
        except ValueError:
            continue
        if not isinstance(row, dict):
            continue
        began = stamp(row.get("at")) or stamp(row.get("ended"))
        met = [str(a) for a in row.get("agents") or [] if a]
        name = str(row.get("person") or "").strip()
        if not (began and met and name and row.get("winner")):
            continue
        on = row.get("diplomatic")
        games.append({"at": began, "person": name, "agents": met, "won": row["winner"] == PERSON,
                      "diplo": on if isinstance(on, bool) else None, "tag": row.get("tag")})
    return sorted(games, key=lambda g: (g["at"], str(g["tag"])))


def fit_person(tables: list[tuple[list[float], float, bool]]) -> dict | None:
    """One person's rating from their games, each `(the agents' elos, the
    agents' margin, won)`: the rating at which their expected wins equal
    their wins, with the imaginary pair against the average agent met. It is
    the fit of any one seat against rivals of known rating, and an agent's
    benchmark games in Civilization VI are fitted by it too (`seats`), the
    rivals five AIs at the level's rating."""
    if not tables:
        return None
    met = [a for rivals, _, _ in tables for a in rivals]
    prior = sum(met) / len(met)
    wins = sum(1 for _, _, won in tables if won)

    def chance(r: float, rivals: list[float]) -> float:
        return 1 / (1 + sum(strength(a - r) for a in rivals))

    def slope(r: float) -> float:
        # d(log likelihood)/dr, in units of ln(10)/400: wins less expected
        # wins, and the imaginary pair against the average agent.
        return wins - sum(chance(r, rivals) for rivals, _, _ in tables) + 1 - 2 * chance(r, [prior])

    low, high = prior - 2000, prior + 2000
    for _ in range(80):
        mid = (low + high) / 2
        if slope(mid) > 0:
            low = mid
        else:
            high = mid
    r = (low + high) / 2
    info = sum(q * (1 - q) for q in (chance(r, rivals) for rivals, _, _ in tables))
    pair = chance(r, [prior])
    info += 2 * pair * (1 - pair)
    own = MARGIN_Z / (LN * math.sqrt(info))
    theirs = sum(m for _, m, _ in tables) / len(tables)
    return {
        "elo": round(r, 1),
        "margin": round(math.hypot(own, theirs)),
        # Never beaten: at least this. Never won: at most.
        "bound": "lower" if wins == len(tables) else "upper" if wins == 0 else "",
        "games": len(tables),
        "wins": wins,
    }


def people(games: list[dict], points: list[dict]) -> list[dict]:
    """Each person rated from their games, strongest first. A game against
    an agent the fit in force does not rate is left out, and so is a person
    with no game left."""
    if not games or not points:
        return []
    tables: dict[str, list] = {}
    seen: dict[str, dict] = {}
    for game in games:
        ratings = in_force(points, game["at"]).get("ratings") or {}
        rivals = [ratings.get(agent) for agent in game["agents"]]
        if not all(rivals):
            continue
        margin = math.sqrt(sum(float(r[1] or 0) ** 2 for r in rivals) / len(rivals))
        tables.setdefault(game["person"], []).append(([float(r[0]) for r in rivals], margin, game["won"]))
        kept = seen.setdefault(game["person"], {"met": set(), "last": game["at"]})
        kept["met"].update(game["agents"])
        kept["last"] = max(kept["last"], game["at"])
    out = []
    for name, mine in tables.items():
        out.append({"name": name, **fit_person(mine), "met": sorted(seen[name]["met"]),
                    "last": seen[name]["last"].strftime("%Y-%m-%dT%H:%M:%SZ")})
    return sorted(out, key=lambda person: (-person["elo"], person["name"]))


def rated(games: list[dict], points: list[dict]) -> dict[int, list[tuple[float, float, bool, int]]]:
    """Each game as its level's fit reads it, by level: `(twin elo, twin
    margin, won, rivals)`."""
    out: dict[int, list] = {}
    for game in games:
        ratings = in_force(points, game["at"]).get("ratings") or {}
        elo = ratings.get(game["twin"]) or ratings.get(ADAPTIVE)
        if elo:
            out.setdefault(game["level"], []).append((float(elo[0]), float(elo[1] or 0), game["won"],
                                                      int(game.get("rivals") or RIVALS)))
    return out


def seats(games: list[dict], levels: list[dict], names: dict[str, dict[str, str]] | None = None) -> list[dict]:
    """Our agents rated in Civilization VI itself, strongest first: each
    agent from the benchmark games its lane played (`games`, the window the
    levels are rated over), every game a table of the agent and its `rivals` AIs
    at the level's rating now (`levels`, as `firaxis` rated them). `levels`
    under each agent is its record level by level, `[level, games, wins]`,
    the highest first. A game at a level with no rating is left out, and so
    is an agent with no game left."""
    now = {level["level"]: level["now"] for level in levels if level.get("now")}
    tables: dict[str, list] = {}
    record: dict[str, dict[int, list[int]]] = {}
    for game in games:
        met = now.get(game["level"])
        if not met:
            continue
        tables.setdefault(game["twin"], []).append(
            ([float(met["elo"])] * int(game.get("rivals") or RIVALS), float(met["margin"] or 0), game["won"]))
        tally = record.setdefault(game["twin"], {}).setdefault(game["level"], [0, 0])
        tally[0] += 1
        tally[1] += 1 if game["won"] else 0
    out = []
    for key, mine in tables.items():
        shown = (names or {}).get(key, {"name": key, "tilt": ""})
        out.append({"id": key, "name": shown["name"], "tilt": shown["tilt"], "now": fit_person(mine),
                    "levels": [[level, *record[key][level]] for level in sorted(record[key], reverse=True)]})
    return sorted(out, key=lambda agent: (-agent["now"]["elo"], agent["id"]))


def firaxis(games: list[dict], points: list[dict], names: dict[str, dict[str, str]] | None = None) -> dict | None:
    """The Firaxis levels: rated now, and a point a day. And our agents rated
    against them (`seats`), each from its own games of the window, named from
    the roster (`names`)."""
    if not games or not points:
        return None
    to = games[-1]["at"]
    window = datetime.timedelta(days=WINDOW_DAYS)
    first = games[0]["at"].date()
    # The end of each day the benchmark played, and the newest game itself.
    ends = []
    day = first
    while datetime.datetime.combine(day, datetime.time()) <= to:
        ends.append(min(datetime.datetime.combine(day + datetime.timedelta(days=1), datetime.time()), to))
        day += datetime.timedelta(days=1)
    levels = []
    for level in LEVELS[::-1]:
        mine = [g for g in games if g["level"] == level]
        series = []
        for end in ends:
            # A day's window ends as the day does; the newest point's takes
            # in the newest game.
            if end == to:
                inside = [g for g in mine if to - window < g["at"] <= to]
            else:
                inside = [g for g in mine if end - window <= g["at"] < end]
            if len(inside) < MIN_GAMES:
                continue
            fitted = fit_level(rated(inside, points).get(level, []))
            if fitted:
                series.append([end.strftime("%Y-%m-%dT%H:%M:%SZ"), fitted["elo"], fitted["margin"],
                               fitted["bound"], fitted["games"]])
        now = fit_level(rated([g for g in mine if to - window < g["at"] <= to], points).get(level, []))
        if not now and not series:
            continue
        levels.append({
            "level": level,
            "name": ranks.CIV6_RUNGS[level - 1].title(),
            "now": now,
            "series": series,
            "twins": sorted({g["twin"] for g in mine if to - window < g["at"] <= to}),
        })
    if not levels:
        return None
    # The AIs at these games' table: five at six players, one in a duel (the
    # count most of the window's games were played with).
    met = [int(g.get("rivals") or RIVALS) for g in games if to - window < g["at"] <= to]
    return {
        "to": to.strftime("%Y-%m-%dT%H:%M:%SZ"),
        "days": WINDOW_DAYS,
        "games": sum(1 for g in games if to - window < g["at"] <= to),
        "all_games": len(games),
        "rivals": max(sorted(set(met)), key=met.count) if met else RIVALS,
        "levels": levels,
        "agents": seats([g for g in games if to - window < g["at"] <= to], levels, names),
        "twins": TWINS | {"": ADAPTIVE},
    }


def solved(matrix: list[list[float]], vector: list[float]) -> list[float]:
    """`x` with `matrix @ x == vector`, by elimination: the fits here have a
    handful of players, and the matrix is the curvature of a likelihood with
    every player's imaginary pair in it, so it is never singular."""
    n = len(vector)
    rows = [list(row) + [vector[i]] for i, row in enumerate(matrix)]
    for col in range(n):
        pivot = max(range(col, n), key=lambda r: abs(rows[r][col]))
        rows[col], rows[pivot] = rows[pivot], rows[col]
        for r in range(n):
            if r != col and rows[r][col]:
                f = rows[r][col] / rows[col][col]
                rows[r] = [a - f * b for a, b in zip(rows[r], rows[col])]
    return [rows[i][n] / rows[i][i] for i in range(n)]


def fit_verified(games: list[dict]) -> dict | None:
    """Our agents and the Firaxis levels rated together from their games in
    Civilization VI alone, Lv 4 Prince held at `BASELINE`: `None` when no
    game in `games` was against Prince. Each game is our agent (`twin`)
    against `rivals` AIs at `level`, won or not. Every player but Prince has
    the imaginary pair, one game won and one lost against a player at the
    baseline. A player whose games never lead to Prince's is left out: the
    games say nothing of where it stands from Prince. Returns the levels
    highest first and the agents strongest first, each `elo`, `margin`,
    `bound`, `games` and `wins`, a level's wins being our seat's against it,
    and an agent's record level by level, `[level, games, wins]`."""
    anchor = ("level", BASELINE_LEVEL)
    links: dict[tuple, set] = {}
    for g in games:
        a, b = ("agent", g["twin"]), ("level", g["level"])
        links.setdefault(a, set()).add(b)
        links.setdefault(b, set()).add(a)
    if anchor not in links:
        return None
    reached, todo = {anchor}, [anchor]
    while todo:
        for other in links[todo.pop()] - reached:
            reached.add(other)
            todo.append(other)
    tables = [(("agent", g["twin"]), ("level", g["level"]), int(g.get("rivals") or RIVALS), bool(g["won"]))
              for g in games if ("agent", g["twin"]) in reached]
    free = sorted(reached - {anchor}, key=lambda p: (p[0], str(p[1])))
    at = {p: i for i, p in enumerate(free)}
    elo = {p: BASELINE for p in reached}
    curve: list[list[float]] = []
    for _ in range(100):
        slope = [0.0] * len(free)
        curve = [[0.0] * len(free) for _ in free]

        def meet(us: tuple, them: tuple, k: int, won: bool) -> None:
            # Our side wins with probability 1 / (1 + k * 10^((them - us) / 400)).
            p = 1 / (1 + k * strength(elo[them] - elo[us]))
            sides = [(p_, s) for p_, s in ((us, 1), (them, -1)) if p_ in at]
            for p_, s in sides:
                slope[at[p_]] += s * ((1 if won else 0) - p) * LN
                for q_, t in sides:
                    curve[at[p_]][at[q_]] += s * t * p * (1 - p) * LN * LN

        for us, them, k, won in tables:
            meet(us, them, k, won)
        for p_ in free:
            q = 1 / (1 + strength(BASELINE - elo[p_]))
            slope[at[p_]] += (1 - 2 * q) * LN
            curve[at[p_]][at[p_]] += 2 * q * (1 - q) * LN * LN
        step = solved(curve, slope)
        for p_ in free:
            elo[p_] += max(-400.0, min(400.0, step[at[p_]]))
        if max((abs(s) for s in step), default=0) < 1e-6:
            break
    spread = [solved(curve, [1.0 if i == j else 0.0 for i in range(len(free))])[j] for j in range(len(free))]
    played: dict[tuple, list[int]] = {}
    record: dict[str, dict[int, list[int]]] = {}
    for us, them, _, won in tables:
        for p_, scored in ((us, won), (them, won)):
            tally = played.setdefault(p_, [0, 0])
            tally[0] += 1
            tally[1] += 1 if scored else 0
        mine = record.setdefault(us[1], {}).setdefault(them[1], [0, 0])
        mine[0] += 1
        mine[1] += 1 if won else 0

    def rating(p_: tuple) -> dict:
        n, wins = played[p_]
        if p_ == anchor:
            return {"elo": BASELINE, "margin": 0, "bound": "", "games": n, "wins": wins, "baseline": True}
        # An agent never beaten is at least its figure; a level our seat
        # always beat is at most its own, and the other way round.
        never_lost, never_won = (wins == n, wins == 0) if p_[0] == "agent" else (wins == 0, wins == n)
        return {"elo": round(elo[p_], 1), "margin": round(MARGIN_Z * math.sqrt(max(spread[at[p_]], 0.0))),
                "bound": "lower" if never_lost else "upper" if never_won else "", "games": n, "wins": wins}

    levels = [{"level": p_[1], "name": ranks.CIV6_RUNGS[p_[1] - 1].title(), **rating(p_)}
              for p_ in sorted((p_ for p_ in reached if p_[0] == "level"), key=lambda p_: -p_[1])]
    ours = [{"id": p_[1], **rating(p_), "levels": [[n, *record[p_[1]][n]] for n in sorted(record[p_[1]], reverse=True)]}
            for p_ in reached if p_[0] == "agent"]
    return {"levels": levels, "agents": sorted(ours, key=lambda a: (-a["elo"], a["id"]))}


def verified(games: list[dict], names: dict[str, dict[str, str]] | None = None) -> dict:
    """Every category (`VERIFIED`) from its own benchmark games of the last
    `VERIFIED_DAYS` days back from the newest benchmark game of any, rated
    by `fit_verified`, the agents named from the roster (`names`): `None` for
    a category with no game in the window, and a category with no game
    against Prince keeps its count with no figures."""
    if not games:
        return {key: None for key in VERIFIED}
    to = max(g["at"] for g in games)
    since = to - datetime.timedelta(days=VERIFIED_DAYS)
    out: dict[str, dict | None] = {}
    for key, table in VERIFIED.items():
        mine = [g for g in games if g.get("table") == table and since < g["at"] <= to]
        if not mine:
            out[key] = None
            continue
        fitted = fit_verified(mine) or {"levels": [], "agents": []}
        for agent in fitted["agents"]:
            shown = (names or {}).get(agent["id"], {"name": agent["id"], "tilt": ""})
            agent["name"], agent["tilt"] = shown["name"], shown["tilt"]
        met = [int(g.get("rivals") or RIVALS) for g in mine]
        out[key] = {"to": to.strftime("%Y-%m-%dT%H:%M:%SZ"), "days": VERIFIED_DAYS, "games": len(mine),
                    "rated": sum(a["games"] for a in fitted["agents"]),
                    "rivals": max(sorted(set(met)), key=met.count), "baseline": BASELINE_LEVEL, **fitted}
    return out


def agents(source: pathlib.Path, points: list[dict]) -> list[dict]:
    """The top agents by the newest fit, each with its rating at every fit."""
    if not points:
        return []
    names = ranks.roster(source)
    newest = points[-1].get("ratings") or {}
    ids = [key for key in newest if not key.startswith("civ6:")]
    ids.sort(key=lambda key: -newest[key][0])
    out = []
    for key in ids[:TOP_AGENTS]:
        shown = names.get(key, {"name": key, "tilt": ""})
        series = [[p["at"], *p["ratings"][key]] for p in points if key in (p.get("ratings") or {}) and p.get("at")]
        out.append({"id": key, "name": shown["name"], "tilt": shown["tilt"], "series": series})
    return out


def simulator(points: list[dict]) -> list[dict]:
    """The simulator's Difficulty dial at the levels rated: the stand-in's
    ladder in the newest fit, and where a fit keeps no ladder, the stand-ins
    it rated as entrants. A setup's fit (`strategy_elo --setup`) seats only
    the stand-in at Prince, the scale's anchor, so its one rung is read there
    and ELO Rankings shows Prince in every column (operator 2026-11-28: "fill
    out as completely as possible")."""
    if not points:
        return []
    ladder = points[-1].get("ladder") or {}
    ratings = points[-1].get("ratings") or {}
    out = []
    for level in LEVELS[::-1]:
        rung = ranks.CIV6_RUNGS[level - 1]
        rated = ratings.get(f"civ6:{rung}")
        if rung in ladder:
            margin = (rated or [0, 0])[1]
            out.append({"level": level, "name": rung.title(), "elo": ladder[rung], "margin": margin})
        elif rated:
            out.append({"level": level, "name": rung.title(), "elo": rated[0], "margin": rated[1]})
    return out


def reading(source: pathlib.Path, points: list[dict], published: pathlib.Path, games: list[dict] | None,
            played: list[dict] | None = None) -> dict:
    """One reading of every figure: the agents of one fit's history, its
    simulator ladder, the Firaxis levels from the benchmark games played
    the same way (`games`, already split; `None` when the ledger could not be
    read) with the agents rated in those games, and the people from their
    games played that way (`played`)."""
    return {
        "people": people(played or [], points),
        "strategies": ranks.strategies(source, published),
        "agents": agents(source, points),
        "simulator": simulator(points),
        "fits": len(points),
        "firaxis": firaxis(games, points, ranks.roster(source)) if games is not None else None,
    }


def record(source: pathlib.Path) -> dict | None:
    """The record, or `None` when there are no ratings to show: the stock
    reading (every victory on) at the top level, and under `off` the one with
    the Diplomatic victory switched off, or `None` for a revision from before
    that fit was published."""
    points = history(source)
    if not points:
        return None
    try:
        games = benchmark_games(source)
    except (OSError, ValueError, KeyError, TypeError, AttributeError) as error:
        print(f"elo_page: no Firaxis levels from the benchmark ({error})", file=sys.stderr)
        games = None
    # Each game in the reading of its own category: the six-player games
    # with the Religious victory on by their Diplomatic switch, and the other
    # two kinds (`CONTROL`) apart, in neither.
    by_table = (lambda name: [g for g in games if g.get("table") == name]) if games is not None else (lambda name: None)
    split = {on: by_table(name) for on, name in TABLES.items()} if games is not None else {}
    met = people_games(source) or []
    played = {on: [g for g in met if g["diplo"] is on] for on in (True, False)}
    out: dict = reading(source, points, PUBLISHED, split.get(True), played[True])
    off = history(source, NO_DIPLO_PUBLISHED, NO_DIPLO_HISTORY)
    out["off"] = reading(source, off, NO_DIPLO_PUBLISHED, split.get(False), played[False]) if off else None
    # Each named setup whose fit is published, read the same way.
    out["setups"] = {}
    for name, diplo in SETUPS.items():
        published = pathlib.Path(f"data/strategy_elo_{name}.json")
        fits = history(source, published, pathlib.Path(f"data/strategy_elo_{name}_history.json"))
        if fits:
            # A kind of game of its own (`CONTROL`) brings its own games.
            own = by_table(CONTROL[name][0]) if name in CONTROL else split.get(diplo) if diplo is not None else None
            out["setups"][name] = reading(source, fits, published, own,
                                          played[diplo] if diplo is not None else None)
    # The kinds of game no setup is fitted for, each from its own games
    # against the nearest setup's fit of our seat's twin (`fit`).
    out["control"] = {}
    names = ranks.roster(source)
    for name, (table, setup) in CONTROL.items():
        if name in out["setups"]:
            continue
        fits = history(source, pathlib.Path(f"data/strategy_elo_{setup}.json"),
                       pathlib.Path(f"data/strategy_elo_{setup}_history.json"))
        rated_there = firaxis(by_table(table), fits, names) if fits and games is not None else None
        if rated_there:
            out["control"][name] = {"fit": setup, "firaxis": rated_there}
    # Benchmark games whose run does not say how the Diplomatic victory was
    # set: in neither reading.
    out["unswitched"] = sum(1 for g in games if g["diplo"] is None) if games is not None else 0
    # Home's ranking: every category from its games in Civilization VI
    # alone, Lv 4 Prince the baseline at 1000, no simulator figure read.
    out["verified"] = verified(games, names) if games is not None else None
    return out


def fill(page: str, data: dict | None) -> str | None:
    """The page with its slot filled, or `None` when it has no slot."""
    text = json.dumps(data, ensure_ascii=False, separators=(",", ":")).replace("<", "\\u003c")
    filled, count = SLOT.subn(lambda m: m[1] + text + m[3], page, count=1)
    return filled if count else None


def main(argv: list[str]) -> int:
    if len(argv) not in (2, 3):
        print(__doc__, file=sys.stderr)
        return 2
    data = record(pathlib.Path(argv[1]))
    if len(argv) == 2:
        json.dump(data, sys.stdout, ensure_ascii=False, indent=2)
        print()
        return 0
    page = pathlib.Path(argv[2])
    filled = fill(page.read_text(encoding="utf-8"), data)
    if filled is None:
        print(f"elo_page: {page} has no elo slot; left as it is", file=sys.stderr)
        return 0
    page.write_text(filled, encoding="utf-8")
    if data is None:
        print(f"elo_page: no figures to write into {page}", file=sys.stderr)
    else:
        levels = (data.get("firaxis") or {}).get("levels") or []
        off = data.get("off") or {}
        apart = ", ".join(f"{name} {len(view['firaxis']['levels'])} levels from {view['firaxis']['games']} games"
                          for name, view in (data.get("control") or {}).items())
        print(f"elo_page: wrote {len(data['agents'])} agents over {data['fits']} fits, "
              f"{len(data.get('people') or []) + len(off.get('people') or [])} people's ratings and "
              f"{len(levels)} Firaxis levels into {page}; diplo off: {len(off.get('agents') or [])} agents over "
              f"{off.get('fits', 0)} fits and {len((off.get('firaxis') or {}).get('levels') or [])} levels"
              + (f"; {apart}" if apart else ""),
              file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
