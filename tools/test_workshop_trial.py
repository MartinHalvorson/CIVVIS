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

    def test_the_hosted_game_gets_every_requested_mode(self):
        modes = ["GAMEMODE_HEROES", "GAMEMODE_BARBARIAN_CLANS", "GAMEMODE_HEROES"]
        for wanted in ((), modes):
            game = w.Trial(self.root / "stage", "MAPSIZE_DUEL", "site", w.RULESETS[0], 1, modes=wanted,
                           map_script="InlandSea.lua", start_era="ERA_INFORMATION")

            def home(*_, **__):
                (game.root / w.lab.DOCUMENTS / "Mods").mkdir(parents=True)

            def stop(root, arm, config, front):
                given = {key for key, on in config["GameModes"].items() if on}
                self.assertEqual(given, set(wanted))
                self.assertEqual({key for key in front["GameValues"] if key.startswith("GAMEMODE_")}, set(wanted))
                self.assertEqual(front["GameValues"]["CIVVIS_LINEUP"], "site")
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
        human = dict(map="InlandSea.lua", size="MAPSIZE_DUEL", walled=True)
        good = "CIVVISLAB board 208 ERA_INFORMATION false\n"
        log.write_text(good * 2, encoding="utf-8")
        self.assertEqual(game.board(log, human)["origin"], 208)
        for changed in (dict(map="Continents.lua"), dict(size="MAPSIZE_SMALL"), dict(walled=None)):
            with self.assertRaisesRegex(ValueError, "board"):
                game.board(log, human | changed)
        for wrong in ("", good + good.replace("208", "209"), good.replace("208", "1"),
                      good.replace("INFORMATION", "ANCIENT"), good.replace("false", "true")):
            log.write_text(wrong, encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "board"):
                game.board(log, human)

    def test_controller_and_planner_must_observe_the_same_board_and_relative_rounds(self):
        board = dict(origin=208, map="InlandSea.lua", walled=True, start_era="ERA_INFORMATION")
        report = dict(board=board, size="MAPSIZE_DUEL", first=210, last=211,
                      ruleset=w.RULESETS[0], modes=["GAMEMODE_HEROES"])
        who = dict(kind="seat", local_player=1, map=board["map"], walled=True, size=report["size"],
                   ruleset=report["ruleset"], modes=report["modes"])

        def observed(seat, turns):
            stream = []
            for index, t in enumerate(turns):
                prefix = [dict(seat=1, turn=t)]
                if not index and seat:
                    prefix.append(seat)
                prefix.append(dict(kind="state", turn=t))
                stream.append((b"".join(json.dumps(e).encode() + b"\n" for e in prefix), b"reply"))
            w.check_board(1, stream, report)

        observed(who, [3, 4])
        for changed in ({"modes": []}, {"local_player": 2}, {"walled": False}, {"map": "Continents.lua"},
                        {"ruleset": "RULESET_STANDARD"}, {"size": "MAPSIZE_SMALL"}):
            with self.assertRaisesRegex(ValueError, "board"):
                observed(who | changed, [3, 4])
        for turns in ([210, 211], [1, 2], [4, 3], [3]):
            with self.assertRaisesRegex(ValueError, "round"):
                observed(who, turns)
        with self.assertRaisesRegex(ValueError, "board"):
            observed(None, [3, 4])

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
                          '"map":"Continents.lua","size":"MAPSIZE_DUEL"}\n')
        (t.out / "Automation.log").write_text("CIVVISLAB board 1 ERA_ANCIENT true\n")
        result = dict(first=1, last=1, reported_applied=1)
        with patch.object(w.workshop_game, "verify", return_value=result), \
                patch.object(w, "_resolved_setup", return_value=("site", None)) as setup:
            self.assertEqual(t.report()["lineup"], "site")
            with patch.object(t, "native", self.root / "worker"), \
                    patch("workshop_live_replay.capture", return_value={1: [(b'{"turn":1}\n', b"reply")]}):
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
            row = events.read_text()
            events.write_text(row.replace("}", ',"modes":["GAMEMODE_HEROES","GAMEMODE_BARBARIAN_CLANS"]}'))
            self.assertEqual(t.report()["modes"], t.modes)
            t.modes = []
            with self.assertRaisesRegex(ValueError, "game modes"):
                t.report()
            events.write_text(row.replace("}", ',"modes":[]}'))
            for key in result:
                result[key] = 0
                with self.assertRaisesRegex(ValueError, "incomplete"):
                    t.report()
                result[key] = 1
            setup.return_value = ("mixed", None)
            with self.assertRaisesRegex(ValueError, "ruleset"):
                t.report()


if __name__ == "__main__":
    unittest.main()
