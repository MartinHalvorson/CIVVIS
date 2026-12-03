"""Join native setup, real recorder attachment, and independent export coverage."""

import json
import tempfile
import unittest
from pathlib import Path

from recording import civvis_opening_audit as audit


TAG = "civvis-t9-20261203T111548Z"
OTHER = "civvis-t9-20261203T113416Z"


def stamp(sec):
    return f"2026-12-03T11:16:{sec:02d}.000Z"


def recorder(sec, message, pid=1234):
    return f"{stamp(sec)} [recorder {pid}] {message}\n"


def recording(sec, tag=TAG):
    return recorder(sec, f"recording 3608x1166 ... → /home/clips/staging/{tag}/{tag}.0.mp4 (window-scoped)")


class OpeningAuditTest(unittest.TestCase):
    def setUp(self):
        area = tempfile.TemporaryDirectory()
        self.addCleanup(area.cleanup)
        self.root = Path(area.name)
        self.events = self.root / TAG / "events.jsonl"
        self.events.parent.mkdir()
        self.recorder = self.root / "recorder.log"
        self.keeper = self.root / "keeper.log"
        self.publisher = self.root / "youtube.jsonl"

    def event(self, kind, sec, **fields):
        with self.events.open("a") as out:
            out.write(json.dumps({"ctx": "agent", "run": TAG, "kind": kind, "utc": stamp(sec), **fields}) + "\n")

    def seat(self, **fields):
        setup = dict(difficulty="DIFFICULTY_DEITY", map="Pangaea.lua", size="MAPSIZE_DUEL",
                     speed="GAMESPEED_ONLINE", players=2, victories=audit.VICTORIES,
                     leader="LEADER_GENGHIS_KHAN", is_human=True)
        self.event("seat", 10, **(setup | fields))

    def result(self):
        return next(audit.audit(self.root, self.recorder, self.keeper, self.publisher, [TAG]))

    def test_setup_and_another_seat_are_not_a_playable_board(self):
        self.seat()
        self.event("state", 10, turn=0)
        self.event("state", 11, turn=1, run=OTHER)
        self.event("state", 12, turn=1, ctx="observer")
        self.assertEqual(self.result()["opening"], "awaiting-native-turn1")
        self.event("state", 20, turn=2)
        self.assertEqual(self.result()["opening"], "turn1-not-exported-by-native-host")

    def test_outside_deity_is_not_a_recording_defect(self):
        self.seat(difficulty="DIFFICULTY_PRINCE")
        self.event("state", 15, turn=1)
        self.assertEqual(self.result()["opening"], "outside-t9-deity")

    def test_low_disk_keeper_refusal_is_attributed_to_the_exact_opening(self):
        self.seat()
        self.event("state", 15, turn=1)
        line = f"[keeper] {{}}: NOT recording — 23 GB free (< 40 GB)\n"
        self.keeper.write_text(stamp(14) + " " + line.format(OTHER) + stamp(19) + " " + line.format(TAG))
        self.assertEqual(self.result()["opening"], "no-recorder-evidence-at-turn1")
        with self.keeper.open("a") as out:
            out.write(stamp(14) + " " + line.format(TAG))
        self.assertEqual(self.result()["opening"], "keeper-refused-before-turn1")

    def test_mirror_window_and_reused_recorder_pid_do_not_prove_native_attachment(self):
        self.seat()
        self.event("state", 15, turn=1)
        self.recorder.write_text(recording(11) + recorder(12, "civvis: capturing window 45")
                                 + recording(13, OTHER) + recorder(14, "civ: capturing window 15"))
        self.assertEqual(self.result()["opening"], "recorder-started-without-native-window-evidence")

    def test_lost_window_and_late_attach_do_not_prove_turn1(self):
        self.seat()
        self.event("state", 15, turn=1)
        self.recorder.write_text(recording(10) + recorder(12, "civ: capturing window 45")
                                 + recorder(14, "civ: stream stopped by the system")
                                 + recorder(17, "civ: capturing window 22"))
        self.assertEqual(self.result()["opening"], "no-native-window-attached-at-turn1")

    def test_attachment_is_separate_from_a_full_winning_export(self):
        self.seat()
        self.event("state", 15, turn=1)
        self.event("victory", 22, turn=3, won=True, victory_type="VICTORY_CONQUEST")
        self.recorder.write_text(recording(11) + recorder(12, "civ: capturing window 45")
                                 + recorder(23, "finished: ..."))
        self.assertEqual(self.result()["opening"], "native-window-attached-at-turn1")
        self.assertIsNone(self.result()["full_export"])
        master = self.root / "master.mp4"
        master.write_bytes(b"fixture")
        proof = dict(schema="civvis_full_game_video/v2", game_id=TAG, all_turns=True,
                     first_turn=1, final_turn=3, covered_turns=3,
                     master_file={"size_bytes": master.stat().st_size, "mtime_ns": master.stat().st_mtime_ns},
                     turn_offsets_seconds={"1": 0.0, "3": 2.0})
        published = dict(game_id=TAG, quality=proof, master=str(master))
        self.publisher.write_text(json.dumps(published) + "\n")
        self.assertIsNone(self.result()["full_export"])
        proof["turn_offsets_seconds"]["2"] = 1.0
        self.publisher.write_text(json.dumps(published) + "\n" + '{"partial')
        self.assertTrue(self.result()["full_export"]["current_file_matches_receipt"])
        master.write_bytes(b"different file")
        self.assertFalse(self.result()["full_export"]["current_file_matches_receipt"])

    def test_a_linked_continuation_can_finish_but_not_supply_the_opening(self):
        self.seat(game_seed=8, map_seed=42)
        self.event("state", 15, turn=1)
        parent_events = self.events
        child = TAG + "-cont1"
        self.events = self.root / child / "events.jsonl"
        self.events.parent.mkdir()
        root_seat = json.loads(parent_events.read_text().splitlines()[0])
        row = {**root_seat, "run": child, "utc": stamp(19)}
        self.events.write_text(json.dumps(row) + "\n")
        self.event("victory", 22, run=child, turn=19, won=True, victory_type="VICTORY_CONQUEST")
        self.assertIsNone(self.result()["terminal_segment"])
        manifest = parent_events.parent / "native-recovery-save/manifest.json"
        manifest.parent.mkdir()
        manifest.write_text(json.dumps(dict(schema=1, root_tag=TAG, frozen_tag=TAG, continuation_tag=child)))
        result = self.result()
        self.assertEqual(result["terminal_segment"], child)
        self.assertEqual(result["native_outcome"]["turn"], 19)
        self.assertEqual(result["opening"], "no-recorder-evidence-at-turn1")


if __name__ == "__main__":
    unittest.main()
