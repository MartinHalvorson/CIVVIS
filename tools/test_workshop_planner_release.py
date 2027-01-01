"""The public build fails closed on stale decisions, a changed roster or a bad translation."""
from __future__ import annotations

import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch
import zipfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
import workshop_planner as release  # noqa: E402
from test_workshop_battles import sample_actions, sample_orders  # noqa: E402
from civ6_control import rivals, solo, workshop  # noqa: E402

PAGES = {"CivvisPlanner.lua": 'include("CivvisPlanner0000")\n', "CivvisPlanner0000.lua": "-- local test\n"}


class Package(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.folder = Path(tmp.name)

    def swap(self, key, value):
        hook = patch.object(release, key, value)
        self.addCleanup(hook.stop)
        return hook.start()

    def test_source_receipt_matches_posix_checkout_and_keeps_binary_bytes(self):
        self.swap("ROOT", self.folder)
        # POSIX compares path components case-sensitively. Sorting a flat
        # string would also put a.rs before a/b.rs, reversing these two.
        contents = {"Z.lua": b"return 1\n", "a/b.rs": b"fn f() {}\n",
                    "a.rs": b"mod b;\n", "asset.png": b"\x89PNG\r\n\x1a\n"}
        files = []
        expected = hashlib.sha256()
        for name, data in contents.items():
            file = self.folder / name
            file.parent.mkdir(exist_ok=True)
            file.write_bytes(data if name.endswith(".png") else data.replace(b"\n", b"\r\n"))
            files.append(file)
            expected.update(name.encode() + b"\0" + hashlib.sha256(data).digest())
        self.assertEqual(release.fingerprint([*reversed(files), files[0]]), expected.hexdigest())
        files[-1].write_bytes(contents["asset.png"].replace(b"\r\n", b"\n"))
        self.assertNotEqual(release.fingerprint(files), expected.hexdigest())
        files[-1].write_bytes(contents["asset.png"])
        files[0].write_bytes(b"return 2\r\n")
        self.assertNotEqual(release.fingerprint(files), expected.hexdigest())

    def test_new_boards_are_discovered_and_missing_required_boards_fail_closed(self):
        opening = self.folder / release.worker.FIXTURE.name
        for event in release.EVENTS:
            (self.folder / event.name).touch()
        extra = self.folder / "live_mirror_next_events.jsonl"
        extra.touch()
        self.assertIn(extra, release.recordings(opening))
        for case in ("points", "war", "assault", "rise_and_fall", "standard_rules", "rival"):
            board = self.folder / f"live_mirror_{case}_events.jsonl"
            board.unlink()
            with self.assertRaisesRegex(FileNotFoundError, board.name):
                release.recordings(opening)
            board.touch()

    def test_replans_cover_nonzero_seats_war_and_a_last_city_breach(self):
        def observations(case):
            path = next(p for p in release.EVENTS if p.name == f"live_mirror_{case}_events.jsonl")
            events = list(map(json.loads, path.read_bytes().splitlines()))
            return (next(e for e in events if e["kind"] == "seat"),
                    [e for e in events if e["kind"] == "state"])

        def opponent(board):
            return next(r for r in board["rivals"] if r["player"] == 3)

        seat, rival = observations("rival")
        self.assertGreater(seat["local_player"], 0)
        self.assertIn(0, [r["player"] for r in rival[0]["rivals"]])

        _, war = observations("war")
        self.assertTrue(opponent(war[0])["can_declare"])
        self.assertFalse(opponent(war[0])["at_war"])
        self.assertEqual(war[0]["turn"], war[1]["turn"])
        self.assertGreater(war[1]["frame"], war[0]["frame"])
        self.assertTrue(opponent(war[1])["at_war"])

        seat, attack = observations("assault")
        self.assertFalse(seat["victories"]["religious"])
        city, = opponent(attack[0])["cities"]
        self.assertLess(city["damage"], city["max_damage"])
        last = attack[-1]
        self.assertTrue(opponent(last)["at_war"])
        breached, = opponent(last)["cities"]
        self.assertEqual(city["id"], breached["id"])
        self.assertEqual(breached["damage"], breached["max_damage"])
        self.assertEqual(breached["wall_damage"], breached["max_wall_damage"])
        self.assertTrue(any(u["kind"] == "UNIT_POLISH_HUSSAR" and u["moves"] > 0
                            and u["attacks_remaining"] > 0 and u["x"] == breached["x"] + 1
                            and u["y"] == breached["y"] for u in last["units"]))

    def test_menu_bridge_and_deployment_must_match(self):
        sql = "( 'CivvisLineups', 'site', 'site'),('CivvisLineups', 'one', 'One')"
        roster = {"one": "One"}
        lanes = {"one": "civvis"}
        self.assertEqual(release.plans(roster, sql, lanes), ["workshop:one"])
        for args in (({}, "", {}), (roster, sql, {}), (roster, sql + sql, lanes),
                     (roster, sql.replace("'One'", "'Two'"), lanes), ({**roster, "two": "Two"}, sql, lanes)):
            with self.subTest(args=args), self.assertRaisesRegex(ValueError, "rosters"):
                release.plans(*args)

    def test_changed_page_also_changes_the_build_the_game_reports(self):
        payload = rivals.files(PAGES)
        self.assertTrue(payload["CivvisRivals.lua"].startswith(f'local build = "{rivals.build_id(payload)}"\n'))
        other = rivals.files({**PAGES, "CivvisPlanner0000.lua": "-- different\n"})
        self.assertNotEqual(payload["CivvisRivals.lua"], other["CivvisRivals.lua"])
        with self.assertRaisesRegex(ValueError, "planner"):
            rivals.files({})

    def test_missing_invalid_or_oversize_scripts_are_rejected(self):
        for pages in ({}, {"CivvisPlanner.lua": "x"}, {**PAGES, "../file": "x"},
                      {**PAGES, "CivvisPlanner0002.lua": "-- gap"},
                      {**PAGES, "CivvisPlanner.lua": "-- page silently dropped"},
                      {**PAGES, "CivvisPlanner0000.lua": "x" * (release.planner.MAX_SOURCE + 1)}):
            with self.assertRaisesRegex(ValueError, "planner"):
                release.checksums(pages)

    def test_footprint_counts_encoded_bytes_and_guards_windows_pages(self):
        body = "-- é\r\n" + "\n" * 500
        pages = {**PAGES, "CivvisPlanner0000.lua": body}
        size = release.footprint(pages)
        self.assertEqual(size["files"], 2)
        self.assertEqual(size["bytes"], len((PAGES["CivvisPlanner.lua"] + body).encode()))
        self.assertEqual(size["largest"], len(body.encode()))
        self.assertEqual(size["largest_crlf"], size["largest"] + 500)
        with patch.object(release.install, "LUA_SIZE_KNOWN_GOOD", size["largest_crlf"]):
            release.checksums(pages)
            with self.assertRaisesRegex(ValueError, "CRLF"):
                release.checksums({**pages, "CivvisPlanner0000.lua": body + "x"})

    def test_cpu_sample_separates_initialization_and_sums_replans(self):
        ticks = b"100\n20\n3\n8\n7\n10\n22\n4\n0\n0\n0\n"
        turns = [45, 45, 46]
        sample = release.cpu_sample(ticks, ["a", "b"], turns)
        self.assertEqual(sample["load"], 100)
        self.assertEqual(sample["seats"]["a"], dict(new=20, genome=3, frames=3, turns=2,
                                                    decisions=25, slowest_turn=15))
        self.assertEqual(sample["seats"]["b"]["slowest_turn"], 0)
        for bad in (b"", ticks + b"5\n", ticks[:-2], ticks.replace(b"20", b"-1")):
            with self.assertRaisesRegex(ValueError, "CPU sample"):
                release.cpu_sample(bad, ["a", "b"], turns)

    def test_rebuilds_when_inputs_change_and_only_commits_completed_results(self):
        self.swap("CACHE", self.folder / "cache.zip")
        self.swap("ROOT", self.folder)
        key = self.folder / "code"
        key.write_text("one")
        self.swap("source_id", lambda: release.fingerprint([key]))
        sql = (rivals.SOURCE / "CivvisSetup.sql").read_text(encoding="utf-8")
        labels = dict(release.re.findall(r"\(\s*'CivvisLineups',\s*'(\w+)',\s*'([^']+)'", sql))
        roster = {name: labels[name] for name in solo.planner_lanes()}

        def fake_build(jobs, directory, samples):
            if samples is not None:
                samples["sample"] = 1
            scores = {}
            for e in release.EVENTS:
                stamps = [h for h, _ in release.worker.frames(e, 0)]
                scores[e.name] = {name: dict(frames=len(stamps), orders=3, replans=sum(h["frame"] > 0 for h in stamps),
                                             orders_sha256=sample_orders(name), genome_sha256="b" * 64,
                                             battle_actions=sample_actions(e.name),
                                             by_kind={"unit": 1, "produce": 1, "order_verified": 1})
                                  for name in release.plans(roster, sql, solo.planner_lanes())}
            live = {file: {lane: dict(next(iter(rows.values())), orders_sha256=sample_orders(lane))
                           for lane in set(solo.planner_lanes().values())}
                    for file, rows in scores.items()}
            return PAGES, {"roster": roster, "sha256": release.checksums(PAGES),
                           "replay": scores, "live_replay": live}

        with patch.object(release, "compile_and_test", side_effect=fake_build) as build:
            samples = {}
            a = release.certified(samples=samples)
            self.assertEqual(samples, {"sample": 1})
            self.assertEqual(a, release.certified(samples=samples))
            self.assertFalse(samples)
            coverage = a[1]["replay"][release.EVENTS[0].name]
            frames = release.worker.frames

            def zero_seats(event, limit):
                for stamp, data in frames(event, limit):
                    yield dict(stamp, seat=0), data

            with patch.object(release.worker, "frames", zero_seats), self.assertRaisesRegex(ValueError, "nonzero seat"):
                release.validate_replay(a[1], list(coverage))
            with self.assertRaisesRegex(ValueError, "live_replay"):
                release.validate_replay(dict(a[1], live_replay={}), list(coverage))
            war = a[1]["live_replay"]["live_mirror_war_events.jsonl"]
            for actions in (None, "declaration", [0], ["city fire", "ranged fire"]):
                with patch.dict(war["domination"], battle_actions=actions), self.assertRaises(ValueError):
                    release.validate_replay(a[1], list(coverage))
            with patch.dict(war["domination"]), self.assertRaisesRegex(ValueError, "declaration"):
                del war["domination"]["battle_actions"]
                release.validate_replay(a[1], list(coverage))
            with patch.dict(war), self.assertRaisesRegex(ValueError, "live_replay"):
                del war["domination"]
                release.validate_replay(a[1], list(coverage))
            row = coverage[next(iter(coverage))]
            for field in ("orders_sha256", "genome_sha256"):
                for sample in (row, war["domination"]):
                    with patch.dict(sample), self.assertRaisesRegex(ValueError, field):
                        del sample[field]
                        release.validate_replay(a[1], list(coverage))
            with patch.dict(row, genome_sha256="c" * 64), self.assertRaisesRegex(ValueError, "changed settings"):
                release.validate_replay(a[1], list(coverage))
            for bad in (None, {"order_verified": 3}, {"unit": 3}, {"produce": 3},
                        {"unit": 1, "produce": 2, "combat_policy": 1}, {"unit": 3, "produce": 0},
                        {"unit": -1, "produce": 4}, {"unit": True, "produce": 2}):
                with self.subTest(bad=bad), patch.dict(row, by_kind=bad):
                    with self.assertRaisesRegex(ValueError, "coverage"):
                        release.validate_replay(a[1], list(coverage))
            row["frames"] -= 1
            with self.assertRaisesRegex(ValueError, "coverage"):
                release.validate_replay(a[1], list(coverage))
            self.assertEqual(build.call_count, 1)
            key.write_text("two")
            b = release.certified()
            self.assertNotEqual(a[1]["source"], b[1]["source"])
            self.assertEqual(build.call_count, 2)
            old = release.CACHE.read_bytes()
            key.write_text("three")

            def move(*args):
                key.write_text("four")
                return fake_build(*args)
            build.side_effect = move
            with self.assertRaisesRegex(ValueError, "sources changed"):
                release.certified()
            build.side_effect = ValueError("planner disagrees")
            with self.assertRaisesRegex(ValueError, "planner disagrees"):
                workshop.build_item(self.folder / "stage")
            self.assertFalse((self.folder / "stage").exists())
            self.assertEqual(release.CACHE.read_bytes(), old)

            key.write_text("two")
            last = b[1]["replay"][release.EVENTS[-1].name]
            with patch.dict(last[next(iter(last))], by_kind={"combat_policy": 3}):
                with zipfile.ZipFile(release.CACHE, "w") as z:
                    z.writestr("receipt.json", json.dumps(b[1]))
                    for name, body in PAGES.items():
                        z.writestr(name, body)
                with self.assertRaisesRegex(ValueError, "coverage"):
                    release.certified()
            with zipfile.ZipFile(release.CACHE, "w") as z:
                z.writestr("receipt.json", json.dumps(b[1]))
                for name, body in PAGES.items():
                    z.writestr(name, body + "-- modified\n")
            with self.assertRaisesRegex(ValueError, "cached planner"):
                release.certified()

    @unittest.skipUnless(shutil.which("lua5.1"), "requires Lua 5.1")
    def test_driver_compares_every_byte_and_starts_new_seats(self):
        (self.folder / "CivvisPlanner.lua").write_text(
            'function decide(self,req)\n'
            '    if self.i==0 then assert(req=="a\\n\\tb~r\\026\\r\\n") end\n'
            '    self.i=self.i+1; return req..self.i\nend\n'
            'CivvisPlanner={new=function(seat) return {i=seat,decide=decide} end}\n')
        first = release.worker.lua_request(b"a\n\tb~r\x1a\r\n")
        data = (f"reset 0 0\none {len(first)} {len(first)+1}\n".encode()
                + first + first + b"1two 1 2\ncc2reset 2 0\nthree 1 2\ndd3")
        cli = release.worker.lua_command()
        reading = subprocess.check_output([cli, "-e", "local measure=true\n" + release.DRIVER],
                                          cwd=self.folder, input=data, timeout=5)
        self.assertEqual(len(reading.splitlines()), 6)
        self.assertTrue(all(int(n) >= 0 for n in reading.splitlines()))
        for stream, passed in ((data, True), (data[:-1] + b"4", False)):
            proc = subprocess.run([cli, "-e", release.DRIVER], input=stream, cwd=self.folder,
                                  capture_output=True, timeout=5)
            self.assertEqual(proc.returncode == 0, passed, proc.stderr)
            self.assertEqual(proc.stdout, b"")
            if not passed:
                self.assertIn(b"three differs at byte 2", proc.stderr)

    @unittest.skipUnless(shutil.which("lua5.1"), "requires Lua 5.1")
    def test_driver_fails_a_planner_that_works_too_long_without_a_break(self):
        # The same work each time, five million turns of a loop. What counts is
        # how often it stops, also after the last stop.
        (self.folder / "CivvisPlanner.lua").write_text(
            'function decide(self,req,tick)\n'
            '    local every=tonumber(req)\n'
            '    for i=1,5000000 do if i%every==0 and tick then tick() end end\n'
            '    return "x"\nend\n'
            'CivvisPlanner={new=function() return {decide=decide} end}\n')
        cli = release.worker.lua_command()
        for every, passed in ((b"100000", True), (b"4000000", False), (b"9000000", False)):
            data = b"reset 0 0\njack/tsv/9/1 7 1\n" + every.rjust(7) + b"x"
            proc = subprocess.run([cli, "-e", release.DRIVER], input=data, cwd=self.folder,
                                  capture_output=True, timeout=60)
            self.assertEqual(proc.returncode == 0, passed, proc.stderr)
            if not passed:
                self.assertRegex(proc.stderr, rb"jack/tsv/9/1: [\d.]+ million Lua instructions without a break")
        # A measured run has no hook and no breaks, as before.
        subprocess.run([cli, "-e", "local measure=true\n" + release.DRIVER], input=data, cwd=self.folder,
                       capture_output=True, timeout=60, check=True)


if __name__ == "__main__":
    unittest.main()
