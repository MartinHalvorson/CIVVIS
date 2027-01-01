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
(`TWINS`: Science is MoonshotFactory, Religion LeapOfFaith, and so on; a seat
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
are LeapOfFaith's), in the same window as the levels' rating now. Each is a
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
scale and stands in the Elo table among them. Their games are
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

**Home's scoreboard** (operator 2026-12-08: "we should have a noncheating elo
section on home as teh default and user can check cheating to include the
cheating as well (they can uncheck noncheating if they want).. lv 4 prince
is 1000 for all elo scales. 4 cols: 6P continenst (all (often diplo), no
diplo (often religion), no diplo or religion (often science or culture)),
and 2P domination or score only. we want all civvis ai strategies,
eventually all tested 0-4 cheat level. the firaxis ai effectively
prince-deity is cheat lv 0-4. we should also add in the top civ strategy
mods (rhai and real strategy at least) tested at cheat lv 0-4 ... only can
count official games played against firaxis ai (single player or hotseat
setups). should have dev elo in the ranking as well. dev is from my play.
should have dev+<ai strategy> as an option too for the overall gameplay of
me starting games and having ai close out the game. something like
Dev+HolyRoller"). `scoreboard` is that reading with a row for every player
and a column for each category, and every player's place on the Scale of
Cheating, which the page's two checks filter on. To hold all of them the
reading's fit is the table model itself (`fit_tables`): a table is its
players, each with its seats, and the one that won, a player winning with
probability its seats times `10^(elo / 400)` over the table's sum. Our one
seat against `k` AIs is the formula above. Who sat in our seat is a player
of its own (`side`): the lane's agent with no bonus, that agent given AI
bonuses (`cheat`, a hot seat table's `--agent-cheat-level`), a person, or a
centaur (a person with an agent closing their game out, below); and so is
what the AIs played (`rival`): Civilization VI's own at its level, or that
AI on a mod there.
Four readers bring the official games the benchmark does not hold:
`mod_games` (the conductor's series against the mods, by its tags),
`table_games` (the tables two of our agents shared with four AIs, T13),
`hotseat_games` (verified unattended free-for-alls outside tournaments) and
`official_games` (the people's games with Firaxis AI at the table). They join
the benchmark's in `verified`.

**Centaur games** (operator 2026-12-09: "we shall use the term centaur to
describe games started by a human and finished out by centaur. we should
also denote the turn the switchover happened, adjusted to online speed. so
dev-54-holyroller could be a game started by dev and played to turn 54 and
handed over then to holyroller. on our home/ elo chart, we should have an
option to check "include centaur games" and add the centaur games into the
elo table"). A game a person began and an agent closed out is a centaur
game, and whoever played it is a centaur: the person, the turn they handed
over at and the agent that took over, `dev-54-leapoffaith`, a player of its
own (`side`, `centaur_name`). The turn is the line's `taken_over` `turn` in
the game's own speed, counted at Online speed (`online_turn`, by Civilization
VI's cost ratio, the engine's `GameSpeed::cost_percent`): Standard's turn
108 is Online's 54. The same person handing the same agent the game at
another turn is another centaur. Home's scoreboard lists the centaurs under
its third check, "Include centaur games", off when the page opens; they are
placed as a person is, so listing them moves no other figure.

**Only the strategies Civilization VI can test** (operator 2026-12-12:
"remove the civvis ai strats we cannot properly test for. we should only
have testable strategies in the elo rankings"). An official game seats the
live decider on a victory lane or on none, and that seat is rated as the
roster agent that plays it (`TWINS`, `ADAPTIVE`): MoonshotFactory, CultureShock,
LeapOfFaith, SwingVote, SiegeTheDay, RunUpTheScore, ForwardSettle, HammerTime
and JackOfAllTrades. Those are the
strategies the site ranks (`TESTABLE`, `listed`), in the one Elo table
(`beta/scoreboard/`, on Home, Tournaments and ELO Rankings) and on the graph. The roster's
others (ByTheBook, OldGuard, TrainingWheels) are genomes of
the simulator alone. No game in Civilization VI seats one, so nothing can
rate it against the Firaxis AI, and it has no row and no line, in Firaxis
play or in self-play; the record names them under `unlisted`. `strategy_elo` still rates all of them in the simulator
(`data/strategy_elo.json`, `docs/ELO.md`), where the game picks its agents
from: only the site's rankings leave them out.
"""

from __future__ import annotations

import bisect
import datetime
import functools
import json
import math
import pathlib
import re
import statistics
import subprocess
import sys

import fill_cache
import home_rankings as ranks
import page_slot
import research_page

SLOT = page_slot.named("elo-data")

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
#: All difficulty/cheat levels the Scale of Cheating supports (`data/cheat_scale.json`:
#: Lv 4 Prince .. Lv 8 Deity plus Lv 9 Deity+1 and Lv 10 Deity+2).
CHEAT_LEVELS = range(4, 11)

#: Our seat's lane to the roster agent that plays it in the simulator.
TWINS = {
    "science": "moonshot",
    "culture": "tourist",
    "religious": "holy",
    "religion": "holy",
    "diplomatic": "swing",
    "diplomacy": "swing",
    "domination": "siege",
    "score": "tally",
    "production": "foundry",
    "expansion": "forward",
}
#: The twin of a seat with no lane, or a lane no agent plays.
ADAPTIVE = "jack"
#: When the live Score lane took RunUpTheScore's plan. The 189 Score games of
#: 2026-11-12 to 11-16 were played without it, so they stay the adaptive
#: seat's, as they were read until now.
POINTS_PLAN_AT = datetime.datetime(2026, 12, 31)
#: The strategies the Elo tables list (operator 2026-12-12: "remove the
#: civvis ai strats we cannot properly test for. we should only have testable
#: strategies in the elo rankings"): the ones a seat in Civilization VI is
#: rated as, a lane's twin each and the seat with no lane. Any other
#: strategy of the roster plays in the simulator alone, where no official
#: game against the Firaxis AI can test its Elo.
TESTABLE = frozenset({*TWINS.values(), ADAPTIVE})


def listed(strategies: dict | None) -> dict | None:
    """A published fit's Player strategies ranking (`ranks.strategies`) with
    the agents the Elo tables list, the testable ones (`TESTABLE`), and
    every rung: the others' rows are left out, and nothing else changes."""
    if not strategies:
        return strategies
    return {**strategies, "rows": [row for row in strategies.get("rows") or []
                                   if row.get("kind") != "agent" or row.get("id") in TESTABLE]}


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
#: Thirty days, the window `VERIFIED_DAYS` and Win Analytics' tables read:
#: at seven (until 2026-12-22) a category held 26 to 49 games for five
#: levels, so the ledger of 2026-12-22 gave Deity +-302, Emperor and King
#: bounds of +-421 and +-370, and Immortal, with no game that week, no figure
#: and a place under Prince. Over thirty days the same category holds 493
#: games: Deity +-170, Immortal 1590 +-209, Emperor +-195, King +-207.
WINDOW_DAYS = 30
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
#: Strategies whose assigned victory lane is switched off in a category's
#: setup (`tools/scoreboard_scheduler.py`, `COLUMN_SPECS`).
DISABLED_AGENTS: dict[str, frozenset[str]] = {
    "on": frozenset(),
    "off": frozenset({"swing"}),
    "religion_off": frozenset({"swing", "holy"}),
    "duel": frozenset({"moonshot", "tourist", "holy", "swing"}),
}
#: When `release_disabled_target` (#7028, `d093009aee2`) landed on `main`:
#: single-seat games dealt a disabled victory switch to the adaptive planner
#: (`jack`) before turn 1, including 2P duels because `DUEL_VICTORIES` leaves
#: Score on. Earlier disabled-lane games stayed on a dead target and are
#: dropped; games from this timestamp onward are attributed to `jack`.
DISABLED_ADAPT_AT = datetime.datetime(2026, 12, 12, 8, 37, 13)


def disabled_lane(game: dict) -> bool:
    """Whether a single-seat game was dealt a victory lane turned off in its category."""
    if game.get("seats") or game.get("person"):
        return False
    return game.get("twin") in DISABLED_AGENTS.get(str(game.get("table") or ""), frozenset())


def resolve_disabled_lane(game: dict) -> dict | None:
    """Return the game as played for disabled-lane single-seat games: `None`
    before `DISABLED_ADAPT_AT` (#7028), or re-attributed to `jack` from that
    timestamp onward."""
    if not disabled_lane(game):
        return game
    began = game.get("at")
    if not isinstance(began, datetime.datetime) or began < DISABLED_ADAPT_AT:
        return None
    return {**game, "twin": "jack"}

#: Home's scoreboard (`scoreboard`): its columns, a category of `VERIFIED`
#: each, in the operator's order (2026-12-08: "4 cols: 6P continenst (all
#: (often diplo), no diplo (often religion), no diplo or religion (often
#: science or culture)), and 2P domination or score only").
SCOREBOARD = ("continents6", "continents6_no_diplo", "continents6_no_diplo_religion", "pangaea2_domination")
#: The mods of Civilization VI's AI the scoreboard rates, by their name in
#: the rival mod registry (`tools/civ6_control/rival_mods.py`), as the
#: scoreboard names them: the top AI mods tested in T12 and T13 (`real-strategy`,
#: `rhai`, `rhai-5`, `ai-plus`). Mods without audited extra AI cheats sit on the
#: Scale of Cheating by their Civilization VI difficulty level (`level - 4`);
#: mods with built-in AI-only cheats carry their adjusted steps in
#: `MOD_CHEAT_LEVELS`. Operator 2026-12-13: "please add rhai v5.2beta to our
#: testing setup. send it through the full elo benchmarking as well. rh seems
#: the most active of the other modders so it would be good to hve his existing
#: version and new version both up." Difficulty mods and other bonus-only mods
#: remain in no reading.
#: Each name carries the version the games were played against: the pin's
#: `label` in the registry, which `tools/test_civ6_rival_mods.py` holds this to.
MODS = {
    "real-strategy": "Real Strategy v2.3.1",
    "rhai": "RHAI v3.2.8",
    "rhai-5": "RHAI v5.222 Beta",
    "rhai-fair": "RHAI v3.2.8 Fair",
    "rhai-5-fair": "RHAI v5.222 Fair",
    "ai-plus": "AI+ (2019-03-15)",
}
#: The mods with a row at every level, rated yet or not (operator: "the top
#: civ strategy mods (rhai and real strategy at least) tested at cheat lv
#: 0-4", and 2026-12-13: both RHAI v3.2.8 and RHAI v5.222 Beta up).
MODS_LISTED = ("rhai", "rhai-5", "real-strategy")
#: The mods with a row at Prince, rated yet or not, and elsewhere where rated:
#: both RHAI versions with what they hand only their AI players taken out
#: (operator 2026-12-24: "yes non cheating RHAI should be on the table";
#: `tools/civ6_control/rival_fair.py`). At Prince the scale of cheating reads 0, so
#: these are the RHAI rows of the Non-cheating table.
MODS_AT_PRINCE = ("rhai-fair", "rhai-5-fair")
#: Scale of Cheating levels (0–6, `docs/CHEAT_SCALE.md`) for AI mods that grant
#: AI-only rules changes on top of Civilization VI's difficulty ladder. Any mod
#: or level absent here uses the game's own rung (`level - BASELINE_LEVEL`).
#:
#: Audited against each pinned mod's files under default single-player Gathering
#: Storm settings:
#: - Real Strategy v2.3.1 (`real-strategy`, +0 steps -> 0–4): no AI-only rules
#:   changes (AI preference lists and Lua Great Work activation under base rules).
#: - AI+ (`ai-plus`, +0 steps -> 0–4): no AI-only yield/unit/combat bonuses
#:   (shared diplomacy/warmonger threshold tweaks in `diplomacy.xml` apply to all
#:   players, plus AI behavior trees in `core.xml`).
#: - RHAI v3.2.8 and v5.222 Beta (`rhai`, `rhai-5`, +1 step each -> 1–5): both
#:   hand their AI players bonuses from Prince up, on top of the difficulty's.
#:   Counted in Gold a turn against what one difficulty step is worth to the same
#:   rivals in our real games, v3 comes to about half a step to one, v5 to about
#:   two thirds of one to one and a quarter (`docs/CHEAT_SCALE.md`, "How a mod's
#:   steps are counted"). Until 2026-12-24 v5 stood at +2, by judgement.
#: - The same two without those bonuses (`rhai-fair`, `rhai-5-fair`, +0 steps ->
#:   0–4): `tools/rival_mod_audit.py` finds no AI-only bonus left in either.
MOD_CHEAT_LEVELS: dict[str, dict[int, int]] = {
    "rhai": {4: 1, 5: 2, 6: 3, 7: 4, 8: 5},
    "rhai-5": {4: 1, 5: 2, 6: 3, 7: 4, 8: 5},
}
#: Short Firaxis difficulty handicap summary per rung (Lv 4–8), used in mod
#: cheat-star hover explanations (`docs/CHEAT_SCALE.md`).
_FIRAXIS_RUNG_HINTS: dict[int, str] = {
    4: "Prince (0): +8% Sci/Cul/Faith, +20% Prod/Gold, +10% XP",
    5: "King (1): +16% Sci/Cul/Faith, +40% Prod/Gold, +1 CS, +20% XP, +1 Warrior, +1 Builder",
    6: "Emperor (2): +24% Sci/Cul/Faith, +60% Prod/Gold, +2 CS, +30% XP, +2 Warriors, +1 Builder, +1 Settler",
    7: "Immortal (3): +32% Sci/Cul/Faith, +80% Prod/Gold, +3 CS, +40% XP, +3 Warriors, +2 Builders, +1 Settler",
    8: "Deity (4): +40% Sci/Cul/Faith, +100% Prod/Gold, +4 CS, +50% XP, +4 Warriors, +2 Builders, +2 Settlers",
}
#: Hover explanations for every rated AI mod on the Scale of Cheating: any rules
#: changes that alter AI performance beyond the base rules everyone plays by.
MOD_CHEAT_NOTES: dict[str, dict[int, str]] = {
    "real-strategy": {
        4: f"{_FIRAXIS_RUNG_HINTS[4]}. Real Strategy v2.3.1 makes no AI-only rules changes or cheats (AI preference lists, strategies and Great Work activation under normal rules only).",
        5: f"{_FIRAXIS_RUNG_HINTS[5]}. Real Strategy v2.3.1 adds no extra AI-only rules changes or cheats (AI preference lists and Great Work activation only).",
        6: f"{_FIRAXIS_RUNG_HINTS[6]}. Real Strategy v2.3.1 adds no extra AI-only rules changes or cheats (AI preference lists and Great Work activation only).",
        7: f"{_FIRAXIS_RUNG_HINTS[7]}. Real Strategy v2.3.1 adds no extra AI-only rules changes or cheats (AI preference lists and Great Work activation only).",
        8: f"{_FIRAXIS_RUNG_HINTS[8]}. Real Strategy v2.3.1 adds no extra AI-only rules changes or cheats (AI preference lists and Great Work activation only).",
    },
    "ai-plus": {
        4: f"{_FIRAXIS_RUNG_HINTS[4]}. AI+ adds no AI-only bonuses. It tweaks shared diplomacy rules for all players (130% warmonger decay, +12 peace cap, war/peace thresholds) plus AI behavior trees.",
        5: f"{_FIRAXIS_RUNG_HINTS[5]}. AI+ adds no extra AI-only bonuses; shared diplomacy/warmonger threshold tweaks apply to all players.",
        6: f"{_FIRAXIS_RUNG_HINTS[6]}. AI+ adds no extra AI-only bonuses; shared diplomacy/warmonger threshold tweaks apply to all players.",
        7: f"{_FIRAXIS_RUNG_HINTS[7]}. AI+ adds no extra AI-only bonuses; shared diplomacy/warmonger threshold tweaks apply to all players.",
        8: f"{_FIRAXIS_RUNG_HINTS[8]}. AI+ adds no extra AI-only bonuses; shared diplomacy/warmonger threshold tweaks apply to all players.",
    },
    "rhai": {
        4: "Prince (0) + 1 mod step. RHAI v3.2.8 AI-only rules changes: units cost 1 less Gold a turn to keep (2 less from Feudalism, 4 from Cold War), 35% off upgrades in Gold and resources, -20% strategic unit cost, each Luxury serves 1 more city, +1 a turn from each strategic source (+2 Niter; more with later techs), free permanent Rationalism at Ideology, +30% Aqueduct/Spaceport & +40% Canal production, +10 captured-city Loyalty, +1 Builder movement, small policy and belief yields, 2 free AA Guns per Spaceport, and free capital AA Gun/SAM at late techs (plus shared diplomacy/fuel tweaks).",
        5: f"{_FIRAXIS_RUNG_HINTS[5]} + 1 mod step. RHAI v3.2.8 base AI cheats (cheaper upkeep and upgrades, Luxuries that serve 1 more city, extra strategics, free Rationalism, policy/belief yields, Spaceport AA Guns) plus +2 Oil a source from the Classical era (+10 cap) and +1 extra AA Gun per Spaceport.",
        6: f"{_FIRAXIS_RUNG_HINTS[6]} + 1 mod step. RHAI v3.2.8 base AI cheats plus +1–2 a strategic source from the Classical era (+20 cap) and +4 extra AA Guns per Spaceport.",
        7: f"{_FIRAXIS_RUNG_HINTS[7]} + 1 mod step. RHAI v3.2.8 base AI cheats plus Luxuries that serve a 2nd extra city at Economics, +3–7 a strategic source from the Classical era (+70 cap), 2 free tech Builders (Mil Eng & Industrialization), and +1 free Supply Convoy per Spaceport.",
        8: f"{_FIRAXIS_RUNG_HINTS[8]} + 1 mod step. RHAI v3.2.8 Immortal cheats plus extra Apprenticeship free Builder, +7 extra AA Guns & +2 Supply Convoys per Spaceport, and free AA Gun/SAM on late buildings/projects.",
    },
    "rhai-5": {
        4: "Prince (0) + 1 mod step. RHAI v5.222 Beta AI-only rules changes: units cost 1 less Gold a turn to keep (2 less from Feudalism, 4 from Cold War), cheaper bought units (30% off from Medieval, 50% from Modern, 35–50% off Settlers, 20–35% off Builders, 75% off to replace a lost unit), 45% off upgrades in Gold and 35% in resources (up to 95%/85% with military cards), -20% strategic unit cost, ~25–40% Corps/Army discounts, +30–100% Aqueduct/Spaceport/Canal/Nuclear production, each Luxury serves 1 more city, +1 a turn from each strategic source (+2 Niter; more with later techs), Siege Move-and-Shoot, +1–3 spy levels & +2 spy escape, free permanent Rationalism, auto-themed museums/wonders, +10 captured Loyalty, +1 Builder move, Encampment buildings on credit, and a free Monumentality Settler.",
        5: f"{_FIRAXIS_RUNG_HINTS[5]} + 1 mod step. RHAI v5.222 Beta base AI cheats (cheaper units, upgrades and upkeep, Siege Move-and-Shoot, Luxuries that serve 1 more city, extra strategics, spy boosts, free Rationalism, Corps/Army discounts) plus +8% Tourism and +2 Oil a source from the Classical era (+10 cap).",
        6: f"{_FIRAXIS_RUNG_HINTS[6]} + 1 mod step. RHAI v5.222 Beta base AI cheats plus +16% Tourism, +1–2 a strategic source from the Classical era (+20 cap), early building-triggered Builders, 2 free tech Builders, and +2 Military Engineer charges.",
        7: f"{_FIRAXIS_RUNG_HINTS[7]} + 1 mod step. RHAI v5.222 Beta base AI cheats plus Settlers from Gov Plaza / Diplomatic Quarter buildings and Builders from IZ / Commercial Hub / Harbor buildings (paid for out of the unvaulted Gold), Luxuries that serve a 2nd extra city at Economics, +34% Tourism, +3–7 a strategic source from the Classical era (+70 cap), and +1 Supply Convoy per Spaceport.",
        8: f"{_FIRAXIS_RUNG_HINTS[8]} + 1 mod step. RHAI v5.222 Beta Immortal cheats plus +42% Tourism, extra Apprenticeship free Builder, and +2 Supply Convoys per Spaceport.",
    },
}

#: What the bonus-free RHAI builds are, said once and used at every level.
_FAIR_NOTES: dict[str, str] = {
    "rhai-fair": "RHAI v3.2.8 with everything it hands only its AI players taken out (cheaper upkeep and upgrades, extra strategics and Amenities, free Builders, policy and belief yields). Its AI plans and preferences are as published.",
    "rhai-5-fair": "RHAI v5.222 Beta with everything it hands only its AI players taken out, and its own Multiplayer Mode at \"Safe: + AI planning\", where no script moves Gold, units or buildings for the AI. That also leaves out its scripted buying and settling, so it loses more than its bonuses.",
}
MOD_CHEAT_NOTES.update({
    mod: {level: f"{hint}. {_FAIR_NOTES[mod]}" for level, hint in _FIRAXIS_RUNG_HINTS.items()}
    for mod in MODS_AT_PRINCE
})


def mod_cheat(mod: str, level: int) -> int:
    """Place an AI mod at `level` on the Scale of Cheating (0–6)."""
    if level in MOD_CHEAT_LEVELS.get(mod, {}):
        return MOD_CHEAT_LEVELS[mod][level]
    offset = MOD_CHEAT_LEVELS.get(mod, {}).get(BASELINE_LEVEL, 0)
    return level - BASELINE_LEVEL + offset


def mod_cheat_note(mod: str, level: int) -> str | None:
    """Hover explanation for a mod's rules changes on the Scale of Cheating."""
    return MOD_CHEAT_NOTES.get(mod, {}).get(level)
#: The series of our one seat against five AIs on a mod (T12, "Top
#: strategies vs AI mods", played by the host's conductor beside T11): no
#: tournament the site lists, so its games are read here by their tags.
MOD_SERIES = {"start": "civvis-t12-", "end": "civvis-t13-", "prefix": "civvis-t12-", "indefinite": True, "match": {}}
#: The person with a row whether rated yet or not (operator: "should have
#: dev elo in the ranking as well. dev is from my play").
DEV = "dev"
#: `winner` on a line of the people's record a Firaxis AI seat won
#: (`tools/people_elo.py`).
FIRAXIS = "firaxis"
#: The kinds of player the people's record seats (`side`): a person, and a
#: centaur, a person with an agent closing their game out.
PEOPLE = ("person", "centaur")
#: Civilization VI's cost ratio at each game speed (`GameSpeeds.CostMultiplier`,
#: the engine's `GameSpeed::cost_percent`, which `elo_page_test.py` holds this
#: to): Standard charges twice what Online does, so the same point of a game
#: comes at twice the turn. A centaur's handover turn is counted at Online's.
SPEED_COST_PERCENT = {"GAMESPEED_ONLINE": 50, "GAMESPEED_QUICK": 67, "GAMESPEED_STANDARD": 100,
                      "GAMESPEED_EPIC": 150, "GAMESPEED_MARATHON": 300}
#: The speed a line that names none was played at (`game_speed.DEFAULT_SPEED`).
ONLINE = "GAMESPEED_ONLINE"
#: `victory` on a line of the people's record for a game the person left
#: unfinished, read by its `standing` (`tools/people_elo.py`, `standing_row`).
STANDING = "standing"
#: The six victories' switches, as a seat event names them, and each one's
#: victory type: a line of the people's record lists the types switched off.
VICTORY_TYPES = {"conquest": "VICTORY_CONQUEST", "score": "VICTORY_SCORE", "diplomatic": "VICTORY_DIPLOMATIC",
                 "religious": "VICTORY_RELIGIOUS", "technology": "VICTORY_TECHNOLOGY", "culture": "VICTORY_CULTURE"}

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


@functools.lru_cache(maxsize=4096)
def stamp(text: str) -> datetime.datetime | None:
    try:
        return datetime.datetime.strptime(text, "%Y-%m-%dT%H:%M:%SZ")
    except (TypeError, ValueError):
        return None


_IN_FORCE_CACHE: dict[int, tuple[list[dict], list[datetime.datetime]]] = {}


def in_force(points: list[dict], at: datetime.datetime) -> dict:
    """The fit published last before `at`: the first one for a game older than every fit."""
    key = id(points)
    cached = _IN_FORCE_CACHE.get(key)
    if cached is not None and cached[0] is points and len(cached[1]) == len(points):
        times = cached[1]
    else:
        times = [stamp(p.get("at")) or datetime.datetime.min for p in points]
        if len(_IN_FORCE_CACHE) > 32:
            _IN_FORCE_CACHE.clear()
        _IN_FORCE_CACHE[key] = (points, times)
    return points[max(0, bisect.bisect_right(times, at) - 1)]


def online_turn(turn: object, speed: object = None) -> int | None:
    """`turn` of a game at `speed`, counted at Online speed: the turn at which
    an Online game reaches the same point, by the cost ratio
    (`SPEED_COST_PERCENT`), half a turn rounded up. A game that names no speed
    was played at Online. `None` for no turn, or a speed with no ratio here."""
    if isinstance(turn, bool):
        return None
    try:
        turn = int(turn)
    except (TypeError, ValueError):
        return None
    percent = SPEED_COST_PERCENT.get(str(speed or ONLINE).strip().upper())
    if turn < 0 or not percent:
        return None
    return max(1, int(turn * SPEED_COST_PERCENT[ONLINE] / percent + 0.5)) if turn else 0


def rung_name(level: int) -> str:
    """The rung's display name (`Deity`, or `Deity+1` / `Deity+2` past Lv 8)."""
    top = len(ranks.CIV6_RUNGS)
    return ranks.CIV6_RUNGS[level - 1].title() if 1 <= level <= top else f"{ranks.CIV6_RUNGS[-1].title()}+{level - top}"


def level_name(level: int) -> str:
    """Civilization VI's level as a player's name says it, `Lv 8 (Deity)`, and
    the two steps past Deity as `Lv 9 (Deity+1)`: `strategies::level_name`."""
    return f"Lv {level} ({rung_name(level)})"


def player_name(level: int, who: str, version: str | None = None) -> str:
    """How every player is named (operator 2026-12-24: "lets standardize the
    player naming format to "Lv 8 (Deity) CIVVIS HolyRoller" or "Lv 4 (Prince)
    RHAI v5.222 Beta" or "Lv 6 (Emperor) Firaxis". like that for all players.
    so it is easily apparent what cheat level each player gets, who made the
    AI, and anything else relevant"): the level whose AI bonuses it gets
    (Prince's for none), who made it and which AI it is, and its version."""
    return " ".join(part for part in (level_name(level), who, version) if part)


def version(at: object) -> str | None:
    """A day as CIVVIS's version, `20261224`, and January 5, 2027 as `20270105`
    (operator 2026-12-24: "maybe we should version civvis too", then "lets use
    20261224 instead of 26-12-24"): a time, or a text that begins with one.
    `strategies::version_date` in the viewer."""
    day = re.match(r"(\d{4})-(\d\d)-(\d\d)", at.isoformat() if hasattr(at, "isoformat") else str(at or ""))
    return "".join(day.groups()) if day else None


def centaur_name(person: str, turn: int | None, agent: str) -> str:
    """A centaur as it is named (operator 2026-12-09: "dev-54-holyroller"):
    the person, the Online turn they handed over at (`?` where the line does
    not say) and the agent that took over, lower case, joined by hyphens."""
    return f"{person}-{'?' if turn is None else turn}-{agent}".lower()


def twin(target: object, at: datetime.datetime | None = None) -> str:
    """The roster agent that played a seat's lane, in a game begun `at`."""
    lane = str(target or "").lower()
    if lane == "score" and at is not None and at < POINTS_PLAN_AT:
        return ADAPTIVE
    return TWINS.get(lane, ADAPTIVE)


def said_of(summary: dict) -> tuple:
    """A run's Diplomatic switch, its table of win rates and the AI mods its
    rivals played (`rival_mods`, empty for Civilization VI's own AI), as its
    summary says them: one reading of the ledger for all three."""
    mods = summary.get("rival_mods")
    return (research_page.diplomatic(summary), research_page.rate_table(summary),
            tuple(str(m) for m in mods) if isinstance(mods, list) else ())


def benchmark_games(source: pathlib.Path, rows: list[dict] | None = None, switch=None, tables=None,
                    mods=None) -> list[dict]:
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
    out: either winning was a win there.

    `mods` answers the AI mods each run's rivals played (its summary's
    `rival_mods`; read with the rest when neither `switch` nor `tables` is
    given). A benchmark game against one mod the scoreboard rates carries it
    (`mod`): its rival is that mod at the level (`rival`), not Civilization
    VI's own AI, and `record` reads it with the mods' games. A game against
    several mods, or one the scoreboard does not rate, is left out. Mod games
    belong to T12 (`MOD_SERIES`), but the scoreboard's conductor dealt them
    under T11's tags on 2026-12-11 and Home filed five as Firaxis Lv 4-5
    games while their mod cells stayed empty."""
    rows = ranks.results(source) if rows is None else rows
    if not rows:
        return []
    if switch is None and tables is None:
        read: dict[tuple, dict] = {}

        def both(tags: list[str]) -> dict:
            if tuple(tags) not in read:
                read[tuple(tags)] = research_page.summaries(source, tags, said_of)
            return read[tuple(tags)]

        switch = lambda tags: {tag: on for tag, (on, _, _) in both(tags).items() if on is not None}  # noqa: E731
        tables = lambda tags: {tag: name for tag, (_, name, _) in both(tags).items() if name}  # noqa: E731
        if mods is None:
            mods = lambda tags: {tag: told for tag, (_, _, told) in both(tags).items() if told}  # noqa: E731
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
                                       "twin": twin(ending.get("target"), at), "rivals": rivals_of(ending)})
    asked = sorted({tag for key, (ending, _) in games.items() for tag in (ending.get("tag") or key, key)})
    known = switch(asked)
    stands = tables(asked) if tables is not None else None
    against = mods(asked) if mods is not None and asked else {}
    out = []
    for key, (ending, game) in games.items():
        on = known.get(ending.get("tag") or key, known.get(key))
        game["diplo"] = bool(on) if on is not None else None
        game["table"] = (TABLES.get(game["diplo"]) if stands is None
                         else stands.get(ending.get("tag") or key, stands.get(key)))
        met = [str(m) for m in against.get(ending.get("tag") or key, against.get(key)) or ()]
        if met:
            if len(met) > 1 or met[0] not in MODS:
                continue
            game["mod"] = met[0]
        out.append(game)
    return sorted(out, key=lambda g: g["at"])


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
        if not (began and met and name and row.get("winner")) or row.get("firaxis"):
            # A table with Civilization VI's own AI at it is read with the
            # verification games (`official_games`), not against the agents'
            # simulator ratings.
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
    games = [resolved for g in games if (resolved := resolve_disabled_lane(g)) is not None]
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


def side(game: dict) -> tuple:
    """Who played our seat in a game: a person (`person`), a centaur (a
    person who began it and handed it over on Online turn `handover` to an
    agent that closed it out, `closer`: `dev-54-leapoffaith`), or the agent of
    its lane (`twin`) with the AI bonuses it was given (`cheat`, the steps
    over Prince; none unless the game says)."""
    if game.get("person"):
        return (("centaur", game["person"], game.get("handover"), game["closer"]) if game.get("closer")
                else ("person", game["person"]))
    return ("agent", game["twin"], int(game.get("cheat") or 0))


def rival(game: dict) -> tuple:
    """The AI a game was played against: Civilization VI's own at the game's
    level, or that AI on a mod (`mod`) there."""
    return ("mod", game["mod"], game["level"]) if game.get("mod") else ("level", game["level"])


def table_of(game: dict) -> tuple[list[tuple[tuple, int]], tuple]:
    """A game as the fit reads it: who sat at its table, each player with
    its seats, and which of them won. A game of our one seat is that seat
    and its `rivals` AIs; a table of several of ours (`seats`, with its
    `winner`) is as it says."""
    if game.get("seats"):
        return [(tuple(player), int(count)) for player, count in game["seats"]], tuple(game["winner"])
    us, them = side(game), rival(game)
    return [(us, 1), (them, int(game.get("rivals") or RIVALS))], us if game["won"] else them


#: What the leaderboard's fit takes for granted of two players before it reads
#: a game, as standard deviations in Elo (`kin`). `side` and `step` are left
#: wide, so the games alone say how far our strategies stand from the AIs and
#: how much a level is worth. The other four say how alike near relations are,
#: and were set on the games to 2026-12-22, wider than the likeliest values
#: (120, 350, 40, 100), so that the margins err to the wide side
#: (docs/ELO.md, "Levels climb in steps").
KIN = {
    "side": 1000.0,   # the AIs all together, and our strategies all together
    "step": 500.0,    # one level of the AI's bonuses, the same for every level
    "walk": 200.0,    # how far a single step may differ from the common one
    "mod": 500.0,     # a mod from Civilization VI's own AI at the same levels
    "own": 100.0,     # a mod at one level, from the steps of the ladder
    "agent": 130.0,   # one strategy from the others
    "fair": 300.0,    # a mod without its AI-only bonuses, from that mod
}

#: A mod whose AI plans as another's and lacks only the bonuses that one hands
#: its AI players: the two are one planner, so what the games say of the one
#: says something of the other (`kin`). Until 2026-12-29 the fit took them for
#: strangers, and two games won against each left them at 904 ± 811.
BONUS_FREE_OF = {"rhai-fair": "rhai", "rhai-5-fair": "rhai-5"}


def kin(p_: tuple, q_: tuple) -> float:
    """How much two players' ratings go together before any game is read: the
    covariance of a ladder. An AI at a level (`level`, or a `mod` there) is
    Prince and a step for each level over it, the steps alike and not the
    same; a mod is that ladder moved by one amount of its own, and a little
    more at each level; a mod without its bonuses (`BONUS_FREE_OF`) stands
    near the mod it is made from; a strategy is one of a group, and with AI
    bonuses (`cheat`) climbs the same steps."""
    steps = lambda player: player[2] if player[0] == "agent" else player[-1] - BASELINE_LEVEL  # noqa: E731
    a, b = steps(p_), steps(q_)
    ours, theirs = p_[0] == "agent", q_[0] == "agent"
    shared = KIN["step"] ** 2 * a * b + KIN["walk"] ** 2 * min(a, b)
    if ours == theirs:
        shared += KIN["side"] ** 2
    if p_[0] == q_[0] == "mod":
        if BONUS_FREE_OF.get(p_[1], p_[1]) == BONUS_FREE_OF.get(q_[1], q_[1]):
            shared += KIN["mod"] ** 2
        if p_[1] == q_[1] and p_[1] in BONUS_FREE_OF:
            shared += KIN["fair"] ** 2
    elif ours and p_[:2] == q_[:2]:
        shared += KIN["agent"] ** 2
    if p_ == q_ and p_[0] == "mod":
        shared += KIN["own"] ** 2
    return shared


def fit_tables(tables: list[tuple[list[tuple[tuple, int]], tuple]], anchor: tuple,
               held: dict[tuple, float] | None = None,
               apart: dict[tuple, float] | None = None,
               alike=None,
               held_se: dict[tuple, float] | None = None) -> tuple[dict, list] | None:
    """Every player whose tables lead to `anchor`'s, rated together with
    `anchor` placed at `BASELINE`: each player's `(elo, 95% margin)`, and the
    tables the fit read. `None` when no table seats `anchor`. A table is its
    players, each with its seats, and the one that won; a player wins with
    probability its seats times `10^(elo / 400)` over the table's sum, the
    model `strategy_elo` fits, which for one seat against `k` of another is
    `1 / (1 + k * 10^((them - us) / 400))`.

    When `held` is empty, EVERY player — including `anchor` — gets the same
    symmetric 1-win / 1-loss imaginary pair against a neutral ghost reference
    at `BASELINE` so zero-win or zero-loss anchors (such as Lv 4 Prince) are
    treated identically to every other player; ratings are then shifted so
    `anchor` sits at `BASELINE`, and each player's 95% margin is computed from
    the exact contrast variance `(e_p - e_anchor)^T H^{-1} (e_p - e_anchor)`.

    When `held` is given, `held` players and `anchor` stand at their fixed
    figures so newly placed players sit on their scale and move none of them
    (the held ones are not in the answer, and margins are the placed player's
    alone, taking held figures as exact). Whatever a table carries after its
    winner (`fit_verified`'s mark of a standing's later choices) is kept on
    the tables it returns.

    `alike`, when given and nobody is held, takes the place of the imaginary
    pair: `alike(p, q)` is how much two players' ratings go together before a
    game is read (`kin`), so that what the games say of one says something of
    its near relations. The pair knows none: it draws every player, Deity as
    well as Prince, toward 1000, and leaves each to its own games.

    `apart`, when given and nobody is held, is filled with the standard error
    of the gap between each two players, `(p, q)`. It is not to be had from
    their margins, which are both measured from `anchor` and share its error:
    on 2026-12-23 two strategies at ±354 and ±348 stood 140 apart, ±94."""
    merged = []
    for groups, winner, *more in tables:
        seated: dict[tuple, int] = {}
        for player, count in groups:
            seated[player] = seated.get(player, 0) + count
        if winner in seated:
            merged.append((list(seated.items()), winner, *more))
    links: dict[tuple, set] = {}
    for groups, *_ in merged:
        for player, _ in groups:
            links.setdefault(player, set()).update(p_ for p_, _ in groups)
    held = dict(held or {})
    fixed = {anchor, *held}
    if not fixed & links.keys():
        return None
    reached = {p_ for p_ in fixed if p_ in links} | {anchor}
    todo = list(reached - {anchor} if anchor not in links else reached)
    while todo:
        for other in links[todo.pop()] - reached:
            reached.add(other)
            todo.append(other)
    kept = [table for table in merged if table[0][0][0] in reached]
    # Symmetric prior when no players are held: fit all reached players
    # (including `anchor`) symmetrically against a neutral ghost at BASELINE,
    # then translate so `anchor` sits at BASELINE with exact contrast SEs.
    # When `held` players fix the scale (placing people/centaurs), center each
    # free player's 1-win/1-loss ghost prior at the seat-weighted mean Elo of
    # the held opponents they actually faced rather than `BASELINE` (Prince):
    # otherwise beating Deity (1674) 1-0 gets pulled below Deity toward 1000.
    symmetric = not held and anchor in links
    free = sorted(reached if symmetric else (reached - fixed), key=lambda p: tuple(str(part) for part in p))
    at = {p: i for i, p in enumerate(free)}
    ghost_center: dict[tuple, float] = {}
    if not symmetric and held:
        opp_sum: dict[tuple, float] = {}
        opp_seats: dict[tuple, int] = {}
        for groups, *_ in kept:
            held_sum = sum(count * held[q_] for q_, count in groups if q_ in held)
            held_cnt = sum(count for q_, count in groups if q_ in held)
            if held_cnt <= 0:
                continue
            for p_, _ in groups:
                if p_ in at:
                    opp_sum[p_] = opp_sum.get(p_, 0.0) + held_sum
                    opp_seats[p_] = opp_seats.get(p_, 0) + held_cnt
        for p_ in free:
            ghost_center[p_] = opp_sum[p_] / opp_seats[p_] if opp_seats.get(p_) else BASELINE
    elo = {p: held.get(p, ghost_center.get(p, BASELINE)) for p in reached}
    if not symmetric:
        elo[anchor] = BASELINE
    curve: list[list[float]] = []
    prior = [[float(alike(p, q)) for q in free] for p in free] if symmetric and alike else None
    for _ in range(100):
        slope = [0.0] * len(free)
        curve = [[0.0] * len(free) for _ in free]
        for groups, winner, *_ in kept:
            weight = [count * strength(elo[p_] - BASELINE) for p_, count in groups]
            total = sum(weight)
            share = [w / total for w in weight]
            for i, (p_, _) in enumerate(groups):
                if p_ not in at:
                    continue
                slope[at[p_]] += ((1 if p_ == winner else 0) - share[i]) * LN
                for j, (q_, _) in enumerate(groups):
                    if q_ in at:
                        curve[at[p_]][at[q_]] += ((share[i] if i == j else 0.0) - share[i] * share[j]) * LN * LN
        if prior:
            # Newton on the games and the prior together, in the form that
            # never inverts the prior: (1 + KH) x = K(Hx + g).
            now = [elo[p_] - BASELINE for p_ in free]
            pull = [slope[i] + sum(h * x for h, x in zip(row, now)) for i, row in enumerate(curve)]
            curve = [[(1.0 if i == j else 0.0) + sum(k * h[j] for k, h in zip(row, curve)) for j in range(len(free))]
                     for i, row in enumerate(prior)]
            step = [x - y for x, y in zip(solved(curve, [sum(k * g for k, g in zip(row, pull)) for row in prior]), now)]
            largest = max((abs(s) for s in step), default=0)
            step = [s * min(1.0, 400.0 / largest) if largest else s for s in step]
        else:
            for p_ in free:
                center = ghost_center.get(p_, BASELINE)
                q = 1 / (1 + strength(center - elo[p_]))
                slope[at[p_]] += (1 - 2 * q) * LN
                curve[at[p_]][at[p_]] += 2 * q * (1 - q) * LN * LN
            step = solved(curve, slope)
        for p_ in free:
            elo[p_] += max(-400.0, min(400.0, step[at[p_]]))
        if max((abs(s) for s in step), default=0) < 1e-6:
            break
    if symmetric:
        # How the ratings' errors go together: the inverse of the curvature,
        # which with a prior is (1 + KH)^-1 K. A margin is of the distance to
        # `anchor`, whose own error is in it.
        spread = [solved(curve, [row[j] for row in prior] if prior else [1.0 if i == j else 0.0 for i in range(len(free))])
                  for j in range(len(free))]
        gap = lambda p_, q_: math.sqrt(max(  # noqa: E731
            spread[at[p_]][at[p_]] + spread[at[q_]][at[q_]] - 2.0 * spread[at[p_]][at[q_]], 0.0))
        shift = BASELINE - elo[anchor]
        ratings = {p_: (elo[p_] + shift, MARGIN_Z * gap(p_, anchor)) for p_ in free}
        ratings[anchor] = (BASELINE, 0.0)
        if apart is not None:
            apart.update({(p_, q_): gap(p_, q_) for p_ in free for q_ in free})
    else:
        spread = [solved(curve, [1.0 if i == j else 0.0 for i in range(len(free))])[j] for j in range(len(free))]
        if held_se and free:
            # Propagate uncertainty of held opponents (e.g. Deity's Elo margin)
            # into free players' variance via first-order delta / quadrature:
            # d(elo_free)/d(elo_q) = H^{-1} J_q where J_{pq} = sum_t s_p s_q LN^2.
            uncertain = [q_ for q_, se in held_se.items() if q_ in held and q_ != anchor and se > 0]
            if uncertain:
                q_at = {q_: idx for idx, q_ in enumerate(uncertain)}
                jacobian = [[0.0] * len(free) for _ in uncertain]
                for groups, *_ in kept:
                    weight = [count * strength(elo[p_] - BASELINE) for p_, count in groups]
                    total = sum(weight)
                    share = [w / total for w in weight]
                    for i, (p_, _) in enumerate(groups):
                        if p_ not in at:
                            continue
                        row_i = at[p_]
                        for j, (q_, _) in enumerate(groups):
                            if q_ in q_at:
                                jacobian[q_at[q_]][row_i] += share[i] * share[j] * LN * LN
                for q_idx, q_ in enumerate(uncertain):
                    col = jacobian[q_idx]
                    if any(col):
                        sens = solved(curve, col)
                        se_q = held_se[q_]
                        for i in range(len(free)):
                            spread[i] += (sens[i] * se_q) ** 2
        ratings = {p_: (elo[p_], MARGIN_Z * math.sqrt(max(spread[at[p_]], 0.0))) for p_ in free}
        ratings[anchor] = (BASELINE, 0.0)
    return ratings, kept


def leading(ratings: dict[tuple, tuple[float, float]], apart: dict[tuple, float]) -> dict | None:
    """The strategy rated first and how far behind it another has to be for
    the games to say so: `{"id", "gaps": {id: Elo}}`, or `None` with fewer
    than two of them rated. The strategies are the ones the scoreboard ranks,
    playing with no bonus. A gap wider than its figure is real at 95% over
    all pairwise comparisons among them (`K*(K-1)/2`), protecting against
    selecting the empirical leader from `K` candidates."""
    ours = sorted((p_ for p_ in ratings if p_[0] == "agent" and p_[1] in TESTABLE and not p_[2]),
                  key=lambda p_: (-ratings[p_][0], p_))
    if len(ours) < 2 or any((ours[0], p_) not in apart for p_ in ours):
        return None
    pairs = len(ours) * (len(ours) - 1) // 2
    wide = statistics.NormalDist().inv_cdf(1 - 0.05 / (2 * pairs))
    return {"id": ours[0][1], "gaps": {p_[1]: round(wide * apart[ours[0], p_]) for p_ in ours[1:]}}


def against_the_hardest(ratings: dict[tuple, tuple[float, float]], apart: dict[tuple, float]) -> dict | None:
    """How well each strategy's distance to the hardest Firaxis level rated
    is known: `{"level", "margins": {id: Elo}}`, 95% margins, or `None` with
    no strategy rated beside one. Both are measured from Prince and share
    most of their error, so this is far narrower than either's own margin."""
    level = max((p_[1] for p_ in ratings if p_[0] == "level"), default=BASELINE_LEVEL)
    margins = {p_[1]: round(MARGIN_Z * apart[p_, ("level", level)]) for p_ in ratings
               if p_[0] == "agent" and p_[1] in TESTABLE and not p_[2] and (p_, ("level", level)) in apart}
    return {"level": level, "margins": margins} if margins and level != BASELINE_LEVEL else None


def fit_verified(games: list[dict], cross_people: list[dict] | None = None) -> dict | None:
    """Every player rated together from their games in Civilization VI
    alone, Lv 4 Prince held at `BASELINE`: `None` when no game in `games`
    was against Prince. Each game is a table (`table_of`): our agent
    (`twin`) against `rivals` AIs at `level`, won or not, and where the game
    says so, a person or a centaur (a person with an agent closing the game
    out) in our seat, an agent given AI bonuses (`cheat`), the AIs on a mod (`mod`), or
    a table of several of ours (`seats`). Before a game is read, near
    relations are taken to be near in strength and nothing else is (`kin`). A player whose games never lead to Prince's is left out: the
    games say nothing of where it stands from Prince. A table with a person
    at it (`PEOPLE`) rates the person alone: the others are rated from the
    rest, and the person placed against their figures (see the comment
    below). When `cross_people` is given (a person's official games from
    other categories in the window), any person not already placed by
    `games` is placed onto this category's `held` scale from those games
    with `cross: True`, moving nobody else and adding nothing to `tables`.
    Returns the levels
    highest first and the agents that play with no bonus strongest first
    (`agents`), each `elo`, `margin`, `bound`, `games` and `wins`, a level's
    wins being our seats' against it, and an agent's record level by level,
    `[level, games, wins]`; then the agents given AI bonuses (`boosted`,
    each with its `cheat`), the AI on each mod at each level (`mods`), the
    people (`people`) and the centaurs (`centaurs`: a person, the Online turn
    they handed over at and the agent that closed out), each strongest first;
    how many tables the fit read (`tables`); which strategy leads, and how
    far ahead of each other one it has to be (`lead`, `leading`); and how well
    each one's distance to the hardest level is known (`hardest`)."""
    anchor = ("level", BASELINE_LEVEL)
    marked = [(*table_of(g), bool(g.get("stage"))) for g in games]
    people = lambda groups: any(p_[0] in PEOPLE for p_, _ in groups)  # noqa: E731
    apart: dict[tuple, float] = {}
    fitted = fit_tables([table for table in marked if not people(table[0])], anchor, apart=apart, alike=kin)
    ratings, read = fitted if fitted is not None else ({anchor: (BASELINE, 0.0)}, [])
    # A standing's later choices (`official_games`) are in the fit and in
    # nobody's games or wins: its first table is the game.
    tables = [(groups, winner) for groups, winner, stage in read if not stage]
    # The people's games place them on the scale the verification games
    # made and move no one else (operator 2026-12-07: the scoreboard is
    # "based only on the verification games played against firaxis"). A
    # player at a person's table with no figure of its own here is left out
    # of it, which under the table model is the ranking of the others; a
    # table it won says nothing of them.
    held = {p_: elo for p_, (elo, _) in ratings.items()}
    held_se = {p_: margin / MARGIN_Z for p_, (_, margin) in ratings.items() if margin > 0}
    theirs = []
    for groups, winner, stage in marked:
        if not people(groups):
            continue
        rated = [(p_, n) for p_, n in groups if p_ in held or p_[0] in PEOPLE]
        if winner in dict(rated) and len(rated) > 1:
            theirs.append((rated, winner, stage, groups))
    placed = fit_tables([table[:3] for table in theirs], anchor, held, held_se=held_se) if theirs else None
    if placed is not None:
        ratings.update({p_: figure for p_, figure in placed[0].items() if p_[0] in PEOPLE})
    elif fitted is None:
        return None
    # When a person has official games in other categories but none in this
    # one yet, place them onto this category's Prince-anchored scale against
    # the rivals rated here (operator 2026-12-13: "please add dev value for
    # all the cols"). Moves nobody else and adds nothing to this column's
    # game counts; native games in this category always take precedence.
    native_people = {p_ for p_ in ratings if p_[0] == "person"}
    cross_theirs = []
    cross_placed: set[tuple] = set()
    if fitted is not None and cross_people:
        for g in cross_people:
            groups, winner = table_of(g)
            stage = bool(g.get("stage"))
            if not any(p_[0] == "person" and p_ not in native_people for p_, _ in groups):
                continue
            rated = [(p_, n) for p_, n in groups if p_ in held or (p_[0] == "person" and p_ not in native_people)]
            if winner in dict(rated) and len(rated) > 1:
                cross_theirs.append((rated, winner, stage, groups))
        placed_cross = fit_tables([table[:3] for table in cross_theirs], anchor, held, held_se=held_se) if cross_theirs else None
        if placed_cross is not None:
            for p_, figure in placed_cross[0].items():
                if p_[0] == "person" and p_ not in native_people:
                    ratings[p_] = figure
                    cross_placed.add(p_)
    # Whether a person ever won or lost a table the fit read them at, a
    # standing's later choices too (the place they took ahead of the rest is
    # a table they won): what says their figure is a bound.
    reckoned: dict[tuple, list[int]] = {}
    for rated, winner, _, _ in theirs:
        for p_, _ in rated:
            if p_[0] in PEOPLE:
                tally = reckoned.setdefault(p_, [0, 0])
                tally[0] += 1
                tally[1] += 1 if p_ == winner else 0
    for rated, winner, _, _ in cross_theirs:
        for p_, _ in rated:
            if p_ in cross_placed:
                tally = reckoned.setdefault(p_, [0, 0])
                tally[0] += 1
                tally[1] += 1 if p_ == winner else 0
    played: dict[tuple, list[int]] = {}
    record: dict[tuple, dict[int, list[int]]] = {}
    # A person's game counts in their own record (the whole table, the
    # players left out of the fit too) and in no one else's.
    shown = [(groups, winner, None) for groups, winner in tables]
    shown += [(whole, winner, [p_ for p_, _ in whole if p_[0] in PEOPLE and p_ in ratings])
              for _, winner, stage, whole in theirs if not stage]
    cross_shown = [(whole, winner, [p_ for p_, _ in whole if p_ in cross_placed])
                   for _, winner, stage, whole in cross_theirs if not stage]
    for groups, winner, only in [*shown, *cross_shown]:
        if only == []:
            continue
        ours_won = winner[0] not in ("level", "mod")
        for p_, _ in groups:
            if only is not None and p_ not in only:
                continue
            tally = played.setdefault(p_, [0, 0])
            tally[0] += 1
            # An AI's wins are our seats' against it; a seat's are its own.
            tally[1] += 1 if (ours_won if p_[0] in ("level", "mod") else p_ == winner) else 0
        for them, _ in groups:
            if them[0] != "level":
                continue
            for us, _ in groups:
                if us[0] in ("level", "mod") or (only is not None and us not in only):
                    continue
                mine = record.setdefault(us, {}).setdefault(them[1], [0, 0])
                mine[0] += 1
                mine[1] += 1 if us == winner else 0

    def rating(p_: tuple) -> dict:
        n, wins = played.get(p_, (0, 0))
        if p_ == anchor:
            return {"elo": BASELINE, "margin": 0, "bound": "", "games": n, "wins": wins, "baseline": True}
        # A seat never beaten is at least its figure; an AI our seats
        # always beat is at most its own, and the other way round. Guard
        # against n == 0 (e.g. a player appearing only in `stage` tables).
        if p_ in reckoned:
            never_lost, never_won = (
                reckoned[p_][0] > 0 and reckoned[p_][1] == reckoned[p_][0],
                reckoned[p_][0] > 0 and reckoned[p_][1] == 0,
            )
        else:
            never_lost, never_won = (
                (n > 0 and wins == 0, n > 0 and wins == n)
                if p_[0] in ("level", "mod")
                else (n > 0 and wins == n, n > 0 and wins == 0)
            )
        return {"elo": round(ratings[p_][0], 1), "margin": round(ratings[p_][1]),
                "bound": "lower" if never_lost else "upper" if never_won else "", "games": n, "wins": wins}

    def met(p_: tuple) -> list[list[int]]:
        return [[n, *record[p_][n]] for n in sorted(record.get(p_) or {}, reverse=True)]

    def strongest(rows: list[dict], *then: str) -> list[dict]:
        return sorted(rows, key=lambda row: (-row["elo"], *(str(row.get(name)) for name in then)))

    of = lambda kind: [p_ for p_ in ratings if p_[0] == kind]  # noqa: E731
    levels = [{"level": p_[1], "name": rung_name(p_[1]), **rating(p_)}
              for p_ in sorted(of("level"), key=lambda p_: -p_[1])]
    return {
        "levels": levels,
        "agents": strongest([{"id": p_[1], **rating(p_), "levels": met(p_)} for p_ in of("agent") if not p_[2]], "id"),
        "boosted": strongest([{"id": p_[1], "cheat": p_[2], **rating(p_), "levels": met(p_)}
                              for p_ in of("agent") if p_[2]], "id", "cheat"),
        "mods": strongest([{"id": p_[1], "level": p_[2], **rating(p_)} for p_ in of("mod")], "id", "level"),
        "people": strongest([{"name": p_[1], **rating(p_), "levels": met(p_),
                              **({"cross": True} if p_ in cross_placed else {})} for p_ in of("person")], "name"),
        "centaurs": strongest([{"person": p_[1], "turn": p_[2], "id": p_[3], **rating(p_), "levels": met(p_)}
                               for p_ in of("centaur")], "person", "turn", "id"),
        "tables": len([only for _, _, only in shown if only != []]),
        "lead": leading(ratings, apart),
        "hardest": against_the_hardest(ratings, apart),
    }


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
    window = [g for g in games if since < g["at"] <= to]
    all_people = [g for g in window if any(p_[0] == "person" for p_, _ in table_of(g)[0])]
    out: dict[str, dict | None] = {}
    for key, table in VERIFIED.items():
        mine = [resolved for g in window if g.get("table") == table if (resolved := resolve_disabled_lane(g)) is not None]
        if not mine:
            out[key] = None
            continue
        other_people = [g for g in all_people if g.get("table") != table]
        fitted = fit_verified(mine, cross_people=other_people) or {
            "levels": [], "agents": [], "boosted": [], "mods": [], "people": [], "centaurs": [], "tables": 0,
        }
        # The newest game behind each rating: the version of CIVVIS it was
        # last rated on, which the scoreboard names it by. A person's games
        # place the person and move no agent, so they date none.
        last: dict[tuple, datetime.datetime] = {}
        # Keep each Hot Seat matchup visible within the same 30-day fit.
        # A game with three CIVVIS seats still has just one winner.
        matchups: dict[tuple, dict] = {}
        opponents = {("mod", m["id"], m["level"]) for m in fitted["mods"]}
        opponents.update(("level", r["level"]) for r in fitted["levels"])
        # Give a first result its context. Five copies of a mod at the same
        # table lost one game, and two builds can have identical evidence.
        single = {("mod", m["id"], m["level"]): m for m in fitted["mods"] if m["games"] == 1}
        single.update({("level", row["level"]): row for row in fitted["levels"] if row["games"] == 1 and not row.get("baseline")})
        for g in mine:
            groups, winner = table_of(g)
            seated = [player for player, _ in groups]
            peopled = any(player[0] in PEOPLE for player in seated)
            for player, count in groups:
                if g.get("hotseat") and player in opponents:
                    name = MODS[player[1]] if player[0] == "mod" else "Firaxis"
                    result = matchups.setdefault((player, g["hotseat"], count), {
                        "opponent": player_name(player[-1], name), "speed": g["hotseat"].removeprefix("GAMESPEED_").title(),
                        "ours": sum(n for p, n in groups if p[0] == "agent"), "theirs": count, "games": 0, "wins": 0,
                    })
                    result["games"] += 1
                    result["wins"] += int(winner[0] == "agent")
                if player[0] == "centaur" or not peopled:
                    last[player] = max(last.get(player, g["at"]), g["at"])
                if player in single and not peopled and not g.get("stage"):
                    agents = [(names or {}).get(p[1], {}).get("name", p[1]) for p in seated if p[0] == "agent"]
                    if agents:
                        seats = "1 seat" if count == 1 else f"{count} seats"
                        single[player]["matchup"] = f"{seats} against CIVVIS " + " and ".join(agents)
        for agent in [*fitted["agents"], *fitted["boosted"], *fitted["centaurs"]]:
            shown = (names or {}).get(agent["id"], {"name": agent["id"], "tilt": ""})
            agent["name"], agent["tilt"] = shown["name"], shown["tilt"]
            sat = (("centaur", agent["person"], agent.get("turn"), agent["id"]) if "person" in agent
                   else ("agent", agent["id"], int(agent.get("cheat") or 0)))
            if sat in last:
                agent["last"] = last[sat].strftime("%Y-%m-%d")
        for mod in fitted["mods"]:
            mod["name"] = MODS.get(mod["id"], mod["id"])
        # A standing's later choices are the same game (`official_games`).
        whole = [g for g in mine if not g.get("stage")]
        met = [sum(count for player, count in table_of(g)[0] if player[0] in ("level", "mod")) for g in whole]
        out[key] = {"to": to.strftime("%Y-%m-%dT%H:%M:%SZ"), "days": VERIFIED_DAYS, "games": len(whole),
                    "rated": fitted.pop("tables"),
                    "rivals": max(sorted(set(met)), key=met.count), "baseline": BASELINE_LEVEL, **fitted}
        if matchups:
            out[key]["hotseat"] = sorted(matchups.values(), key=lambda m: -m["games"])
    return out


def mod_games(source: pathlib.Path, rows: list[dict] | None, specs: list[dict] | None = None, said=None) -> list[dict]:
    """The games of our one seat in the mods' series (`MOD_SERIES`), as
    `benchmark_games` gives a game, each with the mod its AIs played (`mod`;
    `None` for a game of that series against Civilization VI's own AI). A
    game's mod and its category are its run summary's (`rival_mods`, the
    mods the run asked for, which a seat that does not report them active
    refuses; `research_page.rate_table`): a game whose summary is missing is
    left out, since nothing says what it met, and so is a game against a mod
    the scoreboard does not rate (`MODS`) or against several. `said` answers
    each run's `(category, mods)`; without it they are read off the ledger.
    Nothing is read while a tournament the site lists holds the series'
    tags: its games are the benchmark's then."""
    if not rows or any(str(spec.get(edge) or "") == MOD_SERIES["prefix"] for spec in specs or [] for edge in ("start", "prefix")):
        return []
    games: dict[str, tuple] = {}
    for series in ranks.tournament_series(rows, [MOD_SERIES], detail=True, enforce_victories=False) or []:
        for key, ending in series["played"]:
            level = ranks.level(ending.get("difficulty"))
            at = research_page.started(key, ending)
            if level in LEVELS and at and "+" not in str(ending.get("civ") or ""):
                games[key] = (ending, {"at": at, "level": level, "won": ending["outcome"] == "win",
                                       "twin": twin(ending.get("target"), at), "rivals": rivals_of(ending)})
    asked = sorted({tag for key, (ending, _) in games.items() for tag in (ending.get("tag") or key, key)})
    if said is None:
        said = lambda tags: research_page.summaries(  # noqa: E731
            source, tags, lambda summary: (research_page.rate_table(summary), summary.get("rival_mods")))
    known = said(asked) if asked else {}
    out = []
    for key, (ending, game) in games.items():
        told = known.get(ending.get("tag") or key, known.get(key))
        if not told:
            continue
        table, mods = told
        mods = [str(m) for m in mods] if isinstance(mods, list) else []
        if len(mods) > 1 or any(m not in MODS for m in mods):
            continue
        out.append({**game, "table": table, "diplo": None, "mod": mods[0] if mods else None})
    return sorted(out, key=lambda g: g["at"])


TOURNAMENT_RENAMES = {"HolyRoller": "LeapOfFaith", "TouristTrap": "CultureShock", "ProdMaxxer": "HammerTime",
                      "MoonshotMaven": "MoonshotFactory"}


def tournament_handle(name: str) -> str:
    """Older T13 summaries recorded the agent's handle instead of its stable id."""
    return TOURNAMENT_RENAMES.get(name, name)


def table_games(source: pathlib.Path, rows: list[dict] | None, specs: list[dict] | None,
                names: dict[str, dict[str, str]] | None = None, said=None) -> list[dict]:
    """The tables several of our agents sat at together (a tournament whose
    definition counts wins `by_player`: T13, two agents and four AIs all on
    the game's test), each as the fit reads a table: when it began, its
    level and category, who sat (`seats`: each agent a seat, with the AI
    bonuses it was given where its line says, and the AIs their seats, on
    the table's mod when it had one) and who won (`winner`). A table is its
    run summary's `by_player` (`tools/civ6_t13.py`): its players, each with
    its kind and seats, and the winner's name. One with no winner on record,
    an agent the roster does not name, or a mod the scoreboard does not rate
    is left out. `said` answers each run's `(category, mods, by_player)`."""
    wanted = [spec for spec in specs or [] if spec.get("by_player")]
    if not rows or not wanted:
        return []
    ids = {shown["name"]: key for key, shown in (names or {}).items()}
    games: dict[str, tuple] = {}
    for series in ranks.tournament_series(rows, wanted, detail=True, enforce_victories=False) or []:
        for key, ending in series["played"]:
            level = ranks.level(ending.get("difficulty"))
            at = research_page.started(key, ending)
            if level in LEVELS and at:
                games[key] = (ending, {"at": at, "level": level})
    asked = sorted({tag for key, (ending, _) in games.items() for tag in (ending.get("tag") or key, key)})
    if said is None:
        said = lambda tags: research_page.summaries(  # noqa: E731
            source, tags, lambda summary: (research_page.rate_table(summary), summary.get("rival_mods"), summary.get("by_player")))
    known = said(asked) if asked else {}
    out = []
    for key, (ending, game) in games.items():
        told = known.get(ending.get("tag") or key, known.get(key))
        if not told or not isinstance(told[2], dict):
            continue
        table, mods, sat = told
        mods = [str(m) for m in mods] if isinstance(mods, list) else []
        if len(mods) > 1 or any(m not in MODS for m in mods):
            continue
        ai = ("mod", mods[0], game["level"]) if mods else ("level", game["level"])
        seats, winner, whole = [], None, True
        for player in sat.get("players") or []:
            if not isinstance(player, dict):
                continue
            count = int(player.get("seats") or 1)
            if player.get("kind") == "ai":
                seats.append((ai, count))
                continue
            agent = ids.get(tournament_handle(str(player.get("name"))))
            if agent is None:
                whole = False
                break
            entrant = ("agent", agent, int(player.get("cheat") or 0))
            seats.append((entrant, count))
            if sat.get("winner_kind") != "ai" and sat.get("winner") == player.get("name"):
                winner = entrant
        if sat.get("winner_kind") == "ai":
            winner = ai
        if whole and winner is not None and any(player == ai for player, _ in seats):
            out.append({**game, "table": table, "diplo": None, "seats": seats, "winner": winner})
    return sorted(out, key=lambda g: g["at"])


def _hotseat_verified(row: dict) -> dict | None:
    """Validate one unattended free-for-all from `hotseat_testing.jsonl`
    regardless of which map/size/player-count setup it used.

    The Hot Seat ledger also holds self-play, team games and older runs
    without the team and mod checks. A requested mod or a tag alone cannot
    identify the opponent. The game, the saves and the request must agree.
    Per-seat bonus overrides (`seat_cheat_levels` / `firaxis_cheat_levels`)
    are accepted only when the record also carries the aligned per-seat lists
    (`agent_cheat_levels` / `firaxis_levels`) so no bonus is ever guessed or
    misfiled as no-cheat.
    """
    if (row.get("free_for_all") is not True or row.get("setup_fault")
            or row.get("person") or row.get("person_seat") is not None):
        return None
    players, ours, theirs = (row.get(k) for k in ("players", "civvis_seats", "firaxis_seats"))
    if (not all(type(n) is int and n > 0 for n in (players, ours, theirs))
            or ours + theirs != players):
        return None
    teams = row.get("free_for_all_teams")
    agents = row.get("agents")
    if (not isinstance(teams, list) or len(teams) != players
            or not all(type(t) is int and t >= 0 for t in teams) or len(set(teams)) != players
            or not isinstance(agents, list) or len(agents) != ours
            or not all(isinstance(a, str) and a in TESTABLE for a in agents)):
        return None
    mods = row.get("rival_mods_active")
    if (not isinstance(mods, list) or len(mods) > 1
            or any(not isinstance(m, str) or m not in MODS for m in mods)
            or mods != row.get("rival_mods", []) or mods != row.get("rival_mods_in_saves")
            or row.get("rival_mods_match_saves") is not True
            or type(row.get("rival_saves_checked")) is not int or row["rival_saves_checked"] < 1):
        return None
    if row.get("difficulty") != "DIFFICULTY_PRINCE":
        return None
    # Per-seat CIVVIS bonuses: require explicit 1-to-1 `agent_cheat_levels`
    # whenever `seat_cheat_levels` is present.
    raw_scl = row.get("seat_cheat_levels")
    raw_acl = row.get("agent_cheat_levels")
    if raw_scl or raw_acl is not None:
        if (not isinstance(raw_acl, list) or len(raw_acl) != ours
                or any(type(c) is not int or not 0 <= c <= 6 for c in raw_acl)):
            return None
        if raw_scl:
            if not isinstance(raw_scl, dict):
                return None
            wanted_pos = sorted(v for v in raw_scl.values() if type(v) is int and v > 0)
            if sorted(c for c in raw_acl if c > 0) != wanted_pos:
                return None
        agent_cheats = list(raw_acl)
    else:
        agent_cheats = [0] * ours
    # Per-seat Firaxis/mod bonuses: require explicit `firaxis_levels` whenever
    # `firaxis_cheat_levels` is present.
    raw_fcl = row.get("firaxis_cheat_levels")
    raw_fl = row.get("firaxis_levels")
    if raw_fcl:
        if (not isinstance(raw_fcl, dict) or not isinstance(raw_fl, list) or len(raw_fl) != theirs
                or any(type(lvl) is not int or lvl not in CHEAT_LEVELS for lvl in raw_fl)):
            return None
        ai_levels = list(raw_fl)
    else:
        level = ranks.level(str(row.get("rival_difficulty", row["difficulty"])))
        if level not in LEVELS:
            return None
        ai_levels = [level] * theirs
    off, speed = row.get("victories_off"), row.get("speed")
    if not isinstance(off, list) or any(v not in VICTORY_TYPES.values() for v in off):
        return None
    if "diplomatic" in row and row["diplomatic"] is not ("VICTORY_DIPLOMATIC" not in off):
        return None
    if speed not in SPEED_COST_PERCENT:
        return None
    began = stamp(str(row.get("at")))
    if not began:
        return None
    won = row.get("winner")
    if row.get("result_kind") == "victory":
        if won not in [FIRAXIS, *agents] or row.get("victory") not in VICTORY_TYPES.values() or row["victory"] in off:
            return None
    elif row.get("result_kind") != "defeat" or won != FIRAXIS or row.get("victory") != "elimination":
        return None
    ai_of = lambda lvl: ("mod", mods[0], lvl) if mods else ("level", lvl)  # noqa: E731
    if won == FIRAXIS:
        if len(set(ai_levels)) == 1:
            win_lvl = ai_levels[0]
        else:
            win_lvl = row.get("winner_firaxis_level")
            if type(win_lvl) is not int or win_lvl not in ai_levels:
                return None
        winner = ai_of(win_lvl)
    else:
        matched_cheats = [c for a, c in zip(agents, agent_cheats) if a == won]
        wcl = row.get("winner_cheat_level")
        if wcl is not None:
            if type(wcl) is not int or wcl not in matched_cheats:
                return None
            win_cheat = wcl
        elif len(set(matched_cheats)) == 1:
            win_cheat = matched_cheats[0]
        else:
            return None
        winner = ("agent", won, win_cheat)
    seats = [(("agent", agent, cheat), 1) for agent, cheat in zip(agents, agent_cheats)]
    seats += [(ai_of(lvl), ai_levels.count(lvl)) for lvl in sorted(set(ai_levels), reverse=True)]
    return {"at": began, "level": max(ai_levels), "ai_levels": ai_levels, "mods": mods, "off": off,
            "speed": speed, "players": players, "ours": ours, "theirs": theirs, "seats": seats,
            "winner": winner, "map": row.get("map"), "map_size": row.get("map_size")}


def hotseat_game(row: dict) -> dict | None:
    """One confirmed free-for-all in one of the four rated scoreboard setups,
    with each strategy in its own seat at its actual cheat level."""
    verified_row = _hotseat_verified(row)
    if verified_row is None:
        return None
    players, off, speed = verified_row["players"], verified_row["off"], verified_row["speed"]
    if players != 2 and (players != research_page.TABLE["players"] or verified_row["map"] != research_page.TABLE["map"]
                         or verified_row["map_size"] != "MAPSIZE_SMALL" or speed not in (ONLINE, "GAMESPEED_QUICK")
                         or any(v not in ("VICTORY_DIPLOMATIC", "VICTORY_RELIGIOUS") for v in off)):
        return None
    seat = {"players": players, "map": verified_row["map"], "size": verified_row["map_size"], "speed": speed,
            "victories": {switch: kind not in off for switch, kind in VICTORY_TYPES.items()}}
    table = research_page.rate_table({"seat": seat})
    if not table:
        return None
    return {"at": verified_row["at"], "level": verified_row["level"], "table": table,
            "seats": verified_row["seats"], "winner": verified_row["winner"], "hotseat": speed}


def _hotseat_setup_label(verified_row: dict) -> str:
    """Plain label for a verified Hot Seat free-for-all outside the four rated setups."""
    raw_map = str(verified_row.get("map") or "Unknown map").removesuffix(".lua")
    raw_size = str(verified_row.get("map_size") or "").removeprefix("MAPSIZE_").title()
    off = set(verified_row["off"])
    if not off:
        vics = "all victories on"
    elif off == {"VICTORY_DIPLOMATIC"}:
        vics = "Diplomatic victory off"
    elif off == {"VICTORY_DIPLOMATIC", "VICTORY_RELIGIOUS"}:
        vics = "Diplomatic and Religious victories off"
    else:
        names = [k.title() for k, v in VICTORY_TYPES.items() if v in off]
        vics = ", ".join(names) + " off"
    size_part = f" ({raw_size})" if raw_size else ""
    return f"{verified_row['players']}P {raw_map}{size_part}, {vics}"


def hotseat_other_game(row: dict) -> dict | None:
    """One verified Hot Seat free-for-all played on a setup outside the four
    rated scoreboard columns (e.g. Series 4: 10P Large Pangaea, Diplo off)."""
    if hotseat_game(row) is not None:
        return None
    verified_row = _hotseat_verified(row)
    if verified_row is None:
        return None
    mods = verified_row["mods"]
    ai_name = MODS[mods[0]] if mods else "Firaxis"
    ai_levels = sorted(set(verified_row["ai_levels"]), reverse=True)
    opponent = " + ".join(player_name(lvl, ai_name) for lvl in ai_levels)
    return {
        "at": verified_row["at"],
        "setup": _hotseat_setup_label(verified_row),
        "opponent": opponent,
        "speed": verified_row["speed"].removeprefix("GAMESPEED_").title(),
        "ours": verified_row["ours"],
        "theirs": verified_row["theirs"],
        "won": verified_row["winner"][0] == "agent",
    }


def hotseat_other(source: pathlib.Path, rows: list[dict] | None,
                  since: datetime.datetime, to: datetime.datetime | None = None) -> list[dict]:
    """Aggregate verified Hot Seat free-for-alls outside the four rated setups
    after `since` (and up to `to` when bounded), grouped by setup, opponent,
    speed and seat counts."""
    import general_page

    seen = {ranks.game_key(row) for row in rows or [] if row.get("outcome") in research_page.RESULTS}
    seen.update(ranks.void_games(source))
    starts = set()
    matchups: dict[tuple, dict] = {}
    for row in general_page.ledger_jsonl(source, general_page.HOTSEAT_TESTING_REF) or []:
        key = ranks.game_key(row)
        if not key or key in seen:
            continue
        game = hotseat_other_game(row)
        if not game or game["at"] in starts:
            continue
        seen.add(key)
        starts.add(game["at"])
        if game["at"] <= since or (to is not None and game["at"] > to):
            continue
        group_key = (game["setup"], game["opponent"], game["speed"], game["ours"], game["theirs"])
        entry = matchups.setdefault(group_key, {
            "setup": game["setup"], "opponent": game["opponent"], "speed": game["speed"],
            "ours": game["ours"], "theirs": game["theirs"], "games": 0, "wins": 0,
        })
        entry["games"] += 1
        entry["wins"] += int(game["won"])
    return sorted(matchups.values(), key=lambda m: (-m["games"], m["setup"], m["opponent"]))


def hotseat_games(source: pathlib.Path, rows: list[dict] | None) -> list[dict]:
    """Read the same Hot Seat file as General. A finished tournament game
    already on results.jsonl, a resume or a second filing counts only once."""
    import general_page

    seen = {ranks.game_key(row) for row in rows or [] if row.get("outcome") in research_page.RESULTS}
    seen.update(ranks.void_games(source))
    starts = set()
    games = []
    for row in general_page.ledger_jsonl(source, general_page.HOTSEAT_TESTING_REF) or []:
        key = ranks.game_key(row)
        if not key or key in seen:
            continue
        game = hotseat_game(row)
        if game and game["at"] not in starts:
            seen.add(key)
            starts.add(game["at"])
            games.append(game)
    return sorted(games, key=lambda g: g["at"])


def official_games(source: pathlib.Path, text: str | None = None) -> list[dict]:
    """The people's games against Civilization VI's own AI, oldest first, as
    the fit reads a table (operator 2026-12-08: "only can count official
    games played against firaxis ai (single player or hotseat setups)", and
    "should have dev elo in the ranking as well. dev is from my play. should
    have dev+<ai strategy> as an option too for the overall gameplay of me
    starting games and having ai close out the game"). A line of the
    people's record (`tools/people_elo.py`) is one when it names the Firaxis
    AI seats at its table (`firaxis`, one or more) at a level rated: the
    person's seat (a centaur's with `closer`, the agent that played their
    game out from the line's `taken_over` `turn`, counted at Online speed), each CIVVIS agent at the table with the AI bonuses it was given
    (`agents`, `agent_cheat_level`), and the AI's seats, each at its own
    level where the line says (`firaxis_levels`), on the game's mod where it
    had one (`rival_mods`). `winner` is `person`, an agent at the table or
    `firaxis` (the seat at `winner_difficulty` where they played at more than
    one level). Its category is the one of the four its table is
    (`research_page.rate_table`): the 2P Pangaea duel for Domination and
    Score, or for a table of three or more, the six-player category its
    victories put it in, on whatever map and with however many players
    (operator 2026-12-08: "we should have elo ratings for everything"; every
    official game of dev's was a hot seat table of four to six on Pangaea,
    which no category's own games are). A game at a table none of the four
    is, a game nobody won or led, and one a line cannot place are in no
    reading. Empty when this clone's ledger holds no people's record.

    A game the person left unfinished (`victory` `standing`, operator:
    "dev elo should be based on the partial games we have that are fully
    commanded by the human dev") is read by its standing, its players in
    order of their score when the person stopped: as the order it is, each
    place taken by the one who took it from the players not yet placed
    (the table model's own chance of winning, among those left), down to the
    person's place. Each of those choices is a table of its own; the first,
    every player the standing orders with the one who led it, is the game,
    and the later ones are marked `stage` (counted in no player's games and
    wins). A player the standing leaves out (no seat had met them) is in none
    of them, nor is a Firaxis AI above Prince (`head_start`), and a standing
    with no Firaxis AI in it is no official game."""
    if text is None:
        try:
            shown = subprocess.run(["git", "-C", str(source), "show", PEOPLE_REF], capture_output=True, check=False)
        except OSError:
            return []
        if shown.returncode != 0:
            return []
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
        name = str(row.get("person") or "").strip().lower()
        level = ranks.level(row.get("difficulty"))
        try:
            ais = int(row.get("firaxis") or 0)
        except (TypeError, ValueError):
            ais = 0
        if not (began and name and ais > 0 and level in LEVELS and row.get("winner")):
            continue
        off = [str(v) for v in row.get("victories_off")] if isinstance(row.get("victories_off"), list) else None
        if off is None or (row.get("players") != 2 and row.get("speed") not in (None, "GAMESPEED_ONLINE")):
            continue
        seat = {"players": row.get("players"), "map": row.get("map"), "size": row.get("map_size"),
                "speed": row.get("speed"), "victories": {switch: kind not in off for switch, kind in VICTORY_TYPES.items()}}
        if row.get("players") != 2:
            # A person's table of three or more, on any map: the six-player
            # category of its victories.
            seat.update(players=research_page.TABLE["players"], map=research_page.TABLE["map"])
        table = research_page.rate_table({"victories_off": off, "seat": seat})
        mods = [str(m) for m in row.get("rival_mods")] if isinstance(row.get("rival_mods"), list) else []
        if not table or len(mods) > 1 or any(m not in MODS for m in mods):
            continue
        said = row.get("firaxis_levels")
        levels = [ranks.level(v) for v in said] if isinstance(said, list) and len(said) == ais else [level] * ais
        if any(each not in LEVELS for each in levels):
            continue

        def ai_of(each: int) -> tuple:
            return ("mod", mods[0], each) if mods else ("level", each)

        def firaxis_seat(difficulty) -> tuple | None:
            if len(set(levels)) == 1:
                return ai_of(levels[0])
            wanted = ranks.level(difficulty)
            return ai_of(wanted) if wanted in levels else None

        rivals = [(ai_of(each), levels.count(each)) for each in sorted(set(levels), reverse=True)]
        closer = str(row.get("closer") or "").strip()
        taken = row.get("taken_over") if isinstance(row.get("taken_over"), dict) else {}
        person = ("centaur", name, online_turn(taken.get("turn"), row.get("speed")), closer) if closer else ("person", name)
        met = [str(a) for a in row.get("agents") or [] if a]
        given = row.get("agent_cheat_level") if isinstance(row.get("agent_cheat_level"), list) else []
        sat = [("agent", agent, int(given[i]) if i < len(given) and isinstance(given[i], int) else 0)
               for i, agent in enumerate(met)]
        seats = [(person, 1), *((entrant, 1) for entrant in sat), *rivals]
        base = {"at": began, "level": level, "table": table, "diplo": None}
        if row.get("victory") == STANDING:
            games.extend(standing_tables(row, base, seats, person, firaxis_seat))
            continue
        won = row["winner"]
        winner = (person if won == PERSON else firaxis_seat(row.get("winner_difficulty")) if won == FIRAXIS
                  else next((entrant for entrant in sat if entrant[1] == won), None))
        if winner is None:
            continue
        games.append({**base, "seats": seats, "winner": winner})
    return sorted(games, key=lambda g: (g["at"], g.get("stage") or 0))


def head_start(player: tuple | None) -> bool:
    """Whether `player` is a Firaxis AI (or a mod's AI) above Prince: one
    that begins with extra Settlers, Builders and Warriors in its first city
    and plays on larger yields (`docs/CIV6_HOTSEAT_HANDICAP.md`)."""
    return bool(player) and ((player[0] == "level" and player[1] > BASELINE_LEVEL)
                             or (player[0] == "mod" and player[2] > BASELINE_LEVEL))


def standing_tables(row: dict, base: dict, seats: list[tuple[tuple, int]], person: tuple, firaxis_seat) -> list[dict]:
    """A game the person left unfinished as the tables its standing is
    (`official_games`): from the top of the order down to the person's
    place, the one who took each place from those not yet placed. Nothing
    when the standing does not place the person, orders no Firaxis AI, or
    names a player the table did not seat.

    A Firaxis AI with a head start (`head_start`) is in none of the tables,
    ahead of the person or behind: a score some fifty turns in is mostly
    that head start (Deity's two extra Settlers are two extra cities), and
    in the one game of Dev's played to its end the Deity AI that led on
    turn 48 lost to the empire Dev had built (operator 2026-12-08: "dev is
    much better still than all civvis strategies. evening much above deity
    (cheating)"). The person's place among the players who began even, the
    agents and a Prince AI, is what an early score can say."""
    order = []
    for entry in row.get("standing") if isinstance(row.get("standing"), list) else []:
        if not isinstance(entry, dict):
            return []
        who = entry.get("who")
        if who == PERSON:
            order.append(person)
        elif who == FIRAXIS:
            order.append(firaxis_seat(entry.get("difficulty")))
        else:
            cheat = entry.get("cheat") if isinstance(entry.get("cheat"), int) else 0
            order.append(("agent", str(who), cheat))
    if person not in order or not any(p_ and p_[0] in ("level", "mod") for p_ in order):
        return []
    seated: dict[tuple, int] = {}
    for player, count in seats:
        seated[player] = seated.get(player, 0) + count
    if any(p_ is None or p_ not in seated or order.count(p_) > seated[p_] for p_ in order):
        return []
    order = [p_ for p_ in order if not head_start(p_)]
    left: dict[tuple, int] = {}
    for player, _ in seats:
        if player in order and player not in left:
            left[player] = order.count(player)
    out = []
    for place, player in enumerate(order):
        if sum(left.values()) < 2:
            break
        out.append({**base, "seats": [(p_, n) for p_, n in left.items() if n], "winner": player,
                    **({"stage": place} if place else {})})
        if player == person:
            break
        left[player] -= 1
    return out


def shown_person(name: str) -> str:
    """A person as the scoreboard names them: `Dev`."""
    return name[:1].upper() + name[1:]


def self_fit(key: str, setups: dict | None) -> str | None:
    """The self-play fit a scoreboard column is read at: the column's own
    setup's where it is published, and for a kind of game no setup is fitted
    for (`CONTROL`: the duel for Domination or Score), the nearest one played;
    `None` while neither is published."""
    setups = setups or {}
    if setups.get(key):
        return key
    near = CONTROL.get(key, (None, None))[1]
    return near if near and setups.get(near) else None


def scoreboard(fits: dict | None, names: dict[str, dict[str, str]] | None = None,
               setups: dict | None = None, other_hotseat: list[dict] | None = None) -> dict | None:
    """Home's scoreboard (operator 2026-12-08: "we should have a noncheating
    elo section on home as teh default and user can check cheating to
    include the cheating as well ... lv 4 prince is 1000 for all elo scales.
    4 cols"): every player a row, with its Elo in each of the four
    categories (`SCOREBOARD`) from the one reading of the verification
    games (`fits`, as `verified` gives it), and its place on the Scale of
    Cheating (`cheat`: the steps of the AI bonuses it plays with, 0 for
    none), which the page's two checks filter on. The rows, each with a
    figure only where its games in that category lead to Prince's:

    - every CIVVIS AI strategy of the roster (`names`) that Civilization
      VI can test (`TESTABLE`; operator 2026-12-12: "we should only have
      testable strategies in the elo rankings"), whether it has played
      there yet or not ("we want all civvis ai strategies, eventually all
      tested 0-4 cheat level"), with no bonus; and one given AI bonuses, a
      row for each step it has been rated at, in either play. A strategy of the simulator
      alone has no row, in either play;
    - Civilization VI's own AI, Lv 4 Prince to Lv 8 Deity ("the firaxis ai
      effectively prince-deity is cheat lv 0-4");
    - the AI on each mod at each level: the listed mods (`MODS_LISTED`) at
      every level, the bonus-free RHAI builds (`MODS_AT_PRINCE`) at Prince,
      and any other where it is rated;
    - `DEV`, and anyone else rated; and each centaur, a person and the agent
      they handed their game over to at an Online turn (`dev-54-leapoffaith`,
      `centaur_name`), where rated: the page lists them under its own check.

    Each row carries its CIVVIS self-play figures too, under `self`, for the
    page's switch (operator 2026-12-10: "we should expand the first table
    with an firaxis play or civvis self-play. defaults to firaxis but same
    table with values for both that swap with the switch"): in each column
    the self-play fit it is read at (`self_fit`, from `setups`, the record's
    published setups), its agents' figures, theirs with an AI's bonuses
    (`with_bonuses`) and a level's simulator stand-in,
    our agent with that level's handicap, Prince's the scale's anchor at
    1000. Mods, people and centaurs play no self-play, and keep dashes there.

    A row is named in full by `player` (`player_name`), and by `version`,
    the version of CIVVIS its figures were last rated on: under `elo` the day
    of the newest game behind them (`last`), under `self` the day of the
    newest self-play run. A player no figure of a play dates has none there.
    `name` is the AI's or the person's alone, for a sentence.

    `None` without the reading of the verification games (no run ledger):
    Home then shows no leaderboard, rather than self-play alone."""
    if fits is None:
        return None
    rows: dict[tuple, dict] = {}

    def row(key: tuple, **shown) -> dict:
        return rows.setdefault(key, {**shown, "player": whole(shown), "version": {},
                                     "elo": dict.fromkeys(SCOREBOARD), "self": dict.fromkeys(SCOREBOARD)})

    def whole(shown: dict) -> str:
        """The row's player in full, its version aside (`player_name`)."""
        maker = {"agent": "CIVVIS ", "person": "Human ", "centaur": "Centaur "}.get(shown["kind"], "")
        return player_name(shown.get("level") or BASELINE_LEVEL + shown["cheat"], maker + shown["name"])

    def dated(entry: dict, play: str, day: object) -> dict:
        """The row, at the newest version of CIVVIS any of its figures in
        `play` was rated on."""
        known = entry["version"].get(play)
        if version(day) and (not known or str(day)[:10] > known["at"]):
            entry["version"][play] = {"at": str(day)[:10], "says": version(day)}
        return entry

    def named(agent: str) -> dict[str, str]:
        return (names or {}).get(agent, {"name": agent, "tilt": ""})

    def figure(rated: dict) -> dict:
        cell = {name: rated[name] for name in ("elo", "margin", "bound", "games", "wins")}
        if "matchup" in rated:
            cell["matchup"] = rated["matchup"]
        return cell

    def mod_row(mod_id: str, level: int, name: str | None = None) -> dict:
        note = mod_cheat_note(mod_id, level)
        extra = {"cheat_note": note} if note else {}
        return row(("mod", mod_id, level), kind="mod", id=mod_id, level=level,
                   name=name or MODS.get(mod_id, mod_id), note="",
                   cheat=mod_cheat(mod_id, level), **extra)

    for agent in names or {}:
        if agent in TESTABLE:
            row(("agent", agent, 0), kind="agent", id=agent, name=named(agent)["name"], note=named(agent)["tilt"], cheat=0)
    for level in LEVELS:
        row(("level", level), kind="level", level=level, name="Firaxis", note="",
            cheat=level - BASELINE_LEVEL)
    for mod in MODS_LISTED:
        for level in LEVELS:
            mod_row(mod, level, MODS[mod])
    for mod in MODS_AT_PRINCE:
        mod_row(mod, BASELINE_LEVEL, MODS[mod])
    row(("person", DEV), kind="person", id=DEV, name=shown_person(DEV), note="", cheat=0)
    columns = []
    for key in SCOREBOARD:
        fit = fits.get(key) or {}
        near = self_fit(key, setups)
        played = (setups or {}).get(near) or {} if near else {}
        tables = played.get("strategies") or {}
        columns.append({"key": key, "games": fit.get("games") or 0, "rated": fit.get("rated") or 0,
                        "days": fit.get("days") or VERIFIED_DAYS, "to": fit.get("to"), "lead": fit.get("lead"), "hardest": fit.get("hardest"),
                        **({"hotseat": fit["hotseat"]} if fit.get("hotseat") else {}),
                        "self": {"fit": near, "tables": tables.get("tables") or 0, "players": tables.get("players"),
                                 "turns": tables.get("turns"),
                                 **({"boosted": played["boosted"]["tables"]} if played.get("boosted") else {})} if near else None})
        for agent in tables.get("rows") or []:
            if agent.get("kind") == "agent" and agent.get("id") in TESTABLE:
                dated(row(("agent", agent["id"], 0), kind="agent", id=agent["id"], name=named(agent["id"])["name"],
                          note=named(agent["id"])["tilt"], cheat=0), "self", tables.get("latest_run"))["self"][key] = figure(agent)
        bonuses = played.get("boosted") or {}
        for agent in bonuses.get("rows") or []:
            if agent["id"] in TESTABLE:
                dated(row(("agent", agent["id"], agent["cheat"]), kind="agent", id=agent["id"], name=named(agent["id"])["name"],
                          note=named(agent["id"])["tilt"], cheat=agent["cheat"]), "self", bonuses["latest_run"])["self"][key] = figure(agent)
        for stand in played.get("simulator") or []:
            row(("level", stand["level"]), kind="level", level=stand["level"], name="Firaxis",
                note="", cheat=stand["level"] - BASELINE_LEVEL)["self"][key] = {
                    "elo": stand["elo"], "margin": stand["margin"], "bound": stand.get("bound") or "",
                    "games": None, "wins": None, "stand": stand["name"],
                    **({"baseline": True} if stand["level"] == BASELINE_LEVEL else {})}
        for level in fit.get("levels") or []:
            row(("level", level["level"]), kind="level", level=level["level"], name="Firaxis",
                note="", cheat=level["level"] - BASELINE_LEVEL)["elo"][key] = {
                    **figure(level), **({"baseline": True} if level.get("baseline") else {})}
        for agent in [*(fit.get("agents") or []), *(fit.get("boosted") or [])]:
            cheat = int(agent.get("cheat") or 0)
            dated(row(("agent", agent["id"], cheat), kind="agent", id=agent["id"], name=named(agent["id"])["name"],
                      note=named(agent["id"])["tilt"], cheat=cheat), "elo", agent.get("last"))["elo"][key] = figure(agent)
        for mod in fit.get("mods") or []:
            mod_row(mod["id"], mod["level"])["elo"][key] = figure(mod)
        for person in fit.get("people") or []:
            row(("person", person["name"]), kind="person", id=person["name"], name=shown_person(person["name"]),
                note="", cheat=0)["elo"][key] = {**figure(person), **({"cross": True} if person.get("cross") else {})}
        for centaur in fit.get("centaurs") or []:
            closer = named(centaur["id"])
            dated(row(("centaur", centaur["person"], centaur.get("turn"), centaur["id"]), kind="centaur",
                id=centaur_name(centaur["person"], centaur.get("turn"), centaur["id"]),
                name=centaur_name(centaur["person"], centaur.get("turn"), closer["name"]), note=closer["tilt"],
                person=shown_person(centaur["person"]), turn=centaur.get("turn"), closer=closer["name"],
                cheat=0), "elo", centaur.get("last"))["elo"][key] = figure(centaur)
    for entry in rows.values():
        entry["version"] = {play: known["says"] for play, known in entry["version"].items()}
    board = {"columns": columns, "baseline": BASELINE_LEVEL, "days": VERIFIED_DAYS, "rows": list(rows.values())}
    if other_hotseat:
        board["other_hotseat"] = list(other_hotseat)
    return board


def agents(source: pathlib.Path, points: list[dict]) -> list[dict]:
    """The top agents by the newest fit, each with its rating at every fit:
    of the agents the Elo tables list, the testable ones (`TESTABLE`)."""
    if not points:
        return []
    names = ranks.roster(source)
    newest = points[-1].get("ratings") or {}
    # The version of CIVVIS the newest fit rated: its last run's day.
    build = version((points[-1].get("runs") or [None])[-1]) or version(points[-1].get("at"))
    ids = [key for key in newest if key in TESTABLE]
    ids.sort(key=lambda key: -newest[key][0])
    out = []
    for key in ids[:TOP_AGENTS]:
        shown = names.get(key, {"name": key, "tilt": ""})
        series = [[p["at"], *p["ratings"][key]] for p in points if key in (p.get("ratings") or {}) and p.get("at")]
        out.append({"id": key, "name": shown["name"], "tilt": shown["tilt"], "series": series,
                    "player": player_name(BASELINE_LEVEL, "CIVVIS " + shown["name"]), "version": build})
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
        bound = (rated[2] if rated and len(rated) >= 3 else "") or ""
        extra = {"bound": bound} if bound else {}
        if rung in ladder:
            margin = (rated or [0, 0])[1]
            out.append({"level": level, "name": rung.title(), "elo": ladder[rung], "margin": margin, **extra})
        elif rated:
            out.append({"level": level, "name": rung.title(), "elo": rated[0], "margin": rated[1], **extra})
    return out


def with_bonuses(source: pathlib.Path, published: pathlib.Path) -> dict | None:
    """The strategies a published fit rated with an AI's bonuses (operator
    2026-12-30: "we should test and rank our top CIVVIS strategies at higher
    cheat levels too"): its `boosted` part (`strategy_elo
    --add-bonus-games`), a row for each strategy at each place on the Scale
    of Cheating (`cheat`), with the tables they come from and the day of the
    newest run. `None` for a fit without them."""
    try:
        fit = json.loads((source / published).read_text(encoding="utf-8")).get("boosted") or {}
    except (OSError, ValueError):
        return None
    rows = [{"id": agent, "cheat": int(steps), "elo": rating["elo"], "margin": rating["margin95"],
             "games": rating["games"], "wins": rating["wins"], "bound": rating.get("bound") or ""}
            for agent, rated_at in (fit.get("ratings") or {}).items() for steps, rating in rated_at.items()]
    runs = fit.get("runs") or []
    return {"tables": fit.get("tables") or 0, "latest_run": (runs[-1].get("run") or "")[:10] if runs else "",
            "rows": rows} if rows else None


def afresh(points: list[dict]) -> list[list]:
    """The fits from new games alone: when each was published and how many
    runs the fit before it pooled, none of them in it. A rating's step there
    is every change to the agent since those runs, and a new draw of games.
    On 2026-12-23 every fit was one: a run of one build, after nine days with
    none, for up to ten runs before it."""
    return [[now["at"], len(before["runs"])] for before, now in zip(points, points[1:])
            if before.get("runs") and now.get("runs") and not set(before["runs"]) & set(now["runs"])]


def reading(source: pathlib.Path, points: list[dict], published: pathlib.Path, games: list[dict] | None,
            played: list[dict] | None = None) -> dict:
    """One reading of every figure: the agents of one fit's history, its
    simulator ladder, the Firaxis levels from the benchmark games played
    the same way (`games`, already split; `None` when the ledger could not be
    read) with the agents rated in those games, and the people from their
    games played that way (`played`)."""
    return {
        "people": people(played or [], points),
        "strategies": listed(ranks.strategies(source, published)),
        "agents": agents(source, points),
        "simulator": simulator(points),
        "boosted": with_bonuses(source, published),
        "fits": len(points),
        "afresh": afresh(points),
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
    names = ranks.roster(source)
    try:
        games = benchmark_games(source)
    except (OSError, ValueError, KeyError, TypeError, AttributeError) as error:
        print(f"elo_page: no Firaxis levels from the benchmark ({error})", file=sys.stderr)
        games = None
    # The official games beyond the benchmark's, for Home's reading alone:
    # our seat against the AI on a mod, the tables several of our agents
    # sat at, and the people's games against Civilization VI's own AI.
    # A benchmark game against a mod is the mod's (`benchmark_games`).
    beyond: list[dict] = [g for g in games or [] if g.get("mod")]
    games = [g for g in games if not g.get("mod")] if games is not None else None
    rows: list[dict] | None = None
    if games is not None:
        try:
            rows = ranks.results(source)
            specs = (json.loads((source / research_page.TOURNAMENTS).read_text(encoding="utf-8")).get("tournaments") or []
                     if rows else [])
            beyond += [*mod_games(source, rows, specs), *table_games(source, rows, specs, names), *official_games(source)]
            beyond += hotseat_games(source, rows)
        except (OSError, ValueError, KeyError, TypeError, AttributeError) as error:
            print(f"elo_page: the benchmark's games alone in Home's reading ({error})", file=sys.stderr)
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
    all_official = sorted([*games, *beyond], key=lambda g: g["at"]) if games is not None else None
    out["verified"] = verified(all_official, names) if all_official is not None else None
    other_hs: list[dict] = []
    if all_official:
        try:
            since = max(g["at"] for g in all_official) - datetime.timedelta(days=VERIFIED_DAYS)
            other_hs = hotseat_other(source, rows, since)
        except (OSError, ValueError, KeyError, TypeError, AttributeError):
            other_hs = []
    # Home's scoreboard: every player a row, from that one reading and
    # beside it the self-play fits, for its switch.
    out["scoreboard"] = scoreboard(out["verified"], names, out["setups"], other_hotseat=other_hs)
    # The roster's strategies no table lists, by name, for the table's note:
    # the ones Civilization VI cannot test.
    out["unlisted"] = [shown["name"] for agent, shown in names.items() if agent not in TESTABLE]
    return out


#: What the graph on ELO Rankings reads of a fit.
GRAPHED = ("agents", "afresh", "firaxis", "fits")
#: The six-player fits it draws, beside the four-player record and its `off`.
GRAPHED_SETUPS = ("continents6", "continents6_no_diplo")


def _graphed(view: dict | None) -> dict | None:
    if not isinstance(view, dict):
        return view
    out = {k: view[k] for k in GRAPHED if k in view}
    if isinstance(out.get("firaxis"), dict):
        out["firaxis"] = {k: v for k, v in out["firaxis"].items() if k not in ("twins", "agents")}
    return out


def for_page(data: dict | None, page: str) -> dict | None:
    """Trim the Elo record to the fields `page` actually reads.

    A page with the one Elo table (`beta/scoreboard/`) reads `scoreboard`,
    and ELO Rankings its graph's fits as well (`#elo-over-time`). Unknown
    templates receive `data` whole.
    """
    if not isinstance(data, dict):
        return data
    out = {}
    if any(line in page for line in TABLE_PARTS) or 'class="fair-elo"' in page:
        out["scoreboard"] = data.get("scoreboard")
    if 'id="elo-over-time"' in page:
        out |= _graphed(data)
        out["off"] = _graphed(data.get("off"))
        out["setups"] = {name: _graphed(view) for name, view in (data.get("setups") or {}).items() if name in GRAPHED_SETUPS}
    return out or data


#: The site's one Elo table: its rules, markup and script, and the line of a
#: page each of them takes the place of.
TABLE_PARTS = {
    "  /* scoreboard: rules */\n": "table.css",
    "      <!-- scoreboard: markup -->\n": "table.html",
    "  // scoreboard: script\n": "table.js",
}


def with_scoreboard(page: str) -> str:
    """The page with the one Elo table (`beta/scoreboard/`) where it names it.

    Home, Tournaments and ELO Rankings each name its three parts and carry
    none of them, so there is one table to change and no copy to fall behind
    (operator 2026-12-23: "sync/link the 2 so there is no drift"). A page
    that names some of the parts and not the others would publish a table
    with no rules or no figures, so that is an error; one that names none is
    returned as it is.
    """
    named = [line for line in TABLE_PARTS if line in page]
    if not named:
        return page
    if len(named) != len(TABLE_PARTS) or any(page.count(line) != 1 for line in named):
        raise ValueError("a page with the Elo table names its rules, markup and script once each; this one has "
                         + ", ".join(f"{page.count(line)} of {line.strip()!r}" for line in TABLE_PARTS))
    for line, part in TABLE_PARTS.items():
        page = page.replace(line, (pathlib.Path(__file__).parent / "scoreboard" / part).read_text(encoding="utf-8"))
    return page


def fill(page: str, data: dict | None) -> str | None:
    """The page with the Elo table and its slot filled, or `None` when it has no slot."""
    return page_slot.fill(SLOT, with_scoreboard(page), data)


def main(argv: list[str]) -> int:
    if len(argv) not in (2, 3):
        print(__doc__, file=sys.stderr)
        return 2
    if len(argv) == 2:
        data = record(pathlib.Path(argv[1]))
        json.dump(data, sys.stdout, ensure_ascii=False, indent=2)
        print()
        return 0
    page = pathlib.Path(argv[2])
    text = page.read_text(encoding="utf-8")
    if not SLOT.search(text):
        print(f"elo_page: {page} has no elo slot; left as it is", file=sys.stderr)
        return 0
    data = fill_cache.kept(fill_cache.place("elo_page"), lambda: record(pathlib.Path(argv[1])))
    filled = fill(text, for_page(data, text))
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
