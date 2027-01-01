#!/usr/bin/env python3
"""Unit tests for `tools/ops/civvis_cache_prune.py`."""
from __future__ import annotations

import os
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path
from unittest import mock

TOOLS_OPS = Path(__file__).resolve().parent / "ops"
sys.path.insert(0, str(TOOLS_OPS))

import civvis_cache_prune as pruner  # noqa: E402


def age_tree(path: Path, hours: float) -> None:
    stamp = time.time() - hours * 3600.0
    for root, dirs, files in os.walk(path, topdown=False):
        for name in files + dirs:
            os.utime(os.path.join(root, name), (stamp, stamp))
    os.utime(path, (stamp, stamp))


def make_cargo_cache(path: Path, *, signed: bool = True, unsigned_rlib: bool = False) -> Path:
    path.mkdir(parents=True, exist_ok=True)
    if signed:
        (path / "CACHEDIR.TAG").write_text(pruner.CARGO_TAG + "\n", encoding="utf-8")
    if unsigned_rlib:
        deps = path / "release" / "deps"
        deps.mkdir(parents=True, exist_ok=True)
        (deps / "libdemo.rlib").write_bytes(b"rlib")
    return path


def make_export(path: Path, *, pristine: bool = True, git_dir: bool = False) -> Path:
    path.mkdir(parents=True, exist_ok=True)
    (path / "Cargo.toml").write_text('[package]\nname = "civvis"\n', encoding="utf-8")
    if git_dir:
        (path / ".git").mkdir()
    for rel in pruner.EXPORT_DOC_DIRS:
        d = path / rel
        d.mkdir(parents=True, exist_ok=True)
        (d / "sample.json").write_text("{}\n", encoding="utf-8")
    age_tree(path, hours=72.0)
    if not pristine:
        # Touch a doc file 20 minutes after Cargo.toml -> no longer pristine.
        newer = (path / "Cargo.toml").stat().st_mtime + 1200.0
        os.utime(path / "docs" / "eval" / "sample.json", (newer, newer))
    return path


class EffectiveAgeTests(unittest.TestCase):
    def test_pressure_tiers_tighten_cache_age_and_protect_saves(self):
        self.assertEqual(pruner.effective_age_hours(600.0, 48.0)[:2], (48.0, 48.0))
        self.assertEqual(pruner.effective_age_hours(300.0, 48.0)[:2], (24.0, 48.0))
        self.assertEqual(pruner.effective_age_hours(150.0, 48.0)[:2], (24.0, 24.0))
        self.assertEqual(pruner.effective_age_hours(45.0, 48.0)[:2], (2.0, 24.0))
        self.assertEqual(pruner.effective_age_hours(25.0, 48.0)[:2], (0.75, 24.0))
        self.assertEqual(pruner.effective_age_hours(15.0, 48.0)[:2], (0.33, 24.0))
        self.assertEqual(pruner.effective_age_hours(5.0, 48.0)[:2], (0.17, 24.0))


class CachePruneTests(unittest.TestCase):
    def test_aborts_fail_closed_when_in_use_probe_fails(self):
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            cache = make_cargo_cache(home / "civvis-runs" / "aa9501-target")
            age_tree(cache, hours=72.0)
            with mock.patch.object(pruner, "in_use_paths", side_effect=RuntimeError("lsof failed")):
                rc = pruner.prune(home=home, age_hours=48.0, dry=False, free_gb_override=600.0)
            self.assertEqual(rc, 1)
            self.assertTrue(cache.is_dir())

    def test_prunes_bare_runs_agent_scratch_unsigned_deep_and_exports_while_protecting_live(self):
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            tmp_root = home / "fake-tmp"

            # 1. Protected trees in NEVER
            civvis_target = make_cargo_cache(home / "CIVVIS" / "target")
            (home / "CIVVIS" / "Cargo.toml").write_text("[package]\n", encoding="utf-8")
            age_tree(home / "CIVVIS", hours=100.0)
            managed_target = make_cargo_cache(home / "civvis-main-managed" / "target")
            (home / "civvis-main-managed" / "Cargo.toml").write_text("[package]\n", encoding="utf-8")
            age_tree(home / "civvis-main-managed", hours=100.0)

            # 2. Scheduler-owned civvis-runs/<run>/sources/<sha>/target must NEVER be touched
            sched_source_target = make_cargo_cache(
                home / "civvis-runs" / "2026-10-09-screen" / "sources" / ("a" * 40) / "target"
            )
            age_tree(home / "civvis-runs" / "2026-10-09-screen", hours=100.0)

            # 3. Bare target dir under civvis-runs (aa9501-target shape) -> pruned
            bare_runs_target = make_cargo_cache(home / "civvis-runs" / "aa9501-target")
            age_tree(bare_runs_target, hours=72.0)

            # 4. Agent scratch target + pristine export -> pruned
            scratch = home / ".gemini" / "antigravity-cli" / "brain" / "conv-1" / "scratch"
            scratch_target = make_cargo_cache(scratch / "target-debug-seed")
            age_tree(scratch_target, hours=72.0)
            scratch_export = make_export(scratch / "baseline-src", pristine=True)

            # 5. Unsigned nested target in civvis-tactics-results -> pruned; modified export kept
            unsigned_target = make_cargo_cache(
                home / "civvis-tactics-results" / "2026-12-12" / "exp" / "target",
                signed=False,
                unsigned_rlib=True,
            )
            age_tree(unsigned_target, hours=72.0)
            tactics_export_pristine = make_export(
                home / "civvis-tactics-results" / "2026-12-12" / "exp-pristine", pristine=True
            )
            tactics_export_modified = make_export(
                home / "civvis-tactics-results" / "2026-12-12" / "exp-modified", pristine=False
            )
            tactics_git_export = make_export(
                home / "civvis-tactics-results" / "2026-12-12" / "exp-git", pristine=True, git_dir=True
            )

            # 6. Active in-use target and fresh target -> preserved
            active_target = make_cargo_cache(home / "civvis-agent-caches" / "live-target")
            age_tree(active_target, hours=72.0)
            fresh_target = make_cargo_cache(home / "civvis-agent-caches" / "fresh-target")
            age_tree(fresh_target, hours=1.0)

            # 7. /private/tmp/civvis-* cache -> pruned
            tmp_cache = make_cargo_cache(tmp_root / "civvis-goal-1-build")
            age_tree(tmp_cache, hours=72.0)

            # 8. Old and fresh spectator saves
            spec_dir = home / "CIVVIS" / "target" / "spectator" / "results"
            spec_dir.mkdir(parents=True, exist_ok=True)
            old_save = spec_dir / "old.save.json"
            old_save.write_text("{}", encoding="utf-8")
            age_tree(old_save, hours=72.0)
            fresh_save = spec_dir / "fresh.save.json"
            fresh_save.write_text("{}", encoding="utf-8")
            keep_result = spec_dir / "old.result.json"
            keep_result.write_text("{}", encoding="utf-8")
            age_tree(keep_result, hours=72.0)

            # Dry run leaves everything untouched
            rc = pruner.prune(
                home=home, age_hours=48.0, dry=True, tmp_root=tmp_root,
                used_paths={str(active_target / "release")}, free_gb_override=600.0,
            )
            self.assertEqual(rc, 0)
            self.assertTrue(bare_runs_target.is_dir())
            self.assertTrue(scratch_target.is_dir())

            # Real run prunes only idle unreferenced targets & pristine export docs
            rc = pruner.prune(
                home=home, age_hours=48.0, dry=False, tmp_root=tmp_root,
                used_paths={str(active_target / "release")}, free_gb_override=600.0,
            )
            self.assertEqual(rc, 0)

            # Pruned
            self.assertFalse(bare_runs_target.exists())
            self.assertFalse(scratch_target.exists())
            self.assertFalse(unsigned_target.exists())
            self.assertFalse(tmp_cache.exists())
            self.assertFalse((scratch_export / "docs" / "eval").exists())
            self.assertFalse((scratch_export / "docs" / "gene_screens").exists())
            self.assertTrue((scratch_export / "Cargo.toml").is_file())
            self.assertFalse((tactics_export_pristine / "docs" / "eval").exists())
            self.assertFalse(old_save.exists())

            # Preserved
            self.assertTrue(civvis_target.is_dir())
            self.assertTrue(managed_target.is_dir())
            self.assertTrue(sched_source_target.is_dir())
            self.assertTrue(active_target.is_dir())
            self.assertTrue(fresh_target.is_dir())
            self.assertTrue((tactics_export_modified / "docs" / "eval").is_dir())
            self.assertTrue((tactics_git_export / "docs" / "eval").is_dir())
            self.assertTrue(fresh_save.is_file())
            self.assertTrue(keep_result.is_file())

    def test_python_environments_and_kept_folders_stay(self):
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp).resolve()
            runs = home / "civvis-runs"
            # `uv` signs an environment with the tag every cache folder carries.
            environment = make_cargo_cache(runs / "study" / "venv")
            (environment / "pyvenv.cfg").write_text("home = /usr/bin\n", encoding="utf-8")
            bare_environment = make_cargo_cache(runs / "venv-target")
            (bare_environment / "pyvenv.cfg").write_text("home = /usr/bin\n", encoding="utf-8")
            kept = make_cargo_cache(runs / "kept" / "deep" / "target")
            (runs / "kept" / "KEEP").touch()
            kept_tree = home / "civvis-series"
            make_cargo_cache(kept_tree / "target")
            (kept_tree / "Cargo.toml").touch()
            (kept_tree / "KEEP").touch()
            kept_target = home / "civvis-other"
            make_cargo_cache(kept_target / "target")
            (kept_target / "Cargo.toml").touch()
            (kept_target / "target" / "KEEP").touch()
            goes = make_cargo_cache(runs / "study" / "target")
            age_tree(home, hours=72.0)
            self.assertEqual(pruner.prune(home=home, tmp_root=home / "tmp", used_paths=set(),
                                          free_gb_override=600.0), 0)
            for path in (environment, bare_environment, kept, kept_tree / "target", kept_target / "target"):
                self.assertTrue(path.is_dir(), path)
            self.assertFalse(goes.exists())

    def test_removes_idle_clean_hex_and_native_pins_preserving_head_ref(self):
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            repo = home / "CIVVIS"
            repo.mkdir()
            subprocess.run(["git", "init", "-q", "-b", "main", str(repo)], check=True)
            subprocess.run(["git", "-C", str(repo), "config", "user.name", "Test"], check=True)
            subprocess.run(["git", "-C", str(repo), "config", "user.email", "t@example.invalid"], check=True)
            (repo / "Cargo.toml").write_text("[package]\n", encoding="utf-8")
            subprocess.run(["git", "-C", str(repo), "add", "."], check=True)
            subprocess.run(["git", "-C", str(repo), "commit", "-qm", "init"], check=True)
            head = subprocess.check_output(["git", "-C", str(repo), "rev-parse", "HEAD"], text=True).strip()

            pins = home / "civvis-pins"
            pins.mkdir()
            hex_pin = pins / head[:10]
            native_pin = pins / "native-old-probe"
            dirty_pin = pins / "native-dirty-probe"
            for pin in (hex_pin, native_pin, dirty_pin):
                subprocess.run(["git", "-C", str(repo), "worktree", "add", "-q", "--detach", str(pin), head], check=True)
                make_cargo_cache(pin / "target")
            (dirty_pin / "Cargo.toml").write_text("dirty\n", encoding="utf-8")
            for pin in (hex_pin, native_pin, dirty_pin):
                age_tree(pin, hours=72.0)

            rc = pruner.prune(home=home, age_hours=48.0, dry=False, used_paths=set(), free_gb_override=600.0)
            self.assertEqual(rc, 0)
            self.assertFalse(hex_pin.exists())
            self.assertFalse(native_pin.exists())
            # Dirty pin keeps its worktree, only drops target/
            self.assertTrue(dirty_pin.is_dir())
            self.assertFalse((dirty_pin / "target").exists())
            # HEAD refs preserved
            for name in (head[:10], "native-old-probe"):
                saved = subprocess.check_output(
                    ["git", "-C", str(repo), "rev-parse", f"refs/civvis/pins/{name}"], text=True
                ).strip()
                self.assertEqual(saved, head)


if __name__ == "__main__":
    unittest.main()
