"""What a game under an older rule set reports, made from a recorded one of the newest."""

import json
import re
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_older_rules_recording as recording  # noqa: E402

BOARDS = Path(__file__).resolve().parents[1] / "tests/fixtures/differential"
MADE = {
    "RULESET_EXPANSION_1": "live_mirror_rise_and_fall_events.jsonl",
    "RULESET_STANDARD": "live_mirror_standard_rules_events.jsonl",
}
TYPE = re.compile(r'"([A-Z][A-Z0-9]*_[A-Z0-9_]+)"')


def text(name: str) -> str:
    return (BOARDS / name).read_text(encoding="utf-8")


class OlderRulesRecording(unittest.TestCase):
    def reported(self, ruleset: str, state: dict, missing: set[str] = frozenset()) -> dict:
        return recording.reported({"kind": "state", "turn": 9, **state}, ruleset, set(missing))

    def test_a_name_the_rule_set_lacks_takes_its_row_along(self):
        city = {"buildings": ["BUILDING_LIBRARY", "BUILDING_COAL"], "producing": "BUILDING_COAL",
                "buildable": [{"t": "BUILDING_COAL", "c": 9}, {"t": "UNIT_SCOUT", "c": 3}]}
        state = {"cities": [city], "research_quotes": {"TECH_REFINING": 5, "TECH_SAILING": 4}}
        got = self.reported("RULESET_EXPANSION_1", state, {"BUILDING_COAL", "TECH_REFINING"})
        self.assertEqual(got["cities"], [{"buildings": ["BUILDING_LIBRARY"], "buildable": [{"t": "UNIT_SCOUT", "c": 3}]}])
        self.assertEqual(got["research_quotes"], {"TECH_SAILING": 4})

    def test_a_launch_site_offers_the_three_parts(self):
        menu = [{"t": "PROJECT_LAUNCH_MARS_BASE", "c": 900}]
        missing = {"PROJECT_LAUNCH_MARS_BASE"}
        for ruleset in MADE:
            got = self.reported(ruleset, {"cities": [{"buildable": [dict(row) for row in menu]}]}, missing)
            self.assertEqual(got["cities"][0]["buildable"], [{"t": part, "c": 900} for part in recording.MARS])

    def test_resources_are_sources(self):
        stock = {"RESOURCE_IRON": 0, "RESOURCE_HORSES": 1, "RESOURCE_COAL": 19, "RESOURCE_OIL": 45}
        got = self.reported("RULESET_STANDARD", {"strategic_resources": stock})["strategic_resources"]
        self.assertEqual(list(got.values()), [0, 1, 1, 3])

    def test_a_player_the_rule_set_lacks_is_refused(self):
        with self.assertRaisesRegex(ValueError, "CIVILIZATION_MAYA"):
            recording.convert('{"kind":"seat","civ":"CIVILIZATION_MAYA"}', "RULESET_STANDARD", {"CIVILIZATION_MAYA"})

    def test_the_recordings_are_what_this_makes_of_the_war(self):
        war = text("live_mirror_war_events.jsonl")
        for ruleset, name in MADE.items():
            made = text(name)
            # Without the game: a name of the war that stands nowhere in the other is one the rule set lacks.
            missing = set(TYPE.findall(war)) - set(TYPE.findall(made))
            missing -= {f"CIVILIZATION_{later}" for later in recording.STAND_INS}
            self.assertIn("UNIT_TRADER", set(TYPE.findall(made)))
            self.assertTrue({"TECH_REFINING", "TECH_BUTTRESS"} & missing, sorted(missing))
            self.assertEqual(recording.convert(war, ruleset, missing), made, name)

    def test_the_recordings_have_nothing_their_rule_set_does_not_report(self):
        for ruleset, name in MADE.items():
            events = list(map(json.loads, text(name).splitlines()))
            self.assertEqual({event["ruleset"] for event in events if event["kind"] == "seat"}, {ruleset})
            boards = [event for event in events if event["kind"] == "state"]
            self.assertEqual([board["frame"] for board in boards], [0, 1, 2])
            for board in boards:
                self.assertEqual(board["world_era"], -1 if ruleset == "RULESET_STANDARD" else 3)
                for fields in recording.UNREPORTED[ruleset]:
                    self.assertFalse(set(fields["state"]) & set(board))
                    for part in ("cities", "rivals"):
                        self.assertFalse(any(set(fields[part]) & set(row) for row in board[part]))


if __name__ == "__main__":
    unittest.main()
