"""Predeclare, play and audit paired simulator games. See docs/CPL_FFA_SERIES.md."""

from __future__ import annotations

import argparse
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from functools import lru_cache
import json
import math
import os
from pathlib import Path
import re
from statistics import mean, median
import subprocess
import sys
from tempfile import NamedTemporaryFile

from .cpl_draft import require
from .cpl_records import digest
from . import ffa_draft as draft, ffa_openings as audit


MAPS = ("pangaea", "lakes", "seven_seas", "rich_highlands", "continents_islands",
        "highlands", "east_west", "primordial", "rich_riverlands", "tilted_axis")
FIELDS = (
    "tourist siege moonshot holy jack holy moonshot siege tourist",
    "jack jack jack siege tourist moonshot holy swing foundry",
    "tourist foundry siege moonshot tourist siege moonshot jack tourist",
)
POOLS = {
    "mixed": FIELDS,
    "industry": ("foundry moonshot " * 4 + "foundry", "moonshot foundry " * 4 + "moonshot"),
    "pressure": ("ffa-raid foundry moonshot holy ffa-raid jack tourist siege foundry",),
    "practice": (" ".join(["ffa"] * 9),),
}
DRAFTS = ("random", "unrestricted", "two_leader_bans", "two_civilization_bans", "public_pressure")
VICTORIES = ("culture", "science", "religious", "domination", "diplomatic", "score")
ARMS = ("reference", "candidate")
DIAGNOSTICS = ("planned", "applied", *audit.COUNTS)
FOCAL = ("orders", "submitted", "committed", "dropped", "skipped", "rebound")


@lru_cache(maxsize=None)
def lineup(terrain, exercise):
    """Pick from public map and bans, before generating any land."""
    first = draft.recommend(terrain)
    leaders = [first["pick"], first["backups"][0]]
    if exercise == "two_civilization_bans":
        second = first["civilization_backups"][0]
        bans = [draft.CIVILIZATIONS[key] for key in (first["pick"], second)]
    else:
        bans = [] if exercise == "unrestricted" else leaders
    known = []
    if exercise == "public_pressure":
        coastal = "coast" in draft.MAPS[terrain].terrain
        known.append((7, "LEADER_HARDRADA" if coastal else "LEADER_TOMYRIS"))
    picks = draft.recommend(terrain, bans=bans, known=known)
    require(picks["seats"] is not None, "draft did not fill ten seats")
    return tuple(picks["seats"])


def turn_limit(turn, limit, seconds_per_order):
    """Use only the regular Multiplayer Helper base clock, the same for every seat."""
    if seconds_per_order is None:
        return limit
    clock = ((5, 30), (10, 35), (20, 45), (30, 65), (50, 70), (75, 75), (100, 80))
    seconds = next((s for last, s in clock if turn <= last), 85)
    return (seconds - 6) // seconds_per_order  # one second for planning and five for overhead


def checked_limit(entry, limit, seconds_per_order):
    expected = turn_limit(entry["turn"], limit, seconds_per_order)
    if seconds_per_order is None:
        require("input_limit" not in entry, "unexpected per-turn input limit")
    else:
        require(audit.natural(entry.get("input_limit")) and entry["input_limit"] == expected,
                "incorrect per-turn input limit")
    return expected


def fixtures(options):
    """Every ten trials cover the table. Each map visits all seats every 100."""
    for i in range(options["pairs"]):
        lap, slot = divmod(i, len(MAPS))
        # The executable chooses which arm goes first by seed parity.
        # Shift the map order every two laps so that no map always runs
        # the same arm first. A map/seat pair repeats after ten laps in
        # the opposite parity slot.
        index = (slot + lap // 2) % len(MAPS)
        terrain = MAPS[index]
        seat = (7 * index + 3 * lap) % 10
        pool = POOLS[options.get("field", "mixed")]
        field = pool[(index + lap) % len(pool)].split()
        shift = (index + 2 * lap) % len(field)
        field = field[shift:] + field[:shift]
        match = dict(map=terrain, seat=seat, seed=options["seed"] + i,
                     reference=options["reference"], candidate=options["candidate"],
                     refuse=options["refuse"], through=options["through"])
        exercise = options["draft"]
        if exercise != "random":
            seats = lineup(terrain, exercise)
            match["leaders"] = ",".join(seats[-seat:] + seats[:-seat])
            if exercise == "public_pressure":
                # Skip the focal seat in the command's opponent list.
                enemy = (seat + 7) % 10
                field[enemy - int(enemy > seat)] = "ffa-raid"
        if options["order_limit"] is not None:
            match["order-limit"] = options["order_limit"]
        if "seconds_per_order" in options:
            match["seconds-per-order"] = options["seconds_per_order"]
        if options.get("audit_builders"):
            match["audit-builders"] = True
        match["opponents"] = ",".join(field)
        yield match


def plan(binary_hash, *, candidate, seed, pairs, reference="jack", draft="random",
         refuse=None, through=None, order_limit=None, seconds_per_order=None,
         field="mixed", audit_builders=False):
    require(audit.valid_hash(binary_hash), "expected a SHA-256 of the executable")
    require(audit.natural(seed) and audit.natural(pairs) and 1 <= pairs <= 10000
            and seed + pairs <= 2**64, "invalid size or seed range")
    require(field in POOLS, "unknown opponent field")
    require(draft in DRAFTS and refuse in (None, "luxuries", "pacts", "both"), "invalid conditions")
    require(through is None or audit.natural(through) and 1 <= through <= 250, "invalid cutoff")
    require(order_limit is None or audit.natural(order_limit) and order_limit > 0, "invalid input limit")
    require(all(re.fullmatch(r"[a-z][a-z0-9-]*", agent) for agent in (reference, candidate)), "invalid player")
    options = dict(candidate=candidate, reference=reference, seed=seed, pairs=pairs,
                   draft=draft, refuse=refuse, through=through, order_limit=order_limit)
    if seconds_per_order is not None:
        require(order_limit is None and audit.natural(seconds_per_order) and 1 <= seconds_per_order <= 24,
                "expected 1–24 seconds per order without a fixed order limit")
        options["seconds_per_order"] = seconds_per_order
    if field != "mixed":
        options["field"] = field
    require(type(audit_builders) is bool, "invalid builder review option")
    if audit_builders:
        options["audit_builders"] = True
    return dict(format="civvis-ffa-series-1", executable=binary_hash,
                options=options, games=list(fixtures(options)))


def read_pair(data, game, binary_hash):
    """Accept exactly the two predeclared arms from the same executable."""
    rows = [audit.decode(line) for line in data.splitlines() if line.strip()]
    require([r["arm"] for r in rows] == list(ARMS), "expected reference then candidate")
    arms = dict(zip(ARMS, rows))
    audit.check_pair(arms)
    require(("ages" in rows[0]) == ("ages" in rows[1]), "different opening records")
    require(("market" in rows[0]) == ("market" in rows[1]), "different market records")
    limit = game.get("order-limit")
    pace = game.get("seconds-per-order")
    if "seconds-per-order" in game:
        require("order-limit" not in game and audit.natural(pace) and 1 <= pace <= 24, "invalid pacing")
    for arm, row in arms.items():
        require(row["format"] == audit.SIM and row["agent"] == game[arm], "wrong player")
        require(all(row[k] == game[k] for k in ("seed", "seat", "map")), "unexpected fixture")
        opponents = row["roster"].copy()
        opponents.pop(game["seat"])
        require(opponents == game["opponents"].split(","), "wrong opponents")
        if "leaders" in game:
            require(row["leaders"] == game["leaders"].split(","), "wrong draft")
        rules = row["settings"]
        if pace is None:
            require("seconds_per_order" not in rules, "unexpected pacing")
        else:
            require(audit.natural(rules.get("seconds_per_order")) and rules["seconds_per_order"] == pace
                    and "order_limit" in rules, "incorrect pacing")
        require(rules["visibility"] == "after_upkeep" and rules["binary_sha256"] == binary_hash
                and rules["refuse"] == game["refuse"] and rules.get("order_limit") == limit
                and rules["limit"] == 250 and rules["minors"] == 15 and rules["start"] == "balanced"
                and rules["resources"] == "bbm_abundant" and rules["minor_start"] == "settlers"
                and rules["capital_yields"] == "maximum"
                and rules["barbarians"] is False and rules["disasters"] == 0 and rules["world_age"] == "new"
                and rules["victories"] == dict.fromkeys(VICTORIES, True), "unexpected simulator conditions")
        require(all(type(v) is int and v == 0 for v in rules["bonuses"].values())
                and all(v is True for v in rules["victories"].values()), "invalid bonuses or victories")
        result = row["result"]
        # The cursor can stop at the winning seat. Unused plans for
        # later players then count as lost_seats even with no eliminations.
        orders = row["orders"]
        require(orders["aborted"] is False and all(audit.natural(orders[k]) for k in DIAGNOSTICS)
                and orders["applied"] + orders["dropped"] <= orders["planned"], "invalid host resolution")
        require(isinstance(row.get("planning"), list), "missing planning trace")
        check_budget(row, limit, pace)
        check_separation(row, limit, pace)
        previous = 0
        for call in row["planning"]:
            require(audit.natural(call["turn"]) and previous < call["turn"] <= result["turn"]
                    and audit.natural(call["elapsed_us"]), "invalid planning time")
            if "clock_seconds" in call:
                require(audit.natural(call["clock_seconds"]) and call["clock_seconds"] >= 30,
                        "invalid regular clock estimate")
            check_receipts(call, checked_limit(call, limit, pace))
            previous = call["turn"]
        check_reviews(row)
        if "market" in row:
            check_market(row)
        if "ages" in row or "pacts" in row:
            check_openings(row, game["refuse"])
        if game.get("audit-builders"):
            check_builders(row)
        else:
            require(row.get("builders") is None, "unexpected builder review")
        require(result["turn"] == 1 or previous > 0, "missing planning trace")
        if result["finished"]:
            require(result["victory"] in VICTORIES and result["turn"] <= (game["through"] or 250),
                    "invalid terminal result")
        else:
            require(result["victory"] is None and result["turn"] == game["through"], "unexpected cutoff")
        if game["refuse"] in ("luxuries", "both"):
            require(row["swaps"] == 0 and all(s["imports"] == 0 for s in row["samples"]), "unexpected swap")
        if game["refuse"] in ("pacts", "both"):
            require(all(s["friends"] == 0 for s in row["samples"]), "unexpected friendship")
    if game["reference"] == game["candidate"]:
        def play_only(record):
            calls = [{k: v for k, v in call.items() if k != "elapsed_us"} for call in record["planning"]]
            return {**record, "planning": calls, "arm": None}
        require(play_only(rows[0]) == play_only(rows[1]), "identical players diverged")
    return arms


def check_market(row):
    """Cross-check the all-seat observer against the focal plan and the game log."""
    kinds = {"proposal": "propose_deal", "peace_terms": "peace_terms",
             "swap": "trade", "other_trade": "trade"}
    require(isinstance(row["market"], list), "missing market counts")
    expected = Counter()
    for call in row["planning"]:
        for kind in set(kinds.values()):
            expected[kind, "committed"] += call["committed_by_kind"].get(kind, 0)
        for change in call["changes"]:
            kind = change["planned"]["type"]
            if kind in kinds.values() and change["outcome"] != "committed":
                expected[kind, change["outcome"]] += 1
    seen = set()
    trades = swaps = 0
    for item in row["market"]:
        key = item["kind"], item["direction"]
        require(key not in seen and key[0] in kinds and key[1] in ("outgoing", "incoming", "others")
                and all(audit.natural(item[k]) for k in ("committed", "dropped", "skipped"))
                and item["committed"] + item["dropped"] + item["skipped"] > 0,
                "invalid market entry")
        seen.add(key)
        if key[1] == "outgoing":
            for state in ("committed", "dropped", "skipped"):
                expected[kinds[key[0]], state] -= item[state]
        if key[1] != "others" and kinds[key[0]] == "trade":
            trades += item["committed"]
            if key[0] == "swap":
                swaps += item["committed"]
    require(not any(expected.values()), "market counts disagree with focal receipts")
    require(audit.natural(row["trades"]) and audit.natural(row["swaps"])
            and trades == row["trades"] and swaps == row["swaps"],
            "market counts disagree with settled trades")


def check_openings(row, refuse):
    """A treaty constrains a seat even if it expires between sampled turns."""
    require(isinstance(row.get("ages"), list) and isinstance(row.get("pacts"), list),
            "missing opening records")
    end = row["result"]["turn"]
    previous = {}
    last_turn = 0
    for event in row["pacts"]:
        turn, rival = event["turn"], event["rival"]
        require(audit.natural(turn) and max(1, last_turn) <= turn <= end
                and audit.natural(rival) and rival < 10 and rival != row["seat"]
                and type(event["alive"]) is bool, "invalid pact participant or turn")
        before, prior = previous.get(rival, (0, (None, None, None)))
        now = tuple(event[k] for k in ("friendship_until", "alliance_until", "peace_until"))
        require(turn > before and now != prior and (event["alive"] or not any(now))
                and all(v is None or audit.natural(v) and v > turn for v in now),
                "inconsistent pact change")
        require(refuse not in ("pacts", "both") or not any(now[:2]), "unexpected pact")
        previous[rival] = turn, now
        last_turn = turn

    turn = era = 0
    last = None
    for event in row["ages"]:
        t, world = event["turn"], event["world_era"]
        choices, left, age = event["dedications"], event["remaining"], event["age"]
        require(audit.natural(t) and turn < t <= end and audit.natural(world) and max(era, 1) <= world <= 2
                and age in ("dark", "normal", "golden", "heroic") and audit.natural(left)
                and isinstance(choices, list) and all(audit.identifier(k) for k in choices)
                and len(choices) == len(set(choices)) and len(choices) + left <= (3 if age == "heroic" else 1),
                "invalid age or dedication")
        if world == era:
            require(age == last["age"] and left < last["remaining"]
                    and set(last["dedications"]).issubset(choices), "inconsistent dedication choices")
        turn, era, last = t, world, event


def check_builders(row):
    units = set()
    policies = (None, "serfdom", "public_works")
    end = row["result"]["turn"]
    require(isinstance(row.get("builders"), list), "missing builder review")
    for unit in row["builders"]:
        pos = unit["pos"]
        require(audit.natural(unit["unit"]) and unit["unit"] not in units
                and audit.natural(unit["turn"]) and 1 <= unit["turn"] <= end
                and audit.natural(unit["charges"]) and unit["charges"] > 0
                and isinstance(pos, list) and len(pos) == 2 and all(type(i) is int for i in pos)
                and audit.identifier(unit["action"]) and isinstance(unit["jobs"], list)
                and all(unit[k] in policies for k in ("before", "after")), "invalid builder review")
        units.add(unit["unit"])
        last = unit["turn"]
        for job in unit["jobs"]:
            require(audit.natural(job["turn"]) and last <= job["turn"] <= end
                    and audit.identifier(job["job"]), "invalid builder job")
            last = job["turn"]


def check_receipts(call, limit):
    """Every submitted order has one outcome. ID changes can accompany a drop."""
    require(all(audit.natural(call[k]) for k in FOCAL)
            and call["submitted"] == min(call["orders"], limit or call["orders"])
            and call["submitted"] == call["committed"] + call["dropped"] + call["skipped"],
            "invalid receipt counts")
    for name, total in (("planned_by_kind", "orders"), ("committed_by_kind", "committed")):
        counts = call[name]
        require(isinstance(counts, dict) and all(audit.identifier(k) and audit.natural(v)
                                                 for k, v in counts.items())
                and sum(counts.values()) == call[total], "invalid order kinds")
    require(all(n <= call["planned_by_kind"].get(k, 0) for k, n in call["committed_by_kind"].items()),
            "unplanned committed order")
    previous = -1
    changes = Counter()
    require(isinstance(call["changes"], list), "missing receipt detail")
    for entry in call["changes"]:
        index, state = entry["index"], entry["outcome"]
        original, action = entry["planned"], entry["bound"]
        require(audit.natural(index) and previous < index < call["submitted"]
                and state in ("committed", "dropped", "skipped") and isinstance(original, dict)
                and audit.identifier(original.get("type")) and (action is None or
                    isinstance(action, dict) and original["type"] == action.get("type")),
                "invalid receipt detail")
        previous = index
        rebound = action is not None and action != original
        require((state != "committed" or rebound) and (state != "skipped" or action is None),
                "unexpected receipt detail")
        changes[state] += 1
        changes["rebound"] += int(rebound)
    require(all(changes[k] == call[k] for k in ("dropped", "skipped", "rebound")),
            "missing or extra receipt detail")
    receipt_balance(call)


def receipt_balance(call):
    """Account for every explicit index before matching other decisions by kind."""
    unchanged = Counter(call["committed_by_kind"])
    withheld = Counter(call["planned_by_kind"])
    withheld.subtract(unchanged)
    for change in call["changes"]:
        kind = change["planned"]["type"]
        # A remapped commitment is already in the total for this kind.
        # Dropped and skipped submissions must not be counted as withheld.
        counts = unchanged if change["outcome"] == "committed" else withheld
        counts[kind] -= 1
        require(counts[kind] >= 0, "receipt kind exceeds the reported count")
    return unchanged, withheld


def check_reviews(row):
    """An optional reason refers to the same submitted order as the host receipt."""
    notes = row.get("reviews", None if row["agent"] in ("ffa", "ffa-raid") else [])
    require(isinstance(notes, list), "missing decision review")
    calls = {c["turn"]: c for c in row["planning"]}
    last_turn = 0
    for note in notes:
        turn = note["turn"]
        require(audit.natural(turn) and turn in calls and turn >= last_turn,
                "invalid decision review turn")
        if turn != last_turn:
            call = calls[turn]
            changes = {e["index"]: e for e in call["changes"]}
            unchanged, withheld = receipt_balance(call)
            last_turn, previous = turn, -1
        order, index, planned = note["order"], note["index"], note["planned"]
        require(isinstance(order, dict) and audit.identifier(order.get("type"))
                and audit.identifier(note["reason"]) and type(planned) is bool,
                "invalid decision review")
        if planned:
            require(audit.natural(index) and previous < index < call["orders"] and note["error"] is None,
                    "duplicate or missing decision index")
            previous = index
        else:
            require(index is None and audit.identifier(note["error"]), "invalid planning refusal")
        submitted = planned and index < call["submitted"]
        require(note["submitted"] is submitted, "invalid decision submission")
        bound = state = success = None
        if submitted:
            change = changes.get(index)
            if change is not None:
                require(change["planned"] == order, "decision disagrees with receipt")
                bound, state = change["bound"], change["outcome"]
            else:
                bound, state = order, "committed"
                unchanged[order["type"]] -= 1
                require(unchanged[order["type"]] >= 0, "extra reviewed commitment")
            success = state == "committed"
        elif planned:
            withheld[order["type"]] -= 1
            require(withheld[order["type"]] >= 0, "extra withheld decision")
        require(note["bound"] == bound and note["committed"] is success and note["outcome"] == state,
                "invalid decision outcome")


def check_budget(row, limit, pace=None):
    if limit is None and pace is None:
        require(row.get("submissions") is None and row.get("calls_per_seat") is None, "unexpected input limit")
        return
    require(isinstance(row.get("submissions"), list) and isinstance(row.get("calls_per_seat"), list),
            "missing submission history")
    seen = {}
    totals = [0] * 10
    total = 0
    for step in row["submissions"]:
        turn, seat = step["turn"], step["seat"]
        require(audit.natural(turn) and 1 <= turn <= row["result"]["turn"]
                and audit.natural(seat) and seat < 10 and (turn, seat) not in seen
                and audit.natural(step["planned"]) and audit.natural(step["submitted"])
                and step["submitted"] == min(checked_limit(step, limit, pace), step["planned"]),
                "invalid input count")
        total += step["submitted"]
        seen[turn, seat] = step["planned"]
        totals[seat] += 1
    # Count actual calls. A civilization can be eliminated or return
    # after liberation. It need not get a turn in every cycle.
    counts = row["calls_per_seat"]
    require(counts == totals and all(audit.natural(c) for c in counts), "incomplete submission history")
    # The census includes the city-states as well.
    require(total <= row["orders"]["planned"], "input exceeds census")
    require(len(row["planning"]) == totals[row["seat"]] and
            all(seen.get((p["turn"], row["seat"])) == p["orders"] for p in row["planning"]),
            "inconsistent focal submission")
    if row["result"]["turn"] > 1:
        require(all((1, i) in seen for i in range(10)), "missing first turn")


def check_separation(row, limit, pace=None):
    seen = set()
    require(isinstance(row["separation"], list), "missing combat checks")
    for entry in row["separation"]:
        turn, seat = entry["turn"], entry["seat"]
        planned = len(entry["orders"])
        require(audit.natural(turn) and 1 <= turn <= row["result"]["turn"]
                and audit.natural(seat) and seat < 10 and (turn, seat) not in seen
                and isinstance(entry["orders"], list)
                and all(a["type"] in ("move", "move_to", "disband_unit") for a in entry["orders"])
                and audit.natural(entry["submitted"])
                and entry["submitted"] == min(planned, turn_limit(turn, limit, pace) or planned)
                and type(entry["cleared_in_plan"]) is bool and type(entry["matched_prefix"]) is bool,
                "invalid separation record")
        cleared = planned > 0 and entry["cleared_in_plan"] and entry["matched_prefix"] and entry["submitted"] == planned
        require(entry["review"] is (not cleared), "invalid separation review")
        seen.add((turn, seat))


def paired(outcomes):
    """Two-sided exact sign test on pairs where the focal winner flag changed."""
    counts = Counter(outcomes)
    gained, lost, both = (counts[k] for k in ("gained_first", "lost_first", "both_first"))
    n = gained + lost
    tail = sum(math.comb(n, k) for k in range(min(gained, lost) + 1))
    return dict(reference_first=both + lost, candidate_first=both + gained,
                gained=gained, lost=lost, net_firsts=gained - lost,
                exact_two_sided=min(1.0, 2 * tail / (1 << n)))


def receipt(root, i):
    return root / f"{i:04}.jsonl"


def load(root, expected):
    record = audit.decode((root / "series.json").read_text(encoding="utf-8"))
    require(audit.fingerprint(record) == expected, "series digest mismatch")
    require(record == plan(record["executable"], **record["options"]), "fixture list changed")
    return record


def review(root, expected):
    record = load(root, expected)
    seen = set()
    outcomes = []
    flags = []
    resolutions = []
    victories = {arm: Counter() for arm in ARMS}
    winners = {arm: Counter() for arm in ARMS}
    focal_victories = {arm: Counter() for arm in ARMS}
    timing = {arm: [] for arm in ARMS}
    available = {arm: [] for arm in ARMS}
    diagnostics = {arm: Counter() for arm in ARMS}
    focal = {arm: Counter() for arm in ARMS}
    decisions = {arm: {} for arm in ARMS}
    market = {arm: {} for arm in ARMS}
    market_rows = 0
    builders = {arm: Counter() for arm in ARMS}
    metrics = ("cities", "pop", "raw_prod", "sci", "cul", "happy", "cities_lost")
    samples = {turn: [] for turn in (30, 50, 80, 100)}
    games = record["games"]
    missing = []
    require(set(root.glob("*.jsonl")) <= {receipt(root, i) for i in range(len(games))}, "unplanned games")
    for i, game in enumerate(games):
        path = receipt(root, i)
        if not path.exists():
            missing.append(i)
            continue
        arms = read_pair(path.read_bytes(), game, record["executable"])
        opening = arms["reference"]["start_id"]
        require(opening not in seen, "repeated opening")
        seen.add(opening)
        outcomes.append(audit.outcome(arms))
        forced = {arm: row["orders"]["forced"] for arm, row in arms.items()}
        if any(forced.values()):
            # A mandatory city decision can be filled in by the host
            # even after a player's entire budget was consumed. There is
            # no player receipt to count for that extra action.
            resolutions.append(dict(fixture=i, **forced))
        flags.extend(dict(fixture=i, arm=arm, seat=entry["seat"], turn=entry["turn"])
                     for arm, row in arms.items() for entry in row["separation"] if entry["review"])
        for arm, row in arms.items():
            market_rows += int("market" in row)
            for item in row.get("market", []):
                group = market[arm].setdefault(item["direction"], {})
                group.setdefault(item["kind"], Counter()).update({
                    k: item[k] for k in ("committed", "dropped", "skipped")})
            for unit in row.get("builders") or ():
                policy = (unit["before"] or "neither") if unit["before"] == unit["after"] else "changed"
                builders[arm].update({policy: 1, "units": 1, "charges": unit["charges"], "jobs": len(unit["jobs"])})
            for note in row.get("reviews", []):
                state = note["outcome"] or ("withheld" if note["planned"] else "refused")
                decisions[arm].setdefault(note["reason"], Counter())[state] += 1
            timing[arm].extend(call["elapsed_us"] for call in row["planning"])
            for call in row["planning"]:
                focal[arm].update({k: call[k] for k in FOCAL})
                if call["submitted"] and "clock_seconds" in call:
                    left = max(0, call["clock_seconds"] * 1_000_000 - call["elapsed_us"])
                    available[arm].append(left / (1_000_000 * call["submitted"]))
            diagnostics[arm].update({k: row["orders"][k] for k in DIAGNOSTICS})
            if row["result"]["finished"]:
                result = row["result"]
                victories[arm][result["victory"]] += 1
                winners[arm][row["roster"][result["winner"]]] += 1
                if result["first"]:
                    focal_victories[arm][result["victory"]] += 1
        before, after = ({s["turn"]: s for s in arms[a]["samples"]} for a in ARMS)
        for t in samples.keys() & before.keys() & after.keys():
            samples[t].append({k: after[t][k] - before[t][k] for k in metrics})
    require(market_rows in (0, 2 * len(seen)), "inconsistent market coverage")
    summary = dict(digest=expected, review=flags, planned=len(games), recorded=len(seen), missing=missing,
                   market=market if market_rows else None,
                   incomplete_attempts=len(list(root.glob("*.partial"))),
                   forced_resolutions=resolutions, without_forced=None,
                   outcomes=Counter(outcomes), victories=victories, firsts=None,
                   winners=winners, focal_victories=focal_victories,
                   checkpoints={}, planning_us={}, seconds_per_submission={}, orders=diagnostics, focal_orders=focal,
                   decisions=decisions, builders=builders if record["options"].get("audit_builders") else None)
    for arm, calls in timing.items():
        if calls:
            calls.sort()
            summary["planning_us"][arm] = dict(calls=len(calls), median=median(calls),
                                                p95=calls[math.ceil(0.95 * len(calls)) - 1], peak=calls[-1])
            if "seconds_per_order" in record["options"]:
                summary["planning_us"][arm]["over_one_second"] = sum(t > 1_000_000 for t in calls)
        if intervals := sorted(available[arm]):
            summary["seconds_per_submission"][arm] = dict(
                turns=len(intervals), median=median(intervals), p05=intervals[math.ceil(0.05 * len(intervals)) - 1])
    for t, changes in samples.items():
        if changes:
            summary["checkpoints"][t] = dict(n=len(changes), delta={
                k: dict(mean=mean(r[k] for r in changes), median=median(r[k] for r in changes))
                for k in metrics})
    # Do not turn a development cutoff or a selected subset into a series result.
    if not missing and not flags and not summary["incomplete_attempts"] and record["options"]["through"] is None:
        summary["firsts"] = paired(outcomes)
        if resolutions:
            # Never replace the full comparison with a postgame subset.
            omit = {row["fixture"] for row in resolutions}
            rest = Counter(outcome for i, outcome in enumerate(outcomes) if i not in omit)
            summary["without_forced"] = dict(pairs=sum(rest.values()), outcomes=rest)
    return summary


def prepare(root, binary, **options):
    record = plan(digest(binary), **options)
    root.mkdir(mode=0o700, parents=True, exist_ok=False)
    (root / "series.json").write_text(json.dumps(record, indent=2) + "\n", encoding="utf-8")
    return audit.fingerprint(record)


def play_one(root, index, binary, game, binary_hash):
    path = receipt(root, index)
    command = [str(binary), "ffa", "--measure-time"]
    for key, value in game.items():
        if key == "audit-builders" and value is True:
            command.append("--audit-builders")
        elif value is not None:
            command.extend(("--" + key, str(value)))
    # Keep interrupted or invalid attempts for inspection. Never score a
    # truncated file and never overwrite a previously completed fixture.
    with NamedTemporaryFile(dir=root, prefix=f"{index:04}-", suffix=".partial", delete=False) as output:
        raw = Path(output.name)
        with raw.with_suffix(".stderr").open("xb") as errors:
            result = subprocess.run(command, stdout=output, stderr=errors, check=False)
        output.flush()
    require(result.returncode == 0, f"fixture {index} failed, inspect {raw.name} and its stderr")
    read_pair(raw.read_bytes(), game, binary_hash)
    os.link(raw, path)
    raw.unlink()
    if not raw.with_suffix(".stderr").stat().st_size:
        raw.with_suffix(".stderr").unlink()


def play(root, expected, binary, jobs):
    record = load(root, expected)
    require(jobs >= 1 and digest(binary) == record["executable"], "invalid jobs or changed executable")
    remaining = review(root, expected)["missing"]

    def run(i):
        play_one(root, i, binary.resolve(), record["games"][i], record["executable"])
        print(f"recorded fixture {i}", file=sys.stderr, flush=True)

    with ThreadPoolExecutor(jobs) as workers:
        # Finish at most the in-flight games after the first failure.
        for i in range(0, len(remaining), jobs):
            list(workers.map(run, remaining[i:i + jobs]))
    return review(root, expected)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    create = commands.add_parser("prepare")
    create.add_argument("root", type=Path)
    create.add_argument("binary", type=Path)
    create.add_argument("--seed", type=int, required=True)
    create.add_argument("--pairs", type=int, required=True)
    create.add_argument("--reference", default="jack")
    create.add_argument("--candidate", required=True)
    create.add_argument("--draft", choices=DRAFTS, default="random")
    create.add_argument("--field", choices=tuple(POOLS), default="mixed")
    create.add_argument("--refuse", choices=("pacts", "luxuries", "both"))
    budget = create.add_mutually_exclusive_group()
    budget.add_argument("--order-limit", type=int)
    budget.add_argument("--seconds-per-order", type=int, metavar="N",
                        help="allow 1–24 seconds per order against the regular base turn clock")
    create.add_argument("--audit-builders", action="store_true")
    create.add_argument("--through", type=int)
    for name in ("play", "review"):
        cmd = commands.add_parser(name)
        cmd.add_argument("root", type=Path)
        cmd.add_argument("--expect", required=True, dest="expected")
        if name == "play":
            cmd.add_argument("binary", type=Path)
            cmd.add_argument("--jobs", type=int, default=1)
    options = vars(parser.parse_args(argv))
    command = options.pop("command")
    try:
        if command == "prepare":
            print(prepare(**options))
            return 0
        report = (play if command == "play" else review)(**options)
        print(json.dumps(report, indent=2, sort_keys=True, allow_nan=False))
        return int(bool(report["missing"] or report["review"] or report["incomplete_attempts"]))
    except (OSError, ValueError, TypeError, AttributeError, KeyError, IndexError, OverflowError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    sys.exit(main())
