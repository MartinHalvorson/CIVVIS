"""Keep the worker's production choices and the live controller in agreement.

Run in the required repository tooling suite on changes to either side.
These checks read both sources without compiling the controller into a
Rust test binary every time a line of Lua changes.
"""
from pathlib import Path
import re
import unittest


ROOT = Path(__file__).resolve().parents[1]
ORDERS = ROOT / "src/bin/civvis_orders"
AGENT = ROOT / "tools/civ6_control/mod/CivvisControlAgent.lua"


class ProductionFocus(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.lua = re.sub(r"--[^\n]*", "", AGENT.read_text(encoding="utf-8"))

    def rust_builds(self, name, module="citizen_growth.rs"):
        """Require the entire declared array of literal host types."""
        source = (ORDERS / module).read_text(encoding="utf-8")
        arrays = re.findall(
            rf'\bconst {name}:\s*\[&str;\s*(\d+)\]\s*=\s*\[([^\]]*)\];', source
        )
        self.assertEqual(len(arrays), 1, name)
        length, entries = arrays[0]
        self.assertRegex(entries, r'^\s*(?:"[A-Z0-9_]+",\s*)+$')
        builds = re.findall(r'"([A-Z0-9_]+)"', entries)
        self.assertEqual(len(builds), int(length), name)
        return builds

    def test_space_projects_and_diplomatic_wonders_match_the_active_tables(self):
        for name in ("SPACE_BUILDS", "DIPLO_WONDERS"):
            with self.subTest(table=name):
                tables = re.findall(rf'CivvisProductionFocus\.{name}\s*=\s*{{([^}}]+)}};', self.lua)
                self.assertEqual(len(tables), 1, name)
                active = re.findall(r'\["([A-Z0-9_]+)"\]\s*=\s*true\b', tables[0])
                self.assertCountEqual(active, self.rust_builds(name))

    def test_finishing_an_item_checks_the_same_units_and_buildings(self):
        body = self.lua.split("CivvisProductionFocus.finishBuild = function(city)")[1].split("\nend;", 1)[0]
        offered = re.findall(r'==\s*"((?:UNIT|BUILDING)_[A-Z0-9_]+)"', body)
        self.assertCountEqual(offered, self.rust_builds("BUILDS", "citizen_growth/housing.rs"))

    def test_city_orders_activate_the_right_production_rule(self):
        for reason in ("finish", "capped", "wonder"):
            with self.subTest(reason=reason):
                pattern = (rf'if verb == "FAVOR_PRODUCTION_{reason.upper()}" then\s+'
                           rf'return CivvisProductionFocus\.request\(city, true, turn, CivvisClock\.now\(\), "{reason}"\)')
                self.assertIsNotNone(re.search(pattern, self.lua), f"Missing production handler for {reason}")


if __name__ == "__main__":
    unittest.main()
