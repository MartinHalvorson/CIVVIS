#!/usr/bin/env python3
"""The reserved self-play hour's file: which holds count, and which are ignored."""

from __future__ import annotations

import json
import os
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import self_play_hold  # noqa: E402


class WhichHoldsCount(unittest.TestCase):
    def setUp(self) -> None:
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.hold = Path(scratch.name) / "reserved.json"

    def write(self, **fields) -> None:
        self.hold.write_text(json.dumps({"pid": os.getpid(), "expires_epoch": 9999.0, **fields}), encoding="utf-8")

    def test_a_hold_counts_until_it_expires_or_is_released(self):
        self.assertIsNone(self_play_hold.active_hold(self.hold, now=1000.0))
        self_play_hold.acquire_hold(self.hold, ttl_seconds=600.0, pid=os.getpid(), now=1000.0)
        self.assertEqual(self_play_hold.active_hold(self.hold, now=1200.0)["pid"], os.getpid())
        self.assertIsNone(self_play_hold.active_hold(self.hold, now=1600.0))
        self.assertTrue(self_play_hold.release_hold(self.hold, pid=os.getpid()))
        self.assertIsNone(self_play_hold.active_hold(self.hold, now=1200.0))

    def test_a_dead_holder_is_ignored(self):
        self.write(schema=self_play_hold.HOLD_SCHEMA)
        self.assertIsNotNone(self_play_hold.active_hold(self.hold, now=1000.0))
        self.assertIsNone(self_play_hold.active_hold(self.hold, now=1000.0, alive=lambda _pid: False))

    def test_a_file_with_no_schema_counts_and_one_with_another_does_not(self):
        self.write()
        self.assertIsNotNone(self_play_hold.active_hold(self.hold, now=1000.0))
        self.write(schema="other/v1")
        self.assertIsNone(self_play_hold.active_hold(self.hold, now=1000.0))

    def test_a_malformed_hold_is_ignored(self):
        self.hold.write_text("{not json", encoding="utf-8")
        self.assertIsNone(self_play_hold.active_hold(self.hold, now=1000.0))
        for fields in ({"pid": True}, {"pid": 0}, {"pid": "7"}, {"expires_epoch": float("nan")}, {"expires_epoch": True}):
            with self.subTest(fields=fields):
                self.write(schema=self_play_hold.HOLD_SCHEMA, **fields)
                self.assertIsNone(self_play_hold.active_hold(self.hold, now=1000.0))

    def test_a_hold_needs_a_real_length(self):
        for seconds in (0.0, -1.0, float("nan"), float("inf")):
            with self.subTest(seconds=seconds), self.assertRaises(ValueError):
                self_play_hold.acquire_hold(self.hold, ttl_seconds=seconds)
        self.assertFalse(self.hold.exists())


if __name__ == "__main__":
    unittest.main()
