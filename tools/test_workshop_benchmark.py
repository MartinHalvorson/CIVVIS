"""The paired Workshop timing report must reject changed moves and count replans."""
import contextlib
import gzip
import hashlib
import io
import json
from pathlib import Path
import shutil
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import workshop_benchmark as bench  # noqa: E402


FAKE = r"""
CivvisPlanner = {}
function CivvisPlanner.new(seat)
    assert(seat == 3)
    local calls = 0
    return {decide = function(self, request, tick)
        calls = calls + 1
        assert(request:match('"plan":"workshop:jack"'))
        assert(request:find('private', 1, true))
        local turn,frame = request:match('"turn":(%d+),"frame":(%d+)')
        assert(calls == tonumber(turn) + tonumber(frame) or calls == 3)
        tick()
        local order = frame == "0" and "keep" or "move"
        return turn.."\t"..frame.."\t1\nunit\t5\t"..order.."\t1\t0\n"
    end}
end
"""


@unittest.skipUnless(shutil.which("lua5.1"), "needs Lua 5.1")
class Benchmark(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix="planner timings ")
        self.addCleanup(tmp.cleanup)
        root = Path(tmp.name)
        self.old, self.new = root / "before", root / "after"
        for content in (self.old, self.new):
            content.mkdir()
            (content / "CivvisPlanner.lua").write_text(FAKE)
        self.events = root / "events"
        events = [{"kind": "seat", "local_player": 3}]
        events.extend(dict(kind="state", turn=t, frame=f, run="private")
                      for t, f in [(1, 0), (1, 1), (2, 0)])
        self.events.write_text("".join(json.dumps(item) + "\n" for item in events))

    def run_pair(self, pairs=1):
        return bench.compare(self.old, self.new, self.events, "jack", pairs)

    def test_turn_includes_every_replan_and_each_pair_swaps_priority(self):
        data = self.run_pair(2)
        self.assertEqual([list(pair) for pair in data["pairs"]], [["before", "after"], ["after", "before"]])
        self.assertEqual((data["turns"], data["frames"], data["replans"]), (2, 3, 1))
        self.assertNotIn("private", json.dumps(data))
        self.assertEqual(data["before"], data["after"])
        for pair in data["pairs"]:
            for row in pair.values():
                self.assertEqual((row["orders"], row["checkpoints"]), (3, 3))
                self.assertEqual(row["by_kind"], {"unit": 3})
                timer = "wall" if sys.platform == "win32" else "cpu"
                self.assertEqual(row[f"mean_turn_{timer}_s"] * 2, row[f"decision_{timer}_s"])
                self.assertEqual(row[f"max_turn_{timer}_s"], row[f"p95_turn_{timer}_s"])
                self.assertGreaterEqual(row["replay_user_cpu_s"], 0)
                self.assertGreater(row["replay_wall_s"], 0)

    def test_native_windows_lua_reports_elapsed_time_for_load_and_decisions(self):
        # One second of load, then two seconds per frame including a replan.
        driver = """
            local samples = {0, 1, 1, 3, 3, 5, 5, 7}
            function os.clock() return table.remove(samples, 1) end
        """ + bench.DRIVER
        with patch.object(bench.worker, "LUA_CLOCK", "wall"), patch.object(bench, "DRIVER", driver):
            report = self.run_pair()
        row = report["pairs"][0]["before"]
        self.assertEqual(row["load_wall_s"], 1)
        self.assertEqual(row["decision_wall_s"], 6)
        self.assertEqual(row["max_turn_wall_s"], 4)
        self.assertNotIn("decision_cpu_s", row)
        self.assertNotIn("load_cpu_s", row)
        self.assertEqual(report["median_paired_saving_percent"]["decision_wall_s"], 0)

    def trial(self):
        # The two seats take turns in the same VM. The second seat never
        # sees the first seat's replan, even when the same plan is selected.
        game = self.old.parent / "Automation.log"
        lines = ["unrelated private log entry"]
        for seat, turn, frame in [(3, 1, 0), (3, 1, 1), (5, 1, 0), (3, 2, 0)]:
            plan = "workshop:jack" if seat == 3 else "science"
            stamp = dict(seat=seat, turn=turn, frame=frame, plan=plan, format="tsv")
            request = (json.dumps(stamp, separators=(",", ":")) + "\nprivate – 東京\n").encode()
            order = "move" if frame else "keep"
            reply = f"{turn}\t{frame}\t1\nunit\t5\t{order}\t1\t0\n".encode()
            lines.extend([f"CIVVISLAB replay start {seat} {len(request)} {len(reply)}",
                          "CIVVISLAB replay in " + request.hex(),
                          "CIVVISLAB replay out " + reply.hex()])
        game.write_text("\n".join(lines) + "\n", encoding="utf-8")
        script = FAKE.replace("assert(seat == 3)", "assert(seat == 3 or seat == 5)").replace(
            """request:match('"plan":"workshop:jack"')""",
            """request:match('"plan":"'..(seat == 3 and "workshop:jack" or "science")..'"')""")
        for content in (self.old, self.new):
            (content / "CivvisPlanner.lua").write_text(script)
        path = game.with_name("trial.gz")
        report = dict(seats=[3, 5], replay=dict(frames=4))
        bench.save_trial(game, report, path)
        return game, report, path

    def test_reuse_the_game_seats_and_compare_every_reply_to_the_real_game(self):
        game, report, path = self.trial()
        with gzip.open(path, "rb") as data:
            self.assertNotIn(b"unrelated", data.read())
        with self.assertRaises(FileExistsError):
            bench.save_trial(game, report, path)
        game.unlink()
        proof = bench.compare(self.old, self.new, None, None, 2, trial=path)
        self.assertEqual(proof["plans"], {3: "workshop:jack", 5: "science"})
        self.assertEqual((proof["turns"], proof["frames"], proof["replans"]), (2, 4, 1))
        self.assertEqual(proof["pairs"][0]["after"]["orders"], 4)
        self.assertNotIn("private", json.dumps(proof))
        # Two stages could agree on the same wrong move.
        for content in (self.old, self.new):
            file = content / "CivvisPlanner.lua"
            file.write_text(file.read_text().replace('"move"', '"keep"'))
        with self.assertRaisesRegex(ValueError, "turn 1 frame 1"):
            bench.compare(self.old, self.new, None, None, 1, trial=path)

    def test_mixed_strategies_for_the_same_seat_are_not_a_valid_capture(self):
        _, _, path = self.trial()
        with gzip.open(path, "rb") as data:
            lines = data.readlines()
        lines[2] = lines[2].replace(b"workshop:jack", b"workshop:holy")
        with gzip.open(path, "wb") as data:
            data.writelines(lines)
        with self.assertRaisesRegex(ValueError, "inconsistent seat or plan"):
            bench.compare(self.old, self.new, None, None, 1, trial=path)

    def test_text_mode_keeps_the_recorded_bytes_and_request_receipt(self):
        # A Windows capture can contain CRLF alongside the game's LF. The
        # request digest and the planner must both see the original bytes.
        data = b"private ~n~r~~\x1a\r\n\r\n"
        reply = b"1\t0\t1\nunit\t5\tkeep\t1\t0\n"
        (self.old / "CivvisPlanner.lua").write_text(r"""
            CivvisPlanner = {new=function()
                return {decide=function(self, data)
                    assert(data=="private ~n~r~~\026\r\n\r\n")
                    return "1\t0\t1\nunit\t5\tkeep\t1\t0\n"
                end}
            end}
        """)
        digest = hashlib.sha256()
        with tempfile.TemporaryFile() as stream:
            bench.write_request(stream, digest, 3, data)
            answers, _ = bench.measure(self.old, stream, [dict(seat=3, turn=1, frame=0)], [reply])
        self.assertEqual(answers, [reply])
        self.assertEqual(digest.digest(), hashlib.sha256(f"3 {len(data)}\n".encode() + data).digest())

    def test_trial_cli_saves_only_verified_games_and_separates_reload(self):
        import workshop_trial as trial

        game, report, _ = self.trial()
        report.update(board={}, first=1)
        folder = game.parent / "recorded"
        args = ["trial", str(self.old), "--save-benchmark", str(folder), "--reload", "--lineup", "jack"]
        # Only the trial requires macOS. Keep the host's executable lookup.
        with patch.object(trial, "sys", platform="darwin"), patch.object(sys, "argv", args), \
                patch.object(trial, "verify"), patch.object(trial, "profile", contextlib.nullcontext), \
                patch.object(trial, "Trial") as run, patch.object(trial.signal, "signal"), \
                contextlib.redirect_stderr(io.StringIO()), contextlib.redirect_stdout(io.StringIO()):
            with self.assertRaises(SystemExit):
                trial.main()  # needs a native comparison
            run.assert_not_called()
            args.extend(["--compare-native", str(self.events)])
            run.return_value.out = game.parent
            run.return_value.until = 6
            run.return_value.exercise.side_effect = [dict(report), ValueError("bad replay")]
            with self.assertRaisesRegex(ValueError, "bad replay"):
                trial.main()
            self.assertFalse(folder.exists())
            run.return_value.exercise.side_effect = [dict(report), dict(report)]
            with patch.object(Path, "mkdir", autospec=True, side_effect=Path.mkdir) as create:
                trial.main()
            create.assert_any_call(folder, mode=0o700)
            if sys.platform != "win32":
                self.assertEqual(folder.stat().st_mode & 0o077, 0)
            self.assertEqual({p.name for p in folder.iterdir()}, {"game.jsonl.gz", "resume.jsonl.gz"})
            with self.assertRaises(SystemExit):
                trial.main()  # never overwrite a previous trial
            self.assertEqual(run.call_count, 4)

    def test_a_shortened_trial_is_not_a_faster_game(self):
        _, _, path = self.trial()
        with gzip.open(path, "rb") as data:
            lines = data.readlines()
        with gzip.open(path, "wb") as data:
            data.writelines(lines[:-1])
        with self.assertRaisesRegex(ValueError, "incomplete"):
            bench.compare(self.old, self.new, None, None, 1, trial=path)

    def test_reject_one_different_order_in_a_replan(self):
        (self.new / "CivvisPlanner.lua").write_text(FAKE.replace('"move"', '"keep"'))
        with self.assertRaisesRegex(ValueError, "turn 1 frame 1"):
            self.run_pair()

    def test_empty_comparison_and_missing_image_fail(self):
        with self.assertRaisesRegex(ValueError, "one pair"):
            self.run_pair(0)
        (self.new / "CivvisPlanner.lua").unlink()
        with self.assertRaisesRegex(ValueError, "missing"):
            self.run_pair()

    def test_receipts_and_policies_alone_are_not_a_speed_win(self):
        for kind in ("order_verified", "order_failed", "turn_verified", "combat_policy"):
            (self.old / "CivvisPlanner.lua").write_text(FAKE.replace("unit", kind))
            with self.subTest(kind=kind), self.assertRaisesRegex(ValueError, "no orders"):
                self.run_pair()

    def test_no_order_is_not_a_speed_win(self):
        (self.old / "CivvisPlanner.lua").write_text(FAKE.replace(r'\t1\nunit\t5\t"..order.."\t1\t0\n', r'\t0\n'))
        with self.assertRaisesRegex(ValueError, "no orders"):
            self.run_pair()


if __name__ == "__main__":
    unittest.main()
