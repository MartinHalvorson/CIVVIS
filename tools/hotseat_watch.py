#!/usr/bin/env python3
"""What every seat did in a watched hotseat game, turn by turn: side by side, then each seat's actions.

    python3 tools/hotseat_watch.py RUN_DIR [--turn N] [--chapters] [--json]

RUN_DIR is a `tools/civ6_hotseat.py --watch` run (`~/civvis-civ6-runs/hotseat/<tag>`,
or just its tag). The in-game overlay (`tools/civ6_control/mod/CivvisWatch.lua`)
logs what it shows, and the harness relays those records into the run's own
`events.jsonl`, each stamped `relay_utc` as it arrives (`civ6_control/watch.py`):

    watch_armed       the watch is on: pace, budget, round, seats, people
    watch_seat_begin  a CIVVIS seat's turn starts on screen, with its banner
                      ("Turn 12 · Hammurabi of Babylon · CIVVIS 2 (holy)")
    watch_beat        research, civic, policies (a `card`), production, a city
                      founded, a unit bought, diplomacy: shown before units move;
                      `mine: true` is the person's own turn read the same way;
                      `unshown: true` a beat the turn ended before showing
    watch_camera      the center and zoom of a new shot on an all-AI table
    watch_action      one unit's action, as it is shown, with its turn (an older
                      run's has none: it belongs to its seat's latest banner)
    watch_seat_turn   every seat's turn summed up the same way, the person's
                      (`person: true`) included, at that seat's turn end
    watch_round       the side-by-side panel's lines, for the turn just played

Per turn this prints every seat's `watch_seat_turn` line side by side, in seat
order (the order a hotseat turn is played), then each seat's beats and actions
in the order they were shown, the person's own beats (`mine`) under their seat:
what they did and what each CIVVIS seat did, in the same words.

`--chapters` prints YouTube-style chapter lines, `H:MM:SS Turn N · <banner>`,
one per CIVVIS seat turn (from `watch_seat_begin`) and one per turn of the
person's (`hotseat_turn` begin, `human`), timed by the relay's receipt stamps
RELATIVE TO THE FIRST STAMPED RECORD IN `events.jsonl` (the harness run's
start, printed as `# t0`), not to any video: a run with no stamps falls back to
the mod's `t` clock and says so. A `0:00:00 Start` line is added when the first
chapter is later, as YouTube wants one at zero. To put these on a recording,
`~/civ-record/bin/finish_game.py` maps each stamp (wall clock) through its own
cut: title card plus the frames kept before that moment, which is how it
writes `finish/<tag>/chapters.txt`; for an uncut recording that started at wall
time R, a chapter's video time is (t0 - R) + its time here.

`--turn N` keeps one turn. `--json` prints the same structure (seats with every
field, actions, rounds, chapters). A run with no watch records says so and
exits 0; unreadable lines are skipped.
"""

from __future__ import annotations

import argparse
import json
import os
import sys
from datetime import datetime, timezone
from pathlib import Path

RUN_ROOT = Path(os.environ.get("CIVVIS_HOTSEAT_RUNS", "")
                or Path.home() / "civvis-civ6-runs" / "hotseat")
#: The records this report reads (`watch_flush` only releases the one before it).
WATCH_KINDS = ("watch_armed", "watch_seat_begin", "watch_beat", "watch_action",
               "watch_camera", "watch_seat_turn", "watch_round")
#: Receipt stamps, newest layout first: the relay's, then `civ6_play.record`'s.
STAMP_KEYS = ("relay_utc", "utc")
#: A `watch_seat_turn`'s lists, in the order its line reads them.
LIST_FIELDS = ("policies_in", "policies_out", "founded", "builds", "diplomacy")


def parse_stamp(stamp: object) -> float | None:
    """`2026-12-03T05:33:59.327Z` -> Unix seconds; anything else -> None."""
    if not isinstance(stamp, str) or not stamp:
        return None
    try:
        when = datetime.fromisoformat(stamp.replace("Z", "+00:00"))
    except ValueError:
        return None
    if when.tzinfo is None:
        when = when.replace(tzinfo=timezone.utc)
    return when.timestamp()


def stamp_of(row: dict) -> float | None:
    for key in STAMP_KEYS:
        found = parse_stamp(row.get(key))
        if found is not None:
            return found
    return None


def hms(seconds: float) -> str:
    """Seconds -> `H:MM:SS`, as a YouTube chapter line starts."""
    whole = max(0, int(seconds))
    return f"{whole // 3600}:{whole % 3600 // 60:02d}:{whole % 60:02d}"


def events_path(target: Path) -> Path:
    """A run directory's journal, or the file itself."""
    return target if target.is_file() else target / "events.jsonl"


def read_events(path: Path) -> tuple[list[dict], int]:
    """Every JSON object line, in file order, and how many lines were skipped."""
    rows, skipped = [], 0
    try:
        handle = path.open("r", encoding="utf-8", errors="replace")
    except OSError:
        return rows, skipped
    with handle:
        for raw in handle:
            if not raw.strip():
                continue
            try:
                row = json.loads(raw)
            except ValueError:
                skipped += 1
                continue
            if isinstance(row, dict):
                rows.append(row)
            else:
                skipped += 1
    return rows, skipped


def as_int(value: object) -> int | None:
    if isinstance(value, bool):
        return None
    if isinstance(value, int):
        return value
    if isinstance(value, float) and value.is_integer():
        return int(value)
    if isinstance(value, str) and value.strip().lstrip("-").isdigit():
        return int(value)
    return None


def text_list(value: object) -> list[str]:
    """A list field as the mod writes it (`[]` when empty), tolerating a bare string."""
    if isinstance(value, list):
        return [str(item) for item in value if item is not None and str(item) != ""]
    if isinstance(value, str) and value:
        return [value]
    return []


def banner_label(banner: str | None, turn: int | None) -> str | None:
    """The banner without its leading `Turn N · `."""
    if not banner:
        return None
    head = f"Turn {turn} · " if turn is not None else None
    if head and banner.startswith(head):
        return banner[len(head):]
    return banner


def summary_line(seat: dict) -> str:
    """A seat turn as one line: the mod's own `line` when it has one, else the
    same reading rebuilt from the fields (an older record, a hand-written test)."""
    if seat.get("line"):
        return str(seat["line"])
    parts = []
    if seat.get("research"):
        parts.append(f"researching {seat['research']}")
    if seat.get("civic"):
        parts.append(f"civic {seat['civic']}")
    into, out = seat.get("policies_in") or [], seat.get("policies_out") or []
    if into or out:
        parts.append("policies in: " + (", ".join(into) if into else "none")
                     + (f"; out: {', '.join(out)}" if out else ""))
    if seat.get("founded"):
        parts.append("founded " + ", ".join(seat["founded"]))
    if seat.get("builds"):
        parts.append("builds " + ", ".join(seat["builds"]))
    for line in seat.get("diplomacy") or []:
        parts.append(line[:1].lower() + line[1:])
    used = f", {seat['used']} used" if seat.get("used") else ""
    parts.append(f"units: {seat.get('moved') or 0} moved, {seat.get('new') or 0} new, "
                 f"{seat.get('lost') or 0} lost{used}")
    return f"{seat.get('name') or 'Seat ' + str(seat.get('pid'))}: " + " · ".join(parts)


class Watch:
    """One run's watch records, grouped by turn and seat."""

    def __init__(self, target: Path):
        target = Path(target)
        self.path = events_path(target)
        self.run_dir = target if target.is_dir() else target.parent
        config = {}
        try:
            config = json.loads((self.run_dir / "config.json").read_text(encoding="utf-8"))
        except (OSError, ValueError):
            pass
        self.config = config if isinstance(config, dict) else {}
        self.tag = self.config.get("RunTag") or self.run_dir.name
        self.rows, self.skipped = read_events(self.path)
        self.people = {seat for seat in (as_int(s) for s in self.config.get("HotseatHumanSeats") or [])
                       if seat is not None}
        self.armed: dict | None = None
        self.turns: dict[int, dict] = {}
        self.chapters: list[dict] = []
        self.t0: float | None = None
        self.clock = "none"
        self._clock()
        self._group()

    # ------------------------------------------------------------ the clock

    def _clock(self) -> None:
        """Receipt stamps if any record has one, else the mod's `t`."""
        stamped = [stamp_of(row) for row in self.rows]
        stamped = [s for s in stamped if s is not None]
        if stamped:
            self.clock, self.t0 = "relay", stamped[0]
            return
        clocked = [float(row["t"]) for row in self.rows
                   if isinstance(row.get("t"), (int, float)) and not isinstance(row.get("t"), bool)]
        if clocked:
            self.clock, self.t0 = "mod", clocked[0]

    def at(self, row: dict) -> float | None:
        """Seconds since the first record, on the run's one clock."""
        if self.t0 is None:
            return None
        if self.clock == "relay":
            found = stamp_of(row)
        else:
            value = row.get("t")
            found = float(value) if isinstance(value, (int, float)) and not isinstance(value, bool) else None
        return None if found is None else round(found - self.t0, 3)

    # ------------------------------------------------------------ grouping

    def _turn(self, turn: int) -> dict:
        return self.turns.setdefault(turn, {"turn": turn, "seats": {}, "round": None})

    def _seat(self, turn: int, pid: int) -> dict:
        seats = self._turn(turn)["seats"]
        if pid not in seats:
            names = self.config.get("HotseatNames") or {}
            seats[pid] = {"pid": pid, "person": pid in self.people, "name": None,
                          "seat_name": names.get(str(pid)) or names.get(pid),
                          "banner": None, "begin": None, "summary": None, "actions": []}
        return seats[pid]

    def _group(self) -> None:
        current: dict[int, int] = {}   # pid -> the turn of its latest watch_seat_begin
        person_begins: dict[tuple[int, int], float | None] = {}
        for row in self.rows:
            kind = row.get("kind")
            pid = as_int(row.get("pid"))
            turn = as_int(row.get("turn"))
            if kind == "watch_armed":
                self.armed = {key: row.get(key) for key in ("pace", "budget", "round", "seats", "people")}
                self.armed["at"] = self.at(row)
            elif kind == "watch_seat_begin" and pid is not None and turn is not None:
                current[pid] = turn
                seat = self._seat(turn, pid)
                seat["banner"] = row.get("banner") if isinstance(row.get("banner"), str) else None
                seat["begin"] = self.at(row)
                label = seat["banner"] or f"Turn {turn} · {seat['seat_name'] or 'Seat ' + str(pid)}"
                self.chapters.append({"at": seat["begin"], "turn": turn, "pid": pid,
                                      "person": False, "label": label})
            elif kind == "watch_camera" and pid is not None and turn is not None:
                # Store only changes of view. Several orders may share one shot.
                center = row.get("center")
                if isinstance(center, list) and len(center) == 2 and all(as_int(n) is not None for n in center):
                    self._seat(turn, pid).setdefault("camera", []).append({
                        "at": self.at(row), "center": center, "zoom": row.get("zoom")})
            elif kind in ("watch_beat", "watch_action") and pid is not None:
                # A beat names its turn; an action belongs to its seat's latest
                # banner. The person's own beats (`mine`) have no banner: theirs
                # is the turn they name.
                owner = turn if turn is not None else current.get(pid)
                if owner is None:
                    continue   # an action before its seat's turn began on screen
                action = {"kind": "beat" if kind == "watch_beat" else "action",
                          "text": str(row.get("text") or ""), "at": self.at(row)}
                if row.get("card"):
                    action["card"] = row.get("card")
                if row.get("mine") is True:
                    action["mine"] = True
                    self.people.add(pid)
                if row.get("unshown") is True:
                    action["unshown"] = True
                if kind == "watch_action":
                    # The unit's plot is `from` (an older run's said `at`, the
                    # clock key the cover's records use).
                    for key in ("unit", "verb", "at", "from", "to"):
                        if key in row:
                            action["plot" if key in ("at", "from") else key] = row[key]
                self._seat(owner, pid)["actions"].append(action)
            elif kind == "watch_seat_turn" and pid is not None and turn is not None:
                seat = self._seat(turn, pid)
                if row.get("person") is True:
                    seat["person"] = True
                summary = {key: row.get(key) for key in ("line", "moved", "new", "lost", "used",
                                                         "research", "civic", "gov")}
                for key in LIST_FIELDS:
                    summary[key] = text_list(row.get(key))
                summary["at"] = self.at(row)
                seat["summary"] = summary
                line = summary.get("line")
                if isinstance(row.get("name"), str) and row["name"]:
                    seat["name"] = row["name"]
                elif isinstance(line, str) and ": " in line:
                    seat["name"] = line.split(": ", 1)[0]
            elif kind == "watch_round" and turn is not None:
                self._turn(turn)["round"] = {"seats": row.get("seats"), "lines": text_list(row.get("lines")),
                                             "at": self.at(row)}
            elif kind == "hotseat_turn" and row.get("phase") == "begin" and row.get("human") \
                    and not row.get("civvis") and turn is not None:
                # The person's own turn: a chapter, so their turn and the AI's
                # line up in the recording.
                player = as_int(row.get("player"))
                if player is not None:
                    self.people.add(player)
                    person_begins.setdefault((turn, player), self.at(row))
                self.chapters.append({"at": self.at(row), "turn": turn, "pid": player,
                                      "person": True, "label": f"Turn {turn} · {self.person_name}"})
        for turn in self.turns.values():
            for seat in turn["seats"].values():
                if seat["pid"] in self.people:
                    seat["person"] = True
                    if seat["begin"] is None:
                        seat["begin"] = person_begins.get((turn["turn"], seat["pid"]))
                if not seat["name"]:
                    seat["name"] = ((self.person_name if seat["person"] else None)
                                    or banner_label(seat["banner"], turn["turn"])
                                    or seat["seat_name"] or f"Seat {seat['pid']}")

    # ------------------------------------------------------------ reading

    @property
    def person_name(self) -> str:
        return str(self.config.get("HotseatPersonName") or "You")

    @property
    def watched(self) -> bool:
        return any(row.get("kind") in WATCH_KINDS for row in self.rows)

    def turn_list(self, only: int | None = None) -> list[dict]:
        out = []
        for number in sorted(self.turns):
            if only is not None and number != only:
                continue
            turn = self.turns[number]
            seats = [turn["seats"][pid] for pid in sorted(turn["seats"])]
            out.append({"turn": number, "seats": seats, "round": turn["round"]})
        return out

    def chapter_list(self, only: int | None = None) -> list[dict]:
        rows = [c for c in self.chapters if c["at"] is not None
                and (only is None or c["turn"] == only)]
        rows.sort(key=lambda c: c["at"])
        return rows

    def chapter_lines(self, only: int | None = None) -> list[str]:
        rows = self.chapter_list(only)
        lines = [f"{hms(c['at'])} {c['label']}" for c in rows]
        if rows and int(rows[0]["at"]) > 0:
            lines.insert(0, f"{hms(0)} Start")
        return lines

    def as_json(self, only: int | None = None) -> dict:
        return {"tag": self.tag, "events": str(self.path), "watched": self.watched,
                "clock": self.clock,
                "t0": (datetime.fromtimestamp(self.t0, timezone.utc).isoformat()
                       if self.clock == "relay" and self.t0 is not None else self.t0),
                "skipped_lines": self.skipped, "armed": self.armed,
                "note": None if self.watched else "no watch records (not a --watch game, or none relayed yet)",
                "turns": self.turn_list(only),
                "chapters": self.chapter_list(only) if self.watched else []}


def report(watch: Watch, only: int | None = None) -> str:
    out = [f"{watch.tag}: watched hotseat game ({watch.path})"]
    if watch.armed:
        armed = watch.armed
        out.append(f"  watch: about {armed.get('pace')} s an action, a seat's turn kept near "
                   f"{armed.get('budget')} s; CIVVIS seats {armed.get('seats')}, "
                   f"people {armed.get('people') or 'none'}")
    if watch.skipped:
        out.append(f"  {watch.skipped} unreadable line(s) skipped")
    turns = watch.turn_list(only)
    if not turns:
        out.append(f"  no turn {only} in the watch records" if only is not None else "  no turns yet")
    for turn in turns:
        out.append("")
        out.append(f"Turn {turn['turn']}")
        out.append("  side by side:")
        summed = [seat for seat in turn["seats"] if seat["summary"]]
        for seat in summed:
            who = "person" if seat["person"] else "CIVVIS"
            out.append(f"    [seat {seat['pid']}, {who}] "
                       + summary_line({**seat["summary"], "pid": seat["pid"], "name": seat["name"]}))
        if not summed:
            out.append("    (no seat's turn summed up yet)")
        lines = {summary_line({**seat["summary"], "pid": seat["pid"], "name": seat["name"]})
                 for seat in summed}
        if turn["round"] and turn["round"]["lines"] and set(turn["round"]["lines"]) != lines:
            # The panel's lines are these same lines; printed only when they say more.
            out.append("  the round panel showed:")
            out.extend(f"    {line}" for line in turn["round"]["lines"])
        for seat in turn["seats"]:
            if seat["person"] and not seat["actions"]:
                continue
            when = f" [{hms(seat['begin'])}]" if seat["begin"] is not None else ""
            heading = seat["banner"] or (f"Turn {turn['turn']} · {seat['name']}"
                                         + (" (person)" if seat["person"] else ""))
            out.append(f"  {heading}{when}")
            if not seat["actions"]:
                out.append("    (nothing shown)")
            for action in seat["actions"]:
                mark = "*" if action["kind"] == "beat" else "-"
                card = f" [{action['card']}]" if action.get("card") else ""
                late = " (not shown: the turn ended first)" if action.get("unshown") else ""
                out.append(f"    {mark} {action['text']}{card}{late}")
    return "\n".join(out)


def resolve(target: str) -> Path | None:
    path = Path(target).expanduser()
    if path.exists():
        return path
    if (RUN_ROOT / target).is_dir():
        return RUN_ROOT / target
    return None


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("run_dir", help="a hotseat run directory, its events.jsonl, or its tag")
    parser.add_argument("--turn", type=int, default=None, help="only this game turn")
    parser.add_argument("--chapters", action="store_true",
                        help="YouTube-style chapter lines, timed from the run's first record")
    parser.add_argument("--json", action="store_true", help="the same structure as JSON")
    args = parser.parse_args(argv)
    path = resolve(args.run_dir)
    if path is None:
        print(f"{args.run_dir} is not a run directory (nor a tag under {RUN_ROOT})", file=sys.stderr)
        return 2
    watch = Watch(path)
    if args.json:
        print(json.dumps(watch.as_json(args.turn), indent=1))
        return 0
    if not watch.watched:
        print(f"{watch.tag}: no watch records in {watch.path} (not a --watch game, or none relayed yet)")
        return 0
    if args.chapters:
        lines = watch.chapter_lines(args.turn)
        if watch.clock == "none":
            print(f"{watch.tag}: the records carry no clock, so there are no chapter times")
            return 0
        t0 = (datetime.fromtimestamp(watch.t0, timezone.utc).strftime("%Y-%m-%dT%H:%M:%S.%f")[:-3] + "Z"
              if watch.clock == "relay" else f"mod clock {watch.t0:g} s")
        print(f"# t0 {t0} (the first record of {watch.path.name}); chapter times are relative to it")
        print("\n".join(lines) if lines else "# no seat turn began on screen")
        return 0
    print(report(watch, args.turn))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
