#!/usr/bin/env python3
"""Read live science and culture pace and group retained runs without counting resumes as games.

Usage: python3 tools/civ6_race_audit.py RUN_DIR [RUN_DIR ...] --out report.json
Reads events.jsonl[.gz] and summary.json. Never starts or changes a game.
Milestones are first OBSERVATIONS, not inferred completion dates. Checkpoints
require a frame at the requested turn. Missing evidence stays unknown.
"""
from __future__ import annotations

import argparse
import gzip
import hashlib
import json
import math
import re
from collections import Counter
from pathlib import Path

TECHS = ("WRITING", "EDUCATION", "INDUSTRIALIZATION", "FLIGHT", "RADIO",
         "COMPUTERS", "CHEMISTRY", "ROCKETRY",
         "SATELLITES", "NANOTECHNOLOGY", "SMART_MATERIALS", "OFFWORLD_MISSION")
CIVICS = ("DRAMA_POETRY", "HUMANISM", "IDEOLOGY", "CONSERVATION", "COLD_WAR",
          "CULTURAL_HERITAGE", "SOCIAL_MEDIA")
PROJECTS = ("LAUNCH_EARTH_SATELLITE", "LAUNCH_MOON_LANDING", "LAUNCH_MARS_BASE",
            "LAUNCH_EXOPLANET_EXPEDITION")
CHECKPOINTS = (30, 60, 100, 150, 180, 200)


def events(path: Path):
    opener = gzip.open if path.suffix == ".gz" else open
    with opener(path, "rt") as handle:
        for line in handle:
            try:
                event = json.loads(line)
            except ValueError:
                continue  # a live writer may leave a partial final line
            if isinstance(event, dict):
                yield event


def event_path(run: Path) -> Path | None:
    return next((run / name for name in ("events.jsonl", "events.jsonl.gz")
                 if (run / name).is_file()), None)


def nonnegative(value):
    if type(value) is int and value >= 0:
        return value
    if type(value) is float and value >= 0 and math.isfinite(value):
        return value
    return None


def visitor_counts(state: dict) -> dict:
    # WorldRankings uses the highest rival team's domestic total plus one.
    # A reconstruction using just the rivals we have met can understate the gap.
    visitors = nonnegative(state.get("foreign_tourists"))
    required = nonnegative(state.get("culture_tourists_required")) or None
    return {"foreign_tourists": visitors, "culture_tourists_required": required,
            "visitors_short": max(0, required - visitors)
            if required is not None and visitors is not None else None}


def culture_progress(state: dict) -> dict:
    return {**visitor_counts(state),
            "tourism_per_turn": nonnegative(state.get("tourism_per_turn")),
            "faith": nonnegative(state.get("faith")),
            "faith_per_turn": nonnegative(state.get("faith_per_turn"))}


def standing_on_offer(unit: dict) -> bool:
    # SelectedUnit_Expansion2.lua:65-70 supplies the band's own highlights.
    # A band can knowingly pass one to seek a better performance level.
    name, plots = unit.get("rock_band_name"), unit.get("concert_plots")
    x, y = unit.get("x"), unit.get("y")
    return bool(isinstance(name, str) and name and not name.startswith("LOC_")
                and unit.get("promotions") and nonnegative(unit.get("moves"))
                and type(x) is int and type(y) is int and isinstance(plots, list)
                and any(isinstance(p, dict) and p.get("x") == x and p.get("y") == y
                        for p in plots))


def band_totals(band_turns: dict, concerts: dict, offers: set) -> dict:
    """Count distinct sightings before a first performance, including unfinished trips."""
    first_show = {}
    for turn, unit in concerts:
        first_show[unit] = min(turn, first_show.get(unit, turn))
    waits = [sum(t < first_show.get(unit, math.inf) for t in turns)
             for unit, turns in band_turns.items()]
    yields = [value for value in concerts.values() if value is not None]
    return {"bands_observed": len(band_turns),
            "bands_observed_without_concert": len(band_turns.keys() - first_show.keys()),
            "band_turns_before_first_concert": sum(waits),
            "longest_observed_wait": max(waits, default=None),
            "band_turns_on_offered_venue": len(offers),
            "band_turns_on_offer_without_concert": len(offers - concerts.keys()),
            "concerts_observed": len(concerts), "bands_performed": len(first_show),
            "concert_tourism_readings": len(yields),
            "concert_tourism_observed": sum(yields) if yields else None}


class ProductionAudit:
    """Find A → B → A on three consecutive opening boards of the same city.

    In Thebes on turns 53–58 of civvis-t12-20261206T073821Z a Library
    alternated with a Trader. Both retained their Production between orders.
    This measures changes of plan. A threat may justify an interruption.
    """

    def __init__(self):
        self.previous_turn = None
        self.previous = {}
        self.readable = False
        self.receipts = set()
        self.switches = {}

    def receipt(self, event):
        city, item = event.get("subject"), event.get("verb")
        if (event.get("order_kind") == "produce" and type(city) is int and city >= 0
                and isinstance(item, str) and item):
            self.receipts.add((event["turn"], city, item))

    def opening(self, turn, cities):
        current = {}
        for city in cities if isinstance(cities, list) else ():
            cid, head = city.get("id"), city.get("producing")
            paid = nonnegative(city.get("production_progress"))
            cost = nonnegative(city.get("production_cost"))
            if (type(cid) is not int or cid < 0 or not isinstance(head, str) or not head
                    or paid is None or cost is None or not 0 < paid < cost):
                continue
            self.readable = True
            current[cid] = (head, paid)
            if self.previous_turn != turn - 1 or cid not in self.previous:
                continue
            old, invested = self.previous[cid]
            quotes = city.get("buildable")
            if old == head or not isinstance(quotes, list):
                continue
            # The host quotes saved progress in buildable[].pr. A fresh copy
            # of a completed unit or project cannot establish a switch.
            banked = next((nonnegative(q.get("pr")) for q in quotes
                           if isinstance(q, dict) and q.get("t") == old), None)
            if banked is not None and banked >= invested:
                self.switches[turn - 1, cid] = old, head, banked, paid
        self.previous_turn, self.previous = turn, current

    def totals(self):
        if not self.readable or not self.receipts:
            return None
        confirmed = {key: change for key, change in self.switches.items()
                     if (*key, change[1]) in self.receipts}
        pairs, runs = Counter(), {}
        longest = None
        for (turn, city), (old, head, _, paid) in confirmed.items():
            prior = turn - 1, city
            before = confirmed.get(prior)
            if before is None or before[:2] != (head, old) or paid <= before[2]:
                continue
            pairs[tuple(sorted((old, head)))] += 1
            # A → B → A → B has two returns in a single run of three switches.
            length = runs[turn, city] = runs.get(prior, 1) + 1
            if longest is None or length > longest["switches"]:
                longest = {"first_turn": turn + 1 - length, "city": city,
                           "switches": length, "items": [old, head] if length % 2 else [head, old]}
        return {"paid_switches": len(confirmed), "reversals": sum(pairs.values()),
                "pairs": [{"items": list(items), "reversals": n} for items, n in pairs.most_common()],
                "longest": longest}


def race_totals(path: Path, *, rows=None) -> dict | None:
    first = last = None
    milestones, checkpoints, city_history = {}, {}, {}
    boosted = {"techs": set(), "civics": set()}
    completed = {"techs": set(), "civics": set()}
    boost_audit = {"techs": [], "civics": []}
    observed_turns = set()
    idle = set()
    economy = {}
    production = ProductionAudit()
    band_turns, concerts = {}, {}
    offers = set()
    at_cold_war = latest = None
    observations = events(path) if rows is None else rows
    for state in observations:
        turn = state.get("turn")
        if type(turn) is not int or turn < 0:
            continue
        # Verification names the order's turn and often arrives after the
        # next opening board. Collect it without rewinding the chronology.
        if state.get("kind") == "order_verified":
            production.receipt(state)
            continue
        if last is not None and turn < last:
            continue  # never merge a stale frame into the forward chronology
        if state.get("kind") == "rock_band_concert":
            # CivvisOnRockBandConcert only emits local results, even for a
            # retiring band. Ignore requests, timeouts and releases.
            unit, owner = state.get("unit"), state.get("owner")
            if type(unit) is int and unit >= 0 and type(owner) is int and owner >= 0:
                key = (turn, unit)
                if concerts.get(key) is None:
                    concerts[key] = nonnegative(state.get("tourism"))
            continue
        if state.get("kind") != "state":
            continue
        if first is None:
            first = turn
        last = turn
        observed_turns.add(turn)
        if turn not in economy:
            production.opening(turn, state.get("cities"))
            gold, gpt = state.get("gold"), state.get("gold_per_turn")
            economy[turn] = (gold, gpt)

        def mark(name):
            milestones.setdefault(name, {"observed_turn": turn,
                                          "present_at_first_frame": turn == first})

        for tree, field in (("techs", "boosted_techs"), ("civics", "boosted_civics")):
            if not isinstance(state.get(tree), list):
                continue
            boosted[tree].update(state.get(field) or [])
            known = set(state[tree])
            for node in sorted(known - completed[tree]):
                boost_audit[tree].append({"node": node, "observed_turn": turn,
                                         "boost_observed": node in boosted[tree],
                                         "present_at_first_frame": turn == first})
            completed[tree].update(known)
        for tech in TECHS:
            if "TECH_" + tech in (state.get("techs") or []):
                mark(tech.lower())
        for civic in CIVICS:
            if "CIVIC_" + civic in (state.get("civics") or []):
                mark(civic.lower())
        progress = culture_progress(state)
        latest = {"observed_turn": turn, **progress}
        if "cold_war" in milestones and at_cold_war is None:
            at_cold_war = latest
        if latest["foreign_tourists"]:
            mark("first_visitor")
        for unit in state.get("units") or []:
            if isinstance(unit, dict) and unit.get("kind") == "UNIT_ROCK_BAND":
                uid = unit.get("id")
                if type(uid) is int and uid >= 0:
                    mark("rock_band")
                    band_turns.setdefault(uid, set()).add(turn)
                    if standing_on_offer(unit):
                        offers.add((turn, uid))
        for project in PROJECTS:
            if "PROJECT_" + project in (state.get("science_projects") or []):
                mark(project.lower())
        if (state.get("science_victory_points_per_turn") or 0) > 1:
            mark("accelerated_flight")

        cities = state.get("cities")
        if not isinstance(cities, list):
            continue
        campuses = pads = libraries = theaters = amphitheaters = 0
        for city in cities:
            cid = str(city.get("id"))
            history = city_history.setdefault(cid, {"first_observed_turn": turn})
            for district in city.get("districts") or []:
                if not district.get("complete") or district.get("pillaged"):
                    continue
                kind = district.get("type")
                if kind in ("DISTRICT_CAMPUS", "DISTRICT_SEOWON", "DISTRICT_OBSERVATORY"):
                    campuses += 1
                    mark("campus")
                    history.setdefault("campus_observed_turn", turn)
                if kind == "DISTRICT_SPACEPORT":
                    pads += 1
                    mark("spaceport")
                    history.setdefault("spaceport_observed_turn", turn)
                if kind in ("DISTRICT_THEATER", "DISTRICT_ACROPOLIS"):
                    theaters += 1
                    mark("theater")
                    history.setdefault("theater_observed_turn", turn)
                    if ("BUILDING_AMPHITHEATER" in (city.get("buildings") or [])
                            and "BUILDING_AMPHITHEATER" not in (city.get("pillaged_buildings") or [])):
                        amphitheaters += 1
                        mark("amphitheater")
                        history.setdefault("amphitheater_observed_turn", turn)
            if "BUILDING_LIBRARY" in (city.get("buildings") or []):
                libraries += 1
                mark("library")
                history.setdefault("library_observed_turn", turn)
            if "producing" in city and not city["producing"]:
                idle.add((turn, cid))
        if len(cities) >= 2:
            mark("second_city")
        if turn in CHECKPOINTS and str(turn) not in checkpoints:
            checkpoints[str(turn)] = {
                "cities": len(cities), "campuses": campuses, "libraries": libraries,
                "operational_spaceports": pads, "science": state.get("science"),
                "culture": state.get("culture"),
                "theaters": theaters, "amphitheaters": amphitheaters,
                **progress,
                "gold": state.get("gold"), "gold_per_turn": state.get("gold_per_turn"),
                "military": state.get("military"),
                "production": (state.get("public_stats") or {}).get("production"),
                "techs": len(state["techs"]) if "techs" in state else None,
                "research": state.get("research"),
                "science_projects": state.get("science_projects"),
                "science_victory_points": state.get("science_victory_points"),
                "science_victory_points_per_turn": state.get("science_victory_points_per_turn"),
            }
    if first is None:
        return None
    if concerts:
        debut = min(turn for turn, _ in concerts)
        milestones["concert"] = {"observed_turn": debut, "present_at_first_frame": debut == first}
    return {"first_turn": first, "last_turn": last,
            "culture_race": {"at_cold_war": at_cold_war, "latest": latest,
                             **band_totals(band_turns, concerts, offers)},
            "observed_turns": len(observed_turns),
            "missing_turns": last - first + 1 - len(observed_turns),
            "milestones": milestones, "checkpoints": checkpoints,
            "cities": city_history, "idle_city_turns": len(idle),
            "production_reversals": production.totals(),
            "economy_observed_turns": sum(isinstance(gold, (int, float)) and
                                          isinstance(gpt, (int, float))
                                          for gold, gpt in economy.values()),
            "empty_treasury_deficit_turns": sum(isinstance(gold, (int, float)) and
                                               isinstance(gpt, (int, float)) and
                                               gold <= 0 and gpt < 0
                                               for gold, gpt in economy.values()),
            "boost_audit": boost_audit}


def game_key(summary: dict) -> str:
    # Only the launcher's established continuation suffix is normalized.
    # Capture-free attempt numbers remain distinct games.
    return summary.get("game_id") or re.sub(r"-cont\d+(?:-[\w-]+)?$", "",
                                             summary.get("tag", ""))


def cohort(summary: dict) -> dict:
    seat = summary.get("seat") or {}
    return {**{key: summary.get(key) for key in (
        "difficulty", "ruleset", "speed", "map_size", "max_turns",
        "victory_target", "modes", "genome_treatments", "mod_arms")},
        "leader": seat.get("leader"), "map": seat.get("map"),
        "players": seat.get("players"), "victories": seat.get("victories"),
        "revisions": sorted(summary.get("decider_revisions") or []),
        "binaries": sorted({b["binary_sha256"] for b in
                            summary.get("decider_binaries") or []
                            if b.get("binary_sha256")})}


def report(runs: list[Path]) -> dict:
    groups = {}
    for run in runs:
        summary = json.loads((run / "summary.json").read_text())
        path = event_path(run)
        reading = race_totals(path) if path else summary.get("race")
        groups.setdefault(game_key(summary), []).append((summary, reading))
    games = []
    for key, segments in groups.items():
        segments.sort(key=lambda pair: (pair[1] or {}).get("first_turn", 10**9))
        identities = [cohort(summary) for summary, _ in segments]
        encoded = {json.dumps(identity, sort_keys=True) for identity in identities}
        reasons = []
        if len(encoded) != 1:
            reasons.append("settings_or_controller_changed")
        identity = identities[0]
        if any(identity.get(k) is None for k in identity) or not identity["binaries"]:
            reasons.append("missing_provenance")
        if len(identity["revisions"]) != 1 or len(identity["binaries"]) != 1:
            reasons.append("controller_not_frozen")
        if not all(s.get("configured") for s, _ in segments):
            reasons.append("unverified_settings")
        if not segments[0][1] or segments[0][1]["first_turn"] > 1:
            reasons.append("opening_not_retained")
        terminals = [s for s, _ in segments if
                     (s.get("outcome") or {}).get("kind") == "victory" or
                     ((s.get("outcome") or {}).get("kind") == "defeat" and
                      (s.get("outcome") or {}).get("ours"))]
        if not terminals:
            reasons.append("no_game_outcome")
        elif len(terminals) > 1:
            reasons.append("multiple_terminal_segments")
        elif terminals[0]["outcome"].get("kind") == "victory" and not isinstance(
                terminals[0]["outcome"].get("won"), bool):
            reasons.append("unknown_winner")
        games.append({"game": key, "segments": [s.get("tag") for s, _ in segments],
                      "eligible": not reasons, "exclusions": reasons,
                      "cohort": hashlib.sha256(json.dumps(identity, sort_keys=True).encode()).hexdigest(),
                      "identity": identity,
                      "outcome": terminals[-1].get("outcome") if terminals else None,
                      "readings": [r for _, r in segments]})
    cohorts = {}
    for game in games:
        group = cohorts.setdefault(game["cohort"], {
            "identity": game["identity"], "eligible_games": 0,
            "excluded_games": 0, "wins": 0, "losses": 0})
        if not game["eligible"]:
            group["excluded_games"] += 1
            continue
        group["eligible_games"] += 1
        outcome = game["outcome"]
        won = outcome.get("kind") == "victory" and outcome.get("won") is True
        group["wins" if won else "losses"] += 1
    for group in cohorts.values():
        group["win_rate"] = (group["wins"] / group["eligible_games"]
                             if group["eligible_games"] else None)
    return {"games": games, "cohorts": cohorts, "game_count": len(games),
            "eligible_games": sum(g["eligible"] for g in games)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("runs", nargs="+", type=Path)
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    text = json.dumps(report(args.runs), indent=2, sort_keys=True) + "\n"
    if args.out:
        args.out.write_text(text)
    else:
        print(text, end="")


if __name__ == "__main__":
    main()
