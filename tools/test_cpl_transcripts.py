"""Keep native replay fixtures reproducible with the private lobby tool."""
import json
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import cpl_draft as d  # noqa: E402


class SharedDraftTests(unittest.TestCase):
    def test_private_rounds_reproduce_the_native_fixtures(self):
        rounds = []
        for seeds in (("PremierStandard01", "Practice16"),
                      ("PrivateSecond01", "PrivateSecond02", "PrivateSecond03")):
            bans = d.rotation(rounds)
            rounds.append([d.generate(seed, bans) for seed in seeds])
        expected = json.loads(d.CATALOG.with_name("fixtures.json").read_text())
        self.assertEqual({"rounds": rounds, "next": d.rotation(rounds)}, expected)

    def test_roster_invariants(self):
        self.assertEqual(len(set(d.CIVILIZATIONS.values())), 57)
        self.assertEqual(d.MALI, {"LEADER_MANSA_MUSA", "LEADER_SUNDIATA_KEITA"})
        self.assertEqual(len(set(d.MAPS)), 9)
        self.assertEqual(d.TEAMS, (1, 2, 2, 1, 2, 1, 1, 2))
        self.assertEqual(d.ORDER, tuple((int(n), kind) for kind, order in (
            ("ban", "1212121212"), ("pick", "1221"), ("ban", "212121"), ("pick", "2112")
        ) for n in order))
        coastal = {d.CIVILIZATIONS[leader] for leader in d.COASTAL}
        self.assertEqual(d.COASTAL, {n for n, civ in d.CIVILIZATIONS.items() if civ in coastal})


if __name__ == "__main__":
    unittest.main()
