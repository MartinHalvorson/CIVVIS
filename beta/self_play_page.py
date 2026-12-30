#!/usr/bin/env python3
"""The Tournaments page's self-play record: every self-play tournament, and
the default genome each one was played on.

    self_play_page.py <source_tree>              print the record as JSON
    self_play_page.py <source_tree> <page.html>  write it into the page

The Tournaments page (`beta/tournaments.html`) has two kinds of tournament.
The ones `beta/tournaments_page.py` counts are a CIVVIS AI agent inside
Civilization VI against the game's own AI. The ones here are CIVVIS against
itself in the simulator (operator 2026-12-10: "we should add our self-play
tourneys to the website. add to a section in auto-tourneys for self-play, as
opposed to the Firaxis play. go through our history of auto-tourneys and the
changes to the genome made over time and add to that section of the
website"). The page carries one empty slot for them,
`<script type="application/json" id="self-play-data">null</script>`, and
`beta/publish.sh` fills it with what this prints.

A self-play tournament is one report under `docs/gene_screens/`: a batch of
simulator games whose seats each carry a genome (a set of genes, one switch
on one rule of the AI), analysed for what each gene is worth in wins
(`docs/GENE_SCREEN.md`). The reports are found, never listed: every
`*.json` there whose `kind` is `gene_screen_analysis`. Nothing else is read
but `docs/gene_ledger.json`, for the genome that ships today and the rule
that decides it, and `data/evolved/best.json`, the last genome the league
bred, for one milestone's line. So the record needs no ledger branch and no
machine's batch directory, and a tree without the reports has no record.

What a tournament carries, all of it off its own report:

- **date**: the day in its file name, the day it was reported. A file
  with no day in its name has none and is listed last.
- **started** and **hours**: when a continuous batch began and how long it
  played (`continuous_batch_timing`); an older report has neither.
- **design**: `paired` while games were played in pairs, the second the
  mirror genome on the same map (`profile.design` `foldover` or `prior`,
  or none at all, 2026-08-19 to 2026-08-23), and `random` since every seat
  draws a genome of its own (`independent`).
- **scope**: `screen` when it draws `SCREEN_AT_LEAST` genes or more, the
  whole pool, and `probe` when it draws only the few genes it names. No
  report stands near the line: the smallest screen draws 64 genes and the
  largest probe 9.
- **games** and **seats**: `games` as the report counts them, or its seats
  over its players for a report from before games were counted.
- **level**: the rung its seats play at. A report that records none played
  the simulator's own default, Prince (`docs/GENE_SCREEN.md`, "every source
  in `docs/gene_ledger.json` records `prince` or nothing").
- **endings**: the share of its games each victory ended, of the games that
  allowed every victory. That is all of them until 2026-12-12 and a third of
  a batch since, which deals its games three sets of victories in turn: over
  all three, Diplomatic won 30% of a batch it won 89% of where it was allowed.
- **lanes**: each dealt lane's seats, win share and the victories its wins
  came by (`endings.by_target`),
  `civvis` being the unassigned seat that picks its own; and `lane_masks`,
  the same within each victory mask (`endings.by_mask_target`). A report
  from before 2026-12-11 carries neither. The record's `lanes` is the newest
  tournament that does, the page's "Who wins, by the lane a seat was dealt".
- **genome**: the default genome it was played on, for a standard screen.

The default genome is read from the draw itself. Since 2026-08-23 a report's
profile carries `prior`, the chance each gene of `genes` had of being on at
a seat. A gene the deployment ships on is drawn on three times in four, any
other once in four (once in two for a few days before 2026-08-24), and a
gene with several versions shares its chance among them, the version that
ships getting the largest part. So a gene, or a family of versions, whose
chances add to more than a half was on by default when the batch was built,
and the version with the largest chance is the one that shipped.

**The genome over time** is the chain of standard screens (`random` design,
the standard shape, at Prince) in the order they were played, each compared
with the one before it: the genes turned on, the genes turned off, and the
genes whose version changed (a version that left as another of its family
arrived). The first of the chain has no screen before it and carries its
count alone. A change is whatever moved the default between two batches: the
publication of the batch before, an operator's pin or hold, or a gene
retired from the pool. The last entry, `now`, is the genome the ledger ships
today against the newest batch's.

Order: by when a tournament began, where its report says (its timing, or
the batch id in its file name), and by its day otherwise. The few early
screens that share a day and say no more are ordered by the size of the pool
they drew from, which only grew through those days, then by name.

**Milestones** are the changes to the format itself. The ones a report can
date are dated by the first report that shows them (the first standard
shape, the first random genomes, the first draw around the default genome,
the first continuous batch, the first dealt three sets of victories). The
five a report cannot date are written here with the day `docs/GENE_SCREEN.md` and
`docs/closed/LEAGUE.md` give, and `beta/self_play_page_test.py` holds each to
its sentence there. The page numbers the newest four on the chart and folds
the others away.

Like the other pages' scripts this runs inside the script that publishes the
whole site. So what it cannot read costs the page this section, said on
stderr, and never costs the site its publish.
"""

from __future__ import annotations

import datetime
import functools
import itertools
import json
import pathlib
import re
import sys

import fill_cache
import page_slot

SLOT = page_slot.named("self-play-data")

REPORTS = pathlib.Path("docs/gene_screens")
LEDGER = pathlib.Path("docs/gene_ledger.json")
#: The last genome the league and evolution bred, a vector of weights: what
#: a genome was before it was a set of genes (`docs/GENOME.md`).
CHAMPION = pathlib.Path("data/evolved/best.json")

#: A tournament that draws this many genes or more is a screen of the pool.
SCREEN_AT_LEAST = 20

#: Civilization VI's six victories, in the order the site's charts stack them.
VICTORIES = ("science", "culture", "diplomatic", "religious", "domination", "score")

#: The lanes a seat can be dealt (`--target-mix`), in the order the lane
#: table lists them; `civvis` is the unassigned seat that picks its own, and
#: `production` plays ProdMaxxer's plan (dealt since 2026-12-24).
LANES = ("science", "culture", "religious", "diplomatic", "domination", "score", "production", "civvis")

#: How many of the newest batches the lanes' win rates are counted over.
LANE_BATCHES = 6
#: How far apart two batches' endings are when they were not played the same
#: way: some victory's share of the games of one set of victories, both dealt
#: `ALIKE_GAMES` or more of it. A batch's share of a set is known to 0.9 of a
#: point. Of the 152 steps from one batch to the next between December 11 and
#: 24, 2026, six passed this, the three changes the site tells of among them,
#: and the others were 9 points at most.
ALIKE, ALIKE_GAMES = 0.10, 1000

DAY = re.compile(r"^(\d{4}-\d{2}-\d{2})-(.*)$")
#: A continuous batch's id, the moment it began: `20261204T233309Z-96c6`.
BATCH = re.compile(r"-(\d{4})(\d{2})(\d{2})T(\d{2})(\d{2})(\d{2})Z-[0-9a-z]+$")
VERSION = re.compile(r"-\d+$")
#: What a file name says of a tournament's size, which its own columns say.
SIZE = re.compile(r"-(?:\d+-(?:total-)?(?:pairs|games|seats)|\d+p|allseats)(?=-|$)")
# A tournament of August that has a file name and no title: the batch's code
# before its words ("h1 holy lane parity"), and how it was run after them.
BATCH_CODE = re.compile(r"^[a-z]\d+b? ")
ENDED = re.compile(r" (?:direct|native|noharm|native disjoint seeds|\d+g|seeds \d+M)$")
# Those whose file name says nothing to a reader.
NAMED = {
    "p2 war": "Early test, only Domination and Score",
    "p4 native": "Early test",
    "p7 native": "Early test",
    "p8 current genome prior": "Early test, mostly the defaults",
    "p10 native ended early": "Early test, stopped early",
    "s8 war rerank vs best": "Early test, only Domination and Score",
    "emperor": "Emperor test",
    "king rung gene batch": "Emperor test",
}

#: The changes to the format no report can date, with the day the documents
#: give. `beta/self_play_page_test.py` holds each to its sentence.
LEAGUE_RETIRED = "2026-08-23"
BATCH_RULE = "2026-08-25"
HYSTERESIS = "2026-09-09"
THE_CUT = "2026-12-17"
EVIDENCE_RULE = "2026-12-22"
#: The games the evidence rule reads (`tools/evidence_floor.py`, WINDOW_GAMES).
EVIDENCE_GAMES = 200_000
#: The victories a game of a batch closes, in turn, since 2026-12-11.
VICTORY_SETS = "cycle:none,diplomatic,diplomatic+religious"


#: The per-gene tables of a report, nearly all of its 3.6 MB, which no page
#: that reads `reports` uses, each with what it opens and ends with in the two
#: layouts the reports have had: indented, and since 2026-12-17 a line for
#: each member of the report and for each row of `genes` and of `families`.
#: The last byte of an end is the table's closing bracket.
_TABLES = ("genes", "genes_by_mask", "families")
_SKIP_INDENTED = ((b'\n  "genes": [', b"\n  ]"), (b'\n  "genes_by_mask": {', b"\n  }"), (b'\n  "families": [', b"\n  ]"))
_SKIP_COMPACT = ((b'\n"genes":[', b"\n]"), (b'\n"genes_by_mask":{', None), (b'\n"families":[', b"\n]"))


_SEEK_THRESHOLD = 512 * 1024
_SEEK_HEAD = 300 * 1024
_SEEK_TAIL = 160 * 1024
_GENES_OPENS = (b'\n  "genes": [', b'\n"genes":[')


def _read_report_metadata_fast(path: pathlib.Path, size: int) -> dict | None:
    """For large reports (>512 KB), read only the metadata head and tail
    instead of pulling the ~3.5-8 MB middle `genes` + `genes_by_mask` payload
    off disk. Returns None if the layout is unexpected so caller falls back
    to a full read."""
    with path.open("rb") as handle:
        head = handle.read(_SEEK_HEAD)
        handle.seek(max(0, size - _SEEK_TAIL))
        tail = handle.read(_SEEK_TAIL)
    indented = head.startswith(b"{\n  ")
    genes_open = _GENES_OPENS[0] if indented else _GENES_OPENS[1]
    at = head.find(genes_open)
    if at < 0:
        return None
    # Keep everything before the contents of `"genes": [`, stripping `"families"`
    # from the small head buffer when present.
    head_prefix = _without_tables(head[:at + len(genes_open)])
    # In the tail buffer, find `"kind"` (always immediately after `"genes"` or
    # `"genes_by_mask"`). A closing `}` before the comma means `"genes_by_mask"`
    # followed `"genes"`.
    kind_tok = b'\n  "kind":' if indented else b'\n"kind":'
    kind_at = tail.find(kind_tok)
    if kind_at < 0:
        return None
    comma_at = tail.rfind(b",", 0, kind_at)
    if comma_at < 0:
        return None
    before_comma = tail[:comma_at].rstrip()
    if before_comma.endswith(b"}"):
        mid = b'],"genes_by_mask":{}'
    elif before_comma.endswith(b'"genes_by_mask":null') or before_comma.endswith(b'"genes_by_mask": null'):
        mid = b'],"genes_by_mask":null'
    else:
        mid = b"]"
    stitched = head_prefix + mid + tail[comma_at:]
    try:
        report = json.loads(_without_tables(stitched))
    except ValueError:
        return None
    if not isinstance(report, dict) or report.get("kind") != "gene_screen_analysis":
        return None
    for table in _TABLES:
        if table in report and report[table]:
            report[table] = type(report[table])()
    return report


def _read_report_metadata(path: pathlib.Path) -> dict:
    """One gene-screen report without its per-gene tables, which are left
    empty. Large reports seek past the ~3.5 MB middle `genes`/`genes_by_mask`
    payload instead of reading ~1.1 GB across all reports; unexpected layouts
    fall back to a full read."""
    try:
        size = path.stat().st_size
    except OSError:
        size = 0
    if size > _SEEK_THRESHOLD:
        fast = _read_report_metadata_fast(path, size)
        if fast is not None:
            return fast
    raw = path.read_bytes()
    try:
        report = json.loads(_without_tables(raw))
    except ValueError:
        report = json.loads(raw)
    if isinstance(report, dict):
        for table in _TABLES:
            if report.get(table):
                report[table] = type(report[table])()
    return report


def _without_tables(raw: bytes) -> bytes:
    """A report's text with `_TABLES` emptied where they are found."""
    tokens = _SKIP_INDENTED if raw.startswith(b"{\n  ") else _SKIP_COMPACT
    spans: list[tuple[int, int]] = []
    for opens, ends in tokens:
        at = raw.find(opens)
        if at < 0:
            continue
        inside = at + len(opens)
        if raw[inside:inside + 1] in (b"]", b"}"):
            continue  # Empty: the next end is another table's.
        if ends is None:
            # All on one line, with a comma after it unless it is the last.
            end = raw.find(b"\n", inside)
            end -= raw[end - 1:end] == b","
        else:
            end = raw.find(ends, inside)
            end = end + len(ends) if end >= 0 else -1
        if end <= inside:
            continue
        spans.append((inside, end - 1))
    parts, done = [], 0
    for start, stop in sorted(spans):
        parts.append(raw[done:start])
        done = stop
    return b"".join([*parts, raw[done:]])


def reports(source: pathlib.Path) -> list[tuple[str, dict]]:
    """Every gene-screen report in the tree, as `(file name, report)`."""
    paths = sorted((source / REPORTS).glob("*.json"))
    at = fill_cache.place("self_play_reports", source.resolve(), *(f"{path.name}:{fill_cache.stamp(path)}" for path in paths))
    return [(name, report) for name, report in fill_cache.kept(at, lambda: _read_reports(paths))]


def _read_reports(paths: list[pathlib.Path]) -> list[tuple[str, dict]]:
    found = []
    for path in paths:
        try:
            report = _read_report_metadata(path)
        except (OSError, ValueError) as error:
            print(f"self_play_page: {path.name} could not be read ({error!r}); left out", file=sys.stderr)
            continue
        if isinstance(report, dict) and report.get("kind") == "gene_screen_analysis" and isinstance(report.get("profile"), dict):
            found.append((path.name, report))
    return found


def title(name: str) -> str:
    """A tournament's name in words, off its file name."""
    stem = name[: -len(".json")] if name.endswith(".json") else name
    dated = DAY.match(stem)
    if dated:
        stem = dated[2]
    if stem.startswith("standard-continuous"):
        return "Continuous batch"
    if stem.startswith("standard-gene-screen") or stem.startswith("standard-10k"):
        return "Standard test"
    words = SIZE.sub("", stem).replace("-", " ").strip()
    if words in NAMED:
        return NAMED[words]
    words = ENDED.sub("", BATCH_CODE.sub("", words))
    return words[:1].upper() + words[1:]


def began(name: str, report: dict) -> str | None:
    """When a tournament began, `YYYY-MM-DD HH:MM`, where its report says."""
    timing = report.get("continuous_batch_timing")
    stamp = timing.get("started_at") if isinstance(timing, dict) else None
    if isinstance(stamp, str) and re.fullmatch(r"\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z", stamp):
        return stamp[:10] + " " + stamp[11:16]
    found = BATCH.search(name[: -len(".json")])
    if found:
        return f"{found[1]}-{found[2]}-{found[3]} {found[4]}:{found[5]}"
    return None


def default_genome(profile: dict) -> set[str] | None:
    """The genes on by default when a batch was built, read from its draw,
    or `None` for a report whose draw does not say (the paired designs)."""
    tags, prior = profile.get("genes"), profile.get("prior")
    if profile.get("design") != "independent" or not isinstance(tags, list) or not isinstance(prior, list):
        return None
    if len(tags) != len(prior) or not all(isinstance(chance, (int, float)) for chance in prior):
        return None
    chance = dict(zip(tags, prior))
    on, grouped = set(), set()
    for family in profile.get("families") or []:
        members = [tag for tag in family if tag in chance]
        grouped.update(members)
        if members and sum(chance[tag] for tag in members) > 0.5:
            on.add(max(members, key=lambda tag: chance[tag]))
    on.update(tag for tag in tags if tag not in grouped and chance[tag] > 0.5)
    return on


def changes(before: set[str], after: set[str]) -> dict:
    """What moved between two genomes: genes turned on, genes turned off,
    and versions changed (one of a family left as another arrived)."""
    arrived, left = sorted(after - before), sorted(before - after)
    base = lambda tag: VERSION.sub("", tag)  # noqa: E731
    gone = {}
    for tag in left:
        gone.setdefault(base(tag), []).append(tag)
    upgraded, turned_on = [], []
    for tag in arrived:
        old = gone.get(base(tag))
        if old:
            upgraded.append([old.pop(0), tag])
        else:
            turned_on.append(tag)
    return {
        "turned_on": turned_on,
        "turned_off": sorted(tag for tags in gone.values() for tag in tags),
        "upgraded": upgraded,
    }


def endings(report: dict) -> list[list]:
    """The share of a tournament's games each victory ended, in the order of
    `VICTORIES`, of the games that allowed every victory, or `[]` for a report
    that does not count them. Batches dealt different sets of victories can
    be read down the list only on the set they all have."""
    census = report.get("endings") if isinstance(report.get("endings"), dict) else {}
    kinds, sets = census.get("by_kind"), census.get("by_mask_target")
    if isinstance(sets, dict) and sets:
        games = {kind: 0 for kind in VICTORIES}
        for row in (sets.get("none") or {}).values():
            for kind, count in won_by(row):
                games[kind] += count
    elif isinstance(kinds, dict):
        games = {kind: row.get("games") for kind, row in kinds.items() if isinstance(row, dict)}
    else:
        return []
    total = sum(count for count in games.values() if isinstance(count, int))
    if not total:
        return []
    return [[kind, round(games[kind] / total, 4)] for kind in VICTORIES if isinstance(games.get(kind), int) and games[kind]]


def won_by(row: dict) -> list[list]:
    """The victories a lane's wins came by, `[victory, wins]` in the order of
    `VICTORIES`, one that won nothing left out."""
    found = row.get("won_by") if isinstance(row.get("won_by"), dict) else {}
    return [[kind, found[kind]] for kind in VICTORIES if isinstance(found.get(kind), int) and found[kind]]


def lanes(by_target) -> list[list]:
    """Each dealt lane's `[lane, seats, win share, won_by]` in the order of
    `LANES`, or `[]` for a census that does not record them."""
    if not isinstance(by_target, dict):
        return []
    out = []
    for lane in LANES:
        row = by_target.get(lane)
        if not isinstance(row, dict):
            continue
        seats, wins = row.get("seats"), row.get("wins")
        if isinstance(seats, int) and seats > 0 and isinstance(wins, int):
            out.append([lane, seats, round(wins / seats, 4), won_by(row)])
    return out


def lane_masks(report: dict) -> dict:
    """`lanes` within each victory mask the report split them by, keyed by
    the lanes the mask closed (`none` for every lane open)."""
    census = report.get("endings") if isinstance(report.get("endings"), dict) else {}
    by_mask = census.get("by_mask_target")
    if not isinstance(by_mask, dict):
        return {}
    return {mask: found for mask, rows in sorted(by_mask.items()) if (found := lanes(rows))}


def _added(rows: list) -> dict:
    """Censuses of one kind, lane by lane: seats, wins and the victories the
    wins came by, added up."""
    out: dict = {}
    for row in rows:
        for lane, found in (row.items() if isinstance(row, dict) else ()):
            if not isinstance(found, dict) or not isinstance(found.get("seats"), int) or not isinstance(found.get("wins"), int):
                continue
            into = out.setdefault(lane, {"seats": 0, "wins": 0, "won_by": {}})
            into["seats"] += found["seats"]
            into["wins"] += found["wins"]
            for kind, wins in (found["won_by"].items() if isinstance(found.get("won_by"), dict) else ()):
                if isinstance(wins, int):
                    into["won_by"][kind] = into["won_by"].get(kind, 0) + wins
    return out


def alike(one: dict, other: dict) -> bool:
    """Whether two reports' games ended alike, set of victories by set.

    ⭐ WHY (2026-12-24). A change to how the simulator is played moves who
    wins from one batch to the next: with the World Congress votes left where
    they are cast (#9112), games that allow every victory went from 91% ended
    by a Diplomatic victory to 33%, and seats aiming for one from 18% won to
    32%. Added up with the five batches before it, the newest read 21%."""
    def shares(report: dict) -> dict:
        found = {}
        for mask, rows in ((report.get("endings") or {}).get("by_mask_target") or {}).items():
            won: dict = {}
            for row in rows.values() if isinstance(rows, dict) else ():
                for kind, count in won_by(row) if isinstance(row, dict) else ():
                    won[kind] = won.get(kind, 0) + count
            if sum(won.values()) >= ALIKE_GAMES:
                found[mask] = {kind: won.get(kind, 0) / sum(won.values()) for kind in VICTORIES}
        return found

    here, there = shares(one), shares(other)
    return all(abs(here[mask][kind] - there[mask][kind]) < ALIKE for mask in here.keys() & there.keys() for kind in VICTORIES)


def newest_lanes(pairs: list[tuple[dict, dict]]) -> dict | None:
    """Who wins, by the lane a seat was dealt, over the newest `LANE_BATCHES`
    batches of one kind, or `None` with no batch that counts them. It stops
    at a batch whose games ended another way (`alike`).

    WHY SEVERAL (2026-12-24): a cell of one batch is some 2,900 seats, 1.4
    points either way, so a lane's mark came and went with the batch: seats
    choosing for themselves won 15.8% to 21.0% in ten batches of one day.
    Six are 0.6 points either way and still the last day's play."""
    counted = [(row, report) for row, report in pairs if row["lanes"]]
    if not counted:
        return None
    last = counted[-1][0]

    def kind(row: dict) -> tuple:
        return (row["design"], row["scope"], row["map"], row["players"], row["turns"], row["level"], tuple(sorted(row["lane_masks"])))

    same = [(row, report) for row, report in counted if kind(row) == kind(last)][-LANE_BATCHES:]
    used = list(itertools.takewhile(lambda pair: alike(pair[1], same[-1][1]), reversed(same)))[::-1]
    census = [report["endings"] for _, report in used]
    masks = {mask: found for mask in sorted(last["lane_masks"])
             if (found := lanes(_added([(one.get("by_mask_target") or {}).get(mask) for one in census])))}
    return {"title": last["title"], "file": last["file"], "started": last["started"], "since": used[0][0]["started"],
            "batches": len(used), "games": sum(row["games"] for row, _ in used),
            "all": lanes(_added([one.get("by_target") for one in census])), "masks": masks}


def tournament(name: str, report: dict) -> dict:
    """One tournament's line of the record, off its own report."""
    profile = report["profile"]
    players = profile.get("players") if isinstance(profile.get("players"), int) else None
    seats = report.get("seats")
    if not isinstance(seats, int):
        pairs = report.get("complete_pairs")
        seats = 2 * pairs if isinstance(pairs, int) else 0
    games = report.get("games")
    if not isinstance(games, int):
        games = seats // players if players else 0
    drawn = profile.get("screened") if isinstance(profile.get("screened"), list) else profile.get("genes")
    drawn = len(drawn) if isinstance(drawn, list) else 0
    timing = report.get("continuous_batch_timing")
    elapsed = timing.get("elapsed_seconds") if isinstance(timing, dict) else None
    dated = DAY.match(name)
    return {
        "file": name,
        "title": title(name),
        "date": dated[1] if dated else None,
        "started": began(name, report),
        "hours": round(elapsed / 3600, 1) if isinstance(elapsed, (int, float)) and elapsed > 0 else None,
        "design": "random" if profile.get("design") == "independent" else "paired",
        "scope": "screen" if drawn >= SCREEN_AT_LEAST else "probe",
        "games": games,
        "seats": seats,
        "players": players,
        "map": str(profile.get("map") or "").title(),
        "turns": profile.get("turns") if isinstance(profile.get("turns"), int) else None,
        "level": str(profile.get("difficulty") or "prince").title(),
        "genes": drawn,
        "endings": endings(report),
        "lanes": lanes((report.get("endings") or {}).get("by_target") if isinstance(report.get("endings"), dict) else None),
        "lane_masks": lane_masks(report),
        "genome": None,
    }


def order(row: dict, pool: int) -> tuple:
    """Where a tournament stands among the rest: when it began, or its day,
    then the size of the pool it drew from, then its name. One with no day
    is last."""
    return (row["started"] or (row["date"] or "9999-99-99") + " 00:00", pool, row["file"])


def standard(row: dict, report: dict) -> bool:
    """A screen of the standard shape with random genomes, at Prince: one
    of the chain the default genome is followed along."""
    return row["design"] == "random" and row["scope"] == "screen" and row["level"] == "Prince" and report.get("shape") == "standard"


def bred(champion: dict) -> str:
    """What the league's last genome was, in a few words, or `""`."""
    weights, generation = champion.get("weights"), champion.get("gen")
    if not isinstance(weights, dict) or not weights or not isinstance(generation, int):
        return ""
    return f", up to generation {generation}"


def cut(rows: list[tuple[dict, dict]]) -> str | None:
    """What the cut of 2026-12-17 and 18 took from the pool: the genes of the
    last screen begun before a tenth of them went, and of the last one begun
    by the end of the next day. `None` where the reports show none."""
    until = (datetime.date.fromisoformat(THE_CUT) + datetime.timedelta(days=1)).isoformat()
    chain = [row for row, _ in rows if row["genome"] and row["started"] and row["started"][:10] <= until]
    for before, row in zip(chain, chain[1:]):
        if row["started"][:10] >= THE_CUT and row["genes"] <= 0.9 * before["genes"]:
            return f"The rules being tested go from {before['genes']:,} to {chain[-1]['genes']:,}. The ones that go gained no wins, or no player had them on."
    return None


def milestones(rows: list[tuple[dict, dict]], ledger: dict, champion: dict) -> list[dict]:
    """The changes to the format, oldest first: `{date, title, note}`."""
    dated = [(row, report) for row, report in rows if row["date"]]

    def first(test) -> str | None:
        return next((row["date"] for row, report in dated if test(row, report)), None)

    screen = ledger.get("screen") if isinstance(ledger.get("screen"), dict) else {}
    rules = ledger.get("rules") if isinstance(ledger.get("rules"), dict) else {}
    newest = next((report["profile"] for row, report in reversed(dated) if row["genome"]), {})
    cut_note = cut(rows)
    listed = [
        (first(lambda row, report: True), "Paired games",
         "Every game is played twice on the same map, the second time with every tested rule switched the other way."),
        (first(lambda row, report: report.get("shape") == "standard"), "One kind of game",
         f"{screen.get('players')} players on {str(screen.get('map') or '').title()} {screen.get('width')}×{screen.get('height')}, "
         f"{screen.get('turns')} turns at {str(screen.get('speed') or '').title()} speed, every victory allowed."),
        (first(lambda row, report: row["design"] == "random"), "Random rules",
         "Every player gets a random mix of rules of its own, and no game is played twice."),
        (LEAGUE_RETIRED, "The league ends",
         f"Until now whole agents were rated and the best were bred{bred(champion)}. From here each rule is tested by itself."),
        (first(lambda row, report: report["profile"].get("p_on") == 0.25 and report["profile"].get("p_default_on") == 0.75),
         "Mostly the defaults",
         f"A rule on by default is on for {percent(newest.get('p_default_on'))} of the players, any other for {percent(newest.get('p_on'))}."),
        (first(lambda row, report: isinstance(report.get("continuous_batch_timing"), dict)), "Continuous batches",
         "One batch follows another, and each is published as it ends."),
        (BATCH_RULE, "The batch rule",
         f"The last {rules.get('batch_rule_window')} batches decide which rules are on by default."),
        (HYSTERESIS, "A margin to change",
         f"A rule turns on only if it adds over {rules.get('retained_selection_min_average')} wins per 10,000 players, "
         f"and off only if it costs over {abs(rules.get('retained_selection_off_below') or 0)}."),
        (first(lambda row, report: report["profile"].get("victory_mask") == VICTORY_SETS), "Three sets of victories",
         "Games take turns: every victory, Diplomatic off, Diplomatic and Religious off."),
        (first(lambda row, report: report["profile"].get("table_mix")), "Two kinds of game",
         "Most games are now the ten-player free-for-all of Competitive Civilization (CPL), on its maps and rules. The rest are the six-player game as before."),
        (THE_CUT if cut_note else None, "The big cut", cut_note),
        (EVIDENCE_RULE, "The evidence rule",
         f"The last {rules.get('batch_rule_window')} batches now only propose a change. It is made when the newest {EVIDENCE_GAMES:,} games "
         "show it helps, beyond a 95% margin."),
    ]
    found = [{"date": date, "title": name, "note": note} for date, name, note in listed if date]
    return sorted(found, key=lambda entry: entry["date"])


def percent(chance) -> str:
    return f"{round(100 * chance)}%" if isinstance(chance, (int, float)) else "?"


def record(found: list[tuple[str, dict]], ledger: dict, champion: dict | None = None) -> dict | None:
    """The page's record off the reports, the ledger and the league's last
    genome, or `None` with no report."""
    if not found:
        return None
    rows = []
    for name, report in found:
        row = tournament(name, report)
        pool = report["profile"].get("genes")
        rows.append((order(row, len(pool) if isinstance(pool, list) else 0), row, report))
    rows.sort(key=lambda entry: entry[0])
    before = None
    for _, row, report in rows:
        genome = default_genome(report["profile"]) if standard(row, report) else None
        if genome is None:
            continue
        # The first of the chain has no screen before it to be compared with.
        row["genome"] = {"on": len(genome), **(changes(before, genome) if before is not None else {})}
        before = genome
    pairs = [(row, report) for _, row, report in rows]
    listed = [row for row, _ in pairs]
    days = sorted(row["date"] for row in listed if row["date"])
    rules = ledger.get("rules") if isinstance(ledger.get("rules"), dict) else {}
    shipped = rules.get("deployment_genome")
    now = None
    if isinstance(shipped, list) and before is not None:
        now = {"on": len(shipped), **changes(before, set(shipped))}
    newest = next((row for row in reversed(listed) if row["genome"]), None)
    return {
        "totals": {
            "tournaments": len(listed),
            "screens": sum(row["scope"] == "screen" for row in listed),
            "games": sum(row["games"] for row in listed),
            "seats": sum(row["seats"] for row in listed),
            "first": days[0] if days else None,
            "last": days[-1] if days else None,
            "genes": newest["genes"] if newest else None,
        },
        "now": now,
        "lanes": newest_lanes(pairs),
        "milestones": milestones(pairs, ledger, champion or {}),
        "tournaments": listed,
    }


def self_play(source: pathlib.Path) -> dict | None:
    """The page's record, or `None` for a tree without the reports."""
    try:
        def read(path: pathlib.Path) -> dict:
            data = json.loads(path.read_text(encoding="utf-8")) if path.is_file() else {}
            return data if isinstance(data, dict) else {}

        return record(reports(source), read(source / LEDGER), read(source / CHAMPION))
    except Exception as error:  # noqa: BLE001 - see the module's last paragraph
        print(f"self_play_page: the self-play tournaments could not be read ({error!r}); no record", file=sys.stderr)
        return None


_DROP_ROW_KEYS = ("file", "seats", "lanes", "lane_masks")


def for_page(data: dict | None, page: str) -> dict | None:
    """Drop per-tournament keys `tournaments.html` never reads (`file`,
    `seats`, `lanes`, `lane_masks`); top-level `data["lanes"]` is kept."""
    if not isinstance(data, dict) or 'id="self-play"' not in page:
        return data
    rows = data.get("tournaments")
    if not isinstance(rows, list):
        return data
    trimmed = [
        {k: v for k, v in row.items() if k not in _DROP_ROW_KEYS} if isinstance(row, dict) else row
        for row in rows
    ]
    return {**data, "tournaments": trimmed}


#: The page with its slot filled, or `None` when it has no slot.
fill = functools.partial(page_slot.fill, SLOT)


def main(argv: list[str]) -> int:
    if len(argv) not in (2, 3):
        print(__doc__, file=sys.stderr)
        return 2
    data = self_play(pathlib.Path(argv[1]))
    if len(argv) == 2:
        json.dump(data, sys.stdout, ensure_ascii=False, indent=2)
        print()
        return 0
    page = pathlib.Path(argv[2])
    text = page.read_text(encoding="utf-8")
    filled = fill(text, for_page(data, text))
    if filled is None:
        print(f"self_play_page: {page} has no self-play slot; left as it is", file=sys.stderr)
        return 0
    page.write_text(filled, encoding="utf-8")
    if data is None:
        print(f"self_play_page: no record to write into {page}", file=sys.stderr)
    else:
        print(
            f"self_play_page: wrote {data['totals']['tournaments']} self-play tournaments "
            f"({data['totals']['games']} games) into {page}",
            file=sys.stderr,
        )
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
