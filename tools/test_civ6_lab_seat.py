"""A pinned decision worker in the Mac lab. No installed game or live profile is needed."""

from __future__ import annotations

import argparse
import gzip
import json
import subprocess
import sys
import tempfile
import threading
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))

import civ6_civvis_climb as climb  # noqa: E402
import civ6_lab_seat as seat  # noqa: E402
import civ6_switches  # noqa: E402
from civ6_lab_seat import lab, play  # noqa: E402

try:
    from lupa.lua51 import LuaRuntime
except ImportError:
    LuaRuntime = None


class LabSeat(unittest.TestCase):
    def setUp(self) -> None:
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name).resolve()
        self.enterContext(mock.patch.object(lab, "LAB", self.root))
        self.enterContext(mock.patch.object(seat.lane_force, "live_genome", return_value=["one"]))
        self.enterContext(mock.patch.object(seat.lane_force, "armed", return_value=(["one"], [])))
        self.enterContext(mock.patch.object(play, "apply_shipped_mod_genes", return_value=[]))
        self.enterContext(mock.patch.object(play, "apply_tree_mod_arms", return_value=[]))
        self.enterContext(mock.patch.object(lab.gamelock, "operator_halt_description", return_value=None))
        self.enterContext(mock.patch.object(lab, "open_games", return_value={}))
        self.enterContext(mock.patch.object(lab, "hold_seat", return_value=None))
        self.binary = self.root / "civvis_orders"
        self.binary.write_bytes(b"pinned")
        self.binary.chmod(0o700)
        self.args = argparse.Namespace(start="p1", label="base", home=7, until=10, leader="LEADER_TRAJAN", victory="science")
        self.game = seat.Seat(self.args, self.binary)
        self.good = dict(kind="seat", ruleset="RULESET_EXPANSION_2", difficulty="DIFFICULTY_DEITY",
                         map="Continents.lua", size="MAPSIZE_SMALL", speed="GAMESPEED_ONLINE", leader=self.args.leader,
                         modes=[], players=6, city_states=9, max_turns=250, local_player=0, is_human=True, order_queue=True,
                         map_seed=self.game.setup["MapSeed"], game_seed=self.game.setup["GameSeed"], rival_mods=[],
                         victories={key.removeprefix("VICTORY_").lower(): True for key in play.VICTORY_TYPES})

    def test_player_profile_only_on_request(self):
        self.assertNotIn("player_profile", self.game.report)
        self.assertEqual(self.game.args.civvis_with, seat.lane_force.live_genome([], "science"))
        self.args.player_profile = True
        self.args.label = "player"
        with mock.patch("workshop_lab_match.player_tags", return_value=["player-only"]) as flags:
            player = seat.Seat(self.args, self.binary)
        flags.assert_called_once_with(self.binary, "science")
        self.assertTrue(player.report["player_profile"])
        self.assertEqual(player.args.civvis_with, ["player-only"])
        self.assertEqual(player.report["forced"], player.args.civvis_with)
        self.assertEqual(player.setup, self.game.setup)

    def test_only_the_player_profile_renders_the_world_in_its_private_home(self):
        options = self.game.root / lab.OPTIONS / "GraphicsOptions.txt"
        options.parent.mkdir(parents=True, exist_ok=True)
        options.write_text("UIOnlyRendering 1\nQuality 1\n")
        with mock.patch.object(lab.Game, "prepare"), mock.patch.object(lab, "BROKEN_OFF", threading.Event()):
            self.game.prepare()
            self.assertEqual(options.read_text(), "UIOnlyRendering 1\nQuality 1\n")
            self.args.player_profile = True
            with mock.patch("workshop_lab_match.player_tags", return_value=["one"]):
                player = seat.Seat(self.args, self.binary)
            player.prepare()
            self.assertEqual(options.read_text(), "UIOnlyRendering 0\nQuality 1\n")
            self.assertEqual(lab.GRAPHICS_OPTIONS["UIOnlyRendering"], 1)
            options.write_text("Quality 1\n")
            with self.assertRaisesRegex(RuntimeError, "UIOnlyRendering"):
                player.prepare()

    def test_both_builds_get_the_same_map_a_different_database_and_no_rival_arm(self):
        self.args.label, self.args.home = "change", 2
        other = seat.Seat(self.args, self.binary)
        a, b = self.game.controller_config(), other.controller_config()
        self.assertTrue(a["CivvisDecides"] and a["Play"] and a["ExportState"])
        self.assertTrue(a["LabSeatHandoff"] and b["LabSeatHandoff"])
        self.assertFalse(a["RivalMods"] or a.get("AiFixSeats"))
        self.assertEqual(a["VictoryLane"], "science")
        self.assertEqual(a["RunTag"], self.game.out.name)
        self.assertEqual(a["Difficulty"], "DIFFICULTY_DEITY")
        self.assertEqual(a["GameValues"]["CITY_STATE_COUNT"], 9)
        self.assertEqual(a["MapSeed"], lab.job(1, "+p1 -").setup["MapSeed"])
        self.assertEqual(a["MapSeed"], b["GameSeed"])
        self.assertNotEqual(a["OrdersDb"], b["OrdersDb"])
        command = play.supervised_brain_command(self.game.args, self.game.out, self.game.db, self.binary)
        self.assertEqual(float(command[command.index("--github-refresh-seconds") + 1]), 0)
        self.assertEqual(command[command.index("--with") + 1], "one")
        self.assertNotIn("--war-from-plan", command)

    def test_a_configured_host_cant_override_the_checkouts_deal_or_voting_policy(self):
        policy, host = self.root / "tree", self.root / "host"
        host.write_text("CIVVIS_DEAL_SESSIONS=off\nCIVVIS_DEAL_COUNTER_REFUSE=1\nCIVVIS_WC_JOIN_COMPETITIONS=0\n")
        with mock.patch.object(climb, "TREE_POLICY_FILE", policy), \
                mock.patch.object(climb, "VERIFICATION_POLICY_FILE", host), \
                mock.patch.dict("os.environ", CIVVIS_DEAL_SESSIONS="off", CIVVIS_DEAL_ASK_ON_TICK="0"):
            for mode, expected in [("all", True), ("peace", "peace"), ("trade", "trade"), ("off", False)]:
                with self.subTest(mode=mode):
                    policy.write_text(f"CIVVIS_DEAL_SESSIONS={mode}\nCIVVIS_DEAL_ASK_ON_TICK=yes\n"
                                      "CIVVIS_WC_JOIN_COMPETITIONS=1\nCIVVIS_LUXURY_QUOTE_PROPOSALS=on\n")
                    game = seat.Seat(self.args, self.binary)
                    cfg = game.controller_config()
                    self.assertEqual(cfg["DealSessions"], expected)
                    self.assertTrue(cfg["DealAskOnTick"] and cfg["WcJoinCompetitions"] and cfg["LuxuryQuoteProposals"])
                    self.assertFalse(cfg["DealCounterRefuse"])
                    self.assertEqual(game.report["policy"], {"DealSessions": expected, **civ6_switches.config(game.args)})
                    game.event("base", self.loaded(game))
                    self.assertIsNone(game.fault)
                    self.assertEqual(game.report["policy_loaded"], game.report["policy"])

    def loaded(self, game=None):
        config = (game or self.game).controller_config()
        return dict(kind="loaded", ctx="agent", play=True, deal_sessions=config["DealSessions"],
                    **{s.name: config[s.key] for s in civ6_switches.SWITCHES})

    def test_switches_must_reach_the_game(self):
        row = self.loaded()
        self.game.event("base", row)
        self.assertIsNone(self.game.fault)
        for key in ("deal_sessions", "deal_counter_refuse", "wc_join_competitions", "luxury_quote_proposals"):
            self.game.fault = None
            self.game.event("base", {**row, key: not row[key]})
            self.assertIn("policy", self.game.fault)
        self.game.fault = None
        del row["deal_ask_on_tick"]
        self.game.event("base", row)
        self.assertIn("DealAskOnTick", self.game.fault)

    def test_host_must_confirm_the_requested_game(self):
        self.game.event("base", self.good)
        self.assertIsNone(self.game.fault)
        for wrong in [dict(map_seed=-1), dict(game_seed=None), dict(ruleset="?"), dict(leader="LEADER_UNKNOWN"),
                      dict(difficulty="DIFFICULTY_PRINCE"), dict(local_player=2), dict(players=4), dict(victories={}),
                      dict(rival_mods=None), dict(rival_mods=["unexpected"]), dict(modes=None)]:
            with self.subTest(wrong=wrong):
                self.game.fault = None
                self.game.event("base", {**self.good, **wrong})
                self.assertTrue(self.game.fault)

    def test_a_victory_switched_off_is_asked_for_and_read_back(self):
        self.assertNotIn("VICTORY_DIPLOMATIC", self.game.controller_config()["GameValues"])
        self.args.victories_off = seat.victories_off("victory_diplomatic")
        game = seat.Seat(self.args, self.binary)
        config = game.controller_config()
        self.assertIs(config["GameValues"]["VICTORY_DIPLOMATIC"], False)
        self.assertNotIn("VICTORY_CULTURE", config["GameValues"])
        self.assertEqual((config["VictoriesOff"], game.report["victories_off"]), (["VICTORY_DIPLOMATIC"],) * 2)
        self.assertEqual(config["MapSeed"], self.game.setup["MapSeed"])
        game.event("base", self.good)
        self.assertIn("victories", game.fault)
        game.fault = None
        game.event("base", {**self.good, "victories": {**self.good["victories"], "diplomatic": False}})
        self.assertIsNone(game.fault)

    def test_only_civ_vis_own_victory_names(self):
        self.assertEqual(seat.victories_off("VICTORY_CULTURE, VICTORY_SCORE"), ["VICTORY_CULTURE", "VICTORY_SCORE"])
        for text in ("diplomatic", "VICTORY_DIPLOMATIC,VICTORY_SPACE", ",".join(play.VICTORY_TYPES)):
            with self.subTest(text=text), mock.patch("builtins.print"), self.assertRaises(argparse.ArgumentTypeError):
                seat.victories_off(text)

    @unittest.skipIf(LuaRuntime is None, "needs lupa")
    def test_before_hosting_the_list_of_humans_can_be_empty(self):
        self.args.victories_off = ["VICTORY_DIPLOMATIC"]
        self.game = seat.Seat(self.args, self.binary)
        with mock.patch.object(lab, "make_home"), mock.patch.object(lab, "seat_taken", return_value=None), \
                mock.patch.object(lab, "install_mods") as install:
            self.game.prepare()
        front = install.call_args.args[3]
        lua = LuaRuntime(unpack_returned_tuples=True)
        lua.execute("""
            function noop() end
            OnShow = noop
            ContextPtr = {SetShowHandler = function(_, f) show = f end, SetUpdate = function(_, f) update = f end,
                          ClearUpdate = noop}
            Automation = {Log = noop}
            GameInfo = {Maps = {[0] = {DefaultPlayers = 6}}}
            GameConfiguration = {SetToDefaults = noop, SetRuleSet = noop, SetMaxTurns = noop, SetTurnLimitType = noop,
                SetParticipatingPlayerCount = noop, SetHandicapType = noop, SetGameSpeedType = noop,
                GetHiddenPlayerCount = function() return 0 end, GetHumanPlayerIDs = function() return {} end,
                SetValue = function(k, v)
                    if k == "CITY_STATE_COUNT" then minors = v elseif k == "VICTORY_DIPLOMATIC" then diplomatic = v end
                end}
            MapConfiguration = {SetScript = noop, SetMapSize = noop, SetMaxMajorPlayers = noop,
                GetMapSize = function() return 0 end, SetValue = noop}
            TurnLimitTypes, ServerType = {}, {}
            PlayerConfigurations = {[0] = {SetLeaderTypeName = function(_, v) leader = v end}}
            Network = {HostGame = function() hosted = {leader, minors, diplomatic} end}
        """)
        lua.execute(lab.MENU % lab.install.lua_value(front))
        lua.execute("show() update(1.5)")
        self.assertEqual(lua.globals().hosted[1], "LEADER_TRAJAN")
        self.assertEqual(lua.globals().hosted[2], 9)
        self.assertIs(lua.globals().hosted[3], False)

    def test_log_copy_failure_does_not_leave_the_game_playing(self):
        game = lab.job(7, "+d1 - UNTIL=10")
        game.root.mkdir(parents=True)
        proc = mock.Mock()
        proc.poll.return_value = None
        with mock.patch.object(lab, "program", return_value=self.binary), \
                mock.patch.object(subprocess, "Popen", return_value=proc), mock.patch.object(subprocess, "run"), \
                mock.patch.object(game, "wait"), mock.patch.object(game, "turn", return_value=11), \
                mock.patch.object(game, "collect", side_effect=OSError("out of space")), self.assertRaises(OSError):
            game._play(mock.Mock())
        proc.send_signal.assert_called_once()
        proc.wait.assert_called_once()

    def test_worker_and_host_share_only_this_homes_tag(self):
        def game_loop(place):
            self.game.logs.mkdir(parents=True)
            rows = [self.loaded(), self.good, dict(kind="turn", turn=1, orders_source="civvis"),
                    dict(kind="orders", turn=1, source="civvis", applied=4),
                    dict(kind="order_verified"), dict(kind="order_failed"), dict(kind="defeat", ours=False),
                    dict(kind="state", turn=1), dict(kind="victory", run="other", team=9)]
            self.game.bridge.path.write_text("".join("CIVVISJSON " + json.dumps({"run": "base", **row}) + "\n"
                                                     for row in rows))
            self.game.wait(0.04)
            self.assertIsNone(self.game.result(1))
            self.write_answer()
            return "turn 2"

        def play_game():
            return self.game._play(None)

        command = [sys.executable, "-c", "import sys;assert sys.stdin.read() == '\\n'"]
        self.game.until = 1
        with mock.patch.object(play, "supervised_brain_command", return_value=command), \
                mock.patch.object(lab.Game, "_play", side_effect=game_loop), \
                mock.patch.object(self.game, "play", side_effect=play_game):
            self.game.run()
        self.assertEqual(self.game.worker.returncode, 0)
        report = json.loads((self.game.out / "seat.json").read_text())
        self.assertTrue(report["valid"])
        self.assertEqual((report["applied"], report["verified"], report["failed"]), (4, 1, 1))
        with gzip.open(self.game.out / "events.jsonl.gz") as saved:
            self.assertEqual(len(list(saved)), 8)
        with self.assertRaises(FileExistsError):
            self.game.run()

    def test_the_next_turn_in_the_same_read_cannot_leak_into_the_result(self):
        log = self.root / "Automation.log"
        rows = [dict(kind="turn", turn=10), dict(kind="state", turn=10, frame=1),
                dict(kind="state", turn=11, run="other"), dict(kind="orders", turn=10, frame=1),
                dict(kind="state", turn=11), dict(kind="turn", turn=11)]
        log.write_text("".join("CIVVISJSON " + json.dumps({"run": "base", **row}) + "\n" for row in rows))
        bridge = self.game.bridge = seat.Boards({"base": self.game.out}, 10, log_path=log)
        self.addCleanup(bridge.close)
        self.assertEqual(bridge.pump(), 3)
        self.assertEqual(self.game.turn(), 11)
        kept = [json.loads(line) for line in (self.game.out / "events.jsonl").read_text().splitlines()]
        self.assertEqual([event["kind"] for event in kept], ["turn", "state", "orders"])
        self.assertTrue(all(event["turn"] == 10 for event in kept))

    def write_answer(self, **extra):
        answer = dict(run="base", binary_on_disk_sha256=self.game.report["binary_sha256"], decision=dict(turn=1, frame=0))
        (self.game.out / "decisions.jsonl").write_text(json.dumps({**answer, **extra}) + "\n")

    def test_even_empty_batches_need_the_pinned_workers_decision(self):
        self.game.out.mkdir(parents=True)
        self.game.event("base", self.good)
        self.game.event("base", dict(kind="turn", turn=1, orders_source="civvis"))
        self.game.event("base", dict(kind="orders", turn=1, source="civvis", applied=1))
        with self.assertRaisesRegex(RuntimeError, "policy"):
            self.game.verify("turn 11")
        self.game.event("base", self.loaded())
        with self.assertRaisesRegex(RuntimeError, "acknowledgement on turn 2"):
            self.game.verify("turn 11")
        self.game.until = 1
        self.write_answer(binary_on_disk_sha256="other")
        with self.assertRaisesRegex(RuntimeError, "different build"):
            self.game.verify("turn 2")
        self.write_answer()
        self.game.verify("turn 2")
        self.game.batches.clear()
        with self.assertRaisesRegex(RuntimeError, "missing host batch"):
            self.game.verify("turn 2")
        self.game.event("base", dict(kind="orders", turn=1, source="civvis", applied=1))
        self.write_answer(decision=dict(turn=2, frame=0))
        with self.assertRaisesRegex(RuntimeError, "past the cutoff"):
            self.game.verify("turn 2")
        self.write_answer()
        self.game.event("base", dict(kind="orders", turn=1, frame=1, source="civvis", applied=0))
        with self.assertRaisesRegex(RuntimeError, "missing decision"):
            self.game.verify("turn 2")

    def test_no_fallback_or_false_wins(self):
        self.game.event("base", dict(kind="turn", turn=4, orders_source="fallback"))
        self.assertIn("fallback", self.game.fault)
        self.game.event("base", dict(kind="defeat", ours=False, turn=5))
        self.assertIsNone(self.game.result(5))
        self.game.event("base", dict(kind="defeat", ours=True, turn=6))
        self.assertEqual(self.game.result(6), "defeat on turn 6")

    def test_no_claim_for_a_short_game_without_host_orders(self):
        self.game.event("base", self.good)
        with mock.patch.object(self.game, "play", return_value="turn 11"), self.assertRaisesRegex(RuntimeError, "no evidence"):
            self.game.run()
        self.assertFalse(json.loads((self.game.out / "seat.json").read_text())["valid"])

    def test_a_turn_cap_is_not_a_full_game(self):
        self.game.until = 250
        with mock.patch.object(self.game, "play", return_value="turn 251"), self.assertRaisesRegex(RuntimeError, "result"):
            self.game.run()

    def test_incompatible_genes_stop_before_launch(self):
        with mock.patch.object(seat.lane_force, "armed", return_value=([], ["missing"])), \
                self.assertRaisesRegex(RuntimeError, "missing"):
            self.game.run()
        self.assertFalse(self.game.out.exists())

    def test_aborted_launch_reaps_the_waiting_worker(self):
        self.game.out.mkdir(parents=True)
        worker = mock.Mock()
        worker.wait.side_effect = [subprocess.TimeoutExpired("worker", 10), subprocess.TimeoutExpired("worker", 5), 0]
        with mock.patch.object(subprocess, "Popen", return_value=worker), \
                mock.patch.object(lab.Game, "_play", side_effect=KeyboardInterrupt), self.assertRaises(KeyboardInterrupt):
            self.game._play(None)
        worker.stdin.close.assert_called_once()
        worker.terminate.assert_called_once()
        worker.kill.assert_called_once()
        self.assertEqual(worker.wait.call_count, 3)

    def test_a_label_cannot_escape_the_lab(self):
        for value in ("", "..", "a/b", "./d", "a b", "-d", "/tmp"):
            with self.assertRaises(argparse.ArgumentTypeError):
                seat.name(value)

    def test_refuses_a_running_home_before_claiming_it(self):
        with mock.patch.object(sys, "platform", "darwin"), mock.patch.object(lab, "require_notice"), \
                mock.patch.object(lab, "open_games", return_value={321: 7}), mock.patch.object(lab, "claim_home") as claim, \
                mock.patch("sys.stderr"), self.assertRaises(SystemExit):
            seat.main(["d1", "--label", "base", "--home", "7", "--bin", str(self.binary)])
        claim.assert_not_called()

    def test_with_without_rival_mods_and_economy_marks(self):
        from civ6_control import rival_mods

        self.args.with_genes = ["settle-sooner", "free-shot-is-taken"]
        self.args.without_genes = ["one"]
        self.args.rival_mods = ["rhai-5"]
        treated = seat.Seat(self.args, self.binary)
        self.assertEqual(treated.args.civvis_with, ["settle-sooner", "free-shot-is-taken"])
        self.assertEqual(treated.args.civvis_without, ["one"])
        self.assertEqual(treated.args.rival_mods, ["rhai-5"])
        self.assertEqual(treated.report["with_genes"], ["settle-sooner", "free-shot-is-taken"])
        self.assertEqual(treated.report["without_genes"], ["one"])
        self.assertEqual(treated.report["rival_mods"], ["rhai-5"])
        cmd = play.supervised_brain_command(treated.args, treated.out, treated.db, self.binary)
        self.assertIn("--without", cmd)
        self.assertEqual(cmd[cmd.index("--without") + 1], "one")

        # Overlapping --with and --without is refused.
        self.args.without_genes = ["settle-sooner"]
        with self.assertRaisesRegex(ValueError, "force and withhold"):
            seat.Seat(self.args, self.binary)
        self.args.without_genes = ["one"]

        # prepare() syncs rival_mods into the private scratch Mods folder and clears Mods.sqlite.
        mods_sqlite = treated.root / lab.OPTIONS / "Mods.sqlite"
        mods_sqlite.parent.mkdir(parents=True, exist_ok=True)
        mods_sqlite.write_text("cached")
        with mock.patch.object(lab.Game, "prepare"), mock.patch.object(lab, "BROKEN_OFF", threading.Event()), \
                mock.patch.object(rival_mods, "sync") as sync_mods:
            treated.prepare()
        sync_mods.assert_called_once_with(treated.root / lab.DOCUMENTS / "Mods", ["rhai-5"])
        self.assertFalse(mods_sqlite.exists())

        # seat event validates active rival_mods against requested mod IDs.
        rhai_id = rival_mods.REGISTRY["rhai-5"].mod_id
        treated.event("base", self.good)
        self.assertIn("wrong seat", treated.fault)
        for observed in [None, "rhai-5", [rhai_id, rival_mods.OWN_MOD_ID], [rhai_id, "unknown"]]:
            with self.subTest(observed=observed):
                treated.fault = None
                treated.event("base", {**self.good, "rival_mods": observed})
                self.assertIn("wrong seat", treated.fault or "")
        treated.fault = None
        treated.event("base", {**self.good, "rival_mods": [rhai_id.upper()]})
        self.assertIsNone(treated.fault)

    def test_own_and_trial_mods_use_their_own_install_options(self):
        from civ6_control import rival_mods

        for name, trial in [(rival_mods.OWN_NAME, False), (rival_mods.TRIAL_NAME, True)]:
            self.args.rival_mods = seat.rival_mod_names(name)
            game = seat.Seat(self.args, self.binary)
            with mock.patch.object(lab.Game, "prepare"), mock.patch.object(lab, "BROKEN_OFF", threading.Event()), \
                    mock.patch.object(rival_mods, "sync") as sync:
                game.prepare()
            sync.assert_called_once_with(game.root / lab.DOCUMENTS / "Mods", [], own=not trial, trial=trial)
            self.assertEqual(game.controller_config()["AiFixSeats"], "1,2,3,4,5")
            mod_id = rival_mods.TRIAL_MOD_ID if trial else rival_mods.OWN_MOD_ID
            game.event("base", {**self.good, "rival_mods": [mod_id]})
            self.assertIsNone(game.fault)
        with self.assertRaises(argparse.ArgumentTypeError):
            seat.rival_mod_names("rhai-5,rhai-5-227")


if __name__ == "__main__":
    unittest.main()
