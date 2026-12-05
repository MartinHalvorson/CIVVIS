#!/usr/bin/env python3
"""Return disk to the native recorder from idle, verified compiler caches."""

import argparse
import ast
import fcntl
import hashlib
import json
import math
import re
import shutil
import subprocess
import time
from contextlib import ExitStack
from datetime import date
from pathlib import Path

# Keep the existing proactive target for the expendable sibling prebuild.
# The current runtime is costlier to rebuild, so its fallback instead uses
# the installed recorder's real start floor.
RECORDER_START_BYTES = 40_000_000_000
BINARIES = ("civvis_orders", "civvis")
CARGO_LOCKS = (".cargo-lock", ".cargo-build-lock", ".cargo-artifact-lock")
ARCHIVE_AGE_SECONDS = 14 * 86400
ARCHIVE_PROFILES = ("ci", "debug", "release")


def git(tree, *args):
    return subprocess.run(
        ["git", "-C", str(tree), *args], check=True, capture_output=True,
        text=True, timeout=8,
    ).stdout.strip()


def digest(path):
    result = hashlib.sha256()
    with path.open("rb") as source:
        for block in iter(lambda: source.read(256 * 1024), b""):
            result.update(block)
    return result.hexdigest()


def directory(path):
    return path.is_dir() and not path.is_symlink()


def file(path):
    return path.is_file() and not path.is_symlink()


def reclaim(repo, tree, clips, *, runtime=False, minimum=RECORDER_START_BYTES):
    if not clips.is_dir():
        return ""
    free = shutil.disk_usage(clips).free
    if free >= minimum:
        return ""

    prefix = f"native recorder has {free / 1e9:.1f} GB free (< {minimum / 1e9:g} GB)"
    kind = "runtime" if runtime else "prebuild"
    target = tree / "target"
    release = target / "release"
    cache = release / "incremental"
    stamp = release / ".civvis-built-revision"
    building = target / ".civvis-prebuilding"
    if not all(directory(path) for path in (tree, target, release, cache)):
        return f"{prefix}; no eligible {kind} incremental cache"
    if cache.stat().st_dev != clips.stat().st_dev:
        return f"{prefix}; {kind} cache is on a different volume"
    if not all(file(path) for path in (tree / ".git", release / CARGO_LOCKS[0], stamp)):
        return f"{prefix}; no verified detached {kind}"

    with ExitStack() as locks:
        for name in CARGO_LOCKS:
            lock = release / name
            if name != CARGO_LOCKS[0] and not (lock.exists() or lock.is_symlink()):
                continue
            if not file(lock):
                return f"{prefix}; invalid {kind} Cargo lock"
            ownership = locks.enter_context(lock.open("rb"))
            try:
                fcntl.flock(ownership, fcntl.LOCK_EX | fcntl.LOCK_NB)
            except BlockingIOError:
                return f"{prefix}; Cargo owns the {kind} cache"
        # The marker can also cover the setup/teardown just outside Cargo.
        # A dead/stale marker can only skip this optional operation.
        if building.exists() or building.is_symlink():
            return f"{prefix}; {kind} is still marked in flight"
        root = Path(git(tree, "rev-parse", "--show-toplevel")).resolve()
        common_args = ("rev-parse", "--path-format=absolute", "--git-common-dir")
        if (root != tree.resolve() or (root == repo.resolve()) != runtime
                or git(tree, *common_args) != git(repo, *common_args)
                or git(tree, "rev-parse", "--abbrev-ref", "HEAD") != "HEAD"
                or git(tree, "status", "--porcelain")):
            return f"{prefix}; {kind} is not a clean detached worktree of this repo"

        revision = git(tree, "rev-parse", "--verify", "HEAD")
        recorded = stamp.read_text(encoding="ascii").split()
        binaries = [release / name for name in BINARIES]
        if (len(recorded) != 3 or not re.fullmatch(r"[0-9a-f]{40}", revision)
                or recorded[0] != revision
                or not all(file(path) and path.stat().st_size for path in binaries)
                or recorded[1:] != [digest(path) for path in binaries]):
            return f"{prefix}; {kind} stamp does not match the exact release pair"

        # Another process could have freed enough space during the proof.
        before = shutil.disk_usage(clips).free
        if before >= minimum:
            return ""
        # Stay under Cargo's release lock even during unlink. This is only
        # regenerable rustc state, not either installed executable, the
        # prebuilt pair, the current source, or the recorder's media.
        shutil.rmtree(cache)
        after = shutil.disk_usage(clips).free
        result = (f"released {(after - before) / 1e9:.1f} GB of {kind} incremental cache"
                  f" for native recording ({before / 1e9:.1f} → {after / 1e9:.1f} GB free)")
        if after < minimum:
            result += "; still below the recorder threshold"
        return result


def recorder_start_bytes(keeper):
    """Read a literal setting without importing or running the installed keeper."""
    try:
        body = ast.parse(keeper.read_text(encoding="utf-8")).body
    except (OSError, SyntaxError, UnicodeError):
        return None
    values = [line.value for line in body if isinstance(line, ast.Assign)
              and any(isinstance(target, ast.Name) and target.id == "MIN_FREE_GB"
                      for target in line.targets)]
    if len(values) == 1 and isinstance(values[0], ast.Constant):
        value = values[0].value
        if type(value) in (int, float) and 0 < value <= 1_000_000 and math.isfinite(value):
            return int(value * 1e9)
    return None


def retired_cargo_targets(bucket):
    # Besides named build-cache archives, dated experiment results keep
    # target directories one or two levels down. Never walk inside a target
    # or follow a symlink on the way to it.
    def is_target(path):
        return bool(re.fullmatch(r"target(?:-[a-zA-Z0-9_.-]+)?", path.name))

    for entry in archive_children(bucket):
        if not directory(entry) or entry.name.startswith("."):
            continue
        if is_target(entry) or re.fullmatch(r"codex-.+-build-cache", entry.name):
            yield entry
        elif entry.name == "build-cache":
            yield from (path for path in archive_children(entry)
                        if path.name.endswith("-target") and directory(path))
        else:
            for result in archive_children(entry):
                if not directory(result) or result.name.startswith("."):
                    continue
                if is_target(result):
                    yield result
                else:
                    yield from (path for path in archive_children(result)
                                if is_target(path) and directory(path))


def archive_children(path):
    try:
        return sorted(path.iterdir())
    except OSError:
        return []


def retired_archive_profiles(root, cutoff):
    """Find proven Cargo caches in the known dated archive layouts."""
    if not directory(root):
        return
    for bucket in archive_children(root):
        if not re.fullmatch(r"\d{4}-\d{2}-\d{2}", bucket.name) or not directory(bucket):
            continue
        try:
            if date.fromisoformat(bucket.name) >= date.fromtimestamp(cutoff):
                continue
        except ValueError:
            continue
        for target in retired_cargo_targets(bucket):
            if not directory(target):
                continue
            stamp = target / ".rustc_info.json"
            if not file(stamp):
                continue
            try:
                if stamp.stat().st_size > 64 * 1024:
                    continue
                info = json.loads(stamp.read_text(encoding="utf-8"))
            except (OSError, ValueError):
                continue
            if not isinstance(info, dict) or type(info.get("rustc_fingerprint")) is not int:
                continue
            for name in ARCHIVE_PROFILES:
                profile = target / name
                if directory(profile):
                    yield profile


def reclaim_archive_profiles(root, clips, minimum):
    """Use retired incremental data only if neither detached cache was enough."""
    if not clips.is_dir() or shutil.disk_usage(clips).free >= minimum:
        return ""
    cutoff = time.time() - ARCHIVE_AGE_SECONDS
    volume = clips.stat().st_dev
    reports = []
    for profile in retired_archive_profiles(root, cutoff):
        cache = profile / "incremental"
        try:
            if not directory(cache):
                continue
            metadata = cache.stat()
            if (metadata.st_dev != volume or metadata.st_mtime >= cutoff or not any(
                    file(profile / name) and (profile / name).stat().st_size for name in BINARIES)):
                continue
        except OSError:
            continue
        with ExitStack() as locks:
            owned = True
            for name in CARGO_LOCKS:
                lock = profile / name
                if name != CARGO_LOCKS[0] and not (lock.exists() or lock.is_symlink()):
                    continue
                if not file(lock):
                    owned = False
                    break
                try:
                    fd = locks.enter_context(lock.open("rb"))
                    fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
                except OSError:
                    owned = False
                    break
            if not owned:
                continue
            try:
                if not directory(cache) or cache.stat() != metadata:
                    continue
            except OSError:
                continue
            before = shutil.disk_usage(clips).free
            if before >= minimum:
                break
            # This is regenerable compiler data. Keep archived executables,
            # dependency artifacts, source, receipts, profiles and recordings.
            shutil.rmtree(cache)
            after = shutil.disk_usage(clips).free
            reports.append(f"released {(after - before) / 1e9:.1f} GB of retired Cargo incremental "
                           f"cache {cache} ({before / 1e9:.1f} → {after / 1e9:.1f} GB free)")
            if after >= minimum:
                break
    return "\n".join(reports)


def reclaim_candidates(repo, prebuild, clips, *, runtime_keeper=None, archive_root=None):
    report = [reclaim(repo, prebuild, clips)]
    # The prebuild may not have anything left. Re-read the recorder's volume
    # before trying the already-stamped runtime. This leaves its binaries
    # intact and skips the fallback entirely once the desired room is back.
    minimum = recorder_start_bytes(runtime_keeper) if runtime_keeper else None
    if minimum:
        report.append(reclaim(repo, repo, clips, runtime=True, minimum=minimum))
        if archive_root is not None:
            report.append(reclaim_archive_profiles(archive_root, clips, minimum))
    return "\n".join(filter(None, report))


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("repo", type=Path)
    cli.add_argument("prebuild", type=Path)
    cli.add_argument("clips", type=Path)
    cli.add_argument("--runtime-keeper", type=Path,
                     help="Allow the detached runtime fallback below this keeper's literal start floor")
    cli.add_argument("--archive-root", type=Path,
                     help="Dated, retired Cargo result caches eligible below the same start floor")
    args = cli.parse_args()
    try:
        message = reclaim_candidates(args.repo, args.prebuild, args.clips,
                                     runtime_keeper=args.runtime_keeper, archive_root=args.archive_root)
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        cli.exit(1, f"could not check native recording headroom: {error}\n")
    if message:
        print(message)


if __name__ == "__main__":
    main()
