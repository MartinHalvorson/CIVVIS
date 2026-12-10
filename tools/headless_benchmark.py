#!/usr/bin/env python3
"""The headless benchmark: the fastest one game is played, and the most games a second.

The benchmark (operator 2026-12-09: "we should visibly benchmark headless
game fastest latency and highest throughput"). A headless game is the
simulator playing with no screen to draw: `gene_screen`, the program the
self-play tournament plays on. The write-up is `docs/HEADLESS_BENCHMARK.md`;
the recorded runs are `data/performance/headless_benchmark.json`, and the
Performance page shows the record of each (`beta/performance_page.py`,
`headless`).

    tools/headless_benchmark.py --list
    tools/headless_benchmark.py --binary target/release/gene_screen --only latency
    tools/headless_benchmark.py --binary B --only throughput --quiesce --record
    tools/headless_benchmark.py --binary B --setup duel --mode simultaneous --only latency

## The two figures

- **Latency** is one game: the seconds from launching the program to its
  finished game on the disk, with nothing else asked of the program. Each
  game is a process of its own, one after another, from a fixed block of
  seeds. The fastest game is the figure; the middle game stands beside it,
  because the fastest is also the luckiest (a game won early is a short one).
- **Throughput** is the machine: games finished a second with one worker on
  every core, each playing one game after another. It is the games-per-minute
  test (`tools/games_per_minute.py`, `docs/GAMES_PER_MINUTE.md`) and is played
  by that tool's own clock, a cold first minute and the measured minutes
  after it.

## The games

`SETUPS` names them. The standard game is the one every other benchmark here
plays. The two smaller ones are Civilization VI's own rows for four players
and for two (`CIV6_MAP_SIZES`), on the maps the site already plays them on.

## The two ways of taking a turn

`MODES` names them. `sequential` is the game as the tournament plays it: one
seat after another on one thread. `simultaneous` is the fast self-play mode
(`gene_screen --turn-structure simultaneous`, `docs/SIMULTANEOUS_TURNS.md`):
every seat plans its turn at once against the board as the turn began, one
planner thread a seat, and the plans are committed in seat order. It is a
different game with the same rules and the same agents, so its games are a
latency of their own and never stand in for the sequential ones. Throughput
is measured sequentially only: with a game on every core there is no idle
core left for a second planner.

## A quiet machine

`--quiesce` is the games-per-minute tool's own: it holds the live Civilization
VI game through the operator's Pause, switches the CPU-headroom guard off and
stops other batch work for the length of the run, and puts all of it back.
Every-core throughput needs it. One game on one thread does not, and a
latency run without it says what else the machine was doing.
"""

from __future__ import annotations

import argparse
import json
import os
import signal
import subprocess
import sys
import tempfile
import time
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

TOOLS = Path(__file__).resolve().parent
REPO = TOOLS.parent
LEDGER = REPO / "data" / "performance" / "headless_benchmark.json"

sys.path.insert(0, str(TOOLS))
import games_per_minute as gpm  # noqa: E402

#: The block of seeds every latency run plays from: the block the speed
#: timeline's one-core reading plays (`docs/SPEEDUP_TIMELINE.md`), so the
#: standard game's sequential run is that reading's twelve games.
SEED_BASE = 20261122000000
#: Games a latency run plays of each game and mode.
GAMES = 12

#: The games, the standard one first. `args` are what `gene_screen` is given
#: past its defaults; `players` is how many seats plan a turn at once.
SETUPS: list[dict[str, Any]] = [
    {
        "key": "standard",
        "name": "6P Continents",
        "about": "six players and nine city-states on a 74x46 Continents map, Online speed, 250 turns",
        "players": 6,
        "args": [],
    },
    {
        "key": "tennis4",
        "name": "4P Tennis Ball",
        "about": "four players and six city-states on a 60x38 Tennis Ball map, Online speed, 250 turns",
        "players": 4,
        "args": ["--players", "4", "--width", "60", "--height", "38", "--city-states", "6",
                 "--map", "tenins_ball"],
    },
    {
        "key": "duel",
        "name": "2P Pangaea duel",
        "about": "two players and three city-states on a 44x26 Pangaea map, Online speed, 250 turns",
        "players": 2,
        "args": ["--players", "2", "--width", "44", "--height", "26", "--city-states", "3",
                 "--map", "pangaea"],
    },
]

#: The two ways of taking a turn, and what `gene_screen` is given for each.
MODES: dict[str, list[str]] = {
    "sequential": [],
    "simultaneous": ["--turn-structure", "simultaneous"],
}

#: Measured minutes of a throughput run, after its cold first one. The
#: standard game takes most of a minute on its worker, so it gets the three
#: its record runs have had; a smaller game is finished in seconds.
MINUTES = {"standard": 3}
MINUTES_OTHERWISE = 1


def setup_named(key: str) -> dict[str, Any]:
    for setup in SETUPS:
        if setup["key"] == key:
            return setup
    raise KeyError(key)


def threads(setup: dict[str, Any], mode: str) -> int:
    """Threads one game plays on: one, or a planner for every seat."""
    return setup["players"] if mode == "simultaneous" else 1


def game_args(setup: dict[str, Any], mode: str) -> list[str]:
    return [*setup["args"], *MODES[mode]]


# ── latency ─────────────────────────────────────────────────────────────────


def middle(values: list[float]) -> float:
    """The middle value, the upper of the two where there is no one middle."""
    ordered = sorted(values)
    return ordered[len(ordered) // 2]


def read_game(rows: Path) -> tuple[dict[str, Any], dict[str, Any]]:
    """The header and the first game of a rows file: every seat of a game
    writes a row with the game's whole time, and the first is the game."""
    header: dict[str, Any] = {}
    game: dict[str, Any] | None = None
    for line in rows.read_text().splitlines():
        if not line.strip():
            continue
        row = json.loads(line)
        if row.get("kind") == "header":
            header = row
        elif "seed" in row and game is None:
            game = row
    if game is None:
        raise RuntimeError(f"{rows} holds no finished game")
    return header, game


def play_one(binary: Path, cwd: Path | None, seed: int, args: list[str], out: Path) -> dict[str, Any]:
    """One game as a process of its own, timed from its launch to its exit,
    by which time its rows are on the disk."""
    command = [str(binary), "--games", "1", "--target-games", "1", "--start-seed", str(seed),
               "--jobs", "1", "--out", str(out), "--quiet", *args]
    cpu_before = gpm.children_cpu_seconds()
    start = time.monotonic()
    done = subprocess.run(command, cwd=cwd, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
    wall = time.monotonic() - start
    cpu = gpm.children_cpu_seconds() - cpu_before
    if done.returncode != 0:
        raise RuntimeError(
            f"gene_screen exited {done.returncode} on seed {seed}: "
            f"{done.stderr.decode(errors='replace').strip()[-400:]}"
        )
    header, game = read_game(out)
    return {
        "header": header,
        "game": {
            "seed": seed,
            "seconds": round(wall, 3),
            "game_seconds": round(float(game.get("secs") or 0.0), 3),
            "cpu_seconds": round(cpu, 3),
            "turn": game.get("turn"),
            "victory": game.get("victory"),
        },
    }


def summarise_latency(games: list[dict[str, Any]]) -> dict[str, Any]:
    """The figures of a latency run from its games: the fastest game (the
    figure) with the turn it ended on and how, the middle game, and what a
    turn took by the games' own clocks."""
    quickest = min(games, key=lambda game: game["seconds"])
    turns = sum(game.get("turn") or 0 for game in games)
    inside = sum(game["game_seconds"] for game in games)
    return {
        "fastest_seconds": quickest["seconds"],
        "fastest": {key: quickest.get(key) for key in ("seed", "turn", "victory", "game_seconds")},
        "median_seconds": middle([game["seconds"] for game in games]),
        "mean_seconds": round(sum(game["seconds"] for game in games) / len(games), 3),
        "mean_game_seconds": round(inside / len(games), 3),
        "mean_cpu_seconds": round(sum(game["cpu_seconds"] for game in games) / len(games), 3),
        "mean_turns": round(turns / len(games), 1),
        "ms_per_turn": round(1000 * inside / turns, 1) if turns else None,
    }


def stamp(header: dict[str, Any]) -> dict[str, Any]:
    """The build and the game a rows file's header says were played."""
    return {
        "build": {key: (header.get("build") or {}).get(key) for key in ("commit", "dirty", "binary_sha256")},
        "played": {key: header.get(key) for key in
                   ("players", "width", "height", "map", "speed", "turns", "city_states", "turn_structure")},
    }


def latency(binary: Path, cwd: Path | None, setup: dict[str, Any], mode: str, games: int, seed_base: int,
            run_dir: Path, quiesced: bool, log) -> dict[str, Any]:
    """One latency run: `games` games of one setup in one mode, one at a time."""
    args = game_args(setup, mode)
    load = os.getloadavg()[0]
    others = gpm.cpu_sample(set())
    taken = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    played, header = [], {}
    for index in range(games):
        out = run_dir / f"latency-{setup['key']}-{mode}-{index:02d}.jsonl"
        one = play_one(binary, cwd, seed_base + index, args, out)
        header = one["header"]
        played.append(one["game"])
        game = one["game"]
        log(f"{setup['name']} {mode}: seed +{index} in {game['seconds']:.2f} s"
            f" (turn {game['turn']}, {game['victory']})")
    return {
        "kind": "latency",
        "setup": setup["key"],
        "mode": mode,
        "threads": threads(setup, mode),
        "taken": taken,
        **summarise_latency(played),
        "games": played,
        "seed_base": seed_base,
        "game_args": args,
        "machine": gpm.machine(),
        **stamp(header),
        "conditions": {
            "quiesced": quiesced,
            "load_before": round(load, 1),
            "others_cpu_cores": round(others["others"] / 100, 1),
            "top_others": [[name, round(cpu / 100, 1)] for name, cpu in others["top_others"]],
            "cpu_speed_limit": gpm.speed_limit(),
        },
    }


# ── throughput ──────────────────────────────────────────────────────────────


def throughput(binary: Path, cwd: Path | None, setup: dict[str, Any], workers: int, minutes: int,
               seed_base: int, run_dir: Path, quiesced: bool, log) -> dict[str, Any]:
    """One throughput run: the games-per-minute test on one setup."""
    run_dir.mkdir(parents=True, exist_ok=True)
    args = argparse.Namespace(
        binary=str(binary), cwd=str(cwd) if cwd else None, workers=workers, minutes=minutes,
        seed_base=seed_base, game_args=game_args(setup, "sequential"), quiesce=quiesced,
    )
    result = gpm.play(args, run_dir, log)
    # That tool's `setup` is the game its header says was played; here a
    # run's `setup` is the game's key, and what was played is `played`.
    played = result.pop("setup")
    return {
        "kind": "throughput",
        "setup": setup["key"],
        "mode": "sequential",
        "games_per_second": round(result["games_per_minute"] / 60, 3),
        **result,
        "played": played,
    }


def standard_record(run: dict[str, Any]) -> bool:
    """Whether a throughput run is a games-per-minute record run as
    `docs/GAMES_PER_MINUTE.md` asks for one: the standard game, a worker on
    every core, a quiet machine on mains power and a clean stamped build."""
    return (
        run["kind"] == "throughput" and run["setup"] == "standard"
        and run["workers"] == run["machine"]["cores"]
        and bool(run["conditions"].get("quiesced"))
        and run["machine"].get("power") == "mains"
        and bool(run["build"].get("commit")) and not run["build"].get("dirty")
    )


def games_per_minute_run(run: dict[str, Any]) -> dict[str, Any]:
    """A standard throughput run as the games-per-minute ledger keeps a run."""
    kept = {key: value for key, value in run.items()
            if key not in ("kind", "setup", "mode", "games_per_second", "played")}
    return {**kept, "setup": run.get("played") or {}, "game_args": []}


# ── the ledger ──────────────────────────────────────────────────────────────


def record(runs: list[dict[str, Any]], ledger: Path | None = None) -> None:
    ledger = ledger or LEDGER
    book = json.loads(ledger.read_text()) if ledger.exists() else {
        "about": (
            "The headless benchmark: the fastest one game is played (latency) and the most "
            "games a second (throughput), by `tools/headless_benchmark.py --record`. The "
            "test is `docs/HEADLESS_BENCHMARK.md`. Newest run last."
        ),
        "setups": [{key: setup[key] for key in ("key", "name", "about")} for setup in SETUPS],
        "runs": [],
    }
    book["runs"].extend(runs)
    ledger.write_text(json.dumps(book, indent=1) + "\n")


def report(run: dict[str, Any]) -> str:
    setup = setup_named(run["setup"])
    where = run["conditions"]
    beside = f"load {where['load_before']}, everything else about {where['others_cpu_cores']} cores"
    if run["kind"] == "latency":
        quick = run["fastest"]
        return (
            f"latency · {setup['name']} · {run['mode']} ({run['threads']} thread(s)):"
            f" fastest {run['fastest_seconds']:.2f} s (turn {quick['turn']}, {quick['victory']}),"
            f" middle {run['median_seconds']:.2f} s, {run['mean_turns']} turns a game,"
            f" {run['ms_per_turn']} ms a turn · {len(run['games'])} games · {beside}"
        )
    return (
        f"throughput · {setup['name']} · {run['workers']} workers:"
        f" {run['games_per_second']:g} games/s ({run['games_per_minute']:g} a minute,"
        f" minutes {run['minutes']}), {run['turns_per_second']} turns a second,"
        f" middle game {run['median_game_seconds']} s on its worker ·"
        f" the workers had {where['workers_cpu_cores']} cores · {beside}"
    )


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--binary", help="a release `gene_screen`")
    parser.add_argument("--list", action="store_true", help="print the games and the modes")
    parser.add_argument("--only", choices=("latency", "throughput"), help="one of the two figures")
    parser.add_argument("--setup", action="append", choices=[setup["key"] for setup in SETUPS],
                        help="a game to play (default: every one); may be given again")
    parser.add_argument("--mode", action="append", choices=list(MODES),
                        help="a way of taking a turn, for latency (default: both)")
    parser.add_argument("--games", type=int, default=GAMES, help=f"games of a latency run (default {GAMES})")
    parser.add_argument("--minutes", type=int,
                        help="measured minutes of a throughput run (default: 3 for the standard game, 1 otherwise)")
    parser.add_argument("--workers", type=int, default=os.cpu_count() or 1,
                        help="workers of a throughput run (default: every core)")
    parser.add_argument("--seed-base", type=int, default=SEED_BASE)
    parser.add_argument("--cwd", help="where the games run (default: the binary's source tree)")
    parser.add_argument("--out", help="run directory (default: a new temporary one)")
    parser.add_argument("--quiesce", action="store_true",
                        help="hold the live game, switch the headroom guard off and stop other "
                             "batch work for the run")
    parser.add_argument("--hold-timeout", type=float, default=180.0,
                        help="seconds to wait for the live game to hold")
    parser.add_argument("--record", action="store_true", help=f"append the runs to {LEDGER.name}")
    parser.add_argument("--json", action="store_true", help="print the runs as JSON")
    args = parser.parse_args(argv)

    if args.list:
        for setup in SETUPS:
            print(f"{setup['key']}: {setup['name']}, {setup['about']}")
            print(f"    gene_screen {' '.join(setup['args']) or '(its defaults)'}")
        for mode, extra in MODES.items():
            print(f"{mode}: gene_screen {' '.join(extra) or '(its default)'}")
        return 0
    if not args.binary or not Path(args.binary).is_file():
        parser.error("--binary must name a built gene_screen")
    if args.games < 1 or args.workers < 1 or (args.minutes is not None and args.minutes < 1):
        parser.error("--games, --workers and --minutes are at least 1")

    def log(text: str) -> None:
        print(f"[{datetime.now(timezone.utc).strftime('%H:%M:%SZ')}] {text}", file=sys.stderr, flush=True)

    binary = Path(args.binary).resolve()
    cwd = Path(args.cwd).resolve() if args.cwd else gpm.source_tree(binary)
    setups = [setup_named(key) for key in (args.setup or [setup["key"] for setup in SETUPS])]
    modes = args.mode or list(MODES)
    run_dir = Path(args.out) if args.out else Path(tempfile.mkdtemp(prefix="headless-benchmark-"))
    run_dir.mkdir(parents=True, exist_ok=True)
    log(f"run directory {run_dir}")

    def stop(signum, _frame):  # a killed run still releases what it took
        raise KeyboardInterrupt(f"signal {signum}")

    for signum in (signal.SIGTERM, signal.SIGHUP):
        signal.signal(signum, stop)

    runs: list[dict[str, Any]] = []
    done: dict[str, Any] = {}
    journal = run_dir / "quiesce.json"
    try:
        if args.quiesce:
            log(f"to undo by hand: games_per_minute.py --release {journal}")
            try:
                done = gpm.quiesce(journal, args.hold_timeout, log)
            except BaseException:
                done = json.loads(journal.read_text()) if journal.exists() else {}
                raise
        if args.only != "throughput":
            for setup in setups:
                for mode in modes:
                    runs.append(latency(binary, cwd, setup, mode, args.games, args.seed_base,
                                        run_dir, bool(args.quiesce), log))
                    log(report(runs[-1]))
        if args.only != "latency":
            for setup in setups:
                minutes = args.minutes or MINUTES.get(setup["key"], MINUTES_OTHERWISE)
                runs.append(throughput(binary, cwd, setup, args.workers, minutes, args.seed_base,
                                       run_dir / f"throughput-{setup['key']}", bool(args.quiesce), log))
                log(report(runs[-1]))
    finally:
        if done:
            gpm.release(done, log)
        (run_dir / "runs.json").write_text(json.dumps(runs, indent=1) + "\n")
    if args.record:
        record(runs)
        log(f"recorded in {LEDGER}")
        for run in runs:
            if standard_record(run):
                gpm.record(games_per_minute_run(run))
                log(f"the standard game's run is a games-per-minute record run: recorded in {gpm.LEDGER} too")
    print(json.dumps(runs, indent=1) if args.json else "\n".join(report(run) for run in runs))
    return 0


if __name__ == "__main__":
    sys.exit(main())
