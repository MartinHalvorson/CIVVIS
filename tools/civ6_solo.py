#!/usr/bin/env python3
"""Play a Single Player game in which the CIVVIS engine IS the computer rivals.

`civ6_play.py` sets up and supervises the game exactly as it does any live one,
and plays seat 0. This adds what the rivals need: the mod's seat copies
(`--solo-seats`, `civ6_control/install.py` `SoloSeats`), one decision worker per
rival seat (`civ6_hotseat.Brains`), and the relay that brings each seat's boards
from the game's log to its worker.

    python3 tools/civ6_solo.py --seats 1,3,5 --difficulty DIFFICULTY_DEITY --max-turns 40

Seats left out stay Firaxis' own AI, so one map holds both sides of a
comparison with the same difficulty bonuses. Seat 0 plays the mod's built-in
ladder unless `--seat0-engine` gives it an engine of its own.

Use the same 1 to 8 scale as the Workshop picker to change just the
engine rivals. The controller in seat 0 has its own choice after `--`.

    python3 tools/civ6_solo.py --seats 1,3,5 --seat0-engine --ai-fix-difficulty 5 -- --civvis-difficulty 5

    python3 tools/civ6_solo.py --person

is the other way round: a person sets up and plays an ordinary Single Player
game, and while this runs beside it CIVVIS plays the computer players that
"Choose AI" gives it. It starts nothing, presses nothing and changes no setting;
the mod's half is `civ6_control/solo.py`.
"""

from __future__ import annotations

import argparse
import contextlib
import gzip
import json
import os
import random
import re
import shutil
import signal
import sqlite3
import subprocess
import sys
import threading
import time
import traceback
import xml.etree.ElementTree as ET
from collections import Counter
from datetime import datetime, timezone
from pathlib import Path, PureWindowsPath

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

if "--person" in sys.argv:
    # Beside a person's own game: nothing here may look at or press their screen
    # (`civ6_hotseat.py --manual-lobby` is the same).
    os.environ["CIVVIS_SCREEN_FREE"] = "1"

import civ6_hotseat as hotseat  # noqa: E402
import hotseat_options  # noqa: E402
import civ6_play as play  # noqa: E402
import civ6_env as env  # noqa: E402
from civ6_control import gamelock, install, player_mods, rivals, solo, steam_workshop, watch  # noqa: E402

READ_S = 0.02
#: `Status`, in the run's folder.
STATUS = "single-player.json"
#: Marks the folder of a session on a player's computer, which `tidy` may pack and throw away.
SESSION = "player-session"
#: The names this program and the window give a session; one a person chose is theirs to keep.
OWN_NAME = re.compile(r"(?:single|hotseat)-\d{8}T\d{6}Z")
#: How many of those stay, for a player who reports what went wrong.
SESSIONS_KEPT = 5
#: Between two looks at the process table.
GAME_LOOK_S = 3.0
#: How long CIVVIS keeps trying what the computer refuses it before it hands the rivals
#: back to the game's own AI. With 4 GB of memory a shortage lasted about a minute.
PATIENCE_S = 120.0
AGAIN_S = 0.25
#: The log names what was refused at most this often.
TOLD_S = 60.0
#: The game's names of the victories a rival can race for -> their lanes.
RACES = {"diplomatic": "diplomatic", "religious": "religious", "culture": "culture",
         "technology": "science", "conquest": "domination", "score": "score"}
#: The Workshop modes that assign victory goals rather than strategy IDs.
GOAL_LINEUPS = ("mixed", "split", "strong")
AGENT_FOR_GOAL = {lane: name for name, lane in hotseat_options.AGENT_LANES.items()}


def share_out(seats: list[int], event: dict) -> dict[int, str]:
    """A goal for each rival. Left to itself, every engine at a Civ VI table takes the
    others for strangers and opens on Diplomacy, where several only take each other's
    votes (docs/CIV6_WORKSHOP.md). One seat each plays for Culture, Religion, Science,
    Diplomacy, conquest and Score. Short tables alternate the last specialty with Score.
    Extra seats take Science, the one race where a second seat
    takes nothing from the first: two Culture seats held each other up for ten turns and more, for each
    needs more visitors than the other keeps tourists at home (single-20261224T214233Z
    t121-t131). Which seat has which is drawn from the game's seed: another game differs,
    a loaded save does not."""
    if len(seats) < 2:
        return {seat: "civvis" for seat in seats}
    races = {RACES[name] for name in event.get("open", RACES) if name in RACES}
    left = sorted(seats)
    random.Random(f"races {event.get('seed')}").shuffle(left)
    # One faith cannot carry a table where Firaxis' own players found theirs.
    if event.get("lineup") == "split":
        races.discard("religious")
    founders = [seat for seat in left if seat not in event.get("no_religion", ())]
    # If Culture would take the sole possible founder, give it the next
    # rival instead. Every other draw keeps its original order.
    if {"culture", "religious"} <= races and founders == [left[0]]:
        left[0], left[1] = left[1], left[0]
    goals: dict[int, str] = {}
    # By how often a seat alone in its race won, so a short table has the strongest.
    # A conqueror wins rarely, but it takes cities where the others take none, and the
    # race is won no later for it: it comes once every race is run.
    lanes = ["culture", "religious", "science", "diplomatic", "domination"]
    if "score" in event.get("open", ()):
        try:
            alternate = int(event.get("seed", 0)) % 2
        except (TypeError, ValueError):
            alternate = 0
        slot = len(seats) - 1 + (event.get("lineup") == "split")
        lanes.insert(slot if alternate else len(lanes), "score")
    for lane in lanes:
        if lane not in races:
            continue
        able = [seat for seat in left if lane != "religious" or seat in founders]
        if able:
            goals[able[0]] = lane
            left.remove(able[0])
    rest = next((lane for lane in ("science", "culture") if lane in races), "civvis")
    goals.update({seat: rest for seat in left})
    return dict(sorted(goals.items()))


def told(agents: dict[int, str], seat: int, no_religion=()) -> str:
    """Who else of ours plays, as the engine of `seat` hears it: `tourist,jack:me,holy`.
    One without a victory of its own leaves Religion to another that plays for it
    (src/strategies.rs, `sit_at`). CivvisSoloEmbedded.lua tells the built-in engine the same."""
    return ",".join(name + (":no-prophet" if other in no_religion else "") + (":me" if other == seat else "")
                    for other, name in sorted(agents.items()))


def parser() -> argparse.ArgumentParser:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--seats", default="1,2,3,4,5", help="the rivals' seats CIVVIS plays")
    ap.add_argument("--ai-fix-difficulty", type=int, choices=range(1, 9), metavar="1-8",
                    help="AI bonuses for just those engine rivals, 1 Settler through 8 Deity. "
                         "With --person use CIVVIS bonuses in Advanced Setup")
    ap.add_argument("--difficulty", default="DIFFICULTY_DEITY")
    ap.add_argument("--max-turns", type=int, default=250)
    ap.add_argument("--victory", default="civvis", help="the lane every engine seat plays; civvis shares the races out")
    ap.add_argument("--bin", type=Path, default=None, help="the civvis_orders binary")
    ap.add_argument("--tag", default=None)
    ap.add_argument("--with", dest="treatments", action="append", default=[], metavar="GENE")
    ap.add_argument("--genome", choices=hotseat_options.GENOMES, default="live")
    ap.add_argument("--diag", action="store_true", help="log each seat's yields as a person's and as a computer's")
    ap.add_argument("--extra-lua", type=Path, default=None,
                    help="a developer's Lua file, put after both turn scripts")
    ap.add_argument("--seat0-engine", action="store_true", help="an engine for seat 0 too")
    ap.add_argument("--person", action="store_true",
                    help="play the computer rivals of the Single Player games a person starts")
    ap.add_argument("--with-game", action="store_true",
                    help="with --person: stop when Civ VI is closed again")
    ap.add_argument("--from-game", action="store_true",
                    help="with --person: the game that runs now started this (docs/CIV6_ENGINE_ITEM.md, start_with_civ.py)")
    ap.add_argument("play", nargs="*", help="further civ6_play.py arguments, after --")
    return ap


def engine(asked: Path | None) -> Path:
    """The one asked for, the download's own, or this checkout's build."""
    for path in (asked, hotseat.BUNDLED_BIN, HERE.parent / "target" / "release" / "civvis_orders"):
        if path is not None and path.is_file():
            return path.resolve()
    # "no civvis_orders binary" is what the window reads as a broken download.
    raise SystemExit("no civvis_orders binary: build target/release/civvis_orders or name one with --bin")


# Shared by the deployment rows in src/strategies.rs. Check the tags
# against the actual binary before launching any of the player's rivals.
ROSTER_GENES = ("no-city-limit-2",)


def supports_roster(binary: Path, run_dir: Path, genes: list[str], *, named: bool = False) -> bool:
    """Older deciders ignore unknown flags. Check the planner they actually built."""
    command = [str(binary), "--mirror", str(run_dir), "--serve"]
    if named:
        command.extend(["--workshop-agent", "foundry"])
    else:
        command.extend(["--victory", "civvis", "--industry-first"])
        for tag in genes:
            command.extend(["--with", tag])
    try:
        result = subprocess.run(command, input="", text=True, capture_output=True, timeout=10,
                                creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
    except (OSError, subprocess.SubprocessError):
        return False
    for line in result.stderr.splitlines():
        try:
            reply = json.loads(line)
        except ValueError:
            continue
        if isinstance(reply, dict) and reply.get("kind") == "genome":
            return (result.returncode == 0 and reply.get("strategy") == "foundry"
                    and (not named or reply.get("source") == "strategies::planner_named")
                    and set(ROSTER_GENES).issubset(reply.get("treatments") or ()))
    return False


def seat_settings(args: argparse.Namespace, tag: str, orders_db: Path, binary: Path,
                  run_dir: Path, log) -> tuple[dict, list[str], dict[str, list[str]]]:
    """The mod settings of a seat the engine plays, its decider's genes, and those
    a seat of each lane adds."""
    # Modern named planners supply their own roster settings. The same
    # session can then load a competition game, whose workers must receive
    # just the live table's settings. Preserve the older app's fallback.
    named = (args.person and args.genome == "live" and not args.treatments and args.victory == "civvis"
             and supports_roster(binary, run_dir, [], named=True))
    table = argparse.Namespace(genome=args.genome)
    hotseat.live_genome(table, binary, run_dir, log, roster=ROSTER_GENES if args.person and not named else ())
    genes = list(dict.fromkeys(table.treatments + args.treatments))
    flags = ["--tag", tag, "--difficulty", args.difficulty, "--max-turns", str(args.max_turns),
             "--civvis-decides", "--civvis-victory", args.victory, "--orders-db", str(orders_db),
             "--wc-join-competitions"]
    for gene in genes:
        flags += ["--civvis-with", gene]
    settings = play.build_parser().parse_args(flags)
    hotseat.shipped_mod_genes(table, settings)
    if args.genome == "live":
        play.apply_tree_mod_arms(settings, hotseat.MOD_ARMS_FILE)
    config = play.build_config(settings)
    if args.person:
        config["SoloNamed"] = named
        if named:
            config["SoloCongressLanes"] = solo.congress_lanes(table.lane_treatments)
        config["SoloRoster"] = named or supports_roster(binary, run_dir, genes)
        if not config["SoloRoster"]:
            log("This decider could not confirm the roster. AI fix will play ForwardSettle and HammerTime.")
    # The clock and the picture are the person's.
    config.update({"DebugTimeScale": None, "DebugTimeScaleAB": None, "VSyncABTurns": None,
                   "SoloDiag": args.diag,
                   **({"SoloExtraLua": str(args.extra_lua.resolve())} if args.extra_lua else {})})
    return config, genes, dict(getattr(table, "lane_treatments", None) or {})


def off_the_record(run_dir: Path) -> None:
    """Keep this game out of the ladder and every page read from it: it measures the
    rivals, and nobody (or a stand-in) plays our seat. Written before the game starts,
    so neither the run's own record nor a later `civ6_ladder.py sync` can file it
    (`civ6_ladder.with_diagnostic`)."""
    (run_dir / "native-diagnostic.json").write_text(json.dumps(
        {"label": "CIVVIS engine in the computer rivals' seats (civ6_solo.py)"}))


def play_command(args: argparse.Namespace, tag: str, orders_db: Path, genes: list[str] = ()) -> list[str]:
    command = [sys.executable, str(HERE / "civ6_play.py"), "--tag", tag, "--solo-seats", args.seats,
               "--solo-settings", str(orders_db.with_name("solo-settings.json")),
               "--difficulty", args.difficulty, "--max-turns", str(args.max_turns),
               "--orders-db", str(orders_db)]
    if args.ai_fix_difficulty is not None:
        command += ["--ai-fix-difficulty", str(args.ai_fix_difficulty)]
    if args.seat0_engine:
        # The rivals' own rules, or the seat without a bonus is also the weaker player
        # (12 forced genes against 453, solo-20261224T083032Z).
        command += ["--civvis-decides", "--civvis-bin", str(engine(args.bin))]
        for gene in genes:
            command += ["--civvis-with", gene]
    return command + list(args.play)


def subscriptions() -> list[Path]:
    """Look in secondary Steam libraries too. A self-check has its own isolated tree."""
    return [] if os.environ.get(solo.SETTINGS_ENV) else player_mods.workshop_content_dirs()


def _contents(folder: Path) -> dict[str, bytes]:
    return {path.name: path.read_bytes() for path in solo._managed(folder)}


def _needs_helper(item: Path) -> bool:
    """Check the download and its load instructions before retiring the helper.
    Accept extra files, renamed actions and a different manifest order."""
    # The app and the Workshop update independently. Keep the core seat
    # imports required even if a broken manifest omits them entirely.
    required = {"CivvisSetup.sql": "FrontEndActions/UpdateDatabase",
                "CivvisPriorities.sql": "InGameActions/UpdateDatabase",
                "CivvisVotes.sql": "InGameActions/UpdateDatabase",
                "CivvisRivals.lua": "InGameActions/AddGameplayScripts",
                "CivvisReport.xml": "InGameActions/AddUserInterfaces",
                f"{solo.BODY}.lua": "InGameActions/ImportFiles",
                f"{install.SOLO_NOTIFICATIONS}.lua": "InGameActions/ImportFiles"}
    actions = ET.fromstring(f"<Actions>{solo.actions()}{rivals.BONUS_ACTIONS}</Actions>")
    for action in actions:
        if action.tag == "ImportFiles":
            continue
        for file in action.findall("File"):
            required[file.text] = f"InGameActions/{action.tag}"
    try:
        info = ET.parse(item / rivals.MANIFEST)
        if info.getroot().get("id", "").lower() != rivals.MOD_ID:
            raise ValueError("Unexpected Workshop mod ID")
        setup = (item / "CivvisSetup.sql").read_text(encoding="utf-8-sig")
        if "CIVVIS_BONUSES" not in setup:
            # Only the launcher's fingerprinted seven-file build qualifies.
            if install._needs_bonus_files(item, "ai8"):
                return True
            raise ValueError("AI fix changed while checking it")
        if "CIVVIS_LINEUP" not in setup:
            raise ValueError("Missing Choose AI setting")
        # Version 9 has every native level, including assisted Prince.
        # It needs no helper while Steam is still distributing version 10.
        old = info.getroot().get("version") == "9"
        available = tuple(k for k in rivals.BONUS_LEVELS if not (old and k == "fair4"))
        for key in available:
            if f"'{key}'" not in setup:
                raise ValueError(f"Missing bonus choice {key}")
        # The companion lets the player choose any level after it starts.
        rules = {rule.get("id"): rule for rule in info.findall("ActionCriteria/Criteria") if rule.get("id")}
        levels = {}
        for key, rule in rules.items():
            if rule.get("any") in ("1", "true"):
                levels[key] = {
                    m.findtext("Value") for m in rule.findall("ConfigurationValueMatches")
                    if m.findtext("Group") == "Game" and m.findtext("ConfigurationId") == "CIVVIS_BONUSES"
                }
        # Released builds have different panels, inline or shared seat
        # adapters, and different planner page counts. A reference in
        # either the file list or the actions requires the complete import.
        declared = {node.text or "" for node in info.iter("File")}
        for name in sorted(declared):
            if (name in solo.PANELS or name == f"{solo.ADAPTER}.lua"
                    or re.fullmatch(r"CivvisPlanner[0-9]*\.lua", name)):
                required[name] = "InGameActions/ImportFiles"
        # Version 21 and older have none of these.
        if declared.intersection(rivals.MATCH_FILES.values()):
            for action in ET.fromstring(f"<Actions>{rivals.MATCH_ACTIONS}</Actions>"):
                required[action.findtext("File")] = f"InGameActions/{action.tag}"
        # Each UI context brings its own same-named Lua script.
        files = set(required) | {name[:-4] + ".lua" for name in required if name.endswith(".xml")}
        # Conditional imports (e.g. Quick Deals) and files added after
        # this app shipped also need to finish downloading before Play.
        listed = Counter(node.text for node in info.findall("Files/File"))
        for name in sorted(files | declared):
            # Mod paths use either separator on both platforms.
            relative = PureWindowsPath(name)
            if not relative.parts or relative.anchor or ".." in relative.parts or ":" in name:
                raise ValueError(f"Invalid mod file {name!r}")
            path = item.joinpath(*relative.parts)
            if not path.is_file() or not path.stat().st_size:
                raise ValueError(f"Missing {name}")
            if listed[name] != 1:
                raise ValueError(f"Expected one listing for {name}")
        for name, role in required.items():
            active = [action for action in info.findall(role) for file in action.findall("File")
                      if file.text == name]
            if len(active) != 1:
                raise ValueError(f"Expected one {role} action for {name}")
            if role.endswith("/AddUserInterfaces") and active[0].findtext("Properties/Context") != "InGame":
                raise ValueError(f"Missing InGame context for {name}")
            criterion = active[0].get("criteria")
            if name in ("CivvisBonuses.lua", "CivvisBonuses.sql", "CivvisOpening.sql"):
                expected = set(rivals.EXACT_LEVELS if name == "CivvisOpening.sql" else available)
                if old:
                    expected.discard("fair4")
                actual = levels.get(criterion, set())
                if actual.intersection((*rivals.BONUS_LEVELS, "difficulty")) != expected:
                    raise ValueError(f"Incorrect difficulty choices for {name}")
            elif name in rivals.MATCH_FILES.values():
                if levels.get(criterion) != {"difficulty"}:
                    raise ValueError(f"Incorrect difficulty choices for {name}")
            elif name == "CivvisVotes.sql":
                if criterion not in rules:
                    raise ValueError(f"Missing lineup condition for {name}")
            elif criterion:
                raise ValueError(f"Unexpected condition on {name}")
        return False
    except (OSError, ET.ParseError, ValueError) as error:
        raise SystemExit(f"{error} in {item}. Finish updating CIVVIS AI fix.") from error


def mod_in_place(log) -> tuple[Path, bool]:
    """The folder whose files play, and whether it changed just now (Civ VI looks for
    mods only as it starts): a CIVVIS AI fix that carries them, subscribed or put in the
    folder Civ VI reads a player's mods from, else a mod of their own in that folder. Never
    both: two copies would each open every rival's turn."""
    own = solo.own_folder()
    # Steam can keep a DownloadItem cache after an unsubscribe. Civ VI
    # ignores it. As in rival_mods.own_subscribed, only a definite answer
    # permits us to put a helper beside the downloaded files.
    libraries = subscriptions()
    cached = {root / rivals.PUBLIC_ITEM for root in libraries if (root / rivals.PUBLIC_ITEM).is_dir()}
    ignore = {own}
    if cached and steam_workshop.subscribed(int(rivals.PUBLIC_ITEM)) is False:
        ignore.update(cached)
    # Steam may name the same library by a drive and by its link. Keep
    # the first spelling for the log, and count each real installation once.
    copies: dict[Path, Path] = {}
    for root in (*libraries, own.parent):
        if root.is_dir():
            for name in (rivals.MANIFEST, "CivvisRivals.lua", "CivvisSetup.sql", f"{solo.BODY}.lua"):
                for path in root.glob(f"*/{name}"):
                    if path.parent not in ignore:
                        copies.setdefault(path.parent.resolve(), path.parent)
    if len(copies) > 1:
        raise SystemExit("Multiple CIVVIS AI fix copies found. Keep just one in Steam or Mods. "
                         + ", ".join(str(path) for path in sorted(copies)))
    supplement = False
    if copies:
        item, = copies.values()
        supplement = _needs_helper(item)
        if not supplement:
            log(f"CIVVIS AI fix plays: {item}")
            return item, solo.remove()
        log(f"Adding the CIVVIS bonuses menu alongside {item}")
    before = _contents(own)
    solo.build(own, supplement=supplement)
    log(f"the CIVVIS Single Player mod is at {own}")
    return own, _contents(own) != before


class Status:
    """What this program is doing, for the window (`tools/civvis_play_app.py`): one small
    file in the run's folder, written whole when something in it changed.

    `phase`: "restart" (Civ VI was open when the mod was added), "ready", "playing" or
    "ended" (`reason`). The window counts only living rivals in `seats`.
    The engine keeps every original seat for goal assignment and liberation."""

    def __init__(self, run_dir: Path):
        self.path = run_dir / STATUS
        self.now: dict = {}
        self.written = True
        self.assigned: list[int] = []
        self.errors: set[int] = set()
        self.pending: set[tuple[int, int]] = set()

    def say(self, **said) -> None:
        now = {**self.now, **said}
        if now == self.now and self.written:
            return
        self.now, self.written = now, False
        draft = self.path.with_suffix(".tmp")
        draft.write_text(json.dumps(now), encoding="utf-8")
        draft.replace(self.path)
        self.written = True

    def load(self, event: dict) -> None:
        """Drop the last game's levels immediately, including on an in-process reload."""
        self.assigned = event.get("seats") or []
        self.errors.clear()
        self.pending.clear()
        self.alive(event.get("alive_seats", self.assigned), phase="playing", lineup=event.get("lineup"),
                   turn=event.get("turn"), requested=event.get("requested_difficulty"),
                   fair_prince=event.get("fair_prince") is True, levels={})

    def warnings(self, seats: list[int]) -> dict:
        return dict(bonus_error=not self.errors.isdisjoint(seats),
                    pending_units=sorted(f"{i}/{city}" for i, city in self.pending if i in seats))

    def alive(self, living: list[int], **changes) -> None:
        """Only show surviving rivals. Keep their receipts across defeat and liberation."""
        seats = [seat for seat in self.assigned if seat in living]
        self.say(seats=seats, all_defeated=bool(self.assigned) and not seats,
                 **self.warnings(seats), **changes)

    def hear(self, event: dict, seat: int | None = None) -> None:
        turn = event.get("turn")
        changes = {}
        seats = self.now.get("seats") or []
        if seats and isinstance(turn, int) and turn > (self.now.get("turn") or 0):
            changes["turn"] = turn
        # The log demultiplexer skips the large board and map records here.
        # The gameplay script reports the level it applied or found in a save
        # before the first turn record for this seat.
        if seat in seats:
            requested = self.now.get("requested")
            levels = self.now.get("levels", {})
            if event.get("kind") == "turn" and requested and str(seat) not in levels:
                self.errors.add(seat)
                changes["bonus_error"] = True
            if event.get("kind") == "seat_bonus" and event.get("seat") == seat:
                status, step = event.get("status"), event.get("level")
                if status in ("applied", "carried") and type(step) is int and -3 <= step <= 6:
                    changes["levels"] = {**levels, str(seat): step + 4}
                    wrong_prince = requested == 4 and self.now.get("fair_prince", False) != (
                        event.get("fair_prince") is True)
                    if requested and (step + 4 != requested or wrong_prince):
                        self.errors.add(seat)
                elif status in ("refused", "failed", "kept"):
                    self.errors.add(seat)
                elif status in ("warriors", "city_pending", "city_units"):
                    key = (seat, event.get("city", 0))
                    if status == "city_pending" or (status == "warriors" and event.get("pending", 0)):
                        self.pending.add(key)
                    else:
                        self.pending.discard(key)
                changes.update(self.warnings(seats))
        if changes:
            self.say(**changes)


class Table:
    """The seats of the game that is loaded now, and their workers."""

    def __init__(self, run_dir: Path, tag: str, orders_db: Path, binary: Path, genes: list[str],
                 lanes: dict[str, list[str]], log, victory: str = "civvis", *, named: bool = False):
        self.run_dir, self.tag, self.orders_db, self.binary = run_dir, tag, orders_db, binary
        self.genes, self.lanes, self.log, self.victory = genes, lanes, log, victory
        self.named = named
        self.brains: hotseat.Brains | None = None
        self.games = 0

    @staticmethod
    def site_agents(seats: list[int], event: dict) -> dict[int, str]:
        """Read the saved Workshop deal by slot, including eliminated rivals.

        The game supplies data, never arguments. Only a deployment ID can
        reach a worker. If a race disappeared, that seat can still adapt.
        """
        dealt = event.get("site_agents")
        if not isinstance(dealt, dict):
            return dict.fromkeys(seats, "jack")
        enabled = {RACES[name] for name in event.get("open", RACES) if name in RACES}
        agents = {}
        for seat in seats:
            key = dealt.get(str(seat))
            lane = hotseat_options.AGENT_LANES.get(key) if isinstance(key, str) else None
            if key in ("jack", "forward", "foundry"):
                agents[seat] = key
            elif lane in enabled and not (lane == "religious" and seat in event.get("no_religion", ())):
                agents[seat] = key
            else:
                agents[seat] = "jack"
        return agents

    def goals(self, seats: list[int], event: dict) -> str | dict[int, str]:
        """Translate Choose AI into the victory target each decision worker receives."""
        saved = event.get("saved_plans")
        if (self.named and self.victory == "civvis" and event.get("complete_plans") is True
                and event.get("lineup") in GOAL_LINEUPS):
            # This game already dealt every original seat, including an
            # adaptive Jack when specialties run out. Never shuffle again.
            # Reject partial, extra or ineligible names before starting a worker.
            agents = self.site_agents(seats, {**event, "site_agents": saved})
            if (saved != {str(seat): name for seat, name in agents.items()}
                    or any(name not in AGENT_FOR_GOAL.values() or name in ("forward", "foundry")
                           for name in agents.values())):
                raise ValueError("inconsistent Workshop opponent assignments")
            return {seat: hotseat_options.AGENT_LANES[name] for seat, name in agents.items()}
        dealt = self.openings(seats, event)
        if (not isinstance(saved, dict) or self.victory != "civvis"
                or event.get("lineup") not in GOAL_LINEUPS):
            return dealt
        # A save can have been played by the standalone mod. Carry the
        # current plan, not the opening it may have left dozens of turns ago.
        enabled = {RACES[key] for key in event.get("open", RACES) if key in RACES}
        plans = dict(dealt) if isinstance(dealt, dict) else dict.fromkeys(seats, dealt)
        for seat in seats:
            key = saved.get(str(seat))
            lane = hotseat_options.AGENT_LANES.get(key) if isinstance(key, str) else None
            if lane in enabled and not (lane == "religious" and seat in event.get("no_religion", ())):
                plans[seat] = lane
        return plans

    def openings(self, seats: list[int], event: dict) -> str | dict[int, str]:
        """Deal a new table or fill seats with no usable saved plan."""
        choice = str(event.get("lineup"))
        if choice == "foundry":
            return "production"
        if choice in ("jack", "forward"):
            # --victory civvis leaves each worker free to choose its own path.
            return self.victory

        enabled = {RACES[name] for name in event.get("open", RACES) if name in RACES}
        lane = hotseat_options.AGENT_LANES.get(choice)
        if lane:
            if lane not in enabled:
                return "civvis"
            barred = event.get("no_religion")
            if lane == "religious" and barred:
                return {seat: "civvis" if seat in barred else lane for seat in seats}
            return lane

        if self.victory != "civvis":
            return self.victory
        if choice == "strong" and len(seats) > 1 and enabled & {"science", "culture"}:
            # Plan.lua counts from zero in original computer order, including
            # defeated rivals. The game's seed keeps the same deal on reload.
            if "science" not in enabled:
                return "culture"
            if "culture" not in enabled:
                return "science"
            try:
                seed = int(event.get("seed", 0))
            except (TypeError, ValueError):
                seed = 0
            rivals = sorted(seats)
            # Mirror engineGoals in CivvisRivals.lua. Older scripts can omit
            # the open races or the seats that cannot earn a Great Prophet.
            n = len(rivals)
            period, founder = 5, None
            barred = event.get("no_religion")
            if (n in (3, 5, 7, 9) and "open" in event and enabled >= set(RACES.values()) - {"score"}
                    and isinstance(barred, list)):
                for offset in range(1, n):
                    seat = rivals[(offset - seed) % n]
                    if seat not in barred:
                        period, founder = n, seat
                        break
            goals = {seat: "culture" if (i + seed) % period == 0 else "science"
                     for i, seat in enumerate(rivals)}
            if founder is not None:
                goals[founder] = "religious"
            return goals
        return share_out(seats, event)

    def seat(self, event: dict, relay, *, loaded: set[int] | None = None, count: int = 1) -> list[int]:
        """A game was loaded (`solo_game`): new workers for its seats. The boards of
        the game before it, or of the turns a reload undid, are put away first."""
        self.stop()
        seats = [int(seat) for seat in event.get("seats") or []]
        self.games += count
        if self.games > 1:
            relay.close()
            hotseat._reset_session_storage(self.orders_db, self.run_dir, self.tag,
                                           list(solo.SEATS), self.games, fresh_loads=loaded or set())
        if not seats:
            self.log("this game has no computer player for CIVVIS (Choose AI: "
                     f"{event.get('lineup') or 'not set'})")
            return seats
        # The game can ask for the very same seat, turn and frame while
        # we are still stopping the previous workers. Acknowledge only
        # after the reset. Older items omit the identifier altogether.
        choice = event.get("lineup")
        agents = self.site_agents(seats, event) if self.named and choice == "site" else {}
        if agents:
            lanes = solo.planner_lanes()
            goals = {seat: lanes[key] for seat, key in agents.items()}
        else:
            goals = self.goals(seats, event)
        plans = goals if isinstance(goals, dict) else dict.fromkeys(seats, goals)
        if self.named and choice in GOAL_LINEUPS:
            # Keep the seats and goals of older subscriptions and saves.
            # Version 9 sends no load_id, so resolve these before the
            # optional acknowledgement used by newer Workshop builds.
            agents = {seat: AGENT_FOR_GOAL[goal] for seat, goal in plans.items()}
        elif self.named and choice in hotseat_options.AGENT_LANES:
            # A disabled victory or an excluded Prophet seat goes adaptive.
            agents = {seat: "jack" if goal == "civvis" and choice != "forward" else choice
                      for seat, goal in plans.items()}
        load_id = event.get("load_id")
        if isinstance(load_id, str) and re.fullmatch(r"[0-9A-F]{32}", load_id):
            with contextlib.closing(sqlite3.connect(self.orders_db)) as db, db:
                db.execute("CREATE TABLE IF NOT EXISTS solo_load (run TEXT PRIMARY KEY, load_id TEXT NOT NULL)")
                if self.games == 1:
                    # An explicit --tag can reuse a previous session's database.
                    db.execute("DELETE FROM ready")
                    db.execute("DELETE FROM orders WHERE frame < 990")
                db.execute("INSERT OR REPLACE INTO solo_load VALUES (?, ?)", (self.tag, load_id))
                # Save the assigned specialties in the same transaction as
                # the load acknowledgement. Never pick up an earlier draw.
                if choice in GOAL_LINEUPS:
                    db.execute("CREATE TABLE IF NOT EXISTS solo_plans (load_key TEXT, seat INTEGER, plan TEXT)")
                    db.execute("DELETE FROM solo_plans")
                    db.executemany("INSERT INTO solo_plans VALUES (?, ?, ?)",
                                   [(load_id, seat, AGENT_FOR_GOAL[goal])
                                    for seat, goal in plans.items() if goal in RACES.values()])
        tables = {seat: told(agents, seat, event.get("no_religion", ())) for seat in agents}
        # Finish selecting and saving the roster before switching workers.
        # The same goals now take the live lists, including their per-lane rules.
        if agents and event.get("live_rules") is True:
            agents = {}
            self.log(f"CIVVIS experimental tactics by seat {plans}")
        self.brains = hotseat.Brains(self.run_dir, self.tag, seats, self.orders_db, self.binary,
                                     goals, self.log, [] if agents else self.genes, 0.01, wake_stdin=True,
                                     prewarm=True, explain=False)
        self.brains.tables = tables
        if agents:
            self.brains.workshop_agents = agents
            self.log(f"civvis.ai deployment planners by seat {agents}")
        else:
            self.brains.lane_treatments = self.lanes
        self.brains.start_all()
        self.log(f"CIVVIS plays {len(seats)} rival{'s' if len(seats) != 1 else ''} from turn "
                 f"{event.get('turn')} (seats {', '.join(map(str, seats))})")
        return seats

    def stop(self) -> None:
        if self.brains is not None:
            self.brains.stop()
            self.brains = None


class SoloRelay(watch.HotseatLogDemux):
    """Seat the new game before waking workers, even on a backlog of several games."""

    retry_errors = True

    def __init__(self, table: Table, status: Status, *, log_path: Path | None = None):
        self.table, self.status = table, status
        self.seat_of = {install.hotseat_seat_tag(table.tag, seat): seat for seat in solo.SEATS}
        self.loaded: set[int] = set()
        self.games: list[tuple[dict, set[int]]] = []
        self.wakes: set[str] = set()
        targets = {name: table.run_dir / name for name in self.seat_of}
        super().__init__({table.tag: table.run_dir, **targets}, log_path=log_path,
                         on_wake=self.wakes.add, on_event=self.heard)

    def heard(self, run: str, event: dict) -> None:
        kind = event.get("kind")
        if run == self.table.tag and kind == "solo_game":
            self.games.append((event, self.loaded))
            self.loaded = set()
            self.status.load(event)
        elif run == self.table.tag and kind == "solo_alive":
            self.status.alive(event["alive_seats"])
        elif run in self.seat_of:
            seat = self.seat_of[run]
            if kind == "loaded" and event.get("ctx") == "agent":
                self.loaded.add(seat)
            self.status.hear(event, seat)

    def pump(self) -> int:
        # The demultiplexer writes the whole batch before running its callbacks.
        # Reset here, outside their exception handlers, before the next read. What is
        # refused (`keep_going`) stays in `games` or `wakes` for the next pump.
        # Before the game starts, the file need not exist yet. After a game
        # announces itself, a broken log must reach the session retry loop.
        copied = super().pump(require_log=bool(self.table.games or self.games))
        if self.games:
            event, loaded = self.games[-1]
            # The batch may end between the next game's agent scripts and
            # its announcement. Preserve those markers for the next read.
            self.table.seat(event, self, loaded=loaded | self.loaded, count=len(self.games))
            self.games.clear()
            self.wakes.clear()
        for run in list(self.wakes):
            if self.table.brains is not None and run in self.seat_of:
                self.table.brains.wake(self.seat_of[run])
            self.wakes.discard(run)
        return copied


def keep_going(one_pass, stopped: threading.Event, log, *, clock=time.monotonic) -> tuple[int, str]:
    """`one_pass` again and again until it says why the session is over: (exit status, why).

    A computer short of memory refuses single calls, and the next one works. On 2026-12-25
    one refusal (WinError 1450) in turn 31 ended a session, and the game's own AI played
    all five rivals from there on. Only what fails for `PATIENCE_S` without a break ends it."""
    since = told = None  # when it began to fail, and when the log last said so
    while not stopped.is_set():
        try:
            over = one_pass()
            if over is not None:
                return 0, over
            if since is not None:
                if told >= since:
                    log(f"CIVVIS goes on after {clock() - since:.1f} s")
                since = None
        except Exception as error:  # noqa: BLE001 - whatever it was, the game is still there
            now = clock()
            since = now if since is None else since
            what = str(error) or type(error).__name__
            if now - since >= PATIENCE_S:
                reason = f"CIVVIS could not prepare the rivals' turns. {what}"
                log(reason)
                return 1, reason
            try:
                if told is None or now - told >= TOLD_S:
                    told = now
                    at = traceback.extract_tb(error.__traceback__)[-1]
                    log(f"trying again: {what} ({at.name}, {Path(at.filename).name}:{at.lineno})")
                time.sleep(AGAIN_S)
            except OSError:
                pass  # refused as well
    return 0, "stopped"


def persons_own(settings: dict) -> dict:
    """The seats' settings without what a person's own setup decides. The lists of seats
    AI fix may play belong to our test games: an empty one would keep it from going on
    when this program stops."""
    return {**settings, "VictoriesOff": [], **{key: None for key in (
        "MaxTurns", "Difficulty", "PlayerDifficulty", "GameSpeed", "MapScript", "MapSize", "Leader",
        "HumanPlayers", "AiFixSeats", "AiFixTrial", "AiFixRest", "AiFixLevers")}}


def pack(journal: Path) -> None:
    """`events.jsonl` -> `events.jsonl.gz`, whole or not at all."""
    packed = journal.with_name(journal.name + ".gz")
    draft = packed.with_name(packed.name + ".tmp")
    with journal.open("rb") as plain, gzip.open(draft, "wb", compresslevel=1) as out:
        shutil.copyfileobj(plain, out, 1 << 20)
    draft.replace(packed)
    journal.unlink()


def tidy(root: Path, current: Path) -> None:
    """Keep the sessions before this one from filling a player's disk. A rival's log of a
    whole game is 65 to 85 MB (five live games of 2026-12-22 to 24), so five rivals leave
    some 350 MB a game, and with a program that starts by itself nobody sees it grow. The
    newest `SESSIONS_KEPT` stay, packed to about a seventh and without their copy of the
    engine; older ones go. Only folders marked `SESSION`: ours, and Hot Seat's, stay."""
    earlier = sorted((mark.parent for mark in root.glob(f"*/{SESSION}") if mark.parent != current),
                     key=lambda run_dir: run_dir.name.partition("-")[2], reverse=True)
    for run_dir in earlier[SESSIONS_KEPT:]:
        shutil.rmtree(run_dir, ignore_errors=True)
    for run_dir in earlier[:SESSIONS_KEPT]:
        for path in (run_dir / hotseat.ORDERS_NAME, *run_dir.rglob("events*.jsonl")):
            try:
                if path.name == hotseat.ORDERS_NAME:
                    path.unlink(missing_ok=True)
                elif path.stat().st_size:
                    pack(path)
            except OSError:
                pass  # held open by a virus scanner, or the disk is full: the next session tries again


def person(args: argparse.Namespace) -> int:
    """`--person`: be there for the Single Player games a person starts."""
    if args.from_game and sys.platform == "darwin" and not env.game_pids():
        return 0  # start_with_civ.py: the log folder also changes as the game closes
    tag = args.tag or f"single-{datetime.now(timezone.utc):%Y%m%dT%H%M%SZ}"
    # Beside the Hot Seat runs, where `civvis-hotseat --stop` and the window look.
    run_dir = hotseat.RUN_ROOT / tag
    run_dir.mkdir(parents=True, exist_ok=True)
    off_the_record(run_dir)
    log = hotseat.Log(run_dir / "hotseat.log")
    with log.handle:
        return _play_person(args, tag, run_dir, log)


def _play_person(args: argparse.Namespace, tag: str, run_dir: Path, log: hotseat.Log) -> int:
    orders_db = run_dir / "orders.sqlite"
    if "'" in str(orders_db) or "\\" in hotseat.mod_path(orders_db):
        log(f"{run_dir} has a quote or a backslash in it, which the game cannot open")
        return 2
    if not gamelock.acquire(tag, require_verification_intent=False, honour_operator_halt=False):
        log(f"another run holds Civ VI: {gamelock.foreign_run(tag) or gamelock.describe()}")
        if args.from_game and not args.tag:  # nobody asked for this one
            log.handle.close()
            shutil.rmtree(run_dir, ignore_errors=True)
        return 6
    if hotseat.FROZEN and OWN_NAME.match(tag):
        (run_dir / SESSION).touch()
        # Beside the game, which is loading: it waits for nothing here.
        threading.Thread(target=tidy, args=(run_dir.parent, run_dir), daemon=True).start()
    beat = hotseat.HarnessBeat(orders_db, tag)
    table: Table | None = None
    relay: watch.HotseatLogDemux | None = None
    stopped = threading.Event()
    status, reason = Status(run_dir), "stopped"
    for number in (signal.SIGTERM, signal.SIGINT):
        signal.signal(number, lambda *_: stopped.set())
    try:
        binary = hotseat.freeze_binary(engine(args.bin), run_dir)
        settings, genes, lanes = seat_settings(args, tag, orders_db, binary, run_dir, log)
        settings = persons_own(settings)
        import civ6_brain  # noqa: PLC0415 - only a playing run pays for it
        civ6_brain.connect(orders_db).close()
        folder, changed = mod_in_place(log)
        config = dict(settings, RunTag=tag, HarnessRun=tag, OrdersDb=hotseat.mod_path(orders_db),
                      HarnessFreshSeconds=hotseat.HARNESS_FRESH_S,
                      AgentBodySha256=solo.body_sha256(folder))
        table = Table(run_dir, tag, orders_db, binary, genes, lanes, log, args.victory,
                      named=settings.get("SoloNamed", False))
        relay = SoloRelay(table, status)
        # A game that was open when its mod folder changed has not read it.
        blind = set(env.game_pids()) if changed else set()
        ready = False
        # Started by the game, it ends with that game, whether or not its mod folder is new.
        seen, looked = args.from_game and bool(env.game_pids()), 0.0

        def one_pass() -> str | None:
            nonlocal blind, seen, looked, ready
            if (run_dir / "stop.json").is_file():
                return "stopped"
            if time.monotonic() - looked >= GAME_LOOK_S:
                looked = time.monotonic()
                pids = set(env.game_pids())
                if blind and not blind & pids:
                    blind = set()
                    if ready:
                        status.say(phase="ready")
                if args.with_game and seen and not pids:
                    return "Civ VI closed"
                seen = seen or bool(pids - blind)
            # The scripts hand back the rivals if this row expires. Only
            # advertise the session once Civ VI can see its first heartbeat.
            if not beat.beat():
                raise OSError("Could not update the Single Player heartbeat in orders.sqlite")
            if not ready:
                solo.publish(config, settings)
                hotseat.write_current({"tag": tag, "pid": os.getpid(), "run_dir": str(run_dir), "mode": "single-player"})
                status.say(phase="restart" if blind else "ready", seats=[], lineup=None, turn=None)
                # The window launches Civ VI as soon as it sees config.json.
                draft = run_dir / "config.tmp"
                draft.write_text(json.dumps(config, indent=1, default=str), encoding="utf-8")
                draft.replace(run_dir / "config.json")
                log("ready: start or load a Single Player game in Civ VI" if not blind else
                    "quit Civ VI and start it again, so that it sees the mod")
                ready = True
            watch.relay_for([relay], 0.5, READ_S)
            if table.brains is not None:
                table.brains.keep_alive()
            with contextlib.suppress(OSError):
                status.say()  # again, if the window's file was refused
            return None

        exit_status, reason = keep_going(one_pass, stopped, log)
        return exit_status
    finally:
        # The mod reads the missing beat within seconds and stands down.
        beat.clear()
        if table is not None:
            table.stop()
        if relay is not None:
            relay.close()
        gamelock.release()
        current = hotseat.read_current()
        if current and current.get("pid") == os.getpid():
            hotseat.CURRENT.unlink(missing_ok=True)
        status.say(phase="ended", reason=reason)
        log("stopped: Civ VI plays its computer players itself from here")


def engine_readback(run_dir: Path, offsets: dict[int, int], difficulty: int) -> dict:
    """Prove the requested engine really moved. The game can give a seat the
    right bonuses while its own AI quietly takes every turn instead.
    """
    checked = {}
    for seat, offset in offsets.items():
        name = install.hotseat_seat_tag(run_dir.name, seat)
        path = run_dir / name / "events.jsonl"
        receipt = checked[str(seat)] = {}
        if not path.exists():
            continue
        with path.open("rb") as events:
            events.seek(offset)
            for line in events:
                try:
                    event = json.loads(line)
                except (json.JSONDecodeError, UnicodeDecodeError):
                    continue
                if not isinstance(event, dict) or event.get("run") != name:
                    continue
                if event.get("kind") == "state":
                    receipt["difficulty"] = event.get("bonus_difficulty")
                    if receipt["difficulty"] != difficulty:
                        break
                if (event.get("kind") == "orders" and event.get("source") == "civvis"
                        and event.get("applied", 0) > 0 and receipt.get("difficulty") == difficulty):
                    receipt["first_order_turn"] = event["turn"]
                    break
    missing = [seat for seat, row in checked.items() if "first_order_turn" not in row]
    return {"difficulty": difficulty, "seats": checked, "unverified": missing}


def main(argv: list[str] | None = None) -> int:
    ap = parser()
    args = ap.parse_args(argv)
    if args.person:
        if args.ai_fix_difficulty is not None or any(
                flag.partition("=")[0] == "--ai-fix-difficulty" for flag in args.play):
            ap.error("with --person choose CIVVIS bonuses in Advanced Setup")
        return person(args)
    # Reject a missing or out-of-range seat before creating the run or
    # starting any decision workers. --players and --map-size are forwarded.
    setup = play.build_parser().parse_args(["--difficulty", args.difficulty, *args.play])
    if setup.solo_seats is not None:
        ap.error("use --seats once before -- to choose the engine seats")
    if setup.ai_fix_difficulty is not None and args.ai_fix_difficulty is not None:
        ap.error("give --ai-fix-difficulty only once")
    setup.ai_fix_difficulty = args.ai_fix_difficulty or setup.ai_fix_difficulty
    setup.solo_seats = args.seats
    try:
        majors = play.requested_players(setup) or 0
        seats = play.ai_bonuses.engine_seats(args.seats, majors)
        setup.rival_mods = play.rival_mods.parse_opponents(setup.rival_mods)
        play.ai_bonuses.config(setup, majors)
    except ValueError as error:
        ap.error(str(error))
    tag = args.tag or f"solo-{datetime.now(timezone.utc):%Y%m%dT%H%M%SZ}"
    run_dir = play.RUN_ROOT / tag
    run_dir.mkdir(parents=True, exist_ok=True)
    off_the_record(run_dir)
    orders_db = run_dir / "orders.sqlite"
    binary = hotseat.freeze_binary(engine(args.bin), run_dir)
    log = hotseat.Log(run_dir / "solo.log")
    settings, genes, lanes = seat_settings(args, tag, orders_db, binary, run_dir, log)
    orders_db.with_name("solo-settings.json").write_text(json.dumps(settings, indent=1, default=str))
    goals = share_out(seats, {"seed": tag}) if args.victory == "civvis" else args.victory
    brains = hotseat.Brains(run_dir, tag, seats, orders_db, binary, goals, log,
                            genes, 0.01, prewarm=True, explain=False)
    brains.lane_treatments = lanes
    # The journals append. A continuation can reuse a tag, but its readback
    # must never accept a previous session's level or order.
    offsets = {}
    for seat in seats:
        path = run_dir / install.hotseat_seat_tag(tag, seat) / "events.jsonl"
        offsets[seat] = path.stat().st_size if path.exists() else 0
    child = subprocess.Popen(play_command(args, tag, orders_db, genes), cwd=HERE.parent)

    def stop(_signum, _frame):
        child.terminate()

    signal.signal(signal.SIGTERM, stop)
    signal.signal(signal.SIGINT, stop)
    bridges = []
    for seat in seats:
        name = install.hotseat_seat_tag(tag, seat)
        (run_dir / name).mkdir(exist_ok=True)
        bridges.append(watch.EventLogBridge(run_dir / name, tag=name))
    brains.start_all()
    try:
        while child.poll() is None:
            watch.relay_for(bridges, 0.5, READ_S)
            brains.keep_alive()
    finally:
        for bridge in bridges:
            bridge.pump()
        brains.stop()
    if setup.ai_fix_difficulty is not None and child.returncode in (0, 1) and (run_dir / "summary.json").is_file():
        summary = json.loads((run_dir / "summary.json").read_text())
        if summary.get("outcome"):
            check = engine_readback(run_dir, offsets, setup.ai_fix_difficulty)
            check["bonuses_verified"] = bool((summary.get("ai_bonuses") or {}).get("took"))
            (run_dir / "solo-readback.json").write_text(json.dumps(check, indent=2) + "\n")
            if check["unverified"] or not check["bonuses_verified"]:
                log(f"Could not verify the engine seats or bonuses. See {run_dir / 'solo-readback.json'}")
                return 2
    return child.returncode


if __name__ == "__main__":
    raise SystemExit(main())
