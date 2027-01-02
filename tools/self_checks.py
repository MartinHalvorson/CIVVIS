#!/usr/bin/env python3
"""Whole games in which the engine works every kept answer out again.

    python3 tools/self_checks.py                     # tonight's games
    python3 tools/self_checks.py --seed 954000000 --games 64 --only PUBLIC_RATE
    python3 tools/self_checks.py --bin target/ci/gene_screen --jobs 8
    python3 tools/self_checks.py --shapes 200        # games of every kind instead
    python3 tools/self_checks.py --rules 200         # those kinds, and no rule is broken
    gh workflow run self-checks-again-manual-only.yml -f again='--rules 1 --seed 954520939'  # on GitHub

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

Deity games are one kind of game: six civilizations, one speed, the game's own rules.
`--shapes` plays `civvis simulate` instead, each game on a map, at a speed, from an era
and by rules drawn from its seed. The first 260 such games stopped nine times, at two
kept answers forty Deity games had read without a fault (2026-12-27).

`--rules` gives those kinds of game to the rule checker (`src/bin/audit.rs`), which looks
over the board after every turn, tries what the players are offered, and plays on from a
saved and loaded copy. Nothing had run it but people: on 2026-12-27 it found seven broken
rules in 108 games, and sixteen of the first sixty had offered a Wonder nobody could build.

A game that stops is named with the command that plays it again.

Exit status: 0 every game ended, 1 one stopped, 2 nothing was checked.
"""

from __future__ import annotations

import argparse
import datetime
import functools
import itertools
import json
import os
import random
import re
import shlex
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from typing import Mapping, NamedTuple, Sequence

from compare_deciders import LIVE_GENES
from compare_games import THE_DEITY_FIELD

ROOT = Path(__file__).resolve().parent.parent
A_SWITCH = re.compile(r'"CIVVIS_([A-Z0-9_]+)_AUDIT"')
#: The line `civvis simulate` ends with. Nobody has won by the last turn of a game without score.
A_RESULT = re.compile(r"^(Winner|Draw): ", re.MULTILINE)
#: How a simulated game says that it stopped without a result.
NO_RESULT = re.compile(r"^(?:No winner: .*|simultaneous: .*, ABORTED)$", re.MULTILINE)
#: What three of the checks do at a difference: they say so and play on, so the game ends
#: like any other. Until 2026-12-30 nothing here read it, and the nights of `ENVELOPE`,
#: `DANGER_FIELD` and `PURCHASE` could not go red.
A_REPORT = re.compile(r"^(?:STALE turn=|danger-field: STALE |PURCHASE AUDIT: ).*$", re.MULTILINE)
#: Checks that work out one kept answer in this many again, in a game and in a crowded one. At
#: ten seats 20261230093 took 6 minutes with none of the checks, 29 with every envelope flooded
#: again at every read, and 13 with every ray cast again. The other 18 added two minutes or less
#: each. A stale answer is read over and over until something near it changes.
#: `RAY_CACHE` is never at every read: the quickest way to a seat's sight, from kept words, is
#: taken only on a read that is not checked, and what it leaves is compared at the next that is.
SPARSE = {"ENVELOPE": (1, 16), "RAY_CACHE": (3, 16)}
#: More players than the first, or more players and city-states together than the second, is a
#: crowd. City-states were not counted until 20270101006: five players and nine of them, nobody
#: won, and with every envelope flooded again it was at turn 283 of 330 after 33 minutes alone.
MOST_SEATS = 6
MOST_WITH_CITY_STATES = 12
A_STOP = re.compile(r"panicked at ([^\n]*?):?\n(.*?)(?:\nnote: |\Z)", re.DOTALL)
#: Seconds per game for the six-seat field, also the minimum for smaller games. It was 1200
#: until 20261230093, ten seats at war to the last turn, was stopped at its 2000 while it
#: still played, and the same map took the rule checker 1029.
BASE_TIMEOUT = 1800
#: What `civvis simulate` offers and `shape` never draws: the maps that are battles or a
#: duel and no whole game, and the leaders of today, whose names are in no checkout.
#: The rule checker's names for the options `shape` draws; it has none for the others.
CHECKER_OPTIONS = {"--seed": "--start-seed", "--leader-pool": "--leaders"} | {option: option for option in [
    "--players", "--city-states", "--map", "--speed", "--difficulty", "--start-era", "--ruleset", "--world-age",
    "--start-position", "--shape", "--game-modes", "--victories", "--poles", "--cheat-levels",
    "--civs"]}
A_BROKEN_RULE = re.compile(r"^VIOLATION x\d+ +(.*)$", re.MULTILINE)
#: What plays each kind of game, and what a batch of it is called.
PLAYERS = {"games": ("gene_screen", "games"), "shapes": ("civvis", "games of every kind"),
           "rules": ("audit", "games of every kind for the rule checker")}
NOT_DRAWN = {"battlefield", "tactics_planet", "tactics_ocean", "trafalgar", "duel_pangaea", "today"}


class Ended(NamedTuple):
    game: int
    #: Where the game stopped and what it said; empty for one that ended.
    stopped: str
    #: How long it played, of the seconds it was given.
    seconds: float = 0.0
    limit: int = BASE_TIMEOUT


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


@functools.cache
def offered(option: str, usage: Path = ROOT / "src/main.rs") -> list[str]:
    """What `civvis` says `option` takes and `shape` can draw, from the usage text it prints."""
    found = re.search(rf"\[{option} ([a-z0-9_|,]+)", usage.read_text(encoding="utf-8"))
    if not found:
        raise ValueError(f"{usage} names no choices for {option}")
    return [choice for choice in re.split(r"[|,]", found[1]) if choice not in NOT_DRAWN]


@functools.cache
def league_leaders(roster: Path = ROOT / "crates/civvis-rules/src/premier/expanded.json") -> list[str]:
    """The leaders only the league has, who sit down at `cpl_practice` and only when named."""
    return [row["host"] for row in json.loads(roster.read_text(encoding="utf-8"))]


def shape(seed: int) -> list[str]:
    """The kind of game `seed` is, as options of `civvis simulate`."""
    draw = random.Random(seed)
    players = draw.choice([2, 3, 4, 5, 6, 8, 10, 12])
    options = ["--seed", str(seed), "--players", str(players), "--city-states", str(draw.choice([0, 3, 6, 9, 12])),
               "--map", draw.choice(offered("--map")),
               # Mostly the speed people play online, and the one that is soonest over.
               "--speed", draw.choice(["online"] * 5 + ["quick", "quick", "standard"]),
               "--difficulty", draw.choice(offered("--difficulty"))]
    for option, chance in [("--start-era", 0.6), ("--ruleset", 0.4), ("--future-era", 0.4), ("--world-age", 0.4),
                           ("--start-position", 0.4), ("--disasters", 0.4), ("--barbarians", 0.3), ("--shape", 0.3),
                           ("--leader-pool", 0.4)]:
        if draw.random() < chance:
            options += [option, draw.choice(offered(option))]
    for option, chance in [("--game-modes", 0.6), ("--victories", 0.35)]:
        if draw.random() < chance:
            some = offered(option)
            options += [option, ",".join(sorted(draw.sample(some, draw.randint(1, len(some)))))]
    if players >= 4 and draw.random() < 0.2:
        options += ["--teams", ",".join(str(seat % 2) for seat in range(players))]
    for option, chance in [("--poles", 0.25), ("--turn-structure", 0.2)]:
        if draw.random() < chance:
            options += [option, draw.choice(offered(option))]
    if draw.random() < 0.2:  # every seat's own place on the scale of cheating, or none
        options += ["--cheat-levels", ",".join(draw.choice("-0123456") for _ in range(players))]
    chosen = dict(zip(options[::2], options[1::2]))
    if (chosen.get("--ruleset"), chosen.get("--leader-pool", "civ6")) == ("cpl_practice", "civ6") \
            and chosen["--map"] != "true_start_earth":  # they have no place on it
        named = league_leaders()
        options += ["--civs", ",".join(draw.sample(named, draw.randint(1, min(players, len(named)))))]
    return options


def checker(seed: int) -> list[str]:
    """`shape(seed)` as options of the rule checker, which draws no start era itself."""
    drawn = shape(seed)
    return [word for option, value in zip(drawn[::2], drawn[1::2])
            if option in CHECKER_OPTIONS and value != "random"
            for word in (CHECKER_OPTIONS[option], value)]


def wanted_games(seed: int, games: int, league: int) -> list[int]:
    """The first `games` of the night, then only those with a league leader until `league` games had one."""
    seated = (game for game in itertools.count() if "--civs" in shape(seed + game))
    return [*range(games), *(game for game in itertools.islice(seated, league) if game >= games)]


def crowded(options: Sequence[str]) -> bool:
    """Whether the game these options are for is too large for every check at every read."""
    flags = dict(zip(options, options[1:]))
    players = int(flags.get("--players", MOST_SEATS))
    return players > MOST_SEATS or players + int(flags.get("--city-states", 0)) > MOST_WITH_CITY_STATES


def with_checks(env: Mapping[str, str], names: Sequence[str], crowd: bool = False) -> dict[str, str]:
    """`env` with these self-checks on and no other."""
    kept = {key: value for key, value in env.items() if not A_SWITCH.fullmatch(f'"{key}"')}
    return kept | {f"CIVVIS_{name}_AUDIT": str(SPARSE.get(name, (1, 1))[crowd])
                   for name in names}


def simulation_timeout(options: Sequence[str]) -> int:
    """`BASE_TIMEOUT` is six seats' for 250 turns; more of either get more, up to an hour.

    A city-state counts as half a seat."""
    # Of the 12-player games at Quick speed 954700019 took 9 minutes with a runner to
    # itself and over 20 beside three others, and 954590038 took 15 alone.
    flags = dict(zip(options[::2], options[1::2]))
    turns = json.loads((ROOT / "data/speeds.json").read_text(encoding="utf-8"))[flags["--speed"]]["turns"]
    halves = 2 * int(flags["--players"]) + int(flags.get("--city-states", 0))
    return max(BASE_TIMEOUT, min(3600, BASE_TIMEOUT * halves * turns // (2 * 6 * 250)))


def play(binary: Path, seed: int, games: int, game: int, names: Sequence[str], kind: str = "games") -> Ended:
    with tempfile.TemporaryDirectory() as folder:
        out = Path(folder) / "rows.jsonl"
        plays = {"games": lambda: command(binary, seed, games, game, out),
                 "shapes": lambda: [str(binary), "simulate", *shape(seed + game), "--jobs", "1"],
                 "rules": lambda: [str(binary), "--games", "1", *checker(seed + game)]}[kind]()
        timeout = simulation_timeout(plays[2:]) if kind == "shapes" else BASE_TIMEOUT
        began = time.monotonic()
        try:
            done = subprocess.run(plays, env=with_checks(os.environ, names, crowded(plays)),
                                  cwd=ROOT, capture_output=True, text=True, timeout=timeout)
        except subprocess.TimeoutExpired:
            return Ended(game, f"still playing after {timeout} s", timeout, timeout)
        seconds = time.monotonic() - began
        rows = out.read_text(encoding="utf-8") if out.exists() else ""
    ended = {"games": '"kind":"game"' in rows, "shapes": A_RESULT.search(done.stdout),
             "rules": "\nno rule violations\n" in done.stdout}[kind]
    if reports := A_REPORT.findall(done.stderr):
        return Ended(game, "\n".join(["a kept answer that was no longer right", *reports[:6]]), seconds, timeout)
    if done.returncode == 0 and ended:
        return Ended(game, "", seconds, timeout)
    if broken := A_BROKEN_RULE.findall(done.stdout):
        return Ended(game, "\n".join(["a broken rule", *broken]), seconds, timeout)
    stop = A_STOP.search(done.stderr)
    said = f"{stop[1]}\n{stop[2].strip()}" if stop else done.stderr.strip()[-600:]
    nothing = [f"exit {done.returncode}, and no game was written", *NO_RESULT.findall(done.stdout)]
    return Ended(game, said or "\n".join(nothing), seconds, timeout)


def again(seed: int, games: int, game: int, names: Sequence[str], kind: str = "games") -> str:
    """The command that plays one game again as it was played here."""
    options = ["python3", "tools/self_checks.py"]
    # A shape is its seed's alone; a Deity game is a place in its batch.
    options += ([f"--{kind}", "1", "--seed", str(seed + game)] if kind != "games" else
                ["--seed", str(seed), "--games", str(games), "--game", str(game)])
    return shlex.join([*options, *(["--only", *names] if set(names) != set(switches()) else [])])


def main(argv: Sequence[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=(__doc__ or "").splitlines()[0])
    parser.add_argument("--bin", type=Path,
                        help="what plays them, built with `--profile ci`: target/ci/gene_screen (`--features "
                             "developer-tools`), target/ci/civvis with --shapes, target/ci/audit with --rules")
    parser.add_argument("--seed", type=int, help="the first map (default: today's)")
    which = parser.add_mutually_exclusive_group()
    which.add_argument("--games", type=int, default=40, help="how many Deity games (default: %(default)s)")
    which.add_argument("--shapes", type=int, metavar="GAMES", help="this many games of every kind instead")
    which.add_argument("--rules", type=int, metavar="GAMES", help="this many of those for the rule checker")
    parser.add_argument("--league", type=int, metavar="GAMES", default=0,
                        help="with --shapes or --rules: go on until this many had one of the league's own leaders")
    parser.add_argument("--game", type=int, help="only this one of them, counted from 0")
    parser.add_argument("--jobs", type=int, default=4)
    parser.add_argument("--only", nargs="+", metavar="NAME", help="only these self-checks (default: every one)")
    args = parser.parse_args(argv)

    known = switches()
    names = args.only or known
    if unknown := sorted(set(names) - set(known)):
        print(f"no such self-check: {', '.join(unknown)}; there are {', '.join(known)}", file=sys.stderr)
        return 2
    kind = "shapes" if args.shapes is not None else "rules" if args.rules is not None else "games"
    player, called = PLAYERS[kind]
    binary = (args.bin or ROOT / "target/ci" / player).resolve()
    if not binary.is_file():
        print(f"{binary} is not built: cargo build --profile ci --locked --features developer-tools "
              f"--bin {player}", file=sys.stderr)
        return 2
    seed = tonight(datetime.date.today()) if args.seed is None else args.seed
    games = getattr(args, kind)
    wanted = wanted_games(seed, games, args.league if kind != "games" else 0) if args.game is None else [args.game]
    if not wanted or not names:
        print("nothing to check", file=sys.stderr)
        return 2

    print(f"{len(wanted)} {called} from map {seed} "
          f"with {len(names)} self-checks: {', '.join(names)}", flush=True)
    stopped = 0
    longest = Ended(wanted[0], "")
    with ThreadPoolExecutor(args.jobs) as pool:
        for ended in pool.map(lambda game: play(binary, seed, games, game, names, kind), wanted):
            longest = max(longest, ended, key=lambda one: one.seconds / one.limit)
            if ended.stopped:
                stopped += 1
                print(f"game {ended.game} stopped at {ended.stopped}", flush=True)
                if kind != "games":
                    told = checker if kind == "rules" else shape
                    print(f"  played: {'audit' if kind == 'rules' else 'civvis simulate'} "
                          f"{shlex.join(told(seed + ended.game))}")
                print(f"  again: {again(seed, games, ended.game, names, kind)}", flush=True)
    # Two games ran out of time on 2026-12-28 and ended the next time. A game
    # that comes near its limit is seen here before it is a red night.
    print(f"nearest to its time limit: game {longest.game}, {longest.seconds:.0f} of {longest.limit} s")
    print(f"{len(wanted) - stopped} of {len(wanted)} games ended")
    return 1 if stopped else 0


if __name__ == "__main__":
    raise SystemExit(main())
