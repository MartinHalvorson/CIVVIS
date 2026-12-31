#!/usr/bin/env python3
"""Which victory should a seat of ours open on, and does the rule still say so?

`adaptive_early_victory.rs` chooses a victory from the lobby: the players, the
difficulty, the rivals, our own bonus and the victories that are open. Each choice
was right when it was measured, and several went out of date within days, once by
a factor of four (docs/VICTORY_GENES.md). This plays a lobby again: our seat as it
chooses for itself, and dealt each open victory but conquest, all on the same maps.

  python3 tools/opening_audit.py play 4p,deity,firaxis,no-diplomatic \\
      10p,prince,rhai --games 150 --seed 900000000 --out ~/openings
  python3 tools/opening_audit.py read ~/openings

A lobby is `<players>p,<difficulty>,<firaxis|rhai>`, then `no-<victory>` for each
one that is closed and `bonus-<1..6>` for a cheat level of our own seat. `--hosted`
plays on GitHub's runners at this checkout's commit, which must be pushed.

`--dealt religious` plays one question on more maps: the seat's own choice against it.

`read` marks a victory that beats the seat's own choice at |z| >= 3. Play the same
lobby from another seed, into another folder, before the rule is changed: the best
of several arms is flattered by luck.
"""

from __future__ import annotations

import argparse
import collections
import json
import math
import os
from pathlib import Path
import shlex
import subprocess
import sys
from typing import Any, NamedTuple, Sequence

HERE = Path(__file__).resolve().parent
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))

import deity_gene_screen as screen  # noqa: E402
import hosted_games  # noqa: E402

DIFFICULTIES = ("settler", "chieftain", "warlord", "prince", "king", "emperor", "immortal", "deity")
VICTORIES = ("science", "culture", "religious", "diplomatic", "domination", "score")
# What `gene_screen --target-mix` calls the victory a seat is dealt, by the victory.
LANES = {"religious": "religion", "science": "science", "culture": "culture", "diplomatic": "diplomacy"}
FREE = "free"
# The profile whose rivals are fitted to live games of six.
RIVALS = {"firaxis": "deity-no-diplo", "rhai": "rhai-5-live-whole"}
# Civilization VI's own map for so many civilizations: width, height, city-states.
TABLES = {2: (44, 26, 3), 4: (60, 38, 6), 6: (74, 46, 9), 8: (84, 54, 12), 10: (96, 60, 15), 12: (106, 66, 18)}
STANDS_OUT = 3.0


class Lobby(NamedTuple):
    """The settings of a game that the opening may depend on."""

    players: int
    difficulty: str
    rivals: str
    closed: tuple[str, ...] = ()
    bonus: int = 0

    @classmethod
    def parse(cls, text: str) -> Lobby:
        parts = [part.strip() for part in text.split(",")]
        try:
            seats, difficulty, rivals = parts[:3]
            players = int(seats.removesuffix("p"))
        except ValueError:
            raise SystemExit(f"{text!r}: a lobby starts <players>p,<difficulty>,<firaxis|rhai>") from None
        if players not in TABLES or difficulty not in DIFFICULTIES or rivals not in RIVALS:
            raise SystemExit(f"{text!r}: players {sorted(TABLES)}, difficulty {DIFFICULTIES}, rivals {sorted(RIVALS)}")
        closed, bonus = set(), 0
        for part in parts[3:]:
            kind, _, value = part.partition("-")
            if kind == "no" and value in VICTORIES:
                closed.add(value)
            elif kind == "bonus" and value in "123456" and len(value) == 1:
                bonus = int(value)
            else:
                raise SystemExit(f"{text!r}: {part!r} is neither no-<{'|'.join(VICTORIES)}> nor bonus-<1..6>")
        return cls(players, difficulty, rivals, tuple(sorted(closed)), bonus)

    def __str__(self) -> str:
        extras = [f"no-{victory}" for victory in self.closed] + ([f"bonus-{self.bonus}"] if self.bonus else [])
        return ",".join([f"{self.players}p", self.difficulty, self.rivals, *extras])

    def arms(self, dealt: Sequence[str] = tuple(LANES)) -> list[str]:
        """The seat's own choice, then every victory of `dealt` that is open."""
        return [FREE, *(victory for victory in dealt if victory not in self.closed)]


def run_args(lobby: Lobby, arm: str, games: int, seed: int, out: Path) -> list[str]:
    """One arm's `gene_screen` arguments. Writes the genome a live seat plays there."""
    width, height, city_states = TABLES[lobby.players]
    args = screen.profile_cli_args(
        screen.PROFILES[RIVALS[lobby.rivals]],
        difficulty=lobby.difficulty,
        target_mix=LANES.get(arm, "civvis"),
    )
    victories = [victory for victory in VICTORIES if victory not in lobby.closed]
    for flag, value in (
        ("--rival-chairs", lobby.players - 1),
        ("--players", lobby.players),
        ("--width", width),
        ("--height", height),
        ("--city-states", city_states),
        ("--victories", ",".join(victories)),
        ("--games", games),
        ("--start-seed", seed),
        ("--out", out),
        *([("--seat-cheat-level", lobby.bonus)] if lobby.bonus else []),
    ):
        if flag in args:
            args[args.index(flag) + 1] = str(value)
        else:
            args += [flag, str(value)]
    genome = out.with_suffix(".genome")
    tags, _ = screen.baseline_genome("live" if arm == FREE else f"live-{arm}")
    genome.write_text("\n".join(tags) + "\n", encoding="utf-8")
    return [*args, "--deployment-genome", "--live-genome", str(genome)]


def rows_of(path: Path) -> dict[int, dict[str, Any]]:
    """Our seat's finished games in a file of rows, by map."""
    rows = map(json.loads, path.read_text(encoding="utf-8").splitlines())
    return {row["seed"]: row for row in rows if row.get("kind") == "game"}


class Verdict(NamedTuple):
    """One victory against the seat's own choice, on the maps both played."""

    arm: str
    maps: int
    wins: int
    gained: int
    lost: int
    won_by: str

    @property
    def z(self) -> float:
        return (self.gained - self.lost) / math.sqrt(max(1, self.gained + self.lost))

    @property
    def mark(self) -> str:
        if abs(self.z) < STANDS_OUT:
            return ""
        return "**better: is the rule out of date?**" if self.z > 0 else "worse"


def compare(arms: dict[str, dict[int, dict[str, Any]]]) -> list[Verdict]:
    """Every arm against the free seat, on the maps that all of them finished."""
    maps = sorted(set.intersection(*(set(rows) for rows in arms.values())))
    free = arms[FREE]
    verdicts = []
    for arm, rows in arms.items():
        won = [seed for seed in maps if rows[seed]["win"]]
        kinds = collections.Counter(str(rows[seed]["victory"]) for seed in won)
        verdicts.append(Verdict(
            arm, len(maps), len(won),
            sum(not free[seed]["win"] for seed in won),
            sum(bool(free[seed]["win"]) and not rows[seed]["win"] for seed in maps),
            ", ".join(f"{kind} {count}" for kind, count in kinds.most_common()),
        ))
    return verdicts


def report(out: Path) -> str:
    """What the rows in `out` say, a table for each lobby."""
    lobbies: dict[str, dict[str, dict[int, dict[str, Any]]]] = collections.defaultdict(dict)
    for path in sorted(out.glob("*--*.jsonl")):
        lobby, arm = path.stem.split("--")
        lobbies[lobby][arm] = rows_of(path)
    text = []
    for lobby, arms in sorted(lobbies.items()):
        if FREE not in arms:
            text.append(f"### {lobby}\n\nThe seat's own choice was not played.\n")
            continue
        verdicts = compare(arms)
        text += [f"### {lobby} ({verdicts[0].maps} maps)\n",
                 "| Our seat plays | Won | Gained / lost | z | Won by | |",
                 "|---|---:|---:|---:|---|---|"]
        for verdict in sorted(verdicts, key=lambda each: (each.arm != FREE, -each.wins)):
            if verdict.arm == FREE:
                text.append(f"| its own choice | {verdict.wins} | | | {verdict.won_by} | |")
            else:
                text.append(f"| {verdict.arm} | {verdict.wins} | {verdict.gained} / {verdict.lost} "
                            f"| {verdict.z:+.1f} | {verdict.won_by} | {verdict.mark} |")
        text.append("")
    return "\n".join(text)


def play(args: argparse.Namespace) -> None:
    lobbies = [Lobby.parse(text) for text in args.lobby]
    out = args.out.expanduser().resolve()
    out.mkdir(parents=True, exist_ok=True)
    runs = [run_args(lobby, arm, args.games, args.seed, out / f"{lobby}--{arm}.jsonl")
            for lobby in lobbies for arm in lobby.arms(args.dealt)]
    if args.dry_run:
        print("\n".join(shlex.join(run) for run in runs))
        return
    if args.hosted:
        hosted_games.play_all(runs)
    else:
        binary = screen.discover_gene_screen_binary(args.binary)
        for run in runs:
            subprocess.run([str(binary), *run, "--jobs", str(args.jobs), "--quiet"], check=True,
                           preexec_fn=lambda: os.nice(args.nice))
    print(report(out))


def main(argv: Sequence[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=(__doc__ or "").splitlines()[0])
    sub = parser.add_subparsers(dest="command", required=True)
    player = sub.add_parser("play", help="play each open victory and the seat's own choice")
    player.add_argument("lobby", nargs="+")
    player.add_argument("--dealt", nargs="+", choices=tuple(LANES), default=tuple(LANES), metavar="VICTORY",
                        help="deal the seat only these (default: every open one but conquest)")
    player.add_argument("--games", type=int, default=150, help="maps for each victory (default 150)")
    player.add_argument("--seed", type=int, required=True, help="the first map; take maps nobody has used")
    player.add_argument("--out", type=Path, required=True)
    player.add_argument("--binary", type=Path, help="a built gene_screen (default: the newest)")
    player.add_argument("--jobs", type=int, default=4)
    player.add_argument("--nice", type=int, default=10)
    player.add_argument("--hosted", action="store_true", help="play on GitHub's runners")
    player.add_argument("--dry-run", action="store_true", help="print the runs and play nothing")
    reader = sub.add_parser("read", help="compare the rows of a finished `play`")
    reader.add_argument("out", type=Path)
    args = parser.parse_args(argv)
    if args.command == "play":
        play(args)
    else:
        print(report(args.out.expanduser()))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
