#!/usr/bin/env python3
"""One strategy Elo rating run over every fit the site shows (docs/ELO.md).

    elo_run.py plan    [--share N]                  print what a run would play
    elo_run.py play    [--share N] [--jobs J]       build the rater and play the tables
    elo_run.py play    --hosted [--share N]         play them on GitHub's runners instead
    elo_run.py publish [--keep K]                   refit every scope, append its history point

A full run is 720 tables in each six-player setup and, since a table there seats
three times as many, 2,160 in each duel setup, plus 240 in every setup at each of
Emperor, Immortal and Deity. For the stock game and the same one with the Diplomatic victory off, 1,920 pool tables, 360 at each rung,
twice that at Immortal and four times at Deity. The setups the site's Elo table shows
(`WITH_BONUSES`) also play 240 tables, or 720 of a duel, for each of five steps of an AI's
bonuses, from what Prince pays its own to Deity's, which rate the strategies that have them. `--share 4`, the default, plays
a quarter of it. Every count is a total under the run's label (`--label`, by
default today's date and the revision), so a run that was stopped is resumed
by the same command, and a larger share under one label plays the difference.

`--hosted` builds the rater here for its list of tables and leaves the games to
`tools/hosted_games.py`, at this checkout's commit, which has to be on GitHub.
The tables go in batches of what one runner plays in its time, so that a run
stands beside the strategy tests and never waits for several free runners. Each
batch is in the logs when it is back: the same command goes on after a stop.

`--bonuses` plays only the tables that rate the strategies with bonuses. They have a window of
runs to themselves, so a run of them alone is no fault.

`publish --keep K` fits on the newest K runs. Set K so the window holds about a
full run: one full run, or four quarters.
"""

from __future__ import annotations

import argparse
import datetime
import json
import pathlib
import re
import shlex
import subprocess
import sys
import tempfile

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import hosted_games  # noqa: E402
import strategy_elo_history as history  # noqa: E402
from game_elo import form  # noqa: E402

ROOT = pathlib.Path(__file__).resolve().parent.parent
RATER = "target/release/strategy_elo"
SETUP_SEATS, POOL_TABLES, RUNG_TABLES = 4320, 1920, 360
#: The rungs a setup's fit rates, and a full run's tables at each. The Prince
#: reference wins nothing at a six-player table (2026-12-22), so without them a
#: setup's fit has no rival either side of our agents. The rungs below Emperor
#: would win nothing there either.
SETUP_RUNGS, SETUP_RUNG_TABLES = "emperor,immortal,deity", 240
#: The setups the site's Elo table has a column for (`elo_page.self_fit`), where the
#: strategies are rated with an AI's bonuses too, and what a full run plays there to rate each
#: step: 240 six-player tables, or 720 duels (`strategies::dealt_with_bonuses`).
WITH_BONUSES = ["continents6", "continents6_no_diplo", "continents6_no_diplo_religion", "pangaea2_no_religion"]
BONUS_SEATS = 1440
#: The stock game, then the same one with the Diplomatic victory off.
STOCK = [[], ["--no-diplo"]]


def scopes() -> list[list[str]]:
    """The arguments that name each fit: the stock pair, then the setups."""
    return STOCK + [["--setup", name.replace("_", "-")] for name in history.SETUPS]


def setup_tables(name: str, seats: int = SETUP_SEATS) -> int:
    """Tables that seat as many players in a duel setup as in a six-player one.

    360 duel tables put two agents 115 Elo apart with margins of 150 (2026-12-22),
    and the leader there is the rival `--agents strongest` seats.
    """
    return seats // int(re.match(r"[a-z]+(\d+)", name).group(1))


def bonus_plays(label: str, share: int, jobs: int) -> list[list[str]]:
    """The part of a run that rates the strategies with an AI's bonuses."""
    return [["--setup", name.replace("_", "-"), "--run", label, "--jobs", str(jobs),
             "--add-bonus-games", str(setup_tables(name, BONUS_SEATS) // share)] for name in WITH_BONUSES]


def plays(label: str, share: int, jobs: int) -> list[list[str]]:
    """The rater's arguments for one run, a setup to a line, the long four-player pair last."""
    run = ["--run", label, "--jobs", str(jobs)]
    out = [scope + run + ["--add-games", str(setup_tables(scope[1]) // share),
                          "--rungs", SETUP_RUNGS, "--add-rung-games", str(SETUP_RUNG_TABLES // share)]
           for scope in scopes() if scope not in STOCK]
    out += bonus_plays(label, share, jobs)
    for scope in STOCK:
        rung = RUNG_TABLES // share
        out.append(scope + run + ["--add-games", str(POOL_TABLES // share), "--add-rung-games", str(rung)])
        for name, times in (("immortal", 2), ("deity", 4)):
            out.append(scope + run + ["--rungs", name, "--add-rung-games", str(times * rung)])
    return out


def fits(keep: int) -> list[list[str]]:
    return [scope + ["--fit-only", "--keep-runs", str(keep)] for scope in scopes()]


def label(root: pathlib.Path) -> str:
    revision = subprocess.run(["git", "-C", str(root), "rev-parse", "--short=7", "HEAD"],
                              capture_output=True, text=True, check=True).stdout.strip()
    return f"{datetime.date.today().isoformat()}-{revision}"


def log_of(args: list[str]) -> pathlib.Path:
    """The game log of the fit that a table's arguments name, as the rater has it."""
    setup = hosted_games.value_of(args, "--setup")
    scope = f"_{setup.replace('-', '_')}" if setup else "_no_diplo" if "--no-diplo" in args else ""
    return ROOT / "data" / f"strategy_elo{scope}_games.jsonl"


def batches(stretches: list[list[str]], seconds: float) -> list[list[list[str]]]:
    """The stretches in their order, cut into batches of at most `seconds` of play."""
    room = most = max(1, int(seconds / hosted_games.PROGRAMS["strategy_elo"].seconds_a_game))
    out: list[list[list[str]]] = [[]]
    for args in stretches:
        games, first = hosted_games.games_of(args), int(hosted_games.value_of(args, "--start-seed") or 0)
        done = 0
        while done < games:
            if not room:
                out.append([])
                room = most
            part, take = list(args), min(room, games - done)
            part[part.index("--games") + 1] = str(take)
            part[part.index("--start-seed") + 1] = str(first + done)
            out[-1].append(part)
            done, room = done + take, room - take
    return [batch for batch in out if batch]


def add_to_log(log: pathlib.Path, rows: str) -> int:
    """Append the tables that `log` does not hold yet."""
    name = lambda line: tuple(json.loads(line)[key] for key in ("kind", "rung", "index"))  # noqa: E731
    have = {name(line) for line in log.read_text(encoding="utf-8").splitlines()} if log.exists() else set()
    new = [line for line in rows.splitlines() if name(line) not in have]
    with log.open("a", encoding="utf-8") as file:
        file.writelines(line + "\n" for line in new)
    return len(new)


def play_hosted(steps: list[list[str]]) -> None:
    """Play what the steps still lack on GitHub's runners, a batch at a time."""
    # Named now: the logs change with the first batch, and the tool plays no
    # checkout with changes.
    commit = subprocess.run(["git", "-C", str(ROOT), "rev-parse", "HEAD"],
                            capture_output=True, text=True, check=True).stdout.strip()
    stretches = []
    for step in steps:
        listed = subprocess.run([str(ROOT / RATER), *step, "--list"], cwd=ROOT,
                                capture_output=True, text=True, check=True).stdout
        stretches += [shlex.split(line) for line in listed.splitlines()]
    # Nothing is logged between the lists, so a rung that a later step wants
    # more tables of is listed twice from the same seed: the longer one is both.
    longest: dict[tuple, list[str]] = {}
    for args in sorted(stretches, key=hosted_games.games_of):
        longest[tuple(args[:args.index("--games")])] = args
    stretches = [args for args in stretches if longest[tuple(args[:args.index("--games")])] is args]
    todo = batches(stretches, hosted_games.MOST_SECONDS_A_RUNNER)
    for number, batch in enumerate(todo, 1):
        print(f"== batch {number}/{len(todo)}", datetime.datetime.now().strftime("%H:%M:%S"),
              sum(map(hosted_games.games_of, batch)), "tables", flush=True)
        with tempfile.TemporaryDirectory(prefix="elo-run-") as folder:
            runs = [[*args, "--out", f"{folder}/{at}.jsonl"] for at, args in enumerate(batch)]
            hosted_games.play_all(runs, commit, program="strategy_elo")
            for args, run in zip(batch, runs):
                add_to_log(log_of(args), pathlib.Path(run[-1]).read_text(encoding="utf-8"))


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("command", choices=["plan", "play", "publish"])
    parser.add_argument("--share", type=int, default=4, choices=[1, 2, 4, 8], help="play one part in N of a full run")
    parser.add_argument("--keep", type=int, default=4, help="the newest runs a fit is made on")
    parser.add_argument("--jobs", type=int, default=4)
    parser.add_argument("--hosted", action="store_true", help="play on GitHub's runners")
    parser.add_argument("--label", help="the run's label; the same one resumes it")
    parser.add_argument("--bonuses", action="store_true",
                        help="only the tables that rate the strategies with an AI's bonuses")
    args = parser.parse_args(argv)
    if args.command == "publish":
        steps = fits(args.keep)
    else:
        steps = (bonus_plays if args.bonuses else plays)(args.label or label(ROOT), args.share, args.jobs)
    if args.command == "plan":
        for step in steps:
            print(RATER, *step)
        return 0
    if args.command == "play":
        subprocess.run(["cargo", "build", "--release", "--locked", "--features", "developer-tools",
                        "--bin", "strategy_elo", "--jobs", str(args.jobs)], cwd=ROOT, check=True)
        if args.hosted:
            play_hosted(steps)
            return 0
    for step in steps:
        print("==", datetime.datetime.now().strftime("%H:%M:%S"), *step, flush=True)
        subprocess.run([str(ROOT / RATER), *step], cwd=ROOT, check=True)
    if args.command == "publish":
        history.main(["", "append"])
        form.main([])
        return history.main(["", "check"])
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
