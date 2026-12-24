#!/usr/bin/env python3
"""A few of the ledger's real games, for tests that draw the pages without it.

The pages about games against Civilization VI are filled from the `ledger`
branch, and the runner that tests a pull request has no such branch. There
every one of those charts was drawn from nothing: on 2026-12-23 a page with a
name taken out from under its lower charts, all of them blank, passed
`pages_draw_test.py`.

`sample_ledger.json.xz` holds the newest few games of each kind the ledger has
(level, victories on, table, rival mods) and the last few of each tournament,
their results and what the page scripts read of their summaries, and the
ledger's other files. `laid` makes of
them a repository those scripts take for this one.

    python3 beta/sample_ledger.py            # take the sample again

Take it again when a page reads something new of a summary: the games here
were played before it was written, and the chart of it draws nothing. No
figure of the sample is a claim; a test may say what is drawn, not what it says.
"""

from __future__ import annotations

import json
import lzma
import os
import pathlib
import re
import subprocess
import sys

import home_rankings
import research_page

BETA = pathlib.Path(__file__).resolve().parent
ROOT = BETA.parent
SAMPLE = BETA / "sample_ledger.json.xz"
LEDGER = "refs/remotes/origin/ledger"
#: The games taken of each kind: at Deity against Firaxis' own AI, the level
#: the pages open on, and at any other. Ten is what a chart draws a figure on.
EACH, FEWER = 12, 3
#: The ledger's hours of self-play taken.
HOURS = 12
#: The ledger's files beside its results, whole but for the hours.
FILES = ("hotseat_testing.jsonl", "people.jsonl", "benchmarks/self_play_hours.jsonl")


def _git(source: pathlib.Path, *args: str, **more) -> bytes:
    return subprocess.run(["git", "-C", str(source), *args], check=True, capture_output=True, **more).stdout


def read_names() -> set[str]:
    """The fields of a run's summary the scripts that fill the pages ask for.
    Left out is `forced`, a run's 700 genes: it is read for a gene dealt to
    twenty games and kept from twenty more, which no sample holds."""
    asked: set[str] = set()
    for script in [*BETA.glob("*_page.py"), BETA / "home_rankings.py"]:
        words = script.read_text(encoding="utf-8")
        asked.update(re.findall(r'\bsummary(?:\.get\(|\[)"(\w+)"', words), re.findall(r'"(\w+)" in summary\b', words))
    return asked - {"forced"}


def taken(source: pathlib.Path) -> dict:
    """The sample off `source`'s ledger: `files`, each file's lines, and
    `summaries`, under each run's tag."""
    rows = home_rankings.results(source) or []
    summaries = research_page.summaries(source, sorted({row["tag"] for row in rows if row.get("tag")}), lambda summary: summary)
    kinds: dict[tuple, list[str]] = {}
    for row in sorted(rows, key=lambda row: str(row.get("utc")), reverse=True):
        key, summary = home_rankings.game_key(row), summaries.get(row.get("tag"))
        if not key or not summary or row.get("outcome") == "unfinished":
            continue
        mods = summary.get("rival_mods") or []
        # A game against a mod is one of its mod's and table's, at any level.
        kind = (*map(str, mods),) or (row.get("difficulty"), row.get("players"))
        held = kinds.setdefault((research_page.rate_table(summary), *kind), [])
        full = EACH if not mods and row.get("difficulty") == "DIFFICULTY_DEITY" else FEWER
        if key not in held and len(held) < full:
            held.append(key)
    # And the last of every tournament's: those that are over were played long
    # before the newest of any kind.
    defined = json.loads((source / "data" / "tournaments.json").read_text(encoding="utf-8"))["tournaments"]
    for series in home_rankings.tournament_series(rows, defined, detail=True, switches=lambda tags: research_page.victories_of(source, tags)):
        kinds[("series", series["tournament"], series["start"])] = [key for key, _ in series["played"][-EACH:]]
    games = {key for held in kinds.values() for key in held}
    kept = [row for row in rows if home_rankings.game_key(row) in games]
    words = read_names()
    lines = lambda name: _git(source, "show", f"{LEDGER}:{name}").decode("utf-8").splitlines()
    return {
        "files": {
            "results.jsonl": [json.dumps(row, sort_keys=True) for row in kept],
            **{name: lines(name)[-HOURS if "hours" in name else 0:] for name in FILES},
        },
        "summaries": {
            row["tag"]: {name: value for name, value in summaries[row["tag"]].items() if name in words}
            for row in kept if row.get("tag") in summaries
        },
    }


def laid(stage: pathlib.Path) -> pathlib.Path:
    """A repository under `stage` with this tree's files and the sample for
    its ledger: what a script that fills a page takes for its source."""
    sample = json.loads(lzma.decompress(SAMPLE.read_bytes()))
    games, tree = stage / "ledger", stage / "tree"
    for name, lines in sample["files"].items():
        at = games / name
        at.parent.mkdir(parents=True, exist_ok=True)
        at.write_text("".join(line + "\n" for line in lines), encoding="utf-8")
    for tag, summary in sample["summaries"].items():
        at = games / "runs" / tag
        at.mkdir(parents=True)
        (at / "summary.json").write_text(json.dumps(summary), encoding="utf-8")
    tree.mkdir()
    for entry in ROOT.iterdir():
        if entry.name != ".git":
            (tree / entry.name).symlink_to(entry)
    _git(tree, "init", "-q")
    away = {**os.environ, "GIT_DIR": str(tree / ".git"), "GIT_WORK_TREE": str(games)}
    _git(games, "add", "-A", env=away)
    _git(games, "-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false", "commit", "-qm", "ledger", env=away)
    _git(tree, "update-ref", LEDGER, "HEAD")
    return tree


def taken_away(tree: pathlib.Path) -> None:
    """Leave a repository `laid` made without its ledger."""
    _git(tree, "update-ref", "-d", LEDGER)


def main() -> int:
    # A clone without every summary asks for each it lacks, one at a time.
    os.environ["GIT_NO_LAZY_FETCH"] = "1"
    sample = taken(ROOT)
    text = json.dumps(sample, ensure_ascii=False, separators=(",", ":"), sort_keys=True).encode("utf-8")
    SAMPLE.write_bytes(lzma.compress(text, preset=9 | lzma.PRESET_EXTREME))
    print(f"sample_ledger: {len(sample['summaries'])} runs, {len(text)} bytes, {SAMPLE.stat().st_size} packed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
