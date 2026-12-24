#!/usr/bin/env python3
"""How a game against Civilization VI's AI stood as it went, and what it
aimed for: the figures Civ Analytics and Unreviewed Gen AI Charts draw.

`figures` reads them off the summaries of a game's runs on the ledger branch.
A game is played in one run or, reloaded from a save, in several, and a
summary holds only the turns its own run played. Each function below reads one
part of the summaries over all of a game's runs (`Told`), and says what each of
its figures is and why it is drawn.

What holds for all of them: a game's first run leads, so a figure of a mark
(turn 50, 100 or 150) comes off the first run whose summary holds that mark. A
figure no summary holds is -1. The readers behind the summaries are
`tools/civ6_ladder.py`'s, and each came on its own day, so a game from before
that day has none of its figures (`civs_page.LATE_FIELDS` are read off the
event logs instead).
"""

from __future__ import annotations

import itertools
import pathlib
import typing

import research_page

#: The victories a seat can be set to aim for.
TARGETS = research_page.VICTORIES

#: The counts of `civ6_ladder.raid_marks` and the figure each one is.
RAID_FIGURES = {"declared": "raid_wars", "pillages": "raid_pillages", "edge_turns": "edge_turns", "soft": "soft_seen"}

#: What our Production went to in turns 51 to 100, of `civ6_ladder`'s
#: `PRODUCTION_KINDS`, and how many of the fifty turns a game must have on
#: record to say.
SPENT_USES = {"district": ("district",), "building": ("building",), "settler": ("settler",), "builder": ("builder",),
              "military": ("army", "walls")}
SPENT_TURNS = 45

#: The units a capital builds that are not soldiers (`settlers_for_army`).
CIVILIANS = frozenset({"UNIT_SETTLER", "UNIT_BUILDER", "UNIT_TRADER", "UNIT_SCOUT", "UNIT_MISSIONARY",
                       "UNIT_APOSTLE", "UNIT_INQUISITOR", "UNIT_GURU", "UNIT_NATURALIST", "UNIT_ARCHAEOLOGIST"})


class Told(typing.NamedTuple):
    """What a run's summary says of the game's progress, under the summary's
    own names; `None` for what it does not hold."""

    economy_marks: typing.Any = None
    victory_target: typing.Any = None
    diplo_wonder_marks: typing.Any = None
    clock_margin: typing.Any = None
    religion_marks: typing.Any = None
    screen_gene: typing.Any = None
    screen_arm: typing.Any = None
    launch_marks: typing.Any = None
    outcome: typing.Any = None
    rival_mods: typing.Any = None
    #: The capital's opening, by name; only one read the way the reader reads now.
    build_order: list[str] | None = None
    space_person_marks: typing.Any = None
    tech_marks: typing.Any = None
    boosts: typing.Any = None
    reach_marks: typing.Any = None
    raid_marks: typing.Any = None
    production_spent: typing.Any = None


def told(summary: dict) -> Told:
    """What `figures` asks of a run's summary. Each key is written out, as
    `research_page_test.py` finds them here: the publish keeps no other
    (`research_page._SUMMARY_KEEP_KEYS`)."""
    current = summary.get("build_order_reading") == research_page.ladder().BUILD_ORDER_READING
    return Told(
        economy_marks=summary.get("economy_marks"),
        victory_target=summary.get("victory_target"),
        diplo_wonder_marks=summary.get("diplo_wonder_marks"),
        clock_margin=summary.get("clock_margin"),
        religion_marks=summary.get("religion_marks"),
        screen_gene=summary.get("screen_gene"),
        screen_arm=summary.get("screen_arm"),
        launch_marks=summary.get("launch_marks"),
        outcome=summary.get("outcome"),
        rival_mods=summary.get("rival_mods"),
        build_order=research_page.builds_named(summary.get("build_order")) if current else None,
        space_person_marks=summary.get("space_person_marks"),
        tech_marks=summary.get("tech_marks"),
        boosts=summary.get("boosts"),
        reach_marks=summary.get("reach_marks"),
        raid_marks=summary.get("raid_marks"),
        production_spent=summary.get("production_spent"),
    )


def figures(source: pathlib.Path, games: list[tuple], read: dict[str, Told] | None = None) -> dict[str, dict]:
    """Each game's figures, by its key. A game's tuple starts with its key and
    its runs' tags, in the order they were played; one with no summary at all
    is not in the answer. `read` is what the runs say (`told`), when that is
    not their summaries' word alone (`civs_page.late_figures`)."""
    if read is None:
        read = research_page.summaries(source, sorted({tag for game in games for tag in game[1]}), told)
    out = {}
    for key, tags, *_ in games:
        runs = [read[tag] for tag in tags if tag in read]
        if runs:
            unbroken = [read[tag] for tag in itertools.takewhile(read.__contains__, tags)]
            out[key] = {**aim(runs), **economy(runs), **research(unbroken), **opening(runs), **spending(runs),
                        **scouting(runs), **raids(runs), **religion(runs), **wonders(runs), **victory_margins(runs),
                        **space_race(runs), **space_people(runs), **screen(runs), **mods(runs)}
    return out


# --- What a summary may hold --------------------------------------------------


def count(value) -> int:
    """A count off a board, or -1 when the board does not hold one."""
    if isinstance(value, bool) or not isinstance(value, (int, float)) or value < 0:
        return -1
    return round(value)


def _dict(value) -> dict:
    return value if isinstance(value, dict) else {}


def _dicts(values: typing.Iterable) -> list[dict]:
    return [value for value in values if isinstance(value, dict)]


def _at_marks(readings: typing.Iterable, holding: str | None = None) -> typing.Callable[[int], dict]:
    """The board of a mark's turn, off the first of the runs' `readings` that
    holds it (with a count of `holding`, when that is named); empty where none
    does."""
    boards: dict[str, dict] = {}
    for marks in _dicts(readings):
        for turn, board in marks.items():
            if isinstance(board, dict) and (holding is None or count(board.get(holding)) >= 0):
                boards.setdefault(str(turn), board)
    return lambda turn: boards.get(str(turn), {})


def _earliest(turns: list[int]) -> int:
    """The earliest turn the runs that read a thing saw it on: 0 when none of
    them did, -1 when no run read it."""
    return min((turn for turn in turns if turn > 0), default=0 if turns else -1)


def _last(values: list):
    """The last of the runs' values that is a count; `None` when none is."""
    return next((value for value in reversed(values) if count(value) >= 0), None)


def _percent(part, whole) -> int:
    """`part` as a whole percent of `whole`; -1 when either is no count, or
    `whole` is none."""
    return round(100 * part / whole) if count(part) >= 0 and count(whole) > 0 else -1


# --- The figures, a part of the summaries at a time ---------------------------


def aim(runs: list[Told]) -> dict:
    """`victory`, the victory the seat was set to aim for, a place in `TARGETS`
    counted from 1; 0 when no summary names one."""
    target = next((run.victory_target for run in runs if run.victory_target in TARGETS), None)
    return {"victory": TARGETS.index(target) + 1 if target else 0}


def economy(runs: list[Told]) -> dict:
    """Off the boards of turns 50, 100 and 150 (`civ6_ladder.economy_marks`,
    read on the first board of the mark's turn):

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
    - `production100`, our Production a turn at turn 100, whole.
    - `capped100` and `short100`, the whole percent of our cities at turn
      100 whose growth the host slows for housing, and that have fewer
      Amenities than they need (`housing_capped`, `amenity_short`, read from
      2026-12-07 on).
    - `faith50` and `faith100`, our Faith a turn at turns 50 and 100, whole
      (read from 2026-12-07 on).
    - `army50` and `army100`, our military strength at turns 50 and 100 as
      a whole percent of the strongest met rival's (`military` and
      `rival_military`, read from 2026-12-08 on). In 45 live Deity games
      (2026-12-04..08) the rivals that declared war on us held a median 2.6
      times our army, and an Unfriendly rival weaker than us declared within
      ten turns a third as often as one at least as strong; at turn 50 ours
      was a median 28% of the strongest rival's.
    - `dvp150`, `rival_dvp150` and `favor150`, our Diplomatic Victory points
      at turn 150, the most a met rival held, and our Diplomatic Favor a
      turn, whole (read from 2026-12-09 on)."""
    at = _at_marks(run.economy_marks for run in runs)
    at50, at100, at150 = at(50), at(100), at(150)

    def share(board: dict, part: str, whole: str) -> int:
        return _percent(count(board.get(part)), count(board.get(whole)))

    return {
        "cities50": count(at50.get("cities")),
        "rival_cities50": count(at50.get("rival_cities")),
        "science100": _percent(at100.get("science"), at100.get("rival_science")),
        "science_ours100": count(at100.get("science")),
        "cities100": count(at100.get("cities")),
        "campuses100": share(at100, "campuses", "cities"),
        "population100": count(at100.get("population")),
        "districts100": count(at100.get("districts")),
        "production100": count(at100.get("production")),
        "capped100": share(at100, "housing_capped", "cities"),
        "short100": share(at100, "amenity_short", "cities"),
        "faith50": count(at50.get("faith")),
        "faith100": count(at100.get("faith")),
        "army50": share(at50, "military", "rival_military"),
        "army100": share(at100, "military", "rival_military"),
        "dvp150": count(at150.get("dvp")),
        "rival_dvp150": count(at150.get("rival_dvp")),
        "favor150": count(at150.get("favor")),
    }


def research(runs: list[Told]) -> dict:
    """- `techs100`, `rival_techs100`, `techs150` and `rival_techs150`, the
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

    `runs` are the game's runs up to the first that left no summary. ⚠ To
    2026-12-24 these were read off a run's first board at the mark's turn OR
    LATER, so where the runs before a reload left no summary its reading may be
    of turn 187 and is not taken: 111 games, 78 of them read past the mark, our
    technologies at turn 100 a mean 43 where games like them had 26."""
    at = _at_marks((run.tech_marks for run in runs), holding="techs")
    boosted = next(filter(None, _dicts(_dict(run.boosts).get("at_t100") for run in runs)), {})
    return {
        "techs100": count(at(100).get("techs")),
        "rival_techs100": count(at(100).get("rival_techs")),
        "techs150": count(at(150).get("techs")),
        "rival_techs150": count(at(150).get("rival_techs")),
        "boosted100": count(boosted.get("techs_boosted")),
        "inspired100": count(boosted.get("civics_inspired")),
    }


def opening(runs: list[Told]) -> dict:
    """`settler_army`, the Settlers the capital dropped unfinished for a
    soldier or Walls in its build order (`settlers_for_army`), off the first
    run whose summary holds the order read the way the reader reads now
    (`build_order_reading`, from 2026-11-24 on); -1 when none does
    (`civs_page.game_rows` then asks the snapshot of the openings)."""
    return {"settler_army": settlers_for_army(next(filter(None, (run.build_order for run in runs)), None))}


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
    found = 0
    for at, item in enumerate(builds):
        if item != "UNIT_SETTLER" + dropped:
            continue
        done = next((later for later in builds[at + 1:] if not later.endswith(dropped)), None)
        if done == "BUILDING_WALLS" or (done and done.startswith("UNIT_") and done not in CIVILIANS):
            found += 1
    return found


def spending(runs: list[Told]) -> dict:
    """`spent_district`, `spent_building`, `spent_settler`, `spent_builder` and
    `spent_military` (soldiers, ships and walls), the whole percent of our
    cities' Production of turns 51 to 100 that went to each
    (`civ6_ladder.production_spent`, summed over the runs; what is left went to
    Traders, Scouts, Spies, units of a religion and projects), -1 for a game
    with under `SPENT_TURNS` of those turns on record. ⭐ WHY (2026-12-24): on
    812 Deity games of the Science and Religious seats Production told a win
    from a loss as well as our districts did and better than our cities or
    science, and no chart showed it."""
    spent: dict[str, int] = {}
    for later in _dicts(_dict(run.production_spent).get("51") for run in runs):
        for use, made in later.items():
            spent[use] = spent.get(use, 0) + max(count(made), 0)
    turns = spent.pop("turns", 0)
    made = sum(spent.values()) if turns >= SPENT_TURNS else 0
    return {"spent_" + use: _percent(sum(spent.get(kind, 0) for kind in kinds), made) for use, kinds in SPENT_USES.items()}


def scouting(runs: list[Told]) -> dict:
    """`met50`, `seen100` and `public100`, the rivals we had met at turn 50 and,
    at turn 100, the cities of the rivals we had met that we had seen and the
    cities the game's rankings give those rivals (`civ6_ladder.reach_marks`, in
    the summaries from 2026-11-28 on); `public100` is -1 also where a met
    rival's count could not be read. Over the six-player games of
    2026-12-05..09 the games we won had seen 240 of 552 such cities, the games
    we lost 384 of 1,155."""
    at = _at_marks(_dict(run.reach_marks).get("at") for run in runs)
    return {
        "met50": count(at(50).get("rivals_met")),
        "seen100": count(at(100).get("rival_cities_seen")),
        "public100": count(at(100).get("rival_cities_public")),
    }


def raids(runs: list[Told]) -> dict:
    """`raid_wars`, `raid_pillages`, `edge_turns` and `soft_seen`, summed over
    the runs, each of which read only the turns it played
    (`civ6_ladder.raid_marks`, from 2026-12-09 on): the wars we opened, our
    pillages, the turns that opened at peace while a near neighbour that was no
    friend fielded two-thirds of our military or less, and the unescorted
    Settlers and Builders of a major at peace with us that stood within two
    tiles of one of our soldiers by turn 100."""
    read = _dicts(run.raid_marks for run in runs)
    return {figure: sum(max(count(raid.get(field)), 0) for raid in read) if read else -1
            for field, figure in RAID_FIGURES.items()}


def religion(runs: list[Told]) -> dict:
    """`follow100` and `follow150`, the cities of every civilization that follow
    our religion at turns 100 and 150 (`religion_marks.at`), 0 before we found
    one."""
    at = _at_marks((_dict(run.religion_marks).get("at") for run in runs), holding="cities_following")
    return {"follow100": count(at(100).get("cities_following")), "follow150": count(at(150).get("cities_following"))}


def wonders(runs: list[Told]) -> dict:
    """`statue_offered`, `statue_started` and `statue_built`, the turn the
    Statue of Liberty (four Diplomatic Victory points) was first ours to build,
    first in a queue of ours and first ours, 0 when the game's readings never
    saw it (`civ6_ladder.diplo_wonder_marks`, the earliest of its runs'); and
    `mahabodhi_offered` and `mahabodhi_built`, the same of the Mahabodhi Temple
    (two Apostles)."""
    read = _dicts(run.diplo_wonder_marks for run in runs)

    def turn(wonder: str, step: str) -> int:
        return _earliest([count(_dict(marks.get(wonder)).get(step)) for marks in read])

    return {
        **{"statue_" + step: turn("statue_of_liberty", step) for step in ("offered", "started", "built")},
        **{"mahabodhi_" + step: turn("mahabodhi_temple", step) for step in ("offered", "built")},
    }


def victory_margins(runs: list[Told]) -> dict:
    """Off the last run whose summary holds each (`clock_margin`), so at the
    game's last reading:

    - `dvp_short`, the Diplomatic Victory points we stood short of twenty, 0 for
      a game we won with them.
    - `rel_progress`, the whole percent of the way to a Religious victory: each
      major's share of the cities we still need there, ourselves included."""
    lanes = [_dict(_dict(run.clock_margin).get("lanes")) for run in runs]
    progress = _last([_dict(lane.get("religious")).get("progress") for lane in lanes])
    return {
        "dvp_short": count(_last([_dict(lane.get("diplomatic")).get("points_short") for lane in lanes])),
        "rel_progress": -1 if progress is None else round(100 * progress),
    }


def space_race(runs: list[Told]) -> dict:
    """Off `civ6_ladder.launch_marks`, and the `outcome` of the last run that
    ended in a victory:

    - `spaceport`, the turn our first Spaceport stood, the earliest of the
      runs', 0 when they never saw one; and `launches`, the stages of the space
      race done by the game's end (Earth Satellite, Moon, Mars, Exoplanet: 0 to
      4), the most any run saw.
    - `space_lost`, the turn a rival won the game with a Science victory, 0 when
      none did. The Science seat loses most often that way, so its turn is the
      clock our Spaceport races. `space_won` is the turn we won with one: a
      launch is in time when its flight ends before a rival's.
    - `exoplanet`, the turn our Exoplanet Expedition launched (the race's last
      stage, `last_launch_turn` once all four are done), the earliest of the
      runs', 0 when they never saw it. The Deity Science seat's 14 Science
      victories from 2026-11-16 to 12-08 launched at a median turn 178.5, and
      its 30 games lost to a rival's Science victory after launching at 191,
      the rival winning a median five turns later: the race is mostly lost by
      the launch, not in flight.
    - `offworld`, the turn we first knew Offworld Mission, the technology both
      laser stations need, the earliest of the runs', 0 when they never saw it;
      `flight` and `rival_flight`, the fastest our Exoplanet Expedition and any
      rival's flew (World Rankings' science victory points a turn: 1 unaided,
      each laser station adds), the most any run saw, 0 when none flew. All
      three are -1 for a game whose summaries predate the reading
      (2026-12-08)."""
    read = _dicts(run.launch_marks for run in runs)
    flights = [marks for marks in read if "flight_speed" in marks]
    ended = next((end for end in reversed(_dicts(run.outcome for run in runs)) if end.get("kind") == "victory"), {})
    science = max(count(ended.get("turn")), 0) if ended.get("victory_type") == "VICTORY_TECHNOLOGY" else 0

    def fastest(field: str) -> int:
        return max((max(count(marks.get(field)), 0) for marks in flights), default=-1)

    return {
        "spaceport": _earliest([count(marks.get("spaceport_turn")) for marks in read]),
        "launches": max((count(marks.get("launches_completed")) for marks in read), default=-1),
        "space_lost": science if ended.get("won") is False else 0,
        "space_won": science if ended.get("won") is True else 0,
        "exoplanet": _earliest([count(marks.get("last_launch_turn")) if count(marks.get("launches_completed")) == 4 else 0
                                for marks in read]),
        "offworld": _earliest([count(marks["offworld_turn"]) for marks in read if "offworld_turn" in marks]),
        "flight": fastest("flight_speed"),
        "rival_flight": fastest("rival_flight_speed"),
    }


def space_people(runs: list[Told]) -> dict:
    """`space_offered` and `space_ours`, the space race's Great People (Robert
    Goddard, Wernher von Braun, Sergei Korolev, Stephanie Kwolek, Carl Sagan)
    the game offered and the ones we took (`civ6_ladder.space_person_marks`),
    and `space_share`, the median of our points for the class when each came on
    offer, as a whole percent of the cost, -1 when none was offered. Off the
    run that saw the most of them offered; all three -1 for a game whose
    summaries predate the reading (2026-12-09). At or above the cost when
    offered we took 7 of 7 in the games of 2026-12-05..08, under a quarter of
    it 9 of 62."""
    most = max(_dicts(run.space_person_marks for run in runs), key=lambda people: count(people.get("offered")), default={})
    offered = count(most.get("offered"))
    if offered < 0:
        return {"space_offered": -1, "space_ours": -1, "space_share": -1}
    return {"space_offered": offered, "space_ours": max(count(most.get("ours")), 0), "space_share": count(most.get("share"))}


def screen(runs: list[Told]) -> dict:
    """`screen` and `arm`, the gene the live ladder screened in the game and the
    arm it dealt the game, 1 for the gene on and 0 off (`screen_gene`,
    `screen_arm`; `docs/LIVE_SCREEN.md`). A continuation inherits its game's
    arm, so the first run that names a screen leads; an unscreened game reads
    "" and -1."""
    for run in runs:
        if isinstance(run.screen_gene, str) and run.screen_gene and run.screen_arm in ("on", "off"):
            return {"screen": run.screen_gene, "arm": int(run.screen_arm == "on")}
    return {"screen": "", "arm": -1}


def mods(runs: list[Told]) -> dict:
    """`rival_mods`, there only for a game whose rivals played an AI mod: the
    names of every mod in it (T12's games). `civs_page.game_rows` keeps such a
    game apart."""
    named = {mod for run in runs for mod in run.rival_mods or ()}
    return {"rival_mods": sorted(named)} if named else {}
