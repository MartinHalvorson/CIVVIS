"""The opt-in switches of a live game (`civ6_switches.py`), each from the
command line or the policy to the mod and the run's summary."""

import argparse
import sys
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace

sys.path.insert(0, str(Path(__file__).resolve().parent))

import civ6_civvis_climb as climb  # noqa: E402
import civ6_play  # noqa: E402
import civ6_switches  # noqa: E402
from civ6_switches import SWITCHES  # noqa: E402

MOD = Path(__file__).resolve().parent / "civ6_control" / "mod" / "CivvisControlAgent.lua"


class EverySwitch(unittest.TestCase):
    def test_a_row_names_one_switch_in_all_its_spellings(self):
        for spelling in ("name", "key", "flag", "policy_key"):
            self.assertEqual(len({getattr(switch, spelling) for switch in SWITCHES}), len(SWITCHES), spelling)
        for switch in SWITCHES:
            with self.subTest(switch.name):
                self.assertEqual(switch.key, "".join(word.title() for word in switch.name.split("_")))
        joins = next(switch for switch in SWITCHES if switch.name == "wc_join_competitions")
        self.assertEqual((joins.key, joins.flag, joins.policy_key),
                         ("WcJoinCompetitions", "--wc-join-competitions", "CIVVIS_WC_JOIN_COMPETITIONS"))

    def test_the_game_is_played_with_the_switches_it_asks_for_and_says_so(self):
        for switch in SWITCHES:
            with self.subTest(switch.name):
                for asked in ([], [switch.flag]):
                    args = civ6_play.build_parser().parse_args(asked)
                    expected = {other.key: bool(asked) and other is switch for other in SWITCHES}
                    for told in (civ6_play.build_config(args), civ6_play.mod_arms(args)):
                        self.assertEqual({key: told[key] for key in expected}, expected)

    def test_a_launcher_that_knows_no_switch_plays_without_them(self):
        self.assertEqual(civ6_switches.config(SimpleNamespace()), {switch.key: False for switch in SWITCHES})
        self.assertEqual(civ6_switches.words(SimpleNamespace()), [])

    def test_the_mod_reads_it_and_its_loaded_event_repeats_it(self):
        mod = MOD.read_text(encoding="utf-8")
        loaded = mod[mod.index('emit("loaded", {'):]
        loaded = loaded[:loaded.index("});")]
        for switch in SWITCHES:
            with self.subTest(switch.name):
                self.assertRegex(loaded, rf"\b{switch.name} = cfg\.{switch.key} == true\b")
                self.assertRegex(mod.replace(loaded, ""), rf"\b(cfg|config)\.{switch.key}\b", "read by nothing")

    def test_the_command_line_decides_then_the_environment_then_the_policy_file(self):
        parser = argparse.ArgumentParser()
        civ6_switches.add_policy_flags(parser)
        with tempfile.TemporaryDirectory() as tmp:
            policy = Path(tmp) / "policy"
            for switch in SWITCHES:
                with self.subTest(switch.name):
                    def settled(words, environ, line):
                        policy.write_text(line)
                        args = parser.parse_args(words)
                        civ6_switches.settle(args, lambda key, asked: climb.policy_switch(key, asked, environ, policy))
                        others = {other.name for other in SWITCHES if other is not switch and getattr(args, other.name)}
                        self.assertEqual(others, set())
                        return getattr(args, switch.name)

                    no, key = "--no-" + switch.flag[2:], switch.policy_key
                    self.assertIs(settled([], {}, ""), False)
                    self.assertIs(settled([], {}, f"# comment\n{key}=1  # trial\n"), True)
                    self.assertIs(settled([], {key: "off"}, f"{key}=1\n"), False)
                    self.assertIs(settled([], {key: "on"}, ""), True)
                    self.assertIs(settled([no], {key: "on"}, f"{key}=1\n"), False)
                    self.assertIs(settled([switch.flag], {key: "off"}, ""), True)

    def test_the_climb_hands_on_only_the_switches_that_are_on_and_civ6_play_takes_them(self):
        for switch in SWITCHES:
            with self.subTest(switch.name):
                args = SimpleNamespace(**{other.name: other is switch for other in SWITCHES})
                self.assertEqual(civ6_switches.words(args), [switch.flag])
        everything = SimpleNamespace(**{switch.name: True for switch in SWITCHES})
        passed = civ6_play.build_parser().parse_args(civ6_switches.words(everything))
        self.assertEqual(civ6_switches.config(passed), {switch.key: True for switch in SWITCHES})


if __name__ == "__main__":
    unittest.main()
