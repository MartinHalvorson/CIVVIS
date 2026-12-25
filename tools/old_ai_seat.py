#!/usr/bin/env python3
"""Whether the AI of today beats the AI of some days ago, everything else equal.

    python3 tools/old_ai_seat.py make --old COMMIT --tree DIR      # and once more with --old equal to --new
    python3 tools/old_ai_seat.py play --tree DIR --goal diplomatic --games 400 --start-seed N --out rows
    python3 tools/old_ai_seat.py read rows/old.jsonl rows/new.jsonl

Every gene has a test of its own. This asks the other question: do all merges
together win more games? Two whole commits cannot answer it. `src/ai` plays the
simulated rivals as well, and the rules, the maps and the rivals' bonuses change
between them. So `make` puts the old `src/ai` beside the new one, as `ai_old`,
in a worktree that is never merged, and the old AI plays the measured seat only.
Both arms then have one engine, one set of rivals and the same maps.

The old AI plays the live genes of its own day (`deploy/`), the new one those of
its day.

`make` ends with `cargo check`. What the engine renamed since is an error there:
repair it in `src/ai_old` by hand, commit, and push the branch. Three days of
2026-12 took 42 repairs. A repair may take a rule away from the old AI but must
never give it one.

Prove the seat first: with `--old` equal to `--new`, `read` must say that every
game came out the same. It did, 240 seats of 240, on 2026-12-25.

The first answer, that day: with the goal Diplomatic, three days of merges won
39.5% where the old AI won 32.3% (400 Deity games, z +2.6). With the goals mixed
they won nothing, so test the goal you mean to play.
"""

from __future__ import annotations

import argparse
import json
import math
import re
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from typing import Any, Callable

import deity_gene_screen
import hosted_games
import lane_force

REPO = Path(__file__).resolve().parent.parent
LANES = ("science", "culture", "religious", "diplomatic", "domination", "score")
#: The live seat's Deity table: five rivals like RHAI version 5, whole games.
PROFILE = "rhai-5-live-whole"
GENOMES = "src/old_ai_genomes.txt"

#: Plays the measured seat. `give` runs once a seat and game, `take_turn` each turn.
SEAT = '''//! Experiment only (`tools/old_ai_seat.py`): an older AI in the measured seat.
use crate::ai_old::{AdvancedAi, Ai};
use crate::game::Game;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

thread_local! {
    static SEATS: RefCell<BTreeMap<usize, AdvancedAi>> = const { RefCell::new(BTreeMap::new()) };
}

pub fn clear() {
    SEATS.with(|seats| seats.borrow_mut().clear());
}

/// Seats the old AI with the live genes its own day had for this goal.
pub fn give(pid: usize, goal: &str) {
    let tags: BTreeSet<&str> = include_str!("old_ai_genomes.txt")
        .lines()
        .find_map(|line| line.strip_prefix(goal)?.strip_prefix(':'))
        .unwrap_or_else(|| panic!("no old genome for the goal {goal}"))
        .split_whitespace()
        .collect();
    let mut ai = AdvancedAi::new();
    ai.enable_engine_repairs_universe();
    for gene in crate::ai_old::screenable_genes() {
        match (tags.contains(gene.tag), gene.universe_on()) {
            (true, false) => (gene.enable)(&mut ai),
            (false, true) => (gene.disable)(&mut ai),
            _ => {}
        }
    }
    ai.retarget(goal.parse().expect("a victory"));
    ai.enable_tournament_ballots();
    SEATS.with(|seats| seats.borrow_mut().insert(pid, ai));
}

/// Plays the turn when an old AI has this seat, and says whether it did.
pub fn take_turn(game: &mut Game, pid: usize) -> bool {
    let Some(mut ai) = SEATS.with(|seats| seats.borrow_mut().remove(&pid)) else {
        return false;
    };
    ai.take_turn(game, pid);
    SEATS.with(|seats| seats.borrow_mut().insert(pid, ai));
    true
}
'''

#: Where the seat is hooked in: the file, a place found once in it, and what
#: goes before (`<`) or after (`>`) that place.
HOOKS = (
    ("src/lib.rs", "\npub mod ai;\n", ">",
     "#[allow(warnings)]\npub mod ai_old;\npub mod old_ai_seat;\n"),
    ("src/ai/advanced.rs",
     "    fn take_turn(&mut self, g: &mut Game, pid: usize) {\n", ">",
     "        if crate::old_ai_seat::take_turn(g, pid) {\n            return;\n        }\n"),
    ("src/bin/gene_screen/one_game.rs",
     "    for &pid in &seating.majors {\n        ais[pid].enable_tournament_ballots();\n", "<",
     "    civvis::old_ai_seat::clear();\n"
     "    for (index, &pid) in seating.majors.iter().enumerate() {\n"
     "        if table.pinned_lane(index).is_none() && table.rival_chair(index).is_none() {\n"
     "            civvis::old_ai_seat::give(pid, table.target(index).as_str());\n"
     "        }\n"
     "    }\n"),
)

#: What makes `src/ai` a module of another name.
RENAMES = (
    (r"\bcrate::ai::", "crate::ai_old::"),
    (r"\bcrate::ai;", "crate::ai_old as ai;"),
    (r"\buse crate::ai\b", "use crate::ai_old"),
    (r"\bpub\(in crate::ai\)", "pub(in crate::ai_old)"),
    (r"\bcrate::\{ai::", "crate::{ai_old::"),
    (r"docs/gene_ledger\.json", "docs/gene_ledger_old.json"),
)


def git(*args: str, tree: Path = REPO) -> str:
    done = subprocess.run(["git", *args], cwd=tree, capture_output=True, text=True)
    if done.returncode:
        raise SystemExit(f"git {args[0]}: {done.stderr.strip() or done.stdout.strip()}")
    return done.stdout.strip()


def renamed(source: str) -> str:
    for pattern, name in RENAMES:
        source = re.sub(pattern, name, source)
    return source


def hooked(path: str, source: str) -> str:
    """`source` with the hooks of `path`. A place that is gone or there twice stops it."""
    for file, place, side, text in HOOKS:
        if file != path:
            continue
        if source.count(place) != 1:
            raise SystemExit(f"{file} has {source.count(place)} of the place the old AI is hooked in at; "
                             f"repair HOOKS in tools/old_ai_seat.py:\n{place}")
        source = source.replace(place, place + text if side == ">" else text + place)
    return source


def files_of(commit: str, into: Path, *paths: str) -> None:
    packed = subprocess.run(["git", "archive", commit, *paths], cwd=REPO, capture_output=True)
    if packed.returncode:
        raise SystemExit(f"git archive {commit}: {packed.stderr.decode().strip()}")
    subprocess.run(["tar", "-x", "-C", str(into)], input=packed.stdout, check=True)


def live_genes(root: Path, goal: str) -> list[str]:
    """What a live seat with this goal played at the commit unpacked in `root`."""
    defaults = deity_gene_screen.load_baseline_genome(root / "docs/gene_ledger.json")
    return lane_force.live_genome(defaults, goal, root / "deploy")


def make(old: str, new: str, tree: Path) -> int:
    old, new = (git("rev-parse", "--verify", f"{commit}^{{commit}}") for commit in (old, new))
    if tree.exists():
        raise SystemExit(f"{tree} exists: name a folder that does not")
    git("worktree", "add", "--quiet", "--detach", str(tree), new)
    with tempfile.TemporaryDirectory() as scratch:
        was = Path(scratch)
        files_of(old, was, "src/ai", "src/ai.rs", "docs/gene_ledger.json", "deploy")
        for source in [was / "src/ai.rs", *sorted((was / "src/ai").rglob("*"))]:
            if source.is_file():
                target = tree / "src" / ("ai_old" + str(source.relative_to(was / "src"))[len("ai"):])
                target.parent.mkdir(parents=True, exist_ok=True)
                rust = source.suffix == ".rs"
                target.write_bytes(renamed(source.read_text("utf-8")).encode() if rust else source.read_bytes())
        (tree / "docs/gene_ledger_old.json").write_bytes((was / "docs/gene_ledger.json").read_bytes())
        (tree / GENOMES).write_text("".join(f"{goal}: {' '.join(live_genes(was, goal))}\n" for goal in LANES), "utf-8")
    (tree / "src/old_ai_seat.rs").write_text(SEAT, "utf-8")
    for path in dict.fromkeys(hook[0] for hook in HOOKS):
        (tree / path).write_text(hooked(path, (tree / path).read_text("utf-8")), "utf-8")
    print(f"{tree}: the AI of {old[:9]} beside {new[:9]}")
    return check(tree)


def check(tree: Path) -> int:
    done = subprocess.run(["cargo", "check", "--locked", "--features", "developer-tools", "--bin", "gene_screen",
                           "--message-format", "short"], cwd=tree, capture_output=True, text=True)
    errors = [line for line in done.stderr.splitlines() if ": error" in line]
    print("\n".join(errors) or done.stderr.strip().splitlines()[-1])
    if done.returncode:
        print(f"{len(errors)} errors: repair them in {tree}/src/ai_old, then `check --tree {tree}`")
    else:
        print("it compiles: commit it, push it as a task branch, then `play`. Delete the branch and the worktree after.")
    return done.returncode


def plan(goal: str, games: int, start_seed: int, out: Path, genome: Path) -> list[str]:
    profile = deity_gene_screen.PROFILES[PROFILE]
    return deity_gene_screen.profile_cli_args(profile, target_mix=goal, extra_args=[
        "--deployment-genome", "--live-genome", str(genome),
        "--games", str(games), "--start-seed", str(start_seed), "--out", str(out)])


def play(tree: Path, goal: str, games: int, start_seed: int, out: Path) -> int:
    """The old arm is the worktree's own commit, the new arm the one it was made from."""
    if git("status", "--porcelain", tree=tree):
        raise SystemExit(f"{tree} has changes that are not committed")
    here = git("rev-parse", "HEAD", tree=tree)
    new = git("log", "-1", "--format=%P", "--diff-filter=A", "--", "src/old_ai_seat.rs", tree=tree).split()
    if len(new) != 1:
        raise SystemExit(f"{tree} is not a worktree that `make` made")
    out.mkdir(parents=True, exist_ok=True)
    genome = out / "live-genome.txt"
    with tempfile.TemporaryDirectory() as scratch:
        files_of(new[0], Path(scratch), "docs/gene_ledger.json", "deploy")
        genome.write_text(",".join(live_genes(Path(scratch), goal)) + "\n", "utf-8")
    with ThreadPoolExecutor(2) as both:
        list(both.map(lambda arm: hosted_games.play_all(
            [plan(goal, games, start_seed, out / f"{arm[0]}.jsonl", genome)], commit=arm[1]),
            (("old", here), ("new", new[0]))))
    return read(out / "old.jsonl", out / "new.jsonl")


def games_in(path: Path) -> dict[int, dict[str, Any]]:
    """The measured seat's row of each game, by its map."""
    rows = (json.loads(line) for line in path.read_text("utf-8").splitlines() if line.strip())
    return {row["seed"]: row for row in rows if row.get("kind") == "game"}


#: What `read` prints: a number of a game's row, or None when the game has none.
READINGS: tuple[tuple[str, Callable[[dict[str, Any]], Any]], ...] = (
    ("games won, %", lambda row: 100 * row["win"]),
    ("alive at the end, %", lambda row: 100 * row["alive"]),
    ("a rival won by Science, %", lambda row: 100 * (not row["win"] and row["victory"] == "science")),
    ("turn of our wins", lambda row: row["turn"] if row["win"] else None),
    ("cities at the end", lambda row: row.get("cities")),
    ("cities lost", lambda row: row.get("cities_lost")),
    ("units lost", lambda row: row.get("units_lost")),
    ("technologies at turn 150", lambda row: row.get("techs_150")),
)


def compared(old: dict[int, dict], new: dict[int, dict]) -> list[tuple[str, int, float, float, float]]:
    """Each reading over the maps where both arms have it: maps, old, new, z of the paired difference."""
    rows = []
    for name, of in READINGS:
        pairs = [(of(old[seed]), of(new[seed])) for seed in sorted(old.keys() & new.keys())]
        pairs = [(a, b) for a, b in pairs if a is not None and b is not None]
        if len(pairs) < 2:
            continue
        count = len(pairs)
        a, b = (math.fsum(values) / count for values in zip(*pairs))
        spread = math.fsum((y - x - (b - a)) ** 2 for x, y in pairs) / (count - 1)
        rows.append((name, count, a, b, (b - a) / math.sqrt(spread / count) if spread else 0.0))
    return rows


def the_same(old: dict[int, dict], new: dict[int, dict]) -> int:
    """How many games came out alike in everything `read` prints, and in score and kills."""
    marks = [of for _, of in READINGS] + [lambda row: row.get("score_share"), lambda row: row.get("units_killed")]
    return sum(all(of(old[seed]) == of(new[seed]) for of in marks) for seed in old.keys() & new.keys())


def read(old_rows: Path, new_rows: Path) -> int:
    old, new = games_in(old_rows), games_in(new_rows)
    maps = len(old.keys() & new.keys())
    if not maps:
        raise SystemExit("the two files share no map")
    print(f"{maps} maps, {the_same(old, new)} came out the same")
    print(f"{'':28}{'maps':>6}{'old':>9}{'new':>9}{'z':>7}")
    for name, count, a, b, z in compared(old, new):
        print(f"{name:28}{count:6}{a:9.2f}{b:9.2f}{z:+7.1f}")
    print("A z beyond 2.5 either way is hard to call chance. The turn of our wins counts maps both arms won.")
    return 0


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="do", required=True)
    one = sub.add_parser("make", help="a worktree with the old AI beside the new one")
    one.add_argument("--old", required=True)
    one.add_argument("--new", default="origin/main")
    one.add_argument("--tree", type=Path, required=True)
    one = sub.add_parser("check", help="compile it again after a repair")
    one.add_argument("--tree", type=Path, required=True)
    one = sub.add_parser("play", help="play both arms on GitHub's runners, about half an hour for 400 games")
    one.add_argument("--tree", type=Path, required=True)
    one.add_argument("--goal", choices=LANES, default="diplomatic")
    one.add_argument("--games", type=int, default=400)
    one.add_argument("--start-seed", type=int, required=True, help="maps nobody tuned on")
    one.add_argument("--out", type=Path, required=True)
    one = sub.add_parser("read", help="compare the two arms map by map")
    one.add_argument("old", type=Path)
    one.add_argument("new", type=Path)
    args = parser.parse_args(argv)
    if args.do == "make":
        return make(args.old, args.new, args.tree.resolve())
    if args.do == "check":
        return check(args.tree.resolve())
    if args.do == "play":
        return play(args.tree.resolve(), args.goal, args.games, args.start_seed, args.out.resolve())
    return read(args.old, args.new)


if __name__ == "__main__":
    sys.exit(main())
