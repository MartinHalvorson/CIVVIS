#!/usr/bin/env python3
"""Record the Civilization VI games a host is asked to keep, and keep the wins.

Operator, 2026-12-11: "make sure to save lv 8 non-diplo wins to desktop".
Operator, 2026-12-12: "are you saving youtube quality win videos to desktop?"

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

 1. The live game is the holder of the Civ VI game lock. A game at a level
    the rule names is recorded until the harness lets go of it. That is after
    the victory film, which the harness holds for. The film lands in
    ~/civvis-civ6-runs/win-clips/staging/<game>/ when the recorder is stopped.
    Turn 1 begins with the game's `seat` record, so a recording that waited
    for that record would begin on turn 2. It begins when the game's journal
    does, two to three seconds earlier, on the level the harness was asked to
    play (`--difficulty` on its command line), and the seat record confirms
    it. A game whose level cannot be read that way is recorded from its seat
    record.
 2. A game that is over is settled from its own `victory` event. A win by a
    victory the rule keeps is KEPT. Anything else is deleted: a loss, a
    skipped victory, a game that ended with no result.
 3. A reload continues a game under `<tag>-contN`. Its recordings are kept
    together under the first tag, and a game with no result waits
    CONTINUATION_GRACE for a reload before it is given up.
 4. A kept win is made into a YouTube master by `win_clip_master.py`, one win
    at a time and beside whatever game is being played: 3840x2160, 60 fps,
    HEVC, the two pictures without their windows' title bar and tabs, a title
    band, the turn-by-turn scoreboard, and every turn in real time. It is
    saved as `~/Desktop/lv 8 Spain Science 2026-12-12.mp4` with a `.txt`
    holding a YouTube title and description. The recording it was made from
    stays under ~/civvis-civ6-runs/win-clips/mastered/ until KEEP_MASTERED
    newer wins have been mastered.

The screen recording is what the film is made of, and it is not what is saved:
it shows the Civ VI window's title bar and the browser's tabs and address bar,
it is not 16:9, and it runs on past the game. Only when a master cannot be
made, MASTER_ATTEMPTS times, is the recording itself saved to the Desktop, as
`.mov`, with a note saying why: a win is never lost to a renderer.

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
#: While a game that is to be recorded is loading: the journal's first line
#: comes two to three seconds before turn 1, and the recorder must be running
#: by then.
FAST_POLL_S = 0.25
#: A recording begun before the seat record is dropped if no seat comes.
SEAT_WAIT_S = 300.0
#: The harness puts the game's window in the operator's frame when the seat
#: loads. Where the window is, is asked this long after.
SETTLE_S = 3.0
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

#: The step that makes the master of one kept win, and how often it is tried
#: before the recording itself is saved instead.
MASTER = Path(__file__).resolve().parent / "win_clip_master.py"
MASTER_ATTEMPTS = 2
#: A master is made at about the speed the game was played. One that has run
#: this long is not going to finish.
MASTER_LIMIT_S = 8 * 3600.0
#: Recordings kept after their master is on the Desktop, newest first: enough
#: to make a master again if one is found wrong, and about 5 GB each.
KEEP_MASTERED = 6
#: A macOS window's title bar, in points. The game's window has one and the
#: game's picture starts under it.
TITLE_BAR_PT = 28
#: The mirror's window can come up after the game has loaded. Until the two
#: pictures are found they are looked for again this often, this many times.
MEASURE_EVERY_S = 60.0
MEASURE_TRIES = 10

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


def asked_difficulty(lock: Path = GAME_LOCK):
    """The difficulty the harness holding the game lock was asked to play, or None.

    It is on the harness's command line (`civ6_play.py --difficulty
    DIFFICULTY_DEITY`) from the moment it takes the lock, a minute before the
    game says so itself.
    """
    try:
        holder = json.loads((lock / "holder.json").read_text())
        command = subprocess.run(["ps", "-o", "command=", "-p", str(int(holder["pid"]))],
                                 capture_output=True, text=True, timeout=10).stdout
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
        return None
    asked = re.search(r"--difficulty[= ](DIFFICULTY_[A-Z_]+)", command)
    return asked.group(1) if asked else None


def work_of(runs) -> Path:
    """Where films are staged, mastered and journalled."""
    return Path(os.environ.get("CIVVIS_WIN_CLIPS_WORK") or Path(runs) / "win-clips")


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


#: Chrome's page areas, without asking it for the page: the browser's own view
#: tree holds one scroll area per window, the size of what the page draws in.
#: Elements under 100 points are not walked, so this is a dozen questions.
_PAGE_JXA = """
function run() {
  const out = [];
  function walk(element, depth) {
    let children = [];
    try { children = element.uiElements(); } catch (error) { return; }
    for (const child of children) {
      let role = "", at = null, size = null;
      try { role = child.role(); at = child.position(); size = child.size(); } catch (error) { continue; }
      if (!at || !size || size[0] < 100 || size[1] < 100) continue;
      if (role === "AXScrollArea") { out.push([at[0], at[1], size[0], size[1]].join(" ")); continue; }
      if (role !== "AXWebArea" && depth < 10) walk(child, depth + 1);
    }
  }
  let windows = [];
  try { windows = Application("System Events").processes.byName("Google Chrome").windows(); } catch (error) { return ""; }
  for (const each of windows) walk(each, 1);
  return out.join("\\n");
}
"""


def browser_pages():
    """`(x, y, width, height)` in points of what each Chrome window shows of its page."""
    out = subprocess.run(["/usr/bin/osascript", "-l", "JavaScript", "-e", _PAGE_JXA],
                         capture_output=True, text=True, timeout=30).stdout
    pages = []
    for line in out.splitlines():
        try:
            x, y, width, height = (int(round(float(value))) for value in line.split())
        except ValueError:
            continue
        pages.append((x, y, width, height))
    return pages


def _inside(inner, outer) -> bool:
    return (inner[0] >= outer[0] - 1 and inner[1] >= outer[1] - 1
            and inner[0] + inner[2] <= outer[0] + outer[2] + 1
            and inner[1] + inner[3] <= outer[1] + outer[3] + 1)


def _apart(a, b) -> bool:
    return a[0] + a[2] <= b[0] + 1 or b[0] + b[2] <= a[0] + 1


def choose_pictures(area, game, pages):
    """The game's picture and the mirror's page inside `area`, or None.

    The game's picture is its window without the title bar. The mirror's is the
    largest browser page that is wholly inside the area and beside the game.
    """
    if not area or not game:
        return None
    picture = (game[0], game[1] + TITLE_BAR_PT, game[2], game[3] - TITLE_BAR_PT)
    if picture[2] <= 0 or picture[3] <= 0 or not _inside(picture, area):
        return None
    beside = [page for page in pages if _inside(page, area) and _apart(page, picture)]
    if not beside:
        return None
    return [list(picture), list(max(beside, key=lambda page: page[2] * page[3]))]


def picture_rects(area):
    """Where the two pictures are in the recorded `area`: `[game, mirror]` in points, or None.

    The recording is of the screen, so it holds the game window's title bar and
    the browser's tabs and address bar. The master shows only these two
    rectangles. With no measurement the master shows the whole recording.
    """
    if not area:
        return None
    try:
        from civ6_control import macos_window, popup_clear
        game = macos_window.game_window(popup_clear.GAME_PROCESS)
        game = tuple(int(round(value)) for value in game) if game else None
        pictures = choose_pictures(area, game, browser_pages())
    except Exception as error:  # noqa: BLE001  (a film with its window edges is better than none)
        log(f"could not measure the pictures ({error}); the master will show the whole recording")
        return None
    if pictures is None:
        log("the game's picture and the mirror's page were not both found beside each other; "
            "the master will show the whole recording")
    return pictures


def start_master(folder: Path):
    """Make the master of the kept win in `folder`, as a process of its own.

    Its own session: stopping the keeper must not stop a master that is an hour
    into its work. The next keeper finds it by `master.pid` and waits for it.
    """
    with (folder / "master.log").open("ab") as out:
        return subprocess.Popen([sys.executable, str(MASTER), str(folder)], stdin=subprocess.DEVNULL,
                                stdout=out, stderr=subprocess.STDOUT, start_new_session=True)


class _Adopted:
    """A master step an earlier keeper started: it can be waited for, not asked how it ended."""

    def __init__(self, pid):
        self.pid, self.returncode = int(pid), None

    def poll(self):
        if self.returncode is None and not master_runs(self.pid):
            self.returncode = 0
        return self.returncode

    def terminate(self):
        try:
            os.kill(self.pid, signal.SIGTERM)
        except OSError:
            pass

    kill = terminate


def master_runs(pid) -> bool:
    if not pid_alive(pid):
        return False
    try:
        command = subprocess.run(["ps", "-o", "command=", "-p", str(pid)], capture_output=True,
                                 text=True, timeout=10).stdout
    except (OSError, subprocess.SubprocessError):
        return False
    return "win_clip_master" in command


def read_json(path: Path):
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return None


def write_json(path: Path, value) -> None:
    partial = path.with_name(path.name + f".{os.getpid()}.part")
    partial.write_text(json.dumps(value, indent=1, sort_keys=True) + "\n", encoding="utf-8")
    os.replace(partial, path)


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
            taken = any(entry.name in (candidate + ".txt", candidate + ".mp4", candidate + ".mov")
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
                 stop=stop_recorder, area=recording_area, pictures=picture_rects, master=start_master,
                 asked=asked_difficulty, work=None, clock=time.time,
                 free_bytes=lambda path: shutil.disk_usage(path).free, say=log):
        self.rule_path, self.off_switch = Path(rule_path), Path(off_switch)
        self.control = Path(runs) / "control"
        self.work = Path(work) if work else work_of(runs)
        self.staging = self.work / "staging"
        self.mastered = self.work / "mastered"
        self.journal = self.work / "win-clips.jsonl"
        self.desktop, self.game_lock = Path(desktop), Path(game_lock)
        self.installed_keeper = Path(installed_keeper)
        self.record, self.stop, self.area, self.pictures, self.master = record, stop, area, pictures, master
        self.asked, self.clock, self.free_bytes, self.say = asked, clock, free_bytes, say
        self.recording = None        # {"tag", "base", "child", "path", "started", "seat", ...}
        self.asked_for = (None, None)  # the live game, and the level its harness was asked to play
        self.unseated = set()        # tags recorded before their seat record, for which none came
        self.close_watch = False     # a game to record is loading: poll fast
        self.mastering = None        # {"base", "child", "started"}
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
        self.close_watch = False
        if self.recording:
            self._watch_recording(rule, tag)
        if rule and tag and not self.recording and tag not in self.passed:
            self._consider(rule, tag)
        self._settle(rule, tag)
        self._master()

    def nap(self) -> float:
        """How long to wait before the next poll."""
        return FAST_POLL_S if self.close_watch else POLL_S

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
        elif recording["seat"] is None:
            self._await_seat(rule, recording, now)
            return
        else:
            self._measure(recording, now)
            return
        if recording["seat"] is None:
            self._drop(f"{why} before its seat was loaded")
        else:
            self._stop(why)

    def _await_seat(self, rule, recording, now) -> None:
        """A recording begun on what the harness was asked to play, until the game says what it is."""
        tag = recording["tag"]
        seat = seat_of(self.control / tag)
        if seat is None:
            if now - recording["started"] > SEAT_WAIT_S:
                self.unseated.add(tag)
                self._drop(f"no seat was loaded in {SEAT_WAIT_S / 60:.0f} minutes")
            return
        level = LEVELS.get(seat.get("difficulty"))
        if level not in rule.levels:
            self.passed.add(tag)
            self._drop(f"it is Lv {level if level else '?'} ({seat.get('difficulty')}), "
                       "not the level its harness was asked to play")
            return
        (recording["path"].parent / "seat.json").write_text(json.dumps(seat, sort_keys=True) + "\n")
        recording["seat"], recording["check_at"] = seat, now + SETTLE_S
        self.say(f"{tag} is Lv {level} {civ_name(seat.get('civ'))}; it is recorded from before its first turn")

    def _measure(self, recording, now) -> None:
        """Where the pictures are in the recording, once the game's window is where it will stay."""
        if not recording["checked"]:
            if now < recording["check_at"]:
                return
            recording["checked"] = True
            if self.area(recording["kind"]) != recording["area"]:
                # Rare, and it costs the first turns: what was recorded so far is of another rectangle.
                self._drop("the game's window was moved when its seat loaded; it is recorded again from here")
                return
        if (recording["pictures"] or not recording["area"] or recording["tries"] >= MEASURE_TRIES
                or now - recording["measured"] < MEASURE_EVERY_S):
            return
        recording["measured"], recording["tries"] = now, recording["tries"] + 1
        pictures = self.pictures(recording["area"])
        if pictures:
            recording["pictures"] = pictures
            side = recording["path"].with_suffix(".json")
            write_json(side, dict(read_json(side) or {}, pictures=pictures))
            if recording["tries"] > 1:
                self.say(f"found the two pictures of {recording['tag']}: {pictures}")

    def _stop(self, why: str) -> None:
        recording, self.recording = self.recording, None
        finished = self.stop(recording["child"])
        try:
            size = recording["path"].stat().st_size
        except OSError:
            size = 0
        if size:
            # When it was filmed is how the master finds each turn in it.
            side = recording["path"].with_suffix(".json")
            write_json(side, dict(read_json(side) or {}, stopped=self.clock()))
        how = f"{size / 1024 ** 2:.0f} MB" if size else "NO FILM WAS WRITTEN"
        self.say(f"stopped recording {recording['tag']}: {why} "
                 f"({how}{'' if finished else ', the recorder had to be ended'})")
        (self.staging / "recorder.pid").unlink(missing_ok=True)

    def _drop(self, why: str) -> None:
        """End a recording that is not of a game to record, and delete it."""
        recording, self.recording = self.recording, None
        self.stop(recording["child"])
        (self.staging / "recorder.pid").unlink(missing_ok=True)
        folder = recording["path"].parent
        try:
            recording["path"].unlink(missing_ok=True)
            recording["path"].with_suffix(".json").unlink(missing_ok=True)
            if not any(folder.glob("*.mov")) and not (folder / "job.json").exists():
                shutil.rmtree(folder, ignore_errors=True)
        except OSError:
            pass
        self.say(f"dropped the recording of {recording['tag']}: {why}")

    def _asked_level(self, tag):
        """The level the live game's harness was asked to play. Asked once a game."""
        if self.asked_for[0] != tag:
            self.asked_for = (tag, LEVELS.get(self.asked(self.game_lock)))
        return self.asked_for[1]

    def _consider(self, rule, tag) -> None:
        run = self.control / tag
        seat = seat_of(run)
        if seat is None:
            # Turn 1 begins with the seat record, so a recorder started on it
            # films from turn 2 (measured 2026-12-12: the first `turn` event
            # is 0.3 s after the seat, the second 2.3 to 3.0 s). The journal's
            # first line is written 2.3 to 2.9 s before the seat, when the
            # game has loaded. What the harness was asked to play is enough to
            # start on then; the seat record confirms it.
            level = self._asked_level(tag)
            if level not in rule.levels or tag in self.unseated:
                return  # the seat record will say
            self.close_watch = True
            try:
                if (run / "events.jsonl").stat().st_size == 0:
                    return
            except OSError:
                return  # still in setup
        else:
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
        if seat is not None:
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
        self.close_watch = False
        # Measured once the recorder runs: the first turn is not kept waiting
        # for it. Before the seat the window may yet be moved, so then later.
        pictures = self.pictures(area) if seat is not None else None
        write_json(path.with_suffix(".json"), {"tag": tag, "started": started, "pictures": pictures,
                                               "area": list(area) if area else None})
        self.recording = {"tag": tag, "base": base_of(tag), "child": child, "path": path, "started": started,
                          "seat": seat, "kind": rule.area, "area": area, "pictures": pictures,
                          "checked": seat is not None, "check_at": None,
                          "measured": self.clock() if seat is not None else float("-inf"),
                          "tries": 1 if seat is not None else 0}
        where = "the whole display" if not area else "area " + ",".join(map(str, area))
        if seat is None:
            self.say(f"recording {tag} (asked for at Lv {level}; its seat is not loaded yet) {where} -> {path}")
            return
        late = started - seat["t"] if isinstance(seat.get("t"), (int, float)) else 0
        self.say(f"recording {tag} (Lv {level} {civ_name(seat.get('civ'))}"
                 f"{f', {late / 60:.0f} min into the game' if late > 120 else ''}) {where} -> {path}")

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
            if (folder / "job.json").exists():
                continue  # kept: `_master` has it from here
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
                    self._keep(folder, base, seat, result, runs)
                else:
                    self._discard(folder, base, f"a Lv {level} {lane.capitalize()} win is not one to keep")

    def _discard(self, folder: Path, base: str, why: str) -> None:
        shutil.rmtree(folder, ignore_errors=True)
        self.say(f"discarded the recording of {base}: {why}")
        self._journal({"game": base, "kept": False, "why": why})

    def _keep(self, folder, base, seat, result, runs) -> None:
        when = result.get("t") if isinstance(result.get("t"), (int, float)) else self.clock()
        level = LEVELS.get(seat.get("difficulty"))
        lane = victory_state.LANES[result["victory_type"]].capitalize()
        write_json(folder / "job.json", {
            "base": base, "label": clip_label(seat, result, when), "seat": seat, "result": result,
            "runs": [run.name for run in runs], "control": str(self.control), "attempts": 0})
        self.say(f"KEPT {base}: a Lv {level} {lane} win on turn {result.get('turn')}; its master is next")

    # -- a kept win becomes a master, and the master goes to the Desktop

    def _kept(self):
        try:
            return sorted(folder for folder in self.staging.iterdir() if (folder / "job.json").exists())
        except OSError:
            return []

    def _master(self) -> None:
        # A second pass only when a master was done the moment it was started.
        for _ in range(MASTER_ATTEMPTS + 1):
            self._reap_master()
            started = [folder for folder in self._kept() if self._advance(folder)]
            if not (started and self.mastering and self.mastering["child"].poll() is not None):
                return

    def _reap_master(self) -> None:
        job = self.mastering
        if not job:
            return
        code = job["child"].poll()
        if code is None:
            if self.clock() - job["started"] <= MASTER_LIMIT_S:
                return
            for end in (job["child"].terminate, job["child"].kill):
                try:
                    end()
                except OSError:
                    pass
            code = f"ended by the keeper after {MASTER_LIMIT_S / 3600:.0f} hours"
        self.mastering = None
        folder = self.staging / job["base"]
        receipt = read_json(folder / "receipt.json")
        if isinstance(receipt, dict) and receipt.get("ok") is True:
            self.say(f"mastered {job['base']}: {receipt.get('summary')}")
            return
        if not isinstance(receipt, dict):
            receipt = {"ok": False, "why": f"the master step stopped with no receipt ({code}); see {folder / 'master.log'}"}
            try:
                write_json(folder / "receipt.json", receipt)
            except OSError:
                pass
        self.say(f"the master of {job['base']} was NOT made: {receipt.get('why')}")

    def _advance(self, folder: Path) -> bool:
        """One step for one kept win. True when its master step was started."""
        base = folder.name
        if self.mastering and self.mastering["base"] == base:
            return False
        job = read_json(folder / "job.json")
        if not isinstance(job, dict):
            return False
        receipt = read_json(folder / "receipt.json")
        if isinstance(receipt, dict) and receipt.get("ok") is True:
            self._save_master(folder, job, receipt)
            return False
        attempts = job.get("attempts") if isinstance(job.get("attempts"), int) else 0
        if not self.mastering and receipt is None and attempts:
            holder = read_json(folder / "master.pid")
            holder = holder.get("pid") if isinstance(holder, dict) else None
            if master_runs(holder):  # an earlier keeper's, still at work
                self.mastering = {"base": base, "child": _Adopted(holder), "started": self.clock()}
                self.say(f"waiting for the master of {base} an earlier keeper started (pid {holder})")
                return False
        if attempts >= MASTER_ATTEMPTS:
            why = (receipt or {}).get("why") or f"the master step did not finish; see {folder / 'master.log'}"
            self._save_recording(folder, job, why)
            return False
        if self.mastering:
            return False  # one master at a time
        try:
            (folder / "receipt.json").unlink(missing_ok=True)
            write_json(folder / "job.json", dict(job, attempts=attempts + 1))
            child = self.master(folder)
        except OSError as error:
            self._once("master " + base, f"cannot start the master of {base}: {error}")
            return False
        self.mastering = {"base": base, "child": child, "started": self.clock()}
        self.say(f"making the master of {base} (attempt {attempts + 1} of {MASTER_ATTEMPTS}) -> {folder / 'master.log'}")
        return True

    def _save_master(self, folder: Path, job: dict, receipt: dict) -> None:
        base, master = folder.name, folder / "master.mp4"
        try:
            self.desktop.mkdir(parents=True, exist_ok=True)
            label = job.get("saved_as")
            if not label:
                label = free_label(self.desktop, job["label"])
                # Chosen once: a save the Desktop interrupts is finished under the same name.
                write_json(folder / "job.json", dict(job, saved_as=label))
            target = self.desktop / f"{label}.mp4"
            if master.exists():
                shutil.move(str(master), str(target))
            elif not target.exists():
                # The receipt says there is a master and there is none: make it again.
                (folder / "receipt.json").unlink(missing_ok=True)
                self.say(f"the master of {base} is gone from {folder}; it is made again")
                return
            try:
                note = (folder / "note.txt").read_text(encoding="utf-8")
            except OSError:
                note = ""
            (self.desktop / f"{label}.txt").write_text(note or f"{label}\n", encoding="utf-8")
        except OSError as error:
            # The Desktop refused. The master stays where it is and the next
            # poll tries again; nothing is made twice and nothing is deleted.
            self._once("save " + base, f"cannot save {base} to {self.desktop} ({error}); it stays in {folder}")
            return
        self._archive(folder)
        self.say(f"SAVED {base}: {target.name} ({receipt.get('summary')})")
        self._journal({"game": base, "kept": True, "master": True, "label": label, "files": [str(target)]})

    def _archive(self, folder: Path) -> None:
        """Keep the recording a master was made from, until KEEP_MASTERED newer ones are kept."""
        try:
            shutil.rmtree(folder / "work", ignore_errors=True)
            (folder / "master.pid").unlink(missing_ok=True)
            self.mastered.mkdir(parents=True, exist_ok=True)
            shelf = self.mastered / folder.name
            shutil.rmtree(shelf, ignore_errors=True)
            os.utime(folder)
            shutil.move(str(folder), str(shelf))
            shelved = sorted((entry for entry in self.mastered.iterdir() if entry.is_dir()),
                             key=lambda entry: entry.stat().st_mtime, reverse=True)
            for old in shelved[KEEP_MASTERED:]:
                shutil.rmtree(old, ignore_errors=True)
        except OSError as error:
            self.say(f"could not put away the recording of {folder.name} ({error}); it is deleted")
            shutil.rmtree(folder, ignore_errors=True)

    def _save_recording(self, folder: Path, job: dict, why: str) -> None:
        """No master could be made: the win is still saved, as the recording itself."""
        base, clips = folder.name, sorted(folder.glob("*.mov"))
        try:
            self.desktop.mkdir(parents=True, exist_ok=True)
            label = job.get("saved_as")
            if not label:
                label = free_label(self.desktop, job["label"])
                write_json(folder / "job.json", dict(job, saved_as=label))
            saved = sorted(self.desktop.glob(f"{label} part *.mov")) + sorted(self.desktop.glob(f"{label}.mov"))
            total = len(clips) + len(saved)
            for number, clip in enumerate(clips, len(saved) + 1):
                part = "" if total == 1 else f" part {number} of {total}"
                target = self.desktop / f"{label}{part}.mov"
                shutil.move(str(clip), str(target))
                saved.append(target)
            (self.desktop / f"{label}.txt").write_text(self._note(label, job, saved, why), encoding="utf-8")
        except OSError as error:
            self._once("save " + base, f"cannot save {base} to {self.desktop} ({error}); it stays in {folder}")
            return
        shutil.rmtree(folder, ignore_errors=True)
        self.say(f"SAVED {base} AS RECORDED, not as a master ({why}): {', '.join(path.name for path in saved)}")
        self._journal({"game": base, "kept": True, "master": False, "why": why, "label": label,
                       "files": [str(path) for path in saved]})

    @staticmethod
    def _note(label, job, saved, why) -> str:
        seat, result = job["seat"], job["result"]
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
            "Game: " + ", ".join(job["runs"]),
            "Recording: " + ", ".join(path.name for path in saved),
            "",
            "THIS IS NOT A YOUTUBE MASTER. No master could be made:",
            f"  {why}",
            "It is the screen as the game was played, uncut: the windows' title bars and tabs are in",
            "it, it starts when the seat was loaded and it runs on after the victory film.",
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

    def prepare(self, run=subprocess.run) -> None:
        """Build the master's two programs now, so a host that cannot says so before its first win."""
        if self.rule() is None:
            return
        try:
            done = run([sys.executable, str(MASTER), "--build", str(self.work / "bin")],
                       stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=1900)
            said = ((done.stdout or "") + (done.stderr or "")).strip().splitlines()[-1:] or ["nothing was said"]
            built, said = done.returncode == 0, said[0]
        except (OSError, subprocess.SubprocessError) as error:
            built, said = False, str(error)
        if built:
            self.say(f"the master's programs are ready ({said})")
        else:
            self.say(f"THE MASTER'S PROGRAMS CANNOT BE BUILT ({said}): until they can, a kept win is "
                     "saved as it was recorded and not as a master")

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
        # The recorder is ended so that its film is written. A master step is
        # left at its work: the next keeper waits for it by `master.pid`.
        if self.recording and self.recording["seat"] is None:
            self._drop("the keeper is stopping before its seat was loaded")
        elif self.recording:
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
    keeper.prepare()
    try:
        while not stopping:
            try:
                keeper.poll()
            except Exception as error:  # noqa: BLE001  (one bad poll must not end the keeping)
                log(f"poll failed: {type(error).__name__}: {error}")
            if args.once:
                break
            time.sleep(keeper.nap())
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
        with (work_of(RUNS) / "win-clips.jsonl").open(encoding="utf-8") as rows:
            saved = sum(1 for row in rows if '"kept": true' in row)
    except OSError:
        pass
    if not pid_alive(holder):
        print(f"NOT RUNNING — {rule.describe()} asked for, but no keeper is recording; "
              f"the ladder's Terminal starts one (civvis-games on)")
        return 0
    staging = work_of(RUNS) / "staging"
    try:
        doing = "recording " + Path((staging / "recorder.pid").read_text().splitlines()[1]).stem.split(" ", 1)[-1]
    except (OSError, IndexError):
        doing = "waiting for a game to record"
    try:
        kept = sorted(folder.name for folder in staging.iterdir() if (folder / "job.json").exists())
    except OSError:
        kept = []
    if kept:
        doing += f"; making the master of {', '.join(kept)}"
    print(f"{rule.describe()} -> {short(DESKTOP)} as 4K masters ({doing}; {saved} saved)")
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
