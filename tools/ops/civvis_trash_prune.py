#!/usr/bin/env python3
"""Delete for good what has been in this Mac's Trash for two days.

macOS can do this only after thirty days. Here finished videos of 20 GB go to the
Trash several times a day, and on 2026-12-31 it held 775 GB.

macOS shows the Trash to no background program, but Finder names what is in it, and a
named item can be asked when it arrived there. That date decides, not the file's own
age. Finder then moves the old items into a folder of ours and they are deleted from
there. Newer items are never touched, nor is anything on another disk.

The first run asks for permission to control Finder. Without it nothing is deleted.

  civvis_trash_prune.py --dry-run      say what would go
  civvis_trash_prune.py --install      run this every hour on this Mac
"""
from __future__ import annotations

import argparse
import ctypes
import json
import os
import shutil
import stat
import struct
import subprocess
import sys
import time
from pathlib import Path
from typing import Callable, List, Optional, Sequence
from urllib.parse import unquote, urlsplit

sys.path.insert(0, str(Path(__file__).resolve().parent))

import mac_job  # noqa: E402

LABEL = "com.civvis.trash-prune"
EVERY_SECONDS = 3600
KEEP_HOURS = 48.0
HOLDING = "Library/Application Support/civvis/expired-trash"
RECORD = "Library/Logs/civvis-trash-prune.jsonl"
AT_ONCE = 40

NAMES = """tell application "Finder"
  set found to ""
  repeat with thing in (get items of trash)
    set found to found & (URL of thing) & linefeed
  end repeat
  return found
end tell"""
MOVE = """on run argv
  set things to {}
  repeat with place in (items 2 thru -1 of argv)
    set end of things to (POSIX file (contents of place)) as alias
  end repeat
  with timeout of 300 seconds
    tell application "Finder" to move things to ((POSIX file (item 1 of argv)) as alias)
  end timeout
end run"""


class FinderError(RuntimeError):
    pass


def finder(script: str, *args: str) -> str:
    done = subprocess.run(["/usr/bin/osascript", "-e", script, *args],
                          capture_output=True, text=True, timeout=330)
    if done.returncode:
        raise FinderError(done.stderr.strip() or f"osascript ended with {done.returncode}")
    return done.stdout


def in_trash(home: Path, ask: Callable[..., str]) -> List[Path]:
    """The items of this user's own Trash. Finder's list has other disks' in it too."""
    found = (Path(unquote(urlsplit(line).path)) for line in ask(NAMES).splitlines() if line.strip())
    return [path for path in found if path.parent == home / ".Trash"]


def arrived(path: Path) -> Optional[float]:
    """When `path` was put into the folder it is in, as macOS recorded it."""
    class Wanted(ctypes.Structure):
        _fields_ = [("count", ctypes.c_ushort), ("reserved", ctypes.c_ushort), ("common", ctypes.c_uint32),
                    ("volume", ctypes.c_uint32), ("folder", ctypes.c_uint32), ("file", ctypes.c_uint32),
                    ("fork", ctypes.c_uint32)]
    wanted, answer = Wanted(5, 0, 0x10000000), ctypes.create_string_buffer(64)  # ATTR_CMN_ADDEDTIME
    try:
        asked = ctypes.CDLL(None, use_errno=True).getattrlist
    except AttributeError:
        return None
    if asked(os.fsencode(path), ctypes.byref(wanted), answer, ctypes.c_size_t(64), ctypes.c_uint32(1)):
        return None
    length, seconds, _ = struct.unpack_from("=Iqq", answer.raw)
    return float(seconds) if length >= 20 and seconds > 0 else None


def size_of(path: Path) -> int:
    total = 0
    for folder, _, files in os.walk(path):
        for name in files:
            try:
                total += os.lstat(os.path.join(folder, name)).st_size
            except OSError:
                pass
    try:
        info = os.lstat(path)
        return total + (0 if stat.S_ISDIR(info.st_mode) else info.st_size)
    except OSError:
        return total


def delete(path: Path) -> None:
    """Delete a file or a folder, a read-only one too. Never what a link points at."""
    def unlock(func, name, _):
        for target in (os.path.dirname(name), name):
            if not os.path.islink(target):
                os.chmod(target, 0o700)
        func(name)
    if path.is_dir() and not path.is_symlink():
        shutil.rmtree(path, onerror=unlock)
    else:
        path.unlink()


def prune(home: Path, *, hours: float = KEEP_HOURS, dry: bool = False, now: Optional[float] = None,
          ask: Callable[..., str] = finder, since: Callable[[Path], Optional[float]] = arrived,
          say: Callable[[str], None] = print) -> int:
    now = time.time() if now is None else now
    head = f"{time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime(now))} {'DRY RUN: ' if dry else ''}trash: "
    holding = home / HOLDING
    failed = False
    try:
        items = in_trash(home, ask)
    except (FinderError, OSError, subprocess.SubprocessError) as error:
        say(f"{head}nothing deleted, Finder did not answer: {error}")
        return 1
    old = []
    for path in items:
        when = since(path)
        try:
            info = os.lstat(path)
            if when is not None and now - when >= hours * 3600 and not dry and stat.S_ISDIR(info.st_mode) \
                    and info.st_uid == os.getuid() and not info.st_mode & stat.S_IWUSR:
                os.chmod(path, 0o700)  # a folder that cannot be written cannot be moved
        except OSError:
            when = None
        if when is None:
            say(f"{head}{path.name} stays: macOS did not say when it came")
        elif now - when >= hours * 3600:
            # Finder would stop and ask for a password or a confirmation.
            if info.st_uid != os.getuid() or getattr(info, "st_flags", 0) & (stat.UF_IMMUTABLE | stat.SF_IMMUTABLE):
                say(f"{head}{path.name} stays: it is locked or another user's")
            else:
                old.append((path, when))
    if dry:
        for path, when in old:
            say(f"{head}would delete {path.name}, there for {(now - when) / 86400:.1f} days")
        say(f"{head}{len(old)} of {len(items)} items are older than {hours:g} h")
        return 0
    for start in range(0, len(old), AT_ONCE):
        batch = old[start:start + AT_ONCE]
        folder = holding / f"{int(now)}-{start}"
        folder.mkdir(parents=True, exist_ok=True)
        try:
            ask(MOVE, str(folder), *(str(path) for path, _ in batch))
        except (FinderError, OSError, subprocess.SubprocessError) as error:
            say(f"{head}Finder could not take {len(batch)} items out: {error}")
            failed = True
    # Everything in our own folder came out of the Trash, in this run or in one that was stopped.
    count = size = 0
    record = home / RECORD
    for path in sorted(holding.glob("*/*")) if holding.is_dir() else []:
        bytes_ = size_of(path)
        try:
            record.parent.mkdir(parents=True, exist_ok=True)
            with record.open("a", encoding="utf-8") as log:
                log.write(json.dumps({"at": int(now), "name": path.name, "bytes": bytes_}) + "\n")
            delete(path)
        except OSError as error:
            say(f"{head}could not delete {path}: {error}")
            failed = True
            continue
        count, size = count + 1, size + bytes_
    for folder in holding.glob("*") if holding.is_dir() else []:
        try:
            folder.rmdir()
        except OSError:
            pass
    if count:
        say(f"{head}deleted {count} items older than {hours:g} h, {size / 1e9:.1f} GB by size")
    return 1 if failed else 0


def main(argv: Optional[Sequence[str]] = None) -> int:
    options = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    options.add_argument("--dry-run", action="store_true", help="say what would go and delete nothing")
    options.add_argument("--hours", type=float, default=KEEP_HOURS, help="how long an item stays in the Trash")
    change = options.add_mutually_exclusive_group()
    change.add_argument("--install", action="store_true", help="run this every hour on this Mac")
    change.add_argument("--uninstall", action="store_true", help="stop that")
    args = options.parse_args(argv)
    if sys.platform != "darwin":
        options.error("macOS only")
    if args.install:
        return mac_job.install(Path.home(), LABEL, Path(__file__), EVERY_SECONDS)
    if args.uninstall:
        return mac_job.uninstall(Path.home(), LABEL)
    return prune(Path.home(), hours=args.hours, dry=args.dry_run)


if __name__ == "__main__":
    sys.exit(main())
