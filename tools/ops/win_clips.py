#!/usr/bin/env python3
"""Record the Civilization VI games a host is asked to keep, and keep the wins.

Operator, 2026-12-11: "make sure to save lv 8 non-diplo wins to desktop".

The recorder that saves wins on the recording host (`civvis_clip_keeper.py`,
installed under ~/.local/share/civvis-clip-recorder) was never in this
repository. A host that is reset, or newly set up to play verification games,
therefore has nothing that keeps a win: the M4 Max played 85 games with an
empty Desktop. This is the versioned keeper for such a host. It needs nothing
but macOS's own `screencapture -v`.

It does nothing until the operator writes a rule file, ~/.civvis-win-clips:

    LEVELS=8                    difficulty levels to record (1 Settler .. 8 Deity), or `all`
    SKIP_VICTORIES=diplomatic   victories that are not kept, or `none`
    AREA=row                    row (default): the game's window and whatever is beside
                                it at the same height, which is where the mirror is put;
                                game: the game's window alone; screen: the whole display

Both LEVELS and SKIP_VICTORIES must be there. A rule that cannot be read as
written records nothing and says why in the log: a typo must not turn into
recording every game, or into keeping the victories that were to be skipped.

Each poll:

 1. The live game is the holder of the Civ VI game lock. Once its `seat`
    record says a level the rule names, the screen is recorded until the
    harness lets go of the game. That is after the victory film, which the
    harness holds for. The film lands in
    ~/civvis-civ6-runs/win-clips/staging/<game>/ when the recorder is stopped.
 2. A game that is over is settled from its own `victory` event. A win by a
    victory the rule keeps moves to ~/Desktop as
    `lv 8 Spain Science 2026-12-12.mov`, with a `.txt` beside it saying what
    was played. Anything else is deleted: a loss, a skipped victory, a game
    that ended with no result.
 3. A reload continues a game under `<tag>-contN`. Its recordings are kept
    together under the first tag, and a game with no result waits
    CONTINUATION_GRACE for a reload before it is given up.

Run it where the games run: under the Terminal that hosts the ladder
(`civvis-interactive-host.sh` starts it when the rule file exists), so it has
that Terminal's Screen Recording and Desktop access. A launchd job has neither.

    win_clips.py watch     the keeper
    win_clips.py status    one line for `civvis-games status`
"""
from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import time
from datetime import datetime
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import victory_state  # noqa: E402  (the victory types and what counts as a local win)

HOME = Path.home()
RULE = Path(os.environ.get("CIVVIS_WIN_CLIPS_RULE", HOME / ".civvis-win-clips"))
OFF_SWITCH = Path(os.environ.get("CIVVIS_CLIPS_OFF_SWITCH", HOME / ".civvis-clips-off"))
RUNS = Path(os.environ.get("CIVVIS_WIN_CLIPS_RUNS", HOME / "civvis-civ6-runs"))
GAME_LOCK = Path(os.environ.get("CIVVIS_CIV6_GAME_LOCK", HOME / ".civvis-civ6-game.lock"))
DESKTOP = Path(os.environ.get("CIVVIS_WIN_CLIPS_DESKTOP", HOME / "Desktop"))
LOCK = Path(os.environ.get("CIVVIS_WIN_CLIPS_LOCK", HOME / ".civvis-win-clips.lock"))
LOGFILE = Path(os.environ.get("CIVVIS_WIN_CLIPS_LOG", HOME / "Library/Logs/civvis-win-clips.log"))
#: The recorder this stands in for. Where it is installed it owns the
#: recording, and two recorders would each save the same win.
INSTALLED_KEEPER = HOME / ".local/share/civvis-clip-recorder/civvis_clip_keeper.py"
SCREENCAPTURE = "/usr/sbin/screencapture"

POLL_S = 3.0
#: Measured on the M4 Max, 2026-12-11: the game's row of a 3456-pixel display
#: is 5 MB a second, so a 15-minute game is 4.5 GB until it is settled.
START_FREE_BYTES = 40 * 1024 ** 3
STOP_FREE_BYTES = 10 * 1024 ** 3
#: A game the ladder's own timeouts have not ended by now is not being played.
#: The keeper stops a recording at this, and so does the recorder's guard.
MAX_RECORDING_S = 3 * 3600.0
#: How long a game with no result waits for the reload that continues it. The
#: seven `-contN` runs on this host on 2026-12-11 all began within two minutes.
CONTINUATION_GRACE_S = 20 * 60.0
#: `screencapture` writes the film's index when it is interrupted.
STOP_WAIT_S = 60.0

LEVELS = {name: level for level, name in enumerate((
    "DIFFICULTY_SETTLER", "DIFFICULTY_CHIEFTAIN", "DIFFICULTY_WARLORD", "DIFFICULTY_PRINCE",
    "DIFFICULTY_KING", "DIFFICULTY_EMPEROR", "DIFFICULTY_IMMORTAL", "DIFFICULTY_DEITY"), 1)}
#: What an operator calls a victory, for SKIP_VICTORIES.
VICTORY_WORDS = {
    "science": "science", "technology": "science", "space": "science",
    "culture": "culture", "cultural": "culture",
    "domination": "domination", "conquest": "domination",
    "religious": "religious", "religion": "religious",
    "diplomatic": "diplomatic", "diplo": "diplomatic", "diplomacy": "diplomatic",
    "score": "score",
}
AREAS = ("row", "game", "screen")


def short(path) -> str:
    """A path as an operator writes it: `~/Desktop`."""
    text = str(path)
    return "~" + text[len(str(HOME)):] if text.startswith(str(HOME) + os.sep) else text


def log(message: str) -> None:
    line = f"{datetime.now().astimezone().isoformat(timespec='seconds')} {message}"
    try:
        LOGFILE.parent.mkdir(parents=True, exist_ok=True)
        with LOGFILE.open("a", encoding="utf-8") as out:
            out.write(line + "\n")
    except OSError:
        print(line, file=sys.stderr, flush=True)


# ------------------------------------------------------------------ the rule

class Rule:
    def __init__(self, levels, skipped, area="row"):
        self.levels, self.skipped, self.area = frozenset(levels), frozenset(skipped), area

    def __eq__(self, other):
        return isinstance(other, Rule) and (self.levels, self.skipped, self.area) == (
            other.levels, other.skipped, other.area)

    def describe(self) -> str:
        wins = "wins at every level" if len(self.levels) == len(LEVELS) else \
            "Lv " + ", ".join(str(level) for level in sorted(self.levels)) + " wins"
        skipped = "" if not self.skipped else \
            " except " + ", ".join(sorted(lane.capitalize() for lane in self.skipped))
        return wins + skipped

    def keeps(self, level, lane) -> bool:
        return level in self.levels and lane not in self.skipped


def parse_rule(text: str):
    """`(rule, None)`, or `(None, why)` for a file that cannot be followed as written."""
    values = {}
    for number, raw in enumerate(text.splitlines(), 1):
        line = raw.split("#", 1)[0].strip()
        if not line:
            continue
        key, sep, value = line.partition("=")
        key = key.strip().upper()
        if not sep or key not in ("LEVELS", "SKIP_VICTORIES", "AREA"):
            return None, f"line {number} is not LEVELS=, SKIP_VICTORIES= or AREA=: {raw.strip()!r}"
        values[key] = value.strip().lower()
    for key in ("LEVELS", "SKIP_VICTORIES"):
        if key not in values:
            return None, f"{key}= is missing"
    if values["LEVELS"] == "all":
        levels = set(LEVELS.values())
    else:
        levels = set()
        for word in filter(None, re.split(r"[,\s]+", values["LEVELS"])):
            if not word.isdigit() or int(word) not in LEVELS.values():
                return None, f"LEVELS names {word!r}, which is not a level from 1 to 8"
            levels.add(int(word))
        if not levels:
            return None, "LEVELS= names no level"
    skipped = set()
    if values["SKIP_VICTORIES"] not in ("none", ""):
        for word in filter(None, re.split(r"[,\s]+", values["SKIP_VICTORIES"])):
            if word not in VICTORY_WORDS:
                return None, f"SKIP_VICTORIES names {word!r}, which is not a victory"
            skipped.add(VICTORY_WORDS[word])
    area = values.get("AREA", "row")
    if area not in AREAS:
        return None, f"AREA is {area!r}, not one of {', '.join(AREAS)}"
    return Rule(levels, skipped, area), None


# ------------------------------------------------------------ reading a game

def base_of(tag: str) -> str:
    """The game a reload belongs to: `<tag>-contN` continues `<tag>`."""
    return re.sub(r"-cont\d+$", "", tag)


def _events_of_kind(path: Path, kind: str, *, head: int = 0, tail: int = 0):
    """The `kind` events in the first `head` or last `tail` bytes of a journal.

    A finished game's journal is tens of megabytes of state frames. The seat
    record is among its first lines and the result among its last, so neither
    needs the middle read every few seconds.
    """
    needle = f'"{kind}"'.encode()
    try:
        with path.open("rb") as journal:
            if tail:
                size = journal.seek(0, os.SEEK_END)
                journal.seek(max(0, size - tail))
                data = journal.read()
            else:
                data = journal.read(head)
    except OSError:
        return []
    found = []
    for line in data.split(b"\n"):
        if needle not in line:
            continue
        try:
            event = json.loads(line)
        except ValueError:
            continue  # the cut edge of the window, or a line still being written
        if isinstance(event, dict) and event.get("kind") == kind:
            found.append(event)
    return found


def seat_of(run: Path):
    """The seat a run loaded into: its civilization, leader and difficulty."""
    seats = _events_of_kind(run / "events.jsonl", "seat", head=4 * 1024 ** 2)
    return seats[0] if seats else None


def result_of(run: Path):
    """How a run ended, or None while it has not said."""
    journal = run / "events.jsonl"
    results = _events_of_kind(journal, "victory", tail=16 * 1024 ** 2)
    if not results:
        try:
            whole = journal.stat().st_size
        except OSError:
            return None
        results = _events_of_kind(journal, "victory", head=whole)
    return results[-1] if results else None


def runs_of(control: Path, base: str):
    """A game's runs, first to last: `<base>`, then each `<base>-contN`."""
    def order(run):
        cont = re.search(r"-cont(\d+)$", run.name)
        return int(cont.group(1)) if cont else 0
    try:
        runs = [run for run in control.iterdir() if run.is_dir() and base_of(run.name) == base]
    except OSError:
        return []
    return sorted(runs, key=order)


def pid_alive(pid) -> bool:
    try:
        os.kill(int(pid), 0)
    except (OSError, TypeError, ValueError):
        return False
    return True


def live_game(lock: Path = GAME_LOCK):
    """The tag of the game being played now, or None."""
    try:
        holder = json.loads((lock / "holder.json").read_text())
    except (OSError, ValueError):
        return None
    tag = holder.get("tag") if isinstance(holder, dict) else None
    if not isinstance(tag, str) or not tag or not pid_alive(holder.get("pid")):
        return None
    return tag


# ------------------------------------------------------------ what to record

def recording_area(area: str):
    """`(x, y, width, height)` in points for `screencapture -R`, or None for the display.

    The game's window is not full screen on a verification host, and what else
    is on the display (a terminal, a session) is nobody's film.
    """
    if area == "screen":
        return None
    try:
        from civ6_control import macos_window, popup_clear
        game = macos_window.game_window(popup_clear.GAME_PROCESS)
        desktop = macos_window.desktop_size()
    except Exception as error:  # noqa: BLE001  (no window to read is not a reason to lose the game)
        log(f"could not read where the game is ({error}); recording the whole display")
        return None
    if not game or game[2] <= 0 or game[3] <= 0:
        log("the game has no window to measure; recording the whole display")
        return None
    left, top, width, height = (int(round(value)) for value in game)
    if area == "game" or not desktop:
        return left, top, width, height
    return 0, top, int(desktop[0]), height


#: Ends a recorder nobody is left to end: its keeper was killed outright, or it
#: has filmed for the limit. Interrupted, the recorder still writes its film, and
#: the next keeper settles it like any other. Without this a recorder that
#: outlived its keeper would film at 18 GB an hour until the disk was full.
GUARD = """
keeper=$1; recorder=$2; limit=$3; nap=$4; waited=0
while kill -0 "$keeper" 2>/dev/null && kill -0 "$recorder" 2>/dev/null && [ "$waited" -lt "$limit" ]; do
  sleep "$nap"; waited=$((waited + nap))
done
kill -INT "$recorder" 2>/dev/null
"""
GUARD_NAP_S = 5


def start_recorder(path: Path, area, keeper=None):
    """Film `area` to `path` until interrupted, watched by a guard for `keeper`.

    ⚠ NOT `-V <seconds>`, which looks like the limit this wants. Measured on
    2026-12-11: given `-V`, `screencapture -v` ignores the interrupt, so the
    only way to stop it early is to terminate it, and a terminated recorder
    leaves no film. The first game this keeper recorded was a Science win, and
    that is how its film was lost.
    """
    command = [SCREENCAPTURE, "-v", "-x"]
    if area:
        command += ["-R", ",".join(str(value) for value in area)]
    child = subprocess.Popen(command + [str(path)], stdin=subprocess.DEVNULL,
                             stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        child.guard = subprocess.Popen(
            ["/bin/sh", "-c", GUARD, "win-clips-guard", str(keeper or os.getpid()), str(child.pid),
             str(int(MAX_RECORDING_S)), str(GUARD_NAP_S)],
            stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
            start_new_session=True)
    except OSError:
        child.guard = None
    return child


def stop_recorder(child, wait: float = STOP_WAIT_S) -> bool:
    """Interrupt the recorder as Control-C would. True when it finished its film.

    Measured 2026-12-11: `screencapture -v` films through a system service and
    the film appears at the path given only when the recorder is interrupted
    (exit 0, a playable film, at once even after 75 seconds of a 3456-pixel
    row). Terminated instead, it exits 143 and leaves nothing.
    """
    finished = False
    for signum, patience in ((signal.SIGINT, wait), (signal.SIGTERM, 10.0), (signal.SIGKILL, 10.0)):
        if child.poll() is None:
            try:
                child.send_signal(signum)
            except OSError:
                pass
        try:
            child.wait(timeout=patience)
        except subprocess.TimeoutExpired:
            continue
        finished = signum == signal.SIGINT
        break
    guard = getattr(child, "guard", None)
    if guard is not None and guard.poll() is None:
        guard.terminate()
        try:
            guard.wait(timeout=10)
        except subprocess.TimeoutExpired:
            guard.kill()
    return finished


# ------------------------------------------------------------------- naming

def civ_name(civ) -> str:
    words = str(civ or "").replace("CIVILIZATION_", "").split("_")
    return " ".join(word.capitalize() for word in words if word) or "Unknown"


def clip_label(seat: dict, result: dict, when: float) -> str:
    lane = victory_state.LANES.get(result.get("victory_type"), "")
    level = LEVELS.get(seat.get("difficulty"), "?")
    day = datetime.fromtimestamp(when).strftime("%Y-%m-%d")
    return f"lv {level} {civ_name(seat.get('civ'))} {lane.capitalize() or 'Win'} {day}"


def free_label(folder: Path, label: str) -> str:
    """`label`, or `label (2)`, ...: the first under which nothing is on the Desktop yet."""
    for n in range(1, 1000):
        candidate = label if n == 1 else f"{label} ({n})"
        try:
            taken = any(entry.name == candidate + ".txt" or entry.name.startswith(candidate + ".mov")
                        or entry.name.startswith(candidate + " part ") for entry in folder.iterdir())
        except OSError:
            taken = False
        if not taken:
            return candidate
    raise RuntimeError(f"no free name for {label} in {folder}")


# ------------------------------------------------------------------ the keeper

class Keeper:
    """One recording at a time, and every staged game settled from its own journal."""

    def __init__(self, *, rule_path=RULE, off_switch=OFF_SWITCH, runs=RUNS, desktop=DESKTOP,
                 game_lock=GAME_LOCK, installed_keeper=INSTALLED_KEEPER, record=start_recorder,
                 stop=stop_recorder, area=recording_area, clock=time.time,
                 free_bytes=lambda path: shutil.disk_usage(path).free, say=log):
        self.rule_path, self.off_switch = Path(rule_path), Path(off_switch)
        self.control = Path(runs) / "control"
        self.work = Path(runs) / "win-clips"
        self.staging = self.work / "staging"
        self.journal = self.work / "win-clips.jsonl"
        self.desktop, self.game_lock = Path(desktop), Path(game_lock)
        self.installed_keeper = Path(installed_keeper)
        self.record, self.stop, self.area = record, stop, area
        self.clock, self.free_bytes, self.say = clock, free_bytes, say
        self.recording = None        # {"tag", "base", "child", "path", "started"}
        self.passed = set()          # tags this keeper has decided not to record (again)
        self.said = {}               # the standing condition last logged on each subject

    # -- the rule, re-read every poll: the operator changes it without a restart

    def rule(self):
        if self.installed_keeper.exists():
            self._once("rule", f"the installed clip recorder ({self.installed_keeper.parent}) records this host; standing by")
            return None
        if self.off_switch.exists():
            self._once("rule", f"{self.off_switch} is set; recording nothing")
            return None
        try:
            text = self.rule_path.read_text(encoding="utf-8")
        except FileNotFoundError:
            self._once("rule", f"no rule at {self.rule_path}; recording nothing")
            return None
        except OSError as error:
            self._once("rule", f"cannot read {self.rule_path} ({error}); recording nothing")
            return None
        rule, why = parse_rule(text)
        if rule is None:
            self._once("rule", f"{self.rule_path} cannot be followed, so nothing is recorded: {why}")
            return None
        self._once("rule", f"keeping {rule.describe()} on {self.desktop} (recording: {rule.area})")
        return rule

    def _once(self, subject: str, message: str) -> None:
        """A standing condition is logged when it changes, not every three seconds."""
        if self.said.get(subject) != message:
            self.said[subject] = message
            self.say(message)

    # -- one pass

    def poll(self) -> None:
        rule = self.rule()
        tag = live_game(self.game_lock)
        if self.recording:
            self._watch_recording(rule, tag)
        if rule and tag and not self.recording and tag not in self.passed:
            self._consider(rule, tag)
        self._settle(rule, tag)

    def _watch_recording(self, rule, tag) -> None:
        now, recording = self.clock(), self.recording
        if recording["child"].poll() is not None:
            # Refused, or at its own limit. Starting it again every poll would
            # be a recorder failing every three seconds for a whole game.
            why = f"the recorder stopped by itself (exit {recording['child'].returncode})"
            self.passed.add(recording["tag"])
        elif rule is None:
            why = "recording was turned off"
        elif tag != recording["tag"]:
            why = "its harness let go of the game"
        elif now - recording["started"] > MAX_RECORDING_S:
            why = f"it has run {MAX_RECORDING_S / 3600:.0f} hours"
            self.passed.add(recording["tag"])
        elif self.free_bytes(self.staging) < STOP_FREE_BYTES:
            why = "the disk is nearly full"
            self.passed.add(recording["tag"])
        else:
            return
        self._stop(why)

    def _stop(self, why: str) -> None:
        recording, self.recording = self.recording, None
        finished = self.stop(recording["child"])
        try:
            size = recording["path"].stat().st_size
        except OSError:
            size = 0
        how = f"{size / 1024 ** 2:.0f} MB" if size else "NO FILM WAS WRITTEN"
        self.say(f"stopped recording {recording['tag']}: {why} "
                 f"({how}{'' if finished else ', the recorder had to be ended'})")
        (self.staging / "recorder.pid").unlink(missing_ok=True)

    def _consider(self, rule, tag) -> None:
        run = self.control / tag
        seat = seat_of(run)
        if seat is None:
            return  # still in setup; the seat record comes when the game loads
        level = LEVELS.get(seat.get("difficulty"))
        if level not in rule.levels:
            self.passed.add(tag)
            self.say(f"{tag} is Lv {level if level else '?'} ({seat.get('difficulty')}); not recorded")
            return
        if result_of(run) is not None:
            self.passed.add(tag)  # this keeper started after the game was decided
            return
        folder = self.staging / base_of(tag)
        folder.mkdir(parents=True, exist_ok=True)
        if self.free_bytes(folder) < START_FREE_BYTES:
            self._once("disk", f"under {START_FREE_BYTES / 1024 ** 3:.0f} GB free; {tag} is not recorded")
            return
        (folder / "seat.json").write_text(json.dumps(seat, sort_keys=True) + "\n")
        taken = len(list(folder.glob("*.mov")))
        path = folder / f"{taken + 1:02d} {tag}.mov"
        area = self.area(rule.area)
        try:
            child = self.record(path, area)
        except OSError as error:
            self.passed.add(tag)
            self.say(f"cannot start the recorder for {tag}: {error}")
            return
        (self.staging / "recorder.pid").write_text(f"{child.pid}\n{path}\n")
        started = self.clock()
        late = started - seat["t"] if isinstance(seat.get("t"), (int, float)) else 0
        self.recording = {"tag": tag, "base": base_of(tag), "child": child, "path": path, "started": started}
        self.say(f"recording {tag} (Lv {level} {civ_name(seat.get('civ'))}"
                 f"{f', {late / 60:.0f} min into the game' if late > 120 else ''}) "
                 f"{'the whole display' if not area else 'area ' + ','.join(map(str, area))} -> {path}")

    # -- what becomes of a recorded game

    def _settle(self, rule, tag) -> None:
        try:
            folders = sorted(folder for folder in self.staging.iterdir() if folder.is_dir())
        except OSError:
            return
        for folder in folders:
            base = folder.name
            if (tag and base_of(tag) == base) or (self.recording and self.recording["base"] == base):
                continue  # still being played, or about to be played on
            clips = sorted(folder.glob("*.mov"))
            runs = runs_of(self.control, base)
            result = result_of(runs[-1]) if runs else None
            try:
                seat = json.loads((folder / "seat.json").read_text())
            except (OSError, ValueError):
                seat = None
            if result is None:
                try:
                    newest = max(entry.stat().st_mtime for entry in [folder, *clips])
                except OSError:
                    continue
                if self.clock() - newest < CONTINUATION_GRACE_S:
                    continue  # a reload may yet continue it
                self._discard(folder, base, "it ended with no result")
            elif not victory_state.local_victory(result):
                self._discard(folder, base, "it was not won")
            elif not clips or seat is None:
                # Said apart from the rest: this is the one ending in which a
                # win an operator may have wanted is gone.
                self._discard(folder, base, "it was WON, and there is no film of it")
            elif rule is None:
                self._discard(folder, base, "recording is off")
            else:
                level = LEVELS.get(seat.get("difficulty"))
                lane = victory_state.LANES[result["victory_type"]]
                if rule.keeps(level, lane):
                    self._save(folder, base, clips, seat, result, runs)
                else:
                    self._discard(folder, base, f"a Lv {level} {lane.capitalize()} win is not one to keep")

    def _discard(self, folder: Path, base: str, why: str) -> None:
        shutil.rmtree(folder, ignore_errors=True)
        self.say(f"discarded the recording of {base}: {why}")
        self._journal({"game": base, "kept": False, "why": why})

    def _save(self, folder, base, clips, seat, result, runs) -> None:
        when = result.get("t") if isinstance(result.get("t"), (int, float)) else self.clock()
        try:
            self.desktop.mkdir(parents=True, exist_ok=True)
            label = free_label(self.desktop, clip_label(seat, result, when))
            saved = []
            for number, clip in enumerate(clips, 1):
                part = "" if len(clips) == 1 else f" part {number} of {len(clips)}"
                target = self.desktop / f"{label}{part}.mov"
                shutil.move(str(clip), str(target))
                saved.append(target)
            (self.desktop / f"{label}.txt").write_text(self._note(label, seat, result, runs, saved))
        except OSError as error:
            # The Desktop refused. The clips that have not moved stay staged
            # and the next poll tries again; nothing is deleted on this path.
            self._once("save " + base, f"cannot save {base} to {self.desktop} ({error}); it stays in {folder}")
            return
        shutil.rmtree(folder, ignore_errors=True)
        self.say(f"SAVED {base}: {', '.join(path.name for path in saved)}")
        self._journal({"game": base, "kept": True, "label": label,
                       "files": [str(path) for path in saved]})

    @staticmethod
    def _note(label, seat, result, runs, saved) -> str:
        lane = victory_state.LANES[result["victory_type"]].capitalize()
        level = LEVELS.get(seat.get("difficulty"), "?")
        lines = [
            label,
            "",
            f"{civ_name(seat.get('civ'))} ({str(seat.get('leader') or '').replace('LEADER_', '').replace('_', ' ').title()}) "
            f"won a {lane} victory on turn {result.get('turn')} at level {level} "
            f"({str(seat.get('difficulty') or '').replace('DIFFICULTY_', '').title()}).",
            f"Score {result.get('score')}. Map {seat.get('map')}, {seat.get('max_turns')} turns at most.",
            f"Won at {result.get('utc')}.",
            "",
            "Game: " + ", ".join(run.name for run in runs),
            "Recording: " + ", ".join(path.name for path in saved),
            "The recording is the screen as the game was played, uncut. It starts when the seat was",
            "loaded (or when the keeper started, if later) and ends after the victory film.",
        ]
        return "\n".join(lines) + "\n"

    def _journal(self, row: dict) -> None:
        row = dict(row, at=datetime.fromtimestamp(self.clock()).astimezone().isoformat(timespec="seconds"))
        try:
            self.work.mkdir(parents=True, exist_ok=True)
            with self.journal.open("a", encoding="utf-8") as out:
                out.write(json.dumps(row, sort_keys=True) + "\n")
        except OSError:
            pass

    # -- starting and stopping

    def end_stale_recorder(self) -> None:
        """End a recorder an earlier keeper left running; its film is settled like any other."""
        try:
            pid, path = (self.staging / "recorder.pid").read_text().splitlines()[:2]
            command = subprocess.run(["ps", "-o", "command=", "-p", pid], capture_output=True,
                                     text=True, timeout=10).stdout
        except (OSError, ValueError, subprocess.SubprocessError):
            return
        if "screencapture" in command and path in command:
            self.say(f"ending the recorder an earlier keeper left running (pid {pid})")
            try:
                os.kill(int(pid), signal.SIGINT)
            except OSError:
                pass
        (self.staging / "recorder.pid").unlink(missing_ok=True)

    def close(self) -> None:
        if self.recording:
            self._stop("the keeper is stopping")


# ------------------------------------------------------------------ commands

def take_lock(lock: Path = LOCK) -> bool:
    lock.mkdir(parents=True, exist_ok=True)
    pid_file = lock / "pid"
    try:
        holder = pid_file.read_text().strip()
    except OSError:
        holder = ""
    if holder and holder != str(os.getpid()) and pid_alive(holder):
        command = subprocess.run(["ps", "-o", "command=", "-p", holder], capture_output=True, text=True).stdout
        if "win_clips" in command:
            return False
    pid_file.write_text(f"{os.getpid()}\n")
    return True


def watch(args) -> int:
    if not take_lock():
        log("another win-clip keeper is running; this one exits")
        return 0
    keeper = Keeper()
    stopping = []
    for signum in (signal.SIGTERM, signal.SIGINT, signal.SIGHUP):
        signal.signal(signum, lambda *_: stopping.append(1))
    log(f"win-clip keeper started (pid {os.getpid()})")
    keeper.end_stale_recorder()
    try:
        while not stopping:
            try:
                keeper.poll()
            except Exception as error:  # noqa: BLE001  (one bad poll must not end the keeping)
                log(f"poll failed: {type(error).__name__}: {error}")
            if args.once:
                break
            time.sleep(POLL_S)
    finally:
        keeper.close()
        try:
            if (LOCK / "pid").read_text().strip() == str(os.getpid()):
                (LOCK / "pid").unlink()
        except OSError:
            pass
        log("win-clip keeper stopped")
    return 0


def status(args) -> int:
    """One line: what is kept, whether anything is doing the keeping, and how many so far."""
    if INSTALLED_KEEPER.exists():
        print(f"the installed clip recorder records this host ({short(INSTALLED_KEEPER.parent)})")
        return 0
    try:
        rule, why = parse_rule(RULE.read_text(encoding="utf-8"))
    except FileNotFoundError:
        print(f"off — no wins are recorded; ask with: printf 'LEVELS=8\\nSKIP_VICTORIES=diplomatic\\n' > {short(RULE)}")
        return 0
    except OSError as error:
        print(f"off — cannot read {short(RULE)} ({error})")
        return 0
    if rule is None:
        print(f"off — {short(RULE)} cannot be followed: {why}")
        return 0
    if OFF_SWITCH.exists():
        print(f"off — {short(OFF_SWITCH)} is set ({rule.describe()} asked for)")
        return 0
    try:
        holder = (LOCK / "pid").read_text().strip()
    except OSError:
        holder = ""
    saved = 0
    try:
        with (RUNS / "win-clips" / "win-clips.jsonl").open(encoding="utf-8") as rows:
            saved = sum(1 for row in rows if '"kept": true' in row)
    except OSError:
        pass
    if not pid_alive(holder):
        print(f"NOT RUNNING — {rule.describe()} asked for, but no keeper is recording; "
              f"the ladder's Terminal starts one (civvis-games on)")
        return 0
    try:
        doing = "recording " + Path((RUNS / "win-clips" / "staging" / "recorder.pid")
                                    .read_text().splitlines()[1]).stem.split(" ", 1)[-1]
    except (OSError, IndexError):
        doing = "waiting for a game to record"
    print(f"{rule.describe()} -> {short(DESKTOP)} ({doing}; {saved} saved)")
    return 0


def main(argv=None) -> int:
    cli = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    commands = cli.add_subparsers(dest="command", required=True)
    watching = commands.add_parser("watch", help="record and keep, until stopped")
    watching.add_argument("--once", action="store_true", help="one poll, for a check by hand")
    watching.set_defaults(run=watch)
    commands.add_parser("status", help="one line for civvis-games status").set_defaults(run=status)
    args = cli.parse_args(argv)
    return args.run(args)


if __name__ == "__main__":
    sys.exit(main())
