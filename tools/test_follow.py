#!/usr/bin/env python3
"""Regression checks for the live mirror's north-up staging."""

from __future__ import annotations

import json
import os
import sys
import tempfile
import time
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))

import follow  # noqa: E402


#: Seat state this module must not read, redirected for the whole file.
_SEAT_STATE: list[tuple[str, str]] = []
_SEAT_STATE_ROOT: tempfile.TemporaryDirectory | None = None
_SEAT_ENV: list[tuple[str, str | None]] = []


def setUpModule() -> None:
    """Point every seat-state path `follow` holds at a temporary root.

    ⚠⚠ THIS SUITE READ THE SEAT IT WAS RUNNING ON. `follow.OPERATOR_HALT`
    defaults to `~/.civvis-operator-halt.json`, and the follower is
    deliberately gated on it — its own comment says "A halt means there is no
    session to follow", after it survived a halt teardown as a launchd orphan
    and kept respawning the mirror over a manually launched game. So on any
    Civilization VI seat that has ever been stopped, `main()` returned before
    serving and five tests in `FinishedRunStaysOffTheScreen` and `FollowTest`
    failed — on `mbp-m5-max-128` against clean `origin/main`, green under an
    empty `HOME`. A validation that is red whatever you change is one nobody
    reads, and this is the machine the ladder plays on.

    ⭐ DISCOVERED, NEVER LISTED, and the same sweep #3275 put on the climb
    suite. Every `str` attribute of `follow` that is an absolute path into
    `$HOME` but NOT inside this checkout is seat state and is redirected;
    `RIG`, `BIN`, `LOG`, `STATUS` and `STAGE` live under the checkout and are
    code, so they are left alone. A seat-state path added later is isolated the
    day it appears, and the assertion below fails if the sweep ever matches
    nothing.

    The PATHS are redirected rather than the readers stubbed, so each file is
    still genuinely read through its own missing-file branch — a regression
    that stopped consulting the halt would still be caught by the tests that
    write one.
    """
    global _SEAT_STATE_ROOT
    _SEAT_STATE_ROOT = tempfile.TemporaryDirectory()
    home = os.path.realpath(os.path.expanduser("~"))
    checkout = os.path.realpath(follow.RIG)
    for name in sorted(vars(follow)):
        if name.startswith("__"):
            continue
        value = getattr(follow, name)
        if not isinstance(value, str) or not value.startswith(os.sep):
            continue
        resolved = os.path.realpath(value)
        if not resolved.startswith(home + os.sep):
            continue
        if resolved.startswith(checkout + os.sep) or resolved == checkout:
            continue          # code in this worktree, not seat state
        _SEAT_STATE.append((name, value))
        setattr(follow, name,
                os.path.join(_SEAT_STATE_ROOT.name,
                             os.path.relpath(resolved, home)))
    assert _SEAT_STATE, "the seat-state sweep found nothing; it has stopped working"
    # Seat state `follow` reads through its helpers rather than an attribute:
    # the operator's pause request (a recorder pause on this seat made a
    # finished run read as live, failing FinishedRunStaysOffTheScreen) and
    # the painted-turn report the live game waits on.
    for variable, leaf in (("CIVVIS_LIVE_PAUSE_FILE", "live-pause.json"),
                           ("CIVVIS_MIRROR_SHOWN_FILE", "mirror-shown.json")):
        _SEAT_ENV.append((variable, os.environ.get(variable)))
        os.environ[variable] = os.path.join(_SEAT_STATE_ROOT.name, leaf)


def tearDownModule() -> None:
    for name, value in _SEAT_STATE:
        setattr(follow, name, value)
    _SEAT_STATE.clear()
    for variable, value in _SEAT_ENV:
        if value is None:
            os.environ.pop(variable, None)
        else:
            os.environ[variable] = value
    _SEAT_ENV.clear()
    if _SEAT_STATE_ROOT is not None:
        _SEAT_STATE_ROOT.cleanup()


class TheSuiteOwnsItsOwnSeatState(unittest.TestCase):
    """The sweep's own check: nothing `follow` reads still points into `$HOME`.

    Except the checkout itself, which is code rather than state.
    """

    def test_no_seat_state_path_still_points_into_the_real_home(self):
        home = os.path.realpath(os.path.expanduser("~"))
        checkout = os.path.realpath(follow.RIG)
        leaks = []
        for name in sorted(vars(follow)):
            if name.startswith("__"):
                continue
            value = getattr(follow, name)
            if not isinstance(value, str) or not value.startswith(os.sep):
                continue
            resolved = os.path.realpath(value)
            if resolved.startswith(home + os.sep) and not (
                    resolved == checkout or resolved.startswith(checkout + os.sep)):
                leaks.append(f"follow.{name} = {resolved}")
        self.assertEqual(leaks, [], "these still read the seat this test runs on")

    def test_the_halt_marker_is_redirected_and_absent(self):
        """An unhalted seat is what an unconfigured test should see."""
        self.assertFalse(os.path.exists(follow.OPERATOR_HALT))
        self.assertIn("OPERATOR_HALT", dict(_SEAT_STATE))

    def test_the_redirect_is_load_bearing(self):
        """The halt is read as `os.path.exists(OPERATOR_HALT)` inside the tick,
        so redirecting the CONSTANT is what isolates it -- no reader is stubbed
        and the file is still genuinely consulted. Pinned against the source so
        a rename cannot leave this suite reading the seat again in silence."""
        source = (Path(follow.__file__)).read_text(encoding="utf-8")
        self.assertIn("os.path.exists(OPERATOR_HALT)", source)
        marker = follow.OPERATOR_HALT
        os.makedirs(os.path.dirname(marker), exist_ok=True)
        try:
            with open(marker, "w", encoding="utf-8") as handle:
                handle.write('{"since": "2026-09-09T00:00:00Z"}')
            self.assertTrue(os.path.exists(follow.OPERATOR_HALT))
        finally:
            os.unlink(marker)
        self.assertFalse(os.path.exists(follow.OPERATOR_HALT))


class FollowTest(unittest.TestCase):
    def test_frame_publish_pins_seat_in_the_load_transaction(self):
        game = {"turn": 42}
        self.assertEqual(json.loads(follow.mirror_frame_body(game)),
                         {"game": game, "mirror_player": 0})

    def test_frame_publish_names_the_lane_our_seat_plays(self):
        """The page labels our seat with the strategy actually being played,
        so the frame carries the decider's lane beside the seat it pins."""
        game = {"turn": 42}
        self.assertEqual(
            json.loads(follow.mirror_frame_body(game, "diplomatic")),
            {"game": game, "mirror_player": 0, "mirror_strategy": "diplomatic"})
        # No lane known yet: the frame is the one an older server expects.
        self.assertEqual(json.loads(follow.mirror_frame_body(game, None)),
                         {"game": game, "mirror_player": 0})

    def test_frame_publish_names_the_mod_the_rivals_play_with(self):
        from civ6_control import rival_mods
        game = {"turn": 42}
        self.assertEqual(
            json.loads(follow.mirror_frame_body(game, "science", "CIVVIS AI fix")),
            {"game": game, "mirror_player": 0, "mirror_strategy": "science",
             "mirror_rivals": "CIVVIS AI fix"})
        for ids, label in (([rival_mods.OWN_MOD_ID], "CIVVIS AI fix"),
                           ([rival_mods.REGISTRY["rhai-5"].mod_id], "RHAI v5.222 Beta"),
                           ([], None), (None, None)):
            with self.subTest(label), tempfile.TemporaryDirectory() as run_dir:
                self.assertIsNone(follow.rivals_mod(run_dir), "nothing read yet")
                with open(os.path.join(run_dir, "events.jsonl"), "w",
                          encoding="utf-8") as handle:
                    handle.write(json.dumps({"kind": "seat", "players": 6, "rival_mods": ids}) + "\n")
                follow.read_events(run_dir)
                self.assertEqual(follow.rivals_mod(run_dir), label)

    def test_a_frame_says_when_a_person_plays_the_seat(self):
        """Whoever plays sees no other civilization's view (operator, 2027-01-01).
        The live decider's own seat record says `is_human` too."""
        self.assertEqual(json.loads(follow.mirror_frame_body({}, person=True)),
                         {"game": {}, "mirror_player": 0, "mirror_person": True})
        for record, person in (({"is_human": True, "person_board": True}, True),
                               ({"is_human": True}, False)):
            with self.subTest(record), tempfile.TemporaryDirectory() as run_dir:
                self.assertFalse(follow.person_plays(run_dir), "nothing read yet")
                with open(os.path.join(run_dir, "events.jsonl"), "w", encoding="utf-8") as handle:
                    handle.write(json.dumps({"kind": "seat", "players": 6, **record}) + "\n")
                lines = follow.read_events(run_dir)[0]
                self.assertIs(follow.person_plays(run_dir), person)
                # The first picture says so too, before the next turn does.
                with mock.patch.object(follow, "saved_game", return_value={}), \
                     mock.patch.object(follow, "http_post", return_value="{}") as post:
                    follow.name_the_first_picture(run_dir, lines)
                self.assertEqual(post.called, person)
                if person:
                    self.assertIs(json.loads(post.call_args.args[2])["mirror_person"], True)

    def test_a_hot_seat_table_names_its_other_civvis_seats_and_the_rivals_release(self):
        """Series 5 Game 9, 2026-12-30: five CIVVIS seats and five on RHAI
        v5.227, and the page called all nine others RHAI v5.222."""
        from civ6_control import rival_mods
        with tempfile.TemporaryDirectory() as table:
            run_dir = os.path.join(table, "rhai5-ffa-20261230T124207Z-p3")
            os.mkdir(run_dir)
            self.assertEqual(follow.table_seats(run_dir), {}, "no table beside the run")
            with open(os.path.join(run_dir, "events.jsonl"), "w", encoding="utf-8") as handle:
                handle.write(json.dumps({"kind": "seat", "players": 10, "rival_mods": [
                    rival_mods.REGISTRY["rhai-5-227"].mod_id]}) + "\n")
            follow.read_events(run_dir)
            self.assertEqual(follow.rivals_mod(run_dir), "RHAI v5.222 Beta")
            with open(os.path.join(table, "table.json"), "w", encoding="utf-8") as handle:
                json.dump({"agents": ["moonshot", "tourist", "jack", "holy", "siege"],
                           "civvis_slots": [7, 0, 9, 3, 1], "rival_mods": ["rhai-5-227"]}, handle)
            # The page draws seat 3 first and the rest in the game's order.
            seats = {1: "culture", 2: "domination", 7: "science", 9: "civvis"}
            self.assertEqual(follow.table_seats(run_dir), seats)
            self.assertEqual(follow.rivals_mod(run_dir), "RHAI v5.227 Beta")
            # The mirror reads the run through a link in its own folder.
            link = os.path.join(table, "elsewhere", os.path.basename(run_dir))
            os.mkdir(os.path.dirname(link))
            os.symlink(run_dir, link)
            self.assertEqual(follow.table_seats(link), seats)
            self.assertEqual(
                json.loads(follow.mirror_frame_body({}, "religious", "RHAI v5.227 Beta", seats)),
                {"game": {}, "mirror_player": 0, "mirror_strategy": "religious",
                 "mirror_rivals": "RHAI v5.227 Beta",
                 "mirror_seats": {str(seat): lane for seat, lane in seats.items()}})

    def test_the_lane_is_read_from_the_deciders_own_first_record(self):
        with tempfile.TemporaryDirectory() as run_dir:
            # Before the decider has written anything there is no lane, and
            # the miss is not remembered.
            self.assertIsNone(follow.decider_lane(run_dir))
            with open(os.path.join(run_dir, "why.log"), "w",
                      encoding="utf-8") as handle:
                handle.write("[why] a line that is not a record\n")
                handle.write(json.dumps({"kind": "other", "victory": "score"})
                             + "\n")
                handle.write(json.dumps({"kind": "genome", "strategy": "stock",
                                         "victory": "diplomatic"}) + "\n")
            self.assertEqual(follow.decider_lane(run_dir), "diplomatic")
            # Found once, it is not read again: the log only grows.
            os.unlink(os.path.join(run_dir, "why.log"))
            self.assertEqual(follow.decider_lane(run_dir), "diplomatic")
        with tempfile.TemporaryDirectory() as run_dir:
            with open(os.path.join(run_dir, "why.log"), "w",
                      encoding="utf-8") as handle:
                handle.write(json.dumps({"kind": "genome", "victory": None})
                             + "\n")
            self.assertIsNone(follow.decider_lane(run_dir))

    def test_the_first_picture_names_its_players(self) -> None:
        """Every other seat read "Firaxis" until the next turn's board."""
        won = json.dumps({"kind": "victory", "turn": 9, "team": 0}).encode()
        for lane, rivals, seats, lines, sent in (
                ("science", "RHAI v5.227 Beta", {2: "religious"}, [], True),
                (None, None, {2: "religious"}, [], True),
                (None, None, {}, [won], True),
                (None, None, {}, [b'{"kind":"state"}'], False)):
            with self.subTest(lane=lane, seats=seats, lines=lines), \
                 mock.patch.object(follow, "decider_lane", return_value=lane), \
                 mock.patch.object(follow, "rivals_mod", return_value=rivals), \
                 mock.patch.object(follow, "table_seats", return_value=seats), \
                 mock.patch.object(follow, "apply_game_result", side_effect=lambda game, _won: game), \
                 mock.patch.object(follow, "http_get", return_value=json.dumps(
                     {"format": "civvis.save", "game": {"turn": 9}})) as get, \
                 mock.patch.object(follow, "http_post", return_value="{}") as post:
                follow.name_the_first_picture("/runs/r", lines)
                self.assertEqual(post.called, sent)
                if sent:
                    self.assertEqual(get.call_args.args, (follow.PORT, "/save"))
                    self.assertEqual(post.call_args.args[:2], (follow.PORT, "/load"))
                    self.assertEqual(post.call_args.args[2], follow.mirror_frame_body(
                        {"turn": 9}, lane, rivals, seats))

    def test_a_first_picture_without_names_is_still_a_page(self) -> None:
        said = []
        with mock.patch.object(follow, "decider_lane", return_value="science"), \
             mock.patch.object(follow, "rivals_mod", return_value=None), \
             mock.patch.object(follow, "table_seats", return_value={}), \
             mock.patch.object(follow, "http_get", side_effect=OSError("refused")), \
             mock.patch.object(follow, "log", said.append):
            follow.name_the_first_picture("/runs/r", [])
        self.assertIn("refused", said[0])

    def test_visible_server_refreshes_an_existing_tab_after_starting(self) -> None:
        class LiveProcess:
            pid = 4242
            returncode = None

            @staticmethod
            def poll() -> None:
                return None

        with tempfile.TemporaryDirectory() as temporary, mock.patch.dict(os.environ):
            os.environ.pop("CIVVIS_TOURNAMENT_FILE", None)
            seat = Path(temporary, "game", "game-p0")
            seat.mkdir(parents=True)
            label = seat.parent / "series-label.json"
            label.write_text('{"tag":"game","label":"Series 5 Game 10"}')
            previous_rig = follow.RIG
            follow.RIG = temporary
            try:
                with mock.patch.object(follow, "read_events", return_value=([], 1, 4, 9, True)), \
                     mock.patch.object(follow, "stage_events", return_value=temporary), \
                     mock.patch.object(follow, "server_alive", return_value=True), \
                     mock.patch.object(follow.subprocess, "Popen", return_value=LiveProcess()) as popen, \
                     mock.patch.object(follow, "hold_the_frame") as hold, \
                     mock.patch.object(follow, "refresh_mirror_page") as refresh, \
                     mock.patch.object(follow.time, "sleep"):
                    self.assertTrue(follow.start_visible_server(seat, 4))
                    env = popen.call_args.kwargs["env"]
                    self.assertEqual(Path(env["CIVVIS_TOURNAMENT_FILE"]), label.resolve())
            finally:
                follow.RIG = previous_rig

        refresh.assert_called_once_with(4242)
        self.assertEqual(hold.call_count, 2)

    def test_the_page_clock_is_the_seat_clock(self) -> None:
        """`--speed online --turns 250` was a constant: Standard games printed /250."""
        cases = (
            # (seat fields, expected (speed, turns))
            ({"speed": "GAMESPEED_STANDARD", "max_turns": 650}, ("standard", 650)),
            ({"speed": "GAMESPEED_STANDARD", "max_turns": 500}, ("standard", 500)),
            # No engine readback: the speed's own Civilization VI limit.
            ({"speed": "GAMESPEED_STANDARD", "max_turns": -1}, ("standard", 500)),
            ({"speed": "GAMESPEED_MARATHON"}, ("marathon", 1500)),
            ({"speed": "GAMESPEED_QUICK"}, ("quick", 330)),
            ({"speed": "GAMESPEED_ONLINE", "max_turns": 250}, ("online", 250)),
            # A seat that names no speed is the lane's historical default.
            ({}, ("online", 250)),
        )
        for seat, expected in cases:
            with self.subTest(seat=seat), tempfile.TemporaryDirectory() as temporary:
                Path(temporary, "events.jsonl").write_text(
                    json.dumps({"kind": "seat", "players": 6, **seat}) + "\n")
                follow.read_events(temporary)
                self.assertEqual(follow.seat_clock(temporary), expected)

    def test_another_runs_seat_is_not_this_runs_clock(self) -> None:
        with tempfile.TemporaryDirectory() as shown, \
             tempfile.TemporaryDirectory() as other:
            Path(other, "events.jsonl").write_text(json.dumps(
                {"kind": "seat", "speed": "GAMESPEED_EPIC", "max_turns": 750}) + "\n")
            follow.read_events(other)
            self.assertEqual(follow.seat_clock(shown), ("online", 250))

    def test_the_visible_server_starts_on_the_seat_clock(self) -> None:
        class LiveProcess:
            pid = 4242
            returncode = None

            @staticmethod
            def poll() -> None:
                return None

        with tempfile.TemporaryDirectory() as temporary:
            Path(temporary, "events.jsonl").write_text(json.dumps(
                {"kind": "seat", "players": 6, "speed": "GAMESPEED_STANDARD",
                 "max_turns": 500}) + "\n")
            previous_rig = follow.RIG
            follow.RIG = temporary
            try:
                with mock.patch.object(follow, "stage_events", return_value=temporary), \
                     mock.patch.object(follow, "server_alive", return_value=True), \
                     mock.patch.object(follow.subprocess, "Popen",
                                       return_value=LiveProcess()) as popen, \
                     mock.patch.object(follow, "hold_the_frame"), \
                     mock.patch.object(follow, "refresh_mirror_page"), \
                     mock.patch.object(follow, "log", lambda _m: None), \
                     mock.patch.object(follow.time, "sleep"):
                    self.assertTrue(follow.start_visible_server(temporary, 6))
            finally:
                follow.RIG = previous_rig
        command = popen.call_args.args[0]
        self.assertEqual(command[command.index("--speed") + 1], "standard")
        self.assertEqual(command[command.index("--turns") + 1], "500")

    def test_the_turn_box_follows_the_table_through_links_and_saved_games(self):
        # The series number isn't in the tag. Series 6 still uses "rhai5-ffa".
        with tempfile.TemporaryDirectory() as temporary, mock.patch.dict(os.environ):
            os.environ.pop("CIVVIS_TOURNAMENT_FILE", None)
            tag = "rhai5-ffa-20261231T015838Z-cont2"
            table = Path(temporary, tag)
            seat = table / (tag + "-p4")
            seat.mkdir(parents=True)
            link = Path(temporary, "latest")
            link.symlink_to(seat)
            board = table / "mirror-global" / "runs" / (tag + "-global")
            board.mkdir(parents=True)
            mode = table / "series-label.json"
            mode.write_text(json.dumps({"tag": tag, "label": "Series 6 Game 12"}))
            for run in (link, board):
                env = follow.viewer_environment(run)
                self.assertEqual(Path(env["CIVVIS_TOURNAMENT_FILE"]), mode.resolve())
            self.assertNotIn("CIVVIS_TOURNAMENT_FILE", os.environ)
            self.assertIsNone(follow.viewer_environment(Path(temporary, "next")))
            os.environ["CIVVIS_TOURNAMENT_FILE"] = "chosen-by-operator.json"
            self.assertIsNone(follow.viewer_environment(link))

    def test_a_broken_or_unrelated_label_does_not_name_another_table(self):
        with tempfile.TemporaryDirectory() as temporary, mock.patch.dict(os.environ):
            os.environ.pop("CIVVIS_TOURNAMENT_FILE", None)
            table = Path(temporary, "match")
            seat = table / "match-p9"
            seat.mkdir(parents=True)
            mode = table / "series-label.json"
            self.assertIsNone(follow.viewer_environment(seat))
            for text in ('{', '[]', '{"tag":"other","label":"Series 5 Game 9"}',
                         '{"tag":"match","label":"Series 0 Game 2"}',
                         '{"tag":"match","label":42}'):
                mode.write_text(text)
                self.assertIsNone(follow.viewer_environment(seat))

    def test_refreshing_an_existing_tab_uses_a_new_url_without_activating_chrome(self) -> None:
        with mock.patch.object(follow, "mirror_on_screen", return_value=True), \
             mock.patch.object(follow, "chrome") as chrome:
            follow.refresh_mirror_page(4242)

        chrome.assert_called_once()
        script = chrome.call_args.args[0]
        self.assertIn(f'{follow.MIRROR_URL}?instance=4242', script)
        self.assertIn("set URL of thisTab", script)
        self.assertNotIn("activate", script)

    def test_refresh_does_not_open_or_switch_to_chrome_when_mirror_is_absent(self) -> None:
        for shown in (False, None):
            with self.subTest(shown=shown), \
                 mock.patch.object(follow, "mirror_on_screen", return_value=shown), \
                 mock.patch.object(follow, "chrome") as chrome:
                follow.refresh_mirror_page(4242)
            chrome.assert_not_called()

    def test_visible_server_start_fails_fast_when_child_exits(self) -> None:
        class DeadProcess:
            returncode = 17

            @staticmethod
            def poll() -> int:
                return 17

        messages = []
        with tempfile.TemporaryDirectory() as temporary:
            previous_rig = follow.RIG
            follow.RIG = temporary
            try:
                with mock.patch.object(follow, "read_events", return_value=([], 1, 4, 9, True)), \
                     mock.patch.object(follow, "stage_events", return_value=temporary), \
                     mock.patch.object(follow, "server_alive", return_value=False), \
                     mock.patch.object(follow, "log", side_effect=messages.append), \
                     mock.patch.object(follow.subprocess, "Popen", return_value=DeadProcess()) as popen, \
                     mock.patch.object(follow.time, "sleep") as sleep:
                    self.assertFalse(follow.start_visible_server(temporary, 4))
            finally:
                follow.RIG = previous_rig

        popen.assert_called_once()
        sleep.assert_not_called()
        self.assertTrue(any("status 17" in message for message in messages))

    def test_a_finished_game_is_taken_off_the_screen(self) -> None:
        """The two windows must never show different games.

        Measured 2026-08-10: the follower adopted a brand-new run while :8610
        kept serving TURN 189 of the run before it, so the operator saw a
        finished five-city empire beside a live game still choosing its leader.
        """
        killed = []
        with mock.patch.object(follow.subprocess, "run") as run, \
             mock.patch.object(follow.os, "kill",
                               lambda pid, sig: killed.append(pid)), \
             mock.patch.object(follow, "server_alive", lambda _p: False), \
             mock.patch.object(follow, "log", lambda _m: None):
            run.return_value = mock.Mock(stdout="4242 4243\n")
            self.assertTrue(follow.stop_visible_server())
        self.assertEqual(killed, [4242, 4243],
                         "every mirror server holding the port must be stopped")

    def test_takedown_reports_nothing_to_stop_when_no_server_runs(self) -> None:
        with mock.patch.object(follow.subprocess, "run") as run, \
             mock.patch.object(follow, "log", lambda _m: None):
            run.return_value = mock.Mock(stdout="")
            self.assertFalse(follow.stop_visible_server())

    def test_read_events_reports_whether_the_run_has_exported_a_map(self) -> None:
        """The precondition `civvis play --mirror` refuses on, read from the run.

        `snapshot_from_events` builds revealed plots out of `tiles` events, so a
        run with none of them cannot clear `revealed_count() > 0` — which is the
        check `src/main.rs` exits 2 on.
        """
        with tempfile.TemporaryDirectory() as temporary:
            events = Path(temporary) / "events.jsonl"
            events.write_text(
                json.dumps({"kind": "seat", "players": 6}) + "\n"
                + json.dumps({"kind": "state", "turn": 3}) + "\n")
            self.assertEqual(follow.read_events(temporary)[4], False)

            with events.open("a") as handle:
                handle.write(json.dumps(
                    {"kind": "tiles", "height": 46, "plots": []}) + "\n")
            lines, turn, players, height, tiles = follow.read_events(temporary)
            self.assertEqual((turn, players, height, tiles), (3, 6, 46, True))
            self.assertEqual(len(lines), 3)

    def test_read_events_tails_incrementally_and_ignores_diagnostic_chatter(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            events = Path(temporary) / "events.jsonl"
            events.write_text(
                json.dumps({"kind": "seat", "players": 6}) + "\n"
                + json.dumps({"kind": "state", "turn": 3}) + "\n"
                + json.dumps({"kind": "blocked", "turn": 3}) + "\n"
            )
            with mock.patch.object(follow.json, "loads", wraps=json.loads) as loads:
                lines, _, _, _, _ = follow.read_events(temporary)
                initial_decodes = loads.call_count
                self.assertEqual(lines.board_revision, 1)

                # A writer can leave a valid JSON object without its closing
                # bytes. It must be held for the next poll, not discarded and
                # reparsed from the beginning of a growing journal.
                with events.open("a") as handle:
                    handle.write('{"kind":"state","turn":4')
                follow.read_events(temporary)
                self.assertEqual(
                    loads.call_count, initial_decodes + 1,
                    "only the new incomplete tail should be decoded",
                )

                with events.open("a") as handle:
                    handle.write("}\n")
                updated, turn, _, _, _ = follow.read_events(temporary)

            self.assertIs(updated, lines)
            self.assertEqual(turn, 4)
            self.assertEqual(len(updated), 4)
            self.assertEqual(updated.board_revision, 2)

    def test_a_run_with_no_export_yet_does_not_spawn_a_mirror_server(self) -> None:
        """40 spawn-and-die cycles in four minutes, on run civvis-20260807T134625Z.

        Every one of them launched the engine binary, loaded the game database,
        hit "has no tiles to mirror", and exited 2 — while Civilization VI was
        generating its map, which is the window its frame budget least affords.
        """
        messages = []
        with mock.patch.object(follow, "read_events", return_value=([b"{}"], 1, 6, 38, False)), \
             mock.patch.object(follow, "newest_run", return_value=("/run/a", time.time())), \
             mock.patch.object(follow, "ensure_on_screen", return_value=0), \
             mock.patch.object(follow, "server_alive", return_value=False), \
             mock.patch.object(follow, "start_visible_server") as start, \
             mock.patch.object(follow, "log", side_effect=messages.append), \
             mock.patch.object(follow.time, "sleep", side_effect=[None, None, StopIteration]):
            with self.assertRaises(StopIteration):
                follow.main()

        start.assert_not_called()
        waits = [m for m in messages if "waiting for the run's first map export" in m]
        self.assertEqual(len(waits), 1, f"expected one wait line, got {messages}")
        # ... but the game is told a page is coming, so its opening waits for it.
        self.assertEqual(follow.mirror_sync.shown_turn("a"), 0)

    def test_a_refused_start_names_the_binary_s_own_reason(self) -> None:
        """The status alone reads the same for a wait and a misconfiguration."""
        with tempfile.TemporaryDirectory() as temporary:
            previous_rig = follow.RIG
            follow.RIG = temporary
            try:
                Path(temporary, "server.log").write_text(
                    "mirroring 160 revealed plots of a 74x46 world at turn 4\n"
                    "/stage/events.jsonl has no tiles to mirror — the run needs "
                    "--export-state\n")
                self.assertIn("has no tiles to mirror", follow.server_log_reason())
            finally:
                follow.RIG = previous_rig

    def test_even_height_map_keeps_both_polar_rows_on_an_extra_staging_row(self) -> None:
        event = {
            "kind": "tiles", "turn": 7, "height": 46,
            "plots": [
                {"x": 3, "y": 0, "rv": 0},
                {"x": 4, "y": 45, "rv": 0},
            ],
        }
        with tempfile.TemporaryDirectory() as temporary:
            previous = follow.STAGE
            follow.STAGE = temporary
            try:
                follow.stage_events([json.dumps(event).encode()], 46)
                staged = json.loads((Path(temporary) / "events.jsonl").read_text())
            finally:
                follow.STAGE = previous

        self.assertEqual(staged["height"], 47)
        self.assertEqual(
            {(plot["x"], plot["y"]) for plot in staged["plots"]},
            {(3, 46), (4, 1)},
        )

    def test_north_up_reflection_transforms_qualified_coordinate_pairs(self) -> None:
        event = {
            "kind": "state", "turn": 7,
            "trade_routes": [{
                "trader": 42,
                "origin_x": 3, "origin_y": 1,
                "destination_x": 6, "destination_y": 6,
            }],
            "refusal": {
                "from_x": 2, "from_y": 3,
                "x": 4, "y": 4,
            },
        }
        with tempfile.TemporaryDirectory() as temporary:
            previous = follow.STAGE
            follow.STAGE = temporary
            try:
                follow.stage_events([json.dumps(event).encode()], 9)
                staged = json.loads((Path(temporary) / "events.jsonl").read_text())
            finally:
                follow.STAGE = previous

        route = staged["trade_routes"][0]
        self.assertEqual((route["origin_x"], route["origin_y"]), (3, 7))
        self.assertEqual((route["destination_x"], route["destination_y"]), (6, 2))
        self.assertEqual((staged["refusal"]["from_x"], staged["refusal"]["from_y"]), (2, 5))
        self.assertEqual((staged["refusal"]["x"], staged["refusal"]["y"]), (4, 4))

    def test_north_up_reflection_reencodes_river_on_the_other_endpoint(self) -> None:
        event = {
            "kind": "tiles", "turn": 7, "height": 9,
            "plots": [
                {"x": 3, "y": 3, "rv": 2, "ri": True},
                {"x": 4, "y": 2, "rv": 0, "ri": True},
            ],
        }
        with tempfile.TemporaryDirectory() as temporary:
            previous = follow.STAGE
            follow.STAGE = temporary
            try:
                follow.stage_events([json.dumps(event).encode()], 9)
                staged = json.loads((Path(temporary) / "events.jsonl").read_text())
            finally:
                follow.STAGE = previous

        plots = {(plot["x"], plot["y"]): plot for plot in staged["plots"]}
        self.assertEqual(plots[(3, 5)]["rv"], 32)
        self.assertEqual(plots[(4, 6)]["rv"], 0)
        self.assertTrue(plots[(3, 5)]["ri"])

    def test_north_up_reflection_turns_cliffs_over_like_rivers(self) -> None:
        event = {
            "kind": "tiles", "turn": 7, "height": 9,
            "plots": [
                {"x": 3, "y": 3, "rv": 0, "cf": 2},
                {"x": 4, "y": 2, "rv": 0},
            ],
        }
        with tempfile.TemporaryDirectory() as temporary:
            previous = follow.STAGE
            follow.STAGE = temporary
            try:
                follow.stage_events([json.dumps(event).encode()], 9)
                staged = json.loads((Path(temporary) / "events.jsonl").read_text())
            finally:
                follow.STAGE = previous

        plots = {(plot["x"], plot["y"]): plot for plot in staged["plots"]}
        self.assertEqual(plots[(3, 5)]["cf"], 32)
        self.assertEqual(plots[(3, 5)]["rv"], 0)

    def test_north_up_reflection_keeps_a_boundary_edge_from_all_six_bits(self) -> None:
        event = {
            "kind": "tiles", "turn": 7, "height": 9,
            "plots": [{"x": 3, "y": 3, "rv": 8, "ri": True}],
        }
        with tempfile.TemporaryDirectory() as temporary:
            previous = follow.STAGE
            follow.STAGE = temporary
            try:
                follow.stage_events([json.dumps(event).encode()], 9)
                staged = json.loads((Path(temporary) / "events.jsonl").read_text())
            finally:
                follow.STAGE = previous

        self.assertEqual(staged["plots"][0]["rv"], 8)
        self.assertTrue(staged["plots"][0]["ri"])

    def test_a_pending_chrome_consent_does_not_kill_the_follower(self) -> None:
        # 2026-08-14: on a first-boot host, the queued osascript call behind the
        # unanswered Automation dialog raised TimeoutExpired out of chrome() and
        # took the whole follower down. The contract is mirror_on_screen's: an
        # answer that cannot be obtained is "cannot enumerate", never a crash.
        with mock.patch.object(
            follow.subprocess, "run",
            side_effect=follow.subprocess.TimeoutExpired(cmd="osascript", timeout=30),
        ), mock.patch.object(follow, "log") as log, \
             mock.patch.object(follow, "browser_management_enabled", return_value=True):
            self.assertEqual(follow.chrome("tell application \"Google Chrome\" to beep"), "")
        log.assert_called_once()
        self.assertIn("consent", log.call_args.args[0])

    def test_chrome_enumeration_timeout_reads_as_cannot_enumerate(self) -> None:
        with mock.patch.object(
            follow.subprocess, "run",
        ) as run, mock.patch.object(follow, "log"), \
             mock.patch.object(follow, "browser_management_enabled", return_value=True):
            run.side_effect = [
                mock.Mock(returncode=0),  # pgrep: Chrome is running
                follow.subprocess.TimeoutExpired(cmd="osascript", timeout=30),
            ]
            self.assertIsNone(follow.mirror_on_screen())


class FinishedRunStaysOffTheScreen(unittest.TestCase):
    """A run that has stopped writing must not be put back on the screen.

    2026-08-17: the stale-run teardown was gated on `server_alive(PORT)` while
    the start path below it carried no staleness guard of its own. The tick
    that took a finished game down left the port free, so the next tick fell
    through and served that same finished run again — a 21 MB `civvis play`
    process spawned every ~6 seconds for as long as the seat sat between
    games. Measured on the idle science-domination-20260817T010000Z seat: the
    mirror pid advanced 38418 -> 38584 -> 38620 -> 38657 inside 20 seconds,
    and a tab on `?instance=<server_pid>` was stale the moment it loaded.
    """

    def drive_idle_seat(self, *, serving: bool, ticks: int = 10) -> dict:
        """Run `main()` over a run whose events file is older than the window."""
        seat = {"up": serving, "starts": 0, "stops": 0, "reads": 0}

        def start(_run_dir, _players) -> bool:
            seat["starts"] += 1
            seat["up"] = True
            return True

        def stop() -> bool:
            seat["stops"] += 1
            seat["up"] = False
            return True

        def read_events(_run_dir):
            seat["reads"] += 1
            return ([b"{}"], 222, 6, 38, True)  # a finished game HAS a map

        with mock.patch.object(follow, "newest_run",
                               return_value=("/run/science-domination", 0.0)), \
             mock.patch.object(follow, "ensure_on_screen", return_value=0), \
             mock.patch.object(follow, "ensure_watching", return_value=None), \
             mock.patch.object(follow, "read_events", side_effect=read_events), \
             mock.patch.object(follow, "server_alive", lambda _p: seat["up"]), \
             mock.patch.object(follow, "start_visible_server", side_effect=start), \
             mock.patch.object(follow, "stop_visible_server", side_effect=stop), \
             mock.patch.object(follow, "log", lambda _m: None), \
             mock.patch.object(follow.time, "sleep",
                               side_effect=[None] * ticks + [StopIteration]):
            with self.assertRaises(StopIteration):
                follow.main()
        return seat

    def test_a_finished_run_is_taken_down_once_and_never_re_served(self) -> None:
        seat = self.drive_idle_seat(serving=True)

        self.assertEqual(seat["stops"], 1, "take the finished game down once")
        self.assertEqual(seat["starts"], 0, "never re-serve a finished run")
        self.assertFalse(seat["up"], "the port stays free for the next attempt")

    def test_an_idle_seat_with_a_free_port_is_left_alone(self) -> None:
        """Steady state after the teardown: no start, no redundant stop."""
        seat = self.drive_idle_seat(serving=False)

        self.assertEqual(seat["starts"], 0)
        self.assertEqual(seat["stops"], 0)

    def test_an_idle_seat_does_not_reread_its_events_file(self) -> None:
        """The stale tick returns before reopening a 17 MB events.jsonl."""
        seat = self.drive_idle_seat(serving=False)

        self.assertEqual(seat["reads"], 0)

    def test_a_live_run_with_a_map_still_goes_on_screen(self) -> None:
        """The guard against over-correcting into never serving anything."""
        with mock.patch.object(follow, "newest_run",
                               return_value=("/run/live", time.time())), \
             mock.patch.object(follow, "ensure_on_screen", return_value=0), \
             mock.patch.object(follow, "ensure_watching", return_value=None), \
             mock.patch.object(follow, "read_events",
                               return_value=([b"{}"], 7, 6, 38, True)), \
             mock.patch.object(follow, "server_alive", return_value=False), \
             mock.patch.object(follow, "start_visible_server") as start, \
             mock.patch.object(follow, "page_status", return_value=None), \
             mock.patch.object(follow, "log", lambda _m: None), \
             mock.patch.object(follow.time, "sleep", side_effect=[StopIteration]):
            with self.assertRaises(StopIteration):
                follow.main()

        start.assert_called_once()


def _river_tiles(turn: int, plots: list[dict]) -> bytes:
    return json.dumps({"kind": "tiles", "turn": turn, "width": 12,
                       "height": 9, "plots": plots}).encode()


class StageIncrementalTest(unittest.TestCase):
    """The follower's staged copy, kept between publishes, is the full rebuild.

    `stage_events` keeps each event's flipped bytes and redoes a turn's tile
    chunks together whenever that turn gains one (a turn's river edges are
    decided across all of its chunks). Whatever the appends, the file must be
    byte-identical to staging the same events from nothing.
    """

    def setUp(self) -> None:
        self.directory = tempfile.TemporaryDirectory()
        self.previous = follow.STAGE, follow._STAGE_CACHE
        follow.STAGE, follow._STAGE_CACHE = self.directory.name, None

    def tearDown(self) -> None:
        follow.STAGE, follow._STAGE_CACHE = self.previous
        self.directory.cleanup()

    def staged(self, lines, height) -> bytes:
        follow.stage_events(lines, height)
        return (Path(self.directory.name) / "events.jsonl").read_bytes()

    def test_appends_match_a_rebuild_from_nothing(self) -> None:
        events = [
            json.dumps({"kind": "seat", "players": 4}).encode(),
            _river_tiles(3, [{"x": 2, "y": 1, "rv": 1}, {"x": 3, "y": 1, "rv": 8}]),
            json.dumps({"kind": "state", "turn": 3, "units": [{"x": 2, "y": 1}],
                        "routes": [{"origin_x": 2, "origin_y": 8,
                                    "destination_x": 3, "destination_y": 2}]}).encode(),
            # The same turn gains a chunk later: its rivers are redone together.
            _river_tiles(3, [{"x": 3, "y": 2, "rv": 4}, {"x": 2, "y": 1, "rv": 2}]),
            json.dumps({"kind": "orders", "turn": 3}).encode(),
            _river_tiles(4, [{"x": 5, "y": 8, "rv": 1}, {"x": 6, "y": 8, "rv": 0}]),
            json.dumps({"kind": "state", "turn": 4, "cities": [{"x": 6, "y": 8}]}).encode(),
            _river_tiles(4, [{"x": 7, "y": 3, "rv": 0}]),
        ]
        for height in (9, 10):
            follow._STAGE_CACHE = None
            lines = follow.EventLines()
            for event in events:
                lines.append(event)
                kept = self.staged(lines, height)
                follow_cache = follow._STAGE_CACHE
                rebuilt = self.staged(list(lines), height)
                follow._STAGE_CACHE = follow_cache
                self.assertEqual(kept, rebuilt, f"height {height}, {len(lines)} events")

    def test_a_new_list_starts_over(self) -> None:
        first = follow.EventLines()
        first.append(json.dumps({"kind": "state", "turn": 1}).encode())
        self.staged(first, 9)
        second = follow.EventLines()
        second.append(json.dumps({"kind": "state", "turn": 9}).encode())
        staged = self.staged(second, 9)
        self.assertEqual([json.loads(line)["turn"] for line in staged.splitlines()], [9])


class PaintedTurnReportTest(unittest.TestCase):
    """The page's painted turn goes to the live game (`mirror_sync`)."""

    def setUp(self) -> None:
        self.directory = tempfile.TemporaryDirectory()
        self.path = Path(self.directory.name) / "shown.json"
        self.env = mock.patch.dict(os.environ, {"CIVVIS_MIRROR_SHOWN_FILE": str(self.path)})
        self.env.start()

    def tearDown(self) -> None:
        self.env.stop()
        self.directory.cleanup()

    def test_report_names_the_run_and_both_turns(self) -> None:
        status = {"turn": 41, "frames_painted": 40, "viewers": 1}
        report: dict = {}
        with mock.patch.object(follow, "http_get",
                               return_value=json.dumps(status).encode()):
            follow.report_shown("/runs/civvis-x", 41, report)
        written = json.loads(self.path.read_text())
        self.assertEqual((written["run"], written["game_turn"], written["published"],
                          written["painted"], written["viewers"]),
                         ("civvis-x", 41, 41, 40, 1))
        self.assertEqual(follow.mirror_sync.shown_turn("civvis-x"), 40)

    def test_an_unchanged_report_is_rewritten_once_a_second(self) -> None:
        status = json.dumps({"turn": 5, "frames_painted": 5, "viewers": 1}).encode()
        report: dict = {}
        with mock.patch.object(follow, "http_get", return_value=status), \
             mock.patch.object(follow.mirror_sync, "write_shown") as write, \
             mock.patch.object(follow.time, "time", side_effect=[100.0, 100.5, 101.2]):
            for _ in range(3):
                follow.report_shown("/runs/r", 5, report)
        self.assertEqual(write.call_count, 2, "a heartbeat, not a write per poll")

    def test_a_page_still_coming_is_turn_zero(self) -> None:
        """Operator 11-02: "2, 3, 4 should all be present. no turns skipped"."""
        follow.report_pending("/runs/civvis-x", 1, {})
        written = json.loads(self.path.read_text())
        self.assertEqual((written["run"], written["game_turn"], written["pending"]),
                         ("civvis-x", 1, True))
        self.assertEqual(follow.mirror_sync.shown_turn("civvis-x"), 0)

    def test_the_opening_is_pending_until_a_page_watches(self) -> None:
        """A server whose page has not drawn would release turn 1 unseen."""
        for status, shown in ((None, 0),
                              ({"turn": 1, "frames_painted": None, "viewers": 0}, 0),
                              ({"turn": 1, "frames_painted": None, "viewers": 1}, 0),
                              ({"turn": 1, "frames_painted": 1, "viewers": 1}, 1)):
            with self.subTest(status=status), \
                 mock.patch.object(follow, "page_status", return_value=status):
                follow.report_opening("/runs/civvis-x", 1, {})
                self.assertEqual(follow.mirror_sync.shown_turn("civvis-x"), shown)

    def test_the_server_boot_keeps_the_game_told(self) -> None:
        """A follower quiet through the boot reads as no page, and turns run on."""
        class LiveProcess:
            pid = 4242
            returncode = None

            @staticmethod
            def poll() -> None:
                return None

        calls = []
        with tempfile.TemporaryDirectory() as temporary:
            previous_rig = follow.RIG
            follow.RIG = temporary
            try:
                with mock.patch.object(follow, "read_events", return_value=([], 1, 4, 9, True)), \
                     mock.patch.object(follow, "stage_events", return_value=temporary), \
                     mock.patch.object(follow, "server_alive", side_effect=[False, False, True]), \
                     mock.patch.object(follow.subprocess, "Popen", return_value=LiveProcess()), \
                     mock.patch.object(follow, "hold_the_frame"), \
                     mock.patch.object(follow, "refresh_mirror_page"), \
                     mock.patch.object(follow, "log", lambda _m: None), \
                     mock.patch.object(follow.time, "sleep") as sleep:
                    self.assertTrue(follow.start_visible_server(
                        temporary, 4, keep_reporting=lambda: calls.append(len(sleep.mock_calls))))
            finally:
                follow.RIG = previous_rig
        handoff = round(follow.HANDOFF_SECONDS / follow.FAST_POLL_SECONDS)
        self.assertEqual(len(calls), 2 + handoff, "every boot wait and handoff beat reports")
        self.assertEqual(calls, sorted(calls))
        self.assertAlmostEqual(sum(c.args[0] for c in sleep.mock_calls),
                               2 * 1 + follow.HANDOFF_SECONDS)

    def test_a_slow_status_does_not_stretch_the_handoff(self) -> None:
        class LiveProcess:
            pid = 4242
            returncode = None

            @staticmethod
            def poll() -> None:
                return None

        clock = [0.0]

        def slow_report() -> None:
            clock[0] += 0.9          # each /status answering near its timeout

        with tempfile.TemporaryDirectory() as temporary:
            previous_rig = follow.RIG
            follow.RIG = temporary
            try:
                with mock.patch.object(follow, "read_events", return_value=([], 1, 4, 9, True)), \
                     mock.patch.object(follow, "stage_events", return_value=temporary), \
                     mock.patch.object(follow, "server_alive", return_value=True), \
                     mock.patch.object(follow.subprocess, "Popen", return_value=LiveProcess()), \
                     mock.patch.object(follow, "hold_the_frame"), \
                     mock.patch.object(follow, "refresh_mirror_page"), \
                     mock.patch.object(follow, "log", lambda _m: None), \
                     mock.patch.object(follow.time, "monotonic", lambda: clock[0]), \
                     mock.patch.object(follow.time, "sleep",
                                       side_effect=lambda s: clock.__setitem__(0, clock[0] + s)):
                    self.assertTrue(follow.start_visible_server(
                        temporary, 4, keep_reporting=slow_report))
            finally:
                follow.RIG = previous_rig
        self.assertLess(clock[0], follow.HANDOFF_SECONDS + 1.0)

    def test_no_server_writes_nothing(self) -> None:
        with mock.patch.object(follow, "http_get", side_effect=OSError("refused")):
            follow.report_shown("/runs/r", 5, {})
        self.assertFalse(self.path.exists())

    def test_the_wait_ends_when_the_game_turns(self) -> None:
        reads = [([b"{}"], 7, 4, 38, True), ([b"{}"], 8, 4, 38, True)]
        with mock.patch.object(follow, "read_events", side_effect=reads), \
             mock.patch.object(follow, "report_shown") as report, \
             mock.patch.object(follow.time, "sleep") as sleep:
            follow.await_board("/runs/r", 7, 1, time.time(), {})
        self.assertEqual(sleep.call_count, 2)
        self.assertTrue(all(call.args[0] <= follow.FAST_POLL_SECONDS
                            for call in sleep.call_args_list))
        self.assertEqual(report.call_count, 2)


class StandingsRefreshTest(unittest.TestCase):
    def test_only_legacy_boards_need_a_refresh_when_production_arrives(self):
        with tempfile.TemporaryDirectory() as directory, mock.patch.object(follow, "_EVENT_CACHE", None):
            path = Path(directory) / "events.jsonl"

            def append(kind, **fields):
                with path.open("a") as handle:
                    print(json.dumps(dict(kind=kind, turn=30, **fields)), file=handle)
                lines, *_ = follow.read_events(directory)
                return lines.board_revision

            self.assertEqual(append("state"), 1)
            self.assertEqual(append("turn", major_production={"1": 157}), 2)
            self.assertEqual(append("mirror_standings", frame=1), 2)
            self.assertEqual(append("state", frame=1), 3)
            self.assertEqual(append("turn", major_production={"1": 160}), 3)


class VictoryRefreshTest(unittest.TestCase):
    def test_victory_alone_refreshes_the_board_and_advances_the_turn(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "events.jsonl"
            path.write_text('{"kind":"state","turn":172}\n')
            with mock.patch.object(follow, "_EVENT_CACHE", None):
                lines, *_ = follow.read_events(directory)
                revision = lines.board_revision
                with path.open("a") as handle:
                    handle.write('{"kind":"victory","turn":173,"won":true}\n')
                lines, turn, *_ = follow.read_events(directory)
                self.assertEqual(turn, 173)
                self.assertEqual(lines.board_revision, revision + 1)
