"""Every write to the orders channel gives its file handles back.

`with sqlite3.connect(...) as db:` commits or rolls back. It does NOT close
the connection. The play driver writes the mirror row once a turn, and on
2026-12-10 one live game had 58 connections to `orders.sqlite` open at turn
55: two descriptors each (the database and its `-wal`). Under launchd's default
soft limit of 256 files the driver died with EMFILE near turn 119, and every
live game on that host ended there.
"""

from __future__ import annotations

import gc
import os
import sys
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

import civ6_brain  # noqa: E402
from civ6_control import orders  # noqa: E402


def open_descriptors() -> int:
    return len(os.listdir("/dev/fd"))


class EveryWriteCloses(unittest.TestCase):
    def test_a_hundred_turns_of_writes_hold_no_descriptor(self):
        with TemporaryDirectory() as tmp:
            db_path = Path(tmp) / "orders.sqlite"
            civ6_brain.connect(db_path).close()
            gc_was_on = gc.isenabled()
            gc.disable()  # what leaked in the field is what the GC had not collected yet
            try:
                before = open_descriptors()
                for turn in range(100):
                    self.assertTrue(orders.set_mirror_turn(db_path, "civvis-a", turn))
                    self.assertTrue(orders.set_operator_pace(db_path, "civvis-a", 500))
                    self.assertTrue(orders.set_operator_pause(db_path, "civvis-a", turn, turn % 2 == 0))
                    self.assertTrue(orders.request_restart(db_path, "civvis-a", 1))
                    self.assertTrue(orders.request_retire(db_path, "civvis-a", turn))
                self.assertEqual(open_descriptors(), before)
            finally:
                if gc_was_on:
                    gc.enable()

    def test_a_missing_database_holds_no_descriptor_either(self):
        with TemporaryDirectory() as tmp:
            missing = Path(tmp) / "absent.sqlite"
            before = open_descriptors()
            for turn in range(20):
                self.assertFalse(orders.set_mirror_turn(missing, "civvis-a", turn))
            self.assertEqual(open_descriptors(), before)
            self.assertFalse(missing.exists())


if __name__ == "__main__":
    unittest.main()
