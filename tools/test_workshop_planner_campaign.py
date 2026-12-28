"""The campaign replay checks the actual package and keeps observation order."""
import gzip
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import workshop_campaign as campaign  # noqa: E402

SEAT = b'{"kind":"seat","local_player":3,"run":"one"}\n'
FIRST = b'{"kind":"state","run":"one","turn":1}\n'
ACTION = b'{"kind":"host_move","turn":1}\n'
NEXT = b'{"kind":"state","run":"one","turn":1,"frame":1}\n'
SECOND = b'{"kind":"state","run":"one","turn":2}\n'


class Campaign(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.events = self.root / "events.jsonl"
        self.copy = self.root / "copy.jsonl"
        self.events.write_bytes(SEAT + FIRST + ACTION + NEXT + SECOND)

    def test_normal_recording_stays_identical(self):
        track = campaign.prepare(self.events, self.copy, False)
        self.assertEqual(self.events.read_bytes(), self.copy.read_bytes())
        self.assertFalse(track["seat_moved"])
        self.assertEqual((track["seat"], track["frames"], track["replans"]), (3, 3, 1))

    def test_conquest_records_final_scores_at_frame_zero_after_a_replan(self):
        path = self.root / "finished.jsonl.gz"
        terminal = b'{"kind":"state","run":"one","turn":1,"frame":0,"terminal_snapshot":true}\n'
        recording = SEAT + FIRST + ACTION + NEXT + terminal + b'{"kind":"victory","turn":1}\n'
        path.write_bytes(gzip.compress(recording))
        track = campaign.prepare(path, self.copy, False)
        self.assertEqual(self.copy.read_bytes(), recording)
        self.assertEqual((track["first"], track["last"], track["frames"], track["replans"]), (1, 1, 2, 1))

    def test_only_setup_may_move_across_the_opening(self):
        path = self.root / "events.jsonl.gz"
        opening = FIRST + ACTION + SEAT + NEXT + SECOND
        path.write_bytes(gzip.compress(opening))
        with self.assertRaisesRegex(ValueError, "missing seat"):
            campaign.prepare(path, self.copy, False)
        track = campaign.prepare(path, self.copy, True)
        self.assertTrue(track["seat_moved"])
        self.assertEqual(self.copy.read_bytes(), self.events.read_bytes())
        self.assertEqual(gzip.decompress(path.read_bytes()), opening)

    def test_rejects_late_or_mixed_metadata_and_missing_frames(self):
        for data in (FIRST + NEXT + SEAT, FIRST + SEAT.replace(b"one", b"two"),
                     SECOND + SEAT, SEAT + FIRST + SEAT.replace(b"3", b"4") + NEXT,
                     SEAT + NEXT, SEAT + FIRST + NEXT.replace(b'"frame":1', b'"frame":2'),
                     SEAT + FIRST + SECOND.replace(b'"turn":2', b'"turn":3')):
            with self.subTest(data=data), self.assertRaises(ValueError):
                self.events.write_bytes(data)
                campaign.prepare(self.events, self.copy, True)

    def test_equal_row_count_cannot_hide_a_changed_destination(self):
        lua = campaign.Packaged(self.root)
        with patch.object(campaign.worker.PackagedPlanner, "ask", return_value=b"1\t1\t1\nunit\t2\tMOVE_TO\t0\t4\n"), \
                patch.object(campaign.worker, "Instance") as wasm:
            lua.reference = wasm()
            lua.reference.ask.return_value = b"1\t1\t1\nunit\t2\tMOVE_TO\t0\t5\n"
            with self.assertRaisesRegex(ValueError, "disagree"):
                lua.ask({"turn": 1, "frame": 1}, NEXT)

    def test_checks_all_profiles_and_all_frames_by_default(self):
        native = self.root / "worker"
        native.write_bytes(b"native")
        wasm = self.root / "module"
        wasm.write_bytes(b"module")
        (self.root / "CivvisPlanner.lua").write_text('local image={module="' + campaign.digest(wasm) + '"}\n')
        (self.root / "CivvisSetup.sql").write_text(
            "('CivvisLineups', 'jack', 'Jack'),('CivvisLineups', 'siege', 'Siege') -- CIVVIS_LIVE_RULES")
        expected = ["workshop:jack", "workshop:siege", "civvis", "domination"]
        with patch.object(campaign, "Packaged") as lua, patch.object(campaign.worker, "Instance"), \
                patch.object(campaign.solo, "planner_lanes", return_value={"jack": "civvis", "siege": "domination"}), \
                patch.object(campaign.worker, "verify_worker") as verify:
            lua.return_value.__enter__.return_value.roster.return_value = {"jack": "Jack", "siege": "Siege"}
            verify.return_value = {name: dict(frames=3, replans=1) for name in expected}
            result = campaign.check(self.root, native, self.events, [], wasm=wasm)
            self.assertTrue(result["compared_wasm"])
            self.assertEqual(verify.call_args.args[3:], (expected, 0, "tsv"))
            verify.return_value["domination"]["replans"] = 0
            with self.assertRaisesRegex(ValueError, "incomplete"):
                campaign.check(self.root, native, self.events, [])
            with self.assertRaisesRegex(ValueError, "strategy"):
                campaign.check(self.root, native, self.events, ["not-a-plan"])
            wasm.write_bytes(b"different")
            with self.assertRaisesRegex(ValueError, "worker ID"):
                campaign.check(self.root, native, self.events, [], wasm=wasm)
