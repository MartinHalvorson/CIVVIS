"""Exercise the early recovery gate and the ordinary startup fallback offline."""

from pathlib import Path
from tempfile import TemporaryDirectory
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch

import civ6_play
from civ6_control import create_game_stall

WINDOW = (0, 33, 864, 542)
CONTROL_POINTS = ((433, 130), (432, 565))


class CreateGameStallTests(unittest.TestCase):
    def test_waits_a_minute_and_matches_two_paced_frames(self):
        watch = create_game_stall.CreateGameStall(100)
        self.assertFalse(watch.observe(159.9, CONTROL_POINTS))
        self.assertFalse(watch.observe(160.0, CONTROL_POINTS))
        self.assertFalse(watch.due(165.9))
        self.assertTrue(watch.observe(166.0, CONTROL_POINTS))
        self.assertTrue(watch.agrees(CONTROL_POINTS))
        self.assertFalse(watch.agrees(None))

    def test_unreadable_or_moved_controls_require_another_pair(self):
        watch = create_game_stall.CreateGameStall(0)
        moved = ((433, 130), (462, 565))
        self.assertFalse(watch.observe(60, CONTROL_POINTS))
        self.assertFalse(watch.observe(66, None))
        self.assertFalse(watch.observe(72, CONTROL_POINTS))
        self.assertFalse(watch.observe(78, moved))
        self.assertTrue(watch.observe(84, moved))
        self.assertFalse(watch.agrees(CONTROL_POINTS))
        watch.reset()
        self.assertFalse(watch.agrees(moved))

    def test_stale_first_capture_does_not_authorize_recovery(self):
        watch = create_game_stall.CreateGameStall(0)
        self.assertFalse(watch.observe(60, CONTROL_POINTS))
        self.assertFalse(watch.observe(75, CONTROL_POINTS))
        self.assertTrue(watch.observe(81, CONTROL_POINTS))

    def test_exact_labels_must_be_unique_and_in_their_own_bands(self):
        def obs(label, pt):
            return {"text": label, "x": pt[0] / 1728, "y": pt[1] / 1117, "width": 0, "height": 0}

        heading, button = CONTROL_POINTS
        rows = [obs("CREATE GAME", heading), obs("Start Game", button)]
        with TemporaryDirectory() as scratch:
            path = Path(scratch) / "captured.png"
            path.write_bytes(b"fixture only")
            with patch.object(civ6_play, "desktop_size", return_value=(1728, 1117)), \
                 patch.object(civ6_play, "_menu_ocr_observations", return_value=rows) as read, \
                 patch.object(civ6_play, "_menu_crop_ocr", return_value=[]) as crop:
                self.assertEqual(civ6_play._create_game_stall_controls(path, WINDOW), CONTROL_POINTS)
                read.return_value = [obs("Create Gome", heading), obs("Start Game", button)]
                self.assertIsNone(civ6_play._create_game_stall_controls(path, WINDOW))
                read.return_value = [obs("CREATE GAME", heading), obs("Start Game", (432, 285))]
                self.assertIsNone(civ6_play._create_game_stall_controls(path, WINDOW))
                crop.reset_mock()
                read.return_value = [*rows, obs("Start Game", (455, 565))]
                self.assertIsNone(civ6_play._create_game_stall_controls(path, WINDOW))
                crop.assert_not_called()

    def test_a_changed_or_unreadable_fresh_frame_cannot_click_back(self):
        with TemporaryDirectory() as scratch, \
             patch.object(civ6_play, "screenshot", return_value=True) as capture, \
             patch.object(civ6_play, "_main_menu_visible", return_value=False), \
             patch.object(civ6_play, "click_at") as click:
            guard = Mock(return_value=False)
            self.assertIsNone(civ6_play.return_to_main_menu(WINDOW, Path(scratch), 1,
                                                           allow_initial_back=guard))
            guard.assert_called_once()
            capture.return_value = False
            guard.reset_mock()
            self.assertIsNone(civ6_play.return_to_main_menu(WINDOW, Path(scratch), 1,
                                                           allow_initial_back=guard))
            guard.assert_not_called()
            click.assert_not_called()

    def test_ready_board_overrides_a_stall_even_during_fresh_verification(self):
        watcher = create_game_stall.CreateGameStall(0)
        watcher.observe(60, CONTROL_POINTS)
        with TemporaryDirectory() as scratch, \
             patch.object(civ6_play, "_create_game_stall_controls", return_value=CONTROL_POINTS), \
             patch.object(civ6_play.time, "monotonic", return_value=66), \
             patch.object(civ6_play.env, "game_pids", return_value=[20]), \
             patch.object(civ6_play, "screenshot", return_value=True), \
             patch.object(civ6_play, "_main_menu_visible", return_value=False), \
             patch.object(civ6_play, "click_at") as click:
            ready = Mock(side_effect=[False, True])
            self.assertIsNone(civ6_play._recover_stalled_create_game(
                Path("next.png"), WINDOW, Path(scratch), 1, watcher, ready))
            click.assert_not_called()
            self.assertEqual(ready.call_count, 2)

    def test_proven_stall_uses_existing_verified_back_once(self):
        watcher = create_game_stall.CreateGameStall(0)
        watcher.observe(60, CONTROL_POINTS)
        with TemporaryDirectory() as scratch, \
             patch.object(civ6_play, "_create_game_stall_controls", return_value=CONTROL_POINTS), \
             patch.object(civ6_play.time, "monotonic", return_value=66), \
             patch.object(civ6_play.time, "sleep"), \
             patch.object(civ6_play.env, "game_pids", return_value=[20]), \
             patch.object(civ6_play, "screenshot", return_value=True), \
             patch.object(civ6_play, "_main_menu_visible", side_effect=[False, True]), \
             patch.object(civ6_play, "click_at") as click:
            self.assertTrue(civ6_play._recover_stalled_create_game(
                Path("second.png"), WINDOW, Path(scratch), 1, watcher, lambda: False))
            x, y, w, h = WINDOW
            click.assert_called_once_with(int(x + w * civ6_play.BACK[0]), int(y + h * civ6_play.BACK[1]))

    def test_bootstrap_skips_the_silent_wait_only_on_the_recovered_attempt(self):
        observed_attempts = []

        def intro(bounds, leader, run_dir, attempt, *, recover_create_game, **kwargs):
            observed_attempts.append(attempt)
            if attempt == 1:
                self.assertTrue(recover_create_game(Path("sample.png"), lambda: False))
            return False

        menu = ((408, 285), [])
        with TemporaryDirectory() as scratch, \
             patch.object(civ6_play.env, "game_pids", return_value=[20]), \
             patch.object(civ6_play, "game_window", return_value=WINDOW), \
             patch.object(civ6_play, "focus_game"), \
             patch.object(civ6_play, "click_at"), \
             patch.object(civ6_play, "screenshot", return_value=True), \
             patch.object(civ6_play, "_poll_screen", return_value=menu), \
             patch.object(civ6_play, "_observed_label_point", return_value=menu[0]), \
             patch.object(civ6_play, "configure_and_start", return_value=True), \
             patch.object(civ6_play, "advance_leader_intro", side_effect=intro), \
             patch.object(civ6_play, "_recover_stalled_create_game", return_value=True), \
             patch.object(civ6_play, "wait_for_agent_start", return_value=True) as wait, \
             patch.object(civ6_play.time, "sleep"):
            self.assertTrue(civ6_play.bootstrap_game(
                Mock(), Mock(), Path(scratch), SimpleNamespace(leader="LEADER_TRAJAN"),
            ))
            self.assertEqual(observed_attempts, [1, 2])
            wait.assert_called_once()

    def test_intro_and_live_board_each_take_priority_over_early_recovery(self):
        for intro_visible in (True, False):
            with self.subTest(intro_visible=intro_visible), TemporaryDirectory() as scratch, \
                 patch.object(civ6_play, "screenshot"), patch.object(civ6_play, "focus_game"), \
                 patch.object(civ6_play, "_leader_intro_visible", return_value=intro_visible), \
                 patch.object(civ6_play, "click_at") as click:
                early_recovery = Mock(return_value=True)
                self.assertEqual(civ6_play.advance_leader_intro(
                    WINDOW, "LEADER_TRAJAN", Path(scratch), 1,
                    board_ready=lambda: True, recover_create_game=early_recovery,
                ), intro_visible)
                early_recovery.assert_not_called()
                self.assertEqual(click.call_count, int(intro_visible))


if __name__ == "__main__":
    unittest.main()
