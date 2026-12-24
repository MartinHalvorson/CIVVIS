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

    python3 tools/civ6_solo.py --person

is the other way round: a person sets up and plays an ordinary Single Player
game, and while this runs beside it CIVVIS plays the computer players that
"Choose AI" gives it. It starts nothing, presses nothing and changes no setting;
the mod's half is `civ6_control/solo.py`.
"""

from __future__ import annotations

import argparse
import json
import signal
import subprocess
import sys
import threading
import time
from datetime import datetime, timezone
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import civ6_hotseat as hotseat  # noqa: E402
import civ6_play as play  # noqa: E402
import civ6_env as env  # noqa: E402
from civ6_control import gamelock, install, solo, watch  # noqa: E402

READ_S = 0.02
#: "Choose AI" (rivals/CivvisSetup.sql) -> the lane every CIVVIS seat plays; any
#: other choice leaves each seat to pick its own.
LINEUP_LANES = {"holy": "religious", "tourist": "culture", "moonshot": "science",
                "siege": "domination", "swing": "diplomatic"}


def parser() -> argparse.ArgumentParser:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--seats", default="1,2,3,4,5", help="the rivals' seats CIVVIS plays")
    ap.add_argument("--difficulty", default="DIFFICULTY_DEITY")
    ap.add_argument("--max-turns", type=int, default=250)
    ap.add_argument("--victory", default="civvis", help="the lane every engine seat plays")
    ap.add_argument("--bin", type=Path, default=None, help="the civvis_orders binary")
    ap.add_argument("--tag", default=None)
    ap.add_argument("--with", dest="treatments", action="append", default=[], metavar="GENE")
    ap.add_argument("--genome", choices=hotseat.GENOMES, default="live")
    ap.add_argument("--diag", action="store_true", help="log each seat's yields as a person's and as a computer's")
    ap.add_argument("--extra-lua", type=Path, default=None,
                    help="a developer's Lua file, put after both turn scripts")
    ap.add_argument("--seat0-engine", action="store_true", help="an engine for seat 0 too")
    ap.add_argument("--person", action="store_true",
                    help="play the computer rivals of the Single Player games a person starts")
    ap.add_argument("play", nargs="*", help="further civ6_play.py arguments, after --")
    return ap


def engine(asked: Path | None) -> Path:
    for path in (asked, HERE.parent / "target" / "release" / "civvis_orders"):
        if path is not None and path.is_file():
            return path.resolve()
    raise SystemExit("no engine: build target/release/civvis_orders or name one with --bin")


def seat_settings(args: argparse.Namespace, tag: str, orders_db: Path, binary: Path,
                  run_dir: Path, log) -> tuple[dict, list[str], dict[str, list[str]]]:
    """The mod settings of a seat the engine plays, its decider's genes, and those
    a seat of each lane adds: the live ladder's, exactly as a Hot Seat seat gets
    them (`hotseat_config`)."""
    table = argparse.Namespace(genome=args.genome)
    hotseat.live_genome(table, binary, run_dir, log)
    genes = list(dict.fromkeys(table.treatments + args.treatments))
    flags = ["--tag", tag, "--difficulty", args.difficulty, "--max-turns", str(args.max_turns),
             "--civvis-decides", "--civvis-victory", args.victory, "--orders-db", str(orders_db)]
    for gene in genes:
        flags += ["--civvis-with", gene]
    settings = play.build_parser().parse_args(flags)
    hotseat.shipped_mod_genes(table, settings)
    if args.genome == "live":
        play.apply_tree_mod_arms(settings, hotseat.MOD_ARMS_FILE)
    config = play.build_config(settings)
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


def play_command(args: argparse.Namespace, tag: str, orders_db: Path) -> list[str]:
    command = [sys.executable, str(HERE / "civ6_play.py"), "--tag", tag, "--solo-seats", args.seats,
               "--solo-settings", str(orders_db.with_name("solo-settings.json")),
               "--difficulty", args.difficulty, "--max-turns", str(args.max_turns),
               "--orders-db", str(orders_db)]
    if args.seat0_engine:
        command += ["--civvis-decides", "--civvis-bin", str(engine(args.bin))]
    return command + list(args.play)


def mod_in_place(log) -> Path:
    """The folder whose files play: the subscribed CIVVIS AI fix once it carries
    them, else a mod of their own in the folder Civ VI reads a player's mods from."""
    own = (env.scanned_user_mods_dir() or env.mods_dir()) / solo.MOD_NAME
    root = env.macos_workshop_dir() if not env.on_windows() else None
    for found in (root.glob(f"*/{solo.BODY}.lua") if root is not None and root.is_dir() else ()):
        if own.is_dir():
            install._remove(own)
        log(f"CIVVIS AI fix from Steam plays: {found.parent}")
        return found.parent
    solo.build(own)
    log(f"the CIVVIS Single Player mod is at {own}")
    return own


class Table:
    """The seats of the game that is loaded now, and their workers."""

    def __init__(self, run_dir: Path, tag: str, orders_db: Path, binary: Path, genes: list[str],
                 lanes: dict[str, list[str]], log):
        self.run_dir, self.tag, self.orders_db, self.binary = run_dir, tag, orders_db, binary
        self.genes, self.lanes, self.log = genes, lanes, log
        self.brains: hotseat.Brains | None = None
        self.games = 0

    def seat(self, event: dict, relay) -> list[int]:
        """A game was loaded (`solo_game`): new workers for its seats. The boards of
        the game before it, or of the turns a reload undid, are put away first."""
        self.stop()
        seats = [int(seat) for seat in event.get("seats") or []]
        self.games += 1
        if self.games > 1:
            relay.close()
            hotseat._reset_session_storage(self.orders_db, self.run_dir, self.tag,
                                           list(solo.SEATS), self.games)
        if not seats:
            self.log("this game has no computer player for CIVVIS (Choose AI: "
                     f"{event.get('lineup') or 'not set'})")
            return seats
        lane = LINEUP_LANES.get(str(event.get("lineup")), "civvis")
        self.brains = hotseat.Brains(self.run_dir, self.tag, seats, self.orders_db, self.binary,
                                     lane, self.log, self.genes, 0.01, wake_stdin=True,
                                     prewarm=True, explain=False)
        self.brains.lane_treatments = self.lanes
        self.brains.start_all()
        self.log(f"CIVVIS plays {len(seats)} rival{'s' if len(seats) != 1 else ''} from turn "
                 f"{event.get('turn')} (seats {', '.join(map(str, seats))})")
        return seats

    def stop(self) -> None:
        if self.brains is not None:
            self.brains.stop()
            self.brains = None


def person(args: argparse.Namespace) -> int:
    """`--person`: be there for the Single Player games a person starts."""
    tag = args.tag or f"single-{datetime.now(timezone.utc):%Y%m%dT%H%M%SZ}"
    run_dir = play.RUN_ROOT / tag
    run_dir.mkdir(parents=True, exist_ok=True)
    orders_db = run_dir / "orders.sqlite"
    log = hotseat.Log(run_dir / "solo.log")
    if "'" in str(orders_db) or "\\" in hotseat.mod_path(orders_db):
        log(f"{run_dir} has a quote or a backslash in it, which the game cannot open")
        return 2
    if not gamelock.acquire(tag, require_verification_intent=False, honour_operator_halt=False):
        log(f"another run holds Civ VI: {gamelock.foreign_run(tag) or gamelock.describe()}")
        return 6
    beat = hotseat.HarnessBeat(orders_db, tag)
    table: Table | None = None
    relay: watch.HotseatLogDemux | None = None
    stopped = threading.Event()
    for number in (signal.SIGTERM, signal.SIGINT):
        signal.signal(number, lambda *_: stopped.set())
    try:
        binary = hotseat.freeze_binary(engine(args.bin), run_dir)
        settings, genes, lanes = seat_settings(args, tag, orders_db, binary, run_dir, log)
        # What the person's own setup decides, never this program.
        settings.update({key: None for key in (
            "MaxTurns", "Difficulty", "PlayerDifficulty", "GameSpeed", "MapScript", "MapSize",
            "Leader", "HumanPlayers")}, VictoriesOff=[])
        import civ6_brain  # noqa: PLC0415 - only a playing run pays for it
        civ6_brain.connect(orders_db).close()
        beat.beat()
        mod_in_place(log)
        config = dict(settings, RunTag=tag, HarnessRun=tag, OrdersDb=hotseat.mod_path(orders_db),
                      HarnessFreshSeconds=hotseat.HARNESS_FRESH_S,
                      AgentBodySha256=solo.body_sha256())
        solo.publish(config, settings)
        table = Table(run_dir, tag, orders_db, binary, genes, lanes, log)
        games: list[dict] = []
        seat_of = {install.hotseat_seat_tag(tag, seat): seat for seat in solo.SEATS}

        def heard(run: str, event: dict) -> None:
            if run == tag and event.get("kind") == "solo_game":
                games.append(event)

        def wake(run: str) -> None:
            if run in seat_of and table.brains is not None:
                table.brains.wake(seat_of[run])

        relay = watch.HotseatLogDemux({tag: run_dir, **{name: run_dir / name for name in seat_of}},
                                      on_wake=wake, on_event=heard)
        log("ready: start or load a Single Player game in Civ VI (if it is already open, restart it "
            "once so it sees the mod)")
        while not stopped.is_set() and not (run_dir / "stop.json").is_file():
            beat.beat()
            watch.relay_for([relay], 0.5, READ_S)
            while games:
                table.seat(games.pop(0), relay)
            if table.brains is not None:
                table.brains.keep_alive()
    finally:
        # The mod reads the missing beat within seconds and stands down.
        beat.clear()
        if table is not None:
            table.stop()
        if relay is not None:
            relay.close()
        gamelock.release()
        log("stopped: Civ VI plays its computer players itself from here")
    return 0


def main(argv: list[str] | None = None) -> int:
    args = parser().parse_args(argv)
    if args.person:
        return person(args)
    seats = sorted({int(seat) for seat in args.seats.split(",")})
    tag = args.tag or f"solo-{datetime.now(timezone.utc):%Y%m%dT%H%M%SZ}"
    run_dir = play.RUN_ROOT / tag
    run_dir.mkdir(parents=True, exist_ok=True)
    off_the_record(run_dir)
    orders_db = run_dir / "orders.sqlite"
    binary = hotseat.freeze_binary(engine(args.bin), run_dir)
    log = hotseat.Log(run_dir / "solo.log")
    settings, genes, lanes = seat_settings(args, tag, orders_db, binary, run_dir, log)
    orders_db.with_name("solo-settings.json").write_text(json.dumps(settings, indent=1, default=str))
    brains = hotseat.Brains(run_dir, tag, seats, orders_db, binary, args.victory, log,
                            genes, 0.01, prewarm=True, explain=False)
    brains.lane_treatments = lanes
    child = subprocess.Popen(play_command(args, tag, orders_db), cwd=HERE.parent)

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
    return child.returncode


if __name__ == "__main__":
    raise SystemExit(main())
