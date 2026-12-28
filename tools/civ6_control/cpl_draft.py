"""Generate or verify a private, uncast Premier League Season 6 draft.

The setting and order come from the sections Joining the lobby, Map Pool,
Bans, Draft, and Bans and picks of the October 2 rule set. See docs/CPL_DRAFT.md.
"""

from __future__ import annotations

import argparse
import json
from collections import Counter
from hashlib import sha256
from pathlib import Path

FORMAT = "cpl-premier-6-practice-1"
MAPS = ("lakes", "pangaea", "rich_highlands", "continents_islands", "east_west",
        "primordial", "rich_riverlands", "seven_seas", "tilted_axis")
TEAMS = (1, 2, 2, 1, 2, 1, 1, 2)
ORDER = tuple((int(team), step) for step, sequence in (
    ("ban", "1212121212"), ("pick", "1221"), ("ban", "212121"), ("pick", "2112")
) for team in sequence)
# The private lobby's Players:Expansion2_Players and resolved CivilizationLeaders.
# Apply the complete leader domain before resolving StartBiasTerrains. In particular,
# BBG sql/BBG_Expanded/TainoAnacaona.sql:6 removes the original Taino coast bias.
COASTAL = frozenset("LEADER_" + name for name in """
DIDO ELEANOR_ENGLAND ELIZABETH GITARJA HARALD_ALT HARDRADA HOJO JOAO_III JOHN_CURTIN KUPE
LIME_PHOE_AHIRAM LIME_THULE_DAVE PHILIP_II SUK_AL_HASAN TOKUGAWA VICTORIA VICTORIA_ALT
WILHELMINA
""".split())
LEADERS = COASTAL.union("LEADER_" + name for name in """
ABRAHAM_LINCOLN ALEXANDER AMANITORE AMBIORIX BARBAROSSA BASIL CATHERINE_DE_MEDICI
CATHERINE_DE_MEDICI_ALT CHANDRAGUPTA CLEOPATRA CLEOPATRA_ALT CVS_ANACAONA CYRUS
ELEANOR_FRANCE GANDHI GENGHIS_KHAN GILGAMESH GORGO HAMMURABI JADWIGA JAYAVARMAN JFD_OLYMPIAS
JFD_STANISLAW JULIUS_CAESAR KRISTINA KUBLAI_KHAN_CHINA KUBLAI_KHAN_MONGOLIA LADY_SIX_SKY
LADY_TRIEU LAURIER LAUTARO LIME_TEO_OWL LL_TEKINICH_II LUDWIG MANSA_MUSA MATTHIAS_CORVINUS
MENELIK MER_MARIA_THERESA MER_THEODORIC MONTEZUMA MVEMBA NADER_SHAH NZINGA_MBANDE PACHACUTI
PEDRO PERICLES PETER_GREAT POUNDMAKER QIN QIN_ALT RAMSES ROBERT_THE_BRUCE SALADIN
SALADIN_ALT SEJONG SEONDEOK SHAKA SIMON_BOLIVAR SUK_TRISONG_DETSEN SUK_VERCINGETORIX_DLC
SULEIMAN SULEIMAN_ALT SUNDIATA_KEITA TAMAR THEODORA TOMYRIS TRAJAN T_ROOSEVELT
T_ROOSEVELT_ROUGHRIDER WU_ZETIAN YONGLE
""".split())
MALI = {"LEADER_MANSA_MUSA", "LEADER_SUNDIATA_KEITA"}


def require(ok, why):
    if not ok:
        raise ValueError(why)


def verify_roster(db):
    """Check gameplay after DLC criteria and BBG leader changes have resolved."""
    rows = db.execute("""
        SELECT l.LeaderType, b.Tier FROM CivilizationLeaders l JOIN Civilizations c USING(CivilizationType)
          LEFT JOIN StartBiasTerrains b ON b.CivilizationType = l.CivilizationType AND b.TerrainType='TERRAIN_COAST'
        WHERE c.StartingCivilizationLevelType='CIVILIZATION_LEVEL_FULL_CIV'
    """)
    roster = dict(rows)
    missing = sorted(LEADERS - roster.keys())
    require(not missing, f"draft leaders failed to load: {', '.join(missing)}")
    require(set(roster) == LEADERS, "new gameplay leader, check the draft roster")
    require({leader for leader, tier in roster.items() if tier is not None} == COASTAL, "coastal bias changed")
    return {"leaders": len(LEADERS), "coastal": len(COASTAL)}


def checked_list(items, pool, label):
    require(isinstance(items, list) and all(isinstance(v, str) and v in pool for v in items),
            f"invalid {label}")
    require(len(items) == len(set(items)), f"duplicate {label}")
    return set(items)


def exclusions(bans):
    require(isinstance(bans, dict) and bans.keys() == {"maps", "leaders"}, "invalid round bans")
    maps = checked_list(bans["maps"], MAPS, "round map ban")
    leaders = checked_list(bans["leaders"], LEADERS, "round leader ban")
    require((len(maps), len(leaders)) in {(0, 0), (2, 8)}, "expected opening round or two map and eight leader bans")
    return maps, leaders


def validate(draft, expected=None):
    """Check the entire transcript, including a team's freedom to order its own seats."""
    require(isinstance(draft, dict) and draft.get("format") == FORMAT, "unrecognized draft")
    blocked_maps, blocked_leaders = exclusions(draft.get("automatic"))
    if expected is not None:
        require((blocked_maps, blocked_leaders) == exclusions(expected), "incorrect round bans")
    available = set(MAPS) - blocked_maps
    moves = draft.get("map_bans")
    require(isinstance(moves, list) and len(moves) == len(available) - 1, "incorrect number of map bans")
    for i, move in enumerate(moves):
        require(isinstance(move, list) and len(move) == 2 and type(move[0]) is int
                and move[0] == 1 + i % 2, "incorrect map ban order")
        require(isinstance(move[1], str) and move[1] in available, "unavailable map")
        available.remove(move[1])
    chosen = draft.get("map")
    require(chosen == available.pop(), "incorrect map survivor")
    east_west = chosen == "east_west"
    pool = LEADERS - blocked_leaders - (MALI if east_west else set())
    moves = draft.get("actions")
    require(isinstance(moves, list) and len(moves) == len(ORDER), "expected 24 actions")
    picked = {1: set(), 2: set()}
    for i, ((team, step), move) in enumerate(zip(ORDER, moves), 1):
        require(isinstance(move, list) and len(move) == 3 and type(move[0]) is int
                and move[:2] == [team, step], f"incorrect order at action {i}")
        leader = move[2]
        require(isinstance(leader, str) and leader in pool, f"unavailable leader at action {i}")
        pool = pool - {leader}
        if step == "pick":
            picked[team].add(leader)
    seats = draft.get("seats")
    require(len(checked_list(seats, LEADERS, "seat")) == len(TEAMS), "expected eight seats")
    for slot, (team, leader) in enumerate(zip(TEAMS, seats)):
        require(leader in picked[team], f"seat {slot} belongs to team {team}")
        if east_west and leader in COASTAL:
            require(TEAMS[:slot].count(team) < 2, f"coastal leader in front line at seat {slot}")
    return draft


def rotation(rounds):
    """Return the next regular season bans from completed private rounds."""
    require(isinstance(rounds, list), "expected a list of rounds")
    maps, leaders = Counter(), Counter()
    automatic = {"maps": [], "leaders": []}

    def take(counter, n):
        # League staff announce ties. Private series resolve theirs by stable ID.
        top = sorted(counter, key=lambda k: (-counter[k], k))[:n]
        require(len(top) == n, "too few distinct results to determine round bans")
        for key in top:
            del counter[key]
        return top

    for games in rounds:
        require(isinstance(games, list) and games, "expected a nonempty round")
        for game in games:
            validate(game, expected=automatic)
            maps[game["map"]] += 1
            leaders.update(game["seats"])
        automatic = {"maps": take(maps, 2), "leaders": take(leaders, 8)}
    return automatic


def generate(seed: str, automatic=None):
    """Reproducible practice choices, independent of Python's hash or random implementation."""
    require(isinstance(seed, str) and seed.strip(), "expected a nonempty practice seed")
    if automatic is None:
        automatic = rotation([])
    blocked_maps, blocked_leaders = exclusions(automatic)

    def rank(value):
        return sha256(f"{FORMAT}\0{seed}\0{value}".encode()).digest(), value

    maps = sorted(set(MAPS) - blocked_maps, key=rank)
    chosen = maps.pop()
    east_west = chosen == "east_west"
    pool = sorted(LEADERS - blocked_leaders - (MALI if east_west else set()), key=rank)
    rosters = {1: [], 2: []}
    actions = []
    for team, step in ORDER:
        back_full = east_west and sum(leader in COASTAL for leader in rosters[team]) == 2
        leader = next(name for name in pool if step == "ban" or not back_full or name not in COASTAL)
        pool.remove(leader)
        actions.append([team, step, leader])
        if step == "pick":
            rosters[team].append(leader)
    if east_west:
        for roster in rosters.values():
            roster.sort(key=lambda leader: leader not in COASTAL)
    return validate(dict(format=FORMAT, automatic=automatic, map=chosen,
                         map_bans=[[1 + i % 2, name] for i, name in enumerate(maps)],
                         actions=actions, seats=[rosters[team].pop(0) for team in TEAMS]))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    action = parser.add_mutually_exclusive_group(required=True)
    action.add_argument("--seed", help="private draft seed, separate from the Firaxis seeds")
    action.add_argument("--check", type=Path, help="verify a JSON draft")
    parser.add_argument("--history", type=Path, help="JSON list of completed private rounds")
    args = parser.parse_args()
    try:
        bans = rotation(json.loads(args.history.read_text())) if args.history else None
        if args.check:
            draft = validate(json.loads(args.check.read_text()), expected=bans)
        else:
            draft = generate(args.seed, bans)
    except (OSError, ValueError) as error:
        parser.error(str(error))
    print(json.dumps(draft, indent=2, sort_keys=True))


if __name__ == "__main__":
    main()
