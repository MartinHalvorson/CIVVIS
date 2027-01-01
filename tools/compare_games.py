#!/usr/bin/env python3
"""Whether two builds of `gene_screen` play the same simulated games.

    cargo build --features developer-tools --profile ci --bin gene_screen   # before the change, then after it
    python3 tools/compare_games.py OLD NEW
    python3 tools/compare_games.py OLD NEW --games 200 --jobs 8 --reach "Slotted bastions"
    python3 tools/compare_games.py OLD NEW --journal-detail --reach "Settler marching to"

For a change to the engine or the AI that should not change play, such as a long
function split into steps. Both builds play the same games to the end, and what
they write is compared line for line: the report, each game's row and the
reasons every seat gives (`--journal`). Check the requested seed and every seat
before counting a game. Compare journals verbatim, including any text that
looks like a build name or a time.

The games are drawn at random, the same ones for the same `--seed`: two to six
players, small and large maps, short and long games, strong and weak rivals,
random genes and the live list. One game in ten is against the field the Deity
screens play (`deity_gene_screen.py --profile rhai-5-live-whole`): five rivals
that carry a mod's rules and keep the live game's habits, which no other game
seats. A mistake in a rare branch shows only in a game that gets there, so draw
wide rather than long.

Build OLD from the commit right before the change. Built from an older `main`,
it differs by whatever `main` changed since.

A change that adds a rule can be compared too. A game that draws its rules at
random draws them from a longer list in NEW, so it plays other rules and proves
nothing. When the two builds do not carry the same rules, every game instead
plays the rules the ledger ships (`--deployment-genome`), or the live list, and
what only counts or names the rules is left out of the comparison: a name the
other build lacks, its place in each seat's row, and how many rules there are.
The rule must still be off by default: one that is on changes play, and that
is a difference.

A game that never reaches the changed code says nothing about it. `--reach`
counts the games that write a text, a reason the changed code gives for example,
and it fails when none does. For unit steps and candidate scores that appear
only under a decision, add `--journal-detail` to keep and compare those lines.

Live turns are the other half: `compare_deciders.py`. The cost of a change is
`speed_ab.py`.

Exit status: 0 all requested games matched, 1 a game differs, 2 incomplete evidence.
"""

from __future__ import annotations

import argparse
import filecmp
import json
import random
import re
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from typing import NamedTuple

from compare_deciders import LIVE_GENES, around_the_difference
from deity_gene_screen import PROFILES

#: The field of the Deity screens, as their profile has it today: what the
#: rivals are, which mod's rules they carry as modifier bundles, and the live
#: habits they were calibrated to. Until 2026-12-26 no game here seated such a
#: rival, and a build whose engine ignored every bundle passed.
THE_DEITY_FIELD = PROFILES["rhai-5-live-whole"].gene_screen_args

#: A report and a game file record clocks and build names differently.
REPORT_FIELDS = tuple(re.compile(pattern, re.MULTILINE) for pattern in (
    r"^build: .*? · ",
    r"binary sha \w+",
    r"in \d+s \([\d.]+ games/s\)",
))
ROW_FIELDS = (
    re.compile(r'"(?:cpu_)?secs":[-\d.e]+'),
    re.compile(r'"(?:commit|commit_source|dirty|binary_sha256)":(?:"[^"]*"|\w+)'),
)

# Both counters measure work, which can change even when every order is
# identical. Keep the selected mode and compare the journals in full.
YIELD_WORK = re.compile(
    r"^(city yields on the planning views \([^()\n]+\): )"
    r"\d+ answered from what a view kept, \d+ derived$", re.MULTILINE)

#: What two builds that do not carry the same rules write differently in the
#: report of one game: how many rules there are, and what the list hashes to.
COUNTS_THE_RULES = tuple(re.compile(pattern) for pattern in (
    r"\d+ genes sha \w+",
    r"of \d+ genes",
))
#: A rule as `--list` prints it: its place, its name, its field, then its states.
A_LISTED_RULE = re.compile(r"^\s*\d+\s+([a-z0-9]+(?:-[a-z0-9]+)*)\s+\S+\s+universe:", re.MULTILINE)


def drawn_games(count: int, seed: int, fixed_rules: bool = False) -> list[list[str]]:
    """The options of `count` games, the same ones for the same `seed`.

    With `fixed_rules` they are the same games, each playing a list of rules
    that does not depend on how many rules the build carries.
    """
    draw = random.Random(seed)
    games = [one_game(draw) for _ in range(count)]
    return [with_fixed_rules(options) for options in games] if fixed_rules else games


def with_fixed_rules(options: list[str]) -> list[str]:
    """`options` without its random draw of rules: the ledger's list, or the live one."""
    kept = list(options)
    if "--p-on" in kept:
        at = kept.index("--p-on")
        del kept[at:at + 2]
    return [*kept, "--deployment-genome"]


def rules_of(binary: Path) -> frozenset[str]:
    """The rules a build carries, by name (`--list`); none when it cannot say."""
    with tempfile.TemporaryDirectory() as folder:
        done = subprocess.run([str(binary), "--list"], cwd=folder, capture_output=True, text=True)
    return frozenset(A_LISTED_RULE.findall(done.stdout) if done.returncode == 0 else ())


def rules_apart(old: frozenset[str], new: frozenset[str]) -> tuple[frozenset[str], frozenset[str]]:
    """The rules only the old build carries, and those only the new one does.

    Nothing when either build could not say what it carries: the games are then
    compared whole, as two builds of one list are.
    """
    if not old or not new:
        return frozenset(), frozenset()
    return old - new, new - old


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
    rivals = draw.choices(
        ({}, {"--rivals": "firaxis-faithful", "--difficulty": "deity", "--handicap": "rivals"},
         {"--rivals": "oldguard"}, {"--victory-mask": "rotate:2"}, None),
        weights=(35, 30, 15, 10, 10))[0]
    field = []
    if rivals is None:
        # The screens' five rivals and a sixth seat, on this game's map, for
        # this game's length and with this game's draw of rules.
        field = the_deity_field()
        options["--players"] = 6
    else:
        options |= rivals
    return ["--quiet", *(str(word) for option in options.items() for word in option), *field]


def the_deity_field() -> list[str]:
    """What the Deity screens' profile passes, without how long its games are."""
    words = list(THE_DEITY_FIELD)
    at = words.index("--turns")
    del words[at:at + 2]
    return words


class Played(NamedTuple):
    """What a build leaves of one game."""

    status: int
    #: The report, and each file it wrote, by name.
    written: dict[str, str]
    #: Why the run cannot count, even if the other build wrote the same thing.
    complaint: str


def missing_evidence(written: dict[str, str], options: list[str]) -> str:
    """Check the raw rows before removing build and timing fields.

    Each game has one row per seat, rivals included, and at least one
    seat played by the AI under test.
    """
    seed = int(options[options.index("--start-seed") + 1])
    players = int(options[options.index("--players") + 1])
    outputs = [name for name in written if name.endswith(".jsonl")]
    if len(outputs) != 1:
        return "expected one game file"
    name, = outputs
    journal = written.get(f"{name}.journal.{seed}.txt")
    if not journal or journal.isspace():
        return f"no journal for seed {seed}"

    def matches(row: dict, field: str, expected: int) -> bool:
        value = row.get(field)
        return type(value) is int and value == expected

    try:
        # Split at record boundaries only. A JSON string may contain U+2028.
        header, *rows = map(json.loads, written[name].removesuffix("\n").split("\n"))
    except ValueError:
        return f"invalid game file for seed {seed}"
    if (not isinstance(header, dict) or header.get("kind") != "header"
            or not matches(header, "start_seed", seed) or not matches(header, "players", players)):
        return f"expected a header for seed {seed} and {players} players"
    missing = set(range(players))
    for row in rows:
        if (not isinstance(row, dict) or row.get("kind") not in ("game", "rival")
                or not matches(row, "seed", seed) or not matches(row, "game", 0)):
            return f"invalid seat row for seed {seed}"
        seat = row.get("seat")
        if type(seat) is not int or seat not in missing:
            return f"invalid or duplicate seat for seed {seed}"
        missing.remove(seat)
    if missing or not any(row["kind"] == "game" for row in rows):
        return f"incomplete game for seed {seed}"
    return ""


def play(binary: Path, options: list[str], only_here: frozenset[str] | None = None) -> Played:
    """One game of `binary`.

    `only_here` is given when the two builds do not carry the same rules: the
    rules this one carries and the other lacks, which may be none.
    """
    with tempfile.TemporaryDirectory() as folder:
        done = subprocess.run([str(binary), *options], cwd=folder, capture_output=True, text=True)
        written = {path.name: path.read_bytes().decode("utf-8") for path in Path(folder).iterdir()}
    if done.returncode:
        complaint = done.stderr.strip()[-300:] or f"exit {done.returncode}"
    else:
        complaint = missing_evidence(written, options)

    # The large journals contain only decisions. Scrubbing the report's
    # clocks from them costs several passes and can mask a changed reason.
    for name, text in written.items():
        if name.endswith(".jsonl"):
            written[name] = lasting_rows(text, only_here)
    written["the report"] = lasting_report(done.stdout, only_here is not None)
    return Played(done.returncode, written, complaint)


def lasting_report(report: str, different_rules: bool) -> str:
    """Only the preamble carries clocks and build names.

    Compare the large results table verbatim. If an older build has no
    completion line, apply the report filters to the whole report as before.
    """
    head, boundary, results = report.partition("\nscreen complete · ")
    head = YIELD_WORK.sub(r"\1# answered from what a view kept, # derived", head)
    if different_rules:
        for pattern in COUNTS_THE_RULES:
            head = pattern.sub("#", head)
    for pattern in REPORT_FIELDS:
        head = pattern.sub("#", head)
    return head + boundary + results


def lasting_rows(text: str, only_here: frozenset[str] | None) -> str:
    """Drop run metadata and the places of any rules the other build lacks."""
    if only_here is not None:
        text = without_the_rules(text, only_here)
        text = re.sub(r'"genes_sha256":"[^"]*"', "#", text)
    for pattern in ROW_FIELDS:
        text = pattern.sub("#", text)
    return text


def without_the_rules(text: str, only_here: frozenset[str]) -> str:
    """The rows of a game without the rules named in `only_here`.

    A rows file opens with a header that lists every rule the build carries.
    The header loses those rules wherever it has one entry a rule (the list of
    names, a list of one number a rule) and wherever it names them. A row after
    it loses their places in a seat's rules, written as one `0` or `1` a rule,
    and nothing else: a row's other lists are the game's. Text that is not such
    a file is returned as it is.
    """
    lines = text.split("\n")
    try:
        header = json.loads(lines[0])
    except ValueError:
        return text
    names = header.get("genes") if isinstance(header, dict) else None
    if not isinstance(names, list):
        return text
    dropped = {at for at, name in enumerate(names) if name in only_here}
    if not dropped:
        return text

    def one_a_rule(value):
        return [entry for at, entry in enumerate(value) if at not in dropped]

    def in_the_header(value):
        if not isinstance(value, list):
            return value
        if len(value) == len(names) and not any(isinstance(entry, (list, dict)) for entry in value):
            value = one_a_rule(value)
        return [in_the_header(entry) for entry in value
                if not (isinstance(entry, str) and entry in only_here)]

    def in_a_row(value):
        if isinstance(value, str) and len(value) == len(names) and not value.strip("01"):
            return "".join(one_a_rule(value))
        return value

    rows = []
    for at, line in enumerate(lines):
        try:
            row = json.loads(line)
        except ValueError:
            rows.append(line)
            continue
        if isinstance(row, dict):
            row = {key: (in_the_header if at == 0 else in_a_row)(value) for key, value in row.items()}
        rows.append(json.dumps(row, separators=(",", ":"), ensure_ascii=False))
    return "\n".join(rows)


def first_difference(old: Played, new: Played) -> str:
    """Where the two games part, or how one of them failed."""
    if old.status != new.status:
        return f"    exit {old.status} {old.complaint!r}\n    exit {new.status} {new.complaint!r}"
    for name in sorted(old.written.keys() | new.written.keys()):
        before, after = old.written.get(name), new.written.get(name)
        if before != after:
            return f"  in {name}\n{around_the_difference(before or '', after or '')}"
    return ""


class Comparison(NamedTuple):
    """Keep the verdict while other games finish, without retaining the journals."""

    difference: str
    complaint: str = ""
    lines: int = 0
    hits: tuple[str, ...] = ()


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("old", type=Path, help="gene_screen built before the change")
    parser.add_argument("new", type=Path, help="gene_screen built after it")
    parser.add_argument("--games", type=int, default=60, help="how many games (default: %(default)s)")
    parser.add_argument("--seed", type=int, default=1, help="which games (default: %(default)s)")
    parser.add_argument("--reach", action="append", default=[], metavar="TEXT",
                        help="a text some game must write, repeatable")
    parser.add_argument("--journal-detail", action="store_true",
                        help="also compare unit steps and candidate scores under each decision")
    parser.add_argument("--jobs", type=int, default=4)
    args = parser.parse_args(argv)
    old_build, new_build = args.old.resolve(), args.new.resolve()
    if filecmp.cmp(old_build, new_build, shallow=False):
        print("the two builds are the same file, byte for byte: nothing to compare")
        return 2

    only_old, only_new = rules_apart(rules_of(old_build), rules_of(new_build))
    if only_old or only_new:
        for where, names in (("OLD", only_old), ("NEW", only_new)):
            if names:
                print(f"only {where} carries: {', '.join(sorted(names))}")
        print("the builds do not carry the same rules, so no game draws its rules at random: "
              "each plays the ledger's list or the live one, and what names or counts "
              "the rules above is not compared")

    apart = bool(only_old or only_new)
    probes = tuple(dict.fromkeys(args.reach))

    def both(options: list[str]) -> Comparison:
        old = play(old_build, options, only_old if apart else None)
        new = play(new_build, options, only_new if apart else None)
        difference = first_difference(old, new)
        if difference:
            difference = f"DIFFERENT {' '.join(options)}\n{difference}"
        complaint = old.complaint or new.complaint
        if complaint:
            return Comparison(difference, complaint.splitlines()[-1])
        texts = old.written.values()
        hits = tuple(text for text in probes if any(text in written for written in texts))
        return Comparison(difference, lines=sum(text.count("\n") for text in texts), hits=hits)

    different = finished = lines = 0
    refused = set()
    reached = dict.fromkeys(probes, 0)
    games = drawn_games(args.games, args.seed, fixed_rules=apart)
    if args.journal_detail:
        for options in games:
            options.append("--journal-detail")
    with ThreadPoolExecutor(args.jobs) as pool:
        for result in pool.map(both, games):
            if result.difference:
                different += 1
                print(result.difference)
            lines += result.lines
            if result.complaint:
                refused.add(result.complaint)
                continue
            finished += 1
            for text in result.hits:
                reached[text] += 1
    print(f"{finished} of {args.games} games played, {lines:,} lines: {different} differ")
    for complaint in sorted(refused):
        print(f"  not played: {complaint}")
    for text, count in reached.items():
        print(f"  {text}: in {count} games" + ("" if count else ", so its code is not proved"))
    if different:
        return 1
    return 0 if finished == args.games > 0 and all(reached.values()) else 2


if __name__ == "__main__":
    sys.exit(main())
