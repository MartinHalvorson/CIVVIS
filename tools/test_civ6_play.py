#!/usr/bin/env python3
"""Focused setup-contract checks for the live Civ VI launcher."""

from __future__ import annotations

import io
import ast
import builtins
import json
import os
import re
import sys
import subprocess
import tempfile
import time
import threading
import contextlib
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest import mock
from unittest.mock import call, patch

# Never read the operator's real saved window layout (~/.civvis-window-layout.json).
os.environ["CIVVIS_WINDOW_LAYOUT"] = "/nonexistent/civvis-window-layout.json"
sys.path.insert(0, str(Path(__file__).resolve().parent))

import civ6_play

# An earlier test module (the climb, the brain) can import `window_layout`
# before the line above runs, binding its default to the operator's file.
civ6_play.window_layout.LAYOUT_FILE = Path(os.environ["CIVVIS_WINDOW_LAYOUT"])

try:
    import PIL  # noqa: F401
    _HAVE_PIL = True
except ImportError:
    _HAVE_PIL = False
from civ6_control import orders  # noqa: E402

try:
    import PIL  # noqa: F401
    HAS_PILLOW = True
except ImportError:  # pragma: no cover - depends on the host, not the code
    HAS_PILLOW = False

# Three of the checks below read text off a screenshot, so they need an image
# library and say so. The other thirty-six are setup contracts that touch no
# pixels — and until `popup_clear` stopped demanding Pillow at import, all
# thirty-nine of them died at collection on any host without it.
needs_pillow = unittest.skipUnless(HAS_PILLOW, "Pillow is not installed on this host")


def args(**changes):
    values = {
        "difficulty": "DIFFICULTY_SETTLER",
        "map_size": "MAPSIZE_SMALL",
        "speed": "GAMESPEED_ONLINE",
        "map": "Continents.lua",
        "leader": "LEADER_TRAJAN",
        "game_mode": [],
        "ruleset": "RULESET_EXPANSION_2",
    }
    values.update(changes)
    return SimpleNamespace(**values)


class TerminalResultTests(unittest.TestCase):
    def test_rival_and_city_state_eliminations_do_not_end_our_game(self):
        for player in (1, 6):
            with self.subTest(player=player):
                self.assertFalse(civ6_play.is_terminal_result({
                    "kind": "defeat", "player": player, "local_player": 0,
                    "ours": False,
                }))

    def test_our_defeat_and_a_victory_end_the_game(self):
        self.assertTrue(civ6_play.is_terminal_result({
            "kind": "defeat", "player": 0, "ours": True,
        }))
        self.assertTrue(civ6_play.is_terminal_result({
            "kind": "victory", "player": 0, "won": True,
        }))


class CityDevelopmentTests(unittest.TestCase):
    """`record_development` is the live half of the conversion comparison.

    The empire holds 0.83 of the Emperor leader's cities and turns each into
    0.30 of their science; `gene_screen` has recorded districts and buildings
    per seat since 2026-09-10 and the live row carried nothing to set beside
    it. Both sides count every district a city holds, the city centre
    included, so the pair compares without translating a Firaxis type name.
    """

    @staticmethod
    def frame(cities):
        return {"kind": "state", "cities": cities}

    def test_it_totals_districts_and_buildings_over_our_cities(self):
        state = {}
        civ6_play.record_development(
            state,
            self.frame(
                [
                    {"districts": [{"type": "DISTRICT_CITY_CENTER"}, {"type": "X"}],
                     "buildings": ["BUILDING_MONUMENT", "BUILDING_WALLS"]},
                    {"districts": [{"type": "DISTRICT_CITY_CENTER"}], "buildings": []},
                ]
            ),
        )
        self.assertEqual(state["districts"], 3)
        self.assertEqual(state["buildings"], 2)
        self.assertEqual(state["developed_cities"], 2)

    def test_a_later_frame_replaces_an_earlier_one(self):
        state = {}
        civ6_play.record_development(state, self.frame([{"districts": [1], "buildings": []}]))
        civ6_play.record_development(
            state, self.frame([{"districts": [1, 2], "buildings": ["b"]}])
        )
        self.assertEqual(state["districts"], 2)
        self.assertEqual(state["buildings"], 1)

    def test_an_empty_or_malformed_frame_never_clobbers_a_reading(self):
        """A frame without cities is not a reading of zero development."""
        state = {}
        civ6_play.record_development(
            state, self.frame([{"districts": [1, 2, 3], "buildings": ["a"]}])
        )
        for bad in ([], None, "not a list", [None], ["not a dict"]):
            with self.subTest(bad=bad):
                civ6_play.record_development(state, {"kind": "state", "cities": bad})
                self.assertEqual(state["districts"], 3)
                self.assertEqual(state["buildings"], 1)
                self.assertEqual(state["developed_cities"], 1)

    def test_a_city_with_neither_key_counts_as_a_city_with_none(self):
        state = {}
        civ6_play.record_development(state, self.frame([{}, {"buildings": ["a"]}]))
        self.assertEqual(state["districts"], 0)
        self.assertEqual(state["buildings"], 1)
        self.assertEqual(state["developed_cities"], 2)


class SharedDesktopRescueTests(unittest.TestCase):
    def test_marker_and_foreground_control_optional_recovery(self):
        with tempfile.TemporaryDirectory() as tmp, \
             patch.object(civ6_play.Path, "home", return_value=Path(tmp)), \
             patch.object(civ6_play.operator_presence, "operator_active",
                          return_value=False), \
             patch.object(civ6_play.popup_clear, "frontmost") as front:
            self.assertFalse(civ6_play.shared_desktop_in_use())
            front.assert_not_called()
            (Path(tmp) / ".civvis-shared-desktop").touch()
            for name, deferred in (("Google Chrome", True), ("Terminal", True),
                                   ("", True), ("Civ6_Exe_Child", False)):
                front.return_value = name
                self.assertEqual(civ6_play.shared_desktop_in_use(), deferred)
            front.side_effect = subprocess.TimeoutExpired("osascript", 5)
            self.assertTrue(civ6_play.shared_desktop_in_use())

    def test_a_person_at_the_keyboard_makes_the_desktop_shared_without_a_marker(self):
        """The whole point: no marker to remember. Sit down and the harness keeps
        its hands off; walk away and upkeep resumes on its own."""
        with tempfile.TemporaryDirectory() as tmp, \
             patch.object(civ6_play.Path, "home", return_value=Path(tmp)), \
             patch.object(civ6_play.operator_presence, "operator_active") as active, \
             patch.object(civ6_play.popup_clear, "frontmost", return_value="Terminal"):
            active.return_value = True
            self.assertTrue(civ6_play.shared_desktop_in_use())
            active.return_value = False
            self.assertFalse(civ6_play.shared_desktop_in_use())

    def test_a_game_the_person_put_in_front_is_still_fair_game(self):
        with tempfile.TemporaryDirectory() as tmp, \
             patch.object(civ6_play.Path, "home", return_value=Path(tmp)), \
             patch.object(civ6_play.operator_presence, "operator_active", return_value=True), \
             patch.object(civ6_play.popup_clear, "frontmost", return_value="Civ6_Exe_Child"):
            self.assertFalse(civ6_play.shared_desktop_in_use())

    def test_focus_upkeep_defers_to_a_present_operator(self):
        with patch.object(civ6_play.time, "monotonic", return_value=2.0), \
             patch.object(civ6_play, "shared_desktop_in_use", return_value=True), \
             patch.object(civ6_play, "screen_locked", return_value=False), \
             patch.object(civ6_play, "focus_game") as focus:
            self.assertEqual(civ6_play.maintain_game_focus(1.0, 0.0), 0.0)
        focus.assert_not_called()
        with patch.object(civ6_play.time, "monotonic", return_value=2.0), \
             patch.object(civ6_play, "shared_desktop_in_use", return_value=False), \
             patch.object(civ6_play, "screen_locked", return_value=False), \
             patch.object(civ6_play, "focus_game") as focus:
            self.assertGreater(civ6_play.maintain_game_focus(1.0, 0.0), 0.0)
        focus.assert_called_once()

    def test_presence_is_logged_on_transitions_only(self):
        """A person working beside the game for an hour is one line, not one per
        poll."""
        out = io.StringIO()
        with tempfile.TemporaryDirectory() as tmp, \
             patch.object(civ6_play.Path, "home", return_value=Path(tmp)), \
             patch.object(civ6_play.popup_clear, "frontmost", return_value="Terminal"), \
             patch.object(civ6_play.operator_presence, "operator_active") as active, \
             patch.dict(civ6_play._SHARED_DESKTOP_STATE, {"deferring": False}), \
             patch("sys.stdout", out):
            for value in (True, True, True, False, False):
                active.return_value = value
                civ6_play.shared_desktop_in_use()
        lines = [line for line in out.getvalue().splitlines() if line.startswith("[desktop]")]
        self.assertEqual(len(lines), 2, lines)

    def test_real_event_handler_preserves_events_without_gui_or_budget_work(self):
        # Execute the actual nested callback; no game or GUI bootstrap is needed.
        tree = ast.parse(Path(civ6_play.__file__).read_text())
        callback = next(n for n in ast.walk(tree)
                        if isinstance(n, ast.FunctionDef) and n.name == "record")
        # The relay queues rescues (`DesktopRescueQueue`); run them inline
        # here so the rescue's own decisions stay under test.
        rescue = next(n for n in ast.walk(tree)
                      if isinstance(n, ast.FunctionDef) and n.name == "desktop_rescue")
        code = compile(ast.Module(body=[rescue, callback], type_ignores=[]),
                       civ6_play.__file__, "exec")

        class InlineRescues:
            def submit(self, _screen, rescue_call):
                rescue_call()
                return True
        ledger = io.StringIO()
        with patch.object(civ6_play, "shared_desktop_in_use", return_value=True) as shared, \
             patch.object(civ6_play.popup_clear, "capture_pause_reason") as capture, \
             patch.object(civ6_play, "DESKTOP_RESCUE_BUDGET") as budget, \
             patch.object(civ6_play, "screenshot") as screenshot, \
             patch.object(civ6_play, "dismiss_visually_confirmed_popup") as dialogue, \
             patch.object(civ6_play, "dismiss_world_congress_between_turns") as congress, \
             patch.object(civ6_play, "press_escape") as escape:
            namespace = dict(vars(civ6_play), events=ledger, state={"turn": 24},
                             run_dir=Path("/unused"), desktop_rescues=InlineRescues(),
                             hung_rivals=civ6_play.watch.HungRivalSessions())
            exec(code, namespace)
            for kind in ("autoclose_desktop", "autoclose_stuck"):
                for screen in ("DiplomacyActionView", "WorldCongressBetweenTurns",
                               "ChooseArtifact"):
                    namespace["record"]({"kind": kind, "screen": screen})
            rows = [json.loads(line) for line in ledger.getvalue().splitlines()]
            self.assertEqual(len(rows), 6)
            self.assertTrue(all("utc" in row for row in rows))
            self.assertEqual(shared.call_count, 6)
            for action in (capture, screenshot, dialogue, congress, escape):
                action.assert_not_called()
            budget.spend.assert_not_called()
            shared.return_value = False
            budget.spend.return_value = (True, "capture available")
            dialogue.return_value = (False, "no safe visible dialogue (map)")
            namespace["record"]({"kind": "autoclose_desktop",
                                  "screen": "DiplomacyActionView", "attempts": 4})
            dialogue.assert_called_once()
            budget.spend.assert_called_once()


class SharedDesktopFocusTests(unittest.TestCase):
    def test_disabled_interval_never_raises_or_places_the_game(self):
        with patch.object(civ6_play, "focus_game") as focus, \
             patch.object(civ6_play, "place_game") as place:
            for interval in (0, -1):
                self.assertEqual(civ6_play.maintain_game_focus(
                    interval, 0, place=True), 0)
        focus.assert_not_called()
        place.assert_not_called()

    def test_marker_can_disable_and_restore_upkeep_without_a_restart(self):
        with tempfile.TemporaryDirectory() as tmp, \
             patch.object(civ6_play.Path, "home", return_value=Path(tmp)), \
             patch.object(civ6_play.time, "monotonic", return_value=100), \
             patch.object(civ6_play, "screen_locked", return_value=False), \
             patch.object(civ6_play.operator_presence, "operator_active", return_value=False), \
             patch.object(civ6_play.popup_clear, "frontmost", return_value="Terminal"), \
             patch.object(civ6_play, "focus_game") as focus, \
             patch.object(civ6_play, "place_game") as place:
            marker = Path(tmp) / ".civvis-shared-desktop"
            marker.touch()
            self.assertEqual(civ6_play.maintain_game_focus(
                15, 0, place=True), 0)
            focus.assert_not_called()
            place.assert_not_called()
            marker.unlink()
            self.assertEqual(civ6_play.maintain_game_focus(
                15, 0, place=True), 100)
            focus.assert_called_once_with()
            place.assert_called_once_with(civ6_play.GAME_SIDE,
                                          civ6_play.GAME_FRACTION,
                                          civ6_play.GAME_VFRACTION)
            self.assertEqual(civ6_play.maintain_game_focus(
                15, 100, place=True), 100)
            self.assertEqual(focus.call_count, 1)

    def test_locked_session_is_untouched_and_attach_never_repositions(self):
        with tempfile.TemporaryDirectory() as tmp, \
             patch.object(civ6_play.Path, "home", return_value=Path(tmp)), \
             patch.object(civ6_play.time, "monotonic", return_value=100), \
             patch.object(civ6_play, "shared_desktop_in_use", return_value=False), \
             patch.object(civ6_play, "screen_locked", return_value=True) as locked, \
             patch.object(civ6_play, "focus_game") as focus, \
             patch.object(civ6_play, "place_game") as place:
            self.assertEqual(civ6_play.maintain_game_focus(15, 0), 0)
            focus.assert_not_called()
            locked.return_value = False
            self.assertEqual(civ6_play.maintain_game_focus(15, 0), 100)
            focus.assert_called_once_with()
            place.assert_not_called()

    def _shared(self, tmp, clock, front, active=False):
        """Patches for a host with the shared-desktop marker in ``tmp``."""
        return (patch.object(civ6_play.Path, "home", return_value=Path(tmp)),
                patch.object(civ6_play.time, "monotonic", side_effect=lambda: clock[0]),
                patch.object(civ6_play.operator_presence, "operator_active",
                             return_value=active),
                patch.object(civ6_play.popup_clear, "frontmost", side_effect=front),
                patch.dict(civ6_play._SHARED_DESKTOP_STATE,
                           {"deferring": active, "front_other_at": None}))

    def test_another_app_in_front_is_asked_about_every_five_seconds(self):
        # Measured civvis-20261115T124823Z: 2.20 `osascript` launches a second
        # from the deferring upkeep, one per 0.25 s pass of the watch.
        clock, asked, answer = [100.0], [], ["Google Chrome"]

        def front():
            asked.append(clock[0])
            return answer[0]

        with tempfile.TemporaryDirectory() as tmp:
            (Path(tmp) / ".civvis-shared-desktop").touch()
            home, mono, active, frontmost, state = self._shared(tmp, clock, front)
            with home, mono, active, frontmost, state, \
                 patch.object(civ6_play, "screen_locked", return_value=False), \
                 patch.object(civ6_play, "focus_game") as focus, \
                 patch.object(civ6_play, "place_game"):
                last = 0.0
                for _ in range(120):            # thirty seconds of passes
                    last = civ6_play.maintain_game_focus(15, last, place=True)
                    clock[0] += 0.25
                self.assertEqual(asked, [100.0, 105.0, 110.0, 115.0, 120.0, 125.0])
                self.assertEqual(last, 0.0)
                focus.assert_not_called()
                # The person brings Civ VI forward: upkeep resumes at the next
                # ask, at most five seconds later, and then keeps its interval.
                answer[0] = "Civ6_Exe_Child"
                for _ in range(24):
                    last = civ6_play.maintain_game_focus(15, last, place=True)
                    clock[0] += 0.25
                focus.assert_called_once_with()
                self.assertEqual(last, 130.0)
                self.assertEqual(asked[6:], [130.0])

    def test_only_another_app_in_front_is_ever_remembered(self):
        clock, answers, asked = [100.0], ["Terminal"], []

        def front():
            asked.append(clock[0])
            if isinstance(answers[0], Exception):
                raise answers[0]
            return answers[0]

        with tempfile.TemporaryDirectory() as tmp:
            marker = Path(tmp) / ".civvis-shared-desktop"
            marker.touch()
            home, mono, active, frontmost, state = self._shared(tmp, clock, front)
            with home, mono, active, frontmost, state:
                self.assertTrue(civ6_play.shared_desktop_in_use(front_max_age=5.0))
                clock[0] = 104.9
                self.assertTrue(civ6_play.shared_desktop_in_use(front_max_age=5.0))
                self.assertEqual(asked, [100.0])
                # A caller about to act asks every time (the desktop rescue).
                self.assertTrue(civ6_play.shared_desktop_in_use())
                self.assertEqual(asked, [100.0, 104.9])
                # Civ VI in front is never reused: the next call asks again.
                clock[0], answers[0] = 110.0, "Civ6_Exe_Child"
                self.assertFalse(civ6_play.shared_desktop_in_use(front_max_age=5.0))
                clock[0] = 110.1
                self.assertFalse(civ6_play.shared_desktop_in_use(front_max_age=5.0))
                self.assertEqual(asked[2:], [110.0, 110.1])
                # An unreadable foreground is "theirs", and stands as long.
                clock[0], answers[0] = 120.0, OSError("no answer")
                self.assertTrue(civ6_play.shared_desktop_in_use(front_max_age=5.0))
                clock[0] = 123.0
                self.assertTrue(civ6_play.shared_desktop_in_use(front_max_age=5.0))
                self.assertEqual(asked[4:], [120.0])
                # The marker is read every time: gone, the desktop is free at
                # once, nothing is asked, and nothing stale is left behind.
                marker.unlink()
                self.assertFalse(civ6_play.shared_desktop_in_use(front_max_age=5.0))
                self.assertEqual(len(asked), 5)
                self.assertIsNone(civ6_play._SHARED_DESKTOP_STATE["front_other_at"])
                marker.touch()
                answers[0] = "Terminal"
                self.assertTrue(civ6_play.shared_desktop_in_use(front_max_age=5.0))
                self.assertEqual(len(asked), 6)

    def test_only_the_timed_upkeep_reuses_the_answer(self):
        source = Path(civ6_play.__file__).read_text()
        upkeep = source[source.index("def maintain_game_focus("):]
        upkeep = upkeep[:upkeep.index("\ndef ")]
        self.assertIn("shared_desktop_in_use(front_max_age=FOCUS_FRONT_SECONDS)", upkeep)
        self.assertEqual(source.count("front_max_age=FOCUS_FRONT_SECONDS"), 1)
        rescue = source[source.index("    def desktop_rescue("):]
        self.assertIn("if shared_desktop_in_use():", rescue[:rescue.index("\n    def ", 10)])
        self.assertEqual(civ6_play.FOCUS_FRONT_SECONDS, 5.0)
        self.assertLess(civ6_play.FOCUS_FRONT_SECONDS, 15.0)   # the upkeep interval

    def test_both_game_loops_use_shared_upkeep_and_retirement_stays_active(self):
        source = Path(civ6_play.__file__).read_text()
        attach = source[source.index("def _attach_running_game("):]
        self.assertIn("last_focus = maintain_game_focus(args.focus_every, last_focus)",
                      attach)
        normal = source[source.index("    def keep_foreground() -> None:"):]
        callback = normal[:normal.index("    # ⚠ THE POLL INTERVAL")]
        self.assertLess(callback.index("process_operator_retirement()"),
                        callback.index("maintain_game_focus("))
        self.assertIn("args.focus_every, last_focus[0], place=True", callback)


class AttachRunningTests(unittest.TestCase):
    """A loaded save has an ownership path that never touches its process."""

    def test_attach_mode_bypasses_vision_and_launcher_teardown(self) -> None:
        attached = SimpleNamespace(
            tag="saved-game", lock_wait=0.0, attach_running=True,
            restart_below_leader_ratio=0.0,
        )
        with patch.object(civ6_play, "hold_macos_awake") as awake, \
             patch.object(civ6_play.gamelock, "acquire", return_value=True), \
             patch.object(civ6_play.gamelock, "release") as release, \
             patch.object(civ6_play, "_attach_running_game", return_value=0) as attach, \
             patch.object(civ6_play.vision, "available") as vision, \
             patch.object(civ6_play.launcher, "stop") as stop:
            self.assertEqual(civ6_play.play(attached), 0)

        awake.assert_called_once_with()
        attach.assert_called_once_with(attached)
        release.assert_called_once_with()
        vision.assert_not_called()
        stop.assert_not_called()

    def test_cli_exposes_the_autosave_turn_to_the_attach_owner(self) -> None:
        with patch.object(civ6_play, "play", return_value=0) as play, \
             patch.object(civ6_play, "resolve_live_leader",
                          return_value="LEADER_TRAJAN"):
            self.assertEqual(civ6_play.main([
                "--tag", "saved-game", "--attach-running",
                "--attach-replay-turn", "47",
            ]), 0)

        received = play.call_args.args[0]
        self.assertTrue(received.attach_running)
        self.assertEqual(received.attach_replay_turn, 47)

    def test_attached_save_relays_its_mirror_and_stops_it_at_the_result(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            game_tag = "saved-game"
            db = root / game_tag / "orders.sqlite"
            events = db.with_name("events.jsonl")
            binary = root / "civvis_orders"
            binary.touch()
            harness = SimpleNamespace(tag=game_tag, civvis_decides=True, orders_db=None,
                                      attach_replay_turn=46, civvis_bin=str(binary),
                                      focus_every=60.0)
            installed = {"RunTag": game_tag, "DealSessions": False, "OrdersDb": str(db)}
            finished = {"kind": "victory", "run": game_tag, "turn": 47, "won": True,
                        "victory_type": "VICTORY_CONQUEST"}
            owner, stop = mock.Mock(), mock.Mock()
            owner.poll.return_value = None

            def terminal():
                events.write_text(json.dumps({"kind": "turn", "run": game_tag, "turn": 47})
                                  + "\n" + json.dumps(finished) + "\n")
                return 2

            bridge = mock.Mock()
            cuts = iter((lambda: 0, terminal))
            bridge.pump.side_effect = lambda: next(cuts)()
            seen = []
            def start(tag, order_path, get_turn):
                self.assertEqual((tag, order_path), (game_tag, db))
                self.assertEqual(get_turn(), 46)
                seen.append(get_turn)
                return stop

            with patch.object(civ6_play, "RUN_ROOT", root), \
                 patch.object(civ6_play, "build_config", return_value=installed.copy()), \
                 patch.object(civ6_play.modinstall, "installed_config", return_value=installed), \
                 patch.object(civ6_play.modinstall, "install_dir", return_value=root), \
                 patch.object(civ6_play.watch, "EventLogBridge", return_value=bridge), \
                 patch.object(civ6_play, "supervised_brain_command", return_value=["fake-brain"]), \
                 patch.object(civ6_play.subprocess, "Popen", return_value=owner), \
                 patch.object(civ6_play.operator_retire, "read_pending_request", return_value=None), \
                 patch.object(civ6_play, "maintain_game_focus", return_value=0), \
                 patch.object(civ6_play.env, "game_pids", return_value=[20]), \
                 patch.object(civ6_play.time, "sleep"), \
                 patch.object(civ6_play.mirror_sync, "start_relay", side_effect=start) as relay, \
                 patch.object(civ6_play, "write_attached_summary") as summary:
                self.assertEqual(civ6_play._attach_running_game(harness), 0)
            relay.assert_called_once()
            stop.assert_called_once_with()
            self.assertEqual(seen[0](), 47)
            self.assertEqual(summary.call_args.args[2]["outcome"], finished)


class AttachRetirementAuditTests(unittest.TestCase):
    """Capture-free attachment must preserve a requested native retirement."""

    def test_native_acknowledgement_records_its_matching_request(self) -> None:
        run_dir = Path("/tmp/civvis-capture-free-retire")
        request = {"tag": "capture-free", "requested_utc": "2026-09-04T03:05:42Z"}
        event = {"kind": "retired", "run": "capture-free", "why": "requested"}
        detail = "the control mod acknowledged Civilization VI ACTION_RETIRE"
        with patch.object(civ6_play.operator_retire, "read_pending_request",
                          return_value=request) as pending, \
             patch.object(civ6_play.operator_retire, "record_retired") as recorded:
            self.assertTrue(civ6_play._record_attached_operator_retirement(
                run_dir, "capture-free", event))

        pending.assert_called_once_with(run_dir, "capture-free")
        recorded.assert_called_once_with(run_dir, request, detail)

    def test_unrequested_or_foreign_retire_does_not_create_a_record(self) -> None:
        run_dir = Path("/tmp/civvis-capture-free-retire")
        event = {"kind": "retired", "run": "another-game", "why": "requested"}
        with patch.object(civ6_play.operator_retire, "read_pending_request") as pending, \
             patch.object(civ6_play.operator_retire, "record_retired") as recorded:
            self.assertFalse(civ6_play._record_attached_operator_retirement(
                run_dir, "capture-free", event))

        pending.assert_not_called()
        recorded.assert_not_called()

    def test_attach_mode_uses_the_native_acknowledgement_helper(self) -> None:
        source = Path(civ6_play.__file__).read_text(encoding="utf-8")
        attach = source[source.index("def _attach_running_game("):]
        self.assertIn(
            "_record_attached_operator_retirement(run_dir, args.tag, event)",
            attach,
        )


class AttachSummaryTests(unittest.TestCase):
    """Capture-free completion must enter the same ledger as visual play."""

    def test_attached_summary_preserves_actual_outcome_and_game_identity(self):
        import civ6_ladder

        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp) / "civvis-attach-summary"
            run_dir.mkdir()
            (run_dir / "events.jsonl").write_text(
                json.dumps({"kind": "turn", "ctx": "agent", "turn": 60,
                            "cities": 5, "score": 180, "rival_best": 170}) + "\n"
            )
            args = SimpleNamespace(
                tag=run_dir.name,
                ruleset="RULESET_EXPANSION_2",
                game_mode=[],
                civvis_decides=True,
                civvis_victory="science",
                civvis_without=[],
                civvis_with=[],
                move_fallback=True,
            )
            config = {
                "Difficulty": "DIFFICULTY_EMPEROR",
                "MapSize": "MAPSIZE_SMALL",
                "GameSpeed": "GAMESPEED_ONLINE",
                "MapSeed": None,
                "MaxTurns": 250,
            }
            outcome = {"kind": "victory", "local_team": 0, "team": 0,
                       "victory": 0, "won": True, "turn": 100}
            state = {
                "turn": 100,
                "score": 300,
                "outcome": outcome,
                "seat": {"victory_types": [{"index": 0, "type": "score"}]},
                "configured": True,
                "modes": [],
                "ruleset": "RULESET_EXPANSION_2",
                "founds": [20, 45],
                "cities_at_60": 5,
            }

            summary = civ6_play.attached_summary(
                args, config, state, run_dir, "completed")

        self.assertTrue(civ6_ladder.is_win(summary))
        self.assertEqual(summary["outcome"], outcome)
        self.assertEqual(summary["configured"], True)
        self.assertEqual(summary["ruleset"], "RULESET_EXPANSION_2")
        self.assertEqual(summary["victory_target"], "science")
        self.assertEqual(summary["city_two_turn"], 45)
        self.assertEqual(summary["cities_at_60"], 5)
        # No state frame in this run: the research gap stays absent, not zero.
        self.assertNotIn("tech_marks", summary)

    def test_attached_summary_carries_the_research_gap_at_the_marks(self):
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp) / "civvis-attach-techs"
            run_dir.mkdir()
            (run_dir / "events.jsonl").write_text("".join(
                json.dumps(row) + "\n" for row in [
                    {"kind": "state", "turn": 100, "frame": 0,
                     "techs": [f"TECH_{i}" for i in range(14)],
                     "rivals": [{"techs": 19}, {"techs": -1}]},
                    {"kind": "state", "turn": 150, "frame": 0,
                     "techs": [f"TECH_{i}" for i in range(31)],
                     "rivals": [{"techs": 40}, {"techs": 47}]},
                ]))
            args = SimpleNamespace(
                tag=run_dir.name, ruleset="RULESET_EXPANSION_2", game_mode=[],
                civvis_decides=True, civvis_victory="science",
                civvis_without=[], civvis_with=[], move_fallback=True)
            config = {"Difficulty": "DIFFICULTY_EMPEROR",
                      "MapSize": "MAPSIZE_SMALL", "GameSpeed": "GAMESPEED_ONLINE",
                      "MapSeed": None, "MaxTurns": 250}
            state = {"turn": 160, "score": 300, "outcome": None,
                     "configured": True, "modes": [],
                     "ruleset": "RULESET_EXPANSION_2"}
            summary = civ6_play.attached_summary(
                args, config, state, run_dir, "completed")
        self.assertEqual(summary["tech_marks"],
                         {100: {"techs": 14, "rival_techs": 19},
                          150: {"techs": 31, "rival_techs": 47}})

    def test_attached_summary_carries_the_culture_clock_to_the_ladder_row(self):
        """★ THE WHOLE PATH, NOT THE WIRING STRING.

        `culture_marks` has unit tests and `attached_summary` was pinned by
        asserting a source string. A source check passes even when the call
        lands in a branch that never runs, and until the halt lifts no live game
        can prove otherwise -- so this drives the real path end to end:
        `events.jsonl` -> `attached_summary` -> `entry_from` -> the four flat
        columns a reader actually queries.

        The board is the one the Emperor record keeps losing to: a rival whose
        visiting tourists already clear the bar, scored against a bar it does
        not itself set.
        """
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp) / "civvis-attach-culture"
            run_dir.mkdir()
            (run_dir / "events.jsonl").write_text("".join(
                json.dumps(row) + "\n" for row in [
                    {"kind": "state", "turn": 100, "frame": 0,
                     "techs": ["TECH_MINING"],
                     "foreign_tourists": 30, "domestic_tourists": 40,
                     "rivals": [{"foreign_tourists": 90, "domestic_tourists": 10},
                                {"foreign_tourists": 50, "domestic_tourists": 80}]},
                    {"kind": "state", "turn": 150, "frame": 0,
                     "techs": ["TECH_MINING", "TECH_POTTERY"],
                     "foreign_tourists": 44, "domestic_tourists": 55,
                     "rivals": [{"foreign_tourists": 120, "domestic_tourists": 11},
                                {"foreign_tourists": 60, "domestic_tourists": 88}]},
                ]))
            args = SimpleNamespace(
                tag=run_dir.name, ruleset="RULESET_EXPANSION_2", game_mode=[],
                civvis_decides=True, civvis_victory="science",
                civvis_without=[], civvis_with=[], move_fallback=True)
            config = {"Difficulty": "DIFFICULTY_EMPEROR",
                      "MapSize": "MAPSIZE_SMALL", "GameSpeed": "GAMESPEED_ONLINE",
                      "MapSeed": None, "MaxTurns": 250}
            state = {"turn": 160, "score": 300, "outcome": None,
                     "configured": True, "modes": [],
                     "ruleset": "RULESET_EXPANSION_2"}
            summary = civ6_play.attached_summary(
                args, config, state, run_dir, "completed")

        # The second rival draws FEWER tourists and is still closer, because its
        # own staycationers do not shield it: 100*50/40 = 125% against
        # 100*90/80 = 112.5%. A single board-wide bar would report 112.5%.
        self.assertEqual(summary["culture_marks"][100], {
            "tourists": 30, "domestic": 40, "rival_tourists": 90,
            "rival_percent": 125.0, "percent": 37.5,
        })
        # t150: the leader must clear the OTHER rival's 88 staycationers, not
        # our 55 -- 100*120/88 = 136.36%. The second rival clears only our 55,
        # 100*60/55 = 109.09%, so the leader is the one with the higher bar.
        self.assertEqual(summary["culture_marks"][150]["rival_percent"], 136.36)

        # And the columns a reader queries, from that same summary.
        import civ6_ladder
        entry = civ6_ladder.entry_from(dict(summary, tag=run_dir.name))
        self.assertEqual(entry["rival_culture_at_100"], 125.0)
        self.assertEqual(entry["domestic_tourists_at_100"], 40)
        self.assertEqual(entry["rival_culture_at_150"], 136.36)
        self.assertEqual(entry["domestic_tourists_at_150"], 55)

    def test_attached_summary_carries_the_space_race_to_the_last_board(self):
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp) / "civvis-attach-launches"
            run_dir.mkdir()
            (run_dir / "events.jsonl").write_text("".join(
                json.dumps(row) + "\n" for row in [
                    {"kind": "state", "turn": 201, "frame": 0,
                     "science_projects": [],
                     "cities": [{"districts": [
                         {"type": "DISTRICT_SPACEPORT", "complete": True}]}]},
                    {"kind": "state", "turn": 219, "frame": 0,
                     "science_projects": ["PROJECT_LAUNCH_EARTH_SATELLITE",
                                          "PROJECT_LAUNCH_MOON_LANDING"],
                     "cities": [{"districts": [
                         {"type": "DISTRICT_SPACEPORT", "complete": True}]}]},
                ]))
            args = SimpleNamespace(
                tag=run_dir.name, ruleset="RULESET_EXPANSION_2", game_mode=[],
                civvis_decides=True, civvis_victory="science",
                civvis_without=[], civvis_with=[], move_fallback=True)
            config = {"Difficulty": "DIFFICULTY_EMPEROR",
                      "MapSize": "MAPSIZE_SMALL", "GameSpeed": "GAMESPEED_ONLINE",
                      "MapSeed": None, "MaxTurns": 250}
            state = {"turn": 226, "score": 470, "outcome": None,
                     "configured": True, "modes": [],
                     "ruleset": "RULESET_EXPANSION_2"}
            summary = civ6_play.attached_summary(
                args, config, state, run_dir, "completed")
        self.assertEqual(summary["launch_marks"],
                         {"spaceport_turn": 201, "launches_completed": 2,
                          "last_launch_turn": 219, "offworld_turn": None,
                          "flight_speed": None, "rival_flight_speed": None})

    def test_attached_summary_carries_the_space_people(self):
        engineer = "GREAT_PERSON_CLASS_ENGINEER"
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp) / "civvis-attach-space-people"
            run_dir.mkdir()
            (run_dir / "events.jsonl").write_text("".join(
                json.dumps(row) + "\n" for row in [
                    # von Braun comes on offer with 300 of 600 banked; a
                    # rival takes him while our bank keeps its income.
                    {"kind": "state", "turn": 197, "frame": 0,
                     "great_person_offers": {engineer: {
                         "individual": "GREAT_PERSON_INDIVIDUAL_WERNHER_VON_BRAUN"}},
                     "great_person_points": {engineer: 300},
                     "great_person_points_per_turn": {engineer: 10},
                     "great_person_costs": {engineer: 600}},
                    {"kind": "state", "turn": 198, "frame": 0,
                     "great_person_offers": {engineer: {
                         "individual": "GREAT_PERSON_INDIVIDUAL_CHARLES_CORREA"}},
                     "great_person_points": {engineer: 310},
                     "great_person_points_per_turn": {engineer: 10},
                     "great_person_costs": {engineer: 660}},
                ]))
            args = SimpleNamespace(
                tag=run_dir.name, ruleset="RULESET_EXPANSION_2", game_mode=[],
                civvis_decides=True, civvis_victory="science",
                civvis_without=[], civvis_with=[], move_fallback=True)
            config = {"Difficulty": "DIFFICULTY_EMPEROR",
                      "MapSize": "MAPSIZE_SMALL", "GameSpeed": "GAMESPEED_ONLINE",
                      "MapSeed": None, "MaxTurns": 250}
            state = {"turn": 226, "score": 470, "outcome": None,
                     "configured": True, "modes": [],
                     "ruleset": "RULESET_EXPANSION_2"}
            summary = civ6_play.attached_summary(
                args, config, state, run_dir, "completed")
        marks = summary["space_person_marks"]
        self.assertEqual((marks["offered"], marks["ours"], marks["share"]), (1, 0, 50))
        self.assertEqual(marks["people"]["GREAT_PERSON_INDIVIDUAL_WERNHER_VON_BRAUN"]["gone"], 198)

    def test_attached_summary_carries_the_progress_marks_to_the_ladder_row(self):
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp) / "civvis-attach-progress"
            run_dir.mkdir()
            (run_dir / "events.jsonl").write_text("".join(
                json.dumps(row) + "\n" for row in [
                    {"kind": "seat", "local_player": 0},
                    {"kind": "state", "turn": 100, "frame": 0,
                     "public_stats": {"population": 40, "production": 70.0},
                     "science": 45.0, "cities_following_religion": 6,
                     "founded_religion": "RELIGION_BUDDHISM",
                     "cities": [{"original_owner": 1, "original_capital": True}],
                     "rivals": [{"player": 1, "religion": "RELIGION_BUDDHISM"}]},
                ]))
            args = SimpleNamespace(
                tag=run_dir.name, ruleset="RULESET_EXPANSION_2", game_mode=[],
                civvis_decides=True, civvis_victory="religious",
                civvis_without=[], civvis_with=[], move_fallback=True)
            config = {"Difficulty": "DIFFICULTY_DEITY",
                      "MapSize": "MAPSIZE_SMALL", "GameSpeed": "GAMESPEED_ONLINE",
                      "MapSeed": None, "MaxTurns": 250}
            state = {"turn": 100, "score": 300, "outcome": None,
                     "configured": True, "modes": [],
                     "ruleset": "RULESET_EXPANSION_2"}
            summary = civ6_play.attached_summary(
                args, config, state, run_dir, "completed")
        self.assertEqual(summary["economy_marks"]["100"]["population"], 40)
        self.assertEqual(summary["religion_marks"]["at"]["100"]["converted"], 1)
        self.assertEqual(summary["conquest_marks"]["at"]["100"]["capitals"], 1)

    def test_setup_timing_is_inert_until_the_clock_runs(self):
        calls = []
        timed = civ6_play._setup_timed("step", lambda x: calls.append(x) or x * 2)
        civ6_play.SETUP_CLOCK["t0"] = None
        with patch("builtins.print") as printed:
            self.assertEqual(timed(3), 6)
        printed.assert_not_called()
        with patch("builtins.print") as printed:
            civ6_play.setup_clock_start()
            self.assertEqual(timed(4), 8)
            civ6_play.setup_mark("configured", stop=True)
            civ6_play.setup_mark("after the stop")
        lines = [c.args[0] for c in printed.call_args_list]
        self.assertTrue(lines[0].startswith("[setup-time] start "))
        self.assertRegex(lines[1], r"^\[setup-time\] step \+\d+\.\d\ds took \d+\.\d\ds$")
        self.assertRegex(lines[2], r"^\[setup-time\] configured \+\d+\.\d\ds$")
        self.assertEqual(len(lines), 3)
        self.assertIsNone(civ6_play.SETUP_CLOCK["t0"])
        self.assertEqual(calls, [3, 4])

    def test_setup_timing_wraps_the_setup_steps_and_spans_launch_to_configured(self):
        for name in ("screenshot", "click_at", "focus_game", "_main_menu_point",
                     "_observed_label_point", "_setup_current_value"):
            self.assertEqual(getattr(civ6_play, name).__name__, name)
            self.assertTrue(hasattr(getattr(civ6_play, name), "__wrapped__"))
        source = Path(civ6_play.__file__).read_text(encoding="utf-8")
        self.assertIn("setup_clock_start()\n        game_process = launcher.launch(", source)
        self.assertIn('setup_mark("menu_reached")', source)
        self.assertIn('setup_mark("configured", stop=True)', source)
        self.assertLess(source.index('setup_mark("configured", stop=True)'),
                        source.index('"in a configured game; the agent holds the seat'))

    def test_write_attached_summary_indexes_the_run_after_writing_it(self):
        import civ6_ladder

        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp) / "civvis-attach-summary"
            run_dir.mkdir()
            (run_dir / "events.jsonl").write_text("\n")
            args = SimpleNamespace(
                tag=run_dir.name,
                ruleset="RULESET_EXPANSION_2",
                game_mode=[],
                civvis_decides=True,
                civvis_victory="science",
                civvis_without=[],
                civvis_with=[],
                move_fallback=True,
            )
            config = {
                "Difficulty": "DIFFICULTY_EMPEROR",
                "MapSize": "MAPSIZE_SMALL",
                "GameSpeed": "GAMESPEED_ONLINE",
                "MapSeed": None,
                "MaxTurns": 250,
            }
            state = {
                "turn": 100,
                "score": 300,
                "outcome": {"kind": "victory", "local_team": 0,
                            "team": 0, "victory": 0, "won": True},
                "seat": {"victory_types": [{"index": 0, "type": "score"}]},
                "configured": True,
                "modes": [],
                "ruleset": "RULESET_EXPANSION_2",
                "founds": [],
                "cities_at_60": None,
            }
            with patch.object(civ6_ladder, "record_summary") as record, \
                 patch.object(civ6_ladder, "publish_run") as publish:
                civ6_play.write_attached_summary(
                    args, config, state, run_dir, "completed")

            written = json.loads((run_dir / "summary.json").read_text())

        self.assertEqual(written["outcome"]["kind"], "victory")
        record.assert_called_once_with(run_dir / "summary.json")
        publish.assert_called_once_with(run_dir.name, run_dir.parent)

    def test_the_finished_run_publishes_in_a_detached_background_process(self):
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp) / "civvis-background-publish"
            run_dir.mkdir()
            with patch.object(civ6_play.subprocess, "Popen") as popen:
                civ6_play.publish_run_in_background(run_dir)
            command = popen.call_args.args[0]
            kwargs = popen.call_args.kwargs
            self.assertEqual(Path(command[1]).name, "civ6_ladder.py")
            self.assertEqual(command[2:], ["--runs", str(run_dir.parent),
                                           "publish-run", run_dir.name])
            # Its own session (no lane signal reaches it), no pipe back to us
            # (a caller reading our stdout must not wait for it), a log beside
            # the run.
            self.assertTrue(kwargs["start_new_session"])
            self.assertIs(kwargs["stdin"], civ6_play.subprocess.DEVNULL)
            self.assertIs(kwargs["stderr"], civ6_play.subprocess.STDOUT)
            self.assertTrue(kwargs["close_fds"])
            self.assertTrue((run_dir / "ledger-publish.log").is_file())
            with patch.object(civ6_play.subprocess, "Popen", side_effect=OSError("no fork")):
                self.assertIsNone(civ6_play.publish_run_in_background(run_dir))

    def test_main_publishes_in_the_background_and_still_records_in_process(self):
        source = Path(civ6_play.__file__).read_text(encoding="utf-8")
        tail = source[source.index('summary = with_diagnostic(summary, run_dir / "summary.json")\n'
                                   '    (run_dir / "summary.json").write_text('):]
        tail = tail[: tail.index("\ndef ")]
        self.assertIn("civ6_ladder.record_summary(run_dir / \"summary.json\")", tail)
        self.assertIn("publish_run_in_background(run_dir)", tail)
        self.assertNotIn("civ6_ladder.publish_run(", tail)

    def test_attached_summary_keeps_native_retirement_payload(self):
        args = SimpleNamespace(
            tag="civvis-attach-retirement",
            ruleset="RULESET_EXPANSION_2",
            game_mode=[],
            civvis_decides=True,
            civvis_victory="science",
            civvis_without=[],
            civvis_with=[],
            move_fallback=True,
        )
        config = {
            "Difficulty": "DIFFICULTY_EMPEROR",
            "MapSize": "MAPSIZE_SMALL",
            "GameSpeed": "GAMESPEED_ONLINE",
            "MapSeed": None,
            "MaxTurns": 250,
        }
        retirement = {"kind": "retired", "turn": 97, "reason": "operator"}
        summary = civ6_play.attached_summary(
            args, config,
            {"turn": 97, "score": 200, "outcome": retirement,
             "operator_retired": retirement, "operator_retire_event": retirement},
            Path("/tmp/civvis-attach-retirement"), "operator_retired")

        self.assertEqual(summary["operator_retire"], retirement)

    def test_attached_summary_records_the_deal_switches(self):
        # The live policy turns these on (`deploy/live-policy.txt`); the ledger
        # can only measure them if each run's summary says which it played.
        def summary_for(**switches):
            args = SimpleNamespace(
                tag="civvis-attach-deal-switches", ruleset="RULESET_EXPANSION_2",
                game_mode=[], civvis_decides=True, civvis_victory="science",
                civvis_without=[], civvis_with=[], move_fallback=True, **switches)
            config = {"Difficulty": "DIFFICULTY_DEITY", "MapSize": "MAPSIZE_SMALL",
                      "GameSpeed": "GAMESPEED_ONLINE", "MapSeed": None, "MaxTurns": 250}
            return civ6_play.attached_summary(
                args, config, {"turn": 10, "score": 20},
                Path("/tmp/civvis-attach-deal-switches"), "ended")["mod_arms"]

        on = summary_for(deal_ask_on_tick=True, deal_counter_refuse=True,
                         unanswered_proposal_withdraw=True)
        self.assertIs(on["DealAskOnTick"], True)
        self.assertIs(on["DealCounterRefuse"], True)
        self.assertIs(on["UnansweredProposalWithdraw"], True)
        off = summary_for()
        self.assertIs(off["DealAskOnTick"], False)
        self.assertIs(off["DealCounterRefuse"], False)

    def test_both_summaries_carry_the_deal_switches(self):
        # `attached_summary` and the launched game's own summary each build a
        # `mod_arms`; a switch recorded in only one goes missing from the other.
        source = Path(civ6_play.__file__).read_text(encoding="utf-8")
        for key in ('"DealAskOnTick": getattr(args, "deal_ask_on_tick", False)',
                    '"DealCounterRefuse": getattr(args, "deal_counter_refuse", False)'):
            self.assertEqual(source.count(key), 2, key)
        # And the mod's own `loaded` row, which every run's events carry.
        mod = (Path(civ6_play.__file__).resolve().parent / "civ6_control" / "mod"
               / "CivvisControlAgent.lua").read_text(encoding="utf-8")
        loaded = mod[mod.index('emit("loaded", {'):]
        loaded = loaded[:loaded.index("});")]
        self.assertIn("deal_ask_on_tick = cfg.DealAskOnTick == true", loaded)
        self.assertIn("deal_counter_refuse = cfg.DealCounterRefuse == true", loaded)


class TermTakesTheBrainWithIt(unittest.TestCase):
    """A TERMed harness must not leak the brain that blocks the next game.

    `civ6_play` cleans up through `atexit.register(stop_brain)`, and **atexit
    does not run on SIGTERM** — CPython's default disposition terminates the
    process outright. TERM is the ordinary way this harness is stopped (the
    supervisor's teardown sends it), so every such stop leaked a brain.

    That is not a tidy-up nicety: the climb's `busy()` counts any live
    `civ6_brain.py` as a running game, so the next attempt dies on "something
    already holds the game; refusing to stop an unowned run" while the lock file
    is empty and Civilization VI is down. Measured 2026-08-19 — an orphan sat
    for 29 minutes and failed every launch in that window.
    """

    SCRIPT = (
        "import atexit, os, signal, sys\n"
        "marker = sys.argv[1]\n"
        "atexit.register(lambda: open(marker, 'w').write('cleaned'))\n"
        "{handler}"
        "os.kill(os.getpid(), signal.SIGTERM)\n"
        "import time; time.sleep(5)\n"
    )

    def _run(self, handler: str) -> bool:
        """Did the atexit cleanup run before the process died to SIGTERM?"""
        import subprocess
        with tempfile.TemporaryDirectory() as tmp:
            marker = os.path.join(tmp, "marker")
            subprocess.run(
                [sys.executable, "-c", self.SCRIPT.format(handler=handler), marker],
                capture_output=True, timeout=30,
            )
            return os.path.exists(marker)

    def test_the_default_disposition_skips_atexit(self):
        """The bug, demonstrated: without a handler the cleanup never runs."""
        self.assertFalse(
            self._run(""),
            "if atexit ran on a default SIGTERM this fix would be unnecessary",
        )

    def test_raising_systemexit_from_the_handler_runs_atexit(self):
        """The fix: SystemExit returns to the normal shutdown path."""
        handler = ("signal.signal(signal.SIGTERM,\n"
                   "  lambda s, f: (_ for _ in ()).throw(SystemExit(128 + s)))\n")
        self.assertTrue(
            self._run(handler),
            "the handler must let atexit — and so stop_brain — run",
        )

    def test_term_also_runs_the_finally_that_stops_the_game_and_frees_the_lock(self):
        """The orphan and the stale lock are ONE bug, and this fix clears both.

        `main` is `try: return _play(args) finally: launcher.stop();
        gamelock.release()`. A default SIGTERM skips that `finally` as surely as
        it skips atexit, so a TERMed harness left Civilization VI advancing AND
        the game lock held AND a brain running. That pair is what blocked the
        16:46 and 19:00 starts on 2026-08-19: "another run holds the game" with
        nothing actually playing.

        SystemExit is an exception, so it unwinds through `finally` first and
        reaches atexit after — game stopped, lock released, brain stopped, in
        that order. (Raised by the sibling session running the same ladder.)
        """
        import subprocess
        script = (
            "import atexit, os, signal, sys\n"
            "d = sys.argv[1]\n"
            "signal.signal(signal.SIGTERM,\n"
            "  lambda s, f: (_ for _ in ()).throw(SystemExit(128 + s)))\n"
            "atexit.register(lambda: open(os.path.join(d, 'brain'), 'w').write('stopped'))\n"
            "try:\n"
            "    os.kill(os.getpid(), signal.SIGTERM)\n"
            "    import time; time.sleep(5)\n"
            "finally:\n"
            "    open(os.path.join(d, 'game'), 'w').write('stopped')\n"
            "    open(os.path.join(d, 'lock'), 'w').write('released')\n"
        )
        with tempfile.TemporaryDirectory() as tmp:
            subprocess.run([sys.executable, "-c", script, tmp],
                           capture_output=True, timeout=30)
            for name, what in (("game", "launcher.stop()"),
                               ("lock", "gamelock.release()"),
                               ("brain", "atexit stop_brain")):
                self.assertTrue(
                    os.path.exists(os.path.join(tmp, name)),
                    f"a TERMed harness must still reach {what}")

    def test_the_harness_installs_the_handler(self):
        source = (Path(__file__).resolve().parent / "civ6_play.py").read_text()
        self.assertIn("signal.signal(signal.SIGTERM", source,
                      "civ6_play must catch TERM so its brain is stopped")
        self.assertIn("atexit.register(stop_brain)", source,
                      "and the cleanup it returns to must still be registered")


class Civ6PlayTest(unittest.TestCase):
    def test_supervised_defaults_are_stock_and_aim_at_a_lane_that_lands(self) -> None:
        """The value itself is argued and pinned in `test_ops_ladder_objective.py`,
        which also holds the evidence trail for the lane. This asserts
        only that the supervised worker takes the chain's one default and stock
        weights, so a second copy cannot appear here."""
        self.assertEqual(civ6_play.DEFAULT_CIVVIS_VICTORY, "science")
        self.assertEqual(civ6_play.DEFAULT_CIVVIS_STRATEGY, "")

    def test_startup_ignores_auto_close_events_until_the_agent_is_loaded(self) -> None:
        self.assertFalse(civ6_play.startup_event_proves_game_started({
            "ctx": "autoclose", "kind": "autoclose_armed"
        }))
        self.assertTrue(civ6_play.startup_event_proves_game_started({
            "ctx": "agent", "kind": "loaded"
        }))
        self.assertTrue(civ6_play.startup_event_proves_game_started({
            "ctx": "agent", "kind": "seat"
        }))

    def test_only_a_live_board_can_end_a_missing_intro_probe(self) -> None:
        """The intro modal may coexist with the agent's early lifecycle events."""
        self.assertFalse(civ6_play.board_event_proves_intro_is_gone({
            "ctx": "agent", "kind": "loaded"
        }))
        self.assertFalse(civ6_play.board_event_proves_intro_is_gone({
            "ctx": "agent", "kind": "seat"
        }))
        self.assertTrue(civ6_play.board_event_proves_intro_is_gone({
            "ctx": "agent", "kind": "state", "turn": 1
        }))
        self.assertTrue(civ6_play.board_event_proves_intro_is_gone({
            "ctx": "agent", "kind": "turn", "turn": 1
        }))

    @staticmethod
    def _fake_clock():
        """A clock that only moves when the code under test sleeps.

        ⚠ Without this the tests are VACUOUS: with `time.sleep` stubbed to a
        no-op, real elapsed time is microseconds, so no deadline ever expires
        and a fixed-budget implementation passes every case identically.
        """
        now = {"t": 0.0}
        return now, (lambda: now["t"]), (lambda s: now.__setitem__("t", now["t"] + s))

    def _run_wait(self, polls, seconds, alive=True, still_loading=None):
        now, monotonic, sleep = self._fake_clock()
        script = iter(polls)
        tail = SimpleNamespace(poll=lambda: next(script, []))
        with mock.patch.object(civ6_play.time, "sleep", sleep), \
             mock.patch.object(civ6_play.time, "monotonic", monotonic), \
             mock.patch.object(civ6_play.env, "game_pids",
                               lambda: [1] if alive else []):
            return civ6_play.wait_for_agent_start(tail, lambda _e: None, seconds,
                                                  still_loading=still_loading)

    def test_a_loading_game_keeps_its_budget_while_the_mod_is_still_talking(self) -> None:
        """The regression from 2026-08-10: four starts died on a fixed deadline.

        The agent arrives only after a long map generation, but `autoclose`
        events keep arriving throughout it. A fixed budget expires mid-load and
        the caller then quits a game that was coming up fine. The wait loop
        sleeps 2 s a pass, so ten chattering passes is 20 s against a 6 s
        budget — impossible unless progress extends it.
        """
        polls = [[{"ctx": "autoclose", "kind": "autoclose_armed"}] for _ in range(10)]
        polls.append([{"ctx": "agent", "kind": "loaded"}])
        self.assertTrue(
            self._run_wait(polls, 6.0),
            "chatter while the game loads must extend the budget, not spend it",
        )

    def test_startup_drains_events_after_the_loaded_marker(self) -> None:
        """A single log read may contain the seat and first state as well."""
        seen = []
        polls = [[
            {"ctx": "agent", "kind": "loaded"},
            {"ctx": "agent", "kind": "seat"},
            {"ctx": "agent", "kind": "state", "turn": 1},
        ]]
        now, monotonic, sleep = self._fake_clock()
        script = iter(polls)
        tail = SimpleNamespace(poll=lambda: next(script, []))
        with mock.patch.object(civ6_play.time, "sleep", sleep), \
             mock.patch.object(civ6_play.time, "monotonic", monotonic), \
             mock.patch.object(civ6_play.env, "game_pids", return_value=[1]):
            self.assertTrue(
                civ6_play.wait_for_agent_start(tail, seen.append, seconds=6.0)
            )
        self.assertEqual([event["kind"] for event in seen],
                         ["loaded", "seat", "state"])

    def test_a_silent_game_still_gives_up(self) -> None:
        """Patience must not become a hang: real silence still ends the wait."""
        self.assertFalse(self._run_wait([[]] * 50, 6.0))

    def test_a_dead_game_is_not_waited_on(self) -> None:
        self.assertFalse(self._run_wait([[]] * 50, 600.0, alive=False))

    def test_endless_chatter_cannot_hang_the_harness(self) -> None:
        """The hard bound: a game that never seats an agent must still end."""
        polls = [[{"ctx": "autoclose", "kind": "autoclose_armed"}]] * 10000
        self.assertFalse(self._run_wait(polls, 6.0))

    def test_a_silently_loading_game_is_waited_out(self) -> None:
        """The case #1505 was written for and could never actually reach.

        A map being generated emits NOTHING -- the mod's in-game context has not
        loaded, so no event can extend the budget. Only the screen knows the
        difference, and it says the main menu is gone. The agent arrives on the
        16th pass, which is 30 s against a 6 s budget: unreachable unless the
        silent wait is extended on what the screen says.
        """
        polls = [[] for _ in range(15)]
        polls.append([{"ctx": "agent", "kind": "loaded"}])
        self.assertTrue(
            self._run_wait(polls, 6.0, still_loading=lambda: True),
            "a silent but visibly loading game must not be given up on",
        )

    def test_a_launch_that_missed_is_given_up_on_at_once(self) -> None:
        """The other half: silence plus a visible main menu is a dead click.

        Waiting cannot fix it, and every second spent here is one the retry does
        not get. The gate must return as soon as the first budget is spent, not
        run to the hard bound.
        """
        looks = []
        self.assertFalse(
            self._run_wait([[]] * 500, 6.0,
                           still_loading=lambda: looks.append(1) or False)
        )
        self.assertEqual(len(looks), 1,
                         "a game back at the main menu is asked about once")

    def test_the_screen_is_not_consulted_while_events_arrive(self) -> None:
        """Chatter is already proof of life; a screenshot per poll is waste."""
        looks = []
        polls = [[{"ctx": "autoclose", "kind": "autoclose_armed"}] for _ in range(10)]
        polls.append([{"ctx": "agent", "kind": "loaded"}])
        self.assertTrue(
            self._run_wait(polls, 6.0,
                           still_loading=lambda: looks.append(1) or True)
        )
        self.assertEqual(looks, [], "a talking game needs no screenshot")

    def test_a_loading_probe_cannot_defeat_the_hard_bound(self) -> None:
        """A screen stuck on neither the menu nor a game still has to end."""
        self.assertFalse(self._run_wait([[]] * 5000, 6.0,
                                        still_loading=lambda: True))

    def test_loading_patience_is_one_pool_for_the_whole_bootstrap(self) -> None:
        """Per-wait bounds alone do not bound a 16-attempt bootstrap.

        Six budgets per wait times sixteen attempts is over three hours in front
        of a screen that is neither a menu nor a game. The pool is what keeps
        the worst case to one extra bound however the attempts divide it, so a
        later attempt inherits what the earlier ones did not need.
        """
        run_dir = Path(tempfile.mkdtemp())
        patience = {"left": 3.0, "spent": 0.0}
        with mock.patch.object(civ6_play, "screenshot", lambda _p: None), \
             mock.patch.object(civ6_play, "_main_menu_visible", lambda _p, _b: False):
            first = civ6_play._loading_probe(run_dir, 1, patience, 1.0)
            self.assertEqual([first(), first(), first()], [True, True, True])
            self.assertFalse(first(), "the pool is spent, so stop vouching")
            # A later attempt shares the same exhausted pool.
            second = civ6_play._loading_probe(run_dir, 2, patience, 1.0)
            self.assertFalse(second(),
                             "a fresh attempt must not refill the pool")

    def test_a_stranded_create_game_page_ends_the_wait(self) -> None:
        """⚠⚠ A MISSED CLICK HAS A SECOND RESTING PLACE.

        `Start Game` failing to take does NOT return to Single Player -- it
        leaves the Create Game page up, which is neither the main menu nor a
        game. The menu read therefore says "not menu" and the caller waits out
        its entire budget on a screen that never changes on its own.

        Observed 2026-08-31 on run `civvis-20260831T025125Z`, the first
        science-lane attempt after the goal was set: every setup value selected
        and verified, then 480s of "silent, but the main menu is gone" while two
        desktop captures eight minutes apart both show Create Game with
        `Start Game` still sitting there unpressed. ~15 minutes and 207
        screenshots for nothing.
        """
        run_dir = Path(tempfile.mkdtemp())
        patience = {"left": 600.0, "spent": 0.0}
        bounds = (0, 0, 2880, 1864)
        with mock.patch.object(civ6_play, "screenshot", lambda _p: None), \
             mock.patch.object(civ6_play, "_main_menu_visible", lambda _p, _b: False), \
             mock.patch.object(civ6_play, "_observed_label_point",
                               lambda *a, **k: (100, 200)):
            probe = civ6_play._loading_probe(run_dir, 1, patience, 120.0,
                                             bounds)
            self.assertFalse(probe(), "Create Game up means the click died")
        self.assertEqual(patience["left"], 600.0,
                         "a stranded setup page costs nothing but the shot")

    def test_without_bounds_the_probe_keeps_its_old_behaviour(self) -> None:
        """The Create Game read is additive; an old call site still waits."""
        run_dir = Path(tempfile.mkdtemp())
        patience = {"left": 600.0, "spent": 0.0}
        with mock.patch.object(civ6_play, "screenshot", lambda _p: None), \
             mock.patch.object(civ6_play, "_main_menu_visible", lambda _p, _b: False), \
             mock.patch.object(civ6_play, "_observed_label_point",
                               lambda *a, **k: (100, 200)):
            probe = civ6_play._loading_probe(run_dir, 1, patience, 120.0)
            self.assertTrue(probe(), "no bounds, no Create Game read")

    def test_a_real_loading_screen_still_gets_its_patience(self) -> None:
        """The whole point is not to give up on a map that IS generating."""
        run_dir = Path(tempfile.mkdtemp())
        patience = {"left": 600.0, "spent": 0.0}
        bounds = (0, 0, 2880, 1864)
        with mock.patch.object(civ6_play, "screenshot", lambda _p: None), \
             mock.patch.object(civ6_play, "_main_menu_visible", lambda _p, _b: False), \
             mock.patch.object(civ6_play, "_observed_label_point",
                               lambda *a, **k: None):
            probe = civ6_play._loading_probe(run_dir, 1, patience, 120.0,
                                             bounds)
            self.assertTrue(probe(), "neither menu nor setup page: keep waiting")
        self.assertEqual(patience["left"], 480.0, "and it costs one grant")

    def test_a_visible_main_menu_ends_the_wait_without_spending_patience(self) -> None:
        """A dead click is cheap to diagnose and must stay cheap."""
        run_dir = Path(tempfile.mkdtemp())
        patience = {"left": 600.0, "spent": 0.0}
        with mock.patch.object(civ6_play, "screenshot", lambda _p: None), \
             mock.patch.object(civ6_play, "_main_menu_visible", lambda _p, _b: True):
            probe = civ6_play._loading_probe(run_dir, 1, patience, 120.0)
            self.assertFalse(probe())
        self.assertEqual(patience["left"], 600.0,
                         "seeing the menu costs nothing but the screenshot")

    def test_the_buffered_setup_batch_cannot_stand_in_for_a_live_game(self) -> None:
        """Exactly what the four dead starts looked like, and still look like.

        The mod's setup-screen chatter is still buffered when the gate opens, so
        its whole batch lands on the first poll -- at which point extending to
        `now + seconds` is the deadline the gate already had. That is why #1505's
        extension changed nothing for civvis-20260810T194817Z and ...T195339Z:
        22 `autoclose_armed`, zero `agent`, dead on the original budget. Only
        the screen can separate this from a map still generating.
        """
        batch = [{"ctx": "autoclose", "kind": "autoclose_armed"}] * 22
        agent = [{"ctx": "agent", "kind": "loaded"}]

        def script():
            return [batch] + [[] for _ in range(10)] + [agent]

        self.assertFalse(self._run_wait(script(), 6.0),
                         "a buffered setup batch is not proof of a live game")
        self.assertTrue(self._run_wait(script(), 6.0, still_loading=lambda: True),
                        "the same batch plus a vanished main menu is a live load")

    def test_leader_intro_requires_the_requested_leader(self) -> None:
        bounds = (864, 33, 864, 542)
        observations = [{
            "text": "TRAJAN", "x": 0.686, "y": 0.193,
            "width": 0.023, "height": 0.009,
        }]
        button = [{
            "text": "BEGIN GAME", "x": 0.70, "y": 0.41,
            "width": 0.08, "height": 0.02,
        }]
        with patch.object(civ6_play, "desktop_size", return_value=(1728, 1117)), \
             patch.object(civ6_play.macos_ocr, "recognize", return_value=observations), \
             patch.object(civ6_play, "_leader_ocr", return_value=[]) as crop, \
             patch.object(civ6_play, "_leader_intro_button_ocr", return_value=button):
            self.assertTrue(
                civ6_play._leader_intro_visible(
                    Path("leader-intro.png"), bounds, "LEADER_TRAJAN"
                )
            )
            crop.assert_not_called()
            self.assertFalse(
                civ6_play._leader_intro_visible(
                    Path("leader-intro.png"), bounds, "LEADER_JADWIGA"
                )
            )
            crop.assert_called_once()

    def test_leader_intro_keeps_the_crop_fallback_if_the_desktop_misses_the_name(self) -> None:
        bounds = (864, 33, 864, 542)
        name = [{"text": "TRAJAN", "x": 0.686, "y": 0.193,
                 "width": 0.023, "height": 0.009}]
        button = [{"text": "BEGIN GAME", "x": 0.70, "y": 0.41,
                   "width": 0.08, "height": 0.02}]
        shot = Path("leader-intro.png")
        with patch.object(civ6_play, "desktop_size", return_value=(1728, 1117)), \
             patch.object(civ6_play.macos_ocr, "recognize", return_value=[]), \
             patch.object(civ6_play, "_leader_ocr", return_value=name) as crop, \
             patch.object(civ6_play, "_leader_intro_button_ocr", return_value=button):
            self.assertTrue(civ6_play._leader_intro_visible(shot, bounds, "LEADER_TRAJAN"))
            crop.assert_called_once_with(shot, bounds, top=0.08, bottom=0.45)

    def test_leader_intro_rejects_the_create_game_start_button(self) -> None:
        bounds = (864, 33, 864, 542)
        observations = [{
            "text": "TRAJAN", "x": 0.824, "y": 0.144,
            "width": 0.02, "height": 0.011,
        }]
        button = [{
            "text": "START GAME", "x": 0.74, "y": 0.506,
            "width": 0.03, "height": 0.01,
        }]
        with patch.object(civ6_play, "desktop_size", return_value=(1728, 1117)), \
             patch.object(civ6_play.macos_ocr, "recognize", return_value=observations) as desktop, \
             patch.object(civ6_play, "_leader_ocr", return_value=[]) as crop, \
             patch.object(civ6_play, "_leader_intro_button_ocr", return_value=button):
            self.assertFalse(
                civ6_play._leader_intro_visible(
                    Path("create-game.png"), bounds, "LEADER_TRAJAN"
                )
            )
            desktop.assert_not_called()
            crop.assert_not_called()

    def test_leader_intro_click_uses_only_the_verified_card(self) -> None:
        bounds = (864, 33, 864, 542)
        with tempfile.TemporaryDirectory() as temporary, \
             patch.object(civ6_play, "screenshot") as screenshot, \
             patch.object(civ6_play, "_leader_intro_visible", return_value=True), \
             patch.object(civ6_play, "click_at") as click:
            self.assertTrue(
                civ6_play.advance_leader_intro(
                    bounds, "LEADER_TRAJAN", Path(temporary), 2
                )
            )

        screenshot.assert_called_once_with(Path(temporary) / "leader-intro-attempt2-0.png")
        click.assert_called_once_with(
            864 + int(864 * civ6_play.LEADER_INTRO_BEGIN[0]),
            33 + int(542 * civ6_play.LEADER_INTRO_BEGIN[1]),
        )

    def test_leader_intro_stops_probing_once_the_board_is_confirmed(self) -> None:
        """A map state is safe to trust only after the screen rejected the card."""
        bounds = (864, 33, 864, 542)
        ready = iter([False, True])
        with tempfile.TemporaryDirectory() as temporary, \
             patch.object(civ6_play, "screenshot") as screenshot, \
             patch.object(civ6_play, "_leader_intro_visible", return_value=False), \
             patch.object(civ6_play.time, "sleep") as sleep:
            self.assertFalse(
                civ6_play.advance_leader_intro(
                    bounds, "LEADER_TRAJAN", Path(temporary), 2,
                    retries=4, board_ready=lambda: next(ready),
                )
            )

        self.assertEqual(
            screenshot.call_args_list,
            [
                call(Path(temporary) / "leader-intro-attempt2-0.png"),
                call(Path(temporary) / "leader-intro-attempt2-1.png"),
            ],
        )
        sleep.assert_called_once_with(1.0)

    def test_late_verified_intro_is_clicked_and_retained_after_scratch_probes(self) -> None:
        bounds = (864, 33, 864, 542)
        names = []

        def capture(path):
            names.append(path.name)
            path.write_bytes(b"native capture")
            civ6_play.intro_probe_artifacts.button_crop(path).write_bytes(b"button crop")

        with tempfile.TemporaryDirectory() as temporary, \
             patch.object(civ6_play, "screenshot", side_effect=capture), \
             patch.object(civ6_play, "_leader_intro_visible",
                          side_effect=lambda path, *_: path.stem.endswith("-5")), \
             patch.object(civ6_play.time, "sleep"), \
             patch.object(civ6_play, "click_at") as click:
            root = Path(temporary)
            self.assertTrue(civ6_play.advance_leader_intro(
                bounds, "LEADER_TRAJAN", root, 1, retries=10))
            self.assertEqual(names, [f"leader-intro-attempt1-{i}.png" for i in range(6)])
            self.assertEqual({p.name for p in root.iterdir()}, {
                f"leader-intro-attempt1-{i}{suffix}" for i in (0, 1, 4, 5)
                for suffix in (".png", "-begin-game-crop.png")
            })
            click.assert_called_once_with(
                864 + int(864 * civ6_play.LEADER_INTRO_BEGIN[0]),
                33 + int(542 * civ6_play.LEADER_INTRO_BEGIN[1]),
            )

    def test_a_game_that_died_in_its_load_ends_the_probe_at_once(self) -> None:
        """Live 2026-11-05 003645Z: Civ VI segfaulted ~2 s after Start and the
        probe took 120 screenshots of the desktop (~4.3 min) before relaunching."""
        bounds = (864, 33, 864, 542)
        alive = iter([True, False])
        with tempfile.TemporaryDirectory() as temporary, \
             patch.object(civ6_play, "screenshot") as screenshot, \
             patch.object(civ6_play, "_leader_intro_visible", return_value=False), \
             patch.object(civ6_play.time, "sleep"), patch("sys.stdout"):
            self.assertFalse(civ6_play.advance_leader_intro(
                bounds, "LEADER_TRAJAN", Path(temporary), 1, retries=120,
                board_ready=lambda: False, alive=lambda: next(alive)))
        screenshot.assert_called_once()

    def test_both_live_probes_watch_the_game_process(self) -> None:
        source = Path(civ6_play.__file__).read_text(encoding="utf-8")
        self.assertEqual(source.count("alive=lambda: bool(env.game_pids()))"), 2)
        normal = source.split("intro_retries = max(8, min(120, int(verify_s)))")[1]
        self.assertLess(normal.index('if not env.game_pids():\n            print("the game exited while loading"'),
                        normal.index("if started(verify_s, still_loading="))

    def test_a_deferred_probe_takes_no_capture_when_the_board_arrives(self) -> None:
        """G102: a 22.6 s capture ran inside a 28 s load, and the agent had
        already dismissed the load screen (0 card clicks in 92 logs)."""
        bounds = (864, 33, 864, 542)
        ready = iter([False, False, True])
        with tempfile.TemporaryDirectory() as temporary, \
             patch.object(civ6_play, "screenshot") as screenshot, \
             patch.object(civ6_play, "_leader_intro_visible", return_value=False), \
             patch.object(civ6_play.time, "sleep"):
            self.assertFalse(civ6_play.advance_leader_intro(
                bounds, "LEADER_TRAJAN", Path(temporary), 1, retries=4,
                board_ready=lambda: next(ready), defer_s=45.0))
        screenshot.assert_not_called()

    def test_a_deferred_probe_still_probes_when_no_board_arrives(self) -> None:
        """The safety net for an agent that never loaded."""
        bounds = (864, 33, 864, 542)
        clock = [100.0]

        def fake_sleep(seconds):
            clock[0] += seconds

        with tempfile.TemporaryDirectory() as temporary, \
             patch.object(civ6_play, "screenshot") as screenshot, \
             patch.object(civ6_play, "_leader_intro_visible", return_value=True), \
             patch.object(civ6_play, "click_at") as click, \
             patch.object(civ6_play.time, "monotonic", side_effect=lambda: clock[0]), \
             patch.object(civ6_play.time, "sleep", side_effect=fake_sleep):
            self.assertTrue(civ6_play.advance_leader_intro(
                bounds, "LEADER_TRAJAN", Path(temporary), 1, retries=2,
                poll_s=2.0, board_ready=lambda: False, defer_s=10.0))
        self.assertGreaterEqual(clock[0], 110.0, "the deferral was waited out")
        screenshot.assert_called_once()
        click.assert_called_once()

    def test_a_game_that_exits_during_the_deferral_does_not_wait_for_the_deadline(self) -> None:
        bounds = (864, 33, 864, 542)
        clock = [100.0]
        checked = []

        def fake_sleep(seconds):
            clock[0] += seconds

        def alive():
            checked.append(clock[0])
            return clock[0] < 101.0

        with tempfile.TemporaryDirectory() as temporary, \
             patch.object(civ6_play, "screenshot") as screenshot, \
             patch.object(civ6_play, "click_at") as click, \
             patch.object(civ6_play.time, "monotonic", side_effect=lambda: clock[0]), \
             patch.object(civ6_play.time, "sleep", side_effect=fake_sleep), patch("sys.stdout"):
            self.assertFalse(civ6_play.advance_leader_intro(
                bounds, "LEADER_TRAJAN", Path(temporary), 1, retries=4,
                poll_s=1.0, board_ready=lambda: False, defer_s=45.0, alive=alive))
        self.assertEqual(checked, [100.0, 101.0])
        self.assertEqual(clock[0], 101.0)
        screenshot.assert_not_called()
        click.assert_not_called()

    def test_the_leader_intro_defer_arm_is_45_seconds_and_off_by_default(self) -> None:
        import tempfile as _tempfile
        with _tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "live-mod-arms.txt"
            path.write_text("leader-intro-defer\n", encoding="utf-8")
            args = SimpleNamespace(leader_intro_defer=0.0)
            self.assertEqual(civ6_play.apply_tree_mod_arms(args, path), ["leader-intro-defer"])
            self.assertEqual(args.leader_intro_defer, 45.0)
        source = Path(civ6_play.__file__).read_text(encoding="utf-8")
        self.assertIn('defer_s=float(getattr(args, "leader_intro_defer", 0.0) or 0.0),', source)
        self.assertIn('ap.add_argument("--leader-intro-defer", dest="leader_intro_defer", type=float,\n'
                      '                    default=0.0,', source)

    def test_the_first_board_is_relayed_while_a_capture_is_still_running(self) -> None:
        """G73: the board waited 11.2 s behind two failed captures."""
        import threading as _threading
        bounds = (864, 33, 864, 542)
        calls, active, overlap = [], [0], [False]
        guard = _threading.Lock()
        capture = {}

        def board_ready():
            with guard:
                active[0] += 1
                if active[0] > 1:
                    overlap[0] = True
            calls.append(time.monotonic())
            time.sleep(0.002)
            with guard:
                active[0] -= 1
            return True

        def slow_screenshot(path, **_kw):
            capture["start"] = time.monotonic()
            time.sleep(0.3)
            capture["end"] = time.monotonic()

        with tempfile.TemporaryDirectory() as temporary, \
             patch.object(civ6_play, "screenshot", side_effect=slow_screenshot), \
             patch.object(civ6_play, "_leader_intro_visible", return_value=False):
            started = time.monotonic()
            self.assertFalse(civ6_play.advance_leader_intro(
                bounds, "LEADER_TRAJAN", Path(temporary), 1, retries=3,
                poll_s=0.01, board_ready=board_ready, relay_s=0.02))
        during = [t for t in calls if capture["start"] <= t <= capture["end"]]
        self.assertTrue(during, "the log was drained while the capture ran")
        self.assertLess(calls[0] - started, 0.1, "the board is relayed at once")
        self.assertFalse(overlap[0], "the log is never drained by two threads at once")
        after = len(calls)
        time.sleep(0.1)
        self.assertEqual(len(calls), after, "the relay stops with the probe")

    def test_the_relay_does_not_end_the_probe_before_the_screen_is_read(self) -> None:
        bounds = (864, 33, 864, 542)
        order = []
        with tempfile.TemporaryDirectory() as temporary, \
             patch.object(civ6_play, "screenshot",
                          side_effect=lambda path, **_kw: (time.sleep(0.05), order.append("shot"))), \
             patch.object(civ6_play, "_leader_intro_visible",
                          side_effect=lambda *a: (order.append("proof"), True)[1]), \
             patch.object(civ6_play, "click_at") as click:
            self.assertTrue(civ6_play.advance_leader_intro(
                bounds, "LEADER_TRAJAN", Path(temporary), 1, retries=3,
                poll_s=0.01, board_ready=lambda: True, relay_s=0.01))
        click.assert_called_once()
        self.assertEqual(order[:2], ["shot", "proof"],
                         "a visible card is still clicked even with the board relayed")

    def test_live_run_holds_macos_awake_for_its_process_lifetime(self) -> None:
        with patch.object(civ6_play.sys, "platform", "darwin"), \
             patch.object(civ6_play.os, "getpid", return_value=4321), \
             patch.object(civ6_play.subprocess, "Popen") as popen:
            self.assertTrue(civ6_play.hold_macos_awake())

        popen.assert_called_once_with(
            ["/usr/bin/caffeinate", "-dims", "-w", "4321"],
            stdin=civ6_play.subprocess.DEVNULL,
            stdout=civ6_play.subprocess.DEVNULL,
            stderr=civ6_play.subprocess.DEVNULL,
            close_fds=True,
        )

    def test_play_waits_for_unlock_then_launches(self) -> None:
        cleanup_order = []
        with patch.object(civ6_play.launcher, "launch_blocker", return_value=None), \
             patch.object(civ6_play.vision, "available", return_value=True), \
             patch.object(civ6_play, "hold_macos_awake") as hold_awake, \
             patch.object(civ6_play, "screen_locked",
                          side_effect=[True, True, False]), \
             patch.object(civ6_play, "wait_for_safe_screen_capture") as wait_capture, \
             patch.object(civ6_play.time, "sleep") as sleep, \
             patch.object(civ6_play.gamelock, "acquire", return_value=True) as acquire, \
             patch.object(civ6_play.gamelock, "release") as release, \
             patch.object(civ6_play.launcher, "stop") as stop, \
             patch.object(civ6_play, "_uninstall_owned_mod") as uninstall, \
             patch.object(civ6_play, "_play", return_value=0) as run:
            stop.side_effect = lambda: cleanup_order.append("stop")
            uninstall.side_effect = lambda *_: cleanup_order.append("uninstall")
            release.side_effect = lambda: cleanup_order.append("release")
            result = civ6_play.play(args(tag="unlock-test", lock_wait=0.0))

        self.assertEqual(result, 0)
        hold_awake.assert_called_once_with()
        # Capture readiness is checked by _play after Civ VI reaches its menu,
        # so stale-stream recovery has a verified game target. Direct launch
        # and the log-backed startup wait do not need a screen frame.
        wait_capture.assert_not_called()
        sleep.assert_called_once_with(2.0)
        acquire.assert_called_once_with(
            "unlock-test", wait_s=0.0, require_verification_intent=True)
        run.assert_called_once()
        stop.assert_called_once()
        uninstall.assert_called_once_with("unlock-test", False)
        release.assert_called_once()
        self.assertEqual(cleanup_order, ["stop", "uninstall", "release"])

    def test_exit_cleanup_never_uninstalls_a_successor_control_mod(self) -> None:
        with patch.object(civ6_play.modinstall, "installed_config",
                          return_value={"RunTag": "new-game"}) as installed, \
             patch.object(civ6_play.modinstall, "uninstall") as uninstall:
            civ6_play._uninstall_owned_mod("old-game")
            installed.assert_called_once_with()
            uninstall.assert_not_called()

        with patch.object(civ6_play.modinstall, "installed_config",
                          return_value={"RunTag": "own-game"}), \
             patch.object(civ6_play.modinstall, "uninstall",
                          return_value=True) as uninstall:
            civ6_play._uninstall_owned_mod("own-game")
            uninstall.assert_called_once_with()

    def test_no_desktop_blocks_before_taking_ownership_of_civ(self) -> None:
        error = io.StringIO()
        with patch.object(civ6_play.vision, "available", return_value=True), \
             patch.object(civ6_play.launcher, "launch_blocker", return_value="no desktop"), \
             patch.object(civ6_play, "hold_macos_awake"), \
             patch.object(civ6_play, "wait_for_unlocked_session"), \
             patch.object(civ6_play.gamelock, "operator_halt_description", return_value=None), \
             patch.object(civ6_play.gamelock, "acquire", return_value=False) as acquire, \
             patch.object(civ6_play.gamelock, "foreign_run", return_value="other"), \
             patch.object(civ6_play, "_play") as play, \
             patch.object(civ6_play.launcher, "stop") as stop, \
             patch.object(civ6_play.sys, "stderr", error):
            code = civ6_play.play(args(tag="no-desktop", lock_wait=0.0))
        self.assertEqual(code, 6)
        self.assertIn("game start blocked: no desktop", error.getvalue())
        acquire.assert_not_called()
        play.assert_not_called()
        stop.assert_not_called()

    def test_play_reports_an_explicit_operator_halt_instead_of_free_lock(self) -> None:
        halt = ("the game is explicitly halted since 2026-08-31T23:16:59Z "
                "(reason: protected run); run gamelock.py --resume before "
                "starting another game")
        error = io.StringIO()
        with patch.object(civ6_play.vision, "available", return_value=True), \
             patch.object(civ6_play, "hold_macos_awake"), \
             patch.object(civ6_play, "wait_for_unlocked_session"), \
             patch.object(civ6_play, "wait_for_safe_screen_capture"), \
             patch.object(civ6_play.launcher, "launch_blocker", return_value=None), \
             patch.object(civ6_play.gamelock, "acquire", return_value=False), \
             patch.object(civ6_play.gamelock, "operator_halt_description",
                          return_value=halt), \
             patch.object(civ6_play.gamelock, "foreign_run") as foreign, \
             patch.object(civ6_play.gamelock, "describe") as describe, \
             patch.object(civ6_play.sys, "stderr", error):
            result = civ6_play.play(args(tag="halt-test", lock_wait=0.0))

        self.assertEqual(result, 6)
        self.assertIn(f"game start blocked: {halt}", error.getvalue())
        self.assertNotIn("another run holds the game: free", error.getvalue())
        foreign.assert_not_called()
        describe.assert_not_called()

    def test_world_congress_fallback_clicks_the_shipped_close_control(self) -> None:
        with patch.object(civ6_play, "focus_game") as focus, \
             patch.object(civ6_play, "game_window", return_value=(756, 33, 756, 480)), \
             patch.object(civ6_play, "click_at") as click:
            dismissed = civ6_play.dismiss_world_congress_between_turns()

        self.assertTrue(dismissed)
        focus.assert_called_once_with(civ6_play.GAME_SIDE, civ6_play.GAME_FRACTION)
        click.assert_called_once_with(1506, 66)

    def test_civvis_decision_mode_always_enables_state_export(self) -> None:
        self.assertTrue(civ6_play.state_export_enabled(
            SimpleNamespace(export_state=False, civvis_decides=False, action_transitions=True)
        ))
        self.assertTrue(civ6_play.state_export_enabled(
            SimpleNamespace(export_state=False, civvis_decides=True)
        ))
        self.assertTrue(civ6_play.state_export_enabled(
            SimpleNamespace(export_state=True, civvis_decides=False)
        ))
        self.assertFalse(civ6_play.state_export_enabled(
            SimpleNamespace(export_state=False, civvis_decides=False)
        ))

    def test_live_launcher_rejects_plan_forced_wars(self) -> None:
        error = io.StringIO()
        with patch.object(civ6_play.sys, "stderr", error):
            result = civ6_play.main(["--status", "--civvis-war-from-plan"])

        self.assertEqual(result, 2)
        self.assertIn("bypasses CIVVIS's war decision", error.getvalue())

    def test_live_launcher_honors_selected_leader_and_defaults_to_rome(self) -> None:
        for flags, expected in (([], civ6_play.ROMAN_LEADER),
                                (["--leader", "LEADER_PERICLES"], "LEADER_PERICLES")):
            with self.subTest(flags=flags), patch.object(civ6_play, "play", return_value=0) as play:
                result = civ6_play.main(["--tag", "leader-policy"] + flags)
                self.assertEqual(result, 0)
                self.assertEqual(play.call_args.args[0].leader, expected)

    def test_setup_does_not_start_when_a_required_dropdown_is_unverified(self) -> None:
        with tempfile.TemporaryDirectory() as temporary, \
             patch.object(civ6_play, "set_dropdown", return_value=False) as setter, \
             patch.object(civ6_play, "select_requested_leader") as leader, \
             patch.object(civ6_play, "screenshot") as screenshot, \
             patch.object(civ6_play, "click_at") as click:
            started = civ6_play.configure_and_start((100, 33, 756, 480), args(), Path(temporary))

        self.assertFalse(started)
        setter.assert_called_once_with(
            (100, 33, 756, 480), "difficulty", "DIFFICULTY_SETTLER", Path(temporary),
            panel=None, panel_out=mock.ANY,
        )
        screenshot.assert_not_called()
        leader.assert_not_called()
        click.assert_not_called()

    def test_setup_starts_only_after_every_required_dropdown_succeeds(self) -> None:
        with tempfile.TemporaryDirectory() as temporary, \
             patch.object(civ6_play, "set_dropdown", return_value=True) as setter, \
             patch.object(civ6_play, "select_requested_map", return_value=True) as mapper, \
             patch.object(civ6_play, "select_requested_leader", return_value=True) as leader, \
             patch.object(civ6_play, "clear_game_modes", return_value=True), \
             patch.object(civ6_play, "screenshot") as screenshot, \
             patch.object(civ6_play, "_observed_label_point",
                          return_value=(321, 432)) as observed, \
             patch.object(civ6_play, "focus_game") as focus, \
             patch.object(civ6_play, "click_at") as click:
            started = civ6_play.configure_and_start((100, 33, 756, 480), args(), Path(temporary))

        self.assertTrue(started)
        # Every row is handed the capture the previous row proved on (the mocks
        # prove on nothing, so it stays None) and the same dict to prove into.
        self.assertEqual(
            setter.call_args_list,
            [
                call((100, 33, 756, 480), "difficulty", "DIFFICULTY_SETTLER", Path(temporary),
                     panel=None, panel_out=mock.ANY),
                call((100, 33, 756, 480), "map_size", "MAPSIZE_SMALL", Path(temporary),
                     panel=None, panel_out=mock.ANY),
                call((100, 33, 756, 480), "speed", "GAMESPEED_ONLINE", Path(temporary),
                     panel=None, panel_out=mock.ANY),
            ],
        )
        # The map is a required row too, but it is NOT a dropdown: it opens the
        # SELECT MAP browser, so it goes through its own driver.
        mapper.assert_called_once_with(
            (100, 33, 756, 480), "Continents.lua", Path(temporary),
            panel=None, panel_out=mock.ANY)
        shared = setter.call_args_list[0].kwargs["panel_out"]
        self.assertTrue(all(c.kwargs["panel_out"] is shared for c in setter.call_args_list))
        leader.assert_called_once_with(
            (100, 33, 756, 480), "LEADER_TRAJAN", Path(temporary),
            panel=None, panel_out=shared, hint_dir=Path(temporary).parent,
        )
        screenshot.assert_called_once_with(Path(temporary) / "setup.png")
        observed.assert_called_once_with(
            Path(temporary) / "setup.png", "Start Game", (100, 33, 756, 480),
            strip=civ6_play.START_GAME_STRIP,
        )
        focus.assert_called_once_with(civ6_play.GAME_SIDE, civ6_play.GAME_FRACTION)
        click.assert_called_once_with(321, 432)

    def test_setup_refuses_to_start_without_a_visible_start_game_control(self) -> None:
        with tempfile.TemporaryDirectory() as temporary, \
             patch.object(civ6_play, "set_dropdown", return_value=True), \
             patch.object(civ6_play, "select_requested_map", return_value=True), \
             patch.object(civ6_play, "select_requested_leader", return_value=True), \
             patch.object(civ6_play, "clear_game_modes", return_value=True), \
             patch.object(civ6_play, "screenshot") as screenshot, \
             patch.object(civ6_play, "_observed_label_point", return_value=None), \
             patch.object(civ6_play, "focus_game") as focus, \
             patch.object(civ6_play, "click_at") as click:
            started = civ6_play.configure_and_start(
                (100, 33, 756, 480), args(), Path(temporary)
            )

        self.assertFalse(started)
        screenshot.assert_called_once_with(Path(temporary) / "setup.png")
        focus.assert_not_called()
        click.assert_not_called()

    def test_setup_reuses_last_verified_frame_when_final_capture_is_unreadable(self) -> None:
        """A transient ScreenCaptureKit miss must not discard a verified setup."""
        with tempfile.TemporaryDirectory() as temporary:
            fallback = Path(temporary) / "leader-selected.png"
            fallback.write_bytes(b"verified setup frame")

            def select_leader(*_args, panel_out=None, **_kwargs):
                panel_out["shot"] = fallback
                return True

            with patch.object(civ6_play, "set_dropdown", return_value=True), \
                 patch.object(civ6_play, "select_requested_map", return_value=True), \
                 patch.object(civ6_play, "select_requested_leader",
                              side_effect=select_leader), \
                 patch.object(civ6_play, "clear_game_modes", return_value=True), \
                 patch.object(civ6_play, "screenshot", return_value=False), \
                 patch.object(civ6_play, "_observed_label_point",
                              side_effect=[(321, 432)]), \
                 patch.object(civ6_play, "focus_game") as focus, \
                 patch.object(civ6_play, "click_at") as click:
                started = civ6_play.configure_and_start(
                    (100, 33, 756, 480), args(), Path(temporary)
                )

            setup = Path(temporary) / "setup.png"
            self.assertTrue(started)
            self.assertEqual(setup.read_bytes(), fallback.read_bytes())
            focus.assert_called_once_with(civ6_play.GAME_SIDE, civ6_play.GAME_FRACTION)
            click.assert_called_once_with(321, 432)

    def test_setup_refuses_to_start_when_requested_leader_is_unverified(self) -> None:
        with tempfile.TemporaryDirectory() as temporary, \
             patch.object(civ6_play, "set_dropdown", return_value=True), \
             patch.object(civ6_play, "select_requested_map", return_value=True), \
             patch.object(civ6_play, "select_requested_leader", return_value=False), \
             patch.object(civ6_play, "screenshot") as screenshot, \
             patch.object(civ6_play, "click_at") as click:
            started = civ6_play.configure_and_start(
                (100, 33, 756, 480), args(), Path(temporary)
            )

        self.assertFalse(started)
        screenshot.assert_not_called()
        click.assert_not_called()

    def test_roster_resolves_requested_leader_to_rendered_name(self) -> None:
        self.assertEqual(civ6_play.leader_display_name("LEADER_JADWIGA"), "Jadwiga")
        self.assertEqual(civ6_play.leader_display_name("LEADER_JAYAVARMAN"),
                         "Jayavarman VII")
        self.assertEqual(civ6_play.leader_display_name("LEADER_PETER_GREAT"), "Peter")
        # With the persona packs installed the base leader's own row is
        # replaced, so the plain names are on no picker row; the whole table
        # is pinned in `test_civ6_play_leader_picker.py`.
        self.assertEqual(civ6_play.leader_display_name("LEADER_T_ROOSEVELT"),
                         "Teddy Roosevelt (Bull Moose)")
        self.assertEqual(civ6_play.leader_display_name("LEADER_QIN"),
                         "Qin (Mandate of Heaven)")

    @needs_pillow
    def test_leader_picker_scans_past_the_old_harald_cutoff(self) -> None:
        bounds = (756, 33, 756, 480)
        row = {"text": "Jadwiga", "x": 0.73, "y": 0.29,
               "width": 0.04, "height": 0.02}
        selected = {"text": "Jadwiga", "x": 0.73, "y": 0.155,
                    "width": 0.04, "height": 0.02}
        observations = [[] for _ in range(15)] + [[row], [selected]]

        with tempfile.TemporaryDirectory() as temporary, \
             patch.object(civ6_play, "screenshot",
                          side_effect=lambda p: Path(p).write_bytes(b"x") or True), \
             patch.object(civ6_play, "_leader_picker_open", return_value=True), \
             patch.object(
                 civ6_play, "_setup_current_leader",
                 return_value=("Random Leader", (1134, 140)),
             ), \
             patch.object(civ6_play, "desktop_size", return_value=(1512, 982)), \
             patch.object(civ6_play.macos_ocr, "recognize", side_effect=observations), \
             patch.object(civ6_play.macos_input, "move"), \
             patch.object(civ6_play.macos_input, "scroll") as scroll, \
             patch.object(civ6_play, "click_at") as click, \
             patch.object(civ6_play.time, "sleep"):
            found = civ6_play.select_requested_leader(
                bounds, "LEADER_JADWIGA", Path(temporary)
            )

        self.assertTrue(found)
        self.assertEqual(scroll.call_count, 16)
        self.assertEqual(scroll.call_args_list[0], call(civ6_play.LEADER_SCROLL_RESET))
        self.assertTrue(all(
            invocation == call(civ6_play.LEADER_SCROLL_AMOUNT)
            for invocation in scroll.call_args_list[1:]
        ))
        self.assertEqual(click.call_count, 2)

    @needs_pillow
    def test_leader_picker_retries_an_unreadable_open_frame(self) -> None:
        """A recording-time capture miss is not evidence that the list stayed closed."""
        bounds = (756, 33, 756, 480)
        row = {"text": "Jadwiga", "x": 0.73, "y": 0.29,
               "width": 0.04, "height": 0.02}
        selected = {"text": "Jadwiga", "x": 0.73, "y": 0.155,
                    "width": 0.04, "height": 0.02}
        captures = iter([True, False, True, True, True, True])

        def screenshot(path: Path) -> bool:
            captured = next(captures)
            if captured:
                path.write_bytes(b"x")
            return captured

        with tempfile.TemporaryDirectory() as temporary, \
             patch.object(civ6_play, "screenshot", side_effect=screenshot) as shot, \
             patch.object(civ6_play, "_leader_picker_open",
                          side_effect=[False, True]) as picker_open, \
             patch.object(civ6_play, "_setup_current_leader",
                          return_value=("Random Leader", (1134, 140))), \
             patch.object(civ6_play, "desktop_size", return_value=(1512, 982)), \
             patch.object(civ6_play, "_leader_ocr", side_effect=[[row], [selected]]), \
             patch.object(civ6_play.macos_input, "move"), \
             patch.object(civ6_play.macos_input, "scroll"), \
             patch.object(civ6_play, "click_at") as click, \
             patch.object(civ6_play.time, "sleep"):
            found = civ6_play.select_requested_leader(
                bounds, "LEADER_JADWIGA", Path(temporary)
            )

        self.assertTrue(found)
        self.assertEqual(picker_open.call_count, 2)
        self.assertEqual(shot.call_count, 6)
        # Two verified field clicks bracket the missing frame; only then does
        # the selector click the OCR-confirmed Jadwiga row.
        self.assertEqual(click.call_count, 3)

    def test_leader_picker_open_requires_separate_visible_roster_rows(self) -> None:
        bounds = (0, 33, 864, 542)
        closed = {"text": "Genghis Khan", "x": .233, "y": .1779, "width": .025, "height": .007}
        lower = {**closed, "text": "Alexander", "y": .227}
        cases = (([closed], False), ([{**closed, "text": "Random Leader"}], False),
                 ([closed, {**lower, "text": "Genghis Khan"}], False),
                 ([closed, {**lower, "y": .178}], False),
                 ([closed, {**lower, "x": .733}], False),
                 ([closed, lower], True), ([{**closed, "text": "Random Leader"}, lower], True))
        for observations, accepted in cases:
            with self.subTest(observations=observations), \
                 patch.object(civ6_play, "desktop_size", return_value=(1728, 1117)), \
                 patch.object(civ6_play, "_leader_ocr", return_value=observations):
                self.assertEqual(civ6_play._leader_picker_open(Path("picker.png"), bounds), accepted)

    def test_a_retried_closed_selection_is_not_scrolled_as_an_open_picker(self) -> None:
        bounds = (0, 33, 864, 542)
        closed = {"text": "Genghis Khan", "x": .233, "y": .1779, "width": .025, "height": .007}
        with tempfile.TemporaryDirectory() as temporary, \
             patch.object(civ6_play, "desktop_size", return_value=(1728, 1117)), \
             patch.object(civ6_play, "screenshot", return_value=True), \
             patch.object(civ6_play, "_leader_ocr", return_value=[closed]), \
             patch.object(civ6_play, "_setup_current_leader", side_effect=[None, ("Genghis Khan", (423, 201))]), \
             patch.object(civ6_play, "click_at") as click, \
             patch.object(civ6_play.macos_input, "move"), \
             patch.object(civ6_play.macos_input, "scroll") as scroll, \
             patch.object(civ6_play.time, "sleep"):
            self.assertTrue(civ6_play.select_requested_leader(bounds, "LEADER_GENGHIS_KHAN", Path(temporary)))
        click.assert_not_called()
        scroll.assert_not_called()

    def test_exact_narrow_field_recovers_after_noisy_general_ocr(self) -> None:
        bounds = (0, 33, 864, 542)
        for expected, text in (("Genghis Khan", "Genghis Khan"), ("Simón Bolívar", "Slmon Bolivar"),
                               ("Ambiorix", "Ambiorlx"), ("Gilgamesh", "Gllgamesh"),
                               ("Matthias Corvinus", "Matthias Corvlnus"),
                               ("Suleiman (Kanuni)", "Sulelman (Kanuni)"), ("Tomyris", "Tomyrls")):
            with self.subTest(expected=expected), \
                 patch.object(civ6_play, "desktop_size", return_value=(1728, 1117)), \
                 patch.object(civ6_play, "recognize_once", return_value=[]), \
                 patch.object(civ6_play, "_menu_crop_ocr", return_value=[]), \
                 patch.object(civ6_play, "_leader_ocr") as narrow:
                selected = {"text": text, "x": .233, "y": .1779, "width": .025, "height": .007}
                narrow.return_value = [selected]
                result = civ6_play._setup_current_leader(Path("picker.png"), bounds, expected)
                self.assertIsNotNone(result)
                self.assertEqual(result[0], expected)
                narrow.return_value = [{**selected, "y": .31}]
                self.assertIsNone(civ6_play._setup_current_leader(Path("picker.png"), bounds, expected))

    def test_omitted_ambiorix_gets_a_distinct_selected_field_crop(self) -> None:
        bounds = (0, 33, 864, 542)
        shot = Path("picker.png")
        ambiguous = {"text": "Ambiorlx", "x": .233, "y": .1779, "width": .025, "height": .007}
        for candidate, found in ((ambiguous, True), ({**ambiguous, "y": .31}, False),
                                 ({**ambiguous, "text": "Amanitore"}, False)):
            with self.subTest(candidate=candidate), \
                 patch.object(civ6_play, "desktop_size", return_value=(1728, 1117)), \
                 patch.object(civ6_play, "recognize_once", return_value=[]), \
                 patch.object(civ6_play, "_leader_ocr", return_value=[]), \
                 patch.object(civ6_play, "_menu_crop_ocr", side_effect=[[], [candidate]]) as menu:
                value = civ6_play._setup_current_leader(shot, bounds, "Ambiorix")
                self.assertEqual(value and value[0], "Ambiorix" if found else None)
                self.assertEqual(menu.call_count, 2)
                self.assertEqual(menu.call_args.kwargs, {
                    "strip": (0.40, 0.20, 0.62, 0.36), "tag": "leader-selected-field",
                })

    def test_suleiman_cpu_alias_cannot_stand_in_for_a_different_persona(self) -> None:
        bounds = (0, 33, 864, 542)
        selected = {"text": "Sulelman (Kanuni)", "x": .233, "y": .1779, "width": .025, "height": .007}
        with patch.object(civ6_play, "desktop_size", return_value=(1728, 1117)):
            self.assertIsNotNone(civ6_play._leader_observation(
                [selected], "Suleiman (Kanuni)", bounds, selected=True))
            for wrong in ("Suleiman", "Suleiman (Muhteşem)"):
                self.assertIsNone(civ6_play._leader_observation([selected], wrong, bounds, selected=True))

    def test_setup_leader_readback_uses_the_rendered_random_leader_row(self) -> None:
        observation = {
            "text": "Random Leader", "x": 0.74, "y": 0.14,
            "width": 0.02, "height": 0.01,
        }
        bounds = (756, 33, 756, 480)
        with patch.object(civ6_play, "desktop_size", return_value=(1512, 982)), \
             patch.object(civ6_play.macos_ocr, "recognize", return_value=[]), \
             patch.object(civ6_play, "_menu_crop_ocr", return_value=[observation]):
            current = civ6_play._setup_current_leader(Path("setup.png"), bounds)

        self.assertEqual(current, ("Random Leader", (1134, 142)))

    def test_selected_leader_readback_accepts_half_height_layout(self) -> None:
        """The lower half-height field still proves Trajan was selected."""
        bounds = (864, 33, 864, 542)
        observation = {
            "text": "Trajan", "x": 0.733, "y": 0.1779,
            "width": 0.011, "height": 0.0057,
        }
        with patch.object(civ6_play, "desktop_size", return_value=(1728, 1117)):
            self.assertIsNotNone(civ6_play._leader_observation(
                [observation], "Trajan", bounds, selected=True
            ))

    def test_setup_leader_readback_uses_surrounding_headings_at_full_height(self) -> None:
        """A full-height window centres the leader row below its old fallback band."""
        observations = [
            {
                "text": "CHOOSE CIVILIZATION", "x": 0.20, "y": 0.359,
                "width": 0.05, "height": 0.008,
            },
            {
                "text": "?? Random Leader", "x": 0.230, "y": 0.374,
                "width": 0.010, "height": 0.010,
            },
            {
                "text": "CHOOSE GAME DIFFICULTY", "x": 0.20, "y": 0.389,
                "width": 0.06, "height": 0.010,
            },
        ]
        bounds = (0, 33, 864, 1084)
        with patch.object(civ6_play, "desktop_size", return_value=(1728, 1117)), \
             patch.object(civ6_play.macos_ocr, "recognize", return_value=observations), \
             patch.object(civ6_play, "_menu_crop_ocr", return_value=[]):
            current = civ6_play._setup_current_leader(Path("setup.png"), bounds)

        self.assertEqual(current, ("Random Leader", (406, 423)))

    @needs_pillow
    def test_leader_ocr_maps_the_upscaled_crop_back_to_the_desktop(self) -> None:
        from PIL import Image

        observation = {
            "text": "Jadwiga", "x": 0.30, "y": 0.50,
            "width": 0.10, "height": 0.05,
        }
        with tempfile.TemporaryDirectory() as temporary:
            shot = Path(temporary) / "leader.png"
            Image.new("RGB", (3024, 1964), "white").save(shot)
            with patch.object(civ6_play, "desktop_size", return_value=(1512, 982)), \
                 patch.object(civ6_play.macos_ocr, "recognize", return_value=[observation]):
                mapped = civ6_play._leader_ocr(
                    shot, (756, 33, 756, 480)
                )

        self.assertEqual(mapped[0]["text"], "Jadwiga")
        self.assertAlmostEqual(mapped[0]["x"], 0.733, places=3)
        self.assertAlmostEqual(mapped[0]["y"], 0.293, places=3)
        self.assertAlmostEqual(mapped[0]["width"], 0.011, places=3)

    def test_setup_recovery_backs_out_until_main_menu_is_verified(self) -> None:
        bounds = (756, 33, 756, 480)
        menu = [{"text": "Single Player", "x": 0.70, "y": 0.25, "width": 0.05, "height": 0.01},
                {"text": "Multiplayer", "x": 0.70, "y": 0.28, "width": 0.05, "height": 0.01}]
        observations = [[], [], menu]
        with tempfile.TemporaryDirectory() as temporary, \
             patch.object(civ6_play, "screenshot"), \
             patch.object(civ6_play, "desktop_size", return_value=(1512, 982)), \
             patch.object(civ6_play.macos_ocr, "recognize", side_effect=observations), \
             patch.object(civ6_play, "click_at") as click, \
             patch.object(civ6_play.time, "sleep"):
            recovered = civ6_play.return_to_main_menu(
                bounds, Path(temporary), attempt=3
            )

        self.assertTrue(recovered)
        self.assertEqual(
            click.call_args_list,
            [call(1307, 116), call(1307, 116)],
        )

    def test_main_menu_click_uses_observed_row_center(self) -> None:
        observation = {
            "text": "Single Player", "x": 0.72, "y": 0.255,
            "width": 0.03, "height": 0.01,
        }
        with patch.object(civ6_play, "desktop_size", return_value=(1512, 982)), \
             patch.object(civ6_play.macos_ocr, "recognize", return_value=[observation]):
            point = civ6_play._main_menu_point(
                Path("menu.png"), (756, 33, 756, 480)
            )

        self.assertEqual(point, (1111, 255))

    def test_main_menu_click_tolerates_one_vision_glyph_error(self) -> None:
        observation = {
            "text": "Single Plaver", "x": 0.72, "y": 0.255,
            "width": 0.03, "height": 0.01,
        }
        with patch.object(civ6_play, "desktop_size", return_value=(1512, 982)), \
             patch.object(civ6_play.macos_ocr, "recognize", return_value=[observation]):
            point = civ6_play._main_menu_point(
                Path("menu.png"), (756, 33, 756, 480)
            )

        self.assertEqual(point, (1111, 255))

    def test_main_menu_click_tolerates_live_missing_vision_glyphs(self) -> None:
        observation = {
            "text": "Single Plave", "x": 0.72, "y": 0.255,
            "width": 0.03, "height": 0.01,
        }
        with patch.object(civ6_play, "desktop_size", return_value=(1512, 982)), \
             patch.object(civ6_play.macos_ocr, "recognize", return_value=[observation]):
            point = civ6_play._main_menu_point(
                Path("menu.png"), (756, 33, 756, 480)
            )

        self.assertEqual(point, (1111, 255))

    def test_main_menu_click_rejects_a_different_long_label(self) -> None:
        self.assertFalse(civ6_play._menu_label_matches("Multiplayer", "Single Player"))

    def _settled(self, window_texts, crop_texts):
        window = [{"text": text} for text in window_texts]
        crop = [{"text": text} for text in crop_texts]
        with patch.object(civ6_play, "_main_menu_point", return_value=(404, 285)), \
             patch.object(civ6_play, "_menu_ocr_observations", return_value=window), \
             patch.object(civ6_play, "_menu_crop_ocr", return_value=crop), \
             patch("builtins.print"):
            return civ6_play._settled_main_menu_point(Path("menu.png"), (0, 33, 864, 542))

    def test_a_row_still_fading_in_is_not_clicked(self) -> None:
        """civvis-20261104T063240Z: only the crop read it, as `Ingle Playe`."""
        self.assertTrue(civ6_play._menu_label_matches("Ingle Playe", "Single Player"))
        self.assertIsNone(self._settled(["CIVILIZATION VI", "EARTHRISE"], ["Ingle Playe"]))

    def test_the_full_window_read_keeps_its_glyph_tolerance(self) -> None:
        self.assertEqual(self._settled(["Single Plaver"], []), (404, 285))
        self.assertEqual(self._settled(["Single Player"], []), (404, 285))

    def test_an_exact_crop_read_still_licenses_the_click(self) -> None:
        self.assertEqual(self._settled(["GATHERING STORM"], ["Single Player"]), (404, 285))

    def test_no_label_is_still_no_point(self) -> None:
        with patch.object(civ6_play, "_main_menu_point", return_value=None):
            self.assertIsNone(civ6_play._settled_main_menu_point(
                Path("menu.png"), (0, 33, 864, 542)))

    def test_the_bootstrap_aims_only_at_a_settled_row(self) -> None:
        source = Path(civ6_play.__file__).read_text(encoding="utf-8")
        reader = source.split("def read_top_menu():", 1)[1].split("top = _poll_screen", 1)[0]
        self.assertIn("point = _settled_main_menu_point(menushot, bounds)", reader)
        self.assertNotIn("point = _main_menu_point(menushot, bounds)", reader)

    def test_create_game_click_uses_its_visible_label(self) -> None:
        observations = [
            {"text": "Resume Game", "x": 0.75, "y": 0.28,
             "width": 0.03, "height": 0.01},
            {"text": "Create Game", "x": 0.75, "y": 0.31,
             "width": 0.03, "height": 0.01},
        ]
        with patch.object(civ6_play, "desktop_size", return_value=(1512, 982)), \
             patch.object(civ6_play.macos_ocr, "recognize", return_value=observations):
            point = civ6_play._observed_label_point(
                Path("submenu.png"), "Create Game", (756, 33, 756, 480)
            )

        self.assertEqual(point, (1156, 309))

    def test_create_game_click_retries_with_enlarged_menu_crop(self) -> None:
        observation = {
            "text": "Create Game", "x": 0.75, "y": 0.31,
            "width": 0.03, "height": 0.01,
        }
        with patch.object(civ6_play, "desktop_size", return_value=(1512, 982)), \
             patch.object(civ6_play.macos_ocr, "recognize", return_value=[]), \
             patch.object(civ6_play, "_menu_crop_ocr", return_value=[observation]) as crop:
            point = civ6_play._observed_label_point(
                Path("submenu.png"), "Create Game", (756, 33, 756, 480)
            )

        self.assertEqual(point, (1156, 309))
        crop.assert_called_once_with(Path("submenu.png"), (756, 33, 756, 480))

    def test_load_action_retries_with_its_enlarged_bottom_strip(self) -> None:
        observation = {
            "text": "Load Game", "x": 0.70, "y": 0.49,
            "width": 0.04, "height": 0.02,
        }
        bounds = (756, 33, 756, 480)
        with patch.object(civ6_play, "desktop_size", return_value=(1512, 982)), \
             patch.object(civ6_play, "recognize_once", return_value=[]), \
             patch.object(civ6_play, "_menu_crop_ocr",
                          side_effect=[[], [observation]]) as crop:
            points = civ6_play._observed_label_points(
                Path("load-selected.png"), "Load Game", bounds,
                strip=civ6_play.LOAD_GAME_ACTION_STRIP,
            )

        self.assertEqual(points, [(1088, 491)])
        self.assertEqual(
            crop.call_args_list,
            [call(Path("load-selected.png"), bounds),
             call(Path("load-selected.png"), bounds,
                  strip=civ6_play.LOAD_GAME_ACTION_STRIP, tag="strip")],
        )

    def test_setup_value_readback_distinguishes_standard_speed_from_map_size(self) -> None:
        observations = [
            {"text": "Standard", "x": 0.74, "y": 0.185,
             "width": 0.02, "height": 0.01},
            {"text": "Small", "x": 0.74, "y": 0.225,
             "width": 0.02, "height": 0.01},
        ]
        bounds = (756, 33, 756, 480)
        with patch.object(civ6_play, "desktop_size", return_value=(1512, 982)), \
             patch.object(civ6_play.macos_ocr, "recognize", return_value=[]), \
             patch.object(civ6_play, "_menu_crop_ocr", return_value=observations):
            speed = civ6_play._setup_current_value(
                Path("setup.png"), bounds, "speed"
            )
            size = civ6_play._setup_current_value(
                Path("setup.png"), bounds, "map_size"
            )

        self.assertEqual(speed[0], "GAMESPEED_STANDARD")
        self.assertEqual(size[0], "MAPSIZE_SMALL")

    @needs_pillow
    def test_saved_game_bootstrap_uses_named_row_and_lower_action_button(self) -> None:
        bounds = (756, 33, 756, 480)
        observations = [
            [{"text": "Single Player", "x": 0.72, "y": 0.255,
              "width": 0.03, "height": 0.01}],
            [{"text": "Single Player", "x": 0.72, "y": 0.255,
              "width": 0.03, "height": 0.01}],
            [{"text": "Load Game", "x": 0.75, "y": 0.30,
              "width": 0.03, "height": 0.01}],
            [{"text": "CivvisWriterRepro", "x": 0.68, "y": 0.18,
              "width": 0.04, "height": 0.01}],
            [
                {"text": "LOAD GAME", "x": 0.73, "y": 0.11,
                 "width": 0.04, "height": 0.01},
                {"text": "Load Game", "x": 0.69, "y": 0.49,
                 "width": 0.04, "height": 0.02},
            ],
        ]

        class Tail:
            def poll(self):
                return [{"ctx": "agent", "kind": "loaded"}]

        with tempfile.TemporaryDirectory() as temporary, \
             patch.object(civ6_play, "focus_game"), \
             patch.object(civ6_play, "game_window", return_value=bounds), \
             patch.object(civ6_play, "desktop_size", return_value=(1512, 982)), \
             patch.object(civ6_play, "screenshot"), \
             patch.object(civ6_play.macos_ocr, "recognize", side_effect=observations), \
             patch.object(civ6_play.env, "game_pids", return_value=[123]), \
             patch.object(civ6_play.time, "sleep"), \
             patch.object(civ6_play, "click_at") as click:
            loaded = civ6_play.bootstrap_saved_game(
                Tail(), lambda _event: None, Path(temporary),
                args(load_save=str(civ6_play.AUTOSAVE_DIR.parent / "CivvisWriterRepro.Civ6Save")),
            )

        self.assertTrue(loaded)
        self.assertEqual(
            click.call_args_list,
            [call(869, 441), call(1111, 255), call(1156, 299),
             call(1058, 181), call(1073, 491)],
        )

    def _press(self, looks, starts_on=None, **kw):
        """Run `press_load_game` against a screen that answers `looks` in
        turn; the agent starts during the wait after press `starts_on`."""
        presses, waits, seen = [], [], iter(looks)

        def started(seconds):
            waits.append(seconds)
            return starts_on is not None and len(presses) >= starts_on

        outcome = civ6_play.press_load_game(
            presses.append, lambda _n: next(seen), started, **kw)
        return outcome, presses, waits

    def test_a_load_that_starts_is_pressed_once(self) -> None:
        # The board arrives inside the first settle wait: nothing is read.
        self.assertEqual(self._press([], starts_on=1), ("started", [1], [4.0]))
        # The panel is gone at the first look (the loading screen is up).
        self.assertEqual(self._press(["gone"]), ("loading", [1], [4.0]))
        # A compatibility confirmation was answered at the first look.
        self.assertEqual(self._press(["confirmed"]), ("loading", [1], [4.0]))

    def test_a_dropped_press_is_pressed_again(self) -> None:
        # Live civvis-20261115T110627Z-cont1: pressed once at +52.3 s, the
        # panel unchanged ten seconds later, then 6 min of "still coming up".
        self.assertEqual(self._press(["panel", "gone"]), ("loading", [1, 2], [4.0, 4.0]))
        self.assertEqual(self._press(["panel", "panel"], starts_on=3),
                         ("started", [1, 2, 3], [4.0, 4.0, 4.0]))

    def test_a_panel_that_survives_every_press_ends_the_attempt_in_seconds(self) -> None:
        outcome, presses, waits = self._press(["panel"] * 5)
        self.assertEqual(outcome, "stuck")
        self.assertEqual(presses, [1, 2, 3])
        # Twelve seconds of waiting in all, not the 600 s loading patience.
        self.assertEqual(sum(waits), civ6_play.LOAD_PRESS_TRIES * civ6_play.LOAD_PRESS_SETTLE_S)
        self.assertLess(sum(waits), 15.0)
        self.assertEqual(self._press(["panel"] * 5, tries=1)[1], [1])
        self.assertEqual(self._press(["panel"] * 5, tries=0)[1], [1])

    def test_the_load_panel_is_read_from_three_marks(self) -> None:
        bounds = (0, 33, 864, 542)
        low, high = (432, 520), (432, 100)       # y at 90% and 12% of the window

        def reading(load=(), delete=(), row=None):
            def points(_path, label, _bounds, strip=None):
                self.assertEqual(strip, civ6_play.LOAD_GAME_ACTION_STRIP)
                return list(load if label == "Load Game" else delete)

            with patch.object(civ6_play, "_observed_label_points", side_effect=points), \
                 patch.object(civ6_play, "_observed_label_point", return_value=row):
                return civ6_play._load_panel_reading(Path("shot.png"), bounds, "civvis-resume")

        self.assertEqual(reading(load=[low]), "its Load Game button reads")
        # The LOAD GAME heading at the top is not the button.
        self.assertIsNone(reading(load=[high]))
        # Under the pointer the button's label fades; Delete beside it does not.
        self.assertIn("Delete button reads", reading(load=[high], delete=[low]))
        self.assertIn("disabled or under the pointer", reading(delete=[low]))
        self.assertIn("save's row reads", reading(row=(351, 205)))
        # A loading screen shows none of them.
        self.assertIsNone(reading())

    def test_the_saved_game_bootstrap_verifies_its_press(self) -> None:
        import inspect
        source = inspect.getsource(civ6_play.bootstrap_saved_game)
        after = source.split('print(f"loading saved game {save_label} from observed row', 1)[1]
        self.assertIn("pressed = press_load_game(press, look, started)", after)
        # The press goes through the helper only: no bare click of the button
        # is left before the first wait.
        self.assertNotIn("click_at(*action)\n\n        # A save made with", after)
        stuck = after.split('if pressed == "stuck":', 1)[1].split("return False", 1)[0]
        self.assertIn("did not start loading", stuck)
        self.assertIn("_load_panel_reading(shot, bounds, save_label)", after)
        self.assertIn('_observed_label_point(shot, "Yes", bounds)', after)
        # The old waits follow only once the panel has gone.
        self.assertLess(after.index('if pressed == "stuck":'),
                        after.index("still_loading=_loading_probe"))

    def test_latest_autosave_is_by_mtime_and_bounded_by_the_attempt_start(self) -> None:
        # The numbering wraps, so the newest file can carry a lower number; and a
        # resume must never reload a save from some earlier game.
        with tempfile.TemporaryDirectory() as temporary:
            folder = Path(temporary)
            older = folder / "AutoSave_0149.Civ6Save"
            newer = folder / "AutoSave_0003.Civ6Save"
            stray = folder / "notes.txt"
            for path in (older, newer, stray):
                path.write_bytes(b"x")
            os.utime(older, (1_000, 1_000))
            os.utime(newer, (2_000, 2_000))
            os.utime(stray, (3_000, 3_000))
            self.assertEqual(civ6_play.latest_autosave(folder), newer)
            self.assertEqual(civ6_play.recent_autosaves(folder), [newer, older])
            self.assertEqual(civ6_play.latest_autosave(folder, newer_than=1_500), newer)
            self.assertIsNone(civ6_play.latest_autosave(folder, newer_than=2_500),
                              "nothing written since the attempt began")
            self.assertIsNone(civ6_play.latest_autosave(folder / "missing"))

    @needs_pillow
    def test_saved_game_bootstrap_ticks_the_autosaves_filter_when_the_row_is_hidden(self) -> None:
        # Measured on civvis-20260815T230003Z-cont: the Load Game list opens with
        # the Autosaves filter off, "(Quick Save)" alone, and the resume refused
        # "not visible" three times with AutoSave_0098 on disk.
        bounds = (756, 33, 756, 480)
        observations = [
            [{"text": "Single Player", "x": 0.72, "y": 0.255,
              "width": 0.03, "height": 0.01}],
            [{"text": "Single Player", "x": 0.72, "y": 0.255,
              "width": 0.03, "height": 0.01}],
            [{"text": "Load Game", "x": 0.75, "y": 0.30,
              "width": 0.03, "height": 0.01}],
            # The panel: filter unticked, no autosave row — read once for the
            # row (not found) and once more for the filter label.
            [{"text": "Autosaves", "x": 0.71, "y": 0.155,
              "width": 0.03, "height": 0.01},
             {"text": "(Quick Save)", "x": 0.71, "y": 0.20,
              "width": 0.03, "height": 0.01}],
            [{"text": "Autosaves", "x": 0.71, "y": 0.155,
              "width": 0.03, "height": 0.01},
             {"text": "(Quick Save)", "x": 0.71, "y": 0.20,
              "width": 0.03, "height": 0.01}],
            # After the tick: the row is listed (OCR drops the underscore).
            [{"text": "Autosaves", "x": 0.71, "y": 0.155,
              "width": 0.03, "height": 0.01},
             {"text": "AutoSave 0102", "x": 0.68, "y": 0.21,
              "width": 0.04, "height": 0.01}],
            [
                {"text": "LOAD GAME", "x": 0.73, "y": 0.11,
                 "width": 0.04, "height": 0.01},
                {"text": "Load Game", "x": 0.69, "y": 0.49,
                 "width": 0.04, "height": 0.02},
            ],
        ]

        class Tail:
            def poll(self):
                return [{"ctx": "agent", "kind": "loaded"}]

        with tempfile.TemporaryDirectory() as temporary, \
             patch.object(civ6_play, "focus_game"), \
             patch.object(civ6_play, "game_window", return_value=bounds), \
             patch.object(civ6_play, "desktop_size", return_value=(1512, 982)), \
             patch.object(civ6_play, "screenshot"), \
             patch.object(civ6_play.macos_ocr, "recognize", side_effect=observations), \
             patch.object(civ6_play, "_menu_crop_ocr", return_value=[]), \
             patch.object(civ6_play, "stage_resume_save", return_value=Path("/saves/auto/AutoSave_0102.Civ6Save")), \
             patch.object(civ6_play.env, "game_pids", return_value=[123]), \
             patch.object(civ6_play.time, "sleep"), \
             patch.object(civ6_play, "click_at") as click:
            loaded = civ6_play.bootstrap_saved_game(
                Tail(), lambda _event: None, Path(temporary),
                args(load_save="/saves/auto/AutoSave_0102.Civ6Save"),
            )

        self.assertTrue(loaded)
        # main-menu button, Single Player, Load Game, the Autosaves filter, the
        # row, then the lower Load Game action button.
        self.assertEqual(
            click.call_args_list,
            [call(869, 441), call(1111, 255), call(1156, 299),
             call(1096, 157), call(1058, 211), call(1073, 491)],
        )

    def test_seat_match_requires_map_and_leader(self) -> None:
        event = {
            "difficulty": "DIFFICULTY_SETTLER",
            "size": "MAPSIZE_SMALL",
            "speed": "GAMESPEED_ONLINE",
            "map": "Continents.lua",
            "leader": "LEADER_TRAJAN",
            "modes": [],
            "ruleset": "RULESET_EXPANSION_2",
        }

        self.assertEqual(
            civ6_play.seat_matches_requested(event, args()), (True, True, True))
        self.assertEqual(
            civ6_play.seat_matches_requested({**event, "leader": "LEADER_CLEOPATRA"}, args()),
            (False, True, True),
        )
        self.assertEqual(
            civ6_play.seat_matches_requested({**event, "map": "Pangaea.lua"}, args()),
            (False, True, True),
        )

    def test_seat_match_accepts_the_reported_leader_when_none_was_requested(self) -> None:
        event = {
            "difficulty": "DIFFICULTY_SETTLER",
            "size": "MAPSIZE_SMALL",
            "speed": "GAMESPEED_ONLINE",
            "map": "Continents.lua",
            "leader": "LEADER_GANDHI",
            "modes": [],
            "ruleset": "RULESET_EXPANSION_2",
        }

        self.assertEqual(
            civ6_play.seat_matches_requested(event, args(leader=None)),
            (True, True, True),
        )

    def test_a_seat_with_the_wrong_counts_for_its_size_is_refused(self) -> None:
        """Static map defaults skip the UI's per-size count reset; the seat
        must still carry the size's own majors and city-states
        (`MapSizes.xml`: Small 6/9, Tiny 4/6)."""
        event = {
            "difficulty": "DIFFICULTY_SETTLER", "size": "MAPSIZE_SMALL",
            "speed": "GAMESPEED_ONLINE", "map": "Continents.lua",
            "leader": "LEADER_TRAJAN", "modes": [],
            "ruleset": "RULESET_EXPANSION_2", "players": 6, "city_states": 9,
        }
        self.assertEqual(civ6_play.setup_drift(event, args()), [])
        self.assertEqual(civ6_play.seat_matches_requested(event, args()), (True, True, True))
        tiny_with_small_counts = {**event, "size": "MAPSIZE_TINY"}
        self.assertEqual(civ6_play.setup_drift(tiny_with_small_counts, args(map_size="MAPSIZE_TINY")),
                         ["players 6 != 4", "city_states 9 != 6"])
        self.assertEqual(
            civ6_play.seat_matches_requested(tiny_with_small_counts, args(map_size="MAPSIZE_TINY")),
            (False, True, True))
        self.assertEqual(civ6_play.setup_drift({**event, "city_states": 12}, args()),
                         ["city_states 12 != 9"])

    def test_a_closing_roman_numeral_read_with_lowercase_l_is_the_leader(self) -> None:
        """Live 2026-12-04, the alternate CPU setup reader: "Ludwig Il",
        "JayavarmanVll" and "RamsesII" are Ludwig II, Jayavarman VII and Ramses II;
        names without a numeral keep their exact key, and no two shipped labels
        fold together."""
        key = civ6_play._leader_label_key
        self.assertEqual(key("Ludwig Il"), key("Ludwig II"))
        self.assertEqual(key("JayavarmanVll"), key("Jayavarman VII"))
        self.assertEqual(key("RamsesII"), key("Ramses II"))
        self.assertEqual(key("Basil Il"), key("Basil II"))
        self.assertEqual(key("Ambiorix"), "ambiorix")
        self.assertEqual(key("Simón Bolívar"), "simonbolivar")
        self.assertNotEqual(key("Pedro Il"), key("Pedro"))
        labels = list(civ6_play.LEADER_PICKER_LABELS.values())
        folded = {}
        for label in labels:
            folded.setdefault(key(label), set()).add(label)
        self.assertEqual({k: v for k, v in folded.items() if len(v) > 1}, {})

    def test_a_name_the_field_cuts_off_is_the_one_leader_it_fits(self) -> None:
        """Live 2026-12-22: the field shows "atherine de Medici (Magnificence",
        and Vision returned it as written, with a C, or with a stray l."""
        labels = civ6_play._leader_field_labels()
        read = lambda text: civ6_play._clipped_leader_label(text, labels)
        magnificence = "Catherine de Medici (Magnificence)"
        for text in ("atherine de Medici (Magnificence", "latherine de Medici (Magnificence",
                     "| atherine de Medici (Magnificence", "atherine de Medici (Magnificenc"):
            self.assertEqual(read(text), magnificence)
        self.assertEqual(read("atherine de Medici (Black Queen"), "Catherine de Medici (Black Queen)")
        # Too much missing, too short to be sure, or another name altogether.
        for text in ("herine de Medici (Magnif", "atherine de Medici", "eter", "adwiga",
                     "Choose Civilization", "Expansion: Gathering Storm", ""):
            self.assertIsNone(read(text), text)
        # Cut by up to two letters, every shipped name is itself or nobody.
        for label in civ6_play.LEADER_PICKER_LABELS.values():
            whole = civ6_play._normalized_label(label)
            for front in range(3):
                for back in range(3 - front):
                    self.assertIn(read(whole[front:len(whole) - back]), (None, label))

    def test_the_setup_reads_a_leader_whose_name_the_field_cuts_off(self) -> None:
        """The three readings of civvis-t11-20261222T211018Z, whose launch ended
        `leader_unverified` with the asked leader already in the field."""
        label = "Catherine de Medici (Magnificence)"
        bounds = (0, 0, 1000, 1000)
        row = lambda text, y: {"text": text, "x": 0.45, "y": y, "width": 0.14, "height": 0.01}
        shown = [row("CHOOSE CIVILIZATION", 0.250), row("atherine de Medici (Magnificence", 0.280),
                 row("CHOOSE GAME DIFFICULTY", 0.312)]
        with mock.patch.object(civ6_play, "desktop_size", return_value=(1000, 1000)), \
             mock.patch.object(civ6_play, "recognize_once", return_value=list(shown)), \
             mock.patch.object(civ6_play, "_menu_crop_ocr", return_value=[]), \
             mock.patch.object(civ6_play, "_leader_ocr", return_value=[]):
            read = civ6_play._setup_current_leader(Path("unused.png"), bounds, label)
            self.assertIsNotNone(read)
            self.assertEqual(read[0], label)

    def test_requested_majors_replace_the_size_default(self) -> None:
        """`--players 3` on a Duel map (operator 2026-12-03: "start playing 3 civ
        battles on duel maps"): three majors are configured, two are drift; the
        city-states stay the size's own."""
        duel = {"size": "MAPSIZE_DUEL", "players": 3, "city_states": 3}
        self.assertEqual(civ6_play.setup_drift(duel, args(map_size="MAPSIZE_DUEL", players=3)), [])
        self.assertEqual(civ6_play.setup_drift({**duel, "players": 2}, args(map_size="MAPSIZE_DUEL", players=3)),
                         ["players 2 != 3"])
        self.assertEqual(civ6_play.setup_drift({**duel, "players": 2}, args(map_size="MAPSIZE_DUEL")), [])
        self.assertEqual(civ6_play.requested_players(args(map_size="MAPSIZE_DUEL", players=3)), 3)
        self.assertEqual(civ6_play.requested_players(args(map_size="MAPSIZE_DUEL")), 2)

    def test_a_player_count_past_the_size_limit_is_refused_at_the_command_line(self) -> None:
        with self.assertRaises(SystemExit):
            with contextlib.redirect_stderr(io.StringIO()):
                civ6_play.main(["--map-size", "MAPSIZE_DUEL", "--players", "5", "--status"])

    def test_unreported_counts_are_unverified_not_wrong(self) -> None:
        event = {"size": "MAPSIZE_TINY"}
        self.assertEqual(civ6_play.setup_drift(event, args()), [])
        self.assertEqual(civ6_play.setup_drift({**event, "players": None, "city_states": "?"}, args()), [])
        self.assertEqual(civ6_play.setup_drift({**event, "players": True}, args()), [])
        self.assertEqual(civ6_play.setup_drift({"size": "MAPSIZE_UNKNOWN", "players": 99}, args()), [])

    def test_a_reloaded_game_may_have_lost_players(self) -> None:
        """A `--load-save` continuation reports the majors and city-states
        alive at the save (civvis-20261112T092252Z-cont1 reported 3 of Tiny's
        4 after a rival was eliminated and was refused). Fewer is history;
        more is still drift, and a fresh game must match exactly."""
        seat = {
            "difficulty": "DIFFICULTY_SETTLER", "size": "MAPSIZE_TINY",
            "speed": "GAMESPEED_ONLINE", "map": "Continents.lua",
            "leader": "LEADER_TRAJAN", "modes": [],
            "ruleset": "RULESET_EXPANSION_2", "players": 3, "city_states": 5,
        }
        fresh = args(map_size="MAPSIZE_TINY")
        reload = args(map_size="MAPSIZE_TINY", load_save="/saves/auto/AutoSave_0112.Civ6Save")
        self.assertEqual(civ6_play.setup_drift(seat, fresh),
                         ["players 3 != 4", "city_states 5 != 6"])
        self.assertEqual(civ6_play.seat_matches_requested(seat, fresh), (False, True, True))
        self.assertEqual(civ6_play.setup_drift(seat, reload), [])
        self.assertEqual(civ6_play.seat_matches_requested(seat, reload), (True, True, True))
        self.assertEqual(civ6_play.setup_drift({**seat, "players": 6}, reload), ["players 6 != 4"])
        self.assertEqual(civ6_play.setup_drift({**seat, "players": 0}, reload), ["players 0 != 4"])
        self.assertEqual(civ6_play.setup_drift({**seat, "city_states": 9}, reload),
                         ["city_states 9 != 6"])

    def test_a_hung_rival_turn_skips_the_dialogue_rescue(self) -> None:
        """`--ai-stall-seconds` reaches both watch loops, defaults to the
        climb's frozen threshold, and the rescue loop ends on its reason
        instead of sweeping clicks over a live map."""
        source = Path(civ6_play.__file__).read_text()
        self.assertEqual(source.count("ai_stall_s=args.ai_stall_seconds or None"), 2)
        self.assertIn('ap.add_argument("--ai-stall-seconds", type=float, default=60.0', source)
        self.assertIn("if reason.startswith(watch.AI_PHASE_STALL_REASON):", source)
        self.assertTrue(civ6_play.watch.AI_PHASE_STALL_REASON.startswith("stalled"))
        # Both watch loops shorten the wait for the rival of a dead deal
        # session, every relayed event feeds that tracker, and the exit says
        # in the run directory that the attempt was frozen: the climb's own
        # clock (240 s stale) would file a 35 s exit as a finished game.
        self.assertEqual(source.count("ai_stall_window=hung_rivals.window"), 2)
        self.assertIn("hung_rivals.note(event)", source)
        branch = source.split("if reason.startswith(watch.AI_PHASE_STALL_REASON):", 1)[1]
        self.assertIn("watch.write_stall_handoff(run_dir, args.tag, state.get(\"turn\"), reason)",
                      branch.split("break", 1)[0])
        import civ6_civvis_climb as climb
        self.assertLess(civ6_play.watch.AI_STALL_DEAD_SESSION_S + 30.0,
                        climb.EXIT_WHILE_STALE_S)

    def test_the_live_lane_seat_passes(self) -> None:
        """The seat every 2026-10-04 game reported (G61-G65)."""
        live = {"players": 4, "size": "MAPSIZE_TINY", "map": "Pangaea.lua", "city_states": 6}
        self.assertEqual(civ6_play.setup_drift(live, args(map_size="MAPSIZE_TINY")), [])


class NativeCrashRowTest(unittest.TestCase):
    """A game that dies under the harness describes its own crash."""

    IMAGES = [{"name": "libsystem_kernel.dylib"}, {"name": "libsystem_c.dylib"},
              {"name": "libc++abi.dylib"}, {"name": "Civ6_Exe_Child"},
              {"name": "libtbb.dylib"}, {"name": "GameCore_XP2.dll"}]

    def _report(self, folder, name, threads, signal="SIGABRT", kind="EXC_CRASH",
                captured="2026-11-15 06:28:24.6174 -0600",
                launched="2026-11-15 06:23:36.7380 -0600", mtime=None):
        path = Path(folder) / name
        body = {"captureTime": captured, "procLaunch": launched, "pid": 82962,
                "exception": {"type": kind, "signal": signal},
                "usedImages": self.IMAGES, "threads": threads}
        path.write_text(json.dumps({"app_name": "Civ6_Exe_Child"}) + "\n"
                        + json.dumps(body, indent=1))
        if mtime is not None:
            os.utime(path, (mtime, mtime))
        return path

    def _pure_virtual_threads(self):
        # The crashed thread of Civ6_Exe_Child-2026-11-15-062825.ips.
        return [
            {"name": "WinMain (WinID 2)", "frames": [
                {"imageIndex": 0, "imageOffset": 1, "symbol": "swtch_pri"}]},
            {"name": "TBB (WinID 6)", "triggered": True, "frames": [
                {"imageIndex": 0, "imageOffset": 8, "symbol": "__pthread_kill"},
                {"imageIndex": 1, "imageOffset": 296, "symbol": "pthread_kill"},
                {"imageIndex": 1, "imageOffset": 148, "symbol": "abort"},
                {"imageIndex": 2, "imageOffset": 132, "symbol": "__abort_message"},
                {"imageIndex": 2, "imageOffset": 24, "symbol": "__cxa_pure_virtual"},
                {"imageIndex": 3, "imageOffset": 0x8cbbec},
                {"imageIndex": 4, "imageOffset": 0x18eb0},
                {"imageIndex": 4, "imageOffset": 0x126ac},
                {"imageIndex": 4, "imageOffset": 0x11f14},
            ]},
        ]

    def test_the_report_reads_as_signal_thread_and_first_real_frame(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            path = self._report(temporary, "Civ6_Exe_Child-2026-11-15-062825.ips",
                                self._pure_virtual_threads())
            row = civ6_play.read_crash_report(path)
            self.assertEqual(row["signature"], "SIGABRT TBB __cxa_pure_virtual")
            self.assertEqual(row["thread"], "TBB")
            self.assertEqual(row["frames"], ["__cxa_pure_virtual", "Civ6_Exe_Child+0x8cbbec",
                                             "libtbb.dylib+0x18eb0", "libtbb.dylib+0x126ac"])
            # The report's local time, as the event stream's UTC.
            self.assertEqual(row["captured"], "2026-11-15T12:28:24.617Z")
            self.assertEqual(row["alive_s"], 287.9)
            self.assertEqual(row["report"], path.name)
            # The older fault: no symbol, so the image names it, without the
            # offset that differs from one occurrence to the next.
            older = self._report(temporary, "Civ6_Exe_Child-2026-11-13-115602.ips", [
                {"name": "WinMain (WinID 2)", "triggered": True, "frames": [
                    {"imageIndex": 5, "imageOffset": 0x484d84},
                    {"imageIndex": 5, "imageOffset": 0xdd2e4},
                    {"imageIndex": 3, "imageOffset": 0x977fc8}]}],
                signal="SIGSEGV", kind="EXC_BAD_ACCESS")
            row = civ6_play.read_crash_report(older)
            self.assertEqual(row["signature"], "SIGSEGV WinMain GameCore_XP2.dll")
            self.assertEqual(row["frames"][0], "GameCore_XP2.dll+0x484d84")
            # A report with no crashed thread still reads.
            bare = self._report(temporary, "Civ6_Exe_Child-bare.ips", [])
            self.assertEqual(civ6_play.read_crash_report(bare)["signature"], "SIGABRT ?")

    def test_only_a_report_written_since_the_attempt_began_is_this_games(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            folder = Path(temporary)
            old = self._report(folder, "Civ6_Exe_Child-2026-11-15-051836.ips", [], mtime=1_000)
            new = self._report(folder, "Civ6_Exe_Child-2026-11-15-062825.ips", [], mtime=2_000)
            self._report(folder, "Chrome-2026-11-15-070000.ips", [], mtime=3_000)
            self.assertEqual(civ6_play.newest_crash_report(0.0, folder), new)
            self.assertEqual(civ6_play.newest_crash_report(1_500, folder), new)
            self.assertEqual(civ6_play.newest_crash_report(1_000, folder), new)
            self.assertIsNone(civ6_play.newest_crash_report(2_500, folder))
            self.assertIsNone(civ6_play.newest_crash_report(0.0, folder / "missing"))
            self.assertEqual(civ6_play.newest_crash_report(500, folder), new)
            os.utime(new, (900, 900))
            self.assertEqual(civ6_play.newest_crash_report(950, folder), old)

    def _events(self, folder, rows):
        path = Path(folder) / "events.jsonl"
        path.write_text("".join(json.dumps(row) + "\n" for row in rows))
        return path

    def test_the_trail_says_whose_phase_and_what_the_mod_last_did(self) -> None:
        died = civ6_play.datetime(2026, 11, 15, 12, 28, 24, 617000,
                                  tzinfo=civ6_play.timezone.utc)

        def at(clock):
            return f"2026-11-15T12:28:{clock}Z"

        with tempfile.TemporaryDirectory() as temporary:
            # Measured civvis-20261115T122335Z: a leader screen released 11 s
            # before, our end turn 3.2 s before, rival combat to 80 ms before.
            rival = self._events(temporary, [
                {"ctx": "autoclose", "kind": "event_lock", "op": "release",
                 "screen": "DiplomacyActionView", "utc": at("13.467")},
                {"ctx": "harness", "kind": "host_load", "load": [16.0, 17.0, 18.0],
                 "utc": at("15.000")},
                {"ctx": "agent", "kind": "orders", "turn": 79, "frame": 2, "utc": at("20.370")},
                {"ctx": "agent", "kind": "end_turn_wait", "turn": 79, "blockers": [],
                 "forced": 1, "utc": at("21.444")},
                {"ctx": "agent", "kind": "combat", "turn": 79, "utc": at("23.134")},
                {"ctx": "agent", "kind": "combat", "turn": 79, "utc": at("23.350")},
                {"ctx": "agent", "kind": "combat", "turn": 79, "utc": at("24.537")},
            ])
            trail = civ6_play.crash_trail(rival, died)
            self.assertEqual((trail["turn"], trail["phase"]), (79, "rival"))
            self.assertEqual(trail["last_row_age_ms"], 80)
            self.assertEqual(trail["trail_s"], 11.2)
            self.assertEqual(trail["last_ui_row"], {
                "age_ms": 11150, "kind": "event_lock", "ctx": "autoclose",
                "op": "release", "screen": "DiplomacyActionView"})
            # The three combats are one entry; the load sample is not a row
            # of the game's.
            self.assertEqual([row["kind"] for row in trail["last_rows"]],
                             ["event_lock", "orders", "end_turn_wait", "combat"])
            self.assertEqual(trail["last_rows"][-1], {"age_ms": 80, "kind": "combat",
                                                      "turn": 79, "n": 3})
            self.assertEqual(len(civ6_play.crash_trail(rival, died, keep=2)["last_rows"]), 2)
            # An end turn the host still refuses is our phase, and so is a
            # frame of orders after an accepted one (the next turn).
            for rows in ([{"kind": "end_turn_wait", "turn": 165, "blockers": {"1385632321": 1},
                           "utc": at("24.000")}],
                         [{"kind": "end_turn_wait", "turn": 165, "blockers": [], "utc": at("20.000")},
                          {"kind": "orders", "turn": 166, "utc": at("24.000")}]):
                ours = civ6_play.crash_trail(self._events(temporary, rows), died)
                self.assertEqual(ours["phase"], "ours")
                self.assertIsNone(ours["last_ui_row"])
            # Without a capture time the last row is the reference.
            self.assertEqual(civ6_play.crash_trail(rival, None)["last_row_age_ms"], 0)
            # Nothing readable is no trail, not an error.
            self.assertEqual(civ6_play.crash_trail(self._events(temporary, []), died), {})
            self.assertEqual(civ6_play.crash_trail(Path(temporary) / "absent.jsonl", died), {})
            broken = Path(temporary) / "events.jsonl"
            broken.write_text("not json\n{\"kind\": \"turn\"}\n{broken\n")
            self.assertEqual(civ6_play.crash_trail(broken, died), {})

    def test_the_crash_row_joins_the_report_the_trail_and_the_load(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            folder = Path(temporary) / "reports"
            folder.mkdir()
            events = self._events(temporary, [
                {"kind": "end_turn_wait", "turn": 79, "blockers": [],
                 "utc": "2026-11-15T12:28:21.444Z"},
                {"kind": "combat", "turn": 79, "utc": "2026-11-15T12:28:24.537Z"}])
            naps = []
            ticks = iter([0.0, 0.0, 0.5, 1.0, 1.5, 2.0, 2.5])

            def nap(seconds):
                naps.append(seconds)
                if len(naps) == 2:        # the report lands a second after the exit
                    self._report(folder, "Civ6_Exe_Child-2026-11-15-062825.ips",
                                 self._pure_virtual_threads(), mtime=5_000)

            with patch.object(civ6_play, "host_load", return_value=[16.05, 16.14, 17.1]):
                row = civ6_play.native_crash_row(events, 4_000, wait_s=6.0, folder=folder,
                                                 sleep=nap, clock=lambda: next(ticks))
            self.assertEqual(naps, [0.5, 0.5])
            self.assertEqual((row["kind"], row["ctx"]), ("native_crash", "harness"))
            self.assertEqual(row["signature"], "SIGABRT TBB __cxa_pure_virtual")
            self.assertEqual((row["turn"], row["phase"], row["last_row_age_ms"]),
                             (79, "rival", 80))
            self.assertEqual(row["load"], [16.05, 16.14, 17.1])
            json.dumps(row)                # it is a row: it must serialize

            # No report within the wait: not a crash we can name.
            clock = iter([0.0, 0.0, 3.0, 7.0])
            self.assertIsNone(civ6_play.native_crash_row(
                events, 9_000, wait_s=6.0, folder=folder, sleep=lambda _s: None,
                clock=lambda: next(clock)))
            # A report that cannot be parsed is still reported, by name.
            (folder / "Civ6_Exe_Child-torn.ips").write_text("{}\n{not json")
            os.utime(folder / "Civ6_Exe_Child-torn.ips", (9_500, 9_500))
            torn = civ6_play.native_crash_row(events, 9_000, wait_s=0.0, folder=folder)
            self.assertEqual(torn["report"], "Civ6_Exe_Child-torn.ips")
            self.assertIsNone(torn["signature"])
            self.assertIn("unreadable", torn)
            self.assertEqual(torn["kind"], "native_crash")

    def test_the_load_is_three_rounded_averages_or_nothing(self) -> None:
        with patch.object(civ6_play.os, "getloadavg", return_value=(16.0546, 16.1409, 17.1)):
            self.assertEqual(civ6_play.host_load(), [16.05, 16.14, 17.1])
        with patch.object(civ6_play.os, "getloadavg", side_effect=OSError("unavailable")):
            self.assertIsNone(civ6_play.host_load())

    def test_the_games_own_nice_level_is_read_from_the_process(self) -> None:
        # A real process that lowered itself, as Civ VI does when its window is
        # deactivated, not a stubbed reading.
        child = subprocess.Popen([sys.executable, "-c",
                                  "import os,sys; os.nice(6); print(os.nice(0), flush=True); sys.stdin.read()"],
                                 stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
        try:
            level = int(child.stdout.readline())
            self.assertEqual(civ6_play.game_nice(child.pid), level)
            with patch.object(civ6_play.env, "game_pids", return_value=[child.pid]):
                self.assertEqual(civ6_play.game_nice(), level)
        finally:
            child.communicate("")
        # No game, or one that has just gone: unknown, never "nice 0".
        with patch.object(civ6_play.env, "game_pids", return_value=[]):
            self.assertIsNone(civ6_play.game_nice())
        self.assertIsNone(civ6_play.game_nice(child.pid))

    def test_the_load_is_noted_only_beside_a_row_of_the_games(self) -> None:
        # The wedge watchdog reads the event file's mtime as the game's own
        # voice; a load row on a timer would keep a parked game looking alive.
        with tempfile.TemporaryDirectory() as temporary, \
             patch.object(civ6_play, "host_load", return_value=[15.0, 16.0, 17.0]):
            events = self._events(temporary, [{"kind": "turn", "turn": 5}])
            os.utime(events, (10_000.0, 10_000.0))
            row = {"kind": "host_load", "ctx": "harness", "load": [15.0, 16.0, 17.0]}
            # Due, and the game wrote a row 0.4 s ago.
            self.assertEqual(civ6_play.host_load_row(events, 30.0, wall=10_000.4), row)
            self.assertEqual(civ6_play.host_load_row(events, 500.0, wall=10_001.0), row)
            # Not due yet.
            self.assertIsNone(civ6_play.host_load_row(events, 29.9, wall=10_000.4))
            # Due, but the game has said nothing for 1.5 s, or for a minute:
            # the file is left alone, however long the row is overdue.
            self.assertIsNone(civ6_play.host_load_row(events, 30.0, wall=10_001.5))
            self.assertIsNone(civ6_play.host_load_row(events, 3_600.0, wall=10_060.0))
            # No file, or no load to read: no row.
            self.assertIsNone(civ6_play.host_load_row(Path(temporary) / "absent.jsonl",
                                                      30.0, wall=10_000.4))
            with patch.object(civ6_play, "host_load", return_value=None):
                self.assertIsNone(civ6_play.host_load_row(events, 30.0, wall=10_000.4))
        self.assertLessEqual(civ6_play.HOST_LOAD_BESIDE_S, 1.0)

    def test_the_play_loop_records_both_rows(self) -> None:
        import inspect
        source = inspect.getsource(civ6_play._play)
        # The load row rides the poll hook, gated by the interval.
        hook = source.split("def keep_foreground() -> None:", 1)[1].split("def ", 1)[0]
        self.assertIn("note_host_load()", hook)
        noted = source.split("def note_host_load() -> None:", 1)[1].split("def ", 1)[0]
        self.assertIn("row = host_load_row(events_path, now - load_noted[0])", noted)
        self.assertIn("record(row)", noted)
        # The crash row is written only when the game exited under the watch,
        # after the stall rescues, and before the run lets go of the game.
        self.assertIn('if reason == "game exited":\n        crash = native_crash_row('
                      'events_path, watch_began_wall)', source)
        self.assertLess(source.index("while reason.startswith(\"stalled\")"),
                        source.index('if reason == "game exited":'))
        block = source.split('if reason == "game exited":', 1)[1].split(
            "# Whatever ended the run, it no longer holds a game.", 1)
        self.assertEqual(len(block), 2)
        self.assertIn("record(crash)", block[0])
        self.assertIn("macOS filed no crash report", block[0])
        self.assertEqual(civ6_play.HOST_LOAD_EVERY_S, 30.0)


class MirrorSyncStartsBeforeSetupTest(unittest.TestCase):
    """Operator 11-02: "2, 3, 4 should all be present. no turns skipped".

    The control mod plays the opening on its own while `play` is still in its
    setup (civvis-20261102T145704Z was configured at +73.8 s with turn 3
    played). A mirror beat started with the follow loop arrived two turns past
    the page, gave up on it, and the CIVVIS page went from turn 1 to turn 4.
    """

    def test_the_beat_starts_before_any_bootstrap(self) -> None:
        tree = ast.parse(Path(civ6_play.__file__).read_text())
        play = next(node for node in tree.body
                    if isinstance(node, ast.FunctionDef) and node.name == "_play")
        source = ast.get_source_segment(Path(civ6_play.__file__).read_text(), play)
        start = source.index("stop_mirror_sync = mirror_sync.start_relay(")
        self.assertEqual(source.count("mirror_sync.start_relay("), 1, "started once")
        for setup in ("bootstrap_saved_game(tail, record", "restart_in_place(tail, record",
                      "bootstrap_game(tail, record"):
            self.assertLess(start, source.index(setup), setup)
        # Every way out of the setup stops it; the follow loop's end still does.
        self.assertGreaterEqual(source.count("stop_mirror_sync()"), 5)


class SetupRowReadbackTest(unittest.TestCase):
    """The Create Game panel, at the geometry that broke every batch on 2026-08-02.

    Screen 1728x1117 logical points, game window (864, 46, 864, 528) -- Civilization
    VI running windowed in a screen corner rather than filling it.  Every row sits in
    the central column at x=1296, and the rows are only ~29 points apart, so the
    historical vertical bands (map_size 0.34-0.56, speed 0.24-0.44) overlap and both
    contain the speed row.  Taken from run civvis-20260802T131519Z.
    """

    SCREEN = (1728, 1117)
    BOUNDS = (864, 46, 864, 528)

    @staticmethod
    def _row(text: str, y: int) -> dict:
        # Centre the observation on (1296, y) in logical points, expressed the way
        # macos_ocr reports: normalized fractions of the whole screen.
        return {
            "text": text,
            "x": 1296 / 1728 - 0.02, "width": 0.04,
            "y": y / 1117 - 0.005, "height": 0.01,
        }

    def _panel(self) -> list[dict]:
        return [
            self._row("Choose Game Difficulty", 205),
            self._row("Settler", 216),
            self._row("Choose Game Speed", 234),
            self._row("Standard", 245),
            self._row("Choose Map Type", 263),
            self._row("Continents", 274),
            self._row("Choose Map Size", 292),
            self._row("Small", 303),
        ]

    def _read(self, name: str, observations: list[dict]):
        with patch.object(civ6_play, "desktop_size", return_value=self.SCREEN), \
             patch.object(civ6_play.macos_ocr, "recognize", return_value=observations), \
             patch.object(civ6_play, "_menu_crop_ocr", return_value=[]):
            return civ6_play._setup_current_value(
                Path("setup.png"), self.BOUNDS, name
            )

    def test_map_size_does_not_read_the_game_speed_row(self) -> None:
        """The regression itself.

        "Standard" is a legal value for BOTH speed and map size, and the speed row
        is the first one an overlapping band reaches.  Reading it as the map size
        made `set_dropdown` click the speed dropdown to correct a map size that was
        already correct, never read Small back, and refuse to start the game --
        4 ledger rows, 0 games, on a panel that said Small the whole time.
        """
        value = self._read("map_size", self._panel())
        self.assertIsNotNone(value)
        self.assertEqual(value[0], "MAPSIZE_SMALL")
        # And the POINT matters as much as the name: `set_dropdown` clicks whatever
        # this returns, so a right answer at the speed row's coordinates would still
        # open the wrong list.  Map size sits at y=303, speed at y=245.
        self.assertAlmostEqual(value[1][1], 303, delta=2)
        self.assertEqual(value[1][0], 1296)

    def test_every_row_reads_its_own_value(self) -> None:
        panel = self._panel()
        self.assertEqual(self._read("difficulty", panel)[0], "DIFFICULTY_SETTLER")
        self.assertEqual(self._read("speed", panel)[0], "GAMESPEED_STANDARD")
        self.assertEqual(self._read("map_size", panel)[0], "MAPSIZE_SMALL")

    def test_a_row_whose_value_is_missing_does_not_borrow_the_next_row(self) -> None:
        """Silence beats the wrong answer.

        With no value under "Choose Map Size" the reader must say nothing, so the
        caller retries and then refuses.  Returning the row below -- or a band guess
        -- is how a game gets started on settings nobody asked for.
        """
        panel = [row for row in self._panel() if row["text"] != "Small"]
        self.assertIsNone(self._read("map_size", panel))

    def test_bands_still_answer_when_no_heading_survives_ocr(self) -> None:
        """The fallback keeps a headingless panel readable rather than blind."""
        headings = set(civ6_play.SETUP_HEADINGS.values())
        panel = [row for row in self._panel() if row["text"] not in headings]
        self.assertEqual(self._read("difficulty", panel)[0], "DIFFICULTY_SETTLER")

    def test_a_heading_hidden_by_an_open_list_is_placed_from_the_others(self) -> None:
        """An open dropdown covers the rows beneath it.

        On the live open-list shot only `difficulty` and `speed` came back; without
        recovery the reader falls through to the bands and reads the speed row again.
        difficulty=205 and speed=234 give a pitch of 29, which puts map_size two rows
        below speed at 292 -- where it measures when nothing covers it.
        """
        covered = {"Choose Map Type", "Choose Map Size"}
        panel = [row for row in self._panel() if row["text"] not in covered]
        rows = civ6_play._setup_rows(panel, self.BOUNDS, self.SCREEN)
        self.assertEqual(rows["map_type"], 263)
        self.assertEqual(rows["map_size"], 292)
        self.assertEqual(self._read("map_size", panel)[0], "MAPSIZE_SMALL")

    def test_one_legible_heading_is_not_enough_to_invent_a_pitch(self) -> None:
        """Two points make a scale; one makes a guess. Keep the band instead."""
        keep = {"Choose Game Difficulty"}
        headings = set(civ6_play.SETUP_HEADINGS.values())
        panel = [row for row in self._panel()
                 if row["text"] not in headings or row["text"] in keep]
        rows = civ6_play._setup_rows(panel, self.BOUNDS, self.SCREEN)
        self.assertEqual(set(rows), {"difficulty"})


class EndGameScreenHoldTests(unittest.TestCase):
    """The victory/defeat screen is the only screen that states the OUTCOME.

    ⚠⚠ It had no clock of its own, so it took the general announcement clock —
    which `civ6_civvis_climb` sets to 0.05s on purpose, so no popup sits on the map
    the operator is comparing against CIVVIS. The result a whole run exists to
    produce was on screen for a twentieth of a second.
    """

    def test_the_end_screen_hold_is_ten_seconds_by_default(self):
        """Asserted on the shipped parser line, not on a copy of the number."""
        source = (Path(__file__).resolve().parent / "civ6_play.py").read_text()
        self.assertIn('"--end-game-seconds", type=float, default=10.0', source)

    def test_the_hold_reaches_the_baked_mod_config(self):
        """⚠ A flag the mod never receives is a flag that does nothing. `civ6_play`
        bakes the config the Lua shim reads; the key has to be in it.

        Built from a namespace that answers None for anything not named here, so
        this stays about `EndGameSeconds` and does not become a second, drifting
        copy of every unrelated setting `build_config` happens to read.
        """
        class Defaults(SimpleNamespace):
            def __getattr__(self, name):    # only for attributes not set below
                return None

        config = civ6_play.build_config(
            Defaults(tag="t", game_mode=[], end_game_seconds=10.0,
                     difficulty="DIFFICULTY_SETTLER", map_size="MAPSIZE_SMALL",
                     speed="GAMESPEED_ONLINE", map="Continents.lua",
                     leader="LEADER_TRAJAN"))
        self.assertEqual(config["EndGameSeconds"], 10.0)

    def test_the_shim_gives_the_end_screen_its_own_clock(self):
        """The far end of the wire, asserted on the Lua that actually runs.

        ⚠ Order matters and is asserted: the era table can only SHORTEN a clock and
        the dialogue rule takes a `math.min`, so an end-screen line placed after the
        dialogue one would be clamped back to 0.25s and the hold would silently not
        happen.
        """
        lua = (Path(__file__).resolve().parent / "civ6_control" / "mod"
               / "CivvisControlAutoClose.lua").read_text()
        self.assertIn("local END_SECONDS = tonumber(cfg.EndGameSeconds) or 10.0;", lua)
        self.assertIn("local END_SCREENS = { EndGameMenu = true };", lua)
        end_at = lua.index("if END_SCREENS[NAME] then")
        era_at = lua.index("if ERA_SCREENS[NAME] then SECONDS = ERA_SECONDS; end")
        dialogue_at = lua.index('if NAME == "DiplomacyActionView"')
        self.assertLess(era_at, end_at, "the era clock must not overwrite the hold")
        self.assertLess(end_at, dialogue_at,
                        "a later math.min would clamp the hold back to 0.25s")

    def test_end_screens_declared_after_name_exists(self):
        """⚠ `ERA_SCREENS[nil]` reads as nil without complaint — that is exactly how
        the era clock went a whole project unapplied. The lookup must sit below the
        line that gives `NAME` a value."""
        lua = (Path(__file__).resolve().parent / "civ6_control" / "mod"
               / "CivvisControlAutoClose.lua").read_text()
        self.assertLess(lua.index('local NAME = "unknown";'),
                        lua.index("if END_SCREENS[NAME] then"))


class ExitConfirmationTests(unittest.TestCase):
    """★★★★★ THE POLITE QUIT ASKS A QUESTION AND NOTHING WAS ANSWERING IT.

    `civ6_env.request_macos_quit()` clicks *Quit Civilization VI* in the game's
    own menu. From inside a game or the Create Game screen that raises an
    in-engine modal — EXIT TO DESKTOP / OK · Cancel — rather than exiting. The
    SIGTERM that follows cannot get through a modal and `quit_game` rightly
    will not escalate to SIGKILL, so the process sits there and the supervisor
    reports `LANE STALLED ... it needs an operator`. It needed one twice on
    2026-09-10 and both times the fix was one click.
    """

    BOUNDS = (0, 33, 864, 542)

    def _confirm(self, points):
        clicks = []

        def labels(shot, label, bounds, strip=None):
            return points.get(label, [])

        with mock.patch.object(civ6_play, "game_window", return_value=self.BOUNDS), \
             mock.patch.object(civ6_play, "screenshot", return_value=True), \
             mock.patch.object(civ6_play, "_observed_label_points", labels), \
             mock.patch.object(civ6_play, "focus_game"), \
             mock.patch.object(civ6_play, "click_at",
                               side_effect=lambda x, y: clicks.append((x, y))):
            answered = civ6_play.confirm_exit_dialog()
        return answered, clicks

    def test_ok_is_cancel_mirrored_about_the_heading(self):
        """⚠⚠ OK CANNOT BE FOUND BY OCR — the readers demand an exact match
        under ten characters and `OK` is two. These are real coordinates from
        the two live stalls: heading x=433 with Cancel (480, 334) gives
        (386, 334), and heading x=431 gives (382, 334). Both exited the game.
        `(385 + 480) / 2 = 432.5` lands on the heading, which is what makes the
        mirror a rule rather than a lucky constant."""
        for heading_x, expected in ((433, 386), (431, 382)):
            with self.subTest(heading_x=heading_x):
                answered, clicks = self._confirm({
                    "Exit To Desktop": [(heading_x, 294)],
                    "Cancel": [(480, 334)],
                })
                self.assertTrue(answered)
                self.assertEqual(clicks, [(expected, 334)])

    def test_no_dialog_means_no_click(self):
        for points in ({}, {"Exit To Desktop": [(433, 294)]}, {"Cancel": [(480, 334)]}):
            with self.subTest(points=sorted(points)):
                answered, clicks = self._confirm(points)
                self.assertFalse(answered)
                self.assertEqual(clicks, [])

    def test_a_mirror_outside_the_game_window_is_not_this_dialog(self):
        """Cancel far to the left of the heading mirrors to a point off the
        window. That is not a symmetric dialog, so nothing is clicked."""
        answered, clicks = self._confirm({
            "Exit To Desktop": [(60, 294)],
            "Cancel": [(840, 334)],
        })
        self.assertFalse(answered)
        self.assertEqual(clicks, [])

    def test_an_unreadable_frame_is_not_a_guessed_click(self):
        with mock.patch.object(civ6_play, "game_window", return_value=self.BOUNDS), \
             mock.patch.object(civ6_play, "screenshot", return_value=False), \
             mock.patch.object(civ6_play, "click_at") as click:
            self.assertFalse(civ6_play.confirm_exit_dialog())
        click.assert_not_called()
        with mock.patch.object(civ6_play, "game_window", return_value=None), \
             mock.patch.object(civ6_play, "click_at") as click:
            self.assertFalse(civ6_play.confirm_exit_dialog())
        click.assert_not_called()


class MapPickerTests(unittest.TestCase):
    """★★★★★ THE MAP ROW OPENS A BROWSER, NOT A DROPDOWN.

    `set_dropdown` clicked the row and looked for the requested name in what it
    assumed was a short open list. What actually appears is a full panel titled
    `SELECT MAP`: filter tabs, a two-column scrolling grid of globe tiles with
    the map name captioned under each, and a `Select Map` button at the foot
    that commits. The browser opens on the alphabetical head of the roster, so
    `Pangaea` is several screens below the fold and no amount of retrying makes
    it visible. Measured live on run civvis-20260910T175742Z: three attempts,
    `requested option was not visible` each time, then a refusal and no game.
    """

    BOUNDS = (0, 33, 864, 542)

    def _drive(self, *, current, frames, commit=(432, 566),
               verified=("Pangaea.lua", (432, 300)), pages=None,
               capture_failures=()):
        """Run the picker against a scripted screen; return what it did.

        ``frames`` is one list of caption points per wheel step: an empty list
        is a frame the caption is not on. ``current`` is what the Create Game
        row reads before the browser opens.
        """
        clicks: list[tuple[int, int]] = []
        wheel: list[int] = []
        reads = [current] + ([verified] if verified else [None, None])
        frame = iter(frames)

        def picker_open(path, bounds):
            # Still in the browser unless the commit click has been sent.
            return commit is None or (432, 566) not in clicks

        # Each frame shows a different page unless a test says otherwise, so the
        # end-of-list stop does not fire in tests that are about something else.
        page = iter(pages if pages is not None
                    else (frozenset({f"page{n}"}) for n in range(1000)))

        def page_labels(path, bounds):
            try:
                return next(page)
            except StopIteration:
                return frozenset()

        def labels(path, bounds, label):
            self.assertNotIn(path.name, capture_failures,
                             "failed captures must not supply stale OCR")
            if label == "Select Map":
                return [(432, 120), commit] if commit else []
            if label == "Back":
                return [(700, 120)]
            try:
                return next(frame)
            except StopIteration:
                return []

        def current_value(path, bounds, name):
            return reads.pop(0) if reads else None

        with mock.patch.object(civ6_play, "screenshot",
                               side_effect=lambda path: path.name not in capture_failures), \
             mock.patch.object(civ6_play, "_map_picker_labels", labels), \
             mock.patch.object(civ6_play, "_labels_in_strip", return_value=[]), \
             mock.patch.object(civ6_play, "_map_picker_open", side_effect=picker_open), \
             mock.patch.object(civ6_play, "_map_picker_page_labels", page_labels), \
             mock.patch.object(civ6_play, "_setup_current_value", current_value), \
             mock.patch.object(civ6_play, "focus_game"), \
             mock.patch.object(civ6_play, "park_setup_pointer"), \
             mock.patch.object(civ6_play, "press_escape"), \
             mock.patch.object(civ6_play, "click_at",
                               side_effect=lambda x, y: clicks.append((x, y))), \
             mock.patch.object(civ6_play.macos_input, "move"), \
             mock.patch.object(civ6_play.macos_input, "scroll",
                               side_effect=wheel.append), \
             mock.patch.object(civ6_play.time, "sleep"):
            chosen = civ6_play.select_requested_map(
                self.BOUNDS, "Pangaea.lua", Path("/tmp"))
        return chosen, clicks, wheel

    def test_unreadable_commit_button_refuses_cleanly(self):
        # Native run 20260921T123659Z lost the chosen and recovery captures;
        # the missing commit button left the final refusal uninitialized.
        for failures in ((), ("map-picker-chosen.png",),
                         ("map-picker-chosen.png", "map-picker-parting.png")):
            with self.subTest(capture_failures=failures):
                chosen, clicks, _ = self._drive(
                    current=("Continents.lua", (432, 300)),
                    frames=[[(500, 430)]], commit=None,
                    capture_failures=failures)
                self.assertFalse(chosen)
                self.assertEqual(clicks, [(432, 300), (500, 430)]
                                 + ([] if "map-picker-parting.png" in failures
                                    else [(700, 120)]))

    def test_the_map_already_shown_never_opens_the_browser(self):
        """The fast path is the one that protects every other host. A run that
        wants the map the row already shows must not click anything at all —
        which is why enabling map selection cannot disturb a Continents host."""
        chosen, clicks, wheel = self._drive(
            current=("Pangaea.lua", (432, 300)), frames=[])
        self.assertTrue(chosen)
        self.assertEqual(clicks, [])
        self.assertEqual(wheel, [])

    def test_the_browser_is_walked_until_the_caption_appears(self):
        """Three empty frames, then the caption: the wheel steps three times,
        the caption is clicked, and the commit button after it."""
        chosen, clicks, wheel = self._drive(
            current=("Continents.lua", (432, 300)),
            frames=[[], [], [], [(500, 430)]])
        self.assertTrue(chosen)
        self.assertEqual(clicks, [(432, 300), (500, 430), (432, 566)])
        # One reset to the top of the roster, then one step per empty frame.
        self.assertEqual(wheel, [civ6_play.MAP_PICKER_SCROLL_RESET]
                         + [civ6_play.MAP_PICKER_SCROLL_AMOUNT] * 3)

    def test_the_roster_is_rewound_before_it_is_walked(self):
        """⚠ Firaxis retains the grid's scroll position between openings, so a
        retry can begin BELOW the wanted map and never reach it going down."""
        _, _, wheel = self._drive(current=("Continents.lua", (432, 300)),
                                  frames=[[(500, 430)]])
        self.assertEqual(wheel[0], civ6_play.MAP_PICKER_SCROLL_RESET)
        self.assertGreater(civ6_play.MAP_PICKER_SCROLL_RESET, 0, "rewind scrolls UP")
        self.assertLess(civ6_play.MAP_PICKER_SCROLL_AMOUNT, 0, "walking scrolls DOWN")

    def test_one_wheel_tick_per_step_because_a_tick_is_about_three_rows(self):
        """⚠⚠ THIS WAS -3 AND IT STEPPED CLEAN OVER THE MAP IT WANTED.

        Measured live on run civvis-20260910T182338Z: the rewind landed on the
        top of the roster and ONE -3 step landed on the very bottom — every
        later frame identical, the list already at its end. `Pangaea` lives
        exactly in the gap between Fractal and Seven Seas that the single step
        jumped, so it was never on any frame.

        A frame shows five rows and one tick moves about three of them, so
        consecutive frames overlap and no caption can hide between two.
        """
        self.assertEqual(civ6_play.MAP_PICKER_SCROLL_AMOUNT, -1)

    def test_the_walk_stops_when_the_grid_stops_moving(self):
        """A page that cannot move has nothing left to show. Without this the
        walk photographed the same bottom-of-list page twenty-three times and
        then reported a map it had genuinely never seen — which reads like
        flaky OCR rather than a wheel that overshot."""
        stuck = frozenset({"seven seas", "shuffle", "terra"})
        chosen, clicks, wheel = self._drive(
            current=("Continents.lua", (432, 300)),
            frames=[[] for _ in range(civ6_play.MAP_PICKER_SCROLL_STEPS)],
            pages=[frozenset({"top of list"}), stuck, stuck, stuck])
        self.assertFalse(chosen)
        # Rewind, then one step off the first page, then one off the repeat that
        # proved the list had settled. It stops there, not at step 24.
        self.assertEqual(len(wheel), 3)
        self.assertNotIn((500, 430), clicks)

    def test_a_caption_that_never_appears_is_refused_rather_than_guessed(self):
        """No tile is clicked and no coordinate is invented; the caller refuses
        to start, which is what kept a wrong map off the ledger."""
        chosen, clicks, wheel = self._drive(
            current=("Continents.lua", (432, 300)),
            frames=[[] for _ in range(civ6_play.MAP_PICKER_SCROLL_STEPS)])
        self.assertFalse(chosen)
        # The row click that opened the browser, then the Back control. No tile.
        self.assertEqual(clicks, [(432, 300), (700, 120)])
        self.assertEqual(len(wheel), civ6_play.MAP_PICKER_SCROLL_STEPS + 1)

    def test_a_commit_that_did_not_take_is_not_reported_as_success(self):
        """The panel can highlight a tile and commit nothing. The Create Game
        row is the only witness that counts."""
        chosen, clicks, _ = self._drive(
            current=("Continents.lua", (432, 300)),
            frames=[[(500, 430)]],
            verified=None)
        self.assertFalse(chosen)
        # Committed and back on Create Game, so `Back` is a different control
        # now and must not be clicked on the way out.
        self.assertNotIn((700, 120), clicks)

    def test_recovery_frame_can_verify_a_commit_after_capture_failures(self):
        # Native run 20260921T075909Z lost both commit-verification captures.
        # Its recovery frame showed Pangaea, but setup still backed out.
        for readable, browser_open, value, expected in (
            (True, False, "Pangaea.lua", True),
            (True, False, "Continents.lua", False),
            (True, False, None, False),
            (True, True, "Pangaea.lua", False),
            (False, False, "Pangaea.lua", False),
        ):
            with self.subTest(readable=readable, browser_open=browser_open, value=value):
                reads = []
                panel_out = {}

                def capture(path, **kwargs):
                    if path.name == "map-picker-selected.png":
                        return False
                    return readable if path.name == "map-picker-parting.png" else True

                def is_open(path, bounds):
                    self.assertNotEqual(path.name, "map-picker-selected.png",
                                        "do not OCR a failed capture")
                    return browser_open if path.name == "map-picker-parting.png" else True

                def current_value(path, bounds, name):
                    reads.append(path.name)
                    self.assertNotEqual(path.name, "map-picker-selected.png",
                                        "do not read stale pixels after capture failure")
                    if path.name == "map-picker-closed.png":
                        return ("Continents.lua", (432, 300))
                    self.assertTrue(readable)
                    self.assertFalse(browser_open, "a map caption is not a setup row")
                    return (value, (432, 300)) if value else None

                with mock.patch.object(civ6_play, "screenshot", side_effect=capture), \
                     mock.patch.object(civ6_play, "_map_picker_open", side_effect=is_open), \
                     mock.patch.object(civ6_play, "_setup_current_value", side_effect=current_value), \
                     mock.patch.object(civ6_play, "_map_picker_tile_point", return_value=(500, 430)), \
                     mock.patch.object(civ6_play, "_map_picker_commit_point", return_value=(432, 566)), \
                     mock.patch.object(civ6_play, "_map_picker_labels", return_value=[(700, 120)]), \
                     mock.patch.object(civ6_play, "focus_game"), \
                     mock.patch.object(civ6_play, "park_setup_pointer"), \
                     mock.patch.object(civ6_play, "click_at") as click, \
                     mock.patch.object(civ6_play.macos_input, "move"), \
                     mock.patch.object(civ6_play.macos_input, "scroll"), \
                     mock.patch.object(civ6_play.time, "sleep"):
                    result = civ6_play.select_requested_map(
                        self.BOUNDS, "Pangaea.lua", Path("/tmp"), panel_out=panel_out)
                self.assertEqual(result, expected)
                self.assertEqual(panel_out, {"shot": Path("/tmp/map-picker-parting.png")}
                                 if expected else {})
                self.assertEqual("map-picker-parting.png" in reads,
                                 readable and not browser_open)
                expected_clicks = [mock.call(432, 300), mock.call(500, 430), mock.call(432, 566)]
                if readable and browser_open:
                    expected_clicks.append(mock.call(700, 120))
                self.assertEqual(click.call_args_list, expected_clicks)

    def test_a_lone_heading_is_never_taken_for_the_commit_button(self):
        """⚠⚠ "LOWEST WINS" IS ONLY RIGHT WHILE BOTH ARE LEGIBLE.

        On run civvis-20260910T184530Z only the heading was read — the button is
        small and sits BELOW the grid crop, so only the 1x full-desktop pass can
        reach it and that pass missed it. The lowest of one match is the
        heading; the click landed on the title, the browser never closed, and
        the run reported `Pangaea was committed but the row still reads
        Lakes.lua`. Position decides now, not order.
        """
        with mock.patch.object(civ6_play, "_map_picker_labels",
                               return_value=[(431, 122)]), \
             mock.patch.object(civ6_play, "_labels_in_strip", return_value=[]):
            self.assertIsNone(
                civ6_play._map_picker_commit_point(Path("/tmp/x.png"), self.BOUNDS))

    def test_the_commit_button_is_found_in_the_panels_foot(self):
        """The button reads reliably only in its own enlarged crop, which the
        grid crop cannot cover: it is at ~0.98 of the window and the grid strip
        stops at 0.94. Real coordinates from the live frames."""
        with mock.patch.object(civ6_play, "_map_picker_labels",
                               return_value=[(431, 122)]), \
             mock.patch.object(civ6_play, "_labels_in_strip",
                               return_value=[(432, 566)]):
            self.assertEqual(
                civ6_play._map_picker_commit_point(Path("/tmp/x.png"), self.BOUNDS),
                (432, 566))
        # The foot threshold separates them: 122 is 0.16 of the window, 566 is 0.98.
        y, h = self.BOUNDS[1], self.BOUNDS[3]
        self.assertLess((122 - y) / h, civ6_play.MAP_PICKER_COMMIT_MIN_Y)
        self.assertGreater((566 - y) / h, civ6_play.MAP_PICKER_COMMIT_MIN_Y)

    def test_the_row_is_not_read_through_a_browser_that_is_still_open(self):
        """⚠⚠ With the panel up there is no `Choose Map Type` heading on screen,
        so `_setup_current_value` falls through to its overlapping band fallback
        and returns a TILE CAPTION. That is how a run with nothing committed
        reported the row as `Lakes.lua`."""
        reads = []

        def never_closes(path, bounds):
            return True

        def current_value(path, bounds, name):
            reads.append(path.name)
            return ("Lakes.lua", (432, 219))

        with mock.patch.object(civ6_play, "screenshot", return_value=True), \
             mock.patch.object(civ6_play, "_map_picker_labels",
                               side_effect=lambda p, b, l: {"Select Map": [(432, 566)],
                                                            "Back": [(700, 120)]}.get(l, [])), \
             mock.patch.object(civ6_play, "_map_picker_tile_point",
                               return_value=(500, 430)), \
             mock.patch.object(civ6_play, "_map_picker_commit_point",
                               return_value=(432, 566)), \
             mock.patch.object(civ6_play, "_map_picker_open", never_closes), \
             mock.patch.object(civ6_play, "_setup_current_value",
                               side_effect=[("Continents.lua", (432, 300))] + [None] * 8), \
             mock.patch.object(civ6_play, "focus_game"), \
             mock.patch.object(civ6_play, "park_setup_pointer"), \
             mock.patch.object(civ6_play, "press_escape"), \
             mock.patch.object(civ6_play, "click_at"), \
             mock.patch.object(civ6_play.macos_input, "move"), \
             mock.patch.object(civ6_play.macos_input, "scroll"), \
             mock.patch.object(civ6_play.time, "sleep"):
            self.assertFalse(civ6_play.select_requested_map(
                self.BOUNDS, "Pangaea.lua", Path("/tmp")))
        # The verification frames were never handed to the row reader.
        self.assertNotIn("map-picker-selected.png", reads)

    def test_the_commit_button_is_the_lowest_select_map_on_screen(self):
        """⚠⚠ THE HEADING AND THE BUTTON CARRY THE SAME WORDS. `SELECT MAP`
        titles the panel and `Select Map` commits it, and `_normalized_label`
        casefolds both to one string — so taking the first match clicks the
        heading, which does nothing, and the game never starts."""
        with mock.patch.object(civ6_play, "_map_picker_labels",
                               return_value=[(432, 120), (432, 566), (432, 300)]), \
             mock.patch.object(civ6_play, "_labels_in_strip", return_value=[]):
            self.assertEqual(
                civ6_play._map_picker_commit_point(Path("/tmp/x.png"), self.BOUNDS),
                (432, 566))
        with mock.patch.object(civ6_play, "_map_picker_labels", return_value=[]), \
             mock.patch.object(civ6_play, "_labels_in_strip", return_value=[]):
            self.assertIsNone(
                civ6_play._map_picker_commit_point(Path("/tmp/x.png"), self.BOUNDS))

    def test_the_map_info_pane_is_not_mistaken_for_a_tile(self):
        """⚠⚠ THE SELECTED MAP'S NAME IS ON SCREEN TWICE — the grid captions it
        under its globe and the read-only `Map Info` pane captions it again.

        These are the real coordinates: on the live frame from run
        civvis-20260910T175742Z, `Continents` came back as (585, 223) — the info
        pane — and (432, 292) — the tile — with the PANE FIRST. Clicking the
        first match selects nothing, and the walk would give up on a map that
        was on screen the whole time.
        """
        with mock.patch.object(civ6_play, "_map_picker_labels",
                               return_value=[(585, 223), (432, 292)]):
            self.assertEqual(
                civ6_play._map_picker_tile_point(Path("/tmp/x.png"), self.BOUNDS,
                                                 "Continents"),
                (432, 292))
        # A name only in the pane is not a tile that can be clicked.
        with mock.patch.object(civ6_play, "_map_picker_labels",
                               return_value=[(585, 223)]):
            self.assertIsNone(
                civ6_play._map_picker_tile_point(Path("/tmp/x.png"), self.BOUNDS,
                                                 "Continents"))

    def test_one_select_map_label_is_not_enough_to_call_the_browser_open(self):
        """A single match cannot separate a live panel from one stray label, so
        the panel is only 'open' on two matches or on its own filter tab."""
        def labels(path, bounds, label):
            return {"Select Map": [(432, 120)], "All Maps": []}.get(label, [])

        with mock.patch.object(civ6_play, "_map_picker_labels", labels):
            self.assertFalse(civ6_play._map_picker_open(Path("/tmp/x.png"), self.BOUNDS))

        def both(path, bounds, label):
            return {"Select Map": [(432, 120), (432, 566)]}.get(label, [])

        with mock.patch.object(civ6_play, "_map_picker_labels", both):
            self.assertTrue(civ6_play._map_picker_open(Path("/tmp/x.png"), self.BOUNDS))

        def tab(path, bounds, label):
            return {"All Maps": [(500, 150)]}.get(label, [])

        with mock.patch.object(civ6_play, "_map_picker_labels", tab):
            self.assertTrue(civ6_play._map_picker_open(Path("/tmp/x.png"), self.BOUNDS))


class MapSelectionTests(unittest.TestCase):
    """★★★★★ THE MAP WAS THE ONE LOBBY ROW THE PANEL NEVER SET.

    `MapScript` in the baked config is ignored — the FrontEnd context that reads
    it never loads on this install — so a game plays what the Create Game panel
    says, and the panel was never told. Every run was Continents, on which a seat
    can start ALONE: one reached turn 118 with `met = 0` and first contact at
    turn 130, far too late for a domination lane that needs three capitals.

    An earlier attempt clicked a guessed row index, broke setup outright (four
    attempts, no `seat` event) and was reverted with two conditions written down:
    OCR the dropdown rows, or read the selection back before Start Game.
    `set_dropdown` does both for every row, so the map goes through the same
    verified path as difficulty, size and speed — no special case, and no
    special refusal.
    """

    @staticmethod
    def _args(**changes):
        values = dict(difficulty="DIFFICULTY_EMPEROR", map="Pangaea.lua",
                      map_size="MAPSIZE_TINY", speed="GAMESPEED_STANDARD",
                      leader="LEADER_SIMON_BOLIVAR")
        values.update(changes)
        return SimpleNamespace(**values)

    def _rows_driven(self, args):
        """The (row, value) pairs `configure_and_start` drives, in order.

        The leader step answers False so the call stops immediately after the
        dropdown loop: this is about which rows are set, not about the rest of
        the Create Game flow.
        """
        driven = []

        def record(bounds, name, value, run_dir, panel=None, panel_out=None):
            driven.append((name, value))
            return True

        def record_map(bounds, value, run_dir, panel=None, panel_out=None):
            driven.append(("map_type", value))
            return True

        with mock.patch.object(civ6_play, "set_dropdown", record), \
             mock.patch.object(civ6_play, "select_requested_map", record_map), \
             mock.patch.object(civ6_play, "select_requested_leader",
                               return_value=False):
            started = civ6_play.configure_and_start(
                (0, 0, 864, 528), args, Path("/tmp"))
        self.assertFalse(started)
        return driven

    def test_the_requested_map_is_driven_like_every_other_setup_row(self):
        self.assertIn(("map_type", "Pangaea.lua"), self._rows_driven(self._args()))

    def test_the_map_is_chosen_before_the_size_it_constrains(self):
        """The size list is the one the chosen script offers, so the size is
        verified against the final map rather than against the outgoing one."""
        rows = [name for name, _ in self._rows_driven(self._args())]
        self.assertLess(rows.index("map_type"), rows.index("map_size"))

    def test_a_non_default_map_is_no_longer_refused_outright(self):
        """The refusal this replaces returned False before touching the panel,
        so `--map Pangaea.lua` could not start a game at all."""
        self.assertEqual(len(self._rows_driven(self._args())), 4)
        source = (Path(civ6_play.__file__)).read_text(encoding="utf-8")
        self.assertNotIn("map selection is disabled pending verification", source)

    def test_the_map_the_game_generated_is_what_makes_a_seat_configured(self):
        """The check on the far side of the click: the mod reports
        `MapConfiguration.GetScript()` and a seat that generated another script
        is not `configured`, so a missed selection ends the attempt instead of
        quietly playing the wrong world for three hours."""
        args = self._args(game_mode=[], ruleset="RULESET_EXPANSION_2")
        seat = {"difficulty": "DIFFICULTY_EMPEROR", "size": "MAPSIZE_TINY",
                "speed": "GAMESPEED_STANDARD", "map": "Pangaea.lua",
                "leader": "LEADER_SIMON_BOLIVAR", "modes": [],
                "ruleset": "RULESET_EXPANSION_2"}
        self.assertTrue(civ6_play.seat_matches_requested(seat, args)[0])
        self.assertFalse(civ6_play.seat_matches_requested(
            {**seat, "map": "Continents.lua"}, args)[0])

    def test_the_command_line_refuses_a_map_the_panel_cannot_be_driven_to(self):
        """Rejected at argparse, where the cost is a message — not inside
        `set_dropdown`, minutes into a launched game."""
        self.assertIn("Pangaea.lua", civ6_play.OPTIONS["map_type"])
        stderr = io.StringIO()
        with mock.patch.object(sys, "stderr", stderr), \
                self.assertRaises(SystemExit) as refused:
            civ6_play.main(["--map", "Atlantis.lua"])
        self.assertEqual(refused.exception.code, 2)
        self.assertIn("--map", stderr.getvalue())


class DialogueCloseConfigTests(unittest.TestCase):
    @staticmethod
    def _config(dialogue_seconds):
        class Defaults(SimpleNamespace):
            def __getattr__(self, name):
                return None

        return civ6_play.build_config(
            Defaults(tag="t", game_mode=[], dialogue_seconds=dialogue_seconds,
                     difficulty="DIFFICULTY_SETTLER", map_size="MAPSIZE_SMALL",
                     speed="GAMESPEED_ONLINE", map="Continents.lua",
                     leader="LEADER_TRAJAN"))

    def test_dialogue_timer_reaches_the_baked_config(self):
        self.assertEqual(self._config(0.25)["DialogueSeconds"], 0.25)

    def test_dialogue_timer_cannot_be_configured_past_two_seconds(self):
        self.assertEqual(self._config(9.0)["DialogueSeconds"], 2.0)
        self.assertEqual(self._config(-1.0)["DialogueSeconds"], 0.0)

    def test_the_shim_waits_for_fade_in_without_spending_close_attempts(self):
        lua = (Path(__file__).resolve().parent / "civ6_control" / "mod"
               / "CivvisControlAutoClose.lua").read_text()
        launcher = (Path(__file__).resolve().parent / "civ6_play.py").read_text()
        self.assertIn('"--dialogue-seconds", type=float, default=0.25', launcher)
        self.assertIn("local MAX_DIALOGUE_SECONDS = 2.0;", lua)
        self.assertIn("local DIALOGUE_READY_RETRY_SECONDS = 0.05;", lua)
        self.assertIn("Controls.BlackFadeAnim:IsStopped()", lua)
        self.assertIn("Controls.TradePanelFade:IsStopped()", lua)
        self.assertIn("and not dialogueReady()", lua)
        self.assertIn(
            "math.min(SECONDS, math.max(0, DIALOGUE_SECONDS), MAX_DIALOGUE_SECONDS)",
            lua,
        )


class DealSessionConfigTests(unittest.TestCase):
    """Unattended play uses non-modal deals unless a run opts in explicitly."""

    @staticmethod
    def _config(**changes):
        class Defaults(SimpleNamespace):
            def __getattr__(self, name):
                return None

        return civ6_play.build_config(
            Defaults(tag="t", game_mode=[], dialogue_seconds=0.25,
                     difficulty="DIFFICULTY_SETTLER", map_size="MAPSIZE_SMALL",
                     speed="GAMESPEED_ONLINE", map="Continents.lua",
                     leader="LEADER_TRAJAN", **changes))

    def test_ordinary_play_keeps_direct_deals_by_default(self):
        self.assertIs(self._config()["DealSessions"], False)

    def test_a_peace_hold_reaches_the_baked_config(self):
        self.assertEqual(self._config()["DealSessionPeaceQuarantine"], "")
        self.assertEqual(
            self._config(deal_session_peace_quarantine=["3:47", "5:60"])
            ["DealSessionPeaceQuarantine"], "3:47,5:60")
        args = civ6_play.build_parser().parse_args(
            ["--deal-session-peace-quarantine", "03:047"])
        self.assertEqual(args.deal_session_peace_quarantine, ["3:47"])
        source = (Path(__file__).resolve().parent / "civ6_play.py").read_text()
        self.assertIn('ap.add_argument("--deal-session-peace-quarantine", '
                      'dest="deal_session_peace_quarantine",', source)
        self.assertIn("cfg.DealSessionPeaceQuarantine", (
            Path(__file__).resolve().parent / "civ6_control" / "mod"
            / "CivvisControlAgent.lua").read_text())

    def test_a_deal_session_quarantine_reaches_the_baked_config(self):
        self.assertEqual(self._config()["DealSessionQuarantine"], "")
        self.assertEqual(
            self._config(deal_session_quarantine=["5:164", "1:150"])["DealSessionQuarantine"],
            "5:164,1:150")
        self.assertEqual(civ6_play.deal_session_quarantine(" 05:0164 "), "5:164")
        for bad in ("5", "5:", ":164", "five:164", "5:-1", "5:164:2", ""):
            with self.assertRaises(civ6_play.argparse.ArgumentTypeError, msg=bad):
                civ6_play.deal_session_quarantine(bad)
        source = (Path(__file__).resolve().parent / "civ6_play.py").read_text()
        self.assertIn('ap.add_argument("--deal-session-quarantine", '
                      'dest="deal_session_quarantine",', source)

    def test_the_deferred_deal_question_is_opt_in(self):
        self.assertIs(self._config()["DealAskOnTick"], False)
        self.assertIs(self._config(deal_ask_on_tick=True)["DealAskOnTick"], True)
        source = (Path(__file__).resolve().parent / "civ6_play.py").read_text()
        self.assertIn('ap.add_argument("--deal-ask-on-tick", dest="deal_ask_on_tick",', source)

    def test_declining_a_refusal_left_on_the_deal_screen_is_opt_in(self):
        self.assertIs(self._config()["DealCounterRefuse"], False)
        self.assertIs(self._config(deal_counter_refuse=True)["DealCounterRefuse"], True)
        source = (Path(__file__).resolve().parent / "civ6_play.py").read_text()
        self.assertIn('ap.add_argument("--deal-counter-refuse", dest="deal_counter_refuse",',
                      source)

    def test_proposing_a_priced_luxury_refusal_is_opt_in_and_recorded(self):
        self.assertIs(self._config()["LuxuryQuoteProposals"], False)
        self.assertIs(self._config(luxury_quote_proposals=True)["LuxuryQuoteProposals"], True)
        source = (Path(__file__).resolve().parent / "civ6_play.py").read_text()
        self.assertIn('ap.add_argument("--luxury-quote-proposals", dest="luxury_quote_proposals",',
                      source)
        # Each game's summary says which arm it played, in both summary writers.
        self.assertEqual(source.count(
            '"LuxuryQuoteProposals": getattr(args, "luxury_quote_proposals", False),'), 2)

    def test_withdrawing_an_unanswered_proposal_is_opt_in_and_recorded(self):
        self.assertIs(self._config()["UnansweredProposalWithdraw"], False)
        self.assertIs(self._config(unanswered_proposal_withdraw=True)
                      ["UnansweredProposalWithdraw"], True)
        source = (Path(__file__).resolve().parent / "civ6_play.py").read_text()
        self.assertIn('ap.add_argument("--unanswered-proposal-withdraw", '
                      'dest="unanswered_proposal_withdraw",', source)
        # Each game's summary says which arm it played, in both summary writers.
        self.assertEqual(source.count(
            '"UnansweredProposalWithdraw": getattr(args, "unanswered_proposal_withdraw", False),'),
            2)

    def test_joining_the_diplomatic_victory_winner_is_opt_in_and_recorded(self):
        self.assertIs(self._config()["DvJoinWinner"], False)
        self.assertIs(self._config(dv_join_winner=True)["DvJoinWinner"], True)
        source = (Path(__file__).resolve().parent / "civ6_play.py").read_text()
        self.assertIn('ap.add_argument("--dv-join-winner", dest="dv_join_winner", '
                      'action="store_true",', source)
        # Each game's summary says which arm it played, in both summary writers.
        self.assertEqual(source.count(
            '"DvJoinWinner": getattr(args, "dv_join_winner", False),'), 2)

    def test_joining_the_congress_plurality_is_opt_in_and_recorded(self):
        self.assertIs(self._config()["WcJoinPlurality"], False)
        self.assertIs(self._config(wc_join_plurality=True)["WcJoinPlurality"], True)
        source = (Path(__file__).resolve().parent / "civ6_play.py").read_text()
        self.assertIn('ap.add_argument("--wc-join-plurality", dest="wc_join_plurality", '
                      'action="store_true",', source)
        # Each game's summary says which arm it played, in both summary writers.
        self.assertEqual(source.count(
            '"WcJoinPlurality": getattr(args, "wc_join_plurality", False),'), 2)

    def test_carrying_the_tie_is_opt_in_and_recorded(self):
        self.assertIs(self._config()["WcCarryTie"], False)
        self.assertIs(self._config(wc_carry_tie=True)["WcCarryTie"], True)
        source = (Path(__file__).resolve().parent / "civ6_play.py").read_text()
        self.assertIn('ap.add_argument("--wc-carry-tie", dest="wc_carry_tie", '
                      'action="store_true",', source)
        self.assertEqual(source.count(
            '"WcCarryTie": getattr(args, "wc_carry_tie", False),'), 2)

    def test_carrying_an_offered_target_is_opt_in_and_recorded(self):
        self.assertIs(self._config()["WcCarryOffered"], False)
        self.assertIs(self._config(wc_carry_offered=True)["WcCarryOffered"], True)
        source = (Path(__file__).resolve().parent / "civ6_play.py").read_text()
        self.assertIn('ap.add_argument("--wc-carry-offered", dest="wc_carry_offered", '
                      'action="store_true",', source)
        self.assertEqual(source.count(
            '"WcCarryOffered": getattr(args, "wc_carry_offered", False),'), 2)

    def test_joining_the_competitions_is_opt_in_and_recorded(self):
        self.assertIs(self._config()["WcJoinCompetitions"], False)
        self.assertIs(self._config(wc_join_competitions=True)["WcJoinCompetitions"], True)
        source = (Path(__file__).resolve().parent / "civ6_play.py").read_text()
        self.assertIn('ap.add_argument("--wc-join-competitions", dest="wc_join_competitions", '
                      'action="store_true",', source)
        self.assertEqual(source.count(
            '"WcJoinCompetitions": getattr(args, "wc_join_competitions", False),'), 2)

    def test_the_military_edge_is_opt_in_and_recorded(self):
        self.assertIs(self._config()["WcMilitaryEdge"], False)
        self.assertIs(self._config(wc_military_edge=True)["WcMilitaryEdge"], True)
        source = (Path(__file__).resolve().parent / "civ6_play.py").read_text()
        self.assertIn('ap.add_argument("--wc-military-edge", dest="wc_military_edge", '
                      'action="store_true",', source)
        self.assertEqual(source.count(
            '"WcMilitaryEdge": getattr(args, "wc_military_edge", False),'), 2)

    def test_the_cast_priced_claim_is_opt_in_and_recorded(self):
        self.assertIs(self._config()["DvClaimCast"], False)
        self.assertIs(self._config(dv_claim_cast=True)["DvClaimCast"], True)
        source = (Path(__file__).resolve().parent / "civ6_play.py").read_text()
        self.assertIn('ap.add_argument("--dv-claim-cast", dest="dv_claim_cast", '
                      'action="store_true",', source)
        self.assertEqual(source.count(
            '"DvClaimCast": getattr(args, "dv_claim_cast", False),'), 2)

    def test_the_diplomatic_victory_join_is_opt_in_and_recorded(self):
        self.assertIs(self._config()["DvJoinCast"], False)
        self.assertIs(self._config(dv_join_cast=True)["DvJoinCast"], True)
        source = (Path(__file__).resolve().parent / "civ6_play.py").read_text()
        self.assertIn('ap.add_argument("--dv-join-cast", dest="dv_join_cast", '
                      'action="store_true",', source)
        self.assertEqual(source.count(
            '"DvJoinCast": getattr(args, "dv_join_cast", False),'), 2)

    def test_joining_the_cast_votes_is_opt_in_and_recorded(self):
        self.assertIs(self._config()["WcJoinCast"], False)
        self.assertIs(self._config(wc_join_cast=True)["WcJoinCast"], True)
        source = (Path(__file__).resolve().parent / "civ6_play.py").read_text()
        self.assertIn('ap.add_argument("--wc-join-cast", dest="wc_join_cast", '
                      'action="store_true",', source)
        # Each game's summary says which arm it played, in both summary writers.
        self.assertEqual(source.count(
            '"WcJoinCast": getattr(args, "wc_join_cast", False),'), 2)

    def test_civvis_decider_keeps_non_modal_deals_by_default(self):
        self.assertIs(self._config(civvis_decides=True)["DealSessions"], False)

    def test_interactive_deal_sessions_can_be_explicitly_enabled(self):
        self.assertIs(self._config(deal_sessions=True)["DealSessions"], True)
        source = (Path(__file__).resolve().parent / "civ6_play.py").read_text()
        self.assertIn('ap.add_argument("--deal-sessions", dest="deal_sessions",', source)

    def test_peace_can_use_sessions_without_spending_them_on_sales(self):
        self.assertEqual(self._config(deal_sessions="peace")["DealSessions"], "peace")
        source = (Path(__file__).resolve().parent / "civ6_play.py").read_text()
        self.assertIn('ap.add_argument("--peace-deal-sessions", dest="deal_sessions",', source)
        self.assertEqual(self._config(deal_sessions="trade")["DealSessions"], "trade")
        self.assertIn('ap.add_argument("--trade-deal-sessions", dest="deal_sessions",', source)

    def test_civvis_decider_can_explicitly_opt_out(self):
        self.assertIs(
            self._config(civvis_decides=True, deal_sessions=False)["DealSessions"],
            False,
        )
        source = (Path(__file__).resolve().parent / "civ6_play.py").read_text()
        self.assertIn('ap.add_argument("--no-deal-sessions", dest="deal_sessions",', source)


class CounterResolutionConfigTests(unittest.TestCase):
    """⚠ A flag the mod never receives is a flag that does nothing."""

    @staticmethod
    def _config(**changes):
        class Defaults(SimpleNamespace):
            def __getattr__(self, name):
                return None

        return civ6_play.build_config(
            Defaults(tag="t", game_mode=[],
                     difficulty="DIFFICULTY_SETTLER", map_size="MAPSIZE_SMALL",
                     speed="GAMESPEED_ONLINE", map="Continents.lua",
                     leader="LEADER_TRAJAN", **changes))

    def test_both_keys_reach_the_baked_config(self) -> None:
        cfg = self._config(counter_resolutions=True, counter_resolution_bar=60.0)
        self.assertIs(cfg["CounterResolutions"], True)
        self.assertEqual(cfg["CounterResolutionBar"], 60.0)

    def test_the_withheld_arm_reaches_the_config_too(self) -> None:
        cfg = self._config(counter_resolutions=False, counter_resolution_bar=60.0)
        self.assertIs(cfg["CounterResolutions"], False)


class SettlerEscortCapSyncConfigTests(unittest.TestCase):
    """The host protects an unambiguously stacked settler by default."""

    @staticmethod
    def _config(**changes):
        class Defaults(SimpleNamespace):
            def __getattr__(self, name):
                return None

        return civ6_play.build_config(
            Defaults(tag="t", game_mode=[],
                     difficulty="DIFFICULTY_SETTLER", map_size="MAPSIZE_SMALL",
                     speed="GAMESPEED_ONLINE", map="Continents.lua",
                     leader="LEADER_TRAJAN", **changes))

    def test_the_safe_default_and_explicit_opt_out_reach_the_mod(self) -> None:
        self.assertIs(self._config(settler_escort_cap_sync=False)
                      ["SettlerEscortCapSync"], False)
        self.assertIs(self._config(settler_escort_cap_sync=True)
                      ["SettlerEscortCapSync"], True)

    def test_the_cli_declares_a_safe_default_and_preserves_the_opt_out(self) -> None:
        source = (Path(__file__).resolve().parent / "civ6_play.py").read_text()
        self.assertIn('ap.add_argument("--settler-escort-cap-sync", dest="settler_escort_cap_sync",\n'
                      '                    action="store_true", default=True,', source)
        self.assertIn('ap.add_argument("--no-settler-escort-cap-sync", dest="settler_escort_cap_sync",\n'
                      '                    action="store_false",', source)


class PeaceDeterrenceConfigTests(unittest.TestCase):
    """⚠ A flag the mod never receives is a flag that does nothing (#1098's
    lesson): the key has to reach the baked config, and the Lua has to read it.
    """

    @staticmethod
    def _config(**changes):
        class Defaults(SimpleNamespace):
            def __getattr__(self, name):
                return None

        return civ6_play.build_config(
            Defaults(tag="t", game_mode=[],
                     difficulty="DIFFICULTY_SETTLER", map_size="MAPSIZE_SMALL",
                     speed="GAMESPEED_ONLINE", map="Continents.lua",
                     leader="LEADER_TRAJAN", **changes))

    def test_the_flag_reaches_the_baked_mod_config(self):
        self.assertIs(self._config(peace_deterrence=True)["PeaceDeterrence"], True)
        self.assertIs(self._config(peace_deterrence=False)["PeaceDeterrence"], False)

    def test_the_lua_gate_is_bounded_and_withholdable(self):
        lua = (Path(__file__).resolve().parent / "civ6_control" / "mod"
               / "CivvisControlAgent.lua").read_text()
        self.assertIn("if cfg.PeaceDeterrence and not atWar and strongestMet > 0", lua)
        self.assertIn("and ourStrength * 2 < strongestMet then", lua)
        # Bounded: unlike the losingWar lift, deterrence stays under ArmyCap.
        gate = lua.split("if cfg.PeaceDeterrence and not atWar", 1)[1]
        gate = gate.split("-- ★★★ A BATTERING RAM", 1)[0]
        self.assertIn("math.min((counts.military or 0) + 2,", gate)
        self.assertIn("cfg.ArmyCap or ((cfg.WarArmy or 4) + 6)));", gate)
        # And the strength it weighs is met-gated, war or peace.
        self.assertIn("try(function() return diplomacy:HasMet(otherId); end, false)", lua)
        self.assertIn("return atWar, ours, worst, strongestMet;", lua)


class VisualPopupCaptureFailureTests(unittest.TestCase):
    @needs_pillow
    def test_live_deal_offer_is_refused(self) -> None:
        fixture = Path(__file__).resolve().parent / "fixtures" / "deal_refuse_live.jpg"
        with civ6_play.popup_clear._image_library().open(fixture) as image:
            frame = image.convert("RGB")
        rect = (0, 0, 864, 542)
        with patch.object(civ6_play, "game_window", return_value=rect), \
             patch.object(civ6_play, "focus_game"), \
             patch.object(civ6_play.time, "sleep"), \
             patch.object(civ6_play.popup_clear, "capture", return_value=(frame, 2)), \
             patch.object(civ6_play.popup_clear, "held_click") as click:
            result = civ6_play.dismiss_visually_confirmed_popup()
        self.assertEqual(result, (True, "confirmed deal button"))
        click.assert_called_once_with((418, 206), rect, 2)

    def test_rescue_saves_and_classifies_one_frame(self) -> None:
        frame = mock.Mock()
        frame.size = (1728, 1084)
        rect = (864, 33, 864, 542)
        target = (800, 400)
        with patch.object(civ6_play, "game_window", return_value=rect), \
             patch.object(civ6_play, "focus_game"), \
             patch.object(civ6_play.time, "sleep"), \
             patch.object(civ6_play.popup_clear, "capture", return_value=(frame, 2)) as capture, \
             patch.object(civ6_play.popup_clear, "classify", return_value=("notice", [target], 0)) as classify, \
             patch.object(civ6_play.popup_clear, "click_target", return_value=target), \
             patch.object(civ6_play.popup_clear, "held_click") as click:
            result = civ6_play.dismiss_visually_confirmed_popup(diagnostic_path=Path("frame.png"))
        self.assertEqual(result, (True, "confirmed notice button"))
        capture.assert_called_once_with(rect)
        frame.save.assert_called_once_with(Path("frame.png"))
        classify.assert_called_once_with(frame)
        click.assert_called_once_with(target, rect, 2)

    def test_diagnostic_write_failure_does_not_prevent_safe_classification(self) -> None:
        frame = mock.Mock()
        frame.save.side_effect = OSError("disk full")
        with patch.object(civ6_play, "game_window", return_value=(0, 0, 864, 542)), \
             patch.object(civ6_play, "focus_game"), \
             patch.object(civ6_play.time, "sleep"), \
             patch.object(civ6_play.popup_clear, "capture", return_value=(frame, 2)), \
             patch.object(civ6_play.popup_clear, "classify", return_value=("map", [], 0)) as classify, \
             patch.object(civ6_play.popup_clear, "held_click") as click:
            result = civ6_play.dismiss_visually_confirmed_popup(diagnostic_path=Path("frame.png"))
        self.assertEqual(result, (False, "no safe visible dialogue (map)"))
        classify.assert_called_once_with(frame)
        click.assert_not_called()

    def test_transient_popup_capture_miss_leaves_the_game_controller_alive(self) -> None:
        """A blank ScreenCaptureKit frame is not a reason to end a live game."""
        with patch.object(civ6_play, "game_window", return_value=(0, 0, 864, 542)), \
             patch.object(civ6_play, "focus_game") as focus, \
             patch.object(civ6_play.time, "sleep") as sleep, \
             patch.object(civ6_play.popup_clear, "capture",
                          side_effect=civ6_play.macos_capture.CaptureUnavailable(
                              "CoreGraphics capture returned no image")) as capture, \
             patch.object(civ6_play.popup_clear, "classify") as classify, \
             patch.object(civ6_play.popup_clear, "held_click") as click:
            self.assertEqual(
                civ6_play.dismiss_visually_confirmed_popup(),
                (False, "popup capture unavailable"),
            )

        focus.assert_called_once_with(civ6_play.GAME_SIDE, civ6_play.GAME_FRACTION)
        sleep.assert_called_once_with(0.25)
        capture.assert_called_once_with((0, 0, 864, 542))
        classify.assert_not_called()
        click.assert_not_called()


class SafeScreenCaptureWaitTests(unittest.TestCase):
    def test_a_missing_shot_reads_as_nothing_not_a_crash(self) -> None:
        with tempfile.TemporaryDirectory() as temporary, \
             patch.object(civ6_play.macos_ocr, "recognize") as recognize:
            observations = civ6_play._leader_ocr(
                Path(temporary) / "never-written.png", (756, 33, 756, 480))
        self.assertEqual(observations, [])
        recognize.assert_not_called()

    def test_a_host_without_pillow_loses_the_crop_not_the_read(self) -> None:
        """No Pillow must cost the 4x enhancement, never the whole read.

        ⚠ `from PIL import Image` raised `ModuleNotFoundError` past a handler
        that already returned `[]` for exactly this shape of failure, out of a
        function whose sibling test is named "a missing shot reads as nothing,
        not a crash". On ubuntu — no Pillow — it crashed, and the shared
        `collaboration-policy` gate went red for every open pull request.
        """
        real_import = builtins.__import__

        def no_pillow(name, *args, **kwargs):
            if name == "PIL" or name.startswith("PIL."):
                raise ModuleNotFoundError("No module named 'PIL'")
            return real_import(name, *args, **kwargs)

        # An existing file falls back to the native OCR: the crop is gone, the
        # read is not.
        with tempfile.TemporaryDirectory() as temporary:
            shot = Path(temporary) / "shot.png"
            shot.write_bytes(b"not really a png")
            with patch.object(builtins, "__import__", side_effect=no_pillow), \
                 patch.object(civ6_play.macos_ocr, "recognize",
                              return_value=[{"text": "TRAJAN"}]) as recognize:
                observations = civ6_play._leader_ocr(shot, (756, 33, 756, 480))
            self.assertEqual(observations, [{"text": "TRAJAN"}])
            recognize.assert_called_once_with(shot)

        # A missing file still reads as nothing, and never reaches the OCR.
        with tempfile.TemporaryDirectory() as temporary:
            with patch.object(builtins, "__import__", side_effect=no_pillow), \
                 patch.object(civ6_play.macos_ocr, "recognize") as recognize:
                observations = civ6_play._leader_ocr(
                    Path(temporary) / "never-written.png", (756, 33, 756, 480))
            self.assertEqual(observations, [])
            recognize.assert_not_called()

    def test_intro_probe_survives_an_unavailable_ocr(self) -> None:
        with tempfile.TemporaryDirectory() as temporary, \
             patch.object(civ6_play, "desktop_size", return_value=(1512, 982)), \
             patch.object(
                 civ6_play, "_leader_intro_button_ocr",
                 side_effect=civ6_play.macos_ocr.OCRUnavailable("0 x 0")), \
             patch.object(civ6_play.macos_ocr, "recognize") as recognize:
            visible = civ6_play._leader_intro_visible(
                Path(temporary) / "intro.png", (756, 33, 756, 480),
                "LEADER_TRAJAN")
        self.assertFalse(visible)
        recognize.assert_not_called()

    def test_intro_without_pillow_is_an_unreadable_poll(self) -> None:
        native_import = builtins.__import__

        def without_pillow(name, *args, **kwargs):
            if name == "PIL":
                raise ModuleNotFoundError("No module named 'PIL'")
            return native_import(name, *args, **kwargs)

        with patch.object(builtins, "__import__", side_effect=without_pillow), \
             patch.object(civ6_play, "desktop_size", return_value=(1512, 982)), \
             patch.object(civ6_play.macos_ocr, "recognize") as recognize:
            visible = civ6_play._leader_intro_visible(
                Path("intro.png"), (756, 33, 756, 480), "LEADER_TRAJAN")
        self.assertFalse(visible)
        recognize.assert_not_called()

    def test_menu_label_probe_survives_an_unavailable_ocr(self) -> None:
        """A zero-dimensioned menu shot must consume a poll, not the attempt."""
        civ6_play._OCR_CACHE.clear()
        with patch.object(civ6_play, "desktop_size", return_value=(1512, 982)), \
             patch.object(civ6_play, "_menu_crop_ocr", return_value=[]), \
             patch.object(
                 civ6_play.macos_ocr, "recognize",
                 side_effect=civ6_play.macos_ocr.OCRUnavailable("0 x 0")) as recognize:
            point = civ6_play._observed_label_point(
                Path("zero-sized-menu.png"), "Single Player", (756, 33, 756, 480))
        self.assertIsNone(point)
        recognize.assert_called_once_with(Path("zero-sized-menu.png"))

    def test_zero_dimension_dropdown_read_is_empty_and_cached(self) -> None:
        """The setup path in the live traceback must retry, not raise.

        Setup fields share one closed-panel capture.  When Vision reports that
        capture as 0x0, each field must see the same empty result rather than
        spending another native OCR pass or terminating the whole attempt.
        """
        civ6_play._OCR_CACHE.clear()
        with tempfile.TemporaryDirectory() as temporary:
            shot = Path(temporary) / "dropdown-difficulty-closed.png"
            shot.write_bytes(b"not-a-frame")
            with patch.object(civ6_play, "desktop_size", return_value=(1512, 982)), \
                 patch.object(civ6_play, "_menu_crop_ocr", return_value=[]), \
                 patch.object(
                     civ6_play.macos_ocr, "recognize",
                     side_effect=civ6_play.macos_ocr.OCRUnavailable("0 x 0"),
                 ) as recognize:
                value = civ6_play._setup_current_value(
                    shot, (756, 33, 756, 480), "difficulty")
                repeat = civ6_play._setup_current_value(
                    shot, (756, 33, 756, 480), "difficulty")
        self.assertIsNone(value)
        self.assertIsNone(repeat)
        recognize.assert_called_once_with(shot)

    def test_main_menu_visibility_survives_an_unavailable_ocr(self) -> None:
        civ6_play._OCR_CACHE.clear()
        with patch.object(civ6_play, "desktop_size", return_value=(1728, 1117)), \
             patch.object(
                civ6_play.macos_ocr, "recognize",
                side_effect=civ6_play.macos_ocr.OCRUnavailable("0 x 0")) as recognize:
            visible = civ6_play._main_menu_visible(Path("zero-sized-menu.png"),
                                                   (0, 33, 864, 542))
        self.assertFalse(visible)
        self.assertTrue(recognize.called, "the read was attempted, not skipped")


class LiveControlArmTests(unittest.TestCase):
    """The control arm's route to a live game. `civvis_orders --without` has
    always existed and no launcher could ask for it, so no live treatment was
    ever withholdable in a real game."""

    @staticmethod
    def _args(**changes):
        values = {
            "civvis_victory": "science", "civvis_strategy": "auto",
            "civvis_war_from_plan": False, "civvis_refresh_seconds": None,
            "civvis_with": [], "civvis_without": [], "timeout": 7200.0,
        }
        values.update(changes)
        return SimpleNamespace(**values)

    def _cmd(self, **changes):
        return civ6_play.supervised_brain_command(
            self._args(**changes), Path("/tmp/run"),
            Path("/tmp/orders.sqlite"), Path("/tmp/civvis_orders"))

    def test_the_full_bundle_withholds_nothing(self) -> None:
        self.assertNotIn("--without", self._cmd())
        self.assertNotIn("--with", self._cmd())

    def test_each_forced_ledger_treatment_reaches_the_decider(self) -> None:
        cmd = self._cmd(civvis_with=["stacked-escort", "settler-stack-discipline"])
        pairs = [(cmd[i], cmd[i + 1]) for i, tok in enumerate(cmd)
                 if tok == "--with"]
        self.assertEqual(
            pairs,
            [("--with", "stacked-escort"),
             ("--with", "settler-stack-discipline")],
            "each force-on treatment needs its own flag for an attributable arm",
        )

    def test_each_withheld_treatment_reaches_the_decider(self) -> None:
        cmd = self._cmd(civvis_without=["peacetime-deterrence", "stacked-escort"])
        pairs = [(cmd[i], cmd[i + 1]) for i, tok in enumerate(cmd)
                 if tok == "--without"]
        self.assertEqual(
            pairs,
            [("--without", "peacetime-deterrence"),
             ("--without", "stacked-escort")],
            "each treatment needs its own flag; the decider takes one name each",
        )
class OpeningTempoRecordTests(unittest.TestCase):
    """`civ6_play` records the opening tempo from its own event stream, so the
    number describes the run being recorded rather than a later reading."""

    def test_the_turn_sixty_sample_is_what_the_empire_HELD(self) -> None:
        # Deliberately not derived from the founding list: a city founded and
        # then LOST before turn 60 must not be counted as held.
        self.assertEqual(civ6_play.OPENING_TEMPO_TURN, 60)

    def test_second_city_turn_is_the_second_founding(self) -> None:
        founds = [2, 41, 19, 55]
        self.assertEqual(sorted(founds)[1], 19)

    def test_a_run_that_founded_once_has_no_second_city_turn(self) -> None:
        founds = [2]
        self.assertIsNone(sorted(founds)[1] if len(founds) >= 2 else None)


class SupervisedBrainCommandTests(unittest.TestCase):
    """Every flag that reaches the decision worker is decided in one builder."""

    @staticmethod
    def _args(**changes):
        values = {
            "civvis_victory": "science",
            "civvis_strategy": "auto",
            "civvis_war_from_plan": False,
            "civvis_refresh_seconds": None,
            "civvis_with": [],
            "civvis_without": [],
            "timeout": 7200.0,
        }
        values.update(changes)
        return SimpleNamespace(**values)

    def _command(self, **changes):
        return civ6_play.supervised_brain_command(
            self._args(**changes), Path("/tmp/run"),
            Path("/tmp/orders.sqlite"), Path("/tmp/civvis_orders"))

    def test_the_brain_default_cadence_is_left_alone(self):
        self.assertNotIn("--github-refresh-seconds", self._command())

    def test_refresh_seconds_reach_the_brain(self):
        cmd = self._command(civvis_refresh_seconds=120.0)
        self.assertEqual(cmd[cmd.index("--github-refresh-seconds") + 1], "120.0")

    def test_zero_is_a_choice_not_an_absence(self):
        # 0 is falsy, and 0 is exactly the value a pinned batch depends on —
        # an `if args.civvis_refresh_seconds:` implementation would drop it.
        cmd = self._command(civvis_refresh_seconds=0.0)
        self.assertEqual(cmd[cmd.index("--github-refresh-seconds") + 1], "0.0")

    def test_every_lane_reaches_the_worker_verbatim(self):
        """The launcher forwards the objective; it does not translate it."""
        for lane in civ6_play.VICTORY_LANES:
            with self.subTest(lane=lane):
                cmd = self._command(civvis_victory=lane)
                self.assertEqual(cmd[cmd.index("--victory") + 1], lane)


class TheSummaryNamesTheObjective(unittest.TestCase):
    """The summary is what the ladder is built from, so the lane has to be in it.

    ⚠ `civ6_civvis_climb.py` stamps `victory_target` on its own JSONL row, which
    is a DIFFERENT FILE from the summary `civ6_ladder.py` reads — which is why
    `docs/civ6_ladder.json` carried 307 rows and no lane on any of them.
    """

    def test_the_builder_writes_the_lane_it_was_told_to_play(self):
        source = (Path(__file__).resolve().parent / "civ6_play.py").read_text(
            encoding="utf-8")
        self.assertIn('"victory_target": args.civvis_victory if args.civvis_decides',
                      source)

    def test_the_summary_records_the_dealt_arm_of_a_live_screen(self):
        """`withheld`/`forced` say which words reached the decider; they cannot
        say that an unarmed run was the default arm of a screened gene. The
        climb passes `--screen-gene`/`--screen-arm` beside the arm's word and
        the summary keeps both (`screen_arms` for every rule dealt), plus the
        PLAYED treatment lists lifted from the decider's genome line
        (docs/LIVE_SCREEN.md)."""
        source = (Path(__file__).resolve().parent / "civ6_play.py").read_text()
        self.assertEqual(source.count("**screen_record(args),"), 2, "the diagnostic summary and the played one")
        args = civ6_play.build_parser().parse_args(
            ["--civvis-decides", "--screen-gene", "a-rule,b-rule", "--screen-arm", "off,on",
             "--screen-idle", "c-rule=it is on this host's force list, so = every game"])
        self.assertEqual(civ6_play.screen_record(args), {
            "screen_gene": "a-rule", "screen_arm": "off", "screen_arms": {"a-rule": "off", "b-rule": "on"},
            "screen_idle": {"c-rule": "it is on this host's force list, so = every game"}})
        args.civvis_decides = False
        self.assertEqual(set(civ6_play.screen_record(args).values()), {None})
        plain = civ6_play.build_parser().parse_args(["--civvis-decides"])
        self.assertEqual(set(civ6_play.screen_record(plain).values()), {None})
        self.assertIn('summary["genome_treatments"] = {', source)
        for key in ("treatments", "production_on", "ledger_withheld", "forced"):
            self.assertIn(f'"{key}"', source[source.index('summary["genome_treatments"]'):
                                             source.index('summary["genome"] = genome')])

    def test_a_run_that_is_not_civvis_deciding_claims_no_lane(self):
        """The flag names what the CIVVIS worker plays for. A run the worker did
        not decide has no lane to report, and reporting one would file a Firaxis
        AI game under an objective CIVVIS never held."""
        source = (Path(__file__).resolve().parent / "civ6_play.py").read_text(
            encoding="utf-8")
        self.assertIn("if args.civvis_decides else None", source)


class TheRulesetIsReadBackFromTheGame(unittest.TestCase):
    """★★★★★ The one setting this harness set and never read back.

    Difficulty, size, speed, map, leader and modes are all verified from inside
    the game, because `setup: "(absent)"` means a requested setting can silently
    fail to apply. `--ruleset` was passed to the mod and taken on trust — and
    CIVVIS models Gathering Storm and nothing else, so a Vanilla or Rise & Fall
    game is a different game with different technologies, costs and units, not a
    weaker measurement of the same one.
    """

    @staticmethod
    def _seat(**changes):
        event = {
            "difficulty": "DIFFICULTY_SETTLER",
            "size": "MAPSIZE_SMALL",
            "speed": "GAMESPEED_ONLINE",
            "map": "Continents.lua",
            "leader": "LEADER_TRAJAN",
            "modes": [],
            "ruleset": "RULESET_EXPANSION_2",
        }
        event.update(changes)
        return event

    def test_the_asked_for_ruleset_matches(self):
        self.assertEqual(
            civ6_play.seat_matches_requested(self._seat(), args()), (True, True, True))

    def test_action_capture_must_be_read_back_when_requested(self):
        requested = args(action_transitions=True)
        self.assertFalse(civ6_play.seat_matches_requested(self._seat(), requested)[0])
        self.assertFalse(civ6_play.seat_matches_requested(
            self._seat(action_transitions=False), requested)[0])
        self.assertTrue(civ6_play.seat_matches_requested(
            self._seat(action_transitions=True), requested)[0])

    def test_isolated_probes_must_be_read_back_when_requested(self):
        requested = args(isolated_action_probes=True)
        self.assertFalse(civ6_play.seat_matches_requested(self._seat(), requested)[0])
        self.assertFalse(civ6_play.seat_matches_requested(
            self._seat(isolated_action_probes=False), requested)[0])
        self.assertTrue(civ6_play.seat_matches_requested(
            self._seat(isolated_action_probes=True), requested)[0])

    def test_a_vanilla_game_is_refused_and_fails_the_whole_config(self):
        configured, modes, ruleset = civ6_play.seat_matches_requested(
            self._seat(ruleset="RULESET_STANDARD"), args())
        self.assertFalse(ruleset)
        self.assertFalse(configured, "a different ruleset is not a configured game")
        self.assertTrue(modes, "the modes axis is unaffected")

    def test_an_unreported_ruleset_is_unverified_not_agreement(self):
        """An older mod build reports nothing. That is not the same as a match,
        for the same reason a missing `modes` list is not an empty one."""
        for absent in (None, "?"):
            with self.subTest(absent=absent):
                _, _, ruleset = civ6_play.seat_matches_requested(
                    self._seat(ruleset=absent), args())
                self.assertFalse(ruleset)

    def test_the_mod_actually_exports_it(self):
        """The Python half is useless if the survey never sends the field."""
        lua = (Path(__file__).resolve().parent / "civ6_control" / "mod"
               / "CivvisControlAgent.lua").read_text(encoding="utf-8")
        self.assertIn("ruleset = typeName(GameInfo.Rulesets,", lua)
        self.assertIn("GameConfiguration.GetRuleSet()", lua)
        self.assertIn("row.RulesetType", lua, "typeName must resolve a Ruleset row")

    def test_string_ruleset_readback_is_not_treated_as_a_hash(self):
        """GetRuleSet returns a type name, not the numeric hash used by other axes.

        The old generic lookup indexed ``GameInfo.Rulesets`` with that string.
        The Lua error was swallowed by ``try``, so a valid live game reported
        ``?`` and was rejected as an unconfigured ruleset.
        """
        lua = (Path(__file__).resolve().parent / "civ6_control" / "mod"
               / "CivvisControlAgent.lua").read_text(encoding="utf-8")
        self.assertIn('if type(hash) == "string" then return hash; end', lua)

    def test_an_unreadable_ruleset_is_unverified_not_a_mismatch(self):
        """★★★★★ `?` MEANS THE READBACK FAILED, NOT THAT THE RULESET DIFFERED.

        Three complete games were thrown away on 2026-08-18 because the two were
        the same answer: `civvis-20260818T032030Z` (223 turns, score 937, ended
        on a rival's VICTORY_CULTURE), `040903Z` (250 turns, score 1138, lead
        -24) and `045332Z` (250 turns, score 683). Every other axis of their
        seat events was correct.
        """
        for absent in (None, "?"):
            with self.subTest(absent=absent):
                configured, modes, ruleset = civ6_play.seat_matches_requested(
                    self._seat(ruleset=absent), args())
                self.assertIsNone(
                    ruleset, "an unreadable readback is neither agreement nor "
                             "disagreement")
                self.assertTrue(
                    configured,
                    "a seat correct on every axis it could report is the game "
                    "that was asked for")
                self.assertTrue(modes, "the modes axis is unaffected")

    def test_a_different_ruleset_is_still_a_mismatch(self):
        """The weakening must stop at unreadable. A game that reports a ruleset
        CIVVIS does not model is still a different game."""
        configured, _, ruleset = civ6_play.seat_matches_requested(
            self._seat(ruleset="RULESET_STANDARD"), args())
        self.assertIs(ruleset, False)
        self.assertFalse(configured)

    def test_a_wrong_ruleset_run_is_a_refusal_not_a_result(self):
        """A ruleset the game reported and that differs still takes the column:
        the run never played the game being measured."""
        self.assertEqual(
            civ6_play.summary_reason(
                {"ruleset_match": False, "mode_mismatch": False,
                 "seat": {"civ": "CIVILIZATION_ROME"}, "configured": False},
                "stopped"),
            "wrong_ruleset")
        source = (Path(__file__).resolve().parent / "civ6_play.py").read_text(
            encoding="utf-8")
        self.assertIn('"ruleset_requested": args.ruleset,', source)

    def test_an_unreadable_ruleset_does_not_overwrite_the_real_ending(self):
        """⚠ `reason` IS THE ONLY FIELD SAYING HOW A GAME ENDED, and
        `wrong_ruleset` sat first in the precedence chain, so an unreadable
        readback erased it. `civvis-20260818T032030Z` ended on a rival's culture
        victory at turn 223 and the ledger recorded a refusal."""
        state = {"ruleset_match": None, "mode_mismatch": False,
                 "seat": {"ruleset": "?"}, "configured": True}
        for ending in ("stopped", "stalled: no event for 240s", "timeout"):
            with self.subTest(ending=ending):
                self.assertEqual(civ6_play.summary_reason(state, ending), ending)

    def test_the_seat_report_still_decides_the_refusals_it_can_prove(self):
        """Deleting one false refusal must not delete the true ones."""
        self.assertEqual(
            civ6_play.summary_reason(
                {"mode_mismatch": True, "seat": {}, "configured": False},
                "stopped"),
            "wrong_game_modes")
        self.assertEqual(
            civ6_play.summary_reason(
                {"seat": {"difficulty": "DIFFICULTY_PRINCE"}, "configured": False},
                "stopped"),
            "wrong_game_configuration")


class VictoryLaneListTests(unittest.TestCase):
    """The launchers' objective list against the engine's own.

    ⚠ THIS IS THE TEST THAT WOULD HAVE CAUGHT THE ORIGINAL BUG. The Python
    launchers offered four objectives while `VictoryTarget` had six, and
    `advanced.rs` gates each lane's machinery on being targeted at it — so
    Culture, Religion and Diplomacy were not merely missing from a menu, they
    were unplayable in the live seat. Nothing failed, because no test compared
    the two lists.
    """

    REPO = Path(__file__).resolve().parent.parent

    def _rust_source(self, relative):
        return (self.REPO / relative).read_text(encoding="utf-8")

    def test_the_launcher_list_matches_the_orders_binary(self):
        source = self._rust_source("src/bin/civvis_orders.rs")
        match = re.search(r'const VICTORY_LANES: &str = "([^"]+)";', source)
        self.assertIsNotNone(match, "civvis_orders.rs no longer names its lanes")
        self.assertEqual(match.group(1).split("|"), civ6_play.VICTORY_LANES)

    def test_every_direct_or_high_level_default_uses_one_launcher_value(self):
        """A bare `civvis_orders` launch must use the launch chain's current
        central default. The direct fallback is reachable from manual and
        recovery paths, so it is part of the live controller contract rather
        than merely a CLI convenience."""
        binary = self._rust_source("src/bin/civvis_orders.rs")
        match = re.search(r'const DEFAULT_VICTORY: &str = "([^"]+)";', binary)
        self.assertIsNotNone(match, "civvis_orders.rs has no named default")
        self.assertEqual(match.group(1), civ6_play.DEFAULT_CIVVIS_VICTORY)
        self.assertEqual(match.group(1), "science")
        self.assertIn(
            "unwrap_or_else(|| DEFAULT_VICTORY.to_string())",
            binary,
            "the direct invocation must use its named default rather than a detached literal",
        )

        here = Path(__file__).resolve().parent
        for launcher in ("civ6_civvis_climb.py", "civ6_brain.py"):
            with self.subTest(launcher=launcher):
                source = (here / launcher).read_text(encoding="utf-8")
                self.assertRegex(
                    source,
                    r"from civ6_play import [^\n]*DEFAULT_CIVVIS_VICTORY as DEFAULT_VICTORY",
                    f"{launcher} must import the central default",
                )
                self.assertNotRegex(
                    source,
                    re.compile(r"^DEFAULT_VICTORY\s*=\s*['\"]", re.MULTILINE),
                    f"{launcher} declared a second default",
                )

    def test_the_launcher_list_matches_the_engine_enum(self):
        """Every `VictoryTarget` variant, spelled the way the enum prints it."""
        source = self._rust_source("src/ai/advanced.rs")
        # Anchored on the impl block, not on `as_str`: several enums in this file
        # have an `as_str`, and the first one is `WarPhase`'s.
        block = re.search(r"\nimpl VictoryTarget \{(.*?)\n\}\n", source, re.DOTALL)
        self.assertIsNotNone(block, "impl VictoryTarget no longer parses")
        spellings = re.findall(r'VictoryTarget::\w+ => "(\w+)"', block.group(1))
        self.assertEqual(len(spellings), 6, spellings)
        # `civvis` is not a target — it is the absence of one — so it leads the
        # list and is not expected among the enum's spellings.
        self.assertEqual(civ6_play.VICTORY_LANES[0], "civvis")
        self.assertEqual(sorted(civ6_play.VICTORY_LANES[1:]), sorted(spellings))

    def test_no_launcher_in_the_chain_keeps_its_own_copy(self):
        """`climb --victory` → `play --civvis-victory` → `brain --victory` →
        `civvis_orders --victory`. A lane has to survive all four; the two
        launchers in the middle each used to restate the names, and the middle
        one is where Culture, Religion and Diplomacy were actually refused."""
        here = Path(__file__).resolve().parent
        for launcher in ("civ6_civvis_climb.py", "civ6_brain.py"):
            with self.subTest(launcher=launcher):
                source = (here / launcher).read_text(encoding="utf-8")
                # The fact, not one spelling of it: the name has to arrive from
                # `civ6_play`, and the launcher must not declare a list itself.
                self.assertRegex(
                    source,
                    r"from civ6_play import [^\n]*\bVICTORY_LANES\b",
                    f"{launcher} no longer imports the lane list",
                )
                self.assertIn("choices=VICTORY_LANES", source)
                self.assertNotRegex(
                    source,
                    re.compile(r"^VICTORY_LANES\s*=", re.MULTILINE),
                    f"{launcher} declared its own copy of the lane list",
                )
                # ⚠ THE SAME CLASS, ONE LEVEL DOWN. The list was collapsed here
                # in #1871 and the DEFAULT was not: all three launchers declared
                # `science` while `tools/ops/` held a fourth value that disagreed.
                # `test_ops_ladder_objective.py` owns that fact; this only stops a
                # launcher growing a literal of its own again.
                self.assertNotRegex(
                    source,
                    re.compile(r"^DEFAULT_(CIVVIS_)?VICTORY\s*=\s*[\"']",
                               re.MULTILINE),
                    f"{launcher} declared its own default objective",
                )



class AWorkingRetireMustNotLookBroken(unittest.TestCase):
    """⚠⚠ The teardown outruns the watcher, so the answer never lands.

    Run `civvis-20260830T083406Z` has NO `retired` event in its events.jsonl,
    while the raw `Automation.log` for the same run holds
    `"kind":"retired","why":"requested"`, our own `"kind":"defeat","ours":true`
    and the `EndGameMenu` opening. The retire had been working; four abandons
    were read as failures because `events.jsonl` was the wrong place to look.
    """

    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.logs = Path(self.tmp.name)
        patcher = mock.patch.object(civ6_play.env, "logs_dir", return_value=self.logs)
        patcher.start()
        self.addCleanup(patcher.stop)

    def _write(self, text: str) -> None:
        (self.logs / "Automation.log").write_text(text, encoding="utf-8")

    def test_an_answered_retire_is_recognised(self) -> None:
        self._write('CIVVISJSON {"kind":"retired","run":"civvis-run","why":"requested"}\n')
        self.assertTrue(civ6_play._retire_was_answered("civvis-run"))

    def test_another_runs_retire_is_not_ours(self) -> None:
        self._write('CIVVISJSON {"kind":"retired","run":"civvis-other","why":"requested"}\n')
        self.assertFalse(civ6_play._retire_was_answered("civvis-run"))

    def test_a_missing_log_is_unknown_not_a_crash(self) -> None:
        """The game is stopped either way; this must never raise."""
        self.assertFalse(civ6_play._retire_was_answered("civvis-run"))

    def test_only_the_tail_is_read(self) -> None:
        """The log reaches tens of megabytes across a session."""
        self._write("x" * 2_000_000 + '\nCIVVISJSON {"kind":"retired","run":"civvis-run"}\n')
        self.assertTrue(civ6_play._retire_was_answered("civvis-run"))
        self._write('CIVVISJSON {"kind":"retired","run":"civvis-run"}\n' + "x" * 2_000_000)
        self.assertFalse(civ6_play._retire_was_answered("civvis-run"),
                         "an answer buried a megabyte back is not this run's")

    def test_the_record_separates_asking_from_landing(self) -> None:
        source = Path(civ6_play.__file__).read_text(encoding="utf-8")
        self.assertIn('"retire_requested": state.get("retire_requested"),', source)
        self.assertIn('"retire_confirmed": state.get("retire_confirmed"),', source)


class TheAbandonWaitsForTheRetireToLand(unittest.TestCase):
    """⚠⚠ THE ROW IS NOT THE RETIRE.

    Writing it and returning ends the watch loop, which tears the game down —
    so the mod never reaches its next tick, never sees the row, and the game
    dies exactly as unfinished as before. Measured in run
    `civvis-20260829T194002Z`: the row was on disk as
    `154|99000|retire|below_leader_score|990` and no `retired` event ever
    followed it.
    """

    def test_the_wait_is_bounded_and_long_enough_to_be_seen(self) -> None:
        # The mod polls on `GameCoreEventPublishComplete`, which fires many
        # times per frame while the game is live, so a few seconds is ample.
        # The bound exists so a game that has ALREADY parked cannot hold the
        # loop open — a parked core cannot answer a retire at all, and only the
        # outside watchdog helps there.
        self.assertGreaterEqual(civ6_play.ABANDON_RETIRE_WAIT_S, 5.0)
        self.assertLessEqual(civ6_play.ABANDON_RETIRE_WAIT_S, 60.0)

    def test_the_abandon_path_sleeps_only_when_the_row_was_written(self) -> None:
        """An unwritable channel is not a reason to pause a game that is over."""
        source = Path(civ6_play.__file__).read_text(encoding="utf-8")
        block = source.split("state[\"retire_requested\"] = bool(asked)", 1)[1]
        block = block.split("return True", 1)[0]
        self.assertIn("if asked:", block)
        self.assertIn("_await_retire_answer(args.tag)", block)
        self.assertNotIn("time.sleep(ABANDON_RETIRE_WAIT_S)", block)


class TheAbandonStopsOnceTheRetireLands(unittest.TestCase):
    """The bound is a ceiling, not a toll: an answered retire ends the wait."""

    def _run(self, answers, wait_s=12.0, poll_s=0.25, settle_s=0.8):
        now = [0.0]
        slept = []

        def sleep(seconds):
            slept.append(seconds)
            now[0] += seconds

        replies = iter(answers)
        with mock.patch.object(civ6_play, "_retire_was_answered",
                               side_effect=lambda tag: next(replies, False)):
            answered = civ6_play._await_retire_answer(
                "civvis-run", wait_s=wait_s, poll_s=poll_s, settle_s=settle_s,
                clock=lambda: now[0], sleep=sleep)
        return answered, now[0], slept

    def test_an_answer_already_in_the_log_costs_only_the_settle(self) -> None:
        answered, elapsed, slept = self._run([True])
        self.assertTrue(answered)
        self.assertEqual(slept, [0.8])

    def test_a_prompt_answer_ends_the_wait_early(self) -> None:
        answered, elapsed, _ = self._run([False, False, False, True])
        self.assertTrue(answered)
        self.assertAlmostEqual(elapsed, 3 * 0.25 + 0.8)

    def test_no_answer_still_stops_at_the_bound_without_a_settle(self) -> None:
        answered, elapsed, slept = self._run([])
        self.assertFalse(answered)
        self.assertGreaterEqual(elapsed, 12.0)
        self.assertLess(elapsed, 12.0 + 0.25 + 1e-9)
        self.assertNotIn(0.8, slept)

    def test_the_settle_matches_the_operator_path(self) -> None:
        import inspect
        defaults = inspect.signature(civ6_play._await_retire_answer).parameters
        self.assertEqual(defaults["settle_s"].default, civ6_play.OPERATOR_RETIRE_SETTLE_S)
        self.assertEqual(defaults["wait_s"].default, civ6_play.ABANDON_RETIRE_WAIT_S)
        self.assertLessEqual(civ6_play.ABANDON_RETIRE_POLL_S, 1.0)

    def test_the_run_record_says_whether_a_retire_was_asked(self) -> None:
        """A game filed as a loss must be distinguishable from one that stopped."""
        source = Path(civ6_play.__file__).read_text(encoding="utf-8")
        self.assertIn('"retire_requested": state.get("retire_requested"),', source)


class AnAbandonedGameIsRetiredSoItCounts(unittest.TestCase):
    """⚠⚠ Stopping alone leaves the attempt UNFINISHED, not lost.

    Civilization VI files no defeat for a game whose controller simply went
    away: `tools/civ6_ladder.py` records nothing, and a game abandoned on the
    operator's own rule is indistinguishable from one that crashed. The mod
    answers a `retire` row with the shipped
    `UI.RequestAction(ActionTypes.ACTION_RETIRE)` — the single call the stock
    `InGameTopOptionsMenu.lua` makes in `OnReallyRetire`.
    """

    def _db(self) -> Path:
        path = Path(self.tmp.name) / "orders.sqlite"
        import sqlite3
        with sqlite3.connect(str(path)) as db:
            db.execute("CREATE TABLE orders (run TEXT NOT NULL, turn INTEGER NOT NULL,"
                       " seq INTEGER NOT NULL, kind TEXT NOT NULL, subject INTEGER,"
                       " verb TEXT, x INTEGER, y INTEGER,"
                       " frame INTEGER NOT NULL DEFAULT 0,"
                       " PRIMARY KEY (run, turn, seq))")
        return path

    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)

    def test_the_row_is_written_where_the_mod_will_find_it(self) -> None:
        import sqlite3
        path = self._db()
        self.assertTrue(orders.request_retire(path, "civvis-run", 150, "below_leader_score"))
        with sqlite3.connect(str(path)) as db:
            rows = list(db.execute("SELECT run, turn, seq, kind, verb, frame FROM orders"))
        self.assertEqual(len(rows), 1)
        run, turn, seq, kind, verb, frame = rows[0]
        self.assertEqual((run, turn, kind, verb), ("civvis-run", 150, "retire", "below_leader_score"))
        # The mod matches a retire on the RUN alone, but the sentinel frame keeps
        # the row out of any real batch: `fetchOrders` filters on an exact frame
        # and the decider's replan frames are single digits.
        self.assertEqual(seq, orders.RETIRE_SEQ)
        self.assertEqual(frame, orders.RETIRE_FRAME)
        self.assertGreater(frame, 9)

    def test_repeats_on_one_turn_collapse_and_the_mod_needs_only_one(self) -> None:
        """The key is (run, turn, seq), so a repeat on the SAME turn replaces.

        A second call on a LATER turn does add a row, and that is harmless on
        purpose: the mod matches `kind = 'retire'` on the run and latches after
        it has asked once, so any number of rows still means exactly one
        `ACTION_RETIRE`. Asserting a single row would be asserting a property
        the code does not have and does not need.
        """
        import sqlite3
        path = self._db()
        orders.request_retire(path, "civvis-run", 150)
        orders.request_retire(path, "civvis-run", 150)
        with sqlite3.connect(str(path)) as db:
            same_turn = list(db.execute(
                "SELECT count(*) FROM orders WHERE kind = 'retire'"))[0][0]
        self.assertEqual(same_turn, 1, "a repeat on one turn replaces its row")
        orders.request_retire(path, "civvis-run", 151)
        with sqlite3.connect(str(path)) as db:
            rows = list(db.execute(
                "SELECT count(*) FROM orders WHERE kind = 'retire'"))[0][0]
        self.assertEqual(rows, 2)
        # What the mod actually asks is "is there one at all", so both states
        # answer the same way.
        self.assertGreater(rows, 0)

    def test_an_unwritable_database_is_not_a_reason_to_keep_playing(self) -> None:
        """The rule has already called the game; filing it is best effort."""
        missing = Path(self.tmp.name) / "no-such-dir" / "orders.sqlite"
        self.assertFalse(orders.request_retire(missing, "civvis-run", 150))


class ScoreGapsRemainTelemetryForLiveVerification(unittest.TestCase):
    """Full games retain score gaps instead of treating them as a loss call.

    The former predicate stays tested below because the census uses it to show
    what an early cutoff would have hidden, never to end a live game.
    """

    @staticmethod
    def _turn(turn, score, rival, ctx="agent", kind="turn"):
        return {"kind": kind, "ctx": ctx, "turn": turn, "score": score,
                "rival_best": rival}

    def test_live_default_is_disabled_but_the_historical_floor_is_stable(self):
        self.assertEqual(civ6_play.DEFAULT_LEADER_SCORE_RATIO, 0.0)
        self.assertEqual(civ6_play.LEADER_SCORE_MIN_TURN, 51)

    def test_targeted_science_is_not_auto_retired_for_a_score_gap(self):
        self.assertFalse(civ6_play.leader_score_stop_allowed(
            civvis_decides=True, victory_target="science"))

    def test_every_other_lane_also_plays_score_gaps_out(self):
        for decides, target in ((False, "science"), (True, "civvis"),
                                (True, "culture"), (True, None)):
            with self.subTest(decides=decides, target=target):
                self.assertFalse(civ6_play.leader_score_stop_allowed(
                    civvis_decides=decides, victory_target=target))

    def test_a_historical_reading_marks_where_the_former_line_would_have_fired(self):
        state = {}
        verdict = civ6_play.below_leader_score_reading(
            state, self._turn(51, 49, 100), 0.50)
        self.assertEqual(verdict, {
            "rule": "below_leader_score", "turn": 51, "score": 49,
            "rival_best": 100, "score_ratio": 0.49,
            "score_ratio_ceiling": 0.50, "min_turn": 51,
        })
        self.assertEqual(state, {})

    def test_nothing_fires_through_turn_50_however_far_behind(self):
        state = {}
        for turn in range(1, 51):
            self.assertIsNone(civ6_play.below_leader_score_reading(
                state, self._turn(turn, 10, 500), 0.50))
        self.assertEqual(state, {})

    def test_at_the_line_is_not_under_it_but_the_next_low_reading_ends_it(self):
        state = {}
        # Exactly half is not more than 50 % behind.
        self.assertIsNone(civ6_play.below_leader_score_reading(
            state, self._turn(51, 50, 100), 0.50))
        self.assertEqual(civ6_play.below_leader_score_reading(
            state, self._turn(52, 49, 100), 0.50)["turn"], 52)

    def test_only_a_readable_agent_turn_is_a_termination_reading(self):
        state = {}
        # No standing is not a decision to abandon.
        self.assertIsNone(civ6_play.below_leader_score_reading(
            state, self._turn(171, 300, None), 0.50))
        self.assertIsNone(civ6_play.below_leader_score_reading(
            state, self._turn(172, 300, 0), 0.50))
        self.assertIsNone(civ6_play.below_leader_score_reading(
            state, self._turn(173, None, 500), 0.50))
        # Other contexts and event kinds are not termination readings either.
        # 100/500 is 20 %: it fires on an agent `turn` event and must stay
        # silent on every other one.
        self.assertIsNone(civ6_play.below_leader_score_reading(
            state, self._turn(174, 100, 500, ctx="spectator"), 0.50))
        self.assertIsNone(civ6_play.below_leader_score_reading(
            state, self._turn(174, 100, 500, kind="state"), 0.50))
        self.assertEqual(civ6_play.below_leader_score_reading(
            state, self._turn(174, 100, 500), 0.50)["turn"], 174)
        self.assertEqual(state, {})

    def test_zero_or_an_invalid_line_has_no_historical_reading(self):
        for ceiling in (civ6_play.DEFAULT_LEADER_SCORE_RATIO, 0, 0.0, -1,
                        1.5, True, None, "0.6"):
            with self.subTest(ceiling=ceiling):
                state = {}
                for turn in range(51, 190):
                    self.assertIsNone(civ6_play.below_leader_score_reading(
                        state, self._turn(turn, 10, 500), ceiling))
                self.assertEqual(state, {})

    def test_a_historical_abandoned_game_keeps_its_original_reason(self):
        """Old records remain legible; new score gaps cannot create one."""
        abandoned = {"rule": "below_leader_score", "turn": 51,
                     "score_ratio": 0.49, "score_ratio_ceiling": 0.50}
        state = {"abandoned": abandoned, "seat": {"x": 1}, "configured": True,
                 "ruleset_match": True, "mode_mismatch": False}
        self.assertEqual(civ6_play.summary_reason(state, "stopped"), "abandoned")
        self.assertEqual(civ6_play.summary_reason(state, "game exited"),
                         "game exited")
        self.assertEqual(civ6_play.summary_reason(state, "stalled: no event for 240s"),
                         "stalled: no event for 240s")
        state["ruleset_match"] = False
        self.assertEqual(civ6_play.summary_reason(state, "stopped"), "wrong_ruleset")
        clean = {"seat": {"x": 1}, "configured": True, "ruleset_match": True,
                 "mode_mismatch": False}
        self.assertEqual(civ6_play.summary_reason(clean, "stopped"), "stopped")

    def test_the_live_loop_keeps_score_telemetry_behind_the_full_game_policy(self):
        source = (Path(__file__).resolve().parent / "civ6_play.py").read_text(
            encoding="utf-8")
        self.assertIn("below_leader_score_reading(\n"
                      "            state, event, args.restart_below_leader_ratio", source)
        self.assertIn("leader_score_stop_allowed(\n"
                      "            civvis_decides=args.civvis_decides", source)
        self.assertIn('"--restart-below-leader-ratio"', source)
        self.assertIn("default=DEFAULT_LEADER_SCORE_RATIO", source)
        self.assertIn("DEFAULT_LEADER_SCORE_RATIO = 0.0", source)
        policy = source.split("def leader_score_stop_allowed", 1)[1].split(
            "\ndef _nonnegative_metric", 1)[0]
        self.assertIn("return False", policy)
        self.assertIn('"abandoned": state.get("abandoned"),', source)
        self.assertNotIn("LEADER_SCORE_PATIENCE", source)
        for scrapped in ("opening_city_target_reading(state",
                         "second_settler_loss_reading(state",
                         "behind_all_metrics_reading(",
                         "abandon_reading(state", "record_opening_settlers(",
                         "ABANDON_CELLS", 'add_argument("--abandon-below-win-rate"'):
            self.assertNotIn(scrapped, source, scrapped)
        # The deal lane's tally rides the summary beside the orders totals.
        self.assertIn('deals = civ6_ladder.deal_totals(run_dir / "events.jsonl")', source)
        self.assertIn('summary["deals"] = deals', source)


class AResumeStagesTheAutosaveWhereTheListShowsIt(unittest.TestCase):
    """★ The Load Game list opens on the manual saves and hides the autosave
    rotation behind a filter checkbox the screen reader misses at the operator
    layout's scale. Both freeze-resumes of 2026-08-19 died there, 0 turns each
    — one of them costing a live t139 game at 75 % of the leader. The staged
    copy in ``Saves/Single`` is the row the default list already shows, as the
    manual recovery of 2026-08-16 (``resume-autosave-0189.Civ6Save``) proved."""

    def _dirs(self, base):
        single = Path(base) / "Single"
        (single / "auto").mkdir(parents=True)
        return single

    def test_an_autosave_is_staged_under_the_constant_stem(self):
        with tempfile.TemporaryDirectory() as base:
            single = self._dirs(base)
            source = single / "auto" / "AutoSave_0062.Civ6Save"
            source.write_bytes(b"save-bytes")
            staged = civ6_play.stage_resume_save(source, single_dir=single)
            self.assertEqual(staged, single / "civvis-resume.Civ6Save")
            self.assertEqual(staged.read_bytes(), b"save-bytes")
            # and the source stays where the rotation owns it
            self.assertTrue(source.is_file())

    def test_a_second_resume_overwrites_rather_than_accumulates(self):
        with tempfile.TemporaryDirectory() as base:
            single = self._dirs(base)
            first = single / "auto" / "AutoSave_0010.Civ6Save"
            first.write_bytes(b"one")
            second = single / "auto" / "AutoSave_0020.Civ6Save"
            second.write_bytes(b"two")
            civ6_play.stage_resume_save(first, single_dir=single)
            staged = civ6_play.stage_resume_save(second, single_dir=single)
            self.assertEqual(staged.read_bytes(), b"two")
            saves = [p.name for p in single.iterdir() if p.is_file()]
            self.assertEqual(saves, ["civvis-resume.Civ6Save"])

    def test_external_diagnostic_archive_is_staged_with_exact_bytes(self):
        with tempfile.TemporaryDirectory() as base:
            single = self._dirs(base)
            archive = Path(base) / "native-evidence" / "AutoSave_0170.Civ6Save"
            archive.parent.mkdir()
            archive.write_bytes(b"archived board\x00\xff")
            staged = civ6_play.stage_resume_save(archive, single_dir=single)
            self.assertEqual(staged, single / "civvis-resume.Civ6Save")
            self.assertEqual(staged.read_bytes(), archive.read_bytes())

    def test_external_archive_cannot_fall_back_to_an_unverified_manual_row(self):
        with tempfile.TemporaryDirectory() as base:
            single = self._dirs(base)
            archive = Path(base) / "AutoSave_0170.Civ6Save"
            archive.write_bytes(b"correct input")
            for corrupt in (False, True):
                with self.subTest(corrupt=corrupt):
                    def copy(source, target):
                        if not corrupt:
                            raise OSError("disk full")
                        target.write_bytes(b"different board")
                    with mock.patch.object(civ6_play.shutil, "copy2", side_effect=copy), \
                         self.assertRaises(OSError):
                        civ6_play.stage_resume_save(archive, single_dir=single)

    def test_a_manual_save_is_the_row_the_caller_meant(self):
        """A --load-save naming a save outside the rotation is not rewritten:
        the operator asked for that exact row."""
        with tempfile.TemporaryDirectory() as base:
            single = self._dirs(base)
            manual = single / "my-regression.Civ6Save"
            manual.write_bytes(b"manual")
            self.assertEqual(
                civ6_play.stage_resume_save(manual, single_dir=single), manual)
            self.assertFalse((single / "civvis-resume.Civ6Save").exists())

    def test_a_failed_copy_falls_back_to_the_filter_path(self):
        """Weak resume beats no resume: the original path keeps the old
        Autosaves-filter attempt in force."""
        with tempfile.TemporaryDirectory() as base:
            single = self._dirs(base)
            source = single / "auto" / "AutoSave_0062.Civ6Save"
            source.write_bytes(b"save-bytes")
            with mock.patch.object(civ6_play.shutil, "copy2",
                                   side_effect=OSError("disk full")):
                self.assertEqual(
                    civ6_play.stage_resume_save(source, single_dir=single),
                    source)

    def test_bootstrap_reads_the_staged_stem_not_the_autosave_name(self):
        source = (Path(__file__).resolve().parent / "civ6_play.py").read_text(
            encoding="utf-8")
        self.assertIn("save_path = stage_resume_save(Path(args.load_save))", source)
        self.assertIn("save_label = save_path.stem", source)
        self.assertNotIn("save_label = Path(args.load_save).stem", source)


class ConnectionIssueAcknowledgement(unittest.TestCase):
    def labels(self):
        return {
            "Connection Issue": [(1297, 325)],
            "A connection to Civilization VI could not be established.": [(1296, 346)],
            "OK": [(1297, 379)],
        }

    def dismiss(self, labels):
        with patch.object(civ6_play, "_observed_label_points",
                          side_effect=lambda path, text, bounds: labels.get(text, [])), \
             patch.object(civ6_play, "click_at") as click:
            result = civ6_play.dismiss_connection_issue(Path("connection.png"), (864, 33, 864, 542))
        return result, click

    def test_clicks_only_the_read_acknowledgement(self):
        result, click = self.dismiss(self.labels())
        self.assertTrue(result)
        click.assert_called_once_with(1297, 379)

    def test_incomplete_or_ambiguous_dialog_is_left_alone(self):
        for label in self.labels():
            for points in ([], [(1297, 325), (1298, 326)]):
                with self.subTest(label=label, points=points):
                    labels = self.labels(); labels[label] = points
                    result, click = self.dismiss(labels)
                    self.assertFalse(result); click.assert_not_called()

    def test_ok_above_title_or_far_from_dialog_is_not_clicked(self):
        for button in ((1297, 300), (900, 379), (1297, 600)):
            with self.subTest(button=button):
                labels = self.labels(); labels["OK"] = [button]
                result, click = self.dismiss(labels)
                self.assertFalse(result); click.assert_not_called()



class GameFocusBeforeClickTest(unittest.TestCase):
    """A click meant for Civilization VI waits until it is the front app."""

    def test_a_click_raises_the_game_first_when_something_else_is_in_front(self):
        fronts = iter(["Terminal", "Terminal", "Civ6_Exe_Child"])
        with patch.object(civ6_play.popup_clear, "frontmost",
                          side_effect=lambda: next(fronts)), \
                patch.object(civ6_play, "focus_game") as focus, \
                patch.object(civ6_play, "game_window", return_value=(0, 33, 864, 542)), \
                patch.object(civ6_play.time, "sleep"), \
                patch.object(civ6_play.macos_window, "click_at") as click:
            civ6_play.click_at(10, 20)
        focus.assert_called_once()
        # The raise swallows a click: it is spent on the title bar first.
        self.assertEqual(click.call_args_list, [call(432, 43), call(10, 20)])

    def test_a_game_already_in_front_is_not_refocused(self):
        with patch.object(civ6_play.popup_clear, "frontmost",
                          return_value="Civ6_Exe_Child"), \
                patch.object(civ6_play, "focus_game") as focus, \
                patch.object(civ6_play.macos_window, "click_at") as click:
            civ6_play.click_at(1, 2)
        focus.assert_not_called()
        click.assert_called_once_with(1, 2)

    def test_a_game_that_never_comes_forward_is_said_and_clicked_anyway(self):
        clock = iter(float(n) for n in range(100))
        with patch.object(civ6_play.popup_clear, "frontmost", return_value="Terminal"), \
                patch.object(civ6_play, "focus_game"), \
                patch.object(civ6_play.time, "sleep"), \
                patch.object(civ6_play.time, "monotonic", side_effect=lambda: next(clock)), \
                patch("builtins.print") as said:
            self.assertFalse(civ6_play.ensure_game_frontmost(timeout_s=3.0))
        self.assertIn("not in front", said.call_args.args[0])


class EarlyWindowPlacementTest(unittest.TestCase):
    """The new game's window goes to its corner as soon as it exists."""

    def test_the_window_is_placed_the_moment_it_appears_and_kept_there(self):
        windows = iter([None, None, (0, 0, 1728, 1117), (0, 33, 864, 542)])
        placed = threading.Event()
        stop = threading.Event()
        calls = []

        def place(*args):
            calls.append(args)
            if len(calls) >= 2:
                placed.set()

        with patch.object(civ6_play, "game_window",
                          side_effect=lambda: next(windows, (0, 33, 864, 542))), \
                patch.object(civ6_play, "place_game", side_effect=place), \
                patch.object(civ6_play, "setup_mark") as mark:
            thread = civ6_play.place_window_as_it_appears(None, stop, poll_s=0.001)
            self.assertTrue(placed.wait(5.0))
            stop.set()
            thread.join(5.0)
        self.assertFalse(thread.is_alive())
        self.assertEqual(calls[0], (civ6_play.GAME_SIDE, civ6_play.GAME_FRACTION,
                                    civ6_play.GAME_VFRACTION))
        mark.assert_called_once_with("window_placed")

    def test_a_game_that_exits_ends_the_watch(self):
        process = mock.Mock()
        process.poll.return_value = 1
        with patch.object(civ6_play, "game_window") as window, \
                patch.object(civ6_play, "place_game") as place:
            thread = civ6_play.place_window_as_it_appears(
                process, threading.Event(), poll_s=0.001)
            thread.join(5.0)
        self.assertFalse(thread.is_alive())
        window.assert_not_called()
        place.assert_not_called()


class UnseenGameWindowTest(unittest.TestCase):
    """Setup names a host that cannot see its game instead of waiting it out.

    2026-11-04 (and 09-27, 10-16, 10-27): Civ VI drew its menu, CoreGraphics
    listed the window, System Events could not find the process, and setup spent
    sixteen probes before leaving a game up that would not quit.
    """

    SE_ERROR = 'Can’t get process "Civ6_Exe_Child". (-1728)'

    def note(self, strikes: int, error, windows, record=None):
        record = record or mock.Mock(return_value={"remedy": "restart this Mac"})
        with patch.object(civ6_play.macos_window, "window_probe_error",
                          return_value=error), \
                patch.object(civ6_play.macos_window, "cg_windows",
                             return_value=windows), \
                patch.object(civ6_play.env, "game_pids", return_value=[34853]), \
                patch.object(civ6_play.host_health, "record", record), \
                patch("builtins.print"):
            return civ6_play.note_unseen_game_window(strikes, "civvis-x"), record

    def test_a_system_events_answer_with_no_window_is_not_a_strike(self) -> None:
        result, record = self.note(2, None, [(0, 33, 1634, 1084)])
        self.assertEqual(result, 0)
        record.assert_not_called()

    def test_a_failed_probe_without_a_window_on_screen_is_not_a_strike(self) -> None:
        for windows in ([], None):
            result, record = self.note(2, self.SE_ERROR, windows)
            self.assertEqual(result, 0)
            record.assert_not_called()

    def test_the_third_strike_records_the_fault_and_stops_setup(self) -> None:
        result, record = self.note(0, self.SE_ERROR, [(-991, 58, 1634, 1084)])
        self.assertEqual(result, 1)
        result, record = self.note(1, self.SE_ERROR, [(-991, 58, 1634, 1084)])
        self.assertEqual(result, 2)
        record.assert_not_called()
        result, record = self.note(2, self.SE_ERROR, [(-991, 58, 1634, 1084)])
        self.assertEqual(result, -1)
        evidence = record.call_args.args[0]
        self.assertIn("1634x1084", evidence)
        self.assertIn("-1728", evidence)
        self.assertEqual(record.call_args.kwargs["tag"], "civvis-x")

    VIEW_BRIDGE = ("2026-11-13 15:25:58.042 Civ6_Exe_Child[89016:59924444] "
                   "+[NSXPCSharedListener endpointForReply:withListenerName:replyErrorCode:]: "
                   "an error occurred while attempting to obtain endpoint for listener "
                   "'com.apple.view-bridge': Connection interrupted\n")
    HEALTHY = ("[S_API] SteamAPI_Init(): Loaded steamclient.dylib OK.\n"
               "Setting breakpad minidump AppID = 289070\n")

    def note_with_log(self, strikes: int, text: str | None):
        """A probe System Events ANSWERED (no window), with the game's stdout."""
        with tempfile.TemporaryDirectory() as directory:
            log = Path(directory) / "stdout.log"
            if text is not None:
                log.write_text(text)
            with patch.object(civ6_play, "GAME_STDOUT_LOG", log):
                return self.note(strikes, None, [])

    def test_the_games_own_log_names_the_fault_when_system_events_answers(self) -> None:
        """2026-11-13: System Events counted 0 windows for two whole launches."""
        faulted = self.HEALTHY + self.VIEW_BRIDGE * 3
        result, record = self.note_with_log(0, faulted)
        self.assertEqual(result, 1)
        record.assert_not_called()
        result, record = self.note_with_log(1, faulted)
        self.assertEqual(result, 2)
        result, record = self.note_with_log(2, faulted + self.VIEW_BRIDGE * 4)
        self.assertEqual(result, -1)
        evidence = record.call_args.args[0]
        self.assertIn("com.apple.view-bridge", evidence)
        self.assertIn("7 ", evidence)
        self.assertEqual(record.call_args.kwargs["tag"], "civvis-x")

    def test_a_healthy_short_or_missing_log_is_not_a_strike(self) -> None:
        for text in (self.HEALTHY, self.HEALTHY + self.VIEW_BRIDGE * 2, "", None):
            result, record = self.note_with_log(2, text)
            self.assertEqual(result, 0, text)
            record.assert_not_called()

    def test_no_launch_of_ours_means_no_log_to_read(self) -> None:
        with patch.object(civ6_play, "GAME_STDOUT_LOG", None):
            self.assertIsNone(civ6_play.view_bridge_fault())
            result, record = self.note(2, None, [])
        self.assertEqual(result, 0)
        record.assert_not_called()

    def test_the_launch_names_the_log_the_detector_reads(self) -> None:
        source = Path(civ6_play.__file__).read_text()
        self.assertIn('GAME_STDOUT_LOG = run_dir / "stdout.log"\n', source)
        self.assertIn("game_process = launcher.launch(stdout=GAME_STDOUT_LOG)", source)

    def test_both_bootstraps_count_strikes_and_stop_on_the_fault(self) -> None:
        source = Path(civ6_play.__file__).read_text()
        for name in ("def bootstrap_game(", "def bootstrap_saved_game("):
            start = source.index(name)
            body = source[start:source.index("\ndef ", start + 1)]
            self.assertIn("note_unseen_game_window(unseen_strikes, args.tag)", body)
            self.assertIn("if unseen_strikes < 0:\n                return False", body)
            self.assertIn("unseen_strikes = 0", body)

    def test_a_failed_setup_stops_its_own_child_and_a_configured_game_clears(self) -> None:
        source = Path(civ6_play.__file__).read_text()
        failure = source.index('"could not start a game from the main menu", file=sys.stderr)')
        tail = source[failure:source.index("return 5", failure)]
        self.assertIn('launcher.stop_owned_failed_startup(owned_launch["process"])', tail)
        self.assertIn('owned_launch["process"] = game_process', source)
        configured = source.index('setup_mark("configured", stop=True)')
        self.assertIn("host_health.clear()", source[configured:configured + 200])


class OrderQueueTimingTests(unittest.TestCase):
    @staticmethod
    def arguments(**changes):
        class Defaults(SimpleNamespace):
            def __getattr__(self, name):
                return None
        values = dict(tag="timing-test", game_mode=[], difficulty="DIFFICULTY_SETTLER",
                      map_size="MAPSIZE_SMALL", speed="GAMESPEED_ONLINE",
                      map="Continents.lua", leader="LEADER_TRAJAN",
                      ruleset="RULESET_EXPANSION_2", order_queue=True)
        values.update(changes)
        return Defaults(**values)

    @staticmethod
    def seat(**changes):
        value = dict(difficulty="DIFFICULTY_SETTLER", size="MAPSIZE_SMALL",
                     speed="GAMESPEED_ONLINE", map="Continents.lua",
                     leader="LEADER_TRAJAN", ruleset="RULESET_EXPANSION_2", modes=[])
        value.update(changes)
        return value

    def test_absent_overrides_preserve_mod_defaults_and_older_seats(self):
        config = civ6_play.build_config(self.arguments())
        for _, key, _ in civ6_play.ORDER_QUEUE_TIMINGS:
            self.assertNotIn(key, config)
        self.assertTrue(civ6_play.seat_matches_requested(self.seat(), self.arguments())[0])

    def test_explicit_values_reach_the_actual_baked_config_and_seat_gate(self):
        arguments = self.arguments(order_queue_idle_probe_ticks=8,
                                   order_queue_noop_probe_ticks=8,
                                   order_queue_grace_ticks=30)
        config = civ6_play.build_config(arguments)
        self.assertEqual({k: config[k] for _, k, _ in civ6_play.ORDER_QUEUE_TIMINGS},
                         {"OrderQueueIdleProbeTicks": 8, "OrderQueueNoopProbeTicks": 8,
                          "OrderQueueGraceTicks": 30})
        seat = self.seat(order_queue=True, order_queue_idle_probe_ticks=8,
                         order_queue_noop_probe_ticks=8, order_queue_grace_ticks=30)
        self.assertTrue(civ6_play.seat_matches_requested(seat, arguments)[0])
        for _, _, field in civ6_play.ORDER_QUEUE_TIMINGS:
            with self.subTest(field=field):
                self.assertFalse(civ6_play.seat_matches_requested(
                    {k: v for k, v in seat.items() if k != field}, arguments)[0])

    def test_mismatched_or_non_numeric_readback_cannot_qualify(self):
        arguments = self.arguments(order_queue_idle_probe_ticks=1)
        for observed in [None, True, "1", 0, 2, float("nan"), float("inf")]:
            with self.subTest(observed=observed):
                seat = self.seat(order_queue=True, order_queue_idle_probe_ticks=observed)
                self.assertFalse(civ6_play.seat_matches_requested(seat, arguments)[0])
        self.assertTrue(civ6_play.seat_matches_requested(
            self.seat(order_queue=True, order_queue_idle_probe_ticks=1.0), arguments)[0])

    def test_disabled_or_unreported_queue_cannot_qualify_an_override(self):
        arguments = self.arguments(order_queue_idle_probe_ticks=8)
        for enabled in [None, False]:
            self.assertFalse(civ6_play.seat_matches_requested(
                self.seat(order_queue=enabled, order_queue_idle_probe_ticks=8), arguments)[0])
        with self.assertRaises(ValueError):
            civ6_play.build_config(self.arguments(order_queue=False,
                                                 order_queue_idle_probe_ticks=8))

    def test_invalid_cli_values_are_rejected_before_play(self):
        for attribute, _, _ in civ6_play.ORDER_QUEUE_TIMINGS:
            flag = "--" + attribute.replace("_", "-")
            for value in ["0", "-1", "8.5", "bad"]:
                with self.subTest(flag=flag, value=value), \
                        patch.object(civ6_play, "play") as play, \
                        patch.object(sys, "stderr", io.StringIO()), \
                        self.assertRaises(SystemExit) as stopped:
                    civ6_play.main([flag, value])
                self.assertEqual(stopped.exception.code, 2)
                play.assert_not_called()
        with patch.object(civ6_play, "play") as play, \
                patch.object(sys, "stderr", io.StringIO()), \
                self.assertRaises(SystemExit) as stopped:
            civ6_play.main(["--no-order-queue", "--order-queue-idle-probe-ticks", "8"])
        self.assertEqual(stopped.exception.code, 2)
        play.assert_not_called()

    def test_direct_config_callers_cannot_bypass_numeric_validation(self):
        for value in [0, -1, True, "8", 8.0]:
            with self.subTest(value=value), self.assertRaises(ValueError):
                civ6_play.build_config(self.arguments(order_queue_idle_probe_ticks=value))


if __name__ == "__main__":
    unittest.main()


class TheSetupScreenIsReadOnceAndLookedAtNotSleptThrough(unittest.TestCase):
    """The setup levers of 2026-08-24: no flat sleeps, one OCR pass per capture."""

    def setUp(self) -> None:
        civ6_play._OCR_CACHE.clear()

    def test_poll_screen_returns_the_moment_the_screen_answers(self) -> None:
        clock = {"now": 0.0}
        reads = iter([None, None, ("point", ["a", "b", "c", "d"])])
        slept = []

        def sleep(seconds: float) -> None:
            slept.append(seconds)
            clock["now"] += seconds

        with patch.object(civ6_play.time, "monotonic", lambda: clock["now"]), \
             patch.object(civ6_play.time, "sleep", sleep):
            result = civ6_play._poll_screen(lambda: next(reads), budget_s=20.0, poll_s=3.0)

        self.assertEqual(result, ("point", ["a", "b", "c", "d"]))
        self.assertEqual(slept, [3.0, 3.0])

    def test_poll_screen_gives_up_after_its_budget_without_a_flat_sleep(self) -> None:
        clock = {"now": 0.0}
        looks = []

        def sleep(seconds: float) -> None:
            clock["now"] += seconds

        with patch.object(civ6_play.time, "monotonic", lambda: clock["now"]), \
             patch.object(civ6_play.time, "sleep", sleep):
            result = civ6_play._poll_screen(lambda: looks.append(1), budget_s=20.0, poll_s=3.0)

        self.assertIsNone(result)
        # Looks at 0, 3, 6, 9, 12, 15 and 18 s, and one last look once the
        # budget has run out at 21 s -- eight, where one flat sleep gave one.
        self.assertEqual(len(looks), 8)

    def _looks(self, look_s: float, readable_at: float, **kw) -> tuple[list[float], float]:
        """When each look starts, and when the poll returns, for a screen that
        answers from ``readable_at``; a look takes ``look_s``."""
        clock = {"now": 0.0}
        looks: list[float] = []

        def sleep(seconds: float) -> None:
            clock["now"] += seconds

        def read():
            looks.append(round(clock["now"], 3))
            clock["now"] += look_s
            return "menu" if looks[-1] >= readable_at else None

        with patch.object(civ6_play.time, "monotonic", lambda: clock["now"]), \
             patch.object(civ6_play.time, "sleep", sleep):
            result = civ6_play._poll_screen(read, **kw)
        return looks, clock["now"] if result else float("inf")

    def test_the_first_menu_poll_looks_about_every_second_late_in_the_boot(self) -> None:
        # A look of 0.9 s: every 2.4 s for the first eight seconds of the
        # poll, every 1.2 s after them (the look begun at 7.2 s ends at 8.1).
        looks, _ = self._looks(0.9, 99.0, budget_s=14.0, poll_s=1.5,
                               quick_after_s=8.0, quick_poll_s=0.3)
        self.assertEqual(looks, [0.0, 2.4, 4.8, 7.2, 8.4, 9.6, 10.8, 12.0, 13.2])
        # A menu that draws 12.5 s into the poll (about +25 s after launch) is
        # read by the look at 13.2 s, not the one at 14.4 s.
        quick, quick_done = self._looks(0.9, 12.5, budget_s=40.0, poll_s=1.5,
                                        quick_after_s=8.0, quick_poll_s=0.3)
        slow, slow_done = self._looks(0.9, 12.5, budget_s=40.0, poll_s=1.5)
        self.assertEqual((quick[-1], slow[-1]), (13.2, 14.4))
        self.assertAlmostEqual(slow_done - quick_done, 1.2, places=6)

    def test_without_both_quick_settings_the_poll_is_what_it_was(self) -> None:
        plain, _ = self._looks(0.9, 99.0, budget_s=14.0, poll_s=1.5)
        self.assertEqual(plain, [0.0, 2.4, 4.8, 7.2, 9.6, 12.0, 14.4])
        for kw in ({"quick_after_s": 8.0}, {"quick_poll_s": 0.3},
                   {"quick_after_s": 8.0, "quick_poll_s": 1.5},     # not quicker
                   {"quick_after_s": 8.0, "quick_poll_s": 9.0},     # never slower
                   {"quick_after_s": 8.0, "quick_poll_s": -1.0}):
            with self.subTest(kw=kw):
                looks, _ = self._looks(0.9, 99.0, budget_s=14.0, poll_s=1.5, **kw)
                self.assertEqual(looks, plain)

    def test_only_the_first_top_menu_attempt_is_quickened(self) -> None:
        import inspect
        source = inspect.getsource(civ6_play.bootstrap_game)
        call = source.split("top = _poll_screen(read_top_menu")[1].split("\n        menu_point")[0]
        self.assertIn("quick_after_s=FIRST_MENU_QUICK_AFTER_S if attempt == 1 else None", call)
        self.assertIn("quick_poll_s=FIRST_MENU_QUICK_POLL_S if attempt == 1 else None", call)
        self.assertIn("sub = _poll_screen(read_submenu)", source)
        self.assertLess(civ6_play.FIRST_MENU_QUICK_POLL_S, civ6_play.SCREEN_POLL_S)
        # The quick phase starts before the earliest menu seen (+23.3 s after
        # launch, the poll beginning at +11 to +13 s) and inside the budget.
        self.assertLessEqual(civ6_play.FIRST_MENU_QUICK_AFTER_S, 10.0)
        self.assertLess(civ6_play.FIRST_MENU_QUICK_AFTER_S, civ6_play.FIRST_MENU_POLL_BUDGET_S)

    def test_the_first_menu_attempt_outlasts_the_boot_logos(self) -> None:
        # 18 of 24 games on 2026-11-03 ran attempt 1's 20 s budget out seconds
        # before the menu drew (+30-34 s vs +31-41 s) and re-paid the attempt
        # preamble. Only attempt 1 starts under the logos, so only it waits longer.
        import inspect
        self.assertGreaterEqual(civ6_play.FIRST_MENU_POLL_BUDGET_S, 40.0)
        self.assertLess(civ6_play.SCREEN_POLL_BUDGET_S, civ6_play.FIRST_MENU_POLL_BUDGET_S)
        source = inspect.getsource(civ6_play.bootstrap_game)
        call = source.split("top = _poll_screen(read_top_menu")[1].split("\n        menu_point")[0]
        self.assertIn("FIRST_MENU_POLL_BUDGET_S", call)
        self.assertIn("if attempt == 1 else SCREEN_POLL_BUDGET_S", call)
        # The submenu read keeps the ordinary budget.
        self.assertIn("sub = _poll_screen(read_submenu)", source)

    def test_the_bootstrap_polls_the_menu_instead_of_sleeping_twenty_seconds(self) -> None:
        import inspect
        source = inspect.getsource(civ6_play.bootstrap_game)
        self.assertIn("_poll_screen(read_top_menu, budget_s=", source)
        self.assertIn("_poll_screen(read_submenu)", source)
        # Two flat waits remain and neither is on the path every game takes:
        # no game WINDOW yet (the launcher has already seen the menu in the
        # log by then), and a submenu that read rows but no Create Game label.
        # The unreadable-menu and no-submenu branches -- the ones the ledger's
        # first attempt of every game hit -- sleep nothing after the poll.
        self.assertEqual(source.count("time.sleep(20.0)"), 2)
        unreadable = source.split("refusing a blind menu click")[1].split("click_at(*menu_point)")[0]
        self.assertNotIn("time.sleep(20.0)", unreadable)
        no_submenu = source.split("the menu is not ready yet")[1].split("blind_strikes = 0\n        if len(rows) > 6")[0]
        self.assertNotIn("time.sleep(20.0)", no_submenu)

    def test_a_retry_with_the_submenu_open_does_not_click_single_player_again(self) -> None:
        import inspect
        source = inspect.getsource(civ6_play.bootstrap_game)
        guard = source.index('_observed_label_point(menushot, "Create Game", bounds)')
        click = source.index("click_at(*menu_point)")
        self.assertLess(guard, click)
        self.assertIn("attempt > 1 and", source[guard - 80:guard],
                      "the first attempt pays no extra read")
        self.assertIn("else:\n            click_at(*menu_point)", source)

    def test_a_capture_is_recognized_once_until_it_changes(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            shot = Path(temporary) / "panel.png"
            shot.write_bytes(b"first capture")
            with patch.object(civ6_play.macos_ocr, "recognize",
                              return_value=[{"text": "Settler"}]) as recognize:
                first = civ6_play.recognize_once(shot)
                second = civ6_play.recognize_once(shot)
                first.append({"text": "mutated by the caller"})
                third = civ6_play.recognize_once(shot)
                shot.write_bytes(b"a fresh capture under the same name!")
                fourth = civ6_play.recognize_once(shot)

        self.assertEqual(recognize.call_count, 2)
        self.assertEqual(second, [{"text": "Settler"}])
        self.assertEqual(third, [{"text": "Settler"}])
        self.assertEqual(fourth, [{"text": "Settler"}])

    def _window_shot(self, folder: Path) -> Path:
        from PIL import Image
        shot = folder / "setup.png"
        Image.new("RGB", (3456, 2234), (10, 10, 10)).save(shot)
        return shot

    @unittest.skipUnless(_HAVE_PIL, "Pillow is not installed")
    def test_a_window_read_maps_its_boxes_back_to_the_full_capture(self) -> None:
        seen = {}

        def recognize(path):
            from PIL import Image
            seen["path"] = Path(path)
            seen["size"] = Image.open(path).size
            return [{"text": "Single Player", "x": 0.5, "y": 0.5, "width": 0.1, "height": 0.1}]

        with tempfile.TemporaryDirectory() as temporary:
            shot = self._window_shot(Path(temporary))
            with patch.object(civ6_play, "desktop_size", return_value=(1728, 1117)), \
                 patch.object(civ6_play.macos_ocr, "recognize", side_effect=recognize):
                observations = civ6_play.recognize_once(shot, (0, 33, 864, 542))
        # Window +8 pt each side at 2x: x 0..1744, y 50..1166 of 3456x2234.
        self.assertEqual(seen["size"], (1744, 1116))
        self.assertNotEqual(seen["path"], shot)
        self.assertFalse(seen["path"].exists(), "the temporary crop is removed")
        box = observations[0]
        self.assertEqual(box["text"], "Single Player")
        self.assertAlmostEqual(box["x"], (0.5 * 1744 + 0) / 3456)
        self.assertAlmostEqual(box["y"], (0.5 * 1116 + 50) / 2234)
        self.assertAlmostEqual(box["width"], 0.1 * 1744 / 3456)
        self.assertAlmostEqual(box["height"], 0.1 * 1116 / 2234)

    @unittest.skipUnless(_HAVE_PIL, "Pillow is not installed")
    def test_window_and_full_reads_are_cached_apart(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            shot = self._window_shot(Path(temporary))
            with patch.object(civ6_play, "desktop_size", return_value=(1728, 1117)), \
                 patch.object(civ6_play.macos_ocr, "recognize",
                              return_value=[{"text": "x", "x": 0, "y": 0, "width": 0, "height": 0}]
                              ) as recognize:
                civ6_play.recognize_once(shot)
                civ6_play.recognize_once(shot, (0, 33, 864, 542))
                civ6_play.recognize_once(shot)
                civ6_play.recognize_once(shot, (0, 33, 864, 542))
        self.assertEqual(recognize.call_count, 2)

    def test_an_unreadable_image_falls_back_to_the_full_capture(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            shot = Path(temporary) / "broken.png"
            shot.write_bytes(b"not a png")
            with patch.object(civ6_play, "desktop_size", return_value=(1728, 1117)), \
                 patch.object(civ6_play.macos_ocr, "recognize",
                              return_value=[{"text": "Create Game"}]) as recognize:
                observations = civ6_play.recognize_once(shot, (0, 33, 864, 542))
        recognize.assert_called_once_with(shot)
        self.assertEqual(observations, [{"text": "Create Game"}])

    def test_the_setup_readers_read_the_window_only(self) -> None:
        import inspect
        for fn, call in ((civ6_play._setup_current_value, "recognize_once(path, bounds)"),
                         (civ6_play._setup_current_leader, "recognize_once(path, bounds)"),
                         (civ6_play._map_picker_labels, "_menu_ocr_observations(path, bounds)"),
                         (civ6_play._observed_label_points, "_menu_ocr_observations(path, bounds)"),
                         (civ6_play._main_menu_rows, "_menu_ocr_observations(path, bounds)")):
            self.assertIn(call, inspect.getsource(fn), fn.__name__)
        # The main-menu check reads the window too: the desktop beside it holds
        # the CIVVIS mirror, whose turn box reads "POV: Single Player".
        self.assertNotIn("_menu_ocr_observations(path)",
                         inspect.getsource(civ6_play._main_menu_rows))

    def test_a_missing_capture_is_not_cached_and_still_raises(self) -> None:
        with patch.object(civ6_play.macos_ocr, "recognize",
                          side_effect=OSError("no such file")):
            with self.assertRaises(OSError):
                civ6_play.recognize_once(Path("/nowhere/at/all.png"))
        self.assertEqual(civ6_play._OCR_CACHE, {})

    def test_a_dropdown_starts_from_the_capture_another_row_proved_on(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            proved = Path(temporary) / "dropdown-difficulty-selected.png"
            proved.write_bytes(b"x")
            out: dict = {}
            with patch.object(civ6_play, "screenshot") as screenshot, \
                 patch.object(civ6_play, "_setup_current_value",
                              return_value=("MAPSIZE_SMALL", (10, 20))) as read, \
                 patch.object(civ6_play, "click_at") as click:
                ok = civ6_play.set_dropdown((0, 0, 756, 480), "map_size", "MAPSIZE_SMALL",
                                            Path(temporary), panel=proved, panel_out=out)

        self.assertTrue(ok)
        screenshot.assert_not_called()
        read.assert_called_once_with(proved, (0, 0, 756, 480), "map_size")
        click.assert_not_called()
        self.assertEqual(out["shot"], proved)

    def test_a_selection_is_read_back_twice_before_the_list_is_reopened(self) -> None:
        reads = iter([
            ("GAMESPEED_STANDARD", (700, 300)),   # closed panel: not yet Online
            None,                                  # first readback: list still closing
            ("GAMESPEED_ONLINE", (700, 300)),     # second look: it took
        ])
        out: dict = {}
        input_order = []
        with tempfile.TemporaryDirectory() as temporary, \
             patch.object(civ6_play, "screenshot") as screenshot, \
             patch.object(civ6_play, "_setup_current_value", side_effect=lambda *a: next(reads)), \
             patch.object(civ6_play, "_observed_label_point", return_value=(700, 340)), \
             patch.object(civ6_play, "focus_game",
                          side_effect=lambda *_args: input_order.append("focus")), \
             patch.object(civ6_play, "click_at",
                          side_effect=lambda *_args: input_order.append("click")) as click, \
             patch.object(civ6_play.macos_input, "move") as move, \
             patch.object(civ6_play.time, "sleep"):
            ok = civ6_play.set_dropdown((0, 0, 756, 480), "speed", "GAMESPEED_ONLINE",
                                        Path(temporary), panel_out=out)
            again = Path(temporary) / "dropdown-speed-selected-again.png"

        self.assertTrue(ok)
        # Open, select, then dismiss on artwork before reading the closed panel.
        self.assertEqual(click.call_args_list, [call(700, 300), call(700, 340), call(113, 408)])
        self.assertEqual(input_order, ["focus", "click", "focus", "click", "click"])
        self.assertEqual(move.call_args_list, [call(113, 408), call(113, 408)])
        self.assertEqual(screenshot.call_args_list[-1], call(again))
        self.assertEqual(out["shot"], again)

    def test_a_late_open_dropdown_is_selected_without_closing_it(self) -> None:
        """A slow UI may process the first proved click after its first read."""
        reads = iter([
            ("GAMESPEED_STANDARD", (700, 300)),
            ("GAMESPEED_ONLINE", (700, 300)),
        ])
        with tempfile.TemporaryDirectory() as temporary, \
             patch.object(civ6_play, "screenshot") as screenshot, \
             patch.object(civ6_play, "_setup_current_value",
                          side_effect=lambda *a: next(reads)), \
             patch.object(civ6_play, "_observed_label_point",
                          side_effect=[None, (700, 340)]) as observed, \
             patch.object(civ6_play, "focus_game"), \
             patch.object(civ6_play, "click_at") as click, \
             patch.object(civ6_play.macos_input, "move") as move, \
             patch.object(civ6_play.time, "sleep") as sleep:
            ok = civ6_play.set_dropdown((0, 0, 756, 480), "speed", "GAMESPEED_ONLINE",
                                        Path(temporary))

        self.assertTrue(ok)
        # First click opens the list late.  The retry waits, proves Online is
        # now rendered, and clicks that row rather than toggling Standard again.
        self.assertEqual(click.call_args_list, [call(700, 300), call(700, 340), call(113, 408)])
        self.assertEqual(move.call_args_list, [call(113, 408), call(113, 408)])
        self.assertEqual(observed.call_count, 2)
        self.assertIn(call(2.0), sleep.call_args_list)
        self.assertEqual(screenshot.call_args_list[-1],
                         call(Path(temporary) / "dropdown-speed-selected.png"))

    def test_retry_matching_selected_field_does_not_leave_dropdown_open(self) -> None:
        # The first capture is unreadable; the next one shows the correct
        # closed King field. The retry's option lookup clicks that field and
        # opens it. Its header still reads King even while the list is open.
        opened = False
        captures = {}
        reads = 0

        def capture(path):
            captures[path] = opened

        def click(x, y):
            nonlocal opened
            opened = not opened if (x, y) == (400, 230) else False

        def selected(*args):
            nonlocal reads
            reads += 1
            return None if reads == 1 else ("DIFFICULTY_KING", (400, 230))

        out = {}
        with tempfile.TemporaryDirectory() as temporary, \
             patch.object(civ6_play, "screenshot", side_effect=capture), \
             patch.object(civ6_play, "_setup_current_value", side_effect=selected), \
             patch.object(civ6_play, "_observed_label_point", return_value=(400, 230)), \
             patch.object(civ6_play, "focus_game"), \
             patch.object(civ6_play, "click_at", side_effect=click), \
             patch.object(civ6_play.macos_input, "move"), \
             patch.object(civ6_play.time, "sleep"):
            ok = civ6_play.set_dropdown((0, 33, 864, 542), "difficulty", "DIFFICULTY_KING",
                                        Path(temporary), panel_out=out)
        self.assertTrue(ok)
        self.assertFalse(opened, "the next field must not be covered by a dropdown")
        self.assertFalse(captures[out["shot"]], "the handed-off image must show the closed panel")

    def test_the_leader_picker_walks_straight_to_where_it_found_the_leader_last_game(self) -> None:
        bounds = (756, 33, 756, 480)
        row = {"text": "Jadwiga", "x": 0.73, "y": 0.30, "width": 0.04, "height": 0.02}
        selected = {"text": "Jadwiga", "x": 0.73, "y": 0.155, "width": 0.04, "height": 0.02}
        with tempfile.TemporaryDirectory() as temporary:
            hint_dir = Path(temporary) / "control"
            hint_dir.mkdir()
            civ6_play.write_leader_hint(hint_dir, "LEADER_JADWIGA", 15)
            run_dir = hint_dir / "run"
            run_dir.mkdir()
            with patch.object(civ6_play, "screenshot",
                              side_effect=lambda p: Path(p).write_bytes(b"x") or True) as shots, \
                 patch.object(civ6_play, "_leader_picker_open", return_value=True), \
                 patch.object(civ6_play, "_setup_current_leader",
                              return_value=("Random Leader", (1134, 140))), \
                 patch.object(civ6_play, "desktop_size", return_value=(1512, 982)), \
                 patch.object(civ6_play, "_leader_ocr", side_effect=[[row], [selected]]), \
                 patch.object(civ6_play.macos_input, "move"), \
                 patch.object(civ6_play.macos_input, "scroll") as scroll, \
                 patch.object(civ6_play, "click_at") as click, \
                 patch.object(civ6_play.time, "sleep"):
                found = civ6_play.select_requested_leader(bounds, "LEADER_JADWIGA", run_dir,
                                                          hint_dir=hint_dir)

            self.assertTrue(found)
            # One reset, fifteen wheel steps with no photograph, then ONE picker capture.
            self.assertEqual(scroll.call_args_list[0], call(civ6_play.LEADER_SCROLL_RESET))
            self.assertEqual(scroll.call_count, 16)
            picker_shots = [c for c in shots.call_args_list
                            if "leader-picker-" in str(c.args[0]) and "-1" in str(c.args[0])]
            self.assertEqual([Path(c.args[0]).name for c in picker_shots], ["leader-picker-15.png"])
            self.assertEqual(click.call_count, 2)
            self.assertEqual(civ6_play.read_leader_hint(hint_dir, "LEADER_JADWIGA"), 15)

    def test_a_stale_hint_falls_back_to_the_whole_roster(self) -> None:
        bounds = (756, 33, 756, 480)
        row = {"text": "Jadwiga", "x": 0.73, "y": 0.30, "width": 0.04, "height": 0.02}
        selected = {"text": "Jadwiga", "x": 0.73, "y": 0.155, "width": 0.04, "height": 0.02}
        # Three hinted looks miss, then the roster walk finds it at step 2.
        looks = [[], [], [], [], [], [row], [selected]]
        with tempfile.TemporaryDirectory() as temporary:
            hint_dir = Path(temporary)
            civ6_play.write_leader_hint(hint_dir, "LEADER_JADWIGA", 15)
            run_dir = hint_dir / "run"
            run_dir.mkdir()
            with patch.object(civ6_play, "screenshot",
                              side_effect=lambda p: Path(p).write_bytes(b"x") or True), \
                 patch.object(civ6_play, "_leader_picker_open", return_value=True), \
                 patch.object(civ6_play, "_setup_current_leader",
                              return_value=("Random Leader", (1134, 140))), \
                 patch.object(civ6_play, "desktop_size", return_value=(1512, 982)), \
                 patch.object(civ6_play, "_leader_ocr", side_effect=looks), \
                 patch.object(civ6_play.macos_input, "move"), \
                 patch.object(civ6_play.macos_input, "scroll") as scroll, \
                 patch.object(civ6_play, "click_at"), \
                 patch.object(civ6_play.time, "sleep"):
                found = civ6_play.select_requested_leader(bounds, "LEADER_JADWIGA", run_dir,
                                                          hint_dir=hint_dir)

            self.assertTrue(found)
            resets = [c for c in scroll.call_args_list if c == call(civ6_play.LEADER_SCROLL_RESET)]
            self.assertEqual(len(resets), 2)
            self.assertEqual(civ6_play.read_leader_hint(hint_dir, "LEADER_JADWIGA"), 2)

    def test_without_a_hint_directory_nothing_is_remembered(self) -> None:
        self.assertEqual(civ6_play.read_leader_hint(None, "LEADER_TRAJAN"), 0)
        civ6_play.write_leader_hint(None, "LEADER_TRAJAN", 4)  # must not raise
        with tempfile.TemporaryDirectory() as temporary:
            (Path(temporary) / civ6_play.LEADER_HINT_FILE).write_text("not json")
            self.assertEqual(civ6_play.read_leader_hint(Path(temporary), "LEADER_TRAJAN"), 0)
            civ6_play.write_leader_hint(Path(temporary), "LEADER_TRAJAN", 99)  # out of range
            self.assertEqual(civ6_play.read_leader_hint(Path(temporary), "LEADER_TRAJAN"), 0)


class EveryArgparseHelpStringCanActuallyBeRendered(unittest.TestCase):
    """`--help` must not traceback, and for two harness CLIs it did.

    ⚠ `civ6_play.py --help` and `civ6_civvis_climb.py --help` both died with a
    traceback on EVERY interpreter on this host, because argparse formats each
    help string as `help % params` and both said "60% of the leader's score".
    Python 3.9 (the production `/usr/bin/python3`) raised
    `TypeError: %o format: an integer is required, not dict` from `_expand_help`
    at print time; Python 3.14 raises `ValueError: badly formed help string`
    eagerly from `add_argument`, which took the climb's whole parser down and
    turned 24 of its unit tests into errors. A literal percent in an argparse
    help string must be written `%%`.

    Scanned by AST rather than by importing each tool, because most of them
    reach the screen, the Steam install or the network at import time.
    """

    #: argparse substitutes `%(name)s`-style mapping keys; everything else that
    #: follows a `%` has to be an escaped `%%` or the format blows up.
    _SPEC = re.compile(
        r"%(?:%|\((?P<name>\w+)\)[-#0 +]*\d*(?:\.\d+)*[hlL]?"
        r"[diouxXeEfFgGcrsa])")

    @classmethod
    def _unformattable_offsets(cls, text: str) -> list[int]:
        offsets, index = [], 0
        while True:
            found = text.find("%", index)
            if found < 0:
                return offsets
            matched = cls._SPEC.match(text, found)
            if matched:
                index = matched.end()
            else:
                offsets.append(found)
                index = found + 1

    def test_no_tool_hides_a_bare_percent_in_an_argparse_help_string(self):
        import ast

        tools = Path(__file__).resolve().parent
        offenders = []
        for source_file in sorted(tools.rglob("*.py")):
            if "__pycache__" in source_file.parts:
                continue
            try:
                tree = ast.parse(source_file.read_text(encoding="utf-8"))
            except SyntaxError:  # pragma: no cover - a parse failure is its own test
                continue
            for node in ast.walk(tree):
                if not isinstance(node, ast.Call):
                    continue
                name = getattr(node.func, "attr", None) or getattr(
                    node.func, "id", None)
                if name != "add_argument":
                    continue
                for keyword in node.keywords:
                    if keyword.arg != "help":
                        continue
                    try:
                        value = ast.literal_eval(keyword.value)
                    except Exception:
                        continue
                    if isinstance(value, str) and self._unformattable_offsets(value):
                        offenders.append(
                            f"{source_file.name}:{node.lineno}: {value}")
        self.assertEqual(offenders, [], "write a literal percent as %%:\n"
                         + "\n".join(offenders))

    def test_the_two_harness_entry_points_render_their_own_help(self):
        """The regression itself: both CLIs must print help and exit 0."""
        import subprocess

        tools = Path(__file__).resolve().parent
        for script in ("civ6_play.py", "civ6_civvis_climb.py"):
            with self.subTest(script=script):
                done = subprocess.run(
                    [sys.executable, str(tools / script), "--help"],
                    capture_output=True, text=True, timeout=120)
                self.assertEqual(done.returncode, 0, done.stderr[-2000:])
                self.assertIn("--restart-below-leader-ratio", done.stdout)


class FinishedRunsStopKeepingTheirScreenshots(unittest.TestCase):
    """⚠ There was no retention at all, and it filled 179 GB.

    `~/civvis-civ6-runs` held 852 runs on 2026-08-28. 97 % of a run is PNG: the
    setup polls photograph the whole Retina desktop at ~10 MB a frame, and one
    run that struggled through its leader intro left 360 of them — 2 GB for a
    single game. Nothing read those images after the day they were taken and
    nothing deleted them, so "run games indefinitely" was also "fill the disk".

    Every `events.jsonl` is kept forever: that is what the censuses read.
    """

    @staticmethod
    def _run(root: Path, name: str, age_days: float, shots: int = 3) -> Path:
        run = root / name
        run.mkdir(parents=True)
        for index in range(shots):
            (run / f"setup-{index}.png").write_bytes(b"\x89PNG" + b"0" * 1000)
        (run / "events.jsonl").write_text('{"kind":"turn"}\n')
        (run / "why.log").write_text("because\n")
        stamp = time.time() - age_days * 86400
        os.utime(run, (stamp, stamp))
        return run

    def test_old_runs_lose_their_pngs_and_keep_every_other_artefact(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            old = self._run(root, "civvis-old", age_days=30)
            fresh = self._run(root, "civvis-fresh", age_days=1)

            runs, freed = civ6_play.prune_old_run_screenshots(root, days=7)

            self.assertEqual(runs, 1)
            self.assertGreater(freed, 3000)
            self.assertEqual(list(old.glob("*.png")), [])
            self.assertTrue((old / "events.jsonl").is_file(),
                            "the census evidence must survive")
            self.assertTrue((old / "why.log").is_file())
            self.assertEqual(len(list(fresh.glob("*.png"))), 3,
                             "a run inside the window keeps its screenshots")

    def test_a_zero_window_keeps_everything(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            old = self._run(root, "civvis-old", age_days=400)
            self.assertEqual(civ6_play.prune_old_run_screenshots(root, days=0),
                             (0, 0))
            self.assertEqual(len(list(old.glob("*.png"))), 3)

    def test_a_missing_root_is_not_an_error(self):
        with tempfile.TemporaryDirectory() as tmp:
            self.assertEqual(
                civ6_play.prune_old_run_screenshots(Path(tmp) / "absent", days=7),
                (0, 0))

    def test_the_window_comes_from_the_environment_when_asked(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            old = self._run(root, "civvis-old", age_days=3)
            with mock.patch.dict(os.environ, {"CIVVIS_RUN_SHOT_DAYS": "1"}):
                runs, _ = civ6_play.prune_old_run_screenshots(root)
            self.assertEqual(runs, 1)
            self.assertEqual(list(old.glob("*.png")), [])
            # A value that is not a number must not take the harness down.
            with mock.patch.dict(os.environ, {"CIVVIS_RUN_SHOT_DAYS": "soon"}):
                self.assertEqual(
                    civ6_play.prune_old_run_screenshots(root), (0, 0))

    def test_a_new_run_prunes_before_it_starts_writing(self):
        source = (Path(__file__).resolve().parent / "civ6_play.py").read_text(
            encoding="utf-8")
        self.assertIn("run_dir.mkdir(parents=True, exist_ok=True)\n"
                      "    # Bound the corpus before adding to it.", source)
        self.assertIn("prune_old_run_screenshots()", source)


class AnUnreadableMenuLooksForTheBackItRenders(unittest.TestCase):
    """⚠ The recovery click was itself an unverified coordinate.

    Two lines above it, the same branch prints "refusing a blind menu click".
    Then, after three wasted attempts, it clicked `(0.723, 0.177)` — where BACK
    sits on the setup pages — guessed.

    Measured on 2026-08-28, attempts 12-14 of run civvis-20260828T144631Z: the
    top menu was unreadable because a SELECT MAP modal was covering it, and
    that modal renders "Back" in the same corner, legibly. The screenshots were
    3456x2234 with 256 distinct luma values, so nothing was wrong with them —
    the harness spent three full-Retina Vision passes discovering nothing.
    """

    def _source(self) -> str:
        return (Path(__file__).resolve().parent / "civ6_play.py").read_text(
            encoding="utf-8")

    def test_the_rendered_back_is_tried_before_the_guessed_ratio(self):
        source = self._source()
        observed = source.index(
            'back_point = _observed_label_point(menushot, "Back", bounds)')
        guessed = source.index('click_at(int(x + w * 0.723), int(y + h * 0.177))')
        self.assertLess(observed, guessed,
                        "the read label must be tried before the guess")

    def test_a_read_back_does_not_spend_a_blind_strike(self):
        """The strike counter exists for a screen nothing can be read on."""
        source = self._source()
        block = source[source.index(
            'back_point = _observed_label_point(menushot, "Back", bounds)'):]
        block = block[:block.index("blind_strikes += 1")]
        self.assertIn("blind_strikes = 0", block)
        self.assertIn("continue", block)

    def test_the_guessed_ratio_survives_as_the_last_resort(self):
        """A screen where even Back cannot be read must behave as before."""
        source = self._source()
        self.assertIn("if blind_strikes >= 3:", source)
        self.assertIn('click_at(int(x + w * 0.723), int(y + h * 0.177))', source)

    def test_the_reason_names_the_dialog_rather_than_the_ocr(self):
        """The log said "not readable", which read as an OCR fault. It was not."""
        self.assertIn("a dialog is covering the menu", self._source())


class OperatorRetireNativeTest(unittest.TestCase):
    """A host retirement must stay inside Civ VI's native action channel."""

    @staticmethod
    def _source() -> str:
        return Path(civ6_play.__file__).read_text()

    def test_the_host_writes_a_native_order_and_waits_for_the_mod_ack(self):
        source = self._source()
        self.assertIn("request_retire(\n                orders_db_path", source)
        self.assertIn("operator_retire.record_retired(", source)
        self.assertIn('elif kind == "retired":', source)
        self.assertIn("OPERATOR_RETIRE_SETTLE_S", source)

    def test_no_pause_menu_or_screen_click_path_remains(self):
        source = self._source()
        self.assertNotIn("retire_from_game_menu", source)
        self.assertNotIn("operator-retire-menu.png", source)

    def test_a_native_acknowledgement_cannot_be_reclassified_as_setup_failure(self):
        self.assertEqual(
            civ6_play.summary_reason(
                {"operator_retire_event": {"kind": "retired"},
                 "ruleset_match": False, "mode_mismatch": True,
                 "seat": {"difficulty": "DIFFICULTY_PRINCE"}, "configured": False},
                "stopped"),
            "operator_retired")


class AStoppedRunStillLeavesARecord(unittest.TestCase):
    """⚠⚠⚠ A KILLED RUN LEFT NO RECORD AT ALL, AND THAT IS MOST OF THEM.

    `summary.json` is written near the end of `main`, so a run stopped by a
    signal left an events file and nothing else. Measured 2026-08-30 over the
    08-29/30 runs: **53 of 64 runs had no summary** — 17% coverage — and the
    missing 83% are precisely the parked cores the wedge watchdog kills, the
    dominant way a run dies. Every "how our games end" tally, the abandon rate
    and the win rate were computed over the survivors only.
    """

    def _config(self) -> dict:
        return {"Difficulty": "DIFFICULTY_KING", "MapSize": "MAPSIZE_SMALL",
                "GameSpeed": "GAMESPEED_ONLINE", "MaxTurns": 250,
                "MapSeed": None}

    def test_it_records_what_the_run_had_reached(self):
        state = {"turn": 118, "score": 240, "cities_at_60": 3,
                 "outcome": None, "abandoned": None}
        row = civ6_play.partial_summary("civvis-x", self._config(), state)
        self.assertEqual(row["last_turn"], 118)
        self.assertEqual(row["last_score"], 240)
        self.assertEqual(row["cities_at_60"], 3)
        self.assertEqual(row["difficulty"], "DIFFICULTY_KING")
        self.assertEqual(row["tag"], "civvis-x")

    def test_it_is_marked_partial_and_killed(self):
        """A stopped run must never be mistaken for a played one."""
        row = civ6_play.partial_summary("civvis-x", self._config(),
                                        {"turn": 1, "score": -1})
        self.assertIs(row["partial"], True)
        self.assertEqual(row["reason"], "killed")

    def test_t9_partial_keeps_the_original_native_seat_and_seeds(self):
        tag = "civvis-t9-20261201T055459Z"
        seat = {"kind": "seat", "ctx": "agent", "run": tag, "players": 2,
                "map_seed": -1833055359, "game_seed": -1833055360}
        row = civ6_play.partial_summary(tag, self._config(), {"seat": seat, "outcome": None})
        self.assertEqual(row["seat"], seat)
        self.assertIsNone(row["outcome"])
        for mismatch in ({"run": "other"}, {"ctx": "setup"}):
            row = civ6_play.partial_summary(tag, self._config(), {"seat": {**seat, **mismatch}})
            self.assertNotIn("seat", row)

    def test_a_run_that_never_played_is_still_honest(self):
        """A run that never reached a turn records nothing rather than a zero:
        a missing key stays None so the ledger cannot read it as a played
        game at turn 0."""
        row = civ6_play.partial_summary("civvis-x", self._config(), {})
        self.assertIsNone(row["last_turn"])
        self.assertIsNone(row["cities_at_60"])

    def test_the_fallback_measures_the_research_gap_before_writing(self):
        """A killed run is most of the record; its tech marks must be read
        from events.jsonl inside the shutdown hook, and never fail it."""
        source = (Path(__file__).resolve().parent
                  / "civ6_play.py").read_text(encoding="utf-8")
        block = source[source.index("def _partial_summary_if_stopped"):
                       source.index("atexit.register(_partial_summary_if_stopped)")]
        self.assertIn('civ6_ladder.tech_marks(run_dir / "events.jsonl")', block)
        self.assertIn('partial["tech_marks"] = marks', block)
        self.assertLess(block.index('partial["tech_marks"]'),
                        block.index("path.write_text"))

    def test_the_fallback_measures_the_space_race_before_writing(self):
        """The deep Emperor games that get launches in are the ones the
        harness ends by hand, so the shutdown hook must carry them too."""
        source = (Path(__file__).resolve().parent
                  / "civ6_play.py").read_text(encoding="utf-8")
        block = source[source.index("def _partial_summary_if_stopped"):
                       source.index("atexit.register(_partial_summary_if_stopped)")]
        self.assertIn('civ6_ladder.launch_marks(run_dir / "events.jsonl")', block)
        self.assertIn('partial["launch_marks"] = launches', block)
        self.assertLess(block.index('partial["launch_marks"]'),
                        block.index("path.write_text"))

    def test_the_fallback_reads_the_space_people_before_writing(self):
        """A game the harness ends by hand still records whether we got the
        space race's Great People."""
        source = (Path(__file__).resolve().parent
                  / "civ6_play.py").read_text(encoding="utf-8")
        block = source[source.index("def _partial_summary_if_stopped"):
                       source.index("atexit.register(_partial_summary_if_stopped)")]
        self.assertIn('civ6_ladder.space_person_marks(run_dir / "events.jsonl")', block)
        self.assertIn('partial["space_person_marks"] = space_people', block)
        self.assertLess(block.index('partial["space_person_marks"]'),
                        block.index("path.write_text"))

    def test_the_fallback_is_registered_and_never_overwrites(self):
        source = (Path(__file__).resolve().parent
                  / "civ6_play.py").read_text(encoding="utf-8")
        self.assertIn("atexit.register(_partial_summary_if_stopped)", source)
        block = source[source.index("def _partial_summary_if_stopped"):
                       source.index("atexit.register(_partial_summary_if_stopped)")]
        # It must bail out when a real summary is already on disk.
        self.assertIn("if path.exists():", block)
        self.assertLess(block.index("if path.exists():"),
                        block.index("partial_summary("))


class TheBottomStripRunsWhenTheHeadingHidesTheButton(unittest.TestCase):
    """⚠⚠⚠ THE STRIP RAN ONLY WHEN THE EARLIER PASSES FOUND *NOTHING*.

    `LOAD_GAME_ACTION_STRIP` exists because the full-screen pass and the general
    menu crop both miss the small Load Game BUTTON on the bottom edge. But the
    same screen carries a large LOAD GAME HEADING that every pass reads easily,
    so `points` came back non-empty, the strip pass was skipped, and the caller
    rejected the screen with "only the Load Game heading is visible". The repair
    could not run on the only screen that needed it.

    Live 2026-08-30: the first autosave reload the watchdog handoff ever produced
    (`civvis-20260830T112732Z-cont1`) died exactly there, with
    `load-selected-attempt2.png` showing `civvis-resume` selected, the preview
    reading TURN 75 Renaissance Era, and the button plainly rendered.
    """

    BOUNDS = (756, 33, 756, 480)
    HEADING = {"text": "Load Game", "x": 0.70, "y": 0.16,
               "width": 0.06, "height": 0.02}
    BUTTON = {"text": "Load Game", "x": 0.70, "y": 0.49,
              "width": 0.04, "height": 0.02}

    def test_the_strip_still_runs_when_only_the_heading_was_read(self) -> None:
        with patch.object(civ6_play, "desktop_size", return_value=(1512, 982)), \
             patch.object(civ6_play, "recognize_once", return_value=[self.HEADING]), \
             patch.object(civ6_play, "_menu_crop_ocr",
                          return_value=[self.BUTTON]) as crop:
            points = civ6_play._observed_label_points(
                Path("load-selected.png"), "Load Game", self.BOUNDS,
                strip=civ6_play.LOAD_GAME_ACTION_STRIP,
            )

        # Both are kept, and the caller's `max(..., key=y)` now reaches the
        # button instead of refusing the screen.
        self.assertEqual(len(points), 2)
        self.assertEqual(max(points, key=lambda point: point[1]), (1088, 491))
        crop.assert_called_once_with(
            Path("load-selected.png"), self.BOUNDS,
            strip=civ6_play.LOAD_GAME_ACTION_STRIP, tag="strip")

    def test_a_button_already_read_costs_no_extra_pass(self) -> None:
        """The band it covers is the band the earlier passes are unreliable in;
        when one of them did read something there, the extra OCR is waste."""
        with patch.object(civ6_play, "desktop_size", return_value=(1512, 982)), \
             patch.object(civ6_play, "recognize_once", return_value=[self.BUTTON]), \
             patch.object(civ6_play, "_menu_crop_ocr") as crop:
            points = civ6_play._observed_label_points(
                Path("load-selected.png"), "Load Game", self.BOUNDS,
                strip=civ6_play.LOAD_GAME_ACTION_STRIP,
            )

        self.assertEqual(points, [(1088, 491)])
        crop.assert_not_called()


class PollCadenceKeepsItsWallClock(unittest.TestCase):
    """The mod polls for CIVVIS's answer 7.5× as often; nothing else moved.

    Every poll budget the mod reads (`OrdersWaitPolls`, `OrdersFallbackPolls`,
    `CombatFramePolls`) is a count of polls, so shortening the poll interval
    without scaling them would have cut the stale-answer, fallback and combat
    frame allowances to a fraction of their measured wall clock. The products
    below are the pre-2026-09-01 values (40×30, 120×30, 20×30) in ticks.
    """

    def test_poll_budgets_keep_their_wall_clock(self) -> None:
        self.assertEqual(civ6_play.ORDERS_POLL_TICKS * civ6_play.ORDERS_WAIT_POLLS, 1200)
        self.assertEqual(civ6_play.ORDERS_POLL_TICKS * civ6_play.ORDERS_FALLBACK_POLLS, 3600)
        self.assertEqual(civ6_play.ORDERS_POLL_TICKS * civ6_play.COMBAT_FRAME_POLLS, 600)

    def test_the_mod_never_polls_on_every_tick(self) -> None:
        # The every-publish query deadlocked run civvis-20260730T110209Z.
        self.assertGreaterEqual(civ6_play.ORDERS_POLL_TICKS, 2)

    def test_the_poll_is_still_many_publish_batches_apart(self) -> None:
        '''★ THE SAFETY QUANTITY IS PUBLISH BATCHES, NOT TICKS.

        An agent tick is `TickEvery` (16) game-core publish batches, and what
        deadlocked run civvis-20260730T110209Z was querying SQLite on every
        publish. Two ticks is 32 batches apart; the tick count alone does not
        say that, so assert the product the deadlock was actually about.
        '''
        lua = (Path(civ6_play.__file__).resolve().parent / "civ6_control" / "mod"
               / "CivvisControlAgent.lua").read_text()
        self.assertIn("cfg.TickEvery or 16)", lua,
                      "the batches-per-tick figure this arithmetic rests on moved")
        self.assertGreaterEqual(civ6_play.ORDERS_POLL_TICKS * 16, 32)

    def test_production_repair_waits_for_orders_before_any_blocker_escape(self) -> None:
        lua = (Path(civ6_play.__file__).resolve().parent / "civ6_control" / "mod"
               / "CivvisControlAgent.lua").read_text()
        tick = lua[lua.index("local function tick()") :]
        settle = tick.index("if cfg.CivvisDecides and not settleTurn(")
        repair = tick.index("if cfg.CivvisDecides and CivvisFrames.repairProduction(")
        blocker = tick.index("local blocker = currentBlocker(pid);", settle)
        self.assertLess(settle, repair)
        self.assertLess(repair, blocker)
        self.assertRegex(tick[repair:blocker], r"repairProduction\(player, pid, turn\) then\s+return;")

    def test_the_lua_fallbacks_match_the_harness_defaults(self) -> None:
        lua = (Path(civ6_play.__file__).resolve().parent / "civ6_control" / "mod"
               / "CivvisControlAgent.lua").read_text()
        self.assertIn(f"cfg.OrdersPollTicks or {civ6_play.ORDERS_POLL_TICKS};", lua)
        self.assertIn(f"cfg.OrdersWaitPolls or {civ6_play.ORDERS_WAIT_POLLS})", lua)
        self.assertIn(f"cfg.OrdersFallbackPolls or {civ6_play.ORDERS_FALLBACK_POLLS})", lua)
        self.assertIn(f"tonumber(cfg.CombatFramePolls) or {civ6_play.COMBAT_FRAME_POLLS})", lua)


class StallMainMenuTests(unittest.TestCase):
    """A stall photographed on the main menu ends the attempt at once, and a
    stall photographed anywhere else does not.

    The observations are Vision's reads of live captures
    (`fixtures/stall_main_menu_ocr.json`). Live civvis-20261115T225114Z was
    ended at turn 60 of 160 as "stalled: main menu" on a photograph of the game
    on its map: the read took the CIVVIS mirror's "POV: Single Player", beside
    the game window, for the menu's Single Player row.
    """

    FIXTURE = json.loads((Path(__file__).resolve().parent / "fixtures"
                          / "stall_main_menu_ocr.json").read_text())
    WINDOW = tuple(FIXTURE["window"])

    def _is_menu(self, window: list[dict], crop: list[dict],
                 bounds: tuple[int, int, int, int] | None = WINDOW) -> bool:
        with mock.patch.object(civ6_play, "desktop_size",
                               return_value=tuple(self.FIXTURE["desktop"])), \
             mock.patch.object(civ6_play, "_menu_ocr_observations",
                               return_value=window), \
             mock.patch.object(civ6_play, "_menu_crop_ocr", return_value=crop):
            return civ6_play.stall_screen_is_main_menu(Path("stalled-1.png"), bounds)

    def _capture(self, name: str) -> dict:
        return self.FIXTURE["captures"][name]

    def test_the_stall_photograph_of_a_live_game_is_not_the_main_menu(self) -> None:
        stall = self._capture("stalled_in_game")
        mirror = [observation for observation in stall["full_desktop"]
                  if civ6_play._menu_label_matches(observation["text"], "Single Player")]
        # The trap is in the photograph: the old whole-desktop read matched it.
        self.assertEqual(len(mirror), 1)
        self.assertGreater(mirror[0]["x"] * self.FIXTURE["desktop"][0],
                           self.WINDOW[0] + self.WINDOW[2],
                           "the Single Player that was read lies right of the game window")
        self.assertFalse(self._is_menu(stall["window"], stall["crop"]))

    def test_a_whole_desktop_read_still_counts_only_the_window(self) -> None:
        """The window pass reads the whole capture when it cannot crop (no
        Pillow on CI); an observation's position is what keeps the mirror out."""
        stall = self._capture("stalled_in_game")
        self.assertFalse(self._is_menu(stall["full_desktop"], []))

    def test_a_real_main_menu_still_reads_as_the_main_menu(self) -> None:
        menu = self._capture("main_menu")
        self.assertTrue(self._is_menu(menu["window"], menu["crop"]))
        # Either pass alone carries it.
        self.assertTrue(self._is_menu(menu["window"], []))
        self.assertTrue(self._is_menu([], menu["crop"]))

    def test_the_load_game_page_is_not_the_main_menu(self) -> None:
        """Its "Game Options" and "Additional Content" headings are two menu
        labels, so two rows alone would read it as the menu."""
        load = self._capture("load_game")
        rows = set()
        with mock.patch.object(civ6_play, "desktop_size",
                               return_value=tuple(self.FIXTURE["desktop"])), \
             mock.patch.object(civ6_play, "_menu_ocr_observations",
                               return_value=load["window"]), \
             mock.patch.object(civ6_play, "_menu_crop_ocr", return_value=load["crop"]):
            rows = civ6_play._main_menu_rows(Path("startup-wait2-1.png"), self.WINDOW)
        self.assertGreaterEqual(len(rows), civ6_play.MAIN_MENU_MIN_ROWS)
        self.assertNotIn("single player", rows)
        self.assertFalse(self._is_menu(load["window"], load["crop"]))

    def test_one_stray_single_player_in_the_window_is_not_the_menu(self) -> None:
        menu = self._capture("main_menu")
        single = [observation for observation in menu["window"]
                  if civ6_play._menu_label_matches(observation["text"], "Single Player")]
        self.assertEqual(len(single), 1)
        self.assertFalse(self._is_menu(single, []))

    def test_without_the_game_window_nothing_reads_as_the_menu(self) -> None:
        menu = self._capture("main_menu")
        self.assertFalse(self._is_menu(menu["window"], menu["crop"], bounds=None))

    def test_the_stall_reads_the_menu_in_the_window_it_finds(self) -> None:
        import inspect
        self.assertIn("stall_screen_is_main_menu(shot, game_window())",
                      inspect.getsource(civ6_play))


class VSyncABSwitchTest(unittest.TestCase):
    """The in-game VSync A/B is off unless the operator's file names a block."""

    def _turns(self, text: str | None) -> int | None:
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / ".civvis-vsync-ab"
            if text is not None:
                path.write_text(text)
            with mock.patch("sys.stdout", new=io.StringIO()):
                return civ6_play.vsync_ab_turns(path)

    def test_no_file_means_no_ab(self) -> None:
        self.assertIsNone(self._turns(None))

    def test_a_positive_block_length_is_read(self) -> None:
        self.assertEqual(self._turns("5\n"), 5)

    def test_a_malformed_or_non_positive_value_means_no_ab(self) -> None:
        for text in ("", "five", "0", "-3"):
            self.assertIsNone(self._turns(text), text)

    def test_the_block_length_reaches_the_baked_config(self) -> None:
        class Defaults(SimpleNamespace):
            def __getattr__(self, name):
                return None

        args = Defaults(tag="t", game_mode=[], dialogue_seconds=0.25,
                        difficulty="DIFFICULTY_SETTLER", map_size="MAPSIZE_SMALL",
                        speed="GAMESPEED_ONLINE", map="Continents.lua",
                        leader="LEADER_TRAJAN")
        with mock.patch.object(civ6_play, "vsync_ab_turns", return_value=4):
            self.assertEqual(civ6_play.build_config(args)["VSyncABTurns"], 4)
        with mock.patch.object(civ6_play, "vsync_ab_turns", return_value=None):
            self.assertIsNone(civ6_play.build_config(args)["VSyncABTurns"])

    def test_the_hud_reads_the_same_key(self) -> None:
        lua = (Path(civ6_play.__file__).resolve().parent / "civ6_control" / "mod"
               / "CivvisControlHeartbeat.lua").read_text()
        self.assertIn("tonumber(cfg.VSyncABTurns)", lua)


class TheIntroScreensAreNotTheMenu(unittest.TestCase):
    """An intro screen's text -- logo or legal splash -- must not be clicked as menu rows."""

    SPLASH = [
        {"text": "SID MEIER'S"}, {"text": "CIVILIZATION VI"},
        {"text": "© 1991 – 2023 Take-Two Interactive Software, Inc. Developed by Firaxis Games."},
        {"text": "© 1997 – 2020 by RAD Game Tools, Inc. Uses Granny Animation."},
        {"text": "2006- 2020 Audiokinetic Inc. All rights reserved."},
    ]
    # G67 civvis-20261004T171152Z `menu-attempt1.png`: read as six menu rows.
    LOGO = [{"text": "FIRAXIS"}, {"text": "GAMES"}]
    MENU = [
        {"text": "Single Player"}, {"text": "Multiplayer"}, {"text": "Game Options"},
        {"text": "Additional Content"}, {"text": "Tutorial"}, {"text": "Exit to Desktop"},
    ]
    # G67 `menu-attempt2.png`: the promo banner reads beside the rows.
    PROMO_MENU = [
        {"text": "SID MEIER'S"}, {"text": "CIVILIZATION VII"}, {"text": "PLAY AS"},
        {"text": "NAPOLEON"}, {"text": "LEARN MORE"}, {"text": "• Multiplayer"},
        {"text": "Game Options"}, {"text": "Benchmark"},
    ]

    def _visible(self, observations) -> bool:
        with mock.patch.object(civ6_play, "_menu_crop_ocr",
                               lambda _path, _bounds: observations):
            return civ6_play._intro_screen_visible(Path("menu-attempt1.png"),
                                                   (0, 33, 864, 542))

    def test_the_legal_splash_is_an_intro_screen(self) -> None:
        self.assertTrue(self._visible(self.SPLASH))

    def test_the_firaxis_logo_is_an_intro_screen(self) -> None:
        self.assertTrue(self._visible(self.LOGO))

    def test_the_main_menu_is_not_an_intro_screen(self) -> None:
        self.assertFalse(self._visible(self.MENU))

    def test_a_menu_with_its_promo_banner_is_not_an_intro_screen(self) -> None:
        self.assertFalse(self._visible(self.PROMO_MENU))

    def test_an_unreadable_frame_is_not_an_intro_screen(self) -> None:
        # Nothing read keeps the row fallback a host without vision needs.
        self.assertFalse(self._visible([]))

    def test_the_menu_read_waits_out_an_intro_before_trusting_rows(self) -> None:
        import inspect
        source = inspect.getsource(civ6_play.bootstrap_game)
        reader = source.split("def read_top_menu():")[1].split("top = _poll_screen(read_top_menu")[0]
        self.assertIn("if point is None and _intro_screen_visible(menushot, bounds):", reader)
        # Checked only when the label read failed, and before the row
        # fallback that mistook the splash's lines and the logo for rows.
        self.assertLess(reader.index("_intro_screen_visible(menushot, bounds)"),
                        reader.index("vision.menu_rows(menushot, bounds)"))
        intro = reader.split("_intro_screen_visible(menushot, bounds):")[1].split("\n")[1]
        self.assertEqual(intro.strip(), "return None")


class DesktopRescueRunsOffTheRelay(unittest.TestCase):
    """A desktop rescue must never hold the event relay (`record`)."""

    def test_submit_returns_while_a_rescue_is_still_running(self) -> None:
        import threading as _threading
        queue = civ6_play.DesktopRescueQueue()
        release = _threading.Event()
        started = _threading.Event()

        def slow_rescue():
            started.set()
            release.wait(5.0)

        before = time.monotonic()
        self.assertTrue(queue.submit("DiplomacyActionView", slow_rescue))
        self.assertLess(time.monotonic() - before, 0.5, "submit must not wait for the rescue")
        self.assertTrue(started.wait(2.0))
        # The shim re-asks while its screen is up; one rescue per screen is enough.
        self.assertFalse(queue.submit("DiplomacyActionView", lambda: None))
        ran = []
        self.assertTrue(queue.submit("DiplomacyDealView", lambda: ran.append("deal")))
        release.set()
        self.assertTrue(queue.drain(5.0))
        self.assertEqual(ran, ["deal"], "a different screen queues behind the running one")
        self.assertTrue(queue.submit("DiplomacyActionView", lambda: ran.append("again")))
        self.assertTrue(queue.drain(5.0))
        self.assertEqual(ran, ["deal", "again"], "a finished screen can be rescued again")
        queue.close(1.0)

    def test_a_failing_rescue_does_not_stop_the_worker(self) -> None:
        queue = civ6_play.DesktopRescueQueue()

        def broken():
            raise RuntimeError("capture helper exploded")

        ran = []
        with mock.patch("sys.stderr", new=io.StringIO()):
            self.assertTrue(queue.submit("DiplomacyActionView", broken))
            self.assertTrue(queue.drain(5.0))
        self.assertTrue(queue.submit("DiplomacyActionView", lambda: ran.append(1)))
        self.assertTrue(queue.drain(5.0))
        self.assertEqual(ran, [1])
        queue.close(1.0)

    def test_drain_gives_up_at_its_bound(self) -> None:
        import threading as _threading
        queue = civ6_play.DesktopRescueQueue()
        release = _threading.Event()
        queue.submit("DiplomacyActionView", lambda: release.wait(5.0))
        self.assertFalse(queue.drain(0.1))
        release.set()
        self.assertTrue(queue.drain(5.0))
        queue.close(1.0)

    def test_the_relay_only_queues_the_rescue(self) -> None:
        import inspect
        source = inspect.getsource(civ6_play._play)
        record = source.split("    def record(event: dict) -> None:")[1].split("    def finished(")[0]
        branch = record.split('elif kind in ("autoclose_desktop", "autoclose_stuck"):')[1]
        branch = branch.split("        elif kind == ")[0]
        self.assertIn("desktop_rescues.submit(", branch)
        for blocking in ("dismiss_visually_confirmed_popup", "screenshot(", "press_escape(",
                         "capture_pause_reason"):
            self.assertNotIn(blocking, branch)
        rescue = source.split("    def desktop_rescue(")[1].split("    def record(")[0]
        self.assertIn("dismiss_visually_confirmed_popup(diagnostic_path=shot)", rescue)
        self.assertIn('run_dir / f"autoclose-stuck-turn-{turn}.png"', rescue)
        # Nothing else drives the desktop while a rescue might be.
        self.assertIn("desktop_rescues.drain(30.0)\n        dismiss_leader_dialogue()", source)
        self.assertIn("desktop_rescues.close(30.0)\n    game_stopped = False", source)
        self.assertLess(source.index("desktop_rescues.close(30.0)"),
                        source.index("game_stopped = launcher.stop()"))


class TheFinalScreenHoldIsForTheWinClip(unittest.TestCase):
    """Only a victory that may have a retained recording needs the full hold."""

    def test_a_win_keeps_the_full_hold(self) -> None:
        self.assertEqual(civ6_play.end_game_hold_seconds(
            {"kind": "victory", "won": True}, 10.0), civ6_play.VICTORY_MOVIE_FALLBACK_S)

    def test_a_loss_or_elimination_is_a_short_look(self) -> None:
        for outcome in ({"kind": "victory", "won": False}, {"kind": "defeat"}, {}):
            self.assertEqual(civ6_play.end_game_hold_seconds(outcome, 10.0),
                             civ6_play.LOSS_SCREEN_HOLD_S)

    def test_a_shorter_request_is_never_lengthened(self) -> None:
        self.assertEqual(civ6_play.end_game_hold_seconds({"won": False}, 1.0), 1.0)

    def test_an_unrecorded_win_only_holds_for_the_short_result(self) -> None:
        for requested, expected in ((10.0, 3.0), (1.0, 1.0), (0.0, 0.0)):
            self.assertEqual(civ6_play.end_game_hold_seconds(
                {"kind": "victory", "won": True}, requested, finish_win_movie=False),
                expected)

    def test_the_run_uses_it(self) -> None:
        import inspect
        source = inspect.getsource(civ6_play._play)
        self.assertIn('finish_win_movie = won and should_finish_t9_win_movie(', source)
        self.assertIn('finish_win_movie=finish_win_movie)', source)
        self.assertIn('if finish_win_movie:', source)
        self.assertIn('kind="victory_presentation_skipped"', source)
        self.assertIn("time.sleep(hold)", source)


class T9WinMovieCapturePolicy(unittest.TestCase):
    TAG = "civvis-t9-20261203T100555Z"

    def seat(self, difficulty="DIFFICULTY_PRINCE"):
        return {"ctx": "agent", "run": self.TAG, "difficulty": difficulty}

    def test_live_seat_controls_deity_only_ending_policy(self):
        with tempfile.TemporaryDirectory() as td, mock.patch.dict(
                os.environ, {"CIVVIS_CLIPS_DIR": td}):
            marker = Path(td) / "deity-only"
            self.assertTrue(civ6_play.should_finish_t9_win_movie(self.TAG, self.seat(), True))
            marker.touch()
            for label in ("PRINCE", "KING", "EMPEROR", "IMMORTAL"):
                with self.subTest(label=label):
                    self.assertFalse(civ6_play.should_finish_t9_win_movie(
                        self.TAG, self.seat("DIFFICULTY_" + label), True))
            for tag, seat, configured in (
                (self.TAG, self.seat("DIFFICULTY_DEITY"), True),
                (self.TAG, self.seat(None), True),
                (self.TAG, None, True),
                (self.TAG, self.seat(), False),
                (self.TAG, {**self.seat(), "ctx": "setup"}, True),
                (self.TAG, {**self.seat(), "run": "civvis-t9-previous"}, True),
                ("civvis-t8-20261203T100555Z", {**self.seat(), "run": "civvis-t8-20261203T100555Z"}, True),
            ):
                with self.subTest(tag=tag, seat=seat, configured=configured):
                    self.assertTrue(civ6_play.should_finish_t9_win_movie(tag, seat, configured))

    def test_existing_capture_and_unreadable_staging_keep_the_movie(self):
        with tempfile.TemporaryDirectory() as td, mock.patch.dict(
                os.environ, {"CIVVIS_CLIPS_RUNS": td}, clear=True):
            clips = Path(td) / "clips"
            clips.mkdir()
            (clips / "deity-only").touch()
            self.assertFalse(civ6_play.should_finish_t9_win_movie(self.TAG, self.seat(), True))
            (clips / "staging" / self.TAG).mkdir(parents=True)
            self.assertTrue(civ6_play.should_finish_t9_win_movie(self.TAG, self.seat(), True))
            with mock.patch.object(Path, "stat", side_effect=[None, PermissionError("staging")]):
                self.assertTrue(civ6_play.should_finish_t9_win_movie(self.TAG, self.seat(), True))


class NativeVictoryMovieHold(unittest.TestCase):
    def test_the_event_log_stays_open_through_the_hold(self):
        # civvis-20261110T065910Z, the first Deity Religious win, crashed here:
        # the hold records through a log the run had already closed.
        source = Path(civ6_play.__file__).read_text(encoding="utf-8")
        hold = source.index("hold_native_victory(tail, state[")
        self.assertEqual(source.count("    events.close()"), 1)
        self.assertGreater(source.index("    events.close()"), hold)

    def run_hold(self, start_at=None, finish_at=None, requested=10):
        clock = [0.0]
        sent = set()
        rows = []
        class Tail:
            def poll(self):
                events = []
                for kind, instant in (("victory_movie_started", start_at),
                                      ("victory_movie_finished", finish_at)):
                    if instant is not None and clock[0] >= instant and kind not in sent:
                        sent.add(kind); events.append(dict(kind=kind))
                return events
        with mock.patch.object(civ6_play.time, "monotonic", side_effect=lambda: clock[0]), \
             mock.patch.object(civ6_play.time, "sleep", side_effect=lambda seconds: clock.__setitem__(0, clock[0] + seconds)):
            civ6_play.hold_native_victory(Tail(), dict(kind="victory", won=True, turn=173), requested, rows.append)
        return clock[0], rows

    def test_movie_finishes_naturally_before_the_native_result_hold(self):
        elapsed, rows = self.run_hold(start_at=2, finish_at=39)
        self.assertGreaterEqual(elapsed, 42)
        self.assertLess(elapsed, 43)
        self.assertTrue(rows[-1]["complete"])
        self.assertEqual(rows[-1]["kind"], "victory_presentation_complete")

    def test_all_wins_play_the_movie_even_with_a_zero_screen_hold(self):
        elapsed, rows = self.run_hold(start_at=1, finish_at=36.5, requested=0)
        self.assertGreaterEqual(elapsed, 39.5)
        self.assertTrue(rows[-1]["complete"])

    def test_a_missing_movie_callback_cannot_claim_a_complete_recording(self):
        elapsed, rows = self.run_hold()
        self.assertGreaterEqual(elapsed, civ6_play.VICTORY_MOVIE_FALLBACK_S)
        self.assertFalse(rows[-1]["complete"])

    def test_a_stuck_movie_is_bounded_and_marked_incomplete(self):
        elapsed, rows = self.run_hold(start_at=1)
        self.assertGreaterEqual(elapsed, civ6_play.VICTORY_MOVIE_TIMEOUT_S)
        self.assertFalse(rows[-1]["complete"])


class DeitySetupLabelReadback(unittest.TestCase):
    """Native 20261013T095333Z never started: Vision read Deity as Delty."""

    SCREEN = (1728, 1117)
    BOUNDS = (0, 33, 864, 542)
    # Actual game-window OCR boxes from dropdown-difficulty-closed.png. Both
    # the window and enlarged-crop passes reported Delty with confidence 1.
    OBSERVATIONS = [
        {"text": "CHOOSE GAME DIFFICULTY", "confidence": 1,
         "x": 0.21339399663315278, "y": 0.19296024920977803,
         "width": 0.07345141746379713, "height": 0.010724743029424487},
        {"text": "Delty", "confidence": 1,
         "x": 0.24498008191676815, "y": 0.2058904135455601,
         "width": 0.009535152603078755, "height": 0.0067966306647127},
        {"text": "CHOOSE GAME SPEED", "confidence": 1,
         "x": 0.22077546262553674, "y": 0.22157564909807442,
         "width": 0.058677863191675256, "height": 0.010368515789882364},
        {"text": "Online", "confidence": 1,
         "x": 0.24424660875769608, "y": 0.2353424808222818,
         "width": 0.012469045541904615, "height": 0.005663858958409052},
    ]

    def test_closed_native_deity_field_reads_its_observed_position(self):
        with patch.object(civ6_play, "desktop_size", return_value=self.SCREEN), \
             patch.object(civ6_play, "recognize_once", return_value=self.OBSERVATIONS), \
             patch.object(civ6_play, "_menu_crop_ocr", return_value=[]):
            self.assertEqual(civ6_play._setup_current_value(
                Path("native-deity.png"), self.BOUNDS, "difficulty"),
                ("DIFFICULTY_DEITY", (431, 233)))

    def test_deity_option_selection_uses_the_same_observed_spelling(self):
        with patch.object(civ6_play, "desktop_size", return_value=self.SCREEN), \
             patch.object(civ6_play, "recognize_once", return_value=self.OBSERVATIONS), \
             patch.object(civ6_play, "_menu_crop_ocr", return_value=[]):
            self.assertEqual(civ6_play._observed_label_point(
                Path("native-deity.png"), "Deity", self.BOUNDS), (431, 233))

    def test_other_short_misreadings_stay_unverified(self):
        for text in ("Deit", "Diet", "Dirty", "Deitv", "DeityV"):
            with self.subTest(text=text):
                self.assertFalse(civ6_play._menu_label_matches(text, "Deity"))

    def test_matching_deity_text_outside_the_game_cannot_license_a_click(self):
        outside = [{**self.OBSERVATIONS[1], "x": 0.7}]
        with patch.object(civ6_play, "desktop_size", return_value=self.SCREEN), \
             patch.object(civ6_play, "recognize_once", return_value=outside), \
             patch.object(civ6_play, "_menu_crop_ocr", return_value=[]):
            self.assertIsNone(civ6_play._observed_label_point(
                Path("native-deity.png"), "Deity", self.BOUNDS))


class RestartInPlaceTests(unittest.TestCase):
    """New game by restart: the next run starts its game inside the parked Civ VI."""

    class Tail:
        def __init__(self, batches):
            self.batches = list(batches)
            self.run = "unset"
            self.runs_seen = []

        def poll(self):
            self.runs_seen.append(self.run)
            return self.batches.pop(0) if self.batches else []

    def restart(self, batches, *, written=True, mode=4, bootstrap=None, **kwargs):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        root = Path(tmp.name)
        (root / "civvis-old").mkdir()
        run_dir = root / "civvis-new"
        run_dir.mkdir()
        tail = self.Tail(batches)
        relayed = []
        args = SimpleNamespace(tag="civvis-new", leader="LEADER_SIMON_BOLIVAR",
                               leader_intro_defer=0.0)
        handoff = {"from_tag": "civvis-old",
                   "orders_db": str(root / "civvis-old" / "orders.sqlite")}
        with patch.object(civ6_play, "RUN_ROOT", root), \
             patch.object(civ6_play, "request_restart", return_value=written) as ask, \
             patch.object(civ6_play.env, "game_pids", return_value=[4242]), \
             patch.object(civ6_play, "game_window", return_value=None), \
             patch.object(civ6_play, "maintain_game_focus") as focus, \
             patch.object(civ6_play.restart_handoff, "restart_mode", return_value=mode), \
             patch.object(civ6_play, "bootstrap_game",
                          side_effect=bootstrap or AssertionError("no menus here")), \
             patch.object(civ6_play.time, "sleep"), \
             patch("sys.stdout"), patch("sys.stderr"):
            started = civ6_play.restart_in_place(tail, relayed.append, run_dir, args,
                                                 handoff, verify_s=0.05, **kwargs)
        if written:
            focus.assert_called_once_with(1.0, 0.0)
        record = json.loads((run_dir / "restart.json").read_text())
        parked = root / "civvis-old" / "events.jsonl"
        parked_kinds = ([json.loads(l)["kind"] for l in parked.read_text().splitlines()]
                        if parked.exists() else [])
        return started, record, relayed, tail, ask, parked_kinds

    def test_the_parked_game_restarts_into_this_runs_mod(self):
        old = {"run": "civvis-old", "ctx": "agent"}
        new = {"run": "civvis-new", "ctx": "agent"}
        started, record, relayed, tail, ask, parked = self.restart([
            [dict(old, kind="restart_issued", map_seed_before=11, map_seed=111),
             dict(old, kind="restart_called", called=True)],
            [],
            [dict(new, ctx="autoclose", kind="autoclose_armed")],
            [dict(new, kind="loaded"), dict(new, kind="seat", map_seed=111)],
        ])
        self.assertTrue(started)
        ask.assert_called_once()
        self.assertEqual(ask.call_args.args[1:], ("civvis-old", 4))
        self.assertEqual([e["kind"] for e in relayed],
                         ["autoclose_armed", "loaded", "seat"],
                         "only this run's records reach this run")
        self.assertEqual(parked, ["restart_issued", "restart_called"],
                         "the parked run keeps its answer")
        self.assertEqual(tail.run, "civvis-new")
        self.assertIsNone(tail.runs_seen[0], "both runs are read until ours shows up")
        self.assertEqual(record["result"], "started")
        self.assertEqual((record["map_seed_before"], record["map_seed"]), (11, 111))
        self.assertIs(record["same_map"], False)

    def test_mode_six_leaves_for_the_menu_and_starts_from_the_create_game_menus(self):
        old = {"run": "civvis-old", "ctx": "agent"}
        seen = {}

        def bootstrap(tail, on_event, run_dir, args, verify_s=None):
            seen.update(run=tail.run, tag=args.tag, verify_s=verify_s)
            return True

        started, record, relayed, tail, ask, parked = self.restart([
            [dict(old, kind="restart_issued", map_seed_before=11, map_seed=11),
             dict(old, kind="restart_called", called=True, mode=6)],
            [dict(old, kind="restart_called_flush", mode=6)],
        ], mode=6, bootstrap=bootstrap)
        self.assertTrue(started)
        self.assertEqual(ask.call_args.args[1:], ("civvis-old", 6))
        self.assertEqual(seen, {"run": "civvis-new", "tag": "civvis-new", "verify_s": 0.05},
                         "the menus run on this run's tag, like a launched game")
        self.assertEqual(record["result"], "menu")
        self.assertEqual(parked, ["restart_issued", "restart_called"])
        self.assertEqual(relayed, [])

    def test_mode_six_menu_start_that_fails_is_a_refusal_for_the_relaunch(self):
        old = {"run": "civvis-old", "ctx": "agent"}
        started, record, *_ = self.restart([
            [dict(old, kind="restart_called", called=True, mode=6)],
        ], mode=6, bootstrap=lambda *a, **k: False)
        self.assertFalse(started)
        self.assertEqual(record["result"], "menu")
        started, record, *_ = self.restart([
            [dict(old, kind="restart_called", called=False, mode=6)],
        ], mode=6)
        self.assertFalse(started)
        self.assertIn("could not call the restart", record["why"])

    def test_the_old_scripts_coming_back_is_a_refusal(self):
        old = {"run": "civvis-old", "ctx": "agent"}
        started, record, relayed, *_ = self.restart([
            [dict(old, kind="restart_issued", map_seed_before=11, map_seed=111)],
            [dict(old, kind="loaded")],
        ])
        self.assertFalse(started)
        self.assertEqual(relayed, [])
        self.assertEqual(record["result"], "failed")
        self.assertIn("previous run's scripts", record["why"])

    def test_an_unanswered_or_unwritable_ask_is_a_refusal(self):
        started, record, *_ = self.restart([], answer_s=0.01)
        self.assertFalse(started)
        self.assertIn("did not answer", record["why"])
        started, record, *_ = self.restart([], written=False)
        self.assertFalse(started)
        self.assertEqual(record["result"], "unwritable")
        old = {"run": "civvis-old", "ctx": "agent"}
        started, record, *_ = self.restart([
            [dict(old, kind="restart_issued"), dict(old, kind="restart_called", called=False)],
        ])
        self.assertFalse(started)
        self.assertIn("could not call the restart", record["why"])

    def test_the_parked_runs_exit_leaves_the_game_and_its_mod_to_the_next_run(self):
        source = Path(civ6_play.__file__).read_text(encoding="utf-8")
        play = source.split("def _play(args: argparse.Namespace) -> int:")[1]
        # Claimed before anything stops the game; a refusal falls back to the stop.
        self.assertLess(play.index("restart_handoff.claim(config, env.game_pids())"),
                        play.index("if handoff is None and not launcher.stop():"))
        self.assertIn("modinstall.install(config, drop_index=handoff is None)", play)
        self.assertIn("restart=(bool(request.get(\"restart\"))\n"
                      "                         and restart_handoff.restart_mode() != "
                      "restart_handoff.MODE_OFF)", play)
        self.assertIn('if state.get("restart_parked") and env.game_pids():', play)
        self.assertIn("restart_handoff.write(args.tag, orders_db, config, env.game_pids())",
                      play)
        # The supervisor's played-a-turn test must pass for a parked game, or
        # it quits Civ VI as a failed start (live 042843Z).
        parked = play.split("restart_handoff.write(args.tag")[1].split("if not game_stopped:")[0]
        line = re.search(r'print\(f"(\[turn \{[^}]*\}\][^"]*)"', parked)
        self.assertIsNotNone(line, parked)
        self.assertRegex("[turn 19] parked for the next run's restart in place",
                         r"^\[turn [0-9]+\]")
        self.assertIn('[turn {max(1, int(state.get(\'turn\') or 1))}] parked for the ', parked)
        outer = source.split("def play(args: argparse.Namespace) -> int:")[1].split(
            "def _attach_running_game(")[0]
        self.assertIn("if not restart_handoff.parked_for(args.tag):\n"
                      "                launcher.stop()", outer)
        with patch.object(civ6_play.restart_handoff, "parked_for", return_value=True), \
             patch.object(civ6_play.modinstall, "installed_config") as installed, \
             patch.object(civ6_play.modinstall, "uninstall") as uninstall:
            civ6_play._uninstall_owned_mod("civvis-old")
        installed.assert_not_called()
        uninstall.assert_not_called()


class RandomLeaderTests(unittest.TestCase):
    """`--leader random` keeps Civ VI's Random Leader row (operator 2026-10-31)."""

    def _intro(self, button_text):
        bounds = (864, 33, 864, 542)
        button = [{"text": button_text, "x": 0.70, "y": 0.41, "width": 0.08, "height": 0.02}]
        with patch.object(civ6_play, "desktop_size", return_value=(1728, 1117)), \
             patch.object(civ6_play.macos_ocr, "recognize", return_value=[]) as desktop, \
             patch.object(civ6_play, "_leader_ocr", return_value=[]) as crop, \
             patch.object(civ6_play, "_leader_intro_button_ocr", return_value=button):
            visible = civ6_play._leader_intro_visible(Path("leader-intro.png"), bounds, None)
            desktop.assert_not_called()
            crop.assert_not_called()
            return visible

    def test_a_random_leader_card_is_proved_by_its_begin_game_control(self) -> None:
        self.assertTrue(self._intro("BEGIN GAME"))

    def test_a_random_leader_still_rejects_the_create_game_start_button(self) -> None:
        self.assertFalse(self._intro("START GAME"))

    def test_random_selects_no_row_and_asserts_no_leader(self) -> None:
        self.assertEqual(civ6_play.resolve_live_leader(civ6_play.RANDOM_LEADER), "random")
        with tempfile.TemporaryDirectory() as temporary:
            self.assertTrue(civ6_play.select_requested_leader((0, 0, 10, 10), None, Path(temporary)))


class LaneForceTests(unittest.TestCase):
    """`apply_lane_force`: the assigned lane's genes (`deploy/lane-force-on/`)
    on top of the run's own `--civvis-with`, kept apart on the record."""

    def setUp(self) -> None:
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        root = Path(self.temporary.name)
        self.lanes = root / "lane-force-on"
        self.lanes.mkdir()
        (self.lanes / "science.txt").write_text(
            "# the science lane\nresearch-tier-premium  # why\nrecon-replacement\n"
            "first-pad-in-the-forge\nlaunch-pad-holds-its-queue\n", encoding="utf-8")
        self.decider = root / "civvis_orders"
        self.decider.write_text("", encoding="utf-8")
        self.policy = root / "no-policy"
        self.asked: list[list[str]] = []

    def args(self, **overrides) -> SimpleNamespace:
        values = dict(civvis_decides=True, civvis_victory="science",
                      civvis_with=["recon-replacement", "monument-first"],
                      civvis_without=["launch-pad-holds-its-queue"], civvis_bin=str(self.decider),
                      screen_gene=None)
        values.update(overrides)
        return SimpleNamespace(**values)

    def apply(self, args, environ=None, answer=None):
        def run(command, **_):
            self.asked.append(command[3:])
            return answer(command) if answer else SimpleNamespace(returncode=0, stderr="", stdout="")
        out = io.StringIO()
        with patch("sys.stdout", out):
            added = civ6_play.apply_lane_force(args, self.lanes, environ or {}, self.policy, run)
        return added, out.getvalue()

    def test_a_science_seat_plays_its_lane_genes_on_top_of_the_runs_own(self) -> None:
        args = self.args()
        added, said = self.apply(args)
        self.assertEqual(added, ["research-tier-premium", "first-pad-in-the-forge"])
        self.assertEqual(args.civvis_with, ["recon-replacement", "monument-first",
                                            "research-tier-premium", "first-pad-in-the-forge"],
                         "after the run's own list, never instead of it")
        self.assertEqual(args.civvis_lane_with, added)
        self.assertEqual(civ6_play.run_forced(args), ["recon-replacement", "monument-first"],
                         "the run's own list, as `forced` records it")
        self.assertIn(f"[lane-force] science lane: 2 of 4 genes from {self.lanes / 'science.txt'} armed "
                      "on top of the run's list (1 already in it): research-tier-premium, first-pad-in-the-forge",
                      said)
        # The run's --without wins over the lane file, and says so.
        self.assertIn("⚠ launch-pad-holds-its-queue: the run's --without names it", said)
        # The decider was asked once, with the whole list.
        self.assertEqual(self.asked, [["--with", "recon-replacement", "--with", "monument-first",
                                       "--with", "research-tier-premium", "--with", "first-pad-in-the-forge",
                                       "--without", "launch-pad-holds-its-queue"]])
        # ...so the decision worker's command line carries them.
        command = civ6_play.supervised_brain_command(
            SimpleNamespace(**vars(args), civvis_strategy="", timeout=60.0, civvis_war_from_plan=False,
                            civvis_refresh_seconds=None),
            Path("/run"), Path("/run/orders.sqlite"), self.decider)
        words = [command[i + 1] for i, word in enumerate(command) if word == "--with"]
        self.assertEqual(words, args.civvis_with)

    def test_another_lane_or_no_civvis_decider_adds_nothing(self) -> None:
        for args in (self.args(civvis_victory="culture"), self.args(civvis_victory="civvis"),
                     self.args(civvis_decides=False)):
            own = list(args.civvis_with)
            added, said = self.apply(args)
            self.assertEqual((added, args.civvis_with, args.civvis_lane_with, said), ([], own, [], ""))
        self.assertEqual(self.asked, [])

    def test_the_host_switch_turns_it_off(self) -> None:
        args = self.args()
        added, said = self.apply(args, environ={"CIVVIS_LANE_FORCE": "0"})
        self.assertEqual((added, args.civvis_with), ([], ["recon-replacement", "monument-first"]))
        self.assertIn("are NOT armed (CIVVIS_LANE_FORCE=0 in the environment)", said)
        # The host policy file, re-read every game, does the same.
        self.policy.write_text("CIVVIS_DIFFICULTY=deity\nCIVVIS_LANE_FORCE=off  # for now\n",
                               encoding="utf-8")
        args = self.args()
        added, said = self.apply(args)
        self.assertEqual(added, [])
        self.assertIn("(CIVVIS_LANE_FORCE=off in the host policy file)", said)
        self.assertEqual(self.asked, [])

    def test_a_gene_the_decider_refuses_is_dropped_not_the_game(self) -> None:
        def answer(command):
            if "first-pad-in-the-forge" in command:
                return SimpleNamespace(returncode=2, stdout="", stderr=(
                    'civvis-orders: unknown --with treatment "first-pad-in-the-forge"; this binary '
                    'can force: research-tier-premium'))
            return SimpleNamespace(returncode=0, stderr="", stdout="")
        args = self.args()
        added, said = self.apply(args, answer=answer)
        self.assertEqual(added, ["research-tier-premium"])
        self.assertIn("⚠ first-pad-in-the-forge: this decider does not know it or cannot force it", said)
        # No decider to ask: nothing is added, and the game goes on to say so itself.
        args = self.args(civvis_bin=str(self.decider.with_name("absent")))
        added, said = self.apply(args)
        self.assertEqual((added, args.civvis_with), ([], ["recon-replacement", "monument-first"]))
        self.assertIn("no lane gene added", said)

    def test_the_screen_gene_keeps_its_coin(self) -> None:
        args = self.args(screen_gene="research-tier-premium")
        added, said = self.apply(args)
        self.assertEqual(added, ["first-pad-in-the-forge"])
        self.assertIn("research-tier-premium: it is this run's screen gene", said)

    def test_main_applies_it_before_the_game_and_both_summaries_keep_it_apart(self) -> None:
        with patch.object(civ6_play, "play", return_value=0) as play, \
             patch.object(civ6_play, "resolve_live_leader", return_value="LEADER_TRAJAN"), \
             patch.object(civ6_play, "apply_lane_force") as lane:
            self.assertEqual(civ6_play.main(["--tag", "t", "--civvis-decides",
                                             "--civvis-victory", "science"]), 0)
        lane.assert_called_once_with(play.call_args.args[0])
        source = Path(civ6_play.__file__).read_text(encoding="utf-8")
        self.assertEqual(source.count('"forced": (sorted(run_forced(args))'), 1)
        self.assertEqual(source.count('"forced": sorted(run_forced(args)) if args.civvis_decides else None,'), 1)
        self.assertEqual(source.count('"lane_forced": (sorted(getattr(args, "civvis_lane_with", []) or [])'), 2)
        self.assertNotIn('sorted(args.civvis_with)', source)

    def test_the_shipped_science_list_is_read_from_the_tree(self) -> None:
        self.assertEqual(civ6_play.LANE_FORCE_DIR, civ6_play.REPO_ROOT / "deploy" / "lane-force-on")
        self.assertTrue(civ6_play.lane_force.read("science", civ6_play.LANE_FORCE_DIR))
