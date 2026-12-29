"""Exercise the isolated trial tap without launching the game or the app."""
from __future__ import annotations

from collections import deque
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

import civ6_embedded_orders as worker
import workshop_dispatch as dispatch
import workshop_live_replay as live
import workshop_trial as trial

STATE = b'{"kind":"state","turn":2}\n'
ANSWER = b"2\t0\t1\nunit\t15\tFORTIFY\t\t\n"
HEADER = dict(seat=1, turn=2, frame=0, plan="workshop:jack", format="tsv", table="jack:me")
REQUEST = json.dumps(HEADER, separators=(",", ":")).encode() + b"\n" + STATE


def record(seat=1, req=REQUEST, reply=ANSWER):
    prefix = live.PREFIX.encode()
    return (f"{dispatch.PREFIX}{seat} 1 {len(reply)} {reply.hex()}\n".encode()
            + prefix + f"start {seat} {len(req)} {len(reply)}\n".encode()
            + prefix + b"in " + req.hex().encode() + b"\n"
            + prefix + b"out " + reply.hex().encode() + b"\n")


class LiveReplayTests(unittest.TestCase):
    def setUp(self):
        self.home = Path(self.enterContext(tempfile.TemporaryDirectory(prefix="civvis-trial-")))
        self.content = self.home / "stage"
        self.lab = self.home / "game"
        for root in (self.content, self.lab):
            root.mkdir()
        self.source = self.content / "CivvisSoloMark.lua"
        self.copy = self.lab / self.source.name
        self.body = self.lab / "CivvisSoloBody.lua"
        self.body.write_text(dispatch.ANCHOR)
        shutil.copy2(self.body, self.content / self.body.name)
        self.mark = "function port.emit(kind, payload, line, queued)\nend\n" + live.ANCHOR
        self.source.write_text(self.mark)
        shutil.copy2(self.source, self.copy)
        self.log = self.home / "Automation.log"
        self.log.write_bytes(record())

    def test_requested_visibility_check_requires_a_verified_lab_hook(self):
        with self.assertRaisesRegex(ValueError, "sight hook"):
            live.instrument(self.home, self.lab, self.content, check_sight=True)
        self.assertEqual(self.body.read_text(), dispatch.ANCHOR)
        before = self.mark + live.sight.ANCHOR
        self.source.write_text(before)
        self.copy.write_text(before)
        live.instrument(self.home, self.lab, self.content, check_sight=True)
        self.assertIn(live.sight.TRACE, self.copy.read_text())
        self.assertIn(live.cities.TRACE, self.copy.read_text())
        self.assertEqual(self.source.read_text(), before)

    def test_independent_seats_change_only_the_private_planner_input(self):
        original = self.mark + live.sight.ANCHOR
        for n in (0, 2, 1):
            before = original + live.SHARED * n
            self.source.write_text(before)
            self.copy.write_text(before)
            if n != 1:
                with self.assertRaisesRegex(ValueError, "planner lineup"):
                    live.instrument(self.home, self.lab, self.content, check_sight=True, independent=True)
                self.assertEqual(self.copy.read_text(), before)
                self.assertEqual(self.body.read_text(), dispatch.ANCHOR)
            else:
                live.instrument(self.home, self.lab, self.content, check_sight=True, independent=True)
                self.assertNotIn(live.SHARED, self.copy.read_text())
                self.assertIn(live.OWN, self.copy.read_text())
            self.assertEqual(self.source.read_text(), before)

    def test_independent_planner_hears_only_its_own_assignment(self):
        agents = {1: "holy", 3: "jack", 4: "jack"}

        def hear(name):
            request = json.dumps(dict(HEADER, table=name)).encode() + b"\n" + STATE
            return live.told_table(request, agents, 3, independent=True)

        for name in ("jack:me", "jack:no-prophet:me"):
            self.assertEqual(hear(name), name)
        for name in ("holy:me", "jack", "jack:me,jack", "holy,jack:me,jack",
                     "jack:me:no-prophet", "jack:no-prophet:no-prophet:me", None):
            with self.subTest(name=name), self.assertRaisesRegex(ValueError, "another table"):
                hear(name)

    def test_tap_only_touches_verified_private_copy(self):
        live.instrument(self.home, self.lab, self.content)
        self.assertIn(live.TRACE, self.copy.read_text())
        self.assertIn(dispatch.TRACE, self.body.read_text())
        self.assertEqual((self.content / self.body.name).read_text(), dispatch.ANCHOR)
        self.assertEqual(self.source.read_text(), self.mark)
        for dest in (self.content, self.lab):
            with self.assertRaises(ValueError):
                live.instrument(self.home, dest, self.content)

    def check_links(self, target):
        for link in (target.hardlink_to, target.symlink_to):
            with self.subTest(link=link.__name__):
                target.unlink()
                try:
                    link(self.content / target.name)
                except OSError as exc:
                    if link == target.symlink_to and getattr(exc, "winerror", None) == 1314:
                        self.skipTest("Windows did not grant symbolic link creation")
                    raise
                with self.assertRaisesRegex(ValueError, target.name):
                    live.instrument(self.home, self.lab, self.content)
                self.assertEqual(self.copy.read_text(), self.mark)
                self.assertEqual(self.body.read_text(), dispatch.ANCHOR)

    def test_linked_marker_leaves_both_scripts_untouched(self):
        self.check_links(self.copy)

    def test_changed_or_linked_dispatcher_leaves_both_scripts_untouched(self):
        self.body.write_text("wrong script")
        with self.assertRaises(ValueError):
            live.instrument(self.home, self.lab, self.content)
        self.assertEqual(self.copy.read_text(), self.mark)
        self.check_links(self.body)
        self.assertEqual((self.content / self.body.name).read_text(), dispatch.ANCHOR)

    def test_refuse_non_lab_location_or_ambiguous_anchor(self):
        with self.assertRaises(ValueError):
            live.instrument(self.lab, self.lab, self.content)
        for body in ("", live.ANCHOR * 2):
            self.copy.write_text(body)
            self.source.write_text(body)
            with self.assertRaisesRegex(ValueError, "identify"):
                live.instrument(self.home, self.lab, self.content)

    @unittest.skipUnless(shutil.which("lua5.1"), "needs Lua 5.1")
    def test_actual_lua_round_trip_preserves_unicode_and_empty_columns(self):
        request = REQUEST.replace(b"state", "ville de Québec [ICON_Food]".encode()) + bytes(range(256)) * 18
        # The CLI's text-mode stdin on Windows treats a raw Ctrl-Z as EOF.
        code = worker.LUA_IO + r"""
local result, input = io.read("*l"), io.read("*l")
result, input = readBytes(tonumber(result)), readBytes(tonumber(input))
local request = {open={seat=1}, input=input}
Automation = {Log=io.write}
""" + live.TRACE
        script = self.lab / "tap.lua"
        script.write_text(code)
        reply, frame = worker.lua_request(ANSWER), worker.lua_request(request)
        data = f"{len(reply)}\n{len(frame)}\n".encode() + reply + frame
        self.log.write_bytes(subprocess.check_output([worker.lua_command(), str(script)], input=data))
        self.assertEqual(live.capture(self.log, [1])[1].pop(), (request, ANSWER))

    def test_missing_trailing_fields_foreign_seat_or_partial_frame_is_fatal(self):
        for bad in (record().replace(b"09090a\n", b"0a\n"), record(2), record()[:-2],
                    record() + record()[:-3], b"", b"CIVVISLAB replay out unexpected\n"):
            self.log.write_bytes(b"CIVVISLAB unrelated\n" + bad)
            with self.assertRaises(ValueError):
                live.capture(self.log, [1])
        self.log.write_bytes(record())
        with self.assertRaises(ValueError):
            live.capture(self.log, [1, 2])

    def test_caught_controller_error_before_or_after_an_otherwise_valid_request(self):
        error = b"CIVVISLAB replay error 1\n"
        for data in (error + record(), record() + error):
            self.log.write_bytes(data)
            with self.assertRaisesRegex(ValueError, "controller error for seat 1"):
                live.capture(self.log, [1])

    def test_missing_or_duplicate_error_hook_leaves_both_files_alone(self):
        for text in (live.ANCHOR, self.mark.replace(live.ANCHOR, "") + self.mark):
            self.source.write_text(text)
            self.copy.write_text(text)
            with self.assertRaisesRegex(ValueError, "identify"):
                live.instrument(self.home, self.lab, self.content)
            self.assertEqual(self.copy.read_text(), text)
            self.assertEqual(self.body.read_text(), dispatch.ANCHOR)

    @unittest.skipUnless(shutil.which("lua5.1"), "needs Lua 5.1")
    def test_caught_error_is_visible_even_after_the_last_request_and_omits_payload(self):
        live.instrument(self.home, self.lab, self.content)
        # Use the actual insertion in a stub seat. A refused order is ordinary game feedback.
        before, _ = self.copy.read_text().split(live.TRACE)
        code = """local seat, port = 3, {}
Automation = {Log=io.write}
""" + before + """
port.emit("orders", {refused=1}, "", 0)
port.emit("agent_error", {message="private detail", turn=10}, "private event", 0)
"""
        self.assertEqual(subprocess.check_output([worker.lua_command(), "-"], input=code, text=True),
                         "CIVVISLAB replay error 3\n")

    @unittest.skipUnless(shutil.which("lua5.1"), "needs Lua 5.1")
    def test_fault_location_keeps_only_the_known_lab_file_and_line(self):
        live.instrument(self.home, self.lab, self.content)
        before, _ = self.copy.read_text().split(live.TRACE)
        code = "local seat, port = 1, {}\nAutomation = {Log=io.write}\n" + before + r"""
for _, message in ipairs({
    [[\private\lab name\Mods\CivvisRivals\CivvisSoloBody.lua:3847: function expected instead]],
    [[C:\private\CivvisSoloMark.lua:54: hidden]],
    "/private/mod/CivvisSoloBody.lua:92: secret\nCIVVISLAB replay out bad",
    "CivvisSoloBody.lua:105: hidden",
    "OtherCivvisSoloBody.lua:12: hidden",
    "CivvisSoloBody.lua:12broken: hidden",
    "CivvisSoloBody.lua:0: hidden",
    "Private.lua:3: /path/CivvisSoloBody.lua:72: hidden",
    "CivvisSoloBody.lua:123456789: hidden",
    {}
}) do port.emit("agent_error", {message=message}, "private line", 0) end
"""
        result = subprocess.check_output([worker.lua_command(), "-"], input=code.encode())
        prefix = b"CIVVISLAB replay error 1"
        self.assertEqual(result.splitlines(), [
            prefix + b" CivvisSoloBody.lua:3847",
            prefix + b" CivvisSoloMark.lua:54",
            prefix + b" CivvisSoloBody.lua:92",
            prefix + b" CivvisSoloBody.lua:105",
        ] + [prefix] * 6)
        self.log.write_bytes(record() + result)
        with self.assertRaisesRegex(ValueError, r"controller error for seat 1 .*CivvisSoloBody\.lua:3847"):
            live.capture(self.log, [1])

    def test_malformed_fault_does_not_echo_private_log_content(self):
        self.log.write_bytes(record() + b"CIVVISLAB replay error 1 Secret.lua:42\n")
        with self.assertRaisesRegex(ValueError, "^malformed controller error$"):
            live.capture(self.log, [1])

    def test_matched_and_mismatched_bytes(self):
        lua = live.ComparedPlanner(self.content)
        lua.digest = hashlib.sha256()
        lua.pending = deque([(REQUEST, ANSWER)])
        lua.compare(HEADER, STATE, ANSWER)
        self.assertEqual(lua.digest.hexdigest(), hashlib.sha256(ANSWER).hexdigest())
        with self.assertRaises(ValueError):
            lua.compare(HEADER, STATE, ANSWER)
        for header, state, answer in ((dict(HEADER, seat=2), STATE, ANSWER),
                                      (dict(HEADER, plan="workshop:holy"), STATE, ANSWER),
                                      (HEADER, STATE[:-1], ANSWER),
                                      (HEADER, STATE, ANSWER.replace(b"15", b"14"))):
            lua.pending = deque([(REQUEST, ANSWER)])
            with self.assertRaisesRegex(ValueError, "disagree"):
                lua.compare(header, state, answer)

    def test_ordered_replay_counts_and_checks_receipts(self):
        def worker(lua, native, events, plans, limit, output, table):
            self.assertEqual(events.read_bytes(), STATE * len(lua.pending))
            self.assertEqual((plans, limit, output, table), (["workshop:jack"], 0, "tsv", "jack:me"))
            with patch.object(live.worker.PackagedPlanner, "ask", return_value=ANSWER):
                lua.ask(HEADER, STATE)
            return {plans[0]: dict(frames=1, replans=0, by_kind={"unit": 1})}

        def replay(n):
            return live.verify(self.log, self.content, self.home / "worker", "1=jack",
                               dict(seats=[1], decisions=n, replans=0, lineup="site", ruleset=trial.RULESETS[0]))

        with patch.object(live.ComparedPlanner, "__enter__", lambda lua: lua), \
                patch.object(live.ComparedPlanner, "__exit__", lambda *_: None), \
                patch.object(live.worker, "verify_worker", side_effect=worker):
            proof = replay(1)
            self.assertTrue(proof["instrumented_lab_copy"])
            self.assertNotIn("sight", proof)
            self.assertEqual(proof["rows"], 1)
            self.assertEqual(proof["dispatch"]["rows"], 1)
            self.assertEqual(proof["outcomes"]["by_kind"], {"unit:FORTIFY": {"pending": 1}})
            self.assertEqual(proof["replies_sha256"], hashlib.sha256(ANSWER).hexdigest())
            with self.assertRaisesRegex(ValueError, "receipts"):
                replay(2)
            self.log.write_bytes(record() + record())
            with self.assertRaisesRegex(ValueError, "unreplayed"):
                replay(2)

    def test_ranked_trial_checks_the_whole_draw_even_when_seat_counts_match(self):
        ranked = live.rivals.site_ranks()
        seats = list(range(1, len(ranked) + 1))
        report = dict(lineup="site", ruleset=trial.RULESETS[0], seats=seats)

        def saved(names):
            return ",".join(f"{i}={name}" for i, name in enumerate(names, 1))

        draw = saved(ranked)
        self.assertEqual(live.expected_plans(draw, report),
                         {i: "workshop:" + key for i, key in zip(seats, ranked, strict=True)})
        lanes = live.solo.planner_lanes()
        self.assertEqual(live.expected_plans(draw, dict(report, live_rules=True)),
                         {i: lanes[key] for i, key in zip(seats, ranked, strict=True)})
        for key, lane in lanes.items():
            fixed = dict(report, lineup=key, seats=[1, 2])
            self.assertEqual(live.expected_plans(None, dict(fixed, live_rules=True)), {1: lane, 2: lane})
            self.assertEqual(live.expected_plans(None, dict(fixed, live_rules=False)),
                             {1: "workshop:" + key, 2: "workshop:" + key})
        for bad in (None, saved(ranked[:-1]), draw + ",1=jack", saved([*ranked[:-1], "unknown"]),
                    saved([*ranked[:-1], ranked[0]])):
            with self.subTest(draw=bad), self.assertRaises(ValueError):
                live.expected_plans(bad, report)
        # A smaller table can omit a strategy. A larger one can repeat the leader.
        self.assertEqual(len(live.expected_plans(saved(ranked[:2]), dict(report, seats=[1, 2]))), 2)
        extra = dict(report, seats=[*seats, len(ranked) + 1])
        self.assertEqual(len(live.expected_plans(saved([*ranked, ranked[0]]), extra)), len(ranked) + 1)

    def test_fixed_plan_uses_setup_even_when_the_wrong_strategy_sends_the_same_orders(self):
        report = dict(lineup="forward", seats=[1], decisions=1, replans=0)
        for key in live.solo.planner_lanes():
            self.assertEqual(live.expected_plans(None, dict(report, lineup=key)), {1: "workshop:" + key})
        with self.assertRaises(ValueError):
            live.expected_plans("1=jack", report)

        def worker(lua, native, events, plans, limit, output, table):
            self.assertEqual(plans, ["workshop:forward"])
            lua.compare(dict(HEADER, plan=plans[0], table=table), STATE, ANSWER)
            return {plans[0]: dict(frames=1, replans=0, by_kind={"unit": 1})}

        def replay():
            return live.verify(self.log, self.content, self.home / "worker", None, report)

        with patch.object(live.ComparedPlanner, "__enter__", lambda lua: lua), \
                patch.object(live.ComparedPlanner, "__exit__", lambda *_: None), \
                patch.object(live.worker, "verify_worker", side_effect=worker):
            with self.assertRaisesRegex(ValueError, "another table"):
                replay()
            request = REQUEST.replace(b"jack:me", b"forward:me")
            self.log.write_bytes(record(req=request))
            with self.assertRaisesRegex(ValueError, "disagree"):
                replay()
            self.log.write_bytes(record(req=request.replace(b"workshop:jack", b"workshop:forward")))
            self.assertEqual(replay()["strategies"], 1)

    def test_each_engine_hears_the_saved_draw_and_its_own_place(self):
        agents = {1: "tourist", 3: "jack", 4: "holy"}

        def heard(table):
            return live.told_table(json.dumps(dict(HEADER, table=table)).encode() + b"\n" + STATE, agents, 3)

        for table in ("tourist,jack:me,holy", "tourist:no-prophet,jack:no-prophet:me,holy"):
            self.assertEqual(heard(table), table)
        for table in ("tourist,jack,holy:me", "jack:me,tourist,holy", "tourist,jack:me", "", None):
            with self.subTest(table=table), self.assertRaisesRegex(ValueError, "another table"):
                heard(table)

    def test_replay_runs_only_after_game_exit(self):
        t = trial.Trial(self.content, "MAPSIZE_DUEL", "site", trial.RULESETS[0], 2, native=self.home / "worker")
        t.draw = "1=jack"
        with patch.object(t, "play", return_value="turn 3"), patch.object(t, "report", return_value={}), \
                patch.object(t, "stop") as stop, patch.object(live, "verify") as check:
            check.side_effect = lambda *args: stop.assert_called_once()
            self.assertIn("replay", t.exercise())
            check.assert_called_once()

    def test_saved_specialists_use_their_own_settings_in_both_tactical_modes(self):
        for key in ("mixed", "strong", "split"):
            seats = [1, 3] if key == "split" else [1, 2]
            second = seats[-1]
            table = f"1=tourist,{second}=moonshot"
            report = dict(lineup=key, seats=seats, ruleset=trial.RULESETS[0])
            self.assertEqual(live.expected_plans(table, report),
                             {1: "workshop:tourist", second: "workshop:moonshot"})
            self.assertEqual(live.expected_plans(table, dict(report, live_rules=True)),
                             {1: "culture", second: "science"})
            self.assertEqual(live.expected_plans(None, dict(report, seats=[1])), {1: "workshop:jack"})
            with self.assertRaises(ValueError):
                live.expected_plans("1=tourist", dict(report, seats=[1]))
            for bad in (None, "1=tourist", "1=tourist,1=moonshot", table + ",3=jack",
                        table.replace("tourist", "unknown"), table.replace("tourist", "forward")):
                with self.subTest(lineup=key, draw=bad), self.assertRaises(ValueError):
                    live.expected_plans(bad, report)
        with self.assertRaises(ValueError):
            live.expected_plans("1=tourist,2=moonshot", report)
        with self.assertRaises(ValueError):
            live.expected_plans("1=tourist,3=holy", report)
        seats = list(range(1, 8))
        table = ",".join(f"{id}=moonshot" for id in seats)
        self.assertEqual(set(live.expected_plans(table, dict(report, lineup="strong", seats=seats)).values()),
                         {"workshop:moonshot"})

    def test_cli_accepts_each_assigned_lineup_for_a_fresh_comparison(self):
        for key in ("mixed", "strong", "split"):
            args = ["trial", str(self.content), "--compare-native", str(self.source), "--lineup", key, "--turns", "3"]
            with self.subTest(lineup=key), patch.object(sys, "argv", args), patch.object(sys, "platform", "darwin"), \
                    patch.object(trial.shutil, "which", return_value="lua5.1"), patch.object(trial.signal, "signal"), \
                    patch.object(trial, "verify", side_effect=RuntimeError("reached verification")):
                with self.assertRaisesRegex(RuntimeError, "reached verification"):
                    trial.main()

    def test_reject_saved_timing_or_single_round_before_launch(self):
        for extra in (["--opening", "save"], ["--lineup", "split", "--turns", "1"], ["--turns", "1"]):
            args = ["trial", str(self.content), "--compare-native", str(self.source)] + extra
            with patch.object(sys, "argv", args), patch.object(sys, "platform", "darwin"), \
                    patch.object(trial.argparse.ArgumentParser, "error", side_effect=ValueError) as error:
                with self.assertRaises(ValueError):
                    trial.main()
                self.assertIn("fresh", error.call_args.args[0])


if __name__ == "__main__":
    unittest.main()
