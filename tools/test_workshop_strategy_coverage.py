"""Every deployed site opening must reach the correct controller lane in both hosts."""

from pathlib import Path
import re
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import install, solo  # noqa: E402


def lanes(source: str) -> dict[str, str]:
    # Use the roster itself. strategy_elo can lag behind new openings, and
    # omitting an industrial or adaptive plan would leave the menu intact.
    roster = source.split("pub const ROSTER:", 1)[1].split("\n];", 1)[0]
    rows = re.findall(r"\bPlayerStrategy\s*\{([^{}]*)\}", roster)
    result = {}
    for row in rows:
        if not re.search(r"\bchassis:\s*Chassis::Deployment\b", row):
            continue
        key = re.search(r'\bid:\s*"(\w+)"', row)[1]
        target = re.search(r"\btarget:\s*(?:None|Some\(VictoryTarget::(\w+)\))\s*,", row)[1]
        industry = re.search(r"\bindustry_first:\s*(true|false)\s*,", row)[1] == "true"
        if key in result or (industry and target):
            raise ValueError(f"ambiguous Workshop strategy {key}")
        lane = {"Religion": "religious", "Diplomacy": "diplomatic"}.get(target, (target or "civvis").lower())
        result[key] = "production" if industry else lane
    if not result or len(result) != roster.count("Chassis::Deployment"):
        raise ValueError("deployment roster could not be read completely")
    return result


class StrategyCoverage(unittest.TestCase):
    def test_every_deployment_row_reaches_the_packaged_seat_with_its_own_opening(self):
        source = (Path(__file__).resolve().parents[1] / "src/strategies.rs").read_text(encoding="utf-8")
        expected = lanes(source)
        self.assertEqual(solo.planner_lanes(), expected)
        payload = solo.payload(embedded=True)
        marker = payload[install.SOLO_MARK + ".lua"]
        start, = re.findall(r"^CivvisControlConfig\.SoloDeploymentLanes = (.+);$", marker, re.M)
        actual = re.findall(r'\["(\w+)"\]\s*=\s*"(\w+)"', start)
        self.assertEqual(sorted(actual), sorted(expected.items()))

    def test_an_unreadable_or_duplicate_deployment_row_fails_the_check(self):
        row = 'PlayerStrategy { id: "another", chassis: Chassis::Deployment, target: None, industry_first: false, },'
        for content in ("", row + row, row + "Chassis::Deployment"):
            with self.assertRaises(ValueError):
                lanes("pub const ROSTER: &[PlayerStrategy] = &[\n" + content + "\n];")


if __name__ == "__main__":
    unittest.main()
