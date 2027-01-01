#!/usr/bin/env python3
"""Make the 4K video of a filmed series game (docs/SERIES.md), on any Mac with Chrome and Xcode's tools.

    python3 tools/recording/series_video.py TAG --series 5 --game 7 --score 3-3

`--score` is the series before this game, CIVVIS first. The film is what film_table.py made
(`~/civvis-civ6-runs/films/TAG/`), the panels come from the run (`~/civvis-civ6-runs/hotseat/TAG/`).
A game that went on from a save has more runs: `TAG-cont1` and so on are found, others are named
after TAG in the order they were played. `--minutes 5` makes only the first minutes, to look at.
Use `--one-copy` to put the MP4 index first without a second movie on the scratch volume.

It opens with the series record, game settings and lineup. Around the recorded game are the map, what
the CIVVIS player on camera is after and why, the latest events, the victory tracker and the standings,
as the five CIVVIS seats together know them. Every 25 turns a card shows the trends, the ranking and
what has happened since the last one. Stretches in which nothing is played are cut short. A second,
short video has the highlights. Each has its description, with chapters, beside it. Nothing is
uploaded, and the film stays where it is.
"""
from __future__ import annotations

import argparse
import ast
import base64
import csv
import hashlib
import json
import math
import re
import shutil
import subprocess
import sys
import time
import unicodedata
import zlib
from bisect import bisect_left
from collections import Counter
from datetime import datetime
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
HOME = Path.home() / "civvis-civ6-runs"
FPS, MBPS = 30, 8
#: A wait longer than this many seconds is cut down to it.
KEEP = 4.0
#: "Please wait" covers the game from 0.2 s after a player's turn ends to 0.1 s after the next one's
#: begins. What stays of it: up to this long after the end, and from this long before the begin.
COVER = 0.4, 0.2
#: Boards closer together than this many seconds are one picture.
NEAR = 1.5
#: Longest time to keep after a victory, and the default when the log does not say.
OPENING, ENDING = 90.0, 14.0
LEVELS = {"SETTLER": 1, "CHIEFTAIN": 2, "WARLORD": 3, "PRINCE": 4, "KING": 5, "EMPEROR": 6, "IMMORTAL": 7, "DEITY": 8}
WINS = {"VICTORY_TECHNOLOGY": "Science", "VICTORY_CONQUEST": "Domination", "VICTORY_RELIGIOUS": "Religious",
        "VICTORY_CULTURE": "Culture", "VICTORY_DIPLOMATIC": "Diplomatic", "VICTORY_SCORE": "Score"}
ERAS = ["Ancient", "Classical", "Medieval", "Renaissance", "Industrial", "Modern", "Atomic", "Information", "Future"]
# Project order, tracker labels and play-by-play share the same native IDs.
LAUNCHES = {
    "PROJECT_LAUNCH_EARTH_SATELLITE": ("Satellite", "launches its first satellite"),
    "PROJECT_LAUNCH_MOON_LANDING": ("Moon", "lands on the Moon"),
    "PROJECT_LAUNCH_MARS_BASE": ("Mars", "founds a colony on Mars"),
    "PROJECT_LAUNCH_EXOPLANET_EXPEDITION": ("Expedition", "launches the exoplanet expedition"),
}
WORKING = {"watch_seat_begin", "watch_action", "watch_beat", "watch_camera", "watch_seat_turn", "defeat"}
# The camera announces an order before Civ VI finishes it. In Series 5 Game 9
# some battles resolved over twelve seconds inside what looked like a wait.
ON_MAP = {"host_move", "combat", "unit_lost", "strike", "gp", "found", "improved",
          "city_occupation", "city_lost", "defeat", "order_refused", "move_refused"}


def say(*words) -> None:
    print(time.strftime("%H:%M:%S"), *words, flush=True)


def wall(event: dict) -> float:
    return datetime.fromisoformat(event["relay_utc"].replace("Z", "+00:00")).timestamp()


def rows(path: Path, *kinds: str):
    """The events of these kinds in a journal; a line cut off by the end of a run is passed over."""
    marks = [f'"kind":"{kind}"' for kind in kinds]
    with open(path, encoding="utf-8", errors="replace") as lines:
        for line in lines:
            if any(mark in line for mark in marks):
                try:
                    event = json.loads(line)
                except ValueError:
                    continue
                if event.get("kind") in kinds and event.get("relay_utc"):
                    yield event


# ---------------------------------------------------------------- what to show

def lively(moments: list[float], keep: float = KEEP) -> list[tuple[float, float]]:
    """The stretches worth showing: from one moment to the next, a longer wait cut down to `keep`."""
    spans: list[list[float]] = []
    for at in sorted(moments):
        if spans and at - spans[-1][1] <= keep + 1:
            spans[-1][1] = at
        elif spans:
            spans[-1][1] += keep / 2
            spans.append([at - keep / 2, at])
        else:
            spans.append([at, at])
    return [(a, b) for a, b in spans if b > a]


def handovers(run: Path, until: float) -> list[tuple[float, float]]:
    """Where "Please wait" can be cut: between the end of one player's turn and the next one's begin."""
    covers, ended = [], None
    for e in rows(run / "events.jsonl", "watch_seat_turn", "watch_seat_begin"):
        at = wall(e)
        if at >= until:
            break
        if e["kind"] == "watch_seat_turn":
            ended = at
        elif ended is not None:
            if at - ended > sum(COVER):
                covers.append((ended + COVER[0], at - COVER[1]))
            ended = None
    return covers


def waiting_frames(films, times: list[float]) -> set[float]:
    """Check the actual source at each disputed time, never the next available picture."""
    covered = set()
    for start, end, path in films:
        here = times[bisect_left(times, start):bisect_left(times, end)]
        if not here:
            continue
        try:
            raw = subprocess.check_output([str(mixer()), "--waiting", str(path)],
                                          input=json.dumps([at - start for at in here]).encode(),
                                          timeout=60 + len(here))
            found = json.loads(raw)
        except (OSError, ValueError, subprocess.SubprocessError) as error:
            say("Keeping unconfirmed handovers", error)
            continue
        if isinstance(found, list) and len(found) == len(here) and all(type(v) is bool for v in found):
            covered.update(at for at, hidden in zip(here, found) if hidden)
    return covered


def quiet_handovers(covers, busy, effects, films):
    """Keep all orders. A delayed result can be cut only under the game's own waiting screen."""
    markers = sorted(busy)
    hits = sorted(set(effects))
    candidates = {}
    for left, right in covers:
        if bisect_left(markers, left) == bisect_left(markers, right):
            candidates[left, right] = hits[bisect_left(hits, left):bisect_left(hits, right)]
    # No screen evidence in a recording gap or at an ambiguous overlap.
    times = {at for group in candidates.values() for at in group
             if sum(start <= at < end for start, end, _ in films) == 1}
    hidden = waiting_frames(films, sorted(times))
    return {gap: group for gap, group in candidates.items() if all(at in hidden for at in group)}


def without(spans: list[tuple[float, float]], covers: list[tuple[float, float]]) -> list[tuple[float, float]]:
    """The spans less the covers."""
    for left, right in covers:
        spans = [part for a, b in spans for part in ((a, min(b, left)), (max(a, right), b)) if part[1] > part[0]]
    return spans


def taken_over(begins: list[tuple[float, int]], first_turn: int) -> float:
    """When a run played a turn its successor plays again: that turn and the rest are the successor's."""
    return min((at for at, turn in begins if turn >= first_turn), default=float("inf"))


def ending(log: Path, won: float) -> float:
    """How long the victory and its movie stay on the screen: until the harness closes the game."""
    closed = re.findall(r"^\[(\d\d):(\d\d):(\d\d)\] closing Civ VI", log.read_text(errors="replace"), re.M) if log.exists() else []
    if not closed:
        return ENDING
    _, minute, second = map(int, closed[-1])
    after = (minute * 60 + second - won) % 3600                      # the log's clock is local: whole hours off at most
    return after if 2 <= after <= OPENING else ENDING


def camera_changes(gaps, actions):
    """A rolling list of the orders issued while the camera was intermittent, on their own clock."""
    actions = sorted(actions, key=lambda row: row[0])
    intervals = []
    for a, b in sorted(gaps):
        if intervals and a - intervals[-1][1] < 2:  # a burst of frames in a longer interruption
            intervals[-1][1] = max(b, intervals[-1][1])
        else:
            intervals.append([a, b])
    changes = {}
    for start, end in intervals:
        recent = []
        for at, e in actions:
            if start <= at < end:
                recent.append({k: e.get(k) for k in ("pid", "turn", "text", "from", "to")})
                changes[at] = recent[-6:]
        if recent:
            changes.setdefault(start, [])
            changes[end] = None
    return changes


def brief_holds(gaps, actions, camera_log=None):
    """Show brief interruptions and the last hard-to-read orders in the news for four seconds."""
    # The large order list ends as soon as the picture returns. Reuse its
    # actual end times (including merged interruptions) without delaying play.
    resume, carry = None, {}
    for at, group in sorted((camera_log or {}).items(), reverse=True):
        if group is None:
            resume = at
        elif group and resume is not None and resume - at < 2:
            carry[at] = resume
    holds = iter(sorted((a, b) for a, b in gaps if b - a < 5))
    current = next(holds, None)
    recent, changes = [], {}
    for at, event in sorted(actions, key=lambda row: row[0]):
        while current and at >= current[1]:
            current = next(holds, None)
        if at in carry:
            at = carry[at]
        elif current is None or at < current[0]:
            continue
        if recent and at > last + 4:
            changes[last + 4] = None
            recent = []
        recent.append({k: event.get(k) for k in ("pid", "turn", "text", "from", "to")})
        changes[at] = recent[-5:]
        last = at
    if recent:
        changes[last + 4] = None
    return changes


def camera(runs, films, spans):
    """Both a missing picture and a frozen camera can hide orders. Only the first changes where we seek."""
    gaps, frozen, changes, brief = [], [], {}, {}
    for run in runs:
        missing, held = [], []
        actions = [(wall(e), e) for e in rows(run / "events.jsonl", "watch_action") if e.get("text") and isinstance(e.get("turn"), int)]
        kept = [(t, e) for t, e in actions if any(a <= t < b for a, b in spans)]
        for start, end, path in films[run.name]:
            until = min(end, spans[-1][1]) - start
            if until >= 0.75:
                times = json.loads(subprocess.check_output([mixer(), "--gaps", path, str(until)]))
                missing.extend((start + a, start + b) for a, b in times)
            orders = [t - start for t, _ in kept if start <= t < start + until]
            if orders and until >= 5:
                stills = subprocess.check_output([mixer(), "--frozen", path, str(until)], input=json.dumps(orders).encode())
                held.extend((start + a, start + b) for a, b in json.loads(stills))
        gaps.extend(missing)
        frozen.extend(held)
        log = camera_changes([(a, b) for a, b in missing if b - a >= 5] + held, kept)
        changes.update(log)
        brief.update(brief_holds(missing, kept, log))
    return gaps, frozen, changes, brief


def opening_panels(start: float, ready: float, board: dict, captions: dict[float, dict]):
    """Keep the first complete board on screen, with each caption at its own time."""
    if ready <= start:
        return
    # The mixer uses the first panel all the way back to the cut. An order
    # that starts later needs a clear frame before it, even on turn one.
    visible = {start: {"orders": None, "notices": None, "mind": None}}
    for when, fields in sorted(captions.items()):
        if when >= ready:
            break
        visible[max(start, when)] = fields
    for when, fields in visible.items():
        yield when, {**board, **fields}


def pieces(spans, films, panels, gaps=()):
    """Spans of wall time as pieces of the films, each with the panels that show in it."""
    out = []
    for a, b in spans:
        for start, end, path in films:
            lo, hi = max(a, start), min(b, end)
            if hi - lo < 1 / FPS:
                continue
            before = [p for p in panels if p["wall"] <= lo][-1:] or panels[:1]
            shown = before + [p for p in panels if lo < p["wall"] < hi and p not in before]
            piece = {"film": str(path), "from": lo - start, "to": hi - start, "wall": lo,
                     "panels": [[p["wall"] - start, p["picture"]] + ([True] if p.get("orders") else []) for p in shown]}
            # A cut can land in a gap. The last real picture may be minutes behind it.
            for left, right in gaps:
                if start <= left < lo < right <= end + 0.01:
                    piece["seek"] = max(0, left - start - 1 / FPS)
                    break
            out.append(piece)
    return out


def video_time(made: list[dict], moment: float) -> float:
    """Where a moment of the game is in the video: the next one shown, if it was cut."""
    at = 0.0
    for piece in made:
        long = piece["to"] - piece["from"]
        if "wall" in piece and moment < piece["wall"] + long:
            return at + max(0.0, moment - piece["wall"])
        at += long
    return at


# ---------------------------------------------------------------- the game's log

def opening_goal(run: Path, seat: int) -> str | None:
    """The first plan can differ from the handle. CultureShock can start on Science."""
    folder = run / f"{run.name}-p{seat}"
    try:
        with (folder / "decisions.jsonl").open("rb") as log:
            packet = json.loads(log.readline())
    except (OSError, ValueError):
        return None
    if not isinstance(packet, dict) or packet.get("run") != folder.name:
        return None
    decision = packet.get("decision")
    if not isinstance(decision, dict) or decision.get("turn") != 1:
        return None
    report = decision.get("victory_portfolio")
    goal = report.get("primary") if isinstance(report, dict) else None
    return next((name for name in WINS.values() if goal == name.lower()), None)


class Table:
    """Who played, and how it ended."""

    def __init__(self, runs: list[Path], rival: str | None):
        first, last = (json.loads((run / "summary.json").read_text()) for run in (runs[0], runs[-1]))
        table = json.loads((runs[0] / "table.json").read_text())
        self.seats = [int(seat) for seat in table["civvis_slots"]]
        self.count = int(table["players"])
        if (len(set(self.seats)) != len(self.seats) or len(self.seats) != len(table["agents"])
                or any(seat not in range(self.count) for seat in self.seats)):
            raise ValueError("inconsistent CIVVIS seats in table.json")
        for key in ("players", "map", "map_size", "speed", "max_turns", "difficulty", "rival_difficulty", "free_for_all"):
            if key in table and first.get(key) is not None and first[key] != table[key]:
                raise ValueError(f"summary disagrees with table.json on {key}")
        self.agents = dict(zip(self.seats, table["agents"]))
        self.opening_goals = {p: opening_goal(runs[0], p) for p in self.seats}
        self.ffa = table.get("free_for_all", first.get("free_for_all", True))
        self.turns = int(first.get("max_turns") or table["max_turns"])
        self.speed = str(table["speed"]).replace("GAMESPEED_", "").title()
        self.size = str(table["map_size"]).replace("MAPSIZE_", "").title()
        self.map = str(table["map"]).split(".")[0]
        self.levels = [self.level(name) for name in (first["difficulty"], first["rival_difficulty"])]
        self.no_diplomacy = "VICTORY_DIPLOMATIC" in (first.get("victories_off", table.get("victories_off")) or [])
        self.check_lobby(runs[0] / "hotseat.log")
        self.rival = rival or self.release(first.get("rival_mods_active") or first.get("rival_mods") or [])
        self.revision = str(first.get("revision") or "")
        # The renderer may be many revisions newer than the game.
        day = ""
        if self.revision:
            day = subprocess.run(["git", "-C", str(ROOT), "show", "-s", "--format=%cs", self.revision],
                                 capture_output=True, text=True).stdout.strip()
        self.day = (day or str(first.get("started") or "")[:10]).replace("-", "")
        names = {int(seat): name for seat, name in (table.get("names") or {}).items()}
        self.handles = {p: names.get(p, self.agents[p].title()).removeprefix("CIVVIS ") for p in self.seats}
        self.players = [f"Lv {self.levels[0][0]} ({self.levels[0][1]}) {names.get(p, 'CIVVIS')} {self.day}" if p in self.seats
                        else f"Lv {self.levels[1][0]} ({self.levels[1][1]}) RHAI {self.rival} Beta" for p in range(self.count)]
        result = last.get("result") or {}
        winner = result.get("winner_seat")
        if winner is None:
            winner = next(iter(result.get("members") or []), None)
        self.won = None if winner is None or not result.get("at") else {
            "who": winner, "turn": result["turn"], "at": wall({"relay_utc": result["at"]}),
            "how": WINS.get(str(result.get("victory_type")), "Score")}

    @staticmethod
    def level(name: str) -> tuple[int, str]:
        word = name.replace("DIFFICULTY_", "")
        return LEVELS[word], word.title()

    @staticmethod
    def release(mods: list[str]) -> str:
        """`rhai-5-227` is v5.227. The plain name was the release of Series 1 to 3."""
        found = [re.fullmatch(r"rhai-(\d+)(?:-(\d+))?", mod) for mod in mods]
        major, minor = next(((m[1], m[2]) for m in found if m), (None, None))
        if major is None:
            raise SystemExit(f"no RHAI among the mods {mods}: name its release with --rival")
        return f"v{major}.{minor or 222}"

    def check_lobby(self, log: Path) -> None:
        """Check every slot against the last native readback when the run recorded one."""
        if not log.exists():
            return
        readings = re.findall(r"Staging room readback (\[.*\])", log.read_text(errors="replace"))
        if not readings:
            return
        slots = ast.literal_eval(readings[-1])
        shown = sorted((int(p), role, level) for p, role, level, *_ in slots)
        expected = [(p, "host" if p in self.seats else "ai", self.levels[int(p not in self.seats)][1].upper())
                    for p in range(self.count)]
        if shown != expected:
            raise ValueError(f"staging room disagrees with the {self.count} planned seats or their difficulties")

    def title(self, series: int, game: int, *, short=False) -> str:
        (ours, prince), (theirs, emperor) = self.levels
        if short:                                                     # YouTube takes 100 characters
            return (f"[Highlights] Series {series}, Game {game}: CIVVIS (Lv {ours} no-cheat) vs RHAI {self.rival} (Lv {theirs} Cheats)"
                    + (" | No Diplo" if self.no_diplomacy else ""))
        return (f"[Series {series}, Game {game}] CIVVIS (Lv {ours} {prince} no-cheat) vs RHAI {self.rival} (Lv {theirs} {emperor} Cheats)"
                + (" | No Diplo" if self.no_diplomacy else ""))


class Colours:
    """Each player's two colours as the game has them, a later player taking the next pair when a near one is gone."""

    def __init__(self):
        data = json.loads((ROOT / "data/civ6_player_colors.json").read_text())
        self.leaders = {j["leader"]: j["pairs"] for j in data["jerseys"].values() if j.get("leader")}
        self.civs = {}
        for j in data["jerseys"].values():
            self.civs.setdefault(j.get("civilization"), j["pairs"])
        self.spare = [pair[:2] for pair in data["generic"]]
        self.given: dict[int, list[str]] = {}

    def of(self, player: int, leader: str, civ: str) -> list[str]:
        if player not in self.given:
            def far(a, b):
                return sum(abs(int(a[i:i + 2], 16) - int(b[i:i + 2], 16)) for i in (1, 3, 5)) > 90
            pairs = (self.leaders.get(leader) or self.civs.get(civ) or []) + self.spare
            self.given[player] = next((p for p in pairs if all(far(p[0], q[0]) for q in self.given.values())), pairs[0])
        return self.given[player]


# The film can be rendered from a small bundle without the game's rule files.
# test_series_video checks these counts against data/techs.json and data/civics.json.
GS_TREES = 77, 61
RHAI_V5 = "7c2356d0-dec0-476d-9e7b-02d697dde6b2"  # AI only, tools/civ6_control/rival_mods.py


class Board:
    """The five seats' journals put together, one board at a time."""

    def __init__(self, table: Table):
        labels = json.loads((ROOT / "data/civ6_leader_picker_labels.json").read_text())
        self.labels = labels.get("leaders") or labels
        self.table, self.colours = table, Colours()
        self.who: dict[int, tuple[str, str]] = {}              # player -> (leader, civ)
        self.state: dict[int, dict] = {}                       # CIVVIS seat -> its newest board
        self.rivals: dict[int, dict] = {}                      # player -> the newest word on it
        self.minors: dict[int, dict] = {}
        self.towns: dict[tuple[int, int], dict] = {}
        self.lost: dict[tuple[int, int], dict] = {}            # what a CIVVIS seat held and does not list any more
        self.plots: dict[tuple[int, int], tuple[int, bool]] = {}
        self.fresh: list[dict] = []
        self.news: list[dict] = []
        self.faith: dict[int, str] = {}
        self.wonders: dict[int, int] = {}
        self.wars: set[tuple[int, int]] | None = None
        self.treaties: dict[int, dict[tuple[int, int], list[bool]]] | None = None
        self.gone: set[int] = set()
        self.names: dict[tuple[int, int], str] = {}              # (player, how many it has then) -> the wonder, for a game without its own logs
        self.built: list[tuple[int, str, int | None, str]] | None = None    # from the game's own logs: every finished wonder
        self.launches: dict[int, set[str]] = {}
        self.turned: set[tuple[int, str]] = set()
        self.took: dict[int, int] = {}                          # player -> the turn it last took a city, whose wonders it did not build
        self.at, self.turn, self.width = 0.0, 0, 0
        self.tech_total = self.civic_total = 0
        self.standard_trees: bool | None = None

    def introduce(self, event: dict) -> None:
        """Names are known from the start here; what a player does is shown once a seat has met it."""
        # The last era starts hidden and often never opens before the game
        # ends. Keep the largest observed trees as a fallback for other rules.
        self.tech_total = max(self.tech_total, len(event.get("research_tree") or []))
        self.civic_total = max(self.civic_total, len(event.get("civic_tree") or []))
        if event["kind"] == "seat":
            standard = (event.get("ruleset") == "RULESET_EXPANSION_2" and event.get("modes") == []
                        and event.get("rival_mods") in ([], [RHAI_V5]))
            self.standard_trees = self.standard_trees is not False and standard
            self.who[event["local_player"]] = (event.get("leader") or "", event.get("civ") or "")
        for rival in event.get("rivals") or []:
            self.who.setdefault(rival["player"], (rival.get("leader") or "", rival.get("civ") or ""))

    def civ(self, player: int) -> str:
        if player in self.minors:
            return self.minors[player].get("civ", "").replace("CIVILIZATION_", "").replace("_", " ").title()
        name = self.major_name(player)
        if name == "?":
            return name
        # Both Suleimans played Series 5 Game 4. Use the full draw in seat
        # order so the map, standings and news agree even after one falls.
        same = sorted(p for p in self.who if self.major_name(p) == name)
        if len(same) < 2:
            return name
        return f"{name} {chr(ord('A') + same.index(player))}"

    def major_name(self, player: int) -> str:
        leader, civ = self.who.get(player, ("", ""))
        return (self.labels.get(leader) or {}).get("civilization_name") or civ.replace("CIVILIZATION_", "").replace("_", " ").title() or "?"

    def leader(self, player: int) -> str:
        leader = self.who.get(player, ("", ""))[0]
        return (self.labels.get(leader) or {}).get("label") or leader.replace("LEADER_", "").replace("_", " ").title()

    def tell(self, kind: str, text: str, *who: int, stage: int = 0, turn: int | None = None) -> None:
        self.news.append({"turn": self.turn if turn is None else turn, "kind": kind, "text": text, "who": who,
                          "at": self.at, "stage": stage})

    def take(self, seat: int, event: dict) -> None:
        if event["kind"] == "tiles":
            self.width = event.get("width") or self.width
            for plot in event.get("plots") or []:
                at, had = (plot["x"], plot["y"]), self.plots.get((plot["x"], plot["y"]))
                if had is None or plot.get("vis") or had[0] == seat or not had[1]:   # what a seat sees now stands over what another remembers
                    self.plots[at] = (seat, bool(plot.get("vis")))
                    self.fresh.append({k: plot[k] for k in ("x", "y", "t", "f", "o", "lk") if k in plot})
        elif event["kind"] == "defeat":
            if event["player"] < self.table.count and event["player"] not in self.gone:
                self.gone.add(event["player"])
                if self.wars:
                    self.wars = {pair for pair in self.wars if event["player"] not in pair}
                self.tell("war", f"{self.civ(event['player'])} is eliminated", event["player"])
        elif event["kind"] == "state":
            self.look(seat, event)

    def look(self, seat: int, event: dict) -> None:
        self.turn = max(self.turn, event.get("turn") or 0)
        if self.treaties is not None:
            self.settle_wars(self.turn - 1)
        previous = self.state.get(seat, {})
        followed = (event.get("turn") == self.turn and previous.get("cities") is not None
                    and previous.get("turn") in (self.turn - 1, self.turn))
        self.state[seat] = event
        own = {(c["x"], c["y"]) for c in event.get("cities") or []}
        for at in [at for at, town in self.towns.items() if town["o"] == seat and at not in own]:
            self.lost[at] = self.towns.pop(at)
        for city in event.get("cities") or []:
            self.town(seat, city, followed=followed)
        for rival in event.get("rivals") or []:
            player = rival["player"]
            if player not in self.table.seats and player not in self.gone:
                self.rivals[player] = rival
                for city in rival.get("cities") or []:
                    self.town(player, city)
                self.wonder(player, int((rival.get("public_stats") or {}).get("wonder_count") or 0))
        for minor in event.get("minors") or []:
            self.minors[minor["player"]] = minor
            for city in minor.get("cities") or []:
                self.town(minor["player"], city)
        self.wonder(seat, int((event.get("public_stats") or {}).get("wonder_count") or 0))
        for at, town in list(self.lost.items()):                 # another player holds it now, or nobody here knows who does
            if at not in self.towns and not town.get("told"):
                town["told"] = True
                self.tell("take", f"{self.civ(town['o'])} loses {town['name']}", town["o"])
        for faith in event.get("religions") or []:
            self.founder(faith.get("founder"), faith.get("type"))
        self.finish()
        for player in [{**event, "player": seat}] + [r for r in event.get("rivals") or [] if r["player"] not in self.table.seats]:
            self.launch(player["player"], player.get("science_projects"))
            self.turn_faith(player["player"], (player.get("public_stats") or {}).get("city_count"))
        if self.treaties is not None:
            if event.get("turn") == self.turn and self.turn in self.treaties:
                # A missing rival is not a report of peace. The bridge only
                # lists third parties this particular seat has met.
                rivals = {r["player"]: r for r in event.get("rivals") or []}
                seen = {}
                for a, b in self.treaties[self.turn]:
                    if seat in (a, b):
                        seen[a, b] = rivals.get(b if a == seat else a, {}).get("at_war")
                    elif a in rivals and b in rivals and rivals[a].get("at_war_with") is not None:
                        seen[a, b] = b in rivals[a]["at_war_with"]
                self.settle_wars(self.turn, seen)
            return
        wars = set()
        for s, state in self.state.items():
            for rival in state.get("rivals") or []:
                if rival.get("at_war"):
                    wars.add(tuple(sorted((s, rival["player"]))))
                if rival["player"] not in self.table.seats:
                    wars |= {tuple(sorted((rival["player"], o))) for o in rival.get("at_war_with") or []
                             if o < self.table.count and o not in self.table.seats}
        self.change_wars(wars, self.turn)

    def settle_wars(self, through: int, seen: dict | None = None) -> None:
        """Show a change when witnessed, or when its entire turn has passed.

        The game's diplomacy log has turn numbers but no camera timestamps.
        Keep both events when a peace and another war occur on the same turn.
        """
        if self.treaties is None:
            return
        if self.wars is None:
            self.wars = set()
        for turn in list(self.treaties):
            if turn > through:
                break
            pairs = self.treaties[turn]
            while pairs:
                wars = self.wars.copy()
                for pair, steps in list(pairs.items()):
                    if seen is not None and seen.get(pair) != steps[0]:
                        continue
                    if steps.pop(0):
                        wars.add(pair)
                    else:
                        wars.discard(pair)
                    if not steps:
                        del pairs[pair]
                self.change_wars(wars, turn)
                if seen is not None:
                    break
            if not pairs:
                del self.treaties[turn]

    def change_wars(self, wars: set[tuple[int, int]], turn: int) -> None:
        wars = {pair for pair in wars if not self.gone.intersection(pair)}
        if self.wars is not None:
            begun = sorted(wars - self.wars)
            while begun:                                         # one attack on several players at once is one line
                often = Counter(p for pair in begun for p in pair)
                who = max(sorted(often), key=lambda p: often[p])
                foes = [a if b == who else b for a, b in begun if who in (a, b)]
                begun = [pair for pair in begun if who not in pair]
                pair = [who, *foes] if len(foes) > 1 else sorted([who, *foes])
                self.tell("war", f"War: {self.civ(pair[0])} and {', '.join(self.civ(p) for p in pair[1:])}", *pair, turn=turn)
            for a, b in sorted(p for p in self.wars - wars if not self.gone.intersection(p)):
                self.tell("peace", f"Peace: {self.civ(a)} and {self.civ(b)}", a, b, turn=turn)
        self.wars = wars

    def town(self, owner: int, city: dict, *, followed: bool = False) -> None:
        at = (city["x"], city["y"])
        had = self.towns.get(at) or self.lost.pop(at, None)
        self.towns[at] = {"x": at[0], "y": at[1], "o": owner, "name": city.get("name") or "", "pop": city.get("pop") or 0,
                          "cap": bool(city.get("capital")), "faith": city.get("religion"),
                          "seat_of": city.get("original_owner") if city.get("original_capital") else None}
        major = owner < self.table.count
        if had is None:
            if self.turn > 1 and major and not city.get("capital") and (city.get("pop") or 9) <= 2:
                # Rival lists show only cities in view. Hamamatsu appeared on
                # turn 123 in Series 5 Game 11 after producing since turn 96.
                name, civ = city.get("name"), self.civ(owner)
                founded = followed and city.get("original_owner") == owner
                self.tell("city", f"{civ} founds {name}" if founded else f"{name} spotted ({civ})", owner)
        elif had["o"] != owner and not had.get("told"):
            name, loser = city.get("name"), self.civ(had["o"])
            if major:
                self.took[owner] = self.turn
                self.tell("take", f"{self.civ(owner)} takes {name}" + (f" from {loser}" if loser != name else ""), owner, had["o"])
            elif had["o"] < self.table.count:
                self.tell("take", f"{loser} loses {name}", had["o"])

    def wonder(self, player: int, total: int) -> None:
        if self.built is None and self.turn - self.took.get(player, -9) > 1:
            for n in range(self.wonders.get(player, total) + 1, total + 1):
                self.tell("wonder", f"{self.civ(player)} completes {self.names.get((player, n)) or f'its {ordinal(n)} wonder'}", player)
        self.wonders[player] = max(total, self.wonders.get(player, 0))

    def finish(self) -> None:
        """The wonders finished by now, by the game's own logs."""
        while self.built and self.built[0][0] <= self.turn:
            _, city, player, name = self.built.pop(0)
            player = next((town["o"] for town in self.towns.values() if plain(town["name"]) == city), player)
            self.tell("wonder", f"{name[:1].upper() + name[1:]} is completed" if player is None else f"{self.civ(player)} completes {name}", *([] if player is None else [player]))

    def launch(self, player: int, projects: list[str] | None) -> None:
        had = self.launches.setdefault(player, set())
        for stage, (project, (_, action)) in enumerate(LAUNCHES.items(), 1):
            if project in (projects or []) and project not in had:
                had.add(project)
                self.tell("launch", f"{self.civ(player)} {action}", player, stage=stage)

    def turn_faith(self, player: int, cities: int | None) -> None:
        """A civilization most of whose cities follow another player's religion, told once for each religion."""
        faiths = Counter(town["faith"] for town in self.towns.values() if town["o"] == player and town["faith"])
        for founder, religion in self.faith.items():
            if founder != player and (player, religion) not in self.turned and cities and faiths[religion] * 2 > cities:
                self.turned.add((player, religion))
                self.tell("faith", f"{self.civ(player)} turns to {self.religion(religion)}, the religion of {self.civ(founder)}", player, founder)

    @staticmethod
    def religion(key: str) -> str:
        return key.replace("RELIGION_", "").replace("_", " ").title()

    def founder(self, player: int | None, religion: str | None) -> None:
        if religion and player is not None and 0 <= player < self.table.count and player not in self.faith:
            self.faith[player] = religion
            if self.turn > 1:
                self.tell("faith", f"{self.civ(player)} founds {self.religion(religion)}", player)

    def row(self, player: int) -> dict:
        seat = player in self.table.seats
        said = self.state.get(player) if seat else self.rivals.get(player)
        known, stats = said or {}, (said or {}).get("public_stats") or {}

        def count(key):
            value = known.get(key)
            return len(value) if isinstance(value, list) else value
        following = {}                                                              # whose cities follow this player's religion
        if self.faith.get(player):
            for town in self.towns.values():
                if town["o"] < self.table.count:
                    following.setdefault(town["o"], []).append(town["faith"] == self.faith[player])
        homes = {town["seat_of"]: town["o"] for town in self.towns.values() if town["seat_of"] is not None and town["seat_of"] < self.table.count}
        # The World Rankings count covers cities outside every spectator seat's view.
        # Keep the older board count only for logs without that host reading.
        conversion = stats.get("religious_conversion")
        if (isinstance(conversion, list) and len(conversion) == 2
                and all(isinstance(v, int) for v in conversion) and 0 <= conversion[0] <= conversion[1] and conversion[1]):
            converted, target = conversion
        else:
            converted = sum(sum(cities) * 2 > len(cities) for cities in following.values())
            target = self.table.count
        projects = known.get("science_projects")
        completed = [p for p in LAUNCHES if p in (projects or [])]
        # A partial report can count one known launch without saying it was the first one.
        milestone = LAUNCHES[completed[-1]][0] if completed and completed == list(LAUNCHES)[:len(completed)] else None

        def nonnegative(key):
            value = known.get(key)
            return value if isinstance(value, (int, float)) and value >= 0 else None

        return {"id": player, "name": self.civ(player), "player": self.table.players[player], "colors": self.colours.of(player, *self.who.get(player, ("", ""))),
                "met": bool(said), "gone": player in self.gone, "war": any(player in pair for pair in self.wars or ()), "won": False,
                "city": stats.get("city_count"), "pop": stats.get("population"), "wonder": stats.get("wonder_count"),
                "techs": count("techs"), "civics": count("civics"), "science": known.get("science"), "culture": known.get("culture"),
                "tour": known.get("tourism_per_turn", known.get("tourism")), "faith": known.get("faith_per_turn"), "gold": known.get("gold_per_turn"),
                "mil": known.get("military"), "score": known.get("score"),
                "prod": stats.get("production"), "units": stats.get("unit_count"),
                "launches": len(completed) if projects is not None else None, "spaceMilestone": milestone,
                "launched": "PROJECT_LAUNCH_EXOPLANET_EXPEDITION" in completed,
                "distance": nonnegative("science_victory_points"), "goal": nonnegative("science_victory_points_needed"),
                "speed": nonnegative("science_victory_points_per_turn"), "dvp": nonnegative("dvp"),
                "faiths": nonnegative("cities_following_religion") if self.faith.get(player) else None,
                "converted": converted, "religionTarget": target, "cultureTurns": nonnegative("culture_turns_to_victory"),
                "tourists": nonnegative("foreign_tourists"), "needed": nonnegative("culture_tourists_required"),
                "capitals": sum(homes.get(p, p) == player for p in range(self.table.count)) if said else None}

    def shot(self) -> dict:
        """What the page draws (series_board.html), with the plots that changed since the last one."""
        plots, self.fresh = self.fresh, []
        table = [self.row(player) for player in range(self.table.count)]
        table.sort(key=lambda r: (r["gone"], not r["met"], -(r["score"] or 0)))
        minor = ["#d9dde0", "#30363c"]
        # An eliminated observer's last report can survive for the rest of
        # the film. Keep the row and city history for later capture reports.
        active = {seat: state for seat, state in self.state.items() if seat not in self.gone}
        units = [{"x": u["x"], "y": u["y"], "o": seat} for seat, state in active.items() for u in state.get("units") or []]
        seen = {(owner["player"], u["id"]): {"x": u["x"], "y": u["y"], "o": owner["player"]}
                for state in active.values() for owner in (state.get("rivals") or []) + (state.get("minors") or [])
                if owner["player"] not in self.table.seats and owner["player"] not in self.gone for u in owner.get("units") or []}
        cities = [dict(t, minor=t["o"] >= self.table.count) for t in self.towns.values() if t["o"] not in self.gone]
        era = max([state.get("world_era") or 0 for state in self.state.values()] or [0])
        full = self.standard_trees is True and self.tech_total <= GS_TREES[0] and self.civic_total <= GS_TREES[1]
        techs, civics = GS_TREES if full else (self.tech_total, self.civic_total)
        return {"turn": self.turn, "max": self.table.turns, "era": f"{ERAS[min(era, len(ERAS) - 1)]} Era", "width": self.width, "plots": plots,
                "cityTotal": None, "diplomatic": not self.table.no_diplomacy,
                "techTotal": techs, "civicTotal": civics, "fullTrees": full,
                "wars": [[self.civ(a), self.civ(b)] for a, b in sorted(self.wars or ())], "news": self.news[-5:][::-1], "over": None,
                "rows": table, "units": units + list(seen.values()), "cities": cities,
                # Cached tiles keep their terrain until a new owner is seen.
                "colors": {**{p: minor for p in self.minors}, **{r["id"]: r["colors"] for r in table if not r["gone"]}}}


def boards(events: list[tuple[float, int, dict]]):
    """The events in order, cut after each board. Boards close together count as one."""
    batch, since = [], None
    for at, seat, event in events:
        if event["kind"] == "state" and since is not None and at - since > NEAR:
            yield since, batch
            batch, since = [], None
        batch.append((seat, event))
        if event["kind"] == "state" and since is None:
            since = at
    if since is not None:
        yield since, batch


def timeline(table: Table, tags: list[str], runs: list[Path]):
    """The seats' boards in order, and the stretches to show: each run up to the turn its successor plays again."""
    begins = {tag: [(wall(e), e["turn"]) for e in rows(run / "events.jsonl", "watch_seat_begin")] for tag, run in zip(tags, runs)}
    events, spans, pending = [], [], {}
    for i, (tag, run) in enumerate(zip(tags, runs)):
        later = [turn for after in tags[i + 1:] for _, turn in begins[after][:1]]
        until = min((taken_over(begins[tag], turn) for turn in later), default=float("inf"))
        ends_here = table.won and tag == tags[-1]
        if ends_here:
            until = table.won["at"] + ending(run / "hotseat.log", table.won["at"])
        busy = [at for at in (wall(e) for e in rows(run / "events.jsonl", *WORKING)) if at < until]
        if ends_here:                                                # the victory's movie is no wait: all of it is shown
            busy += [table.won["at"] + second for second in range(int(until - table.won["at"]) + 1)] + [until]
        effects = []
        for seat in table.seats:
            path = run / f"{tag}-p{seat}" / "events.jsonl"
            if not path.exists():
                continue
            for e in rows(path, "seat", "tiles", "state", *ON_MAP):
                at = wall(e)
                if at >= until:
                    continue
                if e["kind"] in ON_MAP:
                    effects.append(at)                              # edit timing only, never part of a board
                else:
                    events.append((at, seat, e))
        proposed = handovers(run, min(until, table.won["at"]) if ends_here else until)
        pending[tag] = proposed, busy, effects
        if effects:
            # If the recording ends mid-turn, keep the last move through
            # its aftermath, stopping where a continuation takes over.
            last = min(until, max(effects) + KEEP / 2)
            if last > max(busy, default=0):
                busy.append(last)
        spans += lively(busy + effects)
        events += [(wall(e), -1, e) for e in rows(run / "events.jsonl", "defeat") if wall(e) < until]
    return sorted(events, key=lambda row: row[0]), spans, pending


def trim_handovers(spans, pending, films, changes, brief):
    """Leave the order list and the four-second notices time to be read before cutting."""
    # The last two seconds of a hold feed brief_holds. A handover must
    # not turn an earlier order into another last-second flash.
    reading = [(at, at + seconds + 1 / FPS) for log, seconds in ((changes, 2), (brief, 4))
               for at, group in log.items() if group]
    waiting = {}
    cuts = []
    for tag, (proposed, busy, effects) in pending.items():
        free = [(a, b) for a, b in proposed if not any(t < b and a < end for t, end in reading)]
        covers = quiet_handovers(free, busy, effects, films.get(tag, []))
        # The full edit's audit can distinguish verified loading screens from lost action.
        waiting[tag] = [{"start": a, "end": b, "times": times} for (a, b), times in covers.items() if times]
        cuts.extend(covers)
    return without(spans, cuts), waiting


def read(table: Table, tags: list[str], runs: list[Path]):
    """Journal-only inspection. Without a film, keep every handover that has activity."""
    events, spans, pending = timeline(table, tags, runs)
    return events, trim_handovers(spans, pending, {}, {}, {})[0]


#: The recap comes at these turns. The highlights use the same ones.
RECAPS = 25
SMALL = {"a", "an", "and", "for", "in", "of", "on", "or", "over", "the", "to"}


def proper(name: str) -> str:
    """`BUILDING_TEMPLE_ARTEMIS` or `offworld mission` as a person writes it."""
    words = re.sub(r"^(BUILDING|TECH|CIVIC|GOVERNMENT|UNIT|POLICY|PROJECT)_", "", name.strip()).replace("_", " ").lower().split()
    return " ".join(w if i and w in SMALL else w[:1].upper() + w[1:] for i, w in enumerate(words))


#: Names that the game's keys do not spell out.
SPELLED = {"Temple Artemis": "the Temple of Artemis", "Halicarnassus Mausoleum": "the Mausoleum at Halicarnassus", "St Basils Cathedral": "St. Basil's Cathedral",
           "Kotoku in": "Kotoku-in", "Statue Liberty": "the Statue of Liberty", "Statue of Zeus": "the Statue of Zeus", "Orszaghaz": "Országház", "Chichen Itza": "Chichén Itzá",
           "Casa De Contratacion": "Casa de Contratación", "Mont St Michel": "Mont St. Michel", "Torre De Belem": "Torre de Belém", "University Sankore": "the University of Sankore",
           "Estadio Do Maracana": "Estádio do Maracanã", "Amundsen Scott Research Station": "Amundsen-Scott Research Station", "Hanging Gardens": "the Hanging Gardens",
           "Pyramids": "the Pyramids", "Oracle": "the Oracle", "Great Bath": "the Great Bath", "Great Library": "the Great Library", "Great Lighthouse": "the Great Lighthouse",
           "Terracotta Army": "the Terracotta Army", "Colosseum": "the Colosseum", "Colossus": "the Colossus", "Forbidden City": "the Forbidden City", "Alhambra": "the Alhambra",
           "Taj Mahal": "the Taj Mahal", "Eiffel Tower": "the Eiffel Tower", "Hermitage": "the Hermitage", "Potala Palace": "the Potala Palace", "Panama Canal": "the Panama Canal",
           "Golden Gate Bridge": "the Golden Gate Bridge", "Venetian Arsenal": "the Venetian Arsenal", "Mahabodhi Temple": "the Mahabodhi Temple", "Meenakshi Temple": "the Meenakshi Temple",
           "Bolshoi Theatre": "the Bolshoi Theatre", "Biosphere": "the Biosphere"}


def spelled(wonder: str) -> str:
    return SPELLED.get(proper(wonder), proper(wonder))


def ordinal(n: int) -> str:
    return f"{n}{'th' if n % 100 in (11, 12, 13) else {1: 'st', 2: 'nd', 3: 'rd'}.get(n % 10, 'th')}"


def plain(name: str) -> str:
    """A city's name without accents, spaces or its key: `LOC_CITY_NAME_HA_NOI` and `Hà Nội` are one."""
    name = re.sub(r"^LOC_CITY_(NAME_)?", "", name).replace("đ", "d").replace("Đ", "D").replace("ı", "i").replace("ł", "l").replace("Ł", "L").replace("ø", "o").replace("Ø", "O")
    return re.sub(r"[^a-z0-9]", "", unicodedata.normalize("NFKD", name).encode("ascii", "ignore").decode().lower())


# ---------------------------------------------------------------- what a player is thinking

PLANS = {"expansion": "Settle new land and stay safe", "recovery": "Hold the line at home", "science": "Everything for the science victory",
         "culture": "Everything for the culture victory", "religion": "Everything for the religious victory",
         "conquest": "Everything for conquest", "domination": "Everything for conquest", "diplomacy": "Everything for the diplomatic victory"}
LINE = re.compile(r"\[why\] t(\d+) ([A-Za-z ]+)/(\w+) (.*?)(?:\s+\[civ6 .*)?$")


def _plan(title: str, reason: str):
    m = re.match(r"Grand strategy: (\w+)", title)
    if not m or m[1] not in PLANS:
        return None
    cities = re.search(r"(\d+) cities of (\d+) wanted", reason)
    text = PLANS[m[1]]
    if m[1] == "recovery":
        text += ": at war and losing ground" if "losing ground" in reason else ": a losing war"
    elif cities and int(cities[1]) < int(cities[2]):
        text += f", {cities[1]} of {cities[2]} cities so far"
    return text


def _war(title: str, reason: str):
    """(weight, words): the weightiest one of a turn is shown."""
    if m := re.match(r"Assault forecast for (.+?): (\d+)% by turn \+(\d+)", title):
        if int(m[2]):
            return 9, f"{m[2]}% chance to take {m[1]} within {m[3]} turns, by its own forecast"
    if m := re.match(r"Siege of (.+?) stands down", title):
        return 8, f"Calls off the attack on {m[1]}: its forecast sees no chance"
    if m := re.match(r"(.+?) declared war on us", title):
        return 8, f"{m[1]} has declared war on it"
    if m := re.match(r"(.+?) (?:buys|trains) a defender.* before (.+?) can surprise it", title):
        near = re.search(r"(\d+) of their soldiers within (\d+) tiles", reason)
        return 7, f"Guards {m[1]} against a surprise attack: {near[1]} {m[2]} soldiers within {near[2]} tiles" if near else f"Guards {m[1]} against {m[2]}"
    if m := re.match(r"Siege of (.+?): (\w+)", title):
        placed = re.search(r"walls (\d+)/(\d+).*?(\d+) of (\d+) units staged", reason)
        if placed:
            return 6, f"Attack on {m[1]}: {placed[3]} of {placed[4]} units in place, walls at {placed[1]} of {placed[2]}"
    if m := re.match(r"(.+?) is under threat", title):
        return 5, f"Defends {m[1]}, which is under threat"
    if m := re.match(r"Disrupting the Spaceport at (.+)", title):
        return 7, f"Sends spies to wreck the Spaceport at {m[1]}"
    if m := re.match(r".+ trains a Spy against (.+?)'s space race", title):
        return 4, f"Trains spies to slow {m[1]}'s space race"
    if m := re.match(r"Campaign aimed at (.+)", title):
        first = re.search(r"first objective (.+)", reason)
        if "already at war" in reason:
            return 4, f"At war with {m[1]}" + (f", first target {first[1]}" if first else "")
        return 2, f"If it attacks, {m[1]} is first" + (f", at {first[1]}" if first else "")
    return None


def _faith(title: str, reason: str):
    if m := re.match(r"(?:apostle|missionary) \d+ spends (?:a|its) charge on (.+?) (?:where it stands|instead of walking home)", title):
        return 5, ("convert", m[1])
    if re.match(r"(Apostle|Missionary) \d+ fights at", title):
        return 4, "Its apostles fight the rival faith, and each win spreads its own"
    if re.match(r".+ spreader (charts a rival's ground|\d+ seeks a rival's unseen cities)", title):
        return 2, "Its missionaries look for rival cities nobody has found yet"
    return None


def _talks(title: str, reason: str):
    if m := re.match(r"Offering peace to (.+)", title):
        power = re.search(r"outmatched: (\d+) power against their (\d+)", reason)
        return 6, f"Asks {m[1]} for peace" + (f": army strength {int(power[1]):,} against {int(power[2]):,}" if power else "")
    if m := re.match(r"Changing government to (.+)", title):
        return 5, f"Changes its government to {proper(m[1])}", "LAW"
    if m := re.match(r"Offering friendship to (.+)", title):
        return 2, f"Offers {m[1]} friendship, and friends may not attack"
    if m := re.match(r"Sending an envoy to (.+)", title):
        kind = re.match(r"an? (\w+) city-state", reason)
        return 1, f"Sends an envoy to {m[1]}" + (f", a {kind[1]} city-state" if kind else "")
    return None


def _research(title: str, reason: str):
    if m := re.match(r"Researching (.+)", title):
        goal = re.match(r"the most valuable step toward (.+?), which (\w+) needs", reason)
        if goal and proper(goal[1]) != proper(m[1]):
            return f"{proper(m[1])}, a step to {proper(goal[1])}"
        return proper(m[1])
    return None


def thoughts(folder: Path) -> dict[int, dict]:
    """One CIVVIS player's reasons as short lines, by turn. A plan and a research goal hold until the next one."""
    turns: dict[int, dict] = {}
    log = folder / "why.log"
    if not log.exists():
        return turns
    for raw in log.read_text(encoding="utf-8", errors="replace").splitlines():
        m = LINE.match(raw)
        if not m or m[3] == "Detail":
            continue
        turn, (title, _, reason) = int(m[1]), m[4].partition(" | ")
        said = turns.setdefault(turn, {"war": (0, ""), "faith": (0, ""), "talks": (0, ""), "convert": []})
        if m[2] == "Strategy" and (plan := _plan(title, reason)):
            said["plan"] = plan
        if m[2] in ("Strategy", "Military") and (war := _war(title, reason)) and war[0] >= said["war"][0]:
            said["war"] = war
        if m[2] == "Faith" and (faith := _faith(title, reason)):
            if isinstance(faith[1], tuple):
                if faith[1][1] not in said["convert"]:
                    said["convert"].append(faith[1][1])
                names = said["convert"]
                faith = 5, "Preaches in " + ", ".join(names[:3]) + (f" and {len(names) - 3} more" if len(names) > 3 else "")
            if faith[0] >= said["faith"][0]:
                said["faith"] = faith
        if m[2] in ("Diplomacy", "Government") and (talks := _talks(title, reason)) and talks[0] >= said["talks"][0]:
            said["talks"] = talks
        if m[2] == "Research" and (research := _research(title, reason)):
            said["research"] = research
    plan = research = None
    for turn in range(1, max(turns, default=0) + 1):
        said = turns.setdefault(turn, {"war": (0, ""), "faith": (0, ""), "talks": (0, "")})
        plan, research = said.get("plan") or plan, said.get("research") or research
        said["plan"], said["research"] = plan, research
    return turns


AIMS = {name.lower(): name for name in WINS.values()}
AIMS.update(religious="Religion", diplomatic="Diplomacy")


def goals(folder: Path) -> dict[int, str]:
    """The last known victory plan from this player's decisions in each turn."""
    out = {}
    try:
        lines = (folder / "decisions.jsonl").read_text(encoding="utf-8", errors="replace").splitlines()
    except OSError:
        return out
    for line in lines:
        try:
            packet = json.loads(line)
            if packet.get("run", folder.name) != folder.name:
                continue
            decision = packet["decision"]
            turn = decision["turn"]
            if type(turn) is int and turn > 0:
                out[turn] = AIMS[decision["victory_portfolio"]["primary"]]
        except (ValueError, KeyError, TypeError, AttributeError):
            continue
    return out


class Minds:
    """The strip under the map: who is on camera, what it is after, and why."""

    def __init__(self, tags: list[str], runs: list[Path], seats: list[int]):
        self.said, self.goal = {}, {}
        for tag, run in zip(tags, runs):
            # Discard the superseded plans even if the continuation has holes.
            if self.goal and (run / "events.jsonl").exists():
                first = next(rows(run / "events.jsonl", "watch_seat_begin"), None)
                if first:
                    for history in (self.said, self.goal):
                        for seat in seats:
                            history[seat] = {t: v for t, v in history[seat].items() if t < first["turn"]}
            for seat in seats:
                self.said.setdefault(seat, {}).update(thoughts(run / f"{tag}-p{seat}"))
                self.goal.setdefault(seat, {}).update(goals(run / f"{tag}-p{seat}"))

    def lines(self, seat: int, turn: int) -> list[list[str]]:
        """At most three: the plan first, then what weighs most this turn."""
        said = self.said.get(seat, {}).get(turn)
        if not said:
            return []
        more = sorted(((said[k][0], said[k][2] if len(said[k]) > 2 else label, said[k][1]) for k, label in (("war", "WAR"), ("faith", "FAITH"), ("talks", "TALKS")) if said[k][0]), reverse=True)
        out = [["PLAN", said["plan"]]] if said["plan"] else []
        # Research has a place unless two weighty things happen at once.
        keep = 2 if len(more) > 1 and more[1][0] >= 5 or not said["research"] else 1
        out += [[label, text] for _, label, text in more[:keep]]
        if said["research"]:
            out.append(["TECH", said["research"]])
        return out[:3]

    def on(self, seat: int, turn: int, name: str, handle: str) -> dict:
        known = self.goal.get(seat, {})
        goal = known.get(turn) or next((known[t] for t in sorted(known, reverse=True) if t <= turn), None)
        strip = {"seat": seat, "civ": name, "handle": handle, "goal": goal, "lines": self.lines(seat, turn)}
        if turn in known and turn - 1 in known and known[turn - 1] != goal:
            strip["previousGoal"] = known[turn - 1]
        return strip


# ---------------------------------------------------------------- wonders by name

def finished(logs: Path, wonders: set[str]) -> list[tuple[int, str, int | None, str]]:
    """(turn, city, player, wonder) from the game's own logs: the turn the production in City_BuildQueue.csv was full."""
    def table(name):
        with (logs / name).open(encoding="utf-8", errors="replace", newline="") as lines:
            yield from csv.reader(lines, skipinitialspace=True)
    owners, out, seen = {}, [], set()
    if (logs / "AI_CityBuild.csv").exists():
        for row in table("AI_CityBuild.csv"):
            if len(row) > 2 and row[0].isdigit() and row[1].isdigit():
                owners.setdefault(plain(row[2]), []).append((int(row[0]), int(row[1])))
    for row in table("City_BuildQueue.csv"):
        try:
            if len(row) > 5 and row[3] in wonders and row[3] not in seen and float(row[4]) >= float(row[5]) > 0:
                turn, city = int(row[0]), plain(row[1])
                seen.add(row[3])
                out.append((turn, city, next((p for t, p in reversed(owners.get(city, [])) if t <= turn), None), spelled(row[3])))
        except ValueError:
            continue
    return out


def wonder_keys(events: list[tuple[float, int, dict]]) -> set[str]:
    """Every wonder a CIVVIS seat saw on a tile or built itself."""
    return ({plot["wo"] for _, _, e in events for plot in e.get("plots") or [] if plot.get("wo")}
            | {w["type"] for _, _, e in events for city in e.get("cities") or [] for w in city.get("wonders") or []})


def inferred(events: list[tuple[float, int, dict]], count: int, wonders: set[str]) -> dict[tuple[int, int], str]:
    """(player, how many it had then) -> the wonder, for a game whose own logs are gone.

    A wonder leaves every city's build list on the turn someone finishes it. A player whose count rises
    then, and who has that wonder's tile, finished it. A name is given only when one answer fits.
    """
    last: dict[str, int] = {}                                         # wonder -> the last turn a CIVVIS city could build it
    tiles: dict[str, set[int]] = {}                                   # wonder -> who was seen to have its tile
    known: dict[int, int] = {}
    rises: dict[tuple[int, int], int] = {}
    for _, seat, event in events:
        turn = event.get("turn") or 0
        if event["kind"] == "tiles":
            for plot in event.get("plots") or []:
                if plot.get("wo") in wonders and 0 <= plot.get("o", -1) < count:
                    tiles.setdefault(plot["wo"], set()).add(plot["o"])
        elif event["kind"] == "state":
            for city in event.get("cities") or []:
                for item in city.get("buildable") or []:
                    if item.get("t") in wonders:
                        last[item["t"]] = max(turn, last.get(item["t"], 0))
            for player in [{**event, "player": seat}] + (event.get("rivals") or []):
                p, total = player["player"], (player.get("public_stats") or {}).get("wonder_count")
                if total is None:
                    continue
                for n in range(known.get(p, total) + 1, total + 1):
                    rises[p, n] = turn
                known[p] = max(total, known.get(p, 0))
    fits = {key: {w for w, end in last.items() if turn - 1 <= end <= turn and key[0] in tiles.get(w, ())} for key, turn in rises.items()}
    named: dict[tuple[int, int], str] = {}
    while True:
        for key, could in fits.items():
            left = could - set(named.values())
            if key not in named and len(left) == 1:
                w = next(iter(left))
                if not any(w in other - set(named.values()) and k not in named for k, other in fits.items() if k != key):
                    named[key] = w
                    break
        else:
            return {key: spelled(w) for key, w in named.items()}


# ---------------------------------------------------------------- the story so far

class Story:
    """Every player's numbers turn by turn, and the events between two recaps."""

    KEYS = ("score", "science", "culture", "mil", "city", "techs", "civics", "tourists", "needed", "cultureTurns",
            "launches", "spaceMilestone", "launched", "distance", "goal", "speed", "faiths", "converted", "religionTarget", "capitals", "prod")

    def __init__(self, sides: dict[int, str]):
        self.sides = sides
        self.turns: dict[int, dict[int, dict]] = {}                   # turn -> player -> its numbers at the turn's last board

    def note(self, shot: dict) -> None:
        self.turns[shot["turn"]] = {r["id"]: {**{k: r[k] for k in self.KEYS}, "name": r["name"], "gone": r["gone"], "met": r["met"],
                                              "colors": r["colors"]} for r in shot["rows"]}

    def rank(self, turn: int) -> list[int]:
        rows = self.turns[turn]
        return sorted(rows, key=lambda p: (rows[p]["gone"], not rows[p]["met"], -(rows[p]["score"] or 0), p))

    def recap(self, turn: int, since: int, news: list[dict], result: dict | None = None) -> dict:
        """The recap card of `turn`: trends so far, the ranking and how it moved, and what happened since the last one."""
        shown = [t for t in sorted(self.turns) if t <= turn]
        at = shown[-1]
        before = max((t for t in shown if t <= since), default=shown[0])
        now, rows, was = self.rank(at), self.turns[at], self.rank(before)
        hero = result["who"] if result else None
        if result and result["how"] == "Culture":
            progress = self.tourism(shown, hero, result["turn"])
            news = sorted(news + progress, key=lambda n: n["turn"])
        events = told(news, since, turn, result=result)
        if result:
            # The card may trim the list again to fit. Always keep the finish.
            events.append({"kind": "end", "who": (hero,), "turn": result["turn"],
                           "text": f"{rows[hero]['name']} wins a {result['how']} victory",
                           "weight": max((e["weight"] for e in events), default=0) + 1})
        trends = {key: {p: [[t, self.turns[t][p][key]] for t in shown if self.turns[t].get(p, {}).get(key) is not None and not self.turns[t][p]["gone"]]
                        for p in now} for key in ("score", "science", "culture", "mil")}
        return {"kind": "recap", "turn": turn, "since": since, "trends": trends,
                "ranking": [{"id": p, "name": rows[p]["name"], "side": self.sides[p], "score": rows[p]["score"], "gone": rows[p]["gone"],
                             "met": rows[p]["met"], "colors": rows[p]["colors"], "moved": was.index(p) - now.index(p) if since and before < at else 0} for p in now],
                "races": self.races(at, final=result is not None, result=result), "events": events, "count": tally(news, since, turn)}

    def tourism(self, shown: list[int], winner: int, finish: int) -> list[dict]:
        """First observations past each quarter of the changing tourist target."""
        out, highest = [], 0
        for t in shown:
            r = self.turns[t].get(winner)
            if not r or not r["met"] or r["gone"] or t >= finish:
                continue
            visitors, target = r["tourists"], r["needed"]
            if visitors is None or target is None or not 0 < visitors < target:
                continue
            quarter = 4 * visitors // target
            if quarter > highest:
                highest = quarter
                out.append({"kind": "tourists", "who": (winner,), "turn": t,
                            "text": f"{r['name']} draws {round(visitors)}/{round(target)} tourists"})
        return out

    def races(self, turn: int, *, final=False, result: dict | None = None) -> list[dict]:
        """Use the same measures and tie breaks as the on-screen victory tracker."""
        def ratio(n, goal):
            return n / goal if n is not None and goal and goal > 0 else None

        rows = {}
        for p, r in self.turns[turn].items():
            if r["gone"] or not r["met"]:
                continue
            flying = r["launched"] or (r["distance"] or 0) > 0
            flight = ratio(r["distance"], r["goal"])
            # As in the tracker, arrivals outrank moving ships and then stopped or unconfirmed flights.
            movement = 2 if (flight or 0) >= 1 else int(flying and (r["speed"] or 0) > 0)
            rows[p] = {**r, "stage": 4 if flying else r["launches"], "movement": movement,
                       "flight": flight, "visits": ratio(r["tourists"], r["needed"]),
                       "religion": ratio(r["converted"], r["religionTarget"])}

        def best(key, *ties):
            def rank(p):
                return (*(-1 if rows[p][k] is None else rows[p][k] for k in (key, *ties)), -p)
            return max((p for p in rows if rows[p][key]), key=rank, default=None)

        out = []
        p = best("stage", "movement", "flight", "techs", "science")
        if p is not None:
            r = rows[p]
            if r["stage"] == 4:
                text = "Expedition launched"
                if r["distance"] is not None:
                    target = f"/{round(r['goal'])}" if r["flight"] is not None else ""
                    text = f"{round(r['distance'])}{target} ly"
                if r["speed"] == 0:
                    text += "  0 ly/t"
                    if r["flight"] is not None and 0 < r["flight"] < 1:
                        text += "  Stalled"
                elif r["speed"] is not None:
                    text += f"  +{round(r['speed'])} ly/t"
            elif r["spaceMilestone"]:
                text = f"{r['spaceMilestone']}  {r['launches']}/4"
            else:
                text = f"{r['launches']} of 4 launches"
            out.append(("SCIENCE", p, text))
        elif (p := best("techs", "science")) is not None:
            out.append(("SCIENCE", p, f"{rows[p]['techs']} technologies"))
        p = best("visits", "tourists", "civics", "culture")
        if p is not None:
            r = rows[p]
            text = f"{round(r['tourists'])}/{round(r['needed'])} tourists"
            if not final and 0 < (r["cultureTurns"] or 0) < 100:
                text += f"  ~{math.ceil(r['cultureTurns'])}t"
            out.append(("CULTURE", p, text))
        elif (p := best("civics", "culture")) is not None:
            out.append(("CULTURE", p, f"{rows[p]['civics']} civics"))
        if (p := best("religion", "faiths")) is not None:
            r = rows[p]
            cities = "" if r["faiths"] is None else f"{r['faiths']} cities  "
            out.append(("RELIGION", p, f"{cities}{r['converted']}/{r['religionTarget']} civs"))
        p = best("capitals", "city", "mil")
        if p is not None and rows[p]["capitals"] > 1:
            out.append(("DOMINATION", p, f"{rows[p]['capitals']} of {len(self.turns[turn])} capitals"))
        elif (p := best("mil")) is not None:
            out.append(("ARMY", p, f"strength {round(rows[p]['mil']):,}"))
        if result:
            out = self.with_result(out, turn, result)
        return [{"race": race, "name": self.turns[turn][p]["name"], "side": self.sides[p], "text": text} for race, p, text in out]

    def with_result(self, races: list[tuple], turn: int, result: dict) -> list[tuple]:
        """A final rankings export can still be a move behind the victory."""
        who, how = result["who"], result["how"]
        lane = "RELIGION" if how == "Religious" else how.upper()
        r = self.turns[turn][who]
        # Keep the real winning figures when available. Otherwise show the
        # separate count, e.g. cities following a faith, without guessing a
        # conversion count from the win (Series 5 Game 10 still read 8/10).
        value, goal, count, unit = {
            "SCIENCE": (r["distance"], r["goal"], r["techs"], "techs"),
            "CULTURE": (r["tourists"], r["needed"], r["civics"], "civics"),
            "RELIGION": (r["converted"], r["religionTarget"], r["faiths"], "cities"),
            "DOMINATION": (r["capitals"], len(self.turns[turn]), r["city"], "cities"),
        }.get(lane, (None, None, None, ""))
        index = next((i for i, (kind, _, _) in enumerate(races) if kind == lane), None)
        if index is not None and races[index][1] == who and goal and goal > 0 and value is not None and value >= goal:
            return races
        text = f"{count} {unit}  WON" if count else "WON"
        if index is None:
            # Four lines fit. The military comparison gives way to the result.
            if lane == "DOMINATION" or len(races) >= 4:
                races = [item for item in races if item[0] != "ARMY"][:3]
            return [*races, (lane, who, text)]
        races[index] = (lane, who, text)
        return races


#: How much an event tells about a game: a fall or a launch before a war, and a war before a new city.
WEIGHT = {"end": 9, "launch": 8, "take": 7, "tourists": 6, "wonder": 5, "faith": 5, "war": 4, "peace": 2, "city": 1}


def weight(item: dict) -> int:
    if item["kind"] == "war" and item["text"].endswith("eliminated"):
        return WEIGHT["end"]
    return WEIGHT.get(item["kind"], 0)


def told(news: list[dict], since: int, turn: int, most: int = 9, result: dict | None = None) -> list[dict]:
    """Rank enough events for the widest card. Each shorter cut still reads in chronological order."""
    hero = result["who"] if result else None
    routes = {"Science": "launch", "Religious": "faith", "Domination": "take", "Culture": "tourists"}
    route = routes.get(result["how"]) if result else None
    pool = {i: n for i, n in enumerate(news) if since < n["turn"] <= turn and weight(n) > 2}
    kept = {}
    counts = Counter()

    def priority(i):
        n = pool[i]
        kind, who = n["kind"], n["who"]
        # The founder is last in both founding and conversion reports. A lone
        # player in a city transfer is the player who lost the city.
        actor = who[-1:] if kind == "faith" else who[:1]
        own = hero is not None and hero in actor and (kind != "take" or len(who) > 1)
        milestone = own and kind == route
        founding = milestone and kind == "faith" and len(who) == 1
        # Keep eliminations. Otherwise give another type of event a chance
        # before filling the card with e.g. five first satellites.
        importance = weight(n)
        repeats = 0 if importance == WEIGHT["end"] else counts[kind]
        gap = min((abs(n["turn"] - e["turn"]) for e in kept.values()), default=0)
        return milestone, founding, importance + 3 * own - 2 * repeats, -repeats, n.get("stage", 0), gap, i

    while pool and len(kept) < most:
        i = max(pool, key=priority)
        n = pool.pop(i)
        kept[i] = {**n, "weight": most - len(kept)}
        counts[n["kind"]] += 1
    return [kept[i] for i in sorted(kept)]


def tally(news: list[dict], since: int, turn: int) -> dict:
    kinds = Counter(n["kind"] for n in news if since < n["turn"] <= turn and not n["text"].endswith("eliminated"))
    wars = sum(len(n["who"]) - 1 for n in news if since < n["turn"] <= turn and n["kind"] == "war" and len(n["who"]) > 1)
    return {**{k: kinds[k] for k in ("city", "take", "wonder")}, "war": wars}


def on_camera(runs: list[Path], spans: list[tuple[float, float]]):
    """(whose turn starts when, every move, when the other side moves), of the stretches that are shown."""
    def shown(at):
        return any(a - 1 <= at <= b for a, b in spans)
    begins, actions, rounds = [], [], set()
    for run in runs:
        for e in rows(run / "events.jsonl", "watch_seat_begin", "watch_action", "watch_round"):
            at = wall(e)
            if not shown(at):
                continue
            if e["kind"] == "watch_seat_begin":
                begins.append((at, e["pid"], e["turn"]))
            elif e["kind"] == "watch_action":
                actions.append((at, e["pid"], e.get("verb") or ""))
            else:
                rounds.add(at)
    return sorted(begins), actions, rounds


# ---------------------------------------------------------------- pictures and film

class Page:
    """The series panels or full-screen cards in a headless Chrome."""

    def __init__(self, template="series_board.html"):
        sys.path.insert(0, str(ROOT / "beta"))
        from headless import Chrome
        self.chrome = Chrome("series-video", "--hide-scrollbars", "--window-size=1920,1080", url=(HERE / template).as_uri())
        self.chrome.dev.call("Emulation.setDeviceMetricsOverride", {"width": 1920, "height": 1080, "deviceScaleFactor": 2, "mobile": False})
        until = time.time() + 30
        while not self.chrome.dev.evaluate("typeof draw === 'function' && document.readyState === 'complete'"):
            if time.time() > until:
                raise SystemExit("the panels' page did not open")
            time.sleep(0.1)

    def draw(self, shot: dict, path: Path) -> None:
        self.chrome.dev.evaluate(f"draw({json.dumps(shot)})")
        shown = self.chrome.dev.call("Page.captureScreenshot", {"format": "jpeg", "quality": 93})
        path.write_bytes(base64.b64decode(shown["data"]))

    def close(self) -> None:
        self.chrome.close()


class Highlights:
    """Keep board states until the end of the game tells us which clips to draw."""

    def __init__(self):
        self.shots = []

    def add(self, shot: dict, path: Path) -> None:
        # Freeze this instant. A later turn can change a town or a player's stats in place.
        self.shots.append((path, zlib.compress(json.dumps(shot).encode(), 1)))

    def paint(self, play: list[dict]) -> None:
        wanted = {picture for piece in play for _, picture, *_ in piece["panels"]}
        page = Page()
        try:
            # series_board.html carries the map and its width between calls to draw.
            # Replay the latest change to each tile, including those in skipped turns.
            updates, width = {}, 0
            for path, data in self.shots:
                if not wanted:
                    break
                shot = json.loads(zlib.decompress(data))
                width = shot.get("width") or width
                for plot in shot["plots"]:
                    updates[plot["x"], plot["y"]] = plot
                if str(path) in wanted:
                    page.draw({**shot, "plots": list(updates.values()), "width": width}, path)
                    wanted.remove(str(path))
                    updates.clear()
            if wanted:
                raise ValueError(f"missing highlight panel {min(wanted)}")
        finally:
            page.close()


def films_of(folder: Path) -> list[tuple[float, float, Path]]:
    """(first frame, last frame, file) of each film that was closed properly, in wall time."""
    found = []
    for side in sorted(folder.glob("[0-9][0-9].json")):
        made = json.loads(side.read_text())
        if side.with_suffix(".mp4").exists() and made.get("frames", 0) > 30:
            found.append((made["first_frame_wall"], made["first_frame_wall"] + made["duration_seconds"], side.with_suffix(".mp4")))
    return found


# Old and current handles in docs/SERIES.md refer to the same strategies. An export
# copies this file alone, so the roster of tools/strategy_roster.py is repeated here.
STRATEGIES = {"moonshot": ("MoonshotMaven", "MoonshotFactory"), "jack": ("JackOfAllTrades",),
              "tourist": ("TouristTrap", "CultureShock"), "siege": ("SiegeTheDay",),
              "holy": ("HolyRoller", "LeapOfFaith"), "swing": ("SwingVote",),
              "tally": ("RunUpTheScore",), "forward": ("ForwardSettle",), "foundry": ("HammerTime",)}
CARD_SECONDS = {"before": 6, "settings": 8, "lineup": 12, "recap": 12, "after": 10}


def series_history(ledger: str, series: int, game: int, score: tuple[int, int]) -> list | None:
    """Earlier results in this series, including games played on other machines or without a film."""
    roles = {name: key for key, handles in STRATEGIES.items() for name in handles}
    found = {}
    active = False
    for line in ledger.splitlines():
        if line.startswith("#"):
            active = line.strip() == f"### Series {series}"
        if not active or not line.startswith("|"):
            continue
        cells = [cell.strip() for cell in line.strip("| ").split("|")]
        if not cells[0].isdigit() or int(cells[0]) >= game:
            continue
        number = int(cells[0])
        winner = cells[-1].split(",")[0].split()
        how = re.search(r", (\w+), turn \d+", cells[-1])
        if (number in found or not winner or winner[0] not in ("CIVVIS", "RHAI")
                or not how or how[1] not in WINS.values()):
            return None
        role = roles.get(winner[-1]) if winner[0] == "CIVVIS" else None
        if winner[0] == "CIVVIS" and not role:
            return None
        found[number] = (winner[0], role, how[1])
    if set(found) != set(range(1, game)):
        return None
    prior = [found[i] for i in range(1, game)]
    totals = Counter(side for side, _, _ in prior)
    if (totals["CIVVIS"], totals["RHAI"]) != tuple(score):
        raise ValueError(f"Series {series} Game {game} score {score} disagrees with docs/SERIES.md")
    return prior


def game_roster(board: Board, logs: Path) -> None:
    """Supply missing identities only. Contact and map visibility still come from the observations."""
    seats = range(board.table.count)
    setup, stats = logs / "StartingPlayers.json", logs / "Player_Stats.csv"
    if not (setup.is_file() and stats.is_file()):
        return
    players = json.loads(setup.read_text())
    if sorted(p for p, _, _ in players) != list(seats):
        raise ValueError("incomplete or conflicting native starting seats")
    draw = {p: (leader, civ) for p, leader, civ in players}
    with stats.open(encoding="utf-8-sig", newline="") as source:
        rows = csv.reader(source, skipinitialspace=True)
        next(rows, None)
        for p in seats:
            row = next(rows, [])
            if len(row) < 2 or row[0] != "1" or row[1] != draw[p][1]:
                raise ValueError(f"native draw disagrees with first-turn statistics for seat {p}")
            for known, name in zip(board.who.get(p, ()), draw[p]):
                if known and known != name:
                    raise ValueError(f"native draw disagrees with the observed player in seat {p}")
    board.who.update(draw)


def war_log(board: Board, runs: list[Path]) -> dict[int, dict[tuple[int, int], list[bool]]] | None:
    """Use the completed game's own diplomacy history only in the movie.

    Require one uninterrupted log covering the draw through victory. With a
    restart or incomplete evidence keep using what the seats actually saw.
    """
    if not board.table.won or len(runs) != 1:
        return None
    logs = runs[0] / "game-logs"
    stats, history = logs / "Player_Stats.csv", logs / "DiplomacySummary.csv"
    if not stats.is_file() or not history.is_file():
        return None
    changes = {}
    active = set()
    count = board.table.count
    last = 0
    try:
        with stats.open(encoding="utf-8-sig", newline="") as source:
            players = csv.DictReader(source, skipinitialspace=True)
            for p in range(count):
                player = next(players)
                if player["Game Turn"] != "1" or not player["Player"] or player["Player"] != board.who[p][1]:
                    return None
        with history.open(encoding="utf-8-sig", newline="") as source:
            for row in csv.DictReader(source, skipinitialspace=True):
                turn = int(row["Game Turn"])
                if (not last and turn != 1) or turn < last or not row["Action"]:
                    return None
                last = turn
                if row["Action"] not in ("At War", "Peace"):
                    continue
                a, b = sorted((int(row["Initiator"]), int(row["Recipient"])))
                if not 0 <= a < b < count:
                    continue
                war = row["Action"] == "At War"
                if war == ((a, b) in active):
                    return None
                if war:
                    active.add((a, b))
                else:
                    active.remove((a, b))
                changes.setdefault(turn, {}).setdefault((a, b), []).append(war)
    except (csv.Error, KeyError, StopIteration, TypeError, ValueError):
        return None
    return changes if changes and last == board.table.won["turn"] else None


def player_rounds(path: Path, start: int) -> dict[int, list[dict]]:
    rounds = {}
    with path.open(encoding="utf-8-sig", errors="replace", newline="") as source:
        for row in csv.DictReader(source, skipinitialspace=True):
            try:
                turn = int(row["Game Turn"])
            except (KeyError, TypeError, ValueError):
                continue
            if turn >= start:
                rounds.setdefault(turn, []).append(row)
    return rounds


def world_cities(records: list[dict], majors: list[str], second_log: list[dict] | None) -> int | None:
    """All cities in a single round, including city-states outside the camera's view.

    The game writes the major seats first and Free Cities last. A film can
    end partway through a turn. Never divide by just the players seen so far.
    """
    names = [row.get("Player") for row in records]
    if second_log is not None and names != [row.get("Player") for row in second_log]:
        return None
    minors = names[len(majors):]
    if (not names or names[:len(majors)] != majors or names[-1] != "CIVILIZATION_FREE_CITIES"
            or not all(names) or len(set(minors)) != len(minors) or set(minors).intersection(majors)):
        return None
    try:
        counts = [int(row["Num Cities"]) for row in records]
    except (KeyError, TypeError, ValueError):
        return None
    return sum(counts) if min(counts) >= 0 else None


def field_reports(board: Board, runs: list[Path], events=()) -> dict[int, dict]:
    """Standings and the world city count for the finished film only.

    Player_Stats names a civilization, not a seat. Never attribute a row to one
    of two identical civilizations. A later save replaces the earlier attempt
    from the turn it begins, even when its statistics are incomplete.
    """
    if not board.table.won:
        return {}
    majors = [board.who.get(p, ("", ""))[1] for p in range(board.table.count)]
    if not all(majors):
        return {}
    seats = {civ: p for p, civ in enumerate(majors)}
    if len(seats) != len(majors):
        seats = {}  # A repeated civ still contributes to the world total.
    losses = {e["player"]: e["turn"] for _, _, e in events
              if e["kind"] == "defeat" and isinstance(e.get("turn"), int) and "player" in e}
    reports = {}
    for i, run in enumerate(runs):
        start = 1
        if i:
            begin = next(rows(run / "events.jsonl", "watch_seat_begin"), None)
            if not begin or not isinstance(begin.get("turn"), int):
                return {}
            start = begin["turn"]
            reports = {t: values for t, values in reports.items() if t < start}
        stats = run / "game-logs" / "Player_Stats.csv"
        if not stats.is_file():
            continue
        extra = stats.with_name("Player_Stats_2.csv")
        second_log = player_rounds(extra, start) if extra.is_file() else None
        for turn, group in player_rounds(stats, start).items():
            copies = Counter(row.get("Player") for row in group)
            seats_here = {}
            for row in group:
                seat = seats.get(row.get("Player"))
                if seat is None or copies[row["Player"]] != 1:
                    continue
                try:
                    prod, land, sea = (int(row[k]) for k in ("Production", "Land Units", "Naval Units"))
                except (KeyError, TypeError, ValueError):
                    continue
                if min(prod, land, sea) >= 0:
                    seats_here[seat] = (prod, land + sea)
            if seats_here:
                reports[turn] = {"field": seats_here}
            # A player defeated partway through a turn may already have a row.
            alive = [civ for p, civ in enumerate(majors) if p not in losses or losses[p] > turn or copies[civ]]
            total = world_cities(group, alive, None if second_log is None else second_log.get(turn, []))
            if total:
                reports.setdefault(turn, {})["cityTotal"] = total
    return reports


def record(results: list | None) -> dict | None:
    if results is None:
        return None
    return {"order": [side for side, _, _ in results],
            "agents": Counter(role for _, role, _ in results if role),
            **{side: Counter(how for winner, _, how in results if winner == side) for side in ("CIVVIS", "RHAI")}}


def card_data(board: Board, series: int, game: int, score: tuple[int, int], prior: list | None, *, preview=False) -> list[dict]:
    """The lobby can show only six slots on a ten-player board. Use the full draw in seat order."""
    table = board.table
    roster = []
    for seat in range(table.count):
        name, leader = board.civ(seat), board.leader(seat)
        if not name or name == "?" or not leader:
            raise ValueError(f"missing civilization or leader for seat {seat}")
        ours = seat in table.agents
        roster.append({"seat": seat, "civ": name, "leader": leader, "side": "CIVVIS" if ours else "RHAI",
                       "handle": table.handles.get(seat), "colors": board.colours.of(seat, *board.who[seat])})
    handles = {table.agents[p]: name for p, name in table.handles.items()}
    # A strategy that sits this game out goes by its current name, or by its old one
    # in a game from before the renaming.
    renamed = -1 if all(name == STRATEGIES[key][-1] for key, name in handles.items() if key in STRATEGIES) else 0
    agents = {key: handles.get(key, names[renamed]) for key, names in STRATEGIES.items()
              if key in handles or any(role == key for _, role, _ in prior or [])}
    common = dict(series=series, game=game, roster=roster, agents=agents, levels=table.levels, rival=table.rival,
                  map=f"{table.size} {table.map}", speed=table.speed, turns=table.turns, revision=table.revision,
                  ffa=table.ffa, diplomatic=not table.no_diplomacy)
    cards = [dict(common, kind="before", score=score, record=record(prior)),
             dict(common, kind="settings"), dict(common, kind="lineup")]
    if table.won and not preview:
        who, how = table.won["who"], table.won["how"]
        winner = roster[who]
        side = winner["side"]
        result = [side, winner["handle"], winner["civ"], f"{how} victory", f"Turn {table.won['turn']}"]
        updated = None if prior is None else prior + [(side, table.agents.get(who), how)]
        after = (score[0] + (side == "CIVVIS"), score[1] + (side == "RHAI"))
        cards.append(dict(common, kind="after", score=after, record=record(updated),
                          winner=side, result="   /   ".join(part for part in result if part)))
    return cards


def halved(spans: list[tuple[float, float]], moments: list[float]) -> list[tuple[float, float]]:
    """The spans, cut in two where a card goes in."""
    for moment in moments:
        spans = [part for a, b in spans for part in (((a, moment), (moment, b)) if a + 1 / FPS < moment < b - 1 / FPS else ((a, b),))]
    return spans


def with_cards(made: list[dict], cards: list[tuple[float, dict]]) -> list[dict]:
    """The film's pieces with a full-screen card before the first one that starts at each moment or later."""
    for moment, card in cards:
        i = next((i for i, piece in enumerate(made) if piece.get("wall", -1) >= moment - 1 / FPS), None)
        if i is not None:
            made = made[:i] + [card] + made[i:]
    return made


#: How much a move is worth seeing. A battle beats a sermon, and a sermon beats a march.
WORTH = {"ATTACK": 3.0, "AIR_ATTACK": 3.0, "RANGE_ATTACK": 2.0, "FOUND_CITY": 3.0, "ACTIVATE_GREAT_PERSON": 2.0, "SPREAD_RELIGION": 1.0,
         "LAUNCH_INQUISITION": 2.0, "FORM_ARMY": 1.0, "FORM_CORPS": 1.0, "CONTRIBUTE_PROJECT": 1.0, "SPY_DISRUPT_ROCKETRY": 2.0}
CLIP, HIGHLIGHTS, FINALE = 22.0, 720.0, 75.0


def highlights(begins: list[tuple[float, int, int]], actions: list[tuple[float, int, str]], news: list[dict],
               spans: list[tuple[float, float]], gaps=()) -> list[tuple[float, float]]:
    """The stretches of film worth a short video: about 12 minutes from the whole game, and its finish.

    Each CIVVIS player's turn gets the best 22 seconds it has. The turns that tell the most are taken, a few
    from every 25 turns so that the story has no holes, and not the same player's time after time.
    """
    # Keep the opening and ending intact. In between, a shot that was
    # actually filmed beats the list of orders from a camera interruption.
    interrupted = [(a, b) for a, b in gaps if b - a >= 5]
    last = spans[-1][1]
    offers = []
    for i, (start, seat, turn) in enumerate(begins):
        end = min(begins[i + 1][0] if i + 1 < len(begins) else last, start + 240, last - FINALE)
        if end - start < 6:
            continue
        told_here = [(max(start, n["at"] - 3), 4.0 * weight(n)) for n in news if start <= n["at"] <= end and seat in n["who"] and weight(n) > 4]
        moves = [(at, WORTH[verb]) for at, who, verb in actions if who == seat and start <= at < end and verb in WORTH]
        starts = [max(start, at - 5) for at, _ in told_here + moves]
        filmed = [a for a in starts if not any(a < hi and min(end, a + CLIP) > lo for lo, hi in interrupted)]
        if not filmed:
            continue

        def value(a):
            return sum(w for at, w in told_here if a <= at <= a + CLIP) + min(16.0, sum(w for at, w in moves if a <= at <= a + CLIP))

        begin = max(filmed, key=value)
        offers.append((value(begin), begin, min(end, begin + CLIP), seat, (turn - 1) // RECAPS))
    parts = {part for *_, part in offers}
    most = max(3, round(HIGHLIGHTS / CLIP / max(1, len(parts))))
    taken: list[tuple[float, float, float, int, int]] = []
    for offer in sorted(offers, key=lambda o: (-o[0], o[1])):
        here = [o for o in taken if o[4] == offer[4]]
        if len(here) < most and sum(o[3] == offer[3] for o in here) < max(2, most // 2):
            taken.append(offer)
    picked = [(spans[0][0], spans[0][0] + CLIP)] + [(a, b) for _, a, b, _, _ in taken] + [(last - FINALE, last)]
    out = []
    for a, b in sorted(picked):                                        # the waits inside a clip stay cut
        for left, right in spans:
            lo, hi = max(a, left, out[-1][1] if out else 0), min(b, right)
            if hi - lo > 1:
                out.append((lo, hi))
    return out


def card_pieces(folder: Path, cards: list[dict]) -> tuple[list, list]:
    opening, closing = [], []
    for card in cards:
        kind = card["kind"]
        reel = closing if kind == "after" else opening
        reel.append({"still": str(folder / f"{kind}.jpg"), "from": 0, "to": CARD_SECONDS[kind], "panels": []})
    return opening, closing


def draw_cards(folder: Path, cards: list[dict]) -> tuple[list, list]:
    page = Page("series_cards.html")
    try:
        for card in cards:
            page.draw(card, folder / f"{card['kind']}.jpg")
    finally:
        page.close()
    return card_pieces(folder, cards)


def draw_recaps(folder: Path, recaps: list[tuple[float, dict]], reports: dict[int, dict] | None = None) -> list[tuple[float, dict]]:
    """Each recap card as a piece, with the moment it goes before."""
    if not recaps:
        return []
    out, page = [], Page("series_cards.html")
    try:
        for at, card in recaps:
            # A victory on a recap turn needs both pictures, at different times.
            prefix = "recap-final" if card.get("over") else "recap"
            picture = folder / f"{prefix}-{card['turn']}.jpg"
            total = (reports or {}).get(card["turn"] - 1, {}).get("cityTotal")
            page.draw({**card, "cityTotal": total}, picture)
            out.append((at, {"still": str(picture), "from": 0, "to": CARD_SECONDS["recap"], "panels": []}))
    finally:
        page.close()
    return out


def chaptered(marks: list[tuple[float, str]], first: list[tuple[float, str]]) -> list[tuple[float, str]]:
    chapters = list(first)
    for at, name in marks:
        if not chapters or at - chapters[-1][0] >= 10:               # YouTube's shortest chapter
            chapters.append((at, name))
        elif at < 10:
            chapters[-1] = (chapters[-1][0], f"{chapters[-1][1]} and {name[0].lower()}{name[1:]}")
    return chapters


def mix(work: Path, made: list[dict], video: Path, mbps: float, *, one_copy: bool = False, waiting=None) -> dict:
    """The pieces as one file at `video`."""
    length = sum(piece["to"] - piece["from"] for piece in made)
    partial = work / "video.mp4"
    plan = work / ("plan.json" if mbps == MBPS else "plan-highlights.json")
    spec = {"out": str(partial), "fps": FPS, "mbps": mbps, "pieces": made}
    if waiting and any(waiting.values()):
        spec["waiting"] = waiting
    if one_copy:
        if __package__:
            from .series_faststart import finish
        else:
            from series_faststart import finish
        spec["oneCopy"] = True
    plan.write_text(json.dumps(spec))
    say(f"mixing {len(made)} pieces, {clock(length)} of video")
    mixed = subprocess.run(["nice", str(mixer()), str(plan)], stdout=subprocess.PIPE, text=True)
    if mixed.returncode:
        raise SystemExit("the mixer failed; the film and the panels are as they were")
    done = json.loads(mixed.stdout.splitlines()[-1])
    if abs(done["seconds"] - length) > 1:
        raise SystemExit(f"the video is {done['seconds']} s long and should be {length:.1f} s")
    if one_copy:
        say("Moving the index and checking the encoded frames")
        finish(work)
    video.parent.mkdir(parents=True, exist_ok=True)
    shutil.move(str(partial), str(video))
    for left in work.glob("video.mp4.*"):                            # the writer's own copy, as large as the video
        left.unlink()
    return done


def mixer() -> Path:
    """series_mix.swift, built the first time it is needed."""
    source = HERE / "series_mix.swift"
    built = HOME / "bin" / f"series-mix-{hashlib.sha256(source.read_bytes()).hexdigest()[:12]}"
    if not built.exists():
        built.parent.mkdir(parents=True, exist_ok=True)
        partial = built.with_name(built.name + ".part")
        made = subprocess.run(["/usr/bin/swiftc", "-swift-version", "5", "-O", str(source), "-o", str(partial)], capture_output=True, text=True)
        if made.returncode:
            raise SystemExit(f"the mixer does not build: {made.stderr.strip()[-800:]}")
        partial.replace(built)
    return built


def clock(seconds: float) -> str:
    hours, rest = divmod(int(seconds), 3600)
    return f"{hours}:{rest // 60:02d}:{rest % 60:02d}" if hours else f"{rest // 60}:{rest % 60:02d}"


def describe(title: str, args, table: Table, board: Board, chapters: list[tuple[float, str]], after: tuple[int, int], interruptions=(), short=False) -> str:
    before = args.score
    ours = []
    for p in table.seats:
        goal = table.opening_goals[p]
        plan = f", initially pursuing a {goal} victory" if goal else ""
        ours.append(f"- {table.players[p]}{plan}  ·  {board.civ(p)}, {board.leader(p)}")
    theirs = [f"- {table.players[p]}  ·  {board.civ(p)}, {board.leader(p)}" for p in range(table.count) if p not in table.seats]
    lines = [title, "", f"Game {args.game} opens with the series at CIVVIS {before[0]} – {before[1]} RHAI.",
             f"{table.count} civilizations, each for itself. The winner earns one point for its mod.", "",
             "CIVVIS, in Hot Seat's human slots", *ours, f"CIVVIS build {table.revision}", "",
             f"RomanHoliday's AI Rework (RHAI {table.rival} Beta), in the computer's slots", *theirs, "",
             f"Gathering Storm  ·  {table.size} {table.map}  ·  {table.speed} speed  ·  {table.turns} turns",
             "All settings: https://civvis.ai/github/blob/main/docs/SERIES.md", "",
             "CIVVIS plays without bonuses. RHAI plays with the game's bonuses for its level and the mod's own.",
             *(["This is the short version. The full game is a separate video."] if short else []),
             "The map combines what the CIVVIS players could see. No player sees these video panels.",
             "Starred columns use the previous turn’s production and land plus naval unit counts (L+S) from the game log. "
             "The editor adds them after play ends.",
             "Under the map are the goal, plan and reasons that the CIVVIS player on camera wrote down while it played.",
             "Every 25 turns a card shows the trends, the ranking and what has happened since the last one.",
             "City shares (≈) compare current counts with the previous turn’s world total, including city-states and Free Cities. "
             "Dashes mean a reading is unavailable. "
             "Science shows completed space projects, then light-years traveled and speed per turn.", "", "Chapters",
             *(f"{clock(at)} {name}" for at, name in chapters), "", "CIVVIS  ·  https://civvis.ai", ""]
    if interruptions:
        label = "turn" if len(interruptions) == 1 else "turns"
        lines += [f"The camera held a frame during some moves on {label} " + ", ".join(map(str, interruptions)) + ". "
                  "The panels show the recorded orders during these gaps.", ""]
    if table.won and not getattr(args, "minutes", None):
        w = table.won
        lines += ["Game result (spoiler)", f"{table.players[w['who']]}, playing {board.civ(w['who'])}, won a {w['how']} victory on turn {w['turn']}.",
                  f"Series after game {args.game}  ·  CIVVIS {after[0]} – {after[1]} RHAI", ""]
    return "\n".join(lines)


def editions(table: Table, args, out: Path) -> list[tuple[bool, str, Path]]:
    """Choose the requested cuts. Check both movies and their notes before writing either."""
    jobs = []
    for short in (False, True):
        if args.only and args.only != ("highlights" if short else "full"):
            continue
        if short and (not table.won or args.minutes):
            continue
        title = table.title(args.series, args.game, short=short)
        path = out / f"{title}{' (first minutes)' if args.minutes else ''}.mp4"
        if not args.minutes:
            for old in (path, path.with_suffix(".txt")):
                if old.exists():
                    raise SystemExit(f"{old} is there already: move it away to make it again")
        jobs.append((short, title, path))
    if not jobs:
        raise SystemExit("highlights need a finished game without --minutes")
    return jobs


def prepare_video(work: Path, spans: list[tuple[float, float]], *, one_copy: bool, highlights=False, cards=(), recaps=0) -> None:
    """Check the staging volume before replacing the previous panels."""
    seconds = sum(b - a for a, b in spans)
    mbps = MBPS
    if highlights:
        # Charge every planned card, including the final recap. The short
        # edition runs at twice the full game's bitrate.
        seconds += sum(CARD_SECONDS[c["kind"]] for c in cards) + recaps * CARD_SECONDS["recap"]
        mbps *= 2
    need = 3e9 + (1.2 if one_copy else 2) * seconds * mbps * 1e6 / 8
    # A continuation can be the first run with a film.
    volume = work.parent if work.parent.is_dir() else work.parent.parent
    if shutil.disk_usage(volume).free < need:
        raise SystemExit(f"this video needs {need / 1e9:.1f} GB free")
    shutil.rmtree(work, ignore_errors=True)
    work.mkdir(parents=True)


def main() -> int:
    ask = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ask.add_argument("tags", nargs="+", metavar="TAG")
    ask.add_argument("--series", type=int, required=True)
    ask.add_argument("--game", type=int, required=True)
    ask.add_argument("--score", required=True, type=lambda s: tuple(map(int, re.fullmatch(r"(\d+)-(\d+)", s).groups())), help="the series before this game, CIVVIS first: 3-3")
    ask.add_argument("--rival", help="RHAI's release, such as v5.224, when the run does not say it")
    ask.add_argument("--films", type=Path, default=HOME / "films")
    ask.add_argument("--runs", type=Path, default=HOME / "hotseat")
    ask.add_argument("--out", type=Path, help="the folder for the video (default: Desktop/Series N)")
    ask.add_argument("--minutes", type=float, help="only the first minutes, to look at")
    ask.add_argument("--keep", action="store_true", help="keep the panels' pictures")
    ask.add_argument("--one-copy", action="store_true", help="finish the MP4 in place in the scratch folder")
    ask.add_argument("--only", choices=("full", "highlights"), help="make only one of the two videos")
    args = ask.parse_args()

    tags = list(args.tags)
    if len(tags) == 1:
        tags += sorted((r.name for r in args.runs.glob(f"{tags[0]}-cont*") if (r / "summary.json").exists()), key=lambda name: int(name.rsplit("cont", 1)[1]))
    runs = [args.runs / tag for tag in tags]
    table = Table(runs, args.rival)
    board = Board(table)
    title = table.title(args.series, args.game)
    films = {tag: films_of(args.films / tag) for tag in tags}
    if not any(films.values()):
        raise SystemExit(f"no film of {tags[0]} under {args.films}")
    say(title)

    events, spans, pending = timeline(table, tags, runs)
    for _, _, event in events:
        board.introduce(event)
    game_roster(board, runs[0] / "game-logs")
    board.treaties = war_log(board, runs)
    reports = field_reports(board, runs, events)
    if args.minutes:
        stop = spans[0][0] + args.minutes * 60
        spans = [(a, min(b, stop)) for a, b in spans if a < stop]

    gaps, frozen, changes, brief = camera(runs, films, spans)
    spans, covered_times = trim_handovers(spans, pending, films, changes, brief)
    interruptions = sorted({order["turn"] for group in (changes, brief) for at, log in group.items()
                            if log and at <= spans[-1][1] for order in log})
    if interruptions:
        say("Showing orders during intermittent filming on turns", *interruptions)
    work = args.films / tags[0] / "video"
    out = work if args.minutes else args.out or Path.home() / "Desktop" / f"Series {args.series}"
    jobs = editions(table, args, out)
    selected = Highlights() if args.only == "highlights" else None
    if not selected:
        prepare_video(work, spans, one_copy=args.one_copy)
    ledger = ROOT / "docs/SERIES.md"
    prior = series_history(ledger.read_text() if ledger.exists() else "", args.series, args.game, args.score)
    if prior is None:
        say("The earlier results are incomplete. Showing the supplied series record without a breakdown.")
    cards = card_data(board, args.series, args.game, args.score, prior, preview=bool(args.minutes))
    after = cards[-1].get("score", args.score)
    common = {"title": f"Game {args.game}", "series": args.series}

    logs = [run / "game-logs" for run in runs]
    wonders = wonder_keys(events)
    if all((folder / "City_BuildQueue.csv").exists() for folder in logs):
        first = {}
        for folder in logs:
            for made_one in finished(folder, wonders):
                first.setdefault(made_one[3], made_one)
        board.built = sorted(first.values(), key=lambda w: w[0])
    else:
        board.names = inferred(events, table.count, wonders)
    minds = Minds(tags, runs, table.seats)
    begins, actions, rounds = on_camera(runs, spans)
    turns = {at: (seat, turn) for at, seat, turn in begins}
    story = Story({p: "CIVVIS" if p in table.seats else "RHAI" for p in range(table.count)})
    recaps: list[tuple[float, dict]] = []
    about = {"series": args.series, "game": args.game, "speed": table.speed, "ffa": table.ffa, "diplomatic": not table.no_diplomacy, "turns": table.turns}

    steps, panels, first_at, began = dict(boards(events)), [], {}, time.time()
    hold_turns = {}
    moments = sorted(steps.keys() | changes.keys() | brief.keys() | turns.keys() | rounds)
    page = None if selected else Page()
    try:
        def put(at: float, shot: dict) -> None:
            path = work / f"{len(panels):05d}.jpg"
            # The current turn can include rows written after this picture.
            panel = {**common, "score": args.score, **shot, **reports.get(shot["turn"] - 1, {})}
            if selected:
                selected.add(panel, path)
            else:
                page.draw(panel, path)
            if shot.get("orders") or shot.get("notices"):
                hold_turns[str(path)] = {order["turn"] for k in ("orders", "notices") for order in shot.get(k) or []}
            panels.append({"wall": at, "picture": str(path), "orders": shot.get("orders") is not None})
        waiting = set(table.seats)                                   # the first picture has every CIVVIS seat's board
        early_captions = {}
        orders = notices = mind = None
        for at in moments:
            # Even a short preview needs the same first complete board as the film.
            if at > spans[-1][1] and panels:
                break
            if at in changes:
                orders = changes[at]
            if at in brief:
                notices = brief[at]
            if at in turns:
                seat, turn = turns[at]
                mind = minds.on(seat, turn, board.civ(seat), table.handles[seat])
            elif at in rounds:
                mind = {"others": [p for p in range(table.count) if p not in table.seats and p not in board.gone]}
            board.at = at
            for seat, event in steps.get(at, []):
                board.take(seat, event)
                if event["kind"] == "state":
                    waiting.discard(seat)
            if waiting:
                if at in changes or at in brief or at in turns or at in rounds:
                    early_captions[at] = {"orders": orders, "notices": notices, "mind": mind}
                continue
            new = board.turn not in first_at
            first_at.setdefault(board.turn, at)
            shot = board.shot()
            if not panels:
                for when, panel in opening_panels(spans[0][0], at, shot, early_captions):
                    put(when, panel)
            story.note(shot)
            if new and board.turn % RECAPS == 0:
                recaps.append((at, {**about, **story.recap(board.turn, board.turn - RECAPS, board.news)}))
            put(at, {**shot, "orders": orders, "notices": notices, "mind": mind})
            if len(panels) % 100 == 0:
                say(f"{len(panels)} of about {len(moments)} panels, turn {board.turn}, {(time.time() - began) / len(panels):.2f} s each")
        if not panels:
            raise SystemExit(f"missing opening board for seats {sorted(waiting)}")
        if table.won and not args.minutes and table.won["at"] < spans[-1][1]:
            board.settle_wars(table.won["turn"])
            w, last = table.won, board.shot()
            for row in last["rows"]:
                row["won"] = row["id"] == w["who"]
            put(max(w["at"], panels[-1]["wall"]), {**last, "turn": w["turn"], "score": after, "victory": w["how"], "mind": mind,
                "over": f"{board.civ(w['who'])} wins a {w['how']} victory on turn {w['turn']}"})
            recaps.append((float("inf"), {**about, **story.recap(w["turn"], 0, board.news, result=w), "over": True}))
    finally:
        if page:
            page.close()
    say(f"{len(panels)} panels in {time.time() - began:.0f} s")

    reels = sorted(film for found in films.values() for film in found)
    clips = highlights(begins, actions, board.news, spans, gaps + frozen) if any(short for short, _, _ in jobs) else []
    if selected:
        # This pass has kept the shots in memory. No pictures have been
        # written yet, and only now do we know which clips will play.
        prepare_video(work, clips, one_copy=args.one_copy, highlights=True, cards=cards, recaps=len(recaps))
    opening, closing = draw_cards(work, cards)
    recaps = draw_recaps(work, recaps, reports)
    whole = [card for at, card in recaps if at == float("inf")]           # how the game went, before the closing record
    recaps = [(at, card) for at, card in recaps if at != float("inf")]
    first_at[min(first_at)] = spans[0][0]

    def marks(made):
        """The chapters. A recap card belongs to the turn it opens."""
        cards = {at for at, _ in recaps}
        found = [(video_time(made, at) - (CARD_SECONDS["recap"] if at in cards else 0), f"Turn {turn}")
                 for turn, at in sorted(first_at.items()) if turn == 1 or turn % RECAPS == 0]
        if table.won and not args.minutes:
            found.append((video_time(made, table.won["at"]), "The finish"))
        return found

    # A viewer can start with either cut. Keep the same series record, settings,
    # complete starting lineup and result. Only the gameplay selection changes.
    saved = []
    intro = [(0.0, "Series record and setup"), (CARD_SECONDS["before"] + CARD_SECONDS["settings"], "Starting lineup")]
    for short, heading, video in jobs:
        shown = clips if short else spans
        play = pieces(halved(shown, [at for at, _ in recaps]), reels, panels, gaps)
        if selected:
            selected.paint(play)
        made = opening + with_cards(play, recaps) + whole + closing
        chapters = chaptered(marks(made), intro)
        done = mix(work, made, video, 2 * MBPS if short else MBPS, one_copy=args.one_copy,
                   waiting=None if short or args.minutes else covered_times)
        holds = sorted({t for piece in play for _, picture, *_ in piece["panels"] for t in hold_turns.get(picture, ())})
        notes = describe(heading, args, table, board, chapters, after, holds if short else interruptions, short=short)
        video.with_suffix(".txt").write_text(notes, encoding="utf-8")
        saved.append((video, sum(piece["to"] - piece["from"] for piece in made), done))
    if not args.keep and not args.minutes:
        shutil.rmtree(work)
    for path, length, done in saved:
        say(f"{path}  ({clock(length)}, {path.stat().st_size / 1e9:.1f} GB, mixed in {done['took'] / 60:.0f} min)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
