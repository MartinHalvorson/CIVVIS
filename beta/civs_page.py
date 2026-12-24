#!/usr/bin/env python3
"""The Civ Analytics page's figures: when the capital went down, the early
build orders that win against Deity, when the second and third cities went
down, the faith chosen, and how CIVVIS does as each civ.

    civs_page.py <source_tree>              print the record as JSON
    civs_page.py <source_tree> <page.html>  write it into the page
    civs_page.py --marks <source_tree> <out.json>
                                            add the games played since to
                                            the snapshot of the cities and
                                            faith
    civs_page.py --invasions <source_tree> <out.json>
                                            add the games played since to
                                            the snapshot of first invasions
    civs_page.py --late-marks <source_tree> <out.json>
                                            read the logs of games played
                                            before the summaries carried
                                            `LATE_FIELDS`
    civs_page.py --production <source_tree> <out.json>
                                            the same for `SPENT_FIELDS`
    civs_page.py --rival-turns <source_tree> <out.json>
                                            the same for what each rival
                                            was to us (`RIVAL_TURNS`)
    civs_page.py --policy-tech <source_tree> <out.json>
                                            add the games played since to
                                            the snapshot of policy cards
                                            and techs
    civs_page.py --self-play <batches_dir> <out.json>
                                            rebuild the self-play snapshot

The Civ Analytics page (`beta/civs.html`, served at
`<lane>/charts/civ-analytics/`) is the third page under Charts/, after ELO
Rankings (operator 2026-11-23: "add another page: Civ Analytics. First can
be the civ records (pulled from win analytics), then early build order").
From the top:

- **games.capital_settlement**, wins and games by capital founding turn
  (1 through 5) at Online speed, pooled across every difficulty with
  founding records.
- **build_orders**, the tree of early build orders against Deity: the
  record `research_page.research` builds (`research_page.build_orders`, the
  openings from the run summaries and `data/research/build_orders.json`).
  It is taken from that record rather than rebuilt here, so a change to how
  an opening is read reaches this page with nothing to keep in step.
- **games**, a row per finished game against Civilization VI's AI at Lv 4
  to Lv 8 (`LEVELS`), what the charts of cities and faith count (operator
  2026-11-23: "i also want to see a 2nd city down vs win rate graph by lv
  default lv 8 and 3rd city down turn win rate"; "a religion founded win
  rate and a no religion win rate, filterable by the typical stuff (lvs,
  etc). we should have a win rate for each pantheon belief and a win rate
  for each religion first belief"). A row is the game's level, its
  Diplomatic victory switch (`research_page.switches`), whether CIVVIS won,
  the day it began, the turns its second and third cities were founded, and
  its pantheon and its religion's two founding beliefs, as places in
  `names`, and the turn it founded its religion (0 when no log of the game
  saw one; 2026-12-08: on the Deity Religious seat from 2026-11-16, a
  religion founded by turn 35 won about a quarter of its games, one founded
  later or never none of 45); then how the game stood at two marks and what it aimed for
  (operator 2026-11-24: "reflect on the top most important decisions a civ
  player has to make throughout the game. rank them into a list
  chronologically. make a top chart or two that shows monitors the
  problem. merge your charts into the civ analytics chart chronologically
  as well so the whole thing is really one logic timeline of making
  decisions in civ"): its cities at turn 50 and the best rival's, its
  science at turn 100 as a share of the best rival's, and the victory its
  seat was set to aim for (`progress`). The page counts them itself, for
  the level, switch and days its reader picks. A game's cities and faith (`civ6_ladder.founding_reading`)
  are in its runs' summaries (`founding_marks`) from 2026-11-24, and the
  games before that are in a snapshot, `data/research/game_marks.json`,
  which `--marks` fills from the event logs on the ledger branch. The last
  field, `invaded`, is the turn another civilization first invaded CIVVIS
  (operator 2026-11-24: "make a chart of the win odds by the turn that a civ
  is first invaded by another civ"): the first turn a major civ's unit
  fought us on our own ground, one of our cities or districts, or one of
  our units where it or its attacker stood on our land
  (`civ6_ladder.invasion_reading`). A barbarian's or a city-state's attack
  is not another civ's, and one religious unit's on another is not an
  invasion. It is in the runs' summaries (`first_invasion`) from
  2026-11-24, and before that in `data/research/first_invasions.json`,
  which `--invasions` fills the same way; so are the invasions in summaries
  from before `INVASION_READING_SINCE`.
- **policy_tech**, decisions 4 and 5 (operator 2026-12-03: "add a graph to
  civ analytics on policy cards (maybe bucketed to every 5-10 turns) by win
  rate descending. i want to see what policy cards help win rate the
  most"; "also, add a ranking of the techs in the tree most accelerate
  too. which were more consistently before the others in the tree. which
  were really gotten first?"): the same games, counted here rather than on
  the page, a table for each level, set of victories allowed and window
  of days the filters offer (`policy_tech`): the techs in the order they
  were really ours (`tech_table`) and the policy cards' win rates span by
  span of ten turns against the games that had the card on offer then
  (`card_table`). A game's cards and techs
  (`civ6_ladder.policy_tech_reading`) are in its runs' summaries
  (`policy_tech_marks`) from 2026-12-03, with the cards on offer from
  2026-12-23, and the games before that in a snapshot,
  `data/research/policy_tech.json`, which `--policy-tech` fills from the
  event logs on the ledger branch.
- **self_play**, the CIVVIS self-play seats batch by batch (every seat a
  CIVVIS AI agent): per batch, each seat's second and third city turns, its
  religion, and its civ, with whether it won. Its games are rows on the
  machine that plays them, not in the repository, so they come from a
  snapshot, `data/research/self_play_seats.json`, which `--self-play`
  rebuilds from the batch directories, and after the snapshot from the
  self-play hours on the ledger branch (`hour_batches`), a batch a week. A
  self-play seat has no record of its pantheon or beliefs. Its civs are
  ranked on the newest week alone (`recent_civs`).
- **civs**, the winningest civs against Deity: `home_rankings.civs`, off
  `results.jsonl` on the ledger branch, and beside it the self-play seats'
  civs (`self_play_civs`), at the bottom.

Like the site's other pages this runs inside the script that publishes the
whole site: what it cannot read costs the page those figures, said on
stderr, and never the publish.
"""

from __future__ import annotations

import datetime
import functools
import json
import os
import pathlib
import re
import subprocess
import sys

import ai_mods
import culture_race
import carried_over
import cities_rules
import elo_page
import getting_stronger
import home_rankings as ranks
import page_slot
import race_clock
import research_page
import rival_attacks
import science_rules
import self_play_hours

SLOT = page_slot.named("civ-data")
#: What a page that draws the charts of techs and policy cards carries.
CARDS_AND_TECHS = 'id="civ-cards"'

#: The levels the charts of cities and faith count: Prince to Deity, as Win
#: Analytics does, and the one they open on (operator: "default lv 8").
LEVELS = [4, 5, 6, 7, 8]
OPENING_LEVEL = 8
CAPITAL_TURNS = range(1, 6)

#: The snapshots, in the source tree.
MARKS = pathlib.Path("data/research/game_marks.json")
INVASIONS = pathlib.Path("data/research/first_invasions.json")
SELF_PLAY = pathlib.Path("data/research/self_play_seats.json")

#: The lines of a run's log `founding_reading` reads: the seat, each city we
#: founded, the pantheon and religion orders verified, and the founding.
MARKS_READ = ('"kind": "seat"', '"kind": "found"', '"religion_founded"', '"order_kind": "pantheon"', '"order_kind": "religion"')

#: Words a belief's name keeps in lower case, as the game writes them:
#: "God of the Forge", "Lady of the Reeds and Marshes".
SMALL_WORDS = {"of", "the", "and", "to"}
BELIEF_NAMES = {"BELIEF_CROSS_CULTURAL_DIALOGUE": "Cross-Cultural Dialogue"}


def belief_name(belief: str) -> str:
    """A belief as the game names it: `BELIEF_GOD_OF_THE_FORGE` is God of
    the Forge."""
    if belief in BELIEF_NAMES:
        return BELIEF_NAMES[belief]
    words = belief.removeprefix("BELIEF_").lower().split("_")
    return " ".join(w if i and w in SMALL_WORDS else w.capitalize() for i, w in enumerate(words))


# --- A game's cities and faith ----------------------------------------------


def merged(readings: list[dict | None]) -> dict | None:
    """A game's cities and faith from its runs' readings, the game's first
    run leading: the first run's cities, and after them a later run's cities
    founded past the last of them (a run reloaded from a save plays a few
    turns over again); the first pantheon and religion any run saw. `None`
    when the first run has no reading: its opening is in no log."""
    if not readings or not readings[0]:
        return None
    cities = list(readings[0].get("cities") or [])
    pantheon, religion = readings[0].get("pantheon"), readings[0].get("religion")
    for reading in readings[1:]:
        if not reading:
            continue
        last = cities[-1] if cities else 0
        cities += [turn for turn in reading.get("cities") or [] if turn > last]
        pantheon = pantheon or reading.get("pantheon")
        religion = religion or reading.get("religion")
    return {"cities": cities, "pantheon": pantheon, "religion": religion}


def held_marks(snapshot: dict) -> dict[str, dict]:
    """The snapshot's games, each under its key as `merged` gives it."""
    out = {}
    for key, cities, pantheon, religion in snapshot.get("games") or []:
        out[str(key)] = {
            "cities": list(cities),
            "pantheon": pantheon,
            "religion": dict(zip(("turn", "founder", "follower"), religion)) if religion else None,
        }
    return out


def summary_marks(source: pathlib.Path, games: list[tuple]) -> dict[str, dict]:
    """Each game's cities and faith off its runs' summaries on the ledger
    branch, for a game whose every run's summary carries `founding_marks`
    (a run from 2026-11-24 on). A game that began before has none."""
    tags = sorted({tag for _, game_tags, _, _ in games for tag in game_tags})
    read = research_page.summaries(source, tags, lambda summary: ("founding_marks" in summary, summary.get("founding_marks")))
    out = {}
    for key, game_tags, _, _ in games:
        if all(read.get(tag, (False, None))[0] for tag in game_tags):
            found = merged([read[tag][1] for tag in game_tags])
            if found:
                out[key] = found
    return out


def read_marks(source: pathlib.Path, tags: list[str]) -> dict | None:
    """A game's cities and faith off its runs' event logs (`founding_reading`)."""
    sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent.parent / "tools"))
    import civ6_ladder

    readings = []
    for tag in tags:
        events = research_page.run_events(source, tag, MARKS_READ)
        try:
            readings.append(civ6_ladder.founding_reading(events))
        finally:
            events.close()
    return merged(readings)


def finished_games(rows: list[dict]) -> list[tuple]:
    """Every finished game against the AI at Lv 4 to Lv 8 with one CIVVIS
    agent in it, as `research_page.build_games` counts them, with its level:
    `(key, tags, won, day, level)`."""
    return [(*game, level) for level in LEVELS for game in research_page.build_games(rows, level)]


def marks_snapshot(source: pathlib.Path, snapshot: dict | None = None) -> dict:
    """The snapshot of the cities and faith brought up to the ledger: the
    games it held, and every finished game at Lv 4 to Lv 8 it did not, read
    off the game's event logs. A game whose runs' summaries carry their
    reading is left to them, and a game whose first run is in no log is left
    out, to be asked again next time. A game is its key, the turns of its
    first three cities, its pantheon and its religion's turn and founding
    beliefs (founder, then follower), so a refresh's diff is the games it
    added."""
    from concurrent.futures import ThreadPoolExecutor

    snapshot = snapshot or {}
    held = {str(game[0]): game for game in snapshot.get("games") or []}
    games = [game[:4] for game in finished_games(ranks.results(source) or []) if game[0] not in held]
    carried = summary_marks(source, games)
    games = [game for game in games if game[0] not in carried]
    with ThreadPoolExecutor(8) as readers:
        read = list(readers.map(lambda game: read_marks(source, game[1]), games))
    for (key, _, _, _), found in zip(games, read):
        if not found:
            continue
        religion = found["religion"]
        held[key] = [
            key,
            found["cities"][:3],
            found["pantheon"],
            [religion.get("turn"), religion.get("founder"), religion.get("follower")] if religion else None,
        ]
    return {
        "about": "Each finished game against Lv 4 to Lv 8 AI on the run ledger: its key, the turns its first three "
        "cities were founded, its pantheon, and its religion's turn, founder belief and follower belief. Read off "
        "the game's event logs by `civ6_ladder.founding_reading`; a game whose run summaries carry "
        "`founding_marks` is not here. Filled by `beta/civs_page.py --marks`; read by Civ Analytics.",
        "taken": datetime.datetime.now(datetime.timezone.utc).date().isoformat(),
        "games": [held[key] for key in sorted(held)],
    }


def written_marks(data: dict) -> str:
    """The snapshot as its file holds it: a line per game."""
    head = {key: value for key, value in data.items() if key != "games"}
    lines = [json.dumps(game, separators=(",", ":")) for game in data["games"]]
    return json.dumps(head, indent=1)[:-2] + ',\n "games": [\n' + ",\n".join(lines) + "\n ]\n}\n"


#: The victories a seat can be set to aim for (a run summary's
#: `victory_target`), in Win Analytics' order, and as the game names them.
TARGETS = research_page.VICTORIES
TARGET_NAMES = ["Science", "Culture", "Diplomatic", "Religious", "Domination", "Score"]

#: The victories a game can end in, ours or a rival's (a ledger row's
#: `victory`), in `TARGET_NAMES`' order.
ENDINGS = ["VICTORY_TECHNOLOGY", "VICTORY_CULTURE", "VICTORY_DIPLOMATIC", "VICTORY_RELIGIOUS",
           "VICTORY_CONQUEST", "VICTORY_SCORE"]


def endings(rows: list[dict]) -> dict[str, int]:
    """The victory each game ended in, a place in `ENDINGS` counted from 1,
    0 when its ending run names none (an elimination, a game conceded or
    stopped). The ending run is the one `research_page.build_games` counts:
    the best outcome any of the game's runs reached, the first such run.

    ⭐ How the seats win (2026-12-08). Of the Science seat's 86 Deity wins
    from 2026-11-16 to 12-08 in six-player games, 71 were Diplomatic
    victories and 15 Science victories, while a rival's Science victory
    ended half its games (277 of 527). With the Diplomatic victory on it won
    26% then 47% (2026-11-30 on); with it off, 2% then 9%."""
    best: dict[str, dict] = {}
    for row in rows:
        key = row.get("game") or row.get("tag")
        if not key or row.get("outcome") not in ranks.OUTCOMES:
            continue
        if key not in best or ranks.OUTCOMES.index(row["outcome"]) < ranks.OUTCOMES.index(best[key]["outcome"]):
            best[key] = row
    return {key: ENDINGS.index(row["victory"]) + 1 if row.get("victory") in ENDINGS else 0
            for key, row in best.items()}


def clock_games(rows: list[dict]) -> list[tuple[int, bool, int]]:
    """Every finished game at the hardest level as `race_clock.clock` takes
    it: the last turn of its ending run, whether CIVVIS won it, and the
    victory it ended in (`endings`)."""
    ended, last = endings(rows), {}
    for row in rows:
        turn = row.get("turns")
        if isinstance(turn, int) and not isinstance(turn, bool) and turn > 0:
            last.setdefault((ranks.game_key(row), row.get("outcome")), turn)
    out = []
    for key, _, won, _, level in finished_games(rows):
        turn = next((last[key, outcome] for outcome in ranks.OUTCOMES if (key, outcome) in last), None)
        if level == max(LEVELS) and turn:
            out.append((turn, won, ended.get(key, 0)))
    return out


def _founded(turn) -> int:
    """The turn a game's religion was founded, 0 when none was."""
    return turn if isinstance(turn, int) and not isinstance(turn, bool) and turn > 0 else 0


#: The counts of `civ6_ladder.raid_marks` that `progress` sums over a game's
#: runs: the wars we opened, our pillages, the turns an army edge went unused
#: at peace, and the unescorted civilians that passed our soldiers.
RAID_COUNTS = ("declared", "pillages", "edge_turns", "soft")

#: What our Production went to in turns 51 to 100, of `civ6_ladder`'s
#: `PRODUCTION_KINDS`, and how many of the fifty turns a game must have on
#: record to say.
SPENT_USES = {"district": ("district",), "building": ("building",), "settler": ("settler",), "builder": ("builder",),
              "military": ("army", "walls")}
SPENT_TURNS = 45


def _count(value) -> int:
    """A count off a board, or -1 when the board does not hold one."""
    if isinstance(value, bool) or not isinstance(value, (int, float)) or value < 0:
        return -1
    return round(value)


def _progress_told(summary: dict) -> tuple:
    """What `progress` asks of a run's summary."""
    opening = summary.get("build_order_reading") == research_page.ladder().BUILD_ORDER_READING
    return (
        summary.get("economy_marks"), summary.get("victory_target"),
        summary.get("diplo_wonder_marks"), summary.get("clock_margin"),
        summary.get("religion_marks"), summary.get("screen_gene"), summary.get("screen_arm"),
        summary.get("launch_marks"), summary.get("outcome"), summary.get("rival_mods"),
        research_page.builds_named(summary.get("build_order")) if opening else None,
        summary.get("space_person_marks"), summary.get("tech_marks"), summary.get("boosts"),
        summary.get("reach_marks"), summary.get("raid_marks"), summary.get("production_spent"))


def progress(source: pathlib.Path, games: list[tuple], read: dict[str, tuple] | None = None) -> dict[str, dict]:
    """How each game stood at two marks, and what it aimed for, off its
    runs' summaries on the ledger branch (`civ6_ladder.economy_marks`, read
    on the first board of the mark's turn, and `victory_target`):

    - `cities50`, our cities at turn 50, and `rival_cities50`, the most any
      rival we had met held then. At Deity the gap opens in the first fifty
      turns (`civ6_ladder.ECONOMY_MARK_TURNS`).
    - `science100`, our science a turn at turn 100 as a whole percent of the
      best rival's.
    - `science_ours100`, our own science a turn at turn 100, whole. It tells
      a Deity win from a loss as well as the share does (on 397 Deity games
      of 2026-11-28..12-07 both rank a win over a loss 71% of the time; for
      the Science and Religious seats ours does better, 75% and 72%) with
      less noise (a spread of 0.49 of its mean against the share's 0.60),
      since the share also carries how strong the best rival happened to
      be: a live screen reads a change in our play off it in about a third
      fewer games.
    - `cities100`, our cities at turn 100; `campuses100`, the whole percent
      of them with a Campus; and `population100`, their citizens. With
      `science_ours100` they say what our science is made of. On 502 Deity
      games aimed at Science (2026-11-10..12-07), at the same number of
      cities, a Campus in three-quarters of them or more went with about 1.7
      times the science of one in fewer than half (7-8 cities: 89 against
      53), and our science rose about in step with our cities.
    - `districts100`, the districts our cities had finished at turn 100,
      City Centers and wonders not counted. On 1,014 six-player Deity games
      (2026-11-09..12-22, 144 won), with the cities, the week, the victories
      allowed and the victory aimed for held the same, each further district
      went with 1.17 times the odds of a win (z 5.6; 1.15 and 4.1 with the
      citizens held too), and each further city with 1.18 (z 2.5).
    - `army50` and `army100`, our military strength at turns 50 and 100 as
      a whole percent of the strongest met rival's (`economy_marks`'
      `military` and `rival_military`, read from 2026-12-08 on). In 45 live
      Deity games (2026-12-04..08) the rivals that declared war on us held a
      median 2.6 times our army, and an Unfriendly rival weaker than us
      declared within ten turns a third as often as one at least as strong;
      at turn 50 ours was a median 28% of the strongest rival's.
    - `victory`, the victory the seat was set to aim for, a place in
      `TARGETS` counted from 1.
    - `capped100` and `short100`, the whole percent of our cities at turn
      100 whose growth the host slows for housing, and that have fewer
      Amenities than they need (`housing_capped`, `amenity_short`, read from
      2026-12-07 on: a game before that has neither).
    - `statue_offered`, `statue_started` and `statue_built`, the turn the
      Statue of Liberty (four Diplomatic Victory points) was first ours to
      build, first in a queue of ours and first ours, 0 when the game's
      readings never saw it (`civ6_ladder.diplo_wonder_marks`, the earliest
      of its runs').
    - `dvp_short`, the Diplomatic Victory points we stood short of twenty on
      the game's last reading, 0 for a game we won with them
      (`clock_margin`'s Diplomatic lane, off the last run that holds it).
    - `faith50` and `faith100`, our Faith a turn at turns 50 and 100, whole
      (`economy_marks`, read from 2026-12-07 on).
    - `follow100` and `follow150`, the cities of every civilization that
      follow our religion at turns 100 and 150 (`religion_marks.at`), 0
      before we found one.
    - `rel_progress`, the whole percent of the way to a Religious victory on
      the game's last reading: each major's share of the cities we still
      need there, ourselves included (`clock_margin`'s Religious lane, its
      `progress`, off the last run that holds it).
    - `mahabodhi_offered` and `mahabodhi_built`, the turn the Mahabodhi
      Temple (two Apostles) was first ours to build and first ours, 0 when
      the game's readings never saw it, as the Statue's.
    - `spaceport`, the turn our first Spaceport stood, the earliest of the
      game's runs (`civ6_ladder.launch_marks`), 0 when its readings never
      saw one; `launches`, the stages of the space race done by the game's
      end (Earth Satellite, Moon, Mars, Exoplanet: 0 to 4), the most any
      run saw; and `space_lost`, the turn a rival won the game with a
      Science victory, 0 when none did (the `outcome` of the last run that
      ended in a victory: its `victory_type` and `won`). The Science seat
      loses most often that way, so its turn is the clock our Spaceport
      races. `space_won` is the turn we won with one, read the same way: a
      launch is in time when its flight ends before a rival's.
    - `exoplanet`, the turn our Exoplanet Expedition launched (the race's
      last stage, `last_launch_turn` once all four are done), the earliest
      of the game's runs, 0 when its readings never saw it. The Deity
      Science seat's 14 Science victories from 2026-11-16 to 12-08 launched
      at a median turn 178.5, and its 30 games lost to a rival's Science
      victory after launching at 191, the rival winning a median five turns
      later: the race is mostly lost by the launch, not in flight.
    - `offworld`, the turn we first knew Offworld Mission, the technology
      both laser stations need, the earliest of the game's runs, 0 when its
      readings never saw it; `flight` and `rival_flight`, the fastest our
      Exoplanet Expedition and any rival's flew (World Rankings' science
      victory points a turn: 1 unaided, each laser station adds), the most
      any run saw, 0 when none flew. All three are -1 for a game whose
      summaries predate the reading (2026-12-08).
    - `space_offered` and `space_ours`, the space race's Great People
      (Robert Goddard, Wernher von Braun, Sergei Korolev, Stephanie Kwolek,
      Carl Sagan) the game offered and the ones we took
      (`civ6_ladder.space_person_marks`), and `space_share`, the median of
      our points for the class when each came on offer, as a whole percent
      of the cost, -1 when none was offered. Off the run that saw the most
      of them offered; all three -1 for a game whose summaries predate the
      reading (2026-12-09). At or above the cost when offered we took 7 of 7
      in the games of 2026-12-05..08, under a quarter of it 9 of 62.
    - `met50`, `seen100` and `public100`, the rivals we had met at turn 50
      and, at turn 100, the cities of the rivals we had met that we had seen
      and the cities the game's rankings give those rivals
      (`civ6_ladder.reach_marks`, in the summaries from 2026-11-28 on); each
      -1 where no summary of the game reads it, `public100` also where a
      met rival's count could not be read. Over the six-player games of
      2026-12-05..09 the games we won had seen 240 of 552 such cities, the
      games we lost 384 of 1,155.
    - `raid_wars`, `raid_pillages`, `edge_turns` and `soft_seen`, summed
      over the game's runs (`civ6_ladder.raid_marks`, from 2026-12-09 on;
      all -1 for a game no summary of which reads it): the wars we opened,
      our pillages, the turns that opened at peace while a near neighbour
      that was no friend fielded two-thirds of our military or less, and
      the unescorted Settlers and Builders of a major at peace with us that
      stood within two tiles of one of our soldiers by turn 100.
    - `production100`, our Production a turn at turn 100, whole
      (`economy_marks`); and `spent_district`, `spent_building`,
      `spent_settler`, `spent_builder` and `spent_military` (soldiers,
      ships and walls), the whole percent of our cities' Production of turns
      51 to 100 that went to each (`civ6_ladder.production_spent`, summed
      over the game's runs; what is left went to Traders, Scouts, Spies,
      units of a religion and projects), -1 for a game with under
      `SPENT_TURNS` of those turns on record. ⭐ WHY (2026-12-24): on 812
      Deity games of the Science and Religious seats Production told a win
      from a loss as well as our districts did and better than our cities or
      science, and no chart showed it.
    - `settler_army`, the Settlers the capital dropped unfinished for a
      soldier or Walls in its build order (`settlers_for_army`), off the
      game's first run's `build_order` read the way the reader reads now
      (`build_order_reading`, from 2026-11-24 on); -1 when no summary holds
      one (`game_rows` then asks the snapshot of the openings).
    - `dvp150`, `rival_dvp150` and `favor150`, our Diplomatic Victory points
      at turn 150, the most a met rival held, and our Diplomatic Favor a
      turn, whole (`economy_marks`, read from 2026-12-09 on: a game before
      that, or one that ended before turn 150, has -1).
    - `techs100`, `rival_techs100`, `techs150` and `rival_techs150`, the
      technologies we and the met rival with the most had finished on the
      opening board of turns 100 and 150 (`civ6_ladder.tech_marks`, read
      from 2026-11-25 on; -1 where no run reached the mark). ⭐ WHY
      (2026-12-09): on 229 Deity games aimed at Science from 2026-11-25 to
      12-09 we held a median 28 technologies at turn 100 against the best
      rival's 42, and were level in none; our 28 is the same at every level
      (Prince 28 against 29.5, Deity 28 against 42), so the gap is the
      rivals' level, and the Science seat's race is lost there.
    - `boosted100` and `inspired100`, the technologies we had boosted (a
      Eureka) and the civics we had inspired by turn 100 (`boosts.at_t100`,
      on record from November on; -1 where no run reached turn 100). ⭐ WHY
      (2026-12-09): six-player Science seats from 2026-12-01 to 12-09 had a
      median 9 to 11 boosted of 27 to 28 technologies at every level (Prince
      11, Deity 9) and 5 inspired, and the gene `eureka-chasing-production`
      left Deity's at 8.3 against 8.2 without it (88 and 74 games).
    - `screen` and `arm`, the gene the live ladder screened in the game and
      the arm it dealt the game, 1 for the gene on and 0 off
      (`screen_gene`, `screen_arm`; `docs/LIVE_SCREEN.md`). A
      continuation inherits its game's arm, so the first run that names a
      screen leads; an unscreened game reads "" and -1.
    - `rival_mods`, there only for a game whose rivals played an AI mod: the
      names of every mod in it (`summary["rival_mods"]`, T12's games).
      `game_rows` keeps such a game apart.

    A game's first run leads: a mark comes from the first of its runs whose
    summary holds it (a run reloaded from a save holds only the marks it
    played through). ⚠ To 2026-12-24 the technologies and the boosts were
    read off a run's first board at the mark's turn OR LATER, so where the
    runs before a reload left no summary its reading may be of turn 187 and is
    not taken: 111 games, 78 of them read past the mark, our technologies at
    turn 100 a mean 43 where games like them had 26. A figure no summary holds
    is -1, a target 0; a game
    with no summary at all is not in the answer. `read` is what the runs say
    (`_progress_told`) when it is not their summaries' word (`late_figures`)."""
    if read is None:
        read = research_page.summaries(source, sorted({tag for game in games for tag in game[1]}), _progress_told)
    out: dict[str, dict] = {}
    for key, game_tags, *_ in games:
        if not any(tag in read for tag in game_tags):
            continue
        boards: dict[str, dict] = {}
        target = None
        statue: dict[str, int] | None = None
        mahabodhi: dict[str, int] | None = None
        short = -1
        religious = -1
        spaceport, launches, space_lost, space_won = -1, -1, 0, 0
        exoplanet, offworld, flight, rival_flight = -1, -1, -1, -1
        space_offered, space_ours, space_share = -1, -1, -1
        found: dict[str, dict] = {}
        raids: dict[str, int] | None = None
        spent: dict[str, int] = {}
        following: dict[str, int] = {}
        screen, arm = "", -1
        modded: set[str] = set()
        builds = None
        research: dict[str, dict] = {}
        boosted: dict = {}
        whole = True
        for tag in game_tags:
            (economy, aim, wonders, clock, faith, gene, dealt, launch, ended, mods, opening, people,
             techs, boosts, reach, raid, spending) = read.get(tag, (None,) * 17)
            whole = whole and tag in read
            if not whole:
                techs = boosts = None
            if not boosted and isinstance(boosts, dict) and isinstance(boosts.get("at_t100"), dict):
                boosted = boosts["at_t100"]
            if isinstance(techs, dict):
                for mark, board in techs.items():
                    if isinstance(board, dict) and _count(board.get("techs")) >= 0:
                        research.setdefault(str(mark), board)
            # ⭐ Scouting and raids (2026-12-09). What we had found is a
            # mark's first reading; a raid count is the sum of the runs,
            # each of which read only the turns it played.
            for mark, board in (reach.get("at") or {}).items() if isinstance(reach, dict) else ():
                if isinstance(board, dict):
                    found.setdefault(str(mark), board)
            if isinstance(raid, dict):
                raids = raids or dict.fromkeys(RAID_COUNTS, 0)
                for count in RAID_COUNTS:
                    raids[count] += max(_count(raid.get(count)), 0)
            later = spending.get("51") if isinstance(spending, dict) else None
            if isinstance(later, dict):
                for use, made in later.items():
                    spent[use] = spent.get(use, 0) + max(_count(made), 0)
            # ⭐ The space race's Great People (2026-12-09): the run that
            # saw the most of them offered leads, as a reload holds only
            # the turns it played through.
            if isinstance(people, dict) and _count(people.get("offered")) > space_offered:
                space_offered = _count(people.get("offered"))
                space_ours = max(_count(people.get("ours")), 0)
                space_share = _count(people.get("share"))
            builds = builds or opening
            modded.update(mods or ())
            if isinstance(ended, dict) and ended.get("kind") == "victory":
                technology = ended.get("victory_type") == "VICTORY_TECHNOLOGY"
                space_lost = max(_count(ended.get("turn")), 0) if technology and ended.get("won") is False else 0
                space_won = max(_count(ended.get("turn")), 0) if technology and ended.get("won") is True else 0
            if isinstance(launch, dict):
                built = launch.get("spaceport_turn")
                if _count(built) > 0:
                    spaceport = _count(built) if spaceport <= 0 else min(spaceport, _count(built))
                elif spaceport < 0:
                    spaceport = 0
                launches = max(launches, _count(launch.get("launches_completed")))
                flown = _count(launch.get("last_launch_turn")) if _count(launch.get("launches_completed")) == 4 else -1
                exoplanet = flown if flown > 0 and (exoplanet <= 0 or flown < exoplanet) else max(exoplanet, 0)
                # ⭐ The flight (2026-12-08): read only where the run's
                # summary knows it, so an older run stays unread (-1).
                if "offworld_turn" in launch:
                    known = _count(launch.get("offworld_turn"))
                    offworld = known if known > 0 and (offworld <= 0 or known < offworld) else max(offworld, 0)
                if "flight_speed" in launch:
                    flight = max(flight, _count(launch.get("flight_speed")), 0)
                    rival_flight = max(rival_flight, _count(launch.get("rival_flight_speed")), 0)
            if not screen and isinstance(gene, str) and gene and dealt in ("on", "off"):
                screen, arm = gene, int(dealt == "on")
            if isinstance(economy, dict):
                for mark, board in economy.items():
                    if isinstance(board, dict):
                        boards.setdefault(str(mark), board)
            target = target or (aim if aim in TARGETS else None)
            if isinstance(wonders, dict):
                statue = _earliest(statue, wonders.get("statue_of_liberty"), ("offered", "started", "built"))
                mahabodhi = _earliest(mahabodhi, wonders.get("mahabodhi_temple"), ("offered", "built"))
            lanes = ((clock or {}).get("lanes") or {}) if isinstance(clock, dict) else {}
            diplomatic, race = lanes.get("diplomatic"), lanes.get("religious")
            if isinstance(diplomatic, dict) and _count(diplomatic.get("points_short")) >= 0:
                short = round(diplomatic["points_short"])
            if isinstance(race, dict) and _count(race.get("progress")) >= 0:
                religious = round(100 * race["progress"])
            marks = (faith or {}).get("at") if isinstance(faith, dict) else None
            for mark, board in (marks or {}).items():
                if isinstance(board, dict) and _count(board.get("cities_following")) >= 0:
                    following.setdefault(str(mark), round(board["cities_following"]))
        at50, at100, at150 = boards.get("50") or {}, boards.get("100") or {}, boards.get("150") or {}
        ours, best = _count(at100.get("science")), at100.get("rival_science")
        share = round(100 * at100["science"] / best) if ours >= 0 and _count(best) > 0 else -1
        cities100 = _count(at100.get("cities"))

        def of_cities(field: str) -> int:
            held = _count(at100.get(field))
            return round(100 * held / cities100) if held >= 0 and cities100 > 0 else -1

        made = sum(amount for use, amount in spent.items() if use != "turns") if spent.get("turns", 0) >= SPENT_TURNS else 0

        def army(board: dict) -> int:
            mine, theirs = _count(board.get("military")), _count(board.get("rival_military"))
            return round(100 * mine / theirs) if mine >= 0 and theirs > 0 else -1

        out[key] = {
            "cities50": _count(at50.get("cities")),
            "rival_cities50": _count(at50.get("rival_cities")),
            "science100": share,
            "science_ours100": ours,
            "cities100": cities100,
            "campuses100": of_cities("campuses"),
            "population100": _count(at100.get("population")),
            "districts100": _count(at100.get("districts")),
            "army50": army(at50),
            "army100": army(at100),
            "settler_army": settlers_for_army(builds),
            "dvp150": _count(at150.get("dvp")),
            "rival_dvp150": _count(at150.get("rival_dvp")),
            "favor150": _count(at150.get("favor")),
            "techs100": _count((research.get("100") or {}).get("techs")),
            "rival_techs100": _count((research.get("100") or {}).get("rival_techs")),
            "techs150": _count((research.get("150") or {}).get("techs")),
            "rival_techs150": _count((research.get("150") or {}).get("rival_techs")),
            "boosted100": _count(boosted.get("techs_boosted")),
            "inspired100": _count(boosted.get("civics_inspired")),
            "victory": TARGETS.index(target) + 1 if target else 0,
            "capped100": of_cities("housing_capped"),
            "short100": of_cities("amenity_short"),
            "statue_offered": statue["offered"] if statue else -1,
            "statue_started": statue["started"] if statue else -1,
            "statue_built": statue["built"] if statue else -1,
            "dvp_short": short,
            "faith50": _count(at50.get("faith")),
            "faith100": _count(at100.get("faith")),
            "follow100": following.get("100", -1),
            "follow150": following.get("150", -1),
            "rel_progress": religious,
            "spaceport": spaceport,
            "launches": launches,
            "space_lost": space_lost,
            "space_won": space_won,
            "exoplanet": exoplanet,
            "offworld": offworld,
            "flight": flight,
            "rival_flight": rival_flight,
            "space_offered": space_offered,
            "space_ours": space_ours,
            "space_share": space_share,
            "met50": _count((found.get("50") or {}).get("rivals_met")),
            "seen100": _count((found.get("100") or {}).get("rival_cities_seen")),
            "public100": _count((found.get("100") or {}).get("rival_cities_public")),
            "raid_wars": raids["declared"] if raids else -1,
            "raid_pillages": raids["pillages"] if raids else -1,
            "production100": _count(at100.get("production")),
            **{"spent_" + use: round(100 * sum(spent.get(kind, 0) for kind in kinds) / made) if made else -1
               for use, kinds in SPENT_USES.items()},
            "edge_turns": raids["edge_turns"] if raids else -1,
            "soft_seen": raids["soft"] if raids else -1,
            "mahabodhi_offered": mahabodhi["offered"] if mahabodhi else -1,
            "mahabodhi_built": mahabodhi["built"] if mahabodhi else -1,
            "screen": screen,
            "arm": arm,
            **({"rival_mods": sorted(modded)} if modded else {}),
        }
    return out


#: The figures of `progress` whose readers were written after most of the
#: games were played (2026-12-07 to 12-09, `reach_marks` 11-28). On
#: 2026-12-24 the summaries held each for 75 to 312 of 1,785 finished Deity
#: games, and the event logs for nearly all. `--late-marks` reads the logs
#: once into this snapshot.
LATE_FIELDS = ("capped100", "short100", "statue_offered", "statue_started", "statue_built", "dvp_short",
               "faith50", "faith100", "rel_progress", "mahabodhi_offered", "mahabodhi_built",
               "offworld", "flight", "rival_flight", "army50", "army100", "dvp150", "rival_dvp150", "favor150",
               "space_offered", "space_ours", "space_share", "met50", "seen100", "public100",
               "raid_wars", "raid_pillages", "edge_turns", "soft_seen")
LATE_MARKS = pathlib.Path("data/research/late_marks.json")
#: And those whose reader came on 2026-12-24 (`civ6_ladder.production_spent`),
#: with our Production, which the summaries hold from November on.
#: `--production` reads them into a snapshot of their own.
SPENT_FIELDS = ("production100", *("spent_" + use for use in SPENT_USES))
PRODUCTION = pathlib.Path("data/research/production_spent.json")
#: Each command's fields, and whether a summary was written with their
#: readers in place.
LATE_KINDS = {
    "--late-marks": (LATE_FIELDS, lambda summary: "raid_marks" in summary and "space_person_marks" in summary),
    "--production": (SPENT_FIELDS, lambda summary: "production_spent" in summary),
}


def held_late(snapshot: dict) -> dict[str, dict[str, int]]:
    """A snapshot's games, each under its key with the snapshot's fields."""
    fields = snapshot.get("fields") or []
    return {str(key): dict(zip(fields, figures)) for key, *figures in snapshot.get("games") or []}


def _log_copied(source: pathlib.Path, tag: str, to: pathlib.Path) -> bool:
    """A run's event log written to `to`, as the ledger branch holds it."""
    with to.open("wb") as log:
        return subprocess.run(["git", "-C", str(source), "cat-file", "blob", research_page.EVENTS_REF.format(tag=tag)],
                              stdout=log, stderr=subprocess.DEVNULL, check=False).returncode == 0


def late_reading(source: pathlib.Path, tag: str) -> dict | None:
    """What today's readers say of a run's log, under its summary's keys."""
    import tempfile

    ladder = research_page.ladder()
    with tempfile.TemporaryDirectory() as scratch:
        log = pathlib.Path(scratch) / "events.jsonl.gz"
        if not _log_copied(source, tag, log):
            return None
        marks = ladder.progress_marks(log)
        for key, read in (("launch_marks", ladder.launch_marks), ("space_person_marks", ladder.space_person_marks)):
            found = read(log)
            if found:
                marks[key] = found
    return marks or None


def late_figures(source: pathlib.Path, game: tuple, fields: tuple[str, ...] = LATE_FIELDS) -> list | None:
    """A game's key and `fields`, off its runs' logs; `None` when a run's
    log cannot be read, so the game is asked again next time."""
    key, tags = game[0], game[1]
    marks = {tag: late_reading(source, tag) for tag in tags}
    if not all(marks.values()):
        return None
    said = research_page.summaries(source, list(tags), dict)
    figures = progress(source, [game], {tag: _progress_told({**said.get(tag, {}), **marks[tag]}) for tag in tags})[key]
    return [key, *(figures[field] for field in fields)]


def late_snapshot(source: pathlib.Path, snapshot: dict | None = None, command: str = "--late-marks") -> dict:
    """A command's snapshot (`LATE_KINDS`) brought up to the ledger: the
    games it held, and every finished game at Lv 4 to Lv 8 no summary of
    which was written with every reader in place."""
    from concurrent.futures import ProcessPoolExecutor

    snapshot = snapshot or {}
    fields, complete_in = LATE_KINDS[command]
    held = {str(game[0]): game for game in snapshot.get("games") or [] if snapshot.get("fields") == list(fields)}
    games = [game[:4] for game in finished_games(ranks.results(source) or []) if game[0] not in held]
    tags = sorted({tag for game in games for tag in game[1]})
    complete = research_page.summaries(source, tags, complete_in)
    games = [game for game in games if not all(complete.get(tag) for tag in game[1])]
    with ProcessPoolExecutor(8) as readers:
        for found in readers.map(late_figures, [source] * len(games), games, [fields] * len(games)):
            if found:
                held[found[0]] = found
    return {
        "about": "Finished games against Lv 4 to Lv 8 AI on the run ledger that were played before the run "
        "summaries carried these figures: a game is its key, then `fields` in order, -1 where the game has none. "
        "Read off the game's event logs by the readers of `tools/civ6_ladder.py`; what each field says is in "
        f"`beta/civs_page.py`, `progress`. Filled by `beta/civs_page.py {command}`; read by Civ Analytics and "
        "Unreviewed Gen AI Charts.",
        "taken": datetime.datetime.now(datetime.timezone.utc).date().isoformat(),
        "fields": list(fields),
        "games": [held[key] for key in sorted(held)],
    }


def _earliest(held: dict[str, int] | None, seen, steps: tuple[str, ...]) -> dict[str, int]:
    """A wonder's turns (`civ6_ladder.diplo_wonder_marks`) merged over a
    game's runs: each step the earliest positive turn any run read, 0 for a
    step no run saw."""
    held = held or dict.fromkeys(steps, 0)
    seen = seen if isinstance(seen, dict) else {}
    for step in steps:
        turn = _count(seen.get(step))
        if turn > 0 and (held[step] == 0 or turn < held[step]):
            held[step] = turn
    return held


#: The units a capital builds that are not soldiers (`settlers_for_army`).
CIVILIANS = frozenset({"UNIT_SETTLER", "UNIT_BUILDER", "UNIT_TRADER", "UNIT_SCOUT", "UNIT_MISSIONARY",
                       "UNIT_APOSTLE", "UNIT_INQUISITOR", "UNIT_GURU", "UNIT_NATURALIST", "UNIT_ARCHAEOLOGIST"})


def settlers_for_army(builds: list[str] | None) -> int:
    """The Settlers the capital dropped unfinished for a soldier or Walls: a
    Settler step marked dropped (`research_page.DROPPED`) whose next step
    the capital finished is a unit that is not a civilian (`CIVILIANS`) or
    `BUILDING_WALLS`, over the steps on record (`civ6_ladder`'s
    `BUILD_ORDER_LIMIT`, ten: about the first thirty turns at Deity). -1
    when no opening is on record.

    ⭐ WHY (2026-12-08). A dropped Settler held the next city up a median
    six turns (257 drops in 207 live Deity six-player games of 2026-12-04..
    08, the next Settler finished a median 6 turns after the drop, quartiles
    5 and 9), and seven in ten of those drops were for a Slinger, a Warrior,
    an Archer or Walls. Over the whole Deity record as published on
    2026-12-09 (2,102 games, every one read), two drops or more left a
    seat about half a city fewer at turn 50 (Science 4.0 with none against
    3.4, Culture 3.7 against 2.7), but only the Science seat with the
    Diplomatic victory on won less for it: 21% with none (102 games), 17%
    with one (242), 11% with two or more (71). The Religious and Domination
    seats won as often either way. A first look at 207 games of
    2026-12-04..08 had read 30% against 15%; the whole record keeps the
    gap on the Science seat alone, and smaller."""
    if not builds:
        return -1
    dropped = research_page.DROPPED
    count = 0
    for at, item in enumerate(builds):
        if item != "UNIT_SETTLER" + dropped:
            continue
        done = next((later for later in builds[at + 1:] if not later.endswith(dropped)), None)
        if done == "BUILDING_WALLS" or (done and done.startswith("UNIT_") and done not in CIVILIANS):
            count += 1
    return count


def _held_openings(source: pathlib.Path) -> dict[str, list[str]]:
    """The snapshot of the Deity openings read off their logs
    (`research_page.BUILD_ORDERS`), each game's build order under its key;
    none when it cannot be read."""
    try:
        return research_page.held_openings(json.loads((source / research_page.BUILD_ORDERS).read_text(encoding="utf-8")))
    except (OSError, ValueError, KeyError, TypeError, AttributeError, IndexError):
        return {}


# --- The turn a game was first invaded ---------------------------------------


def merged_invasion(readings: list[dict | None]) -> dict | None:
    """A game's first invasion from its runs' readings
    (`civ6_ladder.invasion_reading`), the game's first run leading: the
    earliest turn any run saw another civ invade us, or `None` for the turn
    when none did, through the last turn any run covers. `None` when the
    first run has no reading: the game's opening turns are in no log."""
    if not readings or not readings[0]:
        return None
    turns = [r["turn"] for r in readings if r and type(r.get("turn")) is int]
    through = [r["through"] for r in readings if r and type(r.get("through")) is int]
    return {"turn": min(turns) if turns else None, "through": max(through) if through else None}


def held_invasions(snapshot: dict) -> dict[str, int]:
    """The snapshot's games, each under its key with the turn it was first
    invaded, 0 for a game no civ invaded."""
    return {str(key): int(turn) for key, turn, _through in snapshot.get("games") or []}


#: The day after the reading of a first invasion was put right (#6196,
#: 2026-12-01): until then an Apostle striking our Missionary was one. A turn
#: in a summary finished before this day is not taken; the snapshot has it.
INVASION_READING_SINCE = "2026-12-02"


def invasion_summary(summary: dict) -> tuple[bool, dict | None]:
    """Whether a run's summary says when it was first invaded, and what it says."""
    said = summary.get("first_invasion")
    if said and said.get("turn") is not None and (summary.get("finished_utc") or "") < INVASION_READING_SINCE:
        return False, None
    return "first_invasion" in summary, said


def summary_invasions(source: pathlib.Path, games: list[tuple]) -> dict[str, int]:
    """Each game's first invasion off its runs' summaries on the ledger
    branch, 0 for a game no civ invaded, for a game whose every run's summary
    carries `first_invasion` (a run from 2026-11-24 on; an invasion, from
    `INVASION_READING_SINCE` on)."""
    tags = sorted({tag for game in games for tag in game[1]})
    read = research_page.summaries(source, tags, invasion_summary)
    out = {}
    for key, game_tags, *_ in games:
        if all(read.get(tag, (False, None))[0] for tag in game_tags):
            found = merged_invasion([read[tag][1] for tag in game_tags])
            if found:
                out[key] = found["turn"] or 0
    return out


#: The lines of a run's log `invasion_reading` reads: the seat, the land
#: (`tiles`), the boards that name the rivals, and the fights.
INVASION_READ = ('"kind": "seat"', '"kind": "tiles"', '"kind": "state"', '"kind": "combat"')


def read_invasion(source: pathlib.Path, tags: list[str]) -> dict | None:
    """A game's first invasion off its runs' event logs."""
    sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent.parent / "tools"))
    import civ6_ladder

    readings = []
    for tag in tags:
        events = research_page.run_events(source, tag, INVASION_READ)
        try:
            readings.append(civ6_ladder.invasion_reading(events))
        finally:
            events.close()
    return merged_invasion(readings)


def invasions_snapshot(source: pathlib.Path, snapshot: dict | None = None) -> dict:
    """The snapshot of first invasions brought up to the ledger: the games it
    held, and every finished game at Lv 4 to Lv 8 it did not, read off the
    game's event logs, as `marks_snapshot` brings up the cities and faith. A
    game is its key, the turn another civ first invaded it (0 for none) and
    the last turn its logs cover."""
    from concurrent.futures import ThreadPoolExecutor

    snapshot = snapshot or {}
    held = {str(game[0]): list(game) for game in snapshot.get("games") or []}
    games = [game[:4] for game in finished_games(ranks.results(source) or []) if game[0] not in held]
    carried = summary_invasions(source, games)
    games = [game for game in games if game[0] not in carried]
    with ThreadPoolExecutor(4) as readers:
        read = list(readers.map(lambda game: read_invasion(source, game[1]), games))
    for (key, *_), found in zip(games, read):
        if found:
            held[key] = [key, found["turn"] or 0, found["through"]]
    return {
        "about": "Each finished game against Lv 4 to Lv 8 AI on the run ledger: its key, the turn another "
        "civilization first invaded CIVVIS (0 when none did), and the last turn its logs cover. An invasion is a "
        "major civ's attack on one of our cities or districts, or on one of our units where it or its attacker "
        "stood on our land; a fight between two religious units is not one. Read off the game's event logs by "
        "`civ6_ladder.invasion_reading`; a game whose run summaries say it (`summary_invasions`) is not here. Filled by `beta/civs_page.py --invasions`; read by Civ "
        "Analytics.",
        "taken": datetime.datetime.now(datetime.timezone.utc).date().isoformat(),
        "games": [held[key] for key in sorted(held)],
    }


# --- A game's policy cards and techs --------------------------------------


#: The cards and techs whose names in the game are not their type's words
#: (`POLICY_FIVE_YEAR_PLAN` is Five-Year Plan, `POLICY_FEED_THE_TROOPS` Hard
#: Tack): read off the game's own text (`Text/en_US/*.xml`, `LOC_<TYPE>_NAME`).
#: The others are their type's words, as `belief_name` writes a belief's.
TYPE_NAMES = {
    "POLICY_AUTOCRACY": "Autocratic Legacy",
    "POLICY_CLASSICAL_REPUBLIC": "Republican Legacy",
    "POLICY_COMMUNISM": "Communist Legacy",
    "POLICY_CORVEE": "Corvée",
    "POLICY_DEFENSE_OF_MOTHERLAND": "Defense of the Motherland",
    "POLICY_DEMOCRACY": "Democratic Legacy",
    "POLICY_FASCISM": "Fascist Legacy",
    "POLICY_FEED_THE_TROOPS": "Hard Tack",
    "POLICY_FINEST_HOUR": "Their Finest Hour",
    "POLICY_FIVE_YEAR_PLAN": "Five-Year Plan",
    "POLICY_FREE_ENQUIRY": "Free Inquiry",
    "POLICY_FUTURE_COUNTER_CULTURE": "Space Tourism",
    "POLICY_FUTURE_COUNTER_DIPLOMATIC": "Rabblerousing",
    "POLICY_FUTURE_COUNTER_DOMINATION": "Global Coalition",
    "POLICY_FUTURE_COUNTER_SCIENCE": "Non-State Actors",
    "POLICY_FUTURE_VICTORY_CULTURE": "Hallyu",
    "POLICY_FUTURE_VICTORY_DIPLOMATIC": "Diplomatic Capital",
    "POLICY_FUTURE_VICTORY_DOMINATION": "Integrated Attack Logistics",
    "POLICY_FUTURE_VICTORY_SCIENCE": "Aerospace Contractors",
    "POLICY_GALLIPOLLI": "Gallipoli",
    "POLICY_GRANDE_ARMEE": "Grande Armée",
    "POLICY_LAISSEZ_FAIRE": "Laissez-Faire",
    "POLICY_LEVEE_EN_MASSE": "Levée en Masse",
    "POLICY_MERCHANT_REPUBLIC": "Mercantile Legacy",
    "POLICY_MILITARY_INDUSTRIAL_COMPLEX": "Military-Industrial Complex",
    "POLICY_MILITARY_MATERIEL": "War Materiel",
    "POLICY_MONARCHY": "Monarchic Legacy",
    "POLICY_OLIGARCHY": "Oligarchic Legacy",
    "POLICY_SEAFOOD_PRESERVATION": "Prawn Peddling",
    "POLICY_THEOCRACY": "Theocratic Legacy",
    "POLICY_TO_ARMS": "To Arms!",
    "POLICY_TRANS_AUSTRALIAN_RAILWAY": "Trans-Australian Railway",
    "POLICY_UNDERCLASS": "Urban Underclass",
    "TECH_ADVANCED_AI": "Advanced AI",
}


def type_name(kind: str) -> str:
    """A card or a tech as the game names it: `POLICY_GOD_KING` is God King,
    `TECH_THE_WHEEL` The Wheel."""
    if kind in TYPE_NAMES:
        return TYPE_NAMES[kind]
    words = kind.split("_", 1)[-1].lower().split("_")
    return " ".join(w if i and w in SMALL_WORDS else w.capitalize() for i, w in enumerate(words))


#: The snapshot of the cards and techs, and the one line of a run's log
#: `policy_tech_reading` reads: the boards.
POLICY_TECH = pathlib.Path("data/research/policy_tech.json")
POLICY_TECH_READ = ('"kind": "state"',)


def merged_policy_tech(readings: list[dict | None]) -> dict | None:
    """A game's cards and techs from its runs' readings
    (`civ6_ladder.policy_tech_reading`): a tech at the first turn any run
    had it, a card's turns the runs' together, the boards' first and last
    turns over every run. A run reloaded from a save plays a few turns over
    again; a turn counted twice is counted once. `None` when no run has a
    reading; `policies` is `None` when no run's boards carried the slots, and
    `offers` when some run's never said which cards were on offer; a reading
    from before they were read has no `offers`, and then neither has the game."""
    readings = [r for r in readings if isinstance(r, dict) and type(r.get("first")) is int]
    if not readings:
        return None
    techs: dict[str, int] = {}
    for reading in readings:
        for tech, turn in (reading.get("techs") or {}).items():
            if type(turn) is int and (tech not in techs or turn < techs[tech]):
                techs[tech] = turn

    def joined(held: list[dict]) -> dict[str, list]:
        turns: dict[str, list] = {}
        for cards in held:
            for card, runs in cards.items():
                turns.setdefault(card, []).extend([a, b] for a, b in runs)
        out = {}
        for card in sorted(turns):
            runs: list = []
            for a, b in sorted(turns[card]):
                if runs and a <= runs[-1][1] + 1:
                    runs[-1][1] = max(runs[-1][1], b)
                else:
                    runs.append([a, b])
            out[card] = runs
        return out

    slotted = [reading["policies"] for reading in readings if isinstance(reading.get("policies"), dict)]
    offers = [reading["offers"] for reading in readings if "offers" in reading]
    policies = joined(slotted) if slotted else None
    game = {
        "first": min(r["first"] for r in readings),
        "last": max(r["last"] for r in readings),
        "techs": techs,
        "policies": policies,
    }
    # A run that does not say leaves turns no one can answer for.
    if len(offers) == len(readings):
        game["offers"] = None if None in offers else joined(offers)
    return game


def unoffered(game: dict) -> bool:
    """Whether a game's logs are still to be read for the cards on offer:
    its reading, a summary's from before 2026-12-23, says nothing of them."""
    return game["policies"] is not None and "offers" not in game


def held_policy_tech(snapshot: dict) -> dict[str, dict]:
    """The snapshot's games, each under its key as `merged_policy_tech`
    gives it."""
    techs, cards = snapshot.get("techs") or [], snapshot.get("cards") or []
    out = {}

    def named(runs: list | None) -> dict[str, list] | None:
        if runs is None:
            return None
        grouped: dict[str, list] = {}
        for place, a, b in sorted(runs, key=lambda run: (cards[run[0]], run[1])):
            grouped.setdefault(cards[place], []).append([a, b])
        return grouped

    for key, first, last, turns, runs, *offers in snapshot.get("games") or []:
        out[str(key)] = {
            "first": first,
            "last": last,
            "techs": {techs[i]: turn for i, turn in enumerate(turns) if turn and i < len(techs)},
            "policies": named(runs),
            **({"offers": named(offers[0])} if offers else {}),
        }
    return out


def summary_policy_tech(source: pathlib.Path, games: list[tuple]) -> dict[str, dict]:
    """Each game's cards and techs off its runs' summaries on the ledger
    branch, for a game whose every run's summary carries
    `policy_tech_marks` (a run from 2026-12-03 on)."""
    tags = sorted({tag for _, game_tags, *_ in games for tag in game_tags})
    read = research_page.summaries(source, tags, lambda summary: ("policy_tech_marks" in summary, summary.get("policy_tech_marks")))
    out = {}
    for key, game_tags, *_ in games:
        if all(read.get(tag, (False, None))[0] for tag in game_tags):
            found = merged_policy_tech([read[tag][1] for tag in game_tags])
            if found:
                out[key] = found
    return out


def read_policy_tech(source: pathlib.Path, tags: list[str]) -> dict | None:
    """A game's cards and techs off its runs' event logs."""
    sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent.parent / "tools"))
    import civ6_ladder

    readings = []
    for tag in tags:
        events = research_page.run_events(source, tag, POLICY_TECH_READ)
        try:
            readings.append(civ6_ladder.policy_tech_reading(events))
        finally:
            events.close()
    return merged_policy_tech(readings)


def _read_policy_tech_job(job: tuple[str, list[str]]) -> dict | None:
    """`read_policy_tech` for a worker process: `(source, tags)`."""
    return read_policy_tech(pathlib.Path(job[0]), job[1])


def read_policy_techs(source: pathlib.Path, games: list[tuple]) -> dict[str, dict]:
    """The cards and techs of `games` read off their logs, each under its
    game's key; a game in no log is not in the answer. A log is read whole,
    every board parsed, so the games are shared among worker processes
    (threads would take turns at the one interpreter)."""
    if not games:
        return {}
    import os
    from concurrent.futures import ProcessPoolExecutor

    jobs = [(str(source), list(game[1])) for game in games]
    with ProcessPoolExecutor(max(1, min(8, os.cpu_count() or 1, len(jobs)))) as readers:
        read = list(readers.map(_read_policy_tech_job, jobs, chunksize=4))
    return {game[0]: found for game, found in zip(games, read) if found}


def policy_tech_snapshot(found: dict[str, dict], snapshot: dict | None = None) -> dict:
    """The snapshot of the cards and techs: the games it held and the games
    in `found` (key -> `merged_policy_tech`), a line a game. A line is the
    game's key, its boards' first and last turns, the turn of each tech in
    `techs` (0 for one it never had), each card's turns, `[card, from,
    to]` with the card a place in `cards`, or `null` when its boards never
    carried the slots, and the same of the turns each card was on offer (not
    there in a game read before 2026-12-23 and not since). A name keeps its
    place, so a refresh's diff is the
    games it added."""
    snapshot = snapshot or {}
    techs, cards = list(snapshot.get("techs") or []), list(snapshot.get("cards") or [])
    games = {str(game[0]): game for game in snapshot.get("games") or []}
    for key, game in found.items():
        for tech in sorted(game["techs"]):
            if tech not in techs:
                techs.append(tech)
        for card in [*(game["policies"] or {}), *(game.get("offers") or {})]:
            if card not in cards:
                cards.append(card)
        turns = [game["techs"].get(tech, 0) for tech in techs]
        while turns and not turns[-1]:
            turns.pop()

        def placed(held: dict | None) -> list | None:
            return None if held is None else sorted([cards.index(card), a, b] for card, runs in held.items() for a, b in runs)

        games[key] = [key, game["first"], game["last"], turns, placed(game["policies"]), *([placed(game["offers"])] if "offers" in game else [])]
    return {
        "about": "Each finished game against Lv 4 to Lv 8 AI on the run ledger: its key, the turns of its first and last "
        "boards, the turn each tech in `techs` was first ours (0 for never) and the policy cards in our slots, "
        "[card, from turn, to turn] with the card a place in `cards` (null when the boards never carried the slots), "
        "and the same of the cards on offer to us (null when they never said; not there when it has not been read). "
        "Read off the game's event logs by `civ6_ladder.policy_tech_reading`; a game whose run summaries carry "
        "`policy_tech_marks` is not here. Filled by `beta/civs_page.py --policy-tech`; read by Civ Analytics.",
        "taken": datetime.datetime.now(datetime.timezone.utc).date().isoformat(),
        "techs": techs,
        "cards": cards,
        "games": [games[key] for key in sorted(games)],
    }


def against(source: pathlib.Path, rows: list[dict]) -> tuple[list[tuple], dict[str, set]]:
    """`finished_games` with those against one AI mod that `elo_page.MODS`
    rates, and the mods each game faced: none against Civilization VI's own
    AI. A game against several, or against one not rated, is not in it."""
    # `finished_games` leaves out a game whose ledger row names a mod.
    games = finished_games([{key: value for key, value in row.items() if key != "rival_mods"} for row in rows])
    tagged = {ranks.game_key(row): row["rival_mods"] for row in rows if row.get("rival_mods")}
    told = research_page.summaries(source, sorted({tag for game in games for tag in game[1]}), lambda summary: tuple(summary.get("rival_mods") or ()))
    faced = {key: {*tagged.get(key, ()), *(mod for tag in tags for mod in told.get(tag) or ())} for key, tags, *_ in games}
    return [game for game in games if not faced[game[0]] or (len(faced[game[0]]) == 1 and faced[game[0]] <= {*elo_page.MODS})], faced


def policy_tech_refresh(source: pathlib.Path, snapshot: dict | None = None) -> dict:
    """The snapshot brought up to the ledger: every finished game at Lv 4 to
    Lv 8 it does not hold, or holds without the cards on offer, read off its
    event logs, unless its runs' summaries carry their reading. A game
    against AI mods the ELO Rankings do not rate is on no table, and its log
    is not read."""
    held = {str(game[0]) for game in (snapshot or {}).get("games") or [] if game[4] is None or len(game) > 5}
    rows = ranks.results(source) or []
    games, faced = against(source, rows)
    games = [game[:4] for game in games if game[0] not in held]
    carried = {key for key, game in summary_policy_tech(source, games).items() if not unoffered(game)}
    games = [game for game in games if game[0] not in carried]
    return policy_tech_snapshot(read_policy_techs(source, games), snapshot)


def written_policy_tech(data: dict) -> str:
    """The snapshot as its file holds it: a line per game."""
    head = {key: value for key, value in data.items() if key != "games"}
    lines = [json.dumps(game, separators=(",", ":")) for game in data["games"]]
    return json.dumps(head, indent=1, ensure_ascii=False)[:-2] + ',\n "games": [\n' + ",\n".join(lines) + "\n ]\n}\n"


#: The span of turns a column of the chart of cards counts, and how many:
#: 25 spans of ten turns make a game of 250 at Online speed, the last one
#: holding the turns past it.
CARD_SPAN = 10
CARD_SPANS = 25
#: A card is listed when this many games of the ones picked had it slotted.
CARD_GAMES = 5
#: The most games a publish reads off their logs, newest first: the games
#: played since the snapshot was filled by a harness whose summaries do not
#: yet carry `policy_tech_marks`. A log is read whole, two to three seconds
#: of one core a game.
POLICY_TECH_READ_AT_PUBLISH = 40
#: The windows of days the page offers, the newest game's day counting as the
#: first: `None` is every day.
WINDOWS = {"7": 7, "30": 30, "all": None}
#: The sets of victories allowed the page offers, named as `rate_table` names
#: them: every game, every victory, the Diplomatic off, and the Religious off
#: as well. Never the last two as one: of the Deity games to 2026-12-22 the
#: first of them won 36 of 318 and the second 5 of 308.
SWITCHES = ("any", "on", "off", "religion_off")
#: Where each tech stands in the tree: `data/techs.json`, by cost.
TECHS_DATA = pathlib.Path("data/techs.json")


def tree_places(source: pathlib.Path) -> dict[str, float]:
    """Each tech's place in the tree when the techs are taken cheapest first,
    from 1: techs of one cost share the middle of their places (the three
    25-science techs are each 2). `{}` when the tree cannot be read."""
    try:
        tree = json.loads((source / TECHS_DATA).read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return {}
    costs = sorted((float(row["cost"]), "TECH_" + name.upper()) for name, row in tree.items() if isinstance(row, dict) and "cost" in row)
    out, at = {}, 0
    while at < len(costs):
        end = at
        while end < len(costs) and costs[end][0] == costs[at][0]:
            end += 1
        for _, tech in costs[at:end]:
            out[tech] = (at + 1 + end) / 2
        at = end
    return out


def _quartiles(values: list[float]) -> list[float]:
    """The 25th, 50th and 75th percentiles, each the middle of its two
    neighbours where it falls between them."""
    values = sorted(values)

    def at(q: float) -> float:
        x = q * (len(values) - 1)
        lo = int(x)
        return values[lo] + (values[min(lo + 1, len(values) - 1)] - values[lo]) * (x - lo)

    return [round(at(q), 1) for q in (0.25, 0.5, 0.75)]


def _num(x: float) -> float | int:
    """A figure as the page prints it: a whole number without its `.0`."""
    return int(x) if float(x).is_integer() else x


#: The games one is fairly read against.
cohort = research_page.cohort


def _par(tally: list[int]) -> float:
    return tally[1] / tally[0]


def card_table(games: list[dict], cards: list[str]) -> dict:
    """The chart of cards over `games` (each `{"won", "first", "last",
    "policies"}`): per span of `CARD_SPAN` turns, the games still being
    played in it and CIVVIS's wins among them (`base`, `[games, wins, ...]`
    span by span), and per card slotted in at least `CARD_GAMES` games, its
    place in `cards`, the games that ever slotted it and the wins among them,
    the first span it was in play in, then from that span on the games it
    was in play in during each span and the wins among them, the spans after
    its last left out. `pars` has a row for each of those: from the same span
    on, the card's par in thousandths, the win rate its games would have had
    if each had won as often as the games of its `cohort` that were offered
    the card in that span (`offers`)."""
    base = [0] * (2 * CARD_SPANS)
    able: dict[tuple, list[int]] = {}
    tallies: dict[str, list[int]] = {}
    expected: dict[str, list[float]] = {}
    wins = 0
    def span(turn: int) -> int:
        return min(CARD_SPANS - 1, max(0, (turn - 1) // CARD_SPAN))


    def spans_of(runs: list) -> set[int]:
        return {s for a, b in runs for s in range(span(a), span(b) + 1)}

    for game in games:
        won = int(game["won"])
        wins += won
        for s in range(span(game["first"]), span(game["last"]) + 1):
            base[2 * s] += 1
            base[2 * s + 1] += won
        for card in {**game["offers"], **game["policies"]}:
            for s in spans_of([*game["offers"].get(card, []), *game["policies"].get(card, [])]):
                tally = able.setdefault((card, s, game.get("cohort")), [0, 0])
                tally[0] += 1
                tally[1] += won
    for game in games:
        won = int(game["won"])
        for card, runs in game["policies"].items():
            spans = spans_of(runs)
            tally = tallies.setdefault(card, [0, 0] + [0] * (2 * CARD_SPANS))
            tally[0] += 1
            tally[1] += won
            pars = expected.setdefault(card, [0.0] * CARD_SPANS)
            for s in spans:
                tally[2 + 2 * s] += 1
                tally[3 + 2 * s] += won
                pars[s] += _par(able[card, s, game.get("cohort")])
    rows = []
    for card, tally in tallies.items():
        if tally[0] < CARD_GAMES:
            continue
        while len(tally) > 2 and not tally[-2]:
            del tally[-2:]
        start = 0
        while 2 + 2 * start < len(tally) and not tally[2 + 2 * start]:
            start += 1
        held = tally[2 + 2 * start:]
        pars = [round(1000 * expected[card][start + i] / g) if g else 0 for i, g in enumerate(held[::2])]
        rows.append(([cards.index(card), tally[0], tally[1], start, *held], pars))
    rows.sort(key=lambda item: (-item[0][2] / item[0][1], -item[0][1], item[0][0]))
    return {"games": len(games), "wins": wins, "base": base, "rows": [row for row, _ in rows], "pars": [pars for _, pars in rows]}


def tech_table(games: list[dict], techs: list[str]) -> dict:
    """The ranking of techs over `games` (each `{"won", "techs"}`), the
    techs in the order they were really ours, a row a tech any game had:
    its place in `techs`, the games that had it and CIVVIS's wins among
    them; the middle turn it was ours, and the 25th, 50th and 75th
    percentile of its place in the game's order (first is 1, techs of one
    turn sharing the middle of their places), to the half; how often it
    came before another tech that game also had, in thousandths (a tie a
    half); the games that took it at its middle place or sooner, the wins
    among them, the games that took it later and the wins among those; and the
    par of the first and of the second in thousandths, a game's being the win
    rate of the games of its `cohort` that had the tech and had, like it,
    been invaded (`invaded`) by the tech's middle turn or not. Its place
    in the tree is the same in every table, so the record holds it once
    (`tree_places`).

    ⭐ WHY BY PLACE, AND WHY THE INVASION (2026-12-23). Split by the turn,
    of the 1,837 Deity games 19 of the 22 techs from Apprenticeship to
    Ballistics read as better early: a game that is fast has every tech at an
    early turn. By place, Iron Working read -6.4 (+-2.7), and 55% of the games
    that took it early had been invaded by its middle turn against 9% of the
    rest: a rival's attack brings the military techs forward and loses games.
    With both held, 5 of 65 techs pass their margins, three of them by luck."""
    turns: dict[str, list[int]] = {}
    places: dict[str, list[float]] = {}
    before: dict[str, list[float]] = {}
    taken: dict[str, list[tuple[float, dict]]] = {}
    for game in games:
        held = sorted(game["techs"].items(), key=lambda item: item[1])
        n = len(held)
        at = 0
        while at < n:
            end = at
            while end < n and held[end][1] == held[at][1]:
                end += 1
            for tech, turn in held[at:end]:
                turns.setdefault(tech, []).append(turn)
                places.setdefault(tech, []).append((at + 1 + end) / 2)
                if n > 1:
                    # Later ones, and half of the same turn's others.
                    tally = before.setdefault(tech, [0.0, 0])
                    tally[0] += (n - end) + 0.5 * (end - at - 1)
                    tally[1] += n - 1
                taken.setdefault(tech, []).append(((at + 1 + end) / 2, game))
            at = end
    rows = []
    for tech, seen in turns.items():
        t50 = _quartiles(seen)[1]
        o25, o50, o75 = (round(2 * o) / 2 for o in _quartiles(places[tech]))
        b = before.get(tech, [0.0, 0])

        def alike(game: dict) -> tuple:
            invaded = game.get("invaded")
            return game.get("cohort"), None if invaded is None else 0 < invaded <= t50

        peers: dict[tuple, list[int]] = {}
        for _, game in taken[tech]:
            tally = peers.setdefault(alike(game), [0, 0])
            tally[0] += 1
            tally[1] += int(game["won"])
        early, late = (
            [(int(game["won"]), _par(peers[alike(game)])) for place, game in taken[tech] if (place <= o50) == sooner]
            for sooner in (True, False))
        rows.append([
            techs.index(tech), len(seen), sum(int(game["won"]) for _, game in taken[tech]),
            round(t50), _num(o25), _num(o50), _num(o75),
            round(1000 * b[0] / b[1]) if b[1] else 500,
            len(early), sum(won for won, _ in early), len(late), sum(won for won, _ in late),
            *(round(1000 * sum(par for _, par in side) / len(side)) if side else 0 for side in (early, late)),
        ])
    rows.sort(key=lambda row: (row[5], row[3], row[0]))
    return {"games": len(games), "wins": sum(int(g["won"]) for g in games), "rows": rows}


def policy_tech(source: pathlib.Path, rows: list[dict], held: dict[str, dict], invaded: dict[str, int] | None = None) -> dict | None:
    """The charts of cards and techs, for each level, set of victories
    allowed (`SWITCHES`) and window of days the page offers, under
    `<level>/<switch>/<days>`; a key whose games are a key's before it reads
    that key (`"same": key`). `None` when no game has a reading.
    `held` and `invaded` (`held_invasions`) are the snapshots, the summaries
    answering for the games they do not hold. The games against one mod that
    `elo_page.MODS` rates have tables of their own, `mods/<level>/...`; one
    against any other is on no table."""
    games, faced = against(source, rows)
    if not games:
        return None
    invaded = invaded or {}
    invaded = {**summary_invasions(source, [game for game in games if game[0] not in invaded]), **invaded}
    tags_needed = sorted({tag for game in games for tag in game[1]})
    meta = research_page.summaries(
        source,
        tags_needed,
        lambda summary: (research_page.diplomatic(summary), research_page.rate_table(summary), research_page.aimed(summary)),
    )
    switched = {tag: on for tag, (on, *_) in meta.items() if on is not None}
    known = {**summary_policy_tech(source, [game for game in games if game[0] not in held]), **held}
    # Their summaries and the snapshot say it for the games against AI mods.
    unread = sorted((game for game in games if not faced[game[0]] and game[3] and (game[0] not in known or unoffered(known[game[0]]))),
                    key=lambda game: game[3], reverse=True)
    if unread:
        if len(unread) > POLICY_TECH_READ_AT_PUBLISH:
            print(
                f"civs_page: {len(unread)} games' policy cards and techs neither in the snapshot nor whole in a summary; "
                f"reading the newest {POLICY_TECH_READ_AT_PUBLISH} off their logs (refresh with --policy-tech)",
                file=sys.stderr,
            )
        known.update(read_policy_techs(source, unread[:POLICY_TECH_READ_AT_PUBLISH]))
    tree = tree_places(source)
    by_level: dict[str, list[dict]] = {}
    finished: dict[str, int] = {}
    for key, tags, won, day, level in games:
        if not faced[key]:
            finished[str(level)] = finished.get(str(level), 0) + 1
        found = known.get(key)
        if not found or not day:
            continue
        on = next((switched[tag] for tag in tags if tag in switched), None)
        table, aim = (next((meta[tag][at] for tag in tags if tag in meta and meta[tag][at]), None) for at in (1, 2))
        by_level.setdefault(f"mods/{level}" if faced[key] else str(level), []).append({"won": won, "day": day, "rules": "religion_off" if table == "religion_off" else {True: "on", False: "off"}.get(on), "cohort": cohort(table, day, aim), "invaded": invaded.get(key), **found})
    if not by_level:
        return None
    techs = sorted({tech for level in by_level.values() for game in level for tech in game["techs"]}, key=lambda t: (tree.get(t, 999), t))
    cards = sorted({card for level in by_level.values() for game in level for card in game["policies"] or {}})
    tables: dict[str, dict] = {}
    seen: dict[tuple, str] = {}
    for level, kept in sorted(by_level.items()):
        newest = max(datetime.date.fromisoformat(game["day"]) for game in kept)
        for switch in SWITCHES:
            for window, length in WINDOWS.items():
                picked = [
                    game for game in kept
                    if switch in ("any", game["rules"])
                    and (length is None or (newest - datetime.date.fromisoformat(game["day"])).days < length)
                ]
                key = f"{level}/{switch}/{window}"
                ids = tuple(id(game) for game in picked)
                if ids in seen:
                    tables[key] = {"same": seen[ids]}
                    continue
                seen[ids] = key
                carded = [game for game in picked if game["policies"] is not None and game.get("offers") is not None]
                tables[key] = {
                    "from": min((game["day"] for game in picked), default=None),
                    "to": max((game["day"] for game in picked), default=None),
                    "cards": card_table(carded, cards),
                    "techs": tech_table(picked, techs),
                }
    slots = {}
    try:
        for name, row in json.loads((source / "data/policies.json").read_text(encoding="utf-8")).items():
            if isinstance(row, dict) and row.get("slot"):
                slots["POLICY_" + name.upper()] = row["slot"]
    except (OSError, ValueError):
        pass
    return {
        "span": CARD_SPAN,
        "spans": CARD_SPANS,
        "cards": [type_name(card) for card in cards],
        "slots": [slots.get(card, "") for card in cards],
        "techs": [type_name(tech) for tech in techs],
        # Each tech's place in the tree, taken cheapest first (0 for a tech
        # not in it), and how many techs the tree holds.
        "tree_places": [_num(tree.get(tech, 0)) for tech in techs],
        "tree": len(tree),
        "finished": finished,
        "tables": tables,
    }


def turn_pars(settled: dict[tuple[int, object], list[int]]) -> dict[int, dict]:
    """The capital's founding turns, 1 through 5, each with its `games` and
    `wins` over every level and its `par`: the win rate those games would have
    had if each had won as often as all the counted games it is fairly read
    against, those at its own level of its own `cohort`. `settled` is games
    and wins per turn and per such group. The levels, the weeks and the
    victories on are not dealt evenly to the turns, and a Prince game is won
    several times as often as a Deity one, so a turn's rate alone says as much
    of which games it was played in as of the turn. `None` with no game.
    `odds` is how often luck alone would put it so far from par
    (`research_page.dealt_odds`)."""
    levels: dict[object, list[int]] = {}
    for (_, level), (games, wins) in settled.items():
        tally = levels.setdefault(level, [0, 0])
        tally[0] += games
        tally[1] += wins
    out = {}
    for turn in CAPITAL_TURNS:
        held = {level: tally for (at, level), tally in settled.items() if at == turn}
        odds = research_page.dealt_odds(held, levels) if held else None
        games = sum(tally[0] for tally in held.values())
        expected = sum(tally[0] * levels[level][1] / levels[level][0] for level, tally in held.items())
        out[turn] = {"games": games, "wins": sum(tally[1] for tally in held.values()), "par": round(expected / games, 4) if games else None,
                     "odds": odds if odds is None else float(f"{odds:.2g}")}
    return out


def game_rows(
    source: pathlib.Path, rows: list[dict], held: dict[str, dict], invaded: dict[str, int] | None = None,
    late: dict[str, dict[str, int]] | None = None,
) -> dict | None:
    """The games the charts of cities and faith count, a row each (`FIELDS`),
    or `None` when none has a reading. `diplo` is 1 for a game played with
    the Diplomatic victory on, 0 off, and 2 when its summary does not say;
    `victories_on` is the table its victories put it in (`rate_table`), a
    place in `research_page.RATE_TABLES` counted from 1 and 0 for none:
    CIVVIS won one Deity game in sixty with the Religious victory off as
    well, and one in eight of those `diplo` calls 0 beside them;
    `day` is days after `first`; a city never founded is 0, and so is a
    pantheon or belief the game never had, the others being places in
    `names` counted from 1. `invaded` is the turn another civ first invaded
    us, 0 when none did, and -1 when no log or summary says (`held` and
    `invaded` are the snapshots, the summaries answering for the games they
    do not hold). After them comes what `progress` read (`PROGRESS`: -1 for
    a figure no summary holds, 0 for no target), the targets being places
    in `targets` counted from 1, and the screened gene a place in `screens`
    counted from 1, 0 for a game no screen dealt an arm. `blocks` are the
    genes the live ladder dealt some games and not others without naming a
    screen (`dealt_blocks`), each with the rows (places in `rows`) it dealt
    on and off. `finished` is the finished games of each
    level, those without a reading among them. `capital_settlement` pools
    recorded capital foundings on turns 1 through 5 across these levels,
    with one observation per finished game whose opening run records
    Online speed, and beside each turn's games and wins its `par`
    (`turn_pars`). No figure of these counts a game against an AI mod. Those
    against one that `elo_page.MODS` rates are in `modded`, `None` with none:
    their own `rows`, a last field `rival_mod` a place in `mods` from 1, the
    `finished` games of each level and the `newest` day of each."""
    # `finished_games` leaves out a game whose ledger row names a mod.
    games = finished_games([{key: value for key, value in row.items() if key != "rival_mods"} for row in rows])
    tagged = {ranks.game_key(row): row["rival_mods"] for row in rows if row.get("rival_mods")}
    if not games:
        return None
    known = {**summary_marks(source, [game[:4] for game in games if game[0] not in held]), **held}
    capital_turns = {}
    for key, found in known.items():
        cities = found.get("cities") or []
        if cities and type(cities[0]) is int and cities[0] in CAPITAL_TURNS:
            capital_turns[key] = cities[0]
    opening_tags = sorted({tags[0] for key, tags, _, day, _ in games if tags and day and key in capital_turns})
    opening_speeds = research_page.limits(source, opening_tags) if opening_tags else {}
    invaded = invaded or {}
    invaded = {**summary_invasions(source, [game for game in games if game[0] not in invaded]), **invaded}
    marks = progress(source, games)
    for key, figures in (late or {}).items():
        if key in marks:
            marks[key].update(figures)
    opened = _held_openings(source)
    ended = endings(rows)
    every_tag = sorted({tag for game in games for tag in game[1]})
    switched = research_page.switches(source, every_tag)
    tables = research_page.summaries(source, every_tag, research_page.rate_table)
    listed = [name for name, _ in research_page.RATE_TABLES]
    names: list[str] = []
    screens: list[str] = []

    def screened(gene) -> int:
        if not gene:
            return 0
        if gene not in screens:
            screens.append(gene)
        return screens.index(gene) + 1

    def place(belief: str | None) -> int:
        if not belief:
            return 0
        name = belief_name(belief)
        if name not in names:
            names.append(name)
        return names.index(name) + 1

    counted: list[tuple] = []
    against_mods: list[tuple] = []
    rated = list(elo_page.MODS)
    finished: dict[str, int] = {}
    finished_modded: dict[str, int] = {}
    settled: dict[tuple[int, tuple], list[int]] = {}
    for key, tags, won, day, level in games:
        reached = marks.get(key) or {}
        # ⭐ Games against AI mods stand apart (2026-12-08). T12 plays our
        # seats against them, some of which hand the AI bonuses past its
        # level's (Deity ++, Late Game AI, the smooth-difficulty mods): from
        # 2026-12-07 they were 21 of the Science seat's 39 six-player Deity
        # games, and pooled as Deity they moved every weekly line. Those the
        # ELO Rankings rate (`elo_page.MODS`) are drawn when a reader asks for
        # them: from 2026-12-13 nearly every live game is one, and the weekly
        # charts had all but stopped (2026-12-24).
        mods = {*reached.get("rival_mods", ()), *tagged.get(key, ())}
        if mods and (len(mods) > 1 or not mods <= {*rated}):
            continue
        # A game from before the summaries carried its opening: the snapshot's.
        if reached.get("settler_army", -1) < 0 and key in opened:
            reached = {**reached, "settler_army": settlers_for_army(opened[key])}
        tallied = finished_modded if mods else finished
        tallied[str(level)] = tallied.get(str(level), 0) + 1
        found = known.get(key)
        if not found or not day:
            continue
        cities = found.get("cities") or []
        table = next((tables[tag] for tag in tags if tables.get(tag)), None)
        turn = capital_turns.get(key)
        opening_speed, opening_max_turns = opening_speeds.get(tags[0], (None, None)) if tags else (None, None)
        if (
            turn is not None
            and not mods
            and opening_speed == "GAMESPEED_ONLINE"
            and (
                opening_max_turns is None
                or (
                    isinstance(opening_max_turns, int)
                    and not isinstance(opening_max_turns, bool)
                    and opening_max_turns >= research_page.TURNS
                )
            )
        ):
            tally = settled.setdefault((turn, (level, *cohort(table, day, reached.get("victory")))), [0, 0])
            tally[0] += 1
            tally[1] += int(won)
        religion = found.get("religion") or {}
        on = next((switched[tag] for tag in tags if tag in switched), None)
        (against_mods if mods else counted).append((day, tags, [
            level,
            2 if on is None else int(on),
            int(won),
            day,
            cities[1] if len(cities) > 1 else 0,
            cities[2] if len(cities) > 2 else 0,
            place(found.get("pantheon")),
            place(religion.get("founder")),
            place(religion.get("follower")),
            _founded(religion.get("turn")),
            invaded.get(key, -1),
            ended.get(key, 0),
            *(screened(reached.get(field)) if field == "screen" else reached.get(field, unread)
              for field, unread in PROGRESS),
            listed.index(table) + 1 if table in listed else 0,
            *(rated.index(mod) + 1 for mod in mods),
        ]))
    if not counted:
        return None
    first = min(item[0] for item in counted)
    start = datetime.date.fromisoformat(first)

    def in_order(told: list[tuple]) -> tuple[list[list], list[dict]]:
        """Their rows by the day each began, and the blocks dealt among them."""
        out, played = [], []
        for day, tags, row in sorted(told, key=lambda item: item[0]):
            row[3] = (datetime.date.fromisoformat(day) - start).days
            out.append(row)
            screen = row[FIELDS.index("screen")]
            played.append((tags, row[FIELDS.index("victory")], screens[screen - 1] if screen > 0 else ""))
        return out, dealt(source, played, out[-1][3] - DEALT_DAYS, [row[3] for row in out]) if out else []

    out, blocks = in_order(counted)
    # One before `first` would have no day to be written as.
    modded, modded_blocks = in_order([told for told in against_mods if told[0] >= first])
    return {
        "fields": FIELDS,
        "first": first,
        "names": names,
        "screens": screens,
        "blocks": blocks,
        "rows": out,
        "finished": finished,
        "capital_settlement": turn_pars(settled),
        "level": OPENING_LEVEL,
        "targets": TARGET_NAMES,
        "modded": {"fields": [*FIELDS, "rival_mod"], "first": first, "names": names, "screens": screens, "blocks": modded_blocks,
                   "rows": modded, "mods": list(elo_page.MODS.values()), "finished": finished_modded,
                   "newest": {str(level): max(row[3] for row in modded if row[0] == level) for level in LEVELS if any(row[0] == level for row in modded)}} if modded else None,
    }


#: ⭐ WHY (2026-12-09): from 2026-12-04 the live host dealt 48 genes
#: (`boosted-bargain-first`, `settler-target-floor`, `solver-plays-the-host`,
#: …) to about half its games and not the rest, in no order, with no screen
#: named: 182 Deity games on and 175 off by 2026-12-09, a screen in all but
#: name that no chart read. Read lane by lane it moved nothing: won -2.5
#: points (-9 to +4), invaded before turn 50 +4 (-4 to +12), cities at turn
#: 50 -0.1 (-0.3 to +0.1). So the rows say which games such a block dealt,
#: and the live screens draw it beside the named ones.
#:
#: How far back a dealt block is looked for, in days before the newest row:
#: the screens chart draws the newest six screens.
DEALT_DAYS = 42
#: The fewest games each arm of a dealt block holds, and the fewest times its
#: games switch arm in the order they began: a gene added to the host's list
#: for good switches once, one dealt at random about as often as it is off.
DEALT_ARM = 20
DEALT_SWITCHES = 10
#: The longest run of games, one after another, a dealt gene stays on or off:
#: at even odds a run of 40 comes once in a trillion, and a gene the host's
#: list held for days before (or after) its deal is read over the deal alone.
DEALT_RUN = 40
#: Neither arm may hold more than this share of a table's or a lane's games,
#: so two tables playing two lists in turn are not read as a block.
DEALT_LEAN = 0.8
_STAMP = re.compile(r"\d{8}T\d{6}Z")


def _dealt_stretch(steps: list[int], games: int) -> tuple[int, int] | None:
    """The newest stretch of a gene's games, `(first, last)` places in the
    order they began, over which it was dealt: on and off in runs none
    longer than `DEALT_RUN`, each arm `DEALT_ARM` games or more, switching
    `DEALT_SWITCHES` times or more and at least a third as often as the
    smaller arm holds games. `steps` are the places it was on; `None` when
    no stretch was dealt."""
    runs, start = [], steps[0]
    if start > 0:
        runs.append((0, 0, start))
    for before, step in zip(steps, steps[1:] + [games + 1]):
        if step != before + 1:
            runs.append((1, start, before - start + 1))
            gap = min(step, games) - before - 1
            if gap > 0:
                runs.append((0, before + 1, gap))
            start = step
    last = len(runs) - 1
    while last >= 0 and runs[last][2] > DEALT_RUN:
        last -= 1
    first = last
    while first > 0 and runs[first - 1][2] <= DEALT_RUN:
        first -= 1
    if last < 0:
        return None
    on = sum(length for value, _, length in runs[first:last + 1] if value)
    off = sum(length for value, _, length in runs[first:last + 1] if not value)
    if on < DEALT_ARM or off < DEALT_ARM or last - first < max(DEALT_SWITCHES, min(on, off) // 3):
        return None
    return runs[first][1], runs[last][1] + runs[last][2] - 1


def dealt_blocks(played: list[tuple]) -> list[dict]:
    """The genes the live ladder dealt some games and not others, at random,
    without naming a screen: `played` is a game each, `(began, table, lane,
    forced, screen)`, `forced` the genes its first run was forced to play (an
    empty one is a game nobody recorded) and `screen` the gene a live screen
    dealt it an arm of, if any. In the order the games began, each gene
    is read over the stretch it was dealt (`_dealt_stretch`). Genes dealt
    the very same games over the stretch both were dealt, nine tenths of
    each, are one block, named for the first of them and counting the rest,
    and read over that shared stretch. A block one table or lane holds
    nearly all of one arm of (`DEALT_LEAN`) is two lists in turn, not a
    deal, and a gene a screen named in any game of its stretch is that
    screen's. Each block
    reads its genes and the games, places in `played`, it dealt on and
    off."""
    order = sorted((at for at, game in enumerate(played) if game[3]), key=lambda at: played[at][0])
    present: dict[str, list[int]] = {}
    screened: dict[str, list[int]] = {}
    for step, at in enumerate(order):
        for gene in set(played[at][3]):
            present.setdefault(gene, []).append(step)
        if played[at][4]:
            screened.setdefault(played[at][4], []).append(step)
    stretches = {}
    for gene, steps in present.items():
        stretch = _dealt_stretch(steps, len(order))
        if stretch and not any(stretch[0] <= step <= stretch[1] for step in screened.get(gene, ())):
            stretches[gene] = stretch
    groups: list[list] = []  # [lead's on steps, (first, last), genes]
    for gene in sorted(stretches, key=lambda gene: (stretches[gene][0] - stretches[gene][1], gene)):
        first, last = stretches[gene]
        on = set(present[gene])
        for group in groups:
            lo, hi = max(first, group[1][0]), min(last, group[1][1])
            shared = hi - lo + 1
            if (shared >= 0.9 * (last - first + 1) and shared >= 0.9 * (group[1][1] - group[1][0] + 1)
                    and all((step in on) == (step in group[0]) for step in range(lo, hi + 1))):
                group[1] = (lo, hi)
                group[2].append(gene)
                break
        else:
            groups.append([on, (first, last), [gene]])
    blocks = []
    for dealt_on, (first, last), genes in groups:
        span = range(first, last + 1)
        leans = False
        for side in (1, 2):
            arms: dict = {}
            for step in span:
                arms.setdefault(played[order[step]][side], [0, 0])[step in dealt_on] += 1
            leans = leans or any(off + on >= DEALT_ARM and max(off, on) > DEALT_LEAN * (off + on)
                                 for off, on in arms.values())
        if leans:
            continue
        genes.sort()
        blocks.append({
            "name": genes[0] + (f" + {len(genes) - 1} more" if len(genes) > 1 else ""),
            "genes": genes,
            "on": [order[step] for step in span if step in dealt_on],
            "off": [order[step] for step in span if step not in dealt_on],
        })
    return sorted(blocks, key=lambda block: block["name"])


def dealt(source: pathlib.Path, played: list[tuple], since: int, days: list[int]) -> list[dict]:
    """`dealt_blocks` over the rows' games (`played`, each row's `(tags,
    lane, screen)`) from day `since` on, read off each game's first run's
    summary (`forced`); a block carries how many genes it holds, not their
    names."""
    recent = [at for at, day in enumerate(days) if day >= since]
    # A continuation plays its game's list: the game's own first run answers.
    began = {at: next((tag for tag in played[at][0] if "-cont" not in tag), played[at][0][0])
             for at in recent if played[at][0]}
    forced = research_page.summaries(source, sorted(set(began.values())), lambda summary: summary.get("forced")) if began else {}
    games = []
    for at in recent:
        tag = began.get(at, "")
        stamp = _STAMP.search(tag)
        genes = forced.get(tag)
        games.append((stamp.group(0) if stamp else tag, tag.split("-")[1] if tag.count("-") else "",
                      played[at][1], genes if isinstance(genes, list) else [], played[at][2]))
    return [{"name": block["name"], "genes": len(block["genes"]),
             "on": [recent[at] for at in block["on"]], "off": [recent[at] for at in block["off"]]}
            for block in dealt_blocks(games)]


#: The fields `progress` adds to a row after the cities and the faith, each
#: with what it reads when no summary holds it.
PROGRESS = [("cities50", -1), ("rival_cities50", -1), ("science100", -1), ("victory", 0),
            ("capped100", -1), ("short100", -1),
            ("statue_offered", -1), ("statue_started", -1), ("statue_built", -1), ("dvp_short", -1),
            ("faith50", -1), ("faith100", -1), ("science_ours100", -1),
            ("follow100", -1), ("follow150", -1), ("rel_progress", -1),
            ("mahabodhi_offered", -1), ("mahabodhi_built", -1),
            ("spaceport", -1), ("launches", -1), ("space_lost", -1), ("space_won", -1),
            ("exoplanet", -1), ("offworld", -1), ("flight", -1), ("rival_flight", -1),
            ("cities100", -1), ("campuses100", -1), ("population100", -1), ("districts100", -1),
            ("army50", -1), ("army100", -1), ("settler_army", -1),
            ("dvp150", -1), ("rival_dvp150", -1), ("favor150", -1),
            ("screen", 0), ("arm", -1),
            ("space_offered", -1), ("space_ours", -1), ("space_share", -1),
            ("techs100", -1), ("rival_techs100", -1), ("techs150", -1), ("rival_techs150", -1),
            ("boosted100", -1), ("inspired100", -1),
            ("met50", -1), ("seen100", -1), ("public100", -1),
            ("raid_wars", -1), ("raid_pillages", -1), ("edge_turns", -1), ("soft_seen", -1),
            *((field, -1) for field in SPENT_FIELDS)]
FIELDS = ["level", "diplo", "won", "day", "city2", "city3", "pantheon", "founder", "follower", "religion", "invaded", "ended",
          *(field for field, _ in PROGRESS), "victories_on"]
#: What `spending` keeps the games apart by.
SPENDING_BY = ("level", "diplo", "victories_on", "victory", "won")


# --- The self-play seats ------------------------------------------------------


def batch_seats(directory: pathlib.Path) -> dict | None:
    """One batch's seats: per seat-turn of its second and third cities (`0`
    for never), per religion founded or not, and per civ, the seats and
    their wins, `[seats, wins]`. A batch whose header is not the table
    `research_page.SETUP` names is `None`; a field no row of the batch
    carries (a batch from before the rows wrote it) is left out."""
    tallies: dict[str, dict] = {"city2": {}, "city3": {}, "religion": {}, "civs": {}}
    seats = 0
    recorded = False
    for rows in sorted(directory.glob("rows*.jsonl")):
        with rows.open(encoding="utf-8") as lines:
            for line in lines:
                try:
                    row = json.loads(line)
                except ValueError:
                    continue
                if row.get("kind") == "header":
                    if any(row.get(key) != value for key, value in research_page.SETUP.items()):
                        return None
                    continue
                if row.get("kind") != "game" or not isinstance(row.get("win"), bool):
                    continue
                seats += 1
                won = int(row["win"])
                # A seat that never had a second city writes no turn for it,
                # and neither does any seat of a batch from before the field:
                # a batch counts its cities only when one of its rows has one.
                cities = "city_two_turn" in row or "city_three_turn" in row
                recorded = recorded or cities
                marks = {
                    "city2": str(row.get("city_two_turn") or 0),
                    "city3": str(row.get("city_three_turn") or 0),
                    "religion": ("1" if row["founded_religion"] else "0") if isinstance(row.get("founded_religion"), bool) else None,
                    "civs": row.get("civ") or None,
                }
                for field, value in marks.items():
                    if value is None:
                        continue
                    tally = tallies[field].setdefault(value, [0, 0])
                    tally[0] += 1
                    tally[1] += won
    if not seats:
        return None
    if not recorded:
        del tallies["city2"], tallies["city3"]
    return {"seats": seats, **{field: tally for field, tally in tallies.items() if tally}}


def self_play_snapshot(batches: pathlib.Path) -> dict:
    """Every batch under a gene-screen state directory's `batches/`, oldest
    first, as the snapshot file holds them."""
    out = []
    for directory in sorted(p for p in batches.iterdir() if p.is_dir() and research_page.BATCH.fullmatch(p.name)):
        read = batch_seats(directory)
        if not read:
            continue
        m = research_page.BATCH.fullmatch(directory.name)
        began = f"{m[1]}-{m[2]}-{m[3]}"
        newest = max((p.stat().st_mtime for p in directory.glob("rows*.jsonl")), default=None)
        ended = datetime.datetime.fromtimestamp(newest, datetime.timezone.utc).date().isoformat() if newest else began
        ordered = {}
        for field in ("city2", "city3"):
            if field in read:
                ordered[field] = dict(sorted(read[field].items(), key=lambda item: int(item[0])))
        if "religion" in read:
            ordered["religion"] = dict(sorted(read["religion"].items()))
        if "civs" in read:
            ordered["civs"] = dict(sorted(read["civs"].items()))
        out.append({"batch": directory.name, "began": began, "ended": max(began, ended), "seats": read["seats"], **ordered})
    return {
        "about": "The self-play seats batch by batch: per turn of the seat's second and third cities (0 for never), "
        "per religion founded (1) or not (0), and per civ, the seats and their wins, [seats, wins]. Every seat a "
        "CIVVIS AI agent. Rebuilt by `beta/civs_page.py --self-play`; read by Civ Analytics.",
        "setup": "6 players, Continents, Online speed, 250 turns, every seat a CIVVIS AI agent",
        "taken": datetime.datetime.now(datetime.timezone.utc).date().isoformat(),
        "batches": out,
    }


def hour_batches(hours: list[dict], after: str | None, by_day: bool = False) -> list[dict]:
    """The self-play hours' seats past the snapshot, a batch a week, or a
    batch a day with `by_day`.

    ⭐ WHY (2026-12-09). The snapshot is rebuilt by hand on the machine that
    plays the tournament, and was last on 2026-11-24: two weeks of about a
    thousand games a day never reached Civ Analytics. Each benchmark hour on
    the ledger (`tools/self_play_hour.py`, `benchmarks/self_play_hours.jsonl`)
    carries its games' seats from 2026-12-09 (`charts`), four hours a day,
    each the snapshot's tallies (`[seats, wins]` per second and third city
    turn, religion and civ). An hour taken on or before `after`, the
    snapshot's last day, is left out, so no game is counted twice; the hours
    of one Monday-to-Sunday week are one batch, as the snapshot's batch was
    a day or more."""
    weeks: dict[str, dict] = {}
    for hour in hours:
        tallies, taken = hour.get("charts"), hour.get("taken")
        if not isinstance(tallies, dict) or not isinstance(taken, str):
            continue
        seats = tallies.get("seats")
        if isinstance(seats, bool) or not isinstance(seats, int) or seats <= 0:
            continue
        try:
            day = datetime.date.fromisoformat(taken[:10])
        except ValueError:
            continue
        if after and day.isoformat() <= after:
            continue
        monday = (day if by_day else day - datetime.timedelta(days=day.weekday())).isoformat()
        week = weeks.setdefault(monday, {"batch": "hours-" + monday, "began": day.isoformat(), "ended": day.isoformat(), "seats": 0})
        week["began"], week["ended"] = min(week["began"], day.isoformat()), max(week["ended"], day.isoformat())
        if re.fullmatch(r"[0-9a-f]{7,40}", str(hour.get("build") or "")):
            week["builds"] = sorted({*week.get("builds", ()), hour["build"]})
        week["seats"] += seats
        for field in ("city2", "city3", "religion", "civs"):
            for key, pair in (tallies.get(field) or {}).items() if isinstance(tallies.get(field), dict) else ():
                if (not isinstance(pair, list) or len(pair) != 2
                        or not all(isinstance(n, int) and not isinstance(n, bool) and n >= 0 for n in pair)):
                    continue
                tally = week.setdefault(field, {}).setdefault(str(key), [0, 0])
                tally[0] += pair[0]
                tally[1] += pair[1]
    out = []
    for monday in sorted(weeks):
        week = weeks[monday]
        for field in ("city2", "city3"):
            if field in week:
                week[field] = dict(sorted(week[field].items(), key=lambda item: (int(item[0]) if item[0].isdigit() else -1, item[0])))
        for field in ("religion", "civs"):
            if field in week:
                week[field] = dict(sorted(week[field].items()))
        out.append(week)
    return out


def written_self_play(data: dict) -> str:
    """The snapshot as its file holds it: a line per batch."""
    head = {key: value for key, value in data.items() if key != "batches"}
    lines = [json.dumps(batch, separators=(",", ":")) for batch in data["batches"]]
    return json.dumps(head, indent=1)[:-2] + ',\n "batches": [\n' + ",\n".join(lines) + "\n ]\n}\n"


#: How far back the self-play civs are ranked, in days of the record, and the
#: seats the ranking reaches further back for when those days hold fewer: a
#: thousand a civ, 2.3 points either side of par.
CIVS_DAYS = 7
CIVS_SEATS = 50_000


def recent_civs(batches: list[dict]) -> list[dict]:
    """The batches the self-play civs are ranked on, oldest first: those that
    ended in the record's last `CIVS_DAYS` days, and older ones one by one
    until they hold `CIVS_SEATS` seats.

    ⭐ WHY (2026-12-23). The ranking pooled every batch since 2026-10-09, and
    a correction of a civ's rules is a step in its win rate: Mali won 19% of
    its seats until its Mines followed Gathering Storm (#7326, 2026-12-13)
    and 4% since, Gaul 20% then 10%, America 22% then 13% (#7119). Pooled,
    the page said 8.3%, 13% and 15.5%, rates of no simulator that ever ran.
    The days are the record's own, so a tournament that stops leaves its last
    week standing, under its dates."""
    held = sorted((b for b in batches if b.get("civs")), key=lambda b: (b["ended"], b["began"]), reverse=True)
    if not held:
        return []
    first = (datetime.date.fromisoformat(held[0]["ended"]) - datetime.timedelta(days=CIVS_DAYS - 1)).isoformat()
    kept: list[dict] = []
    for batch in held:
        if batch["ended"] < first and sum(seats for b in kept for seats, _ in b["civs"].values()) >= CIVS_SEATS:
            break
        kept.append(batch)
    return kept[::-1]


#: The yields `data/civs.json` can add to every city of a civ, as
#: `city_<name>` among its effects.
YIELDS = ("food", "production", "gold", "science", "culture", "faith")
RULES = "data/civs.json"


def flat_yields(source: pathlib.Path, builds: set[str]) -> dict[str, str]:
    """The civs that `builds` of the simulator gave a flat yield in every
    city, each with what it was: `{"Poland": "+1 Production and +1 Faith"}`.
    The rules of the tree itself when git holds none of the builds.

    ⭐ WHY (2026-12-23). Civilization VI has no such trait: they stood in for
    abilities the simulator did not model yet. They decided the ranking: 30
    of the 50 civs had one and held 24 of its first 26 places, and over 600
    games with the same maps and seats, taking them out moved those civs from
    22.6% of their seats won to 18.0%, and the others from 15.2% to 22.4%.
    #8694 is to take them out; the marks leave the page a week after."""
    texts = []
    if builds:
        shown = subprocess.run(["git", "-C", str(source), "cat-file", "--batch"], capture_output=True, check=False,
                               input="".join(f"{build}:{RULES}\n" for build in sorted(builds)).encode())
        held, at, seen = shown.stdout, 0, set()
        while at < len(held):
            end = held.index(b"\n", at)
            head, at = held[at:end].split(), end + 1
            if len(head) != 3 or not head[2].isdigit():
                continue  # a build this clone does not hold
            size = int(head[2])
            if head[0] not in seen:
                seen.add(head[0])
                texts.append(held[at:at + size])
            at += size + 1
    if not texts:
        texts = [(source / RULES).read_bytes()]
    out = {}
    for text in texts:
        for civ, rules in json.loads(text).items():
            effects = rules.get("effects") or {}
            given = [f"+{effects['city_' + name]:g} {name.capitalize()}" for name in YIELDS if effects.get("city_" + name, 0) > 0]
            if given:
                out[civ] = " and ".join(given)
    return out


def self_play(snapshot: dict, by_day: list[dict] | None = None) -> dict | None:
    """What the page draws of the self-play seats: each batch's days and its
    tallies of cities and religion, and the civs over the newest batches
    (`recent_civs`, off `by_day` when the caller holds the hours a day at a
    time), best win rate first (`[name, seats, wins]`, a tie going to the civ
    with more seats). `None` when no batch has a tally."""
    batches = [b for b in snapshot.get("batches") or [] if any(k in b for k in ("city2", "city3", "religion"))]
    civs: dict[str, list[int]] = {}
    held = recent_civs(by_day if by_day is not None else snapshot.get("batches") or [])
    for batch in held:
        for civ, (seats, wins) in batch["civs"].items():
            tally = civs.setdefault(civ, [0, 0])
            tally[0] += seats
            tally[1] += wins
    if not batches and not civs:
        return None
    ranked = sorted(civs.items(), key=lambda item: (-item[1][1] / item[1][0], -item[1][0], item[0]))
    return {
        "batches": [
            {"from": b["began"], "to": b["ended"], "seats": b["seats"], **{k: b[k] for k in ("city2", "city3", "religion") if k in b}}
            for b in batches
        ],
        "civs": {
            "rows": [[civ, seats, wins] for civ, (seats, wins) in ranked],
            "seats": sum(seats for seats, _ in civs.values()),
            "from": min((b["began"] for b in held), default=None),
            "to": max((b["ended"] for b in held), default=None),
        }
        if civs
        else None,
    }


# --- The record ---------------------------------------------------------------


def record(source: pathlib.Path, cards_and_techs: bool = True) -> dict | None:
    """The record, or `None` when no figure can be read. Without
    `cards_and_techs` it leaves out `policy_tech`, which only Civ Analytics
    draws: Unreviewed Gen AI Charts is filled by this script too."""
    out: dict = {"build_orders": None, "games": None, "policy_tech": None, "self_play": None, "civs": None, "stronger": None, "carried": None, "science_rules": None, "cities_rules": None, "ai_mods": None, "culture_race": None, "rival_attacks": None, "rival_leaders": None, "rival_winners": None, "race_clock": None}
    by_cohort: dict = {}
    rows = ranks.results(source)
    try:
        out["build_orders"] = research_page.build_orders_record(source, rows)
    except (OSError, ValueError, KeyError, TypeError, AttributeError) as error:
        print(f"civs_page: no tree of build orders ({error})", file=sys.stderr)
    invaded: dict[str, int] = {}
    try:
        invaded = held_invasions(json.loads((source / INVASIONS).read_text(encoding="utf-8")))
    except (OSError, ValueError, TypeError, AttributeError) as error:
        print(f"civs_page: no snapshot of first invasions ({error})", file=sys.stderr)
    try:
        if rows:
            try:
                held = held_marks(json.loads((source / MARKS).read_text(encoding="utf-8")))
            except OSError as error:
                print(f"civs_page: no snapshot of the cities and faith ({error})", file=sys.stderr)
                held = {}
            late: dict[str, dict[str, int]] = {}
            for path in (LATE_MARKS, PRODUCTION):
                try:
                    for key, figures in held_late(json.loads((source / path).read_text(encoding="utf-8"))).items():
                        late.setdefault(key, {}).update(figures)
                except (OSError, ValueError, TypeError, AttributeError) as error:
                    print(f"civs_page: no snapshot of late figures ({error})", file=sys.stderr)
            out["games"] = game_rows(source, rows, held, invaded, late)
    except (ValueError, KeyError, TypeError, AttributeError, IndexError) as error:
        print(f"civs_page: no games' cities and faith ({error})", file=sys.stderr)
    try:
        if cards_and_techs and rows:
            try:
                held_cards = held_policy_tech(json.loads((source / POLICY_TECH).read_text(encoding="utf-8")))
            except OSError as error:
                print(f"civs_page: no snapshot of the policy cards and techs ({error})", file=sys.stderr)
                held_cards = {}
            out["policy_tech"] = policy_tech(source, rows, held_cards, invaded)
    except (ValueError, KeyError, TypeError, AttributeError, IndexError, ZeroDivisionError) as error:
        print(f"civs_page: no games' policy cards and techs ({error})", file=sys.stderr)
    try:
        snapshot = json.loads((source / SELF_PLAY).read_text(encoding="utf-8"))
        held = snapshot.get("batches") or []
        after = max((b["ended"] for b in held if isinstance(b.get("ended"), str)), default=None)
        hours = self_play_hours.lines(source) or []
        by_day = held + hour_batches(hours, after, by_day=True)
        out["self_play"] = self_play({**snapshot, "batches": held + hour_batches(hours, after)}, by_day)
        civs = (out["self_play"] or {}).get("civs")
        if civs:
            given = flat_yields(source, {build for batch in recent_civs(by_day) for build in batch.get("builds", ())})
            civs["given"] = {name: given[name] for name, _, _ in civs["rows"] if name in given}
    except (OSError, ValueError, KeyError, TypeError, AttributeError, ZeroDivisionError) as error:
        print(f"civs_page: no self-play seats ({error})", file=sys.stderr)
    try:
        out["civs"] = ranks.civs(source, by_cohort)
    except (OSError, ValueError, KeyError, TypeError, AttributeError) as error:
        print(f"civs_page: no civ records ({error})", file=sys.stderr)
    try:
        if out["games"] and out["self_play"]:
            seats = (out["self_play"].get("civs") or {}).get("rows") or []
            out["carried"] = carried_over.lessons(out["games"], out["self_play"]["batches"], by_cohort, seats) or None
    except (ValueError, KeyError, TypeError, AttributeError, ZeroDivisionError, OverflowError) as error:
        print(f"civs_page: self-play not set against Civilization VI ({error})", file=sys.stderr)
    try:
        out["stronger"] = getting_stronger.stronger(strength_games(source, rows)) if rows else None
    except (OSError, ValueError, KeyError, TypeError, AttributeError, ZeroDivisionError, OverflowError) as error:
        print(f"civs_page: CIVVIS's strength not set week against week ({error})", file=sys.stderr)
    try:
        out["ai_mods"] = ai_mods.compare(mod_games(source, rows), {**elo_page.MODS, ai_mods.OWN: ai_mods.OWN_NAME}) if rows else None
        if out["ai_mods"]:
            out["ai_mods"]["own"] = ai_mods.SIDE_BY_SIDE
    except (OSError, ValueError, KeyError, TypeError, AttributeError, ZeroDivisionError) as error:
        print(f"civs_page: the AI mods not set against Civilization VI's own AI ({error})", file=sys.stderr)
    try:
        out["culture_race"] = culture_race.race(culture_games(source, rows), LEVELS) if rows else None
    except (OSError, ValueError, KeyError, TypeError, AttributeError, ZeroDivisionError) as error:
        print(f"civs_page: no Culture race ({error})", file=sys.stderr)
    try:
        rivals = rival_games(source, rows) if rows else []
        out["rival_attacks"] = rival_attacks.attacks(rivals)
        roster = json.loads((source / LEADER_NAMES).read_text(encoding="utf-8"))["leaders"] if rivals else {}
        out["rival_leaders"] = rival_attacks.leaders(rivals, roster)
        out["rival_winners"] = rival_attacks.winners(rivals, roster, len(ENDINGS))
    except (OSError, ValueError, KeyError, TypeError, AttributeError, IndexError, ZeroDivisionError) as error:
        print(f"civs_page: no rivals' attacks ({error})", file=sys.stderr)
    try:
        out["race_clock"] = race_clock.clock(clock_games(rows), len(ENDINGS), research_page.TURNS, ENDINGS.index("VICTORY_SCORE") + 1) if rows else None
    except (OSError, ValueError, KeyError, TypeError, AttributeError, ZeroDivisionError) as error:
        print(f"civs_page: no turns the games were lost by ({error})", file=sys.stderr)
    try:
        out["science_rules"] = science_rules.science_rules(source)
    except (OSError, ValueError, KeyError, TypeError, AttributeError, ZeroDivisionError, ImportError) as error:
        print(f"civs_page: the rules not sorted by science ({error})", file=sys.stderr)
    try:
        out["cities_rules"] = cities_rules.cities_rules(source)
    except (OSError, ValueError, KeyError, TypeError, AttributeError, ZeroDivisionError, ImportError) as error:
        print(f"civs_page: the rules not sorted by cities ({error})", file=sys.stderr)
    if not any(out.values()):
        return None
    return out


def strength_games(source: pathlib.Path, rows: list[dict]) -> list[dict]:
    """Every finished full-length six-player game against Firaxis's own AI or
    one of the rated AI mods (`elo_page.MODS`), as `getting_stronger.stronger`
    takes them. Our own mod's games are left out: its builds differ, and each
    would pass for CIVVIS playing worse or better."""
    games = finished_games([{key: value for key, value in row.items() if key != "rival_mods"} for row in rows])
    said = research_page.summaries(source, sorted({tag for game in games for tag in game[1]}), lambda summary: (
        summary.get("rival_mods"), research_page.rate_table(summary), summary.get("victory_target"),
        research_page.full_length((summary.get("speed"), summary.get("max_turns"))), _progress_told(summary)))
    figures = progress(source, games, {tag: told[4] for tag, told in said.items()})
    civs = {ranks.game_key(row): row["civ"] for row in rows if row.get("civ")}
    ended = endings(rows)
    diplomatic = ENDINGS.index("VICTORY_DIPLOMATIC") + 1
    out = []
    for key, tags, won, day, level in games:
        runs = [said[tag] for tag in tags if tag in said]
        mods = {mod for run in runs for mod in run[0] or []}
        if not runs or not runs[-1][3] or runs[-1][1] not in getting_stronger.SETS or len(mods) > 1 or not mods <= {*elo_page.MODS}:
            continue
        out.append({"day": day, "set": runs[-1][1], "level": level, "mod": next(iter(mods), ""), "won": bool(won),
                    "aim": next((run[2] for run in runs if run[2]), ""), "civ": civs.get(key, ""), "diplomatic": ended.get(key) == diplomatic,
                    **{field: at if (at := (figures.get(key) or {}).get(field, -1)) >= 0 else None for field in getting_stronger.ECONOMY}})
    return out


def mod_games(source: pathlib.Path, rows: list[dict]) -> list[dict]:
    """Every finished game with Firaxis's own AI, one of the rated AI mods
    (`elo_page.MODS`) or our own in the rival seats, as `ai_mods.compare` takes them. A
    game with several mods in, or one the ratings leave out, is not told."""
    games = finished_games([{key: value for key, value in row.items() if key != "rival_mods"} for row in rows])
    ended: dict[str, list[str]] = {}
    for row in rows:
        ended.setdefault(ranks.game_key(row), []).append(str(row.get("outcome")))
    said = research_page.summaries(source, sorted({tag for game in games for tag in game[1]}), lambda summary: (
        summary.get("rival_mods"), _progress_told(summary), research_page.rate_table(summary),
        ((summary.get("economy_marks") or {}).get("100") or {}).get("rival_military")))
    invaded = summary_invasions(source, games)
    figures = progress(source, games, {tag: told[1] for tag, told in said.items()})
    out = []
    for key, tags, won, day, level in games:
        runs = [said[tag] for tag in tags if tag in said]
        mods = {ai_mods.OWN if mod in ai_mods.OWN_BUILDS else mod for run in runs for mod in run[0] or []}
        if not runs or len(mods) > 1 or not mods <= {*elo_page.MODS, ai_mods.OWN}:
            continue
        at = figures.get(key) or {}
        known = lambda field: at[field] if at.get(field, -1) >= 0 else None  # noqa: E731
        out.append({
            "mod": next(iter(mods), ""), "day": day, "kind": (level, runs[-1][2], at.get("victory", 0)),
            "won": 100 * won, "eliminated": 100 * (not won and "defeat" in ended.get(key, [])),
            "invaded": 100 * (0 < invaded[key] <= 100) if key in invaded else None,
            "cities": known("rival_cities50"), "techs": known("rival_techs100"),
            "army": next((_count(run[3]) for run in runs if _count(run[3]) > 0), None),
        })
    return out


def culture_games(source: pathlib.Path, rows: list[dict]) -> list[dict]:
    """Every finished game against Firaxis's own AI, as `culture_race.race`
    takes them. Its reading at the mark is the first run's that has one. Of a
    game whose first run left no summary nothing is told: a run that resumed
    it past the mark reads its own first board for the mark's."""
    games = finished_games(rows)
    said = research_page.summaries(source, sorted({tag for game in games for tag in game[1]}), lambda summary: (
        summary.get("rival_mods"), summary.get("victory_target"), (summary.get("culture_marks") or {}).get(culture_race.MARK)))
    ended = endings(rows)
    culture = ENDINGS.index("VICTORY_CULTURE") + 1
    out = []
    for key, tags, won, day, level in games:
        runs = [said[tag] for tag in tags if tag in said]
        if tags[0] not in said or any(run[0] for run in runs):
            continue
        mark = next((run[2] for run in runs if run[2]), {})
        out.append({"level": level, "day": day, "won": bool(won), "won_culture": bool(won) and ended.get(key) == culture,
                    "lost": not won and ended.get(key) == culture,
                    "aimed": next((run[1] for run in runs if run[1]), None) == "culture",
                    "ours": mark.get("percent"), "theirs": mark.get("rival_percent")})
    return out


#: What each rival was to us every twenty turns, and which attacked, of the
#: finished games at the hardest level played before `civ6_ladder.rival_turns`
#: (2026-12-24): `--rival-turns` reads them off the event logs.
RIVAL_TURNS = pathlib.Path("data/research/rival_turns.json")
#: Every leader's name as the game's own setup screen shows it.
LEADER_NAMES = pathlib.Path("data/civ6_leader_picker_labels.json")


def rival_rows(snapshot: dict) -> dict[str, list[list]]:
    """The snapshot's games by key, each row's leader by name: it holds a
    leader as its place in `leaders`, -1 where no run said."""
    names = snapshot.get("leaders") or []
    return {str(key): [[*row[:6], names[row[6]] if len(row) > 6 and row[6] >= 0 else None] for row in rows] for key, rows, *_ in snapshot.get("games") or []}


def rival_seats(snapshot: dict) -> dict[str, dict[str, str]]:
    """Who sat in the snapshot's games, by key: each player's leader, by the
    player's number, as `rival_attacks.seated` tells it."""
    names = snapshot.get("leaders") or []
    return {str(key): {str(player): names[place] for player, place in enumerate(seats) if place >= 0}
            for key, _, seats in (game for game in snapshot.get("games") or [] if len(game) > 2)}


def rival_games(source: pathlib.Path, rows: list[dict]) -> list[dict]:
    """Every finished game at the hardest level that says what its rivals were
    to us, as `rival_attacks.attacks` takes them: off the summaries of its
    runs where each of them says, off the snapshot where they do not. A few
    runs of 2026-12-24 say all but who the rivals were. For
    `rival_attacks.winners` it also says who sat in the game (`seats`), the
    victory it `ended` in (`endings`) and, where a rival won it, the `winner`:
    the last run that ended in a victory names the team, which in these games
    is the player (in all 78 games of the ledger lost on Score it was the
    rival with the best score)."""
    games = [game for game in finished_games(rows) if game[4] == max(LEVELS)]
    said = research_page.summaries(source, sorted({tag for game in games for tag in game[1]}), lambda summary: (summary.get("rival_turns"), summary.get("outcome")))
    ended = endings(rows)
    held, sat = {}, {}
    try:
        snapshot = json.loads((source / RIVAL_TURNS).read_text(encoding="utf-8"))
        held, sat = rival_rows(snapshot), rival_seats(snapshot)
    except (OSError, ValueError, TypeError, KeyError) as error:
        print(f"civs_page: no snapshot of rivals' attacks ({error})", file=sys.stderr)
    out = []
    for key, tags, won, day, _ in games:
        runs, outcomes = zip(*(said.get(tag) or (None, None) for tag in tags))
        whole = all(runs) and (key not in held or all("leaders" in run for run in runs))
        read = rival_attacks.merged(runs) if whole else held.get(key)
        if read:
            seats = rival_attacks.seated(runs) if whole else sat.get(key) or {}
            team = next((outcome.get("team") for outcome in reversed(outcomes) if isinstance(outcome, dict) and outcome.get("kind") == "victory"), None)
            out.append({"day": day, "won": won, "rows": read, "seats": sorted({*seats.values()}), "ended": ended.get(key, 0),
                        "winner": None if won else seats.get(str(team))})
    return out


def rival_reading(source: pathlib.Path, tag: str) -> dict | None:
    """What `civ6_ladder.rival_turns` reads off a run's log today."""
    import tempfile

    with tempfile.TemporaryDirectory() as scratch:
        log = pathlib.Path(scratch) / "events.jsonl.gz"
        return research_page.ladder().rival_turns(log) if _log_copied(source, tag, log) else None


def rival_snapshot(source: pathlib.Path, snapshot: dict | None = None, read=rival_reading) -> dict:
    """The snapshot of the rivals' attacks brought up to the ledger: the games
    it held, and every finished game at the hardest level whose runs'
    summaries do not all say. A game with a run in no log is left out, to be
    asked again next time."""
    from concurrent.futures import ProcessPoolExecutor

    held, sat = rival_rows(snapshot or {}), rival_seats(snapshot or {})
    games = [game for game in finished_games(ranks.results(source) or []) if game[4] == max(LEVELS) and game[0] not in held]
    tags = sorted({tag for game in games for tag in game[1]})
    said = research_page.summaries(source, tags, lambda summary: "leaders" in (summary.get("rival_turns") or {}))
    games = [game for game in games if not all(said.get(tag) for tag in game[1])]
    tags = sorted({tag for game in games for tag in game[1]})
    with ProcessPoolExecutor(8) as readers:
        found = dict(zip(tags, readers.map(read, [source] * len(tags), tags)))
    for key, runs, *_ in games:
        if all(found[tag] for tag in runs):
            held[key] = rival_attacks.merged([found[tag] for tag in runs])
            sat[key] = rival_attacks.seated([found[tag] for tag in runs])
    names = sorted({row[6] for figures in held.values() for row in figures if row[6]} | {leader for seats in sat.values() for leader in seats.values()})
    place = {None: -1, **{name: at for at, name in enumerate(names)}}
    return {
        "about": "Finished games against Lv 8 Deity AI on the run ledger that were played before the run summaries said what "
        "each rival was to CIVVIS: a game is its key; its rows, one for each rival met at each of turns 20, 40, 60, 80 "
        "and 100, and what a row holds is in `beta/rival_attacks.py`, `merged`, its leader a place in `leaders`; and the "
        "leader of each player met by its end, in the players' order, -1 for ourselves and a rival never met. Read off the games' event logs by "
        "`rival_turns` of `tools/civ6_ladder.py`. Filled by `beta/civs_page.py --rival-turns`; read by Unreviewed Gen AI Charts.",
        "taken": datetime.datetime.now(datetime.timezone.utc).date().isoformat(),
        "leaders": names,
        "games": [[key, [[*row[:6], place[row[6]]] for row in held[key]],
                   [place[sat.get(key, {}).get(str(player))] for player in range(1 + max(map(int, sat.get(key) or [-1])))]] for key in sorted(held)],
    }


def spending(games: dict) -> list[list]:
    """What our Production went to (`SPENT_USES`) in the games won and lost,
    for a page that asks no more of a game than that: per level, victories
    allowed, victory aimed for and result, the games that say, and of each use
    the sum of its percents and of their squares, for the mean and its
    range. Five more figures a game were 16 KB of the page."""
    at = {field: place for place, field in enumerate(games["fields"])}
    uses = [at["spent_" + use] for use in SPENT_USES]
    tally: dict[tuple, list[int]] = {}
    for row in games["rows"]:
        if row[uses[0]] < 0:
            continue
        sums = tally.setdefault(tuple(row[at[field]] for field in SPENDING_BY), [0] * (1 + 2 * len(uses)))
        sums[0] += 1
        for step, use in enumerate(uses):
            sums[1 + 2 * step] += row[use]
            sums[2 + 2 * step] += row[use] ** 2
    return [[*key, *sums] for key, sums in sorted(tally.items())]


def for_page(data: dict | None, page: str) -> dict | None:
    """The record with each game row cut to the fields `page` names.

    ⭐ WHY (2026-12-08). Civ Analytics and the Unreviewed Gen AI Charts both
    embed the game rows, one per game since 2026-08-25 (5,511 on the test
    lane), and each new field cost both pages a copy: the four space-race
    fields of #6860 took the test lane's bundle to 26,312,572 bytes, over its
    26,214,400 budget, and stopped its publish. A page looks a field up by its
    name in quotes (`F("level")`, `["faith50", "faith100"].map(F)`), so a
    field it never names is one it cannot read: Civ Analytics names 13 of 44,
    the charts page 39. `fields` names what is kept, in order, so `F` still
    finds every field the page reads.
    """
    if not isinstance(data, dict):
        return data
    # Unreviewed Gen AI Charts (`#rnd-civs`) only draws `games` and the
    # records named in `unread` from the civ slot; drop `policy_tech`, `build_orders`, `civs` and
    # `self_play` so it does not embed unused Civ Analytics sections. Of
    # self-play it needs the newest day alone (`newest`), which says how far
    # behind a level's own newest game is.
    unread = [k for k in ("stronger", "carried", "science_rules", "cities_rules", "ai_mods", "culture_race", "rival_attacks", "rival_leaders", "rival_winners", "race_clock") if k in data and f".{k}" not in page]
    if unread:
        data = {k: v for k, v in data.items() if k not in unread}
    if 'id="rnd-civs"' in page:
        newest = max((batch["to"] for batch in (data.get("self_play") or {}).get("batches") or []), default=None)
        data = {k: v for k, v in data.items() if k not in ("policy_tech", "build_orders", "civs", "self_play")}
        if newest:
            data["newest"] = newest
    games = data.get("games")
    if not isinstance(games, dict) or not games.get("rows"):
        return data
    # The games against AI mods go only to a page that asks for them
    # (`GAMES.modded`), cut to the same fields as the rest.
    if "modded" in games:
        modded = games["modded"] if ASKS_FOR_THE_MODS in page else None
        games = {key: value for key, value in games.items() if key != "modded"}
        if modded:
            games["modded"] = for_page({"games": modded}, page.replace(ASKS_FOR_THE_MODS, "") + ' "rival_mod"')["games"]
        data = {**data, "games": games}
    if ".spending" in page and "spent_district" in games["fields"]:
        games = {**games, "spending": {"by": list(SPENDING_BY), "uses": list(SPENT_USES), "rows": spending(games)}}
        data = {**data, "games": games}
    # The dealt blocks go only to a page that reads them (`GAMES.blocks`).
    if "blocks" in games and ".blocks" not in page:
        games = {key: value for key, value in games.items() if key != "blocks"}
        data = {**data, "games": games}
    keep = [i for i, field in enumerate(games["fields"]) if f'"{field}"' in page]
    if len(keep) == len(games["fields"]):
        return data
    return {**data, "games": {**games, "fields": [games["fields"][i] for i in keep],
                              "rows": [[row[i] for i in keep] for row in games["rows"]]}}


#: What a page holds when it can read packed rows (`packed`).
UNPACKS = "const unpackRows = "


#: The digits a packed figure is written in, one character each from "#" on,
#: and what stands for the three of them a page is better off without: "<"
#: and a backslash are escaped at a cost of up to six characters, and an "@" between
#: letters and dots can read as an address to a proxy or a scan.
DIGITS, FIRST_DIGIT = 88, ord("#")
SPARED = str.maketrans({"<": " ", "\\": "!", "@": "}"})


def packed_field(figures: tuple[int, ...]) -> str:
    """A field's figure in every game: each figure and one in digits of
    `DIGITS`, the highest place of every game first, behind a "~" for every
    place over one."""
    places = 1
    while max(figures) + 1 >= DIGITS ** places:
        places += 1
    return "~" * (places - 1) + "".join(
        chr(FIRST_DIGIT + (figure + 1) // DIGITS ** place % DIGITS) for place in reversed(range(places)) for figure in figures).translate(SPARED)


def packed(data: dict | None, page: str) -> dict | None:
    """The record with its game rows written as one string, for a page that
    unpacks them (`UNPACKS`): a field to each "|", as `packed_field` writes it.

    ⭐ WHY (2026-12-09). The test lane stood at 26,120,469 bytes of its
    26,214,400 budget after #6866, with the rows growing by about a hundred
    games a day. 57% of the charts page's 221,240 cells were -1, three bytes
    each as JSON: packed, its rows took 345,479 bytes in place of 607,049.
    The page turns the string back into the same rows before it reads one.
    Left as they are when any cell is not a whole number from -1 up. Field by
    field since 2026-12-24, where it was game by game: like figures side by
    side compress better, 82 KB of gzip in place of 102 on the charts page.
    A character a figure since the same day, where it was its digits and a
    comma: the old games' logs had just filled in 73,000 cells that were -1,
    and the page went from 193 KB of Brotli back to 171.
    """
    games = (data or {}).get("games")
    if (UNPACKS not in page or not isinstance(games, dict) or not games.get("fields")
            or not isinstance(games.get("rows"), list) or not games["rows"]):
        return data
    rows = games["rows"]
    if not all(isinstance(cell, int) and not isinstance(cell, bool) and cell >= -1 for row in rows for cell in row):
        return data
    return {**data, "games": {**games, "rows": "|".join(map(packed_field, zip(*rows)))}}


#: The file beside the page that holds every table of cards and techs, and
#: what in a page's source says that it asks for one.
REST = "tables.json"
ASKS_FOR_THE_REST = "PT.rest"


def split(data: dict | None, page: str) -> tuple[dict | None, dict | None]:
    """The record for the page's slot, and what goes in the file beside it.

    ⭐ WHY (2026-12-22). The page weighed 149 KB of gzip, 86 of them the
    tables of cards and techs for the levels, switches and windows of days it
    does not open on, read by a visitor who presses a filter and sent to all.
    The slot keeps the table the page opens on. The file is the whole of
    `policy_tech` and not the tables alone, because a table names a card by
    its place in the list, and a page can be older than the file it asks for.

    A page that asks for no file keeps everything, and so does a record
    without the table the page would open on."""
    whole = (data or {}).get("policy_tech")
    if not data or not whole or ASKS_FOR_THE_REST not in page:
        return data, None
    opens = f"{(data.get('games') or {}).get('level')}/any/all"
    table = whole["tables"].get(opens)
    if not table or "same" in table:
        return data, None
    return {**data, "policy_tech": {**whole, "tables": {opens: table}, "rest": REST}}, whole


#: The file beside the page that holds the games against AI mods, and what in
#: a page's source says that it reads them, and that it asks for the file. A
#: page that reads them and asks for no file has them in its slot.
MODS_FILE = "mods.json"
ASKS_FOR_THE_MODS = "GAMES.modded"
ASKS_FOR_THE_MODS_FILE = "MOD_FILE.rest"


def set_apart(data: dict | None, page: str) -> tuple[dict | None, dict | None]:
    """The record with the games against AI mods taken out of it, and the file
    beside the page that holds them, `None` with no such game.

    ⭐ WHY (2026-12-24). They are read by a visitor who picks them, and would
    have been 25 KB of the 258 every visitor of Unreviewed is sent, more each
    day. The slot keeps the file's name (`rest`) and each level's `newest`
    day, which says that newer games than those shown were played.

    Civ Analytics reads 20 of their 69 fields, 6 KB, and counts them in the
    summary it opens on: they stay in its slot, without what they share."""
    games = (data or {}).get("games")
    modded = games.get("modded") if isinstance(games, dict) else None
    if not modded:
        return data, None
    if ASKS_FOR_THE_MODS_FILE not in page:
        own = {key: value for key, value in modded.items() if key not in ("names", "screens", "blocks")}
        return {**data, "games": {**games, "modded": packed({"games": own}, page)["games"]}}, None
    return {**data, "games": {**games, "modded": {"rest": MODS_FILE, "newest": modded["newest"]}}}, packed({"games": modded}, page)["games"]


#: The page with its slot filled, or `None` when it has no slot.
fill = functools.partial(page_slot.fill, SLOT)


def main(argv: list[str]) -> int:
    if len(argv) == 4 and argv[1] == "--marks":
        out = pathlib.Path(argv[3])
        try:
            before = json.loads(out.read_text(encoding="utf-8"))
        except OSError:
            before = None
        data = marks_snapshot(pathlib.Path(argv[2]), before)
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_text(written_marks(data), encoding="utf-8")
        added = len(data["games"]) - len((before or {}).get("games") or [])
        print(f"civs_page: {len(data['games'])} games' cities and faith in {out}, {added} of them new", file=sys.stderr)
        return 0
    if len(argv) == 4 and argv[1] == "--invasions":
        out = pathlib.Path(argv[3])
        try:
            before = json.loads(out.read_text(encoding="utf-8"))
        except OSError:
            before = None
        data = invasions_snapshot(pathlib.Path(argv[2]), before)
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_text(written_marks(data), encoding="utf-8")
        added = len(data["games"]) - len((before or {}).get("games") or [])
        print(f"civs_page: {len(data['games'])} games' first invasions in {out}, {added} of them new", file=sys.stderr)
        return 0
    if len(argv) == 4 and argv[1] in LATE_KINDS:
        out = pathlib.Path(argv[3])
        try:
            before = json.loads(out.read_text(encoding="utf-8"))
        except OSError:
            before = None
        data = late_snapshot(pathlib.Path(argv[2]), before, argv[1])
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_text(written_marks(data), encoding="utf-8")
        added = len(data["games"]) - len((before or {}).get("games") or [])
        print(f"civs_page: {len(data['games'])} games' late figures in {out}, {added} of them new", file=sys.stderr)
        return 0
    if len(argv) == 4 and argv[1] == "--rival-turns":
        out = pathlib.Path(argv[3])
        try:
            before = json.loads(out.read_text(encoding="utf-8"))
        except OSError:
            before = None
        data = rival_snapshot(pathlib.Path(argv[2]), before)
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_text(written_marks(data), encoding="utf-8")
        added = len(data["games"]) - len((before or {}).get("games") or [])
        print(f"civs_page: {len(data['games'])} games' rivals in {out}, {added} of them new", file=sys.stderr)
        return 0
    if len(argv) == 4 and argv[1] == "--policy-tech":
        out = pathlib.Path(argv[3])
        try:
            before = json.loads(out.read_text(encoding="utf-8"))
        except OSError:
            before = None
        data = policy_tech_refresh(pathlib.Path(argv[2]), before)
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_text(written_policy_tech(data), encoding="utf-8")
        added = len(data["games"]) - len((before or {}).get("games") or [])
        print(f"civs_page: {len(data['games'])} games' policy cards and techs in {out}, {added} of them new", file=sys.stderr)
        return 0
    if len(argv) == 4 and argv[1] == "--self-play":
        data = self_play_snapshot(pathlib.Path(argv[2]))
        out = pathlib.Path(argv[3])
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_text(written_self_play(data), encoding="utf-8")
        seats = sum(b["seats"] for b in data["batches"])
        print(f"civs_page: {seats} self-play seats in {len(data['batches'])} batches into {out}", file=sys.stderr)
        return 0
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
        print(f"civs_page: {page} has no civ slot; left as it is", file=sys.stderr)
        return 0
    cache_dir = os.environ.get("CIVVIS_FILL_CACHE")
    want_cards = CARDS_AND_TECHS in text
    raw_data = None
    if cache_dir:
        cache_path = pathlib.Path(cache_dir) / "civs_page.json"
        if cache_path.is_file():
            try:
                loaded = json.loads(cache_path.read_text(encoding="utf-8"))
                if not want_cards or (isinstance(loaded, dict) and loaded.get("policy_tech") is not None):
                    raw_data = loaded
            except (OSError, ValueError):
                pass
        if raw_data is None:
            raw_data = record(pathlib.Path(argv[1]), cards_and_techs=want_cards)
            try:
                cache_path.parent.mkdir(parents=True, exist_ok=True)
                tmp = cache_path.with_suffix(".tmp")
                tmp.write_text(json.dumps(raw_data, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")
                tmp.replace(cache_path)
            except OSError:
                pass
    else:
        raw_data = record(pathlib.Path(argv[1]), cards_and_techs=want_cards)
    kept, modded = set_apart(for_page(raw_data, text), text)
    data, rest = split(packed(kept, text), text)
    filled = fill(text, data)
    if filled is None:
        print(f"civs_page: {page} has no civ slot; left as it is", file=sys.stderr)
        return 0
    if rest is not None:
        (page.parent / REST).write_text(json.dumps(rest, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")
    if modded is not None:
        (page.parent / MODS_FILE).write_text(json.dumps(modded, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")
    page.write_text(filled, encoding="utf-8")
    if data is None:
        print(f"civs_page: no figures to write into {page}", file=sys.stderr)
    else:
        said = []
        if data.get("build_orders"):
            said.append(f"{data['build_orders'].get('games')} build orders")
        if data.get("games"):
            said.append(f"{len(raw_data['games']['rows'])} games' cities and faith")  # one string once packed
        if data.get("policy_tech"):
            said.append(f"{sum(data['policy_tech']['finished'].values())} games' policy cards and techs")
        if data.get("self_play"):
            said.append(f"{sum(b['seats'] for b in data['self_play']['batches'])} self-play seats")
        if data.get("civs"):
            said.append(f"{data['civs'].get('games')} games' civ records")
        if data.get("science_rules"):
            said.append(f"the rules by science over {data['science_rules']['games']} games")
        if data.get("cities_rules"):
            said.append(f"the rules by cities over {data['cities_rules']['games']} games")
        print(f"civs_page: wrote {', '.join(said)} into {page}", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
