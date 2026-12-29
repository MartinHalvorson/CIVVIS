"""Public draft information alone can reproduce a private FFA lineup."""

import io
import json
import sys
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from tools.civ6_control import cpl_draft, ffa_draft as draft  # noqa: E402


class Draft(unittest.TestCase):
    def test_every_map_still_fields_ten_after_losing_both_favorites(self):
        self.assertEqual(set(draft.MAPS), {*cpl_draft.MAPS, "highlands"})
        self.assertLessEqual(set(draft.PLANS), cpl_draft.LEADERS)
        self.assertLessEqual(set.union(*draft.RAIDERS.values()), cpl_draft.LEADERS)
        self.assertEqual({p.lane for p in draft.PLANS.values()}, {"inland", "coast", "border", "flexible"})
        for map_id in draft.MAPS:
            with self.subTest(map_id=map_id):
                initial = draft.recommend(map_id, slot=4)
                ranking = initial["ranked"]
                self.assertEqual({r["leader"] for r in ranking}, cpl_draft.LEADERS)
                self.assertTrue(all(r["score"] == sum(r["points"].values()) for r in ranking))
                self.assertTrue(all(r["opening"] for r in ranking[:3]))
                bans = [initial["pick"], initial["backups"][0]]
                later = draft.recommend(map_id, slot=4, bans=bans)
                self.assertEqual(later["pick"], initial["backups"][1])
                self.assertEqual(later["seats"][4], later["pick"])
                self.assertFalse(set(bans).intersection(later["seats"]))
                self.assertEqual(len({cpl_draft.CIVILIZATIONS[key] for key in later["seats"]}), 10)
                self.assertEqual(later, draft.recommend(map_id, bans=reversed(bans), slot=4))

    def test_map_changes_the_pick_with_an_identical_offer(self):
        offer = ["LEADER_TRAJAN", "LEADER_PACHACUTI", "LEADER_DIDO", "LEADER_LAURIER", "LEADER_JAYAVARMAN"]
        for map_id, first in zip(("pangaea", "rich_highlands", "continents_islands",
                                  "tilted_axis", "rich_riverlands"), offer):
            self.assertEqual(draft.recommend(map_id, offer=offer)["pick"], first)

    def test_the_two_denials_in_the_practice_guide(self):
        state = draft.recommend("rich_riverlands", bans=["LEADER_JAYAVARMAN", "LEADER_SEONDEOK"])
        self.assertEqual(state["pick"], "LEADER_WILHELMINA")
        offer = ["LEADER_DIDO", "LEADER_GITARJA", "LEADER_JOHN_CURTIN"]
        bans = ["CIVILIZATION_ENGLAND", "LEADER_HOJO"]
        self.assertEqual(draft.recommend("continents_islands", offer=offer, bans=bans)["pick"], "LEADER_DIDO")
        known = [(7, "LEADER_HARDRADA")]
        state = draft.recommend("continents_islands", offer=offer, bans=bans, known=known)
        self.assertEqual(state["pick"], "LEADER_GITARJA")

    def test_overlay_tier_is_credited_once_and_only_for_matching_terrain(self):
        self.assertEqual(draft.placement("LEADER_KUPE", ("coast",)), (1, "coast"))
        self.assertEqual(draft.placement("LEADER_WILHELMINA", ("river", "coast")), (2, "river"))
        self.assertEqual(draft.placement("LEADER_PACHACUTI", ("mountain",)), (3, "mountain"))
        self.assertEqual(draft.placement("LEADER_LADY_TRIEU", ("marsh",)), (3, "marsh"))
        self.assertIsNone(draft.placement("LEADER_PETER_GREAT", ("hills",)))
        self.assertIsNone(draft.placement("LEADER_CVS_ANACAONA", ("coast",)))
        for key in cpl_draft.LEADERS:
            self.assertEqual(bool(draft.placement(key, ("coast",))), key in cpl_draft.COASTAL, key)

    def test_score_explanations_reflect_the_guide(self):
        def points(key, map_id, pressure=()):
            return draft.score("LEADER_" + key, draft.MAPS[map_id], pressure)["points"]

        self.assertEqual(points("TRAJAN", "pangaea"), {"prepared": 2, "inland": 3, "land timing": 3})
        self.assertEqual(points("POUNDMAKER", "pangaea"), {"prepared": 2, "flexible": 1, "land timing": 3})
        self.assertEqual(points("CLEOPATRA", "rich_riverlands"), {"river tier 5": 1})
        self.assertEqual(points("SEJONG", "highlands"), {"hills tier 4": 2})
        self.assertEqual(points("WILHELMINA", "rich_riverlands")["river tier 2"], 3)
        self.assertEqual(points("PACHACUTI", "highlands")["mountain tier 3"], 2)
        self.assertEqual(points("DIDO", "continents_islands", {"sea"})["slow under pressure"], -2)
        self.assertEqual(points("GITARJA", "continents_islands", {"sea"})["sea defense"], 4)

    def test_catalog_drift_cannot_silently_drop_a_civilization(self):
        with patch.object(draft.bias, "civs", return_value={}), self.assertRaisesRegex(ValueError, "catalog"):
            draft.preferences.__wrapped__()

    def test_explicit_public_attacker_changes_both_land_and_water_picks(self):
        for map_id, kind, threat, response in [
            ("pangaea", "land", "LEADER_TOMYRIS", "LEADER_AMANITORE"),
            ("continents_islands", "sea", "LEADER_HARDRADA", "LEADER_GITARJA"),
        ]:
            default = draft.recommend(map_id)
            self.assertEqual(default["pressure"], {})
            self.assertNotEqual(default["pick"], response)
            result = draft.recommend(map_id, known=[(7, threat)])
            self.assertEqual(result["pressure"], {kind: [threat]})
            self.assertEqual(result["pick"], response)
            self.assertEqual(result["seats"][7], threat)
            self.assertEqual(result["seats"].count(threat), 1)

    def test_no_team_rules_and_known_slots_survive_filling(self):
        result = draft.recommend("east_west", slot=6, offer=["LEADER_MANSA_MUSA"],
                                 known=[(8, "LEADER_DIDO"), (9, "LEADER_JOHN_CURTIN")])
        self.assertEqual(result["seats"][6], "LEADER_MANSA_MUSA")
        self.assertEqual(result["seats"][8:], ["LEADER_DIDO", "LEADER_JOHN_CURTIN"])
        self.assertEqual(result["backups"], [])

    def test_bans_hand_and_pool_intersect_before_scoring(self):
        pool = ["LEADER_TRAJAN", "LEADER_JULIUS_CAESAR", "LEADER_BARBAROSSA", "LEADER_KUPE", "LEADER_HOJO"]
        state = draft.recommend("pangaea", pool=pool, offer=pool[:-1] + ["LEADER_POUNDMAKER"],
                                bans=["CIVILIZATION_ROME", "LEADER_BARBAROSSA"])
        self.assertEqual(state["pick"], "LEADER_KUPE")
        self.assertIsNone(state["ranked"][0]["opening"])
        self.assertEqual(state["backups"], [])
        self.assertIsNone(state["seats"])

    def test_civilization_denial_and_single_leader_denial_are_different(self):
        pool = ["LEADER_TRAJAN", "LEADER_JULIUS_CAESAR", "LEADER_QIN"]
        state = draft.recommend("pangaea", pool=pool)
        self.assertEqual(state["backups"], ["LEADER_JULIUS_CAESAR", "LEADER_QIN"])
        self.assertEqual(state["civilization_backups"], ["LEADER_QIN"])
        self.assertEqual(draft.recommend("pangaea", pool=pool, bans=["CIVILIZATION_ROME"])["pick"], "LEADER_QIN")
        known = [(1, "LEADER_JULIUS_CAESAR")]
        self.assertEqual(draft.recommend("pangaea", pool=pool, known=known)["pick"], "LEADER_QIN")
        self.assertEqual(draft.recommend("pangaea", pool=pool, known=known, variants=True)["pick"], "LEADER_TRAJAN")

    def test_reject_conflicts_or_invented_ids_before_drawing(self):
        with self.assertRaisesRegex(ValueError, "unknown map"):
            draft.recommend("unpublished")
        roman = (2, "LEADER_TRAJAN")
        for args in [dict(pool=[]), dict(offer=[]), dict(bans=["ROME"]), dict(offer=["LEADER_UNKNOWN"]),
                     dict(pool=["LEADER_HOJO"] * 2), dict(offer=["LEADER_TRAJAN"], bans=["LEADER_TRAJAN"]),
                     dict(slot=10), dict(slot=2, known=[roman]), dict(known=[(-1, "LEADER_TRAJAN")]),
                     dict(known=[roman, (3, "LEADER_JULIUS_CAESAR")]),
                     dict(known=[roman, (3, "LEADER_TRAJAN")], variants=True),
                     dict(known=[roman, (2, "LEADER_HOJO")]), dict(known=[roman], bans=["CIVILIZATION_ROME"])]:
            with self.subTest(args=args), self.assertRaises(ValueError):
                draft.recommend("pangaea", **args)

    def cli(self, *args):
        out = io.StringIO()
        with patch.object(sys, "argv", ["ffa_draft", "--map", "lakes", *args]), redirect_stdout(out):
            draft.main()
        return out.getvalue()

    def test_roster_command_matches_json_and_rejects_board_inputs(self):
        args = ("--slot", "3", "--known", "2=LEADER_DIDO", "--ban", "LEADER_TRAJAN",
                "--offer", "LEADER_HOJO", "--offer", "LEADER_TOKUGAWA")
        report = json.loads(self.cli(*args))
        self.assertEqual(self.cli(*args, "--leaders").strip().split(","), report["seats"])
        self.assertEqual(report["seats"][3], "LEADER_TOKUGAWA")
        self.assertEqual(report["seats"][2], "LEADER_DIDO")
        for bad in [("--seed", "42"), ("--board", "x"), ("--ba", "LEADER_DIDO"),
                    ("--pool", "LEADER_HOJO", "--leaders")]:
            with self.subTest(bad=bad), redirect_stderr(io.StringIO()), self.assertRaises(SystemExit) as failure:
                self.cli(*bad)
            self.assertEqual(failure.exception.code, 2)


if __name__ == "__main__":
    unittest.main()
