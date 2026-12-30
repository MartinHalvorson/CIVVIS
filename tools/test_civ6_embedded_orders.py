"""Stateful Rust-to-Workshop transport and incremental native replay."""
from __future__ import annotations

import json
import os
from pathlib import Path
import shutil
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_embedded_orders as worker  # noqa: E402
from test_workshop_battles import sample_actions, sample_orders  # noqa: E402


class Transport(unittest.TestCase):
    @unittest.skipUnless(shutil.which("lua5.1"), "requires Lua 5.1")
    def test_packaged_constructor_uses_the_recorded_seat_and_resets_between_players(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            (folder / "CivvisPlanner.lua").write_text("""
                function decide(self, request)
                    self.calls = self.calls + 1
                    if request:find('"format":"genome"', 1, true) then
                        -- Stop at the probe, before any native process starts.
                        return '{"error":"genome on seat '..self.id..'"}'
                    end
                    return self.id..':'..self.calls..':'..request
                end
                CivvisPlanner = {new=function(id)
                    return {id=id, calls=0, memory={size=1}, decide=decide}
                end}
            """)
            events = folder / "events.jsonl"
            events.write_bytes(b'{"kind":"seat","local_player":3}\n{"kind":"state","turn":1}\n')
            with worker.PackagedPlanner(folder) as lua:
                for invalid in (-1, True, 2**32 - 1):
                    with self.assertRaisesRegex(ValueError, "invalid seat"):
                        lua.ask(dict(seat=invalid))
                self.assertEqual(lua.ask({}), b'0:1:{}\n')
                # Include header sizes and seat selectors that used to put
                # Ctrl-Z in the length, then verify the next frame as well.
                lua.start_match(25)
                for n, body in enumerate((b"x" * 14, bytes(range(256)) * 32 + b"~~r~n~z\r\n", b""), 1):
                    self.assertEqual(lua.ask(dict(seat=25), body), f'25:{n}:{{"seat":25}}\n'.encode() + body)
                    self.assertEqual(lua.memory, 65536)
                with self.assertRaisesRegex(ValueError, "genome on seat 3"):
                    worker.verify_worker(lua, folder / "unused", events, ["workshop:jack"], 0, "tsv")
                for seat in (3, 0, 3):
                    lua.reset()
                    for count in (1, 2):
                        data = b'{"seat":7}\n'
                        expected = f'{seat}:{count}:{{"seat":{seat},"table":"jack:me"}}\n'.encode() + data
                        self.assertEqual(lua.ask(dict(seat=seat, table="jack:me"), data), expected)
                    with self.assertRaisesRegex(ValueError, "wrong seat"):
                        lua.ask(dict(seat=seat + 1))

    def test_package_option_requires_every_test_profile_in_addition_to_the_named_replay(self):
        import workshop_planner as release
        lanes = {"jack": "civvis", "forward": "civvis", "siege": "domination"}
        plans = ["workshop:" + name for name in lanes]

        def checked(_, native, event, profiles, count, mode):
            self.assertEqual(profiles, plans + ["civvis", "domination"])
            frames = [h for h, _ in worker.frames(event, 0)]
            return {p: dict(frames=len(frames), replans=sum(h["frame"] > 0 for h in frames),
                            orders=2, by_kind=dict(unit=1, produce=1), orders_sha256=sample_orders(p),
                            genome_sha256="b" * 64, battle_actions=sample_actions(event.name)) for p in profiles}

        with tempfile.TemporaryDirectory() as tmp, mock.patch.object(worker, "PackagedPlanner") as lua, \
                mock.patch.object(release.solo, "planner_lanes", return_value=lanes), \
                mock.patch.object(worker, "verify_worker", side_effect=checked) as check:
            folder = Path(tmp)
            (folder / "CivvisSetup.sql").write_text("CIVVIS_LIVE_RULES")
            lua.return_value.__enter__.return_value.roster.return_value = lanes
            scores = worker.replay_packaged(folder, folder / "native", list(lanes))
            self.assertEqual(check.call_count, len(release.EVENTS))
            self.assertTrue(all(list(row) == plans for row in scores.values()))
            check.side_effect = lambda *a: dict.fromkeys(plans)
            with self.assertRaisesRegex(ValueError, "incomplete packaged profiles"):
                worker.replay_packaged(folder, folder / "native", list(lanes))

    def test_frames_keep_the_exact_published_bytes_and_only_the_fresh_suffix(self):
        rows = [
            b'{"kind":"seat","local_player":2}\n',
            '{"kind":"city","name":"Białystok"}\n'.encode(),
            b'{"kind":"state","turn":50}\n',
            b'{"kind": "order_verified","turn":50}\n',
            b'{"kind":"state","turn":50,"frame":0}\n',  # a repeated wake
            b'{"kind": "tiles_delta","turn":50,"frame":1}\n',
            b'{"kind":"state","turn":50,"frame":1}\n',
            b'{"kind":"state","turn":51}\n',
        ]
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "events.jsonl"
            path.write_bytes(b"".join(rows))
            self.assertEqual(list(worker.frames(path, 2)), [
                (dict(seat=2, turn=50, frame=0), b"".join(rows[:3])),
                (dict(seat=2, turn=50, frame=1), b"".join(rows[3:7])),
            ])
            path.write_bytes(b"".join(rows + rows))
            with self.assertRaisesRegex(ValueError, "restarts"):
                list(worker.frames(path, 0))

    def test_final_scoreboard_never_requests_orders_or_hides_a_restart(self):
        opening = b'{"kind":"state","turn":50,"terminal_snapshot":false}\n'
        final = b'{"kind":"state","turn":51,"frame":0,"terminal_snapshot":true}\n'
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "events.jsonl"
            path.write_bytes(opening + final)
            self.assertEqual(list(worker.frames(path, 0)), [(dict(seat=0, turn=50, frame=0), opening)])
            path.write_bytes(final)
            with self.assertRaisesRegex(ValueError, "no state frames"):
                list(worker.frames(path, 0))
            path.write_bytes(opening + final + opening)
            with self.assertRaisesRegex(ValueError, "restarts"):
                list(worker.frames(path, 0))

    def test_tsv_preserves_order_zero_null_and_position(self):
        data = b"21\t2\t2\nunit\t0\tMOVE_TO\t0\t17\nresearch\t\tTECH_ASTROLOGY\t\t\n"
        stamp = dict(turn=21, frame=2)
        self.assertEqual(worker.tsv_orders(data, stamp), [
            dict(kind="unit", subject=0, verb="MOVE_TO", x=0, y=17),
            dict(kind="research", subject=None, verb="TECH_ASTROLOGY", x=None, y=None),
        ])
        for invalid in (data[:-1], data[1:], data.replace(b"2\n", b"0\n"), b"21\t1\t0\n"):
            with self.assertRaises(ValueError):
                worker.tsv_orders(invalid, stamp)

    def test_count_actions_with_subject_zero_and_reject_incomplete_orders(self):
        unit = dict(kind="unit", subject=0, verb="MOVE_TO")
        city = dict(kind="produce", subject=0, verb="UNIT_BUILDER")
        self.assertEqual(worker.order_counts([unit, city, unit, {"kind": "order_failed"}]),
                         {"unit": 2, "produce": 1, "order_failed": 1})
        for order in (unit, city):
            for field in ("subject", "verb"):
                with self.assertRaisesRegex(ValueError, "incomplete"):
                    worker.order_counts([dict(order, **{field: None})])

    def test_build_tracks_the_decider_and_genome_sources(self):
        sources = worker.inputs()
        self.assertEqual(sources, sorted(set(sources)))
        for rel in ("src/bin/civvis_orders/decision.rs", "src/bin/civvis_orders/embedded.rs",
                    "src/mirror.rs", "src/game/new_game.rs", "tools/civ6_control/vocab.json",
                    "Cargo.lock", "data/evolved/best.json", "deploy/live-force-on.txt",
                    "deploy/hotseat-force-on.txt", "deploy/lane-force-on/religious.txt"):
            self.assertIn(rel, sources)
        self.assertTrue(all((worker.ROOT / rel).is_file() and not Path(rel).is_absolute()
                            for rel in sources))

    def test_snapshot_replaces_static_data_and_reserves_initialized_pages(self):
        def section(tag, data):
            return bytes([tag]) + worker.uint(len(data)) + data

        version = b"\0asm\1\0\0\0"
        addr = b"\x41" + worker.uint(worker.STACK, True) + b"\x0b"
        global_ = section(6, b"\x01\x7f\x01" + addr)
        data = b"\x01\0" + addr
        with tempfile.TemporaryDirectory() as tmp:
            src, dest = Path(tmp) / "cold.wasm", Path(tmp) / "warm.wasm"
            src.write_bytes(version + section(5, b"\x01\0\x21") + global_ + section(11, data + b"\1A"))
            memory = (bytes(worker.STACK) + b"AB").ljust(worker.PAGE * 34, b"\0")
            with mock.patch.object(worker.subprocess, "check_output", return_value=memory):
                worker.snapshot(src, dest)
                self.assertEqual(dest.read_bytes(), version + section(5, b"\x01\0\x22") + global_
                                 + section(11, data + b"\2AB"))
                src.write_bytes(src.read_bytes() + section(8, b"\0"))
                with self.assertRaisesRegex(ValueError, "start function"):
                    worker.snapshot(src, dest)

    def test_sparse_snapshot_keeps_exact_offsets_and_data_count(self):
        from civ6_control.planner.wasm import Module

        def section(tag, data):
            return bytes([tag]) + worker.uint(len(data)) + data

        # The old data must disappear even where the initialized heap is now
        # empty. Include a gap across a page, unaligned ends and a count >127.
        addr = b"\x41" + worker.uint(worker.STACK, True) + b"\x0b"
        head = b"\0asm\1\0\0\0" + section(5, b"\x01\0\x22") + section(6, b"\x01\x7f\x01" + addr)
        with tempfile.TemporaryDirectory() as tmp:
            src, dest = Path(tmp) / "cold.wasm", Path(tmp) / "warm.wasm"
            src.write_bytes(head + section(12, b"\1") + section(11, b"\1\0" + addr + b"\1X"))
            for heap, count in [(b"", 0), (b"\0" * 101 + (b"A" + bytes(68)) * 130
                                          + bytes(worker.PAGE) + b"BC\0D", 131)]:
                memory = (bytes(worker.STACK) + heap).ljust(worker.PAGE * 34, b"\0")
                with mock.patch.object(worker.subprocess, "check_output", return_value=memory):
                    worker.snapshot(src, dest)
                blob = dest.read_bytes()
                self.assertTrue(blob.startswith(head + section(12, worker.uint(count))))
                module = Module.read(blob)
                self.assertEqual(len(module.data), count)
                restored = bytearray(module.memory[0] * worker.PAGE)
                for pos, data in module.data:
                    self.assertEqual(pos % 4, 0)
                    self.assertLess(len(data), 16)
                    restored[pos:pos + len(data)] = data
                self.assertEqual(restored, memory)


@unittest.skipUnless(os.getenv("CIVVIS_EMBEDDED_WASM"), "build a decision module for replay")
class RealWorker(unittest.TestCase):
    def setUp(self):
        self.wasm = Path(os.environ["CIVVIS_EMBEDDED_WASM"])

    def test_roster_is_deployment_only_and_does_not_allocate_a_seat(self):
        with worker.Instance(self.wasm) as vm:
            roster = vm.roster()
            self.assertEqual(roster["foundry"], "HammerTime")
            self.assertEqual(roster["tourist"], "CultureShock")
            self.assertNotIn("stock", roster)
            stamp, data = next(worker.frames(worker.FIXTURE, 1))
            vm.ask(dict(stamp, plan="workshop:foundry", format="tsv"), data)
            self.assertEqual(vm.roster(), roster)

    def test_full_roster_matches_native_genomes_and_orders(self):
        native = Path(os.environ.get("CIVVIS_NATIVE_ORDERS", worker.NATIVE))
        compared = worker.verify(self.wasm, native, worker.FIXTURE, [], 0, "tsv")
        self.assertGreaterEqual(len(compared), 8)
        for stats in compared.values():
            self.assertTrue(stats["replans"])
            self.assertEqual(stats["orders"], sum(stats["by_kind"].values()))
            self.assertTrue({"unit", "produce"} <= stats["by_kind"].keys())

    def test_localized_text_and_damaged_names_keep_the_board_playable(self):
        stamp, data = next(worker.frames(worker.FIXTURE, 1))
        header = dict(stamp, plan="workshop:siege", format="tsv")
        field = b'"kind":"state"'
        self.assertEqual(data.count(field), 1)
        with worker.Instance(self.wasm) as vm:
            baseline = vm.ask(header, data)
            self.assertIn(b"unit\t", baseline)
            for name in ("Bogotá 東京".encode(), b"C\xffrdoba", b"Montr\xc3", b"\x80city"):
                with self.subTest(name=name):
                    vm.reset()
                    board = data.replace(field, field + b',"name":"' + name + b'"')
                    self.assertEqual(vm.ask(header, board), baseline)

    def test_duplicate_and_wrong_seat_rejected_and_reset_matches_fresh_instance(self):
        ((q, data), (q2, more)) = worker.frames(worker.FIXTURE, 2)
        first = dict(q, plan="workshop:jack", format="tsv")
        with worker.Instance(self.wasm) as vm:
            with self.assertRaisesRegex(ValueError, "wrong seat"):
                vm.ask(dict(first, seat=7), data)
            vm.reset()
            initial = vm.ask(first, data)
            with self.assertRaisesRegex(ValueError, "already answered"):
                vm.ask(first, data)
            with self.assertRaisesRegex(ValueError, "reset required"):
                vm.ask(dict(q2, plan="workshop:holy"), more)
            second = vm.ask(dict(q2, plan="workshop:jack"), more)
            self.assertEqual(json.loads(second)["decision"]["frame"], q2["frame"])
            vm.reset()
            self.assertEqual(vm.ask(first, data), initial)


if __name__ == "__main__":
    unittest.main()
