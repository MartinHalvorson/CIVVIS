"""Check deployed openings and action coverage in the Single Player controller."""

from pathlib import Path
import re
import sys
import tempfile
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
        plan = re.search(r"\bplan:\s*OwnPlan::(Ordinary|IndustryFirst|Points|Conquest)\s*,", row)[1]
        if key in result or (plan == "IndustryFirst" and target):
            raise ValueError(f"ambiguous Workshop strategy {key}")
        lane = {"Religion": "religious", "Diplomacy": "diplomatic"}.get(target, (target or "civvis").lower())
        # The mod has no opening for the points plan, so an agent on it that the
        # mod came to offer would fail here.
        result[key] = {"IndustryFirst": "production", "Points": "points"}.get(plan, lane)
    if not result or len(result) != roster.count("Chassis::Deployment"):
        raise ValueError("deployment roster could not be read completely")
    return result


# These operations have a separate path through the packaged controller.
# The two policy actions reach it together in a single deck order.
HOST = {
    "AcceptDeal": "DealManager.SendWorkingDeal(DealProposalAction.ACCEPTED",
    "RejectDeal": "DealManager.SendWorkingDeal(DealProposalAction.REJECTED",
    "AssignGovernor": "PlayerOperations.ASSIGN_GOVERNOR",
    "CongressVote": "PlayerOperations.WORLD_CONGRESS_RESOLUTION_VOTE",
    "EndTurn": "UI.RequestAction(ActionTypes.ACTION_ENDTURN",
    "ChooseSecretSociety": "CivvisK.leadSociety(",
    "SpyEscape": "PlayerOperations.SET_ESCAPE_ROUTE",
}
DECK = {"SlotPolicy", "UnslotPolicy"}
FUTURE = {"AimMassDriver", "MassDriverStrike"}  # Only the simulator has a mass driver.


def without_orders(source: str) -> set[str]:
    """Read the explicit None arm in the exhaustive action match."""
    body = source.split("fn translate_with_pos(", 1)[1].split("\n}", 1)[0]
    body = re.sub(r"//[^\n]*", "", body)
    # Include new variants even when listed alongside a familiar one.
    variant = r"Action::\w+(?:\s*\{[^{}]*\})?"
    arms = re.findall(rf"({variant}(?:\s*\|\s*{variant})*)\s*=>\s*(?:\{{\s*)?None\b", body)
    return set(re.findall(r"Action::(\w+)", " ".join(arms)))


def uses_without_orders(files, names: set[str]) -> list[str]:
    """Flag references for review. An empty { .. } is a match pattern."""
    if not names:
        return []
    pattern = re.compile(r"\b(" + "|".join(sorted(names)) + r")\b(?!\s*\{\s*\.\.\s*\})")
    found = []
    for path in files:
        text = path.read_text(encoding="utf-8")
        if not any(name in text for name in names):
            continue
        code = re.sub(r"//[^\n]*", "", text)
        for match in pattern.finditer(code):
            line = code.count("\n", 0, match.start()) + 1
            found.append(f"{path.name}:{line} {match[1]}")
    return found


class StrategyCoverage(unittest.TestCase):
    def test_ai_actions_without_direct_orders_have_another_path_to_the_game(self):
        src = Path(__file__).resolve().parents[1] / "src"
        orders = src / "bin/civvis_orders"
        unsent = without_orders((orders / "translation.rs").read_text(encoding="utf-8"))
        other = set(HOST) | DECK | FUTURE
        self.assertEqual(other - unsent, set(), "check alternate handlers after changing translation")
        body = solo.payload(embedded=True)[solo.BODY + ".lua"]
        for action, operation in HOST.items():
            self.assertTrue(operation in body, f"packaged controller lost the handler for {action}")
        planned = (orders / "planned_actions.rs").read_text(encoding="utf-8").split("#[cfg(test)]")[0]
        for action in DECK:
            self.assertIn("Action::" + action, planned)
        self.assertIn("orders.push(policy_deck_order(", planned)
        self.assertTrue(":RequestPolicyChanges(" in body, "controller lost policy changes")
        players = [src / "ai.rs", *sorted((src / "ai").rglob("*.rs"))]
        self.assertGreater(len(players), 1, "empty player source tree")
        self.assertEqual(uses_without_orders(players, unsent - other), [],
                         "A strategy may issue an action with no Single Player order. Check its translation.")

    def test_an_unhandled_road_order_would_be_caught(self):
        source = """fn translate_with_pos() {
            match action {
                Action::Move { unit, to } => step(unit, to),
                Action::BuildRoad { .. } // no host order
                | Action::EndTurn => None,
            }
        }"""
        missing = without_orders(source)
        self.assertEqual(missing, {"BuildRoad", "EndTurn"})
        code = """// Action::BuildRoad { unit }
        matches!(a, Action::BuildRoad { .. });
        play(Action::BuildRoad {
            unit,
        });
        play(Action::EndTurn);"""
        with tempfile.TemporaryDirectory() as tmp:
            player = Path(tmp) / "engineer.rs"
            player.write_text(code, encoding="utf-8")
            self.assertEqual(uses_without_orders([player], missing), [
                "engineer.rs:3 BuildRoad", "engineer.rs:6 EndTurn",
            ])

    def test_every_deployment_row_reaches_the_packaged_seat_with_its_own_opening(self):
        source = (Path(__file__).resolve().parents[1] / "src/strategies.rs").read_text(encoding="utf-8")
        expected = lanes(source)
        # The mod does not offer the agents that play by name only.
        for name in re.findall(r'"(\w+)"', re.search(r"BY_NAME_ONLY: &\[&str\] = &\[([^\]]*)\]", source)[1]):
            del expected[name]
        self.assertEqual(solo.planner_lanes(), expected)
        payload = solo.payload(embedded=True)
        marker = payload[install.SOLO_MARK + ".lua"]
        start, = re.findall(r"^CivvisControlConfig\.SoloDeploymentLanes = (.+);$", marker, re.M)
        actual = re.findall(r'\["(\w+)"\]\s*=\s*"(\w+)"', start)
        self.assertEqual(sorted(actual), sorted(expected.items()))

    def test_an_unreadable_or_duplicate_deployment_row_fails_the_check(self):
        row = 'PlayerStrategy { id: "another", chassis: Chassis::Deployment, target: None, plan: OwnPlan::Ordinary, },'
        for content in ("", row + row, row + "Chassis::Deployment"):
            with self.assertRaises(ValueError):
                lanes("pub const ROSTER: &[PlayerStrategy] = &[\n" + content + "\n];")


if __name__ == "__main__":
    unittest.main()
