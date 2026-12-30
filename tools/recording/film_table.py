#!/usr/bin/env python3
"""Play a series game and film it: the Civ VI window in 4K, from the main menu to the end.

    python3 tools/recording/film_table.py TAG -- python3 tools/civ6_hotseat.py ... --watch 0.5 --tag TAG
    python3 tools/recording/film_table.py --check

Everything after `--` is the table's own command. It starts only if the game can
be filmed (macOS lets this terminal record the screen, the recorder builds, the
disk has room), because a film cannot be made afterwards. A recorder that stops
is started again and never stops the game. The exit code is the table's.

`--sound` records the game's own sound too, for a game a person plays.

The film is `~/civvis-civ6-runs/films/TAG/NN.mp4`, one file for each time the
game's window opened. `NN.json` has the wall time of its first frame, which ties
it to the run's `events.jsonl`; `NN.log` is the recorder's own log. It takes about
11 GB an hour. A resumed game has its own tag and so its own folder.
"""
import argparse
import hashlib
import json
import os
import shutil
import signal
import subprocess
import sys
import time
from pathlib import Path

SOURCE = Path(__file__).resolve().parent / "match_recorder.swift"
HOME = Path.home() / "civvis-civ6-runs"
SWIFTC = "/usr/bin/swiftc"
GAME = "Civ6_Exe_Child"
FPS, BITRATE = 30, 24_000_000
#: A 250-turn game of ten players filmed for 4 h 18 min took 46 GB (2026-12-29).
ROOM_GB = 80
#: How long the recorder may go on once the table is over, and to close its file.
AFTER_S, CLOSE_S = 90, 75


class CannotFilm(RuntimeError):
    pass


def say(*words) -> None:
    print(time.strftime("%H:%M:%S"), "film:", *words, file=sys.stderr, flush=True)


def recorder(bin_dir: Path) -> Path:
    """The recorder, built from this checkout's source the first time it is needed."""
    built = bin_dir / f"match-recorder-{hashlib.sha256(SOURCE.read_bytes()).hexdigest()[:12]}"
    if not built.exists():
        bin_dir.mkdir(parents=True, exist_ok=True)
        partial = built.with_name(f"{built.name}.{os.getpid()}.part")
        made = subprocess.run([SWIFTC, "-swift-version", "5", "-O", str(SOURCE), "-o", str(partial)],
                              capture_output=True, text=True)
        if made.returncode or not partial.exists():
            raise CannotFilm(f"the recorder does not build: {made.stderr.strip()[-600:]}")
        os.replace(partial, built)
    return built


def check(program: Path, out: Path, room_gb: float = ROOM_GB) -> None:
    """Raise CannotFilm if a game started now could not be filmed to its end."""
    if subprocess.run([str(program), "--check", "yes"], capture_output=True).returncode:
        raise CannotFilm("macOS does not let this terminal record the screen. Allow it in System Settings, "
                         "Privacy & Security, Screen & System Audio Recording, then open the terminal again")
    out.mkdir(parents=True, exist_ok=True)
    free = shutil.disk_usage(out).free / 1e9
    if free < room_gb:
        raise CannotFilm(f"{free:.0f} GB free, a game's film may need {room_gb:g}")


def game_pid():
    found = subprocess.run(["pgrep", "-x", GAME], capture_output=True, text=True).stdout.split()
    return int(found[-1]) if found else None


def close(film) -> None:
    """Ask the recorder to end its file; kill it only if it never does."""
    if film.poll() is None:
        film.send_signal(signal.SIGINT)
        try:
            film.wait(CLOSE_S)
        except subprocess.TimeoutExpired:
            film.kill()
            film.wait()


def play(command, program: Path, out: Path, *, find=None, pause: float = 1.0, after: float = AFTER_S,
         sound: bool = False) -> int:
    """Run the table's command and film every window its game opens."""
    out.mkdir(parents=True, exist_ok=True)
    table, film, base, over = subprocess.Popen(command), None, None, None
    try:
        while True:
            if table.poll() is not None:
                over = over or time.monotonic()
                if film is None or time.monotonic() - over > after:
                    break
            if film is None:
                pid = (find or game_pid)()
                if pid is not None:
                    base = out / f"{len(list(out.glob('[0-9][0-9].mp4'))) + 1:02d}"
                    with open(f"{base}.log", "a") as log:
                        film = subprocess.Popen(
                            [str(program), "--pid", str(pid), "--out", f"{base}.mp4", "--sidecar", f"{base}.json",
                             "--fps", str(FPS), "--bitrate", str(BITRATE), "--sound", "yes" if sound else "no"],
                            stdout=log, stderr=subprocess.STDOUT, start_new_session=True)
            elif film.poll() is not None:
                # Exit 3 is "no window yet": the game is still opening it.
                if film.returncode != 3:
                    report(base, film.returncode)
                film = None
            time.sleep(pause)
    finally:
        if film is not None:
            close(film)
            report(base, film.returncode)
        code = table.wait()
    return code


def report(base: Path, code: int) -> None:
    try:
        side = json.loads(Path(f"{base}.json").read_text())
        say(f"{base}.mp4: {side['duration_seconds'] / 60:.0f} min, {side['dropped']} frames dropped, {side['stop_reason']}")
    except (OSError, ValueError, KeyError):
        say(f"{base}.mp4 ended without its record (exit {code}), see {base}.log")


def main(argv=None) -> int:
    argv = list(sys.argv[1:] if argv is None else argv)
    command = []
    if "--" in argv:
        cut = argv.index("--")
        argv, command = argv[:cut], argv[cut + 1:]
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("tag", nargs="?", help="the table's --tag; names the film's folder")
    ap.add_argument("--check", action="store_true", help="only say whether a game could be filmed now")
    ap.add_argument("--sound", action="store_true", help="record the game's sound too")
    ap.add_argument("--films", type=Path, default=HOME / "films", help="where the films go (default %(default)s)")
    ap.add_argument("--room-gb", type=float, default=ROOM_GB, help="free disk a game needs (default %(default)s)")
    args = ap.parse_args(argv)
    if not args.check:
        if not args.tag or not command:
            ap.error("give the table's tag, then -- and its command")
        if "--watch" not in command:
            ap.error("the table needs --watch 0.5: without it a cover hides the CIVVIS seats' turns from the film")
    try:
        program = recorder(HOME / "bin")
        check(program, args.films, args.room_gb)
    except CannotFilm as why:
        say("cannot film:", why)
        return 6
    if args.check:
        say("this computer can film a game")
        return 0
    return play(command, program, args.films / args.tag, sound=args.sound)


if __name__ == "__main__":
    raise SystemExit(main())
