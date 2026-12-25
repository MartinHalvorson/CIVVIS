"""The harness's side of a running game: `civ6_play.GameWatch` and `DesktopRescues`."""
import contextlib
import io
import sys
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))

import civ6_play  # noqa: E402

RUN = Path("/unused/civvis-test")
PIXEL_SCREENS = ("DiplomacyActionView", "LeaderView", "DiplomacyDealView")


class _Quiet(unittest.TestCase):
    def setUp(self) -> None:
        self.said = io.StringIO()
        for redirect in (contextlib.redirect_stdout, contextlib.redirect_stderr):
            self.enterContext(redirect(self.said))

    def patch(self, target, name: str, *args, **kwargs):
        return self.enterContext(mock.patch.object(target, name, *args, **kwargs))


class TheRescueTests(_Quiet):
    """⚠ A BUDGET ON CAPTURES MUST NOT DELAY A DISMISSAL THAT NEEDS NONE.

    `WorldCongressBetweenTurns` is closed by clicking its shipped control at a
    computed rectangle, and the remaining blocking screens by Escape. Neither
    reads a frame. Holding a blocking Congress screen for a minute because an
    unrelated capture service is busy would be a new outage, not a saving.
    """

    def setUp(self) -> None:
        super().setUp()
        self.shared = self.patch(civ6_play, "shared_desktop_in_use", return_value=False)
        self.capture = self.patch(civ6_play.popup_clear, "capture_pause_reason", return_value=None)
        self.budget = self.patch(civ6_play, "DESKTOP_RESCUE_BUDGET")
        self.budget.spend.return_value = (True, "capture available")
        self.photograph = self.patch(civ6_play, "screenshot")
        self.dialogue = self.patch(civ6_play, "dismiss_visually_confirmed_popup",
                                   return_value=(True, "confirmed leader button"))
        self.congress = self.patch(civ6_play, "dismiss_world_congress_between_turns", return_value=True)
        self.escape = self.patch(civ6_play, "press_escape", return_value=True)
        self.state = {}

    def rescue(self, screen: str) -> str:
        """What rescuing `screen` says; the hands it used are the mocks'."""
        for hand in (self.photograph, self.dialogue, self.congress, self.escape, self.budget.record_attempt):
            hand.reset_mock()
        self.said.truncate(0)
        self.said.seek(0)
        civ6_play.DesktopRescues(RUN, self.state).rescue(
            "autoclose_stuck", {"screen": screen, "attempts": 20}, 24)
        return self.said.getvalue()

    def used(self) -> list[str]:
        return [name for name in ("photograph", "dialogue", "congress", "escape")
                if getattr(self, name).called]

    def test_each_screen_gets_the_hand_that_closes_it(self) -> None:
        for screen in PIXEL_SCREENS:
            self.rescue(screen)
            self.assertEqual(self.used(), ["dialogue"])
            self.dialogue.assert_called_once_with(
                diagnostic_path=RUN / "autoclose-stuck-turn-24.png")
        self.rescue("WorldCongressBetweenTurns")
        self.assertEqual(self.used(), ["photograph", "congress"])
        for screen in ("GreatWorkShowcase", "ChooseArtifact"):
            self.rescue(screen)
            self.assertEqual(self.used(), ["photograph", "escape"])
        # Escape with nothing to close opens the pause menu and ends the run.
        self.assertIn("left alone (not a blocking screen)", self.rescue("TradeRouteChooser"))
        self.assertEqual(self.used(), ["photograph"])

    def test_only_the_screens_read_by_pixels_wait_for_the_budget(self) -> None:
        """A capture the host cannot take is 11 s either way; the screens that
        need none are dismissed without one."""
        self.budget.spend.return_value = (False, "skipped; next attempt in 40 s")
        for screen in PIXEL_SCREENS:
            self.assertIn("next attempt in 40 s", self.rescue(screen))
            self.assertEqual(self.used(), [])
        self.assertIn("not photographed (skipped", self.rescue("WorldCongressBetweenTurns"))
        self.assertEqual(self.used(), ["congress"])
        self.rescue("ChooseArtifact")
        self.assertEqual(self.used(), ["escape"])

    def test_an_unreadable_capture_state_is_tried_as_available(self) -> None:
        self.capture.side_effect = TimeoutError("the helper is being rebuilt")
        self.assertIn("treating it as available", self.rescue("LeaderView"))
        self.budget.spend.assert_called_once_with("LeaderView", None)
        self.assertEqual(self.used(), ["dialogue"])

    def test_the_budget_learns_how_long_the_attempt_took(self) -> None:
        clock = [100.0]
        self.patch(civ6_play.time, "monotonic", side_effect=lambda: clock[0])

        def slow(**_kwargs):
            clock[0] += 12.0
            return False, "popup capture unavailable"

        self.dialogue.side_effect = slow
        self.assertIn("FAILED", self.rescue("LeaderView"))
        self.budget.record_attempt.assert_called_once_with("LeaderView", 12.0, dismissed=False)

    def test_a_held_game_and_a_desktop_in_use_are_left_alone(self) -> None:
        self.state["operator_held"] = True
        self.assertIn("the operator holds the game", self.rescue("LeaderView"))
        self.state["operator_held"] = False
        self.shared.return_value = True
        self.assertIn("shared desktop in use", self.rescue("LeaderView"))
        self.assertEqual(self.used(), [])
        self.budget.spend.assert_not_called()


class _Watched(_Quiet):
    def setUp(self) -> None:
        super().setUp()
        self.clock = 1000.0
        self.patch(civ6_play.time, "monotonic", side_effect=lambda: self.clock)
        self.locked = self.patch(civ6_play, "screen_locked", return_value=False)
        self.focus = self.patch(civ6_play, "maintain_game_focus", return_value=77.0)
        self.load_row = self.patch(civ6_play, "host_load_row", return_value=None)
        self.args = SimpleNamespace(
            tag="civvis-test", orders_db=None, focus_every=15.0, civvis_decides=True, timeout=3600.0,
            timeout_ceiling=None, stall_seconds=420.0, frozen_seconds=300.0, max_turns=250,
            ai_stall_seconds=60.0, stall_rescues=3)
        self.state = {"turn": 12}
        self.record = mock.Mock()
        self.rescues = mock.Mock()
        self.watch = civ6_play.GameWatch(
            self.args, RUN, self.state, mock.sentinel.tail, record=self.record,
            finished=mock.sentinel.finished, rescues=self.rescues, dead_deals=mock.sentinel.dead_deals)
        self.retirement = self.patch(self.watch.retirement, "pass_on", return_value=None)
        self.hold = self.patch(self.watch.hold, "pass_on", return_value=False)


class GameWatchTests(_Watched):
    def test_a_pass_hears_the_operator_first_and_places_the_game(self) -> None:
        self.retirement.return_value = {"reason": "operator"}
        self.watch.upkeep()
        self.retirement.assert_called_once_with(12)
        self.assertEqual(self.state["operator_retire_request"], {"reason": "operator"})
        self.focus.assert_called_once_with(15.0, 0.0, place=True)
        self.watch.upkeep()
        self.assertEqual(self.focus.call_args.args, (15.0, 77.0), "the last focus is remembered")

    def test_the_host_s_load_goes_into_the_game_s_stream(self) -> None:
        self.patch(civ6_play, "RUN_CLOCK", {"loads": []})
        self.patch(civ6_play, "game_nice", return_value=5)
        self.load_row.return_value = {"kind": "host_load", "load": [3.5, 1, 1]}
        self.watch.note_host_load()
        self.record.assert_called_once_with({"kind": "host_load", "load": [3.5, 1, 1], "game_nice": 5})
        self.assertEqual(civ6_play.RUN_CLOCK["loads"], [3.5])
        self.clock += 10
        self.watch.note_host_load()
        self.assertEqual(self.load_row.call_args.args, (RUN / "events.jsonl", 10.0))

    def test_only_a_game_that_is_held_stops_the_clocks(self) -> None:
        self.hold.return_value = True
        self.assertFalse(self.watch.held_or_locked(), "asked for, but the mod has not said it holds")
        self.state["operator_held"] = True
        self.assertTrue(self.watch.held_or_locked())
        self.retirement.assert_called_once()   # a held game can still be retired
        self.hold.return_value = False
        self.assertFalse(self.watch.held_or_locked(), "lifted, though the mod still says it holds")

    def test_an_unlocked_screen_is_refocused_at_once(self) -> None:
        self.watch.last_focus = 990.0
        self.locked.return_value = True
        self.assertTrue(self.watch.held_or_locked())
        self.assertTrue(self.watch.held_or_locked())
        self.assertEqual(self.said.getvalue().count("macOS locked"), 1)
        self.assertEqual(self.watch.last_focus, 990.0)
        self.locked.return_value = False
        self.assertFalse(self.watch.held_or_locked())
        self.assertEqual(self.watch.last_focus, 0.0)

    def test_the_decision_loop_is_polled_fast(self) -> None:
        self.assertEqual(self.watch.poll_seconds(), (0.25, 0.05))
        self.args.poll_20ms = True
        self.assertEqual(self.watch.poll_seconds(), (0.25, 0.02))
        self.args.civvis_decides = False
        self.assertEqual(self.watch.poll_seconds(), (2.0, None))
        self.state["firaxis_self_play"] = {}
        self.assertEqual(self.watch.poll_seconds(), (0.25, 0.05))

    def test_every_clock_reaches_the_loop(self) -> None:
        follow = self.patch(civ6_play.watch, "follow", return_value="victory")
        self.assertEqual(self.watch.to_the_end(), "victory")
        follow.assert_called_once_with(
            mock.sentinel.tail, 3600.0, self.record, stop_when=mock.sentinel.finished,
            each_poll=self.watch.upkeep, poll_s=0.25, read_s=0.05, stall_s=420.0, frozen_s=300.0,
            pause_when=self.watch.held_or_locked, finish_turn=250, ceiling_s=5400.0,
            ai_stall_s=60.0, ai_stall_window=mock.sentinel.dead_deals)
        self.args.timeout_ceiling = 4000.0
        self.args.ai_stall_seconds = 0.0
        self.watch.follow()
        self.assertEqual(follow.call_args.kwargs["ceiling_s"], 4000.0)
        self.assertIsNone(follow.call_args.kwargs["ai_stall_s"])


class StallRescueTests(_Watched):
    def setUp(self) -> None:
        super().setUp()
        self.photograph = self.patch(civ6_play, "screenshot")
        self.patch(civ6_play, "game_window", return_value=(0, 0, 9, 9))
        self.menu = self.patch(civ6_play, "stall_screen_is_main_menu", return_value=False)
        self.hands = mock.Mock()
        self.rescues.drain = self.hands.drain
        self.patch(civ6_play, "dismiss_leader_dialogue", self.hands.dialogue)
        self.handoff = self.patch(civ6_play.watch, "write_stall_handoff")

    def end(self, *reasons: str) -> str:
        with mock.patch.object(self.watch, "follow", side_effect=reasons) as follow:
            reason = self.watch.to_the_end()
        self.assertEqual(follow.call_count, len(reasons))
        return reason

    def test_a_stall_is_photographed_and_rescued(self) -> None:
        self.assertEqual(self.end("stalled: no event for 420s", "victory"), "victory")
        self.photograph.assert_called_once_with(RUN / "stalled-1.png")
        # A queued rescue may be driving the same screen: it goes first.
        self.assertEqual(self.hands.mock_calls, [mock.call.drain(30.0), mock.call.dialogue()])
        self.assertIn("recovered from stall after 1 attempt(s)", self.said.getvalue())

    def test_a_screen_the_rescue_cannot_clear_ends_the_run(self) -> None:
        stall = "stalled: no event for 420s"
        self.assertEqual(self.end(stall, stall, stall, stall), stall)
        self.assertEqual(self.hands.dialogue.call_count, 3)

    def test_a_rescue_that_worked_is_not_held_against_the_next_one(self) -> None:
        """civvis-20260731T040858Z stalled at t118, t130, t146 and t198, moved on
        after each of its three rescues, and was given up at the fourth."""
        turns = iter([118, 130, 146, 198, 198, 198, 198])
        reasons = iter(["stalled: no event for 240s"] * 7)

        def follow() -> str:
            self.state["turn"] = next(turns)
            return next(reasons)

        with mock.patch.object(self.watch, "follow", follow):
            self.assertEqual(self.watch.to_the_end(), "stalled: no event for 240s")
        self.assertEqual(list(turns), [], "three tries for each screen")
        self.assertEqual(self.hands.dialogue.call_count, 6)
        self.assertEqual(self.photograph.call_args.args, (RUN / "stalled-6.png",))
        self.assertEqual(self.said.getvalue().count("recovered from stall"), 3)

    def test_the_main_menu_has_nothing_to_rescue(self) -> None:
        self.menu.return_value = True
        self.assertEqual(self.end("stalled: no event for 420s"), "stalled: main menu")
        self.assertEqual(self.hands.mock_calls, [])

    def test_a_hung_rival_is_handed_to_the_climb_without_a_click(self) -> None:
        reason = civ6_play.watch.AI_PHASE_STALL_REASON
        self.assertTrue(reason.startswith("stalled"))
        self.assertEqual(self.end(reason), reason)
        self.handoff.assert_called_once_with(RUN, "civvis-test", 12, reason)
        self.assertEqual(self.hands.mock_calls, [])
        self.handoff.side_effect = OSError("no room")
        self.assertEqual(self.end(reason), reason)
        self.assertIn("could not write the reload handoff", self.said.getvalue())


if __name__ == "__main__":
    unittest.main()
