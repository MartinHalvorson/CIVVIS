"""The reference and all Lua pages must be ready before the first replay."""
import json
from pathlib import Path
import shutil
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
        roster = {f"plan{i}": f"Plan {i}" for i in range(8)}
        plans = ["workshop:" + name for name in roster]
        lanes = dict.fromkeys(roster, "civvis")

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

        def row(event):
            return dict(event=event.name, memory_bytes=0)

        def replay(folder, wasm, recordings, groups, samples, compiled):
            self.assertEqual(compiled, folder / "replay")
            self.assertTrue(native.is_set() and translated.is_set())
            self.assertEqual((folder / "CivvisPlanner0000.lua").read_bytes(), b"-- page\n")
            self.assertIn('CivvisPlanner.shared="tested"', (folder / "CivvisPlanner.lua").read_text())
            self.assertEqual(recordings, release.EVENTS)
            self.assertEqual(len(groups), jobs)
            samples.update({event.name: [dict(seats=agents) for agents in groups] for event in recordings})
            return [{event.name: {name: row(event) for name in agents} for event in recordings}
                    for agents in groups]

        with tempfile.TemporaryDirectory() as tmp, \
                patch.object(release.shutil, "which", return_value=True), \
                patch.object(release.worker, "build", side_effect=compile_worker), \
                patch.object(release.worker, "Instance") as instance, \
                patch.object(release.solo, "planner_lanes", return_value=lanes), \
                patch.object(release, "plans", return_value=plans), \
                patch.object(release.workshop_sources, "local", return_value="tested"), \
                patch.object(release, "_compile_pages", return_value=Path(tmp) / "replay") as compile_pages, \
                patch.object(release.subprocess, "run", side_effect=reference), \
                patch.object(release.planner, "render", side_effect=render), \
                patch.object(release, "replay", side_effect=replay) as check:
            instance.return_value.__enter__.return_value.roster.return_value = roster
            if fail:
                with self.assertRaises(ValueError if fail == "lua" else subprocess.CalledProcessError):
                    release.compile_and_test(jobs, Path(tmp))
                check.assert_not_called()
                compile_pages.assert_not_called()
                self.assertTrue((native if fail == "lua" else translated).is_set())
                return
            samples = {}
            pages, receipt = release.compile_and_test(jobs, Path(tmp), samples)
            compile_pages.assert_called_once_with(Path(tmp), pages)
            check.assert_called_once()
            self.assertEqual(receipt["sha256"], release.checksums(pages))
            self.assertEqual(set(samples), {event.name for event in release.EVENTS})
            for rows in samples.values():
                self.assertCountEqual([name for row in rows for name in row["seats"]], plans + ["civvis"])
            self.assertEqual(receipt["live_replay"], {e.name: {"civvis": row(e)} for e in release.EVENTS})
            self.assertEqual(receipt["replay"],
                             {e.name: {name: row(e) for name in plans} for e in release.EVENTS})

    def test_one_job_stays_serial(self):
        self.exercise(1)

    def test_parallel_build_respects_the_job_limit_and_joins_before_replay(self):
        self.exercise(2)
        self.exercise(4)

    def test_both_failures_join_the_other_work_and_skip_replay(self):
        for failure in ("lua", "cargo"):
            with self.subTest(failure=failure):
                self.exercise(2, fail=failure)


class Replay(unittest.TestCase):
    @unittest.skipUnless(shutil.which("node"), "needs Node")
    def test_one_seat_cannot_leave_its_memory_peak_to_the_next(self):
        from io import BytesIO
        from test_workshop_planner import Builder, I32, PAGES, i32

        # One page per request. Frames in one match see the preceding
        # growth, but the next seat must start at the original size.
        module = Builder()
        decide = module.add((I32,), I32, [], i32(1) + b"\x40\x00\x1a" + i32(0))
        with tempfile.TemporaryDirectory() as tmp:
            wasm = Path(tmp) / "grow.wasm"
            wasm.write_bytes(module.finish(decide))
            with release._LuaCases(wasm) as cases:
                cases.stream = BytesIO()
                cases.seat = 1
                cases.genomes = []
                for frames in (2, 1):
                    cases.start_match(1)
                    for step in range(1, frames + 1):
                        cases.ask(dict(plan="jack", format="genome", turn=0, frame=0))
                        self.assertEqual(cases.memory, (PAGES[0] + step) * release.worker.PAGE)

    @unittest.skipUnless(shutil.which("lua5.1"), "needs Lua 5.1")
    def test_bytecode_is_local_to_the_verified_pages_and_runs_in_a_fresh_process(self):
        pages = {"CivvisPlanner.lua": 'include("CivvisPlanner0000")\n',
                 "CivvisPlanner0000.lua": 'count=(count or 0)+1\nio.write("page ",count,"\\n")\n'}
        with tempfile.TemporaryDirectory() as tmp:
            source = Path(tmp)
            for name, text in pages.items():
                (source / name).write_bytes(text.encode())
            folder = release._compile_pages(source, pages)
            self.assertCountEqual((p.name for p in folder.iterdir()), pages)
            for name, text in pages.items():
                self.assertEqual((source / name).read_bytes(), text.encode())
                self.assertTrue((folder / name).read_bytes().startswith(b"\x1bLua"))
            for directory in (source, folder, folder):
                reply = subprocess.check_output([release.worker.lua_command(), "-e", release.DRIVER],
                                                cwd=directory, input="", text=True)
                self.assertEqual(reply, "page 1\n")
            with self.assertRaises(FileExistsError):
                release._compile_pages(source, pages)

    def test_lua_gets_the_genome_and_every_verified_frame_once(self):
        plans = ["workshop:jack", "civvis"]
        expected = bytearray()
        replies = iter([b'{"id":"jack"}', b"move\r\n", b"", b'{"id":"live"}', b"buy\n", b"sell\n"])

        def verify(instance, native, events, agents, limit, output):
            self.assertEqual((agents, limit, output), (plans, 0, "tsv"))
            for plan in agents:
                instance.reset()
                expected.extend(b"reset 0 0\n")
                for fmt, turn, frame, data, wire in [("genome", 0, 0, b"", b""),
                                                     ("tsv", 9, 0, b"first\n", b"first\n"),
                                                     ("tsv", 9, 1, b"more~\x1a\n", b"more~~~z\n")]:
                    header = dict(plan=plan, format=fmt, turn=turn, frame=frame)
                    answer = instance.ask(header, data)
                    request = json.dumps(header, separators=(",", ":")).encode() + b"\n" + wire
                    answer = answer.replace(b"\r", b"~r")
                    expected.extend(f"{plan}/{fmt}/{turn}/{frame} {len(request)} {len(answer)}\n".encode())
                    expected.extend(request + answer)
            return {p: dict(frames=2, orders=1, replans=1) for p in plans}

        def lua(cmd, *, stdin, **kwargs):
            self.assertEqual(cmd[0], shutil.which("lua5.1") or "lua5.1")
            self.assertEqual(stdin.read(), expected)
            return subprocess.CompletedProcess(cmd, 0, b"3\n1\n2\n7\n9\n2\n3\n4\n5\n")

        worker = release.worker
        with (patch.object(worker.Instance, "__enter__", lambda x: x),
              patch.object(worker.Instance, "__exit__", lambda *args: None),
              patch.object(worker.Instance, "reset") as reset,
              patch.object(worker.Instance, "ask", side_effect=replies) as ask,
              patch.object(worker, "verify_worker", side_effect=verify),
              patch.object(subprocess, "run", side_effect=lua) as run):
            sample = {}
            release.replay(Path("."), Path("worker"), (worker.FIXTURE,), [plans], sample)
            sample = sample[worker.FIXTURE.name][0]
            self.assertEqual((reset.call_count, ask.call_count, run.call_count), (2, 6, 1))
            self.assertEqual(sample["seats"][plans[0]]["slowest_turn"], 16)
            self.assertEqual(sample["seats"][plans[1]]["slowest_turn"], 9)

    def test_incomplete_or_divergent_native_match_never_runs_lua(self):
        worker = release.worker
        with (patch.object(worker.Instance, "__enter__", lambda x: x),
              patch.object(worker.Instance, "__exit__", lambda *args: None),
              patch.object(worker, "verify_worker") as verify,
              patch.object(subprocess, "run") as run):
            verify.return_value = {"jack": dict(frames=2, orders=1, replans=1)}
            for failure in (None, ValueError("order mismatch")):
                verify.side_effect = failure
                with self.assertRaisesRegex(ValueError, "order mismatch" if failure else "incomplete"):
                    release.replay(Path("."), Path("worker"), (worker.FIXTURE,), [["jack"]])
            run.assert_not_called()

    def test_workers_share_games_without_reordering_samples(self):
        boards = (Path("opening"), Path("short"), Path("long"))
        groups = [["a"], ["b"]]
        finished = threading.Event()
        seen = []

        def record(cases, board, agents, stream):
            agent, = agents
            size = {"opening": 1, "long": 30, "short": 20}[board.name]
            size += 5 if agent == "a" else 0
            stream.write(f"{agent} {board}".ljust(size).encode())
            cases.turns = [size]
            return {agent: board.name}

        def play(cmd, *, cwd, stdin, **kwargs):
            data = stdin.read()
            agent, name = data.decode().split()
            self.assertEqual(cwd, Path("source" if name == "opening" else "compiled"))
            seen.append((agent, name))
            if agent == "a" and name == "long":
                self.assertTrue(finished.wait(timeout=5))
            if agent == "a" and name == "short":
                finished.set()
            return subprocess.CompletedProcess(cmd, 0, f"{len(data)}\n2\n3\n4\n".encode())

        with (patch.object(release._LuaCases, "__enter__", lambda x: x),
              patch.object(release._LuaCases, "__exit__", lambda *args: None),
              patch.object(release._LuaCases, "record", record),
              patch.object(subprocess, "run", side_effect=play)):
            samples = {}
            rows = release.replay(Path("source"), Path("worker"), boards, groups, samples, Path("compiled"))
        self.assertCountEqual(seen, [(agent, event.name) for agent in "ab" for event in boards])
        self.assertEqual(rows, [{event.name: {agent: event.name} for event in boards} for agent in "ab"])
        self.assertEqual([row["load"] for row in samples["short"]], [25, 20])
        self.assertEqual([row["load"] for row in samples["long"]], [35, 30])

    def test_lua_failure_closes_streams_and_never_publishes_partial_timings(self):
        streams = []
        samples = {}

        def record(cases, board, agents, stream):
            streams.append(stream)
            cases.turns = [12]
            return {agents[0]: board.name}

        with (patch.object(release._LuaCases, "__enter__", lambda x: x),
              patch.object(release._LuaCases, "__exit__", lambda *args: None),
              patch.object(release._LuaCases, "record", record),
              patch.object(subprocess, "run", side_effect=subprocess.CalledProcessError(1, "lua5.1"))):
            with self.assertRaises(subprocess.CalledProcessError):
                release.replay(Path("."), Path("worker"), (Path("game"),), [["a"], ["b"]], samples)
        self.assertEqual(len(streams), 2)
        self.assertTrue(all(s.closed for s in streams))
        self.assertEqual(samples, {})

    def test_two_recordings_share_wasm_with_fresh_matches_and_lua_processes(self):
        worker = release.worker
        boards = (worker.FIXTURE, worker.FIXTURE.with_name("live_mirror_rival_events.jsonl"))

        def verify(instance, native, events, agents, limit, output):
            instance.reset()
            instance.ask(dict(plan="jack", format="genome", turn=0, frame=0))
            frames = 2 if events == boards[0] else 3
            for frame in range(frames):
                instance.ask(dict(plan="jack", format="tsv", turn=1 + frame // 2, frame=frame % 2))
            return {"jack": dict(frames=frames, orders=1, replans=1)}

        ticks = iter([b"100\n1\n2\n3\n4\n", b"101\n5\n6\n7\n8\n9\n"])
        seats = iter([0, 3])
        folders = iter([Path("."), Path("replay")])
        with (patch.object(worker.Instance, "__enter__", lambda x: x),
              patch.object(worker.Instance, "__exit__") as closed,
              patch.object(worker.Instance, "reset") as reset,
              patch.object(worker.Instance, "ask", return_value=b""),
              patch.object(worker, "verify_worker", side_effect=verify),
              patch.object(subprocess, "run") as lua):
            def read(cmd, *, stdin, **kwargs):
                closed.assert_called_once()
                self.assertEqual(kwargs["cwd"], next(folders))
                self.assertTrue(stdin.read().startswith(f"reset {next(seats)} 0\njack/genome/".encode()))
                return subprocess.CompletedProcess(cmd, 0, next(ticks))

            lua.side_effect = read
            samples = {}
            rows = release.replay(Path("."), Path("worker"), boards, [["jack"]], samples, Path("replay"))
            self.assertEqual((reset.call_count, lua.call_count), (2, 2))
            self.assertEqual([row["jack"]["frames"] for row in rows[0].values()], [2, 3])
            self.assertEqual([sample[0]["load"] for sample in samples.values()], [100, 101])
            self.assertEqual([sample[0]["loader"] for sample in samples.values()], ["source", "bytecode"])
            self.assertEqual(samples[boards[1].name][0]["seats"]["jack"]["slowest_turn"], 15)


if __name__ == "__main__":
    unittest.main()
