"""The visual backstop must not answer a first meeting with blind clicks."""
import sys
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import install, popup_clear
import civ6_play


class CapitalPrivacyTest(unittest.TestCase):
    def test_leader_button_geometry_never_authorizes_an_answer(self):
        self.assertIsNone(popup_clear.click_target("leader", [(10, 10), (10, 20)], 100))
        self.assertIsNone(popup_clear.click_target("leader", [(10, 20)], 100))
        self.assertEqual(popup_clear.click_target("notice", [(10, 20)], 100), (10, 20))

    def test_legacy_dialogue_command_does_not_sweep_options(self):
        with patch.object(civ6_play, "dismiss_visually_confirmed_popup", return_value=(False, "leader")), patch.object(civ6_play, "click_at") as click:
            self.assertFalse(civ6_play.dismiss_leader_dialogue())
        click.assert_not_called()


class DominationCapitalExchangeWiringTest(unittest.TestCase):
    """The first-meet capital exchange was once gated on the Domination lane the
    run bakes into the AutoClose script. Every lane takes it now, so the lane
    is still baked (the agent reads it) but AutoClose no longer asks for it;
    first_meet_privacy_test.lua drives the Lua side."""

    @staticmethod
    def _config(**changes):
        class Defaults(SimpleNamespace):
            def __getattr__(self, name):
                return None

        return civ6_play.build_config(
            Defaults(tag="t", game_mode=[], dialogue_seconds=0.25,
                     difficulty="DIFFICULTY_DEITY", map_size="MAPSIZE_SMALL",
                     speed="GAMESPEED_ONLINE", map="Continents.lua",
                     leader="LEADER_ALEXANDER", **changes))

    def _installed_autoclose(self, config: dict) -> str:
        with tempfile.TemporaryDirectory() as tmp:
            install._write_mod(Path(tmp), dict(config))
            return (Path(tmp) / "CivvisControlAutoClose.lua").read_text()

    def test_domination_lane_reaches_the_autoclose_prelude(self):
        config = self._config(civvis_decides=True, civvis_victory="domination")
        self.assertEqual(config["VictoryLane"], "domination")
        script = self._installed_autoclose(config)
        prelude, _, body = script.partition("}\n\n")
        self.assertIn('VictoryLane = "domination"', prelude)
        self.assertIn("local cfg = CivvisControlConfig or {};", body)
        # The exchange is answered by its shipped label on every lane.
        self.assertNotIn("cfg.VictoryLane", body)
        self.assertIn('selection.Text == "LOC_DIPLO_CHOICE_FIRST_MEET_EXCHANGE_INFO"', body)

    def test_no_decider_bakes_no_lane(self):
        config = self._config(civvis_victory="domination")
        self.assertIsNone(config["VictoryLane"])
        prelude = self._installed_autoclose(config).partition("}\n\n")[0]
        self.assertIn("VictoryLane = nil", prelude)

    def test_other_lanes_bake_their_own_name(self):
        for lane in civ6_play.VICTORY_LANES:
            if lane == "domination":
                continue
            with self.subTest(lane=lane):
                config = self._config(civvis_decides=True, civvis_victory=lane)
                self.assertEqual(config["VictoryLane"], lane)


class CongressRacerWiringTest(unittest.TestCase):
    """`culture-and-religion-race-the-congress` reaches the agent as
    `LaneCongressRacer`, read by `CivvisCongressRacer`;
    congress_join_vote_test.lua drives the Lua side."""

    _config = staticmethod(DominationCapitalExchangeWiringTest._config)

    def test_the_tag_sets_the_flag_only_when_civvis_decides(self):
        tag = "culture-and-religion-race-the-congress"
        on = self._config(civvis_decides=True, civvis_victory="religious", civvis_with=[tag])
        self.assertTrue(on["LaneCongressRacer"])
        self.assertFalse(on["ScienceCongressRacer"])
        self.assertFalse(self._config(civvis_decides=True, civvis_victory="culture",
                                      civvis_with=[])["LaneCongressRacer"])
        self.assertFalse(self._config(civvis_victory="culture", civvis_with=[tag])["LaneCongressRacer"])


if __name__ == "__main__":
    unittest.main()
