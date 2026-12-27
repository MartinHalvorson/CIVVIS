#!/usr/bin/env python3
"""Whole games in which the engine works every kept answer out again.

    python3 tools/self_checks.py                     # tonight's games
    python3 tools/self_checks.py --seed 954000000 --games 64 --only PUBLIC_RATE
    python3 tools/self_checks.py --bin target/ci/gene_screen --jobs 8

The engine keeps what is costly to work out: a city's yields, what a unit can
reach, what a seat remembers. Each such store has a switch, `CIVVIS_<NAME>_AUDIT`,
under which every answer read from it is worked out again and a game stops at the
first that differs. This plays Deity games, the shape the screens play
(`deity_gene_screen.py --profile rhai-5-live-whole`), with every switch in `src/` on.

The switches had been run by hand only, on the change that added them. On
2026-12-27 one of the twenty failed on `main`: six things a city's yields depend
on could change without the kept ones being dropped, and seats planned on them
(#11140). They were rare, one reading in ten thousand, and 24 games missed two of
the six. So this plays other games every night (`census.yml`) and holds up no
pull request: all the checks together about double what a game costs.

A game that stops is named with the command that plays it again.

Exit status: 0 every game ended, 1 one stopped, 2 nothing was checked.
"""

from __future__ import annotations

import argparse
import datetime
import os
import re
import shlex
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from typing import Mapping, NamedTuple, Sequence

from compare_deciders import LIVE_GENES
from compare_games import THE_DEITY_FIELD

ROOT = Path(__file__).resolve().parent.parent
A_SWITCH = re.compile(r'"CIVVIS_([A-Z0-9_]+)_AUDIT"')
A_STOP = re.compile(r"panicked at ([^\n]*?):?\n(.*?)(?:\nnote: |\Z)", re.DOTALL)
#: A game takes under a minute with every check on. One still going after this is stuck.
LONGEST = 1200


class Ended(NamedTuple):
    game: int
    #: Where the game stopped and what it said; empty for one that ended.
    stopped: str


def switches(source: Path = ROOT / "src") -> list[str]:
    """Every self-check the engine has, by the name its switch reads."""
    return sorted({name for path in source.rglob("*.rs")
                   for name in A_SWITCH.findall(path.read_text(encoding="utf-8"))})


def tonight(day: datetime.date) -> int:
    """The first seed of a day's games: other maps every night, the same ones for a day."""
    return int(day.strftime("%Y%m%d")) * 1000


def command(binary: Path, seed: int, games: int, game: int, out: Path) -> list[str]:
    """What plays game `game` of the batch, alone."""
    return [str(binary), *THE_DEITY_FIELD, "--live-genome", str(LIVE_GENES), "--start-seed", str(seed),
            "--games", str(games), "--replay-game", str(game), "--jobs", "1", "--out", str(out)]


def with_checks(env: Mapping[str, str], names: Sequence[str]) -> dict[str, str]:
    """`env` with these self-checks on and no other."""
    kept = {key: value for key, value in env.items() if not A_SWITCH.fullmatch(f'"{key}"')}
    return kept | {f"CIVVIS_{name}_AUDIT": "1" for name in names}


def play(binary: Path, seed: int, games: int, game: int, names: Sequence[str]) -> Ended:
    with tempfile.TemporaryDirectory() as folder:
        out = Path(folder) / "rows.jsonl"
        try:
            done = subprocess.run(command(binary, seed, games, game, out), env=with_checks(os.environ, names),
                                  cwd=ROOT, capture_output=True, text=True, timeout=LONGEST)
        except subprocess.TimeoutExpired:
            return Ended(game, f"still playing after {LONGEST} s")
        rows = out.read_text(encoding="utf-8") if out.exists() else ""
    if done.returncode == 0 and '"kind":"game"' in rows:
        return Ended(game, "")
    stop = A_STOP.search(done.stderr)
    said = f"{stop[1]}\n{stop[2].strip()}" if stop else done.stderr.strip()[-600:]
    return Ended(game, said or f"exit {done.returncode}, and no game was written")


def again(seed: int, games: int, game: int, names: Sequence[str]) -> str:
    """The command that plays one game again as it was played here."""
    options = ["python3", "tools/self_checks.py", "--seed", str(seed), "--games", str(games), "--game", str(game)]
    return shlex.join([*options, *(["--only", *names] if set(names) != set(switches()) else [])])


def main(argv: Sequence[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=(__doc__ or "").splitlines()[0])
    parser.add_argument("--bin", type=Path, default=ROOT / "target/ci/gene_screen",
                        help="a gene_screen built with `--profile ci --features developer-tools` (default: %(default)s)")
    parser.add_argument("--seed", type=int, help="the first map (default: today's)")
    parser.add_argument("--games", type=int, default=40, help="how many games (default: %(default)s)")
    parser.add_argument("--game", type=int, help="only this one of them, counted from 0")
    parser.add_argument("--jobs", type=int, default=4)
    parser.add_argument("--only", nargs="+", metavar="NAME", help="only these self-checks (default: every one)")
    args = parser.parse_args(argv)

    known = switches()
    names = args.only or known
    if unknown := sorted(set(names) - set(known)):
        print(f"no such self-check: {', '.join(unknown)}; there are {', '.join(known)}", file=sys.stderr)
        return 2
    if not args.bin.is_file():
        print(f"{args.bin} is not built: cargo build --profile ci --locked --features developer-tools "
              "--bin gene_screen", file=sys.stderr)
        return 2
    seed = tonight(datetime.date.today()) if args.seed is None else args.seed
    wanted = range(args.games) if args.game is None else [args.game]
    if not wanted or not names:
        print("nothing to check", file=sys.stderr)
        return 2

    print(f"{len(wanted)} games from map {seed} with {len(names)} self-checks: {', '.join(names)}", flush=True)
    stopped = 0
    with ThreadPoolExecutor(args.jobs) as pool:
        for ended in pool.map(lambda game: play(args.bin.resolve(), seed, args.games, game, names), wanted):
            if ended.stopped:
                stopped += 1
                print(f"game {ended.game} stopped at {ended.stopped}\n"
                      f"  again: {again(seed, args.games, ended.game, names)}", flush=True)
    print(f"{len(wanted) - stopped} of {len(wanted)} games ended")
    return 1 if stopped else 0


if __name__ == "__main__":
    raise SystemExit(main())
