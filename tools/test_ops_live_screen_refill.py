#!/usr/bin/env python3
"""Tests for opt-in live-screen slot auto-replenishment at the supervisor boundary."""

from __future__ import annotations

import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

ROOT = Path(__file__).resolve().parent.parent
SUPERVISOR = ROOT / "tools" / "ops" / "civvis-game-supervisor.sh"


def supervisor_screen_block() -> str:
    """Extract the supervisor's force-file + live-screen refill + resolve_screen_gene block."""
    source = SUPERVISOR.read_text(encoding="utf-8")
    start = source.index("WITHHELD=${CIVVIS_WITHOUT:-}")
    marker = "resolve_screen_gene() {"
    body = source.index(marker)
    end = source.index("\n}\n", body) + len("\n}\n")
    return source[start:end]


class SupervisorLiveScreenRefillTests(unittest.TestCase):
    def setUp(self) -> None:
        if shutil.which("zsh") is None:
            self.skipTest("zsh is required to test supervisor shell logic")
        self.tmp = tempfile.TemporaryDirectory()
        self.home = Path(self.tmp.name) / "home"
        self.home.mkdir(parents=True)
        self.sup_log = Path(self.tmp.name) / "supervisor.log"

    def tearDown(self) -> None:
        self.tmp.cleanup()

    def run_boundary(self, **env: str) -> tuple[int, dict[str, str], str]:
        script = (
            f'SUP={str(self.sup_log)!r}\n'
            'say() { print -r -- "LOG $*" }\n'
            + supervisor_screen_block()
            + 'REPO=$1\n'
            + 'HEAD_REPO=$1\n'
            + 'resolve_forced_arm || exit $?\n'
            + 'apply_live_screen_refill\n'
            + 'resolve_screen_gene\n'
            + 'print -r -- "SCREEN_GENE=$SCREEN_GENE"\n'
            + 'print -r -- "SCREEN_SOURCE=$SCREEN_SOURCE"\n'
            + 'print -r -- "SCREEN_ARGS=${(j: :)SCREEN_ARGS}"\n'
        )
        driver = Path(self.tmp.name) / "driver.zsh"
        driver.write_text(script, encoding="utf-8")
        run_env = {k: v for k, v in os.environ.items() if not k.startswith("CIVVIS_")}
        run_env["HOME"] = str(self.home)
        run_env.update(env)
        done = subprocess.run(
            ["zsh", str(driver), str(ROOT)],
            capture_output=True,
            text=True,
            timeout=60,
            env=run_env,
        )
        self.assertEqual(done.stderr, "")
        values: dict[str, str] = {}
        logs: list[str] = []
        for line in done.stdout.splitlines():
            if line.startswith("LOG "):
                logs.append(line[4:])
            else:
                key, _, val = line.partition("=")
                values[key] = val
        return done.returncode, values, "\n".join(logs)

    def test_default_off_does_not_create_or_modify_slot_file(self) -> None:
        slot = self.home / ".civvis-live-screen-gene"
        rc, got, logs = self.run_boundary()
        self.assertEqual(rc, 0)
        self.assertFalse(slot.exists())
        self.assertEqual(got["SCREEN_GENE"], "")
        self.assertIn("LIVE SCREEN SLOT IDLE", logs)

    def test_opt_in_env_replenishes_empty_and_underfilled_slots_to_four_orthogonal_rules(self) -> None:
        slot = self.home / ".civvis-live-screen-gene"
        slot.write_text("free-shot-is-taken\n", encoding="utf-8")
        rc, got, logs = self.run_boundary(
            CIVVIS_LIVE_SCREEN_REFILL_AUTO="1",
            CIVVIS_LIVE_SCREEN_REFILL_PREFER="ranking",
        )
        self.assertEqual(rc, 0)
        tags = got["SCREEN_GENE"].split(",")
        self.assertEqual(len(tags), 4)
        self.assertEqual(tags[0], "free-shot-is-taken")
        self.assertEqual(slot.read_text(encoding="utf-8"), got["SCREEN_GENE"] + "\n")
        self.assertIn("live screen refill: replenished", logs)
        self.assertNotIn("LIVE SCREEN SLOT IDLE", logs)

    def test_opt_in_marker_file_prunes_forced_collision_and_refills(self) -> None:
        marker = self.home / ".civvis-live-screen-refill-auto"
        marker.write_text("1\n", encoding="utf-8")
        local_force = self.home / ".civvis-live-force-on"
        local_force.write_text("border-cities-wall-against-the-stronger\n", encoding="utf-8")
        slot = self.home / ".civvis-live-screen-gene"
        slot.write_text("border-cities-wall-against-the-stronger\n", encoding="utf-8")

        rc, got, logs = self.run_boundary()
        self.assertEqual(rc, 0)
        tags = got["SCREEN_GENE"].split(",")
        self.assertEqual(len(tags), 4)
        self.assertNotIn("border-cities-wall-against-the-stronger", tags)
        self.assertIn("live screen refill: replenished", logs)
        self.assertNotIn("LIVE SCREEN SLOT IDLE", logs)

    def test_env_screen_and_invalid_prefer_leave_slot_untouched(self) -> None:
        slot = self.home / ".civvis-live-screen-gene"
        rc_env, got_env, logs_env = self.run_boundary(
            CIVVIS_LIVE_SCREEN_REFILL_AUTO="1",
            CIVVIS_SCREEN_GENE="settle-sooner",
        )
        self.assertEqual(rc_env, 0)
        self.assertFalse(slot.exists())
        self.assertEqual(got_env["SCREEN_GENE"], "settle-sooner")
        self.assertIn("keeping environment screen", logs_env)

        slot.write_text("settle-sooner\n", encoding="utf-8")
        rc_bad, got_bad, logs_bad = self.run_boundary(
            CIVVIS_LIVE_SCREEN_REFILL_AUTO="1",
            CIVVIS_LIVE_SCREEN_REFILL_PREFER="bogus",
        )
        self.assertEqual(rc_bad, 0)
        self.assertEqual(slot.read_text(encoding="utf-8"), "settle-sooner\n")
        self.assertEqual(got_bad["SCREEN_GENE"], "settle-sooner")
        self.assertIn("invalid CIVVIS_LIVE_SCREEN_REFILL_PREFER", logs_bad)


if __name__ == "__main__":
    unittest.main()
