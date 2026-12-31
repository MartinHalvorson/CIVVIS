#!/usr/bin/env python3
"""Make the 4K video of a filmed series game (docs/SERIES.md), on any Mac with Chrome and Xcode's tools.

    python3 tools/recording/series_video.py TAG --series 5 --game 7 --score 3-3

`--score` is the series before this game, CIVVIS first. The film is what film_table.py made
(`~/civvis-civ6-runs/films/TAG/`), the panels come from the run (`~/civvis-civ6-runs/hotseat/TAG/`).
A game that went on from a save has more runs: `TAG-cont1` and so on are found, others are named
after TAG in the order they were played. `--minutes 5` makes only the first minutes, to look at.

It opens with the series record, game settings and lineup. Around the recorded game are the map,
latest events, victory tracker and standings, as the five CIVVIS seats together know them. Stretches
in which nothing is played are cut short. The description, with chapters, is saved beside it.
Nothing is uploaded, and the film stays where it is.
"""
from __future__ import annotations

import argparse
import ast
import base64
import hashlib
import json
import re
import shutil
import subprocess
import sys
import time
from collections import Counter
from datetime import datetime
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
HOME = Path.home() / "civvis-civ6-runs"
FPS, MBPS = 30, 8
#: A wait longer than this many seconds is cut down to it.
KEEP = 4.0
#: Boards closer together than this many seconds are one picture.
NEAR = 1.5
#: Longest time to keep after a victory, and the default when the log does not say.
OPENING, ENDING = 90.0, 14.0
LEVELS = {"SETTLER": 1, "CHIEFTAIN": 2, "WARLORD": 3, "PRINCE": 4, "KING": 5, "EMPEROR": 6, "IMMORTAL": 7, "DEITY": 8}
WINS = {"VICTORY_TECHNOLOGY": "Science", "VICTORY_CONQUEST": "Domination", "VICTORY_RELIGIOUS": "Religious",
        "VICTORY_CULTURE": "Culture", "VICTORY_DIPLOMATIC": "Diplomatic", "VICTORY_SCORE": "Score"}
ERAS = ["Ancient", "Classical", "Medieval", "Renaissance", "Industrial", "Modern", "Atomic", "Information", "Future"]
LAUNCHES = {"PROJECT_LAUNCH_EARTH_SATELLITE", "PROJECT_LAUNCH_MOON_LANDING", "PROJECT_LAUNCH_MARS_BASE", "PROJECT_LAUNCH_EXOPLANET_EXPEDITION"}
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


def brief_holds(gaps, actions):
    """Keep the full-size film during a short hold. Put affected orders in the news for four seconds."""
    holds = iter(sorted((a, b) for a, b in gaps if b - a < 5))
    current = next(holds, None)
    recent, changes = [], {}
    for at, event in sorted(actions, key=lambda row: row[0]):
        while current and at >= current[1]:
            current = next(holds, None)
        if current is None:
            break
        if at < current[0]:
            continue
        if recent and at > last + 4:
            changes[last + 4] = None
            recent = []
        recent.append({k: event.get(k) for k in ("pid", "turn", "text")})
        changes[at] = recent[-5:]
        last = at
    if recent:
        changes[last + 4] = None
    return changes


def camera(runs, films, spans):
    """Check actual picture times. A static menu or quiet pause needs no commentary."""
    gaps, changes, brief = [], {}, {}
    for run in runs:
        missing = []
        for start, end, path in films[run.name]:
            until = min(end, spans[-1][1]) - start
            if until >= 0.75:
                times = json.loads(subprocess.check_output([mixer(), "--gaps", path, str(until)]))
                missing.extend((start + a, start + b) for a, b in times)
        if missing:
            gaps.extend(missing)
            actions = [(wall(e), e) for e in rows(run / "events.jsonl", "watch_action") if e.get("text") and isinstance(e.get("turn"), int)]
            kept = [(t, e) for t, e in actions if any(a <= t < b for a, b in spans)]
            changes.update(camera_changes([(a, b) for a, b in missing if b - a >= 5], kept))
            brief.update(brief_holds(missing, kept))
    return gaps, changes, brief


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

    def title(self, series: int, game: int) -> str:
        (ours, prince), (theirs, emperor) = self.levels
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
        self.gone: set[int] = set()
        self.turn = self.width = 0
        self.tech_total = self.civic_total = 0

    def introduce(self, event: dict) -> None:
        """Names are known from the start here; what a player does is shown once a seat has met it."""
        # The host reveals the end of the tree late. Keep the scale fixed
        # across the movie without sharing a player's discoveries in advance.
        self.tech_total = max(self.tech_total, len(event.get("research_tree") or []))
        self.civic_total = max(self.civic_total, len(event.get("civic_tree") or []))
        if event["kind"] == "seat":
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

    def tell(self, kind: str, text: str) -> None:
        self.news.append({"turn": self.turn, "kind": kind, "text": text})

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
                self.tell("war", f"{self.civ(event['player'])} is eliminated")
        elif event["kind"] == "state":
            self.look(seat, event)

    def look(self, seat: int, event: dict) -> None:
        self.turn = max(self.turn, event.get("turn") or 0)
        self.state[seat] = event
        own = {(c["x"], c["y"]) for c in event.get("cities") or []}
        for at in [at for at, town in self.towns.items() if town["o"] == seat and at not in own]:
            self.lost[at] = self.towns.pop(at)
        for city in event.get("cities") or []:
            self.town(seat, city)
        for rival in event.get("rivals") or []:
            player = rival["player"]
            if player not in self.table.seats:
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
                self.tell("take", f"{self.civ(town['o'])} loses {town['name']}")
        for faith in event.get("religions") or []:
            self.founder(faith.get("founder"), faith.get("type"))
        wars = set()
        for s, state in self.state.items():
            for rival in state.get("rivals") or []:
                if rival.get("at_war"):
                    wars.add(tuple(sorted((s, rival["player"]))))
                if rival["player"] not in self.table.seats:
                    wars |= {tuple(sorted((rival["player"], o))) for o in rival.get("at_war_with") or []
                             if o < self.table.count and o not in self.table.seats}
        wars = {pair for pair in wars if not self.gone.intersection(pair)}
        if self.wars is not None:
            for a, b in sorted(wars - self.wars):
                self.tell("war", f"War: {self.civ(a)} and {self.civ(b)}")
            for a, b in sorted(p for p in self.wars - wars if not self.gone.intersection(p)):
                self.tell("peace", f"Peace: {self.civ(a)} and {self.civ(b)}")
        self.wars = wars

    def town(self, owner: int, city: dict) -> None:
        at = (city["x"], city["y"])
        had = self.towns.get(at) or self.lost.pop(at, None)
        self.towns[at] = {"x": at[0], "y": at[1], "o": owner, "name": city.get("name") or "", "pop": city.get("pop") or 0,
                          "cap": bool(city.get("capital")), "faith": city.get("religion"),
                          "seat_of": city.get("original_owner") if city.get("original_capital") else None}
        major = owner < self.table.count
        if had is None:
            if self.turn > 1 and major and not city.get("capital") and (city.get("pop") or 9) <= 2:
                self.tell("city", f"{self.civ(owner)} founds {city.get('name')}")
        elif had["o"] != owner and not had.get("told"):
            name, loser = city.get("name"), self.civ(had["o"])
            if major:
                self.tell("take", f"{self.civ(owner)} takes {name}" + (f" from {loser}" if loser != name else ""))
            elif had["o"] < self.table.count:
                self.tell("take", f"{loser} loses {name}")

    def wonder(self, player: int, total: int) -> None:
        if total > self.wonders.get(player, total):
            self.tell("wonder", f"{self.civ(player)} completes a wonder ({total} in all)")
        self.wonders[player] = max(total, self.wonders.get(player, 0))

    def founder(self, player: int | None, religion: str | None) -> None:
        if religion and player is not None and 0 <= player < self.table.count and player not in self.faith:
            self.faith[player] = religion
            if self.turn > 1:
                self.tell("faith", f"{self.civ(player)} founds {religion.replace('RELIGION_', '').replace('_', ' ').title()}")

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
                "launches": len(LAUNCHES.intersection(projects)) if projects is not None else None,
                "launched": "PROJECT_LAUNCH_EXOPLANET_EXPEDITION" in (projects or []),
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
        units = [{"x": u["x"], "y": u["y"], "o": seat} for seat, state in self.state.items() for u in state.get("units") or []]
        seen = {(owner["player"], u["id"]): {"x": u["x"], "y": u["y"], "o": owner["player"]}
                for state in self.state.values() for owner in (state.get("rivals") or []) + (state.get("minors") or [])
                if owner["player"] not in self.table.seats for u in owner.get("units") or []}
        era = max([state.get("world_era") or 0 for state in self.state.values()] or [0])
        # Never turn a fraction of the map into a world percentage. Until every live
        # major has a city count the tracker shows raw numbers without percentages.
        alive = [r["city"] for r in table if not r["gone"]]
        minor_cities = sum(t["o"] in self.minors for t in self.towns.values())
        total = sum(alive) + minor_cities if alive and None not in alive else None
        return {"turn": self.turn, "max": self.table.turns, "era": f"{ERAS[min(era, len(ERAS) - 1)]} Era", "width": self.width, "plots": plots,
                "cityTotal": total, "diplomatic": not self.table.no_diplomacy,
                "techTotal": self.tech_total, "civicTotal": self.civic_total,
                "wars": [[self.civ(a), self.civ(b)] for a, b in sorted(self.wars or ())], "news": self.news[-5:][::-1], "over": None,
                "rows": table, "units": units + list(seen.values()), "cities": [dict(t, minor=t["o"] >= self.table.count) for t in self.towns.values()],
                "colors": {**{p: minor for p in self.minors}, **{r["id"]: r["colors"] for r in table}}}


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


def read(table: Table, tags: list[str], runs: list[Path]):
    """The seats' boards in order, and the stretches to show: each run up to the turn its successor plays again."""
    begins = {tag: [(wall(e), e["turn"]) for e in rows(run / "events.jsonl", "watch_seat_begin")] for tag, run in zip(tags, runs)}
    events, spans = [], []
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
        if effects:
            # If the recording ends mid-turn, keep the last move through
            # its aftermath, stopping where a continuation takes over.
            last = min(until, max(effects) + KEEP / 2)
            if last > max(busy, default=0):
                busy.append(last)
            busy.extend(effects)
        spans += lively(busy)
        events += [(wall(e), -1, e) for e in rows(run / "events.jsonl", "defeat") if wall(e) < until]
    return sorted(events, key=lambda row: row[0]), spans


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


def films_of(folder: Path) -> list[tuple[float, float, Path]]:
    """(first frame, last frame, file) of each film that was closed properly, in wall time."""
    found = []
    for side in sorted(folder.glob("[0-9][0-9].json")):
        made = json.loads(side.read_text())
        if side.with_suffix(".mp4").exists() and made.get("frames", 0) > 30:
            found.append((made["first_frame_wall"], made["first_frame_wall"] + made["duration_seconds"], side.with_suffix(".mp4")))
    return found


# Old and current handles in docs/SERIES.md refer to the same strategies.
STRATEGIES = {"moonshot": ("MoonshotMaven", "MoonshotFactory"), "jack": ("JackOfAllTrades",),
              "tourist": ("TouristTrap", "CultureShock"), "siege": ("SiegeTheDay",),
              "holy": ("HolyRoller", "LeapOfFaith"), "swing": ("SwingVote",)}
CARD_SECONDS = {"before": 6, "settings": 8, "lineup": 12, "after": 10}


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
    agents = {key: handles.get(key, names[0]) for key, names in STRATEGIES.items()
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


def describe(title: str, args, table: Table, board: Board, chapters: list[tuple[float, str]], after: tuple[int, int], interruptions=()) -> str:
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
             "The panels show what the CIVVIS players know between them. No player sees them.",
             "City shares include the known city-states. Dashes mean a reading is unavailable. "
             "The science tracker shows light-years and speed per turn after launch.", "", "Chapters",
             *(f"{clock(at)} {name}" for at, name in chapters), "", "CIVVIS  ·  https://civvis.ai", ""]
    if interruptions:
        lines += ["The camera held a frame during some moves on turns " + ", ".join(map(str, interruptions)) + ". "
                  "The panels show the recorded orders during these gaps.", ""]
    if table.won and not getattr(args, "minutes", None):
        w = table.won
        lines += ["Game result (spoiler)", f"{table.players[w['who']]}, playing {board.civ(w['who'])}, won a {w['how']} victory on turn {w['turn']}.",
                  f"Series after game {args.game}  ·  CIVVIS {after[0]} – {after[1]} RHAI", ""]
    return "\n".join(lines)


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

    events, spans = read(table, tags, runs)
    for _, _, event in events:
        board.introduce(event)
    if args.minutes:
        stop = spans[0][0] + args.minutes * 60
        spans = [(a, min(b, stop)) for a, b in spans if a < stop]

    gaps, changes, brief = camera(runs, films, spans)
    interruptions = sorted({order["turn"] for group in (changes, brief) for at, log in group.items()
                            if log and at <= spans[-1][1] for order in log})
    if interruptions:
        say("Showing orders during intermittent filming on turns", *interruptions)
    work = args.films / tags[0] / "video"
    out = work if args.minutes else args.out or Path.home() / "Desktop" / f"Series {args.series}"
    video = out / f"{title}{' (first minutes)' if args.minutes else ''}.mp4"
    if video.exists() and not args.minutes:
        raise SystemExit(f"{video} is there already: move it away to make it again")
    seconds = sum(b - a for a, b in spans)
    need = 3e9 + 2 * seconds * MBPS * 1e6 / 8                        # the panels, and the video with room to spare
    if shutil.disk_usage(args.films).free < need:
        raise SystemExit(f"this video needs {need / 1e9:.0f} GB free")
    shutil.rmtree(work, ignore_errors=True)
    work.mkdir(parents=True)
    ledger = ROOT / "docs/SERIES.md"
    prior = series_history(ledger.read_text() if ledger.exists() else "", args.series, args.game, args.score)
    if prior is None:
        say("The earlier results are incomplete. Showing the supplied series record without a breakdown.")
    cards = card_data(board, args.series, args.game, args.score, prior, preview=bool(args.minutes))
    opening, closing = draw_cards(work, cards)
    after = cards[-1].get("score", args.score)
    common = {"title": f"Game {args.game}", "series": args.series}

    steps, panels, first_at, began = dict(boards(events)), [], {}, time.time()
    moments = sorted(steps.keys() | changes.keys() | brief.keys())
    page = Page()
    try:
        def put(at: float, shot: dict) -> None:
            path = work / f"{len(panels):05d}.jpg"
            page.draw({**common, "score": args.score, **shot}, path)
            panels.append({"wall": at, "picture": str(path), "orders": shot.get("orders") is not None})
        waiting = set(table.seats)                                   # the first picture has every CIVVIS seat's board
        orders = notices = None
        for at in moments:
            # Even a short preview needs the same first complete board as the film.
            if at > spans[-1][1] and panels:
                break
            if at in changes:
                orders = changes[at]
            if at in brief:
                notices = brief[at]
            for seat, event in steps.get(at, []):
                board.take(seat, event)
                if event["kind"] == "state":
                    waiting.discard(seat)
            if waiting:
                continue
            first_at.setdefault(board.turn, at)
            shot = board.shot()
            put(at, {**shot, "orders": orders, "notices": notices})
            if len(panels) % 100 == 0:
                say(f"{len(panels)} of about {len(moments)} panels, turn {board.turn}, {(time.time() - began) / len(panels):.2f} s each")
        if not panels:
            raise SystemExit(f"missing opening board for seats {sorted(waiting)}")
        if closing and table.won and table.won["at"] < spans[-1][1]:
            w, last = table.won, board.shot()
            for row in last["rows"]:
                row["won"] = row["id"] == w["who"]
            put(max(w["at"], panels[-1]["wall"]), {**last, "turn": w["turn"], "score": after, "victory": w["how"],
                "over": f"{board.civ(w['who'])} wins a {w['how']} victory on turn {w['turn']}"})
    finally:
        page.close()
    say(f"{len(panels)} panels in {time.time() - began:.0f} s")

    reels = sorted(film for found in films.values() for film in found)
    made = opening + pieces(spans, reels, panels, gaps) + closing
    length = sum(piece["to"] - piece["from"] for piece in made)
    first_at[min(first_at)] = spans[0][0]
    marks = [(video_time(made, at), f"Turn {turn}") for turn, at in sorted(first_at.items()) if turn == 1 or turn % 25 == 0]
    if table.won and not args.minutes:
        marks.append((video_time(made, table.won["at"]), "The finish"))
    chapters = [(0.0, "Series record and setup"), (CARD_SECONDS["before"] + CARD_SECONDS["settings"], "Starting lineup")]
    for at, name in marks:
        if not chapters or at - chapters[-1][0] >= 10:               # YouTube's shortest chapter
            chapters.append((at, name))
        elif at < 10:
            chapters[-1] = (chapters[-1][0], f"{chapters[-1][1]} and {name[0].lower()}{name[1:]}")

    video.parent.mkdir(parents=True, exist_ok=True)
    partial = work / "video.mp4"
    plan = work / "plan.json"
    plan.write_text(json.dumps({"out": str(partial), "fps": FPS, "mbps": MBPS, "pieces": made}))
    say(f"mixing {len(made)} pieces, {clock(length)} of video")
    mixed = subprocess.run(["nice", str(mixer()), str(plan)], stdout=subprocess.PIPE, text=True)
    if mixed.returncode:
        raise SystemExit("the mixer failed; the film and the panels are as they were")
    done = json.loads(mixed.stdout.splitlines()[-1])
    if abs(done["seconds"] - length) > 1:
        raise SystemExit(f"the video is {done['seconds']} s long and should be {length:.1f} s")
    shutil.move(str(partial), str(video))
    for left in work.glob("video.mp4.*"):                            # the writer's own copy, as large as the video
        left.unlink()
    video.with_suffix(".txt").write_text(describe(title, args, table, board, chapters, after, interruptions), encoding="utf-8")
    if not args.keep and not args.minutes:
        shutil.rmtree(work)
    say(f"{video}  ({clock(length)}, {video.stat().st_size / 1e9:.1f} GB, mixed in {done['took'] / 60:.0f} min)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
