"""The visual backstop must not answer a first meeting with blind clicks."""
import io
import sys
import tempfile
import unittest
from contextlib import redirect_stdout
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


class FirstMeetingWiringTest(unittest.TestCase):
    """A first meeting is answered the same way on every lane, and no answer
    tells the rival where we live. The lane is still baked into the AutoClose
    script (the agent reads it), but AutoClose does not ask for it;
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
        self.assertNotIn("cfg.VictoryLane", body)
        self.assertIn('selection.Text == "LOC_DIPLO_CHOICE_FIRST_MEET_VISIT"', body)
        for ours in ("FIRST_MEET_EXCHANGE_INFO", "FIRST_MEET_NEAR_INITIATOR_POSITIVE"):
            self.assertNotIn(f'"LOC_DIPLO_CHOICE_{ours}"', body)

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

    _config = staticmethod(FirstMeetingWiringTest._config)

    def test_the_tag_sets_the_flag_only_when_civvis_decides(self):
        tag = "culture-and-religion-race-the-congress"
        on = self._config(civvis_decides=True, civvis_victory="religious", civvis_with=[tag])
        self.assertTrue(on["LaneCongressRacer"])
        self.assertFalse(on["ScienceCongressRacer"])
        self.assertFalse(self._config(civvis_decides=True, civvis_victory="culture",
                                      civvis_with=[])["LaneCongressRacer"])
        self.assertFalse(self._config(civvis_victory="culture", civvis_with=[tag])["LaneCongressRacer"])

    def test_a_domination_or_own_choice_seat_has_a_tag_of_its_own(self):
        tag = "domination-and-adaptive-race-the-congress"
        for lane in ("domination", "civvis"):
            on = self._config(civvis_decides=True, civvis_victory=lane, civvis_with=[tag])
            self.assertEqual((on["VictoryLane"], on["OtherCongressRacer"]), (lane, True))
            self.assertFalse(on["LaneCongressRacer"] or on["ScienceCongressRacer"])
            self.assertFalse(self._config(civvis_decides=True, civvis_victory=lane,
                                          civvis_with=[])["OtherCongressRacer"])
        self.assertIn(tag, civ6_play.MOD_KEY_GENES)

    def test_a_racer_that_spends_its_idle_favor_has_a_flag_on_every_lane(self):
        tag = "racer-spends-its-idle-favor"
        for lane in ("science", "culture", "religious", "domination", "diplomatic", "civvis"):
            self.assertTrue(self._config(civvis_decides=True, civvis_victory=lane,
                                         civvis_with=[tag])["RacerSpendsIdleFavor"])
            self.assertFalse(self._config(civvis_decides=True, civvis_victory=lane,
                                          civvis_with=[])["RacerSpendsIdleFavor"])
        self.assertIn(tag, civ6_play.MOD_KEY_GENES)

    def test_a_racer_that_wastes_no_late_ballot_has_a_flag_on_every_lane(self):
        tag = "racer-wastes-no-late-ballot"
        for lane in ("science", "culture", "religious", "domination", "diplomatic", "civvis"):
            self.assertTrue(self._config(civvis_decides=True, civvis_victory=lane,
                                         civvis_with=[tag])["RacerWastesNoBallot"])
            self.assertFalse(self._config(civvis_decides=True, civvis_victory=lane,
                                          civvis_with=[])["RacerWastesNoBallot"])
        self.assertIn(tag, civ6_play.MOD_KEY_GENES)

    def test_a_racer_that_names_the_likely_winner_has_a_flag_on_every_lane(self):
        tag = "racer-names-the-likely-winner"
        for lane in ("science", "culture", "religious", "domination", "diplomatic", "civvis"):
            self.assertTrue(self._config(civvis_decides=True, civvis_victory=lane,
                                         civvis_with=[tag])["RacerNamesLikelyWinner"])
            self.assertFalse(self._config(civvis_decides=True, civvis_victory=lane,
                                          civvis_with=[])["RacerNamesLikelyWinner"])
        self.assertIn(tag, civ6_play.MOD_KEY_GENES)

    def test_a_tag_the_deployment_genome_ships_sets_the_flag_too(self):
        tag = "culture-and-religion-race-the-congress"
        shipped = self._config(civvis_decides=True, civvis_victory="religious",
                               civvis_with=[], civvis_shipped_with=[tag])
        self.assertTrue(shipped["LaneCongressRacer"])
        self.assertFalse(self._config(civvis_decides=True, civvis_victory="religious",
                                      civvis_without=[tag],
                                      civvis_shipped_with=[tag])["LaneCongressRacer"])
        self.assertFalse(self._config(civvis_victory="religious",
                                      civvis_shipped_with=[tag])["LaneCongressRacer"])
        both = self._config(civvis_decides=True, civvis_victory="domination",
                            civvis_shipped_with=["military-alliance-shield-2",
                                                 "land-army-asks-the-host-price"])
        self.assertTrue(both["MilitaryAllies"])
        self.assertTrue(both["ShieldAllies"])
        self.assertTrue(both["StrategicCashCeilingBid"])


class ShippedModGenesTest(unittest.TestCase):
    """`apply_shipped_mod_genes` asks the decider which mod-key genes its
    deployment genome plays, and only those the run neither forces, withholds
    nor screens."""

    def _args(self, binary, **changes):
        base = dict(civvis_decides=True, civvis_bin=str(binary), civvis_with=[],
                    civvis_without=[], screen_gene=None)
        base.update(changes)
        return SimpleNamespace(**base)

    def test_the_shipped_ones_are_recorded(self):
        asked = []

        def run(command, **_):
            asked.append(command[-1])
            if command[-1] == "culture-and-religion-race-the-congress":
                return SimpleNamespace(returncode=2, stdout="",
                                       stderr='--with treatment(s) "x" already ship in the '
                                              'deployment genome; ...')
            return SimpleNamespace(returncode=0, stdout="", stderr="")
        with tempfile.TemporaryDirectory() as tmp:
            binary = Path(tmp) / "civvis_orders"
            binary.write_text("")
            args = self._args(binary, civvis_with=["culture-seat-allies"],
                              civvis_without=["science-seat-allies"],
                              screen_gene="military-alliance-shield")
            with redirect_stdout(io.StringIO()):
                found = civ6_play.apply_shipped_mod_genes(args, run)
        self.assertEqual(found, ["culture-and-religion-race-the-congress"])
        self.assertEqual(args.civvis_shipped_with, found)
        self.assertNotIn("culture-seat-allies", asked)
        self.assertNotIn("science-seat-allies", asked)
        self.assertNotIn("military-alliance-shield", asked)
        self.assertIn("science-seat-races-the-congress", asked)

    def test_nothing_is_asked_without_a_decider(self):
        def run(*_, **__):
            raise AssertionError("not asked")
        args = self._args(Path("/nonexistent/civvis_orders"))
        self.assertEqual(civ6_play.apply_shipped_mod_genes(args, run), [])
        args = self._args(Path("/bin/sh"), civvis_decides=False)
        self.assertEqual(civ6_play.apply_shipped_mod_genes(args, run), [])
        self.assertEqual(args.civvis_shipped_with, [])


if __name__ == "__main__":
    unittest.main()
