#!/usr/bin/env python3
"""The Civ AI Interpretability page's record: how a CIVVIS AI agent decides.

    interpretability_page.py <source_tree>              print the record as JSON
    interpretability_page.py <source_tree> <page.html>  write it into the page
    interpretability_page.py --self-play <batches_dir> <out.json>
                                                rebuild the plan snapshot
    interpretability_page.py --votes <with.jsonl> <without.jsonl> <commit> <out.json>
                                                count the World Congress trial

The Civ AI Interpretability page (`beta/interpretability.html`, served at
`<lane>/charts/civ-ai-interpretability/`, the address it states itself) is the
last page under Charts/ (operator
2026-11-22: "Add a new chart to the bottom of Charts/ called AI
Interpretablity ... study our codebase, how the AI works, and do your best to
explain the AI to a human reader ... Top Down and bottom up if useful."). A
CIVVIS AI agent is a program of written rules, not a trained network, so it
can be read, and the page reads it from both ends:

- **top down, one turn in order**: every step `AdvancedAi::take_turn_inner`
  calls, in source order, as `tools/codemap.py --turn` reads them off
  `src/ai/advanced.rs`, each sorted by what its name says it does (`KINDS`).
  With it the size of the code: the shipping Rust under `src/ai`, tests left
  out.
- **the plan through a game**: what the seats of the newest finished
  tournament batch said they were doing, turn by turn. Every seat keeps a
  trace of its plan (`victory_portfolio.trace` on its row): its posture, the
  grand strategy of the turn. Under it, what each kind of seat aimed for and
  what it won by, and the size of its empire at every 25th turn. All of it
  apart for each set of victories its games allowed (`sets`, `allowed`).
- **bottom up, the gene pool**: every screenable gene (one switch on one
  rule), with the difference it makes to the win rate when it is on, from
  `GENE_HEURISTIC_RANKING.md`, the table `tools/genes.py write` generates
  from the ledger.

The seats' rows are on the machine that plays them, not in the repository, so
the plans come from a snapshot, `data/interpretability/self_play_plans.json`,
which `--self-play` rebuilds from the batch directories (the same directory
the Performance and Win Analytics snapshots are rebuilt from). It reads the
newest finished batch alone: the plan is a fact about one build of the AI,
and a batch is one build. What each kind of seat won in the batches the file
held before is kept under `history`, a week or more apart, so the page can
say what changed (`compared`). The sets of victories are read off the batches'
own reports in `docs/gene_screens/`, published with them. The scheduler that publishes a finished batch
refreshes the file with it (`refresh_plans` in
`tools/continuous_batch_scheduler.py`), so it is as new as the gene ranking.

Why nine in ten games that allow the Diplomatic victory ended by it for ten
days, up from three: from 2026-12-15 (#7759, #7776) every self-play seat's World
Congress votes moved onto the winning side after the others had voted, as the
live host moves those of the one seat CIVVIS plays in Civilization VI. Since
2026-12-24 (#9112) they stay where they are cast, and a batch's own endings say
which build of the two it is (`votes_moved`). The same deals
played with that and without it (`gene_screen --no-host-join`) say how much is
its doing. `--votes` counts the two logs into `data/interpretability/
congress_votes.json`; play them again when the Congress changes.

Why games with Diplomatic off turned from Science to Culture: since
`CULTURE_SINCE` (#8827) a seat with no victory to play for, none assigned or
its own switched off, opens on Culture at a table of five or more with no
difficulty bonus, as self-play's is. The seats say so themselves: Culture went
from none of their wins to seven in ten between two batches, they won as many
games as before, and the seats with a victory of their own went on as they were.

How a seat's trace becomes turns: a trace holds a point whenever the plan
changes and at least every 17 turns, so a seat is in a point's posture from
that turn until its next point. A seat is counted from its first point to the
turn its game ended, or to its last point if it did not live to the end. A
column of the chart is `SPAN` turns, and counts seat-turns.

The same plan is also counted by how far through its game each turn is
(operator 2026-11-27: "produce another the plan through a game chart where
the x axis is % through the game"): a game that ended on turn L is cut into
`THROUGH` equal parts, turn t falling in part `(t - 1) * THROUGH // L`, so
its first turn is at 0% and the turn it ended on in the last part, before
100%. A turn weighs one over the turns its game has in that part
(`game_parts`), so every seat counts as one in every part it played
through, however long its game was: a game of 250 turns would otherwise
outweigh one of 110 two to one. A seat that did not live to the end stops
where its trace stops, as in the turns, and counts for the share of the part
it lived through.

Like the other pages' scripts this runs inside the script that publishes the
whole site, so what it cannot read costs the page that part, said on stderr,
and never costs the site its publish. A lane is filled by its own revision's
copy of this script from its own revision's tree (`fill` in
`beta/publish.sh`): the front page shows the agent as it was promoted.
"""

from __future__ import annotations

import datetime
import functools
import json
import math
import pathlib
import re
import statistics
import sys

SLOT = re.compile(r'(<script type="application/json" id="interpretability-data">)(.*?)(</script>)', re.S)

#: The snapshot of the seats' plans, in the source tree.
PLANS = pathlib.Path("data/interpretability/self_play_plans.json")
#: The World Congress trial, in the source tree.
VOTES = pathlib.Path("data/interpretability/congress_votes.json")
#: The day every self-play seat's votes began to move onto the winning side.
VOTES_SINCE = "2026-12-15"
#: The day they stopped (#9112).
VOTES_UNTIL = "2026-12-24"
#: When the first batch began whose free seats open on Culture with Diplomatic
#: off, UTC (#8827).
CULTURE_SINCE = "2026-12-23 20:23"
#: The published reports of the batches, which split a batch's wins by the
#: victories its games allowed.
REPORTS = pathlib.Path("docs/gene_screens")

#: Where a report's prices within each set of victories open.
PRICED = re.compile(r'"genes_by_mask":\s*')

#: The gene ranking `tools/genes.py write` generates, in the source tree.
RANKING = pathlib.Path("GENE_HEURISTIC_RANKING.md")

#: What a step of the turn does, read off its name, first match first. A step
#: no rule names is `plan`: it reads the board or keeps a plan (`assess`,
#: `maintain_air_surge`, `record_culture_curves`). The rules go by the verbs
#: the code names its steps with, so a step added tomorrow sorts itself.
KINDS = [
    ("spend", r"purchase|^buy_|_buys_|spending|upgrade|moderni[sz]e|^fund_|faith_reserve|_floor$|patronizes|band_bank|holds_the_chest"),
    ("units", r"^advanced_units$|^advanced_command_actions$|^commitment_owners_act$|^close_unit_orders$"),
    ("production", r"^claim_|^reserve_|^redirect_|production|queue|_heads$|^prioritize_|^arm_for|founder_temple|holy_site|hold_field_slot|hold_the_slots|housing|delegated_cities|saved_work|builds_its_source|^resite_"),
    ("govern", r"research|envoy|governor|government|polic|diplomacy|spies|secret_society|great_pe|pingala|curator|products|lane_spreads|offensive_posture|exit_the_drain"),
]
KIND_ORDER = ["plan", "govern", "spend", "production", "units"]

#: A batch directory is named for the moment it began: `20261121T184151Z-b41a`.
BATCH = re.compile(r"(\d{4})(\d{2})(\d{2})T\d{6}Z-[0-9a-f]+")

#: The table the snapshot keeps, as the other Charts/ snapshots do.
SETUP = {"speed": "online", "turns": 250, "players": 6, "map": "continents", "all_seats": True}

#: Days apart, at least, of the batches the snapshot remembers.
WEEK = 7

#: Turns to a column of the plan chart.
SPAN = 5
TURNS = 250
#: Columns of the plan chart by how far through the game: 2% each.
THROUGH = 50

#: The postures (`GrandStrategy::as_str`), the victories a game ends in, and
#: what a seat can be told to aim for (`civvis` is told nothing and chooses),
#: each in the order the page draws them.
POSTURES = ["expansion", "science", "culture", "religion", "diplomacy", "conquest", "recovery"]
VICTORIES = ["science", "culture", "religious", "diplomatic", "domination", "score"]
TARGETS = ["civvis", "science", "culture", "religious", "diplomatic", "domination", "score"]

#: The measures of an empire the rows carry at every 25th turn.
MEASURES = ["cities", "science", "culture", "military"]
MARKS = list(range(25, TURNS + 1, 25))

#: What a rule does, in plain words, by hand: `{"words": {tag: sentence}}`.
#: The ranking's own line is written for whoever reads the code, and for most
#: genes says only where that is.
WORDS = pathlib.Path("beta/rule_words.json")

#: What of the ranking's line is for the code's reader: that it is a gene, and
#: where the code is.
OPENING = re.compile(r"^(?:Opt-in(?: gene| bottleneck reservation)?|Turn on|Enable)\b[^.;:`]*(?:`[^`]*`)?(?: \([^)]*\))?(?: for measurement)?\s*(?:[.;:,]\s*|$)", re.I)
POINTER = re.compile(r"[\s;:,.(]*\b(?:see(?: also)?|the behaviou?r lives (?:on|in))\b:?\s+\[?`?[\w/]+(?:::|\.rs|\.md|_)[^;]*$", re.I)
CODE = re.compile(r"::|\.(?:rs|lua|md)\b|\b(?:Basic|Advanced)Ai\b")
DESCRIPTION_LIMIT = 150


def kind(name: str) -> str:
    """What a step of the turn does, by its name."""
    for label, pattern in KINDS:
        if re.search(pattern, name):
            return label
    return "plan"


def turn(source: pathlib.Path) -> dict | None:
    """The steps of a turn in source order, each `[name, file, kind]`, and
    the size of the AI's code. `None` when the source cannot be read."""
    tools = str(source / "tools")
    sys.path.insert(0, tools)
    try:
        import codemap  # noqa: PLC0415 (the tree's own, wherever the tree is)

        steps = codemap.turn_order(source)
        code = [text for path, text in codemap.shipping_rust(source).items() if path.startswith("src/ai")]
    except (Exception, SystemExit) as error:  # noqa: BLE001 (never the publish)
        print(f"interpretability_page: no turn order ({error})", file=sys.stderr)
        return None
    finally:
        if tools in sys.path:
            sys.path.remove(tools)
    if not steps:
        print("interpretability_page: the turn has no steps", file=sys.stderr)
        return None
    rows = []
    for _, name, home in steps:
        path = home.rsplit(":", 1)[0]
        rows.append([name, path[len("src/ai/"):] if path.startswith("src/ai/") else path, kind(name)])
    return {
        "file": codemap.TURN_FILE,
        "fn": codemap.TURN_FN.replace("fn ", "").strip("( "),
        "kinds": KIND_ORDER,
        "steps": rows,
        "code": {"files": len(code), "lines": sum(text.count("\n") for text in code)},
    }


def words(source: pathlib.Path) -> dict[str, str]:
    """The sentences of `WORDS`, by gene. A tree without them, or with a file
    that is not one, has none: the page shows the ranking's lines."""
    try:
        said = json.loads((source / WORDS).read_text(encoding="utf-8"))["words"]
        return {tag: text for tag, text in said.items() if isinstance(text, str)}
    except (OSError, ValueError, KeyError, TypeError, AttributeError) as error:
        print(f"interpretability_page: no plain words for the rules ({error})", file=sys.stderr)
        return {}


def subjects(source: pathlib.Path) -> dict[str, list[str]]:
    """The subjects of `WORDS` in its order, each with its genes. A tree
    without them has none, and the page does not draw their chart."""
    try:
        sorted_ = json.loads((source / WORDS).read_text(encoding="utf-8"))["subjects"]
        return {name: [tag for tag in tags if isinstance(tag, str)] for name, tags in sorted_.items()}
    except (OSError, ValueError, KeyError, TypeError, AttributeError) as error:
        print(f"interpretability_page: no subjects for the rules ({error})", file=sys.stderr)
        return {}


def described(tag: str, text: str) -> str:
    """A gene's line in the ranking as the page shows it: plain, short, and
    empty when it says nothing the name does not."""
    text = text.replace("\\|", "|").strip()
    text = re.sub(rf"^`{re.escape(tag)}`\s*(?:\(OptIn\))?:\s*", "", text)
    text = POINTER.sub("", OPENING.sub("", text)).replace("`", "").strip()
    # A line whose only words are the gene's own name, or which version of
    # another gene it is, or that still sends the reader to the code.
    if re.fullmatch(rf"(?:see [\w/.:]+|{re.escape(tag)}|version \w+ of [\w-]+)?\.?", text, re.I) or CODE.search(text):
        return ""
    text = text[:1].upper() + text[1:]
    if len(text) > DESCRIPTION_LIMIT:
        text = text[:DESCRIPTION_LIMIT].rsplit(" ", 1)[0].rstrip(",;:") + "…"
    return text if text[-1] in ".!?…" else text + "."


#: How often, were every rule to do nothing, even one of them would be called
#: clear of chance.
FALSE_ALARM = 0.05

#: One arm of a gene in the ranking: its win rate and the seats behind it.
ARM = re.compile(r"([\d.]+)% \(n=([\d,]+)\)")


def standard_error(on: str, off: str, diff: float) -> float | None:
    """The standard error of a gene's on-minus-off win rate, in percentage
    points, from the ranking's two *Total* cells. A gene of several versions
    has an arm for each: the one the row's difference is of is read, the
    nearest where the versions were pooled. `None` where a cell has no count."""
    arms = []
    for one, other in zip(ARM.findall(on), ARM.findall(off)):
        (a, n), (b, k) = [(float(rate) / 100, int(seats.replace(",", ""))) for rate, seats in (one, other)]
        if n and k:
            arms.append((abs(100 * (a - b) - diff), 100 * math.sqrt(a * (1 - a) / n + b * (1 - b) / k)))
    return round(min(arms)[1], 3) if arms and min(arms)[1] > 0 else None


def clear_of_chance(looks: int) -> float:
    """How many standard errors from nought a figure has to stand to be clear
    of chance when `looks` of them are looked at (Bonferroni's, at
    `FALSE_ALARM`)."""
    return round(statistics.NormalDist().inv_cdf(1 - FALSE_ALARM / looks / 2), 2)


def agreed(readings: list[tuple[float, float]]) -> tuple[float, float]:
    """The mean of `(worth, standard error)` readings weighed by their errors,
    and its error, wider where the readings disagree by more than their errors
    would have them (DerSimonian and Laird's)."""
    weights = [error ** -2 for _, error in readings]
    total = sum(weights)
    mean = sum(w * worth for w, (worth, _) in zip(weights, readings)) / total
    apart_by = sum(w * (worth - mean) ** 2 for w, (worth, _) in zip(weights, readings))
    room = total - sum(w * w for w in weights) / total
    between = max(0.0, (apart_by - (len(readings) - 1)) / room) if room > 0 else 0.0
    weights = [1 / (error ** 2 + between) for _, error in readings]
    return sum(w * worth for w, (worth, _) in zip(weights, readings)) / sum(weights), sum(weights) ** -0.5


def weighed(source: pathlib.Path) -> dict | None:
    """What each rule was worth over the games that decide the best genome:
    `{"games", "from", "to", "seats", "rules": {tag: [worth, error]}}`, or
    `None` with no report to read.

    A change to the genome is made on the newest 200,000 games, about twenty
    batches (`tools/evidence_floor.py`, 2026-12-22); the ranking's table shows
    the last three. The page read the table, and called 806 of 829 rules too
    near nought to tell on 2026-12-23, each known to 0.40 points. Over the
    window each is known to 0.15 and 66 stand clear, not 23. Set against the
    three batches after it, which it had not seen, a window's worths were off
    by 0.09 points and three batches' by 0.22; 95% of its ranges held what
    came next, and 60 of its 62 clear rules kept their sign."""
    tools = str(pathlib.Path(__file__).resolve().parent.parent / "tools")
    added = tools not in sys.path
    if added:
        sys.path.insert(0, tools)
    try:
        import evidence_floor
    finally:
        if added and tools in sys.path:
            sys.path.remove(tools)
    named = [(at[1], path) for path in (source / REPORTS).glob("*.json") if (at := evidence_floor.BATCH_START.search(path.name))]
    if not named:
        return None
    newest = json.loads(max(named)[1].read_text(encoding="utf-8"))
    window = evidence_floor.window_of(evidence_floor.published_reports(source / REPORTS, newest))
    readings, seats, days = {}, 0, []
    for report in window:
        timing = report.get("continuous_batch_timing") or {}
        days += [str(timing[key])[:10] for key in ("started_at", "completed_at") if timing.get(key)]
        for gene in report["genes"]:
            if gene.get("win_delta_pp") is not None and gene.get("win_se_pp"):
                readings.setdefault(gene["tag"], []).append((gene["win_delta_pp"], gene["win_se_pp"]))
        seats += max((int(gene.get("n_on") or 0) + int(gene.get("n_off") or 0) for gene in report["genes"]), default=0)
    if not readings:
        return None
    return {"games": sum(int(report["games"]) for report in window), "from": min(days, default=None), "to": max(days, default=None), "seats": seats,
            "rules": {tag: [round(figure, 3) for figure in agreed(found)] for tag, found in readings.items()}}


def genes(source: pathlib.Path) -> dict | None:
    """Every ranked gene, best first, each `[tag, on, diff, sure, about, se, subject]`:
    whether the deployed genome has it on, the on-minus-off win rate in
    percentage points, the estimated probability it helps in percent, what it
    does (`WORDS`, else the ranking's own line), the difference's standard
    error, and which of `subjects` it is about (-1 for none). The worths are
    `weighed`'s, `games` of them; where no report is to be read they are the
    ranking's own, over its last three batches. With them the most seats any
    one gene was priced on, and `bar`, `clear_of_chance` of this many."""
    try:
        text = (source / RANKING).read_text(encoding="utf-8")
    except OSError as error:
        print(f"interpretability_page: no gene ranking ({error})", file=sys.stderr)
        return None
    rows, seats, plain, sorted_ = [], 0, words(source), subjects(source)
    about = {tag: at for at, tags in enumerate(sorted_.values()) for tag in tags}
    for line in text.splitlines():
        if not re.match(r"\| \d+ \|", line):
            continue
        cells = [cell.strip() for cell in re.split(r"(?<!\\)\|", line.strip().strip("|"))]
        if len(cells) != 14:
            continue
        tag = cells[1].strip("`")
        try:
            diff, sure = float(cells[11].rstrip("%")), float(cells[5].rstrip("%"))
        except ValueError:
            continue
        rows.append([tag, 1 if "on" in cells[4] else 0, diff, sure, plain.get(tag) or described(tag, cells[2]), standard_error(cells[9], cells[10], diff), about.get(tag, -1)])
        counts = [int(n.replace(",", "")) for cell in (cells[9], cells[10]) for n in re.findall(r"\(n=([\d,]+)\)", cell)[:1]]
        if len(counts) == 2:
            seats = max(seats, sum(counts))
    if not rows:
        print(f"interpretability_page: {RANKING} holds no ranked gene", file=sys.stderr)
        return None
    out = {}
    try:
        window = weighed(source)
    except (OSError, ValueError, KeyError, TypeError, AttributeError, ImportError, ZeroDivisionError) as error:
        print(f"interpretability_page: the rules' worths are the ranking's own ({error})", file=sys.stderr)
        window = None
    if window:
        # A rule no report of the window prices keeps the table's figure, and
        # its wider error with it.
        for row in rows:
            if row[0] in window["rules"]:
                worth, error = window["rules"][row[0]]
                row[2], row[3], row[5] = worth, round(100 * statistics.NormalDist().cdf(worth / error), 1), error
        seats = window["seats"]
        out = {key: window[key] for key in ("games", "from", "to")}
    return {**out, "seats": seats, "on": sum(row[1] for row in rows), "bar": clear_of_chance(len(rows)), "subjects": list(sorted_), "rows": rows}


def apart(source: pathlib.Path) -> dict | None:
    """What each rule was worth under each set of victories dealt by the
    batches of the last `WEEK` days: `{"from", "to", "masks", "games",
    "rules": {tag: [worth, error, ...]}}`, in percentage points of win rate.

    A batch has dealt its games three sets of victories in turn since
    2026-12-12 — `"none"` (every victory allowed), `"diplomatic"` (Diplomatic
    off, Religious allowed) and `"diplomatic+religious"` (both off) — and its
    report prices every rule within each (`genes_by_mask`). Keeping the three
    sets separate stops Religious-victory rules from being averaged across
    games where Religion is on and games where it is off. A batch alone knows
    a rule there to a point or so; a week of them to 0.13. They are weighed by
    their errors. The ranking (`genes`) adds all three together: a rule worth
    eight points in one kind of game and nothing in the other reads as five
    there, and one that helps in one and hurts in the other as nought."""
    found = {}
    for path in (source / REPORTS).glob("*-standard-continuous-*.json"):
        at = BATCH.search(path.stem)
        if at:
            found[path] = datetime.date(int(at[1]), int(at[2]), int(at[3]))
    if not found:
        return None
    since = max(found.values()) - datetime.timedelta(days=WEEK - 1)
    order = ("none", "diplomatic", "diplomatic+religious")
    index = {mask: i for i, mask in enumerate(order)}
    sums, games, days = {}, [0, 0, 0], []
    for path, day in found.items():
        if day < since:
            continue
        # A report is 3.6 MB and `genes_by_mask` sits near the end (a seventh of
        # the file): locate its byte offset before decoding UTF-8 so we skip
        # decoding ~3 MB of unused `genes` rows per report.
        raw = path.read_bytes()
        marker = raw.find(b'"genes_by_mask"')
        if marker < 0:
            continue
        tail = raw[marker:].decode("utf-8")
        opens = PRICED.search(tail)
        sets = json.JSONDecoder().raw_decode(tail, opens.end())[0] if opens else None
        if not sets or "none" not in sets or not any(mask in sets for mask in order[1:]):
            continue
        days.append(day.isoformat())
        for off, priced in sets.items():
            side = index.get(off)
            if side is None:
                continue
            games[side] += priced["games"]
            for gene in priced["genes"]:
                worth, error = gene.get("win_delta_pp"), gene.get("win_se_pp")
                if worth is None or not error:
                    continue
                into = sums.setdefault(gene["tag"], [0.0, 0.0, 0.0, 0.0, 0.0, 0.0])
                into[2 * side] += worth / error ** 2
                into[2 * side + 1] += 1 / error ** 2
    if not days:
        return None
    kept = [i for i, count in enumerate(games) if count > 0]
    if len(kept) < 2:
        return None
    return {
        "from": min(days),
        "to": max(days),
        "masks": [order[i] for i in kept],
        "games": [games[i] for i in kept],
        "rules": {
            tag: [
                val
                for i in kept
                for val in (round(vals[2 * i] / vals[2 * i + 1], 3), round(vals[2 * i + 1] ** -0.5, 3))
            ]
            for tag, vals in sums.items()
            if all(vals[2 * i + 1] for i in kept)
        },
    }


def depending(rows: list, rules: dict, bar: float) -> tuple[list, int]:
    """`rows` with a rule's per-mask worths (`apart`) after its subject, where
    any pair of masks stands further apart than `bar` errors of their
    difference: further than any of this many rules would by luck. The rest
    are sent without, and counted: how many of the rows were priced in every
    kind of game."""
    out, priced = [], 0
    for row in rows:
        held = rules.get(row[0])
        priced += held is not None
        differs = False
        if held:
            count = len(held) // 2
            for i in range(count):
                for j in range(i + 1, count):
                    if abs(held[2 * i] - held[2 * j]) > bar * math.hypot(held[2 * i + 1], held[2 * j + 1]):
                        differs = True
                        break
                if differs:
                    break
        out.append([*row, held] if differs else row)
    return out, priced


def seat_spans(row: dict) -> list[tuple[int, int, str]] | None:
    """One seat's plan as `(from turn, to turn, posture)`, both ends
    counted, or `None` for a row without a trace."""
    portfolio = row.get("victory_portfolio")
    trace = portfolio.get("trace") if isinstance(portfolio, dict) else None
    end = row.get("turn")
    if not isinstance(trace, list) or not trace or not isinstance(end, int):
        return None
    points = sorted((p for p in trace if isinstance(p, dict) and isinstance(p.get("turn"), int)), key=lambda p: p["turn"])
    if not points:
        return None
    last = min(end, TURNS) if row.get("alive") else min(points[-1]["turn"], end, TURNS)
    out = []
    for index, point in enumerate(points):
        upto = points[index + 1]["turn"] - 1 if index + 1 < len(points) else last
        upto = min(upto, last)
        if upto >= point["turn"]:
            out.append((point["turn"], upto, str(point.get("posture") or "")))
    return out


@functools.lru_cache(maxsize=None)
def game_parts(length: int) -> tuple[int, ...]:
    """How many turns of a game `length` turns long fall in each of the
    `THROUGH` parts of it: 2 or 3 of 110 turns, 5 of 250, none of some parts
    of a game shorter than `THROUGH`."""
    counts = [0] * THROUGH
    for turn_ in range(1, length + 1):
        counts[min(THROUGH - 1, (turn_ - 1) * THROUGH // length)] += 1
    return tuple(counts)


def tally() -> dict:
    spans = TURNS // SPAN
    return {
        "seats": 0, "wins": 0, "won_by": dict.fromkeys(VICTORIES, 0),
        "playing": [0] * spans, "posture": {name: [0] * spans for name in POSTURES},
        "through": {"playing": [0.0] * THROUGH, "posture": {name: [0.0] * THROUGH for name in POSTURES}},
        "turns": 0,
        "marks": {measure: [[] for _ in MARKS] for measure in MEASURES},
    }


def count(into: dict, row: dict, spans: list[tuple[int, int, str]]) -> None:
    into["seats"] += 1
    if row.get("win") is True:
        into["wins"] += 1
        if row.get("victory") in into["won_by"]:
            into["won_by"][row["victory"]] += 1
    # How long the seat's game was, for the chart by how far through it.
    length = max(1, min(int(row["turn"]), TURNS))
    held_in = game_parts(length)
    for start, upto, posture in spans:
        held = upto - start + 1
        into["turns"] += held
        for turn_ in range(max(start, 1), upto + 1):
            column = (turn_ - 1) // SPAN
            into["playing"][column] += 1
            if posture in into["posture"]:
                into["posture"][posture][column] += 1
            part = min(THROUGH - 1, (turn_ - 1) * THROUGH // length)
            into["through"]["playing"][part] += 1 / held_in[part]
            if posture in into["through"]["posture"]:
                into["through"]["posture"][posture][part] += 1 / held_in[part]
    for point in row.get("trajectory") or []:
        if not isinstance(point, dict) or point.get("turn") not in MARKS or not point.get("alive"):
            continue
        for measure in MEASURES:
            value = point.get(measure)
            if isinstance(value, (int, float)):
                into["marks"][measure][MARKS.index(point["turn"])].append(float(value))


def batch_plans(directory: pathlib.Path) -> dict | None:
    """One batch's seats, counted per target and all together, with the
    commit its build was made from. `None` for a batch whose header is not
    the table in `SETUP`, or with no seat that kept a trace.

    A batch dealt more than one set of victories has the same counts for each
    under `sets`, keyed as its report keys them (`allowed`). ⭐ A plan is made
    for the victories a game allows (2026-12-23): of the seats told to aim for
    the Diplomatic victory nine turns in ten late in the game are for it where
    it is allowed, and nine in ten for Science where it is not. Counted
    together they were seats that mostly play for Science."""
    fresh = lambda: {name: tally() for name in ["all", *TARGETS]}
    tallies, sets = fresh(), {}
    seeds, commit, seen = set(), "", set()
    for rows in sorted(directory.glob("rows*.jsonl")):
        with rows.open(encoding="utf-8") as lines:
            for line in lines:
                try:
                    row = json.loads(line)
                except ValueError:
                    continue
                if row.get("kind") == "header":
                    if any(row.get(key) != value for key, value in SETUP.items()):
                        return None
                    build = row.get("build")
                    if isinstance(build, str):
                        try:
                            build = json.loads(build)
                        except ValueError:
                            build = {}
                    commit = commit or str((build if isinstance(build, dict) else {}).get("commit") or "")
                    continue
                if row.get("kind") != "game" or (row.get("seed"), row.get("seat")) in seen:
                    continue
                spans = seat_spans(row)
                if spans is None:
                    continue
                seen.add((row.get("seed"), row.get("seat")))
                seeds.add(row.get("seed"))
                dealt = sets.setdefault("+".join(row.get("victories_off") or []) or "none", {"seeds": set(), "targets": fresh()})
                dealt["seeds"].add(row.get("seed"))
                for held in (tallies, dealt["targets"]):
                    count(held["all"], row, spans)
                    if row.get("player_target") in held:
                        count(held[row["player_target"]], row, spans)
    if not tallies["all"]["seats"]:
        return None
    out = {"games": len(seeds), "seats": tallies["all"]["seats"], "commit": commit[:7], "targets": summed(tallies)}
    if len(sets) > 1:
        out["sets"] = {off: {"games": len(dealt["seeds"]), "targets": summed(dealt["targets"], places=1)} for off, dealt in sorted(sets.items())}
    return out


def summed(tallies: dict, places: int = 2) -> dict:
    """Each kind of seat's tally as the snapshot holds it."""
    for into in tallies.values():
        # The middle seat of those still playing at each mark, and how many.
        into["at_marks"] = [len(values) for values in into["marks"]["cities"]]
        into["marks"] = {
            measure: [round(statistics.median(values), 1) if values else None for values in marks]
            for measure, marks in into["marks"].items()
        }
        # Seats, to `places` decimals: a seat that played a part through is one.
        into["through"] = {
            "playing": [round(value, places) for value in into["through"]["playing"]],
            "posture": {name: [round(value, places) for value in values] for name, values in into["through"]["posture"].items()},
        }
    return tallies


def snapshot(batches: pathlib.Path) -> dict:
    """The newest finished batch under a gene-screen state directory's
    `batches/` that plays the table in `SETUP`, as the snapshot file holds
    it. A batch is finished once its `analysis.json` is written."""
    for directory in sorted((p for p in batches.iterdir() if p.is_dir() and BATCH.fullmatch(p.name)), reverse=True):
        if not (directory / "analysis.json").is_file():
            continue
        plans = batch_plans(directory)
        if plans is None:
            continue
        year, month, day = BATCH.fullmatch(directory.name).groups()
        return {
            "about": "What the seats of the newest finished gene-screen batch said they were doing, turn by turn. "
            "Rebuilt by `beta/interpretability_page.py --self-play`; read by the Civ AI Interpretability page.",
            "taken": datetime.datetime.now(datetime.timezone.utc).date().isoformat(),
            "batch": directory.name,
            "began": f"{year}-{month}-{day}",
            "commit": plans["commit"],
            "games": plans["games"],
            "seats": plans["seats"],
            "span": SPAN,
            "through": THROUGH,
            "marks": MARKS,
            "postures": POSTURES,
            "victories": VICTORIES,
            "measures": MEASURES,
            **({"sets": plans["sets"]} if "sets" in plans else {}),
            "targets": plans["targets"],
        }
    raise SystemExit(f"interpretability_page: no finished batch of the standard table under {batches}")


def days_between(first: str, last: str) -> int:
    return (datetime.date.fromisoformat(last) - datetime.date.fromisoformat(first)).days


def remembered(held: dict | None, batch: str) -> list[dict]:
    """The batches before `batch` that a refresh of the snapshot `held`
    keeps: which each was, and what each kind of seat won in it. Batches
    finish daily, so one is kept only a week or more after the last kept."""
    if not held:
        return []
    kept = list(held.get("history") or [])
    if held["batch"] != batch and (not kept or days_between(kept[-1]["began"], held["began"]) >= WEEK):
        kept.append({**{key: held[key] for key in ("batch", "began", "commit", "games")},
                     "targets": {name: {key: counted[key] for key in ("seats", "wins")} for name, counted in held["targets"].items()}})
    return kept


def compared(history: list[dict] | None, began: str) -> dict | None:
    """The batch the page sets the snapshot's win rates against: the newest
    a week or more before it, or the oldest kept while none is."""
    return next((past for past in reversed(history or []) if days_between(past["began"], began) >= WEEK), (history or [None])[0])


def written(data: dict) -> str:
    """The snapshot as its file holds it: a line per target, so a refresh's
    diff is the targets."""
    head = {key: value for key, value in data.items() if key not in ("history", "sets", "targets")}
    history = [f"  {json.dumps(past, separators=(',', ':'))}" for past in data.get("history") or []]
    lines = lambda targets, indent: ",\n".join(f'{indent}{json.dumps(key)}: {json.dumps(value, separators=(",", ":"))}' for key, value in targets.items())
    kept = ',\n "history": [\n' + ",\n".join(history) + "\n ]" if history else ""
    sets = [f'  {json.dumps(off)}: {{"games": {dealt["games"]}, "targets": {{\n{lines(dealt["targets"], "   ")}\n  }}}}' for off, dealt in (data.get("sets") or {}).items()]
    kept += ',\n "sets": {\n' + ",\n".join(sets) + "\n }" if sets else ""
    return json.dumps(head, indent=1)[:-2] + kept + ',\n "targets": {\n' + lines(data["targets"], "  ") + "\n }\n}\n"


def allowed(source: pathlib.Path, batch: str, targets: dict) -> dict | None:
    """What `batch` won, apart for each set of victories its games allowed:
    `{the victories off, or "none": {"ends": games by the victory that ended
    them, "targets": seats, wins and wins by victory of each kind of seat}}`.

    A batch is dealt its sets in turn since 2026-12-12 and had every victory
    on before. With the Diplomatic victory on, nine games in ten end by it; a
    kind of seat's rate over all the sets is of no game that is played, and
    one batch's cannot be set against another's. `None` without the batch's
    report, or when it does not say."""
    found = sorted((source / REPORTS).glob(f"*{batch}.json"))
    if not found:
        return None
    report = json.loads(found[-1].read_text(encoding="utf-8"))
    endings, mask = report.get("endings") or {}, report["profile"].get("victory_mask")
    if mask == "":
        ends = {name: ((endings.get("by_kind") or {}).get(name) or {}).get("games", 0) for name in VICTORIES}
        return {"none": {"ends": ends, "targets": {name: {key: targets[name][key] for key in ("seats", "wins", "won_by") if key in targets[name]}
                                                   for name in TARGETS}}}
    sets = {}
    for off, counted in (endings.get("by_mask_target") or {}).items():
        kinds = {name: {"seats": counted[name]["seats"], "wins": counted[name]["wins"], "won_by": counted[name]["won_by"]} for name in TARGETS}
        sets[off] = {"ends": {name: sum(kind["won_by"].get(name, 0) for kind in kinds.values()) for name in VICTORIES}, "targets": kinds}
    return sets or None


def ended(log: pathlib.Path) -> dict[int, str]:
    """By which victory each game of a `gene_screen` log ended, by its deal.
    A log holds a row a seat; a game cut short has fewer than six, and is
    left out."""
    seats: dict[int, list[str]] = {}
    with log.open(encoding="utf-8") as rows:
        for line in rows:
            row = json.loads(line)
            if "seat" in row and "seed" in row:
                seats.setdefault(row["seed"], []).append(row["victory"])
    return {seed: said[0] for seed, said in seats.items() if len(said) == 6}


def trial(moving: pathlib.Path, still: pathlib.Path, commit: str) -> dict:
    """The World Congress trial as its file holds it: how the deals both logs
    played to the end ended, with every seat's votes moving and with none."""
    one, two = ended(moving), ended(still)
    deals = sorted(set(one) & set(two))
    if not deals:
        raise SystemExit("interpretability_page: the two logs share no finished deal")
    count = lambda games: {name: sum(games[deal] == name for deal in deals) for name in VICTORIES}
    return {
        "about": "How the same self-play deals, every victory allowed, end when each seat's World Congress votes move onto the winning side "
        "after the others have voted, and when they do not (`gene_screen --no-host-join`). Counted by `beta/interpretability_page.py --votes`; "
        "read by the Civ AI Interpretability page.",
        "since": VOTES_SINCE,
        "until": VOTES_UNTIL,
        "played": datetime.datetime.now(datetime.timezone.utc).date().isoformat(),
        "commit": commit,
        "first_seed": deals[0],
        "games": len(deals),
        "moving": count(one),
        "still": count(two),
    }


def votes_moved(began: str, won: dict[str, int], held: dict) -> bool:
    """Whether every seat's votes moved in the self-play games begun on
    `began` with every victory allowed, `won` of them by each victory.

    A batch is built from the `main` of some hours before it starts, so from
    the day the votes stopped on, the date does not say. The endings do: of the
    trial's deals (`held`) 88% ended by Diplomacy with the votes moving and 33%
    without, and a batch holds over three thousand such games."""
    if not held["since"] <= began or not sum(won.values()):
        return held["since"] <= began < held["until"]
    share = lambda ends: ends.get("diplomatic", 0) / sum(ends.values())
    return began < held["until"] or share(won) > (share(held["moving"]) + share(held["still"])) / 2


def votes(source: pathlib.Path, played: list[tuple[str, dict[str, int]]]) -> dict | None:
    """What a page says of the trial beside the games of `played`, each a day
    and how its games with every victory allowed ended, oldest first: the day
    the votes began to move and the Diplomatic wins and games each way. Once
    the newest day's no longer do, `until` is the first day of those. `None`
    when no day's votes moved, and when the file cannot be read: the page then
    says nothing."""
    try:
        held = json.loads((source / VOTES).read_text(encoding="utf-8"))
        moved = [votes_moved(day, won, held) for day, won in played]
        if not any(moved):
            return None
        stopped = len(moved) - moved[::-1].index(True)
        return {"since": held["since"], **({"until": played[stopped][0]} if stopped < len(played) else {}),
                **{way: [held[way]["diplomatic"], sum(held[way].values())] for way in ("moving", "still")}}
    except (OSError, ValueError, KeyError, TypeError, AttributeError):
        return None


def plans(source: pathlib.Path) -> dict | None:
    """The snapshot, or `None` when it cannot be read or was taken with
    another span or other names than this script's."""
    try:
        taken = json.loads((source / PLANS).read_text(encoding="utf-8"))
        if (taken.get("span") != SPAN or taken.get("through") != THROUGH or taken.get("postures") != POSTURES
                or taken.get("marks") != MARKS):
            raise ValueError("the snapshot was taken with another span or other postures; rebuild it")
        if not taken["targets"]["all"]["seats"]:
            raise ValueError("no seat")
        out = {key: value for key, value in taken.items() if key not in ("about", "history")}
        out["rules"] = allowed(source, taken["batch"], taken["targets"])
        # Where every set the batch was dealt is counted, the page draws each by
        # itself and reads no plan over them all.
        if out.get("sets") and set(out["sets"]) == set(out["rules"] or {}):
            out["targets"] = {name: {key: counted[key] for key in ("seats", "wins", "won_by")} for name, counted in taken["targets"].items()}
        else:
            out.pop("sets", None)
        if str(taken["batch"]) >= re.sub("[-:]", "", CULTURE_SINCE).replace(" ", "T"):
            out["culture_since"] = CULTURE_SINCE[:10]
        before = compared(taken.get("history"), taken["began"])
        if before:
            out["before"] = {**{key: before[key] for key in ("batch", "began", "commit", "games")},
                             "rules": allowed(source, before["batch"], before["targets"])}
        why = votes(source, [(one["began"], ((one["rules"] or {}).get("none") or {}).get("ends") or {}) for one in (out.get("before"), out) if one])
        if why:
            out["votes"] = why
        return out
    except (OSError, ValueError, KeyError, TypeError, AttributeError) as error:
        print(f"interpretability_page: no plans ({error})", file=sys.stderr)
        return None


def interpretability(source: pathlib.Path) -> dict | None:
    """The record, or `None` when no part of it can be read."""
    out = {"turn": turn(source), "genes": genes(source), "plans": plans(source)}
    if out["genes"]:
        try:
            split = apart(source)
        except (OSError, ValueError, KeyError, TypeError, AttributeError) as error:
            print(f"interpretability_page: no rule priced by the victories allowed ({error})", file=sys.stderr)
            split = None
        if split:
            # A look for every pair of masks a rule is compared over, three
            # for three: at the ranking's own bar, one look a rule, 74 rules
            # were told to depend on them on 2026-12-23, four of them at odds
            # chance would beat among so many.
            bar = clear_of_chance(len(out["genes"]["rows"]) * math.comb(len(split["masks"]), 2))
            rules = split.pop("rules")
            out["genes"]["rows"], priced = depending(out["genes"]["rows"], rules, bar)
            # The worths of the rest, a place a row (`None` where the row holds
            # its own or was not priced), so the page can rank every rule by
            # the games of one set of victories alone.
            each = [None if len(row) > 7 else rules.get(row[0]) for row in out["genes"]["rows"]]
            out["genes"]["apart"] = {**split, "priced": priced, "bar": bar, "each": each}
    return out if any(out.values()) else None


def fill(page: str, data: dict | None) -> str | None:
    """The page with its slot filled, or `None` when it has no slot."""
    # `<` is escaped so no name or sentence can close the script element.
    text = json.dumps(data, ensure_ascii=False, separators=(",", ":")).replace("<", "\\u003c")
    filled, found = SLOT.subn(lambda m: m[1] + text + m[3], page, count=1)
    return filled if found else None


def main(argv: list[str]) -> int:
    if len(argv) == 4 and argv[1] == "--self-play":
        data = snapshot(pathlib.Path(argv[2]))
        out = pathlib.Path(argv[3])
        out.parent.mkdir(parents=True, exist_ok=True)
        held = json.loads(out.read_text(encoding="utf-8")) if out.is_file() else None
        # Two machines publish batches, and the older may land second. A
        # batch's name opens with the time it began, so names sort by it.
        if held and held["batch"] > data["batch"]:
            print(f"interpretability_page: {out} holds the newer batch {held['batch']}; left as it is", file=sys.stderr)
            return 0
        history = remembered(held, data["batch"])
        if history:
            data["history"] = history
        out.write_text(written(data), encoding="utf-8")
        print(f"interpretability_page: the plans of {data['seats']} seats in {data['games']} games of batch {data['batch']} into {out}", file=sys.stderr)
        return 0
    if len(argv) == 6 and argv[1] == "--votes":
        counted = trial(pathlib.Path(argv[2]), pathlib.Path(argv[3]), argv[4])
        pathlib.Path(argv[5]).write_text(json.dumps(counted, indent=1) + "\n", encoding="utf-8")
        print(f"interpretability_page: {counted['games']} deals each way into {argv[5]}", file=sys.stderr)
        return 0
    if len(argv) not in (2, 3):
        print(__doc__, file=sys.stderr)
        return 2
    data = interpretability(pathlib.Path(argv[1]))
    if len(argv) == 2:
        json.dump(data, sys.stdout, ensure_ascii=False, indent=2)
        print()
        return 0
    page = pathlib.Path(argv[2])
    filled = fill(page.read_text(encoding="utf-8"), data)
    if filled is None:
        print(f"interpretability_page: {page} has no interpretability slot; left as it is", file=sys.stderr)
        return 0
    page.write_text(filled, encoding="utf-8")
    if data is None:
        print(f"interpretability_page: nothing to write into {page}", file=sys.stderr)
    else:
        steps = len((data["turn"] or {}).get("steps", []))
        ranked = len((data["genes"] or {}).get("rows", []))
        seats = (data["plans"] or {}).get("seats", 0)
        print(f"interpretability_page: wrote {steps} steps of the turn, {ranked} genes and the plans of {seats} seats into {page}", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
