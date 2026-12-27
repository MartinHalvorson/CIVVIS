"""Make a release exercise both battle recordings even if all workers agree."""
import hashlib
import json
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_embedded_orders as worker  # noqa: E402


def row(kind, subject, verb, x=None, y=None):
    return dict(kind=kind, subject=subject, verb=verb, x=x, y=y)


def opening(recording):
    return json.loads(next(worker.frames(worker.FIXTURE.with_name(recording), 1))[1].splitlines()[-1])


def sample_orders(plan: str) -> str:
    """Synthetic reply digests for the plans in the release tests."""
    if plan == "workshop:forward":
        plan = "workshop:jack"
    return hashlib.sha256(plan.encode()).hexdigest()


def sample_actions(recording):
    """A complete synthetic receipt for the tests that stub out the worker."""
    if recording in worker.WAR_OPENINGS:
        return ["city fire", "declaration", "ranged fire"]
    if recording == worker.ASSAULT:
        return ["bombardment", "melee assault"]
    return []


class WorkshopBattles(unittest.TestCase):
    def test_war_needs_the_two_real_shots_and_a_legal_declaration_for_domination(self):
        shots = [row("city_strike", 65536, None, 50, 30), row("unit", 3145750, "MOVE_TO", 47, 27),
                 row("unit", 3145750, "RANGE_ATTACK", 46, 28)]
        for name in sorted(worker.WAR_OPENINGS):
            board = opening(name)
            with self.subTest(name=name):
                fire = worker.battle_actions(board, shots)
                self.assertEqual(fire, {"city fire", "ranged fire"})
                self.assertEqual(worker.battle_actions(board, shots[::-1]), {"city fire"})
                worker.require_battle(name, "workshop:moonshot", fire)
                for plan in ("workshop:siege", "domination"):
                    declaration = row("war", 3, "DECLARE")
                    all_three = worker.battle_actions(board, [declaration, *shots])
                    worker.require_battle(name, plan, all_three)
                    for lost in all_three:
                        with self.assertRaisesRegex(ValueError, lost):
                            worker.require_battle(name, plan, all_three - {lost})
                    for bad in (row("war", 5, "DECLARE"), row("war", 3, "DECLARE_FORMAL_WAR"),
                                row("denounce", 3, "DECLARE")):
                        with self.assertRaisesRegex(ValueError, "declaration"):
                            worker.require_battle(name, plan, worker.battle_actions(board, [bad, *shots]))
                enemy = next(r for r in board["rivals"] if r["player"] == 3)
                enemy["can_declare"] = False
                self.assertNotIn("declaration", worker.battle_actions(board, [declaration]))
                enemy.update(can_declare=True, at_war=True)
                self.assertNotIn("declaration", worker.battle_actions(board, [declaration]))

    def test_city_and_unit_must_belong_to_the_seat_and_target_a_hostile_on_this_board(self):
        board = opening("live_mirror_war_events.jsonl")
        decoys = [row("unit", 3145750, "MOVE_TO", 46, 28), row("combat_policy", 3145750, "RANGE_ATTACK", 46, 28),
                  row("city_strike", 65536, None, 51, 29), row("city_strike", -1, None, 50, 30),
                  row("unit", -1, "RANGE_ATTACK", 46, 28), row("unit", 3145750, "RANGE_ATTACK", 48, 26),
                  row("city_strike", 327684, None, 67, 14), row("unit", 2359312, "RANGE_ATTACK", 67, 14)]
        self.assertFalse(worker.battle_actions(board, decoys))
        city = next(c for c in board["cities"] if c["id"] == 65536)
        city["wall_damage"] = city["max_wall_damage"]
        self.assertFalse(worker.battle_actions(board, [row("city_strike", 65536, None, 50, 30)]))

    def test_only_a_real_assault_on_the_last_enemy_city_counts(self):
        name = worker.ASSAULT
        board = opening(name)
        bombard = row("unit", 11534359, "RANGE_ATTACK", 17, 13)
        approach = row("unit", 8126498, "MOVE_TO", 16, 13)
        charge = row("unit", 8126498, "ATTACK", 17, 13)
        for lost, remaining in (("bombardment", charge), ("melee assault", bombard)):
            with self.assertRaisesRegex(ValueError, lost):
                worker.require_battle(name, "workshop:siege", worker.battle_actions(board, [approach, remaining]))
        orders = [bombard, approach, charge]
        actions = worker.battle_actions(board, orders)
        self.assertEqual(actions, {"bombardment", "melee assault"})
        worker.require_battle(name, "domination", actions)
        # A civilian capture, movement to the right tile and attacks on the
        # wrong tile or with a spent unit cannot stand in for a city assault.
        decoys = [row("unit", 11010048, "CAPTURE", 19, 14), dict(charge, verb="MOVE_TO"), dict(charge, y=14),
                  dict(charge, verb="RANGE_ATTACK"), dict(bombard, verb="ATTACK"), charge,
                  dict(bombard, subject=8650765), dict(charge, subject=5308431)]
        self.assertFalse(worker.battle_actions(board, decoys))
        next(u for u in board["units"] if u["id"] == charge["subject"])["attacks_remaining"] = 0
        self.assertEqual(worker.battle_actions(board, orders), {"bombardment"})
        enemy = next(r for r in board["rivals"] if r["player"] == 3)
        enemy["at_war"] = False
        self.assertFalse(worker.battle_actions(board, orders))
        enemy["at_war"] = True
        enemy["cities"].append(dict(x=17, y=11))
        self.assertFalse(worker.battle_actions(board, orders))
