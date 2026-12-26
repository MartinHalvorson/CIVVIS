"""The paired Workshop timing report must reject changed moves and count replans."""
from pathlib import Path
import json
import shutil
import sys
import tempfile
import unittest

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
                self.assertEqual(row["mean_turn_cpu_s"] * 2, row["decision_cpu_s"])
                self.assertEqual(row["max_turn_cpu_s"], row["p95_turn_cpu_s"])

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
