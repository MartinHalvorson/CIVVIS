#!/usr/bin/env python3
"""The mirror of a hotseat game as the person's own seat sees it.

A game started with ``civ6_hotseat.py --person-board`` writes the person's own
board beside the CIVVIS seats' (``<run>/<tag>-own<seat>/events.jsonl``,
CivvisPersonBoard.lua): the map their seat has revealed, their cities and
units, and of everyone else only what is in their sight. This serves that
board, and no other, as a CIVVIS game in a browser window::

    python3 tools/hotseat_mirror.py start            # the game being played
    python3 tools/hotseat_mirror.py start RUN        # a run folder or its tag
    python3 tools/hotseat_mirror.py status
    python3 tools/hotseat_mirror.py stop

It is the ladder's own mirror (``tools/follow.py``) pointed at one folder:

* **Only a person's board.** A CIVVIS seat's folder (``<tag>-p<seat>``) is
  the other player's map; `board` refuses it, and refuses a folder whose seat
  record was not written by the person's board.
* **Its own port, files and stop.** The ladder's mirror is on 8610 and keeps
  its files in the checkout; this one is on `PORT` and keeps everything in
  ``<run>/mirror-own<seat>/``. The halt that reserves the computer for a
  person's game stops the ladder's follower, not this game's own mirror: this
  follower is given a halt file of its own, which `stop` writes.
* **It ends with the game.** `keep` (what `start` leaves running) stops the
  follower once the game's harness is gone, so nothing of it is left serving
  when the ladder plays again.
* **One follower at a time.** A follower takes every mirror server on the
  computer down when its game changes (`follow.stop_visible_server`), so
  `start` refuses while another follower runs.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import signal
import subprocess
import sys
import time
import urllib.request
from pathlib import Path

TOOLS = Path(__file__).resolve().parent
sys.path.insert(0, str(TOOLS))

from civ6_control import install  # noqa: E402

#: Where the hotseat harness keeps its runs (`civ6_hotseat.RUN_ROOT`).
RUN_ROOT = Path(os.environ.get("CIVVIS_HOTSEAT_RUNS", "")
                or Path.home() / "civvis-civ6-runs" / "hotseat")
#: Off the ladder mirror's 8610.
PORT = 8611
#: How long `start` waits for the first board before it opens the window.
WAIT_S = 120.0
#: How often `keep` looks at the game, and how many looks in a row must find
#: its harness gone.
KEEP_EVERY_S = 5.0
KEEP_MISSES = 3


def person_seat(folder: Path, tag: str) -> int | None:
    """The seat a person's board folder is of, by its name; None for any other
    folder (a CIVVIS seat's is ``<tag>-p<seat>``)."""
    found = re.fullmatch(re.escape(tag) + r"-own(\d+)", folder.name)
    if found is None or folder.name != install.hotseat_person_tag(tag, int(found.group(1))):
        return None
    return int(found.group(1))


def seat_record(folder: Path) -> dict | None:
    """The first `seat` record of a board's events, if it has one yet."""
    try:
        with (folder / "events.jsonl").open(encoding="utf-8", errors="replace") as handle:
            for line in handle:
                if '"seat"' not in line:
                    continue
                try:
                    record = json.loads(line)
                except ValueError:
                    continue
                if isinstance(record, dict) and record.get("kind") == "seat":
                    return record
    except OSError:
        return None
    return None


def refusal(folder: Path, tag: str) -> str | None:
    """Why `folder` may not be mirrored for a person, or None if it may: it
    is named as a person's board and whatever seat record it holds says the
    person's board wrote it."""
    if person_seat(folder, tag) is None:
        return (f"{folder.name} is not a person's own board (a game's `{tag}-own<seat>` folder). "
                "A CIVVIS seat's board is the other player's map and is not shown.")
    record = seat_record(folder)
    if record is not None and record.get("person_board") is not True:
        return f"{folder.name} was not written by the person's board: not shown."
    return None


def boards(run_dir: Path) -> list[Path]:
    """The person's-board folders of a run, by seat."""
    found = [(person_seat(path, run_dir.name), path) for path in run_dir.iterdir() if path.is_dir()]
    return [path for seat, path in sorted(found, key=lambda pair: (pair[0] is None, pair[0])) if seat is not None]


def find_run(named: str | None, root: Path | None = None) -> Path | None:
    """The run to mirror: the folder or tag given, else the game being played
    (`current.json`), else the newest run that has a person's board."""
    root = RUN_ROOT if root is None else root
    if named:
        path = Path(named)
        return path if path.is_dir() else (root / named if (root / named).is_dir() else None)
    try:
        current = json.loads((root / "current.json").read_text())
        path = Path(current.get("run_dir") or root / current["tag"])
        if path.is_dir() and boards(path):
            return path
    except (OSError, ValueError, KeyError):
        pass
    try:
        runs = sorted((path for path in root.iterdir() if path.is_dir()),
                      key=lambda path: path.stat().st_mtime, reverse=True)
    except OSError:
        return None
    return next((path for path in runs if boards(path)), None)


def board(run_dir: Path, seat: int | None = None) -> tuple[Path | None, str | None]:
    """The person's board of `run_dir` to show, or why there is none."""
    found = boards(run_dir)
    if seat is not None:
        found = [path for path in found if person_seat(path, run_dir.name) == seat]
    if not found:
        return None, (f"{run_dir.name} has no person's board"
                      + (f" for seat {seat}" if seat is not None else "")
                      + ": start (or --resume) the game with `--person-board`.")
    why = refusal(found[0], run_dir.name)
    return (None, why) if why else (found[0], None)


def mirror_dir(folder: Path) -> Path:
    """Where a board's mirror keeps its files: beside the board, in its run."""
    return folder.parent / ("mirror" + folder.name[len(folder.parent.name):])


def follower_env(folder: Path, port: int, environ=None) -> dict:
    """The follower's environment: one run to follow, and a port, a halt and
    files of its own."""
    home = mirror_dir(folder)
    runs = home / "runs"
    runs.mkdir(parents=True, exist_ok=True)
    for stale in runs.iterdir():
        stale.unlink()
    (runs / folder.name).symlink_to(folder, target_is_directory=True)
    env = dict(os.environ if environ is None else environ)
    env.update({
        "CIVVIS_RUNS": str(runs),
        "CIVVIS_MIRROR_PORT": str(port),
        "CIVVIS_OPERATOR_HALT_FILE": str(home / "halt"),
        "CIVVIS_FOLLOW_LOG": str(home / "follow.log"),
        "CIVVIS_FOLLOW_STATUS": str(home / "status.json"),
        "CIVVIS_FOLLOW_STAGE": str(home / "stage"),
        # Never "managed": the follower leaves the person's windows alone.
        "CIVVIS_MIRROR_BROWSER_INTENT_FILE": str(home / "browser-intent"),
    })
    return env


def alive(pid: int) -> bool:
    try:
        os.kill(pid, 0)
    except (OSError, ValueError):
        return False
    return True


def command_of(pid: int) -> str:
    try:
        return subprocess.run(["ps", "-o", "command=", "-p", str(pid)], capture_output=True,
                              text=True, timeout=10).stdout.strip()
    except (OSError, subprocess.SubprocessError):
        return ""


def children(pid: int) -> list[int]:
    try:
        out = subprocess.run(["pgrep", "-P", str(pid)], capture_output=True, text=True, timeout=10).stdout
    except (OSError, subprocess.SubprocessError):
        return []
    return [int(word) for word in out.split() if word.isdigit()]


def other_followers(skip: set[int] | None = None) -> list[int]:
    """Followers already running on this computer (the ladder's, or another
    game's mirror)."""
    try:
        out = subprocess.run(["pgrep", "-f", "follow.py"], capture_output=True, text=True, timeout=10).stdout
    except (OSError, subprocess.SubprocessError):
        return []
    return [int(word) for word in out.split()
            if word.isdigit() and int(word) not in (skip or set()) and int(word) != os.getpid()
            and re.search(r"(^|[\s/])follow\.py(\s|$)", command_of(int(word)))]


def game_over(run_dir: Path, root: Path | None = None) -> bool:
    """Whether the harness playing `run_dir` is gone: `current.json` names
    another run, or a harness that no longer runs."""
    root = RUN_ROOT if root is None else root
    try:
        current = json.loads((root / "current.json").read_text())
    except (OSError, ValueError):
        return True
    if current.get("tag") != run_dir.name:
        return True
    try:
        return not alive(int(current.get("pid")))
    except (TypeError, ValueError):
        return True


def serving(port: int) -> bool:
    try:
        with urllib.request.urlopen(f"http://127.0.0.1:{port}/", timeout=2) as answer:
            return answer.status == 200
    except (OSError, ValueError):
        return False


def open_window(url: str) -> bool:
    """A browser window of its own for the mirror, opened behind the game."""
    if sys.platform != "darwin":
        return False
    for command in (["open", "-g", "-na", "Google Chrome", "--args", "--new-window", url],
                    ["open", "-g", url]):
        try:
            if subprocess.run(command, capture_output=True, timeout=30).returncode == 0:
                return True
        except (OSError, subprocess.SubprocessError):
            continue
    return False


def read_pid(home: Path) -> int | None:
    try:
        return int((home / "keeper.pid").read_text().strip())
    except (OSError, ValueError):
        return None


def stop_tree(pid: int, wait_s: float = 10.0) -> list[int]:
    """End a process and the processes it started: by their ids, never by a
    pattern (other sessions run the same programs on this computer)."""
    tree, edge = [pid], [pid]
    while edge:
        edge = [child for parent in edge for child in children(parent)]
        tree += edge
    for member in tree:
        try:
            os.kill(member, signal.SIGTERM)
        except OSError:
            pass
    deadline = time.monotonic() + wait_s
    while time.monotonic() < deadline and any(alive(member) for member in tree):
        time.sleep(0.2)
    return tree


def keep(folder: Path, port: int) -> int:
    """Run the follower on one board until the game is over or `stop` says so."""
    run_dir = folder.parent
    home = mirror_dir(folder)
    env = follower_env(folder, port)
    halt = Path(env["CIVVIS_OPERATOR_HALT_FILE"])
    halt.unlink(missing_ok=True)
    rig = Path(env.get("CIVVIS_RIG") or TOOLS.parent)
    with (home / "follower.out").open("a") as out:
        follower = subprocess.Popen([sys.executable, "-u", str(rig / "tools" / "follow.py")],
                                    cwd=rig, env=env, stdout=out, stderr=subprocess.STDOUT,
                                    stdin=subprocess.DEVNULL)
        signal.signal(signal.SIGTERM, lambda *_: halt.touch())
        misses = 0
        try:
            while follower.poll() is None:
                time.sleep(KEEP_EVERY_S)
                misses = misses + 1 if game_over(run_dir) else 0
                if misses >= KEEP_MISSES or halt.exists():
                    # The follower's own way out: it takes its server down.
                    halt.touch()
                    try:
                        follower.wait(timeout=20)
                    except subprocess.TimeoutExpired:
                        pass
                    break
        finally:
            if follower.poll() is None:
                stop_tree(follower.pid)
            (home / "keeper.pid").unlink(missing_ok=True)
    return 0


def start(run_dir: Path, seat: int | None, port: int, open_it: bool, wait_s: float) -> int:
    folder, why = board(run_dir, seat)
    if folder is None:
        print(why)
        return 2
    home = mirror_dir(folder)
    home.mkdir(parents=True, exist_ok=True)
    keeper = read_pid(home)
    if keeper is not None and alive(keeper):
        print(f"already mirroring {folder.name}: http://127.0.0.1:{port}/ (keeper pid {keeper})")
        return 0
    others = other_followers()
    if others:
        print(f"another mirror follower is running (pid {', '.join(map(str, others))}): two "
              "followers take each other's servers down. Stop it first.")
        return 3
    with (home / "keeper.out").open("a") as out:
        process = subprocess.Popen([sys.executable, "-u", str(Path(__file__).resolve()), "keep",
                                    str(run_dir), "--seat", str(person_seat(folder, run_dir.name)),
                                    "--port", str(port)],
                                   stdout=out, stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL,
                                   start_new_session=True)
    (home / "keeper.pid").write_text(str(process.pid))
    url = f"http://127.0.0.1:{port}/"
    print(f"mirroring {folder} at {url} (stop: `hotseat_mirror.py stop`)")
    deadline = time.monotonic() + wait_s
    while time.monotonic() < deadline and not serving(port):
        if process.poll() is not None:
            print(f"the mirror stopped at once: see {home / 'keeper.out'} and {home / 'follower.out'}")
            return 4
        time.sleep(1.0)
    if not serving(port):
        print("no board yet: the page comes up once the person's first turn has been written "
              "(it is their own seat's board, so nothing is written during the other seats' turns)")
        return 0
    if open_it and open_window(url):
        print("opened in a browser window of its own, behind the game")
    return 0


def stop(run_dir: Path, seat: int | None) -> int:
    stopped = 0
    for folder in boards(run_dir):
        if seat is not None and person_seat(folder, run_dir.name) != seat:
            continue
        home = mirror_dir(folder)
        keeper = read_pid(home)
        if keeper is None or not alive(keeper):
            continue
        if "hotseat_mirror.py" not in command_of(keeper):
            print(f"pid {keeper} in {home / 'keeper.pid'} is not a mirror keeper: left alone")
            continue
        # The keeper's own way out first (it tells the follower, which takes
        # its server down); then whatever is left of its tree, by id.
        (home / "halt").touch()
        deadline = time.monotonic() + 30
        while time.monotonic() < deadline and alive(keeper):
            time.sleep(0.5)
        if alive(keeper):
            stop_tree(keeper)
        stopped += 1
        print(f"stopped the mirror of {folder.name}")
    if not stopped:
        print("no mirror of this game is running")
    return 0


def status(run_dir: Path, port: int) -> int:
    for folder in boards(run_dir):
        home = mirror_dir(folder)
        keeper = read_pid(home)
        running = keeper is not None and alive(keeper)
        try:
            size = (folder / "events.jsonl").stat().st_size
        except OSError:
            size = 0
        print(f"{folder.name}: board {size} bytes; mirror "
              + (f"running (keeper pid {keeper}), " + ("serving" if serving(port) else "no page yet")
                 + f" at http://127.0.0.1:{port}/" if running else "not running"))
    if not boards(run_dir):
        print(board(run_dir)[1])
    return 0


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("action", choices=["start", "stop", "status", "keep"])
    ap.add_argument("run", nargs="?", default=None,
                    help="a hotseat run folder or its tag (default: the game being played)")
    ap.add_argument("--seat", type=int, default=None, help="the person's seat (default: the first)")
    ap.add_argument("--port", type=int, default=PORT)
    ap.add_argument("--no-open", action="store_true", help="do not open a browser window")
    ap.add_argument("--wait", type=float, default=WAIT_S,
                    help="seconds `start` waits for the first board before opening the window")
    args = ap.parse_args(argv)
    run_dir = find_run(args.run)
    if run_dir is None:
        print("no hotseat run with a person's board: start the game with `--person-board`")
        return 2
    if args.action == "keep":
        folder, why = board(run_dir, args.seat)
        if folder is None:
            print(why)
            return 2
        return keep(folder, args.port)
    if args.action == "start":
        return start(run_dir, args.seat, args.port, not args.no_open, args.wait)
    if args.action == "stop":
        return stop(run_dir, args.seat)
    return status(run_dir, args.port)


if __name__ == "__main__":
    raise SystemExit(main())
