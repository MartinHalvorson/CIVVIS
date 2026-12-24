#!/usr/bin/env python3
"""The Research page's figures: when in the game each victory type lands.

    research_page.py <source_tree>              print the record as JSON
    research_page.py <source_tree> <page.html>  write it into the page
    research_page.py --self-play <batches_dir> <out.json>
                                                rebuild the self-play snapshot
    research_page.py --simulated-levels <out.json> <log.jsonl>...
                                                count the games of
                                                `strategy_elo --one-seat`
    research_page.py --build-orders <source_tree> <out.json> [--again]
                                                add the games played since to
                                                the snapshot of the openings
                                                (with --again, read every game
                                                afresh)

The Research page (`beta/research.html`; Win Analytics since 2026-11-22,
served at `<lane>/charts/win-analytics/`, the address it states itself) is
the site's page between Home and Tournaments. Its first chart (operator
2026-11-21: "a civvis self play and civvis play against deity ai
distribution victory types over online game turn. so when each victory type
spikes in the game") sets two kinds of game side by side, both six players
on a Continents map at Online speed, 250 turns:

- **self-play**: every seat a CIVVIS AI agent, inside the simulator. These
  are the gene-screen tournament batches. Their games are rows on the machine
  that plays them, not in the repository, so the counts come from a snapshot,
  `data/research/self_play_endings.json`, which `--self-play` rebuilds from
  the batch directories (one game per seed: the victory and the turn), and
  past the snapshot from the self-play hours on the ledger branch
  (`hour_groups`), whose 1- and 3-day windows then count back from the
  newest hour.
- **against the game's AI**: one CIVVIS AI agent inside Civilization VI
  against the game's own AI. These are the verification games, read off
  `results.jsonl` on the ledger branch at publish, so the figures move with
  every finished game. They are kept apart by the level the AI played at,
  Prince (Lv 4) to Deity (Lv 8), and the page draws one level at a time
  (operator 2026-11-21: "an option to select by level too. so i could for
  example go to level 4 and see the win rate of civvis against level 4";
  2026-11-23: "ai level in charts can go from lv 4 to lv 8", so a game
  against a lower level is not counted), opening on Deity, where most of
  them were played. A game counts once however many runs it took, and only
  a game that ended in a victory, ours or
  a rival's, has a victory type and a turn; an elimination or a stopped game
  has neither and is left out. Some series were played to a shorter limit
  (170, 160 and 120 turns in the Score series of 2026-11-12 to 15), where the
  limit's Score victory and the victories it cut off would bend the chart, so
  a game counts only when its run summary on the ledger
  (`runs/<tag>/summary.json`) says Online speed and a limit of at least 250
  turns. A run with no summary is left out too, and so is a table with more
  than one CIVVIS agent at it, where a win is either agent's.

The record holds, for three windows of each kind (its last 7 days, its last
30 days, every game), the games counted and for each victory type: the games
it ended, the CIVVIS wins among them (against the AI only; in self-play every
winner is a CIVVIS agent), the median turn, and the count on each turn from 1
to 250. The games against the AI are a kind per level, under `levels`, and a
level nobody has played is not in it.
A victory CIVVIS won at least once also holds CIVVIS's wins on each turn
(`won_turns`), so the page can draw a level's games three times (operator
2026-11-21: "start with all victories by type along timeline, then just the
deity ai wins, then the civvis wins"): what is left of a turn's count after
CIVVIS's wins is the AI's.
The page groups the turns into spans itself; a single turn matters, because
the Diplomatic victories land on the World Congress's own turns (185, 205,
225 and 245 at Online speed).
A window is measured back from the kind's own newest game, a level's from
that level's, so a snapshot left unrefreshed, or a level last played weeks
ago, still shows its last week rather than an empty one, and the page says
which days each window holds.

Self-play has two shorter windows as well (operator 2026-11-24: "to win
analytics civvis self play, add 3 days and 1 day options please. 1 day
covers last 24 hrs"): the 24 hours and the 72 hours before its newest game
finished, counted game by game. The longer windows count whole batches by
the day each ended, which a day cannot be read from: a batch runs for six
hours to a day and a half. A game's row carries no clock, so `--self-play`
works out when each game of the last three days finished (`part_finishes`)
and the snapshot holds those two windows already counted, under `last`.

Over the charts the page opens on the benchmark against the game's AI
(operator 2026-11-22: "to the top of win analytics roughly, please list our
win rate against lv 4... lv 8 deity ai in tournament games"; and 2026-11-23:
"at the top of win analytics, we should have a last 1 day win rate col, last
3 days, last 7 days, last 30 days. this will help us track win rates. order
the cols lv 8 down to level 4. this will be our primary Firaxis Civ 6 AI
benchmark - win rate on each level. half the games can be diplo, half no
diplo. we should have a table on the left the is with diplo excluded and a
table on the right that allows diplo wins. we can drop the wins, losses.
games (n) should be listed after each value. so like 100% (5) or 14% (181).
at the top, we should have win rate (total games)"): two tables, the games
played with the Diplomatic victory on and the games played with it switched
off, each a row per level from Deity (Lv 8) down to Prince (Lv 4) and a column
per window, the last 2, 7 and 30 days and every game (operator 2026-12-11:
"lets change last 30 days on our win rate tables to 'All'", then "lets
change win rate table cols to 2 days, 7 days, 30 days, all"; until then the
last 1, 3 and 7 days), a cell being CIVVIS's win rate and the games it is a
share of. The
games with it on are the left table (later on 2026-11-23, reversing the
sides first asked for: "put diplo victory allowed to the left of no diplo
victory"). Its games are the tournaments' own, every
finished game of every tournament the Tournaments page lists
(`data/tournaments.json`, counted by `home_rankings.tournament_series`), so
the two pages agree: a win is CIVVIS's victory and anything else a finished
game ended in is a loss, a rival's victory, our elimination or a game
conceded early. That is a wider count than the charts', which have no place
for a game without a victory. Which table a game stands in is the game's own
setup, read off its run summary on the ledger (`tables_of`): what the game
itself reported of its Diplomatic victory, or what a hotseat table was asked
to switch off. A game whose summary does not say is in neither table.
A third table holds the Lv 8 Deity games played with the Religious victory
off as well (operator 2026-11-27: "add a third category to the tournament
for lv 8 deity no diplo no religion. lets grind this hard. self improve from
our mistakes."), a row of its own and no game of the Diplo Off table's: the
host's bench conductor plays them as benchmark games, tagged as the others
are, so the game's own Religious switch is all that tells them apart. The
record holds it under `tournament_rates`: `tables.on`, `tables.off` and
`tables.religion_off`, each with its levels and every window, and `to`, the
newest tournament game's start, which every window but All is measured back
from in whole days of 24 hours, so every cell of every table is the same
days' games.

The record also holds the tree of build orders
(operator 2026-11-23: "add a tree for the early build order win rates for
deity games. meaning, when scout was built first, what percentage of those
games won? when settler was secnod, what percentage of scout-settler won? a
person should be able to click thourgh and see the win rates of all the
units. we should sort the tree by win rates descending ... add this chart to
the top of win analytics"): for the games against Deity, the capital's first
step, then the second after each first, and so on, each with CIVVIS's win
rate over the games that opened that way and those games, listed best win
rate first. A game's opening is what `civ6_ladder.opening_builds` reads off
its first run's events: the capital's build order, what its production
finished and, marked, what it dropped unfinished (operator 2026-11-24:
"capital cant make a settler first - needs 2 pop": a Scout taken up on turn
1 and dropped at pop 2 for a Settler is "Scout, dropped", then "Settler"), a
bought or handed-over item not among them. The tree the page shows leaves
the dropped steps out (operator 2026-11-26: "lets also not list the dropped
in the trie for Capital Build ORder"); the record keeps them. A run's summary on the ledger
carries it (`build_order`, and `build_order_reading`, the way it was read),
and the games before the harness wrote it the way the reader reads now are
in a snapshot, `data/research/build_orders.json`, which `--build-orders`
fills from the event logs on the ledger branch: a 5 MB log a game is too
much to read at every publish, and a finished game's opening never changes.
A publish reads off their logs the few openings neither holds
(`BUILD_READ_AT_PUBLISH`): the games played since the snapshot was filled by
a harness still on an older reader. Its games are
every finished game against Deity on the run ledger with one CIVVIS agent in
it, counted as the civ table counts them (a win, or a loss: a rival's
victory, our elimination, a game conceded early), less the games whose
opening is in no log (a game reloaded from a save whose first run was never
published). The record holds it under `build_orders`.

The tree stood on this page for one day. It moved to Civ Analytics
(`beta/civs.html`) on 2026-11-23 (operator: "add another page: Civ
Analytics. First can be the civ records (pulled from win analytics), then
early build order"), whose filler (`beta/civs_page.py`) takes it from the
record built here, so it is read one way for both. A page with no place for
it, Win Analytics since then, is not sent it (`for_page`).

Like the home page's tables this runs inside the script that publishes the
whole site, so what it cannot read costs the page its figures, said on
stderr, and never costs the site its publish. A lane is filled by its own
revision's copy of this script from its own revision's snapshot (`fill` in
`beta/publish.sh`), and both lanes count the games against the AI off the
run ledger as of the build. Until 2026-11-22 both lanes were sent head's
figures by head's script, while the page a lane served was its own
revision's: a page from before the level picker reads the Deity games under
`deity`, and `for_page` still hands such a page that.
"""

from __future__ import annotations

import datetime
import functools
import hashlib
import json
import math
import os
import pathlib
import re
import subprocess
import sys

import home_rankings as ranks
import interpretability_page
import page_slot
import self_play_hours
import self_play_page

SLOT = page_slot.named("research-data")

#: The snapshot of the self-play games, in the source tree.
SELF_PLAY = pathlib.Path("data/research/self_play_endings.json")

#: Civilization VI's victory types, in the order the page lists them (and so
#: the order of their colours), under the keys the simulator's rows use. The
#: ledger's names map onto them through `LEDGER`.
VICTORIES = ["science", "culture", "diplomatic", "religious", "domination", "score"]
LEDGER = {
    "VICTORY_TECHNOLOGY": "science",
    "VICTORY_CULTURE": "culture",
    "VICTORY_DIPLOMATIC": "diplomatic",
    "VICTORY_RELIGIOUS": "religious",
    "VICTORY_CONQUEST": "domination",
    "VICTORY_SCORE": "score",
}

#: The table both kinds are played at, and the game's length in turns.
TURNS = 250
TABLE = {"players": 6, "map": "Continents.lua"}

#: The level the page opens on: Deity, the level most of the games against
#: the AI were played at.
OPENING_LEVEL = 8

#: The levels the page lists, on its slider and in its tables of win rates:
#: Prince to Deity, the levels the benchmark tournament deals (operator
#: 2026-11-23: "ai level in charts can go from lv 4 to lv 8"). A game against
#: a lower level is in no chart and not in the record.
LEVELS = [4, 5, 6, 7, 8]

#: The windows, newest first: days back from a kind's newest game (`None` is
#: every game).
WINDOWS = [("7", 7), ("30", 30), ("all", None)]

#: Self-play's two shorter windows, in days of 24 hours back from the moment
#: its newest game finished (operator 2026-11-24: "add 3 days and 1 day
#: options please. 1 day covers last 24 hrs"). They are counted when the
#: snapshot is taken, from each game's own finish.
RECENT = [("1", 1), ("3", 3)]

#: The tournaments' definitions, in the source tree, and what the tables
#: of win rates list (operator 2026-11-23): their rows, the levels from Deity
#: down to Prince ("order the cols lv 8 down to level 4"), their columns, the
#: days back from the newest tournament game ("a last 1 day win rate col,
#: last 3 days, last 7 days, last 30 days"), and the tables themselves, the
#: games with the Diplomatic victory on before the games with it off (he
#: first asked for "a table on the left the is with diplo excluded and a
#: table on the right that allows diplo wins", and later that day reversed
#: it: "put diplo victory allowed to the left of no diplo victory"), each
#: with the levels it lists. The third, the games with the Religious victory
#: off as well (operator 2026-11-27: "add a third category to the tournament
#: for lv 8 deity no diplo no religion"), lists all five levels from Deity
#: down to Prince, matching the other three tables and the ELO Leaderboard
#: (T11 and T12 play Lv 4 and Lv 5 here too). The fourth is the 2P Pangaea
#: duels. Every single-seat tournament definition plus `civvis-t12-` and any
#: future unlisted `civvis-t<N>-` series (`rated_specs`, `UNLISTED_SERIES`)
#: counts, each game in the table of its own category (`rate_table`) and
#: never a modded AI or multi-CIVVIS table.
TOURNAMENTS = pathlib.Path("data/tournaments.json")
RATE_LEVELS = LEVELS[::-1]
#: The columns are the last 2, 7 and 30 days and every game, `None`
#: (operator 2026-12-11: "lets change last 30 days on our win rate tables to
#: 'All'", then "lets change win rate table cols to 2 days, 7 days, 30 days,
#: all"; until then the last 1, 3 and 7 days and All).
RATE_DAYS = [2, 7, 30, None]
RATE_TABLES = [("on", RATE_LEVELS), ("off", RATE_LEVELS), ("religion_off", RATE_LEVELS),
               ("duel", RATE_LEVELS)]
DUEL_VICTORIES = {"conquest": True, "score": True, "diplomatic": False,
                  "religious": False, "technology": False, "culture": False}
#: Prefix of a numbered tournament tag (`civvis-t12-`, `civvis-t14-`, ...).
TOURNAMENT_TAG = re.compile(r"^(civvis-t(\d+)-)")
#: First numbered series beyond `data/tournaments.json`'s single-seat tables
#: (T1–T11) that may hold unmodded single-seat Firaxis games (T12, future
#: T14+, etc.), so new series update the win-rate tables automatically
#: without needing a hand-edited allowlist. Modded seats (`rival_mods`) and
#: multi-CIVVIS tables (`+` in `civ`) are excluded in `tournament_games`.
UNLISTED_SERIES_MIN = 12
UNLISTED_SERIES = (
    {"start": "civvis-t12-", "prefix": "civvis-t12-", "indefinite": True, "match": {}},
)

#: The snapshot of the openings, in the source tree, and what the tree of
#: build orders lists (operator 2026-11-23: "early build order win rates for
#: deity games"): the games against this level, this many builds deep, and
#: the builds after an opening only when at least this many games share it
#: (under one game stands a single line of 0% or 100%).
BUILD_ORDERS = pathlib.Path("data/research/build_orders.json")
BUILD_LEVEL = 8
BUILD_DEPTH = 8
BUILD_BRANCH = 2
#: An opening is set against every other game from this many games of its own.
BUILD_STANDS = 30

#: A step of a build order the capital dropped unfinished, as the step's
#: item stands among a game's builds and in the snapshot's `items`
#: (`UNIT_SCOUT:dropped`; operator 2026-11-24: show a dropped item, marked).
DROPPED = ":dropped"

#: How many games' openings a publish reads off their logs when neither the
#: snapshot nor a run summary holds them as the reader reads now: the games
#: since the snapshot was last filled whose summaries were written by a
#: harness still on an older reader, and the few whose opening is in no log.
BUILD_READ_AT_PUBLISH = 200

#: A build's name where Civilization VI's own is not its type's words: the
#: buildings and districts the game names otherwise, and the units that
#: replace another for one civ, whose type leads with the civ.
BUILD_NAMES = {
    "BUILDING_WALLS": "Ancient Walls",
    "BUILDING_GOV_TALL": "Audience Chamber",
    "BUILDING_GOV_WIDE": "Ancestral Hall",
    "BUILDING_GOV_CONQUEST": "Warlord\u2019s Throne",
    "BUILDING_GOV_CITYSTATES": "Foreign Ministry",
    "BUILDING_GOV_SPIES": "Intelligence Agency",
    "BUILDING_GOV_FAITH": "Grand Master\u2019s Chapel",
    "DISTRICT_THEATER": "Theater Square",
    "DISTRICT_GOVERNMENT": "Government Plaza",
    "UNIT_SUMERIAN_WAR_CART": "War-Cart",
    "UNIT_MAYAN_HULCHE": "Hul\u2019che",
    "UNIT_EGYPTIAN_CHARIOT_ARCHER": "Maryannu Chariot Archer",
    "PROJECT_ENHANCE_DISTRICT_HOLY_SITE": "Holy Site Prayers",
    "PROJECT_ENHANCE_DISTRICT_CAMPUS": "Campus Research Grants",
    "PROJECT_ENHANCE_DISTRICT_THEATER": "Theater Square Festival",
    "PROJECT_ENHANCE_DISTRICT_COMMERCIAL_HUB": "Commercial Hub Investment",
    "PROJECT_ENHANCE_DISTRICT_HARBOR": "Harbor Shipping",
    "PROJECT_ENHANCE_DISTRICT_ENCAMPMENT": "Encampment Training",
    "PROJECT_ENHANCE_DISTRICT_INDUSTRIAL_ZONE": "Industrial Zone Logistics",
}
BUILD_CIVS = (
    "AMERICAN", "ARABIAN", "AZTEC", "BABYLONIAN", "BRAZILIAN", "BYZANTINE", "CHINESE", "COLOMBIAN", "CREE",
    "DUTCH", "EGYPTIAN", "ENGLISH", "ETHIOPIAN", "FRENCH", "GAUL", "GEORGIAN", "GERMAN", "GREEK", "INCA",
    "INDIAN", "INDONESIAN", "JAPANESE", "KHMER", "KONGO", "KOREAN", "MACEDONIAN", "MALI", "MAORI", "MAPUCHE",
    "MAYAN", "MONGOLIAN", "NORWEGIAN", "NUBIAN", "OTTOMAN", "PERSIAN", "PHOENICIA", "POLISH", "PORTUGUESE",
    "ROMAN", "RUSSIAN", "SCOTTISH", "SCYTHIAN", "SPANISH", "SUMERIAN", "SWEDISH", "VIETNAMESE", "ZULU",
)


def per_turn(turns: dict[int, int]) -> list[int]:
    """The count on each turn of the game, turn 1 first.

    A victory the simulator finds as the last turn ends is stamped with the
    turn after it (a handful of Culture victories read 251), so that turn is
    the last one's. Any other turn outside the game is dropped."""
    out = [0] * TURNS
    for turn, count in turns.items():
        if turn == TURNS + 1:
            turn = TURNS
        if 1 <= turn <= TURNS:
            out[turn - 1] += count
    return out


def median(turns: dict[int, int]) -> int | None:
    """The middle turn of a set of endings (the lower middle of an even set)."""
    total = sum(turns.values())
    if not total:
        return None
    seen = 0
    for turn in sorted(turns):
        seen += turns[turn]
        if 2 * seen >= total:
            return turn
    return None


def window(groups: list[dict], days: int | None, until: str | None = None) -> dict | None:
    """One window of one kind, from its groups (a batch or a day each, with a
    `day`, a `games` count and per victory a turn -> count map in `turns`,
    and CIVVIS wins the same way in `won`). It counts back from the newest of
    them, or from the day `until` where they are a part of a whole: `None`
    when the part then has no games."""
    if not groups:
        return None
    newest = max(g["day"] for g in groups)
    since = None
    if days is not None:
        since = (datetime.date.fromisoformat(until or newest) - datetime.timedelta(days=days - 1)).isoformat()
    kept = [g for g in groups if since is None or g["day"] >= since]
    if not kept:
        return None
    games = sum(g["games"] for g in kept)
    victories = {}
    for victory in VICTORIES:
        turns: dict[int, int] = {}
        won: dict[int, int] = {}
        for g in kept:
            for turn, count in g["turns"].get(victory, {}).items():
                turns[int(turn)] = turns.get(int(turn), 0) + count
            for turn, count in g.get("won", {}).get(victory, {}).items():
                won[int(turn)] = won.get(int(turn), 0) + count
        victories[victory] = {
            "games": sum(turns.values()),
            "won": sum(won.values()),
            "median": median(turns),
            "turns": per_turn(turns),
        }
        if won:
            # Only where there is a win to place: self-play has none, and a
            # row of 250 zeros per victory and window is weight the page
            # reads as the same thing when it is missing.
            victories[victory]["won_turns"] = per_turn(won)
    return {
        "from": min(g["day"] for g in kept),
        "to": newest,
        "games": games,
        "victories": victories,
    }


#: Where a run's summary sits on the ledger branch.
SUMMARY_REF = "refs/remotes/origin/ledger:runs/{tag}/summary.json"

#: The directory of the ledger branch that holds a directory for each run.
RUNS_REF = SUMMARY_REF.split("/{tag}/")[0]

#: A run's summary, asked of the run's own directory.
SUMMARY_IN_RUN = "{tree}:" + SUMMARY_REF.split("/{tag}/")[1] + "\n"


def run_trees(source: pathlib.Path) -> dict[str, str]:
    """Each run's directory on the ledger branch, by the run's tag: the object
    git holds it as, from one listing of `runs`. Empty when there is no
    ledger to list."""
    try:
        listed = subprocess.run(
            ["git", "-C", str(source), "ls-tree", "-z", RUNS_REF], capture_output=True, check=False
        )
    except OSError:
        return {}
    trees = {}
    for entry in listed.stdout.split(b"\0"):
        head, tab, name = entry.partition(b"\t")
        fields = head.split()
        if tab and len(fields) == 3 and fields[1] == b"tree":
            trees[name.decode("utf-8", "replace")] = fields[2].decode()
    return trees


#: Exact keys in `runs/*/summary.json` read by any site chart script.
#: Kept as an allowlist when building `CIVVIS_FILL_CACHE/summary_extracts`
#: so 349 MB of ledger summaries (and future large debug keys) stay ~18 MB
#: and are read from git once per lane instead of 15-20 times.
#: A key a script asks for and this leaves out reads as missing on the
#: published pages alone, so `research_page_test` reads the scripts and
#: holds the two to one another.
_SUMMARY_KEEP_KEYS = frozenset((
    "speed",
    "max_turns",
    "seat",
    "victories_off",
    "victory_target",
    "outcome",
    "rival_mods",
    "by_player",
    "build_order",
    "build_order_reading",
    "founding_marks",
    "first_invasion",
    "policy_tech_marks",
    "economy_marks",
    "diplo_wonder_marks",
    "clock_margin",
    "religion_marks",
    "screen_gene",
    "screen_arm",
    "launch_marks",
    "space_person_marks",
    "tech_marks",
    "culture_marks",
    "boosts",
    "reach_marks",
    "raid_marks",
    "production_spent",
    "rival_turns",
    "forced",
    "finished_utc",
))
_SUMMARY_EXTRACTS: dict[tuple[str, str, str], dict[str, dict | None]] = {}


def _runs_tree_rev(source: pathlib.Path) -> str | None:
    try:
        shown = subprocess.run(
            ["git", "-C", str(source), "rev-parse", "--verify", "--quiet", RUNS_REF],
            capture_output=True, text=True, check=False,
        )
    except OSError:
        return None
    return shown.stdout.strip() if shown.returncode == 0 and shown.stdout.strip() else None


def _load_summary_extracts(
    source: pathlib.Path, cache_dir: str, tags: list[str]
) -> dict[str, dict | None] | None:
    """Incrementally load and persist compact per-run summary extracts for
    requested `tags` under `cache_dir`, keyed by the `runs` tree OID so stale
    data can never be reused and unrequested ledger blobs are never fetched."""
    runs_oid = _runs_tree_rev(source)
    if not runs_oid:
        return None
    source_key = str(source.resolve())
    memo_key = (source_key, cache_dir, runs_oid)
    cache_hash = hashlib.sha256(f"{source_key}\0{runs_oid}".encode("utf-8")).hexdigest()[:16]
    cache_path = pathlib.Path(cache_dir) / f"summary_extracts_{cache_hash}.json"
    extracts = _SUMMARY_EXTRACTS.get(memo_key)
    if extracts is None:
        extracts = {}
        if cache_path.is_file():
            try:
                cached = json.loads(cache_path.read_text(encoding="utf-8"))
                if isinstance(cached, dict):
                    extracts = cached
            except (OSError, ValueError):
                pass
        _SUMMARY_EXTRACTS[memo_key] = extracts
    missing = sorted({tag for tag in tags if "/" not in tag and tag not in extracts})
    if not missing:
        return extracts
    trees = run_trees(source)
    if not trees:
        return extracts or None
    to_read = [tag for tag in missing if tag in trees]
    dirty = False
    for tag in missing:
        if tag not in trees:
            extracts[tag] = None
            dirty = True
    if to_read:
        asked = "".join(SUMMARY_IN_RUN.format(tree=trees[tag]) for tag in to_read).encode()
        try:
            shown = subprocess.run(
                ["git", "-C", str(source), "cat-file", "--batch"], input=asked, capture_output=True, check=False
            )
        except OSError:
            return extracts
        out, at = shown.stdout, 0
        for tag in to_read:
            end = out.find(b"\n", at)
            if end < 0:
                break
            head = out[at:end].split()
            at = end + 1
            if len(head) != 3 or not head[2].isdigit():
                extracts[tag] = None
                dirty = True
                continue
            size = int(head[2])
            body, at = out[at : at + size], at + size + 1
            try:
                summary = json.loads(body)
            except ValueError:
                extracts[tag] = None
                dirty = True
                continue
            extracts[tag] = (
                {k: v for k, v in summary.items() if k in _SUMMARY_KEEP_KEYS}
                if isinstance(summary, dict)
                else None
            )
            dirty = True
    if dirty:
        try:
            cache_path.parent.mkdir(parents=True, exist_ok=True)
            tmp = cache_path.with_suffix(".tmp")
            tmp.write_text(json.dumps(extracts, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")
            tmp.replace(cache_path)
        except OSError:
            pass
    return extracts


def summaries(source: pathlib.Path, tags: list[str], said) -> dict[str, object]:
    """What each run's summary on the ledger branch says (`said`, asked of the
    summary), read in one pass. A run whose summary is missing or unreadable
    is not in the answer.

    Each summary is asked of its run's own directory (`run_trees`), not by
    its path from the top of the branch. `runs` holds a directory for every
    run, 366 KB of names on 2026-12-14, and git reads a directory anew each
    time a path goes through it: asked by path, 7,084 summaries read `runs`
    7,084 times. On one machine that pass took 4.8 s by path and 2.1 s this
    way, the same answers, and what is left is the reading of 349 MB of
    JSON. How dear a reading of `runs` is depends on how the clone came by
    it: whole, as a clone of one commit of the ledger has it, the pages ask
    often enough that a lane's page assembly took 193 s where a full
    clone's took 74 s (publish run 49425169245). The publish job's fetch
    keeps the ledger's history of directories for that reason
    (`.github/scripts/publish-fetch.sh`), and this asks in a way that does
    not need it. When `CIVVIS_FILL_CACHE` is set (during `beta/publish.sh`),
    requested runs are extracted incrementally into a lane-scoped compact
    cache shared across every page script."""
    if not tags:
        return {}
    cache_dir = os.environ.get("CIVVIS_FILL_CACHE")
    if cache_dir:
        extracts = _load_summary_extracts(source, cache_dir, tags)
        if extracts is not None:
            found: dict[str, object] = {}
            slash_tags: list[str] = []
            for tag in tags:
                if "/" in tag:
                    slash_tags.append(tag)
                else:
                    entry = extracts.get(tag)
                    if isinstance(entry, dict):
                        found[tag] = said(entry)
            if not slash_tags:
                return found
            asked = "".join(SUMMARY_REF.format(tag=tag) + "\n" for tag in slash_tags).encode()
            try:
                shown = subprocess.run(
                    ["git", "-C", str(source), "cat-file", "--batch"], input=asked, capture_output=True, check=False
                )
            except OSError:
                return found
            out, at = shown.stdout, 0
            for tag in slash_tags:
                end = out.find(b"\n", at)
                if end < 0:
                    break
                head = out[at:end].split()
                at = end + 1
                if len(head) != 3 or not head[2].isdigit():
                    continue
                size = int(head[2])
                body, at = out[at : at + size], at + size + 1
                try:
                    summary = json.loads(body)
                except ValueError:
                    continue
                if isinstance(summary, dict):
                    found[tag] = said(summary)
            return found
    trees = run_trees(source)
    # A name with a slash in it is no directory of `runs`; it is asked by its
    # path, as every name was. Any other name `runs` does not list has no
    # summary to ask for.
    held = [tag for tag in tags if tag in trees or "/" in tag]
    if not held:
        return {}
    asked = "".join(
        SUMMARY_IN_RUN.format(tree=trees[tag]) if tag in trees else SUMMARY_REF.format(tag=tag) + "\n" for tag in held
    ).encode()
    try:
        shown = subprocess.run(
            ["git", "-C", str(source), "cat-file", "--batch"], input=asked, capture_output=True, check=False
        )
    except OSError:
        return {}
    out, at, found = shown.stdout, 0, {}
    for tag in held:
        end = out.find(b"\n", at)
        if end < 0:
            break
        head = out[at:end].split()
        at = end + 1
        if len(head) != 3 or not head[2].isdigit():
            continue  # "<name> missing"
        size = int(head[2])
        body, at = out[at : at + size], at + size + 1
        try:
            summary = json.loads(body)
        except ValueError:
            continue
        if isinstance(summary, dict):
            found[tag] = said(summary)
    return found


def limits(source: pathlib.Path, tags: list[str]) -> dict[str, tuple]:
    """Each run's speed and turn limit, `(speed, max_turns)`, from its summary
    on the ledger branch."""
    return summaries(source, tags, lambda summary: (summary.get("speed"), summary.get("max_turns")))


def unmodded_limits(source: pathlib.Path, tags: list[str]) -> dict[str, tuple]:
    """`limits` for runs whose rivals played Civilization VI's own AI (leaving
    out runs whose summary names `rival_mods`)."""
    return {
        tag: pair
        for tag, pair in summaries(
            source,
            tags,
            lambda summary: None if summary.get("rival_mods") else (summary.get("speed"), summary.get("max_turns")),
        ).items()
        if pair is not None
    }


def victory_on(summary: dict, victory: str) -> bool | None:
    """Whether a run was played with a victory (`diplomatic`, `religious`)
    on, as its summary says. A hotseat table's names what the table was
    asked to switch off (`victories_off`); a single-player game's carries
    what the game itself reported once the board was up (`seat.victories`, a
    switch per victory type). `None` when it says neither: a launch that
    never reached a board, or a run from before the game reported its
    switches."""
    seat = summary.get("seat")
    reported = seat.get("victories") if isinstance(seat, dict) else None
    on = reported.get(victory) if isinstance(reported, dict) else None
    if isinstance(on, bool):
        return on
    off = summary.get("victories_off")
    return f"VICTORY_{victory.upper()}" not in off if isinstance(off, list) else None


def diplomatic(summary: dict) -> bool | None:
    """Whether a run was played with the Diplomatic victory on (`victory_on`)."""
    return victory_on(summary, "diplomatic")


def religious(summary: dict) -> bool | None:
    """Whether a run was played with the Religious victory on (`victory_on`)."""
    return victory_on(summary, "religious")


def victories(summary: dict) -> dict[str, bool | None]:
    """Prefer the game's own switches; keep legacy Diplo and Religion rows."""
    seat = summary.get("seat") or {}
    actual = seat.get("victories") if isinstance(seat, dict) else None
    if isinstance(actual, dict) and actual:
        return {name: value for name, value in actual.items() if isinstance(value, bool)}
    return {name: victory_on(summary, name) for name in ("diplomatic", "religious")}


def victories_of(source: pathlib.Path, tags: list[str]) -> dict[str, dict]:
    """Each run's victories (`victories`), from its summary on the ledger
    branch. A run whose summary is missing is not in the answer."""
    return summaries(source, tags, victories)


def switches(source: pathlib.Path, tags: list[str]) -> dict[str, bool]:
    """Each run's Diplomatic victory, on or off, from its summary on the
    ledger branch. A run whose summary does not say is not in the answer."""
    return {tag: on for tag, on in summaries(source, tags, diplomatic).items() if on is not None}


def rate_table(summary: dict) -> str | None:
    """The table of win rates a run's game stands in (`RATE_TABLES`), as its
    summary says: `on` with the Diplomatic victory on, `off` with it off,
    and `religion_off` with the Religious victory off as well, which is
    never also `off`; `duel` for a 2P Pangaea Duel played for Domination and
    Score alone. A summary silent on the Religious victory is a game
    with it on, as every game was before the third table. `None` when it
    says nothing of the Diplomatic victory, for a game with only the
    Religious victory off, and for a table of neither six players nor a
    duel's two, which no table lists. It is the game's category on ELO
    Rankings too (`elo_page.benchmark_games`)."""
    seat = summary.get("seat")
    if isinstance(seat, dict) and seat.get("players") == 2:
        # Never pool a partial or misconfigured Duel with a six-player cohort.
        actual = seat.get("victories")
        if (seat.get("size") == "MAPSIZE_DUEL" and seat.get("map") == "Pangaea.lua"
                and seat.get("speed") == "GAMESPEED_ONLINE"
                and isinstance(actual, dict)
                and ranks.played_with(actual, DUEL_VICTORIES, strict=True)):
            return "duel"
        return None
    if isinstance(seat, dict) and isinstance(seat.get("players"), int) and seat["players"] != TABLE["players"]:
        # A table of another size (T10's three players) is no six-player game.
        return None
    on = diplomatic(summary)
    if on is None:
        return None
    if religious(summary) is False:
        return None if on else "religion_off"
    return "on" if on else "off"


#: What `tables_of` answers for a run whose rivals played an AI mod: no
#: table lists it, and `tournament_games` leaves its game out.
MODDED = "rival_mods"
#: The endings that are a result: a game abandoned or cut off has none.
RESULTS = ("win", "defeat", "rival_victory")


def table_or_mod(summary: dict) -> str | None:
    """A run's table of win rates (`rate_table`), or `MODDED` when its summary
    names the AI mods its rivals played (`rival_mods`, `[]` for Firaxis'
    own AI)."""
    return MODDED if summary.get("rival_mods") else rate_table(summary)


def tables_of(source: pathlib.Path, tags: list[str]) -> dict[str, str]:
    """Each run's table of win rates (`table_or_mod`), from its summary on the
    ledger branch. A run whose summary names none is not in the answer."""
    return {tag: name for tag, name in summaries(source, tags, table_or_mod).items() if name}


def full_length(limit: tuple | None) -> bool:
    """Whether a run was played at Online speed to at least the game's 250 turns."""
    if not limit:
        return False
    speed, max_turns = limit
    return speed == "GAMESPEED_ONLINE" and isinstance(max_turns, int) and max_turns >= TURNS


def level_name(level: int) -> str:
    """A level as the site writes it: `Lv 4 Prince`."""
    return f"Lv {level} {ranks.CIV6_RUNGS[level - 1].title()}"


def level_groups(rows: list[dict], limit=lambda tags: {}) -> dict[int, list[dict]]:
    """The verification games that ended in a victory, by the level the
    game's AI played at (Deity is 8), of the levels the page lists
    (`LEVELS`): for each level a group per day a game began.
    `limit` answers each ending run's speed and turn limit (`limits`);
    a game not played to the full length is left out. So is a table with more
    than one CIVVIS agent at it (its row names them all, `A+B`): either agent
    winning is a win there, which is not one agent's chance against the AI.
    A level with no game counted is not in the answer."""
    games: dict[str, list[dict]] = {}
    modded_games = {ranks.game_key(row) for row in rows if row.get("rival_mods")}
    for row in rows:
        if ranks.level(row.get("difficulty")) not in LEVELS or "+" in str(row.get("civ") or ""):
            continue
        if any(row.get(key) != value for key, value in TABLE.items()):
            continue
        if isinstance(row.get("max_turns"), int) and row["max_turns"] < TURNS:
            continue
        key = ranks.game_key(row)
        if key and key not in modded_games and row.get("outcome") in ranks.OUTCOMES:
            games.setdefault(key, []).append(row)
    endings = {}
    for key, runs in games.items():
        ending = min(runs, key=lambda row: ranks.OUTCOMES.index(row["outcome"]))
        victory = LEDGER.get(ending.get("victory"))
        turn = ending.get("turns")
        if ending["outcome"] in ("win", "rival_victory") and victory and isinstance(turn, int) and 1 <= turn <= TURNS:
            endings[key] = (ending, victory, turn)
    known = limit([ending.get("tag") or key for key, (ending, _, _) in endings.items()])
    levels: dict[int, dict[str, dict]] = {}
    for key, (ending, victory, turn) in endings.items():
        if not full_length(known.get(ending.get("tag") or key)):
            continue
        day = ranks.began(key, games[key])
        days = levels.setdefault(ranks.level(ending.get("difficulty")), {})
        group = days.setdefault(day, {"day": day, "games": 0, "turns": {}, "won": {}})
        group["games"] += 1
        tally = group["turns"].setdefault(victory, {})
        tally[turn] = tally.get(turn, 0) + 1
        if ending["outcome"] == "win":
            tally = group["won"].setdefault(victory, {})
            tally[turn] = tally.get(turn, 0) + 1
    return {level: sorted(days.values(), key=lambda g: g["day"]) for level, days in sorted(levels.items())}


#: The table every continuous batch plays, as its report's profile says it.
BATCH_TABLE = {"players": 6, "map": "continents", "turns": 250, "speed": "online", "rivals": "", "difficulty": "prince"}
#: The days of batches the page draws, back from the newest.
RULE_DAYS = 30
#: The games of a set the newest batch is read by itself with: a share of
#: them is known to three points.
NEWEST_GAMES = 1000


def rule_batches(found: list[tuple[str, dict]]):
    """When each batch of `BATCH_TABLE` began, and how its games ended:
    `(YYYY-MM-DD HH:MM, {the victories off, or "none": {victory: games}})`."""
    for name, report in found:
        profile, endings = report["profile"], report.get("endings") or {}
        began = self_play_page.began(name, report)
        if not began or any(profile.get(key) != value for key, value in BATCH_TABLE.items()):
            continue
        if profile.get("victory_mask") == "":
            yield began, {"none": {v: (row or {}).get("games", 0) for v, row in (endings.get("by_kind") or {}).items()}}
        else:
            yield began, {off: {v: sum((row.get("won_by") or {}).get(v, 0) for row in kinds.values()) for v in VICTORIES}
                          for off, kinds in (endings.get("by_mask_target") or {}).items()}


def self_play_rules(found: list[tuple[str, dict]]) -> list | None:
    """How self-play's games ended, a day of batches at a time, apart for the
    victories they allowed: `[the victories off, or "none", [[day, games by
    each of `VICTORIES`], ...]]`, every victory on first.

    A batch has dealt its games three sets in turn since 2026-12-12, and two
    of the three have the Diplomatic victory off. Counted together it won 30%
    of the games in the week to 2026-12-22; it won nine in ten of those that
    allowed it, up from three in ten at the start of the month."""
    sets: dict[str, dict[str, list[int]]] = {}
    for began, ends in rule_batches(found):
        for off, won in ends.items():
            day = sets.setdefault(off, {}).setdefault(began[:10], [0] * len(VICTORIES))
            for place, victory in enumerate(VICTORIES):
                day[place] += won.get(victory, 0)
    if not sets:
        return None
    newest = datetime.date.fromisoformat(max(day for days in sets.values() for day in days))
    since = (newest - datetime.timedelta(days=RULE_DAYS - 1)).isoformat()
    kept = [[off, [[day, *won] for day, won in sorted(days.items()) if day >= since and sum(won)]] for off, days in sets.items()]
    return sorted(([off, days] for off, days in kept if days), key=lambda held: (held[0] != "none", len(held[0]))) or None


def newest_rules(found: list[tuple[str, dict]]) -> dict | None:
    """How the newest batch's games ended, by the victories they allowed:
    `{the victories off, or "none": games by each of `VICTORIES`}`, of a batch
    with `NEWEST_GAMES` or more of each.

    ⭐ WHY (2026-12-24). The page called a day's games what self-play does
    "now", and a day holds up to eleven batches. On December 24, 2026 four of
    five were built before the World Congress votes were changed: it said 76%
    ended in a Diplomatic victory, and of the newest batch 33% did."""
    for _, ends in sorted(rule_batches(found), key=lambda batch: batch[0], reverse=True):
        if ends and all(sum(won.values()) >= NEWEST_GAMES for won in ends.values()):
            return {off: [won.get(victory, 0) for victory in VICTORIES] for off, won in ends.items()}
    return None


def congress_votes(source: pathlib.Path, found: list[tuple[str, dict]]) -> dict | None:
    """The World Congress trial (`interpretability_page.votes`) beside the
    batches of the days drawn, each by its own start: a day's batches can be
    from both sides of a change. `between` is the Diplomatic victories and the
    games of the batches whose votes moved."""
    played = sorted((began, ends["none"]) for began, ends in rule_batches(found) if "none" in ends)
    if not played:
        return None
    since = (datetime.date.fromisoformat(played[-1][0][:10]) - datetime.timedelta(days=RULE_DAYS - 1)).isoformat()
    told = interpretability_page.votes(source, [batch for batch in played if batch[0] >= since])
    if told and "until" in told:
        moving = [won for began, won in played if max(since, told["since"]) <= began < told["until"]]
        told["between"] = [sum(won.get("diplomatic", 0) for won in moving), sum(sum(won.values()) for won in moving)]
    return told


def culture_turn(found: list[tuple[str, dict]]) -> dict | None:
    """What the free seats' turn to Culture did (`interpretability_page.
    CULTURE_SINCE`): the moment of the first batch with it, and for each set
    with Diplomatic off the games Culture won and all games, in the week of
    batches before it and in those since. `None` until a batch of each is in."""
    since = interpretability_page.CULTURE_SINCE
    week = (datetime.datetime.strptime(since, "%Y-%m-%d %H:%M") - datetime.timedelta(days=7)).strftime("%Y-%m-%d %H:%M")
    sets: dict[str, list[list[int]]] = {}
    for began, ends in rule_batches(found):
        for off, won in ends.items():
            if off != "none" and began >= week:
                held = sets.setdefault(off, [[0, 0], [0, 0]])[began >= since]
                held[0] += won.get("culture", 0)
                held[1] += sum(won.values())
    told = {off: held for off, held in sets.items() if held[0][1] and held[1][1]}
    return {"since": since.replace(" ", "T") + "Z", "sets": told} if told else None


def self_play_groups(snapshot: dict) -> list[dict]:
    """The self-play batches of the snapshot, a group per batch, dated by the
    day its last game finished."""
    groups = []
    for batch in snapshot.get("batches", []):
        groups.append(
            {
                "day": str(batch["ended"]),
                "games": int(batch["games"]),
                "turns": {v: {int(t): int(n) for t, n in batch["turns"].get(v, {}).items()} for v in VICTORIES},
            }
        )
    return groups


def hour_groups(hours: list[dict], after: str | None) -> list[dict]:
    """The self-play hours' endings past the snapshot, a group an hour.

    ⭐ WHY (2026-12-09). The snapshot is rebuilt by hand on the machine that
    plays the tournament, last on 2026-11-24, so the page's self-play stood
    two weeks behind it. Each benchmark hour on the ledger
    (`tools/self_play_hour.py`, `benchmarks/self_play_hours.jsonl`) carries
    its games' endings from 2026-12-09 (`charts.endings`, per victory the
    games that ended on each turn, a game per seed as `batch_endings` reads
    a batch). An hour taken on or before `after`, the snapshot's last day,
    is left out, so no game is counted twice. Each group is dated by the
    day the hour was taken and keeps the moment it ended (`at`)."""
    groups = []
    for hour in hours:
        tallies, taken = hour.get("charts"), hour.get("taken")
        if not isinstance(tallies, dict) or not isinstance(taken, str) or not STAMPED.fullmatch(taken):
            continue
        if after and taken[:10] <= after:
            continue
        turns = ended_on(tallies.get("endings"))
        games = sum(sum(at.values()) for at in turns.values())
        if not games:
            continue
        began = datetime.datetime.strptime(taken, "%Y-%m-%dT%H:%M:%SZ")
        minutes = hour.get("minutes")
        ended = began + datetime.timedelta(minutes=minutes if isinstance(minutes, (int, float)) and not isinstance(minutes, bool) and minutes > 0 else 60)
        groups.append({"day": taken[:10], "games": games, "turns": turns, "at": ended.strftime("%Y-%m-%dT%H:%M:%SZ")})
        sets = tallies.get("endings_allowed")
        if isinstance(sets, dict):
            groups[-1]["allowed"] = {off: ended_on(held) for off, held in sets.items() if off in ALLOWED}
    return groups


def ended_on(endings) -> dict[str, dict[int, int]]:
    """An hour's endings as they are counted: per victory the games that
    ended on each turn, whatever cannot be a count left out."""
    turns: dict[str, dict[int, int]] = {}
    for victory in VICTORIES:
        held = endings.get(victory) if isinstance(endings, dict) else None
        for turn, count in (held.items() if isinstance(held, dict) else ()):
            if not str(turn).isdigit() or isinstance(count, bool) or not isinstance(count, int) or count <= 0:
                continue
            at = turns.setdefault(victory, {})
            at[int(turn)] = at.get(int(turn), 0) + count
    return turns


#: The sets of victories self-play deals its games in turn, each named by the
#: victories that are off, in the order the page offers them.
ALLOWED = ("none", "diplomatic", "diplomatic+religious")

#: The fewest games of each set the page draws them apart from.
ALLOWED_LEAST = 500


def allowed_windows(groups: list[dict]) -> dict | None:
    """Self-play's windows again for each set of victories its games allowed
    (`ALLOWED`), off the hours that say so (`hour_groups`), or `None` until
    every set dealt holds `ALLOWED_LEAST` games.

    ⭐ WHY (2026-12-23). Since 2026-12-12 self-play deals its games three sets
    of victories in turn, and an hour's endings came added together: a chart
    of when they end was three charts on top of one another, its median (turn
    200) a turn few of them end on. With every victory allowed 89% end in a
    Diplomatic one, most by turn 182; with it off, 80% in Science, about turn
    208. The hours say which games were which from 2026-12-23 10:00 UTC."""
    out = {}
    for off in ALLOWED:
        own = []
        for group in groups:
            turns = (group.get("allowed") or {}).get(off)
            games = sum(sum(at.values()) for at in (turns or {}).values())
            if games:
                own.append({"day": group["day"], "at": group["at"], "games": games, "turns": turns})
        if own:
            out[off] = kind(off, own, hour_windows(own))["windows"]
            for held in out[off].values():  # a set's own victories: the rest are rows of zeros
                held["victories"] = {victory: won for victory, won in held["victories"].items() if won["games"]}
    if len(out) < 2 or min(windows["all"]["games"] for windows in out.values()) < ALLOWED_LEAST:
        return None
    return out


def hour_windows(groups: list[dict]) -> dict:
    """Self-play's windows of `RECENT` off the hours (`hour_groups`), as
    `recent_windows` gives them off a snapshot: back from the moment the
    newest hour ended."""
    if not groups:
        return {}
    until = max(g["at"] for g in groups)
    end = datetime.datetime.strptime(until, "%Y-%m-%dT%H:%M:%SZ")
    out = {}
    for key, days in RECENT:
        since = (end - datetime.timedelta(days=days)).strftime("%Y-%m-%dT%H:%M:%SZ")
        counted = window([g for g in groups if g["at"] > since], None)
        if not counted or not counted["games"]:
            continue
        counted["hours"] = 24 * days
        counted["until"] = until
        out[key] = counted
    return out


#: A run tag's stamp, the moment the game was launched, and a result line's.
STAMP = re.compile(r"(\d{4})(\d{2})(\d{2})T(\d{2})(\d{2})(\d{2})Z")
STAMPED = re.compile(r"(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2}):(\d{2})Z")


def started(key: str, ending: dict) -> datetime.datetime | None:
    """When a game began, to the second: the stamp in its tag
    (`civvis-t7-20261123T042112Z`), and for a tag with no stamp the moment
    its ending was recorded."""
    m = STAMP.search(key) or STAMPED.fullmatch(str(ending.get("utc") or ""))
    try:
        return datetime.datetime(*map(int, m.groups())) if m else None
    except ValueError:
        return None


def tournament_games(rows: list[dict], specs: list[dict], switch=lambda tags: {}) -> list[tuple]:
    """Every finished game of every tournament, at a level the tables list:
    when it began, the level the game's AI played at, whether CIVVIS won it,
    and the table it stands in (`on`, `off`, `religion_off` or `duel`). The games and
    their endings are `home_rankings.tournament_series`'s own, the count the
    Tournaments page shows; a game counts once, whatever series it stands
    in (asked with no switches, the benchmark's series holds its third
    category's games too, and `switch` puts them in their table). `switch`
    answers each run's table (`tables_of`), asked of the run a game ended in
    and, where that run does not say, of the game's first; a game neither
    says it for stands in no table and is left out.

    So is a game whose rivals played an AI mod: the tables are the benchmark
    against Firaxis' own AI. Its run summary says so (`switch` answers
    `MODDED` for the run it ended in or its first); the ledger's result lines
    carry no `rival_mods` (none did on 2026-12-11, T12's included), though a
    line that does is read too.
    From 2026-12-11 the scoreboard conductor deals T11 seats against RHAI
    and Real Strategy at Lv 4-8 to fill the ELO Rankings' mod rows
    (`elo_page.MODS`), and a Deity game against a mod pooled as Lv 8 would
    move the Lv 8 rate for an opponent the row does not name. The Civs page
    leaves them out the same way (`civs_page.game_rows`)."""
    modded = {ranks.game_key(row) for row in rows if row.get("rival_mods")}
    games: dict[str, tuple] = {}
    for series in ranks.tournament_series(rows, specs, detail=True, enforce_victories=False) or []:
        for key, ending in series["played"]:
            at = started(key, ending)
            if (ranks.level(ending.get("difficulty")) in RATE_LEVELS and at
                    and "+" not in str(ending.get("civ") or "")):
                if key not in modded:
                    games[key] = (at, ending)
    known = switch(sorted({tag for key, (_, ending) in games.items() for tag in (ending.get("tag") or key, key)}))
    out = []
    for key, (at, ending) in games.items():
        if MODDED in (known.get(ending.get("tag") or key), known.get(key)):
            continue
        table = known.get(ending.get("tag") or key, known.get(key))
        if table is not None:
            out.append((at, ranks.level(ending.get("difficulty")), ending["outcome"] == "win", table))
    return out


def games_since(rows: list[dict], to: str, switch) -> dict:
    """What the seat has played since the newest game the tables count (`to`,
    to the minute): the `games` begun after it that ended in a result, and
    how many of them were against an AI `mods`, by their run summaries
    (`switch`, as `tournament_games` is given it).

    Every game on the ledger, whatever its tag. On 2026-12-22 the tables had
    stood still for six days and said only that none had finished since, so
    the mod games were counted, but among the tournaments' games alone; the
    next day the conductor dealt under plain tags (`civvis-<stamp>`) and the
    page said "none has finished since" over 28 games."""
    ended = {}
    for row in rows:
        key = ranks.game_key(row)
        at = started(key, row) if key and row.get("outcome") in RESULTS else None
        if at and at.strftime("%Y-%m-%d %H:%MZ") > to:
            ended[key] = row
    tables = switch(sorted({tag for key, row in ended.items() for tag in (key, row.get("tag") or key)}))
    met = sum(1 for key, row in ended.items()
              if row.get("rival_mods") or MODDED in (tables.get(row.get("tag") or key), tables.get(key)))
    return {"games": len(ended), "mods": met}


def win_rates(games: list[tuple]) -> dict | None:
    """The tables of win rates (`RATE_TABLES`), the games with the Diplomatic
    victory on, the games with it off, the games with the Religious
    victory off as well, and the 2P duels: in each, every level it lists with its games and
    wins in each window of `RATE_DAYS`. A game at a level its table does not
    list is in none. A window is that many days of 24 hours back from the
    newest game of them all, in any table, so every cell is the same days'
    games, and the last (`None`, "All") is every game; a level with no game
    in a window is listed with none. `games` is what the widest window, every
    game, holds, in a table and in all. `None` without a game."""
    listed = dict(RATE_TABLES)
    games = [game for game in games if game[1] in listed.get(game[3], ())]
    if not games:
        return None
    newest = max(at for at, _, _, _ in games)
    tables = {}
    for name, rows in RATE_TABLES:
        levels = []
        for level in rows:
            windows = []
            for days in RATE_DAYS:
                since = None if days is None else newest - datetime.timedelta(days=days)
                won = [won for at, played, won, table in games
                       if played == level and table == name and (since is None or at > since)]
                windows.append({"days": days, "games": len(won), "wins": sum(won)})
            levels.append({"level": level, "windows": windows})
        tables[name] = {"games": sum(row["windows"][-1]["games"] for row in levels), "levels": levels}
    return {
        "to": newest.strftime("%Y-%m-%d %H:%MZ"),
        "days": RATE_DAYS,
        "games": sum(table["games"] for table in tables.values()),
        "tables": tables,
    }


def build_name(item: str) -> str:
    """A build as the page writes it: `UNIT_SCOUT` is Scout, `DISTRICT_HOLY_SITE`
    Holy Site, and `UNIT_GREEK_HOPLITE` Hoplite, as the game names it; an
    item the capital dropped (`UNIT_SCOUT:dropped`, `DROPPED`) is
    "Scout, dropped"."""
    if item.endswith(DROPPED):
        return build_name(item[: -len(DROPPED)]) + ", dropped"
    if item in BUILD_NAMES:
        return BUILD_NAMES[item]
    kind, _, words = item.partition("_")
    if kind == "UNIT":
        civ, _, rest = words.partition("_")
        if civ in BUILD_CIVS and rest:
            words = rest
    return words.replace("_", " ").title() if words else item


def build_games(
    rows: list[dict],
    level: int = BUILD_LEVEL,
    *,
    modded_tags: frozenset[str] = frozenset(),
) -> list[tuple]:
    """Every finished game against the AI at `level` with one CIVVIS agent in
    it: its key, its runs' tags with the game's first run leading (the run
    whose log holds the opening), whether CIVVIS won it, and the day it
    began. A game counts once however many runs it took and ended the best
    way any of them did, as `home_rankings.civ_ranking` counts it: a win, or
    a loss (a rival's victory, our elimination, a game conceded early); a
    game somebody stopped has no result and is not in the answer."""
    games: dict[str, list[dict]] = {}
    modded_games = {ranks.game_key(row) for row in rows if row.get("rival_mods")}
    for row in rows:
        if ranks.level(row.get("difficulty")) != level or "+" in str(row.get("civ") or ""):
            continue
        # Exclude modded rivals, non-standard player counts / maps (e.g. 2P
        # Pangaea duels), and short turn-limit games when those fields are present.
        if any(row.get(k) is not None and row.get(k) != v for k, v in TABLE.items()):
            continue
        max_turns = row.get("max_turns")
        if isinstance(max_turns, int) and not isinstance(max_turns, bool) and max_turns < TURNS:
            continue
        key = ranks.game_key(row)
        if key and key not in modded_games and row.get("outcome") in ranks.OUTCOMES:
            games.setdefault(key, []).append(row)
    out = []
    for key, runs in games.items():
        if any(
            row.get("tag") in modded_tags or row.get("game") in modded_tags or key in modded_tags
            for row in runs
        ):
            continue
        ending = min(runs, key=lambda row: ranks.OUTCOMES.index(row["outcome"]))
        if ending["outcome"] == "unfinished":
            continue
        tags = [key] + sorted({str(row["tag"]) for row in runs if row.get("tag")} - {key})
        out.append((key, tags, ending["outcome"] == "win", ranks.began(key, runs)))
    return out


def ladder():
    """`tools/civ6_ladder.py`, which reads a game's opening off its log
    (`opening_builds`) and says how it reads (`BUILD_ORDER_READING`)."""
    tools = str(pathlib.Path(__file__).resolve().parent.parent / "tools")
    if tools not in sys.path:
        sys.path.insert(0, tools)
    import civ6_ladder

    return civ6_ladder


def builds_named(order: object) -> list[str] | None:
    """A run's `build_order` (`[[item, turn], ...]`, a step the capital
    dropped `[item, turn, "dropped"]`) as its steps alone, a dropped one
    marked (`UNIT_SCOUT:dropped`), or `None` when it holds none."""
    if not isinstance(order, list):
        return None
    dropped = ladder().BUILD_DROPPED
    names = [
        step[0] + (DROPPED if step[2:3] == [dropped] else "")
        for step in order
        if isinstance(step, list) and step and isinstance(step[0], str)
    ]
    return names or None


def openings(source: pathlib.Path, tags: list[str]) -> dict[str, list[str]]:
    """Each run's opening, the capital's build order, from its summary on
    the ledger branch, when the summary's was read the way the reader reads
    now (`build_order_reading`). A run whose summary carries none (a run
    from before the harness wrote it, or one that began from a save), or
    one read another way, is not in the answer."""
    reading = ladder().BUILD_ORDER_READING

    def said(summary: dict) -> list[str] | None:
        if summary.get("build_order_reading") != reading:
            return None
        return builds_named(summary.get("build_order"))

    read = summaries(source, tags, said)
    return {tag: names for tag, names in read.items() if names}


def held_openings(snapshot: dict) -> dict[str, list[str]]:
    """The snapshot's games, each under its key with its build order by
    name; none when the snapshot was read another way than the reader reads
    now (its `reading`)."""
    if snapshot.get("reading") != ladder().BUILD_ORDER_READING:
        return {}
    items = snapshot.get("items") or []
    return {str(key): [items[at] for at in builds] for key, builds in snapshot.get("games") or []}


def aimed(summary: dict) -> str | None:
    """The victory a run was told to aim for, one of `VICTORIES`, or `None`
    when its summary names none or left the choice to CIVVIS."""
    target = summary.get("victory_target")
    return target if target in VICTORIES else None


def cohort(table: str | None, day: str, aim: str | None = None) -> tuple[str | None, str, str | None]:
    """The games one is fairly read against: those with the same victories on
    (`rate_table`), begun the same week, by its Monday, and told to aim for
    the same victory (`aimed`).

    ⭐ WHY (2026-12-22). CIVVIS won 1 of the 322 Deity games it began in the
    week of 9 November and 60 of 422 a fortnight later, and with the
    Religious victory off it wins one in sixty. Against every game together,
    a card it slotted only in the early weeks read as a card that loses:
    Gunboat Diplomacy stood at -5.3 points, outside its margin, and is at
    -0.1 against its own weeks' games. So read, 20 of Deity's 88 cards and
    15 of its 77 techs moved into their margin or out of it.

    ⭐ And the aim (2026-12-23). In the week of 23 November, with the
    Diplomatic victory off, 25 of the 132 Deity games aimed at the Religious
    victory were won and none of the 76 aimed at Science, so whatever the
    religious games are given looked good. Without it Cartography and Civil
    Prestige were clear of every other tech and card, and with it are not."""
    began = datetime.date.fromisoformat(day)
    return table, (began - datetime.timedelta(days=began.weekday())).isoformat(), aim


def dealt_odds(own: dict, held: dict) -> float:
    """How often luck alone puts a choice's games so far from par, or
    further, on the side they lie: were the wins of each cohort dealt to its
    own games at random, twice the odds that the choice's would hold as many
    as they did, or as few. Exact. `own` is the choice's games and wins in
    each cohort, and `held` every game's."""
    # How many ways of dealing give the choice 0, 1, 2… wins: the cohorts',
    # each on its own, one after another.
    ways, deals, won = [1], 1, sum(wins for _, wins in own.values())
    for key, (n, _) in own.items():
        games, wins = held[key]
        one = [math.comb(n, k) * math.comb(games - n, wins - k) for k in range(min(n, wins) + 1)]
        deals *= math.comb(games, wins)
        both = [0] * (len(ways) + len(one) - 1)
        for i, a in enumerate(ways):
            for j, b in enumerate(one):
                both[i + j] += a * b
        ways = both
    return min(1.0, 2 * min(sum(ways[won:]), sum(ways[:won + 1])) / deals)


def _chi2_sf(q: float, df: int) -> float:
    """Exact upper-tail probability P(Chi^2_df >= q) via regularized upper
    incomplete gamma Q(df/2, q/2)."""
    if df <= 0 or q <= 0.0:
        return 1.0
    a, z = df / 2.0, q / 2.0
    log_pref = -z + a * math.log(z) - math.lgamma(a)
    if z < a + 1.0:
        term = 1.0 / a
        total = term
        for k in range(1, 500):
            term *= z / (a + k)
            total += term
            if abs(term) < 1e-15 * abs(total):
                break
        return max(0.0, min(1.0, 1.0 - total * math.exp(log_pref)))
    b = z + 1.0 - a
    c_cf = 1e30
    d_cf = 1.0 / b
    h = d_cf
    for i in range(1, 500):
        an = -i * (i - a)
        b += 2.0
        d_cf = an * d_cf + b
        if abs(d_cf) < 1e-30:
            d_cf = 1e-30
        c_cf = b + an / c_cf
        if abs(c_cf) < 1e-30:
            c_cf = 1e-30
        d_cf = 1.0 / d_cf
        delta = d_cf * c_cf
        h *= delta
        if abs(delta - 1.0) < 1e-15:
            break
    return max(0.0, min(1.0, math.exp(log_pref) * h))


def spread(owns: dict[str, dict], held: dict, least: int = BUILD_STANDS) -> dict:
    """Whether the choices of `owns`, each its games and wins in every
    cohort, won unlike one another: `tested`, how many had `least` games;
    `odds`, how often luck alone would put their rates, all together, so far
    from their pars; and `clear`, those past what luck gives any of so many
    (`dealt_odds`, a 5% chance shared over them), the unlikeliest first.

    Uses the exact generalized Cochran-Mantel-Haenszel statistic Q = d^T V^-1 d
    over the K tested choices with each stratum restricted to those K choices,
    accounting for the full (K-1)x(K-1) hypergeometric covariance across groups
    and exact chi-square upper-tail probability on df = rank(V) <= K - 1."""
    tested = {name: own for name, own in owns.items() if sum(n for n, _ in own.values()) >= least}
    names = sorted(tested)
    k = len(names)
    odds = None
    if k > 1:
        strata: dict[object, list[tuple[int, int, int]]] = {}
        for idx, name in enumerate(names):
            for key, (n, wins) in tested[name].items():
                if n > 0:
                    strata.setdefault(key, []).append((idx, n, wins))
        m = k - 1
        d = [0.0] * m
        v = [[0.0] * m for _ in range(m)]
        for items in strata.values():
            total_n = sum(n for _, n, _ in items)
            total_w = sum(w for _, _, w in items)
            if total_n <= 1 or total_w == 0 or total_w == total_n:
                continue
            rate = total_w / total_n
            factor = total_w * (total_n - total_w) / (total_n * total_n * (total_n - 1))
            for i, ni, wi in items:
                if i < m:
                    d[i] += wi - ni * rate
                    v[i][i] += ni * (total_n - ni) * factor
                for j, nj, _ in items:
                    if i < m and j < m and i != j:
                        v[i][j] -= ni * nj * factor
        # Solve V x = d with partial pivoting; drop near-singular rows so
        # disconnected strata still yield exact rank and chi-square df.
        aug = [row[:] + [d[i]] for i, row in enumerate(v)]
        pivot_cols: list[int] = []
        row_at = 0
        for col in range(m):
            piv = max(range(row_at, m), key=lambda r: abs(aug[r][col]))
            if abs(aug[piv][col]) < 1e-12:
                continue
            aug[row_at], aug[piv] = aug[piv], aug[row_at]
            scale = aug[row_at][col]
            for r in range(row_at + 1, m):
                f = aug[r][col] / scale
                if f:
                    for c in range(col, m + 1):
                        aug[r][c] -= f * aug[row_at][c]
            pivot_cols.append(col)
            row_at += 1
        rank = len(pivot_cols)
        if rank > 0:
            x = [0.0] * m
            for r in range(rank - 1, -1, -1):
                col = pivot_cols[r]
                x[col] = (aug[r][m] - sum(aug[r][c] * x[c] for c in range(col + 1, m))) / aug[r][col]
            q = max(0.0, sum(d[i] * x[i] for i in range(m)))
            odds = float(f"{_chi2_sf(q, rank):.2g}")
    found = sorted((dealt_odds(own, held), name) for name, own in tested.items())
    return {"least": least, "tested": len(tested), "odds": odds, "clear": [name for chance, name in found if chance * len(found) < 0.05]}


def standing(root: dict, least: int = BUILD_STANDS) -> dict:
    """Which openings win more or less often than luck gives: `tested`, how
    many openings with `least` games or more (and as many without) were
    compared; `apart`, how many of them luck alone would put so far from par
    less than one time in twenty; and `clear`, those further than luck would
    put any of so many, the unlikeliest first, each `[[items], games, wins,
    par]`. The odds are `dealt_odds`', within each cohort (`cohort`: a week
    and the victories on). With so many compared, some are far apart by luck,
    so the bar for `clear` is a 5% chance shared over them all (Bonferroni).

    ⭐ WHY (2026-12-23). The wins were dealt over every week at once, and
    CIVVIS won 1 game in 322 one week and 34 in 98 a fortnight later. An
    opening was set against weeks it was not played in: Scout, Settler,
    Settler won 11% beside an average of 8.5%, one chance in four, where its
    own weeks won 6.6%, one in fifty. None is past the bar for all 39."""
    found = []

    def walk(node: dict, path: list[str]) -> None:
        for item, child in node["next"].items():
            if least <= child["games"] <= root["games"] - least:
                found.append((dealt_odds(child["held"], root["held"]), [*path, item], child["games"], child["wins"], node_par(root, child)))
            walk(child, [*path, item])

    walk(root, [])
    clear = sorted((row for row in found if row[0] * len(found) < 0.05), key=lambda row: row[0])
    return {"least": least, "tested": len(found), "apart": sum(row[0] < 0.05 for row in found),
            "clear": [[path, n, w, par] for _, path, n, w, par in clear]}


def node_par(root: dict, node: dict) -> int:
    """The win rate an opening's games would have at par, in thousandths:
    each game's is its cohort's, over every opening."""
    held = root["held"]
    return round(1000 * sum(n * held[key][1] / held[key][0] for key, (n, _) in node["held"].items()) / node["games"])


def build_orders(
    games: list[tuple], known: dict[str, list[str]], depth: int = BUILD_DEPTH, branch: int = BUILD_BRANCH,
    tables: dict[str, str | None] | None = None, aims: dict[str, str | None] | None = None,
) -> dict | None:
    """The tree of build orders over `games` (`build_games`), `known` being
    each opening on record under its run's tag or its game's key, and
    `tables` and `aims` each run's victories (`rate_table`) and the one it
    aimed for (`aimed`) under its tag.

    A node is `[item, games, wins, par]`, `par` the win rate in thousandths of
    the games its own were played among (`cohort`), and `[item, games, wins,
    par, [nodes]]` where the builds after it are listed: `item` is its place in `items`, the
    builds' names, and `games` the games whose capital built exactly the
    builds down to this one, in this order. The nodes of one list stand best
    win rate first (operator: "we should sort the tree by win rates
    descending. so the very first thing is: the winngest first build,
    underneath the second winnest first bulid"), a tie going to the build
    with more games, the same rate over more of them, then to its name. A
    game with fewer builds than the tree is deep ends at its last, so the
    nodes under a build can hold fewer games than it does. A build the
    capital dropped unfinished (`DROPPED`) is not a node: the game's builds
    close up over it (operator 2026-11-26: "lets also not list the dropped in
    the trie for Capital Build ORder"). `stands` is which of them differ by
    more than luck (`standing`), its items places in `items` as well. `None`
    when no game's opening is on record."""
    fresh = lambda: {"games": 0, "wins": 0, "held": {}, "next": {}}
    tables, aims = tables or {}, aims or {}

    def count(node: dict, won: bool, among: tuple) -> None:
        node["games"] += 1
        node["wins"] += won
        tally = node["held"].setdefault(among, [0, 0])
        tally[0] += 1
        tally[1] += won

    root = fresh()
    days = []
    for key, tags, won, day in games:
        builds = next((known[tag] for tag in tags if known.get(tag)), None)
        builds = [item for item in builds or [] if not item.endswith(DROPPED)]
        if not builds:
            continue
        days.append(day)
        table, aim = (next((held[tag] for tag in tags if held.get(tag)), None) for held in (tables, aims))
        among = cohort(table, day, aim)
        node = root
        count(node, won, among)
        for item in builds[:depth]:
            node = node["next"].setdefault(item, fresh())
            count(node, won, among)
    if not root["games"]:
        return None
    seen: list[str] = []

    def listed(node: dict) -> list:
        if node["games"] < branch:
            return []
        rows = sorted(
            node["next"].items(),
            key=lambda row: (-row[1]["wins"] / row[1]["games"], -row[1]["games"], build_name(row[0])),
        )
        out = []
        for item, child in rows:
            if item not in seen:
                seen.append(item)
            below = listed(child)
            out.append([seen.index(item), child["games"], child["wins"], node_par(root, child), *([below] if below else [])])
        return out

    tree = listed(root)
    stands = standing(root)
    stands["clear"] = [[[seen.index(item) for item in path], *rest] for path, *rest in stands["clear"]]
    return {
        "level": BUILD_LEVEL,
        "games": root["games"],
        "wins": root["wins"],
        "finished": len(games),
        "from": min(days),
        "to": max(days),
        "depth": depth,
        "items": [build_name(item) for item in seen],
        "stands": stands,
        "tree": tree,
    }


# --- The simulator's levels beside the real ones ---------------------------

#: Games of one CIVVIS strategy against five of the simulator's rivals at a
#: level, counted by `--simulated-levels` off the logs `strategy_elo
#: --one-seat` writes.
SIMULATED = pathlib.Path("data/research/simulated_levels.json")
#: The victory a real game is told to aim for, and the strategy that aims for
#: it in the simulator (`src/strategies.rs`): the two the live seat plays.
SEATED = {"science": "moonshot", "religious": "holy"}
SEATED_NAMES = {"moonshot": ("MoonshotMaven", "Science"), "holy": ("HolyRoller", "Religious")}
#: How far back the real games are read, in days from each table's newest.
SEATED_DAYS = 30
#: The fewest rivals' Science wins a median turn is given for.
LAUNCHES = 10


def seated_games(source: pathlib.Path, rows: list[dict]) -> list[tuple]:
    """The benchmark's games (`tournament_games`), each as when it began, its
    level, whether CIVVIS won, its table of win rates, the strategy its aim
    names (`SEATED`), or `None` for another aim, whether the victory it ended
    in was the Diplomatic one, and the turn a rival won it by Science
    (`None` for any other end)."""
    specs = json.loads((source / TOURNAMENTS).read_text(encoding="utf-8")).get("tournaments") or []

    def said(summary: dict):
        stands = table_or_mod(summary)
        if stands in (None, MODDED):
            return stands
        ending = summary.get("outcome")
        by = ending.get("victory_type") if isinstance(ending, dict) else None
        launched = ending.get("turn") if by == "VICTORY_TECHNOLOGY" and ending.get("won") is False else None
        return stands, SEATED.get(aimed(summary) or ""), by == "VICTORY_DIPLOMATIC", launched

    games = tournament_games(rows, rated_specs(specs, rows), lambda tags: summaries(source, tags, said))
    return [(at, level, won, *stands) for at, level, won, stands in games if isinstance(stands, tuple)]


def middle(turns: list[int]) -> list[int]:
    """How many turns there are, their median, and its 95% range: the turns
    as many places off the middle as a fair coin's heads may stray."""
    turns, n = sorted(turns), len(turns)
    low = max(0, math.floor(n / 2 - 0.98 * math.sqrt(n)) - 1)
    return [n, turns[n // 2], turns[low], turns[n - 1 - low]]


def simulated_levels(record: dict, games: list[tuple]) -> dict | None:
    """How often the same strategies win against five AI at each level, in
    Civilization VI and in the simulator: under each table (`on`, `off`) its
    levels, highest first, with every strategy's games, wins and Diplomatic
    wins on both sides. The page draws each strategy apart, and weighs the simulator's
    rates by the real games of each where it speaks of them together.

    ⭐ WHY (2026-12-23). The two were compared by Elo, and the page said the
    simulator's Deity was 900 points the harder and every other setting far
    harder too. The simulator's levels were rated by that day's fit and the
    real ones by the fits of the days their games were played, whose agents
    stood 200 to 600 points lower. Won games need no scale. The first count of
    them, published that evening, was wrong too: its seat never voted in the
    World Congress (`count_simulated`), so it won nothing by Diplomacy and 4%
    of Deity games with every victory allowed. With the live seat's votes, and
    rivals given no free boosts at a new era (#8891), it wins 53% of those,
    and 38% of the real ones. Nor do the strategies agree: with the Diplomatic
    victory off the Religious one won 18% of its real Deity games and 13% of
    its simulated ones, the Science one 4% and 19%.

    `launches`: the turn a rival wins by Science, at each level with
    `LAUNCHES` such games on both sides, the two tables together. On
    2026-12-23 the simulator's Deity rivals launched at a median turn 188 and
    the real ones at 186. With free boosts at each era it had been 176.

    It is not read by `cohort`: a real game is set against simulated games,
    never against real ones of another week, and the aim is held apart."""
    simulated: dict[tuple, list[int]] = {}
    for table, agent, level, *counts in record["games"]:
        simulated[table, agent, level] = counts
    tables: dict[str, list] = {}
    launched: dict[int, list[int]] = {}
    for table in ("on", "off"):
        mine = [game for game in games if game[3] == table and game[4]]
        if not mine:
            continue
        since = max(at for at, *_ in mine) - datetime.timedelta(days=SEATED_DAYS)
        levels = []
        for level in RATE_LEVELS:
            seats = []
            for agent in SEATED.values():
                own = [(won, won and by) for at, played, won, _, seat, by, _ in mine if played == level and seat == agent and at > since]
                if own and simulated.get((table, agent, level), [0])[0]:
                    name, aim = SEATED_NAMES[agent]
                    seats.append({"name": name, "aim": aim, "real": [len(own), *map(sum, zip(*own))], "sim": simulated[table, agent, level]})
            if seats:
                levels.append({"level": level, "name": level_name(level), "seats": seats})
        if levels:
            tables[table] = levels
        for at, level, *_, turn in mine:
            if turn and at > since:
                launched.setdefault(level, []).append(turn)
    launches = []
    for level in RATE_LEVELS:
        real, sim = launched.get(level, []), [turn for _, at, turns in record["launches"] if at == level for turn in turns]
        if min(len(real), len(sim)) >= LAUNCHES:
            launches.append({"level": level, "name": level_name(level), "real": middle(real), "sim": middle(sim)})
    return {"days": SEATED_DAYS, "taken": record["taken"], "tables": tables, "launches": launches} if tables else None


def count_simulated(logs: list[pathlib.Path], taken: str) -> dict:
    """`SIMULATED`, counted off the logs of `strategy_elo --one-seat`: one row
    for each table, strategy and level, its games and those the strategy won.
    A table with any other seating is an error: it would count towards a rate
    it is no game of. So is a strategy without the live seat's rules
    (`--rules`): the first such games, on 2026-12-23, seated the bare strategy,
    a different player from the one the real games were played by. And so is a
    seat that sat out the World Congress (no `congress` in its lines): the
    1,152 games first published that day did, and won nothing by Diplomacy."""
    won: dict[tuple, dict[int, tuple[bool, bool]]] = {}
    rules: dict[str, int] = {}
    launches: dict[tuple, dict[tuple, int]] = {}
    for log in logs:
        for line in log.read_text(encoding="utf-8").splitlines():
            game = json.loads(line)
            [own] = game["challengers"]
            rival = f"civ6:{game['rung']}"
            if (game["players"] != TABLE["players"] or game["turns"] != TURNS or game["seats"][own] not in SEATED_NAMES
                    or any(seat != rival for i, seat in enumerate(game["seats"]) if i != own)
                    or game["setup"] != ("continents6" if game["diplomatic"] else "continents6-no-diplo")):
                raise ValueError(f"{log}: not one strategy against five of a level's rivals")
            if not game.get("rules") or rules.setdefault(game["seats"][own], game["rules"]) != game["rules"]:
                raise ValueError(f"{log}: a strategy without the live seat's rules, or with two sets of them")
            if game.get("congress") != "live":
                raise ValueError(f"{log}: a seat that does not vote in the World Congress as the live one does")
            key = ("on" if game["diplomatic"] else "off", game["seats"][own], ranks.CIV6_RUNGS.index(game["rung"]) + 1)
            won.setdefault(key, {})[game["index"]] = (
                game["winner"] == own, game["winner"] == own and game["victory"] == "diplomatic")
            if game["winner"] != own and game["victory"] == "science":
                launches.setdefault((key[0], key[2]), {})[key[1], game["index"]] = game["end_turn"]
    return {
        "about": "One CIVVIS strategy, with the live seat's rules on and its votes in the World Congress, against five of the simulator's rivals at a level, 6P Continents at Online speed, 250 turns: "
                 "the Diplomatic victory (on or off), the strategy, the level, its games, those it won and those it won by Diplomacy. `launches`: the turns a rival won by Science, by table and level. Played by "
                 "`strategy_elo --one-seat`, counted by `beta/research_page.py --simulated-levels`, shown on Unreviewed Gen AI Charts.",
        "taken": taken,
        "rules": rules,
        "launches": [[*key, sorted(turns.values())] for key, turns in sorted(launches.items(), key=lambda row: (row[0][0] != "on", -row[0][1]))],
        "games": [[*key, len(games), *map(sum, zip(*games.values()))] for key, games in sorted(won.items(), key=lambda row: (row[0][0] != "on", row[0][1] != "moonshot", -row[0][2]))],
    }


def written_simulated(data: dict) -> str:
    """The snapshot as its file: a line a row."""
    lists = ("launches", "games")
    head = json.dumps({key: value for key, value in data.items() if key not in lists}, ensure_ascii=False, indent=1)
    return head[:-2] + "".join(f',\n "{key}": [\n' + ",\n".join(json.dumps(row) for row in data[key]) + "\n ]" for key in lists) + "\n}\n"


def kind(name: str, groups: list[dict], recent: dict | None = None) -> dict | None:
    """One kind of game as the page reads it: its windows, the shorter ones
    (`recent`, self-play's alone) before the rest."""
    windows = {key: window(groups, days) for key, days in WINDOWS}
    if not windows["all"]:
        return None
    return {"name": name, "windows": {**(recent or {}), **windows}}


def recent_windows(snapshot: dict) -> dict:
    """Self-play's windows of `RECENT` as the page reads them, from the
    snapshot's `last`: each a window like any other, with the hours it
    covers (`hours`) and the moment they are counted back from (`until`, the
    newest game's finish, to the second). A snapshot taken before these
    windows were kept has none, and the page then offers none."""
    last = snapshot.get("last") or {}
    until = STAMPED.fullmatch(str(last.get("to") or ""))
    out = {}
    for key, days in RECENT:
        held = (last.get("windows") or {}).get(key)
        if not until or not held or not held.get("games"):
            continue
        group = {
            "day": last["to"][:10],
            "games": int(held["games"]),
            "turns": {v: {int(t): int(n) for t, n in held["turns"].get(v, {}).items()} for v in VICTORIES},
        }
        counted = window([group], None)
        counted["from"] = str(held["from"])[:10]
        counted["hours"] = 24 * days
        counted["until"] = last["to"]
        out[key] = counted
    return out


def rated_specs(specs: list[dict], rows: list[dict] | None = None) -> list[dict]:
    """The definitions whose games the tables of win rates count: every
    single-seat tournament definition (all of T1–T11, excluding multi-CIVVIS
    `by_player` tables such as T13) plus `UNLISTED_SERIES` (T12) and any
    unlisted `civvis-t<N>-` series (`N >= UNLISTED_SERIES_MIN`) seen in `rows`
    whose prefix is not already defined in `specs` (operator 2026-12-14:
    "Update Firaxis Civ 6 AI benchmark: win rate by level with all the latest
    games. Appears to be missing many."). Matches the ELO Leaderboard's
    stock Firaxis cohort (`elo_page.benchmark_games` + unmodded `MOD_SERIES`)."""
    single = [spec for spec in specs if not spec.get("by_player")]
    if not single:
        return []
    defined = set()
    for spec in specs:
        for field in ("prefix", "start"):
            matched = TOURNAMENT_TAG.match(str(spec.get(field) or ""))
            if matched:
                defined.add(matched.group(1))
    extra = [spec for spec in UNLISTED_SERIES if spec["prefix"] not in defined]
    seen = defined | {spec["prefix"] for spec in extra}
    for row in rows or ():
        matched = TOURNAMENT_TAG.match(ranks.game_key(row) or "")
        if matched and int(matched.group(2)) >= UNLISTED_SERIES_MIN and matched.group(1) not in seen:
            prefix = matched.group(1)
            seen.add(prefix)
            extra.append({"start": prefix, "prefix": prefix, "indefinite": True, "match": {}})
    return [*single, *extra]


def tournament_rates(source: pathlib.Path, rows: list[dict] | None) -> dict | None:
    """The Firaxis Civ 6 AI benchmark: CIVVIS's win rate at each level over
    the tournaments' games (`win_rates`), for the run ledger's result lines
    (`rows`, `home_rankings.results`) and the definitions the Tournaments
    page reads. `None` when the lines or the definitions cannot be read, or
    hold no game. Win Analytics shows it as its first thing, and the home
    page shows the same record over its videos (operator 2026-11-24: "above
    the videos, lets copy the Firaxis Civ 6 Benchmarks showing our win rate
    (both diplo on and off), same as the chart is now"), so both are worked
    out here."""
    try:
        if not rows:
            return None
        specs = json.loads((source / TOURNAMENTS).read_text(encoding="utf-8")).get("tournaments") or []
        rates = win_rates(tournament_games(rows, rated_specs(specs, rows), lambda tags: tables_of(source, tags)))
        if rates:
            rates["since"] = games_since(rows, rates["to"], lambda tags: tables_of(source, tags))
        return rates
    except (OSError, ValueError, KeyError, TypeError, AttributeError) as error:
        print(f"research_page: no win rates over the tournaments' games ({error})", file=sys.stderr)
        return None


def build_orders_record(source: pathlib.Path, rows: list[dict] | None = None) -> dict | None:
    """Build only the Deity opening build-order tree, avoiding full `research()`
    self-play/level/rate work when `civs_page.record()` only needs `build_orders`."""
    rows = ranks.results(source) if rows is None else rows
    if not rows:
        return None
    try:
        held = held_openings(json.loads((source / BUILD_ORDERS).read_text(encoding="utf-8")))
    except OSError as error:
        print(f"research_page: no snapshot of the openings ({error})", file=sys.stderr)
        held = {}
    raw_games = build_games(rows)
    all_tags = sorted({tag for _, tags, _, _ in raw_games for tag in tags})
    modded_tags = frozenset(
        tag for tag, modded in summaries(source, all_tags, lambda s: bool(s.get("rival_mods"))).items()
        if modded
    )
    games = build_games(rows, modded_tags=modded_tags)
    asked = sorted({tag for key, tags, _, _ in games if key not in held for tag in tags})
    known = {**openings(source, asked), **held}
    unread = [game for game in games if not any(known.get(tag) for tag in game[1])]
    if len(unread) > BUILD_READ_AT_PUBLISH:
        print(
            f"research_page: {len(unread)} openings neither in the snapshot nor in a summary; "
            f"reading {BUILD_READ_AT_PUBLISH} off their logs (refresh with --build-orders)",
            file=sys.stderr,
        )
    known.update(read_openings(source, unread[:BUILD_READ_AT_PUBLISH]))
    return build_orders(games, known, tables=summaries(source, all_tags, rate_table), aims=summaries(source, all_tags, aimed))


def _research_cache_path(source: pathlib.Path) -> pathlib.Path | None:
    cache_dir = os.environ.get("CIVVIS_FILL_CACHE")
    if not cache_dir:
        return None
    runs_oid = _runs_tree_rev(source) or ""
    h = hashlib.sha256(f"{source.resolve()}\0{runs_oid}".encode("utf-8")).hexdigest()[:16]
    return pathlib.Path(cache_dir) / f"research_record_{h}.json"


def against_mods(source: pathlib.Path, rows: list[dict]) -> list[dict]:
    """The rows of the games whose rivals played one AI mod of those the ELO
    Rankings rate (`elo_page.MODS`), without the mod's name: what counts the
    games against Civilization VI's own AI counts these too.

    ⭐ WHY (2026-12-24). From December 13 nearly every game in Civilization VI
    is against a mod, and the charts of Win Analytics had none of them: at
    Deity they ended on December 22. A mod is named by the game's row or its
    run's summary; one Civ Analytics draws under the same pick
    (`civs_page.game_rows`) is one drawn here."""
    import elo_page  # which reads this module's tables

    tags: dict[str, set] = {}
    met: dict[str, set] = {}
    for row in rows:
        key = ranks.game_key(row)
        if key:
            tags.setdefault(key, set()).add(row.get("tag") or key)
            met.setdefault(key, set()).update(row.get("rival_mods") or ())
    named = summaries(source, sorted(set().union(*tags.values())) if tags else [], lambda s: tuple(s.get("rival_mods") or ()))
    for key, played in tags.items():
        met[key].update(*(named.get(tag) or () for tag in played))
    kept = {key for key, mods in met.items() if len(mods) == 1 and mods <= elo_page.MODS.keys()}
    return [{name: value for name, value in row.items() if name != "rival_mods"} for row in rows if ranks.game_key(row) in kept]


def levels_played(source: pathlib.Path, rows: list[dict], name: str, limit, mods: bool = False) -> dict[str, dict]:
    """The games against the AI as the page reads them, a kind a level under
    the level's number, with each level's sets of victories allowed."""
    out = {}
    allowed, losses = level_allowed_and_losses(source, rows, mods)
    for level, groups in level_groups(rows, limit).items():
        games = kind(name.format(level_name(level)), groups)
        if games:
            _attach_other_losses(games["windows"], losses.get(level) or [])
            if level in allowed:
                for mask, windows in allowed[level].items():
                    _attach_other_losses(windows, losses.get(level) or [], mask, games["windows"]["all"]["to"])
                games["allowed"] = allowed[level]
            out[str(level)] = games
    return out


def level_allowed_and_losses(source: pathlib.Path, rows: list[dict], mods: bool = False) -> tuple[dict[int, dict[str, dict]], dict[int, list[tuple[str, str | None]]]]:
    """Split full-length single-seat Civ 6 victory games by victory-ruleset mask
    (`"none"`, `"diplomatic"`, `"diplomatic+religious"`) and collect full-length
    non-victory losses (`defeat` / `abandoned`) per level so Win Analytics can
    filter the AI histograms by ruleset and say how many games they leave out.

    ⭐ A rule set's window counts back from the level's newest victory, as the
    one with every game does, not from the set's own (2026-12-24):
    the last 30 days with Diplomatic and Religious off ended on Dec 16 here
    and on Dec 22 in the table, and had 318 games to its 229. The tables hold
    the tournaments' games alone, so the two may still differ.

    A run whose summary names an AI mod is left out, but with `mods`: the
    rows are `against_mods` then."""
    games: dict[str, list[dict]] = {}
    modded_games = {ranks.game_key(row) for row in rows if row.get("rival_mods")}
    for row in rows:
        if ranks.level(row.get("difficulty")) not in LEVELS or "+" in str(row.get("civ") or ""):
            continue
        if any(row.get(key) != value for key, value in TABLE.items()):
            continue
        if isinstance(row.get("max_turns"), int) and row["max_turns"] < TURNS:
            continue
        key = ranks.game_key(row)
        if key and key not in modded_games and row.get("outcome") in ranks.OUTCOMES:
            games.setdefault(key, []).append(row)
    finished_rows: dict[str, dict] = {}
    for key, runs in games.items():
        ending = min(runs, key=lambda row: ranks.OUTCOMES.index(row["outcome"]))
        if ending["outcome"] in ("win", "rival_victory", "defeat", "abandoned"):
            finished_rows[key] = ending
    if not finished_rows:
        return {}, {}
    tags = sorted({ending.get("tag") or key for key, ending in finished_rows.items()})
    meta = summaries(
        source,
        tags,
        lambda s: None if s.get("rival_mods") and not mods else (s.get("speed"), s.get("max_turns"), diplomatic(s), religious(s)),
    )
    by_level_mask: dict[int, dict[str, dict[str, dict]]] = {}
    losses_by_level: dict[int, list[tuple[str, str | None]]] = {}
    newest: dict[int, str] = {}  # each level's newest victory, whatever it allowed
    for key, ending in finished_rows.items():
        info = meta.get(ending.get("tag") or key)
        if not info or not full_length((info[0], info[1])):
            continue
        diplo_on, relig_on = info[2], info[3]
        if diplo_on is True and relig_on is not False:
            mask = "none"
        elif diplo_on is False and relig_on is False:
            mask = "diplomatic+religious"
        elif diplo_on is False:
            mask = "diplomatic"
        else:
            mask = None
        lv = ranks.level(ending.get("difficulty"))
        day = ranks.began(key, games[key])
        victory = LEDGER.get(ending.get("victory"))
        turn = ending.get("turns")
        if ending["outcome"] in ("win", "rival_victory") and victory and isinstance(turn, int) and 1 <= turn <= TURNS:
            newest[lv] = max(day, newest.get(lv, day))
            if mask:
                days = by_level_mask.setdefault(lv, {}).setdefault(mask, {})
                group = days.setdefault(day, {"day": day, "games": 0, "turns": {}, "won": {}})
                group["games"] += 1
                tally = group["turns"].setdefault(victory, {})
                tally[turn] = tally.get(turn, 0) + 1
                if ending["outcome"] == "win":
                    tally = group["won"].setdefault(victory, {})
                    tally[turn] = tally.get(turn, 0) + 1
        elif ending["outcome"] in ("defeat", "abandoned"):
            losses_by_level.setdefault(lv, []).append((day, mask))
    allowed_out: dict[int, dict[str, dict]] = {}
    for lv, masks in by_level_mask.items():
        lv_allowed = {}
        for mask in ("none", "diplomatic", "diplomatic+religious"):
            days = masks.get(mask)
            if not days:
                continue
            groups = sorted(days.values(), key=lambda g: g["day"])
            built = {label: window(groups, span, newest[lv]) for label, span in WINDOWS}
            if any(built.values()):
                lv_allowed[mask] = built
        if lv_allowed:
            allowed_out[lv] = lv_allowed
    return allowed_out, losses_by_level


def _attach_other_losses(windows: dict[str, dict | None], losses: list[tuple[str, str | None]], mask: str | None = None,
                         until: str | None = None) -> None:
    """Attach `other_losses` (eliminations and early concessions in the same
    window and ruleset) to each populated window dict. The window counts back
    from the day `until`, or from its own newest."""
    if not losses:
        return
    scoped = [day for day, m in losses if mask is None or m == mask]
    if not scoped:
        return
    for label, span in WINDOWS:
        win = windows.get(label)
        if not win or not win.get("to"):
            continue
        newest = until or win["to"]
        since = None if span is None else (datetime.date.fromisoformat(newest) - datetime.timedelta(days=span - 1)).isoformat()
        count = sum(1 for day in scoped if day <= newest and (since is None or day >= since))
        if count > 0:
            win["other_losses"] = count


def research(source: pathlib.Path, *, include_build_orders: bool = True) -> dict | None:
    """The record, or `None` when neither kind of game can be read."""
    cache_path = _research_cache_path(source)
    if cache_path and cache_path.is_file():
        try:
            cached = json.loads(cache_path.read_text(encoding="utf-8"))
            if cached is None or isinstance(cached, dict):
                return cached
        except (OSError, ValueError):
            pass
    out: dict = {"turns": TURNS, "victories": VICTORIES}
    try:
        snapshot = json.loads((source / SELF_PLAY).read_text(encoding="utf-8"))
        groups = self_play_groups(snapshot)
        hours = hour_groups(self_play_hours.lines(source) or [], max((g["day"] for g in groups), default=None))
        out["self_play"] = kind("CIVVIS self-play", groups + hours, hour_windows(hours) if hours else recent_windows(snapshot))
        out["self_play_taken"] = max(g["day"] for g in hours) if hours else str(snapshot.get("taken") or "")
        allowed = allowed_windows(hours)
        if out["self_play"] and allowed:
            out["self_play"]["allowed"] = allowed
    except (OSError, ValueError, KeyError, TypeError, AttributeError) as error:
        print(f"research_page: no self-play figures ({error})", file=sys.stderr)
        out["self_play"] = None
    # Every game by the victories it allowed, off the batches' published
    # reports: the hours are a sample, and say so from 2026-12-23 only.
    try:
        batches = self_play_page.reports(source)
        out["self_play_rules"], out["culture_turn"] = self_play_rules(batches), culture_turn(batches)
        # Why nine in ten that allow the Diplomatic victory ended by it from
        # 2026-12-15: the trial Civ AI Interpretability tells of, and the
        # first batch drawn whose games no longer do.
        out["self_play_newest"], out["congress_votes"] = newest_rules(batches), congress_votes(source, batches)
    except (OSError, ValueError, KeyError, TypeError, AttributeError) as error:
        print(f"research_page: no endings by the victories allowed ({error})", file=sys.stderr)
        out["self_play_rules"] = out["culture_turn"] = out["self_play_newest"] = out["congress_votes"] = None
    # The games against the AI, a kind per level under the level's number;
    # the page opens on `level`, or on the highest level played when nobody
    # has played that one.
    out["levels"] = {}
    rows = ranks.results(source)
    try:
        if rows:
            out["levels"] = levels_played(source, rows, "CIVVIS vs {} AI", lambda tags: unmodded_limits(source, tags))
    except (ValueError, KeyError, TypeError, AttributeError) as error:
        print(f"research_page: no figures against the game's AI ({error})", file=sys.stderr)
        out["levels"] = {}
    # And the games whose rivals played an AI mod, which nothing else here
    # counts.
    out["modded_levels"] = {}
    try:
        modded = against_mods(source, rows) if rows else []
        if modded:
            out["modded_levels"] = levels_played(source, modded, "CIVVIS vs {} AI mods", lambda tags: limits(source, tags), mods=True)
    except (ValueError, KeyError, TypeError, AttributeError) as error:
        print(f"research_page: no figures against AI mods ({error})", file=sys.stderr)
    # The win rate at each level over the tournaments' games, off the same
    # result lines and the definitions the Tournaments page reads, each
    # game in the table of its own Diplomatic and Religious switches.
    out["tournament_rates"] = tournament_rates(source, rows)
    # The simulator's levels beside the real ones, by games won.
    out["simulated_levels"] = None
    try:
        if rows:
            out["simulated_levels"] = simulated_levels(
                json.loads((source / SIMULATED).read_text(encoding="utf-8")), seated_games(source, rows))
    except (OSError, ValueError, KeyError, TypeError, AttributeError) as error:
        print(f"research_page: no levels of the simulator beside the real ones ({error})", file=sys.stderr)
    # The tree of build orders over the games against Deity: each game's
    # opening from the snapshot, from its run's summary for a game the
    # snapshot does not hold (a game played since the harness began writing
    # it the way the reader reads now), and off its log for the few neither
    # holds. Skip when the caller's target page has no build-order tree slot.
    out["build_orders"] = None
    if include_build_orders or not (out["self_play"] or out["levels"] or out["tournament_rates"]):
        try:
            out["build_orders"] = build_orders_record(source, rows)
        except (ValueError, KeyError, TypeError, AttributeError, IndexError) as error:
            print(f"research_page: no tree of build orders ({error})", file=sys.stderr)
    if not out["self_play"] and not out["levels"] and not out["tournament_rates"] and not out["build_orders"]:
        result = None
    else:
        out["level"] = OPENING_LEVEL if str(OPENING_LEVEL) in out["levels"] else max(map(int, out["levels"]), default=OPENING_LEVEL)
        result = out
    if cache_path:
        try:
            cache_path.parent.mkdir(parents=True, exist_ok=True)
            tmp = cache_path.with_suffix(".tmp")
            tmp.write_text(json.dumps(result, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")
            tmp.replace(cache_path)
        except OSError:
            pass
    return result


# --- The self-play snapshot -------------------------------------------------

#: A batch directory is named for the moment it began: `20261121T083532Z-db65`.
BATCH = re.compile(r"(\d{4})(\d{2})(\d{2})T\d{6}Z-[0-9a-f]+")

#: The table the snapshot keeps: a batch whose header says anything else is
#: left out, so the chart never mixes game lengths or table sizes.
SETUP = {"speed": "online", "turns": TURNS, "players": 6, "map": "continents", "all_seats": True}


def batch_endings(directory: pathlib.Path) -> dict | None:
    """One batch's games: the victory and turn of each, a game per seed.

    Every seat of a game writes a row naming the same winner, victory and
    turn, so the first row of a seed is the game. A batch whose header is not
    the table in `SETUP` is `None`."""
    endings: dict[int, tuple[str, int]] = {}
    for rows in sorted(directory.glob("rows*.jsonl")):
        with rows.open(encoding="utf-8") as lines:
            for line in lines:
                try:
                    row = json.loads(line)
                except ValueError:
                    continue
                if row.get("kind") == "header":
                    if any(row.get(key) != value for key, value in SETUP.items()):
                        return None
                    continue
                if row.get("kind") != "game" or row.get("seed") in endings:
                    continue
                if row.get("victory") in VICTORIES and isinstance(row.get("turn"), int):
                    endings[row["seed"]] = (row["victory"], row["turn"])
    return {"games": len(endings), "endings": endings} if endings else None


def part_finishes(part: pathlib.Path) -> dict[int, float]:
    """When each game in one part of a batch finished, by seed, in seconds
    since 1970.

    A game's row carries no clock. It carries how long the game took
    (`secs`), and a part is one worker's games in the order it played them,
    one after the other, written as each ends. So the part's last game
    finished when the file was last written, and each game before it that
    game's length earlier. Measured on the batches of 2026-11-22 to 24: a
    part's lengths add up to the hours between its worker's launch and its
    last write to within the launch's own minutes, 14 parts of a batch each
    landing 20 seconds after the one before, as the workers are started. A
    worker the CPU governor holds mid-game is no exception: the held time is
    in that game's length. A row with no length is read as none, which dates
    it with the game after it."""
    lengths: dict[int, float] = {}
    with part.open(encoding="utf-8") as lines:
        for line in lines:
            try:
                row = json.loads(line)
            except ValueError:
                continue
            if row.get("kind") != "game" or row.get("seed") in lengths:
                continue
            secs = row.get("secs")
            lengths[row["seed"]] = float(secs) if isinstance(secs, (int, float)) and secs > 0 else 0.0
    at = part.stat().st_mtime
    finishes = {}
    for seed in reversed(list(lengths)):
        finishes[seed] = at
        at -= lengths[seed]
    return finishes


def batch_finishes(directory: pathlib.Path) -> dict[int, float]:
    """When each game of a batch finished, by seed: read off its parts
    (`part_finishes`). A game in no part is not in the answer (a batch from
    before workers wrote parts has none), and `snapshot` counts it as
    finished when the batch's rows were last written."""
    finishes: dict[int, float] = {}
    for part in sorted((directory / "parts").glob("part-*.jsonl")):
        for seed, at in part_finishes(part).items():
            finishes.setdefault(seed, at)
    return finishes


def stamp(at: float) -> str:
    """A moment as the snapshot writes it: `2026-11-24T18:45:41Z`."""
    return datetime.datetime.fromtimestamp(at, datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def stamped(text: str) -> datetime.datetime:
    """The moment a snapshot's stamp names."""
    return datetime.datetime.strptime(text, "%Y-%m-%dT%H:%M:%SZ").replace(tzinfo=datetime.timezone.utc)


def last_windows(played: list[tuple[float, str, int]]) -> dict | None:
    """The windows of `RECENT` over `played`, a `(finished, victory, turn)`
    per game: `to`, the moment the newest game finished, and per window the
    games that finished in the days of 24 hours before it, the oldest's
    finish (`from`) and each victory's count on each turn. `None` when there
    is no game."""
    if not played:
        return None
    to = max(at for at, _, _ in played)
    windows = {}
    for key, days in RECENT:
        since = to - days * 24 * 3600
        kept = [(at, victory, turn) for at, victory, turn in played if at > since]
        turns: dict[str, dict[str, int]] = {}
        for _, victory, turn in kept:
            tally = turns.setdefault(victory, {})
            tally[str(turn)] = tally.get(str(turn), 0) + 1
        windows[key] = {
            "hours": 24 * days,
            "from": stamp(min(at for at, _, _ in kept)),
            "games": len(kept),
            "turns": {v: dict(sorted(turns[v].items(), key=lambda item: int(item[0]))) for v in VICTORIES if v in turns},
        }
    return {"to": stamp(to), "windows": windows}


def snapshot(batches: pathlib.Path) -> dict:
    """Every batch under a gene-screen state directory's `batches/`, oldest
    first, as the snapshot file holds them, and the windows of `RECENT`
    already counted (`last`)."""
    out = []
    read_batches = []
    for directory in sorted(p for p in batches.iterdir() if p.is_dir() and BATCH.fullmatch(p.name)):
        read = batch_endings(directory)
        if not read:
            continue
        m = BATCH.fullmatch(directory.name)
        began = f"{m[1]}-{m[2]}-{m[3]}"
        ended = began
        newest = max((p.stat().st_mtime for p in directory.glob("rows*.jsonl")), default=None)
        read_batches.append((directory, newest, read["endings"]))
        if newest is not None:
            ended = datetime.datetime.fromtimestamp(newest, datetime.timezone.utc).date().isoformat()
        turns: dict[str, dict[str, int]] = {}
        for victory, turn in read["endings"].values():
            tally = turns.setdefault(victory, {})
            tally[str(turn)] = tally.get(str(turn), 0) + 1
        out.append(
            {
                "batch": directory.name,
                "began": began,
                "ended": max(began, ended),
                "games": read["games"],
                "turns": {v: dict(sorted(turns[v].items(), key=lambda item: int(item[0]))) for v in VICTORIES if v in turns},
            }
        )
    # The games of the last days, each by its own finish. Only a batch whose
    # rows were written inside the widest window can hold one, so only those
    # batches' parts are read.
    played: list[tuple[float, str, int]] = []
    written_at = [newest for _, newest, _ in read_batches if newest is not None]
    if written_at:
        widest = max(written_at) - max(days for _, days in RECENT) * 24 * 3600
        for directory, newest, endings in read_batches:
            if newest is None or newest <= widest:
                continue
            finishes = batch_finishes(directory)
            played += [(finishes.get(seed, newest), victory, turn) for seed, (victory, turn) in endings.items()]
    data = {
        "about": "When each self-play game ended and by which victory: a batch per entry, a game per seed, and under "
        "`last` the games that finished in the 24 and the 72 hours before the newest did (`to`), counted the same "
        "way. Rebuilt by `beta/research_page.py --self-play`; read by the Win Analytics page.",
        "setup": "6 players, Continents, Online speed, 250 turns, every seat a CIVVIS AI agent",
        "taken": datetime.datetime.now(datetime.timezone.utc).date().isoformat(),
        "batches": out,
    }
    last = last_windows(played)
    if last:
        data["last"] = last
    return data


def written(data: dict) -> str:
    """The snapshot as its file holds it: a line per batch, so a refresh's
    diff is the batches that changed."""
    head = {key: value for key, value in data.items() if key not in ("batches", "last")}
    lines = [json.dumps(batch, separators=(",", ":")) for batch in data["batches"]]
    text = json.dumps(head, indent=1)[:-2] + ',\n "batches": [\n' + ",\n".join(lines) + "\n ]"
    if "last" in data:
        # A line for the moment and a line per window, after the batches.
        last = data["last"]
        windows = [f'   {json.dumps(key)}: {json.dumps(held, separators=(",", ":"))}' for key, held in last["windows"].items()]
        text += ',\n "last": {\n  "to": ' + json.dumps(last["to"]) + ',\n  "windows": {\n' + ",\n".join(windows) + "\n  }\n }"
    return text + "\n}\n"


# --- The snapshot of the openings -------------------------------------------

#: Where a run's events sit on the ledger branch, gzipped, and the lines of
#: them `opening_builds` reads: the boards, the purchases and the map's size.
EVENTS_REF = "refs/remotes/origin/ledger:runs/{tag}/events.jsonl.gz"
EVENTS_READ = ('"kind": "state"', '"order_verified"', '"tiles_done"', '"turn_verified"')


def run_events(source: pathlib.Path, tag: str, read: tuple = EVENTS_READ):
    """A run's events off the ledger branch, in order, the lines holding one
    of `read` (the kinds in `EVENTS_READ` unless asked otherwise) alone. The
    log is read as it is asked for, so a reader that stops after the opening
    has read a few turns of a 5 MB log; closing the generator stops the read.
    A run with no log on the branch has no events."""
    import gzip

    show = subprocess.Popen(
        ["git", "-C", str(source), "cat-file", "blob", EVENTS_REF.format(tag=tag)],
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
    )
    try:
        with gzip.open(show.stdout, "rt", encoding="utf-8", errors="replace") as lines:
            for line in lines:
                if any(mark in line for mark in read):
                    try:
                        yield json.loads(line)
                    except ValueError:
                        continue
    except (OSError, EOFError):
        return
    finally:
        show.kill()
        show.wait()


def read_opening(source: pathlib.Path, tags: list[str]) -> list[str] | None:
    """A game's opening off its runs' event logs, the first that holds one:
    the game's first run, unless that one was never published."""
    civ6_ladder = ladder()
    for tag in tags:
        events = run_events(source, tag)
        try:
            names = builds_named(civ6_ladder.opening_builds(events))
        finally:
            events.close()
        if names:
            return names
    return None


def read_openings(source: pathlib.Path, games: list[tuple], readers: int = 4) -> dict[str, list[str]]:
    """The openings of `games` (`build_games`) read off their logs, each
    under its game's key: a game whose opening is in no log is not in the
    answer."""
    from concurrent.futures import ThreadPoolExecutor

    with ThreadPoolExecutor(readers) as pool:
        read = list(pool.map(lambda game: read_opening(source, game[1]), games))
    return {key: names for (key, _, _, _), names in zip(games, read) if names}


def openings_snapshot(source: pathlib.Path, snapshot: dict | None = None, again: bool = False) -> dict:
    """The snapshot of the openings brought up to the ledger: the games it
    held, and every finished game against Deity it did not, read off the
    game's event log. A game whose run summary carries its opening as the
    reader reads now (`build_order_reading`) is left to the summary, and a
    game whose opening is in no log is left out, to be asked again next
    time. The steps' names are kept once, in `items`, and a game is its key
    and its steps' places there, so a refresh's diff is the games it added.

    A snapshot read another way than the reader reads now (its `reading`,
    `civ6_ladder.BUILD_ORDER_READING`) is read again whole, and `again`
    reads every game afresh, the games whose summaries carry an opening
    among them."""
    reading = ladder().BUILD_ORDER_READING
    snapshot = {} if again or (snapshot or {}).get("reading") != reading else snapshot
    items = list(snapshot.get("items") or [])
    held = {str(key): list(builds) for key, builds in snapshot.get("games") or []}
    games = [game for game in build_games(ranks.results(source) or []) if game[0] not in held]
    if not again:
        carried = openings(source, sorted({tag for _, tags, _, _ in games for tag in tags}))
        games = [game for game in games if not any(tag in carried for tag in game[1])]
    for key, names in sorted(read_openings(source, games, 8 if again else 4).items()):
        for name in names:
            if name not in items:
                items.append(name)
        held[key] = [items.index(name) for name in names]
    return {
        "about": "The capital's build order in each finished game against Lv 8 Deity AI on the run ledger: what it "
        "finished, and what it dropped unfinished marked `:dropped`, in order; the game's key and its steps as "
        "places in `items`. Read off the game's event log by `civ6_ladder.opening_builds`, the way `reading` names "
        "(`BUILD_ORDER_READING`); a game whose run summary carries `build_order` read that way is not here. "
        "Filled by `beta/research_page.py --build-orders`; read by Civ Analytics.",
        "level": BUILD_LEVEL,
        "reading": reading,
        "taken": datetime.datetime.now(datetime.timezone.utc).date().isoformat(),
        "items": items,
        "games": [[key, builds] for key, builds in sorted(held.items())],
    }


def written_openings(data: dict) -> str:
    """The snapshot of the openings as its file holds it: a line per game."""
    head = {key: value for key, value in data.items() if key != "games"}
    lines = [json.dumps(game, separators=(",", ":")) for game in data["games"]]
    return json.dumps(head, indent=1)[:-2] + ',\n "games": [\n' + ",\n".join(lines) + "\n ]\n}\n"


# --- The page ---------------------------------------------------------------

#: The level picker as the page carries it. A page without it is a lane
#: pinned to a revision from before the picker (2026-11-21): it draws the
#: Deity games alone and reads them under `deity`, not `levels`.
LEVEL_PICKER = 'id="res-level"'

#: The tree of build orders as a page carries it: Win Analytics did on
#: 2026-11-23 only, and Civ Analytics since.
BUILD_TREE = 'id="res-builds"'


#: The simulator's levels beside the real ones: Unreviewed Gen AI Charts'.
LEVELS_BESIDE = 'id="elo-levels"'

#: The pick between Civilization VI's own AI and AI mods, as a page carries it.
MODS_PICK = 'id="res-rivals"'


def for_page(page: str, data: dict | None) -> dict | None:
    """The record in the shape this page reads.

    A page is filled by its own revision's script now (`beta/publish.sh`),
    so the two agree by construction; this is for a page older than the
    script filling it, as the stable lane's was while both lanes were filled
    by head's. Sent `levels`, a page from before the picker would find no
    `deity` and show its Deity charts empty, so it is sent the Deity games
    where it looks for them and nothing it has no place for. A page with no
    tree of build orders is not sent one."""
    if data is None:
        return data
    # Self-play's sets apart go only to a page that offers them.
    if "allowed" in (data.get("self_play") or {}) and 'id="res-allowed-self_play"' not in page:
        data = {**data, "self_play": {key: value for key, value in data["self_play"].items() if key != "allowed"}}
    # And the benchmark's: 200 KB that Unreviewed was sent and never read.
    if any("allowed" in level for level in (data.get("levels") or {}).values()) and 'id="res-allowed-ai"' not in page:
        data = {**data, "levels": {name: {key: value for key, value in level.items() if key != "allowed"} for name, level in data["levels"].items()}}
    if MODS_PICK not in page and "modded_levels" in data:
        data = {key: value for key, value in data.items() if key != "modded_levels"}
    if LEVELS_BESIDE not in page and "simulated_levels" in data:
        data = {key: value for key, value in data.items() if key != "simulated_levels"}
    if LEVEL_PICKER in page:
        drop = set()
        if BUILD_TREE not in page:
            drop.add("build_orders")
        if 'id="res-side-tourney"' not in page:
            drop.add("tournament_rates")
        if 'id="res-rules"' not in page:
            drop.update(("self_play_rules", "self_play_newest", "congress_votes", "culture_turn"))
        return data if not drop else {key: value for key, value in data.items() if key not in drop}
    out = {key: value for key, value in data.items() if key not in ("levels", "level", "tournament_rates", "build_orders", "self_play_rules", "self_play_newest", "congress_votes", "culture_turn")}
    deity = data.get("levels", {}).get(str(ranks.CIV6_RUNGS.index("deity") + 1))
    out["deity"] = {**deity, "name": "CIVVIS vs Deity AI"} if deity else None
    return out


#: The page with its slot filled, or `None` when it has no slot.
fill = functools.partial(page_slot.fill, SLOT)


def main(argv: list[str]) -> int:
    if len(argv) == 4 and argv[1] == "--self-play":
        data = snapshot(pathlib.Path(argv[2]))
        out = pathlib.Path(argv[3])
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_text(written(data), encoding="utf-8")
        games = sum(b["games"] for b in data["batches"])
        print(f"research_page: {games} self-play games in {len(data['batches'])} batches into {out}", file=sys.stderr)
        return 0
    if len(argv) in (4, 5) and argv[1] == "--build-orders" and argv[4:] in ([], ["--again"]):
        out = pathlib.Path(argv[3])
        try:
            before = json.loads(out.read_text(encoding="utf-8"))
        except OSError:
            before = None
        data = openings_snapshot(pathlib.Path(argv[2]), before, again=argv[4:] == ["--again"])
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_text(written_openings(data), encoding="utf-8")
        fresh = argv[4:] == ["--again"] or (before or {}).get("reading") != data["reading"]
        added = len(data["games"]) - (0 if fresh else len((before or {}).get("games") or []))
        print(
            f"research_page: {len(data['games'])} openings in {out}, {added} of them "
            + ("read afresh" if fresh else "new"),
            file=sys.stderr,
        )
        return 0
    if len(argv) > 3 and argv[1] == "--simulated-levels":
        logs = [pathlib.Path(name) for name in argv[3:]]
        newest = max(log.stat().st_mtime for log in logs)
        data = count_simulated(logs, datetime.datetime.fromtimestamp(newest, datetime.timezone.utc).strftime("%Y-%m-%d"))
        pathlib.Path(argv[2]).write_text(written_simulated(data), encoding="utf-8")
        print(f"research_page: {sum(row[3] for row in data['games'])} simulated games into {argv[2]}", file=sys.stderr)
        return 0
    if len(argv) not in (2, 3):
        print(__doc__, file=sys.stderr)
        return 2
    if len(argv) == 2:
        data = research(pathlib.Path(argv[1]))
        json.dump(data, sys.stdout, ensure_ascii=False, indent=2)
        print()
        return 0
    page = pathlib.Path(argv[2])
    text = page.read_text(encoding="utf-8")
    if not SLOT.search(text):
        print(f"research_page: {page} has no research slot; left as it is", file=sys.stderr)
        return 0
    needs_builds = BUILD_TREE in text
    cache_dir = os.environ.get("CIVVIS_FILL_CACHE")
    data = None
    if cache_dir:
        cache_name = "research_page_with_builds.json" if needs_builds else "research_page.json"
        cache_path = pathlib.Path(cache_dir) / cache_name
        if cache_path.is_file():
            try:
                data = json.loads(cache_path.read_text(encoding="utf-8"))
            except (OSError, ValueError):
                pass
        if data is None:
            data = research(pathlib.Path(argv[1]), include_build_orders=needs_builds)
            try:
                cache_path.parent.mkdir(parents=True, exist_ok=True)
                tmp = cache_path.with_suffix(".tmp")
                tmp.write_text(json.dumps(data, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")
                tmp.replace(cache_path)
            except OSError:
                pass
    else:
        data = research(pathlib.Path(argv[1]), include_build_orders=needs_builds)
    data = for_page(text, data)
    filled = fill(text, data)
    if filled is None:
        print(f"research_page: {page} has no research slot; left as it is", file=sys.stderr)
        return 0
    page.write_text(filled, encoding="utf-8")
    if data is None:
        print(f"research_page: no figures to write into {page}", file=sys.stderr)
    else:
        kinds = [*data.get("levels", {}).values(), data.get("deity"), data.get("self_play")]
        said = [f"{k['windows']['all']['games']} {k['name']} games" for k in kinds if k]
        if data.get("tournament_rates"):
            said.append(f"{data['tournament_rates']['games']} tournament games")
        if data.get("build_orders"):
            said.append(f"{data['build_orders']['games']} build orders")
        print(f"research_page: wrote {' and '.join(said)} into {page}", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
