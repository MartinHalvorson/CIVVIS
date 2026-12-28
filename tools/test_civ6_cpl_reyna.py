"""Keep the Merchant's grouped bonuses conditional on the full host inventory."""

from contextlib import closing
import json
import os
from pathlib import Path
import sqlite3
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_bbg_overlay as bbg  # noqa: E402
import civ6_bbg_reyna as reyna  # noqa: E402

DATABASE = os.environ.get("CIVVIS_CPL_DATABASE")


class ReynaTests(unittest.TestCase):
    def test_the_league_replaces_renewable_subsidizer_and_keeps_both_capacity_grants(self):
        changes = json.loads((bbg.OUT / "governors.json").read_text(encoding="utf-8"))
        titles = changes["reyna"]["promotions"]
        self.assertIsNone(titles["renewable_subsidizer"])
        self.assertEqual(titles["harbormaster"]["effects"], {"market_lighthouse_capacity": 1})
        self.assertEqual(titles["tax_collector"]["effects"], {"trade_route_capacity": 1})
        self.assertEqual(titles["foreign_exchange"]["requires"], ["tax_collector"])
        self.assertEqual(titles["contractor"]["effects"],
                         {"support_purchase_discount_pct": 50, "building_purchase_discount_pct": 50})

    def test_science_and_culture_must_match_and_require_the_right_technology(self):
        def pair():
            return {reyna.key(reyna.PASSING, owner=reyna.ECONOMICS, YieldType=kind):
                    "economics_foreign_exchange" for kind in ("YIELD_SCIENCE", "YIELD_CULTURE")}

        def collect(rows, result, owner, kind, amount):
            reyna.collect(rows, result, "MODIFIER_" + reyna.PASSING, owner, None,
                          {"YieldType": kind, "Amount": amount})

        with self.assertRaisesRegex(ValueError, "unexpected"):
            collect(pair(), {}, None, "YIELD_SCIENCE", "1")
        rows, result = pair(), {}
        collect(rows, result, reyna.ECONOMICS, "YIELD_SCIENCE", "1")
        with self.assertRaisesRegex(ValueError, "unequal"):
            collect(rows, result, reyna.ECONOMICS, "YIELD_CULTURE", "2")

    @unittest.skipUnless(DATABASE, "requires the private Premier gameplay database")
    def test_every_support_unit_is_in_the_premier_discount_class(self):
        uri = Path(DATABASE).resolve().as_uri() + "?mode=ro&immutable=1"
        with closing(sqlite3.connect(uri, uri=True)) as db:
            units = {unit for unit, in db.execute(
                "SELECT UnitType FROM Units WHERE FormationClass='FORMATION_CLASS_SUPPORT'")}
        self.assertIn("UNIT_SUK_JAHAZI", units)
        host = {name.removeprefix("UNIT_").lower() for name in units}
        ours = bbg.fidelity.load_ours("units")
        for folder in (bbg.OUT, bbg.OUT.parent / "cpl-practice"):
            for name, changes in json.loads((folder / "units.json").read_text(encoding="utf-8")).items():
                ours[name] = ours.get(name, {}) | changes
        aliases = {"antiair_gun": "anti_air_gun", "suk_jahazi": "jahazi"}
        self.assertEqual({aliases.get(name, name) for name in host},
                         {name for name, unit in ours.items() if unit.get("class") == "support"})
