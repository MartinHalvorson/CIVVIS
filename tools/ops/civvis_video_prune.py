#!/usr/bin/env python3
"""Clear old video files from a Mac that films series games.

On 2026-12-31 a 4 TB Mac had 13 GB free and the next game could not be filmed.
About 1.7 TB was working copies of videos that were long finished (rendered
masters, earlier cuts, files a stopped writer left) and 0.7 TB was recordings.
A clean-up existed, but it skipped a game once its finished video had left the
Desktop, and every video leaves the Desktop after its upload. So this tool
never asks where the finished video is now. It reads the receipt.

  Recordings     `films/TAG/NN.mp4` goes 72 hours after the game's video
                 passed its checks: a receipt `civvis-series5/receipts/
                 video-N.json` names the recording and says "verified". One
                 that no such receipt names stays, and the log says how much
                 that is. (The operator chose the three days on 2026-12-31.)
  Working copies Videos of 50 MB or more, and folders of 200 or more rendered
                 pictures, under `win-clips/match` and `civvis-series5/
                 map-preview`, go after 72 idle hours, or 12 while less than
                 200 GB is free. Plans, receipts, logs and scripts stay.
  Leftovers      `*.sb-*`, what a stopped writer left behind, after 24 hours.

A file named KEEP protects its folder and everything below it. Nothing a
process has open is touched, and nothing at all when `lsof` cannot answer.
Videos on the Desktop and in the Trash belong to a person and are only counted:
under 300 GB free, a notice says once a day how much the Trash holds.

No other job installs or runs this, because a folder can hold the only copy of
a finished video: on that Mac, two did. Read `--dry-run` first, put a KEEP
beside what must stay, and then install it.

  civvis_video_prune.py --dry-run     say what would go
  civvis_video_prune.py               delete it
  civvis_video_prune.py --install     do that every six hours on this Mac, from
                                      a copy that outlives this checkout; again
                                      after a change to this file
  civvis_video_prune.py --uninstall   stop
"""
from __future__ import annotations

import argparse
import json
import os
import plistlib
import shutil
import stat
import subprocess
import sys
import time
from pathlib import Path
from typing import Callable, Dict, Iterator, List, Optional, Sequence, Set, Tuple

RAW_HOURS = 72.0
IDLE_HOURS = 72.0
LOW_SPACE_GB = 200.0
LOW_SPACE_IDLE_HOURS = 12.0
LEFTOVER_HOURS = 24.0
NOTICE_GB = 300.0
TRASH_NOTICE_GB = 50.0

MIN_VIDEO_BYTES = 50_000_000
MIN_PICTURES = 200
VIDEO = (".mp4", ".mov", ".m4v")
PICTURE = (".jpg", ".jpeg", ".png")
KEEP = "KEEP"

GAMES = "civvis-civ6-runs"
FILMS = (f"{GAMES}/films", f"{GAMES}/win-clips/match/films")
WORK = (f"{GAMES}/win-clips/match", "civvis-series5/map-preview")
#: Finished masters live here. Only what a stopped writer left may go.
LEFTOVERS_ONLY = (f"{GAMES}/win-clips/mastered",)
RECEIPTS = "civvis-series5/receipts"
LABEL = "com.civvis.video-prune"
EVERY_SECONDS = 6 * 3600
PROGRAM = "Library/Application Support/civvis/civvis_video_prune.py"
LOG = "Library/Logs/civvis-video-prune.log"
TRASH = ("Library/Mobile Documents/.Trash", ".Trash")


def stamp() -> str:
    return time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())


def open_files() -> Set[str]:
    """Every path a process of this user has open. Raises when `lsof` fails."""
    lsof = "/usr/sbin/lsof" if os.path.exists("/usr/sbin/lsof") else "lsof"
    answer = subprocess.run([lsof, "-n", "-P", "-u", str(os.getuid()), "-Fn"],
                            capture_output=True, text=True, errors="replace", timeout=180)
    paths = {line[1:] for line in answer.stdout.splitlines() if line.startswith("n/")}
    if not paths:
        raise RuntimeError(f"lsof named no open file (exit {answer.returncode})")
    return paths


def last_touched(info: os.stat_result) -> float:
    """A copy keeps the modification time of its source, so the change time counts too."""
    return max(info.st_mtime, info.st_ctime)


def walk(root: Path, skip: Sequence[Path] = ()) -> Iterator[Tuple[Path, List[str]]]:
    """Folders under `root` with their plain files. No links, and nothing under a KEEP."""
    if not root.is_dir() or root.is_symlink():
        return
    passed = {str(p) for p in skip}
    for folder, folders, files in os.walk(str(root)):
        if KEEP in files or folder in passed:
            folders[:] = []
            continue
        yield Path(folder), files


def plain(path: Path) -> Optional[os.stat_result]:
    try:
        info = os.lstat(path)
    except OSError:
        return None
    return info if stat.S_ISREG(info.st_mode) else None


def is_leftover(name: str) -> bool:
    return any(f"{suffix}.sb-" in name for suffix in VIDEO)


def verified_recordings(receipts: Path) -> Dict[str, float]:
    """Each recording a verified video was made from, and when that was written down.

    A receipt that is rewritten later starts the wait again."""
    found: Dict[str, float] = {}
    for path in sorted(receipts.glob("video-*.json")) if receipts.is_dir() else []:
        try:
            receipt = json.loads(path.read_text(encoding="utf-8"))
            if receipt["review"]["status"] != "verified":
                continue
            for source in receipt["source"]:
                found[os.path.realpath(source["file"])] = path.stat().st_mtime
        except (OSError, ValueError, KeyError, TypeError):
            continue  # a receipt without a finished review, or half written
    return found


def old_recordings(home: Path, now: float, hours: float) -> Tuple[List[Path], int]:
    """(recordings whose wait is over, bytes of those no verified video names)."""
    verified = verified_recordings(home / RECEIPTS)
    ready: List[Path] = []
    unnamed = 0
    for root in (home / rel for rel in FILMS):
        for folder, files in walk(root):
            for name in files:
                path = folder / name
                info = plain(path)
                if info is None or not name.endswith(VIDEO):
                    continue
                since = verified.get(os.path.realpath(path))
                if since is None:
                    unnamed += info.st_size
                elif now - since >= hours * 3600:
                    ready.append(path)
    return ready, unnamed


def old_working_files(home: Path, now: float, hours: float) -> List[Path]:
    ready: List[Path] = []
    films = [home / rel for rel in FILMS]
    for root in (home / rel for rel in WORK):
        for folder, files in walk(root, skip=films):
            pictures: List[Path] = []
            newest = 0.0
            for name in files:
                path = folder / name
                info = plain(path)
                if info is None:
                    continue
                if name.lower().endswith(PICTURE):
                    pictures.append(path)
                    newest = max(newest, last_touched(info))
                elif (name.endswith(VIDEO) and info.st_size >= MIN_VIDEO_BYTES
                        and now - last_touched(info) >= hours * 3600):
                    ready.append(path)
            if len(pictures) >= MIN_PICTURES and now - newest >= hours * 3600:
                ready.extend(pictures)
    return ready


def old_leftovers(home: Path, now: float) -> List[Path]:
    ready: List[Path] = []
    films = [home / rel for rel in FILMS]
    for root in [*films, *(home / rel for rel in (*WORK, *LEFTOVERS_ONLY))]:
        for folder, files in walk(root, skip=[f for f in films if f != root]):
            for name in files:
                info = plain(folder / name) if is_leftover(name) else None
                if info and now - last_touched(info) >= LEFTOVER_HOURS * 3600:
                    ready.append(folder / name)
    return ready


def trash_bytes(home: Path) -> int:
    """What the Trash holds, as far as macOS lets this process look."""
    total = 0
    for root in (home / rel for rel in TRASH):
        for folder, _, files in os.walk(str(root)):
            for name in files:
                info = plain(Path(folder) / name)
                total += info.st_size if info else 0
    return total


def notify(text: str) -> None:
    subprocess.run(["osascript", "-e", "on run argv", "-e",
                    'display notification (item 1 of argv) with title "CIVVIS disk space"',
                    "-e", "end run", text], capture_output=True, timeout=30)


def prune(*, home: Optional[Path] = None, dry: bool = False, raw_hours: float = RAW_HOURS,
          idle_hours: float = IDLE_HOURS, now: Optional[float] = None,
          free_gb: Optional[float] = None, opened: Optional[Set[str]] = None,
          say: Callable[[str], None] = print, tell: Callable[[str], None] = notify) -> int:
    home = (home or Path.home()).resolve()
    if not any((home / rel).is_dir() for rel in (*FILMS, *WORK, *LEFTOVERS_ONLY)):
        return 0  # this Mac films nothing
    now = time.time() if now is None else now
    measured = free_gb is None
    free = shutil.disk_usage(home).free / 1e9 if free_gb is None else free_gb
    if free < LOW_SPACE_GB:
        idle_hours = min(idle_hours, LOW_SPACE_IDLE_HOURS)
    logs = home / "Library" / "Logs"
    head = f"{stamp()} {'DRY RUN: ' if dry else ''}videos: "

    recordings, unnamed = old_recordings(home, now, raw_hours)
    groups = (("recordings", recordings),
              ("working files", old_working_files(home, now, idle_hours)),
              ("leftovers", old_leftovers(home, now)))
    if any(paths for _, paths in groups):
        try:
            busy = {os.path.realpath(p) for p in (open_files() if opened is None else opened)}
        except (OSError, RuntimeError, subprocess.SubprocessError) as error:
            say(f"{head}nothing deleted, cannot tell what is open ({error})")
            return 1
        logs.mkdir(parents=True, exist_ok=True)
        with (Path(os.devnull) if dry else logs / "civvis-video-prune.jsonl").open("a", encoding="utf-8") as log:
            for kind, paths in groups:
                count = size = 0
                for path in paths:
                    info = plain(path)
                    if info is None or os.path.realpath(path) in busy:
                        continue
                    if not dry:
                        # Written first: a line without a deletion is harmless.
                        log.write(json.dumps({"at": stamp(), "kind": kind, "bytes": info.st_size,
                                              "path": str(path)}) + "\n")
                        log.flush()
                        try:
                            path.unlink()
                        except OSError as error:
                            say(f"{head}could not delete {path}: {error}")
                            continue
                    count, size = count + 1, size + info.st_size
                if count:
                    say(f"{head}{'would delete' if dry else 'deleted'} {count} {kind}, {size / 1e9:.1f} GB by size")
    if unnamed >= 1e9:
        say(f"{head}{unnamed / 1e9:.1f} GB of recordings stay: no verified video names them")

    if measured:
        free = shutil.disk_usage(home).free / 1e9
    if free < NOTICE_GB:
        trash = trash_bytes(home) / 1e9
        text = f"{free:.0f} GB free."
        if trash >= TRASH_NOTICE_GB:
            text += f" The Trash holds {trash:.0f} GB: empty it to get that back."
        say(head + text)
        told = logs / "civvis-video-prune.told"
        if not dry and (not told.exists() or now - told.stat().st_mtime >= 24 * 3600):
            logs.mkdir(parents=True, exist_ok=True)
            told.touch()
            tell(text)
    return 0


def job(home: Path) -> bytes:
    log = str(home / LOG)
    return plistlib.dumps({
        "Label": LABEL,
        "ProgramArguments": ["/usr/bin/python3", str(home / PROGRAM)],
        "StartInterval": EVERY_SECONDS,
        "ProcessType": "Background",
        "LowPriorityIO": True,
        "StandardOutPath": log,
        "StandardErrorPath": log,
    })


def launchctl(*args: str) -> subprocess.CompletedProcess:
    return subprocess.run(["launchctl", *args], capture_output=True, text=True, timeout=60)


def install(home: Path, run: Callable[..., subprocess.CompletedProcess] = launchctl) -> int:
    program = home / PROGRAM
    plist = home / "Library" / "LaunchAgents" / f"{LABEL}.plist"
    for folder in (program.parent, plist.parent, (home / LOG).parent):
        folder.mkdir(parents=True, exist_ok=True)
    program.write_bytes(Path(__file__).resolve().read_bytes())
    plist.write_bytes(job(home))
    domain = f"gui/{os.getuid()}"
    run("bootout", f"{domain}/{LABEL}")
    loaded = run("bootstrap", domain, str(plist))
    if loaded.returncode:
        # A job somebody switched off with `launchctl disable` lands here, and stays off.
        print(f"launchd would not load {LABEL}: {loaded.stderr.strip()}", file=sys.stderr)
        return 1
    print(f"{LABEL} runs every {EVERY_SECONDS // 3600} hours; log: {home / LOG}")
    return 0


def uninstall(home: Path, run: Callable[..., subprocess.CompletedProcess] = launchctl) -> int:
    run("bootout", f"gui/{os.getuid()}/{LABEL}")
    for path in (home / "Library" / "LaunchAgents" / f"{LABEL}.plist", home / PROGRAM):
        path.unlink(missing_ok=True)
    print(f"{LABEL} is gone")
    return 0


def main(argv: Optional[Sequence[str]] = None) -> int:
    ask = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ask.add_argument("--dry-run", action="store_true", help="say what would go and delete nothing")
    ask.add_argument("--raw-hours", type=float, default=RAW_HOURS,
                     help="how long a recording stays after its video was verified")
    ask.add_argument("--idle-hours", type=float, default=IDLE_HOURS,
                     help="how long a working copy stays after it was last touched")
    change = ask.add_mutually_exclusive_group()
    change.add_argument("--install", action="store_true", help="run this every six hours on this Mac")
    change.add_argument("--uninstall", action="store_true", help="stop that")
    args = ask.parse_args(argv)
    if args.install or args.uninstall:
        if sys.platform != "darwin":
            ask.error("macOS only")
        return (install if args.install else uninstall)(Path.home())
    return prune(dry=args.dry_run, raw_hours=args.raw_hours, idle_hours=args.idle_hours)


if __name__ == "__main__":
    sys.exit(main())
