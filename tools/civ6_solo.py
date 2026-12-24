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
"""

from __future__ import annotations

import argparse
import json
import signal
import subprocess
import sys
import time
from datetime import datetime, timezone
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import civ6_hotseat as hotseat  # noqa: E402
import civ6_play as play  # noqa: E402
from civ6_control import install, watch  # noqa: E402

READ_S = 0.02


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
    ap.add_argument("play", nargs="*", help="further civ6_play.py arguments, after --")
    return ap


def engine(asked: Path | None) -> Path:
    for path in (asked, HERE.parent / "target" / "release" / "civvis_orders"):
        if path is not None and path.is_file():
            return path.resolve()
    raise SystemExit("no engine: build target/release/civvis_orders or name one with --bin")


def seat_settings(args: argparse.Namespace, tag: str, orders_db: Path, binary: Path,
                  run_dir: Path, log) -> tuple[dict, list[str]]:
    """The mod settings of a seat the engine plays, and its decider's genes: the
    live ladder's, exactly as a Hot Seat seat gets them (`hotseat_config`)."""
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
    return config, genes


def play_command(args: argparse.Namespace, tag: str, orders_db: Path) -> list[str]:
    command = [sys.executable, str(HERE / "civ6_play.py"), "--tag", tag, "--solo-seats", args.seats,
               "--solo-settings", str(orders_db.with_name("solo-settings.json")),
               "--difficulty", args.difficulty, "--max-turns", str(args.max_turns),
               "--orders-db", str(orders_db)]
    if args.seat0_engine:
        command += ["--civvis-decides", "--civvis-bin", str(engine(args.bin))]
    return command + list(args.play)


def main(argv: list[str] | None = None) -> int:
    args = parser().parse_args(argv)
    seats = sorted({int(seat) for seat in args.seats.split(",")})
    tag = args.tag or f"solo-{datetime.now(timezone.utc):%Y%m%dT%H%M%SZ}"
    run_dir = play.RUN_ROOT / tag
    run_dir.mkdir(parents=True, exist_ok=True)
    orders_db = run_dir / "orders.sqlite"
    binary = hotseat.freeze_binary(engine(args.bin), run_dir)
    log = hotseat.Log(run_dir / "solo.log")
    settings, genes = seat_settings(args, tag, orders_db, binary, run_dir, log)
    orders_db.with_name("solo-settings.json").write_text(json.dumps(settings, indent=1, default=str))
    brains = hotseat.Brains(run_dir, tag, seats, orders_db, binary, args.victory, log,
                            genes, 0.01, prewarm=True, explain=False)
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
