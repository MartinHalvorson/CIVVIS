#!/usr/bin/env python3
"""Where the science seat's turns go against the rival's Science victory.

WHY THIS EXISTS. `tools/clock_margin.py` says how far behind the rival's clock
our Science lane ends (one number per game). It does not say *where* the turns
were lost, and that is what an implementer needs to pick the first fix. This
tool splits one game's race into the three stretches a Science victory is made
of, for our seat and for the rival that won, from the same event log:

* **research**: turn 1 to the turn Rocketry is known (the first launch project
  and the Spaceport both wait for it);
* **launches**: Rocketry to the turn the Exoplanet Expedition is launched (the
  fourth launch: Earth Satellite, Moon Landing, Mars Base, Exoplanet; each one
  waits for its technology AND for a city's production);
* **flight**: the launch to the landing. The expedition needs
  `science_victory_points_needed` light years and flies 1 a turn; every laser
  station project adds 1 a turn. Ours is projected at the last speed seen when
  the game ended first; the winner's landing is the victory turn.

Under those three it prints what feeds them, so a slow stretch can be traced
to a cause: science and technologies at fixed turns against the best rival, the
game's own breakdown of where each city's science comes from
(`yield_sources.science`), Campuses and their buildings by turn, founding turns,
population and its caps, what production was spent on by phase, the technology
order (what was researched off the road to Rocketry, what was not boosted,
turns with nothing in research), the policy cards and governor that carry
science, and each launch project's start, finish and city.

What it reads: `events.jsonl` or `events.jsonl.gz` of a run (the `state` frame
the control mod exports every turn: `cities[]`, `techs`, `boosted_techs`,
`research_tree`, `science_projects`, `science_victory_points*`, `policies`,
`governors`, `rivals[]` with `tech_names`, `science`, `science_projects`,
`public_stats`; verified `research`, `purchase` and `gp_recruit` orders; `gp`,
`improved`, `victory`). With `--root --lane`, `summary.json` beside the log
names the run's lane. It never starts or changes a game.

Readings are OBSERVATIONS at the opening board of a turn: "Rocketry t134" means
the first board that listed it. A rival's technologies are visible only from
the turn we met it; a technology it already had at that first sight is marked
`"at_first_sight": true` and its turn is an upper bound. A rival's Spaceport is
not on our boards at all. Where a game ended before a stretch was reached the
stretch is None, never a guess; the batch table says how many games each
median stands on.

`tools/civ6_race_audit.py` reads some of the same milestones to group retained
runs into cohorts for a win-rate comparison; this tool is the decomposition of
one race and of a batch of them, and shares no number with a direction doc.

Usage::

    python3 tools/science_race.py RUN_DIR_OR_EVENTS [...]   # one game: its timeline
    python3 tools/science_race.py --root RUNS_DIR            # a batch: the tables
    python3 tools/science_race.py --json RUN_DIR ...         # every reading, as JSON
    python3 tools/science_race.py --root RUNS_DIR --lane science --timeline
"""

from __future__ import annotations

import argparse
import gzip
import json
import re
import statistics
import sys
from collections import Counter, defaultdict
from pathlib import Path
from typing import Iterable, Iterator

#: The turns the trajectory is read at (Online speed; a game that ends before
#: one simply has no row for it).
MARKS = (50, 75, 100, 125, 150, 175)

#: The four launches of the Gathering Storm space race, in order, with the
#: technology each waits for (`Projects.PrereqTech`), and the two laser
#: stations that speed the expedition.
LAUNCHES = (
    ("PROJECT_LAUNCH_EARTH_SATELLITE", "TECH_ROCKETRY"),
    ("PROJECT_LAUNCH_MOON_LANDING", "TECH_SATELLITES"),
    ("PROJECT_LAUNCH_MARS_BASE", "TECH_NANOTECHNOLOGY"),
    ("PROJECT_LAUNCH_EXOPLANET_EXPEDITION", "TECH_SMART_MATERIALS"),
)
LASERS = ("PROJECT_TERRESTRIAL_LASER", "PROJECT_ORBITAL_LASER")
LASER_TECH = "TECH_OFFWORLD_MISSION"

#: Technologies whose turn is printed: the Campus line, the industrial base and
#: the launch chain.
KEY_TECHS = (
    "TECH_WRITING", "TECH_EDUCATION", "TECH_APPRENTICESHIP", "TECH_ASTRONOMY",
    "TECH_SCIENTIFIC_THEORY", "TECH_INDUSTRIALIZATION", "TECH_CHEMISTRY",
    "TECH_RADIO", "TECH_ROCKETRY", "TECH_SATELLITES", "TECH_ROBOTICS",
    "TECH_NANOTECHNOLOGY", "TECH_NUCLEAR_FUSION", "TECH_SMART_MATERIALS",
    "TECH_OFFWORLD_MISSION",
)

#: The three starting technologies have no boost to miss (no `Boosts` row in
#: the game's database), so a list of missed boosts leaves them out.
NO_BOOST = frozenset({"TECH_POTTERY", "TECH_ANIMAL_HUSBANDRY", "TECH_MINING"})

CAMPUSES = frozenset({"DISTRICT_CAMPUS", "DISTRICT_SEOWON", "DISTRICT_OBSERVATORY"})
SPACEPORT = "DISTRICT_SPACEPORT"
CAMPUS_BUILDINGS = {
    "library": frozenset({"BUILDING_LIBRARY"}),
    "university": frozenset({"BUILDING_UNIVERSITY", "BUILDING_MADRASA",
                             "BUILDING_NAVIGATION_SCHOOL"}),
    "research_lab": frozenset({"BUILDING_RESEARCH_LAB"}),
}
RATIONALISM_TURNS = ("eligible", "no_recipient", "unknown")

#: Policy cards and governor titles that feed the race, by the names the board
#: exports. Read as "turns in the deck" / "turn first held".
SCIENCE_POLICIES = (
    "POLICY_NATURAL_PHILOSOPHY", "POLICY_RATIONALISM", "POLICY_INTERNATIONAL_SPACE_AGENCY",
    "POLICY_INTEGRATED_SPACE_CELL", "POLICY_FIVE_YEAR_PLAN", "POLICY_CRAFTSMEN",
    "POLICY_COLONIZATION", "POLICY_NOBEL_PRIZE", "POLICY_INSPIRATION",
)
PINGALA = "GOVERNOR_THE_EDUCATOR"
PINGALA_TITLES = {"researcher": "GOVERNOR_PROMOTION_EDUCATOR_RESEARCHER",
                  "space_initiative": "GOVERNOR_PROMOTION_EDUCATOR_SPACE_INITIATIVE"}

#: Buildings that are not wonders, by production category. A `BUILDING_` name
#: in none of these is counted as a wonder (the board does not say which
#: buildings are wonders).
_BUILDING_GROUPS = {
    "walls": "WALLS CASTLE STAR_FORT TSIKHE",
    "campus": "LIBRARY UNIVERSITY RESEARCH_LAB MADRASA NAVIGATION_SCHOOL",
    "center": "MONUMENT GRANARY WATER_MILL SEWER FLOOD_BARRIER PALGUM PALACE",
    "industry": ("WORKSHOP FACTORY POWER_PLANT COAL_POWER_PLANT FOSSIL_FUEL_POWER_PLANT "
                 "ELECTRONICS_FACTORY HYDROELECTRIC_DAM"),
    "commerce": ("MARKET BANK STOCK_EXCHANGE LIGHTHOUSE SHIPYARD SEAPORT SUKIENNICE "
                 "GRAND_BAZAAR"),
    "other_district": (
        "SHRINE TEMPLE STAVE_CHURCH PRASAT CATHEDRAL GURDWARA MEETING_HOUSE MOSQUE "
        "PAGODA SYNAGOGUE WAT STUPA DAR_E_MEHR "
        "AMPHITHEATER MUSEUM_ART MUSEUM_ARTIFACT BROADCAST_CENTER FILM_STUDIO MARAE "
        "ARENA ZOO STADIUM FERRIS_WHEEL AQUARIUM AQUATICS_CENTER TLACHTLI THERMAL_BATH "
        "BARRACKS STABLE ARMORY MILITARY_ACADEMY BASILIKOI_PAIDES ORDU HANGAR AIRPORT "
        "FOOD_MARKET SHOPPING_MALL CONSULATE CHANCERY GROVE SANCTUARY "
        "GOV_TALL GOV_WIDE GOV_CONQUEST GOV_CITYSTATES GOV_SPIES GOV_FAITH "
        "GOV_MILITARY GOV_CULTURE GOV_SCIENCE QUEENS_BIBLIOTHEQUE"),
}
BUILDING_CATEGORY = {"BUILDING_" + name: group
                     for group, names in _BUILDING_GROUPS.items() for name in names.split()}
CIVILIAN_UNITS = frozenset({
    "UNIT_SPY", "UNIT_MISSIONARY", "UNIT_APOSTLE", "UNIT_GURU", "UNIT_INQUISITOR",
    "UNIT_NATURALIST", "UNIT_ARCHAEOLOGIST", "UNIT_ROCK_BAND", "UNIT_MILITARY_ENGINEER"})

#: The production phases of the ledger: (label, first turn, last turn).
PHASES = (("t1-50", 1, 50), ("t51-100", 51, 100), ("t101-150", 101, 150), ("t151+", 151, 10**6))


def category(item: str | None) -> str:
    """What a production item is spent on, in the ledger's categories."""
    if not item:
        return "idle"
    if item.startswith("UNIT_"):
        if item in ("UNIT_SETTLER", "UNIT_BUILDER", "UNIT_TRADER"):
            return item[5:].lower()
        return "civilian" if item in CIVILIAN_UNITS else "military"
    if item.startswith("DISTRICT_"):
        if item in CAMPUSES:
            return "campus"
        if item == SPACEPORT:
            return "space"
        if item == "DISTRICT_INDUSTRIAL_ZONE" or item == "DISTRICT_HANSA":
            return "industry"
        if item in ("DISTRICT_COMMERCIAL_HUB", "DISTRICT_HARBOR", "DISTRICT_SUGUBA",
                    "DISTRICT_ROYAL_NAVY_DOCKYARD", "DISTRICT_COTHON"):
            return "commerce"
        return "other_district"
    if item.startswith("PROJECT_"):
        if item.startswith("PROJECT_LAUNCH_") or item in LASERS:
            return "space"
        return "project"
    if item.startswith("BUILDING_"):
        return BUILDING_CATEGORY.get(item, "wonder")
    return "other"


def _num(value) -> float | None:
    """A host figure, or None for a missing / non-number / the export's -1."""
    if isinstance(value, bool) or not isinstance(value, (int, float)) or value < 0:
        return None
    return float(value)


_SOURCE_LINE = re.compile(r"^(\s*)([+-][\d.]+)(?:\(([+-]?[\d.]+)\))?\s+from\s+(.+?)\s*$")
#: A label's bracketed detail ("Hwarang ( Governor with 3 Promotions)") names
#: one city's state; without it the same source adds up across cities.
_LABEL_DETAIL = re.compile(r"\s*\(.*\)\s*$")


def science_sources(text: str | None) -> dict[str, float]:
    """One city's `yield_sources.science` text as {label: science}.

    Top-level lines are the sources ("+4.5 from Population"); indented lines
    repeat a parent's parts ("+2 from Library" under "+8 from Buildings") and
    are kept under `parent/part`. A percentage line ("-10(-2.3) from Amenities")
    carries its effect in the brackets, which is the number kept."""
    out: dict[str, float] = {}
    parent = None
    for line in (text or "").split("\n"):
        match = _SOURCE_LINE.match(line)
        if not match:
            continue
        indent, figure, effect, label = match.groups()
        label = _LABEL_DETAIL.sub("", label) or label
        value = float(effect) if effect is not None else float(figure)
        if indent:
            if parent:
                key = f"{parent}/{label}"
                out[key] = out.get(key, 0.0) + value
        else:
            parent = label
            out[label] = out.get(label, 0.0) + value
    return out


def open_events(path: Path) -> Iterator[dict]:
    """Every event of `events.jsonl` or `events.jsonl.gz` that this tool reads.
    Lines are parsed with `json.loads`: a string search for `"turn"` in a state
    frame hits `congress_dvp.turn` first."""
    opener = gzip.open if path.suffix == ".gz" else open
    wanted = ("state", "seat", "victory", "defeat", "order_verified", "gp", "improved")
    needles = tuple(f'"kind": "{k}"' for k in wanted) + tuple(f'"kind":"{k}"' for k in wanted)
    with opener(path, "rt", errors="replace") as handle:
        for line in handle:
            if not any(needle in line for needle in needles):
                continue
            try:
                event = json.loads(line)
            except ValueError:
                continue  # a torn final line
            if isinstance(event, dict):
                yield event


def event_path(run: Path) -> Path | None:
    """The event log of a run directory, or the path itself when it is a log."""
    if run.is_file():
        return run
    for name in ("events.jsonl", "events.jsonl.gz"):
        if (run / name).is_file():
            return run / name
    return None


def _ancestors(tree: dict[str, list[str]], tech: str) -> set[str]:
    """`tech` and everything it requires, from the board's `research_tree`."""
    seen, stack = set(), [tech]
    while stack:
        node = stack.pop()
        if node in seen:
            continue
        seen.add(node)
        stack.extend(tree.get(node) or [])
    return seen


def _city_row(city: dict) -> dict:
    districts = [d.get("type") for d in city.get("districts") or []
                 if isinstance(d, dict) and d.get("complete") and not d.get("pillaged")]
    started = [d.get("type") for d in city.get("districts") or []
               if isinstance(d, dict) and not d.get("complete")]
    buildings = set(city.get("buildings") or [])
    active = buildings.difference(city.get("pillaged_buildings") or [])
    pop = city.get("pop") or 0
    housing = city.get("housing")
    return {
        "id": city.get("id"), "name": city.get("name"), "pop": pop,
        "housing": housing,
        # Civ VI slows growth from one below the housing cap and stops it past it.
        "housing_capped": isinstance(housing, (int, float)) and pop >= housing - 1,
        "unhappy": (city.get("happiness_yield_mult") or 0) < 0,
        "production": _num(city.get("production")) or 0.0,
        "science": _num((city.get("yields") or {}).get("science")) or 0.0,
        "districts": districts, "districts_started": started,
        "campus": any(d in CAMPUSES for d in districts),
        "campus_building_active": (
            any(d in CAMPUSES for d in districts)
            and any(names & active for names in CAMPUS_BUILDINGS.values())
            if isinstance(city.get("districts"), list) and isinstance(city.get("buildings"), list)
            else None),
        "spaceport": SPACEPORT in districts,
        "spaceport_started": SPACEPORT in started,
        **{name: bool(spellings & buildings) for name, spellings in CAMPUS_BUILDINGS.items()},
        "specialists": len(city.get("specialists") or []),
        "campus_specialists": sum(1 for s in city.get("specialists") or [] if s in CAMPUSES),
        "producing": city.get("producing") or None,
        "plaza": sorted(b for b in buildings if b.startswith("BUILDING_GOV_")),
        # The board lists a city's wonders as {"type", "x", "y"} rows.
        "wonders": [w.get("type") if isinstance(w, dict) else w
                    for w in city.get("wonders") or []
                    if isinstance(w, str) or (isinstance(w, dict) and w.get("type"))],
        # A laser station on the city's build list, and its production cost.
        "laser_cost": next((b.get("c") for b in city.get("buildable") or []
                            if isinstance(b, dict) and b.get("t") in LASERS), None),
        "sources": science_sources((city.get("yield_sources") or {}).get("science")),
        "production_sources": science_sources(
            (city.get("yield_sources") or {}).get("production")),
    }


def _rationalism_status(board: dict) -> str:
    """Estimate eligibility on the opening board, not the amount of Science earned.

    Gathering Storm tests the Campus's own +4. The Districts line of the
    host's Science breakdown already includes the adjacency card. A city at
    population 15 needs no attribution of that line to qualify.
    """
    doubled = any(p in board["policies"] for p in (
        "POLICY_NATURAL_PHILOSOPHY", "POLICY_FIVE_YEAR_PLAN"))
    unknown = not board["cities"]
    for city in board["cities"]:
        if city["campus_building_active"] is None:
            unknown = True
            continue
        if not city["campus_building_active"]:
            continue
        if city["pop"] >= 15:
            return "eligible"
        sources = city["sources"]
        adjacency = next((sources[key] for key in (
            "Districts/Campus", "Districts/Seowon", "Districts/Observatory")
            if key in sources), None)
        if adjacency is not None and adjacency >= (8 if doubled else 4):
            return "eligible"
        # An incomplete deck can list Natural Philosophy while a government
        # change suspends the multiplier. Swenett on t133 showed +4, then
        # +8 in the same turn once the empty slot was filled.
        if (doubled and adjacency is not None and adjacency >= 4
                and (board.get("policy_slots") or 0) > len(board["policies"])):
            unknown = True
        # An English breakdown without a Districts line reports no adjacency.
        # A missing breakdown or an unreadable Districts line proves nothing.
        if not city["pop"] or (adjacency is None and (
                "Population" not in sources or "Districts" in sources)):
            unknown = True
    return "unknown" if unknown else "no_recipient"


def _rival_row(rival: dict) -> dict:
    stats = rival.get("public_stats") or {}
    return {
        "civ": rival.get("civ"),
        "techs": _num(rival.get("techs")),
        "science": _num(rival.get("science")),
        "cities": _num(stats.get("city_count")),
        "population": _num(stats.get("population")),
        "production": _num(stats.get("production")),
        "projects": [p for p in rival.get("science_projects") or [] if isinstance(p, str)],
        "svp": _num(rival.get("science_victory_points")),
        "svp_rate": _num(rival.get("science_victory_points_per_turn")),
    }


def read_events(events: Iterable[dict]) -> dict:
    """Everything the reading is built from, in one pass over the events."""
    raw = {
        "seat": {}, "outcome": None, "eliminated": False, "boards": [],
        "producing": {}, "tree": {}, "costs": {}, "tech_turn": {}, "boosted": {},
        "rival_tech_turn": defaultdict(dict), "rival_met": {},
        "purchases": [], "great_people": [], "recruits": [], "improved": [],
        "svp_needed": None,
        # Turns on which something was in research on any frame or a research
        # order was verified: the opening board after a technology lands shows
        # none until the turn's orders pick the next, which is not an idle turn.
        "researching": set(),
    }
    seen_turns: set[int] = set()
    last_turn = None
    for event in events:
        kind = event.get("kind")
        turn = event.get("turn")
        if kind == "seat":
            raw["seat"] = event
        elif kind == "victory":
            raw["outcome"] = event
        elif kind == "defeat" and event.get("ours") is True:
            raw["eliminated"] = True
        elif kind == "order_verified":
            order = event.get("order_kind")
            if order == "research":
                raw["researching"].add(turn)
            elif order in ("purchase", "purchase_faith"):
                raw["purchases"].append(
                    (turn, "faith" if order == "purchase_faith" else "gold", event.get("verb")))
            elif order == "gp_recruit":
                raw["recruits"].append((turn, event.get("verb")))
        elif kind == "gp":
            raw["great_people"].append(
                (turn, event.get("class"), event.get("individual"), event.get("action")))
        elif kind == "improved" and isinstance(turn, int):
            raw["improved"].append(turn)
        elif kind == "state" and isinstance(turn, int):
            if last_turn is not None and turn < last_turn:
                continue  # a stale frame never rewrites the forward chronology
            last_turn = turn
            # Boosts and production are read off every frame of a turn: a boost
            # can land and its technology finish between two opening boards, and
            # a city that finished an item shows the next one only after orders.
            for tech in event.get("boosted_techs") or []:
                raw["boosted"].setdefault(tech, turn)
            if event.get("research"):
                raw["researching"].add(turn)
            for city in event.get("cities") or []:
                if isinstance(city, dict) and city.get("producing"):
                    raw["producing"][(turn, city.get("id"))] = city["producing"]
            if turn in seen_turns:
                continue
            seen_turns.add(turn)
            for node in event.get("research_tree") or []:
                if isinstance(node, dict) and node.get("t"):
                    raw["tree"][node["t"]] = list(node.get("requires") or [])
            for quote in event.get("research_quotes") or []:
                if isinstance(quote, dict) and quote.get("t"):
                    raw["costs"][quote["t"]] = quote.get("c")
            for tech in event.get("techs") or []:
                raw["tech_turn"].setdefault(tech, turn)
            needed = _num(event.get("science_victory_points_needed"))
            if needed:
                raw["svp_needed"] = needed
            rivals = {}
            for rival in event.get("rivals") or []:
                if not isinstance(rival, dict) or type(rival.get("player")) is not int:
                    continue
                player = rival["player"]
                raw["rival_met"].setdefault(player, turn)
                for tech in rival.get("tech_names") or []:
                    raw["rival_tech_turn"][player].setdefault(tech, turn)
                rivals[player] = _rival_row(rival)
            cities = [_city_row(c) for c in event.get("cities") or [] if isinstance(c, dict)]
            units = [u for u in event.get("units") or [] if isinstance(u, dict)]
            governors = {g.get("type"): g for g in event.get("governors") or []
                         if isinstance(g, dict)}
            pingala = governors.get(PINGALA)
            minors = [m for m in event.get("minors") or [] if isinstance(m, dict)]
            us = raw["seat"].get("local_player", 0)
            raw["boards"].append({
                "turn": turn,
                "science": _num(event.get("science")) or 0.0,
                "culture": _num(event.get("culture")) or 0.0,
                "gold": event.get("gold"), "gold_per_turn": event.get("gold_per_turn"),
                "faith": event.get("faith"),
                "techs": len(event.get("techs") or []),
                "civics": len(event.get("civics") or []),
                "research": event.get("research") or None,
                "government": event.get("government"),
                "policies": list(event.get("policies") or []),
                "policy_slots": _num(event.get("policy_slots")),
                "available_policies": set(event.get("available_policies") or []),
                "trade_routes": len(event.get("trade_routes") or []),
                "trade_capacity": event.get("trade_capacity"),
                "military": sum(1 for u in units
                                if (u.get("combat") or 0) > 0 or (u.get("ranged") or 0) > 0),
                "builders": sum(1 for u in units if u.get("kind") == "UNIT_BUILDER"),
                "settlers": sum(1 for u in units if u.get("kind") == "UNIT_SETTLER"),
                "projects": [p for p in event.get("science_projects") or []
                             if isinstance(p, str)],
                "svp": _num(event.get("science_victory_points")),
                "svp_rate": _num(event.get("science_victory_points_per_turn")),
                "suzerain": sum(1 for m in minors if m.get("suzerain") == us),
                "envoys": sum(int(m.get("envoys") or 0) for m in minors),
                "pingala": None if not pingala else {
                    "city": pingala.get("city"),
                    "established": bool(pingala.get("established")),
                    "titles": [name for name, title in PINGALA_TITLES.items()
                               if title in (pingala.get("promotions") or [])]},
                "cities": cities, "rivals": rivals,
            })
    return raw


def _first(boards: list[dict], test) -> int | None:
    for board in boards:
        if test(board):
            return board["turn"]
    return None


def _mark(board: dict, winner: int | None) -> dict:
    cities = board["cities"]
    rivals = board["rivals"]

    def best(key):
        values = [r[key] for r in rivals.values() if r.get(key) is not None]
        return max(values) if values else None

    sources: dict[str, float] = defaultdict(float)
    made: dict[str, float] = defaultdict(float)
    for city in cities:
        for label, value in city["sources"].items():
            sources[label] += value
        for label, value in city["production_sources"].items():
            if "/" not in label:
                made[label] += value
    out = {
        "science": round(board["science"], 1), "techs": board["techs"],
        "cities": len(cities), "population": sum(c["pop"] for c in cities),
        "production": round(sum(c["production"] for c in cities), 1),
        "campuses": sum(c["campus"] for c in cities),
        "libraries": sum(c["library"] for c in cities),
        "universities": sum(c["university"] for c in cities),
        "research_labs": sum(c["research_lab"] for c in cities),
        "districts": sum(len([d for d in c["districts"] if d != "DISTRICT_CITY_CENTER"])
                         for c in cities),
        "campus_specialists": sum(c["campus_specialists"] for c in cities),
        "housing_capped": sum(c["housing_capped"] for c in cities),
        "unhappy": sum(c["unhappy"] for c in cities),
        "trade_routes": board["trade_routes"], "trade_capacity": board["trade_capacity"],
        "gold": board["gold"], "gold_per_turn": board["gold_per_turn"],
        "military": board["military"], "builders": board["builders"],
        "suzerain": board["suzerain"], "envoys": board["envoys"],
        "government": board["government"],
        "science_sources": {k: round(v, 1) for k, v in sorted(sources.items())},
        "production_sources": {k: round(v, 1) for k, v in sorted(made.items())},
        "specialists": sum(c["specialists"] for c in cities),
        # Science the empire has that no city's breakdown shows (an alliance,
        # a card that pays per city-state, ...).
        "science_outside_cities": round(
            board["science"] - sum(c["science"] for c in cities), 1),
        "rival_best": {key: best(key) for key in
                       ("science", "techs", "cities", "population", "production")},
    }
    if winner is not None and winner in rivals:
        out["winner"] = {key: rivals[winner].get(key) for key in
                         ("science", "techs", "cities", "population", "production")}
    return out


def _launch_turns(boards: list[dict], read) -> dict[str, int | None]:
    """The first board each launch (and each laser count) was listed on."""
    out = {}
    for project, _tech in LAUNCHES:
        out[project] = _first(boards, lambda b, p=project: p in (read(b) or {}).get("projects", []))
    return out


def _flight(boards: list[dict], read, needed: float | None, launched: int | None,
            end_turn: int | None, landed: bool) -> dict:
    """The expedition's flight for one player: speed seen, lasers, landing.

    `landing` is the victory turn when this player won, else the projection
    from the last board (distance left over the last speed seen, at least the
    base 1 a turn). None before the launch."""
    if launched is None or not needed:
        return {"launched": launched, "landing": None, "projected": None,
                "speed_last": None, "speed_max": None, "turns": None}
    rows = [(b["turn"], read(b)) for b in boards if b["turn"] >= launched and read(b)]
    rates = [r["svp_rate"] for _, r in rows if r.get("svp_rate")]
    last_turn, last = rows[-1] if rows else (launched, {})
    speed = max(rates[-1] if rates else 1.0, 1.0)
    left = max(0.0, needed - (last.get("svp") or 0.0))
    landing = end_turn if landed else round(last_turn + left / speed)
    return {"launched": launched, "landing": landing, "projected": not landed,
            "speed_last": rates[-1] if rates else None,
            "speed_max": max(rates) if rates else None,
            "turns": landing - launched if landing is not None else None}


def reading(raw: dict, run: str | None = None) -> dict | None:
    """One game's race reading (see the module header) from `read_events`."""
    boards = raw["boards"]
    if not boards:
        return None
    seat = raw["seat"]
    outcome = raw["outcome"] or {}
    last = boards[-1]
    won = outcome.get("won") is True
    victory = outcome.get("victory_type")
    winner = None
    if outcome and not won and type(outcome.get("team")) is int and outcome["team"] in last["rivals"]:
        winner = outcome["team"]
    science_winner = winner if victory == "VICTORY_TECHNOLOGY" else None
    end_turn = outcome.get("turn") if isinstance(outcome.get("turn"), int) else last["turn"]
    needed = raw["svp_needed"]
    tree = raw["tree"]
    tech_turn = raw["tech_turn"]

    # --- the three stretches, ours and the Science winner's -----------------
    ours_launch = _launch_turns(boards, lambda b: b)
    ours_flight = _flight(boards, lambda b: b, needed, ours_launch[LAUNCHES[-1][0]],
                          end_turn, won and victory == "VICTORY_TECHNOLOGY")

    def stretches(rocketry, launched, landing):
        return {
            "rocketry": rocketry, "expedition_launched": launched, "landing": landing,
            "research": rocketry,
            "launches": launched - rocketry if launched and rocketry else None,
            "flight": landing - launched if landing and launched else None,
        }

    ours = stretches(tech_turn.get("TECH_ROCKETRY"), ours_flight["launched"], ours_flight["landing"])
    ours["landing_projected"] = ours_flight["projected"]
    rival = None
    if science_winner is not None:
        read = lambda b, p=science_winner: b["rivals"].get(p)  # noqa: E731
        met = raw["rival_met"].get(science_winner)
        their_techs = raw["rival_tech_turn"].get(science_winner, {})
        their_launch = _launch_turns(boards, read)
        their_flight = _flight(boards, read, needed, their_launch[LAUNCHES[-1][0]], end_turn, True)
        rocketry = their_techs.get("TECH_ROCKETRY")
        rival = stretches(rocketry, their_flight["launched"], their_flight["landing"])
        rival.update({
            "player": science_winner, "civ": last["rivals"][science_winner]["civ"],
            "met": met,
            "rocketry_at_first_sight": rocketry is not None and rocketry == met,
            "launch_turns": their_launch, "flight": their_flight["turns"],
            "flight_detail": their_flight,
            "techs": {t: {"turn": their_techs[t], "at_first_sight": their_techs[t] == met}
                      for t in KEY_TECHS if t in their_techs},
        })
    lost = None
    if rival:
        lost = {key: (ours[key] - rival[key]
                      if ours.get(key) is not None and rival.get(key) is not None else None)
                for key in ("research", "launches", "flight", "landing")}

    # --- research ------------------------------------------------------------
    road = _ancestors(tree, "TECH_ROCKETRY") if tree else set()
    rocketry = tech_turn.get("TECH_ROCKETRY")
    done = sorted((t, tech) for tech, t in tech_turn.items())
    boosted = {tech for tech, t in tech_turn.items()
               if tech in raw["boosted"] and raw["boosted"][tech] <= t}
    off_road = [tech for t, tech in done
                if road and tech not in road and (rocketry is None or t < rocketry)]
    idle = sum(1 for b in boards[:-1] if b["cities"] and b["turn"] not in raw["researching"])
    # The launch road: everything the four launches and the laser stations wait
    # for. Gathering Storm deals the future era's prerequisites afresh each
    # game, so the road is read off this game's own tree.
    launch_road = set()
    for tech in [t for _p, t in LAUNCHES] + [LASER_TECH]:
        launch_road |= _ancestors(tree, tech) if tree else set()
    smart = tech_turn.get(LAUNCHES[-1][1])
    off_launch = [tech for t, tech in done
                  if launch_road and tech not in launch_road and rocketry is not None
                  and t >= rocketry and (smart is None or t <= smart)]

    def paid(techs):
        """Science those technologies took: the cost, less the 40% a boost gave."""
        return sum((raw["costs"].get(t) or 0) * (0.6 if t in boosted else 1.0) for t in techs)

    def turns_of(science: float, end: int | None) -> int | None:
        """How many turns of our own research, counted back from `end`, add up
        to `science`: what skipping that much research would have brought the
        turn `end` forward by, at the science we actually had."""
        if end is None or not science:
            return 0 if end is not None else None
        spent, turns = 0.0, 0
        for board in reversed([b for b in boards if b["turn"] < end]):
            if spent >= science:
                break
            spent += board["science"]
            turns += 1
        return turns

    def date_with(end: int | None, extra) -> int | None:
        """Turns the date `end` moves earlier if every turn before it had
        `extra(turn, science)` more science: the research done by `end` is held
        fixed and the boards are walked forward until it is covered."""
        if end is None:
            return None
        before = [b for b in boards if b["turn"] < end]
        need = sum(b["science"] for b in before)
        have = 0.0
        for index, board in enumerate(before):
            if have >= need:
                return len(before) - index
            have += board["science"] + extra(board["turn"], board["science"])
        return 0

    def rulers(end: int | None) -> dict | None:
        """What more science is worth in turns of the date `end`."""
        if end is None:
            return None
        return {
            "science_before": round(sum(b["science"] for b in boards if b["turn"] < end), 1),
            "plus_10_percent_all_game": date_with(end, lambda t, s: 0.1 * s),
            "plus_10_a_turn_from_t50": date_with(end, lambda t, s: 10.0 if t >= 50 else 0.0),
            "plus_10_a_turn_from_t100": date_with(end, lambda t, s: 10.0 if t >= 100 else 0.0),
        }

    road_unboosted = sorted(t for t in road if t in tech_turn and t not in boosted
                            and t not in NO_BOOST
                            and (rocketry is None or tech_turn[t] <= rocketry))
    research = {
        "techs": len(tech_turn), "boosted": len(boosted),
        "boosted_share": round(len(boosted) / len(tech_turn), 3) if tech_turn else None,
        "not_boosted": sorted(tech for tech in tech_turn
                              if tech not in boosted and tech not in NO_BOOST),
        "road_to_rocketry": len(road) or None,
        "road_not_boosted": road_unboosted,
        "off_road_before_rocketry": off_road,
        "off_road_cost": round(paid(off_road), 1),
        # What each would have been worth in turns of the Rocketry date, at the
        # science we had (see `turns_of`). The boost figure is a ceiling: it
        # prices every missing boost on the road, reachable or not.
        "off_road_turns": turns_of(paid(off_road), rocketry),
        "road_boosts_missed_turns": turns_of(
            0.4 * sum(raw["costs"].get(t) or 0 for t in road_unboosted), rocketry),
        "off_launch_road_after_rocketry": off_launch,
        "off_launch_road_cost": round(paid(off_launch), 1),
        "off_launch_road_turns": turns_of(paid(off_launch), smart or last["turn"]),
        "smart_materials_reached": smart is not None,
        # Rulers: what extra science would have been worth, in turns of the
        # Rocketry date and of the Smart Materials date (see `date_with`).
        "worth_at_rocketry": rulers(rocketry),
        "worth_at_smart_materials": rulers(smart),
        "idle_turns": idle,
        "key": {t: tech_turn.get(t) for t in KEY_TECHS},
    }

    # --- cities, Campuses, the base -----------------------------------------
    city_marks: dict = {}
    plaza: dict[str, int] = {}
    wonders: dict[str, int] = {}
    laser_offer: dict = {}
    for board in boards:
        for city in board["cities"]:
            marks = city_marks.setdefault(city["id"], {"name": city["name"],
                                                       "founded": board["turn"]})
            for key in ("campus", "library", "university", "research_lab", "spaceport"):
                if city[key]:
                    marks.setdefault(key, board["turn"])
            if city["spaceport_started"]:
                marks.setdefault("spaceport_started", board["turn"])
            for name in city["plaza"]:
                plaza.setdefault(name, board["turn"])
            for name in city["wonders"]:
                wonders.setdefault(name, board["turn"])
            if city["laser_cost"] is not None and "turn" not in laser_offer:
                laser_offer.update({"turn": board["turn"], "cost": city["laser_cost"]})
    founded = sorted(m["founded"] for m in city_marks.values())

    def lags(start, end):
        """Turns from one city mark to the next, over the cities that have both."""
        return [m[end] - m[start] for m in city_marks.values() if start in m and end in m]

    city_lags = {
        "founded_to_campus": _median(lags("founded", "campus")),
        "campus_to_library": _median(lags("campus", "library")),
        "library_to_university": _median(lags("library", "university")),
        "university_to_research_lab": _median(lags("university", "research_lab")),
        "cities_without_campus": sum(1 for m in city_marks.values() if "campus" not in m),
    }

    def nth(key, n):
        turns = sorted(m[key] for m in city_marks.values() if key in m)
        return turns[n - 1] if len(turns) >= n else None

    marks = {str(t): _mark(b, winner) for b in boards for t in MARKS if b["turn"] == t}

    # --- production ledger ----------------------------------------------------
    ledger = {label: Counter() for label, _, _ in PHASES}
    for board in boards:
        label = next(l for l, lo, hi in PHASES if lo <= board["turn"] <= hi)
        for city in board["cities"]:
            item = raw["producing"].get((board["turn"], city["id"]))
            ledger[label][category(item)] += city["production"]
    production = {label: {k: round(v, 1) for k, v in sorted(c.items())}
                  for label, c in ledger.items() if c}

    # --- the launches ---------------------------------------------------------
    launches = []
    previous = None
    spaceport = nth("spaceport", 1)
    for project, tech in LAUNCHES:
        started = city = city_production = None
        for board in boards:
            for c in board["cities"]:
                if raw["producing"].get((board["turn"], c["id"])) == project:
                    started, city, city_production = board["turn"], c["name"], c["production"]
                    break
            if started is not None:
                break
        finished = ours_launch[project]
        gates = [g for g in (tech_turn.get(tech), previous, spaceport) if g is not None]
        ready = max(gates) if tech_turn.get(tech) is not None and spaceport is not None else None
        gate = None
        if ready is not None:
            gate = ("technology" if tech_turn.get(tech) == ready else
                    "spaceport" if spaceport == ready else "previous_launch")
        launches.append({
            "project": project, "tech": tech, "tech_turn": tech_turn.get(tech),
            "ready": ready, "last_gate": gate, "started": started, "finished": finished,
            "city": city, "city_production": city_production,
            # Turns between the project being buildable and it being done.
            "turns_after_ready": finished - ready if finished and ready else None,
            "wait_to_start": started - ready if started and ready else None,
        })
        previous = finished
    laser_turns = sorted(t for (t, _cid), item in raw["producing"].items() if item in LASERS)
    launched = ours_flight["launched"]
    pads_at_launch = None
    if launched is not None:
        pads_at_launch = sum(1 for m in city_marks.values()
                             if m.get("spaceport") is not None and m["spaceport"] <= launched)
    space = {
        "spaceport_started": nth("spaceport_started", 1), "spaceport": spaceport,
        "spaceports": sum(1 for m in city_marks.values() if "spaceport" in m),
        "second_spaceport": nth("spaceport", 2),
        "rocketry_to_spaceport": spaceport - rocketry if spaceport and rocketry else None,
        "launches": launches, "flight": ours_flight,
        "svp_needed": needed,
        "laser_tech": tech_turn.get(LASER_TECH),
        "laser_offered": laser_offer.get("turn"), "laser_cost": laser_offer.get("cost"),
        "laser_first_worked": laser_turns[0] if laser_turns else None,
        # City-turns spent on a laser station (two pads on one turn count 2).
        "laser_city_turns": len(laser_turns),
        "pads_at_launch": pads_at_launch,
        # Turns the expedition flew before a laser station could be started
        # (None: never offered before the game ended, or never launched).
        "launch_to_laser_offer": (laser_offer["turn"] - launched
                                  if launched is not None and "turn" in laser_offer else None),
        "laser_tech_by_launch": (None if launched is None else
                                 tech_turn.get(LASER_TECH) is not None
                                 and tech_turn[LASER_TECH] <= launched),
        "rivals_launched": {
            str(player): _launch_turns(boards, lambda b, p=player: b["rivals"].get(p))
            for player in last["rivals"]},
    }

    # --- what carries science besides Campuses -------------------------------
    rationalism = Counter(_rationalism_status(b) for b in boards
                          if "POLICY_RATIONALISM" in b["policies"])
    policies = {}
    for policy in SCIENCE_POLICIES:
        held = [b["turn"] for b in boards if policy in b["policies"]]
        available = _first(boards, lambda b, p=policy: p in b["available_policies"])
        if held or available:
            policies[policy] = {"available": available, "first_held": held[0] if held else None,
                                "turns_held": len(held),
                                "turns_available": sum(1 for b in boards
                                                       if policy in b["available_policies"])}
    governments = []
    for board in boards:
        if not governments or governments[-1][1] != board["government"]:
            governments.append((board["turn"], board["government"]))
    pingala_boards = [b for b in boards if b["pingala"]]
    pingala = None
    if pingala_boards:
        pingala = {
            "appointed": pingala_boards[0]["turn"],
            "titles": {name: _first(boards, lambda b, n=name: bool(b["pingala"])
                                    and n in b["pingala"]["titles"])
                       for name in PINGALA_TITLES},
            "cities": len({b["pingala"]["city"] for b in pingala_boards}),
            "turns_established": sum(1 for b in pingala_boards if b["pingala"]["established"]),
        }
    people = defaultdict(set)
    for _turn, klass, individual, _action in raw["great_people"]:
        if klass and individual:
            people[klass].add(individual)
    purchases = Counter()
    for _turn, currency, item in raw["purchases"]:
        purchases[f"{currency}:{category(item)}"] += 1

    return {
        "run": run or seat.get("run") or outcome.get("run"),
        "civ": seat.get("civ"), "leader": seat.get("leader"),
        "difficulty": seat.get("difficulty"), "speed": seat.get("speed"),
        "victories": seat.get("victories"),
        "last_turn": last["turn"], "end_turn": end_turn,
        "won": won if outcome else None, "victory": victory,
        "eliminated": raw["eliminated"],
        "winner": None if winner is None else {"player": winner,
                                               "civ": last["rivals"][winner]["civ"]},
        "ours": ours, "rival": rival, "turns_lost": lost,
        "marks": marks,
        "founded": founded,
        "campus_turns": sorted(m["campus"] for m in city_marks.values() if "campus" in m),
        "library_turns": sorted(m["library"] for m in city_marks.values() if "library" in m),
        "university_turns": sorted(m["university"] for m in city_marks.values()
                                   if "university" in m),
        "research_lab_turns": sorted(m["research_lab"] for m in city_marks.values()
                                     if "research_lab" in m),
        "city_lags": city_lags, "plaza_buildings": plaza, "wonders": wonders,
        "series": [[b["turn"], round(b["science"], 1), b["techs"], len(b["cities"]),
                    sum(c["pop"] for c in b["cities"]),
                    round(sum(c["production"] for c in b["cities"]), 1)] for b in boards],
        "tech_turns": dict(sorted(tech_turn.items(), key=lambda kv: kv[1])),
        "tech_costs": {t: raw["costs"].get(t) for t in tech_turn},
        "research": research, "production": production, "space": space,
        "policies": policies, "governments": governments, "pingala": pingala,
        "rationalism_turns": {key: rationalism[key] for key in RATIONALISM_TURNS},
        "great_people": {k: sorted(v) for k, v in sorted(people.items())},
        "recruits": Counter(klass for _t, klass in raw["recruits"]),
        "purchases": dict(sorted(purchases.items())),
        "improved": {label: sum(1 for t in raw["improved"] if lo <= t <= hi)
                     for label, lo, hi in PHASES},
    }


def run_reading(run: Path) -> dict | None:
    """The reading of one run directory or event log; None without a board."""
    path = event_path(run)
    if path is None:
        return None
    name = run.name if run.is_dir() else run.parent.name
    return reading(read_events(open_events(path)), name)


# --- a batch -------------------------------------------------------------------

def _median(values) -> dict | None:
    values = [v for v in values if v is not None]
    if not values:
        return None
    return {"n": len(values), "median": round(statistics.median(values), 1),
            "low": min(values), "high": max(values)}


def batch(readings: list[dict]) -> dict:
    """The tables over many games: each median with the games it stands on."""
    raced = [r for r in readings if r.get("rival")]
    out = {
        "games": len(readings), "science_wins": sum(
            1 for r in readings if r.get("won") and r.get("victory") == "VICTORY_TECHNOLOGY"),
        "lost_to_rival_science": len(raced),
        "stretches": {}, "turns_lost": {}, "marks": {}, "production_share": {},
        "launch_turns_after_ready": {}, "policies": {}, "research": {},
        "rationalism_turns": {key: sum(r["rationalism_turns"][key] for r in readings)
                              for key in RATIONALISM_TURNS},
    }
    for key in ("research", "launches", "flight", "landing"):
        out["stretches"][key] = {"ours": _median(r["ours"].get(key) for r in readings),
                                 "rival": _median(r["rival"].get(key) for r in raced)}
        out["turns_lost"][key] = _median((r.get("turns_lost") or {}).get(key) for r in raced)
    for turn in MARKS:
        rows = [r["marks"][str(turn)] for r in readings if str(turn) in r["marks"]]
        if not rows:
            continue
        table = {key: _median(row.get(key) for row in rows) for key in (
            "science", "techs", "cities", "population", "production", "campuses",
            "libraries", "universities", "research_labs", "districts",
            "campus_specialists", "housing_capped", "unhappy", "trade_routes",
            "trade_capacity", "gold_per_turn", "military", "builders", "suzerain")}
        for key in ("science", "techs", "cities", "population", "production"):
            table["rival_best_" + key] = _median(row["rival_best"].get(key) for row in rows)
            table["winner_" + key] = _median((row.get("winner") or {}).get(key) for row in rows)
        labels = sorted({label for row in rows for label in row["science_sources"]})
        table["science_sources_mean"] = {
            label: round(statistics.fmean(row["science_sources"].get(label, 0.0) for row in rows), 1)
            for label in labels}
        out["marks"][str(turn)] = table
    for label, _lo, _hi in PHASES:
        totals = Counter()
        for r in readings:
            totals.update(r["production"].get(label) or {})
        whole = sum(totals.values())
        if whole:
            out["production_share"][label] = {
                k: round(v / whole, 3) for k, v in sorted(totals.items(), key=lambda kv: -kv[1])}
    for index, (project, _tech) in enumerate(LAUNCHES):
        out["launch_turns_after_ready"][project] = _median(
            r["space"]["launches"][index]["turns_after_ready"] for r in readings)
    for policy in SCIENCE_POLICIES:
        rows = [r["policies"][policy] for r in readings if policy in r["policies"]]
        if rows:
            out["policies"][policy] = {
                "games_available": len(rows),
                "games_held": sum(1 for row in rows if row["turns_held"]),
                "held_share_of_available_turns": round(
                    sum(row["turns_held"] for row in rows)
                    / max(1, sum(row["turns_available"] for row in rows)), 3)}
    out["research"] = {
        "boosted_share": _median(r["research"]["boosted_share"] for r in readings),
        "off_road_before_rocketry": _median(
            len(r["research"]["off_road_before_rocketry"]) for r in readings
            if r["research"]["key"].get("TECH_ROCKETRY")),
        "idle_turns": _median(r["research"]["idle_turns"] for r in readings),
        # Over the games that reached Rocketry: the whole road was researched.
        "not_boosted_on_road": dict(Counter(
            tech for r in readings if r["research"]["key"].get("TECH_ROCKETRY")
            for tech in r["research"]["road_not_boosted"]).most_common()),
        "games_with_rocketry": sum(
            1 for r in readings if r["research"]["key"].get("TECH_ROCKETRY")),
    }
    out["space"] = {
        "spaceport": _median(r["space"]["spaceport"] for r in readings),
        "rocketry_to_spaceport": _median(r["space"]["rocketry_to_spaceport"] for r in readings),
        "spaceports": _median(r["space"]["spaceports"] for r in readings),
        "games_with_laser_work": sum(1 for r in readings if r["space"]["laser_city_turns"]),
        "games_laser_tech_by_launch": sum(
            1 for r in readings if r["space"]["laser_tech_by_launch"]),
        "launch_to_laser_offer": _median(r["space"]["launch_to_laser_offer"] for r in readings),
        "pads_at_launch": _median(r["space"]["pads_at_launch"] for r in readings),
        "games_launched": sum(1 for r in readings if r["ours"]["expedition_launched"]),
        "flight_speed_max": _median(r["space"]["flight"]["speed_max"] for r in readings),
        "rival_flight_speed_max": _median(
            r["rival"]["flight_detail"]["speed_max"] for r in raced),
    }
    return out


# --- printing ------------------------------------------------------------------

def _t(value) -> str:
    return "  - " if value is None else f"t{value:<3}"


def _short(name: str | None) -> str:
    return (name or "?").split("_", 1)[-1].replace("LAUNCH_", "").lower()


def _rationalism_line(counts: dict) -> str:
    return (f"  Rationalism held for {sum(counts.values())} observed turns"
            f" ({counts['eligible']} with a likely recipient,"
            f" {counts['no_recipient']} with none apparent, {counts['unknown']} unknown)")


def timeline(r: dict) -> str:
    """One game's reading as text."""
    lines = []
    result = ("WON" if r["won"] else "lost") if r["won"] is not None else "no result"
    lines.append(f"{r['run']}  {_short(r['civ'])}  {result} {_short(r['victory'])} "
                 f"t{r['end_turn']}" + (f"  winner {_short(r['winner']['civ'])}" if r["winner"] else ""))
    ours, rival, lost = r["ours"], r["rival"], r["turns_lost"]
    lines.append("  stretch       ours" + ("    rival   lost" if rival else ""))
    for key, label in (("research", "to Rocketry"), ("launches", "to launch"),
                       ("flight", "flight"), ("landing", "landing")):
        mine = ours.get(key)
        text = f"  {label:<12} {str(mine) if mine is not None else '-':>5}"
        if key == "landing" and ours.get("landing_projected") and mine is not None:
            text += "*"
        if rival:
            theirs = rival.get(key)
            text += f"  {str(theirs) if theirs is not None else '-':>6}"
            if key == "research" and rival.get("rocketry_at_first_sight"):
                text += "<"
            gap = lost.get(key)
            text += f"  {gap:+d}" if gap is not None else "     -"
        lines.append(text)
    lines.append("  (* projected at the last speed seen; < the rival had it when first met)")
    key = r["research"]["key"]
    lines.append("  techs: " + "  ".join(f"{_short(t)} {_t(key[t]).strip()}" for t in KEY_TECHS))
    if rival:
        lines.append("  rival: " + "  ".join(
            f"{_short(t)} {'<' if v['at_first_sight'] else ''}t{v['turn']}"
            for t, v in rival["techs"].items()))
    lines.append("  turn  sci(rival best) techs(rb) cities pop prod(rb) campus lib uni lab "
                 "capped unhappy routes")
    for turn in MARKS:
        m = r["marks"].get(str(turn))
        if not m:
            continue
        rb = m["rival_best"]
        lines.append(
            f"  t{turn:<4} {m['science']:>5.0f}({rb['science'] or 0:>4.0f}) "
            f"{m['techs']:>5}({int(rb['techs'] or 0):>2}) {m['cities']:>6} {m['population']:>3} "
            f"{m['production']:>4.0f}({rb['production'] or 0:>4.0f}) {m['campuses']:>6} "
            f"{m['libraries']:>3} {m['universities']:>3} {m['research_labs']:>3} "
            f"{m['housing_capped']:>6} {m['unhappy']:>7} {m['trade_routes']:>3}/{m['trade_capacity']}")
    for turn in MARKS:
        m = r["marks"].get(str(turn))
        if m:
            top = {k: v for k, v in m["science_sources"].items() if "/" not in k}
            lines.append(f"  science t{turn}: " + ", ".join(
                f"{k} {v:+.0f}" for k, v in sorted(top.items(), key=lambda kv: -kv[1])))
    lines.append(f"  founded {r['founded']}")
    lines.append(f"  campus {r['campus_turns']}  library {r['library_turns']}")
    lines.append(f"  university {r['university_turns']}  lab {r['research_lab_turns']}")
    res = r["research"]
    lines.append(f"  research: {res['techs']} techs, {res['boosted']} boosted "
                 f"({(res['boosted_share'] or 0) * 100:.0f}%), idle {res['idle_turns']} turns, "
                 f"off the road before Rocketry: {len(res['off_road_before_rocketry'])} "
                 f"(cost {res['off_road_cost']:.0f})")
    for label, row in r["production"].items():
        whole = sum(row.values()) or 1
        lines.append(f"  production {label}: " + ", ".join(
            f"{k} {100 * v / whole:.0f}%" for k, v in sorted(row.items(), key=lambda kv: -kv[1])
            if v / whole >= 0.02))
    space = r["space"]
    lines.append(f"  spaceport started {_t(space['spaceport_started'])} done {_t(space['spaceport'])} "
                 f"({space['spaceports']} built, {space['pads_at_launch']} at the launch); "
                 f"lasers: tech {_t(space['laser_tech'])}, offered {_t(space['laser_offered'])}, "
                 f"{space['laser_city_turns']} city-turns of laser work")
    for launch in space["launches"]:
        lines.append(f"    {_short(launch['project']):<22} tech {_t(launch['tech_turn'])} "
                     f"ready {_t(launch['ready'])} started {_t(launch['started'])} "
                     f"done {_t(launch['finished'])} in {launch['city'] or '-'} "
                     f"({launch['city_production'] or 0:.0f} prod)")
    flight = space["flight"]
    if flight["launched"]:
        lines.append(f"    flight: {flight['turns']} turns at up to {flight['speed_max']} ly/turn "
                     f"for {space['svp_needed']:.0f} ly"
                     + (" (projected)" if flight["projected"] else ""))
    held = [f"{_short(p)} {v['turns_held']}/{v['turns_available']}"
            for p, v in r["policies"].items()]
    lines.append("  cards (turns held / turns available): " + ", ".join(held))
    if any(r["rationalism_turns"].values()):
        lines.append(_rationalism_line(r["rationalism_turns"]))
    lines.append("  governments: " + ", ".join(f"t{t} {_short(g)}" for t, g in r["governments"]))
    if r["pingala"]:
        p = r["pingala"]
        lines.append(f"  Pingala t{p['appointed']}, researcher {_t(p['titles']['researcher'])}, "
                     f"space initiative {_t(p['titles']['space_initiative'])}, "
                     f"{p['cities']} cities")
    return "\n".join(lines)


def batch_text(b: dict) -> str:
    """The batch tables as text."""
    def cell(stat):
        return "-" if not stat else f"{stat['median']:g} (n={stat['n']}, {stat['low']:g}..{stat['high']:g})"
    lines = [f"{b['games']} games, {b['science_wins']} Science wins, "
             f"{b['lost_to_rival_science']} lost to a rival's Science victory"]
    lines.append("stretch (turns)          ours | winning rival | lost (paired)")
    for key in ("research", "launches", "flight", "landing"):
        lines.append(f"  {key:<10} {cell(b['stretches'][key]['ours'])} | "
                     f"{cell(b['stretches'][key]['rival'])} | {cell(b['turns_lost'][key])}")
    lines.append("medians at a turn: ours / best rival")
    for turn, table in b["marks"].items():
        def pair(key):
            mine, theirs = table.get(key), table.get("rival_best_" + key)
            return f"{mine['median'] if mine else '-'}/{theirs['median'] if theirs else '-'}"
        lines.append(f"  t{turn}: science {pair('science')} techs {pair('techs')} cities {pair('cities')} "
                     f"pop {pair('population')} production {pair('production')} | campuses "
                     f"{table['campuses']['median']} libraries {table['libraries']['median']} "
                     f"universities {table['universities']['median']} labs "
                     f"{table['research_labs']['median']} | housing-capped "
                     f"{table['housing_capped']['median']} unhappy {table['unhappy']['median']}")
        top = {k: v for k, v in table["science_sources_mean"].items() if "/" not in k}
        lines.append("        science from: " + ", ".join(
            f"{k} {v:+.1f}" for k, v in sorted(top.items(), key=lambda kv: -kv[1])))
    lines.append("production share by phase")
    for label, row in b["production_share"].items():
        lines.append(f"  {label}: " + ", ".join(f"{k} {100 * v:.0f}%" for k, v in row.items()
                                               if v >= 0.02))
    lines.append("launches: turns from buildable to done")
    for project, stat in b["launch_turns_after_ready"].items():
        lines.append(f"  {_short(project):<22} {cell(stat)}")
    s = b["space"]
    lines.append(f"spaceport {cell(s['spaceport'])}; Rocketry to Spaceport "
                 f"{cell(s['rocketry_to_spaceport'])}; Spaceports built {cell(s['spaceports'])}; "
                 f"of {s['games_launched']} games that launched: Offworld Mission known by the "
                 f"launch in {s['games_laser_tech_by_launch']}, laser work in "
                 f"{s['games_with_laser_work']}, pads at launch {cell(s['pads_at_launch'])}, turns "
                 f"flown before a laser could start {cell(s['launch_to_laser_offer'])}; "
                 f"top flight speed ours {cell(s['flight_speed_max'])} rival "
                 f"{cell(s['rival_flight_speed_max'])}")
    res = b["research"]
    lines.append(f"research: boosted share {cell(res['boosted_share'])}; techs off the road before "
                 f"Rocketry {cell(res['off_road_before_rocketry'])}; idle turns {cell(res['idle_turns'])}")
    lines.append(f"  road-to-Rocketry techs finished without their boost, of "
                 f"{res['games_with_rocketry']} games that reached it: " + ", ".join(
        f"{_short(t)} {n}" for t, n in list(res["not_boosted_on_road"].items())[:16]))
    lines.append("cards: games held / games available, share of available turns held")
    for policy, row in b["policies"].items():
        lines.append(f"  {_short(policy):<28} {row['games_held']}/{row['games_available']}  "
                     f"{100 * row['held_share_of_available_turns']:.0f}%")
    if any(b["rationalism_turns"].values()):
        lines.append(_rationalism_line(b["rationalism_turns"]))
    return "\n".join(lines)


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("runs", nargs="*", type=Path, help="run directories or event logs")
    ap.add_argument("--root", type=Path, help="read every run directory under DIR that has an event log")
    ap.add_argument("--lane", help="with --root: only runs whose summary.json victory_target is this")
    ap.add_argument("--timeline", action="store_true", help="print every game's timeline, not only the tables")
    ap.add_argument("--json", action="store_true")
    args = ap.parse_args(argv)
    runs = list(args.runs)
    if args.root:
        for run in sorted(p for p in args.root.iterdir() if p.is_dir()):
            if event_path(run) is None:
                continue
            if args.lane:
                summary = run / "summary.json"
                if not summary.exists() or json.loads(summary.read_text()).get("victory_target") != args.lane:
                    continue
            runs.append(run)
    readings = [r for r in map(run_reading, runs) if r is not None]
    if args.json:
        print(json.dumps({"games": readings, "batch": batch(readings)}, indent=1, default=list))
        return 0
    if len(readings) == 1 or args.timeline:
        for r in readings:
            print(timeline(r))
            print()
    if len(readings) != 1:
        print(batch_text(batch(readings)))
    return 0


if __name__ == "__main__":
    sys.exit(main())
