"""When a live game is given up before its end.

Each rule below is off unless the host's verification policy file, or a flag,
turns it on. It has a comment with its evidence, the policy key that turns it
on, and a `*_reading` that folds one event of the run into the run's `state`
and returns a verdict once the rule holds. `GiveUpRules` is what a live game
uses: `for_run` settles the keys once, at game start, and `verdict` is asked
about every event.

A score gap is not a rule. It is evidence to keep, not a loss certificate:
late recoveries, rival victory paths and the causes of a loss are what the next
iteration of the agent learns from.
"""

from __future__ import annotations

import argparse
import math
from dataclasses import dataclass
from pathlib import Path

from verification_policy import PolicyNumber, parse_share, read_policy_value

# ★ Operator 2026-11-03: "we can scale the retire rule based on game speed." The
# rules' turns were all set while the lane played Online. Standard charges twice
# as much for everything, so the same point of a game comes at twice the turn:
# Online's turn 120 is Standard's 240. `online_turns` moves an Online count to
# the game's speed by Civilization VI's cost ratio (`GameSpeed::cost_percent` in
# src/setup.rs). Online is unchanged, and so is a speed this table does not know.
SPEED_COST_PERCENT = {
    "GAMESPEED_ONLINE": 50,
    "GAMESPEED_QUICK": 67,
    "GAMESPEED_STANDARD": 100,
    "GAMESPEED_EPIC": 150,
    "GAMESPEED_MARATHON": 300,
}


def online_turns(turns: int, speed: str | None) -> int:
    """`turns` counted at Online speed, moved to the same point of a game at `speed`."""
    percent = SPEED_COST_PERCENT.get(speed or "", SPEED_COST_PERCENT["GAMESPEED_ONLINE"])
    return max(1, round(turns * percent / SPEED_COST_PERCENT["GAMESPEED_ONLINE"]))


def _is_whole(value: object) -> bool:
    return isinstance(value, int) and not isinstance(value, bool)


def _metric(value: object) -> float | int | None:
    """A finite, readable game metric, or None for a bridge sentinel."""
    if (isinstance(value, (int, float)) and not isinstance(value, bool)
            and math.isfinite(value) and value >= 0):
        return value
    return None


def _agent_turn(event: dict, kind: str) -> int | None:
    """The game turn of one of our agent's `kind` records; None for any other event."""
    turn = event.get("turn")
    if event.get("kind") != kind or event.get("ctx") != "agent" or not _is_whole(turn):
        return None
    return turn


def _count_turn(state: dict, key: str, turn: int) -> dict:
    """Count `turn` once into the run of game turns `state[key]` holds."""
    run = state.setdefault(key, {"since": turn, "last": turn, "turns": 1})
    if turn > run["last"]:
        run["last"] = turn
        run["turns"] += 1
    return run


def _production_standing(event: dict) -> tuple[float | int | None, dict[str, float | int]]:
    """Our Production and every other alive major's, met or not, by player id."""
    production = event.get("major_production")
    readings = {}
    if isinstance(production, dict):
        readings = {str(player): metric for player, value in production.items()
                    if (metric := _metric(value)) is not None}
    us = event.get("local_player")
    ours = readings.pop(str(us), None) if _is_whole(us) else None
    return ours, readings


# ★ OPERATOR 2026-10-08: "if not top 2 by prod by turn 150 can restart game".
#
# The input is the mod's `major_production` map on the agent's `turn` record --
# every alive major's summed city Production a turn, met or not, keyed by player
# id -- and `local_player`. The reading is taken ONCE, at the first readable turn
# record at or after turn 150: rank = 1 + the majors producing strictly more
# than we do (a tie does not push us down), and a rank past the limit retires
# the game so the supervisor starts the next one. A record without the map is
# not evidence: it is noted once and the next turn is read instead.
PRODUCTION_RANK_TURN = 150
PRODUCTION_RANK = PolicyNumber(
    "CIVVIS_RESTART_BELOW_PRODUCTION_RANK", int, lambda rank: rank >= 0,
    "not a rank such as 2")


def production_rank_reading(event: dict, max_rank: int) -> dict | None:
    """The turn-150 production standing, or None when this record is no reading.

    Returns a dict with `rule: "production_rank"` for every READABLE turn
    record at or after :data:`PRODUCTION_RANK_TURN` (`fires` says whether the
    rank is past `max_rank`); `{"unreadable": True, ...}` for a qualifying
    record without the data; None for anything else.
    """
    turn = _agent_turn(event, "turn")
    if turn is None or turn < PRODUCTION_RANK_TURN:
        return None
    ours, others = _production_standing(event)
    if ours is None:
        return {"rule": "production_rank", "turn": turn, "unreadable": True}
    rank = 1 + sum(1 for value in others.values() if value > ours)
    return {
        "rule": "production_rank",
        "turn": turn,
        "rank": rank,
        "max_rank": max_rank,
        "ours": ours,
        "others": dict(sorted(others.items())),
        "majors": len(others) + 1,
        "fires": rank > max_rank,
    }


# ★ OPERATOR 2026-10-26: "lets auto restart if our prod is < 1/3 of the
# leader".
#
# A second Production rule beside the rank one above, on the same turn-record
# `major_production` map and the same retire path, turned on by
# CIVVIS_RESTART_BELOW_LEADER_PRODUCTION in ~/.civvis-verification-policy (a
# share of the leader such as `1/3` or `0.3333`; 0, absent, or anything not
# strictly between 0 and 1 = off). The leader is the alive major, met or not,
# producing the most besides us. Unlike the rank rule it is read EVERY turn
# from :data:`PRODUCTION_SHARE_TURN`, and it fires only after
# :data:`PRODUCTION_SHARE_TURNS` consecutive turns below the line, so a single
# record taken while a city changes hands does not end a game. Replayed over
# the 120 retained live games of 2026-10-22..26: from turn 50 with three turns
# running it retires 53 of 60 Immortal games (median turn 52) and 38 of 60
# Emperor games, and none of the best ones -- the Emperor domination win
# civvis-20261025T145013Z and the Immortal near misses 213230Z (7 capitals),
# 231506Z (10 cities taken) and 20261026T014409Z (3 of 4 capitals) never stood
# three turns under a third of the leader from turn 50 on. Before turn 50 the
# line is noise: at turn 30 it would have retired 95% of Immortal games,
# 231506Z among them (one turn under, at 41).
#
# Operator 2026-10-26, later: "lets change the autorestart to 4x prod of the
# leader, not 3x" and "applied only after turn 80 too" -- the first turn is
# CIVVIS_RESTART_BELOW_LEADER_PRODUCTION_FROM_TURN in the same policy file
# (unset or invalid = :data:`PRODUCTION_SHARE_TURN`).
PRODUCTION_SHARE_TURN = 50
PRODUCTION_SHARE_TURNS = 3
PRODUCTION_SHARE = PolicyNumber(
    "CIVVIS_RESTART_BELOW_LEADER_PRODUCTION", parse_share, lambda share: 0 <= share < 1,
    "not a share strictly between 0 and 1 such as 1/3 or 0.3333", default=0.0)
PRODUCTION_SHARE_FROM = PolicyNumber(
    "CIVVIS_RESTART_BELOW_LEADER_PRODUCTION_FROM_TURN", int, lambda turn: turn >= 1,
    f"not a turn number; the rule reads from turn {PRODUCTION_SHARE_TURN}",
    default=PRODUCTION_SHARE_TURN)


def production_share_reading(event: dict, share: float,
                             from_turn: int = PRODUCTION_SHARE_TURN) -> dict | None:
    """Our Production as a share of the leader's, or None when this is no reading.

    Returns a dict with `rule: "production_share"` for every READABLE agent
    turn record at or after `from_turn` (`below` says whether
    our share is under `share`); `{"unreadable": True, ...}` for a qualifying
    record without our standing or any rival's; None for anything else. The run
    of turns below is `production_share_run`'s.
    """
    turn = _agent_turn(event, "turn")
    if turn is None or turn < from_turn:
        return None
    ours, others = _production_standing(event)
    if ours is None or not others:
        return {"rule": "production_share", "turn": turn, "unreadable": True}
    leader = max(sorted(others), key=lambda player: others[player])
    best = others[leader]
    ratio = ours / best if best > 0 else 1.0
    return {
        "rule": "production_share",
        "turn": turn,
        "ours": ours,
        "leader": leader,
        "leader_production": best,
        "share": round(ratio, 4),
        "line": round(share, 4),
        "below": ratio < share,
    }


def production_share_run(state: dict, reading: dict) -> int:
    """Count `reading` into the run of consecutive game turns below the line.

    One count per game turn however many records the turn carries; a turn at
    or above the line ends the run. Returns the run's length after `reading`.
    """
    if reading["turn"] == state.get("production_share_turn"):
        return state.get("production_share_run", 0)
    state["production_share_turn"] = reading["turn"]
    run = state.get("production_share_run", 0) + 1 if reading["below"] else 0
    state["production_share_run"] = run
    return run


# ★ A seat that leads a victory race is not retired on Production. Live 10-31
# (6p Continents, Diplomatic lane): civvis-20261031T015208Z-cont2 was retired
# at turn 187 on 19 Diplomatic Victory points against the best rival's 11
# (share 0.239), civvis-20261031T024232Z at turn 178 on 18 against 11 (share
# 0.228), each one Congress from the win. The share rule exists to end games
# we cannot win, and once a race is ours raw Production no longer says that.
# The lead is re-read from every `state` record, so a lead that lapses lets
# the running count retire the game on its next turn below the line.
RACE_LEAD_DVP = 10


def _race_points(record: object, key: str) -> float | None:
    return _metric(record.get(key)) if isinstance(record, dict) else None


def victory_race_lead(event: dict) -> dict | None:
    """The victory race this agent `state` record shows us leading, or None.

    Diplomatic: our Diplomatic Victory points are at least
    :data:`RACE_LEAD_DVP` and no met rival's are higher. Science: we hold at
    least half the science victory points we need and no met rival holds
    more. A record without our points, or without a readable rival, leads
    nothing, so an unreadable record never spares a game.
    """
    if event.get("kind") != "state" or event.get("ctx") != "agent":
        return None
    rivals = event.get("rivals")
    if not isinstance(rivals, list) or not rivals:
        return None
    turn = event.get("turn")
    for race, key, floor in (
        ("diplomatic", "dvp", RACE_LEAD_DVP),
        ("science", "science_victory_points",
         (_race_points(event, "science_victory_points_needed") or 0) / 2),
    ):
        ours = _race_points(event, key)
        theirs = [points for points in (_race_points(rival, key) for rival in rivals)
                  if points is not None]
        if ours is None or not theirs or floor <= 0 or ours < floor:
            continue
        best = max(theirs)
        if ours >= best:
            return {"race": race, "turn": turn, "ours": ours, "best_rival": best}
    return None


# ★ OPERATOR 2026-11-04: "if we lose our capital or one of our first 3 cities
# we should just restart the game".
#
# A third retire rule beside the two Production rules above, on the same
# retire path, turned on by CIVVIS_RESTART_ON_EARLY_CITY_LOST in
# ~/.civvis-verification-policy: the number of our first-founded cities it
# guards (3 = the capital and the next two we found; 0, absent, or not a
# whole number = off). It reads the `cities` list of every agent `state`
# record. A city joins the guard when it first appears in that list founded by
# us (`original_owner` is the owner of our original capital), in founding
# order (city id), until the guard holds the count. A guarded city that is
# missing from a later record -- captured, flipped by Loyalty, or razed -- is
# a loss, and the game is retired once the loss has held across two game
# turns, so one record taken while the export is partial does not end a game.
# No turn floor and no race-lead spare: the operator asked to "just restart".
EARLY_CITIES = PolicyNumber(
    "CIVVIS_RESTART_ON_EARLY_CITY_LOST", int, lambda count: count >= 0,
    "not a count of cities such as 3")


def _city_id(city: object) -> int | None:
    ident = city.get("id") if isinstance(city, dict) else None
    return ident if _is_whole(ident) else None


def _capital_founder(cities) -> int | None:
    """Our player id: the founder of the city that is our capital and an original one.

    An agent `state` record lists only our cities and names no player, so this
    is how the record says who we are. None until such a city is in the list.
    """
    for city in cities:
        if (isinstance(city, dict) and city.get("original_capital")
                and city.get("capital")):
            owner = city.get("original_owner")
            return owner if _is_whole(owner) else None
    return None


def early_city_reading(state: dict, event: dict, count: int) -> dict | None:
    """Fold one record into the early-city guard; a verdict once a loss holds.

    `state` carries the guard between records (`early_cities`, the founder in
    `early_city_owner`, a pending loss in `early_city_loss`). Returns None for
    anything that is not a readable agent `state` record or calls nothing,
    else `{"rule": "early_city_lost", "fires": True, ...}`.
    """
    turn = _agent_turn(event, "state")
    cities = event.get("cities")
    if turn is None or not isinstance(cities, list):
        return None
    held = {ident: city for city in cities
            if (ident := _city_id(city)) is not None}
    if not held:
        return None
    owner = state.get("early_city_owner")
    if owner is None:
        owner = _capital_founder(held.values())
        if owner is None:
            return None
        state["early_city_owner"] = owner
    guard = state.setdefault("early_cities", [])
    guarded = {entry["id"] for entry in guard}
    if len(guard) < count:
        for ident in sorted(held):
            if len(guard) >= count:
                break
            city = held[ident]
            if ident in guarded or city.get("original_owner") != owner:
                continue
            guard.append({"id": ident, "name": city.get("name"), "turn": turn,
                          "capital": bool(city.get("original_capital"))})
            guarded.add(ident)
    lost = [entry for entry in guard if entry["id"] not in held]
    if not lost:
        state.pop("early_city_loss", None)
        return None
    pending = state.get("early_city_loss")
    if not pending:
        state["early_city_loss"] = {"turn": turn,
                                    "ids": [entry["id"] for entry in lost]}
        return None
    if turn <= pending["turn"]:
        return None
    return {
        "rule": "early_city_lost",
        "turn": turn,
        "lost_turn": pending["turn"],
        "lost": [dict(entry) for entry in lost],
        "guarded": count,
        "held": len(held),
        "fires": True,
    }


# ★ A GAME THAT HAS LOST HALF ITS CITIES IS PLAYED OUT SLOWLY AND LOST. Lane
# rule of 2026-11-15, under the operator's goal of that day (more games is
# more tests): live civvis-20261115T075925Z lost five of six cities to a
# joint war on turns 112-123 and was still being played, one city left, at
# turn 129 of 250.
#
# The rule: once our city count has fallen by at least N from the most we
# have held this run AND stands at or below half of that peak, on records of
# `CITY_COLLAPSE_TURNS` game turns running, the game is retired. N is
# CIVVIS_RESTART_ON_CITY_COLLAPSE in ~/.civvis-verification-policy (3 = three
# cities lost; 0, absent, or not a whole number = off, the default). It reads
# the `cities` list of every agent `state` record, as the early-city rule
# does; every city we hold counts, captured ones included, and a record with
# an empty or unreadable list says nothing either way.
#
# Checked before it was built (per-turn city counts from the ledger branch):
# - 45 of the ladder's 62 wins have a city series (the other 17 predate the
#   branch). At N=3 the rule ends none of them: no winner ever stood below
#   75% of its peak, 13 ever lost a city, one lost two, none lost three.
#   Dropping N to 2, the share to two thirds or the run to two turns still
#   ends none.
# - 464 run segments of 2026-11-10..13 and 11-15 (one win among them): 80
#   lost three or more cities from their peak, the rule fires on 52 (11%),
#   at turn 129 in the median, and saves 1,022 turns (median 16, up to 96 a
#   game) and 85 minutes, 2.1% of those games' time in turns. After it fired
#   no game came back to within one city of its peak; four of the 52 ended
#   with more cities than they had when it fired.
CITY_COLLAPSE_SHARE = 0.5
CITY_COLLAPSE_TURNS = 3
CITY_COLLAPSE = PolicyNumber(
    "CIVVIS_RESTART_ON_CITY_COLLAPSE", int, lambda lost: lost >= 0,
    "not a count of cities such as 3")


def city_collapse_reading(state: dict, event: dict, lost: int) -> dict | None:
    """Fold one record into the city-collapse watch; a verdict once it holds.

    `state` carries the most cities held (`city_peak`) and the turn the
    collapse was first read (`city_collapse_since`) between records. Returns
    None for anything that is not a readable agent `state` record or calls
    nothing, else `{"rule": "city_collapse", "fires": True, ...}`.
    """
    turn = _agent_turn(event, "state")
    cities = event.get("cities")
    if turn is None or not isinstance(cities, list):
        return None
    held = len({ident for city in cities if (ident := _city_id(city)) is not None})
    if held == 0:
        return None
    peak = max(state.get("city_peak") or 0, held)
    state["city_peak"] = peak
    if peak - held < lost or held > CITY_COLLAPSE_SHARE * peak:
        state.pop("city_collapse_since", None)
        return None
    since = state.setdefault("city_collapse_since", turn)
    if turn - since + 1 < CITY_COLLAPSE_TURNS:
        return None
    return {
        "rule": "city_collapse",
        "turn": turn,
        "since": since,
        "peak": peak,
        "held": held,
        "lost": peak - held,
        "line": lost,
        "fires": True,
    }


# ★ OPERATOR 2026-11-09: "if we are targeting a religious victory, we should
# also restart if we lose our own religion as a religious victory will not
# happen then."
#
# Our religion is lost when no city anywhere follows it. The host's count covers
# foreign cities too (`cities_following_religion`, GetNumCitiesFollowingReligion),
# and with no following city we cannot buy another Missionary or Apostle of it.
# It only counts as lost after we have seen a follower, so the founding turn
# cannot trip it, and only after three game turns running, so one city flipping
# back and forth cannot. Applies to a seat whose target is the religious victory.
# On with CIVVIS_RESTART_ON_RELIGION_LOST=1 in the verification policy.
#
# ★ 2026-11-18: A RELIGION WITH SPREADERS IN THE FIELD IS NOT LOST YET. Russia
# civvis-20261118T092027Z was retired at turn 62, three turns after a rival's
# Missionaries took its three cities by a tie or one follower each (Tver 3
# against 3), with two Missionaries of its own faith holding four charges one
# and two tiles from Tver. The same game had read zero at turn 58 and had Tver
# back at 59. The rule is about a religion that cannot come back, and the one
# way back from zero is a charge already on the board: Faith is not one, because
# a city sells only its own majority's units. Before the rule existed, two games
# stayed at zero for 41 and 116 turns with 580 to 2,596 Faith banked and never
# had a follower again (civvis-20261109T073552Z, whose last two spreaders were
# gone within 25 turns, and 142418Z, which had none). Of the 18 games the rule
# has retired, the last board of five survives: three had no spreader left and
# two had spreaders (201821Z four units, 092027Z two with four charges).
#
# So the three-turn retire holds off while a Missionary or an Apostle of our
# religion still carries a spread charge, up to
# CIVVIS_RELIGION_LOST_WAIT_TURNS game turns at zero in all. The key's default
# is the same three turns, which is the rule as it was: a host that does not set
# it changes nothing. A game with no charge left still retires at three turns,
# and one whose last charge goes during the wait retires on that reading.
RELIGION_LOST_KEY = "CIVVIS_RESTART_ON_RELIGION_LOST"
RELIGION_LOST_TURNS = 3
RELIGION_LOST_WAIT = PolicyNumber(
    "CIVVIS_RELIGION_LOST_WAIT_TURNS", int, lambda turns: turns >= RELIGION_LOST_TURNS,
    f"not a count of turns of {RELIGION_LOST_TURNS} or more such as 12",
    default=RELIGION_LOST_TURNS)
RELIGION_SPREADER_KINDS = ("UNIT_MISSIONARY", "UNIT_APOSTLE")


def religion_spread_charges(event: dict, religion: str) -> int:
    """Spread charges our Missionaries and Apostles of `religion` hold in this record.

    A unit bought in a city another faith has taken carries that faith and is
    not counted. A unit whose record names no religion (an export older than
    the field) is counted: the wait errs toward not retiring.
    """
    units = event.get("units")
    if not isinstance(units, list):
        return 0
    charges = 0
    for unit in units:
        if not isinstance(unit, dict) or unit.get("kind") not in RELIGION_SPREADER_KINDS:
            continue
        if unit.get("religion") not in (None, "", religion):
            continue
        held = unit.get("spread_charges")
        if isinstance(held, int) and not isinstance(held, bool) and held > 0:
            charges += held
    return charges


def religion_lost_reading(state: dict, event: dict,
                          wait_turns: int = RELIGION_LOST_TURNS) -> dict | None:
    """Fold one record into the religion watch; a verdict once the loss holds.

    `wait_turns` is how long at zero the retire waits while a spreader of ours
    still holds a charge. The record that starts such a wait returns one
    non-firing note (`fires` False, `waiting` True) so the caller can say so.
    """
    if event.get("kind") != "state" or event.get("ctx") != "agent":
        return None
    turn = event.get("turn")
    religion = event.get("founded_religion")
    followers = event.get("cities_following_religion")
    if (not isinstance(turn, int) or isinstance(turn, bool) or not religion
            or not isinstance(followers, int) or isinstance(followers, bool)):
        return None
    if followers > 0:
        state["religion_followed"] = True
        state.pop("religion_lost_since", None)
        state.pop("religion_lost_waiting", None)
        return None
    if not state.get("religion_followed"):
        return None
    since = state.setdefault("religion_lost_since", turn)
    held = turn - since + 1
    if held < RELIGION_LOST_TURNS:
        return None
    charges = religion_spread_charges(event, religion)
    reading = {
        "rule": "religion_lost",
        "turn": turn,
        "lost_turn": since,
        "religion": religion,
        "spread_charges": charges,
        "fires": True,
    }
    if charges > 0 and held < wait_turns:
        if state.get("religion_lost_waiting"):
            return None
        state["religion_lost_waiting"] = True
        return {**reading, "fires": False, "waiting": True,
                "wait_until": since + wait_turns - 1}
    return reading


# ★ OPERATOR 2026-11-09: "if we are targeting a religious victory and don't
# found a religion, we should restart too". Same switch as the lost religion.
#
# We can no longer found one once the host reports the Prophet class exhausted
# and no Prophet of ours is pending. The class can read exhausted while a
# Prophet we already earned walks to its Holy Site (founded two turns later in
# civvis-20261109T022744Z), which is what `prophet_pending` covers; a record
# without that field says nothing. Held for the same three turns running.
PROPHET_CLASS = "GREAT_PERSON_CLASS_PROPHET"


def religion_never_founded_reading(state: dict, event: dict) -> dict | None:
    """Fold one record into the founding watch; a verdict once founding is closed."""
    if event.get("kind") != "state" or event.get("ctx") != "agent":
        return None
    turn = event.get("turn")
    exhausted = event.get("great_person_exhausted")
    # `founded_religion` is absent until we found one; `founded_religions`, the
    # whole world's list, is what shows the record carries religion data at all.
    if (not isinstance(turn, int) or isinstance(turn, bool)
            or not isinstance(event.get("founded_religions"), list)
            or not isinstance(exhausted, list)):
        return None
    if (event.get("founded_religion") or event.get("prophet_pending") is not False
            or PROPHET_CLASS not in exhausted):
        state.pop("no_religion_since", None)
        return None
    since = state.setdefault("no_religion_since", turn)
    if turn - since + 1 < RELIGION_LOST_TURNS:
        return None
    return {
        "rule": "religion_never_founded",
        "turn": turn,
        "lost_turn": since,
        "fires": True,
    }


# ★ OPERATOR 2026-11-09: "we should restart if we ever have 8 or more less
# cities than someone".
#
# Each agent `state` record carries our `public_stats.city_count` and each met
# rival's, which is that rival's whole empire, seen or not. A civilization we
# have not met is not in `rivals`, so it cannot trigger this. "Ever" is why one
# reading fires: no turn floor, no run of turns, no race-lead spare. A failed
# read is -1 and says nothing. On with CIVVIS_RESTART_CITY_DEFICIT=8 in the
# verification policy; 0 or absent is off.
#
# Replayed on the 74 games retained on 2026-11-09: it fires in 38, at a median
# of turn 138. None of the 74 was a win, so the replay cannot say what the rule
# would have done to a winning game.
CITY_DEFICIT = PolicyNumber(
    "CIVVIS_RESTART_CITY_DEFICIT", int, lambda deficit: deficit >= 0,
    "not a count of cities such as 8")


def _city_count(record: object) -> float | int | None:
    """The `public_stats.city_count` of a state record or rival; None when unread."""
    stats = record.get("public_stats") if isinstance(record, dict) else None
    return _metric(stats.get("city_count")) if isinstance(stats, dict) else None


def city_deficit_reading(event: dict, deficit: int) -> dict | None:
    """The verdict when this agent `state` record has a met rival `deficit` cities ahead."""
    turn = _agent_turn(event, "state")
    ours = _city_count(event)
    rivals = event.get("rivals")
    if turn is None or ours is None or not isinstance(rivals, list):
        return None
    readable = [rival for rival in rivals if _city_count(rival) is not None]
    if not readable:
        return None
    leader = max(readable, key=_city_count)
    most = _city_count(leader)
    if most - ours < deficit:
        return None
    return {
        "rule": "city_deficit",
        "turn": turn,
        "ours": ours,
        "leader": leader.get("civ"),
        "leader_cities": most,
        "deficit": most - ours,
        "fires": True,
    }


# ★ OPERATOR 2026-11-10: "restart when we know we are not going to win; play
# games out until then", on the Domination-only Deity seat.
#
# A Domination win takes every rival major's ORIGINAL capital, and a rival's
# Science victory lands around Online turn 175-195. A game that holds none of
# those capitals by Online turn ~100 has not started the conquest it must finish
# by then, yet it played on to about turn 185. The agent `state` record lists
# only our cities; one with `original_capital` (`IsOriginalCapital`) founded by
# another player (`original_owner`, `GetOriginalOwner`) is a capital we took. We
# are the founder of our own capital (`_capital_founder`, as in
# `early_city_reading`), and a founder seen in `minors` is a city-state, whose
# capital does not count toward Domination (as in `civ6_ladder.conquest_marks`).
# From the policy's turn -- an Online turn, scaled to the game's speed by
# `online_turns` -- three readable game turns running with none held retire the
# game. A record without the city fields is not evidence either way, and holding
# a rival capital again clears the count. Applies to a seat whose target is the
# domination victory. On with CIVVIS_RESTART_DOMINATION_NO_CAPITAL_FROM_TURN=100
# in the verification policy; 0 or absent is off.
#
# ⚠ The turn is the operator's Deity call, not a law of the game. In the ledger
# on 2026-11-10, 8 of the 9 Conquest wins (King and Emperor, Online, won at
# t181-t255) took their first rival capital after turn 100 (t104-t177; the
# other at t87). The 11 Deity Domination-lane games that reached turn 100 held
# none by then and won none.
#
# ★ A game that is level on techs is not retired. Live Deity Gran Colombia
# civvis-20261112T002140Z (four players, Pangaea, Online) was retired at turn
# 152 holding 51 techs against the best rival's 54, 11 cities against 9, 6 and
# 5, and 0.9 times the power of the rival it was fighting: the strongest seat
# of some fifty games that day. CIVVIS_RESTART_DOMINATION_NO_CAPITAL_LEVEL_TECHS
# is the share of the best rival's tech count at which the game plays on (0.85
# spares that game; the usual retired game stood at 0.55); 0 or absent keeps
# the rule unconditional. A record without the tech counts is not level.
DOMINATION_NO_CAPITAL_TURNS = 3
DOMINATION_NO_CAPITAL_FROM = PolicyNumber(
    "CIVVIS_RESTART_DOMINATION_NO_CAPITAL_FROM_TURN", int, lambda turn: turn >= 0,
    "not a turn number such as 100")
DOMINATION_NO_CAPITAL_LEVEL = PolicyNumber(
    "CIVVIS_RESTART_DOMINATION_NO_CAPITAL_LEVEL_TECHS", float, lambda share: 0 <= share <= 2,
    "not a share such as 0.85", default=0.0)


def tech_standing(event: dict) -> tuple[int, int] | None:
    """Our tech count and the best met rival's in one `state` record; None if unreadable.

    `rivals` lists the majors we have met, so with none met, or none whose
    `techs` count reads above 0, there is no standing to speak of.
    """
    ours = event.get("techs")
    rivals = event.get("rivals")
    if not isinstance(ours, list) or not isinstance(rivals, list):
        return None
    counts = [rival.get("techs") for rival in rivals if isinstance(rival, dict)]
    counts = [count for count in counts if _is_whole(count) and count > 0]
    return (len(ours), max(counts)) if counts else None


def _rival_capitals_held(state: dict, event: dict) -> int | None:
    """How many rival majors' original capitals we hold; None when the record cannot say.

    `state` carries our player (`domination_owner`) and the city-states seen
    (`domination_minors`) from one record to the next.
    """
    cities = event.get("cities")
    if not isinstance(cities, list) or not cities:
        return None
    minors = state.setdefault("domination_minors", [])
    for minor in event.get("minors") or []:
        player = minor.get("player") if isinstance(minor, dict) else None
        if _is_whole(player) and player not in minors:
            minors.append(player)
    founders = []
    for city in cities:
        if not isinstance(city, dict) or not isinstance(city.get("original_capital"), bool):
            return None
        if city["original_capital"]:
            if not _is_whole(city.get("original_owner")):
                return None
            founders.append(city["original_owner"])
    owner = state.get("domination_owner")
    if owner is None:
        owner = _capital_founder(cities)
        if owner is not None:
            state["domination_owner"] = owner
        elif founders:
            return None  # our own capital cannot be told from one we took
    return sum(1 for founder in founders if founder != owner and founder not in minors)


def domination_no_capital_reading(state: dict, event: dict,
                                  from_turn: int, level_techs: float = 0.0) -> dict | None:
    """Fold one record into the no-capital watch; a verdict once the run holds.

    `level_techs` above 0 spares a game whose tech count is at least that share
    of the best rival's (`tech_standing`): the run of turns is cleared.

    `from_turn` is already at the game's speed (see `online_turns`). `state`
    carries the run of game turns with no rival capital held
    (`domination_no_capital`). Returns None for anything that is not a readable
    agent `state` record or calls nothing, else
    `{"rule": "domination_no_capital", "fires": True, ...}`.
    """
    turn = _agent_turn(event, "state")
    held = None if turn is None else _rival_capitals_held(state, event)
    if held is None:
        return None
    if held:
        state.pop("domination_no_capital", None)
        return None
    if turn < from_turn:
        return None
    standing = tech_standing(event) if level_techs > 0 else None
    if standing is not None and standing[0] / standing[1] >= level_techs:
        state.pop("domination_no_capital", None)
        return None
    run = _count_turn(state, "domination_no_capital", turn)
    if run["turns"] < DOMINATION_NO_CAPITAL_TURNS:
        return None
    return {
        "rule": "domination_no_capital",
        "turn": turn,
        "since": run["since"],
        "from_turn": from_turn,
        "turns": run["turns"],
        "cities": len(event["cities"]),
        "fires": True,
    }


# ★ A SCIENCE-LANE GAME THIS FAR BEHIND ON TECHS IS OUT OF REACH. Lane rule of
# 2026-11-17, under the operator's rule of 2026-11-10 ("restart when we know
# we are not going to win; play games out until then"), for the seat whose
# target is the science victory.
#
# The reading is `tech_standing`, the one the Domination rule's level-game
# exemption already takes from every agent `state` record: the length of our
# `techs` list over the highest `techs` count among `rivals`, the majors we
# have met. From the policy's turn -- an Online turn, default
# :data:`SCIENCE_BEHIND_FROM_TURN`, scaled to the game's speed by
# `online_turns` -- :data:`SCIENCE_BEHIND_TURNS` readable game turns running
# with that share under the policy's line retire the game. A record at or
# above the line clears the count. One with no met rival, no rival count above
# 0 or no `techs` list is not evidence either way, so a seat that has met
# nobody is never retired by this rule.
#
# The line is CIVVIS_RESTART_SCIENCE_BEHIND_TECHS in
# ~/.civvis-verification-policy (a share strictly between 0 and 1 such as
# 0.70; 0, absent or anything else = off, the default), and the first turn is
# CIVVIS_RESTART_SCIENCE_BEHIND_FROM_TURN (unset or invalid =
# :data:`SCIENCE_BEHIND_FROM_TURN`). Both are read from the file at game
# start, like every retire key here; no launcher forwards them.
SCIENCE_BEHIND_FROM_TURN = 150
SCIENCE_BEHIND_TURNS = 3
SCIENCE_BEHIND = PolicyNumber(
    "CIVVIS_RESTART_SCIENCE_BEHIND_TECHS", float, lambda share: 0 <= share < 1,
    "not a share strictly between 0 and 1 such as 0.70", default=0.0)
SCIENCE_BEHIND_FROM = PolicyNumber(
    "CIVVIS_RESTART_SCIENCE_BEHIND_FROM_TURN", int, lambda turn: turn >= 1,
    f"not a turn number; the rule reads from turn {SCIENCE_BEHIND_FROM_TURN}",
    default=SCIENCE_BEHIND_FROM_TURN)
#: Diplomatic Victory points at or above which the rule waits (0, unset or not
#: a whole number = never). A Science seat racing the Congress
#: (`science-seat-races-the-congress`) has a second road, and the rule read
#: only techs. Live Deity 2026-11-18 (session -7f's read of 83 games): the eight
#: seats it retired held 5-12 points at turn 150, three of them 10-12; the six
#: Diplomatic winners held 7-12, and every Science seat that reached turn 150
#: on 11-12 points and was not retired won Diplomatic (Russia t172, Rome t154,
#: Korea t174, Arabia t196). Seats on 10+ at turn 150, any lane: 5 wins, 10
#: losses, 4 retired, against about 1 in 7 overall.
SCIENCE_BEHIND_SPARE_DVP = PolicyNumber(
    "CIVVIS_RESTART_SCIENCE_BEHIND_SPARE_DVP", int, lambda points: points >= 0,
    "not a count of Diplomatic Victory points such as 10")
#: The start-of-game line's few words of evidence; the counts and where they
#: were read are in `science_out_of_reach_reading`.
SCIENCE_BEHIND_EVIDENCE = ("on 2026-11-17 all 16 wins by Science victory in the ledger "
                           "had held 82% or more from turn 150")


def science_out_of_reach_reading(state: dict, event: dict,
                                 share: float, from_turn: int,
                                 spare_dvp: int = 0) -> dict | None:
    """Fold one record into the Science-lane tech watch; a verdict once the run holds.

    `share` is the policy's line (0 is off) and `from_turn` is already at the
    game's speed (see `science_out_of_reach_line`). `state` carries the run of
    game turns under the line (`science_out_of_reach`). Returns None for
    anything that is not a readable agent `state` record or calls nothing, else
    `{"rule": "science_out_of_reach", "fires": True, ...}` with the turn, our
    tech count, the best met rival's and the share.

    Where a line of 0.70 comes from. Read on 2026-11-17 from the 4,958 rows of
    ~/civvis-civ6-runs/civvis_ladder.jsonl (`tech_marks`: the first `state`
    frame at or after turn 150), then replayed through this function over each
    game's events on the ledger branch. Every game counted is Online speed.
    - All 16 wins by Science victory (9 King, 2 Emperor, 2 Immortal, 3 Deity;
      15 on six-player maps, one on a four-player map) held 0.82 or more at
      turn 150, and none opened a later turn under 0.82 before it won. The
      three Deity wins read 0.84, 0.84 and 0.95 at turn 150. The eight wins of
      any kind on the Science lane that have a reading held 0.83 or more.
      Replayed, the rule ends none of these games at any line up to 0.82.
    - Of 257 Deity and Immortal Science-lane losses, 175 reached turn 150
      with a reading: median 0.69, 91 (52%) under 0.70, 39 (22%) under 0.60.
      Replayed at 0.70 over the 174 with events, the rule ends 97 (56%), 84
      of them at turn 152, and saves 2,860 turns: 30 a retired game in the
      median, up to 64, 9% of all the turns those 174 games played.
    Sixteen wins are few, so 0.70 sits 0.12 under the lowest of them rather
    than at it.

    `spare_dvp` (policy `CIVVIS_RESTART_SCIENCE_BEHIND_SPARE_DVP`, 0 = never):
    a record whose `dvp` is at or above it clears the run and calls nothing,
    so a seat still on its Congress road plays it out; see
    :data:`SCIENCE_BEHIND_SPARE_DVP`.
    """
    turn = _agent_turn(event, "state")
    standing = None if turn is None or turn < from_turn else tech_standing(event)
    if standing is None:
        return None
    ours, best = standing
    dvp = event.get("dvp")
    on_the_congress_road = spare_dvp > 0 and _is_whole(dvp) and dvp >= spare_dvp
    if ours / best >= share or on_the_congress_road:
        state.pop("science_out_of_reach", None)
        return None
    run = _count_turn(state, "science_out_of_reach", turn)
    if run["turns"] < SCIENCE_BEHIND_TURNS:
        return None
    return {
        "rule": "science_out_of_reach",
        "turn": turn,
        "since": run["since"],
        "from_turn": from_turn,
        "turns": run["turns"],
        "techs": ours,
        "rival_techs": best,
        "share": round(ours / best, 4),
        "line": share,
        "fires": True,
    }


def _give_up(reading: dict, why: str, source: str) -> dict:
    """Say why the game is over and return the verdict."""
    print(f"[abandon] turn {reading['turn']}: {why} — retiring so the next game starts "
          f"({source})", flush=True)
    return reading


@dataclass(frozen=True)
class GiveUpRules:
    """The rules one live game is played under. The defaults are every rule off.

    Turns are Online turns; a rule scales them to `speed` where it reads them.
    """

    speed: str | None = None
    production_rank: int = 0
    production_share: float = 0.0
    production_share_from: int = PRODUCTION_SHARE_TURN
    early_cities: int = 0
    city_collapse: int = 0
    city_deficit: int = 0
    #: For a seat after the religious victory.
    religion_lost: bool = False
    religion_lost_wait: int = RELIGION_LOST_TURNS
    #: Arabia's Last Prophet arrives after the class closes.
    prophet_can_come_late: bool = False
    #: For a seat after the domination victory.
    no_capital_from: int = 0
    no_capital_level_techs: float = 0.0
    #: For a seat after the science victory.
    science_behind: float = 0.0
    science_behind_from: int = SCIENCE_BEHIND_FROM_TURN
    science_behind_spare_dvp: int = 0

    @classmethod
    def for_run(cls, args: argparse.Namespace, path: Path | None = None) -> GiveUpRules:
        """The rules `args` and the policy file ask for; a flag wins over the file."""
        def number(setting: PolicyNumber, flag: str | None = None):
            return setting.resolve(getattr(args, flag, None) if flag else None, path)

        religion_lost = getattr(args, "restart_on_religion_lost", None)
        if religion_lost is None:
            religion_lost = read_policy_value(RELIGION_LOST_KEY, path) == "1"
        victory = getattr(args, "civvis_victory", None)
        no_capital_from = number(DOMINATION_NO_CAPITAL_FROM,
                                 "restart_domination_no_capital_from_turn")
        science_behind = number(SCIENCE_BEHIND)
        return cls(
            speed=getattr(args, "speed", None),
            production_rank=number(PRODUCTION_RANK, "restart_below_production_rank"),
            production_share=number(PRODUCTION_SHARE, "restart_below_leader_production"),
            production_share_from=number(PRODUCTION_SHARE_FROM,
                                         "restart_below_leader_production_from_turn"),
            early_cities=number(EARLY_CITIES, "restart_on_early_city_lost"),
            city_collapse=number(CITY_COLLAPSE, "restart_on_city_collapse"),
            city_deficit=number(CITY_DEFICIT, "restart_on_city_deficit"),
            religion_lost=bool(religion_lost) and victory == "religious",
            religion_lost_wait=number(RELIGION_LOST_WAIT, "religion_lost_wait_turns"),
            prophet_can_come_late=str(getattr(args, "leader", None) or "").startswith(
                "LEADER_SALADIN"),
            no_capital_from=no_capital_from if victory == "domination" else 0,
            no_capital_level_techs=number(DOMINATION_NO_CAPITAL_LEVEL),
            science_behind=science_behind if victory == "science" else 0.0,
            science_behind_from=number(SCIENCE_BEHIND_FROM),
            science_behind_spare_dvp=number(SCIENCE_BEHIND_SPARE_DVP),
        )

    def announcements(self) -> list[str]:
        """What the start of a game says of the rules that are on."""
        said = []
        if self.production_rank:
            said.append(f"a game not top {self.production_rank} by Production at turn "
                        f"{PRODUCTION_RANK_TURN} is retired (operator 2026-10-08)")
        if self.production_share:
            said.append(
                f"a game whose Production stays under {self.production_share:.0%} of the "
                f"leader's for {online_turns(PRODUCTION_SHARE_TURNS, self.speed)} turns from "
                f"turn {online_turns(self.production_share_from, self.speed)} is retired "
                f"(operator 2026-10-26; {PRODUCTION_SHARE_TURNS} from turn "
                f"{self.production_share_from} at Online, scaled to {self.speed})")
        if self.early_cities:
            said.append(f"a game that loses its capital or one of the first {self.early_cities} "
                        "cities it founded is retired (operator 2026-11-04)")
        if self.city_collapse:
            said.append(
                f"a game that has lost {self.city_collapse} or more cities from its peak and "
                f"holds {CITY_COLLAPSE_SHARE:.0%} of that peak or fewer, for "
                f"{CITY_COLLAPSE_TURNS} turns running, is retired (lane rule 2026-11-15)")
        if self.city_deficit:
            said.append(f"a game {self.city_deficit} or more cities behind any rival we have met "
                        "is retired (operator 2026-11-09)")
        if self.religion_lost:
            said.append("a religious-victory game that cannot found a religion, or whose religion "
                        f"has no followers, for {RELIGION_LOST_TURNS} turns running is retired "
                        "(operator 2026-11-09)")
            if self.religion_lost_wait > RELIGION_LOST_TURNS:
                said.append("a lost religion with a Missionary or an Apostle of ours still holding "
                            f"a charge is given up to {self.religion_lost_wait} turns at zero "
                            "before that retire (2026-11-18)")
        if self.no_capital_from:
            said.append(
                "a domination game holding no rival original capital for "
                f"{DOMINATION_NO_CAPITAL_TURNS} turns running from turn "
                f"{online_turns(self.no_capital_from, self.speed)} is retired (operator "
                f"2026-11-10; from turn {self.no_capital_from} at Online, scaled to {self.speed})")
            if self.no_capital_level_techs:
                said.append(f"... unless it holds {self.no_capital_level_techs:.0%} of the best "
                            "rival's techs or more: a level game plays on")
        if self.science_behind:
            said.append(
                f"a science game holding under {self.science_behind * 100:g}% of the best met "
                f"rival's techs for {SCIENCE_BEHIND_TURNS} turns running from turn "
                f"{online_turns(self.science_behind_from, self.speed)} is retired (lane rule "
                f"2026-11-17: {SCIENCE_BEHIND_EVIDENCE}; from turn {self.science_behind_from} "
                f"at Online, scaled to {self.speed})")
            if self.science_behind_spare_dvp:
                said.append(f"... unless it holds {self.science_behind_spare_dvp} Diplomatic "
                            "Victory points or more: its Congress road plays out")
        return said

    def verdict(self, state: dict, event: dict) -> dict | None:
        """The verdict of the first rule this event says the game is lost by, or None."""
        for rule in (self._production_rank, self._production_share, self._early_city_lost,
                     self._city_collapse, self._religion_lost, self._religion_never_founded,
                     self._city_deficit, self._no_capital, self._science_out_of_reach):
            verdict = rule(state, event)
            if verdict is not None:
                return verdict
        return None

    @staticmethod
    def _readable(state: dict, reading: dict | None) -> bool:
        """Whether a Production reading can be judged; says once when it cannot."""
        if reading is None or not reading.get("unreadable"):
            return reading is not None
        noted = f"{reading['rule']}_unreadable"
        if not state.get(noted):
            state[noted] = reading["turn"]
            print(f"[policy] turn {reading['turn']}: the turn record has no production "
                  "standing; reading the next one", flush=True)
        return False

    def _production_rank(self, state: dict, event: dict) -> dict | None:
        if not self.production_rank or "production_rank" in state:
            return None
        reading = production_rank_reading(event, self.production_rank)
        if not self._readable(state, reading):
            return None
        state["production_rank"] = reading
        print(f"[policy] turn {reading['turn']}: our Production {reading['ours']} ranks "
              f"{reading['rank']} of {reading['majors']} majors (others {reading['others']}); "
              f"the restart line is top {self.production_rank}", flush=True)
        if not reading["fires"]:
            return None
        return _give_up(reading, f"not top {self.production_rank} by Production (rank "
                        f"{reading['rank']} of {reading['majors']})", "operator 2026-10-08")

    def _production_share(self, state: dict, event: dict) -> dict | None:
        if not self.production_share:
            return None
        reading = production_share_reading(
            event, self.production_share, online_turns(self.production_share_from, self.speed))
        if not self._readable(state, reading):
            return None
        run = production_share_run(state, reading)
        if run < online_turns(PRODUCTION_SHARE_TURNS, self.speed):
            return None
        lead = state.get("race_lead")
        if lead:
            self._spare_a_race_leader(state, reading, run, lead)
            return None
        reading["turns_below"] = run
        return _give_up(reading, f"our Production {reading['ours']} is {reading['share']:.0%} of "
                        f"the leader's {reading['leader_production']} (player "
                        f"{reading['leader']}), under {reading['line']:.0%} for {run} turns "
                        "running", "operator 2026-10-26")

    @staticmethod
    def _spare_a_race_leader(state: dict, reading: dict, run: int, lead: dict) -> None:
        """Note that a seat leading a victory race plays on; see `victory_race_lead`.

        The count runs on, so the game retires on the first turn below the
        line once the lead lapses.
        """
        turn = reading["turn"]
        spared = state.setdefault("race_lead_spared", {"first_turn": turn, "turns": 0})
        if spared.get("last_turn") == turn:
            return
        spared.update(last_turn=turn, turns=spared["turns"] + 1, **lead, share=reading["share"])
        print(f"[policy] turn {turn}: our Production is {reading['share']:.0%} of the leader's, "
              f"under {reading['line']:.0%} for {run} turns, but we lead the {lead['race']} race "
              f"({lead['ours']:g} against the best rival's {lead['best_rival']:g}) — not retiring",
              flush=True)

    def _early_city_lost(self, state: dict, event: dict) -> dict | None:
        reading = early_city_reading(state, event, self.early_cities) if self.early_cities else None
        if reading is None:
            return None
        names = ", ".join(str(entry.get("name") or entry["id"]) for entry in reading["lost"])
        return _give_up(reading, f"lost {names} (one of our first {self.early_cities} cities, "
                        f"held lost since turn {reading['lost_turn']})", "operator 2026-11-04")

    def _city_collapse(self, state: dict, event: dict) -> dict | None:
        reading = (city_collapse_reading(state, event, self.city_collapse)
                   if self.city_collapse else None)
        if reading is None:
            return None
        return _give_up(reading, f"{reading['held']} cities held of a peak of {reading['peak']} "
                        f"({reading['lost']} lost, at or below half since turn "
                        f"{reading['since']})", "lane rule 2026-11-15")

    def _religion_lost(self, state: dict, event: dict) -> dict | None:
        reading = (religion_lost_reading(state, event, self.religion_lost_wait)
                   if self.religion_lost else None)
        if reading is None:
            return None
        gone = f"no city has followed {reading['religion']} since turn {reading['lost_turn']}"
        if reading.get("waiting"):
            print(f"[hold] turn {reading['turn']}: {gone}, but {reading['spread_charges']} spread "
                  "charge(s) of it are still on the board — the retire waits until turn "
                  f"{reading['wait_until']} (2026-11-18)", flush=True)
            return None
        return _give_up(reading, gone, "operator 2026-11-09")

    def _religion_never_founded(self, state: dict, event: dict) -> dict | None:
        if not self.religion_lost or self.prophet_can_come_late:
            return None
        reading = religion_never_founded_reading(state, event)
        if reading is None:
            return None
        return _give_up(reading, "no religion founded and no Great Prophet left since turn "
                        f"{reading['lost_turn']}", "operator 2026-11-09")

    def _city_deficit(self, _state: dict, event: dict) -> dict | None:
        reading = city_deficit_reading(event, self.city_deficit) if self.city_deficit else None
        if reading is None:
            return None
        return _give_up(reading, f"{reading['ours']} cities against {reading['leader_cities']} for "
                        f"{reading['leader']}, {reading['deficit']} behind", "operator 2026-11-09")

    def _no_capital(self, state: dict, event: dict) -> dict | None:
        if not self.no_capital_from:
            return None
        reading = domination_no_capital_reading(
            state, event, online_turns(self.no_capital_from, self.speed),
            self.no_capital_level_techs)
        if reading is None:
            return None
        return _give_up(reading, f"no rival original capital held since turn {reading['since']} "
                        f"({reading['turns']} turns running from turn {reading['from_turn']})",
                        "operator 2026-11-10")

    def _science_out_of_reach(self, state: dict, event: dict) -> dict | None:
        if not self.science_behind:
            return None
        reading = science_out_of_reach_reading(
            state, event, self.science_behind,
            online_turns(self.science_behind_from, self.speed), self.science_behind_spare_dvp)
        if reading is None:
            return None
        return _give_up(reading, f"{reading['techs']} techs against the best met rival's "
                        f"{reading['rival_techs']} ({reading['share']:.0%}, under "
                        f"{reading['line'] * 100:g}% since turn {reading['since']})",
                        "lane rule 2026-11-17")
