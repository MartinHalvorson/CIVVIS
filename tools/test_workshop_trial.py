"""Exercise the local proof harness without starting the game or writing to Steam."""
import hashlib
import json
from pathlib import Path
from types import SimpleNamespace
import sys
import tempfile
import unittest
from xml.etree import ElementTree as ET
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import workshop_trial as w  # noqa: E402


class TrialTests(unittest.TestCase):
    def setUp(self):
        self.root = self.enterContext(tempfile.TemporaryDirectory(prefix="game test "))
        self.root = Path(self.root)
        self.enterContext(patch.object(w.lab, "LAB", self.root))
        self.trial = w.Trial(self.root / "stage", "MAPSIZE_DUEL", "site", w.RULESETS[0], 1)

    def test_the_scripted_player_cannot_play_past_defeat(self):
        self.trial.logs = self.root
        (self.root / "Automation.log").write_text(
            'CIVVISJSON {"ctx":"agent","defeat":0,"kind":"defeat","local_player":0,'
            '"ours":true,"player":0,"run":"civ6-lab","turn":192}\n')
        with patch.object(w.gamelock, "operator_halt_description", return_value=None):
            self.assertEqual(self.trial.result(191), "defeated on turn 192")

    def test_cpu_clock_and_unavailable_samples(self):
        with patch.object(w.subprocess, "run", return_value=SimpleNamespace(stdout=" 01:20.45\n")) as ps:
            self.assertEqual(w.process_cpu(71), 80.45)
            self.assertEqual(ps.call_args.args[0][-1], "71")
            ps.return_value.stdout = "1:02:03.4"
            self.assertAlmostEqual(w.process_cpu(71), 3723.4)
            ps.return_value.stdout = ""
            self.assertIsNone(w.process_cpu(71))
            ps.side_effect = OSError("gone")
            self.assertIsNone(w.process_cpu(71))

    def test_without_posix_locks_the_lab_cannot_claim_or_modify_a_home_or_queue(self):
        import workshop_trial_home

        with (patch.dict(sys.modules, {"fcntl": None}),
              patch.object(w.gamelock, "operator_halt_description", return_value=None),
              patch.object(w.lab, "open_games", return_value={})):
            with self.assertRaises(ModuleNotFoundError):
                w.lab.claim_home(1)
            with self.assertRaises(ModuleNotFoundError):
                w.lab.loading_place()
            with self.assertRaises(ModuleNotFoundError):
                w.lab.take(self.root / "jobs")
            with self.assertRaises(ModuleNotFoundError), workshop_trial_home.reserve():
                self.fail("reserved an unlocked home")
        self.assertEqual(list(self.root.iterdir()), [])

    def test_timing_omits_missing_rounds_and_separates_loading(self):
        t = self.trial
        t.first, t.until, t.launched, t.process = 2, 4, 10.0, SimpleNamespace(pid=7)
        with patch.object(w.lab.Game, "turn", side_effect=[-1, 1, 2, 2, 4, 5]), \
                patch.object(w.time, "monotonic", side_effect=[25, 30, 34]), \
                patch.object(w, "process_cpu", side_effect=[4.5, 17.0]) as cpu:
            self.assertEqual([t.turn() for _ in range(5)], [-1, 1, 2, 2, 4])
            self.assertIsNone(t.timing())
            self.assertEqual(t.turn(), 5)
            self.assertEqual(cpu.call_count, 2)
        self.assertEqual(t.timing(), dict(load_wall_s=15, load_cpu_s=4.5, rounds_wall_s=9,
                                         rounds_cpu_s=12.5, round_wall_s=[None, None, 4]))
        t.marks[2] = 25, None
        self.assertIsNone(t.timing()["rounds_cpu_s"])

    def test_hidden_final_turn_waits_for_the_ui_after_the_timing_sample(self):
        t = self.trial
        t.first, t.until, t.hide_hud = 208, 209, True
        t.process = SimpleNamespace(pid=7, poll=lambda: None)
        t.logs.mkdir(parents=True, exist_ok=True)
        log = t.logs / "Automation.log"
        log.write_bytes(b"CIVVISLAB wait restored\r\nCIVVISLAB wait restor")

        def finish(seconds):
            self.assertIn(210, t.marks)
            with log.open("ab") as out:
                out.write(b"ed\n")

        with patch.object(w.lab.Game, "turn", return_value=210), patch.object(w, "process_cpu"), \
                patch.object(t, "wait", side_effect=finish) as pause:
            self.assertEqual(t.turn(), 210)
            pause.assert_called_once()
            self.assertEqual(t.turn(), 210)
            pause.assert_called_once()

    def test_hidden_final_turn_does_not_wait_forever_or_past_failure(self):
        for hidden, record, maximum in [(False, b"", 0), (True, b"CIVVISLAB wait failed icon\n", 0),
                                        (True, b"", 2)]:
            t = self.trial
            t.first, t.until, t.hide_hud, t.marks = 1, 1, hidden, {}
            t.process = SimpleNamespace(pid=7, poll=lambda: None)
            with patch.object(w.lab.Game, "turn", return_value=2), patch.object(w, "process_cpu"), \
                    patch.object(t, "_records", return_value=(record, 0)), patch.object(t, "wait") as pause, \
                    patch.object(w.time, "monotonic", side_effect=[0, 0, 0, 1, 10]):
                self.assertEqual(t.turn(), 2)
                self.assertEqual(pause.call_count, maximum)

    def test_matched_reloads_the_same_bytes_in_both_trials_and_verifies_draw(self):
        folder = self.root / "opening"
        starts = []
        roster = ["1=jack"]
        raw = b"game bytes"

        def play(game):
            starts.append((game.first, game.until, game.opening))
            game.draw = roster[0]
            if game.first == 1:
                auto = game.root / w.lab.DOCUMENTS / "Saves/Single/auto"
                auto.mkdir(parents=True)
                (auto / "AutoSave_0002.Civ6Save").write_bytes(raw)
            return {"timing": {"rounds_cpu_s": 2}}

        def compare(size="MAPSIZE_DUEL"):
            return w.matched(folder, self.root / "stage", size, "site", w.RULESETS[0], 5)

        with patch.object(w.Trial, "exercise", play), patch.object(w.lab, "leave_seat"):
            self.assertEqual(compare()["opening_sha256"], hashlib.sha256(raw).hexdigest())
            compare()
            self.assertEqual(starts, [(1, 3, None), (2, 6, raw), (2, 6, raw)])
            with self.assertRaisesRegex(ValueError, "settings"):
                w.matched(folder, self.root / "stage", "MAPSIZE_DUEL", "site", w.RULESETS[0], 5, live_rules=True)
            with self.assertRaisesRegex(ValueError, "settings"):
                w.matched(folder, self.root / "stage", "MAPSIZE_DUEL", "site", w.RULESETS[0], 5, modes=w.MODES[:1])
            with self.assertRaisesRegex(ValueError, "settings"):
                w.matched(folder, self.root / "stage", "MAPSIZE_DUEL", "site", w.RULESETS[0], 5, no_bonuses=True)
            roster[0] = "1=siege"
            with self.assertRaisesRegex(ValueError, "assignment"):
                compare()
            with self.assertRaisesRegex(ValueError, "settings"):
                compare("MAPSIZE_TINY")
            (folder / "AutoSave_0002.Civ6Save").write_bytes(b"changed")
            with self.assertRaisesRegex(ValueError, "different opening"):
                compare()
            self.assertEqual(len(starts), 4)

    def test_late_matched_opening_is_the_second_round_even_when_turn_one_is_skipped(self):
        folder = self.root / "late"
        starts = []

        def play(game):
            if game.number == 1:
                game.first, game.until = 208, 210
                auto = game.root / w.lab.DOCUMENTS / "Saves/Single/auto"
                auto.mkdir(parents=True)
                (auto / "AutoSave_0209.Civ6Save").write_bytes(b"late")
            starts.append((game.first, game.until, game.opening, game.map_script, game.start_era))
            return {"timing": {}}

        def compare(era="ERA_INFORMATION", script="InlandSea.lua"):
            return w.matched(folder, self.root / "stage", "MAPSIZE_DUEL", "siege", w.RULESETS[0], 3,
                             map_script=script, start_era=era)

        with patch.object(w.Trial, "exercise", play), patch.object(w.lab, "leave_seat"):
            compare()
            compare()
            self.assertEqual(starts, [(208, 210, None, "InlandSea.lua", "ERA_INFORMATION")]
                             + [(209, 211, b"late", "InlandSea.lua", "ERA_INFORMATION")] * 2)
            for mismatch in (dict(era="ERA_ANCIENT"), dict(era="ERA_MODERN"), dict(script="Continents.lua")):
                with self.assertRaisesRegex(ValueError, "settings"):
                    compare(**mismatch)
            self.assertEqual(len(starts), 3)

    def test_no_bonuses_requires_all_civvis_and_a_second_observation(self):
        for turns, lineup in [(4, "split"), (1, "site")]:
            with self.assertRaisesRegex(ValueError, "all CIVVIS"):
                w.Trial(self.root, "MAPSIZE_TINY", lineup, w.RULESETS[0], turns, no_bonuses=True)

    def test_only_traced_no_bonus_games_request_sight_receipts(self):
        import workshop_live_replay

        stage = self.root / "stage"
        stage.mkdir()
        for fair, native in ((True, None), (False, self.root / "worker"), (True, self.root / "worker")):
            game = w.Trial(stage, "MAPSIZE_DUEL", "site", w.RULESETS[0], 3,
                           native=native, no_bonuses=fair)
            mods = game.root / w.lab.DOCUMENTS / "Mods"

            def home(*_, **__):
                mods.mkdir(parents=True)

            with (patch.object(w, "available"), patch.object(w.lab, "make_home", home),
                  patch.object(w.lab, "install_mods"), patch.object(w, "gate_human"),
                  patch.object(w, "tested_files"), patch.object(workshop_live_replay, "instrument") as tap):
                game.prepare()
            if native:
                tap.assert_called_once_with(self.root, mods / "CivvisRivals", stage, check_sight=fair,
                                            independent=False, last_seen=False)
            else:
                tap.assert_not_called()
            w.shutil.rmtree(game.root)

    def test_experiments_require_both_checks_and_cannot_qualify_a_release(self):
        import workshop_coverage
        import workshop_live_replay

        stage, worker = self.root / "stage", self.root / "worker"
        stage.mkdir()
        for fair, native in ((True, None), (False, worker)):
            with self.assertRaisesRegex(ValueError, "independent rivals"):
                w.Trial(stage, "MAPSIZE_TINY", "site", w.RULESETS[0], 3, native=native,
                        no_bonuses=fair, independent_seats=True)
            with self.assertRaisesRegex(ValueError, "tile memory"):
                w.Trial(stage, "MAPSIZE_TINY", "site", w.RULESETS[0], 3, native=native,
                        no_bonuses=fair, last_seen=True)
        game = w.Trial(stage, "MAPSIZE_TINY", "site", w.RULESETS[0], 3, native=worker,
                       no_bonuses=True, independent_seats=True, last_seen=True)
        mods = game.root / w.lab.DOCUMENTS / "Mods"
        signed = dict(package_sha256="a" * 64, native_sha256="b" * 64)

        def home(*_, **__):
            mods.mkdir(parents=True)

        with (patch.object(w, "available"), patch.object(w.lab, "make_home", home),
              patch.object(w.lab, "install_mods"), patch.object(w, "gate_human"),
              patch.object(w, "tested_files", return_value=signed.copy()),
              patch.object(workshop_live_replay, "instrument") as tap):
            game.prepare()
        tap.assert_called_once_with(self.root, mods / "CivvisRivals", stage, check_sight=True,
                                    independent=True, last_seen=True)
        self.assertEqual(game.tested, dict(signed, independent_seats=True, last_seen=True))
        for experiment in (game.tested, dict(signed, independent_seats=True), dict(signed, last_seen=True)):
            with self.assertRaisesRegex(ValueError, "another Workshop package"):
                workshop_coverage.coverage([dict(tested=experiment, replay={})], signed, "build")

    def test_last_sightings_uses_the_packaged_controller_without_an_extra_filter(self):
        import workshop_live_replay

        stage = self.root / "stage"
        stage.mkdir()
        (stage / "CivvisSetup.sql").write_bytes(b"CIVVIS_LAST_SEEN")
        with self.assertRaisesRegex(ValueError, "setup and controller"):
            w.packaged_memory(stage)
        (stage / "CivvisSoloBody.lua").write_bytes(b"CIVVIS_LAST_SEEN")
        game = w.Trial(stage, "MAPSIZE_DUEL", "siege", w.RULESETS[0], 3,
                       native=self.root / "worker", no_bonuses=True, last_seen=True)
        mods = game.root / w.lab.DOCUMENTS / "Mods"

        def home(*_, **__):
            mods.mkdir(parents=True)

        with (patch.object(w, "available"), patch.object(w.lab, "make_home", home),
              patch.object(w.lab, "install_mods") as install, patch.object(w, "gate_human"),
              patch.object(w, "tested_files", return_value={}),
              patch.object(workshop_live_replay, "instrument") as tap):
            game.prepare()
        self.assertIs(install.call_args.args[-1]["GameValues"]["CIVVIS_LAST_SEEN"], True)
        tap.assert_called_once_with(self.root, mods / "CivvisRivals", stage, check_sight=True,
                                    independent=False, last_seen=False)
        self.assertEqual(game.tested, {"last_seen": True, "packaged_memory": True})
        log = self.root / "Automation.log"
        for lines in ("", "false", "true\nCIVVISLAB memory false"):
            log.write_text("CIVVISLAB memory " + lines + "\n")
            with self.assertRaisesRegex(ValueError, "last sightings"):
                w.check_memory_setting(log)
        log.write_text("CIVVISLAB memory true\nCIVVISLAB memory true\n")
        w.check_memory_setting(log)

    def test_private_human_never_polls_an_app_orders_database(self):
        stage = self.root / "stage"
        stage.mkdir()
        for first in (1, 2):
            game = w.Trial(stage, "MAPSIZE_DUEL", "site", w.RULESETS[0], 3,
                           first=first, opening=b"saved" if first > 1 else None)

            def home(*_, **__):
                for folder in ("Mods", "Saves/Single"):
                    (game.root / w.lab.DOCUMENTS / folder).mkdir(parents=True)

            with (patch.object(w, "available"), patch.object(w.lab, "make_home", home),
                  patch.object(w.lab, "install_mods") as install, patch.object(w, "gate_human"),
                  patch.object(w, "tested_files")):
                game.prepare()
            _, _, config, front = install.call_args.args
            self.assertIsNone(config["OrdersDb"])
            self.assertNotIn("OrdersDb", front)
            w.shutil.rmtree(game.root)

    def test_the_hosted_game_gets_every_requested_mode(self):
        modes = ["GAMEMODE_HEROES", "GAMEMODE_BARBARIAN_CLANS", "GAMEMODE_HEROES"]
        for live, wanted in ((False, ()), (True, modes)):
            game = w.Trial(self.root / "stage", "MAPSIZE_DUEL", "site", w.RULESETS[0], 2, modes=wanted,
                           live_rules=live, no_bonuses=live, hide_hud=live,
                           map_script="InlandSea.lua", start_era="ERA_INFORMATION")

            def home(*_, **__):
                (game.root / w.lab.DOCUMENTS / "Mods").mkdir(parents=True)

            def stop(root, arm, config, front):
                given = {key for key, on in config["GameModes"].items() if on}
                self.assertEqual(given, set(wanted))
                self.assertEqual({key for key in front["GameValues"] if key.startswith("GAMEMODE_")}, set(wanted))
                self.assertEqual(front["GameValues"]["CIVVIS_LINEUP"], "site")
                self.assertIs(front["GameValues"]["CIVVIS_LIVE_RULES"], live)
                self.assertIs(front["GameValues"].get("CIVVIS_HIDE_HUD"), True if live else None)
                self.assertEqual(front["Difficulty"], "DIFFICULTY_PRINCE")
                if live:
                    self.assertEqual(front["GameValues"]["CIVVIS_BONUSES"], "fair4")
                    self.assertIs(front["GameValues"]["CIVVIS_OPEN_BOOK"], False)
                    self.assertIs(front["GameValues"]["CIVVIS_SHOW_STRATEGIES"], False)
                else:
                    self.assertNotIn("CIVVIS_BONUSES", front["GameValues"])
                self.assertEqual(front["MapScript"], "InlandSea.lua")
                self.assertEqual(front["StartEra"], "ERA_INFORMATION")
                self.assertIn("GameConfiguration.SetStartEra(cfg.StartEra)", w.lab.MENU)
                raise RuntimeError("far enough")

            with patch.object(w, "available"), patch.object(w.lab, "make_home", home), \
                    patch.object(w.lab, "install_mods", stop), self.assertRaisesRegex(RuntimeError, "far enough"):
                game.prepare()
            w.shutil.rmtree(game.root)
        self.assertNotIn("GAMEMODE_RANDOM", w.MODES)
        self.assertEqual(len(w.MODES), 8)

    def test_late_start_tracks_the_host_turn_on_a_fresh_game_and_on_reload(self):
        def trial(first, last):
            return w.Trial(self.root / "stage", "MAPSIZE_DUEL", "siege", w.RULESETS[0], last,
                           first=first, start_era="ERA_INFORMATION")

        new, loaded = trial(1, 4), trial(210, 211)
        with patch.object(w.lab.Game, "turn", side_effect=[-1, 208, 209, 210, 211]):
            self.assertEqual([new.turn() for _ in range(3)], [-1, 208, 209])
            self.assertEqual([loaded.turn() for _ in range(2)], [210, 211])
        self.assertEqual((new.first, new.until), (208, 211))
        self.assertEqual((loaded.first, loaded.until), (210, 211))

    def test_board_requires_observed_era_origin_and_edges_even_after_reload(self):
        log = self.root / "Automation.log"
        game = w.Trial(self.root / "stage", "MAPSIZE_DUEL", "siege", w.RULESETS[0], 211, first=210,
                       map_script="InlandSea.lua", start_era="ERA_INFORMATION")
        human = dict(map="InlandSea.lua", size="MAPSIZE_DUEL", walled=True,
                     start_era="ERA_INFORMATION", players=2, speed="GAMESPEED_ONLINE", victories={"conquest": True})
        good = "CIVVISLAB board 208 ERA_INFORMATION false false\n"
        log.write_text(good * 2, encoding="utf-8")
        self.assertEqual(game.board(log, human)["origin"], 208)
        self.assertFalse(game.board(log, human)["quick_turns"])
        log.write_text(good.replace("false false", "false true"), encoding="utf-8")
        self.assertTrue(game.board(log, human)["quick_turns"])
        for changed in (dict(map="Continents.lua"), dict(size="MAPSIZE_SMALL"), dict(walled=None),
                        dict(players=3), dict(start_era="ERA_ANCIENT"), dict(speed="?"), dict(victories={})):
            with self.assertRaisesRegex(ValueError, "board"):
                game.board(log, human | changed)
        for wrong in ("", good + good.replace("208", "209"), good.replace("208", "1"),
                      good.replace("INFORMATION", "ANCIENT"), good.replace("false", "true")):
            log.write_text(wrong, encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "board"):
                game.board(log, human)

    def test_controller_and_planner_must_observe_the_same_board_and_relative_rounds(self):
        board = dict(origin=208, map="InlandSea.lua", walled=True, start_era="ERA_INFORMATION",
                     players=2, speed="GAMESPEED_ONLINE", victories={"conquest": True, "religious": False})
        report = dict(board=board, size="MAPSIZE_DUEL", first=210, last=211,
                      ruleset=w.RULESETS[0], modes=["GAMEMODE_HEROES"])
        who = dict(kind="seat", local_player=1, map=board["map"], walled=True, size=report["size"],
                   ruleset=report["ruleset"], modes=report["modes"], computer=True, is_human=True,
                   players=2, speed=board["speed"], start_era=board["start_era"], victories=board["victories"],
                   replan_frames=True, replan_frame_limit=2, moves_at_turn_start=True, tile_delta=True,
                   order_queue=True, settler_escort_sync=True)

        def observed(seat, turns, frames=None):
            stream = []
            for index, t in enumerate(turns):
                prefix = [dict(seat=1, turn=t, frame=frames[index] if frames else 0)]
                if not index and seat:
                    prefix.append(seat)
                prefix.append(dict(kind="state", turn=t))
                stream.append((b"".join(json.dumps(e).encode() + b"\n" for e in prefix), b"reply"))
            w.check_board(1, stream, report)

        observed(who, [3, 4])
        observed(who, [3, 3, 3, 3, 4], [0, 1, 2, 3, 0])  # A contact can open an extra frame.
        for frames in ([0, 2, 0], [1, 2, 0], [0, 1, 1], [0, 0, 0], [0, True, 0]):
            with self.subTest(frames=frames), self.assertRaisesRegex(ValueError, "frame"):
                observed(who, [3, 3, 4], frames)
        for key in ("computer", "tile_delta", "replan_frames", "order_queue", "moves_at_turn_start",
                    "settler_escort_sync", "replan_frame_limit"):
            for value in (False, None, 1):
                with self.subTest(key=key, value=value), self.assertRaisesRegex(ValueError, "planning"):
                    observed(who | {key: value}, [3, 4])
        for changed in ({"modes": []}, {"local_player": 2}, {"walled": False}, {"map": "Continents.lua"},
                        {"ruleset": "RULESET_STANDARD"}, {"size": "MAPSIZE_SMALL"}, {"players": 3},
                        {"speed": "GAMESPEED_STANDARD"}, {"victories": {"conquest": False}},
                        {"start_era": "ERA_ANCIENT"}):
            with self.assertRaisesRegex(ValueError, "board"):
                observed(who | changed, [3, 4])
        for turns in ([210, 211], [1, 2], [4, 3], [3]):
            with self.assertRaisesRegex(ValueError, "round"):
                observed(who, turns)
        with self.assertRaisesRegex(ValueError, "board"):
            observed(None, [3, 4])

        # Identical policy-only replies do not exercise the opening.
        report.update(first=208, last=209)
        first = (b'{"seat":1,"turn":1,"frame":0}\n' + json.dumps(who).encode() + b"\n",
                 b"1\t0\t1\ncombat_policy\t\tdefend\t\t\n")
        second = b'{"seat":1,"turn":2,"frame":0}\n'
        with self.assertRaisesRegex(ValueError, "no opening"):
            w.check_board(1, [first, (second, b"2\t0\t0\n")], report)
        for order in (b"unit\t12\tFOUND_CITY", b"produce\t7\tUNIT_SCOUT"):
            w.check_board(1, [first, (second, b"2\t0\t1\n" + order + b"\t\t\n")], report)

    def test_handoff_profiles_enable_a_silent_mixer_and_keep_distinct_volumes(self):
        app = self.root / "AppOptions.txt"
        user = self.root / "UserOptions.txt"
        sound = self.root / "SoundOpts.txt"
        app.write_text("EnableAudio 0\n")
        user.write_text("ShowMapYields 0\n")
        sound.write_text("Master Volume 99\nMusic Volume 99\nMute Focus 1\nSFX Volume 99\n"
                         "Speech Volume 99\nAmbience Volume 99\n")
        for fresh in (True, False):
            w.handoff_options(self.root, fresh)
            self.assertEqual(user.read_text(), f"ShowMapYields {int(fresh)}\n")
            self.assertEqual(app.read_text(), "EnableAudio 1\n")
            self.assertEqual(sound.read_text(), "Master Volume 0\nMusic Volume 0\nMute Focus 1\nSFX Volume 73\n"
                                              "Speech Volume 61\nAmbience Volume 42\n")
        sound.write_text(sound.read_text().replace("Master Volume", "unknown"))
        with self.assertRaisesRegex(RuntimeError, "sound options"):
            w.handoff_options(self.root, True)

    def test_trace_repeats_the_requested_rounds_and_era(self):
        trials = []

        def play(trial):
            trials.append((trial.first, trial.until, trial.start_era, trial.check_handoffs, trial.trace_mixer))
            self.assertEqual(trial.hide_hud, "--hide-hud" in sys.argv)
            return {"board": "unchanged"}

        argv = ["workshop_trial.py", "stage", "--map-size", "MAPSIZE_HUGE", "--turns", "5",
                "--start-era", "ERA_INFORMATION", "--reload", "--check-handoffs"]
        self.enterContext(patch.object(sys, "argv", argv))
        self.enterContext(patch.object(sys, "platform", "darwin"))
        self.enterContext(patch.object(w.signal, "signal"))
        self.enterContext(patch.object(w, "verify"))
        profile = self.enterContext(patch.object(w, "profile"))
        profile.return_value.__enter__.return_value = None
        self.enterContext(patch.object(w.Trial, "exercise", play))
        self.enterContext(patch("builtins.print"))
        w.main()
        self.assertEqual(trials, [(1, 5, "ERA_INFORMATION", True, False),
                                  (4, 5, "ERA_INFORMATION", True, False),
                                  (1, 5, "ERA_INFORMATION", True, True)])
        profile.reset_mock()
        argv.extend(["--hide-hud", "--shared-lab"])
        w.main()
        self.assertEqual(trials[:3], trials[3:])
        self.assertEqual([c.args for c in profile.call_args_list], [(True,), (True,)])

    def test_trace_renders_moves_and_combat_at_normal_speed(self):
        app = self.root / "AppOptions.txt"
        user = self.root / "UserOptions.txt"
        sound = self.root / "SoundOpts.txt"
        graphics = self.root / "GraphicsOptions.txt"
        app.write_text("EnableAudio 0\n")
        user.write_text("ShowMapYields 0\nQuickCombat 1\nQuickMovement 1\n")
        graphics.write_text("UIOnlyRendering 1\n")
        sound.write_text("Master Volume 99\nMusic Volume 99\nMute Focus 1\nSFX Volume 99\n"
                         "Speech Volume 99\nAmbience Volume 99\n")
        w.handoff_options(self.root, True, animate=True)
        self.assertEqual(user.read_text(), "ShowMapYields 1\nQuickCombat 0\nQuickMovement 0\n")
        self.assertEqual(graphics.read_text(), "UIOnlyRendering 0\n")
        graphics.write_text("Other 1\n")
        with self.assertRaisesRegex(RuntimeError, "world rendering"):
            w.handoff_options(self.root, True, animate=True)

    def test_animations_are_chosen_in_the_disposable_copy_alone(self):
        script = self.root / "mark.lua"
        for mode in ("normal", "fast", "skip"):
            script.write_text("a()\nhurry.choose(got and value);\nb()\n")
            w.set_animations(script, mode)
            self.assertEqual(script.read_text(), f'a()\nhurry.choose("{mode}");\nb()\n')
        # An older build plays them normally and can be timed like that, but not otherwise.
        script.write_text("a()\n")
        w.set_animations(script, "normal")
        self.assertEqual(script.read_text(), "a()\n")
        with self.assertRaisesRegex(ValueError, "no setting"):
            w.set_animations(script, "fast")
        # The line this replaces is the one in the mod.
        mark = Path(w.__file__).parent / "civ6_control/mod/CivvisSoloMark.lua"
        self.assertEqual(mark.read_bytes().count(b"hurry.choose(got and value);"), 1)
        with self.assertRaisesRegex(ValueError, "own clock"):
            w.Trial(self.root / "stage", "MAPSIZE_DUEL", "site", w.RULESETS[0], 1, animations="fast")
        game = w.Trial(self.root / "stage", "MAPSIZE_DUEL", "site", w.RULESETS[0], 1, animations="fast", clock=1)
        self.assertEqual(game.animations, "fast")

    def test_animation_report_says_whether_the_clock_ran_faster(self):
        log = self.root / "Automation.log"
        line = "CIVVIS_SOLO animations seconds=1.20 shown=3.58 works=true\n"
        log.write_text("CIVVIS_SOLO .\n" + line)
        self.assertEqual(w.animation_report(log, "fast"), dict(mode="fast", vsync=True, works=True, seconds=1.2, shown=3.58))
        for mode, text in (("normal", line), ("skip", line), ("fast", line + line)):
            log.write_text(text)
            with self.assertRaisesRegex(ValueError, "unexpected measurements"):
                w.animation_report(log, mode)
        log.write_text(line.replace("true", "false"))
        self.assertIs(w.animation_report(log, "fast")["works"], False)
        log.write_text("CIVVIS_SOLO .\n")
        self.assertEqual(w.animation_report(log, "fast"), dict(mode="fast", vsync=True, works=None))
        self.assertEqual(w.animation_report(log, "skip", False), dict(mode="skip", vsync=False))

    def test_animations_are_drawn_as_a_person_has_them(self):
        files = {"UserOptions.txt": "QuickCombat 1\nQuickMovement 1\n", "GraphicsOptions.txt": "UIOnlyRendering 1\nVSync 0\n",
                 "AppOptions.txt": "TickIntervalInMS 5\nMaxJobThreads 1\n"}
        for vsync in (True, False):
            for name, text in files.items():
                (self.root / name).write_text(text)
            w.show_map(self.root, vsync)
            self.assertEqual({name: (self.root / name).read_text() for name in files},
                             {"UserOptions.txt": "QuickCombat 0\nQuickMovement 0\n",
                              "GraphicsOptions.txt": f"UIOnlyRendering 0\nVSync {int(vsync)}\n",
                              "AppOptions.txt": "TickIntervalInMS 0\nMaxJobThreads 1\n"})
        (self.root / "GraphicsOptions.txt").write_text("VSync 0\n")
        with self.assertRaisesRegex(RuntimeError, "UIOnlyRendering"):
            w.show_map(self.root, True)

    def lua51(self):
        try:
            from lupa.lua51 import LuaRuntime
        except ImportError:
            self.skipTest("needs lupa.lua51")
        return LuaRuntime()

    def handoff_lua(self):
        lua = self.lua51()
        lua.execute("""
            ExposedMembers = {CivvisSoloOpen={seat=2}, CivvisTimeScale=2}
            Game = {GetLocalPlayer=function() return 0 end, GetLocalObserver=function() return 0 end}
            UILens = {CreateLensLayerHash=function(n) return n end, IsLayerOn=function() return false end}
            UserConfiguration = {ShowMapYield=function() return false end,
                                 IsQuickMovement=function() return quickMoves end,
                                 IsQuickCombat=function() return quickCombat end}
            Options = {SetAudioOption=function(_,_,n) volume=n end,
                       GetGraphicsOption=function(group,key)
                           assert(group == "Debug" and key == "UIOnlyRendering")
                           return uiOnly
                       end}
            Automation = {Log=function(line) log=log..line end}
            LuaEvents = {ProductionPanel_Close={Add=function(f) closed=f end}}
            UIManager = {GetScreenSizeVal=function() return 1920, 1080 end}
            groups = {}
            for _,name in ipairs({"HUD", "TopLevelHUD", "PartialScreens", "WorldViewControls"}) do
                groups["/InGame/"..name] = {
                    GetAlpha=function() return alpha end,
                    IsHidden=function(self) return self.hidden == true end,
                    GetOffsetX=function(self) return self.x or 8 end,
                    GetOffsetY=function(self) return self.y or -4 end
                }
            end
            ContextPtr = {SetUpdate=function(_,f) tick=f end,
                          LookUpControl=function(_,path) return groups[path] end}
        """)
        return lua

    def test_trace_observes_both_edges_of_the_actual_update(self):
        lua = self.handoff_lua()
        script = self.root / "controller.lua"
        script.write_text("""ContextPtr:SetUpdate(function(dt)
            alpha=dt
            if changePlayback then changePlayback() end
            if mute then Options.SetAudioOption("Sound", "SFX Volume", 0, 0) end
        end)""")
        w.trace_controller(script)
        lua.execute(script.read_text())
        lua.execute('log=""; alpha=1; quickMoves=true; quickCombat=false; tick(1); '
                    'quickMoves=false; quickCombat=true; tick(1); quickCombat=false; '
                    'uiOnly=1; tick(1); uiOnly=0; tick(1); tick(0); tick(1); mute=true; tick(1)')
        self.assertEqual(lua.globals().log.splitlines(), [
            "CIVVISLAB frame playback changed", "CIVVISLAB frame playback changed", "CIVVISLAB frame playback changed",
            "CIVVISLAB playback normal",
            "CIVVISLAB frame 2 500.000", "CIVVISLAB frame interrupted", "CIVVISLAB frame interrupted",
            "CIVVISLAB mixer Sound SFX Volume", "CIVVISLAB frame 2 500.000"])
        self.assertEqual(lua.globals().volume, 0)

        # A settings change after the initial check can shorten the exact
        # animation the trial must exercise. Catch either edge of the update.
        for setting, invalid, valid in (("quickMoves", "true", "false"), ("quickCombat", "true", "false"),
                                        ("uiOnly", "1", "0")):
            with self.subTest(setting=setting):
                lua.execute(f'log=""; mute=false; changePlayback=function() {setting}={invalid} end; tick(1); '
                            f'changePlayback=function() {setting}={valid} end; tick(1); tick(1)')
                self.assertEqual(lua.globals().log.splitlines(), [
                    "CIVVISLAB frame playback changed", "CIVVISLAB frame playback changed",
                    "CIVVISLAB frame 2 500.000"])

        # The default wait must leave each group on the screen. Moving a
        # group offscreen does not change its alpha or visibility flag.
        for group, prop, value in (("HUD", "hidden", "true"), ("HUD", "y", "30000"),
                                   ("TopLevelHUD", "x", "-1920"), ("PartialScreens", "y", "-1080"),
                                   ("WorldViewControls", "x", "1920")):
            with self.subTest(group=group, prop=prop):
                lua.execute(f'log=""; local g=groups["/InGame/{group}"]; '
                            f'changePlayback=function() g.{prop}={value} end; tick(1); '
                            f'changePlayback=function() g.{prop}=nil end; tick(1); tick(1)')
                self.assertEqual(lua.globals().log.splitlines(), [
                    "CIVVISLAB frame interrupted", "CIVVISLAB frame interrupted", "CIVVISLAB frame 2 500.000"])

        lua.execute('log=""; closed(); ExposedMembers.CivvisSoloOpen=nil; closed(); '
                    'ExposedMembers.CivvisSoloHandoff={}; closed()')
        self.assertEqual(lua.globals().log.splitlines(), ["CIVVISLAB production closed"] * 2)

    def test_hidden_wait_restores_only_once_and_only_when_the_player_can_act(self):
        lua = self.handoff_lua()
        lua.execute("""
            alpha=1; log=""; player=0; icons=true; option=true
            GameConfiguration = {GetValue=function(key) assert(key=="CIVVIS_HIDE_HUD"); return option end}
            Players = {[0]={IsTurnActive=function() return active end}}
            UI = {GetElapsedTime=function() return 5.25 end}
            Game.GetLocalPlayer=function() return player end
            Options.GetAudioOption=function(_,key)
                return ({["SFX Volume"]=73,["Ambience Volume"]=42,["Speech Volume"]=61})[key]
            end
            Events = {LocalPlayerChanged={Add=function(f) change=f end},
                      LocalPlayerTurnBegin={Add=function(f) begin=f end},
                      GameCoreEventPublishComplete={Add=function(f) publish=f end}}
            LuaEvents = {CivvisControlPulse={Add=function(f) pulse=f end}}
            UserConfiguration.ShowMapYield=function() return setting end
            UILens.IsLayerOn=function(name) return name=="Yield_Icons" and icons end
            function cover()
                icons=false; active=false; ExposedMembers.CivvisSoloOpen={seat=1}
                for _,group in pairs(groups) do group.y=30000 end
            end
            function switch(seat)
                ExposedMembers.CivvisSoloViewer=0; alpha=0; player=seat; change()
                player=0; alpha=1; ExposedMembers.CivvisSoloViewer=nil; change()
            end
            function restore(after)
                active=true; ExposedMembers.CivvisSoloOpen=nil; icons=setting
                for _,group in pairs(groups) do group.y=-4 end
                if after then pulse() else begin() end
            end
        """)
        lua.execute(w.WAIT_OBSERVER + w.HANDOFF_OBSERVER)
        log = self.root / "Automation.log"
        for yields in (True, False):
            lua.globals().setting = yields
            lua.execute('log=""; cover(); switch(1); publish(); switch(2); restore()')
            good = lua.globals().log
            # The game keeps the last record until it has another.
            log.write_text("".join(good.splitlines(keepends=True)[:-1]))
            self.assertEqual(w.handoff_report(log, [1, 2], yields, hide_hud=True)["hidden_waits"], 1)
            # The turn event can run before the Workshop's listener. With
            # no more commands the next pulse sees the restored offsets.
            lua.execute('log=""; cover(); switch(1); switch(2); active=true; begin(); restore(true); pulse()')
            self.assertEqual(lua.globals().log, good)
            with self.assertRaises(ValueError):
                w.handoff_report(log, [1, 2], yields)
            for bad in (good.replace("CIVVISLAB wait restored\n", ""),
                        good.replace("CIVVISLAB wait covered\n", ""),
                        good.replace("CIVVISLAB handoff 2", "CIVVISLAB wait restored\nCIVVISLAB handoff 2")):
                log.write_text(bad)
                with self.assertRaises(ValueError):
                    w.handoff_report(log, [1, 2], yields, hide_hud=True)
        for fault, reason in (('groups["/InGame/PartialScreens"].y=0', "PartialScreens moved separately"),
                              ('icons=true', "yield icons visible"), ('option=false', "option missing"),
                              ('for _,group in pairs(groups) do group.y=0 end', "HUD visible before human turn")):
            with self.subTest(fault=fault):
                lua.execute('log=""; cover(); switch(1); '+fault+'; publish(); option=true; restore()')
                self.assertIn("CIVVISLAB handoff error", lua.globals().log)
                log.write_text(lua.globals().log)
                with self.assertRaisesRegex(ValueError, reason):
                    w.handoff_report(log, [1, 2], False, hide_hud=True)

    def test_hidden_wait_checks_the_gap_between_rivals_on_every_draw(self):
        lua = self.handoff_lua()
        script = self.root / "controller.lua"
        script.write_text("ContextPtr:SetUpdate(function(dt) cover() end)")
        w.trace_controller(script, hide_hud=True)
        lua.execute(script.read_text())
        lua.execute("""
            GameConfiguration={GetValue=function() return 1 end}
            Players={[0]={IsTurnActive=function() return false end}}
            function cover() for _,group in pairs(groups) do group.y=30000 end end
            log=""; alpha=1; uiOnly=0; quickMoves=false; quickCombat=false
            tick(1); ExposedMembers.CivvisSoloOpen=nil; tick(1)
        """)
        self.assertIn("CIVVISLAB frame 2 500.000", lua.globals().log)
        self.assertNotIn("interrupted", lua.globals().log)
        lua.execute('groups["/InGame/HUD"].y=20; tick(1)')
        self.assertIn("CIVVISLAB frame interrupted", lua.globals().log)

    def test_trace_catches_one_muted_bus_or_one_bad_frame(self):
        script = self.root / "CivvisSoloMark.lua"
        script.write_bytes(b"ContextPtr:SetUpdate(function(dt)\nend)\n")
        w.trace_controller(script)
        self.assertIn(b"pcall(checkFrame)", script.read_bytes())
        self.assertIn(b"originalOptions.SetAudioOption", script.read_bytes())
        script.write_bytes(b"unexpected update")
        with self.assertRaisesRegex(ValueError, "trace"):
            w.trace_controller(script)

        log = self.root / "Automation.log"
        frame = "CIVVISLAB frame 1 12.250\n"
        away = "CIVVISLAB handoff 1 true 0 0 false false 73 42 61 8.123\n"
        home = "CIVVISLAB handoff 0 true nil 1 true false 73 42 61 8.123\n"
        playback = "CIVVISLAB playback normal\n"
        good = playback + frame + away + home + "CIVVISLAB frame 1 103.000\n"
        log.write_text(good)
        trace = w.handoff_report(log, [1], True, trace=True)
        self.assertEqual(trace["checked_frames"], 2)
        self.assertEqual(trace["mixer_writes"], 0)
        self.assertEqual(trace["production_closes"], 0)
        self.assertIs(trace["normal_playback"], True)
        with self.assertRaisesRegex(ValueError, "playback"):
            log.write_text(good.removeprefix(playback))
            w.handoff_report(log, [1], True, trace=True)
        with self.assertRaisesRegex(ValueError, "playback"):
            log.write_text(good + "CIVVISLAB frame playback changed\n")
            w.handoff_report(log, [1], True, trace=True)
        self.assertEqual(trace["frame_ms"], dict(p95=103, p99=103, maximum=103, over_100=1))
        alone = "CIVVIS_SOLO close human=false seat=1 turn=8 why=agent presses=0 quiet\n"
        log.write_text(playback + frame + alone)
        self.assertEqual(w.handoff_report(log, [1], True, trace=True)["checked_frames"], 1)
        for bad in (away + home, away + frame + home, playback + alone,
                    good.replace(frame, "CIVVISLAB frame 2 9.000\n"),
                    good + "CIVVISLAB frame error\n", good + "CIVVISLAB frame interrupted\n",
                    good + "CIVVISLAB production closed\n",
                    good + "CIVVISLAB mixer Sound SFX Volume 0 0 0 nil\n",
                    frame + "CIVVISLAB mixer Sound Music Volume 80 1 0 true\n" + away + home,
                    good.replace("73 42 61", "0 0 0")):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                log.write_text(bad)
                w.handoff_report(log, [1], True, trace=True)

    def test_handoffs_cover_each_rival_and_restore_the_original_ui(self):
        self.write_controller_manifest()
        target = self.root / "Agent.lua"
        target.write_bytes((w.install.MOD_SOURCE / "CivvisControlAgent.lua").read_bytes())
        w.gate_human(self.root, 4, handoffs=True)
        self.assertIn(w.HANDOFF_OBSERVER, target.read_text(encoding="utf-8"))
        log = self.root / "Automation.log"
        away = "CIVVISLAB handoff 1 true 0 0 false false 73 42 61 4.5\n"
        home = "CIVVISLAB handoff 0 true nil 1 true false 73 42 61 4.5\n"
        good = away + home + (away.replace("1 true", "2 true") + home).replace("4.5", "6.1")
        for enabled in (True, False):
            log.write_text(good if enabled else good.replace("true", "false"))
            self.assertEqual(w.handoff_report(log, [1, 2], enabled),
                             dict(seats=[1, 2], restored=2, without_switch=0, same_frame=True, yields=enabled))
        log.write_text(good * 2)
        self.assertEqual(w.handoff_report(log, [1, 2], True, rounds=2)["restored"], 4)
        log.write_text(good * 2 + away + home)
        with self.assertRaisesRegex(ValueError, "coverage.*seat 1.*expected 2.*observed 3"):
            w.handoff_report(log, [1, 2], True, rounds=2)
        # A turn that ended by itself has no switch to observe, and one with both is a fault.
        alone = "CIVVIS_SOLO close human=false seat=2 turn=8 why=agent presses=0 quiet\n"
        log.write_text(good + away + home + alone)
        report = w.handoff_report(log, [1, 2], True, rounds=2)
        self.assertEqual((report["restored"], report["without_switch"]), (3, 1))
        covered, restored = "CIVVISLAB wait covered\n", "CIVVISLAB wait restored\n"
        quiet = alone + alone.replace("seat=2", "seat=1")
        log.write_text(covered + quiet + restored + covered + away + home.replace("1 true", "1 false") + alone + restored)
        report = w.handoff_report(log, [1, 2], True, rounds=2, hide_hud=True)
        self.assertEqual((report["hidden_waits"], report["without_switch"]), (2, 3))
        for bad in (quiet + covered + restored, covered + alone + restored + away + home):
            log.write_text(bad)
            with self.assertRaises(ValueError):
                w.handoff_report(log, [1, 2], True, hide_hud=True)
        log.write_text(alone + alone.replace("seat=2", "seat=1"))
        self.assertEqual(w.handoff_report(log, [1, 2], True)["restored"], 0)
        for bad in (good + alone, alone, alone + away + home + alone, away + home + alone.replace(" quiet", "")):
            with self.subTest(bad=bad), self.assertRaisesRegex(ValueError, "coverage"):
                log.write_text(bad)
                w.handoff_report(log, [1, 2], True)
        for missing in (good, good + away + home, good + (away + home) * 2):
            log.write_text(missing)
            with self.assertRaisesRegex(ValueError, "coverage"):
                w.handoff_report(log, [1, 2], True, rounds=2)
        for bad in ("", "CIVVISLAB handoff error\n", away + home, good + away,
                    good.replace("true 0 0", "true 0 0.1"), good.replace("false false", "true false"),
                    good.replace("false false", "false true"), good.replace("true 0 0", "true nil 0"),
                    good.replace("73 42 61", "100 100 100"), good.replace("73", "0"),
                    good.replace("true nil", "false nil"), good.replace("nil 1 true", "nil 1 false"),
                    good.replace("nil 1 true", "nil 0.3 true"), good.replace("4.5", "nan"),
                    good.replace("4.5", "4.6", 1), good.replace("4.5", ""), away + good, good + home):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                log.write_text(bad)
                w.handoff_report(log, [1, 2], True)

    def test_simulated_human_stops_after_the_requested_round_in_a_later_era(self):
        self.write_controller_manifest()
        target = self.root / "Agent.lua"
        target.write_bytes((w.install.MOD_SOURCE / "CivvisControlAgent.lua").read_bytes())
        w.gate_human(self.root, 4, relative=True)
        text = target.read_text(encoding="utf-8")
        self.assertIn("GameConfiguration.GetStartTurn()", text)
        self.assertIn("+1<=4", text)
        self.assertIn("CIVVISLAB board ", text)

    def test_opening_never_replaces_an_existing_directory(self):
        with patch.object(w.Trial, "exercise") as play, self.assertRaisesRegex(ValueError, "local trial"):
            w.matched(self.root, self.root / "stage", "MAPSIZE_DUEL", "site", w.RULESETS[0], 5)
        play.assert_not_called()

    def write_controller_manifest(self):
        info = self.root / "CivvisControl.modinfo"
        info.write_bytes((w.install.MOD_SOURCE / info.name).read_bytes())
        return info

    def test_unattended_leader_screen_loads_after_quick_deals(self):
        info = self.write_controller_manifest()
        (self.root / "Agent.lua").write_bytes((w.install.MOD_SOURCE / "CivvisControlAgent.lua").read_bytes())
        rival = self.root / "CivvisRivals.modinfo"
        rival.write_bytes(b"Workshop content")
        w.gate_human(self.root, 3)
        action = ET.parse(info).find(".//ReplaceUIScript[@id='CivvisControlAutoCloseDiplomacyActionView']/Properties")
        self.assertEqual(action.findtext("LuaContext"), "DiplomacyActionView")
        self.assertEqual(action.findtext("LuaReplace"), "CivvisControlAutoClose.lua")
        self.assertEqual([int(n.text) for n in action.findall("LoadOrder")], [w.install.HOTSEAT_LOAD_ORDER])
        self.assertGreater(w.install.HOTSEAT_LOAD_ORDER, 99999)
        self.assertEqual(rival.read_bytes(), b"Workshop content")

    def test_missing_leader_screen_leaves_the_controller_unchanged(self):
        info = self.root / "CivvisControl.modinfo"
        info.write_text("<Mod/>", encoding="utf-8")
        original = (w.install.MOD_SOURCE / "CivvisControlAgent.lua").read_bytes()
        agent = self.root / "Agent.lua"
        agent.write_bytes(original)
        with self.assertRaisesRegex(SystemExit, "leader-screen"):
            w.gate_human(self.root, 3)
        self.assertEqual(agent.read_bytes(), original)
        self.assertEqual(info.read_bytes(), b"<Mod/>")

    def test_simulated_player_never_follows_a_borrowed_seat(self):
        self.write_controller_manifest()
        source = Path(__file__).resolve().parent / "civ6_control/mod/CivvisControlAgent.lua"
        target = self.root / "Agent.lua"
        target.write_bytes(source.read_bytes())
        w.gate_human(self.root, 3)
        text = target.read_text(encoding="utf-8")
        self.assertIn("rivals = true", text)
        self.assertIn("Game.GetLocalPlayer()==0 and (Game.GetCurrentGameTurn() or 0)<=3", text)
        with self.assertRaisesRegex(RuntimeError, "isolate"):
            w.gate_human(self.root, 3)
        target.write_bytes(source.read_bytes())
        (self.root / "Another.lua").write_bytes(source.read_bytes())
        with self.assertRaisesRegex(RuntimeError, "isolate"):
            w.gate_human(self.root, 3)
        self.assertEqual(target.read_bytes(), source.read_bytes())

    def test_compact_controller_is_gated_and_mixed_copies_are_ambiguous(self):
        self.write_controller_manifest()
        agent = self.root / "Agent.lua"
        original = self.root / "Original.lua"
        rendered = w.install.prelude({"RunTag": "trial"}) + w.install.agent_body()
        agent.write_text(rendered, encoding="utf-8")
        original.write_bytes((w.install.MOD_SOURCE / "CivvisControlAgent.lua").read_bytes())
        with self.assertRaisesRegex(RuntimeError, "isolate"):
            w.gate_human(self.root, 7)
        self.assertEqual(agent.read_text(encoding="utf-8"), rendered)
        original.unlink()
        w.gate_human(self.root, 7)
        gated = agent.read_text(encoding="utf-8")
        self.assertIn("rivals = true", gated)
        self.assertIn("Game.GetLocalPlayer()==0 and (Game.GetCurrentGameTurn() or 0)<=7", gated)
        with self.assertRaisesRegex(RuntimeError, "isolate"):
            w.gate_human(self.root, 7)

    def test_expected_seats_include_the_last_player_and_respect_split(self):
        self.assertEqual(w.seats("MAPSIZE_DUEL", "siege"), [1])
        self.assertEqual(w.seats("MAPSIZE_TINY", "split"), [1, 3])
        self.assertEqual(w.seats("MAPSIZE_HUGE", "site"), list(range(1, 12)))

    def test_only_one_item_is_hidden_only_for_the_trial(self):
        item = self.root / w.rivals.PUBLIC_ITEM
        with patch.object(w, "available"), patch.object(w.lab.env, "macos_workshop_dir", return_value=self.root), \
                patch.object(w.lab, "program", return_value=self.root / "Civ6"):
            normal = w.lab.Game(1, self.root, None, 1)
            self.assertEqual(self.trial.launch_command(), normal.launch_command())
            item.mkdir()
            (item / "do-not-touch").write_bytes(b"ok")
            cmd = self.trial.launch_command()
            self.assertEqual(cmd[0], "/usr/bin/sandbox-exec")
            self.assertIn(f"ITEM={item.resolve()}", cmd)
            self.assertIn("deny file-read*", cmd[-2])
            self.assertEqual(normal.launch_command(), [cmd[-1]])
            self.assertEqual((item / "do-not-touch").read_bytes(), b"ok")

    def test_stops_on_other_games_halt_or_recent_keyboard_input(self):
        with patch.object(w.gamelock, "operator_halt_description", return_value="operator halt"), \
                patch.object(w.lab, "seat_taken") as check:
            with self.assertRaisesRegex(RuntimeError, "operator halt"):
                w.available()
            check.assert_not_called()
        with patch.object(w.gamelock, "operator_halt_description", return_value=None), \
                patch.object(w.lab, "seat_taken", return_value="another game") as check, \
                patch.object(w.operator_presence, "hid_idle_seconds", return_value=0):
            with self.assertRaisesRegex(RuntimeError, "another game"):
                w.available()
            check.return_value = None
            with self.assertRaisesRegex(RuntimeError, "desktop"):
                w.available()

    def test_failure_releases_the_lock_and_removes_only_the_private_home(self):
        key = w.lab.SEAT
        with patch.object(w.lab, "leave_seat") as leave, self.assertRaisesRegex(RuntimeError, "failed"), w.profile():
            private = w.lab.LAB
            self.assertNotEqual(private, self.root)
            raise RuntimeError("failed")
        leave.assert_called_once_with()
        self.assertFalse(private.exists())
        self.assertEqual(w.lab.LAB, self.root)
        self.assertEqual(w.lab.SEAT, key)
        self.assertTrue(self.root.is_dir())

    def test_a_profile_inside_a_trial_keeps_the_seat_the_trial_holds(self):
        with patch.object(w.gamelock, "LOCK", self.root / "seat"), \
                patch.object(w.gamelock, "operator_halt", return_value=None), \
                patch.object(w.gamelock, "foreign_run", return_value=None):
            with w.profile():
                self.assertIsNone(w.lab.hold_seat())
                outer = w.lab.LAB
                with w.profile():
                    self.assertNotEqual(w.lab.LAB, outer)
                    self.assertIsNone(w.lab.hold_seat())
                self.assertEqual(w.lab.LAB, outer)
                self.assertTrue(w.gamelock.LOCK.exists(), "the trial still has the seat")
            self.assertFalse(w.gamelock.LOCK.exists())

    def test_lineup_observer_handles_no_property_before_the_first_save(self):
        self.write_controller_manifest()
        target = self.root / "Agent.lua"
        target.write_bytes((w.install.MOD_SOURCE / "CivvisControlAgent.lua").read_bytes())
        w.gate_human(self.root, 3)
        script = target.read_text(encoding="utf-8")
        lua = self.lua51()
        lua.execute("""
            Events = {LocalPlayerTurnBegin={Add=function(fn) observe=fn end}}
            Game = {GetLocalPlayer=function() return 0 end, GetCurrentGameTurn=function() return turn end,
                    GetProperty=function(_, key)
                        assert(key == "CivvisRivalsSite1")
                        if turn == 2 then return "1=holy" end
                    end}
            GameConfiguration = {GetStartEra=function() return 0 end, GetStartTurn=function() return 1 end,
                                 GetValue=function() end}
            GameInfo = {Eras={[0]={EraType="ERA_ANCIENT"}}}
            Map = {IsWrapX=function() return true end}
            ExposedMembers = {CivvisRivalsSite=function() return "1=holy" end}
            log = ""
            Automation = {Log=function(line) log=log..line end}
        """)
        lua.execute(script[script.rindex("Events.LocalPlayerTurnBegin.Add(function()"):])
        lua.execute("for n=1,3 do turn=n observe() end")
        log = self.root / "Automation.log"
        log.write_text(lua.globals().log)
        self.assertIn("CIVVISLAB draw 1 1=holy nil\n", lua.globals().log)
        self.assertEqual(w.draw(log, 1, 2, [1]), "1=holy")
        with self.assertRaisesRegex(ValueError, "disagrees"):
            w.draw(log, 1, 3, [1])

    def test_assigned_observer_checks_the_saved_lane_across_a_gap_in_the_seats(self):
        self.write_controller_manifest()
        target = self.root / "Agent.lua"
        target.write_bytes((Path(__file__).resolve().parent / "civ6_control/mod/CivvisControlAgent.lua").read_bytes())
        w.gate_human(self.root, 3, assigned=True)
        log = self.root / "Automation.log"
        script = target.read_text(encoding="utf-8")
        self.assertIn(w.ASSIGNMENTS, script)
        observe = r"""
Game = {GetLocalPlayer=function() return 0 end, GetCurrentGameTurn=function() return turn end}
Events = {LocalPlayerTurnBegin={Add=function(fn) observe=fn end}}
Automation = {Log=function(row) io.write(row) end}
ExposedMembers = {CivvisSoloPlans={[3]="moonshot", [1]="tourist"}}
local function plan(lane)
    return {GetProperty=function(_,key)
        assert(key=="CivvisRivalsMemory1")
        return "jack|"..lane.."|12|14"
    end}
end
Players = {[1]=plan("tourist"), [3]=plan("moonshot")}
""" + w.ASSIGNMENTS + """
turn=2
observe()
turn=3
observe()
Players[3]=plan("swing")
turn=4
observe()
"""
        if lua_path := w.shutil.which("lua5.1"):
            lines = w.subprocess.check_output([lua_path, "-"], input=observe, text=True)
        else:
            lua = self.lua51()
            output = []
            lua.globals().capture = output.append
            lua.execute("io.write = capture")
            lua.execute(observe)
            lines = "".join(output)
        log.write_text(lines)
        self.assertEqual(w.draw(log, 1, 3, [1, 3], assigned=True), "1=tourist,3=moonshot")
        for first, last, seats in [(2, 4, [1, 3]), (1, 3, [1, 2]), (2, 3, [1, 2, 3]), (5, 5, [1, 3])]:
            with self.assertRaises(ValueError):
                w.draw(log, first, last, seats, assigned=True)
        with self.assertRaises(ValueError):
            w.draw(log, 1, 3, [1, 3])
        log.write_text(lines.replace("assigned", "draw"))
        with self.assertRaises(ValueError):
            w.draw(log, 1, 3, [1, 3], assigned=True)

    def test_in_a_late_start_the_draw_is_due_by_its_second_round(self):
        log = self.root / "Automation.log"
        draw = "CIVVISLAB draw 208 1=jack nil\nCIVVISLAB draw 209 1=jack 1=jack\nCIVVISLAB draw 210 1=jack 1=jack\n"
        log.write_text(draw)
        self.assertEqual(w.draw(log, 208, 210, [1], origin=208), "1=jack")
        log.write_text(draw.replace("209 1=jack 1=jack", "209 1=jack nil"))
        with self.assertRaisesRegex(ValueError, "saved seats"):
            w.draw(log, 208, 210, [1], origin=208)
        self.assertEqual(w.draw(log, 210, 210, [1], origin=208), "1=jack")

    def test_turns_after_the_opening_must_match_the_draw_in_the_save(self):
        log = self.root / "Automation.log"
        hand = "1=jack,2=siege"
        for first in (1, 2):
            lines = [f"CIVVISLAB draw {t} {hand} {hand}" for t in (2, 3)]
            log.write_text("\n".join(lines + lines[-1:]))
            self.assertEqual(w.draw(log, first, 3, [1, 2]), hand)
            for bad in (lines[0], lines[1], lines[0].replace(hand, "1=jack") + "\n" + lines[1],
                        "\n".join(lines).replace(hand, hand + ",corrupt"),
                        lines[0] + "\n" + lines[1].replace("jack", "holy"),
                        lines[0] + "\n" + lines[1].replace("jack", "holy", 1)):
                log.write_text(bad)
                with self.assertRaises(ValueError):
                    w.draw(log, first, 3, [1, 2])

    def test_stopped_or_early_games_cannot_produce_a_report(self):
        with patch.object(self.trial, "play", return_value="broken off"), \
                patch.object(self.trial, "stop") as stop, patch.object(self.trial, "report") as report:
            with self.assertRaisesRegex(RuntimeError, "incomplete trial"):
                self.trial.exercise()
            stop.assert_called_once_with()
            report.assert_not_called()

    def test_a_module_without_the_test_controller_path_is_insufficient(self):
        t = self.trial
        t.out.mkdir()
        log = t.out / "Modding.log"
        log.write_text("Applying Component - CivvisPlanner (ImportFiles)\n")
        with self.assertRaisesRegex(ValueError, "did not register"):
            t.report()
        script = (t.root / w.lab.DOCUMENTS / "Mods/CivvisRivals/CivvisSolo.lua").resolve()
        with log.open("a") as f:
            f.write(f"GameplayScripts - Registering {script}\n")
        events = t.out / "events.jsonl"
        events.write_text('{"kind":"seat","local_player":0,"ruleset":"RULESET_EXPANSION_2",'
                          '"map":"Continents.lua","size":"MAPSIZE_DUEL","start_era":"ERA_ANCIENT",'
                          '"players":2,"speed":"GAMESPEED_ONLINE","victories":{"conquest":true}}\n')
        (t.out / "Automation.log").write_text("CIVVISLAB board 1 ERA_ANCIENT true false\n")
        result = dict(first=1, last=1, reported_applied=1)
        with patch.object(w.workshop_game, "verify", return_value=result), \
                patch.object(w, "_resolved_setup", return_value=("site", None)) as setup:
            with self.assertRaisesRegex(ValueError, "tactical profile"):
                t.report()
            result["live_rules"] = False
            self.assertEqual(t.report()["lineup"], "site")
            with patch.object(t, "native", self.root / "worker"), \
                    patch("workshop_live_replay.capture", return_value={1: [(b'{"turn":1,"frame":0}\n', b"reply")]}):
                with self.assertRaisesRegex(ValueError, "missing board"):
                    t.report()
            t.live_rules = True
            with self.assertRaisesRegex(ValueError, "tactical profile"):
                t.report()
            with patch.dict(result, live_rules=True):
                self.assertIs(t.report()["live_rules"], True)
            t.live_rules = False
            # A mode the game did not switch on makes the trial worthless, and
            # so does one it kept from an earlier game.
            t.modes = ["GAMEMODE_BARBARIAN_CLANS", "GAMEMODE_HEROES"]
            with self.assertRaisesRegex(ValueError, "game modes"):
                t.report()
            row = json.loads(events.read_text())
            events.write_text(json.dumps(dict(row, modes=list(reversed(t.modes)))))
            self.assertEqual(t.report()["modes"], t.modes)
            t.modes = []
            with self.assertRaisesRegex(ValueError, "game modes"):
                t.report()
            events.write_text(json.dumps(dict(row, modes=[])))
            for key in ("first", "last", "reported_applied"):
                result[key] = 0
                with self.assertRaisesRegex(ValueError, "incomplete"):
                    t.report()
                result[key] = 1
            setup.return_value = ("mixed", None)
            with self.assertRaisesRegex(ValueError, "ruleset"):
                t.report()


if __name__ == "__main__":
    unittest.main()
