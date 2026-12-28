"""Prevent stale simulator data and incomplete Premier lobbies from qualifying."""

from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import cpl_rules as rules  # noqa: E402


class SimulatorRules(unittest.TestCase):
    def test_merge_removes_only_explicit_nulls_from_existing_objects(self):
        base = dict(cities={"a": 1, "b": [2, 3]}, numbers=[0, 1])
        rules.merge(base, dict(cities={"a": None, "c": 3}, numbers=[4], new={"preserve": None}))
        self.assertEqual(base, dict(cities={"b": [2, 3], "c": 3}, numbers=[4], new={"preserve": None}))
        with self.assertRaises(ValueError):
            rules.merge(base, [])

    def test_an_empty_incomplete_changed_or_extra_overlay_is_rejected(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            files = {"governors": {"base": 3}}
            for bad in ({}, files):
                with self.assertRaisesRegex(ValueError, "differs"):
                    rules.check_files(root, bad)
            saved = root / "governors.json"
            saved.write_text(rules.bbg.text(files["governors"]))
            (root / "mod.json").write_text("{}")
            rules.check_files(root, files)
            with self.assertRaisesRegex(ValueError, "differs"):
                rules.check_files(root, {"governors": {"base": 5}})
            (root / "old.json").write_text("{}")
            with self.assertRaisesRegex(ValueError, "old"):
                rules.check_files(root, files)

    def test_a_different_or_missing_ruleset_and_a_held_board_are_rejected(self):
        shape = dict(width=84, height=54)
        lobby = dict(**shape, shape="flat", world_age="new", start_position="balanced",
                     start_era=0, disasters=0, barbarians=False, leader_pool="civ6", mercy_rule=None,
                     modes=[], required_victory_types=1, victories=dict(science=True, culture=True,
                        domination=True, diplomatic=True, score=True, religious=True),
                     excluded_natural_wonders=["bermuda_triangle", "matterhorn", "namib_sand_sea"])
        seat = {str(i): 0 for i in range(8)}
        r = dict(format="pl6_4v4_practice", ruleset="cpl_practice", speed="online", max_turns=250,
                 turn_structure="simultaneous", start_accepted=True, rules_fingerprint="expected",
                 difficulty="prince", cheat_levels=seat, lobby=lobby, starts=dict(pl6_review=[]))
        rules.check_lobby(r, shape, "expected")
        for change in (dict(rules_fingerprint="old"), dict(cheat_levels={}), dict(cheat_levels=seat | {"5": 2}),
                       dict(start_accepted=False), dict(starts=dict(pl6_review=["review"])), dict(cheat_levels=seat | {"6": False}),
                       dict(ruleset="bbg"), dict(lobby=lobby | {"width": 85}), dict(turn_structure="sequential")):
            with self.subTest(change=change), self.assertRaises(ValueError):
                rules.check_lobby(r | change, shape, "expected")
        del r["rules_fingerprint"]
        with self.assertRaisesRegex(ValueError, "rules data"):
            rules.check_lobby(r, shape, "expected")
