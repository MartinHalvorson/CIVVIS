#!/usr/bin/env python3
"""Play a series game and film it: the Civ VI window in 4K, from the main menu to the end.

    python3 tools/recording/film_table.py TAG -- python3 tools/civ6_hotseat.py ... --watch 0.5 --tag TAG
    python3 tools/recording/film_table.py --check

Everything after `--` is the table's own command. It starts only if the game can
be filmed (macOS lets this terminal record the screen, the recorder builds, the
disk has room), because a film cannot be made afterwards. A recorder that stops
is started again and never stops the game. The exit code is the table's.

`--sound` records the game's own sound too, for a game a person plays.

macOS sends no pictures of a window on a desktop that nobody looks at, and Series 5 Games 9
and 10 were filmed at four pictures a second for hours while another app was full screen. So
once the game is being played and its desktop is out of sight, the window moves to a screen
that exists only in memory (`film_display.m`) and is filmed there. It returns to its place
when the person is back on its desktop. `--stay` leaves it there in any case.

Behind another app Civ VI waits twice as long between pictures, and macOS stretches that wait
(App Nap): Game 11 was filmed at 5 to 8 pictures a second like that and at 29 in front. So
both are off while a table is filmed, and the owner's settings are put back after it.

If the picture freezes on the film's screen while the table keeps ordering moves,
the game returns to its desktop and filming continues there for the rest of the table.

The game's own logs, which its next start overwrites, are copied into the run's `game-logs`.

The film is `~/civvis-civ6-runs/films/TAG/NN.mp4`, one file for each time the
game's window opened. `NN.json` has the wall time of its first frame, which ties
it to the run's `events.jsonl`; `NN.log` is the recorder's own log. It takes about
11 GB an hour. A resumed game has its own tag and so its own folder.
"""
from __future__ import annotations

import argparse
import contextlib
import datetime as dt
import hashlib
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import civ6_env  # noqa: E402

SOURCE = Path(__file__).resolve().parent / "match_recorder.swift"
SCREEN = SOURCE.with_name("film_display.m")
HOME = Path.home() / "civvis-civ6-runs"
SWIFTC, CLANG = "/usr/bin/swiftc", "/usr/bin/clang"
GAME = "Civ6_Exe_Child"
#: Civ VI's own settings and its macOS preference for how it runs behind another app.
BUNDLE, NAP, TICK, IDLE_TICK = "com.aspyr.civ6.steam", "NSAppSleepDisabled", "TickIntervalInMS", "InactiveTickIntervalInMS"
FPS, BITRATE = 30, 24_000_000
#: A 250-turn game of ten players filmed for 4 h 18 min took 46 GB (2026-12-29).
ROOM_GB = 80
#: The film's screen in points: the game's 1920 x 1108 window under a menu bar.
SCREEN_SIZE = (1920, 1150)
#: What the game's own logs tell that no journal does: every finished wonder, battle, great person and vote.
GAME_LOGS = Path.home() / "Library/Application Support/Sid Meier's Civilization VI/Firaxis Games/Sid Meier's Civilization VI/Logs"
LOGS = ("City_BuildQueue", "AI_CityBuild", "CombatLog", "Game_GreatPeople", "Game_Religion", "World_Congress", "Player_Stats", "Player_Stats_2",
        "Game_PlayerScores", "DiplomacySummary", "DynamicEmpires", "Governors", "AI_Victories")
#: How long the recorder may go on once the table is over, and to close its file.
AFTER_S, CLOSE_S = 90, 75


class CannotFilm(RuntimeError):
    pass


def say(*words) -> None:
    print(time.strftime("%H:%M:%S"), "film:", *words, file=sys.stderr, flush=True)


def built_from(source: Path, name: str, bin_dir: Path, compiler: list[str]) -> Path:
    """The program of this checkout's source, built the first time it is needed."""
    built = bin_dir / f"{name}-{hashlib.sha256(source.read_bytes()).hexdigest()[:12]}"
    if not built.exists():
        bin_dir.mkdir(parents=True, exist_ok=True)
        partial = built.with_name(f"{built.name}.{os.getpid()}.part")
        made = subprocess.run([*compiler, str(source), "-o", str(partial)], capture_output=True, text=True)
        if made.returncode or not partial.exists():
            raise CannotFilm(f"{source.name} does not build: {made.stderr.strip()[-600:]}")
        os.replace(partial, built)
    return built


def recorder(bin_dir: Path) -> Path:
    return built_from(SOURCE, "match-recorder", bin_dir, [SWIFTC, "-swift-version", "5", "-O"])


def tail(path: Path, size: int = 4096) -> list[str]:
    """Complete lines only. Any of the three writers may be between writes."""
    try:
        with path.open("rb") as f:
            start = max(0, f.seek(0, os.SEEK_END) - size)
            f.seek(start)
            return f.read(size).decode(errors="replace").split("\n")[int(start > 0):-1]
    except OSError:
        return []


def frozen_away(screen: Path, recorder: Path, events: Path, now: float) -> bool:
    """Two recent move orders after both the transfer and the last change of picture."""
    try:
        move = next(json.loads(line) for line in reversed(tail(screen)) if line.startswith("{"))
        if move.get("moved") != "away":
            return False
        note = next(line for line in reversed(tail(recorder)) if "picture " in line or "recording started" in line)
        if "picture still " not in note:
            return False
        since, through = map(float, note.split("picture still ")[-1].split())
        start = max(since, float(move["at"]), through - 15)
        if not (0 <= now - through <= 3 and through - start >= 6):
            return False
        orders = set()
        for line in reversed(tail(events, 32768)):
            if '"watch_action"' not in line:
                continue
            order = json.loads(line)
            if order.get("kind") != "watch_action" or order.get("verb") != "MOVE_TO":
                continue
            at = dt.datetime.fromisoformat(order["relay_utc"].replace("Z", "+00:00")).timestamp()
            if start < at <= through:
                orders.add(at)
                if len(orders) >= 2:
                    return True
    except (StopIteration, ValueError, KeyError, TypeError, AttributeError, OverflowError, OSError):
        pass
    return False


class Screen:
    """The film's own screen. A game is filmed without it when macOS does not make one."""

    def __init__(self, command: list[str], log: Path, begun=lambda: True, events: Path | None = None):
        self.begun, self.told, self.on = begun, False, None
        self.log, self.events = log, events
        log.parent.mkdir(parents=True, exist_ok=True)
        try:
            with open(log, "a") as out:
                self.on = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=out, stderr=subprocess.STDOUT, start_new_session=True)
        except OSError as why:
            say("no screen of its own for the film:", why)

    def look(self, recorder: Path | None = None) -> None:
        """Setup clicks on the window where it is. Only a game in play may move."""
        if self.on is None:
            return
        if self.on.poll() is not None:
            say(f"no screen of its own for the film (exit {self.on.returncode})")
            self.on = None
        elif self.told:
            if self.events and recorder and frozen_away(self.log, recorder, self.events, time.time()):
                say("picture frozen during move orders, returning the game to its desktop and continuing the film")
                self.close()
                self.on = None
        elif self.begun():
            self.told = True
            try:
                self.on.stdin.write(b"follow\n")
                self.on.stdin.flush()
            except OSError:
                pass

    def close(self) -> None:
        if self.on is not None:
            self.on.terminate()
            try:
                self.on.wait(10)
            except subprocess.TimeoutExpired:
                self.on.kill()
                self.on.wait()


def _defaults(*words: str) -> subprocess.CompletedProcess:
    return subprocess.run(["/usr/bin/defaults", *words], capture_output=True, text=True)


@contextlib.contextmanager
def wide_awake(options: Path | None = None, defaults=_defaults):
    """While its table is filmed, Civ VI draws as fast behind another app as in front.

    The game reads both settings when it starts, so this comes before the table. `civ6_lab.py`
    starts its games the same way.
    """
    before = defaults("read", BUNDLE, NAP)
    tick = None
    try:
        options = options or civ6_env.app_options_path()
        tick = civ6_env.set_options(options, {IDLE_TICK: civ6_env.read_option(options, TICK) or 16}).get(IDLE_TICK, (None,))[0]
        defaults("write", BUNDLE, NAP, "-bool", "YES")
    except (OSError, SystemExit) as why:
        say("the film may be slow while another app is in front:", why)
    try:
        yield
    finally:
        if before.returncode:
            defaults("delete", BUNDLE, NAP)
        else:
            defaults("write", BUNDLE, NAP, "-bool", "YES" if before.stdout.strip() == "1" else "NO")
        if tick is not None:
            with contextlib.suppress(OSError, SystemExit):
                civ6_env.set_options(options, {IDLE_TICK: tick})


def in_play(run: Path) -> bool:
    """Whether a player of this table has had a turn."""
    try:
        with open(run / "events.jsonl", encoding="utf-8", errors="replace") as events:
            return any('"kind":"watch_seat_begin"' in line for line in events)
    except OSError:
        return False


def keep_logs(run: Path, since: float, logs: Path = GAME_LOGS) -> int:
    """Copy the game's own logs written since the table began to the run's folder."""
    if not run.is_dir():
        return 0
    fresh = [p for p in (logs / f"{name}.csv" for name in LOGS) if p.exists() and p.stat().st_mtime >= since]
    for path in fresh:
        (run / "game-logs").mkdir(exist_ok=True)
        shutil.copy2(path, run / "game-logs" / path.name)
    # A major can be eliminated without meeting a CIVVIS seat. Preserve
    # the resolved draw for the movie, outside all the players' journals.
    core = logs / "GameCore.log"
    if not core.is_file() or core.stat().st_mtime < since:
        return len(fresh)
    pattern = (r"Player (\d+): Civilization - (CIVILIZATION_[A-Z0-9_]+) \(-?\d+\)\s+"
               r"Leader - (LEADER_[A-Z0-9_]+) \(-?\d+\), - Level - CIVILIZATION_LEVEL_FULL_CIV\b")
    players = {(int(seat), leader, civ) for seat, civ, leader in re.findall(pattern, core.read_text(errors="replace"))}
    if not players:
        return len(fresh)
    saved = run / "game-logs" / "StartingPlayers.json"
    saved.parent.mkdir(exist_ok=True)
    saved.write_text(json.dumps(sorted(players), indent=2) + "\n")
    return len(fresh) + 1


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
         sound: bool = False, screen: Screen | None = None) -> int:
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
            if screen is not None:
                screen.look(base.with_suffix(".log") if film is not None else None)
            time.sleep(pause)
    finally:
        if film is not None:
            close(film)
            report(base, film.returncode)
        if screen is not None:
            screen.close()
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
    ap.add_argument("--stay", action="store_true", help="never move the game's window to a screen of its own")
    ap.add_argument("--runs", type=Path, default=HOME / "hotseat", help="where the table keeps its run (default %(default)s)")
    ap.add_argument("--films", type=Path, default=HOME / "films", help="where the films go (default %(default)s)")
    ap.add_argument("--room-gb", type=float, default=ROOM_GB, help="free disk a game needs (default %(default)s)")
    args = ap.parse_args(argv)
    if not args.check:
        if not args.tag or not command:
            ap.error("give the table's tag, then -- and its command")
        if "--watch" not in command:
            ap.error("the table needs --watch 0.5: without it a cover hides the CIVVIS seats' turns from the film")
    display = None
    try:
        program = recorder(HOME / "bin")
        check(program, args.films, args.room_gb)
        if not args.stay:
            display = built_from(SCREEN, "film-display", HOME / "bin",
                                 [CLANG, "-fobjc-arc", "-O2", "-framework", "AppKit", "-framework", "ApplicationServices"])
    except CannotFilm as why:
        say("cannot film:", why)
        return 6
    if args.check:
        say("this computer can film a game")
        return 0
    run, began = args.runs / args.tag, time.time()
    screen = display and Screen([str(display), *map(str, SCREEN_SIZE), GAME], args.films / args.tag / "screen.log",
                                lambda: in_play(run), run / "events.jsonl")
    try:
        with wide_awake():
            return play(command, program, args.films / args.tag, sound=args.sound, screen=screen)
    finally:
        try:
            say(f"{keep_logs(run, began)} of the game's own logs kept with the run")
        except OSError as why:
            say("the game's own logs were not kept:", why)


if __name__ == "__main__":
    raise SystemExit(main())
