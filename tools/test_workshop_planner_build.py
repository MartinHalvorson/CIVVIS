"""The reference and all Lua pages must be ready before the first replay."""
from pathlib import Path
import subprocess
import sys
import tempfile
import threading
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import workshop_planner as release  # noqa: E402


class Build(unittest.TestCase):
    def exercise(self, jobs, *, fail=None):
        native, translated = threading.Event(), threading.Event()
        meet = threading.Barrier(2, timeout=5)
        roster = {"one": "One", "two": "Two"}
        plans = ["workshop:" + name for name in roster]
        lanes = {"one": "civvis", "two": "civvis"}

        def compile_worker(path, count, *, symbols):
            self.assertEqual((count, symbols), (jobs, True))
            path.write_bytes(b"module")

        def reference(command, *, cwd, check):
            self.assertTrue(check)
            self.assertEqual(cwd, release.ROOT)
            self.assertEqual(command[command.index("--jobs") + 1], str(max(1, jobs - 1)))
            if jobs > 1:
                meet.wait()
            if fail == "cargo":
                raise subprocess.CalledProcessError(1, command)
            native.set()

        def render(binary):
            self.assertEqual(binary, b"module")
            if jobs > 1:
                meet.wait()
            else:
                self.assertTrue(native.is_set())
            if fail == "lua":
                raise ValueError("translation failed")
            translated.set()
            return {"CivvisPlanner.lua": 'include("CivvisPlanner0000")\n',
                    "CivvisPlanner0000.lua": "-- page\n"}

        def replay(folder, wasm, events, agents, sample):
            self.assertTrue(native.is_set() and translated.is_set())
            self.assertEqual((folder / "CivvisPlanner0000.lua").read_bytes(), b"-- page\n")
            self.assertIn('CivvisPlanner.shared="tested"', (folder / "CivvisPlanner.lua").read_text())
            sample.update(seats=agents)
            return {name: events.name for name in agents}

        with tempfile.TemporaryDirectory() as tmp, \
                patch.object(release.shutil, "which", return_value=True), \
                patch.object(release.worker, "build", side_effect=compile_worker), \
                patch.object(release.worker, "Instance") as instance, \
                patch.object(release.solo, "planner_lanes", return_value=lanes), \
                patch.object(release, "plans", return_value=plans), \
                patch.object(release.workshop_sources, "local", return_value="tested"), \
                patch.object(release.subprocess, "run", side_effect=reference), \
                patch.object(release.planner, "render", side_effect=render), \
                patch.object(release, "replay", side_effect=replay) as check:
            instance.return_value.__enter__.return_value.roster.return_value = roster
            if fail:
                with self.assertRaises(ValueError if fail == "lua" else subprocess.CalledProcessError):
                    release.compile_and_test(jobs, Path(tmp))
                check.assert_not_called()
                self.assertTrue((native if fail == "lua" else translated).is_set())
                return
            samples = {}
            pages, receipt = release.compile_and_test(jobs, Path(tmp), samples)
            self.assertEqual(receipt["sha256"], release.checksums(pages))
            self.assertEqual(set(samples), {event.name for event in release.EVENTS})
            for rows in samples.values():
                self.assertCountEqual([name for row in rows for name in row["seats"]], plans + ["civvis"])
            self.assertEqual(receipt["live_replay"], {e.name: {"civvis": e.name} for e in release.EVENTS})
            self.assertEqual(receipt["replay"],
                             {e.name: {name: e.name for name in plans} for e in release.EVENTS})

    def test_one_job_stays_serial(self):
        self.exercise(1)

    def test_parallel_build_respects_the_job_limit_and_joins_before_replay(self):
        self.exercise(2)
        self.exercise(4)

    def test_both_failures_join_the_other_work_and_skip_replay(self):
        for failure in ("lua", "cargo"):
            with self.subTest(failure=failure):
                self.exercise(2, fail=failure)


if __name__ == "__main__":
    unittest.main()
