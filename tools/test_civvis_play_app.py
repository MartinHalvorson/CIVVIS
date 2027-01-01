#!/usr/bin/env python3
"""The player's window (`tools/civvis_play_app.py`), without a display.

What a screen says is `derive(Snapshot, Want)`, and what Play does is
`Session`; both run here with no Tk, no game and no harness. The real window is
drawn by `civvis-hotseat app --smoke` and a real harness is driven through a
`Session` by `civvis-hotseat selfcheck` ("the window's Play"), both on macOS and
Windows in `.github/workflows/hotseat-bundle.yml`.
"""

from __future__ import annotations

import json
import os
import re
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path
from unittest import mock

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(HERE / "civ6_control"))

import civ6_hotseat as hotseat  # noqa: E402
import hotseat_options  # noqa: E402
import civvis_hotseat_app as app  # noqa: E402
import civvis_play_app as window  # noqa: E402
import package_hotseat  # noqa: E402
from civ6_control import launcher  # noqa: E402

SOURCE = (HERE / "civvis_play_app.py").read_text(encoding="utf-8")
HARNESS_SOURCE = (HERE / "civ6_hotseat.py").read_text(encoding="utf-8")
HARNESS_PARSER = hotseat_options.build_parser(hotseat.__doc__, hotseat.SCREEN_FREE_FLAG)
HARNESS_FLAGS = {flag for option in HARNESS_PARSER._actions for flag in option.option_strings}


class FakeChild:
    """A harness child that ends when the test says so."""

    def __init__(self) -> None:
        self.exit: int | None = None
        self.signals: list[int] = []

    def poll(self) -> int | None:
        return self.exit

    def send_signal(self, number: int) -> None:
        self.signals.append(number)

    def wait(self, timeout: float | None = None) -> int | None:
        return self.exit


class AReportEverybodyCanRead(unittest.TestCase):
    """The site files a report as a public issue."""

    @staticmethod
    def at(text: str) -> str:
        """No file here spells somebody's home (`test_no_personal_information.py`)."""
        return text.replace("HOMES", "Users")

    def test_no_folder_names_a_person(self):
        jane, neil = Path(self.at("/HOMES/jane")), Path(self.at("/HOMES/O'Neil Li"))
        for home, said, want in (
            (jane, "runs: /HOMES/jane/civvis-civ6-runs/hotseat", "runs: /HOMES/(you)/civvis-civ6-runs/hotseat"),
            (jane, r"C:\HOMES\Jane\Documents", r"C:\HOMES\(you)\Documents"),
            (jane, r'{"path": "C:\\HOMES\\Jane\\AppData"}', r'{"path": "C:\\HOMES\\(you)\\AppData"}'),
            (jane, "/home/jane: no such folder", "/home/(you): no such folder"),
            (jane, r"C:\HOMES\Jane\OneDrive - Contoso Ltd\Documents", r"C:\HOMES\(you)\OneDrive\Documents"),
            (jane, "saved as Jane_2.Civ6Save by JANE", "saved as (you)_2.Civ6Save by (you)"),
            (jane, "janet and trajane stay", "janet and trajane stay"),
            (neil, r"D:\HOMES\O'Neil Li\Saved Games", r"D:\HOMES\(you)\Saved Games"),
            (jane, "/HOMES/somebody else/x", "/HOMES/(you)/x"),
            (Path(self.at("/HOMES/al")), "/HOMES/al/x: also al", "/HOMES/(you)/x: also al"),
            (jane, "turn 12: 5 of 5 rivals", "turn 12: 5 of 5 rivals"),
        ):
            with self.subTest(said=said):
                self.assertEqual(window.without_names(self.at(said), home), self.at(want))

    def test_it_fits_the_form_and_keeps_the_end_of_the_log(self):
        page = (HERE.parent / "beta" / "landing.html").read_text(encoding="utf-8")
        takes = int(re.search(r'<textarea id="report-details" maxlength="(\d+)"', page)[1])
        self.assertLess(window.REPORT_LIMIT, takes, "no room left to say what happened")
        self.assertIn('location.hash !== "#report"', page)
        self.assertTrue(window.REPORT_URL.endswith("/home/?kind=issue#report"))
        self.assertIn('.get("kind") === "issue") form.querySelector(\'[data-kind="issue"]\').click();', page)
        self.assertIn('data-kind="issue" aria-pressed="false">Report an issue<', page)
        home = Path(self.at("/HOMES/jane"))
        lines = [f"line {number} in {home}/x" for number in range(900)] + ["the fault"]
        view = window.View(phase="failed", title="CIVVIS stopped", body=f"See {home}/x")
        said = window.report_text("CIVVIS bundle (rev 1234)", view, window.Snapshot(), "quick", lines, home)
        self.assertLessEqual(len(said), window.REPORT_LIMIT)
        self.assertTrue(said.startswith("CIVVIS bundle (rev 1234)\n"))
        self.assertIn(self.at("On screen: CIVVIS stopped See /HOMES/(you)/x"), said)
        self.assertTrue(said.endswith("\nthe fault"))
        self.assertRegex(said, r"\n\nLog:\nline \d+ in ")
        self.assertNotIn("jane", said)
        empty = window.report_text("b", None, window.Snapshot(), "quick", [], home)
        self.assertTrue(empty.endswith("Log:\nnone yet"))

    def test_the_link_copies_it_and_opens_the_form(self):
        app_window = mock.Mock(spec=["note", "session", "bundle_line", "view", "vars", "root"])
        app_window.session.snapshot = window.Snapshot(log_tail=["what went wrong"])
        app_window.bundle_line, app_window.view = "CIVVIS bundle", None
        app_window.vars = {"setup": mock.Mock(get=lambda: "quick")}
        for broken in (False, True):
            with self.subTest(clipboard_broken=broken), mock.patch.object(window, "open_url") as opened:
                app_window.root.clipboard_append.reset_mock()
                app_window.root.clipboard_clear.side_effect = RuntimeError if broken else None
                window.App.act(app_window, "report")
                opened.assert_called_once_with(window.REPORT_URL)
                self.assertEqual("copied" in app_window.note, not broken)
                self.assertEqual(app_window.root.clipboard_append.called, not broken)
                if not broken:
                    self.assertIn("what went wrong", app_window.root.clipboard_append.call_args.args[0])
                    self.assertIn("Anybody can read", app_window.note)
        self.assertIn('("Report a problem", "report")', SOURCE)


class ScreensTest(unittest.TestCase):
    def test_every_screen_derive_can_return_has_a_sample_that_reaches_it(self):
        """Discovered from the source, so a screen added later without a
        sample (which `--smoke` draws) fails here."""
        returned = set(re.findall(r'View\("([a-z_]+)"', SOURCE))
        samples = window.sample_screens()
        names = [name for name, _snapshot, _want in samples]
        self.assertEqual(len(names), len(set(names)))
        self.assertEqual(returned, set(names))
        for name, snapshot, want in samples:
            self.assertEqual(window.derive(snapshot, want).phase, name)

    def test_every_action_a_screen_offers_is_one_the_window_carries_out(self):
        handled = set(re.findall(r'action == "([a-z_]+)"', SOURCE))
        for name, snapshot, want in window.sample_screens():
            view = window.derive(snapshot, want)
            for pair in (view.primary, view.secondary):
                if pair:
                    self.assertIn(pair[1], handled, f"{name}: {pair}")

    def test_a_screen_always_says_something_and_waits_or_offers_a_way_on(self):
        for name, snapshot, want in window.sample_screens():
            view = window.derive(snapshot, want)
            self.assertTrue(view.title and view.body, name)
            self.assertTrue(view.busy or view.primary or view.secondary
                            or name in ("your_turn",), name)

    def test_the_turn_screens_say_whose_turn_and_how_many_opponents(self):
        screens = {name: window.derive(snapshot, want)
                   for name, snapshot, want in window.sample_screens()}
        self.assertEqual(screens["your_turn"].title, "Your turn")
        self.assertIn("Turn 12. CIVVIS plays 2 opponents", screens["your_turn"].body)
        self.assertIn("Turn 12, opponent 2 of 2", screens["civvis_turn"].body)
        self.assertEqual(screens["lobby"].steps, window.LOBBY_STEPS)

    def test_single_player_explains_the_default_override_and_saved_choice(self):
        for phrase in ("Play", "Gathering Storm", "normal Civ VI rules", "no modded units or balance changes",
                       "Steam Workshop", "without this app", "game difficulty", "CIVVIS bonuses",
                       "Lv 4 with no bonuses", "zero AI cheats"):
            self.assertIn(phrase, window.SINGLE_NOTE)
        steps = " ".join(window.SINGLE_STEPS)
        for phrase in ("Choose AI", "Ancient Era", "Advanced Setup", "CIVVIS bonuses",
                       "Match game difficulty", "Lv 4 with no bonuses", "Lv 10", "Saves keep",
                       "Reports → Global", "top-right toolbar in Civ VI", "CIVVIS app"):
            self.assertIn(phrase, steps)
        self.assertNotIn("Version 10 adds", steps)
        ready = window.derive(window.Snapshot(install="/civ6"), window.Want())
        self.assertIn("normal rules, no modded units or balance changes", ready.body)
        self.assertIn("zero hidden cheats", ready.body)

    def test_mine_note_and_opponent_preset_descriptions_are_plain_english(self):
        for phrase in ("Hot Seat", "Confirm Settings", "Start Game", "no AI cheats"):
            self.assertIn(phrase, window.MINE_NOTE)
        self.assertIn("JackOfAllTrades", window.opponents_note("jack"))
        self.assertIn("zero AI cheats", window.opponents_note("jack"))
        strongest = window.opponents_note("strongest", {"holy": 1620.4, "jack": 1400.0})
        self.assertIn("LeapOfFaith", strongest)
        self.assertIn("Elo 1620", strongest)
        self.assertIn("zero AI cheats", strongest)
        mix = window.opponents_note("mix")
        for handle in ("RunUpTheScore", "LeapOfFaith", "CultureShock", "MoonshotFactory", "SiegeTheDay"):
            self.assertIn(handle, mix)
        self.assertEqual(window.opponents_note(window.EACH), "")

    def test_single_player_checks_each_living_rival_against_the_chosen_level(self):
        def show(levels, requested=8, **extra):
            state = dict(phase="playing", turn=40, seats=[1, 3], requested=requested,
                         levels=levels, **extra)
            return window.single_screen(window.Snapshot(civ_running=True, single=state),
                                        window.Want(), ("Stop", "stop"))

        for level, name in enumerate(window.ai_bonuses.PICKER_NAMES, 1):
            self.assertIn("Checking " + name, show({"1": level}, level).body)
            self.assertIn("bonus level confirmed at " + name,
                          show({"1": level, "3": level, "5": 2}, level).body)
        self.assertNotIn("Checking", show({}, None).body)
        both = {"1": 4, "3": 4}
        self.assertIn("with Firaxis bonuses", show(both, 4).body)
        self.assertIn("with no bonuses", show(both, 4, fair_prince=True).body)
        unverified = show(both, 4, fair_prince=True, bonus_error=True)
        self.assertEqual(unverified.tone, "warn")
        self.assertNotIn("confirmed", unverified.body)
        for flagged in (False, True):
            different = show({"1": 1, "3": 1}, bonus_error=flagged)
            self.assertEqual(different.tone, "warn")
            self.assertIn("Lv 8 (Deity)", different.body)
            self.assertIn("Lv 1 (Settler)", different.body)
            self.assertNotIn("confirmed", different.body)
        for requested in (8, None):
            mixed = show({"1": 1, "3": 8}, requested)
            self.assertEqual(mixed.tone, "warn")
            self.assertIn("different", mixed.body)
            self.assertNotIn("Checking", mixed.body)

    def test_the_foot_names_the_add_on_of_the_game_that_is_played(self):
        """Windows, 2026-12-25: "CIVVIS mod not added yet" stood there through ten turns
        that CIVVIS played, because it asked for the Hot Seat mod."""
        found = dict(install=Path("Civ VI"), steam=True, mod_installed=False)
        playing = window.Snapshot(**found, child_running=True, single={"phase": "playing", "turn": 10})
        self.assertIn("added for Single Player", window.checks_text(playing, True))
        for snapshot in (playing, window.Snapshot(**found)):
            self.assertNotIn("not added", window.checks_text(snapshot, True))
            self.assertIn("mod not added yet", window.checks_text(snapshot, False))
        self.assertEqual(window.checks_text(window.Snapshot(), True), "")

    def test_the_lobby_steps_are_the_harness_own(self):
        """The window's four steps are the terminal's (`MANUAL_STEPS`), which
        the live runs were set up from: the same menu path and the same limit."""
        steps = " ".join(window.LOBBY_STEPS)
        for said in ("Multiplayer", "Hot Seat", "Confirm Settings", "Human", "Start Game"):
            self.assertIn(said, steps)
            self.assertIn(said, hotseat.MANUAL_STEPS)
        self.assertIn("up to five", steps)
        self.assertEqual(len(hotseat.MANUAL_SEATS), 5)

    def test_the_front_lobby_leaves_the_player_only_what_it_did_not_do(self):
        """The game opens its own Hot Seat page and seats CIVVIS's rows
        (mod/CivvisFrontLobby.lua); the steps shrink by exactly what the game
        said it did, and are the four by-hand ones whenever it said nothing."""
        by_hand = window.LOBBY_STEPS
        self.assertEqual(window.lobby_steps(False, None), by_hand)
        self.assertEqual(window.lobby_steps(True, None), (by_hand[1], window.FRONT_START))
        self.assertEqual(window.lobby_steps(True, 5), (by_hand[1], window.FRONT_START))
        self.assertEqual(window.lobby_steps(True, 0), by_hand[1:],
                         "the page opened but no row was seated: the rows are set by hand")
        self.assertEqual(window.lobby_steps(False, 2), (by_hand[0], by_hand[1], window.FRONT_START),
                         "the player went to Hot Seat themselves and the rows were seated")
        self.assertEqual(window.lobby_steps(False, 0), by_hand)
        for said in ("Start Game", "CIVVIS", "AI"):
            self.assertIn(said, window.FRONT_START)
            self.assertIn(said, hotseat.FRONT_STEPS)

        game = dict(install="x", civ_running=True, menu_ready=True, mod_installed=True,
                    child_running=True, harness_installed=True)
        want = window.Want(playing=True, started=True, launched_at=0.0, now=10.0)

        def screen(**front):
            return window.derive(window.Snapshot(**game, **front), want)
        self.assertEqual(screen().phase, "lobby", "an install without it: the steps at once")
        waiting = screen(front_installed=True, menu_ready_s=1.0)
        self.assertEqual((waiting.phase, waiting.busy, waiting.steps), ("opening", True, ()))
        self.assertNotIn("Continue", waiting.body)
        # A game whose start screen is on record for an older version stops
        # there too, and that this window cannot read: past the time a page
        # has always opened by, the waiting screen says what to look for.
        slow = screen(front_installed=True, menu_ready_s=window.START_SCREEN_HINT_S)
        self.assertEqual(slow.phase, "opening")
        self.assertTrue(slow.body.endswith(window.START_SCREEN_HINT))
        # No accepted version on record at all: the screen is the game's start
        # screen for as long as that is so, with or without the front lobby,
        # and never the menu's steps.
        for installed in (True, False):
            for waited in (None, 1.0, window.FRONT_LATE_S * 4):
                owed = screen(front_installed=installed, start_screen=True, menu_ready_s=waited)
                self.assertEqual((owed.phase, owed.busy, owed.steps), ("start_screen", True, ()))
                self.assertIn("press Continue there", owed.body)
        self.assertEqual(screen(front_installed=True, start_screen=True, front="opened").phase,
                         "setup", "the game is past it, whatever the file says")
        late = screen(front_installed=True, menu_ready_s=window.FRONT_LATE_S)
        self.assertEqual((late.phase, late.steps), ("lobby", by_hand),
                         "a game that never said it opened the page: the by-hand steps")
        self.assertTrue(late.body.startswith(window.START_SCREEN_HINT),
                        "and the start screen is the first thing to look for")
        self.assertEqual(screen().body, "In Civilization VI:", "without the front lobby: as before")
        declined = screen(front_installed=True, front="declined", menu_ready_s=1.0)
        self.assertEqual((declined.phase, declined.steps), ("lobby", by_hand))
        opened = screen(front_installed=True, front="opened", menu_ready_s=1.0)
        self.assertEqual((opened.phase, len(opened.steps)), ("setup", 2))
        self.assertIn("Hot Seat setup page", opened.body)
        seated = screen(front_installed=True, front="opened", front_seated=5, menu_ready_s=30.0)
        self.assertEqual((seated.phase, seated.steps[-1]), ("setup", window.FRONT_START))
        unseated = screen(front_installed=True, front="opened", front_seated=0, menu_ready_s=30.0)
        self.assertEqual((unseated.phase, unseated.steps), ("setup", by_hand[1:]))

    def test_the_games_own_words_say_what_the_front_lobby_did(self):
        """Held to the Lua that writes them."""
        lua = (Path(window.__file__).resolve().parent / "civ6_control" / "mod"
               / "CivvisFrontLobby.lua").read_text(encoding="utf-8")
        for words in ('"CIVVIS_FRONT_LOBBY "', '"loaded ok="', '"first show', '"page ok="',
                      '"seats ok="', '"seated="'):
            self.assertIn(words, lua)
        self.assertIn(window.FRONT_MARK + " ", lua)
        self.assertIn("Automation.Log(line", lua, "this build writes no Lua.log")
        self.assertIn('" armed=" .. tostring(cfg.ArmedAt)', lua)
        read = window.front_lobby
        loaded = "CIVVIS_FRONT_LOBBY loaded ok=true fresh=true armed=1000 nil"
        self.assertEqual(read(["Shell: something else", loaded]), (None, None))
        self.assertEqual(read([loaded, "MainMenu: CIVVIS_FRONT_LOBBY page ok=true nil"]),
                         ("opened", None))
        self.assertEqual(read(["MainMenu: CIVVIS_FRONT_LOBBY seats ok=true seated=5 rows 1:3"],
                              ("opened", None)), ("opened", 5))
        self.assertEqual(read(["MainMenu: CIVVIS_FRONT_LOBBY seats ok=false engine said no"],
                              ("opened", None)), ("opened", 0))
        self.assertEqual(read(["MainMenu: CIVVIS_FRONT_LOBBY seats ok=true not a hot seat game"],
                              ("opened", None)), ("opened", 0))
        for refusal in ("loaded ok=false fresh=true this MainMenu.lua has no OnShow or OnHotSeat",
                        "first show: not a launch CIVVIS started, left alone",
                        "page ok=false no host game page"):
            self.assertEqual(read([loaded, "MainMenu: CIVVIS_FRONT_LOBBY " + refusal])[0],
                             "declined", refusal)
        self.assertEqual(read([loaded], ("opened", 5)), (None, None),
                         "the game came back to its menu: a new front end has said nothing yet")
        self.assertEqual(read(["CIVVIS_FRONT_LOBBY ."], ("opened", 5)), ("opened", 5),
                         "the record that only releases the one before it says nothing")

    def test_only_this_installs_lines_count(self):
        """Automation.log can still be the last session's when the window looks."""
        own = window.own_front_lines
        old = ["CIVVIS_FRONT_LOBBY loaded ok=true fresh=true armed=900 nil",
               "CIVVIS_FRONT_LOBBY page ok=true nil",
               'CIVVISJSON {"kind":"state"}',
               "CIVVIS_FRONT_LOBBY seats ok=true seated=5 rows 1:3"]
        new = ["CIVVIS_FRONT_LOBBY loaded ok=true fresh=true armed=1000 nil",
               "CIVVIS_FRONT_LOBBY page ok=true nil"]
        self.assertEqual(own(old, 1000), ([], False), "another install's lines are not ours")
        self.assertEqual(own(old + new, 1000), (new, True))
        self.assertEqual(own(new[1:], 1000, True), (new[1:], True), "carried across reads")
        self.assertEqual(own(new[1:], 1000, False), ([], False), "nothing before our loaded line")
        self.assertEqual(own(["CIVVIS_FRONT_LOBBY loaded ok=true fresh=true armed=10001 nil"], 1000),
                         ([], False), "a longer number is another install")
        self.assertEqual(own(old, None)[0], [old[0], old[1], old[3]],
                         "an install that cannot be read: every front lobby line counts")

    def test_a_game_that_is_starting_late_says_how_to_start_it_by_hand(self):
        snapshot = window.Snapshot(install="x", harness_installed=True, child_running=True)
        soon = window.Want(playing=True, started=True, launched_at=0.0, now=5.0)
        late = window.Want(playing=True, started=True, launched_at=0.0,
                           now=window.LAUNCH_LATE_S + 1)
        self.assertEqual(window.derive(snapshot, soon).phase, "launching")
        view = window.derive(snapshot, late)
        self.assertEqual((view.phase, view.primary), ("closed", ("Start Civilization VI", "launch")))


class HarnessWordsTest(unittest.TestCase):
    """What the window tells the harness and reads from it is the harness's own."""

    def test_the_flag_and_the_folder_are_the_harness_own(self):
        self.assertEqual(window.MANUAL_LOBBY, hotseat.SCREEN_FREE_FLAG)
        with mock.patch.dict(os.environ, {"CIVVIS_HOTSEAT_RUNS": ""}):
            self.assertEqual(window.runs_folder(), Path.home() / "civvis-civ6-runs" / "hotseat")
        self.assertIn('Path.home() / "civvis-civ6-runs" / "hotseat"', HARNESS_SOURCE)
        self.assertEqual(window.STEAM_URL, f"steam://rungameid/{launcher.STEAM_APP_ID}")

    def test_every_option_becomes_flags_the_harness_takes(self):
        for opponents, _label, agents in window.OPPONENTS:
            for wait, _ in window.WAITS:
                for sound, _ in window.SOUNDS:
                    for fast in (False, True):
                        flags = window.Options(opponents, wait, sound, fast).flags()
                        named = [flag for flag in flags if flag.startswith("--")]
                        self.assertLessEqual(set(named), HARNESS_FLAGS, flags)
                        # Your own map is the harness's default; only the
                        # dark cover is asked for by name.
                        self.assertNotIn("--see-through", flags)
                        self.assertEqual("--no-see-through" in flags, wait == "cover")
                        self.assertEqual("--fast-animations" in flags, fast)
                        if sound != hotseat.COVER_SOUND:
                            self.assertEqual(flags[flags.index("--cover-sound") + 1], sound)
                        else:
                            self.assertNotIn("--cover-sound", flags)
            if agents:
                listed = agents.split(",")
                self.assertLessEqual(set(listed), set(hotseat.AGENT_LANES) | {hotseat.STRONGEST})
                self.assertEqual(len(listed), len(hotseat.MANUAL_SEATS),
                                 "one agent for each seat the install can play")
        self.assertEqual(tuple(key for key, _ in window.SOUNDS), hotseat_options.COVER_SOUNDS)
        self.assertEqual(window.Options().sound, hotseat.COVER_SOUND)
        # Owner 2026-12-03: by default the player keeps their own map during
        # the other seats' turns.
        self.assertEqual(window.Options().wait, "map")
        command = window.harness_command(window.Options(), "tag-1")
        self.assertEqual(command[-9:], [hotseat.SCREEN_FREE_FLAG, "--tag", "tag-1", "--no-notify",
                                        window.FRONT_LOBBY, window.QUICK_GAME,
                                        "--fast-turns", "--fast-animations",
                                        window.STANDARD_MODS_FLAG])

    def test_a_single_player_game_is_its_own_program_with_no_hot_seat_options(self):
        import civ6_solo  # noqa: PLC0415
        import civvis_hotseat_app  # noqa: PLC0415

        options = window.Options(setup=window.SINGLE_SETUP, bbs=True, sound="silent")
        self.assertEqual(options.flags(), [])
        command = window.harness_command(options, "tag-1")
        self.assertEqual(command[-3:], [civvis_hotseat_app.SINGLE_PLAYER_COMMAND, "--tag", "tag-1"])
        self.assertEqual(window.SINGLE_STATUS, civ6_solo.STATUS)

    def test_a_quick_game_is_the_first_choice_and_one_more_flag(self):
        """The player who presses Play and nothing else gets a game: the
        harness is asked for the quick game unless they chose to set it up."""
        self.assertEqual(window.Options().setup, "quick")
        self.assertEqual(window.Options().flags()[:2], [window.FRONT_LOBBY, window.QUICK_GAME])
        mine = window.Options(setup="mine").flags()
        self.assertEqual(mine[0], window.FRONT_LOBBY)
        self.assertNotIn(window.QUICK_GAME, mine)
        self.assertIn(window.QUICK_GAME, HARNESS_FLAGS)
        self.assertEqual([key for key, _ in window.SETUPS], ["quick", "crowded", "single", "mine", "resume"])
        labels = dict(window.SETUPS)
        self.assertIn("starts by itself", labels["quick"])
        self.assertEqual(labels["crowded"], "Crowded 7/4P Pangaea")
        for word in ("map", "leader", "Civ VI"):
            self.assertIn(word, labels["mine"], "the other line reads as the way to choose")
        self.assertIn("saved", labels["resume"].lower())
        for word in ("single-player game", "random leader", "no AI cheats or difficulty bonuses"):
            self.assertIn(word, window.QUICK_NOTE, "the game a quick game is, said before Play")
        # The table's words are the harness's, which the window spells out so
        # it can start without importing the harness.
        self.assertIn(hotseat_options.QUICK_TABLE_WORDS, window.QUICK_NOTE)
        with tempfile.TemporaryDirectory() as temporary:
            saved = Path(temporary) / "options.json"
            window.Options(setup="mine").save(saved)
            self.assertEqual(window.Options.load(saved).setup, "mine")
            saved.write_text(json.dumps({"setup": "whatever", "wait": "map"}))
            loaded = window.Options.load(saved)
            self.assertEqual((loaded.setup, loaded.wait), ("quick", "map"),
                             "choices saved before the quick game existed keep it on")

    def test_the_initial_screen_exposes_civ_vis_five_top_selections(self):
        """Leader/Civ, Difficulty, Game Speed, Map Type, and Map Size: aligned
        with the harness, persisted in Options, and sent only when non-default."""
        self.assertEqual([k for k, _ in window.DIFFICULTIES], list(hotseat.play.LADDER))
        self.assertEqual({k for k, _ in window.GAME_SPEEDS}, set(hotseat.SPEED_TURNS))
        self.assertEqual(dict(window.MAP_SIZE_PLAYERS), dict(hotseat.MAP_SIZE_PLAYERS))
        self.assertEqual(window.QUICK_DEFAULTS["difficulty"], hotseat.QUICK_TABLE["Difficulty"])
        self.assertEqual(window.QUICK_DEFAULTS["speed"], hotseat.QUICK_TABLE["GameSpeed"])
        self.assertEqual(window.QUICK_DEFAULTS["map_script"], hotseat.QUICK_TABLE["Map"])
        self.assertEqual(window.QUICK_DEFAULTS["map_size"], hotseat.QUICK_TABLE["MapSize"])
        self.assertEqual(window.quick_note(window.Options()), window.QUICK_NOTE)

        leaders = window.load_leaders()
        self.assertEqual(leaders[0], (window.RANDOM_LEADER, "Random Leader"))
        self.assertGreater(len(leaders), 50)
        self.assertIn("LEADER_TRAJAN", dict(leaders))
        with tempfile.TemporaryDirectory() as temporary:
            self.assertEqual(window.load_leaders(Path(temporary) / "missing.json"),
                             [(window.RANDOM_LEADER, "Random Leader")])

        custom = window.Options(leader="LEADER_TRAJAN", difficulty="DIFFICULTY_PRINCE",
                                speed="GAMESPEED_STANDARD", map_script="Pangaea.lua",
                                map_size="MAPSIZE_LARGE")
        flags = custom.flags()
        for flag, value in (("--quick-leader", "LEADER_TRAJAN"),
                            ("--quick-difficulty", "DIFFICULTY_PRINCE"),
                            ("--quick-speed", "GAMESPEED_STANDARD"),
                            ("--quick-map", "Pangaea.lua"),
                            ("--quick-map-size", "MAPSIZE_LARGE")):
            self.assertEqual(flags[flags.index(flag) + 1], value, flag)
        argv = [hotseat.SCREEN_FREE_FLAG, "--tag", "t", *flags]
        with mock.patch.object(hotseat, "run_manual", side_effect=lambda a: a), \
                mock.patch.object(hotseat.screen_free, "engaged", return_value=True), \
                mock.patch.object(hotseat, "read_current", return_value=None):
            args = hotseat.main(argv)
        self.assertNotIsInstance(args, int, "the harness accepted all five quick flags")
        self.assertEqual((args.quick_leader, args.quick_difficulty, args.quick_speed,
                          args.quick_map, args.quick_map_size),
                         ("LEADER_TRAJAN", "DIFFICULTY_PRINCE", "GAMESPEED_STANDARD",
                          "Pangaea.lua", "MAPSIZE_LARGE"))

        mine_flags = window.Options(setup="mine", leader="LEADER_TRAJAN",
                                    speed="GAMESPEED_MARATHON").flags()
        self.assertFalse([f for f in mine_flags if f.startswith("--quick-")],
                         "choosing Civ VI's own setup sends no quick overrides")

        note = window.quick_note(custom, dict(leaders))
        for word in ("10 players", "Large Pangaea", "Standard speed", "Prince",
                     "Trajan", "no AI cheats or difficulty bonuses", "up to 5 opponent rows"):
            self.assertIn(word, note)
        emperor = window.quick_note(window.Options(difficulty="DIFFICULTY_EMPEROR"))
        self.assertIn("no AI cheats or difficulty bonuses", emperor)
        small_small = window.quick_note(window.Options(
            map_size="MAPSIZE_SMALL", map_script="Small_Continents.lua"))
        self.assertNotIn("Small Small", small_small)
        self.assertIn("Small Continents map", small_small)

        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / "player-app.json"
            custom.save(path)
            self.assertEqual(window.Options.load(path), custom)
            path.write_text(json.dumps({"leader": "bad leader!", "difficulty": "BOGUS",
                                        "speed": "GAMESPEED_QUICK", "map_script": "bad",
                                        "map_size": "MAPSIZE_TINY"}))
            loaded = window.Options.load(path)
            self.assertEqual((loaded.leader, loaded.difficulty, loaded.speed,
                              loaded.map_script, loaded.map_size),
                             (window.RANDOM_LEADER, window.QUICK_DEFAULTS["difficulty"],
                              "GAMESPEED_QUICK", window.QUICK_DEFAULTS["map_script"],
                              "MAPSIZE_TINY"))

    def test_crowded_7_4p_pangaea_defaults_flags_and_customization(self):
        """Crowded 7/4P Pangaea plays 7 players on 4P Tiny Pangaea, defaulting
        to human (Prince), top 3 CIVVIS agents (fair, no cheats), 2 Firaxis
        Deity AIs, and 1 no-cheat Prince AI."""
        published = window.published_ratings(window.PUBLISHED_ELO)
        expected_top3 = sorted(
            window.AGENTS, key=lambda agent: (-published.get(agent, float("-inf")), agent)
        )[:3]
        self.assertEqual(window.top_civvis_agents(3), expected_top3)
        self.assertEqual(
            window.top_civvis_agents(3, {"moonshot": 1900.0, "siege": 1800.0, "swing": 1700.0}),
            ["moonshot", "siege", "swing"],
        )
        self.assertEqual(window.top_civvis_agents(3, {}), list(window.DEFAULT_TOP_AGENTS[:3]))

        default_plan = window.default_crowded_seats()
        self.assertEqual(
            default_plan,
            [*expected_top3, window.FIRAXIS_DEITY, window.FIRAXIS_DEITY, window.FIRAXIS_PRINCE],
        )

        # Even if stale quick-game / opponents choices sit in Options, Crowded
        # 7/4P Pangaea sends its exact 7-player Tiny Pangaea setup and lineup.
        crowded = window.Options(
            opponents="mix", setup=window.CROWDED_SETUP,
            difficulty="DIFFICULTY_DEITY", map_script="Continents.lua",
            map_size="MAPSIZE_SMALL",
        )
        flags = crowded.flags()
        self.assertEqual(flags[:2], [window.FRONT_LOBBY, window.QUICK_GAME])
        for flag, value in (
            ("--quick-difficulty", "DIFFICULTY_PRINCE"),
            ("--quick-map", "Pangaea.lua"),
            ("--quick-map-size", "MAPSIZE_TINY"),
            ("--quick-players", "7"),
            ("--quick-seat-difficulties", "4=DIFFICULTY_DEITY,5=DIFFICULTY_DEITY,6=DIFFICULTY_PRINCE"),
            ("--agents", ",".join([*expected_top3, "jack", "jack"])),
            ("--front-seats", "1,2,3"),
        ):
            self.assertEqual(flags[flags.index(flag) + 1], value, flag)
        self.assertNotIn("--quick-leader", flags)
        self.assertNotIn("--quick-speed", flags)

        # Every emitted flag parses cleanly in the real harness and yields the
        # expected FrontLobbyTable, FrontLobbySeats, and zero AI cheats.
        argv = [hotseat.SCREEN_FREE_FLAG, "--tag", "t", *flags]
        with mock.patch.object(hotseat, "run_manual", side_effect=lambda a: a), \
                mock.patch.object(hotseat.screen_free, "engaged", return_value=True), \
                mock.patch.object(hotseat, "read_current", return_value=None):
            args = hotseat.main(argv)
        self.assertNotIsInstance(args, int, "the harness accepted all Crowded 7/4P Pangaea flags")
        cfg = hotseat.manual_lobby_config(args, Path("/r"), Path("/r/o"))
        self.assertEqual(cfg["FrontLobbySeats"], [1, 2, 3])
        self.assertEqual(cfg["FrontLobbyTable"]["Map"], "Pangaea.lua")
        self.assertEqual(cfg["FrontLobbyTable"]["MapSize"], "MAPSIZE_TINY")
        self.assertEqual(cfg["FrontLobbyTable"]["Players"], 7)
        self.assertEqual(cfg["FrontLobbyTable"]["Difficulty"], "DIFFICULTY_PRINCE")
        self.assertEqual(cfg["FrontLobbyTable"]["SeatDifficulties"], {
            "4": "DIFFICULTY_DEITY",
            "5": "DIFFICULTY_DEITY",
            "6": "DIFFICULTY_PRINCE",
        })
        self.assertNotIn("HotseatAgentCheatLevels", cfg)
        self.assertEqual(hotseat.manual_seat_agents(args, [1, 2, 3]),
                         {1: expected_top3[0], 2: expected_top3[1], 3: expected_top3[2]})

        # Note describes the 7-player Tiny Pangaea default lineup accurately.
        note = window.crowded_note(crowded)
        for phrase in (
            "7 players", "Tiny (4P) Pangaea", "Online speed", "random leader",
            "you (Prince)", "3 CIVVIS agents", "no AI cheats",
            "2 Firaxis Deity AIs", "1 no-cheat Prince AI",
        ):
            self.assertIn(phrase, note)
        for agent in expected_top3:
            self.assertIn(window.AGENTS[agent][0], note)

        # Custom leader, speed, BBS, and customized crowded lineup.
        leaders = dict(window.load_leaders())
        custom_crowded = window.Options(
            setup=window.CROWDED_SETUP, leader="LEADER_GILGAMESH",
            speed="GAMESPEED_STANDARD", bbs=True,
            crowded_seats=["holy", "tourist", "siege", "moonshot",
                           window.FIRAXIS_PRINCE, window.FIRAXIS_DEITY],
        )
        custom_flags = custom_crowded.flags()
        self.assertEqual(custom_flags[custom_flags.index("--quick-leader") + 1], "LEADER_GILGAMESH")
        self.assertEqual(custom_flags[custom_flags.index("--quick-speed") + 1], "GAMESPEED_STANDARD")
        self.assertEqual(custom_flags[custom_flags.index("--front-seats") + 1], "1,2,3,4")
        self.assertEqual(custom_flags[custom_flags.index("--agents") + 1],
                         "holy,tourist,siege,moonshot,jack")
        self.assertEqual(custom_flags[custom_flags.index("--quick-seat-difficulties") + 1],
                         "5=DIFFICULTY_PRINCE,6=DIFFICULTY_DEITY")
        self.assertIn(window.BBS_FLAG, custom_flags)
        custom_note = window.crowded_note(custom_crowded, leaders)
        for phrase in ("Gilgamesh", "Standard speed", "4 CIVVIS agents",
                       "1 Firaxis Deity AI", "1 no-cheat Prince AI",
                       "Better Balanced Starts"):
            self.assertIn(phrase, custom_note)

        # Persistence round-trips valid crowded_seats and drops invalid ones.
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / "player-app.json"
            custom_crowded.save(path)
            self.assertEqual(window.Options.load(path), custom_crowded)
            for bad in (
                ["holy"] * 5,  # wrong length
                ["holy", "tourist", "jack", "siege", "moonshot", "swing"],  # seat 6 cannot be CIVVIS
                [window.FIRAXIS_DEITY] * 5 + [window.FIRAXIS_PRINCE],  # 0 CIVVIS seats
                ["holy", "nobody", "jack", window.FIRAXIS_DEITY,
                 window.FIRAXIS_DEITY, window.FIRAXIS_PRINCE],  # unknown agent
                "not-a-list",
            ):
                path.write_text(json.dumps({"setup": window.CROWDED_SETUP, "crowded_seats": bad}))
                loaded = window.Options.load(path)
                self.assertEqual(loaded.setup, window.CROWDED_SETUP)
                self.assertIsNone(loaded.crowded_seats, bad)

    def test_standard_mods_and_bbs_options_align_with_player_mods_and_harness(self):
        from civ6_control import player_mods  # noqa: PLC0415

        self.assertEqual(window.STANDARD_MOD_NAMES, player_mods.STANDARD_UI_NAMES)
        self.assertEqual(window.BBS_MOD_NAME, player_mods.BBS_NAME)
        self.assertTrue(window.Options().standard_mods)
        self.assertFalse(window.Options().bbs)
        self.assertIn(window.STANDARD_MODS_FLAG, window.Options().flags())
        self.assertNotIn(window.BBS_FLAG, window.Options().flags())
        self.assertIn(window.STANDARD_MODS_FLAG, window.Options(setup="mine").flags())
        self.assertIn(window.BBS_FLAG, window.Options(setup="mine", bbs=True).flags())
        self.assertNotIn(window.STANDARD_MODS_FLAG, window.Options(standard_mods=False).flags())

        bbs_flags = window.Options(standard_mods=True, bbs=True).flags()
        argv = [hotseat.SCREEN_FREE_FLAG, "--tag", "t", *bbs_flags]
        with mock.patch.object(hotseat, "run_manual", side_effect=lambda a: a), \
                mock.patch.object(hotseat.screen_free, "engaged", return_value=True), \
                mock.patch.object(hotseat, "read_current", return_value=None):
            args = hotseat.main(argv)
        self.assertNotIsInstance(args, int)
        self.assertTrue(args.standard_mods)
        self.assertTrue(args.bbs)

        self.assertIn("Better Balanced Starts", window.quick_note(window.Options(bbs=True)))
        self.assertIn("vanilla", window.mods_status_text(False, False).lower())
        self.assertIn("Quick Deals", window.mods_status_text(True, False))
        self.assertIn("Better Balanced Starts", window.mods_status_text(False, True))
        all_ready = {name: "cached" for name in player_mods.REGISTRY}
        self.assertIn("All 7 ready locally", window.mods_status_text(True, False, all_ready))
        self.assertIn("All 8 ready locally", window.mods_status_text(True, True, all_ready))
        partial = {**all_ready, "quick-deals": "missing", "bbs": "missing"}
        self.assertIn("6/7 ready; Steam fetches 1 on Play",
                      window.mods_status_text(True, False, partial))
        self.assertIn("Steam fetches it on Play", window.mods_status_text(False, True, partial))

        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / "player-app.json"
            chosen = window.Options(standard_mods=False, bbs=True)
            chosen.save(path)
            loaded = window.Options.load(path)
            self.assertEqual((loaded.standard_mods, loaded.bbs), (False, True))
            path.write_text(json.dumps({"standard_mods": "yes", "bbs": 1}))
            fallback = window.Options.load(path)
            self.assertEqual((fallback.standard_mods, fallback.bbs), (True, False))

        # Steam-closed hint when companion mods are missing
        self.assertIn("start Steam to fetch 1 on Play",
                      window.mods_status_text(True, False, partial, steam_running=False))
        self.assertIn("Start Steam to fetch it on Play",
                      window.mods_status_text(False, True, partial, steam_running=False))
        self.assertIn("All 7 ready locally",
                      window.mods_status_text(True, False, all_ready, steam_running=False))

    def test_poll_interval_and_bundle_info_line(self):
        for phase in ("checking", "quit_civ", "installing", "launching",
                      "opening", "quick", "stopping", "starting"):
            self.assertEqual(window.poll_interval(phase), window.FAST_POLL_S, phase)
        for phase in ("ready", "stopped", "your_turn", "civvis_turn", "failed", None):
            self.assertEqual(window.poll_interval(phase), window.POLL_S, phase)
        self.assertLess(window.FAST_POLL_S, window.POLL_S)

        with tempfile.TemporaryDirectory() as temporary:
            missing = Path(temporary) / "bundle.json"
            self.assertEqual(window.bundle_info_line(missing), "CIVVIS checkout (dev)")
            missing.write_text(json.dumps({
                "built_utc": "2026-12-14T11:20:00Z",
                "revision": "124e28e45f99999",
                "platform": "macos-arm64",
            }), encoding="utf-8")
            self.assertEqual(window.bundle_info_line(missing),
                             "CIVVIS bundle (2026-12-14, rev 124e28e4, macos-arm64)")
            missing.write_text("{not-json", encoding="utf-8")
            self.assertEqual(window.bundle_info_line(missing), "CIVVIS bundle")

    def test_a_quick_game_shows_no_steps_until_the_game_leaves_one(self):
        game = dict(install="x", civ_running=True, menu_ready=True, mod_installed=True,
                    child_running=True, harness_installed=True, front_installed=True,
                    quick_installed=True, menu_ready_s=20.0)
        want = window.Want(playing=True, started=True, launched_at=0.0, now=10.0)

        def screen(**front):
            return window.derive(window.Snapshot(**{**game, **front}), want)
        self.assertEqual(screen().phase, "opening", "until the page opens, as before")
        for said in (None, "confirmed", "started"):
            going = screen(front="opened", quick=said, front_opened_s=3.0)
            self.assertEqual((going.phase, going.busy, going.steps), ("quick", True, ()), said)
            self.assertIn("Nothing to press", going.body)
        self.assertEqual(screen(front="opened", front_seated=5, quick="confirmed",
                                front_opened_s=6.0).phase, "quick", "rows seated, start to come")
        plain = screen(front="opened", quick_installed=False, front_opened_s=3.0)
        self.assertEqual((plain.phase, len(plain.steps)), ("setup", 2),
                         "an install without the quick game: the two steps at once")
        confirm = screen(front="opened", quick="confirm_yours", front_opened_s=3.0)
        self.assertEqual((confirm.phase, len(confirm.steps)), ("setup", 2),
                         "Confirm Settings was left to the player: both steps")
        start = screen(front="opened", front_seated=5, quick="start_yours", front_opened_s=9.0)
        self.assertEqual((start.phase, start.steps), ("setup", (window.FRONT_START,)),
                         "only Start Game was left")
        unseated = screen(front="opened", front_seated=0, quick="start_yours", front_opened_s=9.0)
        self.assertEqual(unseated.steps, window.LOBBY_STEPS[1:],
                         "no row seated: the by-hand rows and Start Game")
        silent = screen(front="opened", front_opened_s=window.QUICK_LATE_S)
        self.assertEqual((silent.phase, len(silent.steps)), ("setup", 2),
                         "a game that said nothing more: the steps come back")
        self.assertEqual(screen(front="declined").phase, "lobby")

    def test_the_games_own_words_say_what_the_quick_game_did(self):
        """Held to the Lua that writes them."""
        hook = (HERE / "civ6_control" / "mod" / "CivvisFrontLobby.lua").read_text(encoding="utf-8")
        for words in ('" declined: "', '" ok=" .. tostring(done)', 'presser("confirm"',
                      'presser("start"', '"start declined: not every CIVVIS row',
                      '" role=" .. role'):
            self.assertIn(words, hook)
        read = window.quick_game
        mark = "CIVVIS_FRONT_LOBBY "
        self.assertEqual(read([mark + "confirm ok=true nil"]), "confirmed")
        self.assertEqual(read([mark + "start ok=true nil"], "confirmed"), "started")
        for said in ("confirm declined: the button is not available", "confirm ok=false no session"):
            self.assertEqual(read([mark + said]), "confirm_yours", said)
        for said in ("start declined: not every CIVVIS row could be seated",
                     "start declined: the button is not available", "start ok=false x"):
            self.assertEqual(read([mark + said], "confirmed"), "start_yours", said)
        self.assertEqual(read([mark + "loaded ok=false fresh=true armed=1 no handler role=setup quick"]),
                         "confirm_yours", "a copy that could not hook its script")
        self.assertEqual(read([mark + "loaded ok=true fresh=true armed=1 nil role=room quick"],
                              "confirmed"), "confirmed", "the other copies loading change nothing")
        self.assertIsNone(read([mark + "loaded ok=true fresh=true armed=1 nil quick"], "started"),
                          "a front end that has just loaded has done nothing yet")
        self.assertEqual(read(["unrelated", mark + "."], "confirmed"), "confirmed")
        # The menu's own state is not disturbed by the two other copies' lines.
        front = window.front_lobby
        self.assertEqual(front([mark + "loaded ok=true fresh=true armed=1 nil role=setup quick",
                                mark + "loaded ok=false fresh=true armed=1 x role=room quick"],
                               ("opened", None)), ("opened", None))

    def test_a_check_game_can_hand_the_harness_more_options(self):
        self.assertEqual(window.extra_flags({}), [])
        self.assertEqual(window.extra_flags({window.EXTRA_FLAGS_ENV: "--auto-human gated --turns 8"}),
                         ["--auto-human", "gated", "--turns", "8"])
        for flag in ("--auto-human", "--turns"):
            self.assertIn(flag, HARNESS_FLAGS)

    def test_a_check_game_can_have_the_screens_written_down(self):
        with tempfile.TemporaryDirectory() as temporary:
            target = Path(temporary) / "trace.jsonl"
            view = window.derive(window.Snapshot(install="x"), window.Want())
            window.trace(view, {})
            self.assertFalse(target.exists())
            window.trace(view, {window.TRACE_ENV: str(target)})
            window.trace(view, {window.TRACE_ENV: str(target)})
            lines = [json.loads(line) for line in target.read_text().splitlines()]
            self.assertEqual([(line["phase"], line["title"]) for line in lines],
                             [("ready", view.title)] * 2)

    def test_from_a_checkout_the_harness_is_the_one_program(self):
        self.assertEqual(window.harness_program(), [sys.executable, str(HERE / "civvis_hotseat_app.py")])

    def test_frozen_on_windows_the_harness_is_the_console_program_beside_the_window(self):
        with tempfile.TemporaryDirectory() as temporary:
            program = str(Path(temporary) / "CIVVIS.exe")
            console = str(Path(temporary) / window.CONSOLE_PROGRAM)
            self.assertEqual(window.harness_program(True, True, program), [program],
                             "no console program beside it: itself")
            Path(console).write_text("")
            self.assertEqual(window.harness_program(True, True, program), [console])
            self.assertEqual(window.harness_program(True, False, program), [program])
        self.assertEqual(window.CONSOLE_PROGRAM, package_hotseat.NAME + ".exe")
        self.assertTrue(hotseat.is_harness_command(f'"C:\\x\\{window.CONSOLE_PROGRAM}" --manual-lobby'))

    def test_the_harness_verdicts_on_a_wrong_game_are_recognised(self):
        self.assertEqual(window.game_verdict(hotseat.modding_verdict({"mode": "SINGLEPLAYER"})),
                         "not_hotseat")
        self.assertEqual(window.game_verdict(
            hotseat.modding_verdict({"mode": "HOTSEAT", "civvis": False})), "not_loaded")
        self.assertIsNone(hotseat.modding_verdict({"mode": "HOTSEAT", "civvis": True}))
        self.assertIsNone(window.game_verdict("[10:00:00] CIVVIS plays row 2 and row 3."))

    def test_failures_are_told_apart_by_what_the_harness_said(self):
        self.assertEqual(window.failure_kind("PermissionError: [Errno 1] Operation not permitted: "
                                             "'/x/Civ6.app/Contents/Assets/DLC/CivvisControl'"),
                         "permission")
        self.assertEqual(window.failure_kind("PermissionError: [WinError 5] Access is denied"),
                         "permission")
        self.assertEqual(window.failure_kind("[10:00:00] another run holds Civ VI: ladder"), "busy")
        self.assertIn("another run holds Civ VI", HARNESS_SOURCE)
        self.assertEqual(window.failure_kind("no civvis_orders binary found; pass --orders-bin"),
                         "broken")
        self.assertIn("no civvis_orders binary found", HARNESS_SOURCE)
        self.assertEqual(window.failure_kind("ValueError: x"), "other")
        self.assertEqual(window.failure_kind("another civvis is already active"), "busy")
        self.assertEqual(window.failure_kind("exited with exit code 6"), "busy")
        self.assertEqual(window.last_line("a\n\n  ValueError: x \n"), "ValueError: x")
        self.assertEqual(
            window.last_line("RuntimeError: bad orders db\n[10:01:02] done (failed); record in /tmp/x\n"),
            "RuntimeError: bad orders db",
        )

    def test_how_a_play_ended_is_said_from_the_harness_reason(self):
        for reason in ("Civ VI closed", "another game", "stopped (signal 15)", "finished"):
            self.assertIn(f'"{reason.split(" (")[0]}', HARNESS_SOURCE, reason)
        self.assertIn("was closed", window.ended_text("Civ VI closed", False, False))
        self.assertIn("different game", window.ended_text("another game", True, True))
        stopped = window.ended_text("stopped (signal 15)", True, True)
        self.assertIn("a person's again", stopped)
        self.assertIn("does nothing by itself", stopped)
        self.assertNotIn("mod stays", window.ended_text("stopped (signal 15)", False, False))


class StopOtherTest(unittest.TestCase):
    def test_a_harness_from_a_closed_window_is_stopped_with_the_harness_own_stop(self):
        """With nothing running the command says so, from a scratch runs folder."""
        with tempfile.TemporaryDirectory() as temporary, \
                mock.patch.dict(os.environ, {"CIVVIS_HOTSEAT_RUNS": temporary}):
            self.assertEqual(window.stop_other(), "no hotseat harness is running")
        self.assertIn('print("no hotseat harness is running")', HARNESS_SOURCE)
        view = window.derive(window.Snapshot(install="x", other_harness="hotseat-9"), window.Want())
        self.assertEqual(view.secondary, ("Stop that CIVVIS", "stop_other"))


class FooterLinkTest(unittest.TestCase):
    def test_the_site_opens_in_the_players_own_browser_only_when_asked(self):
        app = window.App.__new__(window.App)  # no Tk: the action alone
        with mock.patch.object(window, "open_url") as opened:
            app.act("site")
        opened.assert_called_once_with("https://civvis.ai/")


class FitTest(unittest.TestCase):
    class Root:
        """A Tk root's sizes: what it asks for, and what it has."""

        def __init__(self, asks: int) -> None:
            self.asks, self.size = asks, [window.WIDTH, window.HEIGHT]

        update_idletasks = staticmethod(lambda: None)
        winfo_screenheight = staticmethod(lambda: 1200)

        def winfo_reqheight(self): return self.asks
        def winfo_width(self): return self.size[0]
        def winfo_height(self): return self.size[1]
        def geometry(self, text): self.size = [int(n) for n in text.split("x")]

    def setUp(self) -> None:
        self.app = window.App.__new__(window.App)
        self.app.root = self.Root(700)
        self.app.choices_view = self.app.choices = mock.Mock()
        self.app._fitted = (window.HEIGHT, window.HEIGHT)

    def test_the_window_follows_what_it_shows(self):
        for asks, height in ((700, 700), (900, 900), (100, window.HEIGHT), (5000, 1104)):
            self.app.root.asks = asks
            self.app.fit()
            self.assertEqual(self.app.root.size, [window.WIDTH, height])

    def test_a_height_the_player_chose_is_kept(self):
        self.app.fit()
        self.app.root.size = [912, 500]  # tiled in a quarter of the screen
        for asks in (900, 650):
            self.app.root.asks = asks
            self.app.fit()
            self.assertEqual(self.app.root.size, [912, 500])
        self.assertLessEqual(window.MIN_HEIGHT, 500)

    def test_a_resize_not_carried_out_yet_is_not_the_players(self):
        self.app.fit()
        self.app.root.size[1] = window.HEIGHT  # still the height it came from
        self.app.root.asks = 800
        self.app.fit()
        self.assertEqual(self.app.root.size[1], 800)


class SeatPickerTest(unittest.TestCase):
    """Each of the five rows after the player's: an agent, or Civ VI's own AI."""

    def test_the_window_knows_the_harness_roster(self):
        self.assertEqual({k: handle for k, (handle, _) in window.AGENTS.items()},
                         hotseat.AGENT_HANDLES)
        self.assertEqual({k: lane for k, (_, lane) in window.AGENTS.items()}, hotseat.AGENT_LANES)
        self.assertEqual(window.SEATS, len(hotseat.MANUAL_SEATS))
        self.assertEqual(window.PUBLISHED_ELO, hotseat.PUBLISHED_ELO)
        self.assertLessEqual(set(hotseat.AGENT_LANES.values()), set(window.LANE_WORDS))
        self.assertIn((window.EACH, "Choose each seat", None), window.OPPONENTS)

    def test_the_smoke_opens_the_picker_on_a_screen_that_shows_the_choices(self):
        """`--smoke` (the bundle job's window check) fails when the picker's
        screen hides the choices: on 12-03 it took the first sample,
        "checking", and failed every bundle build."""
        found = [(snapshot, want) for name, snapshot, want in window.sample_screens()
                 if name == window.PICKER_SCREEN]
        self.assertEqual(len(found), 1)
        self.assertTrue(window.derive(*found[0]).options)
        self.assertFalse(window.derive(*window.sample_screens()[0][1:]).options,
                         "the first sample hides them, which is why it is not used")

    def test_the_ratings_are_found_in_the_bundle(self):
        """Frozen, the file is under the unpacked program (`sys._MEIPASS`), where
        tools/package_hotseat.py puts "data"; beside `tools/` it is not."""
        probe = ("import sys; sys.frozen = True; sys._MEIPASS = '/bundle'; "
                 f"sys.path.insert(0, {str(HERE)!r}); import civvis_play_app as w; "
                 "print(w.PUBLISHED_ELO); print(w.LEADERS_DATA)")
        shown = subprocess.run([sys.executable, "-c", probe], capture_output=True, text=True,
                               check=True)
        self.assertEqual(shown.stdout.strip().splitlines(), [
            "/bundle/data/strategy_elo.json",
            "/bundle/data/civ6_leader_picker_labels.json",
        ])
        self.assertIn('Path(getattr(sys, "_MEIPASS", HERE)) if FROZEN else HERE.parent',
                      HARNESS_SOURCE, "and the harness's `--agents strongest` reads the same")

    def test_a_click_steps_by_rating_and_ends_on_civ_vi(self):
        lanes = {k: lane for k, (_, lane) in window.AGENTS.items()}
        handles = {k: handle for k, (handle, _) in window.AGENTS.items()}
        choices = window.seat_choices(lanes, handles, {"holy": 1559.4, "jack": 1153.3})
        self.assertEqual([key for key, _ in choices][:2], ["holy", "jack"])
        self.assertEqual(choices[0][1], "Lv 4 (Prince) CIVVIS LeapOfFaith · religion · Elo 1559")
        self.assertEqual(choices[-1], (window.FIRAXIS, "Firaxis, at the game's level"))
        self.assertEqual(sorted(window.FIRAXIS_CROWDED_LABELS.values()), ["Lv 4 (Prince) Firaxis", "Lv 8 (Deity) Firaxis"])
        self.assertEqual(len(choices), len(window.AGENTS) + 1)
        # The Single Player level is chosen in Civ VI, possibly separately
        # from the game difficulty.
        self.assertEqual(window.seat_text(choices[0][1], window.SINGLE_SETUP),
                         "CIVVIS LeapOfFaith · religion · Elo 1559, level set in Civ VI")
        for setup in [key for key, *_ in window.SETUPS if key != window.SINGLE_SETUP]:
            self.assertEqual(window.seat_text(choices[0][1], setup), choices[0][1])
        self.assertEqual(window.seat_text(choices[-1][1], window.SINGLE_SETUP), choices[-1][1])
        unrated = window.seat_choices(lanes, handles, {})
        self.assertEqual(unrated[0][1], "Lv 4 (Prince) CIVVIS ForwardSettle · expansion", "no rating, no number")
        published = window.published_ratings(window.PUBLISHED_ELO)
        self.assertLessEqual(set(window.AGENTS), set(published), "the roster is rated")

    def test_a_table_with_civ_vi_rows_is_flags_the_harness_takes(self):
        options = window.Options(window.EACH, seats=["holy", "siege", window.FIRAXIS, "jack",
                                                     "tourist"])
        flags = options.flags()
        self.assertEqual(flags[flags.index("--agents") + 1], "holy,siege,jack,jack,tourist")
        self.assertEqual(flags[flags.index("--front-seats") + 1], "1,2,4,5")
        argv = [hotseat.SCREEN_FREE_FLAG, "--tag", "t", *flags]
        with mock.patch.object(hotseat, "run_manual", side_effect=lambda a: a), \
                mock.patch.object(hotseat.screen_free, "engaged", return_value=True), \
                mock.patch.object(hotseat, "read_current", return_value=None):
            args = hotseat.main(argv)
        self.assertNotIsInstance(args, int, "the harness accepted it")
        self.assertEqual(args.front_seats, [1, 2, 4, 5])
        self.assertEqual(hotseat.manual_seat_agents(args, [1, 2, 4, 5]),
                         {1: "holy", 2: "siege", 4: "jack", 5: "tourist"})

    def test_every_seat_civvis_needs_no_front_seats(self):
        for opponents in (window.OPPONENTS[0][0], "mix", "strongest", window.EACH):
            flags = window.Options(opponents).flags()
            self.assertNotIn("--front-seats", flags, opponents)
        self.assertNotIn("--agents", window.Options(window.EACH).flags(), "jack everywhere")
        self.assertEqual(window.Options("mix", seats=["siege"] * 5).seat_plan(),
                         ["tally", "holy", "tourist", "moonshot", "siege"],
                         "a preset, not the picker, while a preset is chosen")

    def test_the_picked_seats_are_kept(self):
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / "player-app.json"
            chosen = window.Options(window.EACH, seats=["moonshot", window.FIRAXIS, "swing",
                                                        "jack", "holy"])
            chosen.save(path)
            self.assertEqual(window.Options.load(path), chosen)
            for bad in ([window.FIRAXIS] * 5, ["holy"] * 4, ["holy", "nobody", "jack", "jack",
                                                             "jack"], "holy"):
                path.write_text(json.dumps({"opponents": window.EACH, "seats": bad}))
                self.assertEqual(window.Options.load(path).seats, ["jack"] * 5, bad)


class OptionsFileTest(unittest.TestCase):
    def test_choices_are_kept_and_a_bad_file_is_the_defaults(self):
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / "deep" / "player-app.json"
            self.assertEqual(window.Options.load(path), window.Options())
            chosen = window.Options("mix", "map", "silent", False)
            chosen.save(path)
            self.assertEqual(window.Options.load(path), chosen)
            path.write_text(json.dumps({"opponents": "nobody", "wait": 3, "sound": "silent",
                                        "fast": "yes"}))
            self.assertEqual(window.Options.load(path), window.Options(sound="silent"))
            for junk in ("not json", "[1, 2]"):
                path.write_text(junk)
                self.assertEqual(window.Options.load(path), window.Options())


class RoutingTest(unittest.TestCase):
    def test_the_download_opened_bare_is_the_window_and_a_checkout_is_not(self):
        opens = app.opens_the_window
        self.assertTrue(opens(["app"], False))
        self.assertTrue(opens(["app", "--smoke"], True))
        self.assertTrue(opens([], True))
        self.assertTrue(opens(["-psn_0_12345"], True))
        self.assertFalse(opens([], False), "a bare start from a checkout stays the harness")
        for argv in (["--manual-lobby"], ["doctor"], ["selfcheck"], ["--status"],
                     ["civ6_brain.py", "--help"], ["-psn_0_1", "x"]):
            self.assertFalse(opens(argv, True), argv)

    def test_the_window_command_reaches_the_window(self):
        done = subprocess.run([sys.executable, str(HERE / "civvis_hotseat_app.py"), "app", "--help"],
                              capture_output=True, text=True, timeout=120)
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertIn("--smoke", done.stdout)


class ReaderTest(unittest.TestCase):
    def setUp(self):
        self.scratch = tempfile.TemporaryDirectory()
        self.root = Path(self.scratch.name)
        (self.root / "install").mkdir()
        (self.root / "user").mkdir()
        # A player who has started Civilization VI before: its start screen is
        # on record as accepted, in the game's own words.
        (self.root / "user" / "UserOptions.txt").write_text(
            "[Interface]\n;Last version the user accepted the copyright notice.\n"
            "CopyrightAccept 1.0.12.54 (951533)\n")
        self.patch = mock.patch.dict(os.environ, {"CIV6_INSTALL": str(self.root / "install"),
                                                  "CIV6_USER_DIR": str(self.root / "user")})
        self.patch.start()
        os.environ.pop("CIV6_DIR", None)

    def tearDown(self):
        self.patch.stop()
        self.scratch.cleanup()

    def write(self, run_dir: Path, events: list[dict], log: list[str]) -> None:
        with (run_dir / "events.jsonl").open("a") as handle:
            handle.writelines(json.dumps(event) + "\n" for event in events)
        with (run_dir / "hotseat.log").open("a") as handle:
            handle.writelines(line + "\n" for line in log)

    def test_single_player_history_cannot_say_added_after_removal(self):
        """On Windows the previous session still said 'added' after Remove succeeded."""
        reader = window.Reader()
        reader.game_running = lambda: False
        child = FakeChild()
        reader.set_child(child, self.root)
        (self.root / "config.json").write_text("{}")
        status = self.root / window.SINGLE_STATUS
        for phase in ("restart", "ready", "playing", "ended"):
            status.write_text(json.dumps({"phase": phase}))
            self.assertEqual("added for Single Player" in window.checks_text(reader.read(), True),
                             phase != "ended", phase)
        # An interrupted session can also leave its last playing record on disk.
        status.write_text(json.dumps({"phase": "playing"}))
        child.exit = 1
        self.assertNotIn("added", window.checks_text(reader.read(), True))
        reader.clear_child()
        with mock.patch.object(hotseat, "read_current", return_value=None):
            for phase in ("playing", "ended"):
                status.write_text(json.dumps({"phase": phase}))
                snapshot = reader.read()
                self.assertEqual(snapshot.single["phase"], phase)
                self.assertNotIn("added", window.checks_text(snapshot, True))

    def test_a_run_folder_is_read_as_the_game_and_whose_turn_it_is(self):
        run_dir = self.root / "runs" / "hotseat-1"
        run_dir.mkdir(parents=True)
        reader = window.Reader()
        reader.game_running = lambda: True
        reader.run_dir, reader.child = run_dir, FakeChild()
        first = reader.read()
        self.assertEqual(first.install, str(self.root / "install"))
        self.assertTrue(first.civ_running and first.child_running)
        self.assertFalse(first.harness_installed or first.mod_installed)
        self.assertIsNone(first.lobby)

        (run_dir / "config.json").write_text("{}")
        self.write(run_dir, [], ["[10:00:00] " + hotseat.modding_verdict({"mode": "SINGLEPLAYER"})])
        self.assertEqual(reader.read().verdict, "not_hotseat")
        lobby = {"kind": "hotseat_lobby", "hotseat": True, "players": [
            {"id": 0, "slot": "human"}, {"id": 1, "slot": "human"}, {"id": 2, "slot": "ai"},
            {"id": 3, "slot": "human"}]}
        self.write(run_dir, [lobby], [])
        seated = reader.read()
        self.assertTrue(seated.harness_installed)
        self.assertEqual((seated.civvis, seated.problems, seated.turn), ([1, 3], [], None))
        self.assertIsNone(seated.verdict, "a game CIVVIS plays began")
        self.assertEqual(window.derive(seated, window.Want(playing=True, started=True)).phase,
                         "starting")

        self.write(run_dir, [
            {"kind": "hotseat_turn", "phase": "begin", "player": 0, "human": True, "turn": 1},
            {"kind": "hotseat_turn", "phase": "end", "player": 0, "human": True, "turn": 1},
            {"kind": "hotseat_turn", "phase": "begin", "player": 3, "human": False, "turn": 1},
        ], ["[10:01:00] turn 1"])
        playing = reader.read()
        self.assertEqual(playing.turn, {"turn": 1, "player": 3, "human": False})
        view = window.derive(playing, window.Want(playing=True, started=True))
        self.assertEqual((view.phase, view.body.split(".")[0]),
                         ("civvis_turn", "Turn 1, opponent 2 of 2"))
        self.assertEqual(playing.log_tail[-1], "[10:01:00] turn 1")

        reader.child.exit = 0
        (run_dir / "summary.json").write_text(json.dumps({"reason": "Civ VI closed"}))
        ended = reader.read()
        self.assertEqual((ended.child_running, ended.child_exit, ended.ended_reason),
                         (False, 0, "Civ VI closed"))

    def test_turn_one_arriving_before_the_first_lobby_event_is_kept(self):
        """Live 2026-12-14 (hotseat-20261214T101333Z): PlayerChange logged
        Turn 1's `hotseat_turn` 0.9 s before Heartbeat logged `hotseat_lobby`,
        wiping `_turn` to None and leaving the window stuck on 'The game is
        starting' during the player's entire first turn."""
        run_dir = self.root / "runs" / "hotseat-t1"
        run_dir.mkdir(parents=True)
        (run_dir / "config.json").write_text("{}")
        reader = window.Reader()
        reader.game_running = lambda: True
        reader.run_dir, reader.child = run_dir, FakeChild()
        lobby = {"kind": "hotseat_lobby", "hotseat": True, "players": [
            {"id": 0, "slot": "human"}, {"id": 1, "slot": "human"}]}
        self.write(run_dir, [
            {"kind": "hotseat_turn", "phase": "begin", "player": 0, "human": True, "turn": 1},
            lobby,
        ], [])
        seated = reader.read()
        self.assertEqual(seated.turn, {"turn": 1, "player": 0, "human": True})
        self.assertEqual(window.derive(seated, window.Want(playing=True, started=True)).phase,
                         "your_turn")
        # A second lobby record (a later game in the same run) still clears the old turn.
        self.write(run_dir, [lobby], [])
        restarted = reader.read()
        self.assertIsNone(restarted.turn)
        self.assertEqual(window.derive(restarted, window.Want(playing=True, started=True)).phase,
                         "starting")

    def test_the_front_lobby_is_read_from_the_automation_log_until_the_game_starts(self):
        run_dir = self.root / "runs" / "hotseat-2"
        run_dir.mkdir(parents=True)
        (run_dir / "config.json").write_text("{}")
        logs = self.root / "user" / "Logs"
        logs.mkdir()
        (logs / "Lua.log").write_text("CIVVIS_FRONT_LOBBY loaded ok=true fresh=true armed=1000 nil\n"
                                      "CIVVIS_FRONT_LOBBY seats ok=true seated=9\n")
        lua = logs / "Automation.log"
        lua.write_text("CIVVIS_FRONT_LOBBY loaded ok=true fresh=true armed=900 nil\n"
                       "CIVVIS_FRONT_LOBBY seats ok=true seated=4 rows 1:3\n"
                       "CIVVIS_FRONT_LOBBY loaded ok=true fresh=true armed=1000 nil\n"
                       "CIVVIS_FRONT_LOBBY .\n"
                       "CIVVIS_FRONT_LOBBY page ok=true nil\n"
                       "CIVVIS_FRONT_LOBBY .\n")
        reader = window.Reader()
        running = [True]
        reader.game_running = lambda: running[0]
        reader.run_dir, reader.child = run_dir, FakeChild()
        want = window.Want(playing=True, started=True)

        loading = reader.read()
        self.assertEqual((loading.menu_ready, loading.front_installed, loading.front),
                         (False, False, None), "a game still loading has said nothing")
        (logs / "Modding.log").write_text(launcher.MAIN_MENU_READY_MARKER + "\n")
        plain = reader.read()
        self.assertEqual((plain.menu_ready, plain.front_installed, plain.front), (True, False, None))
        self.assertEqual(window.derive(plain, want).phase, "lobby", "an install without it")

        from civ6_control import install as modinstall
        mod = modinstall.install_dir()
        mod.mkdir(parents=True)
        (mod / "CivvisControl.modinfo").write_text("<Mod/>")
        (mod / modinstall.FRONT_MENU).write_text("-- menu")
        (mod / "config.json").write_text(json.dumps({"FrontLobby": True, "FrontLobbyAt": 1000}))
        opened = reader.read()
        self.assertEqual((opened.front_installed, opened.front, opened.front_seated),
                         (True, "opened", None),
                         "this install's lines, not the last session's (seated=4) and not Lua.log")
        self.assertIsNotNone(opened.menu_ready_s)
        self.assertEqual(window.derive(opened, want).phase, "setup")
        self.assertEqual((opened.quick_installed, opened.quick), (False, None))
        self.assertIsNotNone(opened.front_opened_s)
        # The quick game's two other scripts in the install, and its words.
        for name in (modinstall.FRONT_SETUP, modinstall.FRONT_ROOM):
            (mod / name).write_text("-- script")
        with lua.open("a") as handle:
            handle.write("CIVVIS_FRONT_LOBBY confirm ok=true nil\nCIVVIS_FRONT_LOBBY .\n")
        quick = reader.read()
        self.assertEqual((quick.quick_installed, quick.quick), (True, "confirmed"))
        self.assertEqual(window.derive(quick, want).phase, "quick")
        with lua.open("a") as handle:
            handle.write("CIVVIS_FRONT_LOBBY seats ok=true seated=3 rows 1:3,2:3\nhalf a li")
        self.assertEqual(reader.read().front_seated, 3)

        # Once the game has started its log is no longer read (it grows fast).
        self.write(run_dir, [{"kind": "hotseat_lobby", "hotseat": True, "players": [
            {"id": 0, "slot": "human"}, {"id": 1, "slot": "human"}]}], [])
        with lua.open("a") as handle:
            handle.write("ne\nCIVVIS_FRONT_LOBBY seats ok=true seated=9\n")
        self.assertEqual(reader.read().front_seated, 3)

        # The game closed: what it said is forgotten, and the next launch's log
        # is read from its start.
        running[0] = False
        closed = reader.read()
        self.assertEqual((closed.front, closed.front_seated, closed.menu_ready_s), (None, None, None))

    def test_the_start_screen_is_read_from_the_games_own_options(self):
        """Civilization VI stops on its start screen until its version was
        accepted once (`IntroScreen.lua`: `Options.GetUserOption("Interface",
        "CopyrightAccept")`); nothing of CIVVIS's runs before the main menu."""
        options = self.root / "user" / "UserOptions.txt"
        self.assertFalse(window.start_screen_owed(options))
        options.write_text("[Interface]\nCopyrightAccept \n\n;next\nClickToDrag 0\n")
        self.assertTrue(window.start_screen_owed(options), "a first start: nothing accepted")
        options.write_text("[Interface]\nClickToDrag 0\n")
        self.assertTrue(window.start_screen_owed(options))
        options.unlink()
        self.assertTrue(window.start_screen_owed(options), "the game has never run")

        logs = self.root / "user" / "Logs"
        logs.mkdir()
        (logs / "Modding.log").write_text(launcher.MAIN_MENU_READY_MARKER + "\n")
        run_dir = self.root / "run"
        run_dir.mkdir()
        (run_dir / "config.json").write_text("{}")
        from civ6_control import install as modinstall
        mod = modinstall.install_dir()
        mod.mkdir(parents=True)
        (mod / "CivvisControl.modinfo").write_text("<Mod/>")
        (mod / modinstall.FRONT_MENU).write_text("-- menu")
        (mod / "config.json").write_text(json.dumps({"FrontLobby": True, "FrontLobbyAt": 1000}))
        reader = window.Reader()
        reader.game_running = lambda: True
        reader.run_dir, reader.child = run_dir, FakeChild()
        want = window.Want(playing=True, started=True, launched_at=0.0, now=500.0)

        waiting = reader.read()
        self.assertEqual((waiting.menu_ready, waiting.start_screen, waiting.menu_ready_s),
                         (True, True, None), "the wait for the page has not begun")
        view = window.derive(waiting, want)
        self.assertEqual((view.phase, view.busy, view.steps), ("start_screen", True, ()))
        self.assertIn("press Continue", view.body)
        # The player presses Continue: the game writes its version at once.
        options.write_text("[Interface]\nCopyrightAccept 1.0.12.54 (951533)\n")
        after = reader.read()
        self.assertEqual(after.start_screen, False)
        self.assertIsNotNone(after.menu_ready_s)
        self.assertLess(after.menu_ready_s, 5.0, "the wait for the page starts now")
        self.assertEqual(window.derive(after, want).phase, "opening")

    def test_an_updated_game_owes_its_start_screen_too(self):
        """The macOS install states the game's own version (`App.json`): another
        version on record is the first start after an update of the game, which
        stops on the same screen. Believed for a while only, in case the game
        ever writes its version some other way than this install states it."""
        app = self.root / "install" / window.GAME_VERSION_FILE
        app.parent.mkdir(parents=True)
        app.write_text('{\n"App.WinFileVersion" : "1.0.12.54",\n"App.WinProductVersion" : "1.0.12.54",\n'
                       '"App.WinFileVersionStr" : "(951533)",\n"App.WinProductVersionStr" : "(951533)",\n\n'
                       '"App.Version" : "1.4.6",\n}\n')
        self.assertEqual(window.game_version(self.root / "install"), "1.0.12.54 (951533)")
        self.assertIsNone(window.game_version(self.root / "nowhere"), "Windows: no such file")
        options = self.root / "user" / "UserOptions.txt"
        self.assertEqual(window.start_screen_record(options), "1.0.12.54 (951533)")
        self.assertFalse(window.start_screen_owed(options, "1.0.12.54 (951533)"))
        self.assertTrue(window.start_screen_owed(options, "1.0.12.60 (960000)"))
        self.assertFalse(window.start_screen_owed(options, None), "unknown version: the hint's case")

        logs = self.root / "user" / "Logs"
        logs.mkdir()
        (logs / "Modding.log").write_text(launcher.MAIN_MENU_READY_MARKER + "\n")
        run_dir = self.root / "run"
        run_dir.mkdir()
        (run_dir / "config.json").write_text("{}")
        from civ6_control import install as modinstall
        mod = modinstall.install_dir()
        mod.mkdir(parents=True)
        (mod / "CivvisControl.modinfo").write_text("<Mod/>")
        (mod / modinstall.FRONT_MENU).write_text("-- menu")
        (mod / "config.json").write_text(json.dumps({"FrontLobby": True, "FrontLobbyAt": 1000}))
        want = window.Want(playing=True, started=True, launched_at=0.0, now=500.0)

        def reader():
            made = window.Reader()
            made.game_running = lambda: True
            made.run_dir, made.child = run_dir, FakeChild()
            return made

        same = reader().read()
        self.assertEqual((same.start_screen, same.start_screen_update), (False, False))
        # The game was updated: the record names the version before.
        options.write_text("[Interface]\nCopyrightAccept 1.0.12.50 (900000)\n")
        updated = reader()
        clock = [1000.0]
        with mock.patch.object(window.time, "monotonic", side_effect=lambda: clock[0]):
            owed = updated.read()
            self.assertEqual((owed.start_screen, owed.start_screen_update, owed.menu_ready_s),
                             (True, True, None))
            view = window.derive(owed, want)
            self.assertEqual(view.phase, "start_screen")
            self.assertTrue(view.body.startswith("After an update of the game, Civilization VI stops"))
            # The player presses Continue: the game writes the new version.
            options.write_text("[Interface]\nCopyrightAccept 1.0.12.54 (951533)\n")
            clock[0] += 20
            self.assertEqual(window.derive(updated.read(), want).phase, "opening")
            # A record that never comes to match is not believed for ever.
            options.write_text("[Interface]\nCopyrightAccept 1.0.12.50 (900000)\n")
            doubted = reader()
            self.assertTrue(doubted.read().start_screen)
            clock[0] += window.START_SCREEN_TRUST_S + 1
            late = doubted.read()
            self.assertEqual((late.start_screen, late.start_screen_update), (False, False))
            self.assertEqual(window.derive(late, want).phase, "opening")
        # Nothing on record at all is never doubted, and is not "an update".
        options.write_text("[Interface]\nCopyrightAccept \n")
        first = reader().read()
        self.assertEqual((first.start_screen, first.start_screen_update), (True, False))
        self.assertTrue(window.derive(first, want).body.startswith("The first time it runs"))

    def test_a_missing_game_is_said_not_raised(self):
        with mock.patch.dict(os.environ, {"CIV6_INSTALL": str(self.root / "nowhere")}), \
                mock.patch.object(window.sys.modules.get("civ6_env"), "INSTALL_CANDIDATES", []), \
                mock.patch.object(window.sys.modules.get("civ6_env"), "on_windows",
                                  return_value=False):
            snapshot = window.Reader().read()
        self.assertIsNone(snapshot.install)
        self.assertIn("not found", snapshot.install_error)
        self.assertEqual(window.derive(snapshot, window.Want()).phase, "missing")

    def test_the_menu_is_ready_only_from_a_log_this_launch_wrote(self):
        log = self.root / "Modding.log"
        self.assertFalse(window.menu_ready(log, launcher.MAIN_MENU_READY_MARKERS, None))
        log.write_text("Discovered 52 mods.\n")
        self.assertFalse(window.menu_ready(log, launcher.MAIN_MENU_READY_MARKERS, None))
        log.write_text("Discovered 52 mods.\n" + launcher.MAIN_MENU_READY_MARKER + "\n")
        self.assertTrue(window.menu_ready(log, launcher.MAIN_MENU_READY_MARKERS, None))
        self.assertTrue(window.menu_ready(log, launcher.MAIN_MENU_READY_MARKERS, time.time()))
        self.assertFalse(window.menu_ready(log, launcher.MAIN_MENU_READY_MARKERS,
                                           time.time() + 3600), "an earlier launch's log")



class OtherHarnessTest(unittest.TestCase):
    """Another window's game, seen without a PowerShell start every reading."""

    def test_a_live_harnesss_command_line_is_read_twice_a_minute(self):
        reader = window.Reader()
        clock = {"t": 1000.0}
        alive = {4242: True, 5151: True}
        asked = []

        def harness_alive(pid):
            asked.append(pid)
            return alive.get(pid, False)

        with mock.patch.object(window.time, "monotonic", lambda: clock["t"]),                 mock.patch.object(hotseat, "harness_alive", harness_alive),                 mock.patch.object(hotseat.env, "pid_alive", lambda pid: alive.get(pid, False)):
            for step in range(45):
                clock["t"] = 1000.0 + step
                self.assertTrue(reader.harness_running(hotseat.env, hotseat, 4242))
            self.assertEqual(asked, [4242, 4242], "at 0 s and at 30 s")
            alive[4242] = False
            clock["t"] = 1045.0
            self.assertFalse(reader.harness_running(hotseat.env, hotseat, 4242),
                             "an exit is seen at the next reading")
            self.assertEqual(len(asked), 2, "without reading its command line")
            self.assertTrue(reader.harness_running(hotseat.env, hotseat, 5151))
            self.assertEqual(asked[-1], 5151, "another pid is read at once")

    def test_a_pid_that_is_not_a_harness_stays_not_one(self):
        reader = window.Reader()
        with mock.patch.object(hotseat, "harness_alive", return_value=False) as asked,                 mock.patch.object(hotseat.env, "pid_alive", return_value=True):
            for _ in range(5):
                self.assertFalse(reader.harness_running(hotseat.env, hotseat, 4242))
        self.assertEqual(asked.call_count, 1)

class SessionTest(unittest.TestCase):
    """Play carried forward over fabricated readings, with a stand-in child."""

    def setUp(self):
        self.scratch = tempfile.TemporaryDirectory()
        self.runs = Path(self.scratch.name)
        self.child = FakeChild()
        self.started: list[list[str]] = []
        self.launched: list[Path] = []
        self.forwarded: list[int] = []
        self.forward_says = "asked"

        def start(options, runs, extra_flags=None):
            self.started.append([*options.flags(), *(extra_flags or [])])
            run_dir = runs / "hotseat-test"
            run_dir.mkdir(exist_ok=True)
            output = run_dir / "player-app.out"
            output.write_text("")
            return self.child, run_dir, output

        patch = mock.patch.object(window, "start_harness", start)
        patch.start()
        self.addCleanup(patch.stop)
        self.addCleanup(self.scratch.cleanup)
        self.session = window.Session(self.runs, window.Options(sound="silent"),
                                      start_game=lambda run_dir: self.launched.append(run_dir)
                                      or "stand-in",
                                      bring_forward=lambda pid, ask=True:
                                      self.forwarded.append((pid, ask)) or self.forward_says)

    def reading(self, **facts) -> window.Snapshot:
        facts.setdefault("install", "/games/civ6")
        if self.session.reader.child is not None:
            facts.setdefault("child_running", self.child.exit is None)
            facts.setdefault("child_exit", self.child.exit)
        return window.Snapshot(**facts)

    def take(self, **facts) -> str:
        self.session.take(self.reading(**facts))
        return self.session.view().phase

    def wait_for_launch(self) -> None:
        deadline = time.monotonic() + 10
        while self.session.want.launched_how is None and time.monotonic() < deadline:
            time.sleep(0.01)

    def test_a_single_player_game_needs_no_restart_unless_its_mod_is_new(self):
        self.session.options = window.Options(setup=window.SINGLE_SETUP)
        self.session.play()
        self.take(civ_running=True)
        self.assertEqual(self.started, [[]], "started beside a game that is open")
        up = dict(civ_running=True, harness_installed=True, menu_ready=True)
        self.assertEqual(self.take(**up), "single_ready")
        self.assertEqual(self.take(**up, single={"phase": "restart"}), "single_restart")
        self.assertEqual(self.launched, [], "their game is never closed or started over")
        self.assertEqual(self.take(harness_installed=True, single={"phase": "ready"}), "launching",
                         "they quit it: it is started again for them")
        self.wait_for_launch()
        self.assertEqual(len(self.launched), 1)
        playing = self.reading(**up, single={"phase": "playing", "seats": [1, 2, 3], "turn": 7})
        self.session.take(playing)
        said = self.session.view()
        self.assertEqual(said.phase, "single_playing")
        self.assertIn("Turn 7. CIVVIS plays your 3 computer opponents", said.body)
        for levels, shown in (({"1": 8}, False), ({"1": 8, "2": 8, "3": 8}, True)):
            current = dict(phase="playing", seats=[1, 2, 3], turn=7, levels=levels, requested=8)
            self.session.take(self.reading(**up, single=current))
            self.assertEqual("confirmed at Lv 8 (Deity)" in self.session.view().body, shown)
            self.assertEqual("Checking Lv 8 (Deity)" in self.session.view().body, not shown)
        self.session.take(self.reading(**up, single=dict(current, pending_units=["1/1"])))
        self.assertIn("retry", self.session.view().body)
        self.assertNotIn("confirmed", self.session.view().body)
        self.session.take(self.reading(**up, single=dict(current, bonus_error=True)))
        self.assertEqual(self.session.view().tone, "warn")
        self.assertNotIn("confirmed", self.session.view().body)
        self.session.take(self.reading(**up, single={"phase": "playing", "seats": [], "turn": 1}))
        self.assertEqual(self.session.view().phase, "single_none")
        self.session.take(self.reading(**up, single=dict(current, seats=[], all_defeated=True)))
        self.assertIn("defeated", self.session.view().title)
        self.assertNotIn("Choose AI", self.session.view().body)
        self.child.exit = 0
        self.session.take(self.reading(harness_installed=True, ended_reason="Civ VI closed"))
        said = self.session.view()
        self.assertEqual(said.phase, "stopped")
        self.assertIn("was closed", said.body)

    def test_a_single_player_game_given_up_says_why_and_how_to_go_on(self):
        self.session.options = window.Options(setup=window.SINGLE_SETUP)
        self.session.play()
        up = dict(civ_running=True, harness_installed=True, menu_ready=True)
        self.take(**up, single={"phase": "playing", "seats": [1, 2, 3], "turn": 31})
        self.child.exit = 1
        why = "CIVVIS could not prepare the rivals' turns. [WinError 5] Access is denied"
        self.session.take(self.reading(**up, ended_reason=why, log_tail=[why, "stopped: Civ VI plays"]))
        said = self.session.view()
        self.assertEqual((said.phase, said.title, said.tone), ("gave_up", "CIVVIS stopped playing", "warn"))
        self.assertIn(why + ". Civilization VI's own AI plays your opponents from here", said.body)
        self.assertIn("built-in mod engine", said.body)
        self.assertIn("load your game again", said.body)
        self.assertEqual(said.primary, ("Play again", "play"))
        self.session.play()
        self.assertNotEqual(self.session.view().phase, "gave_up")

    def test_a_game_that_was_open_before_play_stays_closed_once_it_is_quit(self):
        self.session.options = window.Options(setup=window.SINGLE_SETUP)
        self.session.play()
        self.take(civ_running=True)
        up = dict(civ_running=True, harness_installed=True, menu_ready=True)
        self.take(**up)
        self.take(**up, single={"phase": "playing", "seats": [1], "turn": 7})
        # Its program looks for the game every few seconds: this window sees it gone first.
        gone = dict(harness_installed=True, single={"phase": "playing", "seats": [1], "turn": 9})
        self.assertEqual(self.take(**gone), "closed")
        self.assertEqual(self.take(**gone), "closed")
        self.assertIsNone(self.session.want.launched_at, "they quit it")
        self.child.exit = 0
        self.assertEqual(self.take(harness_installed=True, ended_reason="Civ VI closed"), "stopped")

    def test_a_game_that_must_start_again_does_though_its_program_was_first_to_see_it_go(self):
        self.session.options = window.Options(setup=window.SINGLE_SETUP)
        self.session.play()
        self.take(civ_running=True)
        up = dict(civ_running=True, harness_installed=True, menu_ready=True)
        self.take(**up, single={"phase": "restart"})
        self.take(**up, single={"phase": "ready"})  # the game went during this reading
        self.take(harness_installed=True, single={"phase": "ready"})
        self.assertIsNotNone(self.session.want.launched_at)

    def test_a_second_start_goes_past_a_steam_that_started_nothing(self):
        said, here = [], ["direct"]
        self.session.start_game = lambda run_dir: said.append("steam") or "steam"
        self.session.start_here = lambda: said.append("here") or here[0]

        def press() -> None:
            before = len(said)
            self.session.launch()
            deadline = time.monotonic() + 10
            while len(said) == before and time.monotonic() < deadline:
                time.sleep(0.01)
            time.sleep(0.05)

        press()
        self.assertEqual(said, ["steam"], "Play asks Steam")
        press()
        self.assertEqual(said, ["steam", "here"])
        press()
        self.assertEqual(said, ["steam", "here", "steam"], "nor did that: Steam again")
        here[0] = None
        press()
        self.assertEqual(said[3:], ["here", "steam"], "where it cannot, Steam is asked")

    def test_only_windows_starts_the_games_own_program_past_steam(self):
        with mock.patch.object(window.sys, "platform", "darwin"):
            self.assertIsNone(window.start_here())
        started = []
        env = mock.Mock()
        env.windows_game_exe.return_value = Path("CivilizationVI.exe")
        env.start_windows_game.side_effect = started.append
        env.game_pids.return_value = []
        with mock.patch.object(window.sys, "platform", "win32"), \
                mock.patch.object(window, "backend", return_value=(env, None, None, None)), \
                mock.patch.object(window, "_windows_steam_running", side_effect=lambda env: steam):
            for steam, running, expected in ((True, [], "direct"), (False, [], None), (True, [7], None)):
                env.game_pids.return_value = running
                self.assertEqual(window.start_here(), expected)
        self.assertEqual(started, [Path("CivilizationVI.exe")])

    def test_an_engine_that_started_with_the_game_is_not_called_another_window(self):
        said = self.reading(other_harness="single-20261224T190000Z")
        view = window.derive(said, window.Want())
        self.assertEqual((view.phase, view.secondary[1]), ("other", "stop_other"))
        self.assertNotIn("another window", view.body)
        self.assertIn("another window", window.derive(
            self.reading(other_harness="hotseat-1"), window.Want()).body)

    def test_stopping_a_single_player_game_says_who_plays_on(self):
        self.session.options = window.Options(setup=window.SINGLE_SETUP)
        self.session.play()
        self.take()
        self.session.stop()
        self.child.exit = 0
        self.session.take(self.reading(harness_installed=True, civ_running=True, mod_installed=True))
        said = self.session.view()
        self.assertIn("own AI plays your opponents", said.body)
        self.assertIn("built-in mod engine", said.body)
        self.assertNotIn("person's again", said.body)

    def test_closing_the_window_asks_first_where_it_ends_something(self):
        playing = {"phase": "playing", "seats": [1, 2], "turn": 40}
        self.assertIn("its own AI plays your opponents", window.closing_loss(
            self.reading(civ_running=True, single=playing)))
        self.assertIn("built-in mod engine", window.closing_loss(
            self.reading(civ_running=True, single=playing)))
        self.assertIn("every seat becomes a person's", window.closing_loss(
            self.reading(civ_running=True, lobby={"kind": "hotseat_lobby"})))
        for nothing in (dict(), dict(single=playing), dict(civ_running=True, single={"phase": "ready"}),
                        dict(civ_running=True, single={**playing, "seats": []})):
            self.assertIsNone(window.closing_loss(self.reading(**nothing)), nothing)

    def test_closing_the_window_leaves_the_engine_that_starts_with_the_game(self):
        from civ6_control import solo
        env, hotseat, launcher, modinstall = window.backend()
        agent = self.runs / "with-civ.plist"
        for on, closing, goes in ((True, True, False), (True, False, True),
                                  (False, True, True), (False, False, True)):
            with self.subTest(on=on, closing=closing), \
                    mock.patch.object(env, "game_pids", return_value=[]), \
                    mock.patch.object(hotseat, "read_current", return_value=None), \
                    mock.patch.object(modinstall, "uninstall", return_value=False) as hot_seat, \
                    mock.patch.object(solo, "remove", return_value=True) as single, \
                    mock.patch.object(window.start_with_civ, "agent", return_value=agent), \
                    mock.patch.object(window.start_with_civ, "turn_off") as switch:
                agent.touch() if on else agent.unlink(missing_ok=True)
                self.assertIn("is removed" if goes else "nothing to remove",
                              window.remove_mod(closing=True) if closing else window.remove_mod())
                self.assertEqual((switch.called, single.called), (goes, goes))
                hot_seat.assert_called_once()

    def test_closing_keeps_the_version_8_bonus_files_for_loading_saves(self):
        from civ6_control import solo
        env, hotseat, _, modinstall = window.backend()
        folder = self.runs / solo.MOD_NAME
        with mock.patch.object(env, "game_pids", return_value=[]), \
                mock.patch.object(hotseat, "read_current", return_value=None), \
                mock.patch.object(window.start_with_civ, "agent", return_value=self.runs / "off"), \
                mock.patch.object(window.start_with_civ, "turn_off"), \
                mock.patch.object(solo, "own_folder", return_value=folder), \
                mock.patch.object(modinstall, "uninstall", return_value=False) as hot_seat:
            solo.build(folder, supplement=True)
            files = {p.name: p.read_bytes() for p in folder.iterdir()}
            self.assertIn(solo.OPTIONS, files)
            window.remove_mod(closing=True)
            hot_seat.assert_called_once()
            self.assertTrue(folder.is_dir())
            self.assertEqual({p.name: p.read_bytes() for p in folder.iterdir()}, files)
            self.assertIn("is removed", window.remove_mod())
            self.assertFalse(folder.exists())

            # The ordinary engine helper has no bonus rules of its own.
            solo.build(folder)
            window.remove_mod(closing=True)
            self.assertFalse(folder.exists())

    def test_the_window_that_closes_asks_and_tidies_so(self):
        """`App.close` on a stand-in for the window, with no display."""
        def close(running: bool, answer: bool):
            self.session.running = lambda: running
            self.session.installed_here = True
            self.session.stop = mock.Mock()
            self.session.snapshot = self.reading(
                civ_running=running, single={"phase": "playing", "seats": [1], "turn": 3})
            app = mock.Mock(session=self.session, _closing_in_progress=False, closing=False)
            box = mock.Mock()
            box.askokcancel.return_value = answer
            threads = []
            with mock.patch.dict(sys.modules, {"tkinter": mock.Mock(messagebox=box)}), \
                    mock.patch.object(window, "remove_mod") as tidied, \
                    mock.patch.object(window.threading, "Thread",
                                      side_effect=lambda target, daemon: threads.append(target)
                                      or mock.Mock()):
                window.App.close(app)
                for work in threads:
                    work()
            return app, box, tidied

        app, box, tidied = close(running=True, answer=False)
        self.assertIn("own AI plays your opponents", box.askokcancel.call_args.args[1])
        self.assertFalse(app.closing, "they would rather play on")
        app, box, tidied = close(running=True, answer=True)
        self.assertTrue(app.closing)
        self.session.stop.assert_called_once()
        tidied.assert_not_called()
        app, box, tidied = close(running=False, answer=True)
        box.askokcancel.assert_not_called()
        tidied.assert_called_once_with(closing=True)

    def test_before_the_first_reading_nothing_is_said_to_be_missing(self):
        """Live 2026-12-01: every window opened on "Civilization VI was not
        found" until its first reading came back, Play pressed or not."""
        self.assertEqual(self.session.view().phase, "checking")
        self.session.play()
        self.assertEqual(self.session.view().phase, "checking")
        self.assertEqual(self.started, [])
        self.session.take(self.reading())
        self.assertNotEqual(self.session.view().phase, "checking")

    def test_play_waits_for_the_game_to_close_installs_and_starts_it_once(self):
        self.assertEqual(self.take(), "ready")
        self.session.play()
        self.assertEqual(self.take(civ_running=True), "quit_civ")
        self.assertEqual(self.started, [], "nothing is installed under a running game")
        self.assertEqual(self.take(), "installing")
        self.assertEqual(self.started, [[window.FRONT_LOBBY, window.QUICK_GAME,
                                         "--cover-sound", "silent",
                                         "--fast-turns", "--fast-animations",
                                         window.STANDARD_MODS_FLAG]])
        self.assertEqual(self.take(), "installing")
        self.assertEqual(self.launched, [])
        self.assertEqual(self.take(harness_installed=True, mod_installed=True), "launching")
        self.wait_for_launch()
        self.assertEqual(self.launched, [self.runs / "hotseat-test"])
        self.assertEqual(self.session.want.launched_how, "stand-in")
        self.assertEqual(self.take(harness_installed=True, civ_running=True), "loading")
        self.assertEqual(self.take(harness_installed=True, civ_running=True, menu_ready=True),
                         "lobby")
        self.assertEqual(len(self.launched), 1, "the game is asked for once")
        self.assertEqual(len(self.started), 1)
        self.assertTrue(self.session.installed_here)

    def test_a_game_the_person_started_themselves_is_not_started_again(self):
        self.session.play()
        self.take()
        self.assertEqual(self.take(harness_installed=True, civ_running=True, civ_pid=41),
                         "loading")
        self.assertEqual(self.launched, [])
        self.assertEqual(self.forwarded, [], "and it is not pulled in front of anything")

    def start_the_game(self) -> None:
        self.session.play()
        self.take()
        self.take(harness_installed=True, mod_installed=True)
        self.wait_for_launch()

    def test_the_game_this_play_started_is_put_in_front_until_it_is(self):
        """Live 2026-12-02, twice, from a copy started in its own name: 30 s
        after Play the window was still the program in front and Civilization
        VI was behind it."""
        self.start_the_game()
        self.assertEqual(self.forwarded, [], "there is no game to ask for yet")
        self.take(harness_installed=True)
        self.assertEqual(self.forwarded, [])
        self.take(harness_installed=True, civ_running=True, civ_pid=41)
        self.take(harness_installed=True, civ_running=True, civ_pid=41)
        self.assertEqual(self.forwarded, [(41, True), (41, True)],
                         "asked again while it is not in front")
        self.forward_says = "front"
        self.take(harness_installed=True, civ_running=True, civ_pid=41)
        self.assertEqual(len(self.forwarded), 3)
        self.forward_says = "behind"
        for _ in range(3):
            self.take(harness_installed=True, civ_running=True, civ_pid=41, menu_ready=True)
        self.assertEqual(self.forwarded[3:], [(41, False)] * 3,
                         "once it has been in front it is only looked at: the person's "
                         "choice of window stands")

    def test_a_game_that_never_comes_forward_is_let_be_after_a_while(self):
        self.start_the_game()
        self.take(harness_installed=True, civ_running=True, civ_pid=41)
        self.assertEqual(self.forwarded, [(41, True)])
        self.session.want.game_seen_at -= window.FORWARD_FOR_S + 1
        self.forward_says = "behind"
        self.take(harness_installed=True, civ_running=True, civ_pid=41)
        self.assertEqual(self.forwarded, [(41, True), (41, False)], "looked at, no longer asked for")

    def test_a_game_behind_other_windows_is_said_until_it_is_in_front(self):
        """Live 2026-12-03: a browser was in front, macOS refused the hand-over,
        and a quick game started and played all its turns unseen."""
        self.start_the_game()
        self.assertEqual(self.take(harness_installed=True, civ_running=True, civ_pid=41), "loading")
        self.assertEqual(self.session.view().notice, "", "not in its first seconds")
        self.session.want.game_seen_at -= window.BEHIND_AFTER_S
        self.take(harness_installed=True, civ_running=True, civ_pid=41, menu_ready=True)
        view = self.session.view()
        self.assertEqual(view.notice, window.BEHIND_NOTICE)
        self.assertNotEqual(view.title, "", "the screen under it is still the game's")
        for words in ("behind your other windows",
                      "Dock" if sys.platform == "darwin" else "taskbar"):
            self.assertIn(words, window.BEHIND_NOTICE)
        self.session.want.game_seen_at -= window.FORWARD_FOR_S
        self.forward_says = "behind"
        self.take(harness_installed=True, civ_running=True, civ_pid=41, menu_ready=True)
        self.assertEqual(self.session.view().notice, window.BEHIND_NOTICE,
                         "still said after the window stopped asking")
        self.forward_says = "front"
        self.take(harness_installed=True, civ_running=True, civ_pid=41, menu_ready=True)
        self.assertEqual(self.session.view().notice, "", "gone the moment the game is in front")
        self.forward_says = "behind"
        self.take(harness_installed=True, civ_running=True, civ_pid=41, menu_ready=True)
        self.assertEqual(self.session.view().notice, window.BEHIND_NOTICE,
                         "and back when the player leaves the game for another window")
        for unknown in ("none", "off"):
            self.forward_says = unknown
            self.take(harness_installed=True, civ_running=True, civ_pid=41, menu_ready=True)
            self.assertEqual(self.session.view().notice, "", unknown)
        self.forward_says = "behind"
        self.take(harness_installed=True, civ_running=True, civ_pid=41, menu_ready=True)
        self.assertTrue(self.session.want.game_behind)
        self.take(harness_installed=True)
        self.assertFalse(self.session.want.game_behind, "a game that has closed is behind nothing")
        self.assertEqual(self.session.view().notice, "")

    def test_the_notice_is_written_down_for_a_check_game(self):
        with tempfile.TemporaryDirectory() as temporary:
            target = Path(temporary) / "trace.jsonl"
            view = window.View("quick", "Starting your game", "x", notice=window.BEHIND_NOTICE)
            window.trace(view, {window.TRACE_ENV: str(target)})
            window.trace(window.View("quick", "Starting your game", "x"), {window.TRACE_ENV: str(target)})
            lines = [json.loads(line) for line in target.read_text().splitlines()]
            self.assertEqual([line.get("notice") for line in lines], [window.BEHIND_NOTICE, None])

    def test_a_game_with_no_known_process_is_not_asked_for(self):
        """`selfcheck` passes beside somebody's running game: it answers
        "is the game running" itself and no process is named."""
        self.start_the_game()
        self.take(harness_installed=True, civ_running=True)
        self.assertEqual(self.forwarded, [])

    def test_stopping_asks_for_nothing(self):
        self.start_the_game()
        self.session.stop()
        self.take(harness_installed=True, civ_running=True, civ_pid=41)
        self.assertEqual(self.forwarded, [])

    def runtime(self, active: bool, exists: bool = True, handover: bool = True,
                raises: bool = False):
        """A stand-in for `cocoa`: one running application, and what was sent."""
        sent: list[str] = []

        def send(_result, _target, name: bytes, *arguments):
            word = name.decode()
            sent.append(word)
            if raises:
                raise OSError("no runtime")
            if word == "runningApplicationWithProcessIdentifier:":
                return 77 if exists and arguments[0][1] == 41 else None
            return {"isActive": active, "respondsToSelector:": handover}.get(word, 5)

        return (send, lambda name: 1, lambda name: 2), sent

    def test_what_macos_is_asked_is_only_what_the_caller_allowed(self):
        asks = ["yieldActivationToApplication:", "activateFromApplication:options:",
                "activateWithOptions:"]
        runtime, sent = self.runtime(active=False)
        self.assertEqual(window.bring_forward(41, True, runtime), "asked")
        self.assertEqual([word for word in sent if "ctivat" in word], asks,
                         "the hand-over, then the plain request")
        runtime, sent = self.runtime(active=False)
        self.assertEqual(window.bring_forward(41, False, runtime), "behind")
        self.assertEqual([word for word in sent if "ctivat" in word], [],
                         "a look asks macOS for nothing")
        runtime, sent = self.runtime(active=True)
        self.assertEqual(window.bring_forward(41, True, runtime), "front")
        self.assertEqual([word for word in sent if "ctivat" in word], [])
        runtime, sent = self.runtime(active=False, handover=False)
        self.assertEqual(window.bring_forward(41, True, runtime), "asked")
        self.assertEqual([word for word in sent if "ctivat" in word], asks[2:],
                         "before macOS 14 there is no hand-over to make")
        runtime, sent = self.runtime(active=False)
        self.assertEqual(window.bring_forward(40, True, runtime), "none", "no such program yet")
        self.assertEqual(len(sent), 1)
        runtime, _sent = self.runtime(active=False, raises=True)
        self.assertEqual(window.bring_forward(41, True, runtime), "off")

    def test_bringing_forward_never_raises_and_says_what_it_did(self):
        self.assertIn(window.bring_forward(2 ** 22 + 12345), ("none", "off"),
                      "no such program: nothing is asked of macOS")
        with mock.patch.object(window.sys, "platform", "win32"):
            self.assertIn(window.bring_forward(1), ("off", "none"))

    def test_stop_asks_the_harness_and_says_stopped_when_it_has_ended(self):
        self.session.play()
        self.take()
        self.take(harness_installed=True, civ_running=True, menu_ready=True)
        self.session.stop()
        run_dir = self.runs / "hotseat-test"
        request = json.loads((run_dir / "stop.json").read_text())
        self.assertEqual((request["quit_game"], request["resign"]), (False, False))
        if os.name != "nt":
            self.assertEqual(len(self.child.signals), 1)
        self.assertEqual(self.take(harness_installed=True, civ_running=True), "stopping")
        self.child.exit = 0
        self.assertEqual(self.take(harness_installed=True, civ_running=True, mod_installed=True),
                         "stopped")
        self.assertIn("does nothing by itself", self.session.view().body)
        self.assertFalse(self.session.running())

    def test_cancel_before_anything_started_is_just_ready_again(self):
        self.session.play()
        self.assertEqual(self.take(civ_running=True), "quit_civ")
        self.session.cancel()
        self.assertEqual(self.take(civ_running=True), "ready")
        self.assertEqual(self.started, [])

    def test_the_game_closing_ends_the_play_in_the_harness_words(self):
        self.session.play()
        self.take()
        self.take(harness_installed=True, civ_running=True, menu_ready=True)
        self.child.exit = 0
        self.assertEqual(self.take(harness_installed=True, ended_reason="Civ VI closed"), "stopped")
        self.assertIn("was closed", self.session.view().body)

    def test_a_refused_install_is_the_permission_screen_and_try_again_plays(self):
        self.session.play()
        self.take()
        (self.runs / "hotseat-test" / "player-app.out").write_text(
            "Traceback (most recent call last):\n"
            "PermissionError: [Errno 1] Operation not permitted: '/x/DLC/CivvisControl'\n")
        self.child.exit = 1
        self.assertEqual(self.take(), "permission")
        view = self.session.view()
        self.assertEqual(view.primary, ("Try again", "play"))
        if sys.platform == "darwin":
            # Live 2026-12-02, the owner at the switch: macOS quits and reopens
            # the app once it is switched on, so the next press is Play.
            self.assertIn("Quit & Reopen", view.body)
            self.assertIn("press Play", view.body)
        self.child = FakeChild()
        self.session.play()
        self.assertEqual(self.take(), "installing")
        self.assertEqual(len(self.started), 2)

    def test_any_other_failure_shows_the_last_thing_the_harness_said(self):
        self.session.play()
        self.take()
        self.child.exit = 4
        self.assertEqual(self.take(log_tail=["[10:00:00] the orders database does not read back"]),
                         "failed")
        self.assertEqual(self.session.view().body,
                         "[10:00:00] the orders database does not read back")


class StopTest(unittest.TestCase):
    @unittest.skipIf(os.name == "nt", "Windows has no SIGTERM: the harness polls for stop.json")
    def test_stop_writes_the_request_and_signals_a_real_child(self):
        with tempfile.TemporaryDirectory() as temporary:
            run_dir = Path(temporary)
            child = subprocess.Popen([sys.executable, "-c", "import time; time.sleep(60)"])
            try:
                window.stop_harness(child, run_dir)
                self.assertEqual(child.wait(timeout=20), -15)
                self.assertIn("utc", json.loads((run_dir / "stop.json").read_text()))
                (run_dir / "stop.json").unlink()
                window.stop_harness(child, run_dir)
                self.assertFalse((run_dir / "stop.json").exists(), "an ended child is left alone")
            finally:
                if child.poll() is None:
                    child.kill()


class ResumeAndPolishTest(unittest.TestCase):
    """Save Resume, map-gen quick timeout fix, game-over/One More Turn, Duel seat guard,
    mod warnings, collision-proof tags, and update checks."""

    def test_resume_mode_flags_and_screens(self):
        opts = window.Options(
            opponents=window.EACH,
            seats=["holy", window.FIRAXIS, "siege", "jack", "tourist"],
            setup="resume",
            leader="LEADER_TRAJAN",
            standard_mods=True,
            bbs=True,
        )
        flags = opts.flags()
        self.assertEqual(flags[0], window.FRONT_LOBBY)
        self.assertNotIn(window.QUICK_GAME, flags)
        self.assertFalse([f for f in flags if f.startswith("--quick-")])
        self.assertNotIn("--front-seats", flags, "saved game already defines seat types")
        self.assertIn("--agents", flags)
        self.assertIn(window.STANDARD_MODS_FLAG, flags)
        self.assertIn(window.BBS_FLAG, flags)
        argv = [hotseat.SCREEN_FREE_FLAG, "--tag", "t", *flags]
        with mock.patch.object(hotseat, "run_manual", side_effect=lambda a: a), \
                mock.patch.object(hotseat.screen_free, "engaged", return_value=True), \
                mock.patch.object(hotseat, "read_current", return_value=None):
            parsed = hotseat.main(argv)
        self.assertNotIsInstance(parsed, int)

        game = dict(install="x", civ_running=True, menu_ready=True, mod_installed=True,
                    child_running=True, harness_installed=True, front_installed=True)
        want = window.Want(playing=True, started=True, resume=True, launched_at=0.0, now=10.0)
        opened = window.derive(window.Snapshot(**game, front="opened"), want)
        self.assertEqual((opened.phase, opened.title, opened.steps),
                         ("setup", "Load your saved game", window.RESUME_OPENED_STEPS))
        fallback = window.derive(window.Snapshot(**game, front="declined"), want)
        self.assertEqual((fallback.phase, fallback.title, fallback.steps),
                         ("lobby", "Load your saved game", window.RESUME_LOBBY_STEPS))

    def test_discover_hotseat_saves_orders_newest_first_and_marks_autosaves(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "Hotseat"
            auto = root / "auto"
            auto.mkdir(parents=True)
            s1 = root / "Gilgamesh 125.Civ6Save"
            s2 = auto / "AutoSave_0126.Civ6Save"
            ignored = root / "notes.txt"
            s1.write_bytes(b"save1")
            s2.write_bytes(b"save2")
            ignored.write_text("hi", encoding="utf-8")
            now = 2_000_000.0
            os.utime(s1, (now - 3600, now - 3600))
            os.utime(s2, (now - 120, now - 120))
            found = window.discover_hotseat_saves(root, limit=5, now=now)
            self.assertEqual([(item["name"], item["auto"], item["age"]) for item in found], [
                ("AutoSave_0126", True, "2m ago"),
                ("Gilgamesh 125", False, "1h ago"),
            ])
            self.assertEqual(window.discover_hotseat_saves(Path(temporary) / "missing"), [])
            self.assertEqual(window.format_save_age(30), "just now")
            self.assertEqual(window.format_save_age(3 * 86400), "3d ago")

    def test_quick_game_stays_in_quick_while_generating_map_past_timeout(self):
        game = dict(install="x", civ_running=True, menu_ready=True, mod_installed=True,
                    child_running=True, harness_installed=True, front_installed=True,
                    quick_installed=True, front="opened",
                    front_opened_s=window.QUICK_LATE_S + 30.0)
        want = window.Want(playing=True, started=True, launched_at=0.0, now=10.0)
        for state in ("confirmed", "started"):
            view = window.derive(window.Snapshot(**game, quick=state), want)
            self.assertEqual(view.phase, "quick", state)
            self.assertIn("Nothing to press", view.body)
        started_view = window.derive(window.Snapshot(**game, quick="started"), want)
        self.assertIn("generating the map", started_view.body)

    def test_game_over_screen_and_one_more_turn_recovery(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root / "install").mkdir()
            (root / "user").mkdir()
            (root / "user" / "UserOptions.txt").write_text("CopyrightAccept 1.0\n")
            run_dir = root / "run"
            run_dir.mkdir()
            (run_dir / "config.json").write_text("{}")
            with mock.patch.dict(os.environ, {"CIV6_INSTALL": str(root / "install"),
                                              "CIV6_USER_DIR": str(root / "user")}):
                reader = window.Reader()
                reader.game_running = lambda: True
                reader.set_child(FakeChild(), run_dir)
                events = run_dir / "events.jsonl"
                lobby = {"kind": "hotseat_lobby", "hotseat": True, "players": [
                    {"id": 0, "slot": "human", "team": 0},
                    {"id": 1, "slot": "human", "team": 1, "leader": "LEADER_TRAJAN",
                     "civ": "CIVILIZATION_ROME"},
                ]}
                with events.open("a", encoding="utf-8") as fh:
                    fh.write(json.dumps(lobby) + "\n")
                    fh.write(json.dumps({"kind": "hotseat_turn", "phase": "begin",
                                         "player": 1, "human": False, "turn": 150}) + "\n")
                snap = reader.read()
                view = window.derive(snap, window.Want(playing=True, started=True))
                self.assertEqual(view.phase, "civvis_turn")
                self.assertIn("Trajan · Rome", view.body)
                self.assertEqual(view.body.split(".")[0], "Turn 150")

                with events.open("a", encoding="utf-8") as fh:
                    fh.write(json.dumps({"kind": "victory", "team": 0,
                                         "victory_type": "VICTORY_SCIENCE", "turn": 150}) + "\n")
                won = reader.read()
                over_view = window.derive(won, window.Want(playing=True, started=True))
                self.assertEqual((over_view.phase, over_view.tone), ("game_over", "good"))
                self.assertIn("Science Victory", over_view.title)
                self.assertIn("One More Turn", over_view.body)

                # Clicking One More Turn advances turn > 150 -> resumes normal turn screen.
                with events.open("a", encoding="utf-8") as fh:
                    fh.write(json.dumps({"kind": "hotseat_turn", "phase": "begin",
                                         "player": 0, "human": True, "turn": 151}) + "\n")
                resumed = reader.read()
                self.assertIsNone(resumed.game_result)
                self.assertEqual(window.derive(resumed, window.Want(playing=True, started=True)).phase,
                                 "your_turn")

    def test_duel_and_tiny_seat_picker_never_launches_zero_civvis_seats(self):
        duel = window.Options(
            opponents=window.EACH,
            setup="quick",
            map_size="MAPSIZE_DUEL",
            seats=[window.FIRAXIS, "holy", "siege", "jack", "tourist"],
        )
        self.assertEqual(duel.active_seats(), 1)
        flags = duel.flags()
        self.assertNotIn("--front-seats", flags, "promoted seat 1 so all 5 rows are CIVVIS")
        self.assertTrue(flags[flags.index("--agents") + 1].startswith("holy,"))

        tiny = window.Options(
            opponents=window.EACH,
            setup="quick",
            map_size="MAPSIZE_TINY",
            seats=[window.FIRAXIS, window.FIRAXIS, window.FIRAXIS, "siege", window.FIRAXIS],
        )
        self.assertEqual(tiny.active_seats(), 3)
        tiny_flags = tiny.flags()
        self.assertIn("1", tiny_flags[tiny_flags.index("--front-seats") + 1].split(","))

    def test_mod_warnings_and_session_reset_and_unique_tags(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root / "install").mkdir()
            (root / "user").mkdir()
            (root / "user" / "UserOptions.txt").write_text("CopyrightAccept 1.0\n")
            run_dir = root / "runs" / "hotseat-w"
            run_dir.mkdir(parents=True)
            (run_dir / "config.json").write_text("{}")
            (run_dir / "hotseat.log").write_text(
                "[10:00:01] ⚠ player mod Quick Deals unavailable (Steam offline)\n"
                "[10:00:02] ⚠ player mod Quick Deals unavailable (Steam offline)\n",
                encoding="utf-8",
            )
            with mock.patch.dict(os.environ, {"CIV6_INSTALL": str(root / "install"),
                                              "CIV6_USER_DIR": str(root / "user")}):
                reader = window.Reader()
                reader.game_running = lambda: False
                reader.set_child(FakeChild(), run_dir)
                snap = reader.read()
                self.assertEqual(snap.mod_warnings,
                                 ["⚠ player mod Quick Deals unavailable (Steam offline)"])
                reader.reset_session()
                self.assertEqual((reader.child, reader.run_dir, reader._mod_warnings,
                                  reader._front, reader._quick, reader._result),
                                 (None, None, [], (None, None), None, None))

            # Collision-proof tag generation when Play is pressed twice in the same second.
            first = window.new_tag(root / "runs")
            (root / "runs" / first).mkdir(parents=True, exist_ok=True)
            second = window.new_tag(root / "runs")
            self.assertNotEqual(first, second)
            self.assertTrue(second.startswith(first))

    def test_custom_install_persisted_and_update_check(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            opts_path = root / "player-app.json"
            opts = window.Options(custom_install="/Volumes/Games/CivVI")
            opts.save(opts_path)
            self.assertEqual(window.Options.load(opts_path).custom_install, "/Volumes/Games/CivVI")

            manifest = root / "bundle.json"
            self.assertIsNone(window.check_update_available(manifest))
            manifest.write_text(json.dumps({
                "built_utc": "2026-12-10T12:00:00Z",
                "revision": "abcdef1234",
                "platform": "macos-arm64",
            }), encoding="utf-8")
            # Within cushion -> no update.
            same = window.check_update_available(
                manifest, fetcher=lambda _url: {"published_at": "2026-12-10T12:30:00Z"},
            )
            self.assertIsNone(same)
            # Newer asset republished on rolling hotseat tag -> update offered.
            newer = window.check_update_available(
                manifest,
                fetcher=lambda _url: {
                    "published_at": "2026-12-01T00:00:00Z",
                    "assets": [{"updated_at": "2026-12-14T18:00:00Z"}],
                },
            )
            self.assertEqual(window.DOWNLOAD_URL, "https://civvis.ai/steam-mod-civvis-ai-fix/")
            self.assertEqual(newer, ("Update available (2026-12-14)", window.DOWNLOAD_URL))
            # Offline / fetcher error -> silently None.
            self.assertIsNone(window.check_update_available(
                manifest, fetcher=lambda _url: (_ for _ in ()).throw(OSError("offline")),
            ))
            self.assertEqual(window.truncate_label("Short", 10), "Short")
            self.assertEqual(window.truncate_label("Eleanor of Aquitaine · France", 15),
                             "Eleanor of Aqu…")

    def test_first_run_guidance_and_signing_manifest_label(self):
        with tempfile.TemporaryDirectory() as temporary:
            manifest = Path(temporary) / "bundle.json"
            manifest.write_text(json.dumps({
                "built_utc": "2026-12-24T03:00:00Z",
                "revision": "abcdef1234",
                "platform": "macos-arm64",
                "signing": "notarized",
            }), encoding="utf-8")
            self.assertEqual(window.bundle_signing_state(manifest), "notarized")
            self.assertEqual(
                window.bundle_info_line(manifest),
                "CIVVIS bundle (2026-12-24, rev abcdef12, macos-arm64, notarized)",
            )
        self.assertIn("Open Anyway", window.first_run_guidance("darwin", signed=False))
        self.assertIn("without a Gatekeeper block", window.first_run_guidance("darwin", signed=True))
        self.assertIn("SmartScreen", window.first_run_guidance("win32", signed=False))
        self.assertIn("Authenticode verified", window.first_run_guidance("win32", signed=True))

        with mock.patch.object(window.sys, "platform", "win32"):
            perm = window.derive(
                window.Snapshot(install="C:/Steam/Civ6"),
                window.Want(failure="PermissionError: Access is denied"),
            )
        self.assertEqual(perm.phase, "permission")
        self.assertIn("Controlled Folder Access", perm.body)
        self.assertIn("Run as administrator", perm.body)


if __name__ == "__main__":
    unittest.main()
