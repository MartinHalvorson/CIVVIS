#!/usr/bin/env python3
"""Make the YouTube master of one win the keeper kept.

Operator, 2026-12-12: "are you saving youtube quality win videos to desktop?"
The keeper (`win_clips.py`) was saving the screen recording itself: the Civ VI
window's title bar, the browser's tabs and address bar, 3456x1084 H.264, and
whatever the screen showed after the game was closed. This is the step between
the recording and the Desktop.

    win_clip_master.py <the kept win's folder>
    win_clip_master.py --build <win-clips/bin>     build the two programs now

The folder holds what the keeper staged: the recording (`NN <tag>.mov`, one per
run of a reloaded game), beside each a `.json` saying when it was filmed and
where the two pictures are in it, and `job.json` with the seat and the result.
This writes `master.mp4`, `note.txt` and `receipt.json` there. The keeper moves
the master to the Desktop; this never touches the Desktop.

The master is what `tools/recording/youtube_master.swift` makes for every
CIVVIS film: 3840x2160, 60 fps, HEVC, the title band above the two pictures and
the turn-by-turn scoreboard and call-outs below (`civvis_video_story.py`). What
is particular to a recording of the screen:

 * Only the two pictures are shown (`--panels`): the game's window without its
   title bar, and the page the browser shows without the browser.
 * It begins with the game. The keeper starts its recorder when the game's
   journal starts, two to three seconds before the `seat` record, and turn 1
   begins with that record. For the next second or so the screen still shows
   Civ VI's loading screen and, where the CIVVIS page is, the result of the
   game before. The master opens where the page turns to this game
   (`clip_tool.swift change`), which is during turn 1. If the page is not seen
   to turn, the master opens a second before the seat record.
 * It ends with the game. The harness journals `victory_presentation_complete`
   when the victory film is over; the recording runs on until the harness lets
   go, and by then Civ VI is closed and the screen shows what was behind it.
   A run that was reloaded ends at its last journalled event.
 * The runs of a reloaded game are joined, and what lies between them is cut.
 * Nothing is sped up and no turn is left out. The master is checked for its
   size, frame rate, codec and length before the receipt says it is one.
 * A recording of the whole display or of the game's window alone (the rule's
   `AREA=screen` or `AREA=game`) has no two pictures side by side and is not
   made into a master: the keeper saves it as it was recorded.

The two programs are built from their source with `swiftc` the first time they
are needed, and again when the source changes, into `win-clips/bin/`.
"""
from __future__ import annotations

import hashlib
import json
import os
import shutil
import subprocess
import sys
import traceback
import types
from datetime import datetime
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(HERE.parent))
import victory_state  # noqa: E402
import win_clips as keeper  # noqa: E402  (the names: levels, civilizations, the work folder)

RECORDING = HERE.parent / "recording"
SOURCES = {"civvis-youtube-master": RECORDING / "youtube_master.swift",
           "civvis-clip-tool": RECORDING / "clip_tool.swift"}
SWIFTC = "/usr/bin/swiftc"
TASKPOLICY = "/usr/sbin/taskpolicy"

#: `screencapture -v` shows its first frame this long after it is started
#: (measured 2026-12-12: a recorder interrupted 6.00 s after its start left a
#: 5.83 s film).
FILM_LATENCY_S = 0.2
#: Kept after the event a run ends on, so the master does not end on the frame
#: the event was written in.
TAIL_S = 1.0
#: Kept before the seat record when the CIVVIS page is not seen to turn to the
#: game: the master then opens on the loading screen, not in the first move.
LEAD_S = 1.0
#: The page turns to a new game about a second after its seat record (measured
#: 2026-12-12: 1.1 s). It is looked for this long after the seat, and no
#: longer: ten seconds into a game the page's own map has moved enough to pass
#: for a turn of the page.
SWITCH_SEARCH_S = 10.0
#: The master opens this long after the page turned.
SWITCH_LEAD_S = 0.1
#: A run with less than this of game in it is left out of a joined master.
MIN_PART_S = 2.0
#: The whole recording can be shown only when it is this wide for its height:
#: the renderer fills the 3840 width and leaves the bands above and below for
#: the title and the scoreboard. A row of a display is 3.2; a whole display or
#: one window is 1.5.
WHOLE_FRAME_SHAPE = 2.4
#: What a master is (`civvis_video_goal.validate_master`: "master is not 4K/60 fps").
MASTER_WIDTH, MASTER_HEIGHT, MASTER_FPS = 3840, 2160, 59.0
MASTER_CODECS = ("hvc1", "hev1")
#: The renderer works in 1/60 s and the recorder's frames are not evenly spaced.
LENGTH_SLACK_S = 1.5

LEVEL_NAMES = {1: "Settler", 2: "Chieftain", 3: "Warlord", 4: "Prince", 5: "King",
               6: "Emperor", 7: "Immortal", 8: "Deity"}
LEADER_NAMES = {"LEADER_SIMON_BOLIVAR": "Simón Bolívar"}
VICTORY_PHRASE = {"Domination": "wins by Domination", "Score": "wins on Score"}
MAP_SIZES = {"MAPSIZE_DUEL": "Duel", "MAPSIZE_TINY": "Tiny", "MAPSIZE_SMALL": "Small",
             "MAPSIZE_STANDARD": "Standard", "MAPSIZE_LARGE": "Large", "MAPSIZE_HUGE": "Huge"}


class MasterError(Exception):
    """Why no master could be made. The keeper logs it and, in the end, saves the recording."""


# ----------------------------------------------------------------- the tools

class Tools:
    """The renderer and the clip tool, built from `tools/recording` and kept by their source's hash."""

    def __init__(self, bin_dir: Path, sources=None, swiftc=None):
        self.bin_dir, self.sources, self.swiftc = Path(bin_dir), dict(sources or SOURCES), swiftc or SWIFTC

    def path(self, name: str) -> Path:
        source = self.sources[name]
        try:
            digest = hashlib.sha256(source.read_bytes()).hexdigest()[:12]
        except OSError as error:
            raise MasterError(f"cannot read {source} ({error})") from error
        built = self.bin_dir / f"{name}-{digest}"
        if built.exists():
            return built
        self.bin_dir.mkdir(parents=True, exist_ok=True)
        partial = built.with_name(f"{built.name}.{os.getpid()}.part")
        try:
            result = subprocess.run([self.swiftc, "-swift-version", "5", "-O", str(source), "-o", str(partial)],
                                    capture_output=True, text=True, timeout=1800)
        except (OSError, subprocess.SubprocessError) as error:
            raise MasterError(f"cannot build {name}: {error}") from error
        if result.returncode != 0 or not partial.exists():
            errors = [line for line in (result.stderr or "").splitlines() if "error" in line][-3:]
            raise MasterError(f"cannot build {name} from {source} (swiftc exit {result.returncode}): "
                              + (" | ".join(errors) or "no error was printed"))
        os.replace(partial, built)
        for old in self.bin_dir.glob(f"{name}-*"):
            if old != built:
                old.unlink(missing_ok=True)
        return built

    def _answer(self, arguments, what: str) -> dict:
        command = [str(self.path("civvis-clip-tool")), *map(str, arguments)]
        try:
            result = subprocess.run(command, capture_output=True, text=True, timeout=3600)
        except (OSError, subprocess.SubprocessError) as error:
            raise MasterError(f"cannot {what}: {error}") from error
        try:
            return json.loads(result.stdout.strip().splitlines()[-1])
        except (ValueError, IndexError) as error:
            raise MasterError(f"cannot {what}: {result.stderr.strip() or f'exit {result.returncode}'}") from error

    def info(self, film: Path) -> dict:
        return self._answer(["info", film], f"read {Path(film).name}")

    def change(self, film: Path, rectangle: str, start: float, until: float):
        """When `rectangle` of `film` first shows another picture than at `start`, or None."""
        answer = self._answer(["change", film, rectangle, f"{start:.2f}", f"{until:.2f}"],
                              f"look for the CIVVIS picture in {Path(film).name}")
        at = answer.get("at")
        return float(at) if isinstance(at, (int, float)) and not isinstance(at, bool) else None

    def join(self, out: Path, films) -> dict:
        return self._answer(["join", out, *films], "join the recordings of a reloaded game")

    def render(self, arguments, log=None) -> int:
        """Run the renderer below everything the live game needs. Its exit code."""
        command = [str(self.path("civvis-youtube-master")), *map(str, arguments)]
        if Path(TASKPOLICY).exists():
            command = [TASKPOLICY, "-b", *command]
        return subprocess.call(command, stdin=subprocess.DEVNULL, stdout=log, stderr=subprocess.STDOUT)


# ------------------------------------------------- what the journals say

def instant(event) -> float | None:
    """When an event was written, in seconds since the epoch."""
    utc = event.get("utc") if isinstance(event, dict) else event
    if isinstance(utc, str):
        for form in ("%Y-%m-%dT%H:%M:%S.%f%z", "%Y-%m-%dT%H:%M:%S%z"):
            try:
                return datetime.strptime(utc.replace("Z", "+0000"), form).timestamp()
            except ValueError:
                pass
    stamp = event.get("t") if isinstance(event, dict) else None
    return float(stamp) if isinstance(stamp, (int, float)) and not isinstance(stamp, bool) else None


def gather(control: Path, runs, story_events: Path) -> dict:
    """What the master needs of each run's journal, and the lines the on-screen story reads.

    `{run: {"turns": [[turn, when], ...], "seat": when, "last": when, "won": when,
    "presented": when} or None}`.
    The story's lines (state frames, World Congress outcomes, the victory) of
    every run go to `story_events` in order, so a reloaded game reads as one.
    The journals are deleted a day after the game; these two files are what a
    master made again later is made from.
    """
    timeline = {}
    story_events.parent.mkdir(parents=True, exist_ok=True)
    with story_events.open("w", encoding="utf-8") as story:
        for name in runs:
            try:
                journal = (Path(control) / name / "events.jsonl").open(encoding="utf-8", errors="replace")
            except OSError:
                timeline[name] = None
                continue
            facts = {"turns": [], "seat": None, "last": None, "won": None, "presented": None}
            stamp = None
            with journal:
                for line in journal:
                    at = line.rfind('"utc": "')
                    if at >= 0:
                        stamp = line[at + 8:line.find('"', at + 8)]
                    if '"kind": "state"' in line or '"kind": "wc_outcome"' in line:
                        story.write(line if line.endswith("\n") else line + "\n")
                        continue
                    if ('"kind": "turn"' not in line and '"kind": "victory' not in line
                            and '"kind": "seat"' not in line):
                        continue
                    try:
                        event = json.loads(line)
                    except ValueError:
                        continue
                    kind, when = event.get("kind"), instant(event)
                    if kind == "turn" and isinstance(event.get("turn"), int) and when is not None:
                        facts["turns"].append([event["turn"], when])
                    elif kind == "seat" and facts["seat"] is None:
                        facts["seat"] = when
                    elif kind == "victory":
                        story.write(line if line.endswith("\n") else line + "\n")
                        if victory_state.local_victory(event):
                            facts["won"] = when
                    elif kind == "victory_presentation_complete":
                        facts["presented"] = when
            facts["last"] = instant(stamp)
            timeline[name] = facts
    return timeline


# --------------------------------------------------------------- the cut

def plan(parts, timeline, opening=None) -> dict:
    """Which seconds of the recording are the game.

    `parts`: `[{"tag", "started", "duration"}]` in the order they were filmed.
    Every part begins a moment before its run's seat record, where the first
    turn of that run begins, if the recorder was already running then.
    `opening` is `(part, seconds into it)`: where that part was seen to show
    its game, which is later than its seat record. It is
    cut where its run ended: at the end of the victory film for the run that
    won, at the last journalled event for a run that was reloaded. The answer
    is in seconds of the parts laid end to end (`offset` is where a part
    begins there), which is what the renderer's `--start`, `--dur` and `--cut`
    take.
    """
    windows, offset = [], 0.0
    for index, part in enumerate(parts):
        length = float(part["duration"])
        facts = timeline.get(part["tag"]) or {}
        started = part.get("started")
        film_start = started + FILM_LATENCY_S if isinstance(started, (int, float)) else None
        won, presented, seat = facts.get("won"), facts.get("presented"), facts.get("seat")
        ends = presented if won is not None and presented is not None and presented >= won else facts.get("last")
        begin, until = 0.0, length
        if film_start is not None and ends is not None:
            until = max(0.0, min(length, ends - film_start + TAIL_S))
        if film_start is not None and seat is not None:
            begin = max(0.0, min(until, seat - film_start - LEAD_S))
        if opening and opening[0] == index:
            begin = max(begin, min(until, float(opening[1])))
        windows.append({"part": index, "offset": round(offset, 3), "from": round(begin, 3), "to": round(until, 3),
                        "film_start": film_start, "trimmed": round(length - until, 3)})
        offset += length
    kept = [window for window in windows if window["to"] - window["from"] >= MIN_PART_S]
    if not kept:
        # Nothing in the journals places the game in the film: all of it is shown.
        kept = [dict(window, to=round(float(parts[window["part"]]["duration"]), 3), trimmed=0.0)
                for window in windows]
        for window in kept:
            window["from"] = 0.0
    at = 0.0
    for window in kept:
        window["master"] = round(at, 3)
        at += window["to"] - window["from"]
    cuts = [[round(a["offset"] + a["to"], 3), round(b["offset"] + b["from"], 3)] for a, b in zip(kept, kept[1:])
            if b["offset"] + b["from"] - (a["offset"] + a["to"]) > 0.05]
    return {"windows": kept, "start": round(kept[0]["offset"] + kept[0]["from"], 3),
            "end": round(kept[-1]["offset"] + kept[-1]["to"], 3), "cuts": cuts, "seconds": round(at, 3)}


def turn_offsets(cut: dict, parts, timeline, final_turn=None) -> dict:
    """`{turn: seconds into the master}` for every turn whose start is in the master.

    A reload plays some turns twice. The later playing is the one that counts,
    so the scoreboard never runs ahead of the picture, and a turn that would
    then stand before an earlier turn is left out.

    A game can be won in the change of turn, with no `turn` event for the turn
    the victory names (2026-12-12, Netherlands: won on turn 162, last turn
    event 161, and the scoreboard ended on "19 / 20"). The final turn is then
    where the victory is, so the scoreboard closes on the result.
    """
    found = {}
    for window in cut["windows"]:
        if window["film_start"] is None:
            continue
        facts = timeline.get(parts[window["part"]]["tag"]) or {}

        def place(when):
            local = when - window["film_start"]
            if window["from"] <= local <= window["to"]:
                return round(window["master"] + local - window["from"], 2)
            return None
        under_way = None
        for turn, when in facts.get("turns") or []:
            at = place(when)
            if at is not None:
                found[turn] = at
            elif when - window["film_start"] < window["from"]:
                under_way = turn
        if under_way is not None:
            # The turn being played where this part opens: the scoreboard
            # shows it from the first frame, not the turn after it.
            found[under_way] = window["master"]
        if isinstance(final_turn, int) and final_turn not in found and facts.get("won") is not None:
            at = place(facts["won"])
            if at is not None:
                found[final_turn] = at
    offsets, latest = {}, -1.0
    for turn in sorted(found):
        if found[turn] >= latest:
            offsets[turn] = latest = found[turn]
    return offsets


def panels_of(parts):
    """`(the renderer's --panels value or None, a note for the receipt or None)`.

    The pictures are given in screen points; the renderer takes fractions of
    the frame, so the film's own pixel size never has to be known here.
    """
    if len({(part["width"], part["height"]) for part in parts}) > 1:
        raise MasterError("the runs of this game were filmed at different sizes ("
                          + ", ".join(f"{part['width']}x{part['height']}" for part in parts)
                          + "), so they cannot be one film")
    measured = [part for part in parts if part.get("area") and part.get("pictures")]
    if not measured:
        width, height = parts[0]["width"], parts[0]["height"]
        if width < WHOLE_FRAME_SHAPE * height:
            raise MasterError(f"the recording is {width}x{height} with no two pictures measured in it: a whole "
                              "display or one window does not fit between the title and the scoreboard "
                              "(AREA=row, the default, is what a master is made from)")
        return None, ("The two pictures were not measured when this was filmed, so the whole recording is "
                      "shown: the windows' title bars and tabs are in it.")
    use = measured[-1]  # the run the game was won in
    left, top, width, height = use["area"]
    rectangles = []
    for x, y, w, h in use["pictures"]:
        fractions = ((x - left) / width, (y - top) / height, w / width, h / height)
        if min(fractions) < -0.001 or fractions[0] + fractions[2] > 1.001 or fractions[1] + fractions[3] > 1.001:
            return None, "The measured pictures lie outside the recording, so the whole recording is shown."
        rectangles.append(",".join(f"{max(0.0, value):.6f}" for value in fractions))
    note = None
    if any(part.get("pictures") not in (None, use["pictures"]) for part in parts):
        note = "The windows moved between the runs of this game; the pictures are cut as they stood in the last."
    return ";".join(rectangles), note


def check_master(info: dict, seconds: float) -> list:
    """What keeps a rendered film from being a master. Empty when it is one."""
    problems = []
    if info.get("width", 0) < MASTER_WIDTH or info.get("height", 0) < MASTER_HEIGHT:
        problems.append(f"it is {info.get('width')}x{info.get('height')}, not {MASTER_WIDTH}x{MASTER_HEIGHT}")
    if info.get("fps", 0) < MASTER_FPS:
        problems.append(f"it is {info.get('fps', 0):.1f} fps, not 60")
    if info.get("codec") not in MASTER_CODECS:
        problems.append(f"its codec is {info.get('codec')!r}, not HEVC")
    if abs(info.get("duration", 0) - seconds) > LENGTH_SLACK_S:
        problems.append(f"it is {info.get('duration', 0):.1f} s long and the game in the recording is {seconds:.1f} s: "
                        "time was scaled or turns are missing")
    return problems


# ---------------------------------------------------------------- the words

def leader_label(leader_id) -> str:
    """`LEADER_PHILIP_II` -> "Philip II" (as `civvis_youtube_publisher.leader_label`)."""
    leader_id = str(leader_id or "")
    if leader_id in LEADER_NAMES:
        return LEADER_NAMES[leader_id]
    words = leader_id.replace("LEADER_", "", 1).replace("_", " ").split()
    return " ".join(word if word in ("II", "III", "VII") else word.capitalize() for word in words)


def clock(seconds) -> str:
    seconds = int(max(0, seconds))
    hours, minutes, rest = seconds // 3600, (seconds % 3600) // 60, seconds % 60
    return f"{hours}:{minutes:02d}:{rest:02d}" if hours else f"{minutes}:{rest:02d}"


def texts(seat: dict, result: dict, base: str, story=None) -> dict:
    """The title band, and the YouTube title and description, in the words every CIVVIS master uses."""
    level = keeper.LEVELS.get(seat.get("difficulty"))
    level_name = LEVEL_NAMES.get(level, "?")
    civ = keeper.civ_name(seat.get("civ"))
    leader = leader_label(seat.get("leader"))
    who = f"{civ} ({leader})" if leader else civ
    victory = victory_state.LANES[result["victory_type"]].capitalize()
    turn = result.get("turn")
    when = result.get("t")
    date = datetime.fromtimestamp(when).strftime("%Y-%m-%d") if isinstance(when, (int, float)) else "undated"
    parts = [who]
    if level:
        parts.append(f"{level_name} (Lv {level})")
    if seat.get("players") and seat.get("size"):
        world = str(seat.get("map") or "").replace(".lua", "").replace("_", " ")
        parts.append(f"{seat['players']}-player {MAP_SIZES.get(seat['size'], seat['size'])} {world}".rstrip())
    if turn:
        parts.append(f"turn {turn}")
    parts.append(date)
    yt_title = f"CIVVIS AI: {who} {victory} Victory on {level_name} (Lv {level})" + (f", turn {turn}" if turn else "")
    story = story or {}
    description = [
        yt_title,
        "",
        f"The CIVVIS AI plays {who} in Civilization VI at {level_name} difficulty and wins a {victory} victory"
        + (f" on turn {turn}." if turn else "."),
        "Left: the live Civilization VI game. Right: CIVVIS, the AI's own view of the same game.",
        "Real time, every turn: nothing is sped up or left out.",
    ]
    if story.get("items"):
        description.append("The bar along the bottom tracks the turn, the era and the race to victory; gold "
                           "captions mark the turning points.")
    description.append("")
    if story.get("chapters"):
        description += ["Chapters:", *story["chapters"], ""]
    if story.get("story"):
        description += ["How the game went:", *(f"- {line}" for line in story["story"]),
                        *([f"- Turn {turn}: {victory} victory."] if turn else []), ""]
    description.append(f"Game: {base} · recorded {date}")
    return {"title": "CIVVIS AI " + VICTORY_PHRASE.get(victory, f"wins a {victory} victory"),
            "subtitle": " · ".join(parts), "yt_title": yt_title, "description": "\n".join(description),
            "victory": victory, "civ": civ}


def on_screen_story(events_root: Path, base: str, words: dict, offsets: dict, final_turn, seconds: float):
    """The scoreboard, call-outs and chapters of `tools/recording/civvis_video_story.py`.

    That module is written against the recording host's installed keeper, of
    which it uses two things: where the journals are, and a civilization's
    name. Both are given to it here.
    """
    stand_in = types.ModuleType("civvis_clip_keeper")
    stand_in.CONTROL = Path(events_root)
    stand_in.civ_name = lambda civ, leader=None: keeper.civ_name(civ)
    sys.modules["civvis_clip_keeper"] = stand_in
    if str(RECORDING) not in sys.path:
        sys.path.insert(0, str(RECORDING))
    import civvis_video_story
    civvis_video_story.K = stand_in  # also when the module was read before, for another game
    return civvis_video_story.build(base, words["victory"], words["civ"], offsets, final_turn, seconds)


# ------------------------------------------------------------- one master

def make(folder: Path, tools=None, say=print) -> dict:
    """Make `master.mp4` and `note.txt` in `folder`. The receipt, or MasterError."""
    folder = Path(folder)
    job = keeper.read_json(folder / "job.json")
    if not isinstance(job, dict):
        raise MasterError(f"{folder / 'job.json'} cannot be read")
    base = job["base"]
    tools = tools or Tools(folder.parent.parent / "bin")
    clips = sorted(folder.glob("*.mov"))
    if not clips:
        raise MasterError("there is no recording to make it from")
    parts = []
    for clip in clips:
        side = keeper.read_json(clip.with_suffix(".json"))
        side = side if isinstance(side, dict) else {}
        film = tools.info(clip)
        parts.append({"file": clip.name, "tag": side.get("tag") or clip.stem.split(" ", 1)[-1],
                      "started": side.get("started"), "area": side.get("area"), "pictures": side.get("pictures"),
                      "duration": film["duration"], "width": film["width"], "height": film["height"]})
        say(f"{clip.name}: {clock(film['duration'])}, {film['width']}x{film['height']}, "
            f"{film.get('fps', 0):.0f} fps {film.get('codec')}")

    events_root = folder / "story"
    timeline = keeper.read_json(folder / "timeline.json")
    if not isinstance(timeline, dict):
        timeline = gather(Path(job["control"]), job["runs"], events_root / base / "events.jsonl")
        keeper.write_json(folder / "timeline.json", timeline)
    cut = plan(parts, timeline)
    panels, panel_note = panels_of(parts)
    notes = [panel_note] if panel_note else []
    first = cut["windows"][0]
    seat = (timeline.get(parts[first["part"]]["tag"]) or {}).get("seat")
    if panels and seat is not None and first["film_start"] is not None and seat >= first["film_start"]:
        # The recording began before this game did, so the CIVVIS page begins
        # on the game before it. The master opens where the page turns.
        seat_at = seat - first["film_start"]
        try:
            turned = tools.change(folder / parts[first["part"]]["file"], panels.split(";")[1], first["from"],
                                  min(first["to"], seat_at + SWITCH_SEARCH_S))
        except MasterError as error:
            turned = None
            say(f"{error}")
        if turned is not None:
            cut = plan(parts, timeline, opening=(first["part"], turned + SWITCH_LEAD_S))
            say(f"the CIVVIS picture turns to this game {turned - seat_at:+.1f} s from its seat record; "
                "the master opens there")
        else:
            notes.append(f"The CIVVIS picture was not seen to turn to this game within {SWITCH_SEARCH_S:.0f} s of "
                         "its seat record, so the master opens a second before that record.")
    missing = [part["tag"] for part in parts if not timeline.get(part["tag"])]
    if missing:
        notes.append("No journal was found for " + ", ".join(missing) + ": that recording is shown to its end.")
    final_turn = job["result"].get("turn")
    offsets = turn_offsets(cut, parts, timeline, final_turn)
    words = texts(job["seat"], job["result"], base)
    story = None
    try:
        story = on_screen_story(events_root, base, words, offsets, final_turn, cut["seconds"])
    except Exception as error:  # noqa: BLE001  (the story is polish: without it the master is plain)
        say(f"the on-screen story failed ({error!r}); the master is made without it")
    if story:
        words = texts(job["seat"], job["result"], base, story)
        say(f"story: {len(story['items'])} scoreboard turns, {len(story['callouts'])} call-outs, "
            f"{len(story['chapters'])} chapters")
    else:
        notes.append("No turn-by-turn scoreboard: the journals did not place the turns in this recording.")

    work = folder / "work"
    shutil.rmtree(work, ignore_errors=True)
    work.mkdir(parents=True)
    source = clips[0]
    if len(clips) > 1:
        source = work / "joined.mov"
        tools.join(source, clips)
        say(f"joined {len(clips)} recordings; {sum(b - a for a, b in cut['cuts']):.1f} s between the runs is cut")
    rendered = work / "master.mp4"
    arguments = ["--in", source, "--out", rendered, "--title", words["title"], "--subtitle", words["subtitle"],
                 "--start", f"{cut['start']:.2f}", "--dur", f"{cut['end'] - cut['start']:.2f}"]
    for a, b in cut["cuts"]:
        arguments += ["--cut", f"{a:.2f}:{b:.2f}"]
    if panels:
        arguments += ["--panels", panels]
    if story:
        (work / "hud.json").write_text(json.dumps({"items": story["items"], "callouts": story["callouts"]}))
        arguments += ["--hud", work / "hud.json"]
    say(f"rendering {clock(cut['seconds'])} of game ({cut['windows'][0]['from']:.1f} s before it and "
        f"{sum(w['trimmed'] for w in cut['windows']):.1f} s after it are left off)")
    sys.stdout.flush()
    code = tools.render(arguments)
    if code != 0 or not rendered.exists():
        raise MasterError(f"the renderer failed (exit {code}); see {folder / 'master.log'}")
    film = tools.info(rendered)
    problems = check_master(film, cut["seconds"])
    if problems:
        raise MasterError("what was rendered is not a master: " + "; ".join(problems))
    os.replace(rendered, folder / "master.mp4")
    shutil.rmtree(work, ignore_errors=True)

    summary = (f"{film['width']}x{film['height']}, {film['fps']:.0f} fps, HEVC, {clock(film['duration'])}, "
               f"{(folder / 'master.mp4').stat().st_size / 1024 ** 3:.1f} GB")
    note = ["TITLE", words["yt_title"], "", "DESCRIPTION", words["description"], "", "THIS FILE",
            f"{summary}. Real time, every turn.",
            "Made from the screen recording of " + ", ".join(job["runs"]) + ".",
            *notes]
    (folder / "note.txt").write_text("\n".join(note) + "\n", encoding="utf-8")
    return {"ok": True, "summary": summary, "film": film, "cut": cut, "panels": panels, "notes": notes,
            "story": bool(story), "title": words["yt_title"]}


def main(argv=None) -> int:
    arguments = sys.argv[1:] if argv is None else argv
    if len(arguments) == 2 and arguments[0] == "--build":
        # The keeper asks this when it starts: a host that cannot build them
        # should say so then, not after its first win.
        try:
            tools = Tools(Path(arguments[1]))
            print("built: " + ", ".join(tools.path(name).name for name in sorted(SOURCES)))
            return 0
        except MasterError as error:
            print(str(error))
            return 1
    if len(arguments) != 1:
        print(__doc__.split("\n\n")[0] + "\n\n    win_clip_master.py <the kept win's folder>", file=sys.stderr)
        return 2
    folder = Path(arguments[0]).resolve()
    stamp = datetime.now().astimezone().isoformat(timespec="seconds")
    print(f"--- {stamp} master of {folder.name} (pid {os.getpid()})", flush=True)
    try:
        keeper.write_json(folder / "master.pid", {"pid": os.getpid()})
        receipt = make(folder, say=lambda line: print(line, flush=True))
    except MasterError as error:
        receipt = {"ok": False, "why": str(error)}
    except Exception as error:  # noqa: BLE001  (the keeper must get a receipt whatever went wrong)
        traceback.print_exc()
        receipt = {"ok": False, "why": f"{type(error).__name__}: {error}"}
    print(("made: " + receipt["summary"]) if receipt["ok"] else ("NOT made: " + receipt["why"]), flush=True)
    try:
        keeper.write_json(folder / "receipt.json", receipt)
        (folder / "master.pid").unlink(missing_ok=True)
    except OSError as error:
        print(f"cannot write the receipt: {error}", file=sys.stderr)
        return 1
    return 0 if receipt["ok"] else 1


if __name__ == "__main__":
    sys.exit(main())
