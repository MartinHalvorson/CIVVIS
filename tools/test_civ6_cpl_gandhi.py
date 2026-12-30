"""Check Gandhi's founding grant in the resolved Premier gameplay database."""

import os
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_ability_values as abilities  # noqa: E402
import civ6_fidelity as fidelity  # noqa: E402


class LeagueGandhi(unittest.TestCase):
    @unittest.skipUnless(os.environ.get("CIVVIS_CPL_DATABASE"), "requires a private Premier gameplay database")
    def test_extra_belief_is_attached_to_satyagraha_on_founding(self):
        tables = fidelity.load_cache_database(Path(os.environ["CIVVIS_CPL_DATABASE"])).tables
        grant = "EXTRA_BELIEF_MODIFIER"
        self.assertEqual(abilities.attachments(tables)[grant], {("TraitModifiers", "TRAIT_LEADER_SATYAGRAHA")})
        self.assertEqual(abilities.circumstances(tables, grant, set()), {
            "type": "MODIFIER_PLAYER_ADD_BELIEF", "once": ("0", "0"), "for whom": None,
            "to what": (None, (("REQUIREMENT_FOUNDED_NO_RELIGION", "1", (), None),)), "arguments": [],
        })


if __name__ == "__main__":
    unittest.main()
