"""Rank legal picks before board generation for private ten-player FFA practice."""

from __future__ import annotations

import argparse
import json
from functools import cache
from typing import NamedTuple

from tools import civ6_cpl_bias as bias

from .cpl_draft import CIVILIZATIONS, LEADERS, checked_list, require

SEATS = 10


class Map(NamedTuple):
    lane: str
    terrain: tuple[str, ...]


# Public descriptions in civvis-rules/src/setup.rs. No map or game seed.
MAPS = {
    "pangaea": Map("inland", ("land",)),
    "lakes": Map("inland", ("land", "inland_seas")),
    "seven_seas": Map("flexible", ("land", "inland_seas")),
    "highlands": Map("inland", ("hills", "mountain")),
    "rich_highlands": Map("inland", ("hills", "mountain")),
    "rich_riverlands": Map("inland", ("hills", "river")),
    "continents_islands": Map("coast", ("coast", "ocean")),
    "east_west": Map("border", ("land",)),
    "primordial": Map("coast", ("coast", "jungle", "marsh")),
    "tilted_axis": Map("flexible", ("tundra",)),
}


class Plan(NamedTuple):
    lane: str
    opportunity: str
    exposure: str
    opening: str


# Economic windows from the civ notes in data/civs.json and the BBG overlay.
# A rehearsal list, not a tier list. Unprepared leaders remain eligible.
PLANS = {
    "LEADER_TRAJAN": Plan("inland", "land", "normal",
        "Use free Monuments to accelerate civics. Escort the next reachable road site."),
    "LEADER_JAYAVARMAN": Plan("inland", "river", "slow",
        "Reserve a river Holy Site for food and housing. Check defense before the Aqueduct."),
    "LEADER_PACHACUTI": Plan("inland", "mountain", "normal",
        "Pair Terrace Farms with mountains. Send domestic food routes from mountain cities."),
    "LEADER_SEONDEOK": Plan("inland", "hills", "slow",
        "Keep a hill for a Seowon with mines. Cover cities with Governors before Feudalism."),
    "LEADER_PETER_GREAT": Plan("inland", "tundra", "normal",
        "Secure food before extending into tundra for faith and production."),
    "LEADER_PEDRO": Plan("inland", "jungle", "slow",
        "Save rainforest for Campus and trade adjacency. Avoid clearing the cluster."),
    "LEADER_DIDO": Plan("coast", "ocean", "slow",
        "Build the Government Plaza for trade capacity. Protect embarked Settlers."),
    "LEADER_GITARJA": Plan("coast", "coast", "sea",
        "Start coastal faith at Sailing. Keep enough to purchase naval defense."),
    "LEADER_HARDRADA": Plan("coast", "ocean", "sea",
        "Scout for connected coasts before committing to naval melee raids at Shipbuilding."),
    "LEADER_JOHN_CURTIN": Plan("coast", "coast", "normal",
        "Secure coastal housing and high-appeal districts. Keep room for Pastures."),
    "LEADER_AMANITORE": Plan("border", "land", "land",
        "Use faster ranged production for defense. Return to districts once safe."),
    "LEADER_AMBIORIX": Plan("border", "hills", "land",
        "Mine early for culture. Train defenders after Bronze Working for more culture."),
    "LEADER_LADY_TRIEU": Plan("border", "marsh", "land",
        "Hold wooded or wet ground. Preserve features for specialty districts."),
    "LEADER_SIMON_BOLIVAR": Plan("border", "land", "land",
        "Use extra movement to screen Settlers. Reassess pressure at the Classical era."),
    "LEADER_LADY_SIX_SKY": Plan("border", "land", "land",
        "Build a compact core within six tiles of the capital. Farm for housing."),
    "LEADER_POUNDMAKER": Plan("flexible", "land", "normal",
        "Use the Pottery trade route to claim land. Look for food from camps and pastures."),
    "LEADER_WILHELMINA": Plan("flexible", "river", "normal",
        "Reserve river bends for Campuses and Industrial Zones. Add Harbors where useful."),
    "LEADER_TOKUGAWA": Plan("flexible", "inland_seas", "normal",
        "Cluster districts at domestic trade destinations. Recheck routes at Education."),
    "LEADER_BARBAROSSA": Plan("flexible", "land", "normal",
        "Exploit the extra district slot. Screen for opposing unique units."),
    "LEADER_LAURIER": Plan("flexible", "tundra", "normal",
        "Farm flat tundra first. Save tundra hill farms for Civil Engineering."),
}

# These public picks flag a possible attack window. They never imply proximity.
RAIDERS = {
    "land": {"LEADER_TOMYRIS", "LEADER_GENGHIS_KHAN", "LEADER_ALEXANDER",
             "LEADER_SIMON_BOLIVAR", "LEADER_AMANITORE", "LEADER_CYRUS"},
    "sea": {"LEADER_HARDRADA", "LEADER_GITARJA"},
}


@cache
def preferences():
    """Resolve the projection's terrain, river and feature tiers by host ID."""
    names = bias.civs()
    for code, (name, _) in bias.expanded.CIVS.items():
        names[name] = "CIVILIZATION_" + code
    require(set(names.values()) == set(CIVILIZATIONS.values()), "update the placement catalog")
    tiers = {key: {} for key in names.values()}
    for path in ("data/civs.json", "mods/better-balanced-game/civs.json", "mods/cpl-practice/civs.json"):
        for name, row in json.loads((bias.ROOT / path).read_text(encoding="utf-8")).items():
            if name in names and "start_bias" in row:
                fields = tiers[names[name]]
                if row["start_bias"] is None:
                    fields.clear()
                else:
                    # All consumed fields are scalars or lists, replaced as a whole.
                    fields.update(row["start_bias"])
    return tiers


def placement(leader, terrain):
    row = preferences()[CIVILIZATIONS[leader]]
    matches = []
    for feature in row.get("terrain") or ():
        kind = feature["terrain"]
        if kind in terrain:
            matches.append((feature["tier"], kind))
        # Generic high ground does not imply tundra or desert hills.
        if feature.get("hills") and "hills" in terrain and kind in ("grassland", "plains"):
            matches.append((feature["tier"], "hills"))
    if "river" in terrain and row.get("river_tier"):
        matches.append((row["river_tier"], "river"))
    for group in (row, *(row.get("additional") or ())):
        for kind in group.get("feature") or ():
            if kind in terrain:
                matches.append((group.get("tier") or group["feature_tier"], kind))
    # A group of hill preferences or a multi-feature start earns just one credit.
    return min(matches) if matches else None


def score(leader, profile, pressure):
    plan = PLANS.get(leader)
    points = {}
    if plan:
        points["prepared"] = 2
        if plan.lane == profile.lane:
            points[plan.lane] = 3
        elif plan.lane == "flexible":
            points["flexible"] = 1
        if plan.opportunity in profile.terrain:
            points[f"{plan.opportunity} timing"] = 3
        if plan.exposure in pressure:
            points[f"{plan.exposure} defense"] = 4
        elif pressure and plan.exposure == "slow":
            points["slow under pressure"] = -2
    if match := placement(leader, profile.terrain):
        tier, kind = match
        points[f"{kind} tier {tier}"] = 3 if tier <= 2 else 2 if tier <= 4 else 1
    return dict(leader=leader, civilization=CIVILIZATIONS[leader], score=sum(points.values()),
                points=points, lane=plan.lane if plan else None, opening=plan.opening if plan else None)


def recommend(map_id, *, slot=0, pool=None, offer=None, bans=(), known=(), variants=False):
    """Constrain the focal pick separately from the public table's practice pool."""
    require(map_id in MAPS, "unknown map")
    require(type(slot) is int and slot in range(SEATS), "invalid focal seat")
    legal = LEADERS if pool is None else checked_list(list(pool), LEADERS, "pool")
    blocked = checked_list(list(bans), LEADERS | set(CIVILIZATIONS.values()), "ban")
    legal = {key for key in legal if key not in blocked and CIVILIZATIONS[key] not in blocked}
    hand = legal if offer is None else checked_list(list(offer), LEADERS, "offer")
    seats = [None] * SEATS
    used = set()

    def identity(key):
        return key if variants else CIVILIZATIONS[key]

    for index, key in known:
        require(type(index) is int and index in range(SEATS) and index != slot and seats[index] is None,
                "invalid opposing seat")
        require(key in legal and identity(key) not in used, "unavailable opposing pick")
        seats[index] = key
        used.add(identity(key))
    profile = MAPS[map_id]
    kind = "sea" if "coast" in profile.terrain else "land"
    raiders = sorted(RAIDERS[kind].intersection(seats))
    pressure = {kind: raiders} if raiders else {}
    ranking = [score(key, profile, pressure) for key in legal if identity(key) not in used]
    ranking.sort(key=lambda row: (-row["score"], row["leader"]))
    choices = [row for row in ranking if row["leader"] in hand]
    require(choices, "no legal leader remains in the offer or pool")
    pick = seats[slot] = choices[0]["leader"]
    used.add(identity(pick))
    # Fill only missing practice opponents, without using them to inform the pick.
    available = iter(ranking)
    for index, key in enumerate(seats):
        if key is None:
            for row in available:
                if identity(row["leader"]) not in used:
                    seats[index] = row["leader"]
                    used.add(identity(row["leader"]))
                    break
    by_civ = {}
    for row in choices:
        by_civ.setdefault(row["civilization"], row["leader"])
    return dict(map=map_id, slot=slot, pick=pick, backups=[r["leader"] for r in choices[1:3]],
                civilization_backups=list(by_civ.values())[1:3], pressure=pressure, ranked=choices,
                seats=seats if all(seats) else None)


def opponent(value):
    index, _, leader = value.partition("=")
    return int(index), leader


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--map", required=True, choices=sorted(MAPS))
    parser.add_argument("--slot", type=int, default=0, help="the CIVVIS seat, from 0 to 9")
    parser.add_argument("--known", action="append", type=opponent, default=[], metavar="SLOT=LEADER_ID",
                        help="fix a public opponent pick, repeat for more")
    parser.add_argument("--pool", action="append", help="eligible lobby leader before picks, repeat to list")
    parser.add_argument("--offer", action="append", help="leader offered to the CIVVIS seat, repeat to list")
    parser.add_argument("--ban", action="append", default=[], help="leader or civilization ban, repeat to list")
    parser.add_argument("--variants", action="store_true", help="permit different leaders of the same civilization")
    parser.add_argument("--leaders", action="store_true", help="only print a ten-player CSV practice roster")
    args = parser.parse_args()
    try:
        draft = recommend(args.map, slot=args.slot, known=args.known, pool=args.pool, offer=args.offer,
                          bans=args.ban, variants=args.variants)
    except ValueError as error:
        parser.error(str(error))
    if args.leaders:
        if not draft["seats"]:
            parser.error("too few eligible choices for ten seats")
        print(",".join(draft["seats"]))
    else:
        print(json.dumps(draft, indent=2, sort_keys=True))


if __name__ == "__main__":
    main()
