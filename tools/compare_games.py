#!/usr/bin/env python3
"""Whether two builds of `gene_screen` play the same simulated games.

    cargo build --features developer-tools --profile ci --bin gene_screen   # before the change, then after it
    python3 tools/compare_games.py OLD NEW
    python3 tools/compare_games.py OLD NEW --games 200 --jobs 8 --reach "Slotted bastions"

For a change to the engine or the AI that should not change play, such as a long
function split into steps. Both builds play the same games to the end, and what
they write is compared line for line: the report, each game's row and the
reasons every seat gives (`--journal`).

The games are drawn at random, the same ones for the same `--seed`: two to six
players, small and large maps, short and long games, strong and weak rivals,
random genes and the live list. A mistake in a rare branch shows only in a game
that gets there, so draw wide rather than long.

Build OLD from the commit right before the change. Built from an older `main`,
it differs by whatever `main` changed since.

A game that never reaches the changed code says nothing about it. `--reach`
counts the games that write a text, a reason the changed code gives for example,
and it fails when none does.

Live turns are the other half: `compare_deciders.py`. The cost of a change is
`speed_ab.py`.

Exit status: 0 the same, 1 a game differs, 2 nothing was proved.
"""

from __future__ import annotations

import argparse
import random
import re
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from typing import NamedTuple

from compare_deciders import LIVE_GENES, around_the_difference

#: What differs between two runs of one build, or two builds of one program:
#: the clocks, the build's own name, and how often a cache answered.
PASSING = tuple(re.compile(pattern, re.MULTILINE) for pattern in (
    r'"(?:cpu_)?secs":[-\d.e]+',
    r'"(?:commit|commit_source|dirty|binary_sha256)":(?:"[^"]*"|\w+)',
    r"^build: .*? · ",
    r"binary sha \w+",
    r"in \d+s \([\d.]+ games/s\)",
    r"\d+ answered from what a view kept",
))


def drawn_games(count: int, seed: int) -> list[list[str]]:
    """The options of `count` games, the same ones for the same `seed`."""
    draw = random.Random(seed)
    return [one_game(draw) for _ in range(count)]


def one_game(draw: random.Random) -> list[str]:
    seed = str(draw.randrange(10**7))
    options = {
        "--start-seed": seed,
        "--journal": seed,
        "--games": 1,
        "--jobs": 1,
        "--turns": draw.choice((60, 100, 150, 220)),
        "--players": draw.choice((2, 3, 4, 6)),
        "--city-states": draw.choice((0, 3, 6)),
        "--width": draw.choice((44, 60)),
        "--height": draw.choice((26, 38)),
    }
    if draw.random() < 0.25:
        options["--map"] = draw.choice(("pangaea", "continents", "archipelago"))
    if draw.random() < 0.3:
        options["--p-on"] = draw.choice((0.25, 0.75))
    if draw.random() < 0.45:
        options["--live-genome"] = LIVE_GENES
    options |= draw.choices(
        ({}, {"--rivals": "firaxis-faithful", "--difficulty": "deity", "--handicap": "rivals"},
         {"--rivals": "oldguard"}, {"--victory-mask": "rotate:2"}),
        weights=(40, 35, 15, 10))[0]
    return ["--quiet", *(str(word) for option in options.items() for word in option)]


class Played(NamedTuple):
    """What a build leaves of one game."""

    status: int
    #: The report, and each file it wrote, by name.
    written: dict[str, str]
    complaint: str


def play(binary: Path, options: list[str]) -> Played:
    with tempfile.TemporaryDirectory() as folder:
        done = subprocess.run([str(binary), *options], cwd=folder, capture_output=True, text=True)
        written = {path.name: path.read_text(encoding="utf-8") for path in sorted(Path(folder).iterdir())}
    written["the report"] = done.stdout
    return Played(done.returncode, {name: lasting(text) for name, text in written.items()},
                  done.stderr.strip()[-300:])


def lasting(text: str) -> str:
    """`text` without what differs between two runs of one build."""
    for pattern in PASSING:
        text = pattern.sub("#", text)
    return text


def first_difference(old: Played, new: Played) -> str:
    """Where the two games part, or how one of them failed."""
    if old.status != new.status:
        return f"    exit {old.status} {old.complaint!r}\n    exit {new.status} {new.complaint!r}"
    for name in sorted(old.written.keys() | new.written.keys()):
        before, after = old.written.get(name, ""), new.written.get(name, "")
        if before != after:
            return f"  in {name}\n{around_the_difference(before, after)}"
    return ""


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("old", type=Path, help="gene_screen built before the change")
    parser.add_argument("new", type=Path, help="gene_screen built after it")
    parser.add_argument("--games", type=int, default=60, help="how many games (default: %(default)s)")
    parser.add_argument("--seed", type=int, default=1, help="which games (default: %(default)s)")
    parser.add_argument("--reach", action="append", default=[], metavar="TEXT",
                        help="a text some game must write, repeatable")
    parser.add_argument("--jobs", type=int, default=4)
    args = parser.parse_args(argv)
    old_build, new_build = args.old.resolve(), args.new.resolve()
    if old_build.read_bytes() == new_build.read_bytes():
        print("the two builds are the same file, byte for byte: nothing to compare")
        return 2

    def both(options: list[str]) -> tuple[list[str], Played, Played]:
        return options, play(old_build, options), play(new_build, options)

    different = finished = lines = 0
    refused = set()
    reached = dict.fromkeys(args.reach, 0)
    with ThreadPoolExecutor(args.jobs) as pool:
        for options, old, new in pool.map(both, drawn_games(args.games, args.seed)):
            if (old.status, old.written) != (new.status, new.written):
                different += 1
                print(f"DIFFERENT {' '.join(options)}\n{first_difference(old, new)}")
            if old.status != 0:
                refused.add(old.complaint.splitlines()[-1] if old.complaint else f"exit {old.status}")
                continue
            finished += 1
            lines += sum(text.count("\n") for text in old.written.values())
            for text in reached:
                reached[text] += any(text in written for written in old.written.values())
    print(f"{finished} of {args.games} games played, {lines:,} lines: {different} differ")
    for complaint in sorted(refused):
        print(f"  not played: {complaint}")
    for text, count in reached.items():
        print(f"  {text}: in {count} games" + ("" if count else ", so its code is not proved"))
    if different:
        return 1
    return 0 if finished and all(reached.values()) else 2


if __name__ == "__main__":
    sys.exit(main())
