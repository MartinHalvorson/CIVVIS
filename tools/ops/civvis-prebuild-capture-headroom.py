#!/usr/bin/env python3
"""Return disk to the native recorder from idle, verified compiler caches."""

import argparse
import ast
import fcntl
import hashlib
import math
import re
import shutil
import subprocess
from contextlib import ExitStack
from pathlib import Path

# Keep the existing proactive target for the expendable sibling prebuild.
# The current runtime is costlier to rebuild, so its fallback instead uses
# the installed recorder's real start floor.
RECORDER_START_BYTES = 40_000_000_000
BINARIES = ("civvis_orders", "civvis")
CARGO_LOCKS = (".cargo-lock", ".cargo-build-lock", ".cargo-artifact-lock")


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


def reclaim_candidates(repo, prebuild, clips, *, runtime_keeper=None):
    report = [reclaim(repo, prebuild, clips)]
    # The prebuild may not have anything left. Re-read the recorder's volume
    # before trying the already-stamped runtime. This leaves its binaries
    # intact and skips the fallback entirely once the desired room is back.
    minimum = recorder_start_bytes(runtime_keeper) if runtime_keeper else None
    if minimum:
        report.append(reclaim(repo, repo, clips, runtime=True, minimum=minimum))
    return "\n".join(filter(None, report))


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("repo", type=Path)
    cli.add_argument("prebuild", type=Path)
    cli.add_argument("clips", type=Path)
    cli.add_argument("--runtime-keeper", type=Path,
                     help="Allow the detached runtime fallback below this keeper's literal start floor")
    args = cli.parse_args()
    try:
        message = reclaim_candidates(args.repo, args.prebuild, args.clips,
                                     runtime_keeper=args.runtime_keeper)
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        cli.exit(1, f"could not check native recording headroom: {error}\n")
    if message:
        print(message)


if __name__ == "__main__":
    main()
