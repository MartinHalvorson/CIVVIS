"""Native capture headroom against an actual detached prebuild and Cargo lock."""

import importlib.util
import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

try:
    import fcntl
except ImportError:
    fcntl = None


OPS = Path(__file__).resolve().parent / "ops"
HELPER = OPS / "civvis-prebuild-capture-headroom.py"
SUPERVISOR = OPS / "civvis-game-supervisor.sh"


def load_helper():
    spec = importlib.util.spec_from_file_location("prebuild_capture_headroom", HELPER)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


@unittest.skipUnless(fcntl and shutil.which("git"), "requires a POSIX Cargo lock and Git worktrees")
class CaptureHeadroomTest(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.repo = self.root / "repo"
        self.tree = self.root / "prebuild"
        self.clips = self.root / "capture storage"
        self.clips.mkdir()
        self.video = self.clips / "keeper-owned.mp4"
        self.video.write_bytes(b"saved clip")
        self.keeper = self.root / "keeper.py"
        self.keeper.write_text("MIN_FREE_GB = 20.0\n", encoding="utf-8")
        self.repo.mkdir()
        self.git(self.repo, "init", "-q")
        self.git(self.repo, "config", "user.name", "Fixture")
        self.git(self.repo, "config", "user.email", "fixture@example.test")
        (self.repo / ".gitignore").write_text("target/\n", encoding="utf-8")
        self.git(self.repo, "add", ".gitignore")
        self.git(self.repo, "commit", "-qm", "checkpoint")
        self.git(self.repo, "worktree", "add", "-q", "--detach", str(self.tree))
        self.release = self.tree / "target/release"
        self.cache = self.release / "incremental"
        self.cache.mkdir(parents=True)
        (self.cache / "compiler database").write_text("can be rebuilt", encoding="utf-8")
        self.stamp = self.release / ".civvis-built-revision"
        self.lock = self.release / ".cargo-lock"
        self.lock.touch()
        self.helper = load_helper()
        for binary in self.helper.BINARIES:
            (self.release / binary).write_text(f"compiled {binary}", encoding="utf-8")
        self.rev = self.git(self.tree, "rev-parse", "HEAD")
        self.write_stamp()

    def git(self, repo, *args):
        return subprocess.check_output(["git", "-C", str(repo), *args], text=True).strip()

    def write_stamp(self, revision=None):
        hashes = [self.helper.digest(self.release / name) for name in self.helper.BINARIES]
        self.stamp.write_text(" ".join([revision or self.rev] + hashes) + "\n", encoding="ascii")

    def check(self, *free, **overrides):
        with patch.object(self.helper.shutil, "disk_usage",
                          side_effect=[SimpleNamespace(free=n * 10**9) for n in free]):
            return self.helper.reclaim(overrides.get("repo", self.repo),
                                       self.tree, self.clips)

    def test_sufficient_room_never_checks_git_or_the_cache(self):
        with patch.object(self.helper, "git", side_effect=AssertionError("fast path")):
            self.assertEqual(self.check(40), "")
        self.assertTrue(self.cache.is_dir())

    def test_releases_only_incremental_and_keeps_the_verified_pair(self):
        (self.release / "deps").mkdir()
        stamp = self.stamp.read_bytes()
        result = self.check(30, 30, 50)
        self.assertIn("released 20.0 GB", result)
        self.assertFalse(self.cache.exists())
        self.assertTrue((self.release / "deps").exists())
        self.assertEqual(self.video.read_bytes(), b"saved clip")
        self.assertEqual(self.stamp.read_bytes(), stamp)
        for binary in self.helper.BINARIES:
            self.assertEqual((self.release / binary).read_text(), f"compiled {binary}")

    def test_does_not_delete_if_room_appears_during_verification(self):
        self.assertEqual(self.check(30, 42), "")
        self.assertTrue(self.cache.exists())

    def test_reports_remaining_pressure_if_not_enough_was_freed(self):
        self.assertIn("still below the recorder threshold", self.check(30, 30, 33))

    def test_cargo_lock_prevents_pruning(self):
        with self.lock.open("rb") as owner:
            fcntl.flock(owner, fcntl.LOCK_EX | fcntl.LOCK_NB)
            self.assertIn("Cargo owns", self.check(30))
        self.assertTrue(self.cache.exists())

    def test_new_cargo_build_and_artifact_locks_also_protect_the_cache(self):
        for name in (".cargo-build-lock", ".cargo-artifact-lock"):
            lock = self.release / name
            lock.touch()
            with lock.open("rb") as owner:
                fcntl.flock(owner, fcntl.LOCK_EX | fcntl.LOCK_NB)
                self.assertIn("Cargo owns", self.check(30))
            self.assertTrue(self.cache.exists(), name)

    def test_detached_runtime_fallback_frees_room_if_prebuild_has_no_cache(self):
        empty = self.root / "missing prebuild"
        self.assertIn("not a clean detached", self.check(19, repo=self.tree))
        with patch.object(self.helper.shutil, "disk_usage", side_effect=[
                SimpleNamespace(free=n * 10**9) for n in (19, 19, 19, 21)]):
            result = self.helper.reclaim_candidates(
                self.tree, empty, self.clips, runtime_keeper=self.keeper)
        self.assertIn("no eligible prebuild incremental cache", result)
        self.assertIn("released 2.0 GB of runtime incremental cache", result)
        self.assertFalse(self.cache.exists())
        self.assertEqual(self.video.read_bytes(), b"saved clip")
        self.assertEqual(self.stamp.read_text().split()[0], self.rev)
        for binary in self.helper.BINARIES:
            self.assertEqual((self.release / binary).read_text(), f"compiled {binary}")

    def test_runtime_is_not_inspected_after_prebuild_freed_enough_room(self):
        runtime = self.root / "runtime"
        self.git(self.repo, "worktree", "add", "-q", "--detach", str(runtime))
        with patch.object(self.helper.shutil, "disk_usage", side_effect=[
                SimpleNamespace(free=n * 10**9) for n in (19, 19, 41, 41)]):
            result = self.helper.reclaim_candidates(runtime, self.tree, self.clips,
                                                    runtime_keeper=self.keeper)
        self.assertIn("released 22.0 GB of prebuild incremental cache", result)
        self.assertNotIn("runtime", result)
        self.assertFalse(self.cache.exists())

    def test_runtime_respects_the_installed_floors_without_executing_the_keeper(self):
        empty = self.root / "missing prebuild"
        self.keeper.write_text("MIN_FREE_GB = 14.0\nraise RuntimeError('not a module import')\n",
                               encoding="utf-8")
        with patch.object(self.helper.shutil, "disk_usage",
                          return_value=SimpleNamespace(free=19 * 10**9)):
            result = self.helper.reclaim_candidates(self.tree, empty, self.clips,
                                                    runtime_keeper=self.keeper)
        self.assertIn("no eligible prebuild incremental cache", result)
        self.assertNotIn("runtime", result)
        self.assertTrue(self.cache.exists())
        self.assertEqual(self.helper.recorder_start_bytes(self.keeper), 14_000_000_000)

    def test_unknown_keeper_floor_does_not_guess_or_reclaim_runtime(self):
        empty = self.root / "missing prebuild"
        for source in ("MIN_FREE_GB = settings()\n", "MIN_FREE_GB = 14\nMIN_FREE_GB = 20\n"):
            self.keeper.write_text(source, encoding="utf-8")
            with patch.object(self.helper.shutil, "disk_usage",
                              return_value=SimpleNamespace(free=19 * 10**9)):
                result = self.helper.reclaim_candidates(self.tree, empty, self.clips,
                                                        runtime_keeper=self.keeper)
            self.assertNotIn("runtime", result)
            self.assertTrue(self.cache.exists())

    def test_primary_checkout_is_not_an_eligible_runtime_even_when_explicit(self):
        release = self.repo / "target/release"
        shutil.copytree(self.release, release)
        with patch.object(self.helper.shutil, "disk_usage",
                          return_value=SimpleNamespace(free=19 * 10**9)):
            self.assertIn("no verified detached runtime", self.helper.reclaim(
                self.repo, self.repo, self.clips, runtime=True))
        self.assertTrue((release / "incremental").exists())

    def test_supervisor_build_marker_prevents_pruning_before_or_after_cargo(self):
        (self.tree / "target/.civvis-prebuilding").write_text(self.rev, encoding="ascii")
        self.assertIn("marked in flight", self.check(30))
        self.assertTrue(self.cache.exists())

    def test_corrupt_pair_or_stamp_never_loses_cache(self):
        self.write_stamp(revision="5" * 40)
        self.assertIn("stamp does not match", self.check(30))
        self.write_stamp()
        (self.release / "civvis").write_text("different bytes", encoding="utf-8")
        self.assertIn("stamp does not match", self.check(30))
        self.assertTrue(self.cache.exists())

    def test_a_dirty_checkout_or_a_named_branch_is_out_of_scope(self):
        note = self.tree / "not mine.txt"
        note.touch()
        self.assertIn("not a clean detached", self.check(30))
        note.unlink()
        self.git(self.tree, "checkout", "-qb", "different-owner")
        self.assertIn("not a clean detached", self.check(30))
        self.assertTrue(self.cache.exists())

    def test_symlinked_cache_is_never_followed(self):
        protected = self.root / "outside cache"
        self.cache.rename(protected)
        self.cache.symlink_to(protected, target_is_directory=True)
        self.assertIn("no eligible", self.check(30))
        self.assertTrue((protected / "compiler database").is_file())

    def test_does_not_spend_a_cache_on_the_wrong_volume(self):
        stat = Path.stat

        def other_volume(path, *args, **kwargs):
            result = stat(path, *args, **kwargs)
            if path == self.clips:
                return SimpleNamespace(st_mode=result.st_mode, st_dev=result.st_dev + 1)
            return result

        with patch.object(Path, "stat", other_volume):
            self.assertIn("on a different volume", self.check(30))
        self.assertTrue(self.cache.exists())

    def archived_profile(self, layout="codex-macedon-build-cache"):
        root = self.root / "tactics archive"
        target = root / "2001-02-03" / layout
        profile = target / "ci"
        cache = profile / "incremental"
        cache.mkdir(parents=True)
        (target / ".rustc_info.json").write_text('{"rustc_fingerprint": 91}', encoding="utf-8")
        for lock in self.helper.CARGO_LOCKS:
            (profile / lock).touch()
        (profile / "civvis_orders").write_bytes(b"archived executable")
        (profile / "deps").mkdir()
        (cache / "rustc query cache").write_bytes(b"rebuildable")
        # The archive date alone is not sufficient when a build was resumed.
        os.utime(cache, (100_000, 100_000))
        return root, profile, cache

    def test_archived_fallback_uses_the_real_floor_and_keeps_recordings_and_outputs(self):
        self.keeper.write_text("MIN_FREE_GB = 14.0\n", encoding="utf-8")
        root, profile, archive = self.archived_profile("conquest-foundation/target-validation-final")
        empty = self.root / "missing prebuild"
        with patch.object(self.helper.shutil, "disk_usage", side_effect=[
                SimpleNamespace(free=n * 10**9) for n in (12, 12, 12, 12, 22)]):
            result = self.helper.reclaim_candidates(self.repo, empty, self.clips,
                                                    runtime_keeper=self.keeper, archive_root=root)
        self.assertIn("released 10.0 GB of retired Cargo incremental cache", result)
        self.assertFalse(archive.exists())
        self.assertEqual((profile / "civvis_orders").read_bytes(), b"archived executable")
        self.assertTrue((profile / "deps").is_dir())
        self.assertEqual(self.video.read_bytes(), b"saved clip")

    def test_enough_room_does_not_scan_archives(self):
        root, _, archive = self.archived_profile()
        with patch.object(self.helper.shutil, "disk_usage", return_value=SimpleNamespace(free=20 * 10**9)), \
                patch.object(self.helper, "retired_archive_profiles", side_effect=AssertionError("fast path")):
            self.assertEqual(self.helper.reclaim_archive_profiles(root, self.clips, 14 * 10**9), "")
        self.assertTrue(archive.is_dir())

    def test_reclamation_stops_when_first_archive_provides_enough_room(self):
        root, _, first = self.archived_profile()
        _, _, second = self.archived_profile("codex-second-build-cache")
        with patch.object(self.helper.shutil, "disk_usage", side_effect=[
                SimpleNamespace(free=n * 10**9) for n in (12, 12, 16)]):
            result = self.helper.reclaim_archive_profiles(root, self.clips, 14 * 10**9)
        self.assertIn(str(first), result)
        self.assertFalse(first.exists())
        self.assertTrue(second.exists())

    def test_refreshed_or_locked_archived_cache_is_left_intact(self):
        root, profile, archive = self.archived_profile()
        with patch.object(self.helper.shutil, "disk_usage", return_value=SimpleNamespace(free=12 * 10**9)):
            for name in self.helper.CARGO_LOCKS:
                with (profile / name).open("rb") as owner:
                    fcntl.flock(owner, fcntl.LOCK_EX | fcntl.LOCK_NB)
                    self.assertEqual(self.helper.reclaim_archive_profiles(root, self.clips, 14 * 10**9), "")
            os.utime(archive, None)
            self.assertEqual(self.helper.reclaim_archive_profiles(root, self.clips, 14 * 10**9), "")
        self.assertTrue(archive.is_dir())

    def test_archived_fallback_rejects_symlinks_and_non_cargo_roots(self):
        root, profile, archive = self.archived_profile()
        outside = self.root / "outside data"
        archive.rename(outside)
        archive.symlink_to(outside, target_is_directory=True)
        second, unrelated_profile, unrelated_cache = self.archived_profile("ordinary-results")
        self.assertEqual(second, root)
        with patch.object(self.helper.shutil, "disk_usage", return_value=SimpleNamespace(free=12 * 10**9)):
            self.assertEqual(self.helper.reclaim_archive_profiles(root, self.clips, 14 * 10**9), "")
            archive.unlink()
            outside.rename(archive)
            (profile.parent / ".rustc_info.json").write_text("{}", encoding="utf-8")
            self.assertEqual(self.helper.reclaim_archive_profiles(root, self.clips, 14 * 10**9), "")
        self.assertTrue((archive / "rustc query cache").is_file())
        self.assertTrue((unrelated_cache / "rustc query cache").is_file())
        self.assertTrue((unrelated_profile / "civvis_orders").is_file())

    def test_archive_scan_accepts_a_nested_target_but_never_follows_its_parent_symlink(self):
        root, _, nested = self.archived_profile("campaign-audit/native-probe/target-ci")
        external = self.root / "external"
        (root / "2001-02-03" / "campaign-audit" / "native-probe").rename(external)
        (root / "2001-02-03" / "campaign-audit" / "native-probe").symlink_to(
            external, target_is_directory=True)
        self.assertEqual(list(self.helper.retired_archive_profiles(root, 2_000_000_000)), [])
        self.assertTrue((external / "target-ci" / "ci" / "incremental").is_dir())
        nested.parent.parent.parent.unlink()
        external.rename(nested.parent.parent.parent)
        self.assertEqual(list(self.helper.retired_archive_profiles(root, 2_000_000_000)),
                         [nested.parent])

    def test_unknown_keeper_floor_does_not_look_for_retired_archives(self):
        root, _, archive = self.archived_profile()
        self.keeper.write_text("MIN_FREE_GB = load_settings()\n", encoding="utf-8")
        with patch.object(self.helper.shutil, "disk_usage", return_value=SimpleNamespace(free=12 * 10**9)), \
                patch.object(self.helper, "reclaim_archive_profiles", side_effect=AssertionError("unknown floor")):
            self.helper.reclaim_candidates(self.repo, self.root / "missing", self.clips,
                                           runtime_keeper=self.keeper, archive_root=root)
        self.assertTrue(archive.is_dir())


@unittest.skipUnless(shutil.which("zsh"), "requires the production zsh launcher")
class HeadroomSupervisorTest(unittest.TestCase):
    def test_launch_calls_headroom_before_the_ownership_rescan_and_start(self):
        source = SUPERVISOR.read_text(encoding="utf-8")
        launch = source[source.index('say "verification intent is not running; exiting before launch'):]
        self.assertLess(launch.index("reserve_native_capture_headroom"),
                        launch.index("LAUNCH_UNOWNED_PID="))
        self.assertLess(launch.index("LAUNCH_UNOWNED_PID="), launch.index("prebuild_start "))

    def test_only_visual_unpinned_capture_uses_the_configured_clip_directory(self):
        text = SUPERVISOR.read_text(encoding="utf-8")
        block = text.split("# >>> native capture headroom\n", 1)[1].split(
            "# <<< native capture headroom", 1)[0]
        with tempfile.TemporaryDirectory() as temp:
            repo = Path(temp) / "repo with spaces"
            path = repo / "tools/ops" / HELPER.name
            path.parent.mkdir(parents=True)
            path.touch()
            off = Path(temp) / "recording off"
            script = block + """
                set -u
                REPO=$1
                PREBUILD_TREE=$2
                RUNS_DIR=$3
                PIN=$4
                CAPTURE_FREE=$5
                say() { print -r -- "$1"; }
                python3() { print -r -- "clip directory is $4, options are $5 and $7, archive $8"; }
                reserve_native_capture_headroom
            """
            configured = str(Path(temp) / "camera storage")
            archive = str(Path(temp) / "build archives")
            env = {**os.environ, "CIVVIS_CLIPS_DIR": configured,
                   "CIVVIS_CLIPS_OFF_SWITCH": str(off), "CIVVIS_CAPTURE_CARGO_ARCHIVES": archive}

            def run(pin="head", capture_free="0"):
                return subprocess.check_output(
                    ["zsh", "-c", script, "fixture", str(repo), str(repo / "prebuild"),
                     str(repo / "control"), pin, capture_free],
                    text=True, env=env,
                ).strip()

            options = f"options are --runtime-keeper and --archive-root, archive {archive}"
            self.assertEqual(run(), f"clip directory is {configured}, {options}")
            env.pop("CIVVIS_CLIPS_DIR")
            self.assertEqual(run(), f"clip directory is {repo / 'clips'}, {options}")
            self.assertEqual(run(capture_free="1"), "")
            self.assertEqual(run(pin="/operator/pinned"), "")
            off.touch()
            self.assertEqual(run(), "")


if __name__ == "__main__":
    unittest.main()
