#!/usr/bin/env python3
"""⭐ THE ONE GENE TOOL: the registry, the ledger and the ranking.

Vocabulary: the GENE POOL is the collection of all genes, on or off — the
registry, `src/ai/advanced/genes.rs`. A GENOME is one player's set of on
genes, a subset of the pool; the deployment genome is the ledger's defaults.

    python3 tools/genes.py list                 every gene: kind, default, verdict
    python3 tools/genes.py source FILE [...]    enter a `gene_screen --analyze --json` file as a ledger source
    python3 tools/genes.py write                regenerate docs/gene_ledger.json, the verdict block in
                                                src/ai/advanced/genes.rs, and GENE_HEURISTIC_RANKING.md
    python3 tools/genes.py check                fail if any of the three is stale (the CI gate)
    python3 tools/genes.py boundary [--arm-pairs N] [--max-arm-pairs N]
                                                the genes one single-gene run would resolve
    python3 tools/genes.py table                print the ledger as a table

Three things used to be three tools — `gene_registry.py` (read `genes.rs`),
`gene_ledger.py` (turn screens into verdicts and defaults) and
`heuristic_gene_ranking.py` (render the table) — coupled by imports and held
together by tests. They are one module now (operator, 2026-08-23: *"is it
possible to combine this all into one file?"*), and the generated Rust
verdicts live in `genes.rs` itself, under the rows they judge, so a gene's
declaration and its standing are one file: `src/ai/advanced/genes.rs` for the
code, `GENE_HEURISTIC_RANKING.md` for the table, `docs/gene_ledger.json` for
the machine record of the screens behind them.

The sections below keep the three tools' own doctrine, verbatim where it still
holds.

──────────────────────────────────────────────────────────────────────────────
THE REGISTRY READER
──────────────────────────────────────────────────────────────────────────────
Read the gene registry — `src/ai/advanced/genes.rs` — without a Rust toolchain.

⭐ ONE REGISTRY, ONE READER. Every gene is declared once, as a row of `GENES`:

    Gene { tag: "war-economy", field: "war_economy", kind: Kind::OptIn,
           enable: AdvancedAi::enable_war_economy, disable: AdvancedAi::disable_war_economy },

and every Python tool that needs the list — the ledger, the ranking, the
manifest, the fires check — reads it through here, so the rule for "what is a
gene and what kind" is written once in each language. The Rust side pins its
half in `gene_screen.rs` (`tags_from_source_tables`) against the compiled
table; this side is held to the same answer by `tools/test_genes.py`.

The kinds are the registry's own (`Kind` in `genes.rs`):

| kind            | live | host-only | repair | production | opt-in | screenable |
|-----------------|------|-----------|--------|------------|--------|------------|
| `Repair(axis)`  | yes  | no        | yes    | no         | no     | yes        |
| `HostOnly`      | yes  | yes       | no     | no         | no     | no         |
| `Production`    | no   | no        | no     | yes        | no     | yes        |
| `OptIn`         | no   | no        | no     | no         | yes    | yes        |

⚠ History reads too. A screen recorded before 2026-08-23 names a commit where
the registry was three tuple tables (`LIVE_TREATMENTS`, `PRODUCTION_TREATMENTS`,
`PRODUCTION_OPT_INS` in `treatments.rs`) plus tag lists in `src/elo.rs`
(`ENGINE_REPAIR_TREATMENTS`, …). `screenable_tags_from(read)` reads either
shape, so the ledger can still re-derive an old batch's gene set at the commit
it names.

──────────────────────────────────────────────────────────────────────────────
THE LEDGER (formerly tools/genes.py)
──────────────────────────────────────────────────────────────────────────────
Build the gene ledger — what the screen says about every gene, and the
deployment genome that follows — from `gene_screen --analyze --json` outputs.

Operator directive 2026-08-22: **one screen**. Six majors on 74x46 continents
with nine city-states, Online speed to its own 250-turn clock, all six victory
lanes, every seat carrying its own drawn genome against the best-genome
baseline. There is no second regime to reconcile: a batch played at another
shape is a probe, and this tool refuses it as a source rather than pooling two
worlds into one column.

⭐ THE DEPLOYMENT DEFAULT FOLLOWS THE BATCH RULE (operator, 2026-08-25).
Every screenable gene's default is decided by its three batch columns in
`GENE_HEURISTIC_RANKING.md` — *Last Batch*, *Prior Batch*, *Third Batch*,
the ± wins per 10,000 total seats each fixed reporting batch read for the
gene — through `batch_rule`, and by nothing else: win columns, pooled *Diff*,
posterior values and verdicts are evidence. A batch entering with
`--reporting-batch` re-decides every default; a gene the rule condemns must
leave the pool before `check` passes. This tool records the rule's inputs and
answers beside the evidence and validates them against the generated Rust
table:

    python3 tools/genes.py write \\
        --source docs/gene_screens/<screen>.json \\
        --source docs/gene_screens/<newer-screen>.json

writes `docs/gene_ledger.json` and the generated Rust block in
`src/ai/advanced/genes.rs`, which `AdvancedAi::apply_gene_ledger` reads to
withhold unselected screenable treatments and enable selected opt-ins.
`check` re-derives the measurements and every default from the recorded
sources and reporting batches, and refuses a ledger whose rule says a gene
must leave the pool; the same check is `tools/test_genes.py`'s
`GeneratedFiles` suite.

A reporting-only table rotation may instead use
`--preserve-deployment-defaults --reporting-batch ...`: its completed batch
refreshes the evidence columns and preserves the already selected on/off
genome. This explicit mode is what the continuous tournament scheduler uses,
so publishing a historical batch cannot silently change live behavior.
`--reselect-deployment-defaults` re-decides the retained genome from the
three displayed batches WITH HYSTERESIS (operator, 2026-09-09): a gene's
completed-total-seat-weighted average over its available readings turns an
off gene on only strictly above +3 wins per 10,000 total seats, and turns an
on gene off only strictly below −3; "on" is the previous published ledger's
`deployment_genome` (`--prior-ledger FILE` names an older one), recorded as
`rules.prior_deployment_genome`, and `rules.hysteresis_held` names the genes
kept on by the band alone. `--evidence-floor` with it moves only the defaults
the newest reports resolve (`tools/evidence_floor.py`); a batch publication
always passes it.

Deployment policy (mirrored in `src/ai/advanced/gene_ledger.rs`):

- ⭐ THE BATCH RULE, `batch_rule`, read newest batch first over the batches
  that priced the gene (at most three):
  1. three batches all below −10 → the gene is REMOVED from the gene pool;
  2. two or three batches negative → off;
  3. three batches all positive → on;
  4. three batches, exactly two positive, and their mean > 7 → on;
  5. one or two batches, exactly one positive, and their mean > 7 → on;
  6. two batches, both positive → on (all of its batches are positive);
  7. otherwise off — a gene no batch has priced is off; zero is neither
     positive nor negative.
- A tag is on exactly when it appears in `deployment_genome`, which is the
  rule's answer with families collapsed to one version each.
- ⭐ A family ON by the rule SHIPS ONE VERSION (operator, 2026-08-23, restated
  2026-08-25: *"our highest performing version should be shown in the table
  and should be the gene default, if the gene does default on"*): its head —
  the priced version with the highest tracked wins (pooled *Diff*), ties to
  the higher version — when the rule turns the head on, else the best
  version by tracked wins among those the rule turns on. Every version is
  judged by the rule on its own row. `rules.family_heads` records every
  family's rule-on versions, head, shipped version and each version's
  tracked wins, and `write` says so when the shipped version is not the head.
- ⭐ A family holds at most `MAX_VERSIONS` (3) versions. Before a fourth is
  added, the third-best version by tracked wins leaves the code — a cull PR,
  rows stay in the screens "as played". `python3 tools/genes.py versions`
  prints every family ranked and names the version to drop.
- A gene the rule removes is recorded under `rules.removals_due`, defaults
  off, and fails `check` until its code is cut (row, toggles, field, gated
  branches, tests, fires json — the cull recipe in `docs/GENE_SCREEN.md`).
- Win columns, *Diff*, posterior, and verdict data are published evidence;
  they are not fallback rules.

⭐ A SOURCE PROVES IT PRICED THE CODE IT NAMES (2026-08-23). Beside the shape
guard there is now a build guard, and it is the same idiom: a source is
refused at the `--source` path, and one explicit flag records a deviation
deliberately. `gene_screen` stamps every header with the commit its binary was
built from, whether that tree was dirty, a sha256 of the executable, and a
sha256 of the **gene set compiled into it**. This tool re-derives the gene tags
from the gene registry (`src/ai/advanced/genes.rs`) at the commit the source
claims, and refuses the source
when the two disagree in either direction — a gene priced here and absent
there, or a gene present there and never compiled in here. It also refuses an
unstamped build, a dirty one, a commit this clone cannot read, an artefact
whose stamp does not describe its own header, and a source pricing a gene the
repository no longer registers. `--unverified-build "<why>"` records one
anyway, and the reason is written into the ledger beside the source it excuses.

⚠⚠ THIS HAS COST THE PROJECT THREE TIMES, which is why the fingerprint and not
the commit is the load-bearing field:

- **2026-08-22, P10.** #2266 culled ten genes; P10's binary was built 1h43m
  before that merge, so the batch was in flight and published a **+63** column
  for `holy-lane-parity` after the gene's code was gone. The reading was real,
  the gene came back (#2299) and confirmed directly at **+99, z +4.05**
  (#2307) — found by a careful reader, not by a gate.
- **#2307's own write-up** stated its source commit and its binary's SHA-256 in
  prose, because the artefact had nowhere to put them.
- **2026-08-23.** The first standard-shape screen re-priced a gene while a
  sibling change was minutes from culling it on a legacy reading, which would
  have made a brand-new screen a source pricing a gene the code no longer had.

⚠ The twenty sources recorded before 2026-08-23 carry no build block. They are
grandfathered — the games are played and the artefacts are history — and they
are **named** `pre-fingerprint` everywhere this tool prints or records them,
because a grandfather clause nobody can see is the same as no guard. A source
that carries a block is checked; the absence of one is a fact about the file's
age, not a way past the guard.

⭐ AND A SCREEN DECLARES ITS SIZE BEFORE IT PLAYS. `gene_screen` writes the
games it was launched for into the header, so the seats it played can be read
against an intention rather than against nothing. P10 "ended early at the
operator's request" at 5,858 of a planned 10,000 games: a legitimate decision
that left an artefact indistinguishable from a completed screen. A partial
source now says so in the analysis, in this tool's table, and in the ledger.

⚠ The columns recorded before 2026-08-22 were read on 60x38 Pangaea, under a
four-player `domination,score` regime for some genes. The Pangaea readings are
kept as HISTORY and marked `"shape": "legacy"` in `sources`; they remain
evidence beside the batch rule's answer. The war-regime readings are
gone because their four-player 1-in-4 chance base made their columns
incomparable with the six-player evidence printed beside them.

Verdict rules (repeated in src/ai/advanced/gene_ledger.rs). These record what
the screens proved and drive the ledger's counts and the screen's own reading;
since 2026-08-22 they no longer decide the default:

- helps      win z >= 2 and share z > -2, or share z >= 2 and win z > -2 —
             the screen's own `*` flag. Past the run's family-wise bar is
             recorded as `family_wise`, not required: with sixty-odd genes
             the family-wise bar would leave three on.
- hurts      the mirror image.
- unresolved otherwise — including a gene whose two axes disagree past
             |z| >= 2 (recorded as `conflict`) and a gene no screen measured.

The verdict is read off the newest screen that priced the gene. Later
`--source` arguments override earlier ones per gene, so a repaired gene's
re-screen replaces its pre-repair number while the rest of the pre-repair
screen stands.

★★★★ THE PRECISION-WEIGHTED POSTERIOR, PUBLISHED BESIDE THE BATCH RULE'S ANSWER
===========================================================================
The former threshold and veto rules showed why a single score statistic is not
enough to choose a deployment default: screens resolve at different precision,
their baselines and shapes vary, and a pooled record must carry uncertainty.

`pooled_posterior` answers all three with one estimator: a random-effects
(DerSimonian-Laird) inverse-variance pool of every screen's on-off difference
on the win column's own scale, each weighted by that screen's own standard
error, with the between-screen disagreement carried in `tau` and therefore in
the interval. Every gene gets `posterior_pp`, `posterior_se_pp` and, in
`GENE_HEURISTIC_RANKING.md`, a 95% interval and `P(effect > 0)`.

It is **published, not in force**. The deployment policy is the
`batch-rule+operator-pins`: the three batch columns decide every gene the
operator has not named by hand in `OPERATOR_DEFAULT_ON` (on) or
`OPERATOR_DEFAULT_OFF` (off), the ledger records the columns and the rule's
own answer beside the evidence — a pinned gene keeps the rule's reading under
`rules.batch_decisions` — and Rust re-derives the same answer from the same
columns and the same pins, so nothing else can silently rewrite what the
agent plays.

The posterior remains useful evidence: it makes uncertainty and disagreement
visible when the operator reads a flip. It is not an alternative authority.

──────────────────────────────────────────────────────────────────────────────
THE RANKING (formerly tools/genes.py)
──────────────────────────────────────────────────────────────────────────────
Regenerate `GENE_HEURISTIC_RANKING.md` — every screenable heuristic gene,
with a measurement, ranked by wins added per 10,000 six-player on-arm seats, plus the
screenable genes still awaiting one.

    python3 tools/genes.py write                      # rewrite the table (and the ledger)
    python3 tools/genes.py check                      # fail if it is stale

The table used to be written once, by hand, from one screen's rows. Now it is
derived: for each gene the **latest source** in `docs/gene_ledger.json` that
measured it supplies the on/off wins and seat counts (so a gene added after the
whole-genome screen still appears, from its own screen), and the
deployment default comes from the ledger's batch rule. Every source is the one screen the ledger
accepts — the war regime's four-player columns are gone, and the Pangaea
screens are marked `legacy` as historical evidence. Screenable genes with no result are listed separately
without a rank. Genes whose code has been removed this cycle are listed from
their last measurement, as before. Descriptions are the first sentence of each toggle's
doc comment in `src/ai/advanced/treatment_flags.rs`. Hand-written follow-ups
go in `docs/gene_ranking_notes.md` and are carried under the table.

`tools/test_genes.py` holds the file to the sources, so the
ranking cannot quietly fall behind the ledger.

Beside the operator's two win columns the table publishes a **precision-weighted
posterior** — `gene_ledger.pooled_posterior`, a random-effects inverse-variance
pool of every screen that priced the gene — with its 95% interval and
`P(effect > 0)`, the newest screen's **score-share** reading and verdict, the
batch rule's answer, the two shapes apart, the boundary genes ranked by
what one direct arm would buy, and the lane genes on the axis they can actually
pay on. **None of it decides a default**: the three batch columns do, through
`batch_rule`, and the ranking prints the answer in its *Default* column.

    python3 tools/genes.py boundary                   # the next round's --genes list
"""
from __future__ import annotations

import argparse
import datetime as dt
import functools
import hashlib
import json
import math
import re
import subprocess
import sys
from dataclasses import dataclass
from pathlib import Path

import _common
import evidence_floor
import live_only_genes

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent

REGISTRY = "src/ai/advanced/genes.rs"
REGISTRY_PATH = ROOT / REGISTRY

# The three tables and the tag list of the pre-2026-08-23 registry, for
# commits that predate `genes.rs`.
LEGACY_TABLES = (
    ("src/elo.rs", "ENGINE_REPAIR_TREATMENTS", 0),
    ("src/ai/advanced/treatments.rs", "PRODUCTION_TREATMENTS", 1),
    ("src/ai/advanced/treatments.rs", "PRODUCTION_OPT_INS", 1),
)

ROW = re.compile(
    r'Gene\s*\{\s*tag:\s*"([a-z0-9-]+)"\s*,\s*field:\s*"([a-z0-9_]+)"\s*,\s*kind:\s*'
    r'(Kind::[A-Za-z]+(?:\(Axis::[A-Za-z]+\))?)\s*,\s*enable:\s*AdvancedAi::enable_([a-z0-9_]+)'
    r'\s*,\s*disable:\s*AdvancedAi::disable_([a-z0-9_]+)'
)


@dataclass(frozen=True)
class Gene:
    tag: str
    field: str
    kind: str
    toggle: str

    @property
    def axis(self) -> str | None:
        match = re.search(r"Axis::([A-Za-z]+)", self.kind)
        return match.group(1) if match else None

    @property
    def live(self) -> bool:
        return self.kind.startswith("Kind::Repair") or self.kind == "Kind::HostOnly"

    @property
    def host_only(self) -> bool:
        return self.kind == "Kind::HostOnly"

    @property
    def repair(self) -> bool:
        return self.kind.startswith("Kind::Repair")

    @property
    def production(self) -> bool:
        return self.kind == "Kind::Production"

    @property
    def opt_in(self) -> bool:
        return self.kind == "Kind::OptIn"

    @property
    def universe_on(self) -> bool:
        return self.repair or self.production

    @property
    def screenable(self) -> bool:
        return self.universe_on or self.opt_in


def _table_body(text: str, name: str) -> str:
    """The body of `pub const <name>: … = &[ … ];`, brackets balanced."""
    start = text.index(f"pub const {name}")
    open_at = text.index("= &[", start) + 4
    depth, index = 1, open_at
    while depth:
        if text[index] == "[":
            depth += 1
        elif text[index] == "]":
            depth -= 1
        index += 1
    return text[open_at:index - 1]


def genes_from_text(text: str) -> list[Gene]:
    """Every row of `GENES` in `text`, in registry order."""
    body = _common.strip_rust_comments(_table_body(text, "GENES"))
    rows = [Gene(tag, field, kind, toggle) for tag, field, kind, toggle, _ in ROW.findall(body)]
    if not rows:
        raise ValueError("genes.rs yielded no rows; the scrape broke rather than finding an empty registry")
    return rows


@functools.lru_cache(maxsize=None)
def genes() -> list[Gene]:
    """The registry in the working tree.

    Cached: `REGISTRY_PATH` does not change within one process's lifetime
    (every caller only reads it), and `Gene` is a frozen dataclass, so the
    cached list is never mutated out from under a caller. `genes.rs` is
    2.7 MB; re-parsing it on every one of the hundreds of calls a `check` run
    makes cost 3 s of the 14.45 s baseline (`_table_body` alone, 549 calls)."""
    return genes_from_text(REGISTRY_PATH.read_text(encoding="utf-8"))


def gene(tag: str) -> Gene | None:
    return next((row for row in genes() if row.tag == tag), None)


def screenable_tags_from(read) -> list[str]:
    """The gene tags a `gene_screen` binary compiles in, in header order, from
    whatever `read(path)` supplies: the registry when the commit has one,
    else the three tables it replaced. Exactly what `gene_table()` builds —
    `gene_screen.rs`'s
    `the_gene_table_is_exactly_what_the_ledger_re_derives_from_the_tables`
    holds the Rust half of this rule against the compiled table."""
    try:
        text = read(REGISTRY)
    except LookupError:
        text = None
    if text is not None:
        return [row.tag for row in genes_from_text(text) if row.screenable]
    tags: list[str] = []
    cache: dict[str, str] = {}
    for path, name, offset in LEGACY_TABLES:
        if path not in cache:
            cache[path] = read(path)
        found = re.findall(r'"([^"\\]*)"', _common.strip_rust_comments(_table_body(cache[path], name)))
        tags += found[offset::2] if offset else found
    return tags


def screenable_tags() -> list[str]:
    """The screenable tags in the working tree, in header order."""
    return [row.tag for row in genes() if row.screenable]


def known_tags() -> set[str]:
    """Every tag the registry declares, screenable or not."""
    return {row.tag for row in genes()}


LEDGER_JSON = ROOT / "docs" / "gene_ledger.json"


# ─── The live arm a gene can form ────────────────────────────────────────────
#
# A Python reading of the predicates `src/ai/advanced/gene_ledger.rs` applies
# on the live seat, so a screen can be assigned an arm without a cargo build
# and a bad tag refuses the SCREEN before it can refuse a whole batch
# (`civvis_orders` exits 2 on a `--with` it cannot seat, after the supervisor
# has fetched, built and launched — see `docs/LIVE_SCREEN.md`).
#
# The rules, each named after the Rust function it mirrors:
#
# - `ledger_default_on(tag)`: `None` for a tag no screen can price (every
#   `Kind::HostOnly` row), else whether the tag is in the ledger's
#   `deployment_genome`. `gene_ledger.rs::ledger_default_on`.
# - `ledger_held_live_treatment(tag)`: a live gene the ledger holds OFF.
#   `--with` restores it. `gene_ledger.rs::ledger_held_live_treatment`.
# - `ledger_held_opt_in(tag)`: an opt-in the ledger does not turn on. `--with`
#   seats it. `gene_ledger.rs::ledger_held_opt_in`.
# - `deployment_treatments()`: what the live seat actually plays — every live
#   gene the ledger does not hold off (a host-only row is therefore ON: its
#   `ledger_default_on` is `None`, never `Some(false)`) plus every opt-in the
#   ledger turns on. `gene_ledger.rs::deployment_treatments_with_forced_live`.
# - `--without` (`civvis_orders/agent.rs::withholdable`) accepts every live gene
#   and every opt-in the ledger turns on; `--with` (`forced_live_treatments`)
#   accepts a held live treatment or a held opt-in. Nothing moves a production
#   gene on the seat.
#
# ⚠ `genes.py list` prints `off` for a host-only row because it prints
# membership in `deployment_genome`, which host-only rows never join. That is
# not the live default; `live_arm` is.


def _ledger_rules(ledger: dict | None = None) -> dict:
    if ledger is None:
        ledger = json.loads(LEDGER_JSON.read_text()) if LEDGER_JSON.exists() else {}
    return ledger.get("rules", {}) or {}


def deployment_genome(ledger: dict | None = None) -> set[str]:
    """The tags the ledger's rule selects on; `table::DEPLOYMENT_GENOME`."""
    return set(_ledger_rules(ledger).get("deployment_genome", ()) or ())


def ledger_default_on(tag: str, ledger: dict | None = None,
                      registry: list[Gene] | None = None) -> bool | None:
    row = _registry_row(tag, registry)
    if row is None or not row.screenable:
        return None
    return tag in deployment_genome(ledger)


def _registry_row(tag: str, registry: list[Gene] | None) -> Gene | None:
    rows = genes() if registry is None else registry
    return next((row for row in rows if row.tag == tag), None)


def ledger_held_live_treatment(tag: str, ledger: dict | None = None,
                               registry: list[Gene] | None = None) -> bool:
    row = _registry_row(tag, registry)
    return (row is not None and row.live
            and ledger_default_on(tag, ledger, registry) is False)


def ledger_held_opt_in(tag: str, ledger: dict | None = None,
                       registry: list[Gene] | None = None) -> bool:
    row = _registry_row(tag, registry)
    return (row is not None and row.opt_in
            and ledger_default_on(tag, ledger, registry) is not True)


def deployment_treatments(ledger: dict | None = None,
                          registry: list[Gene] | None = None) -> list[str]:
    """What the live seat plays, in registry order, with no arm forced."""
    rows = genes() if registry is None else registry
    played = [row.tag for row in rows if row.live
              and ledger_default_on(row.tag, ledger, registry) is not False]
    for row in rows:
        if row.opt_in and ledger_default_on(row.tag, ledger, registry) is True \
                and row.tag not in played:
            played.append(row.tag)
    return played


#: The `civ6_play.py` flag that forms each arm; `civ6_civvis_climb.py` passes
#: it through, `civ6_brain.py` re-forwards it as `civvis_orders --with/--without`.
WITH_FLAG = "--civvis-with"
WITHOUT_FLAG = "--civvis-without"


def live_arm(tag: str, ledger: dict | None = None,
             registry: list[Gene] | None = None) -> dict:
    """What a live screen of `tag` can do: its default on the seat and the one
    flag that forms the other arm.

    Returns ``{"tag", "kind", "live_default": "on"|"off"|None, "arm_flag":
    WITH_FLAG|WITHOUT_FLAG|None, "reason"}``. ``live_default`` is `None` and
    ``arm_flag`` is `None` for an unknown tag. A production gene has a default
    but no arm: `civvis_orders` withholds only `live()` genes and forces only a
    held live treatment or a held opt-in, so nothing can move it on the seat.
    """
    row = _registry_row(tag, registry)
    if row is None:
        return {"tag": tag, "kind": None, "live_default": None, "arm_flag": None,
                "reason": "unknown tag: not a row of the gene registry"}
    default = ledger_default_on(tag, ledger, registry)
    if row.live:
        on = default is not False
        if on:
            return {"tag": tag, "kind": row.kind, "live_default": "on",
                    "arm_flag": WITHOUT_FLAG,
                    "reason": ("host-only rows ship on: no screen prices them, "
                               "so the ledger never holds them off"
                               if row.host_only else
                               "a live repair the ledger leaves on")}
        return {"tag": tag, "kind": row.kind, "live_default": "off",
                "arm_flag": WITH_FLAG,
                "reason": "a live repair the ledger holds off; --with restores it"}
    if row.opt_in:
        if default is True:
            return {"tag": tag, "kind": row.kind, "live_default": "on",
                    "arm_flag": WITHOUT_FLAG,
                    "reason": "an opt-in the ledger turns on; --without holds it off"}
        return {"tag": tag, "kind": row.kind, "live_default": "off",
                "arm_flag": WITH_FLAG,
                "reason": "an opt-in the ledger does not turn on; --with seats it"}
    return {"tag": tag, "kind": row.kind,
            "live_default": "off" if default is False else "on",
            "arm_flag": None,
            "reason": ("a production gene: not live(), so --without refuses it, "
                       "and neither a held live treatment nor an opt-in, so "
                       "--with refuses it too")}


def screen_arm_flag(tag: str, arm: str, ledger: dict | None = None,
                    registry: list[Gene] | None = None) -> list[str]:
    """The `civ6_play.py` words that realise `arm` ("on" or "off") for `tag`:
    the arm that equals the live default is unarmed (an empty list), the other
    is the gene's one flag. Raises `ValueError` when the tag has no arm."""
    if arm not in ("on", "off"):
        raise ValueError(f"arm must be 'on' or 'off', not {arm!r}")
    info = live_arm(tag, ledger, registry)
    if info["arm_flag"] is None:
        raise ValueError(f"{tag!r} cannot be screened live: {info['reason']}")
    if arm == info["live_default"]:
        return []
    return [info["arm_flag"], tag]
#: The generated verdict block lives INSIDE the registry file (`REGISTRY_PATH`),
#: after `GENERATED_BEGIN`; `render_rust` renders it and `write` rewrites it.
#: ⭐ THE SCREEN, leg by leg — the profile a `gene_screen` header must carry to
#: enter this ledger. `src/bin/gene_screen.rs` plays exactly this on its bare
#: defaults (`SCREEN_PLAYERS` and friends); the two are held together by
#: `tools/test_genes.py`, so neither can drift alone.
SCREEN = {
    "players": 6,
    "map": "continents",
    "width": 74,
    "height": 46,
    "city_states": 9,
    "speed": "online",
    "turns": 250,
    "victories": "science,culture,religious,diplomatic,domination,score",
    "all_seats": True,
    "randomize_civs": True,
    "baseline": "best",
}
#: ⭐ THE LEGS THAT SAY THE BOARD WAS FIELDLESS, and their fieldless values.
#: Deliberately NOT part of `SCREEN`: `SCREEN` is copied verbatim into
#: `docs/gene_ledger.json` and its keys are the recorded profile of every
#: source, so adding one there would rewrite nine historical records that were
#: written before the leg existed and `check` would report drift on the ledger's
#: own history.
#:
#: `gene_screen --contested` pins rival seats to actually pursue a victory lane
#: and turns on `Game::native_competitions`, and a batch played that way differs
#: from the standard screen in NO map leg at all -- same players, map, size,
#: city-states, speed, clock, lanes and civ shuffle. Without this check it would
#: read `standard` and pool with the ledger, re-pricing a hundred genes against
#: a board none of them was measured on. `profile_of` records these two only
#: when they are set, so every existing record reproduces byte for byte.
#:
#: ⚠ `contested_field`, not `field`. Every header the retired paired designs
#: wrote already carries a `field` -- the name of the agent the treated seat
#: played against, `"advanced"` -- so calling the new leg `field` rewrote nine
#: historical source records and `check` reported drift on the ledger's own
#: history. That is the gate working; the name is the fix.
FIELDLESS = {
    "contested_field": "",
    "native_competitions": False,
    # `gene_screen --turn-structure simultaneous` (the fast self-play probe):
    # every seat plans against the board as it stood before anybody moved,
    # which is a different game from the sequential one every column was
    # measured on. A sequential header omits the leg.
    "turn_structure": "",
    # `gene_screen --cpl-*` human-realism stressors (unstacking, deal refusals,
    # input limits, ffa-raid/ffa adversarial chairs): a stress probe on the CPL
    # table, omitted from standard headers and never pooled into the ledger.
    "cpl_stressors": "",
}
#: ⭐ THE FIELD THE LEDGER'S GENES WERE MEASURED AGAINST, AND THE SECOND THING
#: STANDING BETWEEN IT AND A BATCH THAT PLAYED A DIFFERENT GAME.
#:
#: `FIELDLESS` above catches a contested board. This catches the other axis a
#: batch can differ on while matching every map leg: **the rung, and who
#: carries its handicap.**
#:
#: `data/difficulties.json` hands every rung above Prince a yield, experience
#: and free-unit bonus, and every rung below it hands the HUMAN an experience
#: bonus; a Prince table of our seats alone tilts neither way
#: (`Game::rung_yield_pct`). `gene_screen --handicap` then decides
#: who receives it, and its DEFAULT gives it to every major — our measured
#: seats included — which is symmetric and cancels. `--rivals firaxis-mix`
#: seats a fixed unmeasured opponent in one chair.
#:
#: Every one of those changes the field a gene's win rate is a statement about,
#: and none of them changes a single map leg, so without this check they read
#: `standard` and pool — re-pricing a hundred genes against a board none of
#: them was measured on. That is the exact sentence `FIELDLESS` was written
#: for; the rung had only a "read with care" comment.
#:
#: ⚠ Every existing source records none of these, and the one batch that
#: records a rung records `prince`, so nothing is reclassified: the defaults
#: here ARE the ledger's field. A batch that names something else is `legacy`
#: — history, refused at the write path unless deliberate — which is the
#: correct home for the Immortal/Deity test bed
#: (`--difficulty immortal --rivals firaxis-mix --handicap rivals`). It is
#: real evidence about a different field, not a column to average in.
#:
#: ⚠ `difficulty_rotate` is here too. A rotation draws a rung per game from the
#: seed, so unlike `victory_mask` — whose lanes are all live across the batch —
#: it makes the batch a MIXTURE of fields rather than the ledger's one.
DEPLOYMENT_FIELD = {
    "difficulty": "prince",
    "difficulty_rotate": "",
    "handicap": "",
    "rivals": "",
    "rival_chairs": 0,
}
#: ⭐ PROVENANCE RECORDED WHEN SET, AND NOT A SHAPE LEG. `gene_screen
#: --victory-mask rotate:N` closes N of the five real conditions per game from
#: the game's seed, score always on; `victories` in its header is still the
#: batch-level set (all six) and every lane is live across the batch, so the
#: batch is the standard shape and pools with the ledger. The mask is written
#: onto the source so a reader can see it, exactly as `FIELDLESS` is recorded
#: only when set, and `shape_of` never reads it.
#: `difficulty` / `difficulty_rotate` are the majors' rung (`--difficulty`,
#: `--difficulty-rotate king:1,emperor:2,immortal:1`), recorded the same way:
#: every screen before 2026-08-25 played the engine's Prince default and
#: wrote nothing, and a batch that names its rung says so on the source.
#: `rivals` is the rival mix (`--rivals firaxis-mix`): one chair per game
#: plays a fixed, unmeasured opponent. Recorded the same way.
#: `handicap` / `rival_chairs` (2026-09-08) say who played the rung's bonuses
#: and how many rival chairs a game seated (`--handicap rivals
#: --rival-chairs 5`: every measured seat exempt, five handicapped rivals —
#: the live seat's shape). Recorded the same way, and read with care: the
#: win column of such a source is a statement about the seat against
#: handicapped rivals, not the self-play column beside it (`column_estimate`).
#: `rival_rung` / `rival_pace` (2026-10-31) say how a `firaxis-faithful`
#: field was held down to the live one (`--rival-rung`, `--rival-pace`).
#: Recorded the same way: a calibrated field is a different opponent.
#: `table_mix` (operator, 2026-12-29) says the batch dealt some of its games the
#: ten-seat CPL table (`gene_screen --table-mix cpl:70,standard:30`). The map
#: legs go on describing its standard games. It stays `standard` shape, opens a
#: fresh reporting and evidence-floor epoch (`evidence_floor.contract_of`) so
#: ten-seat simultaneous league play is not diluted by six-seat Continents
#: history, and reads each batch's column against its own chance of a win
#: (`seats_per_game`).
RECORDED_WHEN_SET = ("victory_mask", "difficulty", "difficulty_rotate", "rivals",
                     "handicap", "rival_chairs", "player_contract", "target_mix",
                     "rival_rung", "rival_pace", "table_mix")
#: The profile keys recorded for every source, whether or not they match. The
#: draw `design` is recorded and NOT checked: it is how each seat's genome was
#: sampled (`independent` — every seat its own draw, the screen since
#: 2026-08-23 — or the earlier paired `foldover` / `prior`), not a leg of the
#: board, and the estimator reads every design the same way: seats with the
#: gene on against seats with it off.
PROFILE_KEYS = tuple(SCREEN) + ("design", "start_seed")
#: ⭐ THE BUILD A SOURCE WAS PLAYED BY, leg by leg — the keys
#: `src/bin/gene_screen.rs`'s `Build` writes into every header. Held together
#: with the Rust struct by `tools/test_genes.py`, so a field added on one
#: side and forgotten on the other fails a test instead of reaching the ledger.
BUILD_KEYS = ("commit", "commit_source", "dirty", "genes_sha256", "binary_sha256")
#: The same, for `Batch` — what the screen was launched to play.
BATCH_KEYS = ("target_games", "target_seats", "target_pairs", "target_comparisons",
              "seed_first", "seed_last")
#: Where the gene tags live, in the order `gene_screen`'s `gene_table()` builds
#: them: the registry, `src/ai/advanced/genes.rs`, read by `py` —
#: and, for a commit older than the registry (before 2026-08-23), the three
#: tables that preceded it.
GENE_TABLES = ((REGISTRY, "GENES", None),) + LEGACY_TABLES
#: The date the build stamp landed. A source written before it carries no
#: `build` block at all; see `build_state`.
FINGERPRINT_SINCE = "2026-08-23"
Z_BAR = 2.0
# The win column's scale. `DIFF_PLACES` is the recorded precision of the
# observational on/off difference and posterior, not a deployment threshold.
PER = 10_000
DIFF_PLACES = 6

#: ⭐ THE DEPLOYMENT GENOME FOLLOWS THE BATCH RULE (operator, 2026-08-25),
#: WITH THE OPERATOR'S PINS ABOVE IT (operator, 2026-08-26).
#: Every screenable gene's default is decided by the ranking's three batch
#: columns — *Last Batch*, *Prior Batch*, *Third Batch*: the ± wins per
#: 10,000 total seats each fixed reporting batch read for the gene, newest
#: first (`total_seat_batch_wins`) — through `batch_rule`, and by nothing
#: else except the operator's two hand-written lists,
#: `OPERATOR_DEFAULT_ON` and `OPERATOR_DEFAULT_OFF`.
#: `python3 tools/genes.py write` re-decides every unpinned default when
#: a batch enters; `check` refuses a ledger that still carries a gene the rule
#: says must leave the pool. Every default that is not a pin is changed by
#: playing more games.
DEPLOYMENT_POLICY = "batch-rule+operator-pins"
#: A reporting-only publication policy. The operator asked that a table
#: rotation retain the already selected genome; the batch rows remain evidence
#: but cannot silently flip treatments while a historical batch is published.
RETAINED_DEPLOYMENT_POLICY = "operator-retained-selection"
#: The operator's explicit selection rule for the retained deployment genome.
#: It is checked from the recorded reports in `tools/test_genes.py`, while the
#: retained policy keeps later evidence rotations from silently reselecting it.
#: The threshold is in the ranking's wins per 10,000 *total* seats, not the
#: pooled on/off percentage-point Diff. Each available batch is weighted by
#: its completed player seats, so a short batch cannot dominate the selection.
RETAINED_SELECTION_MIN_AVERAGE = 3
#: ⭐ HYSTERESIS (operator, 2026-09-09). #3236 flipped 32 defaults off and 20
#: on from ONE batch's reading — `bounded-recovery` left with verdict Helps,
#: P(>0) = 100%, pooled Diff +0.53 pp, readings −14 / +45 / +10. A gene that
#: is currently ON therefore stays on unless its weighted latest-three
#: average is STRICTLY BELOW this (the symmetric band); a gene currently OFF
#: turns on only STRICTLY ABOVE `RETAINED_SELECTION_MIN_AVERAGE`, unchanged.
#: "Currently on" is the `default_on` the previous published ledger recorded
#: (`rules.deployment_genome` of the ledger `write` reads as its prior state,
#: or of `--prior-ledger FILE`), and the ledger records the list it read as
#: `rules.prior_deployment_genome` so `check` reproduces the answer.
RETAINED_SELECTION_OFF_BELOW = -3
RETAINED_SELECTION_RULE = (
    "each gene's completed-total-seat-weighted average over its available readings "
    "from the latest three reporting batches, in wins per 10,000 total seats, decides "
    "it with hysteresis against the previous published selection "
    "(prior_deployment_genome): a gene currently off turns on only strictly above +3; "
    "a gene currently on stays on unless strictly below -3, and a gene currently on "
    "that no batch priced keeps its default; when multiple versions of one gene "
    "qualify, only the version with the higher such average ships (ties to the higher "
    "version); every other screenable gene is off"
)
#: ⭐ THE OPERATOR'S PINS. The explicit 2026-08-31 selection contains no
#: exceptions: every deployed gene must earn its place from the three latest
#: batches, so this list stays empty.
OPERATOR_DEFAULT_ON = ()

#: A pin over a gene no batch has priced is still represented for historical
#: ledgers. The current selection deliberately has no such override.
def pinned_before_pricing(rules: dict) -> tuple[str, ...]:
    """The operator's pins that no reporting batch has priced yet, sorted.

    Derived from the ledger the caller is judging — never a list kept beside
    it, which is a second copy of the same fact and goes stale exactly when it
    matters (see the warning above).
    """
    columns = rules.get("batch_columns") or {}
    return tuple(sorted(tag for tag in (rules.get("operator_default_on") or ())
                        if tag not in columns))

#: ⭐ THE OPERATOR'S HOLDS (operator, 2026-11-28, verbatim: *"turn off all genes
#: with win rate diff <-0.2pp"*, then *"and everything less than 20% sure it
#: helps"*). Every gene the deployment genome carried whose ranking *Diff*
#: (`pooled_win_diff_pp`) was below -0.2 pp or whose *P(>0)* (`posterior_of`)
#: was below 20% on the ranking published at f5903bb3d0 — 68 genes; each one
#: under 20% was also below -0.2 pp. A hold ships off whatever the retained
#: selection reads, so a later batch cannot turn one back on: take a name out of
#: this list to let the evidence decide it again.
#:
#: ⭐ SIX RELEASED (operator, 2026-12-03: *"which did we drop in mistake? Bring
#: back the best of the best"*). The cut read three batches (2026-11-23..27,
#: 36,468 seats). On the next three (2026-11-27..12-01, 36,792 seats, none of
#: them in the cut's reading) the 68 held genes' mean Diff went from -0.49 pp to
#: +0.00 pp, and 49 of them no longer met the cut's own rule, so the cut carried
#: no signal. The six taken out read P(>0) of 90% or more and Diff of +0.46 pp or
#: more on those three batches: `anvil`, `doomed-blow-veto`,
#: `housing-bound-city-builds-its-granary`, `industry-before-the-army-2`,
#: `strategic-deposit-prey`, `walls-release-the-one-blow`. Releasing a hold turns
#: nothing on: the retained selection stays as it is and the next reselection
#: reads them like any other gene.
#:
#: ⭐ `settle-sooner` RELEASED (operator, 2026-12-24, asked whether to take it
#: off this list: *"yes"*; confirmed 2026-12-28 with the Deity games below in
#: hand). The evidence floor decides about it now like about any other gene, and
#: on the day it was released it left it off: over the newest 20 reports its
#: reading is z +1.84 after the compute charge, against a bar of 2. It had been
#: +7.02 on 2026-12-24, and has been smaller in every twenty reports since.
#: At Deity it does nothing that shows. #8875 had taken it off the live list for
#: its score share (z -2.64 in a 48-map 12-gene screen), which 300-map
#: single-gene screens against `rhai-5-live` before and after #9610 did not
#: repeat, and in 1,280 whole games wins moved by -0.2 points (95%: -3.2 to
#: +2.7). See #9109.
#: Keep the old no-launch workaround out of deployed play. The Civ VI
#: controller has supported strikes since #4905. A later batch (#5617)
#: selected the workaround again, blocking every nuclear project even
#: when the player had a launcher in range.
OPERATOR_DEFAULT_OFF = (
    "band-plays-what-it-can-reach",
    "barbarian-bargain",
    "blind-objective-strength",
    "bombers-fly-on-a-small-stock",
    "bombers-open-the-siege-walls",
    "breaker-to-the-fastest",
    "builder-supply-floor",
    "capital-campaign-router",
    "capital-prey-opens-a-front-2",
    "chain-payback-window",
    "commercial-hub-and-traders",
    "counterweight-from-the-first-convert",
    "culture-seat-allies",
    "domination-ignores-city-states",
    "first-builder-reserve-2",
    "founder-defends-its-cities",
    "founder-keeps-two-sources",
    "lane-great-people",
    "launcher-war-fights-the-faster-racer",
    "launcher-war-ignores-the-edge",
    "naval-recon-2",
    "naval-threat-triage",
    "never-an-empty-queue-2",
    "nuclear-goal-needs-a-launcher",
    "plant-reads-the-grid",
    "prod-tiles-call-the-builders",
    "quest-production",
    "quest-trade-route",
    "raid-pillage-prizes",
    "ranged-hp-reserve",
    "recovery-keeps-a-winning-war",
    "recovery-needs-the-deficit",
    "research-alliance-first",
    "settler-before-the-navy",
    "settler-walk-deadline",
    "siege-is-progress-3",
    "siege-needs-a-breaker",
    "siege-target-needs-a-road",
    "siege-train",
    "tower-assault",
    "trade-production-to-launch",
    "walls-after-districts",
    "war-economy",
    "war-raids-the-pads",
)

#: A gene is named by at most one of the two lists — the pair is one selection,
#: not a precedence puzzle, so an overlap is a mistake rather than a rule to
#: resolve.
_PINNED_BOTH_WAYS = sorted(set(OPERATOR_DEFAULT_ON) & set(OPERATOR_DEFAULT_OFF))
if _PINNED_BOTH_WAYS:
    raise SystemExit("genes: " + ", ".join(_PINNED_BOTH_WAYS) + " is named both on and "
                     "off by the operator; a gene belongs to one list")
#: The rule reads at most this many batches — the ranking's three columns.
BATCH_RULE_WINDOW = 3
#: A gene whose batches are not all positive ships only when their mean
#: exceeds this many wins per 10,000 total seats.
BATCH_RULE_AVERAGE = 7
#: A gene reading below this in every one of three batches leaves the pool.
BATCH_RULE_REMOVE_BELOW = -10
#: Which source shapes the published posterior pools. Both today, because every
#: source is `legacy`; the moment a `standard` source lands this is the dial
#: that says whether the deployment shape is pooled with the retired one or
#: reads alone. `GENE_HEURISTIC_RANKING.md` prints all three scopes side by
#: side so the choice is made on the numbers.
POSTERIOR_SHAPES = ("standard", "legacy")
#: A two-sided 95% interval, and the standard normal's own constant.
Z95 = 1.959963984540054
#: A two-sided 5% test reaches 80% power at 1.96 + 0.84 standard errors.
#: `tools/genes.py` prints each screen's band from it.
POWER_80 = 2.8


def axis_verdict(win_z: float, share_z: float) -> str:
    """One screen's verdict from its two z scores."""
    helps = (win_z >= Z_BAR and share_z > -Z_BAR) or (share_z >= Z_BAR and win_z > -Z_BAR)
    hurts = (win_z <= -Z_BAR and share_z < Z_BAR) or (share_z <= -Z_BAR and win_z < Z_BAR)
    if helps and not hurts:
        return "helps"
    if hurts and not helps:
        return "hurts"
    return "unresolved"


def axes_conflict(win_z: float, share_z: float) -> bool:
    return (win_z >= Z_BAR and share_z <= -Z_BAR) or (share_z >= Z_BAR and win_z <= -Z_BAR)


def seats_per_game(data: dict) -> float:
    """The seats that shared each win of one source, whose inverse is chance.

    The table's players; over the two tables of a mixed batch, its seats among
    its games (8.8 at seventy ten-seat games in a hundred)."""
    profile = data.get("profile", {})
    games = int(data.get("games") or 0)
    if profile.get("table_mix") and games:
        return int(data["seats"]) / games
    return int(profile.get("players") or 0)


def wins_per_10k(win_rate: float, players: float) -> int:
    """One screen's win column: wins added per 10,000 on-arm seats at this
    measured on-rate. A seat wins 1-in-`players` by chance (1-in-6 when a fixture does
    not say), so the column is how far above or below that the gene's on arm
    landed. `tools/genes.py` imports this, so the table's
    printed column and the ledger's evidence record are one arithmetic."""
    chance = 1.0 / players if players else 1.0 / 6.0
    return round((win_rate - chance) * PER)


def player_epoch(profile: dict) -> tuple | None:
    """Legacy files retain their historical arithmetic; new contracts do not pool with it."""
    if not profile.get("player_contract"):
        return None
    return evidence_floor.contract_of(profile)


def current_player_evidence(history: list[dict]) -> list[dict]:
    epoch = next((row["player_epoch"] for row in reversed(history)
                  if row.get("player_epoch") is not None), None)
    return [row for row in history if row.get("player_epoch") == epoch]


def pooled_win_rates(history: list[dict]) -> tuple[float, float]:
    """The on-arm-seat-weighted on and off win rates across every screen that priced
    the gene — `GENE_HEURISTIC_RANKING.md`'s two *Total* columns. Each entry
    carries `win_on`/`win_off` and the seat observations behind each arm.
    `tools/genes.py` imports this, so the printed totals and
    the ledger's published *Diff* are one arithmetic."""
    history = current_player_evidence(history)
    on_seats = sum(m["n_on"] for m in history)
    off_seats = sum(m["n_off"] for m in history)
    on = sum(m["win_on"] * m["n_on"] for m in history) / on_seats
    off = sum(m["win_off"] * m["n_off"] for m in history) / off_seats
    return on, off


def pooled_win_diff_pp(history: list[dict]) -> float:
    """The ranking's *Diff*: the pooled on rate minus the pooled off rate, in
    percentage points, rounded to what the ledger records. This is the **whole**
    on-off difference, twice the scale of a win column beside it."""
    on, off = pooled_win_rates(history)
    return round(100 * (on - off), DIFF_PLACES)


# ---------------------------------------------------------------------------
# The precision-weighted posterior.
#
# ★★★★ A POOLED ESTIMATE IS EVIDENCE, NOT A DEPLOYMENT RULE. What follows
# prices a gene the way the evidence arrives: each screen's own estimate,
# weighted by its own precision, with disagreement between screens carried in
# the interval instead of assumed away. The result informs an explicit
# operator selection; it never selects one by itself.
# ---------------------------------------------------------------------------


def column_estimate(win_delta_pp: float) -> float:
    """One screen's on-off difference, on the win column's own scale.

    A foldover holds the two arms symmetric about chance, so the column
    `(win_on - chance) * PER` is exactly **half** the on-off difference. This
    is that half, unrounded, and it is the quantity `win_se_pp` measures the
    error of - so `column_estimate / column_se` reproduces the screen's own
    `win_z` exactly.

    ⚠ The two coincide only while the arms are symmetric, which every
    all-seats foldover source in the ledger is. The one exception is the
    single-seat four-player probe `2026-08-20-s2`, whose treated seat sits
    860 wins/10k below chance in BOTH arms: there the printed column is a
    statement about the seat and the difference is the statement about the
    gene. The posterior reads the difference, because that is what the
    screen's standard error belongs to."""
    return win_delta_pp * PER / 200.0


def column_se(win_se_pp: float) -> float:
    """One `wins_per_10k` column's standard error, in the column's own units.

    A screen reports `win_se_pp`: the error on the on-off **difference**, in
    percentage points. The column is half that difference and carries half
    its error. The two are not interchangeable, and quoting one against the
    other is not a rounding error: the +/-110/10k band #2266 called eight
    removals "inside" is the difference's band, twice the width of the column
    it was read against (#2300). It lives here beside the `wins_per_10k` it
    halves, so the printed band, the printed column and the evidence record
    stay one arithmetic;
    `tools/genes.py` imports it."""
    return win_se_pp * PER / 200.0


def normal_cdf(x: float) -> float:
    """The standard normal CDF, from the C library's `erf`."""
    return 0.5 * (1.0 + math.erf(x / math.sqrt(2.0)))


def normal_pdf(x: float) -> float:
    return math.exp(-0.5 * x * x) / math.sqrt(2.0 * math.pi)


def screen_readings(history: list[dict],
                    shapes: tuple[str, ...] | None = None) -> list[tuple[float, float]]:
    """Every screen's `(estimate, standard error)` in column units, for the
    entries that carry both. A source that recorded no `win_se_pp` cannot be
    weighted and is skipped rather than given a made-up precision. `shapes`
    restricts the pool to sources played at those shapes."""
    readings = []
    for measurement in history:
        if shapes is not None and measurement.get("shape") not in shapes:
            continue
        delta, se = measurement.get("win_delta_pp"), measurement.get("win_se_pp")
        if delta is None or se is None:
            continue
        delta, se = float(delta), float(se)
        if not (math.isfinite(delta) and math.isfinite(se)) or se <= 0:
            continue
        readings.append((column_estimate(delta), column_se(se)))
    return readings


def pooled_posterior(history: list[dict],
                     shapes: tuple[str, ...] | None = None) -> dict | None:
    """Pool every screen that priced a gene, weighted by its own precision.

    **Random effects, DerSimonian-Laird.** With `k` readings `yᵢ` carrying
    standard errors `sᵢ`:

        wᵢ  = 1 / sᵢ²                         inverse-variance weights
        ȳ   = Σ wᵢ yᵢ / Σ wᵢ                  the fixed-effect mean
        Q   = Σ wᵢ (yᵢ − ȳ)²                  the heterogeneity statistic
        C   = Σ wᵢ − Σ wᵢ² / Σ wᵢ
        τ²  = max(0, (Q − (k − 1)) / C)       between-screen variance
        wᵢ* = 1 / (sᵢ² + τ²)                  precision, heterogeneity included
        m   = Σ wᵢ* yᵢ / Σ wᵢ*                the pooled effect
        se  = sqrt(1 / Σ wᵢ*)

    `τ²` is the whole point of the random-effects form and the reason a fixed
    effect would be dishonest here. The screens differ in baseline, in build
    and in shape, so they are not `k` draws from one number; when they
    disagree by more than their errors allow, `Q` is large, `τ²` absorbs it
    and the interval widens. A fixed-effect pool would instead report a
    narrow interval around the average of two irreconcilable instruments.

    With one reading the pool IS that reading (`τ² = 0`, `Q = 0`) and all the
    work is done by the interval: a +30 from a screen resolving +/-64 and a
    +30 from one resolving +/-29 print the same point and utterly different
    `p_positive`.

    `shapes` pools only the sources played at those shapes. That is not a
    nicety: pooling a `standard` reading with a `legacy` one is exactly the
    case `τ²` is built to expose, and when the two instruments disagree by
    more than their errors allow the honest published answer is the two
    shapes apart, not one average of two worlds.

    Returns `None` when no reading carries an error. Units are the win
    column's: wins added per 10,000 on-arm seats."""
    readings = screen_readings(current_player_evidence(history), shapes)
    if not readings:
        return None
    k = len(readings)
    weights = [1.0 / (se * se) for _, se in readings]
    total = sum(weights)
    fixed = sum(w * y for w, (y, _) in zip(weights, readings)) / total
    q = sum(w * (y - fixed) ** 2 for w, (y, _) in zip(weights, readings))
    c = total - sum(w * w for w in weights) / total
    tau2 = max(0.0, (q - (k - 1)) / c) if c > 0 else 0.0
    adjusted = [1.0 / (se * se + tau2) for _, se in readings]
    total_adjusted = sum(adjusted)
    effect = sum(w * y for w, (y, _) in zip(adjusted, readings)) / total_adjusted
    se = math.sqrt(1.0 / total_adjusted)
    return {
        "screens": k,
        "effect": round(effect, DIFF_PLACES),
        "se": round(se, DIFF_PLACES),
        "lo": round(effect - Z95 * se, DIFF_PLACES),
        "hi": round(effect + Z95 * se, DIFF_PLACES),
        "p_positive": round(normal_cdf(effect / se), DIFF_PLACES),
        "tau": round(math.sqrt(tau2), DIFF_PLACES),
        "q": round(q, DIFF_PLACES),
        "fixed_effect": round(fixed, DIFF_PLACES),
    }


def posterior_call(effect: float | None, se: float | None) -> str:
    """`on` when the 95% interval lies wholly above zero, `off` when wholly
    below, `unresolved` when it straddles. This is an evidence reading for the
    ranking and boundary planner; it does not select deployment defaults."""
    if effect is None or se is None or se <= 0:
        return "unresolved"
    if effect - Z95 * se > 0:
        return "on"
    if effect + Z95 * se < 0:
        return "off"
    return "unresolved"


def batch_rule(columns) -> str:
    """⭐ THE BATCH RULE — the operator's words (2026-08-25) as a function.

    `columns` are one gene's batch readings newest first: the ± wins per
    10,000 total seats in the ranking's *Last*, *Prior* and *Third Batch*
    columns, `None` where that batch did not price the gene. The answer is
    `"on"`, `"off"` or `"remove"`, read over the batches that priced the gene:

    1. three batches all below `BATCH_RULE_REMOVE_BELOW` (−10) → `"remove"`:
       the gene leaves the gene pool;
    2. two or three batches negative → `"off"`;
    3. three batches all positive → `"on"`;
    4. three batches, exactly two positive, mean > `BATCH_RULE_AVERAGE` (7)
       → `"on"`;
    5. one or two batches, exactly one positive, mean > 7 → `"on"`;
    6. two batches, both positive → `"on"` — all of its batches are
       positive, which is how the operator's earlier two-column rule read;
    7. otherwise `"off"` — a gene no batch has priced is off, and a reading
       of exactly zero is neither positive nor negative.

    The mean is over the readings that exist, so a gene new to the pool is
    judged on the one or two it has."""
    read = [int(column) for column in list(columns)[:BATCH_RULE_WINDOW] if column is not None]
    if not read:
        return "off"
    positive = sum(1 for column in read if column > 0)
    negative = sum(1 for column in read if column < 0)
    mean = sum(read) / len(read)
    if len(read) == BATCH_RULE_WINDOW and all(column < BATCH_RULE_REMOVE_BELOW for column in read):
        return "remove"
    if negative >= 2:
        return "off"
    if len(read) == BATCH_RULE_WINDOW:
        if positive == BATCH_RULE_WINDOW:
            return "on"
        return "on" if positive == 2 and mean > BATCH_RULE_AVERAGE else "off"
    if len(read) == 2 and positive == 2:
        return "on"
    return "on" if positive == 1 and mean > BATCH_RULE_AVERAGE else "off"


def batch_columns(batches: list, tag: str) -> list:
    """One gene's batch readings, newest first, one per ranking column — the
    number `reporting_batch_cell` prints, `None` where the batch did not
    price the gene. `batches` are `load_reporting_batches` records (or `None`
    for an empty slot). Always `BATCH_RULE_WINDOW` long."""
    columns = [
        total_seat_batch_wins(batch["rows"][tag])
        if batch is not None and tag in batch["rows"] else None
        for batch in batches
    ]
    return (columns + [None] * BATCH_RULE_WINDOW)[:BATCH_RULE_WINDOW]


def retained_selection_average(columns: list[float | None],
                               weights: list[int | None]) -> float | None:
    """The completed-total-seat-weighted retained-selection mean.

    ``columns`` are the available per-batch wins per 10,000 total seats;
    ``weights`` are the corresponding completed player-seat counts. A gene
    added after an older reporting batch is judged from its one or two actual
    readings rather than being treated as a zero. A gene with no reading
    remains off.
    """
    readings = []
    for column, weight in zip(columns[:BATCH_RULE_WINDOW], weights[:BATCH_RULE_WINDOW]):
        if column is None:
            continue
        if weight is None or int(weight) <= 0:
            raise SystemExit("retained selection needs a positive completed-seat weight")
        readings.append((float(column), int(weight)))
    if not readings:
        return None
    total_weight = sum(weight for _, weight in readings)
    return sum(column * weight for column, weight in readings) / total_weight


def named_defaults(names: tuple[str, ...], pinnable: set[str], strict: bool,
                   what: str) -> tuple[str, ...]:
    """The tags of one operator list this ledger can name, sorted.

    `pinnable` is the tag set a pin may name — the screenable registry for
    real generation, and only the tags a fixture's own batches priced for a
    synthetic one, so the real pins do not leak into a fixture built over
    stand-in tags. `strict` is on for real generation (`filter_known`), where
    a pin naming a gene the registry does not screen is a hard error rather
    than a silent no-op."""
    named = tuple(sorted(tag for tag in names if tag in pinnable))
    if strict:
        unknown = sorted(set(names) - set(named))
        if unknown:
            raise SystemExit(
                f"genes: the operator's {what} name " + ", ".join(unknown)
                + ", which this registry does not screen; a pin is a gene's tag "
                  "(`python3 tools/genes.py list`)")
    return named


def operator_pins(pinnable: set[str], decisions: dict[str, str], strict: bool,
                  enforce_removals: bool = True) -> tuple[str, ...]:
    """⭐ THE OPERATOR'S PINS as this ledger will record them: the tags of
    `OPERATOR_DEFAULT_ON` this ledger can pin, sorted.

    `decisions` is the batch rule's answer for each priced tag. A pin over a
    gene the rule REMOVES from the pool is refused in either mode when the
    batch rule is authoritative: the pin decides a default, never whether the
    code exists. A reporting-only rotation retains the selected code instead,
    so its historical batch rows cannot cull it."""
    pins = named_defaults(OPERATOR_DEFAULT_ON, pinnable, strict, "pinned defaults")
    cut = [tag for tag in pins if decisions.get(tag) == "remove"]
    if cut and enforce_removals:
        raise SystemExit(
            "genes: the batch rule removes " + ", ".join(cut) + " from the gene pool "
            f"(below {BATCH_RULE_REMOVE_BELOW} wins/10k in all {BATCH_RULE_WINDOW} "
            "batches), and a pin cannot keep a gene the rule cuts; drop it from "
            "OPERATOR_DEFAULT_ON or cut the gene")
    return pins


def operator_holds(pinnable: set[str], strict: bool) -> tuple[str, ...]:
    """⭐ THE OPERATOR'S HOLDS as this ledger will record them: the tags of
    `OPERATOR_DEFAULT_OFF` this ledger can hold off, sorted.

    A hold needs no `decisions`: whatever the rule reads, the answer is off,
    and a gene the rule removes from the pool is off by both routes at once —
    the removal is still reported, and `check` still fails until the code is
    cut."""
    return named_defaults(OPERATOR_DEFAULT_OFF, pinnable, strict, "held-off defaults")


def retain_deployment_genome(retained: tuple[str, ...], *, allowed: set[str],
                             family_tags: list[str], wins_by_tag: dict[str, float],
                             pinned: tuple[str, ...],
                             held: tuple[str, ...] = ()) -> tuple[tuple[str, ...], dict[str, dict]]:
    """Keep an operator-selected genome stable while reporting rows rotate.

    A reporting batch describes a historical tournament. It may replace a
    display column, but it must not reinterpret a previously selected default
    set. Tags that have actually left the registry are omitted rather than
    carried into the generated table. A retained selection still has the same
    one-version-per-family invariant as the normal deployment genome.

    The operator's own two lists are the exception, and the only one: a `held`
    tag leaves the retained selection and a `pinned` tag joins it, because
    those are the operator selecting rather than a batch reinterpreting.
    """
    requested = (set(retained) | set(pinned)) - set(held)
    missing = sorted(requested - allowed)
    if missing:
        print("gene ledger: omitted retained defaults no longer in the registry: "
              + ", ".join(missing), file=sys.stderr)
    selected = tuple(sorted(requested & allowed))
    for family in families_of(family_tags):
        shipped = [tag for tag in family if tag in selected]
        if len(shipped) > 1:
            raise SystemExit(
                f"genes: retained deployment selection has multiple versions of {family[0]} on: "
                + ", ".join(shipped))
    # With at most one retained version per family, the resolver keeps the
    # exact selection and only supplies the normal audit record for the table.
    return resolve_family_heads(selected, family_tags, wins_by_tag)


def direct_arm_constant(sources: list[dict]) -> tuple[float, str] | None:
    """`column_se x sqrt(seat pairs)` for a **single-gene direct arm**, taken
    from the widest arm the repository has actually run at the screen's player
    count, with the file it came from.

    Discovered, never assumed. A direct arm's precision is a fact about the
    gene it flips - `s7`'s `idle-faith-patronage` rarely fires and cancels
    3.32x, `h1`'s `holy-lane-parity` changes nearly every game and cancels
    1.28x (#2302) - so a single number cannot be right for every gene. The
    **widest** measured arm is the conservative end, and it is what
    `--boundary` sizes the next round from: a rarely-firing gene will do
    better than this estimate, never worse.

    `sources` are the ledger's recorded source entries, each with the loaded
    analysis under `"analysis"`."""
    best = None
    for source in sources:
        data = source["analysis"]
        genes = data.get("genes", [])
        if len(genes) != 1:
            continue
        if int(data.get("profile", {}).get("players") or 0) != SCREEN["players"]:
            continue
        se = genes[0].get("win_se_pp")
        pairs = seat_pairs(source_seats(data))
        if se is None or pairs <= 0:
            continue
        constant = column_se(float(se)) * math.sqrt(pairs)
        if best is None or constant > best[0]:
            best = (constant, source["name"])
    return best


def arm_pairs_to_resolve(effect: float, se: float, constant: float) -> int | None:
    """Seat pairs a single-gene direct arm needs before the combined interval
    excludes zero, **if the arm reads the gene's current pooled effect**.

    Combining a reading of precision `1/a²` with the posterior's `1/se²` gives
    `se'² = 1 / (1/se² + 1/a²)`, and the interval clears zero when
    `|m| > Z95 * se'`. Solving for the arm's variance and substituting
    `a = constant / sqrt(N)`:

        N > constant² * ((Z95 / |m|)² − 1 / se²)

    `0` means the posterior already resolves it and `None` a gene whose
    effect is exactly zero, which no finite arm resolves. The figure is a
    planning number and not a promise: it assumes the arm reproduces the
    current mean, which is the assumption an operator is making anyway when
    they decide a gene is worth another run."""
    if effect == 0 or se <= 0:
        return None
    remaining = (Z95 / abs(effect)) ** 2 - 1.0 / (se * se)
    if remaining <= 0:
        return 0
    return math.ceil(constant * constant * remaining)


def arm_information_value(effect: float, se: float, arm_se: float,
                          deployed: bool) -> float:
    """What one direct arm buys, in wins per 10,000 on-arm seats.

    The expected value of sample information, against **the gene's shipped
    state** rather than against the posterior's own preference. Ship-on is
    worth `θ` and ship-off is worth `0`, so with the arm's reading `x` the
    best post-arm choice is worth `max(E[θ|x], 0)`; the posterior mean after
    the arm is itself normal, `m' ~ N(m, σ²)` with `σ = se² / sqrt(se² + a²)`,
    and for a normal that expectation is closed form:

        EVSI = m·Φ(m/σ) + σ·φ(m/σ) − (m if the gene ships on else 0)

    Reading it against the shipped state is what makes the number answer the
    operator's question. A gene the posterior likes and the genome already
    plays has little to buy - only what a later batch might move. A gene the
    posterior likes that the batch rule holds **off** has the whole
    effect to buy, and those are exactly the rows `--boundary` puts at the top."""
    variance = se * se
    sigma = variance / math.sqrt(variance + arm_se * arm_se)
    if sigma <= 0:
        return 0.0
    standardised = effect / sigma
    best = effect * normal_cdf(standardised) + sigma * normal_pdf(standardised)
    return best - (effect if deployed else 0.0)


#: The operator wrote this heading and column legend by hand on 2026-08-25
#: (GitHub commits 9ad09f7d, 128cabad, 76f50229, fb64960c), renaming the file
#: to `GENE_HEURISTIC_RANKING.md` in the same stroke. The generator reproduces
#: it verbatim so that `write` never overwrites the operator's text and
#: `check` is comparing like with like. Edit here, not in the rendered file.
#: The title's "Prince Self-Play" and the warning under it (2026-11-27) say
#: which field every column played, so nobody reads a column as evidence
#: against the Firaxis Deity AI; `tools/test_sim_live_calibration.py` fails
#: when a reporting batch plays another field and the words go stale.
RANKING_HEADING = [
    "## A Ranking of all Gene Heuristics by On/Off Win Rate Difference in Prince Self-Play Tournaments",
    "- ⚠ **Prince self-play, not Deity evidence.** Every batch below is six CIVVIS seats "
    "playing each other at Prince, where such a table hands no seat anything "
    "and no Firaxis AI sits at the table. The live seat is one CIVVIS agent against five "
    "Firaxis AIs at Deity. A gene's figures here say how it does against other CIVVIS agents, "
    "not against the Firaxis AI (`docs/GENE_SCREEN.md`, \"What the screen measures\").",
    "- Ranking",
    "- Gene Name",
    "- A short Gene Description",
    "- The highest performing version of the gene — which is also the default "
    "version if the gene defaults \"on\" — and how many versions of it exist, "
    "as best | total (`2 | 3` is three versions, the second is best)",
    "- Default \"on\" of \"off\". Default \"on\" genes are a part of the best CIVVIS genome.",
    "- Estimated probability that this gene is beneficial to CIVVIS's performance",
    "- (3 cols) win rate from the last tournament / prior tournament / tournament "
    "prior to that, scaled to n=10k total seats (n=actual number of seats listed too)",
    "- Total recorded win rate when gene is on",
    "- Total recorded win rate when gene is off",
    "- [Sort key] Difference between the previous 2 cols",
    "- Estimated change to compute cost when gene is \"on\"",
    "- Estimated change to time cost when gene is \"on\"",
    "",
]


def profile_of(data: dict) -> dict:
    """The recorded profile of one analysis file, every key the screen names.

    Older analyses predate a flag and simply omit it; the header's own defaults
    are what that absence meant, so they are filled in here rather than read as
    a mismatch that never happened."""
    raw = data.get("profile", {})
    profile = {key: raw.get(key) for key in PROFILE_KEYS}
    if profile["victories"] in (None, ""):
        profile["victories"] = SCREEN["victories"]
    if profile["design"] is None:
        profile["design"] = "foldover"
    for key in ("all_seats", "randomize_civs"):
        if profile[key] is None:
            profile[key] = False
    # A contested board announces itself; a fieldless one says nothing, which
    # is exactly what its absence has always meant. Recording the leg only when
    # it is set keeps every record written before the leg existed byte-stable.
    for key, fieldless in FIELDLESS.items():
        value = raw.get(key)
        if value is not None and value != fieldless:
            profile[key] = value
    for key in RECORDED_WHEN_SET:
        if raw.get(key):
            profile[key] = raw[key]
    return profile


def shape_of(profile: dict) -> str:
    """`standard` when every leg of the screen matches, else `legacy`.

    A legacy source is history, not a second regime: the Pangaea screens that
    the deployment genome currently stands on. New ones are refused at the
    write path (`--legacy-shape` to record one deliberately), so the ledger
    cannot quietly acquire a second shape.

    ⚠ `FIELDLESS` is checked beside `SCREEN` and is the only thing standing
    between the ledger and a contested-field batch, which matches every map leg
    the screen has.

    ⚠ The rung and who carries its handicap are deliberately NOT legs here:
    the ladder plays Emperor and above and a screen may follow it without the
    ledger holding two worlds. What that costs is that two columns can play
    different fields and still pool, which `field_of` and `field_drift` below
    make impossible to do silently."""
    expected = dict(FIELDLESS)
    if profile.get("player_contract") == "observed-player-v1":
        expected["native_competitions"] = True
    if any(profile.get(k, FIELDLESS[k]) != v for k, v in expected.items()):
        return "legacy"
    return "standard" if all(profile.get(k) == v for k, v in SCREEN.items()) else "legacy"


def shape_gap(profile: dict) -> str:
    """The legs that differ from the screen, for the refusal message."""
    expected = {**SCREEN, **FIELDLESS}
    if profile.get("player_contract") == "observed-player-v1":
        expected["native_competitions"] = True
    return ", ".join(
        f"{key}={profile.get(key, fieldless)!r} (screen: {fieldless!r})"
        for key, fieldless in expected.items()
        if profile.get(key, FIELDLESS.get(key, fieldless)) != fieldless
    )


def gene_tags_from_sources(read) -> list[str]:
    """The gene tags a `gene_screen` binary compiles in, in header order, from
    the registry `read(path)` supplies — `screenable_tags_from`,
    which also reads the three tables a pre-2026-08-23 commit had instead.
    `gene_screen.rs`'s
    `the_gene_table_is_exactly_what_the_ledger_re_derives_from_the_tables`
    holds this rule against the compiled table itself."""
    return screenable_tags_from(read)


def gene_tags_at(commit: str) -> list[str] | None:
    """The gene tags at `commit`, or `None` when this clone cannot reach it.

    ⚠ `None` is not a pass. A commit the clone has never fetched is a claim
    nobody here can check, and `build_gap` refuses it as such — a shallow
    checkout must fetch the revision, not shrug at it."""
    def read(path: str) -> str:
        shown = subprocess.run(
            ["git", "-C", str(ROOT), "show", f"{commit}:{path}"],
            capture_output=True, text=True, check=False)
        if shown.returncode != 0:
            raise LookupError(path)
        return shown.stdout
    try:
        return gene_tags_from_sources(read)
    except (LookupError, ValueError, IndexError):
        return None


@functools.lru_cache(maxsize=None)
def _gene_tags_in_the_working_tree() -> tuple[str, ...]:
    return tuple(gene_tags_from_sources(lambda path: (ROOT / path).read_text()))


def gene_tags_now() -> list[str]:
    """The gene tags in the working tree — the code a ledger written here
    would ship.

    Cached as `genes()` is: the registry does not change within one process
    (`write` rewrites only the verdict block, never a row), and each call
    returns a fresh list. Uncached, `build_gap` re-scraped the 2.7 MB
    `genes.rs` once per priced tag: 3,123 scrapes, 88 of the 98 s a `check`
    took on 2026-11-23, which ran the policy job's tooling tests past its
    10-minute limit."""
    return list(_gene_tags_in_the_working_tree())


def gene_set_fingerprint(tags) -> str:
    """The gene set, hashed: sha256 over the tags in order, one per line, each
    newline-terminated. `gene_screen.rs`'s `gene_set_fingerprint` builds the
    same string from the table it compiled in."""
    return hashlib.sha256("".join(f"{tag}\n" for tag in tags).encode()).hexdigest()


def source_seats(data: dict) -> int:
    """The seat observations one analysis rests on.

    ⭐ THE UNIT IS THE SEAT: one major seat in one game, carrying a genome and
    an outcome. A screen written since 2026-08-23 says `seats` outright. The
    paired designs before it counted `complete_pairs` — matched comparisons of
    one on-seat against one off-seat — and each of those is two seats."""
    if data.get("seats") is not None:
        return int(data["seats"])
    return 2 * int(data.get("complete_pairs", 0))


def gene_seats(gene: dict) -> int:
    """The seats behind one gene's row, by the same rule as `source_seats`."""
    if gene.get("seats") is not None:
        return int(gene["seats"])
    return 2 * int(gene["pairs"])


def seat_pairs(seats: int) -> int:
    """Seats as the matched-comparison currency the ranking's bands and the
    direct-arm sizing are still stated in: two seats make one on/off
    comparison. Kept until the ranking speaks in seats too."""
    return seats // 2


def build_of(data: dict) -> dict:
    """The build block a source recorded, with every key the stamp names.

    An empty dict means the file predates the stamp; see `build_state`."""
    raw = (data.get("profile") or {}).get("build") or {}
    return {key: raw.get(key) for key in BUILD_KEYS} if raw else {}


def batch_of(data: dict) -> dict:
    """What the source pre-registered, and what it actually played, in seats.

    A screen since 2026-08-23 declares `target_seats`; the paired designs
    declared `target_comparisons`, two seats each."""
    raw = data.get("batch") or {}
    if raw.get("target_seats") is not None:
        target = int(raw["target_seats"])
    elif raw.get("target_comparisons") is not None:
        target = 2 * int(raw["target_comparisons"])
    else:
        target = None
    complete = source_seats(data)
    return {
        "target_seats": target,
        "complete_seats": complete,
        "partial": None if not target else complete < target,
    }


def build_state(data: dict) -> str:
    """`pre-fingerprint` for a source written before the build stamp existed,
    else `stamped`.

    ⚠ GRANDFATHERED IS NOT SILENT. The twenty sources recorded before
    2026-08-23 carry no build block and cannot acquire one — the games are
    played — so they are kept as history and *named* `pre-fingerprint`
    everywhere the ledger prints or records them. What must never happen is a
    new screen entering unmarked: `gene_screen` always writes the block now, so
    the absence of one is a fact about the file's age, and a stamped source
    that fails its check is refused rather than downgraded to history."""
    return "pre-fingerprint" if not build_of(data) else "stamped"


def build_gap(data: dict, name: str, tags_at=None, tags_now=None) -> str:
    """Why this source cannot be trusted to have played the code it names, or
    `""` when it can.

    ⚠⚠ THE GENE SET IS THE LOAD-BEARING CHECK, and it is checked in BOTH
    directions. A source that prices a gene absent at the commit it claims is
    pricing code that commit does not have; a source missing a gene that
    commit does have is what an unmeasured gene quietly looks like. Both have
    happened here: P10 published a `holy-lane-parity` column after the cull
    that deleted it (#2266, #2299, #2307), and on 2026-08-23 a sibling change
    was minutes from culling a gene while the first standard-shape screen was
    re-pricing it."""
    tags_at = tags_at or gene_tags_at
    tags_now = tags_now or gene_tags_now
    build = build_of(data)
    if not build:
        return ""
    if not build.get("genes_sha256"):
        return (f"{name} carries a build block with no gene-set fingerprint, so nothing "
                "about the code it played can be checked")
    priced = [gene["tag"] for gene in data.get("genes", [])]
    compiled = list((data.get("profile") or {}).get("genes") or [])
    if gene_set_fingerprint(compiled) != build["genes_sha256"]:
        return (f"{name}'s recorded gene-set fingerprint does not describe its own header: "
                f"{len(compiled)} gene tags hash to {gene_set_fingerprint(compiled)[:12]}, "
                f"the file claims {build['genes_sha256'][:12]}. The artefact has been edited.")
    if build.get("dirty"):
        return (f"{name} was played by a binary built from a DIRTY tree at "
                f"{str(build.get('commit'))[:12]}: the code that played the games is not "
                "recoverable from any revision")
    commit = build.get("commit") or ""
    if not commit:
        return (f"{name} names no commit ({build.get('commit_source')}), so the code it "
                "played cannot be identified. Rebuild, or launch with CIVVIS_COMMIT set.")
    at_commit = tags_at(commit)
    if at_commit is None:
        return (f"{name} claims commit {commit[:12]}, which this clone cannot read. "
                f"Fetch that revision (`git fetch origin {commit}`) before recording it.")
    if gene_set_fingerprint(at_commit) != build["genes_sha256"]:
        extra = [tag for tag in compiled if tag not in set(at_commit)]
        missing = [tag for tag in at_commit if tag not in set(compiled)]
        detail = "; ".join(filter(None, [
            f"priced here but absent at {commit[:12]}: " + ", ".join(extra) if extra else "",
            f"present at {commit[:12]} but never compiled in: " + ", ".join(missing)
            if missing else "",
            "same tags in a different order" if not extra and not missing else "",
        ]))
        return (f"{name} was NOT played by the code at the commit it names "
                f"({commit[:12]}) — {detail}")
    now = set(tags_now())
    gone = [tag for tag in priced if tag not in now]
    if gone:
        return (f"{name} prices {len(gone)} gene(s) this repository no longer registers: "
                + ", ".join(sorted(gone))
                + ". The screen is real; the code it measured is gone. Restore the genes or "
                  "record the source deliberately.")
    return ""


@functools.lru_cache(maxsize=None)
def load_source(path: Path) -> dict:
    """Cached: every caller only reads keys out of the returned dict (via
    `.get`/`[...]`), never assigns into it, so one parse per distinct path is
    safe to share across the whole process. A `check` run's ledger sources
    and reporting batches are each loaded from several call sites; before
    this cache, `genes()` (a related hot path) alone cost 3 s of re-parsing
    on 549 calls."""
    data = json.loads(path.read_text())
    if data.get("kind") != "gene_screen_analysis":
        raise SystemExit(f"{path}: not a gene_screen --analyze --json output")
    return data


REPORTING_BATCH_LABELS = ("Last Batch", "Prior Batch", "Third Batch")
CONTINUOUS_BATCH_TIMING_SCHEMA = "continuous_batch_timing/v1"


def continuous_batch_timing_of(data: dict) -> dict | None:
    """Validate scheduler-owned whole-batch timing on a report artifact.

    Analyzer artifacts are intentionally silent about wall-clock duration: a
    continuous batch can contain resumed, non-overlapping segments.  The
    scheduler stamps the *published copy* with the one interval the table
    needs.  Historical reports predate that stamp and remain honest rather
    than receiving a reconstructed rate from rows or file timestamps.
    """
    raw = data.get("continuous_batch_timing")
    if raw is None:
        return None
    if not isinstance(raw, dict):
        raise SystemExit("continuous_batch_timing must be an object")
    if raw.get("schema") != CONTINUOUS_BATCH_TIMING_SCHEMA:
        raise SystemExit(
            "continuous_batch_timing has unknown schema "
            f"{raw.get('schema')!r}; expected {CONTINUOUS_BATCH_TIMING_SCHEMA}")

    def timestamp(key: str) -> dt.datetime:
        value = raw.get(key)
        if not isinstance(value, str) or not value:
            raise SystemExit(f"continuous_batch_timing.{key} must be a UTC timestamp")
        try:
            parsed = dt.datetime.fromisoformat(value.replace("Z", "+00:00"))
        except ValueError as error:
            raise SystemExit(
                f"continuous_batch_timing.{key} is not ISO-8601: {value!r}") from error
        if parsed.tzinfo is None:
            raise SystemExit(
                f"continuous_batch_timing.{key} must name its timezone: {value!r}")
        return parsed.astimezone(dt.timezone.utc)

    completed_games = raw.get("completed_games")
    elapsed_seconds = raw.get("elapsed_seconds")
    if (isinstance(completed_games, bool) or not isinstance(completed_games, int)
            or completed_games < 1):
        raise SystemExit("continuous_batch_timing.completed_games must be a positive integer")
    if (isinstance(elapsed_seconds, bool) or not isinstance(elapsed_seconds, int)
            or elapsed_seconds < 1):
        raise SystemExit("continuous_batch_timing.elapsed_seconds must be a positive integer")
    games = data.get("games")
    if isinstance(games, bool) or not isinstance(games, int) or games != completed_games:
        raise SystemExit(
            "continuous_batch_timing.completed_games must exactly match analysis games")
    started = timestamp("started_at")
    completed = timestamp("completed_at")
    if int((completed - started).total_seconds()) != elapsed_seconds:
        raise SystemExit(
            "continuous_batch_timing.elapsed_seconds does not match its start/end interval")
    return {
        "schema": CONTINUOUS_BATCH_TIMING_SCHEMA,
        "started_at": raw["started_at"],
        "completed_at": raw["completed_at"],
        "elapsed_seconds": elapsed_seconds,
        "completed_games": completed_games,
    }


def source_record(path: Path, data: dict) -> dict:
    """The immutable metadata one analysis contributes to a record.

    Deployment sources and reporting-only batches have the same provenance
    contract.  They differ only in whether their rows are allowed to change
    the deployment ledger, so keep their identity, seat count and build stamp
    in one byte-stable shape.
    """
    profile = profile_of(data)
    entry = {
        "path": str(path.relative_to(ROOT)) if path.is_relative_to(ROOT) else str(path),
        "shape": shape_of(profile),
        "seats": source_seats(data),
        "complete_pairs": seat_pairs(source_seats(data)),
        "family_wise_z": round(float(data.get("family_wise_z", 0.0)), 3),
        "profile": profile,
    }
    if data.get("games") is not None:
        entry["games"] = int(data["games"])
    timing = continuous_batch_timing_of(data)
    if timing is not None:
        entry["continuous_batch_timing"] = timing
    build = build_of(data)
    if build:
        entry["build"] = build
    batch = batch_of(data)
    if batch["target_seats"] is not None:
        entry["batch"] = batch
    return entry


def reporting_batches_from_ledger(ledger: dict) -> list[Path]:
    """The newest-first, fixed display batches the ranking shows.

    A batch normally stays report-only while its result is reviewed.  After an
    explicit promotion it may also be an authoritative ``sources`` entry; it
    remains here so the table keeps the same three chronological columns.
    Provenance is always re-read by ``check`` so a table cannot quietly point
    at a different artifact.
    """
    raw = ledger.get("reporting_batches", [])
    if not isinstance(raw, list):
        raise SystemExit("gene ledger reporting_batches must be a list")
    if len(raw) > len(REPORTING_BATCH_LABELS):
        raise SystemExit(
            f"gene ledger has {len(raw)} reporting batches; the ranking has "
            f"only {len(REPORTING_BATCH_LABELS)} batch columns"
        )
    paths = []
    for entry in raw:
        if not isinstance(entry, dict) or not entry.get("path"):
            raise SystemExit("every reporting batch must name its analysis path")
        path = (ROOT / str(entry["path"])).resolve()
        if path in paths:
            raise SystemExit(f"reporting batch appears twice: {path}")
        paths.append(path)
    return paths


def reporting_batch_notes_from_ledger(ledger: dict) -> dict[str, str]:
    """Recorded build exceptions for report-only batches, keyed by file name."""
    return {
        Path(batch["path"]).name: batch["unverified"]
        for batch in ledger.get("reporting_batches", [])
        if batch.get("unverified")
    }


def latest_reporting_batches(entered: list[Path], recorded: list[Path]) -> list[Path]:
    """Keep the newest three fixed display batches when a new one arrives.

    ``entered`` and ``recorded`` are both newest-first.  The ranking has exactly
    three fixed report columns, so a newly entered batch must evict the oldest
    recorded one rather than leaving four inputs for a three-column renderer.
    """
    return (entered + [path for path in recorded if path not in entered])[:
        len(REPORTING_BATCH_LABELS)
    ]


def reporting_contract(path: Path) -> tuple:
    """The player/visibility contract a reporting batch played under — the
    same three legs `load_reporting_batches` refuses to mix."""
    return evidence_floor.contract_of(load_source(path).get("profile", {}))


def same_reporting_epoch(entered: list[Path], recorded: list[Path]) -> list[Path]:
    """The recorded display batches that may share columns with ``entered``.

    A batch played under a new player/visibility contract starts a fresh
    reporting epoch: the recorded batches from the old contract leave the
    three display columns (they stay in the ledger's ``sources`` history)
    instead of making `load_reporting_batches` refuse the whole rotation.
    The first `observed-player-v1` batch (2026-10-09) could not be published
    at all before this, because every recorded column predated #3386."""
    if not entered:
        return recorded
    epoch = reporting_contract(entered[0])
    return [path for path in recorded if reporting_contract(path) == epoch]


def field_of(profile: dict) -> tuple:
    """The field a batch played: the rung, and who carried its handicap.

    Defaulted, so a header that records nothing reads as what its absence
    means — `gene_screen` omits each of these when it is at its default.
    """
    return tuple(
        (key, profile.get(key, default)) for key, default in DEPLOYMENT_FIELD.items()
    )


def field_name(field: tuple) -> str:
    """`prince, handicap all` — the legs that are set, for a message."""
    said = [
        f"{key}={value!r}"
        for key, value in field
        if value != DEPLOYMENT_FIELD[key]
    ]
    return ", ".join(said) if said else "the ledger's own field (prince, unhandicapped)"


def field_drift(records: list[dict]) -> dict[str, list[str]]:
    """Which reporting batches played which field, when more than one did.

    Empty when every column played the same game, which is the only state in
    which averaging them means anything.
    """
    seen: dict[str, list[str]] = {}
    for record in records:
        seen.setdefault(field_name(field_of(record.get("profile", {})))
                        , []).append(record.get("path", "?"))
    return seen if len(seen) > 1 else {}


def reporting_batch_records(paths: list[Path],
                            build_notes: dict[str, str] | None = None) -> list[dict]:
    """Validate and record fixed display-batch artifacts without pricing rules.

    A recorded exception follows the same explicit policy as an authoritative
    source's ``--unverified-build`` escape. It is never implicit: a new batch
    with a missing, dirty or unreadable build is refused unless its reason is
    saved beside the report in the ledger.
    """
    records = []
    for path in paths:
        data = load_source(path)
        gap = build_gap(data, path.name)
        reason = (build_notes or {}).get(path.name)
        if gap and not reason:
            raise SystemExit(
                gap + "\nA reporting batch must name the clean build it measured, or record "
                "an explicit reporting-build exception."
            )
        record = source_record(path, data)
        if record["profile"].get("cpl_stressors"):
            raise SystemExit(
                f"{path.name} was played under CPL human-realism stressors "
                f"(cpl_stressors={record['profile']['cpl_stressors']!r}): a stressor probe "
                "cannot enter reporting_batches."
            )
        if reason:
            record["unverified"] = reason
        records.append(record)
    # ⭐⭐ THE RANKING AVERAGES THESE THREE COLUMNS, SO THEY HAVE TO BE ONE GAME.
    #
    # The rung and who carries its handicap are deliberately not shape legs —
    # see `shape_of` — so the ladder can follow the deployment up without the
    # ledger holding two worlds. The cost of that decision is that two columns
    # CAN play different fields and still pool, and the weighted latest-three
    # average would then be a mixture nobody can see. `handicap`'s own note
    # asks a reader to "read with care"; this is what makes that possible.
    #
    # A rung batch is exactly the evidence the Emperor ladder needs, so this
    # never refuses one on its own — it refuses only the SILENT MIXTURE, and
    # the fix is to let the new field fill all three columns rather than to
    # average it against the old one.
    drift = field_drift(records)
    if drift:
        lines = "\n".join(
            f"  {name}: " + ", ".join(paths) for name, paths in sorted(drift.items())
        )
        raise SystemExit(
            "gene ledger: the three reporting columns did not play the same "
            "field, so their weighted average is a mixture of different games:"
            f"\n{lines}\n"
            "Every column the ranking averages must play one field. Either let "
            "the new field fill all three columns, or keep the columns on the "
            "field the ledger's genes were priced on."
        )
    return records


def measure_from(gene: dict, source_name: str) -> dict:
    seats = gene_seats(gene)
    measure = {
        "seats": seats,
        # ⚠ `pairs` is `seats // 2`: the matched-comparison currency the
        # ranking's bands, the Rust mirror and the direct-arm sizing still
        # speak. The seat is the unit; this is its translation.
        "pairs": seat_pairs(seats),
        "n_on": int(gene.get("n_on", seat_pairs(seats))),
        "n_off": int(gene.get("n_off", seat_pairs(seats))),
        "win_delta_pp": round(float(gene["win_delta_pp"]), 3),
        "win_z": round(float(gene["win_z"]), 3),
        "share_delta_pp": round(float(gene["share_delta_pp"]), 3),
        "share_z": round(float(gene["share_z"]), 3),
        "read": gene.get("read", ""),
        "source": source_name,
    }
    # Newer analyzer outputs retain three chronological, non-overlapping win
    # tranches. Keep them in the ledger JSON so a later drop decision can ask
    # whether its harm replicated, while older sources remain byte-for-byte
    # compatible and the generated Rust runtime table stays intentionally
    # focused on the pooled estimate.
    tranches = []
    for tranche in gene.get("win_tranches", []):
        tranche_seats = (int(tranche["seats"]) if tranche.get("seats") is not None
                         else 2 * int(tranche["pairs"]))
        recorded = {
            "position": str(tranche["position"]),
            "seats": tranche_seats,
            "pairs": seat_pairs(tranche_seats),
            "win_delta_pp": round(float(tranche["win_delta_pp"]), 3),
            "win_z": round(float(tranche["win_z"]), 3),
        }
        # Retain the standard error when emitted by the newer analyzer.  It
        # makes the independent-window confidence check auditable from the
        # ledger, while accepting prefeature JSON fixtures and old sources.
        if "win_se_pp" in tranche:
            recorded["win_se_pp"] = round(float(tranche["win_se_pp"]), 3)
        tranches.append(recorded)
    if tranches:
        measure["win_tranches"] = tranches
    return measure


def families_of(tags: list[str]) -> list[list[str]]:
    """⭐ VERSIONED GENES, the Python twin of `gene_screen.rs::families_of`.

    An improvement to a gene is a NEW gene, `<base>-<n>` (`war-economy-2`),
    screened beside the original; the original keeps its tag and its history
    and is version one. A tag `<base>-<n>` with `n >= 2` whose `<base>` is
    itself a gene is that gene's version `n`. Returned base first, then
    ascending versions; only families with two or more members."""
    known = set(tags)
    found: dict[str, list[tuple[int, str]]] = {}
    for tag in tags:
        base, _, version = tag.rpartition("-")
        if not base or not version.isdigit() or int(version) < 2:
            continue
        if base in known:
            found.setdefault(base, []).append((int(version), tag))
    return [[base] + [tag for _, tag in sorted(versions)]
            for base, versions in sorted(found.items())]


#: ⭐ THE CAP (operator, 2026-08-25): a family holds at most three versions at
#: a time. When a fourth is to be added, the third-best version by tracked
#: wins is dropped first, so the family is always the original-or-improvement
#: that leads plus at most two challengers still being priced.
MAX_VERSIONS = 3


def check_family_sizes(tags: list[str]) -> None:
    """Refuse a registry whose family exceeds `MAX_VERSIONS` — the fourth
    version is added only after the third-best has left (`versions --add`)."""
    for family in families_of(tags):
        if len(family) > MAX_VERSIONS:
            raise SystemExit(
                f"family {family[0]} has {len(family)} versions ({', '.join(family)}); "
                f"at most {MAX_VERSIONS} at a time — drop the third-best by tracked wins "
                "before adding another (`python3 tools/genes.py versions`)")


def family_head(family: list[str], wins_by_tag: dict[str, float]) -> str | None:
    """⭐ THE HEAD OF A FAMILY: the priced version with the highest tracked
    wins (the pooled on−off win difference, the ranking's *Diff*), ties to the
    higher version; `None` when no version is priced. It is what an on
    family ships, what the ranking's *Best version* column names, and what
    the tournament draw plays 60% of the time the family is on."""
    priced = [tag for tag in family if tag in wins_by_tag]
    if not priced:
        return None
    return max(priced, key=lambda tag: (wins_by_tag[tag], family.index(tag)))


def resolve_family_heads(rule_on: tuple[str, ...], tags: list[str],
                         wins_by_tag: dict[str, float]) -> tuple[tuple[str, ...], dict[str, dict]]:
    """A family the batch rule turns on ships ONE version. `rule_on` is every
    tag the rule turned on or the operator pinned on, versions included; the
    family ships its head —
    the priced version with the highest tracked wins — when the rule turns
    the head on, else the best version by tracked wins among those the rule
    turns on (ties to the higher version). Returns the resolved deployment
    genome and a record per family — `{base: {"rule_on": [tags], "head":
    tag | None, "ships": tag | None, "versions": {tag: tracked wins | None}}}`
    — so the ledger says which versions the rule turned on and which plays."""
    chosen = set(rule_on)
    record: dict[str, dict] = {}
    for family in families_of(tags):
        on_versions = [tag for tag in family if tag in chosen]
        head = family_head(family, wins_by_tag)
        if not on_versions:
            ships = None
        elif head in on_versions:
            ships = head
        else:
            ships = max(on_versions,
                        key=lambda tag: (wins_by_tag.get(tag, float("-inf")), family.index(tag)))
        record[family[0]] = {
            "rule_on": on_versions,
            "head": head,
            "ships": ships,
            "versions": {tag: wins_by_tag.get(tag) for tag in family},
        }
        for tag in on_versions:
            chosen.discard(tag)
        if ships:
            chosen.add(ships)
        if ships and head and ships != head:
            why = ("the operator holds it off" if head in OPERATOR_DEFAULT_OFF
                   else "the batch rule turns it off")
            print(f"gene ledger: family {family[0]}'s head by tracked wins is {head} "
                  f"({wins_by_tag[head]:+.2f} pp) but {why}; "
                  f"{ships} ships", file=sys.stderr)
    return tuple(sorted(chosen)), record


def retained_selection_averages(batches: list, tags: list[str]) -> dict[str, float]:
    """Every tag's completed-total-seat-weighted mean over its available
    readings in the newest three ranking columns, wins per 10,000 total seats.
    A tag no displayed batch priced has no entry."""
    weights = [int(batch["meta"]["seats"]) if batch is not None else None
               for batch in batches[:BATCH_RULE_WINDOW]]
    averages = {}
    for tag in tags:
        average = retained_selection_average([
            total_seat_batch_wins_value(batch["rows"][tag])
            if batch is not None and tag in batch["rows"] else None
            for batch in batches[:BATCH_RULE_WINDOW]
        ], weights)
        if average is not None:
            averages[tag] = average
    return averages


def retained_deployment_genome_from_batches(batches: list, tags: list[str],
                                            prior_on: tuple[str, ...] | list[str] = ()
                                            ) -> tuple[str, ...]:
    """The current explicit retained selection from the displayed batches,
    with hysteresis against ``prior_on`` — the previous published selection.

    A tag's reading is its completed-total-seat-weighted mean over available
    entries in the newest three ranking columns (`retained_selection_averages`).
    A tag currently OFF turns on only when that mean is strictly above +3 wins
    per 10,000 total seats; a tag currently ON stays on unless the mean is
    strictly below −3 (`RETAINED_SELECTION_OFF_BELOW`), and a tag currently on
    that no displayed batch priced keeps its default (there is no reading to
    move it). The deployment model allows one active version per family, so a
    family with several qualifying members ships the one with the higher mean
    (ties go to the higher version, matching ``family_head``); a version held
    by hysteresis alone therefore yields to a sibling that clears +3. This is
    intentionally separate from ``batch_rule``: the latter stays recorded as
    evidence while the retained policy carries this explicit selection across
    table rotations.
    """
    prior = set(prior_on)
    averages = retained_selection_averages(batches, tags)
    qualifies = {
        tag for tag in tags
        if (tag in averages and averages[tag] > RETAINED_SELECTION_MIN_AVERAGE)
        or (tag in prior and (tag not in averages
                              or averages[tag] >= RETAINED_SELECTION_OFF_BELOW))
    }
    selected = set(qualifies)
    for family in families_of(tags):
        qualifying = [tag for tag in family if tag in qualifies]
        if len(qualifying) < 2:
            continue
        selected.difference_update(qualifying)
        selected.add(max(qualifying,
                         key=lambda tag: (averages.get(tag, float("-inf")),
                                          family.index(tag))))
    return tuple(sorted(selected))


def floor_decides(args: argparse.Namespace) -> bool:
    """Turn a hand-carried selection that says the evidence floor made it into
    a reselection by the evidence floor, and say whether it did.

    A publisher can hand this tool a finished genome to preserve, with a note
    saying the floor chose it. #8454 landed that way on 2026-12-22: its note
    read 3 reports where this tree reads 200,000 games, and it undid all six
    flips #8451 had made twelve minutes before. One rule decides, this tree's.
    """
    note = getattr(args, "retained_selection_note", None) or ""
    if not args.preserve_deployment_defaults or not note.startswith(evidence_floor.NOTE_HEAD):
        return False
    args.preserve_deployment_defaults, args.reselect_deployment_defaults = False, True
    args.evidence_floor = True
    args.retained_deployment_genome = args.retained_selection_note = None
    return True


def evidence_floored(ledger: dict, proposed: tuple[str, ...], prior: tuple[str, ...]
                     ) -> tuple[tuple[str, ...], str]:
    """`proposed` held to what the newest reports resolve, and the note the
    ledger keeps about it. The rule is `tools/evidence_floor.py`."""
    import checkout_reports
    shown = ledger["reporting_batches"]
    shown_reports = [load_source(ROOT / entry["path"]) for entry in shown]
    newest = shown_reports[0] if shown_reports else {}
    absent = checkout_reports.left_out(ROOT)
    reports = evidence_floor.published_reports(
        ROOT / "docs/gene_screens", newest, absent=[ROOT / name for name in absent],
        bring=lambda: checkout_reports.bring(ROOT, absent))
    tags = screenable_tags()
    families = families_of(tags)
    candidates = (evidence_floor.propose(shown_reports, tags, families, set(prior))
                  if shown_reports else set(proposed))
    genome, why = evidence_floor.decide(
        set(prior), candidates, reports, families, frozenset(OPERATOR_DEFAULT_OFF),
        live_only_genes.listed())
    return tuple(sorted(genome)), evidence_floor.note(why)


def hysteresis_held(batches: list, tags: list[str],
                    selected: tuple[str, ...] | list[str]) -> list[str]:
    """The selected tags whose weighted average does not clear the turn-on
    threshold: on only because they were already on (hysteresis), or because
    a reporting-only rotation retained them. Recorded beside the genome so a
    reader can tell an earned default from a kept one."""
    averages = retained_selection_averages(batches, tags)
    return sorted(tag for tag in selected
                  if averages.get(tag) is None
                  or averages[tag] <= RETAINED_SELECTION_MIN_AVERAGE)


def tracked_wins(gene: dict) -> float:
    """A version's tracked wins: the ledger's pooled on−off win difference over
    every screen that priced it (`win_diff_pp`, the ranking's *Diff*) — the
    whole record, not the newest reading, because versions keep being priced
    screen after screen and "independently track wins" means across all of
    them. A row with no pooled figure (synthetic) falls back to its newest
    column, scaled to points."""
    diff = gene.get("win_diff_pp")
    if diff is None:
        return float(gene.get("wins_last_10k") or 0) / 100.0
    return float(diff)


def family_of(tag: str, tags: list[str]) -> list[str]:
    """`tag`'s family in version order, base first — `[]` when the gene is
    not versioned."""
    return next((family for family in families_of(tags) if tag in family), [])


def best_versions(family: list[str], verdict: dict[str, dict],
                  measured: dict[str, list[dict]]) -> list[str]:
    """⭐ A FAMILY'S VERSIONS, BEST FIRST — by tracked wins: the ledger's
    pooled on−off win difference, or the display record's for a version the
    ledger has not recorded — ties to the higher version. The best version is
    the family head, which is also what an on family ships
    (`family_head`); a version that ships leads only among unpriced versions
    (it is what plays until a screen prices the family). Only priced versions
    and the shipping version are listed."""
    def key(tag: str) -> tuple[float, bool, int]:
        row = verdict.get(tag, {})
        ships = bool(row.get("default_on"))
        if row.get("win_diff_pp") is not None:
            wins = tracked_wins(row)
        elif measured.get(tag):
            wins = pooled_win_diff_pp(measured[tag])
        else:
            wins = float("-inf")
        return (wins, ships, family.index(tag))
    listed = [tag for tag in family
              if measured.get(tag) or verdict.get(tag, {}).get("default_on")]
    return sorted(listed, key=key, reverse=True)


#: The ranking's version cell joins its two numbers with a literal pipe
#: (operator, 2026-08-26: *"best version | total versions ... 2 | 3 then
#: (3 versions, best is #2)"*). It is ESCAPED, because an unescaped `|` inside
#: a Markdown table cell is a column separator: `2 \| 3` renders as `2 | 3` and
#: leaves the row's real cell count alone. Every reader of this table splits on
#: `" | "` (spaces both sides), which `" \| "` does not contain.
VERSION_CELL_SEPARATOR = r" \| "


def best_version_cell(tag: str, tags: list[str], verdict: dict[str, dict],
                      measured: dict[str, list[dict]]) -> str:
    r"""The ranking's *Best version \| Total versions* column: the number of the
    family's best version (`1` = the original, `n` = `<base>-<n>`), then how
    many versions of it the code holds — the same pair on every row of the
    family, so `2 \| 3` reads "three versions, the second is best" (operator,
    2026-08-26). A gene with no versions IS its original and its whole family,
    so it reads `1 \| 1` (operator, 2026-08-25: *"the first version of a gene
    should be 1, not —"*); the best half is `—` only for a family none of whose
    versions is priced yet, and the total is still shown beside it.

    The total counts the versions in the CODE (`screenable_tags()`), which is
    what the three-version cap counts and what `python3 tools/genes.py versions`
    culls from — a version retired from the code is no longer one of them."""
    family = family_of(tag, tags)
    if not family:
        return f"1{VERSION_CELL_SEPARATOR}1"
    best = best_versions(family, verdict, measured)
    number = str(family.index(best[0]) + 1) if best else "—"
    return f"{number}{VERSION_CELL_SEPARATOR}{len(family)}"


def family_rate_cells(tag: str, tags: list[str], verdict: dict[str, dict],
                      measured: dict[str, list[dict]]) -> tuple[str, str] | None:
    """The *Total (on)* / *Total (off)* cells of a versioned gene's row: the
    best two versions' pooled on and off win rates, best first, each with its
    own seats — a version's *on* is the seats that played THAT version, and
    every other seat (off, or a sibling version on) is its *off*, exactly as
    the screen prices each version on its own row. `None` when the gene is
    not versioned or no version is priced, so the row prints its own rates."""
    family = family_of(tag, tags)
    if not family:
        return None
    shown = [t for t in best_versions(family, verdict, measured) if measured.get(t)][:2]
    if not shown:
        return None
    on_cells, off_cells = [], []
    for t in shown:
        history = measured[t]
        on_rate, off_rate = pooled_win_rates(history)
        label = f"v{family.index(t) + 1}"
        on_cells.append(f"{label} {100 * on_rate:.2f}% (n={fmt_int(sum(m['n_on'] for m in history))})")
        off_cells.append(f"{label} {100 * off_rate:.2f}% (n={fmt_int(sum(m['n_off'] for m in history))})")
    return " · ".join(on_cells), " · ".join(off_cells)


def annotate_families(genes: list[dict]) -> None:
    """Attach version metadata (`family` = the base tag, `version` = 1-based).

    Which version ships was settled before this point by `resolve_family_heads`:
    an on family plays its head by tracked wins, and never two versions.
    """
    by_tag = {gene["tag"]: gene for gene in genes}
    for family in families_of([gene["tag"] for gene in genes]):
        for rank, tag in enumerate(family, start=1):
            by_tag[tag]["family"] = family[0]
            by_tag[tag]["version"] = rank


def build_ledger(sources: list[Path], filter_known: bool = True,
                 build_notes: dict[str, str] | None = None,
                 reporting_batches: list[Path] | None = None,
                 reporting_build_notes: dict[str, str] | None = None,
                 deployment_policy: str = DEPLOYMENT_POLICY,
                 retained_deployment_genome: tuple[str, ...] | None = None,
                 prior_deployment_genome: tuple[str, ...] | None = None,
                 retained_selection_note: str | None = None) -> dict:
    """Merge the sources into one ledger object (the JSON file's content).
    Sources are recorded oldest-first, and a later one overrides an earlier one
    per gene. `filter_known=False` keeps every tag (synthetic tests).

    The normal policy derives `default_on` from the batch rule plus explicit
    pins. `operator-retained-selection` is for reporting-only table rotation:
    it keeps the recorded deployment genome and treats incoming batch rows as
    evidence only. ``prior_deployment_genome`` is the previous published
    selection the hysteresis of `retained_deployment_genome_from_batches` read
    when ``retained_deployment_genome`` was chosen; it is recorded as
    `rules.prior_deployment_genome` so `check` re-derives the same answer.
    ``None`` records the retained genome itself as its own prior (a rotation
    that changed nothing). ``retained_selection_note`` is the operator's reason
    a reporting-only rotation kept its selection instead of re-picking it from
    the window; it is recorded as `rules.retained_selection_note` until the
    next reselection clears it.

    `build_notes` maps a source's file name to the reason its build check was
    waived, and is what makes `--unverified-build` a *recorded* escape rather
    than a spoken one: the reason lands in the ledger beside the source it
    excuses, and `rebuild_from_ledger` reads it back so `--check` re-derives
    the same file. ``reporting_batches`` are the fixed display batches the
    ranking shows — and, since 2026-08-25, what decides ``default_on``; their
    recorded build exceptions live in ``reporting_build_notes``.
    """
    measures: dict[str, dict] = {}
    # Every win column a gene has from the ledger's SOURCES, oldest first —
    # the on-arm-seat figures `wins_last_10k` / `wins_prior_10k` /
    # `wins_third_10k` record. They are evidence; the default is decided by
    # the reporting batches' total-seat columns below.
    columns: dict[str, list[int]] = {}
    column_epochs: dict[str, tuple | None] = {}
    # Every screen's two arms, for the pooled on-off difference and posterior.
    # Unlike the columns this keeps the whole record, not the tail.
    arms: dict[str, list[dict]] = {}
    family: dict[str, float] = {}
    recorded = []
    known = known_tags() if filter_known else set()
    dropped: set[str] = set()
    for path in sources:
        data = load_source(path)
        name = path.name
        profile = profile_of(data)
        players = seats_per_game(data)
        family[name] = float(data.get("family_wise_z", 0.0))
        entry = source_record(path, data)
        # ⚠ Written only when the source has one. The twenty pre-2026-08-23
        # sources carry no build block and no pre-registration, so recording
        # them here would rewrite twenty entries to say nothing; their state is
        # `pre-fingerprint`, which `build_state` derives and `print_table`
        # names on every line.
        if build_notes and name in build_notes:
            entry["unverified"] = build_notes[name]
        recorded.append(entry)
        for gene in data.get("genes", []):
            if known and gene["tag"] not in known:
                dropped.add(gene["tag"])
                continue
            epoch = player_epoch(profile)
            if gene["tag"] in column_epochs and column_epochs[gene["tag"]] != epoch:
                columns[gene["tag"]] = []
            column_epochs[gene["tag"]] = epoch
            measures[gene["tag"]] = measure_from(gene, name)
            if "win_on" not in gene:
                raise SystemExit(
                    f"{name}: {gene['tag']} has no `win_on`; a screen without win "
                    "rates cannot supply the ranking's win column"
                )
            columns.setdefault(gene["tag"], []).append(
                wins_per_10k(float(gene["win_on"]), players)
            )
            # `win_delta_pp`/`win_se_pp` are what the posterior pools, and
            # `shape` is what lets it be pooled per instrument as well as
            # whole - the live question the moment a `standard` source lands
            # beside the `legacy` ones.
            arms.setdefault(gene["tag"], []).append({
                **({"player_epoch": epoch} if epoch is not None else {}),
                "win_on": float(gene["win_on"]),
                "win_off": float(gene["win_off"]),
                "n_on": int(gene.get("n_on", seat_pairs(gene_seats(gene)))),
                "n_off": int(gene.get("n_off", seat_pairs(gene_seats(gene)))),
                "win_delta_pp": float(gene["win_delta_pp"]),
                "win_se_pp": (None if gene.get("win_se_pp") is None
                              else float(gene["win_se_pp"])),
                "shape": shape_of(profile),
                "source": name,
            })
    if dropped:
        print("gene ledger: dropped rows for genes the repository no longer registers: "
              + ", ".join(sorted(dropped)), file=sys.stderr)

    reporting = reporting_batch_records(reporting_batches or [], reporting_build_notes)
    batches = load_reporting_batches({"reporting_batches": reporting})
    allowed = set(screenable_tags())
    if not filter_known:
        # Synthetic fixtures can name their own stand-in tags while real
        # generation remains restricted to the screenable registry.
        allowed |= set(measures)
        allowed |= {tag for batch in batches for tag in batch["rows"]}
    # ⭐ THE BATCH RULE decides every screenable gene from its three batch
    # columns. A batch row for a gene the registry no longer has is history
    # (the batch's recorded build exception says so) and decides nothing.
    columns_by_tag = {tag: batch_columns(batches, tag) for tag in sorted(allowed)}
    columns_by_tag = {tag: cols for tag, cols in columns_by_tag.items()
                      if any(col is not None for col in cols)}
    decisions = {tag: batch_rule(cols) for tag, cols in columns_by_tag.items()}
    rule_on = tuple(sorted(tag for tag, call in decisions.items() if call == "on"))
    removals_due = sorted(tag for tag, call in decisions.items() if call == "remove")
    if removals_due and deployment_policy == DEPLOYMENT_POLICY:
        print("gene ledger: ⚠ the batch rule REMOVES " + ", ".join(removals_due)
              + f" from the gene pool (below {BATCH_RULE_REMOVE_BELOW} in all "
              f"{BATCH_RULE_WINDOW} batches); `genes.py check` fails until the code is cut",
              file=sys.stderr)
    # ⭐ THE OPERATOR'S PINS sit above the rule: a named gene ships on whatever
    # its columns read. `decisions` keeps the rule's own answer, so the ledger
    # publishes the override rather than hiding it inside the genome.
    pinnable = allowed if filter_known else set(columns_by_tag)
    pinned = operator_pins(
        pinnable, decisions, filter_known,
        enforce_removals=deployment_policy == DEPLOYMENT_POLICY)
    # ⭐ AND THE OPERATOR'S HOLDS sit above both: a named gene is off whatever
    # the rule reads and whatever a retained selection carried.
    held = operator_holds(pinnable, filter_known)
    # ⭐ A family the rule turns on ships ONE version — its head by tracked
    # wins when the rule turns the head on, else the best version the rule
    # turns on; and no family may hold more than MAX_VERSIONS.
    family_tags = sorted(allowed | set(measures))
    check_family_sizes(family_tags)
    wins_by_tag = {tag: pooled_win_diff_pp(record) for tag, record in arms.items() if record}
    if deployment_policy == DEPLOYMENT_POLICY:
        default_on = tuple(sorted((set(rule_on) | set(pinned)) - set(held)))
        selected, family_heads = resolve_family_heads(default_on, family_tags, wins_by_tag)
    elif deployment_policy == RETAINED_DEPLOYMENT_POLICY:
        if retained_deployment_genome is None:
            raise SystemExit("genes: operator-retained-selection needs a recorded deployment genome")
        selected, family_heads = retain_deployment_genome(
            retained_deployment_genome, allowed=allowed, family_tags=family_tags,
            wins_by_tag=wins_by_tag, pinned=pinned, held=held)
    else:
        raise SystemExit(f"genes: unknown deployment policy {deployment_policy!r}")

    genes = []
    for tag in sorted(measures):
        measure = measures[tag]
        verdict = axis_verdict(measure["win_z"], measure["share_z"])
        conflict = axes_conflict(measure["win_z"], measure["share_z"])
        bar = family[measure["source"]]
        family_wise = (
            verdict != "unresolved"
            and bar > 0
            and max(abs(measure["win_z"]), abs(measure["share_z"])) >= bar
        )
        history = columns.get(tag, [])
        last = history[-1] if history else None
        prior = history[-2] if len(history) > 1 else None
        third = history[-3] if len(history) > 2 else None
        record = arms.get(tag, [])
        diff_pp = pooled_win_diff_pp(record) if record else None
        posterior = pooled_posterior(record, POSTERIOR_SHAPES) if record else None
        effect = posterior["effect"] if posterior else None
        posterior_se = posterior["se"] if posterior else None
        genes.append({
            "tag": tag,
            "verdict": verdict,
            "default_on": tag in selected,
            "wins_last_10k": last,
            "wins_prior_10k": prior,
            # The third newest source is published so a reader can see whether
            # the visible trend is a bounce. These are the SOURCES' on-arm
            # columns; the default reads the reporting batches' total-seat
            # columns, recorded under rules.batch_columns.
            "wins_third_10k": third,
            "win_diff_pp": diff_pp,
            # The precision-weighted pooled on-off difference on the win
            # column's scale, and its standard error. Published beside the
            # columns, published for evidence rather than deployment selection.
            "posterior_pp": effect,
            "posterior_se_pp": posterior_se,
            "posterior_screens": posterior["screens"] if posterior else None,
            "posterior_tau_pp": posterior["tau"] if posterior else None,
            "family_wise": family_wise,
            "conflict": conflict,
            "screen": measure,
        })
    annotate_families(genes)
    counts = {
        "helps": sum(g["verdict"] == "helps" for g in genes),
        "hurts": sum(g["verdict"] == "hurts" for g in genes),
        "unresolved": sum(g["verdict"] == "unresolved" for g in genes),
        # The rule governs every screenable tag, including one a batch has
        # priced before any source supplied a `GeneVerdict` row. Counts
        # describe that runtime selection, not only the measured subset.
        "default_on": len(selected),
    }
    return {
        "kind": "gene_ledger",
        "screen": dict(SCREEN),
        "rules": {
            "z_bar": Z_BAR,
            "helps": "win z >= 2 with share z > -2, or share z >= 2 with win z > -2",
            "hurts": "the mirror image",
            "shape": "one screen: a source whose profile is not `screen` above is "
                     "marked legacy and kept as history; new ones are refused",
            "win_column": "wins added per 10,000 on-arm seats at the gene's measured on-rate in one "
                          "source, (win_on - 1/players) * 10000; last, prior and third are the "
                          "three most recent sources that priced the gene, newest first, so a new "
                          "source shifts last to prior and prior to third; they are published evidence "
                          "- the default reads batch_columns, not these",
            "win_diff": "the pooled on rate minus the pooled off rate in percentage points, "
                        "over every screen that priced the gene, each weighted by its on-arm seats "
                        "- the ranking's `Diff`, the whole on-off difference",
            "default_on": (
                "batch-rule+operator-pins: exactly the tags in deployment_genome are on, and "
                "that list is batch_rule's answer over every screenable gene plus "
                "operator_default_on and minus operator_default_off, families collapsed to "
                "the version that ships; every other screenable tag is off"
                if deployment_policy == DEPLOYMENT_POLICY else
                "operator-retained-selection: " + RETAINED_SELECTION_RULE + "; exactly "
                "the tags in deployment_genome are on, a reselection reads the previous "
                "published selection from prior_deployment_genome, and a reporting-only "
                "batch refresh retains the selected set while its batch columns remain "
                "published evidence"
            ),
            "batch_rule": "read over the reporting batches that priced the gene, newest first, "
                          "at most batch_rule_window of them, each reading the ranking's wins "
                          "+- per 10,000 total seats: (1) three batches all below "
                          "batch_rule_remove_below -> remove the gene from the pool; (2) two or "
                          "three batches negative -> off; (3) three batches all positive -> on; "
                          "(4) three batches, exactly two positive, mean > batch_rule_average -> "
                          "on; (5) one or two batches, exactly one positive, mean > "
                          "batch_rule_average -> on; (6) two batches both positive -> on; "
                          "(7) otherwise off - no batch, or a zero, is neither positive nor negative",
            "batch_rule_window": BATCH_RULE_WINDOW,
            "batch_rule_average": BATCH_RULE_AVERAGE,
            "batch_rule_remove_below": BATCH_RULE_REMOVE_BELOW,
            "retained_selection_min_average": RETAINED_SELECTION_MIN_AVERAGE,
            "retained_selection_off_below": RETAINED_SELECTION_OFF_BELOW,
            "retained_selection_weighting": "completed total player seats",
            "retained_selection_hysteresis": (
                "a gene in prior_deployment_genome stays selected unless its weighted "
                "average is strictly below retained_selection_off_below; a gene outside it "
                "is selected only strictly above retained_selection_min_average; "
                "hysteresis_held lists the selected genes whose average does not clear "
                "retained_selection_min_average - on because they were already on, or "
                "because a reporting-only rotation retained them"
            ),
            "prior_deployment_genome": (
                sorted(prior_deployment_genome if prior_deployment_genome is not None
                       else selected)
                if deployment_policy == RETAINED_DEPLOYMENT_POLICY else []
            ),
            "hysteresis_held": (
                hysteresis_held(batches, sorted(allowed), selected)
                if deployment_policy == RETAINED_DEPLOYMENT_POLICY else []
            ),
            **({"retained_selection_note": retained_selection_note}
               if retained_selection_note and deployment_policy == RETAINED_DEPLOYMENT_POLICY
               else {}),
            "batch_columns": columns_by_tag,
            "batch_decisions": decisions,
            "removals_due": removals_due if deployment_policy == DEPLOYMENT_POLICY else [],
            "operator_default_on": list(pinned),
            "operator_default_off": list(held),
            "operator_pins": (
                "the genes the operator named by hand (genes.py OPERATOR_DEFAULT_ON and "
                "OPERATOR_DEFAULT_OFF, 2026-08-26); the pinned ones are in the retained "
                "deployment_genome and the held ones are out of it, while batch_decisions "
                "records what the batch rule would say as evidence; the current selection "
                "has no manual pins or holds"
                if deployment_policy == RETAINED_DEPLOYMENT_POLICY else
                "the genes the operator named by hand (genes.py OPERATOR_DEFAULT_ON and "
                "OPERATOR_DEFAULT_OFF, 2026-08-26); a pinned gene is in deployment_genome "
                "and a held gene is out of it whatever their batch columns read, and "
                "batch_decisions still records what the rule alone would have said. A pin "
                "moves a default only: it cannot hold a gene the rule removes from the pool"
            ),
            "posterior": "random-effects (DerSimonian-Laird) inverse-variance pool of every "
                         "screen's on-off difference on the win column's scale, each weighted "
                         "by its own standard error and the between-screen variance carried in "
                         "the interval; posterior_pp is the pooled effect and posterior_se_pp "
                         "its standard error, both in wins per 10,000 on-arm seats",
            "deployment_policy": deployment_policy,
            "deployment_genome": list(selected),
            "versions": (
                "every version's batch-rule reading remains recorded on its own row; this "
                "reporting-only rotation retains the already selected version, one per "
                f"family, while a family still holds at most {MAX_VERSIONS} versions and a "
                "fourth requires a cull of the third-best"
                if deployment_policy == RETAINED_DEPLOYMENT_POLICY else
                "every version is judged by the batch rule on its own row; a family with a "
                "version on ships one version - the family head (the priced version with the "
                "highest tracked wins, win_diff, ties to the higher version) when the rule "
                "turns the head on, else the best version by tracked wins the rule turns on "
                "- and deployment_genome records that "
                f"version; a family holds at most {MAX_VERSIONS} versions, the third-best "
                "leaves before a fourth is added"
            ),
            "family_heads": family_heads,
            "posterior_shapes": list(POSTERIOR_SHAPES),
            "deployment_policy_meaning": (
                "the batch rule decides default_on from batch_columns for every gene "
                "neither operator list names; a gene in operator_default_on is on and a "
                "gene in operator_default_off is off; `tools/genes.py write` re-decides "
                "every unpinned default when a reporting batch enters, and `check` fails "
                "while removals_due names a gene still in the registry"
                if deployment_policy == DEPLOYMENT_POLICY else
                ("a reporting-only table refresh retains the preceding deployment_genome; "
                 + RETAINED_SELECTION_RULE + ". The new batch columns are evidence and "
                 "cannot change a default")
            ),
        },
        "sources": recorded,
        "reporting_batches": reporting,
        "counts": counts,
        "genes": genes,
    }


def rust_f(value: float) -> str:
    text = repr(float(value))
    if "e" in text or "E" in text:
        text = f"{float(value):.6f}"
    if "." not in text:
        text += ".0"
    return text


def rust_opt_i32(value: int | None) -> str:
    return "None" if value is None else f"Some({value})"


def rust_opt_f(value: float | None) -> str:
    return "None" if value is None else f"Some({rust_f(value)})"


def rust_measure(m: dict | None) -> str:
    if m is None:
        return "None"
    return (
        "Some(Measure { pairs: %d, win_delta_pp: %s, win_z: %s, share_delta_pp: %s, "
        "share_z: %s, source: %s })"
        % (
            m["pairs"], rust_f(m["win_delta_pp"]), rust_f(m["win_z"]),
            rust_f(m["share_delta_pp"]), rust_f(m["share_z"]), json.dumps(m["source"]),
        )
    )


#: The markers the generated verdict block sits between, at the END of
#: `src/ai/advanced/genes.rs`. `render_rust` renders the block; the writer
#: replaces everything from the first marker on, so the hand-written rows
#: above it are never touched by the tool.
GENERATED_BEGIN = "// ═══ GENERATED BY tools/genes.py — THE VERDICTS. Do not edit below: `python3 tools/genes.py write` ═══"
GENERATED_END = "// ═══ END GENERATED ═══"


def render_rust(ledger: dict) -> str:
    """The verdict block for `genes.rs`: the deployment genome, the displayed
    batch columns, and one `GeneVerdict` per priced gene with its observational
    evidence."""
    rules = ledger["rules"]
    retained = rules["deployment_policy"] == RETAINED_DEPLOYMENT_POLICY
    provenance = (
        [
            "// together; this reporting-only publication retains `DEPLOYMENT_GENOME`.",
            "// Each tag's available latest-three `BATCH_COLUMNS`, weighted by completed",
            "// total player seats, decide it with hysteresis against the previous published",
            "// selection: off turns on strictly above +3 wins/10k, on turns off strictly",
            "// below -3; one higher-average version ships per family.",
        ]
        if retained else
        [
            "// together, and `the_default_follows_the_batch_rule` re-derives every `default_on`",
            "// below from `BATCH_COLUMNS` through `gene_ledger::batch_rule`, above",
            "// `OPERATOR_DEFAULT_ON` and `OPERATOR_DEFAULT_OFF`.",
        ]
    )
    genome_description = (
        [
            "/// The screenable genes selected with hysteresis from their completed-total-",
            "/// seat-weighted average over available latest-three batch readings: a gene",
            "/// that was off turned on strictly above +3 wins per 10,000 total seats, a gene",
            "/// that was on stayed on unless strictly below -3 (`rules.hysteresis_held` in",
            "/// the ledger names the kept ones); every other screenable gene is off. One",
            "/// higher-average version ships per family.",
        ]
        if retained else
        [
            "/// The screenable genes that ship on — the batch rule's answer plus the",
            "/// operator's pins and less the operator's holds, one version per family:",
            "/// the deployment genome.",
        ]
    )
    pin_description = (
        [
            "/// No manual on overrides: every deployed gene meets the published",
            "/// completed-total-seat-weighted latest-three criterion — above +3 to turn",
            "/// on, not below -3 to stay on.",
        ]
        if retained else
        [
            "/// ⭐ The genes the operator named on by hand. Each is in",
            "/// `DEPLOYMENT_GENOME` whatever its `BATCH_COLUMNS` read, and the rule's",
            "/// own answer for it is still what `batch_rule` returns.",
        ]
    )
    hold_description = (
        [
            "/// No manual off overrides: every gene outside `DEPLOYMENT_GENOME` is off",
            "/// because it did not meet the explicit selection criterion.",
        ]
        if retained else
        [
            "/// ⭐ The genes the operator named OFF by hand — the mirror of",
            "/// `OPERATOR_DEFAULT_ON`. Each is out of `DEPLOYMENT_GENOME` whatever its",
            "/// `BATCH_COLUMNS` read, and the rule's own answer for it is still what",
            "/// `batch_rule` returns.",
        ]
    )
    batch_description = (
        [
            "/// Every screenable gene a reporting batch priced, with its three batch",
            "/// columns newest first — wins ± per 10,000 total seats in the ranking's",
            "/// *Last*, *Prior* and *Third Batch* columns. They remain evidence while",
            "/// this reporting-only publication retains the selected defaults.",
        ]
        if retained else
        [
            "/// Every screenable gene a reporting batch priced, with its three batch",
            "/// columns newest first — wins ± per 10,000 total seats in the ranking's",
            "/// *Last*, *Prior* and *Third Batch* columns, `None` where that batch did",
            "/// not price the gene. What `batch_rule` reads.",
        ]
    )
    lines = [
        GENERATED_BEGIN,
        "//",
        "// Source: docs/gene_ledger.json (the same tool writes both); `genes.py check` holds them",
        *provenance,
        "",
        "/// The policy that supplies every `default_on` below.",
        f"pub(super) const DEPLOYMENT_POLICY: &str = {json.dumps(rules['deployment_policy'])};",
        "",
        *genome_description,
        "#[rustfmt::skip]",
        "pub(super) const DEPLOYMENT_GENOME: &[&str] = &[",
        *(f"    {json.dumps(tag)}," for tag in rules["deployment_genome"]),
        "];",
        "",
        *pin_description,
        "#[rustfmt::skip]",
        "pub(super) const OPERATOR_DEFAULT_ON: &[&str] = &[",
        *(f"    {json.dumps(tag)}," for tag in rules["operator_default_on"]),
        "];",
        "",
        *hold_description,
        "#[rustfmt::skip]",
        "pub(super) const OPERATOR_DEFAULT_OFF: &[&str] = &[",
        *(f"    {json.dumps(tag)}," for tag in rules["operator_default_off"]),
        "];",
        "",
        *batch_description,
        "#[rustfmt::skip]",
        f"pub(super) const BATCH_COLUMNS: &[(&str, [Option<i32>; {BATCH_RULE_WINDOW}])] = &[",
        *(
            f"    ({json.dumps(tag)}, [{', '.join(rust_opt_i32(col) for col in cols)}]),"
            for tag, cols in rules["batch_columns"].items()
        ),
        "];",
        "",
        "#[rustfmt::skip]",
        "pub(super) const VERDICTS: &[GeneVerdict] = &[",
    ]
    for gene in ledger["genes"]:
        verdict = {"helps": "Verdict::Helps", "hurts": "Verdict::Hurts",
                   "unresolved": "Verdict::Unresolved"}[gene["verdict"]]
        lines.append(
            "    GeneVerdict { "
            f"tag: {json.dumps(gene['tag'])}, verdict: {verdict}, "
            f"default_on: {'true' if gene['default_on'] else 'false'}, "
            f"wins_last_10k: {rust_opt_i32(gene['wins_last_10k'])}, "
            f"wins_prior_10k: {rust_opt_i32(gene['wins_prior_10k'])}, "
            f"win_diff_pp: {rust_opt_f(gene['win_diff_pp'])}, "
            f"posterior_pp: {rust_opt_f(gene['posterior_pp'])}, "
            f"posterior_se_pp: {rust_opt_f(gene['posterior_se_pp'])}, "
            f"family_wise: {'true' if gene['family_wise'] else 'false'}, "
            f"screen: {rust_measure(gene['screen'])} }},"
        )
    lines.append("];")
    lines.append(GENERATED_END)
    lines.append("")
    return "\n".join(lines)


def render_json(ledger: dict) -> str:
    return json.dumps(ledger, indent=2, sort_keys=False) + "\n"


def print_versions(ledger: dict, add: str | None = None) -> int:
    """⭐ THE FAMILIES, one block each: every version ranked by tracked wins
    with the ledger's pooled record and the display record beside it, which
    versions the batch rule turns on, which ships, and — when the
    family is full — which version leaves before a fourth is added: the
    THIRD-best by tracked wins (operator, 2026-08-25). The rank reads the
    ledger's authoritative record first (what decides the head) and the
    display record for a version the ledger has not priced; an unpriced
    family ranks by version. `--add BASE` answers for one family and exits 1
    while it is full, so the drop happens before the add."""
    tags = screenable_tags()
    rows = {g["tag"]: g for g in ledger.get("genes", [])}
    display, _ = load_display_sources(ledger)
    heads = ledger.get("rules", {}).get("family_heads", {})
    families = families_of(tags)
    if add is not None:
        families = [family for family in families if family[0] == add]
        if not families and add in tags:
            print(f"{add} has one version; a second may be added")
            return 0
        if not families:
            raise SystemExit(f"{add} is not a screenable gene")
    if not families:
        print("no versioned families in the registry")
        return 0

    def wins(tag: str) -> tuple[float | None, float | None]:
        ledger_wins = rows.get(tag, {}).get("win_diff_pp")
        shown = pooled_win_diff_pp(display[tag]) if display.get(tag) else None
        return ledger_wins, shown

    status = 0
    for family in families:
        base = family[0]
        head = heads.get(base, {})
        order = {}
        for tag in family:
            ledger_wins, shown = wins(tag)
            key = ledger_wins if ledger_wins is not None else shown
            order[tag] = (key is not None, key if key is not None else 0.0, family.index(tag))
        ranked = sorted(family, key=lambda tag: order[tag], reverse=True)
        print(f"{base}: {len(family)} of {MAX_VERSIONS} versions · rule on "
              f"{', '.join(head.get('rule_on') or []) or '—'} · ships {head.get('ships') or '—'} · head "
              f"{head.get('head') or '— (no version priced by a ledger source)'}")
        for place, tag in enumerate(ranked, 1):
            row = rows.get(tag, {})
            ledger_wins, shown = wins(tag)
            cells = [
                f"tracked wins {ledger_wins:+.2f} pp" if ledger_wins is not None
                else "tracked wins unpriced",
            ]
            if row.get("posterior_pp") is not None:
                cells.append(f"posterior {row['posterior_pp']:+.0f} ± {row['posterior_se_pp']:.0f} "
                             f"/10k over {row.get('posterior_screens')} screen(s)")
            if shown is not None:
                cells.append(f"display Diff {shown:+.2f} pp")
            print(f"  {place}. v{family.index(tag) + 1} {tag:<32} " + " · ".join(cells))
        if len(family) >= MAX_VERSIONS:
            drop = ranked[MAX_VERSIONS - 1]
            print(f"  ⚠ full: drop v{family.index(drop) + 1} {drop} (third-best by tracked "
                  f"wins) before adding a version")
            if add is not None:
                status = 1
        elif add is not None:
            print(f"  room for {MAX_VERSIONS - len(family)} more version(s)")
    return status


def print_table(ledger: dict) -> None:
    policy = ledger["rules"]["deployment_policy"]
    print(f"gene ledger · {len(ledger['genes'])} genes · "
          f"helps {ledger['counts']['helps']} · hurts {ledger['counts']['hurts']} · "
          f"unresolved {ledger['counts']['unresolved']} · "
          f"default on {ledger['counts']['default_on']} ({policy})")
    for src in ledger["sources"]:
        build = src.get("build") or {}
        if build.get("commit"):
            stamp = build["commit"][:12] + (" DIRTY" if build.get("dirty") else "")
        elif build:
            stamp = "unstamped"
        else:
            stamp = "pre-fingerprint"
        batch = src.get("batch") or {}
        if batch.get("partial") is None:
            size = ""
        elif batch["partial"]:
            size = (f", ⚠ PARTIAL {batch['complete_seats']}"
                    f"/{batch['target_seats']} seats")
        else:
            size = ", complete"
        print(f"  source {src['shape']:<8} {stamp:<14} {src['path']}  "
              f"({src.get('seats', 2 * src['complete_pairs'])} seats{size}, "
              f"family-wise |z|≥{src['family_wise_z']})")
        if src.get("unverified"):
            print(f"           ⚠ build unverified: {src['unverified']}")
    grandfathered = sum(1 for src in ledger["sources"] if not src.get("build"))
    if grandfathered:
        print(f"  ⚠ {grandfathered} of {len(ledger['sources'])} sources predate the build "
              f"stamp ({FINGERPRINT_SINCE}) and are kept as pre-fingerprint history")
    print(f"{'gene':<30} {'verdict':<10} {'default':<7} {'last':>6} {'prior':>6} "
          f"{'third':>6} {'diff':>7} {'posterior':>18} {'P>0':>6} {'win/share z':<20} source")
    # Best default first, then the deciding column, so the rule reads down the page.
    for gene in sorted(ledger["genes"],
                       key=lambda g: (not g["default_on"],
                                      -(g["wins_last_10k"] if g["wins_last_10k"] is not None else -10**6),
                                      g["tag"])):
        def z(m):
            return "-" if m is None else f"{m['win_z']:+.2f}/{m['share_z']:+.2f}"
        def col(v):
            return "–" if v is None else f"{v:+d}"
        def diff(v):
            return "–" if v is None else f"{v:+.2f}"
        effect, se = gene["posterior_pp"], gene["posterior_se_pp"]
        if effect is None or se is None:
            post, prob = "–", "–"
        else:
            post = f"{effect:+.0f} ±{Z95 * se:.0f}"
            prob = f"{100 * normal_cdf(effect / se):.0f}%"
        flag = "**" if gene["family_wise"] else ("!" if gene["conflict"] else "")
        source = gene["screen"]["source"] if gene["screen"] else "-"
        print(f"{gene['tag']:<30} {gene['verdict']:<10} {'on' if gene['default_on'] else 'off':<7} "
              f"{col(gene['wins_last_10k']):>6} {col(gene['wins_prior_10k']):>6} "
              f"{col(gene['wins_third_10k']):>6} "
              f"{diff(gene['win_diff_pp']):>7} {post:>18} {prob:>6} "
              f"{z(gene['screen']):<20} {source} {flag}")


def sources_from_args(args, notes: dict[str, str] | None = None) -> list[Path]:
    """The `--source` files, oldest first, each held to the screen's shape AND
    to the code it says it played.

    ⚠ These are the whole enforcement of "one screen, played by one known
    build", and they are two guards of the same shape rather than two idioms.
    A probe played at another profile answers a different question, and pooling
    its column with the screen's would report the difference between two worlds
    as a gene's effect: `--legacy-shape` records one anyway, which is how the
    Pangaea history already in the ledger stays there. A screen played by a
    binary that is not the code it names prices something nobody can read back:
    `--unverified-build "<why>"` records one anyway, and the reason lands in
    the ledger beside the source it excuses.

    `notes` collects those reasons for `build_ledger` to record."""
    paths = [Path(p).resolve() for p in args.sources]
    escape = getattr(args, "unverified_build", None)
    for path in paths:
        data = load_source(path)
        # ⭐ A FIDELITY RUN IS NOT A SCREEN, AND `--legacy-shape` MUST NOT
        # LET ONE IN. `gene_screen --deployment-genome` gives every measured
        # seat the genome the ledger ships and screens NOTHING, so the file
        # holds no seat with a gene off to price it against. There is no
        # escape for this one because there is nothing to excuse: the batch
        # does not disagree with the screen about the board, it simply
        # contains no measurement of any gene.
        if data.get("deployment_genome"):
            raise SystemExit(
                f"{path.name} is a fidelity run (`--deployment-genome`): every "
                "seat played the shipped genome and no gene was screened, so it "
                "prices nothing.\nIt belongs to `civ6_trajectory_fidelity.py`, "
                "not to the ledger."
            )
        profile = profile_of(data)
        if not args.legacy_shape and shape_of(profile) != "standard":
            raise SystemExit(
                f"{path.name} was not played at the screen's shape: {shape_gap(profile)}."
                "\nRun it at the screen (`gene_screen --games N --out rows.jsonl`, no"
                " profile flags), or pass --legacy-shape to record it as history."
            )
        gap = build_gap(data, path.name)
        if not gap:
            continue
        if not escape:
            raise SystemExit(
                gap + "\nRe-run the batch on a clean build of the code it prices, or pass"
                ' --unverified-build "<why this source is recorded anyway>".'
            )
        if notes is not None:
            notes[path.name] = escape
    return paths


def notes_from_ledger(ledger: dict) -> dict[str, str]:
    """The escape reasons the ledger already recorded, keyed by file name."""
    return {Path(src["path"]).name: src["unverified"]
            for src in ledger["sources"] if src.get("unverified")}


def rebuild_from_ledger(ledger: dict) -> dict:
    """Re-derive a ledger from its recorded sources and reporting batches,
    carrying its own build exceptions back in so `check` reproduces the record
    — including an operator-retained deployment selection when the reporting
    batch was evidence-only."""
    rules = ledger.get("rules", {})
    policy = rules.get("deployment_policy", DEPLOYMENT_POLICY)
    retained = (tuple(rules.get("deployment_genome", ()))
                if policy == RETAINED_DEPLOYMENT_POLICY else None)
    # The previous published selection the hysteresis read; a ledger written
    # before it was recorded (pre-2026-09-09) is its own prior.
    prior = (tuple(rules.get("prior_deployment_genome", rules.get("deployment_genome", ())))
             if policy == RETAINED_DEPLOYMENT_POLICY else None)
    return build_ledger(sources_from_ledger(ledger),
                        build_notes=notes_from_ledger(ledger),
                        reporting_batches=reporting_batches_from_ledger(ledger),
                        reporting_build_notes=reporting_batch_notes_from_ledger(ledger),
                        deployment_policy=policy,
                        retained_deployment_genome=retained,
                        prior_deployment_genome=prior,
                        retained_selection_note=rules.get("retained_selection_note"))


def sources_from_ledger(ledger: dict) -> list[Path]:
    return [(ROOT / s["path"]).resolve() for s in ledger["sources"]]


#: The ranking's short name for the win column.
wins_per = wins_per_10k

RANKING_MD = ROOT / "GENE_HEURISTIC_RANKING.md"
#: Everything the ranking used to carry under its table. The operator cut the
#: ranking down to its heading and the ranked table by hand on 2026-08-25
#: (GitHub commit 2487e88d); the evidence, the shapes, the boundary set, the
#: lane table, the unmeasured and removed genes, the reference and the
#: follow-ups are generated here instead, so nothing that was published is
#: lost and `check` still holds every line to its ledger.
EVIDENCE_MD = ROOT / "docs" / "GENE_RANKING_EVIDENCE.md"
NOTES_MD = ROOT / "docs" / "gene_ranking_notes.md"

#: How much of a gene's sentence the Description column carries. Widened
#: 160 → 480 on 2026-08-22 (operator: "three times as wide"): the longest
#: first sentence in the registry is 249 characters, so every description
#: now prints whole and the "…" that clipped 16 of them is gone.
DESCRIPTION_CHARS = 480

#: The en dash this table prints for a cell no screen can fill.
#: ⚠ A MODULE CONSTANT RATHER THAN AN ESCAPE INSIDE AN f-STRING. A
#: backslash in an f-string's expression part is a syntax error before
#: Python 3.12, so #2329's `f"{'\\u2013' if ...}"` made this whole file
#: unparseable on the fleet's macOS seats, which run the system 3.9 —
#: the ranking could not be regenerated there at all. CI's newer Python
#: accepted it, so nothing failed until a seat tried to run it.
EN_DASH = "\u2013"


# ⭐ `column_se` and `POWER_80` live in the ledger half of this file (#2300 put the
# arithmetic beside the `wins_per_10k` it halves; that function lives there,
# and so now does the precision-weighted posterior that consumes both). They
# are imported above, so `ranking.column_se` still resolves and the printed
# band, the printed column and the deployment decision remain one arithmetic.


#: A seat wins 1-in-`players` by chance, so an unpaired estimate of the column
#: would carry this much error per pair. Every screen beats it, by however much
#: its foldover actually cancels; the ratio is the only honest account of why
#: two screens of the same size resolve differently.
def unpaired_constant(players: float) -> float:
    """`column_se × sqrt(pairs)` for independent Bernoulli arms — the no-pairing
    baseline a screen's own constant is measured against."""
    chance = 1.0 / players if players else 1.0 / 6.0
    return math.sqrt(2 * chance * (1 - chance)) * 100 * (PER / 200.0)


def resolutions(ledger: dict) -> list[dict]:
    """What each screen can actually resolve, from its own errors.

    The median gene's column standard error times `POWER_80`, plus the *pairing
    gain* — how far the screen's own error per pair sits below the unpaired
    baseline. A foldover only cancels to the extent its two arms play a similar
    game, so the gain is a reading about the genes, not about the design:
    a gene that rarely fires leaves most pairs identical and cancels almost
    everything, while a whole-genome screen flips every gene between arms and
    cancels almost nothing.

    ⚠ Gene count is NOT the driver, though it looks like one and this docstring
    used to say it was. The repository's own screens refute it: the one-gene
    `h1` at 7,200 pairs reads a WIDER band than the four-gene `s6` at 6,000.
    What separates them is the 3.3x gain on `s7`'s rarely-firing
    `idle-faith-patronage` against 1.28x on `h1`'s `holy-lane-parity`, which
    changes nearly every game. Read the screen's own row; do not reason from
    how many genes it carried. Newest first.
    """
    out = []
    for src in ledger["sources"]:
        data = json.loads((ROOT / src["path"]).read_text())
        errors = sorted(
            column_se(float(gene["win_se_pp"]))
            for gene in data.get("genes", [])
            if gene.get("win_se_pp") is not None
        )
        if not errors:
            continue
        median = errors[len(errors) // 2]
        pairs = int(data.get("complete_pairs", 0))
        players = seats_per_game(data)
        unpaired = unpaired_constant(players)
        out.append({
            "name": Path(src["path"]).name,
            "shape": src["shape"],
            "genes": len(errors),
            "seats": source_seats(data),
            "pairs": pairs,
            "se": median,
            "band": POWER_80 * median,
            "gain": unpaired / (median * math.sqrt(pairs)) if pairs else 0.0,
        })
    return list(reversed(out))
FLAGS_RS = ROOT / "src" / "ai" / "advanced" / "treatment_flags.rs"


def registry() -> dict[str, tuple[str, str]]:
    """Every registered gene: tag → (field, toggle name), from the gene
    registry (`src/ai/advanced/genes.rs`, read by `py`). The
    toggle names need not exactly match field names."""
    return {row.tag: (row.field, row.toggle) for row in genes()}


ADVANCED_RS = ROOT / "src" / "ai" / "advanced.rs"
AI_RS = ROOT / "src" / "ai.rs"


def _first_sentence(doc_lines: str) -> str:
    doc = " ".join(line.strip().lstrip("/").strip() for line in doc_lines.splitlines())
    doc = re.sub(r"\s+", " ", doc).strip()
    # The ★ banners and ⚠ marks are emphasis, not prose.
    doc = re.sub(r"^[★⚠\s]+", "", doc)
    sentence = re.split(r"(?<=[.!?])\s", doc, maxsplit=1)[0]
    sentence = re.sub(r"\[`([^`]+)`\]", r"`\1`", sentence)
    if len(sentence) > DESCRIPTION_CHARS:
        sentence = sentence[: DESCRIPTION_CHARS - 3].rstrip() + "…"
    return sentence


#: An `enable_<toggle>` preceded by its doc-comment block, anywhere in
#: `treatment_flags.rs`: a hand-written `pub fn enable_<toggle>(` or a
#: `toggles!` entry `<flag> => enable_<toggle>,`. group(1) is the doc lines,
#: group(2) the toggle name.
_ENABLE_FN_DOC = re.compile(
    r"((?:[ \t]*///[^\n]*\n)+)[ \t]*(?:pub fn |[a-z0-9_.]+ => )enable_([a-z0-9_]+)[(,]")
#: `<field>: bool,` preceded by its doc-comment block, anywhere in
#: `advanced.rs` / `ai.rs`. group(1) is the doc lines, group(2) the field name.
_FIELD_DOC = re.compile(
    r"((?:[ \t]*///[^\n]*\n)+)[ \t]*(?:pub(?:\(crate\))? )?([a-z0-9_]+): bool,")


def _doc_index(text: str, pattern: re.Pattern) -> dict[str, str]:
    """name → its doc-comment block (group 1), for every `pattern` match in
    `text`, keeping the first (leftmost) block when a name repeats — exactly
    what a per-name `re.search(pattern_for_that_name, text)` would have
    returned, but from one `finditer` pass over the whole text instead of one
    scan per name. `descriptions()` used to run a `re.search` like this per
    gene per source (213 genes × 2 = 426 calls on the real registry): 10.9 s
    of the 14.45 s `check` baseline, because the nested-quantifier doc-comment
    group backtracks badly on every miss over these multi-megabyte files."""
    index: dict[str, str] = {}
    for match in pattern.finditer(text):
        name = match.group(2)
        if name not in index:
            index[name] = match.group(1)
    return index


def descriptions() -> dict[str, str]:
    """tag → one sentence: the `enable_<field>` toggle's doc, or — when that is
    missing or only says "See …" — the flag field's own doc in `advanced.rs` /
    `ai.rs`."""
    reg = registry()
    flags = FLAGS_RS.read_text()
    fields = ADVANCED_RS.read_text() + "\n" + AI_RS.read_text()
    toggle_docs = _doc_index(flags, _ENABLE_FN_DOC)
    field_docs = _doc_index(fields, _FIELD_DOC)
    out: dict[str, str] = {}
    for tag, (field, toggle) in reg.items():
        candidates = []
        doc = toggle_docs.get(toggle)
        if doc is not None:
            candidates.append(_first_sentence(doc))
        doc = field_docs.get(field)
        if doc is not None:
            candidates.append(_first_sentence(doc))
        usable = [c for c in candidates if c and not c.startswith("See ")]
        out[tag] = (usable or candidates or [""])[0]
    return out


def measurements_from_source(data: dict, name: str, shape: str) -> dict[str, dict]:
    """One source's per-gene observations, retaining real on/off seat counts."""
    rows: dict[str, dict] = {}
    source_total_seats = source_seats(data)
    epoch = player_epoch(profile_of(data))
    for gene in data.get("genes", []):
        # Only legacy sources need this fallback. Do not evaluate it for an
        # independent batch that recorded both arms but no `pairs`.
        legacy_arm_seats = None
        if gene.get("n_on") is None or gene.get("n_off") is None:
            legacy_arm_seats = seat_pairs(gene_seats(gene))
        rows[gene["tag"]] = {
            **({"player_epoch": epoch} if epoch is not None else {}),
            "win_on": float(gene["win_on"]),
            "win_off": float(gene["win_off"]),
            "n_on": int(gene["n_on"] if gene.get("n_on") is not None else legacy_arm_seats),
            "n_off": int(gene["n_off"] if gene.get("n_off") is not None else legacy_arm_seats),
            "win_z": float(gene["win_z"]),
            "share_z": float(gene["share_z"]),
            "win_delta_pp": float(gene["win_delta_pp"]),
            "win_se_pp": (None if gene.get("win_se_pp") is None
                          else float(gene["win_se_pp"])),
            "share_delta_pp": float(gene["share_delta_pp"]),
            "shape": shape,
            "source": name,
            "source_seats": source_total_seats,
            "players": seats_per_game(data),
            "cost_clock": data.get("cost_clock"),
            "compute_cost_pct": gene.get("compute_cost_pct"),
            "compute_cost_se_pct": gene.get("compute_cost_se_pct"),
            "time_cost_pct": gene.get("time_cost_pct"),
            "time_cost_se_pct": gene.get("time_cost_se_pct"),
            "science_pace": science_pace_of(gene),
        }
    return rows


def load_sources(ledger: dict) -> tuple[dict[str, list[dict]], dict[str, str]]:
    """Authoritative per-gene history, oldest source first."""
    history: dict[str, list[dict]] = {}
    newest_src: dict[str, str] = {}
    for src in ledger["sources"]:
        data = json.loads((ROOT / src["path"]).read_text())
        name = Path(src["path"]).name
        for tag, row in measurements_from_source(data, name, src["shape"]).items():
            history.setdefault(tag, []).append(row)
            newest_src[tag] = name
    return {tag: current_player_evidence(rows) for tag, rows in history.items()}, newest_src


def load_reporting_batches(ledger: dict) -> list[dict]:
    """The three fixed batch columns, newest first, with their source rows."""
    batches = []
    contracts = set()
    for meta in ledger.get("reporting_batches", []):
        data = load_source(ROOT / meta["path"])
        profile = data.get("profile", {})
        contracts.add(evidence_floor.contract_of(profile))
        name = Path(meta["path"]).name
        batches.append({
            "meta": meta,
            "rows": measurements_from_source(data, name, meta["shape"]),
        })
    if len(contracts) > 1:
        raise SystemExit("reporting batches mix player/visibility contracts or target mixes; start a fresh reporting epoch")
    return batches


def load_display_sources(ledger: dict) -> tuple[dict[str, list[dict]], dict[str, str]]:
    """Display history: ledger evidence plus any fixed display batch.

    Existing authoritative sources are never counted twice when they also
    occupy a fixed batch slot.  A display-only batch therefore refreshes the
    table totals and rankings while the deployment ledger stays byte-for-byte
    tied to its own sources.
    """
    # The table presents the fixed slots newest first. History readers walk
    # backwards for the latest measurement. Put a shared source in its fixed
    # slot so even an authoritative Last Batch remains last in the history.
    batches = load_reporting_batches(ledger)
    fixed = {str(batch["meta"]["path"]) for batch in batches}
    earlier = [src for src in ledger["sources"] if str(src["path"]) not in fixed]
    history, _ = load_sources({**ledger, "sources": earlier})
    for batch in reversed(batches):
        for tag, row in batch["rows"].items():
            history.setdefault(tag, []).append(row)
    history = {tag: current_player_evidence(rows) for tag, rows in history.items()}
    newest_src = {tag: rows[-1]["source"] for tag, rows in history.items() if rows}
    return history, newest_src


def fmt_int(n: float) -> str:
    return f"{int(round(n)):,}"


def total_seat_batch_wins_value(row: dict) -> float:
    """Unrounded on-arm excess, normalized to 10,000 *total* player seats.

    This keeps the displayed chance expectation at 1,667 wins per 10,000
    seats even when a default-on gene occupies roughly three quarters of an
    independent screen's seats.
    """
    players = row["players"]
    chance = 1.0 / players if players else 1.0 / 6.0
    return (row["win_on"] - chance) * row["n_on"] * PER / row["source_seats"]


def total_seat_batch_wins(row: dict) -> int:
    """The rounded table cell for :func:`total_seat_batch_wins_value`."""
    return round(total_seat_batch_wins_value(row))


def reporting_batch_cell(batch: dict | None, tag: str) -> str:
    if batch is None or tag not in batch["rows"]:
        return EN_DASH
    return f"{total_seat_batch_wins(batch['rows'][tag]):+d}"


def science_pace_of(gene: dict) -> dict | None:
    """One source's `science_pace` block for a gene, or None when absent.

    `--analyze` writes `null` for a file whose rows predate the field (never a
    Δ of zero), and a source older than the field has no key at all; both read
    as None here, so the column stays blank rather than printing a zero.
    A published batch leaves out what the gene's row already says
    (`continuous_batch_scheduler.said_once`): the two counts, which are the
    row's own, and `z`, which is `diff / se`.
    """
    pace = gene.get("science_pace")
    if not isinstance(pace, dict) or pace.get("diff") is None:
        return None
    diff, se = float(pace["diff"]), None if pace.get("se") is None else float(pace["se"])
    return {
        "diff": diff,
        "se": se,
        "z": float(pace["z"] or 0.0) if "z" in pace else diff / se if se else 0.0,
        "n_on": int(pace.get("n_on", gene.get("n_on")) or 0),
        "n_off": int(pace.get("n_off", gene.get("n_off")) or 0),
    }


def reporting_batch_header(label: str, batch: dict | None) -> str:
    interval = "start=not recorded; end=not recorded"
    if batch is None:
        return (f"Wins ± /10k total seats — {label} "
                f"(n=not recorded; games/min=not recorded; {interval})")
    timing = batch["meta"].get("continuous_batch_timing")
    if not isinstance(timing, dict):
        rate = "games/min=not recorded"
    else:
        rate = (f"{timing['completed_games'] * 60 / timing['elapsed_seconds']:.1f} "
                "games/min")
        def formatted_time(key: str) -> str:
            timestamp = dt.datetime.fromisoformat(timing[key].replace("Z", "+00:00"))
            return timestamp.astimezone(dt.timezone.utc).strftime("%m-%d-%H-%M")

        interval = (f"start={formatted_time('started_at')} UTC; "
                    f"end={formatted_time('completed_at')} UTC")
    return (f"Wins ± /10k total seats — {label} "
            f"(n={fmt_int(batch['meta']['seats'])} total seats; {rate}; {interval})")


def diff_cell(history: list[dict]) -> str:
    """Render the whole on−off win-rate difference as a percentage.

    The figure is `gene_ledger.pooled_win_diff_pp`, published as evidence
    beside the batch rule's default. Positive values intentionally have no
    leading plus; negative values retain their minus sign.
    """
    return f"{pooled_win_diff_pp(history):.2f}%"


#: A single-gene direct arm's default size, in matched seat pairs: the 1,200
#: map pairs `2026-08-22-h1` actually played. `--boundary --arm-pairs N` moves
#: it; the precision at that size is measured, not modelled (see
#: `gene_ledger.direct_arm_constant`).
ARM_PAIRS = 7200

#: The largest direct arm worth proposing, in matched seat pairs. 60,000 is
#: 10,000 map pairs at the screen's six seats — one standard batch. A gene
#: that needs more than a whole batch to resolve on its own is a gene to leave
#: to the next whole-genome screen, not to aim an arm at.
FEASIBLE_ARM_PAIRS = 60_000

#: How many boundary genes the printed `--genes` argument list carries.
BOUNDARY_SUGGESTIONS = 8

#: The lane modules whose flag fields make a gene a **lane gene** — discovered
#: from the code, never listed here. A lane gene serves one victory lane, and
#: `docs/GENE_SCREEN.md` pre-registers how it is judged.
LANE_MODULES = (ROOT / "src" / "ai" / "advanced" / "victory_lane.rs",)


def lane_tags() -> list[str]:
    """Every gene whose flag field a victory-lane module reads, in registry
    order.

    Discovered, never listed: `AGENTS.md`'s own rule is that a hand-written
    list is complete the day it is written. A gene joins this set by being
    read in `victory_lane.rs`, which is the same act that makes it a lane
    gene at all."""
    read = set()
    for path in LANE_MODULES:
        read |= set(re.findall(r"self\.([a-z0-9_]+)", path.read_text()))
    reg = registry()
    return [tag for tag in screenable_tags()
            if tag in reg and reg[tag][0] in read]


def analyses(ledger: dict) -> list[dict]:
    """Each ledger source with its loaded analysis, for the statistics that
    need the file rather than the recorded summary."""
    return [
        {
            "name": Path(src["path"]).name,
            "shape": src["shape"],
            "analysis": json.loads((ROOT / src["path"]).read_text()),
        }
        for src in ledger["sources"]
    ]


def posterior_cell(posterior: dict | None) -> str:
    """`+45 [−24, +114]` — the pooled effect and its 95% interval, in the win
    column's own units, so it reads directly against the two columns beside
    it."""
    if posterior is None:
        return "\u2013"
    return (f"{posterior['effect']:+.0f} "
            f"[{posterior['lo']:+.0f}, {posterior['hi']:+.0f}]")


def probability_cell(posterior: dict | None) -> str:
    """`P(effect > 0)`. This is where the shrinkage shows: two genes can print
    the same `+30` and land at 90% and 99.8% because their screens resolve
    ±64 and ±29."""
    if posterior is None:
        return "\u2013"
    return f"{100 * posterior['p_positive']:.1f}%"


def share_verdict(share_z: float) -> str:
    """The screen's own `*` convention, on the score-share axis alone."""
    if share_z >= 2.0:
        return "helps *"
    if share_z <= -2.0:
        return "hurts *"
    return "~"


def share_cell(history: list[dict]) -> str:
    """The newest screen's score-share contrast and its verdict.

    Published beside the win columns because, at the standing 250-turn Online
    clock, a science or congress gene cannot pay on the win axis at all — science and diplomatic
    victories land at median t283 and t285, so they are 1–2% of endings. A
    lane gene's evidence is here or nowhere. `docs/GENE_SCREEN.md` carries the
    pre-registered interpretation for reading it."""
    newest = history[-1]
    z = newest["share_z"]
    return f"{newest['share_delta_pp']:+.2f} (z {z:+.2f}) {share_verdict(z)}"


def posterior_of(history: list[dict]) -> dict | None:
    """The published pool: every screen at a shape `POSTERIOR_SHAPES` admits."""
    return pooled_posterior(history, POSTERIOR_SHAPES)


def evidence_table(ledger: dict, measured: dict[str, list[dict]]) -> list[dict]:
    """Every measured, screenable gene's default and posterior evidence."""
    # The screen's own universe only. Host-only flags are governed by their
    # bundles rather than the ledger, so they are not ranked and must not
    # appear in this evidence table.
    screenable = set(screenable_tags())
    rows = []
    for gene in ledger["genes"]:
        history = measured.get(gene["tag"])
        if not history or gene["tag"] not in screenable:
            continue
        posterior = posterior_of(history)
        effect = None if posterior is None else posterior["effect"]
        se = None if posterior is None else posterior["se"]
        row = {
            "tag": gene["tag"],
            "default_on": bool(gene["default_on"]),
            "posterior": posterior,
            "call": posterior_call(effect, se),
        }
        rows.append(row)
    return rows


def boundary_table(ledger: dict, measured: dict[str, list[dict]],
                   arm_pairs: int = ARM_PAIRS) -> tuple[list[dict], tuple[float, str] | None]:
    """The genes whose interval straddles the decision line, ranked by what one
    single-gene direct arm would buy.

    ⚠ THE EFFICIENT PLAN IS TWO STAGE, and this is its second stage. The
    whole-genome foldover is the efficient way to RANK — p10 priced 75 genes at
    ±51 each on 17,574 seat pairs, and the same budget split into 75 single-gene
    screens would give ±146 each, about 8× worse per gene. A single-gene arm
    resolves far tighter per pair once it is aimed (`s7`: ±29 on 6,000 pairs, a
    3.32× pairing gain against p10's 1.09%). So the screen ranks and the direct
    arms resolve the boundary; a partial or blocked foldover is neither, and
    `docs/GENE_SCREEN.md` records the arithmetic."""
    arm = direct_arm_constant(analyses(ledger))
    rows = []
    for row in evidence_table(ledger, measured):
        if row["call"] != "unresolved" or row["posterior"] is None:
            continue
        effect, se = row["posterior"]["effect"], row["posterior"]["se"]
        entry = dict(row)
        if arm is not None:
            constant = arm[0]
            entry["needs"] = arm_pairs_to_resolve(effect, se, constant)
            entry["buys"] = arm_information_value(
                effect, se, constant / math.sqrt(arm_pairs), row["default_on"])
        else:  # pragma: no cover - the ledger has always had a single-gene arm
            entry["needs"], entry["buys"] = None, 0.0
        rows.append(entry)
    rows.sort(key=lambda r: (-r["buys"], r["tag"]))
    return rows, arm


def cost_cell(history: list[dict], value: str, uncertainty: str) -> str:
    """The newest usable cost reading, with one-standard-error
    uncertainty. Old analysis JSON predates the timing estimator and therefore
    carries no cost rather than a made-up zero."""
    for measurement in reversed(history):
        point = measurement.get(value)
        se = measurement.get(uncertainty)
        if point is None or se is None:
            continue
        point, se = float(point), float(se)
        if math.isfinite(point) and math.isfinite(se):
            return f"{point:+.2f}% ±{se:.2f}%"
    return "–"


def evidence_sections(ledger: dict, measured: dict[str, list[dict]],
                      desc: dict[str, str]) -> list[str]:
    """The evidence tables beside the recorded deployment selection."""
    rows = evidence_table(ledger, measured)
    decided_on = [r for r in rows if r["call"] == "on"]
    decided_off = [r for r in rows if r["call"] == "off"]
    straddle = [r for r in rows if r["call"] == "unresolved"]
    retained = ledger["rules"]["deployment_policy"] == RETAINED_DEPLOYMENT_POLICY
    heading = ("## Evidence beside the retained deployment selection" if retained
               else "## Evidence beside the batch rule")
    policy_explanation = (
        "This is a reporting-only publication: the selected deployment genome is decided by "
        "each gene's completed-total-seat-weighted average over its available readings in the "
        "latest three reporting batches, with hysteresis against the previous published "
        "selection (operator, 2026-09-09) — a gene that was off turns on only strictly above "
        "+3 wins per 10,000 total seats, and a gene that was on stays on unless strictly below "
        "−3, so one batch's bounce cannot flip a default (the ledger's `rules.hysteresis_held` "
        "names the genes kept that way); when versions of the same gene both qualify, "
        "only the higher-average version ships. Every other screenable gene is off. Later table "
        "rotations retain that explicit selection while refreshing evidence, so a historical "
        "batch cannot silently rewrite the live genome."
        if retained else
        "The deployment genome follows the batch rule (operator, 2026-08-25): a gene's three "
        "batch columns in `GENE_HEURISTIC_RANKING.md` decide its default — all three positive, "
        "or two of three with a mean above +7, turns it on; two or three negative turns it "
        "off; a gene with one or two batches turns on when exactly one is positive and the mean "
        "is above +7, or when both of two are positive; below −10 in all three removes it from "
        "the gene pool; anything else is off. The win columns, pooled *Diff*, posterior, and "
        "score-share readings below are evidence beside that answer, not a second rule; a new "
        "batch re-decides every default when it enters (`python3 tools/genes.py write`)."
    )
    lines = [
        "",
        heading,
        "",
        policy_explanation,
        "",
        "*Posterior (95% CI)* is a random-effects (DerSimonian\u2013Laird) inverse-variance "
        "pool of every screen's on\u2212off difference on the win column's scale. It weights each "
        "screen by its standard error and carries between-screen disagreement in the interval; "
        "`P(>0)` makes the resulting precision visible.",
        "",
        "### What the posterior resolves",
        "",
        f"Of {len(rows)} priced genes the interval clears zero for **{len(decided_on)} "
        f"upward** and **{len(decided_off)} downward**; **{len(straddle)} straddle zero**. "
        "Those are evidence states, not automatic deployment calls.",
        "",
        "| Gene | Posterior (95% CI) | P(>0) | Screens | Default | Evidence call |",
        "|---|---:|---:|---:|---|---|",
    ]
    for row in decided_on + decided_off:
        lines.append(
            f"| `{row['tag']}` | {posterior_cell(row['posterior'])} | "
            f"{probability_cell(row['posterior'])} | {row['posterior']['screens']} | "
            f"{'on' if row['default_on'] else 'off'} | **{row['call']}** |"
        )

    lines += shape_section(ledger, measured, rows)
    lines += boundary_section(ledger, measured)
    lines += lane_section(ledger, measured, desc)
    return lines


def shape_section(ledger: dict, measured: dict[str, list[dict]],
                  rows: list[dict]) -> list[str]:
    """Legacy, standard and pooled \u2014 side by side, because pooling two
    instruments that disagree is the one thing a pooled estimate must not do
    silently."""
    shapes: dict[str, dict] = {}
    for src in ledger["sources"]:
        entry = shapes.setdefault(src["shape"], {"sources": 0, "seats": 0})
        entry["sources"] += 1
        entry["seats"] += int(src["seats"])
    ranked = {row["tag"] for row in rows}
    for shape in shapes:
        shapes[shape]["genes"] = sum(
            1 for tag, history in measured.items()
            if tag in ranked and any(m["shape"] == shape for m in history))

    lines = [
        "",
        "## The two shapes, apart",
        "",
        "`\u03c4` (tau) is the between-screen standard deviation the random-effects pool "
        "estimates. It is the statistic that answers *\u201cis 'both columns positive' two "
        "confirmations?\u201d*: when screens agree to within their errors it is zero and the "
        "pool is the ordinary inverse-variance one; when they do not, it widens the "
        "interval instead of averaging two worlds into a confident wrong answer. "
        f"`POSTERIOR_SHAPES` in `tools/genes.py` says which shapes the published "
        f"pool admits and is currently `{', '.join(POSTERIOR_SHAPES)}`.",
        "",
        "| Shape | Sources | Player seats | Genes priced |",
        "|---|---:|---:|---:|",
    ]
    for shape in ("standard", "legacy"):
        entry = shapes.get(shape, {"sources": 0, "seats": 0, "genes": 0})
        lines.append(f"| {shape} | {entry['sources']} | {fmt_int(entry['seats'])} | "
                     f"{entry['genes']} |")

    both = []
    for row in rows:
        history = measured[row["tag"]]
        legacy = pooled_posterior(history, ("legacy",))
        standard = pooled_posterior(history, ("standard",))
        if legacy is None or standard is None:
            continue
        pooled = pooled_posterior(history)
        both.append((row["tag"], legacy, standard, pooled))
    if not both:
        lines += [
            "",
            "\u26a0 **No `standard` source is in the ledger yet**, so every figure in this "
            "file is the retired Pangaea instrument and the per-gene split below is empty. "
            "It fills the moment a screen at the deployment shape enters "
            "`docs/gene_ledger.json`, and `docs/gene_ranking_notes.md` carries what the "
            "first one already says about the genes it disagrees with.",
        ]
        return lines

    lines += [
        "",
        "Genes priced at both shapes. **A row whose two intervals do not overlap is not a "
        "gene with one number; it is two instruments disagreeing**, and the pooled column "
        "beside it should be read as a warning rather than an answer.",
        "",
        "| Gene | legacy | standard | pooled | \u03c4 | overlap |",
        "|---|---:|---:|---:|---:|---|",
    ]
    for tag, legacy, standard, pooled in both:
        overlap = legacy["lo"] <= standard["hi"] and standard["lo"] <= legacy["hi"]
        lines.append(
            f"| `{tag}` | {posterior_cell(legacy)} | {posterior_cell(standard)} | "
            f"{posterior_cell(pooled)} | {pooled['tau']:.0f} | "
            f"{'yes' if overlap else '**no**'} |"
        )
    return lines


def boundary_section(ledger: dict, measured: dict[str, list[dict]]) -> list[str]:
    """The straddlers, ranked by what one direct arm would buy, with the
    `--genes` list an operator can paste."""
    rows, arm = boundary_table(ledger, measured)
    retained = ledger["rules"]["deployment_policy"] == RETAINED_DEPLOYMENT_POLICY
    default_context = (
        "the evidence likes that the retained genome holds off"
        if retained else "the evidence likes that the batch rule holds off"
    )
    lines = [
        "",
        "## Where a direct arm pays: the boundary genes",
        "",
        "**The efficient plan is two stage, and it is not a partial foldover.** The "
        "whole-genome screen is the efficient way to RANK: `p10` priced 75 genes at "
        "\u00b151 each on 17,574 seat pairs, and the same budget split into 75 single-gene "
        "screens of 234 pairs would give \u00b1145 each even at the best pairing gain this "
        "repository has measured \u2014 2.84\u00d7 wider, which is **8\u00d7 the games** for the "
        "same band. A single-gene arm resolves far tighter per pair once it is aimed "
        "(`s7`: \u00b129 on 6,000 pairs at a 3.32\u00d7 pairing gain, against `p10`'s "
        "1.09\u00d7). So the screen ranks and direct arms resolve the boundary. "
        "`docs/GENE_SCREEN.md` carries the arithmetic; do not re-derive it into a "
        "blocked or partial foldover, which is neither stage \u2014 four-gene `s6` "
        "resolves \u00b164 over 6,000 pairs where one-gene `s7` resolves \u00b129 over the "
        "same 6,000.",
        "",
    ]
    if arm is None:  # pragma: no cover - the ledger has always had one
        lines.append("No single-gene arm in the ledger to size the next one from.")
        return lines
    constant, name = arm
    lines += [
        f"*Buys* is the expected value of one direct arm of **{fmt_int(ARM_PAIRS)} seat "
        "pairs**, in wins per 10,000 on-arm seats, read against the gene's **default** "
        "state \u2014 so a gene the evidence likes and the genome already plays has little "
        "to buy, and a gene " + default_context + " has the whole "
        "effect to buy. *Pairs to resolve* is how many matched seat pairs that arm needs "
        "before the combined interval clears zero, if it reads the gene's current pooled "
        f"effect. Both are sized from `{name}`, the widest single-gene arm this "
        f"repository has actually run ({constant / math.sqrt(ARM_PAIRS):.1f} per-column SE "
        f"at {fmt_int(ARM_PAIRS)} pairs) \u2014 the conservative end, since a gene that "
        "rarely fires cancels far more and resolves tighter.",
        "",
        "| Gene | Posterior (95% CI) | P(>0) | Default | Buys | Pairs to resolve |",
        "|---|---:|---:|---|---:|---:|",
    ]
    for row in rows:
        needs = row["needs"]
        lines.append(
            f"| `{row['tag']}` | {posterior_cell(row['posterior'])} | "
            f"{probability_cell(row['posterior'])} | "
            f"{'on' if row['default_on'] else 'off'} | {row['buys']:+.1f} | "
            f"{EN_DASH if needs is None else fmt_int(needs)} |"
        )
    feasible = [r for r in rows
                if r["needs"] is not None and 0 < r["needs"] <= FEASIBLE_ARM_PAIRS]
    if feasible:
        lines += [
            "",
            f"The top {min(len(feasible), BOUNDARY_SUGGESTIONS)} that one batch could "
            f"actually resolve (\u2264 {fmt_int(FEASIBLE_ARM_PAIRS)} seat pairs each), as an "
            "argument list:",
            "",
            "```sh",
            "gene_screen --genes "
            + ",".join(r["tag"] for r in feasible[:BOUNDARY_SUGGESTIONS]),
            "```",
            "",
            "`python3 tools/genes.py boundary` prints this list on its "
            "own, with `--arm-pairs` and `--max-arm-pairs` to size it.",
        ]
    return lines


def lane_section(ledger: dict, measured: dict[str, list[dict]],
                 desc: dict[str, str]) -> list[str]:
    """The lane genes, judged on the axis they can actually pay on."""
    tags = lane_tags()
    selected = set(ledger["rules"]["deployment_genome"])
    verdicts = {g["tag"]: g for g in ledger["genes"]}
    lines = [
        "",
        "## Lane genes and the share axis",
        "",
        "At the standing 250-turn Online clock a **science or congress gene cannot pay "
        "through the win axis at all**: science and diplomatic victories land at median "
        "t283 and t285, past the clock, so they are 1\u20132% of endings and "
        "`docs/VICTORY_GENES.md` records **science 0/8** and **diplomacy 1/8** for exactly "
        "that reason. The seat a lane gene would have carried to a science victory shows "
        "up as a score win or a score loss instead. The decision axis stays WINS \u2014 "
        "`docs/GENOME.md` records what happened the one time selection ran on a correlate "
        "\u2014 so the share reading is a **pre-registered secondary**, fixed in "
        "`docs/GENE_SCREEN.md` before the next screen rather than chosen after it.",
        "",
        "The set is discovered from the code: every gene whose flag field "
        "`src/ai/advanced/victory_lane.rs` reads. A gene joins it by being a lane gene, "
        "not by being listed here.",
        "",
        "| Lane gene | Default | ± Wins / 10k seats | Share Δpp (z) | Posterior (95% CI) | Status |",
        "|---|---|---:|---|---:|---|",
    ]
    for tag in tags:
        gene = verdicts.get(tag, {})
        history = measured.get(tag)
        default = "**on**" if tag in selected else "off"
        if not history:
            lines.append(
                f"| `{tag}` | {default} | \u2013 | \u2013 | \u2013 | awaiting its first "
                "screen |"
            )
            continue
        posterior = posterior_of(history)
        lines.append(
            f"| `{tag}` | {default} | "
            f"{wins_per(history[-1]['win_on'], history[-1]['players']):+d} | "
            f"{share_cell(history)} | {posterior_cell(posterior)} | "
            f"{gene.get('verdict', 'unmeasured')} |"
        )
    return lines


def render(ledger: dict) -> str:
    """`GENE_HEURISTIC_RANKING.md`: the operator's heading and the ranked table."""
    return render_parts(ledger)[0]


def render_evidence(ledger: dict) -> str:
    """`docs/GENE_RANKING_EVIDENCE.md`: everything under the table."""
    return render_parts(ledger)[1]


def render_parts(ledger: dict) -> tuple[str, str]:
    authoritative_measured, _ = load_sources(ledger)
    measured, newest_src = load_display_sources(ledger)
    reporting = load_reporting_batches(ledger)
    reporting_slots = reporting + [None] * (len(REPORTING_BATCH_LABELS) - len(reporting))
    tags = screenable_tags()
    desc = descriptions()
    verdict = {g["tag"]: g for g in ledger["genes"]}
    selected = set(ledger["rules"]["deployment_genome"])
    # A reporting batch can price a screenable gene — and the rule turn it on
    # — before an authoritative source has supplied its GeneVerdict. Carry the
    # rule's answer into the display and family helpers instead of falling
    # back to an accidental "off" merely because that row is still unmeasured.
    for tag in selected:
        verdict.setdefault(tag, {"default_on": True})
    reg = registry()
    retained = ledger["rules"]["deployment_policy"] == RETAINED_DEPLOYMENT_POLICY

    if retained:
        default_authority = (
            "the explicit retained selection (`docs/gene_ledger.json`, "
            "`rules.deployment_genome`): a gene that was off turns on only when its available "
            "readings in the latest three reporting batches have a completed-total-seat-weighted "
            "average strictly above +3 wins per 10,000 total seats, and a gene that was on "
            "(`rules.prior_deployment_genome`) stays on unless that average is strictly below "
            "−3; qualifying versions compete by that average and every other "
            "screenable gene is off."
        )
        pins_reference = (
            "**Selected defaults.** No named overrides remain: the deployed set is exactly "
            "the completed-total-seat-weighted latest-three selection with hysteresis — off "
            "turns on above +3, on turns off below −3 — with the "
            "higher-average version winning any family collision. The legacy batch-rule "
            "readings remain visible in `rules.batch_decisions`, but do not change a default "
            "during table rotation."
        )
        versioned_reference = (
            "**Versioned genes.** An improvement to a gene is a new gene `<base>-<n>` "
            "(`docs/GENE_SCREEN.md`, *Versioning a gene*), priced on its own row: a version's "
            "*on* is the seats that played that version, and every other seat — off, or a "
            "sibling version on — is its *off*. *Best version | Total versions* names the "
            "family's head (`1` is the original) and how many versions of it the code "
            "holds, on every row of the family, so `2 | 3` is three versions of which "
            "the second is best. The head is the priced version with the "
            "highest tracked wins (pooled *Diff*), ties to the higher version. A retained "
            "selection keeps its chosen version on its row alone; every version's batch rule "
            "reading remains evidence. A versioned row's *Total (on)* and *Total (off)* cells "
            "show the best two versions' rates side by side, best first, each with its own `n`. "
            "A gene with no versions is its own original and its whole family, and reads "
            "`1 | 1`; the left half is `—` for a family none of whose versions is "
            "priced yet. A family holds at most three versions; before a "
            "fourth is added the third-best by tracked wins leaves the code "
            "(`python3 tools/genes.py versions`)."
        )
        batch_provenance = (
            "**Batch provenance.** The newest displayed batch is the completed current-standard "
            "6-major Continents screen (74×46, nine city-states, Online speed through turn 250, "
            "all six victory lanes, shuffled civilizations and best-genome baseline). Its "
            "completed seats are the newest displayed evidence column. The explicit selection "
            "reads this and the prior two batches' direct on-versus-baseline win differences; "
            "later reporting-only rotations preserve the resulting defaults."
        )
        posterior_authority = "the retained deployment selection does."
        footer_authority = (
            "are published evidence; this reporting-only rotation retains the selected "
            "deployment defaults._"
        )
    else:
        default_authority = (
            "the batch rule's answer read off the three batch columns "
            "(`docs/gene_ledger.json`, `rules.batch_rule`): the batches decide, and every "
            "other column is evidence."
        )
        pins_reference = "**The operator's pins.** " + (
            "The operator names these genes **on** by hand, above the rule: "
            + ", ".join(f"`{tag}`" for tag in ledger["rules"]["operator_default_on"])
            + ". Their *Default* reads **on** whatever their batch columns say, and "
              "`rules.batch_decisions` in the ledger still records what the rule alone "
              "would have answered. Every other row's *Default* is the rule's."
            if ledger["rules"]["operator_default_on"] else
            "None: every *Default* below is the batch rule's own answer.")
        versioned_reference = (
            "**Versioned genes.** An improvement to a gene is a new gene `<base>-<n>` "
            "(`docs/GENE_SCREEN.md`, *Versioning a gene*), priced on its own row: a version's "
            "*on* is the seats that played that version, and every other seat — off, or a "
            "sibling version on — is its *off*. *Best version | Total versions* names the "
            "family's head (`1` is the original) and how many versions of it the code "
            "holds, on every row of the family, so `2 | 3` is three versions of which "
            "the second is best. The head is the priced version with the "
            "highest tracked wins (pooled *Diff*), ties to the higher version. Every version is "
            "judged by the batch rule on its own row; a family with a version on ships its head "
            "when the rule turns the head on, else the best version the rule turns on, and "
            "*Default* is **on** on that row alone. A versioned row's "
            "*Total (on)* and *Total (off)* cells show the best two versions' rates side by "
            "side, best first, each with its own `n`. A gene with no versions is its own "
            "original and its whole family, and reads `1 | 1`; the left half is `—` "
            "for a family none of whose versions is priced yet. A family holds at "
            "most three versions; before a fourth is added the third-best by tracked "
            "wins leaves the code (`python3 tools/genes.py versions`)."
        )
        batch_provenance = (
            "**Batch provenance.** The newest displayed batch is the completed current-standard "
            "6-major Continents screen (74×46, nine city-states, Online speed through turn 250, "
            "all six victory lanes, shuffled civilizations and best-genome baseline). Its "
            "completed seats are the newest of the three batch columns the rule reads, so a "
            "batch entering re-decides every default. Older displayed batches remain visible "
            "as the rule's prior and third readings."
        )
        posterior_authority = "the three batch columns do."
        footer_authority = (
            "are the wins-per-ten-thousand-total-seat readings the batch rule decides them from._"
        )

    rows = []
    unmeasured = []
    for tag in tags:
        history = measured.get(tag)
        if not history:
            unmeasured.append(tag)
            continue
        # Keep the visual ranking tied to the displayed pooled difference,
        # rather than to one screen's projected win total.  This is the same
        # quantity `diff_cell` prints below.
        rows.append((pooled_win_diff_pp(history), tag, history))
    rows.sort(key=lambda r: (-r[0], r[1]))

    removed = sorted(tag for tag in measured if tag not in reg)
    latest = {tag: history[-1] for tag, history in measured.items()}

    # Everything that explains the table, kept but moved out from in front of it:
    # the operator reads the ranking, and twenty-two lines of preamble stood
    # between the file and its first row. Carried under the table instead, so
    # nothing derived is lost and nothing derived is in the way.
    reference = [
        "Every screenable heuristic gene on the Advanced controller, ranked by the displayed "
        "pooled *Diff* from highest to lowest (alphabetically by tag on a tie). Each batch "
        "header carries its actual player-seat count and whole-batch average games/minute "
        "once; a historical artifact without scheduler timing says `not recorded` rather "
        "than guessing from its rows. Cells show the enabled arm's excess projected to 10,000 **total** player "
        "seats, where a six-player chance expectation is 1,667 wins. A dash means that batch "
        "did not screen the gene. The *Total* win-rate columns pool the displayed observations "
        "and retain their real per-gene on/off seat counts in every row. *Diff* is that display "
        "total's on rate minus off rate, in percentage points. *Default* is "
        + default_authority + " Screenable genes "
        "awaiting every displayed measurement are listed separately below without a rank.",
        "",
        pins_reference,
        "",
        versioned_reference,
        "",
        "**Reading the table.** A six-player seat wins 1-in-6 by chance, so the expected "
        "count is 1,667 wins per 10,000 total seats. The batch cells are the enabled arm's "
        "excess over that chance rate, scaled from actual completed seats; they do not invent "
        "games or seats. The independent latest batch can have unequal on/off arms, which is "
        "why the pooled *Total (on)* and *Total (off)* cells retain their own `n` on every row.",
        "",
        batch_provenance,
        "",
        "**What each screen resolves.** The median gene’s column standard error "
        f"times {POWER_80} — a two-sided 5% test at 80% power. Judge a column against "
        "the band of the screen named beside it, never against a single number for the "
        "instrument: these differ by more than three to one.",
        "",
        "*Pairing gain* is how far a screen’s error per pair sits below the unpaired "
        "baseline, and it is what separates them. A foldover cancels only to the extent "
        "its two arms play a similar game, so the gain reads on the **genes**, not the "
        "design — a gene that rarely fires leaves most pairs identical and cancels "
        "almost everything, while a whole-genome screen flips every gene between arms "
        "and cancels almost nothing. ⚠ Gene count is not the driver, though the rows "
        "below invite that reading — the falsifier is in them. `h1` carries **one** gene "
        "over **14,400 player seats** and resolves ±68 at a 1.28× gain, *wider* than "
        "four-gene `s6` over 12,000 seats. Its gene changes nearly every game; `s7`'s rarely fires. That, "
        "not the count, is the difference.",
        "",
        "| Screen | Shape | Genes | Player seats | 1 SE | ±80% power | Pairing gain |",
        "|---|---|---:|---:|---:|---:|---:|",
        *(
            f"| `{r['name']}` | {r['shape']} | {r['genes']} | {fmt_int(r['seats'])} | "
            f"{r['se']:.1f} | ±{r['band']:.0f} | {r['gain']:.2f}× |"
            for r in resolutions(ledger)
        ),
        "",
        "**P(>0).** The probability that the gene's pooled effect on the win column is "
        "positive. The pool is a random-effects (DerSimonian\u2013Laird) inverse-variance "
        "pool of **every** screen that priced the gene: each screen's on\u2212off difference "
        "weighted by its own standard error, with the between-screen disagreement (\u03c4) "
        "carried in the pool instead of assumed away, read as \u03a6(effect / se). It is the "
        "answer to two things the win columns cannot express \u2014 that the same +24 means "
        "different things from a \u00b129 screen and a \u00b164 one, and that two positive "
        "columns from screens differing in baseline, build and shape are not two "
        "confirmations (#2283/#2284 measured that: five of seven lane genes changed sign on "
        "disjoint seeds). The pooled point and its 95% interval are printed per gene in the "
        "evidence sections below; the newest screen's score-share contrast (*Share \u0394pp "
        "(z)*) is printed in the lane table, where a lane gene that cannot pay on the win "
        "axis at 250 turns shows its evidence. **P(>0) does not decide a default**; "
        + posterior_authority,
        "",
        "**Cost.** Positive is slower and negative is faster. Each cell gives the newest "
        "available estimate ± one standard error for enabling one major seat. "
        "*cost (compute)* measures the percent change in seconds per completed turn. "
        "*cost (time)* measures the change in whole-game seconds, including games that "
        "end earlier or later. Independent screens fit log times against the number of "
        "seats using each gene, with one observation per game and HC1 robust errors. "
        "They use CPU seconds when available for every timed game and wall seconds "
        "otherwise. See `cost_clock` in the source report and [Cost](docs/GENE_SCREEN.md#cost) "
        "for details. A dash means no usable measurement.",
        "",
        "Regenerate with `python3 tools/genes.py write` after every "
        "screen enters the ledger; `tools/test_genes.py` fails when this "
        "file is older than the ledger's sources.",
    ]

    # ⚠ THE TITLE AND THE COLUMN LEGEND ARE THE OPERATOR'S, AND THIS FILE IS
    # GENERATED — so they have to live HERE or every `genes.py write` erases
    # them. They were hand-written straight into `GENE_HEURISTIC_RANKING.md` on
    # 2026-08-25 (fb64960c, 76f50229) and the next regeneration would have
    # thrown them away silently, which is how a generated file quietly loses an
    # edit nobody notices is missing.
    lines = [
        *RANKING_HEADING,
        "| Rank | Gene | Description | Best version \\| Total versions | Default | P(>0) | "
        + " | ".join(
            reporting_batch_header(label, batch)
            for label, batch in zip(REPORTING_BATCH_LABELS, reporting_slots)
        )
        + " | Total (on) Win rate | Total (off) Win rate | Diff | "
        "cost (compute) | cost (time) |",
        "|---:|---|---|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|",
    ]
    for rank, (_diff, tag, history) in enumerate(rows, 1):
        v = verdict.get(tag, {})
        default = "**on**" if v.get("default_on") else "off"
        # Fixed report batches put `n` in the headers once, while each total
        # arm keeps its own real seat count below.
        last, prior, third = (
            reporting_batch_cell(batch, tag) for batch in reporting_slots
        )
        on_seats = sum(m["n_on"] for m in history)
        off_seats = sum(m["n_off"] for m in history)
        on_rate, off_rate = pooled_win_rates(history)
        # A versioned gene's row shows the best two versions' rates side by
        # side (operator, 2026-08-23); every other row shows its own.
        on_cell, off_cell = family_rate_cells(tag, tags, verdict, measured) or (
            f"{100 * on_rate:.2f}% (n={fmt_int(on_seats)})",
            f"{100 * off_rate:.2f}% (n={fmt_int(off_seats)})",
        )
        posterior = posterior_of(history)
        lines.append(
            f"| {rank} | `{tag}` | {desc.get(tag, '')} | "
            f"{best_version_cell(tag, tags, verdict, measured)} | {default} | "
            f"{probability_cell(posterior)} | {last} | {prior} | {third} | "
            f"{on_cell} | "
            f"{off_cell} | "
            f"{diff_cell(history)} | "
            f"{cost_cell(history, 'compute_cost_pct', 'compute_cost_se_pct')} | "
            f"{cost_cell(history, 'time_cost_pct', 'time_cost_se_pct')} |"
        )

    ranking = "\n".join(lines) + "\n"

    lines = [
        "# Gene ranking evidence",
        "",
        "Generated by `python3 tools/genes.py write` beside `GENE_HEURISTIC_RANKING.md`, "
        "which carries the operator's heading and the ranked table alone (operator edit, "
        "2026-08-25). Everything the ranking used to print under its table is here: the "
        "posterior evidence, the two shapes, the boundary set, the lane genes, the genes "
        "awaiting measurement, the genes removed from the code, the reference and the "
        "follow-ups. `tools/genes.py check` holds every line to the ledger's sources. "
        "`Kind::HostOnly` genes appear in none of these tables: no native screen can "
        "price one, and each is on in every live seat (`enable_live_bridge_universe` "
        "turns on every `live()` gene and the ledger never withholds an unscreened "
        "row), so `python3 tools/genes.py list` prints them `on(live)` and only "
        "`civvis_orders --without <tag>` withholds one.",
    ]
    # Evidence analysis stays tied to authoritative ledger sources; the
    # display batches are what decide the default, and are read separately.
    lines += evidence_sections(ledger, authoritative_measured, desc)

    if unmeasured:
        unmeasured_explanation = (
            "These screenable genes have no on/off result, so they receive no rank. Their "
            "displayed default remains the retained selection rather than an inference from "
            "this reporting batch."
            if retained else
            "These screenable genes have no on/off result, so they receive no rank, and "
            "the batch rule reads them as off until a batch prices them."
        )
        lines += [
            "",
            "## Awaiting measurement",
            "",
            unmeasured_explanation,
            "",
            "| Gene | Default | Description | Best version \\| Total versions |",
            "|---|---|---|---:|",
        ]
        for tag in sorted(unmeasured):
            v = verdict.get(tag, {})
            default = "**on**" if v.get("default_on") else "off"
            verdict_word = v.get("verdict", "unmeasured")
            lines.append(
                f"| `{tag}` | {default} ({verdict_word}) | {desc.get(tag, '')} | "
                f"{best_version_cell(tag, tags, verdict, measured)} |"
            )

    if removed:
        lines += [
            "",
            "## Removed from the code",
            "",
            "Genes whose code has left the repository (operator directive: the bottom of the "
            "table leaves the code), listed from their last measurement:",
            "",
            "| Gene | Wins ±/10k seats (last tracked measurement) | Win rate (on) | Win rate (off) | Source |",
            "|---|---:|---:|---:|---|",
        ]
        for tag in sorted(removed, key=lambda t: wins_per(latest[t]["win_on"], latest[t]["players"]), reverse=True):
            m, src = latest[tag], newest_src[tag]
            lines.append(
                f"| `{tag}` | {wins_per(m['win_on'], m['players']):+d} | {100 * m['win_on']:.2f}% | "
                f"{100 * m['win_off']:.2f}% | `{src}` |"
            )

    lines += ["", "## How to read this", ""] + reference

    # Hand-written follow-ups live in `docs/gene_ranking_notes.md` and are
    # carried under the table, so a reading written against one screen is
    # not lost when the table regenerates.
    if NOTES_MD.exists():
        notes = [line for line in NOTES_MD.read_text().splitlines() if not line.startswith("<!--")]
        body = "\n".join(notes).strip()
        if body:
            lines += ["", "## Follow-ups", "", body]
    sources = ", ".join(
        f"`{Path(s['path']).name}` ({s['shape']}, {s['seats']:,} seats)"
        for s in ledger["sources"]
    )
    reporting_sources = ", ".join(
        f"`{Path(s['path']).name}` ({s['seats']:,} seats)"
        for s in ledger.get("reporting_batches", [])
    )
    lines += [
        "",
        f"_Generated by `tools/genes.py` from the ledger's sources: {sources}. "
        + (f"The fixed display batches are: {reporting_sources}. " if reporting_sources else "")
        + "The deployment defaults live in `docs/gene_ledger.json`; the table's batch cells "
        + footer_authority,
        "",
    ]
    return ranking, "\n".join(lines)


def print_boundary(ledger: dict, arm_pairs: int, max_arm_pairs: int) -> None:
    """The boundary set on stdout, ending in a `--genes` list to paste.

    This is the second stage of the two-stage plan: the whole-genome screen
    ranks (75 genes at ±51 each for the budget that would give ±146 apiece
    split up), and these arms resolve what the ranking left straddling zero."""
    measured, _ = load_sources(ledger)
    rows, arm = boundary_table(ledger, measured, arm_pairs)
    if arm is None:  # pragma: no cover - the ledger has always had one
        print("no single-gene arm in the ledger to size the next one from")
        return
    constant, name = arm
    print(f"boundary genes · {len(rows)} intervals straddle zero · one direct arm of "
          f"{arm_pairs:,} seat pairs resolves ±{POWER_80 * constant / math.sqrt(arm_pairs):.0f} "
          f"(sized from {name})")
    print(f"{'gene':<32} {'posterior':>20} {'P>0':>7} {'default':>7} {'buys':>7} "
          f"{'pairs to resolve':>17}")
    for row in rows:
        needs = row["needs"]
        print(f"{row['tag']:<32} {posterior_cell(row['posterior']):>20} "
              f"{probability_cell(row['posterior']):>7} "
              f"{'on' if row['default_on'] else 'off':>7} {row['buys']:>+7.1f} "
              f"{'–' if needs is None else format(needs, ',d'):>17}")
    feasible = [r for r in rows
                if r["needs"] is not None and 0 < r["needs"] <= max_arm_pairs]
    print()
    if not feasible:
        print(f"nothing resolves inside {max_arm_pairs:,} seat pairs; the next "
              "whole-genome screen is the cheaper instrument for all of these")
        return
    print(f"# the {min(len(feasible), BOUNDARY_SUGGESTIONS)} best that one arm of "
          f"≤{max_arm_pairs:,} seat pairs resolves:")
    print("--genes " + ",".join(r["tag"] for r in feasible[:BOUNDARY_SUGGESTIONS]))


# ─────────────────────────────────────────────────────────────────────────────
# THE ONE COMMAND LINE
# ─────────────────────────────────────────────────────────────────────────────

def registry_with_block(block: str) -> str:
    """`genes.rs` with its generated verdict block replaced by `block`. The
    hand-written rows above the marker are untouched; a registry without a
    block yet gets one appended."""
    text = REGISTRY_PATH.read_text(encoding="utf-8")
    if GENERATED_BEGIN in text:
        head = text[: text.index(GENERATED_BEGIN)]
    else:
        head = text.rstrip("\n") + "\n\n"
    return head + block


def rust_block_of(text: str) -> str:
    """The generated block of a `genes.rs` text, or `""` when it has none."""
    if GENERATED_BEGIN not in text:
        return ""
    return text[text.index(GENERATED_BEGIN):]


def retained_deployment_selection(current_rules: dict,
                                 explicit_json: str | None) -> tuple[str, ...]:
    """Return the selected genome a reporting-only write must retain.

    A normal ``write`` reads the working ledger, but a publication task can
    carry older generated artifacts while it merges current source.  Its
    scheduler therefore supplies the deployment genome from that merged base
    explicitly, so evidence regeneration cannot revive an old checkpoint's
    defaults.
    """
    if explicit_json is None:
        raw = current_rules.get("deployment_genome", ())
    else:
        try:
            raw = json.loads(explicit_json)
        except json.JSONDecodeError as error:
            raise SystemExit(
                "--retained-deployment-genome must be a JSON array of gene tags") from error
    if (not isinstance(raw, (list, tuple))
            or any(not isinstance(tag, str) or not tag for tag in raw)):
        raise SystemExit(
            "retained deployment genome must be a JSON array of non-empty gene tags")
    if len(set(raw)) != len(raw):
        raise SystemExit("retained deployment genome names a gene more than once")
    return tuple(raw)


def _add_source_args(ap: argparse.ArgumentParser) -> None:
    ap.add_argument("sources", nargs="*", help="gene_screen --analyze --json outputs to enter")
    ap.add_argument(
        "--reporting-batch", action="append", default=[], metavar="FILE",
        help=("newest-first report-only batch for the ranking's three display columns; "
              "does not change deployment defaults"),
    )
    ap.add_argument(
        "--preserve-deployment-defaults", action="store_true",
        help=("record this reporting-batch rotation as evidence only and retain the "
              "current deployment genome"),
    )
    ap.add_argument(
        "--reselect-deployment-defaults", action="store_true",
        help=("replace the retained deployment genome with the current completed-total-seat-"
              "weighted latest-three-batch selection, with hysteresis against the previous "
              "published selection (the checked-in ledger's, or --prior-ledger's)"),
    )
    ap.add_argument(
        "--evidence-floor", action="store_true",
        help=("with --reselect-deployment-defaults: move only the defaults the newest "
              "reports resolve (tools/evidence_floor.py), what a batch publication runs"),
    )
    ap.add_argument(
        "--prior-ledger", metavar="FILE", default=None,
        help=("the previously published docs/gene_ledger.json whose deployment_genome is "
              "the 'currently on' state --reselect-deployment-defaults reads for its "
              "hysteresis; default: the checked-in ledger"),
    )
    ap.add_argument(
        "--retained-deployment-genome", metavar="JSON", default=None,
        help=("JSON array of default gene tags to retain with "
              "--preserve-deployment-defaults; lets a publisher retain its merged "
              "source selection even when its worktree holds older generated output"),
    )
    ap.add_argument(
        "--reporting-unverified-build", metavar="REASON", default=None,
        help=("record why every newly named reporting batch cannot have its build "
              "re-verified; requires --reporting-batch"),
    )
    ap.add_argument(
        "--retained-selection-note", metavar="REASON", default=None,
        help=("with --preserve-deployment-defaults: record why this rotation keeps the "
              "selection instead of re-picking it from the window"),
    )
    ap.add_argument("--legacy-shape", action="store_true",
                    help="record a source played away from the screen's shape as history")
    ap.add_argument("--unverified-build", metavar="REASON", default=None,
                    help="record a source whose build cannot be verified, with the reason")


def list_state(gene: Gene, selected: set[str]) -> str:
    """The deployment state `genes.py list` prints beside one registry row.

    A screenable row is on exactly when the deployment genome selects it. A
    `Kind::HostOnly` row is never in that genome — no native screen can price
    one — but it is on in every live seat: `enable_live_bridge_universe` turns
    on every `live()` gene and `apply_gene_ledger` withholds only a tag the
    ledger reads as off, which an unscreened row never is. Printing the
    genome's answer for such a row read as `off`, and that reading put
    host-only tags into `~/.civvis-live-force-on` twice (2026-08-30, 09-01);
    `on(live)` is the truthful state, and `civvis_orders --without <tag>` is
    what withholds one.
    """
    if gene.host_only:
        return "on(live)"
    return "on " if gene.tag in selected else "off"


def main(argv=None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[1])
    sub = ap.add_subparsers(dest="command", required=True)
    sub.add_parser("list", help="every gene: kind, default, verdict")
    source = sub.add_parser("source", help="enter screens as ledger sources and regenerate")
    _add_source_args(source)
    write = sub.add_parser("write", help="regenerate the ledger, the verdict block and the ranking")
    _add_source_args(write)
    check = sub.add_parser("check", help="fail if any generated file is stale")
    boundary = sub.add_parser("boundary", help="the genes one single-gene run would resolve")
    boundary.add_argument("--arm-pairs", type=int, default=ARM_PAIRS)
    boundary.add_argument("--max-arm-pairs", type=int, default=FEASIBLE_ARM_PAIRS)
    sub.add_parser("table", help="print the ledger as a table")
    arm = sub.add_parser("arm", help="the live default and the one flag that forms "
                                     "the other arm of a live screen")
    arm.add_argument("tags", nargs="*", metavar="TAG",
                     help="registry tags; every gene when none is given")
    arm.add_argument("--json", action="store_true", help="one JSON object per tag")
    versions = sub.add_parser(
        "versions", help="every versioned family ranked by tracked wins; the head, the pin, "
                         "and which version leaves before a fourth is added")
    versions.add_argument("--add", metavar="BASE",
                          help="the family a new version is about to join: names the version "
                               "to drop first when the family is full (exit 1 if it is)")
    args = ap.parse_args(argv)

    if args.command == "versions":
        return print_versions(json.loads(LEDGER_JSON.read_text()), args.add)

    if args.command == "list":
        ledger = json.loads(LEDGER_JSON.read_text()) if LEDGER_JSON.exists() else {}
        ledger_rows = {g["tag"]: g for g in ledger.get("genes", [])}
        selected = set(ledger.get("rules", {}).get("deployment_genome", ()))
        for row in genes():
            verdict = ledger_rows.get(row.tag, {})
            print(f"{row.tag:<32} {row.kind:<26} {list_state(row, selected)}  "
                  f"{verdict.get('verdict', 'unmeasured')}")
        return 0
    if args.command == "table":
        print_table(json.loads(LEDGER_JSON.read_text()))
        return 0
    if args.command == "arm":
        ledger = json.loads(LEDGER_JSON.read_text()) if LEDGER_JSON.exists() else {}
        tags = args.tags or [row.tag for row in genes()]
        status = 0
        for tag in tags:
            info = live_arm(tag, ledger)
            if info["live_default"] is None:
                status = 1
            if args.json:
                print(json.dumps(info, sort_keys=True))
            else:
                print(f"{tag:<40} {str(info['kind']):<26} "
                      f"default={str(info['live_default']):<4} "
                      f"arm={str(info['arm_flag']):<16} {info['reason']}")
        return status
    if args.command == "boundary":
        ledger = json.loads(LEDGER_JSON.read_text())
        print_boundary(ledger, args.arm_pairs, args.max_arm_pairs)
        return 0

    if args.command == "check":
        recorded = json.loads(LEDGER_JSON.read_text())
        ledger = rebuild_from_ledger(recorded)
        drift = []
        if render_json(ledger) != LEDGER_JSON.read_text():
            drift.append(str(LEDGER_JSON.relative_to(ROOT)))
        if rust_block_of(REGISTRY_PATH.read_text(encoding="utf-8")) != render_rust(ledger):
            drift.append(f"{REGISTRY} (generated block)")
        ranking, evidence = render_parts(ledger)
        if ranking != RANKING_MD.read_text():
            drift.append(str(RANKING_MD.relative_to(ROOT)))
        if not EVIDENCE_MD.exists() or evidence != EVIDENCE_MD.read_text():
            drift.append(str(EVIDENCE_MD.relative_to(ROOT)))
        if drift:
            print("genes: out of date — " + ", ".join(drift) + "; run `python3 tools/genes.py write`")
            return 1
        # ⭐ THE RULE'S ONE ACTION THIS TOOL CANNOT TAKE ITSELF: a gene below
        # −10 in all three batches leaves the gene pool, and the code has to
        # be cut by hand. Until it is, the ledger is not current.
        # ⭐ THE COMPUTE BILL MOVES WHEN THE GENOME MOVES, so it is checked
        # here rather than in a workflow of its own. `write` below records it,
        # which is what keeps this from ever being the reason a trunk is red:
        # the command that moves the genome is the command that prices the move.
        import genome_cost
        stale = genome_cost.is_stale(recorded)
        if stale is not None:
            joined, left = stale
            print("genes: the deployed genome changed and "
                  f"{genome_cost.RECORD_JSON.relative_to(ROOT)} was not re-recorded "
                  f"(joined: {', '.join(joined) or '(none)'}; "
                  f"left: {', '.join(left) or '(none)'}); "
                  "run `python3 tools/genes.py write`")
            return 1
        removals = ledger["rules"].get("removals_due", [])
        if removals:
            print("genes: the batch rule REMOVES " + ", ".join(removals) + " from the gene pool "
                  f"(below {BATCH_RULE_REMOVE_BELOW} wins/10k in all {BATCH_RULE_WINDOW} batches); "
                  "cut the gene (row, toggles, field, gated branches, tests, fires json — "
                  "`docs/GENE_SCREEN.md`, *Removing a gene*) and run `python3 tools/genes.py write`")
            return 1
        print("genes: ledger, verdict block and ranking are current")
        return 0

    # source / write
    if floor_decides(args):
        print("genes: the retained selection says the evidence floor decided it, so "
              "tools/evidence_floor.py decides it here; the genome handed in is not used")
    current = json.loads(LEDGER_JSON.read_text()) if LEDGER_JSON.exists() else None
    recorded_reporting = reporting_batches_from_ledger(current) if current else []
    recorded_reporting_notes = reporting_batch_notes_from_ledger(current) if current else {}
    entered_reporting = [Path(path).resolve() for path in args.reporting_batch]
    if args.reporting_unverified_build and not entered_reporting:
        raise SystemExit("--reporting-unverified-build requires --reporting-batch FILE")
    if args.preserve_deployment_defaults and not entered_reporting:
        raise SystemExit("--preserve-deployment-defaults requires --reporting-batch FILE")
    if args.reselect_deployment_defaults and args.preserve_deployment_defaults:
        raise SystemExit("--reselect-deployment-defaults cannot retain the existing deployment genome")
    if args.reselect_deployment_defaults and args.retained_deployment_genome is not None:
        raise SystemExit("--reselect-deployment-defaults chooses the deployment genome itself")
    if args.retained_deployment_genome is not None and not args.preserve_deployment_defaults:
        raise SystemExit("--retained-deployment-genome requires --preserve-deployment-defaults")
    retained_selection_note = getattr(args, "retained_selection_note", None)
    if retained_selection_note is not None and not args.preserve_deployment_defaults:
        raise SystemExit("--retained-selection-note requires --preserve-deployment-defaults")
    if args.preserve_deployment_defaults and current is None:
        raise SystemExit("--preserve-deployment-defaults needs an existing deployment genome")
    if args.reselect_deployment_defaults and current is None:
        raise SystemExit("--reselect-deployment-defaults needs an existing reporting ledger")
    if getattr(args, "evidence_floor", False) and not args.reselect_deployment_defaults:
        raise SystemExit("--evidence-floor requires --reselect-deployment-defaults")
    if args.prior_ledger is not None and not args.reselect_deployment_defaults:
        raise SystemExit("--prior-ledger requires --reselect-deployment-defaults")
    reporting = latest_reporting_batches(
        entered_reporting, same_reporting_epoch(entered_reporting, recorded_reporting))
    reporting_notes = dict(recorded_reporting_notes)
    if args.reporting_unverified_build:
        for path in entered_reporting:
            reporting_notes[path.name] = args.reporting_unverified_build
    current_rules = (current or {}).get("rules", {})
    # ⭐ THE PRIOR STATE the hysteresis reads: the previous published
    # selection. A plain write or a preserve rotation keeps the genome, so its
    # prior is the checked-in one; a reselection may name an older published
    # ledger explicitly (how #3236's one-batch flips were re-decided).
    prior_deployment_genome: tuple[str, ...] | None = None
    if args.reselect_deployment_defaults:
        prior_rules = (json.loads(Path(args.prior_ledger).read_text()).get("rules", {})
                       if args.prior_ledger is not None else current_rules)
        prior_deployment_genome = retained_deployment_selection(prior_rules, None)
    if args.preserve_deployment_defaults:
        deployment_policy = RETAINED_DEPLOYMENT_POLICY
        retained_deployment_genome = retained_deployment_selection(
            current_rules, args.retained_deployment_genome)
    elif args.reselect_deployment_defaults:
        deployment_policy = RETAINED_DEPLOYMENT_POLICY
        # First build with the checked-in selection so reporting records are
        # validated, then replace it below with the explicit current rule.
        retained_deployment_genome = retained_deployment_selection(current_rules, None)
    else:
        deployment_policy = current_rules.get("deployment_policy", DEPLOYMENT_POLICY)
        retained_deployment_genome = (
            tuple(current_rules.get("deployment_genome", ()))
            if deployment_policy == RETAINED_DEPLOYMENT_POLICY else None)
        # A plain write keeps the recorded selection, so it keeps the reason
        # recorded for it too (it used to drop the note silently).
        if deployment_policy == RETAINED_DEPLOYMENT_POLICY:
            retained_selection_note = current_rules.get("retained_selection_note")
    if getattr(args, "sources", None):
        notes: dict[str, str] = {}
        # New sources are appended to the ones the ledger already records.
        recorded = sources_from_ledger(current) if current else []
        recorded_notes = notes_from_ledger(current) if current else {}
        entered = sources_from_args(args, notes)
        paths = recorded + [p for p in entered if p not in recorded]
        def rebuild(policy: str, selection: tuple[str, ...] | None) -> dict:
            return build_ledger(paths, build_notes={**recorded_notes, **notes},
                                reporting_batches=reporting,
                                reporting_build_notes=reporting_notes,
                                deployment_policy=policy,
                                retained_deployment_genome=selection,
                                prior_deployment_genome=prior_deployment_genome,
                                retained_selection_note=retained_selection_note)
    else:
        if current is None:
            raise SystemExit("no existing ledger; provide at least one source")
        def rebuild(policy: str, selection: tuple[str, ...] | None) -> dict:
            return build_ledger(sources_from_ledger(current),
                                build_notes=notes_from_ledger(current),
                                reporting_batches=reporting,
                                reporting_build_notes=reporting_notes,
                                deployment_policy=policy,
                                retained_deployment_genome=selection,
                                prior_deployment_genome=prior_deployment_genome,
                                retained_selection_note=retained_selection_note)
    ledger = rebuild(deployment_policy, retained_deployment_genome)
    if args.reselect_deployment_defaults:
        retained_deployment_genome = retained_deployment_genome_from_batches(
            load_reporting_batches(ledger), screenable_tags(),
            prior_on=prior_deployment_genome or ())
        if getattr(args, "evidence_floor", False):
            retained_deployment_genome, retained_selection_note = evidence_floored(
                ledger, retained_deployment_genome, prior_deployment_genome or ())
        ledger = rebuild(RETAINED_DEPLOYMENT_POLICY, retained_deployment_genome)
    LEDGER_JSON.write_text(render_json(ledger))
    REGISTRY_PATH.write_text(registry_with_block(render_rust(ledger)), encoding="utf-8")
    ranking, evidence = render_parts(ledger)
    RANKING_MD.write_text(ranking)
    EVIDENCE_MD.write_text(evidence)
    # ⭐ And what the genome now costs to run. Imported here rather than at the
    # top because `genome_cost` imports this module for `pooled_win_diff_pp` —
    # the ranking's Diff and the bill's are deliberately one arithmetic — and a
    # module-level import either way would be a cycle.
    import genome_cost
    bill = genome_cost.record(ledger)
    print_table(ledger)
    print(f"wrote {LEDGER_JSON.relative_to(ROOT)}, the verdict block in {REGISTRY}, "
          f"{RANKING_MD.relative_to(ROOT)}, {EVIDENCE_MD.relative_to(ROOT)} and "
          f"{genome_cost.RECORD_JSON.relative_to(ROOT)} "
          f"({bill['deployed_genes']} deployed genes, "
          f"{bill['summed_cost_pct']:+.2f}% summed marginal compute cost)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
