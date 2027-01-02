#!/usr/bin/env python3
"""Deity and rhai-5-live graded gene screen evaluator.

Prices candidate genes on calibrated Deity fields — instead of Prince
self-play — using graded per-game metrics (survival to t80/t100, cities lost,
score ratio, turn margin to rival victory or win finish, foreign cities
captured, t100 production, combat K/D, and win rate) with paired bootstrap
95% confidence intervals and z-scores, cross-referenced against
`GENE_HEURISTIC_RANKING.md` to expose Prince-vs-Deity rank inversions.

Profiles:
  rhai-5-live               Deity 6P Continents vs RHAI v5.222 live-combat rivals, to turn 120
  rhai-5-live-whole         The same rivals over whole games, finishing when live ones do
  rhai-5-live-science       The same whole games with Diplomatic off, our seat on Emperor's
                            bonuses: a Science seat that wins about half of them
  deity-no-diplo-religion   Deity 6P Continents (no Diplomatic/Religious) vs calibrated Firaxis rivals
  deity-duel-domination     Deity 2P Pangaea Duel (Domination/Score) vs handicapped RHAI v5 rival
  cpl-stressor-viable       10P CPL FFA vs 8 competitive chairs (6 ffa + 2 ffa-raid), 2 CIVVIS seats on viable lanes
  cpl-stressor-science      10P CPL FFA vs 8 competitive chairs (6 ffa + 2 ffa-raid), 2 CIVVIS seats on Science
  cpl-stressor-whole        10P CPL FFA vs 8 competitive chairs (6 ffa + 2 ffa-raid), 2 CIVVIS seats on all training lanes

Modes:
  paired         Shared baseline on N seeds + one toggled arm per gene on the exact same seeds
  bundle         Paired A/B comparison of `--with` / `--without` toggles against baseline
  paired-random  Paired-seed foldover randomized multi-gene screen over seed blocks
  random         Single-batch randomized multi-gene screen (`gene_screen --genes ...`)

Examples:
  python3 tools/deity_gene_screen.py profiles
  python3 tools/deity_gene_screen.py run --profile rhai-5-live --mode paired \\
      --genes battle-planner,culture-building-debt,settle-sooner --games 48 --jobs 4
  python3 tools/deity_gene_screen.py run --profile rhai-5-live --mode paired \\
      --genes battle-planner,culture-building-debt,settle-sooner \\
      --games 64 --confirm-blocks 2 --block-stride 100000 --jobs 4
  python3 tools/deity_gene_screen.py run --profile deity-no-diplo-religion --mode bundle \\
      --with settle-sooner --without raids-cut-tourism --games 40 --jobs 4
  python3 tools/deity_gene_screen.py run --hosted --work-dir ~/deity_run \\
      --profile rhai-5-live --genes battle-planner --games 200
  python3 tools/deity_gene_screen.py analyze --manifest /tmp/deity_run/manifest.json
"""

from __future__ import annotations

import argparse
from dataclasses import dataclass, field as dataclass_field
import datetime as dt
import json
import math
import os
from pathlib import Path
import random
import re
import subprocess
import sys
import tempfile
from typing import Any, Callable, Iterable, Sequence

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))

import hosted_games  # noqa: E402
import lane_force  # noqa: E402

DEFAULT_LEDGER = ROOT / "docs" / "gene_ledger.json"
DEFAULT_RANKING = ROOT / "GENE_HEURISTIC_RANKING.md"
DEFAULT_BOOTSTRAP_SAMPLES = 2000
DEFAULT_START_SEED = 92_000_000
DEFAULT_CONFIRM_BLOCKS = 1
DEFAULT_BLOCK_STRIDE = 100_000
BUTTERFLY_SAME_SIGN_THRESHOLD = 0.80
BUTTERFLY_MIN_ARMS = 3
BUTTERFLY_STRONG_FLIP_COMP_Z = 1.0
BUTTERFLY_STRONG_FLIP_METRIC_Z = 1.5
BASELINE_BLOCK_DRIFT_Z = 2.5
FOLDOVER_SPILLOVER_MIN_FACTORS = 4
FOLDOVER_SPILLOVER_DIVERGED_THRESHOLD = 0.85


@dataclass(frozen=True)
class MetricSpec:
    """Definition of one graded per-game metric."""

    key: str
    label: str
    unit: str
    higher_is_better: bool = True
    precision: int = 2
    description: str = ""

    def signed(self, value: float) -> float:
        return value if self.higher_is_better else -value


METRICS: dict[str, MetricSpec] = {
    "win_pp": MetricSpec(
        key="win_pp",
        label="Win Δ",
        unit="pp",
        higher_is_better=True,
        precision=1,
        description="Win rate difference in percentage points (100 if won else 0).",
    ),
    "alive_t80_pp": MetricSpec(
        key="alive_t80_pp",
        label="Alive t80 Δ",
        unit="pp",
        higher_is_better=True,
        precision=1,
        description="Survival to turn 80 in percentage points.",
    ),
    "alive_t100_pp": MetricSpec(
        key="alive_t100_pp",
        label="Alive t100 Δ",
        unit="pp",
        higher_is_better=True,
        precision=1,
        description="Survival to turn 100 in percentage points.",
    ),
    "cities_lost_100": MetricSpec(
        key="cities_lost_100",
        label="Cities lost t100 Δ",
        unit="",
        higher_is_better=False,
        precision=2,
        description="Founded cities held by rivals at turn 100 (lower is better).",
    ),
    "cities_lost": MetricSpec(
        key="cities_lost",
        label="Cities lost Δ",
        unit="",
        higher_is_better=False,
        precision=2,
        description="Founded cities held by rivals at game end (lower is better).",
    ),
    "score_ratio": MetricSpec(
        key="score_ratio",
        label="Score ratio Δ",
        unit="x",
        higher_is_better=True,
        precision=3,
        description="Our final score divided by the best rival's final score.",
    ),
    "score_share_pp": MetricSpec(
        key="score_share_pp",
        label="Score share Δ",
        unit="pp",
        higher_is_better=True,
        precision=2,
        description="Our final score as a percentage of all majors' scores.",
    ),
    "turn_margin": MetricSpec(
        key="turn_margin",
        label="Turn margin Δ",
        unit="t",
        higher_is_better=True,
        precision=1,
        description=(
            "Graded clock margin in turns: +(limit - win_turn) when winning, "
            "-(limit - death_turn) when eliminated, -(limit - rival_win_turn) on rival victory."
        ),
    ),
    "cities_taken": MetricSpec(
        key="cities_taken",
        label="Cities taken Δ",
        unit="",
        higher_is_better=True,
        precision=2,
        description="Foreign cities captured during the game.",
    ),
    "t100_production": MetricSpec(
        key="t100_production",
        label="t100 Prod Δ",
        unit="",
        higher_is_better=True,
        precision=1,
        description="Total city Production per turn at turn 100 (0 if eliminated before t100).",
    ),
    "kd_ratio": MetricSpec(
        key="kd_ratio",
        label="K/D Δ",
        unit="x",
        higher_is_better=True,
        precision=2,
        description="Military units killed divided by max(1, military units lost).",
    ),
    "capital_held_pp": MetricSpec(
        key="capital_held_pp",
        label="Capital held Δ",
        unit="pp",
        higher_is_better=True,
        precision=1,
        description="Share of games ending with our original capital still held.",
    ),
    "finish_pp": MetricSpec(
        key="finish_pp",
        label="Finish Δ",
        unit="pp",
        higher_is_better=True,
        precision=1,
        description=(
            "Share of rivals we finished ahead of: all of them for a win, else by how close "
            "to winning each was at the end."
        ),
    ),
    "game_elo": MetricSpec(
        key="game_elo",
        label="Game Elo Δ",
        unit="",
        higher_is_better=True,
        precision=0,
        description=(
            "Points the game adds to our rating: 220 for the win and 160 for the share of rivals "
            "finished ahead of (docs/ELO.md)."
        ),
    ),
}

ALL_METRIC_KEYS: tuple[str, ...] = (
    "win_pp",
    "alive_t80_pp",
    "alive_t100_pp",
    "cities_lost_100",
    "cities_lost",
    "score_ratio",
    "score_share_pp",
    "turn_margin",
    "cities_taken",
    "t100_production",
    "kd_ratio",
    "capital_held_pp",
    "finish_pp",
    "game_elo",
)

#: What Game Elo gives for a win and for finishing ahead of every rival.
GAME_ELO = json.loads((ROOT / "data" / "game_elo.json").read_text(encoding="utf-8"))


@dataclass(frozen=True)
class LiveMark:
    """One thing the live games a field stands for do, a game: mean, spread, games."""

    label: str
    mean: float
    sd: float
    games: int


#: The baseline is off the live record when it is this many standard errors away.
FIELD_DRIFT_Z = 2.5

#: 36 live Deity games against RHAI v5.222 followed from turn 1 (2026-12-20..23,
#: 6P Continents, Online), read off the seat's own event log.
RHAI_LIVE_MARKS = {
    "wars_100": LiveMark("wars opened on us by t100", 1.97, 1.23, 36),
    "war_by_45": LiveMark("at war by t45", 0.42, 0.50, 36),
    "met_100": LiveMark("rivals met by t100", 3.72, 0.94, 36),
    "friends_90": LiveMark("turns at peace as friends to t90", 0.052, 0.126, 36),
    "alive_100": LiveMark("alive at t100", 0.67, 0.48, 36),
}

#: Whole games also need rivals that finish on time: the ten six-player Deity
#: games that a rival on RHAI v5.222 won by Science (2026-12-20 to 12-27). This
#: read 174.2 of 29 games before. The ladder holds these ten, and twelve against
#: RHAI v3.2.8 (`rhai` there, 12-12 to 12-16), which wins later, at turn 177.
RHAI_WHOLE_GAME_MARKS = {
    **RHAI_LIVE_MARKS,
    "rival_science_turn": LiveMark("turn of a rival's Science win", 165.7, 16.0, 10),
}

#: The roadmap's Deity target: the 32 live games against the stock AI with the
#: Diplomatic victory alone switched off (2026-12-06 to 12-28, 6P Continents,
#: Online). Our own seat's growth is here beside the rivals' clock: a rule for
#: the first hundred turns is priced wrong on a seat that grows unlike the live one.
#: The marks of turn 100 are of the 29 games whose log reads that turn.
STOCK_NO_DIPLO_MARKS = {
    "alive_100": LiveMark("alive at t100", 0.94, 0.25, 32),
    "met_100": LiveMark("rivals met by t100", 3.03, 1.09, 29),
    "cities_100": LiveMark("our cities at t100", 6.83, 2.74, 29),
    "population_100": LiveMark("our population at t100", 42.4, 18.3, 29),
    "science_100": LiveMark("our Science a turn at t100", 62.3, 39.3, 29),
    "production_100": LiveMark("our Production a turn at t100", 91.7, 45.3, 29),
    "techs_100": LiveMark("our techs at t100", 25.1, 5.7, 30),
    "rival_science_turn": LiveMark("turn of a rival's Science win", 188.0, 9.4, 17),
}

#: Five stock rivals on real yields, whose launches come when live ones do.
STOCK_RIVAL_ARGS = (
    "--difficulty", "deity",
    "--rivals", "firaxis-faithful",
    "--handicap", "rivals",
    "--rival-chairs", "5",
    "--rival-rung", "-2",
    "--rival-pace",
    "--rival-live-yields",
    "--rival-space-floor", "57",
    "--rival-victory-pace", "700",
    "--rival-lanes", "science:100",
    "--rival-host-tactics",
    "--rival-war-pace", "100",
)

RHAI_LIVE_ARGS = (
    "--difficulty", "deity",
    "--rivals", "firaxis-faithful",
    "--handicap", "rivals",
    "--rival-chairs", "5",
    "--rival-host-tactics",
    "--rival-mod", "rhai-5-live",
    "--rival-war-pace", "560",
    "--rival-luxury-sales", "60",
    "--rival-live-yields",
    "--rival-peace-rate", "65",
)


#: Whole games: the same calibrated RHAI chairs, plus space projects dear enough
#: that their launches come when live ones do. The price is the middle one of a
#: deal: each chair pays its own for each project (`src/game/rival_space_prices.rs`).
#: 700 for all alike until 2026-12-27, when a chair's ship left 17 turns after a
#: live rival's; 280 was the nearest of 220, 280, 350 and 450 (docs/CHEAT_SCALE.md).
RHAI_WHOLE_GAME_ARGS = (
    *RHAI_LIVE_ARGS,
    "--rival-victory-pace", "280",
    "--turns", "250",
    "--trace",
)

#: Ten-seat CPL FFA table with eight unmeasured competitive adversaries
#: (six `ffa` and two `ffa-raid`), visible combat unstacking, luxury and pact
#: refusal, and a 3s/order turn clock, leaving two measured CIVVIS seats per game.
CPL_STRESSOR_BASE_ARGS = (
    "--table-mix", "cpl:100",
    "--cpl-unstack",
    "--cpl-refuse", "both",
    "--cpl-seconds-per-order", "3",
    "--cpl-raiders", "2",
    "--cpl-ffa", "6",
    "--turns", "250",
)

CPL_STRESSOR_PRIMARY_METRICS = (
    "finish_pp",
    "game_elo",
    "win_pp",
    "turn_margin",
    "score_ratio",
)


@dataclass(frozen=True)
class Profile:
    """Named Deity-calibrated `gene_screen` evaluation profile."""

    name: str
    description: str
    gene_screen_args: tuple[str, ...]
    primary_metrics: tuple[str, ...]
    default_turns: int
    reference_note: str
    live_reference: dict[str, LiveMark] | None = None


PROFILES: dict[str, Profile] = {
    "rhai-5-live": Profile(
        name="rhai-5-live",
        description=(
            "Deity 6P Continents vs five RHAI v5.222 live-combat chairs "
            "(survival to t80/t100, cities lost, score ratio, win rate)."
        ),
        gene_screen_args=(*RHAI_LIVE_ARGS, "--turns", "120", "--trace"),
        primary_metrics=(
            "alive_t80_pp",
            "alive_t100_pp",
            "cities_lost_100",
            "score_ratio",
            "win_pp",
        ),
        default_turns=120,
        reference_note=(
            "War, friendship, live-yield contact, and peace rates refitted 2026-12-24..26 "
            "to 36 live games against RHAI v5.222 (docs/CHEAT_SCALE.md)."
        ),
        live_reference=RHAI_LIVE_MARKS,
    ),
    "rhai-5-live-whole": Profile(
        name="rhai-5-live-whole",
        description=(
            "Whole Deity 6P Continents games vs five RHAI v5.222 live-combat chairs whose "
            "space race ends when a live one does (win rate, survival, score ratio)."
        ),
        gene_screen_args=(
            *RHAI_WHOLE_GAME_ARGS,
            # With every victory on, a live rival finished the Statue in all ten Deity games.
            "--rival-statue", "100:89-116",
            # The measured seat plays the rules a live seat plays. A bench seat also goes to war
            # with a rival that runs away with the Culture race: once the rivals drew the visitors
            # live ones do (2026-12-26) that war cost it 24 of 200 games, and a live seat never
            # declares it.
            "--assigned-lanes-stay",
        ),
        primary_metrics=(
            "win_pp",
            "alive_t100_pp",
            "cities_lost_100",
            "score_ratio",
        ),
        default_turns=250,
        reference_note=(
            "The rivals' space race fitted 2026-12-27 to 39 live six-player games against RHAI v5.222 "
            "(docs/DEITY_GENE_SCREEN.md)."
        ),
        live_reference=RHAI_WHOLE_GAME_MARKS,
    ),
    "rhai-5-live-science": Profile(
        name="rhai-5-live-science",
        description=(
            "Whole Deity games as rhai-5-live-whole with the Diplomatic victory off, our seat aiming "
            "for Science on Emperor's bonuses (win rate, turn margin, score ratio)."
        ),
        gene_screen_args=(
            *RHAI_WHOLE_GAME_ARGS,
            "--victories", "science,culture,religious,domination,score",
            "--target-mix", "science",
            "--seat-cheat-level", "2",
        ),
        primary_metrics=(
            "win_pp",
            "turn_margin",
            "score_ratio",
            "alive_t100_pp",
        ),
        default_turns=250,
        reference_note=(
            "Our seat plays cheat level 2 of 6 because without bonuses it wins almost nothing in this shape, "
            "so no rule could be told from another by wins (docs/DEITY_GENE_SCREEN.md)."
        ),
    ),
    "deity-no-diplo": Profile(
        name="deity-no-diplo",
        description=(
            "Deity 6P Continents with the Diplomatic victory alone off vs calibrated Firaxis rivals: the "
            "roadmap's 40% target, our seat without bonuses in the Religious or the Science lane."
        ),
        gene_screen_args=(
            *STOCK_RIVAL_ARGS,
            "--victories", "domination,science,culture,religious,score",
            "--target-mix", "religion,science",
            "--assigned-lanes-stay",
            "--turns", "250",
            "--trace",
        ),
        primary_metrics=(
            "win_pp",
            "turn_margin",
            "score_ratio",
            "t100_production",
        ),
        default_turns=250,
        reference_note=(
            "The rivals of deity-no-diplo-religion with the Religious victory open, held to the 32 live games "
            "of 2026-12-06 to 12-28 in this shape (docs/DEITY_GENE_SCREEN.md)."
        ),
        live_reference=STOCK_NO_DIPLO_MARKS,
    ),
    "deity-no-diplo-religion": Profile(
        name="deity-no-diplo-religion",
        description=(
            "Deity 6P Continents with Diplomatic & Religious victories off vs calibrated "
            "Firaxis rivals (wins, turn margin, score ratio, captures, t100 production)."
        ),
        gene_screen_args=(
            *STOCK_RIVAL_ARGS,
            "--victories", "domination,science,culture,score",
            "--target-mix", "science,culture,domination,civvis",
            "--turns", "250",
            "--trace",
        ),
        primary_metrics=(
            "win_pp",
            "turn_margin",
            "score_ratio",
            "cities_taken",
            "t100_production",
        ),
        default_turns=250,
        reference_note=(
            "Deity field with Diplomatic and Religious lanes closed, refitted 2026-12-23: "
            "real rivals' yields a citizen, launch at a median turn 189 (195 real; "
            "docs/GENE_SCREEN.md, 'Rivals on the real economy')."
        ),
    ),
    "deity-duel-domination": Profile(
        name="deity-duel-domination",
        description=(
            "Deity 2P Pangaea Duel (Domination/Score) vs a handicapped RHAI v5 rival "
            "(wins, captures, combat K/D, score ratio)."
        ),
        gene_screen_args=(
            "--difficulty", "deity",
            "--players", "2",
            "--width", "44",
            "--height", "26",
            "--city-states", "3",
            "--map", "pangaea",
            "--rivals", "firaxis-faithful",
            "--handicap", "rivals",
            "--rival-chairs", "1",
            "--rival-pace",
            "--rival-mod", "rhai-5",
            "--rival-host-tactics",
            "--rival-war-pace", "1500",
            "--victories", "domination,score",
            "--target-mix", "domination,civvis",
            "--turns", "250",
            "--trace",
        ),
        primary_metrics=(
            "win_pp",
            "cities_taken",
            "kd_ratio",
            "score_ratio",
        ),
        default_turns=250,
        reference_note=(
            "Live 2P Pangaea Domination/Score duel shape (docs/GENE_SCREEN.md, 2026-12-22)."
        ),
    ),
    "cpl-stressor-viable": Profile(
        name="cpl-stressor-viable",
        description=(
            "10P CPL FFA (CPL practice ruleset, simultaneous, visible unstacking, luxury+pact refusal, "
            "3s/order clock) vs six ffa and two ffa-raid chairs; two measured CIVVIS seats on viable CPL lanes."
        ),
        gene_screen_args=(
            *CPL_STRESSOR_BASE_ARGS,
            "--target-mix", "science,culture,domination,production,civvis",
        ),
        primary_metrics=CPL_STRESSOR_PRIMARY_METRICS,
        default_turns=250,
        reference_note=(
            "Ten-player CPL human-stressor confirmation field excluding Religion and Diplomatic lanes "
            "(docs/CPL_FFA.md, docs/DEITY_GENE_SCREEN.md)."
        ),
    ),
    "cpl-stressor-science": Profile(
        name="cpl-stressor-science",
        description=(
            "10P CPL FFA human-stressor table vs six ffa and two ffa-raid chairs; "
            "two measured CIVVIS seats targeting Science."
        ),
        gene_screen_args=(
            *CPL_STRESSOR_BASE_ARGS,
            "--target-mix", "science",
        ),
        primary_metrics=CPL_STRESSOR_PRIMARY_METRICS,
        default_turns=250,
        reference_note=(
            "Ten-player CPL human-stressor confirmation field focused on the Science lane "
            "(docs/CPL_FFA.md, docs/DEITY_GENE_SCREEN.md)."
        ),
    ),
    "cpl-stressor-whole": Profile(
        name="cpl-stressor-whole",
        description=(
            "10P CPL FFA human-stressor table vs six ffa and two ffa-raid chairs; "
            "two measured CIVVIS seats across the full training target mix."
        ),
        gene_screen_args=CPL_STRESSOR_BASE_ARGS,
        primary_metrics=CPL_STRESSOR_PRIMARY_METRICS,
        default_turns=250,
        reference_note=(
            "Ten-player CPL human-stressor confirmation field with default training target mix "
            "(docs/CPL_FFA.md, docs/DEITY_GENE_SCREEN.md)."
        ),
    ),
}


@dataclass(frozen=True)
class PrinceRankingEntry:
    """One ranked gene row parsed from `GENE_HEURISTIC_RANKING.md`."""

    rank: int
    tag: str
    description: str
    versions: str
    default_on: bool
    p_positive_pct: float | None
    batch_deltas: tuple[int | None, int | None, int | None]
    diff_pp: float | None


@dataclass(frozen=True)
class GameRecord:
    """Graded metrics extracted for one measured seat in one game."""

    seed: int
    arm: int
    seat: int
    genome: str
    win: bool
    alive: bool
    turn: int
    turn_limit: int
    victory: str
    rival_victory: str | None
    rival_win_turn: int | None
    death_turn: int | None
    metrics: dict[str, float]
    #: The marks of `Profile.live_reference` this game has a reading for.
    field: dict[str, float] = dataclass_field(default_factory=dict)
    seats: tuple[GameRecord, ...] = ()


@dataclass(frozen=True)
class MetricDelta:
    """Paired or unpaired ON-minus-OFF contrast with bootstrap 95% CI and z-score."""

    metric: str
    n_on: int
    n_off: int
    paired: bool
    mean_on: float
    mean_off: float
    delta: float
    se: float
    z: float
    ci95_low: float
    ci95_high: float
    p_beneficial: float

    @property
    def signed_z(self) -> float:
        return METRICS[self.metric].signed(self.z)

    def to_dict(self) -> dict[str, Any]:
        return {
            "metric": self.metric,
            "unit": METRICS[self.metric].unit,
            "higher_is_better": METRICS[self.metric].higher_is_better,
            "n_on": self.n_on,
            "n_off": self.n_off,
            "paired": self.paired,
            "mean_on": self.mean_on,
            "mean_off": self.mean_off,
            "delta": self.delta,
            "se": self.se,
            "z": self.z,
            "signed_z": self.signed_z,
            "ci95": [self.ci95_low, self.ci95_high],
            "p_beneficial": self.p_beneficial,
        }


def parse_tag_list(text: str | None) -> list[str]:
    """Parse a comma/whitespace-separated list of unique gene tags, preserving order."""
    if not text:
        return []
    seen: set[str] = set()
    tags: list[str] = []
    for raw in re.split(r"[\s,]+", text.strip()):
        tag = raw.strip()
        if tag and tag not in seen:
            seen.add(tag)
            tags.append(tag)
    return tags


def family_base(tag: str) -> tuple[str, int]:
    """Split a versioned tag `foo-2` into `(foo, 2)` or `(tag, 1)`."""
    if "-" in tag:
        base, suffix = tag.rsplit("-", 1)
        if suffix.isdigit():
            version = int(suffix)
            if version >= 2:
                return base, version
    return tag, 1


def build_families(tags: Sequence[str]) -> dict[str, tuple[str, ...]]:
    """Map every version-family member tag to its sorted family tuple.

    Matches `families_of` in `src/bin/gene_screen.rs`, and also groups
    multi-version families whose v1 base was removed (e.g. `foo-2` + `foo-3`).
    """
    tag_set = set(tags)
    by_base: dict[str, list[tuple[int, str]]] = {}
    for tag in tags:
        base, version = family_base(tag)
        if version >= 2 and base in tag_set:
            by_base.setdefault(base, []).append((version, tag))
        elif version >= 2:
            by_base.setdefault(base, []).append((version, tag))
    families: dict[str, tuple[str, ...]] = {}
    for base, versions in by_base.items():
        members: list[tuple[int, str]] = []
        if base in tag_set:
            members.append((1, base))
        members.extend(versions)
        if len(members) >= 2:
            members.sort(key=lambda item: (item[0], item[1]))
            group = tuple(tag for _, tag in members)
            for tag in group:
                families[tag] = group
    return families


def group_candidate_families(candidates: Sequence[str]) -> list[list[str]]:
    """Group candidate gene tags by version family so mutually exclusive siblings share one factor."""
    fams = build_families(candidates)
    grouped: list[list[str]] = []
    seen_fams: set[tuple[str, ...]] = set()
    for tag in candidates:
        fam = fams.get(tag)
        if fam is not None:
            if fam in seen_fams:
                continue
            seen_fams.add(fam)
            grouped.append([t for t in candidates if t in fam])
        else:
            grouped.append([tag])
    return grouped


def load_baseline_genome(path: Path | None = None) -> list[str]:
    """Load the baseline genome tag list from `gene_ledger.json`, a summary JSON, or a tag list."""
    source = path or DEFAULT_LEDGER
    text = source.read_text(encoding="utf-8").strip()
    if not text:
        raise ValueError(f"baseline genome file is empty: {source}")
    if text.startswith("{"):
        data = json.loads(text)
        if data.get("kind") == "gene_ledger":
            tags = data.get("rules", {}).get("deployment_genome")
            if not isinstance(tags, list) or not tags:
                raise ValueError(f"gene ledger has empty deployment_genome: {source}")
            return [str(t) for t in tags]
        header = data.get("genome_treatments", data)
        if isinstance(header, dict) and isinstance(header.get("treatments"), list):
            combined = list(header.get("production_on") or []) + list(header["treatments"])
            seen: set[str] = set()
            ordered: list[str] = []
            for t in combined:
                s = str(t)
                if s not in seen:
                    seen.add(s)
                    ordered.append(s)
            if ordered:
                return ordered
        raise ValueError(f"unrecognized JSON genome format: {source}")
    tags = [
        tag
        for line in text.splitlines()
        if not line.lstrip().startswith("#")
        for tag in parse_tag_list(line.split("#", 1)[0])
    ]
    if not tags:
        raise ValueError(f"no tags found in baseline genome file: {source}")
    return tags


def baseline_genome(spec: str | None = None) -> tuple[list[str], str]:
    """The baseline `--baseline-genome` names, and how a report calls it.

    `live` is the default because these profiles stand for live Deity games: a
    seat there plays `deploy/live-force-on.txt` on top of the deployment genome.
    Several results of 2026-12-24 called "the live genome" had played the
    deployment genome alone, a fourth of the rules short.
    """
    spec = spec or "live"
    if spec == "defaults":
        tags, name = load_baseline_genome(), "the default genes alone, not what a live seat plays"
    elif spec == "live" or spec.startswith("live-"):
        lane = spec[len("live-"):]
        if lane and lane not in lane_force.lane_files():
            raise SystemExit(f"--baseline-genome {spec}: no such lane list; there are "
                             f"{', '.join(lane_force.lane_files())}")
        tags = lane_force.live_genome(load_baseline_genome(), lane)
        name = f"the rules a live {lane} seat plays" if lane else "the rules every live seat plays"
    else:
        tags, name = load_baseline_genome(Path(spec)), f"read from {Path(spec).name}"
    return tags, f"{len(tags)} genes, {name}"


def load_screenable_tags() -> list[str]:
    """Read the repository's screenable gene tags via `tools/genes.py`."""
    if str(HERE) not in sys.path:
        sys.path.insert(0, str(HERE))
    import genes as genes_mod  # noqa: PLC0415

    return list(genes_mod.screenable_tags())


def toggle_gene_in_genome(
    baseline: Sequence[str],
    tag: str,
    families: dict[str, tuple[str, ...]],
) -> tuple[list[str], bool, list[str]]:
    """Produce a toggled genome for `tag` against `baseline`.

    Returns `(toggled_tags, baseline_was_on, replaced_siblings)`:
    - If `tag` is ON in `baseline`, returns `baseline - {tag}` (so baseline is ON, toggled is OFF).
    - If `tag` is OFF in `baseline`, disables any active sibling in `tag`'s version family
      and enables `tag` (so toggled is ON, baseline is OFF).
    """
    base_set = set(baseline)
    if tag in base_set:
        toggled = [t for t in baseline if t != tag]
        return toggled, True, []
    siblings = [s for s in families.get(tag, ()) if s != tag and s in base_set]
    sibling_set = set(siblings)
    toggled = [t for t in baseline if t not in sibling_set]
    toggled.append(tag)
    return toggled, False, sorted(siblings)


def apply_genome_bundle(
    baseline: Sequence[str],
    with_tags: Sequence[str],
    without_tags: Sequence[str],
    families: dict[str, tuple[str, ...]],
) -> tuple[list[str], list[str]]:
    """Apply `--with` and `--without` edits to `baseline`, respecting version families.

    Returns `(treated_tags, replaced_siblings)`.
    """
    overlap = set(with_tags) & set(without_tags)
    if overlap:
        raise ValueError(f"tags cannot be in both --with and --without: {sorted(overlap)}")
    # Check that --with does not simultaneously enable two versions of the same family.
    family_seen: dict[tuple[str, ...], str] = {}
    for tag in with_tags:
        fam = families.get(tag)
        if fam is not None:
            if fam in family_seen:
                raise ValueError(
                    f"--with names two versions of one family: {family_seen[fam]}, {tag}"
                )
            family_seen[fam] = tag

    base_set = set(baseline)
    remove = set(without_tags)
    replaced: set[str] = set()
    for tag in with_tags:
        for sibling in families.get(tag, ()):
            if sibling != tag and sibling in base_set:
                remove.add(sibling)
                replaced.add(sibling)
    treated = [t for t in baseline if t not in remove]
    treated_set = set(treated)
    for tag in with_tags:
        if tag not in treated_set:
            treated.append(tag)
            treated_set.add(tag)
    return treated, sorted(replaced)


def expand_random_screen_genes(
    requested: Sequence[str],
    baseline: Sequence[str],
    families: dict[str, tuple[str, ...]],
) -> list[str]:
    """Expand a `--genes` list for `gene_screen --mode random` so no default-on sibling blocks screening."""
    base_set = set(baseline)
    out: list[str] = []
    seen: set[str] = set()
    for tag in requested:
        fam = families.get(tag)
        if fam and any(member in base_set for member in fam):
            for member in fam:
                if member not in seen:
                    seen.add(member)
                    out.append(member)
        elif tag not in seen:
            seen.add(tag)
            out.append(tag)
    return out


def parse_prince_ranking(path: Path = DEFAULT_RANKING) -> dict[str, PrinceRankingEntry]:
    """Parse `GENE_HEURISTIC_RANKING.md` into a tag -> `PrinceRankingEntry` mapping."""
    if not path.is_file():
        return {}
    entries: dict[str, PrinceRankingEntry] = {}
    row_re = re.compile(r"^\|\s*(\d+)\s*\|\s*`([^`]+)`\s*\|(.*)$")
    for line in path.read_text(encoding="utf-8").splitlines():
        match = row_re.match(line)
        if not match:
            continue
        rank = int(match.group(1))
        tag = match.group(2).strip()
        cells = [cell.strip() for cell in re.split(r"(?<!\\)\|", match.group(3))]
        # Expected remaining cells before trailing empty split:
        # 0: Description, 1: Best|Total versions, 2: Default, 3: P(>0),
        # 4: Last, 5: Prior, 6: Third, 7: Total (on), 8: Total (off), 9: Diff, ...
        if len(cells) < 10:
            continue
        description = cells[0]
        versions = cells[1].replace("\\|", "|")
        default_text = cells[2].replace("*", "").strip().lower()
        default_on = default_text == "on"
        p_pos = _parse_pct(cells[3])
        batches = (_parse_int_or_none(cells[4]), _parse_int_or_none(cells[5]), _parse_int_or_none(cells[6]))
        diff_pp = _parse_pct(cells[9])
        entries[tag] = PrinceRankingEntry(
            rank=rank,
            tag=tag,
            description=description,
            versions=versions,
            default_on=default_on,
            p_positive_pct=p_pos,
            batch_deltas=batches,
            diff_pp=diff_pp,
        )
    return entries


def _parse_pct(text: str) -> float | None:
    cleaned = text.strip().rstrip("%").replace(",", "")
    if not cleaned or cleaned in ("—", "-", "n/a"):
        return None
    try:
        return float(cleaned)
    except ValueError:
        return None


def _parse_int_or_none(text: str) -> int | None:
    cleaned = text.strip().replace(",", "")
    if not cleaned or cleaned in ("—", "-", "n/a"):
        return None
    try:
        return int(cleaned)
    except ValueError:
        return None


def _alive_at_turn(row: dict[str, Any], target_turn: int) -> bool:
    """Determine whether the measured seat was alive at `target_turn`."""
    trace = row.get("trace") or []
    for sample in trace:
        if sample.get("turn") == target_turn:
            return bool(sample.get("alive", False))
    end_turn = int(row.get("turn", 0))
    end_alive = bool(row.get("alive", False))
    if end_alive:
        return True
    # Eliminated before game end: inspect trace samples around target_turn.
    if trace:
        after = [s for s in trace if int(s.get("turn", 0)) >= target_turn]
        if after and bool(after[0].get("alive", False)):
            return True
        before = [s for s in trace if int(s.get("turn", 0)) <= target_turn]
        if before:
            if not bool(before[-1].get("alive", False)):
                return False
            # Alive at last sample <= target_turn; if game itself ended <= target_turn and seat died, False.
            if end_turn <= target_turn:
                return False
            return True
    # No trace available: fall back to trajectory or final status.
    traj = row.get("trajectory") or []
    for sample in traj:
        if int(sample.get("turn", 0)) == target_turn and "cities" in sample:
            return int(sample.get("cities", 0)) > 0
    return False if end_turn <= target_turn else end_alive


def _death_turn(row: dict[str, Any]) -> int | None:
    """Earliest turn the seat is observed dead, or None if alive at game end."""
    if bool(row.get("alive", False)):
        return None
    end_turn = int(row.get("turn", 0))
    for sample in row.get("trace") or []:
        if not bool(sample.get("alive", True)):
            return min(int(sample.get("turn", end_turn)), end_turn)
    return end_turn


def _t100_production(row: dict[str, Any]) -> float:
    """Our Production per turn at turn 100 (0.0 if eliminated before t100)."""
    trace = row.get("trace") or []
    for sample in trace:
        if int(sample.get("turn", 0)) == 100:
            return float(sample.get("production", 0.0)) if sample.get("alive", False) else 0.0
    if not bool(row.get("alive", False)):
        return 0.0
    if trace:
        last = trace[-1]
        return float(last.get("production", 0.0)) if last.get("alive", False) else 0.0
    return 0.0


def _finish(row: dict[str, Any], others: Sequence[dict[str, Any]]) -> float:
    """The share of the other majors this seat finished ahead of. Rows written before
    2026-12-29 do not say how close each came to winning: the final Score stands in."""
    if row.get("finish") is not None:
        return float(row["finish"])
    if row.get("win"):
        return 1.0
    score = float(row.get("score", 0.0))
    behind = [0.0 if r.get("win") else 0.5 * (float(r.get("score", 0.0)) <= score) + 0.5 * (float(r.get("score", 0.0)) < score)
              for r in others]
    return math.fsum(behind) / len(behind) if behind else 0.0


def _field_marks(row: dict[str, Any], recorded: set[str], rival_science_turn: int | None = None
                 ) -> dict[str, float]:
    """What the field did to the measured seat, for `field_check`. A game with
    no war on us, or no rival met, leaves the list out of its row, so a list is
    missing only when no row of the file carries it (`recorded`)."""
    marks = {"alive_100": 1.0 if _alive_at_turn(row, 100) else 0.0}
    if rival_science_turn is not None:
        marks["rival_science_turn"] = float(rival_science_turn)
    ours = next((s for s in row.get("trace") or [] if s.get("turn") == 100 and s.get("alive")), {})
    marks.update({f"{key}_100": float(ours[key]) for key in ("cities", "population", "science", "production", "techs")
                  if key in ours})
    if "war_starts" in recorded:
        wars = row.get("war_starts") or []
        marks["wars_100"] = float(sum(1 for turn in wars if turn <= 100))
        marks["war_by_45"] = 1.0 if any(turn <= 45 for turn in wars) else 0.0
    if "rival_contacts" in recorded:
        marks["met_100"] = float(sum(1 for c in row.get("rival_contacts") or [] if c["turn"] <= 100))
    # Chair-turns met and at peace, and those as friends, by band of 30 turns.
    census = (row.get("rival_friend_census") or [])[:3]
    if peace := sum(turns for turns, _ in census):
        marks["friends_90"] = sum(friends for _, friends in census) / peace
    return marks


def field_check(profile: Profile, records: Sequence[GameRecord]) -> list[dict[str, Any]]:
    """The baseline's games beside the live games its field stands for.

    A rule can only be judged on a field that treats the seat as live rivals
    do, and a change to how the chairs play moves the field without touching
    the profile: between the builds of 2026-12-23 and 12-24, which gave them
    Scouts among other changes, seats at war by turn 45 went from 64% to 89% on
    the same maps, against 42% live."""
    out = []
    for key, live in (profile.live_reference or {}).items():
        values = [record.field[key] for record in records if key in record.field]
        if not values:
            continue
        mean = math.fsum(values) / len(values)
        error = math.sqrt(_sample_variance(values, mean) / len(values) + live.sd ** 2 / live.games)
        z = (mean - live.mean) / error if error > 0 else 0.0
        out.append({"mark": key, "label": live.label, "field": mean, "live": live.mean,
                    "games": len(values), "live_games": live.games, "z": z,
                    "off": abs(z) >= FIELD_DRIFT_Z})
    return out


def compute_production_calibration(
    profile: Profile | None,
    field_checks: Sequence[dict[str, Any]],
) -> dict[str, Any] | None:
    """Derive live-vs-simulator Turn-100 Production calibration when `production_100` is tracked.

    On `deity-no-diplo`, our simulated seat's Turn-100 Production runs ~45%
    above the 29-game live Deity record (~133 vs 91.7/turn). Scaling raw
    `t100_production` deltas by `live_mean / field_mean` puts Production gains
    onto live-equivalent units while keeping raw deltas intact.
    """
    if profile is None or not profile.live_reference or "production_100" not in profile.live_reference:
        return None
    chk = next((item for item in field_checks if item.get("mark") == "production_100"), None)
    if chk is None:
        return None
    field_mean = float(chk["field"])
    live_mean = float(chk["live"])
    if field_mean <= 0.0 or live_mean <= 0.0:
        return None
    drift_pct = 100.0 * (field_mean - live_mean) / live_mean
    sim_to_live_scale = live_mean / field_mean
    z = float(chk["z"])
    drifted = bool(chk["off"])
    return {
        "mark": "production_100",
        "label": str(chk["label"]),
        "field_mean": field_mean,
        "live_mean": live_mean,
        "games": int(chk["games"]),
        "live_games": int(chk["live_games"]),
        "drift_pct": drift_pct,
        "sim_to_live_scale": sim_to_live_scale,
        "z": z,
        "drifted": drifted,
        "inflated": bool(drifted and field_mean > live_mean),
    }


def attach_calibrated_production(
    results: Sequence[dict[str, Any]],
    calibration: dict[str, Any] | None,
) -> None:
    """Attach `t100_production_calibrated` to each arm result when Turn-100 Production is calibrated."""
    if not calibration:
        return
    scale = float(calibration["sim_to_live_scale"])
    drift_pct = float(calibration["drift_pct"])
    for item in results:
        raw = (item.get("metrics") or {}).get("t100_production")
        if not raw:
            continue
        ci_lo, ci_hi = raw["ci95"]
        item["t100_production_calibrated"] = {
            "sim_to_live_scale": scale,
            "drift_pct": drift_pct,
            "mean_on": float(raw["mean_on"]) * scale,
            "mean_off": float(raw["mean_off"]) * scale,
            "delta": float(raw["delta"]) * scale,
            "se": float(raw["se"]) * scale,
            "ci95": [float(ci_lo) * scale, float(ci_hi) * scale],
            "z": float(raw["z"]),
            "p_beneficial": float(raw["p_beneficial"]),
        }


def extract_game_records(path: Path) -> tuple[dict[str, Any], list[GameRecord]]:
    """Read a `gene_screen` JSONL file and extract per-game `GameRecord`s for measured seats."""
    header: dict[str, Any] | None = None
    grouped: dict[tuple[int, int], list[dict[str, Any]]] = {}
    with path.open("r", encoding="utf-8") as handle:
        for line in handle:
            line = line.strip()
            if not line:
                continue
            obj = json.loads(line)
            kind = obj.get("kind")
            if kind == "header":
                header = obj
                continue
            if kind in ("game", "rival"):
                key = (int(obj["seed"]), int(obj.get("arm", 0)))
                grouped.setdefault(key, []).append(obj)
    if header is None:
        raise ValueError(f"missing header record in {path}")
    turn_limit = int(header.get("turns", 250))
    recorded = {key for rows in grouped.values() for row in rows if row.get("kind") == "game"
                for key in ("war_starts", "rival_contacts") if key in row}
    records: list[GameRecord] = []
    for (seed, arm) in sorted(grouped):
        rows = grouped[(seed, arm)]
        measured_rows = [r for r in rows if r.get("kind") == "game"]
        for m in measured_rows:
            others = [r for r in rows if r.get("seat") != m.get("seat")]
            best_rival_score = max((float(r.get("score", 0.0)) for r in others), default=0.0)
            rival_winner = next((r for r in others if r.get("win")), None)
            rival_victory = str(rival_winner.get("victory") or "") if rival_winner else None
            rival_win_turn = int(rival_winner["turn"]) if rival_winner else None

            win = bool(m.get("win", False))
            alive = bool(m.get("alive", False))
            turn = int(m.get("turn", turn_limit))
            death = _death_turn(m)
            score = float(m.get("score", 0.0))
            score_ratio = (score / best_rival_score) if best_rival_score > 0.0 else 0.0
            score_share_pp = 100.0 * float(m.get("score_share", 0.0))

            cities_lost = float(m.get("cities_lost") or 0)
            cities_lost_100 = (
                float(m["cities_lost_100"])
                if m.get("cities_lost_100") is not None
                else cities_lost
            )
            cities_taken = float(m.get("cities_taken") or 0)
            units_killed = float(m.get("units_killed") or 0)
            units_lost = float(m.get("units_lost") or 0)
            kd_ratio = units_killed / max(1.0, units_lost)

            if win:
                turn_margin = float(turn_limit - min(turn, turn_limit))
            elif not alive and death is not None:
                turn_margin = -float(turn_limit - min(death, turn_limit))
            else:
                effective_turn = rival_win_turn if rival_win_turn is not None else turn
                turn_margin = -float(turn_limit - min(effective_turn, turn_limit))

            finish = _finish(m, others)
            metric_values = {
                "win_pp": 100.0 if win else 0.0,
                "alive_t80_pp": 100.0 if _alive_at_turn(m, 80) else 0.0,
                "alive_t100_pp": 100.0 if _alive_at_turn(m, 100) else 0.0,
                "cities_lost_100": cities_lost_100,
                "cities_lost": cities_lost,
                "score_ratio": score_ratio,
                "score_share_pp": score_share_pp,
                "turn_margin": turn_margin,
                "cities_taken": cities_taken,
                "t100_production": _t100_production(m),
                "kd_ratio": kd_ratio,
                "capital_held_pp": 100.0 if m.get("capital_held") else 0.0,
                "finish_pp": 100.0 * finish,
                "game_elo": GAME_ELO["win_gain"] * win + GAME_ELO["place_gain"] * finish,
            }
            records.append(
                GameRecord(
                    seed=seed,
                    arm=arm,
                    seat=int(m.get("seat", 0)),
                    genome=str(m.get("genome", "")),
                    win=win,
                    alive=alive,
                    turn=turn,
                    turn_limit=turn_limit,
                    victory=str(m.get("victory") or ""),
                    rival_victory=rival_victory,
                    rival_win_turn=rival_win_turn,
                    death_turn=death,
                    metrics=metric_values,
                    field=_field_marks(m, recorded, rival_win_turn if rival_victory == "science" else None),
                )
            )
    return header, records


def _quantile(sorted_vals: Sequence[float], q: float) -> float:
    if not sorted_vals:
        return 0.0
    if len(sorted_vals) == 1:
        return sorted_vals[0]
    pos = q * (len(sorted_vals) - 1)
    lo = int(math.floor(pos))
    hi = int(math.ceil(pos))
    if lo == hi:
        return sorted_vals[lo]
    frac = pos - lo
    return sorted_vals[lo] * (1.0 - frac) + sorted_vals[hi] * frac


def _sample_variance(values: Sequence[float], mean: float) -> float:
    n = len(values)
    if n < 2:
        return 0.0
    return math.fsum((v - mean) ** 2 for v in values) / (n - 1)


def paired_metric_delta(
    metric: str,
    on_by_seed: dict[int, float],
    off_by_seed: dict[int, float],
    bootstrap_samples: int = DEFAULT_BOOTSTRAP_SAMPLES,
    bootstrap_seed: int = 20261222,
) -> MetricDelta:
    """Compute paired ON-minus-OFF contrast across shared seeds with bootstrap 95% CI and z-score."""
    seeds = sorted(set(on_by_seed) & set(off_by_seed))
    n = len(seeds)
    if n == 0:
        raise ValueError(f"no overlapping seeds for paired metric {metric}")
    on_vals = [on_by_seed[s] for s in seeds]
    off_vals = [off_by_seed[s] for s in seeds]
    diffs = [a - b for a, b in zip(on_vals, off_vals)]
    mean_on = math.fsum(on_vals) / n
    mean_off = math.fsum(off_vals) / n
    delta = math.fsum(diffs) / n
    se = math.sqrt(_sample_variance(diffs, delta) / n) if n >= 2 else 0.0
    z = (delta / se) if se > 0.0 else 0.0

    spec = METRICS[metric]
    if n < 2 or se == 0.0:
        ci_low = delta
        ci_high = delta
        signed_delta = spec.signed(delta)
        p_beneficial = 1.0 if signed_delta > 0.0 else (0.0 if signed_delta < 0.0 else 0.5)
    else:
        rng = random.Random(bootstrap_seed)
        boot: list[float] = []
        beneficial = 0.0
        for _ in range(bootstrap_samples):
            total = 0.0
            for _ in range(n):
                total += diffs[rng.randrange(n)]
            sample_mean = total / n
            boot.append(sample_mean)
            s_val = spec.signed(sample_mean)
            if s_val > 0.0:
                beneficial += 1.0
            elif s_val == 0.0:
                beneficial += 0.5
        boot.sort()
        ci_low = _quantile(boot, 0.025)
        ci_high = _quantile(boot, 0.975)
        p_beneficial = beneficial / bootstrap_samples

    return MetricDelta(
        metric=metric,
        n_on=n,
        n_off=n,
        paired=True,
        mean_on=mean_on,
        mean_off=mean_off,
        delta=delta,
        se=se,
        z=z,
        ci95_low=ci_low,
        ci95_high=ci_high,
        p_beneficial=p_beneficial,
    )


def unpaired_metric_delta(
    metric: str,
    on_vals: Sequence[float],
    off_vals: Sequence[float],
    bootstrap_samples: int = DEFAULT_BOOTSTRAP_SAMPLES,
    bootstrap_seed: int = 20261222,
) -> MetricDelta:
    """Compute unpaired ON-minus-OFF contrast with stratified bootstrap 95% CI and Welch z-score."""
    n_on = len(on_vals)
    n_off = len(off_vals)
    if n_on == 0 or n_off == 0:
        raise ValueError(f"need both ON and OFF observations for {metric} (got {n_on}, {n_off})")
    mean_on = math.fsum(on_vals) / n_on
    mean_off = math.fsum(off_vals) / n_off
    delta = mean_on - mean_off
    var_on = _sample_variance(on_vals, mean_on)
    var_off = _sample_variance(off_vals, mean_off)
    se = math.sqrt((var_on / n_on if n_on >= 2 else 0.0) + (var_off / n_off if n_off >= 2 else 0.0))
    z = (delta / se) if se > 0.0 else 0.0

    spec = METRICS[metric]
    if se == 0.0 or (n_on < 2 and n_off < 2):
        ci_low = delta
        ci_high = delta
        signed_delta = spec.signed(delta)
        p_beneficial = 1.0 if signed_delta > 0.0 else (0.0 if signed_delta < 0.0 else 0.5)
    else:
        rng = random.Random(bootstrap_seed)
        boot: list[float] = []
        beneficial = 0.0
        for _ in range(bootstrap_samples):
            m_on = math.fsum(on_vals[rng.randrange(n_on)] for _ in range(n_on)) / n_on
            m_off = math.fsum(off_vals[rng.randrange(n_off)] for _ in range(n_off)) / n_off
            sample_delta = m_on - m_off
            boot.append(sample_delta)
            s_val = spec.signed(sample_delta)
            if s_val > 0.0:
                beneficial += 1.0
            elif s_val == 0.0:
                beneficial += 0.5
        boot.sort()
        ci_low = _quantile(boot, 0.025)
        ci_high = _quantile(boot, 0.975)
        p_beneficial = beneficial / bootstrap_samples

    return MetricDelta(
        metric=metric,
        n_on=n_on,
        n_off=n_off,
        paired=False,
        mean_on=mean_on,
        mean_off=mean_off,
        delta=delta,
        se=se,
        z=z,
        ci95_low=ci_low,
        ci95_high=ci_high,
        p_beneficial=p_beneficial,
    )


def _record_seats(record: GameRecord) -> tuple[GameRecord, ...]:
    return record.seats if record.seats else (record,)


def cluster_records_by_seed(records: Sequence[GameRecord]) -> dict[int, GameRecord]:
    """Group measured seat records by map seed, averaging multi-seat boards into one game cluster."""
    grouped: dict[int, list[GameRecord]] = {}
    for rec in records:
        grouped.setdefault(rec.seed, []).append(rec)
    clustered: dict[int, GameRecord] = {}
    for seed, group in grouped.items():
        if len(group) == 1:
            clustered[seed] = group[0]
            continue
        ordered = tuple(sorted(group, key=lambda r: r.seat))
        n = len(ordered)
        first = ordered[0]
        metrics = {
            key: math.fsum(r.metrics[key] for r in ordered) / n
            for key in ALL_METRIC_KEYS
        }
        field_keys = {fkey for r in ordered for fkey in r.field}
        field = {
            fkey: math.fsum(r.field[fkey] for r in ordered if fkey in r.field)
            / sum(1 for r in ordered if fkey in r.field)
            for fkey in field_keys
        }
        clustered[seed] = GameRecord(
            seed=seed,
            arm=first.arm,
            seat=-1,
            genome=first.genome,
            win=any(r.win for r in ordered),
            alive=any(r.alive for r in ordered),
            turn=first.turn,
            turn_limit=first.turn_limit,
            victory=first.victory,
            rival_victory=first.rival_victory,
            rival_win_turn=first.rival_win_turn,
            death_turn=None,
            metrics=metrics,
            field=field,
            seats=ordered,
        )
    return clustered


def summarize_records(records: Sequence[GameRecord], profile: Profile | None = None) -> dict[str, Any]:
    """Aggregate summary stats for one arm (baseline or treated); with its
    `profile`, also how the field compares with live games."""
    records = [seat for r in records for seat in _record_seats(r)]
    n = len(records)
    if n == 0:
        return {"games": 0}
    wins = sum(1 for r in records if r.win)
    elims = sum(1 for r in records if not r.alive)
    our_win_turns = sorted(r.turn for r in records if r.win)
    rival_win_turns = sorted(r.rival_win_turn for r in records if not r.win and r.rival_win_turn is not None)
    rival_sci_turns = sorted(
        r.rival_win_turn
        for r in records
        if not r.win and r.rival_victory == "science" and r.rival_win_turn is not None
    )
    our_by_vic: dict[str, int] = {}
    rival_by_vic: dict[str, int] = {}
    for r in records:
        if r.win:
            key = r.victory or "unknown"
            our_by_vic[key] = our_by_vic.get(key, 0) + 1
        elif r.rival_victory:
            rival_by_vic[r.rival_victory] = rival_by_vic.get(r.rival_victory, 0) + 1
    means = {
        k: math.fsum(r.metrics[k] for r in records) / n
        for k in ALL_METRIC_KEYS
    }
    checks = field_check(profile, records) if profile else []
    out: dict[str, Any] = {
        "games": n,
        "wins": wins,
        "eliminations": elims,
        "means": means,
        "our_win_turn_median": _median_int(our_win_turns),
        "rival_win_turn_median": _median_int(rival_win_turns),
        "rival_science_turn_median": _median_int(rival_sci_turns),
        "our_wins_by_victory": dict(sorted(our_by_vic.items())),
        "rival_wins_by_victory": dict(sorted(rival_by_vic.items())),
        "field_check": checks,
    }
    prod_cal = compute_production_calibration(profile, checks)
    if prod_cal is not None:
        out["production_calibration"] = prod_cal
    return out


def _median_int(values: Sequence[int]) -> float | None:
    if not values:
        return None
    mid = len(values) // 2
    if len(values) % 2 == 1:
        return float(values[mid])
    return 0.5 * (values[mid - 1] + values[mid])


def summarize_gene_verdict(
    profile: Profile,
    deltas: dict[str, MetricDelta],
    prince: PrinceRankingEntry | None,
) -> dict[str, Any]:
    """Compute graded Deity composite z-score and Prince-vs-Deity agreement/inversion status."""
    active_primary = [
        deltas[k]
        for k in profile.primary_metrics
        if k in deltas and (deltas[k].se > 0.0 or deltas[k].delta != 0.0)
    ]
    if active_primary:
        composite_z = math.fsum(d.signed_z for d in active_primary) / len(active_primary)
        best = max(active_primary, key=lambda d: abs(d.signed_z))
        best_metric = best.metric
        best_signed_z = best.signed_z
        beneficial_count = sum(1 for d in active_primary if METRICS[d.metric].signed(d.delta) > 0.0)
    else:
        composite_z = 0.0
        best_metric = profile.primary_metrics[0]
        best_signed_z = 0.0
        beneficial_count = 0

    if composite_z >= 1.5 or (best_signed_z >= 1.96 and composite_z > 0.0):
        deity_signal = "helps"
        deity_sign = 1
    elif composite_z <= -1.5 or (best_signed_z <= -1.96 and composite_z < 0.0):
        deity_signal = "hurts"
        deity_sign = -1
    elif composite_z >= 0.75:
        deity_signal = "leans-helps"
        deity_sign = 1
    elif composite_z <= -0.75:
        deity_signal = "leans-hurts"
        deity_sign = -1
    else:
        deity_signal = "flat"
        deity_sign = 0

    if prince is None or prince.diff_pp is None or prince.diff_pp == 0.0:
        relation = "no-prince-ref"
        inverted = False
    else:
        prince_sign = 1 if prince.diff_pp > 0.0 else -1
        if deity_sign == 0:
            relation = "unresolved"
            inverted = False
        elif deity_sign == -prince_sign:
            strong = abs(composite_z) >= 1.5 or abs(best_signed_z) >= 1.96
            relation = "INVERSION (strong)" if strong else "INVERSION (leaning)"
            inverted = True
        else:
            strong = abs(composite_z) >= 1.5 or abs(best_signed_z) >= 1.96
            relation = "AGREE (strong)" if strong else "AGREE (leaning)"
            inverted = False

    return {
        "composite_z": composite_z,
        "best_metric": best_metric,
        "best_signed_z": best_signed_z,
        "primary_beneficial": beneficial_count,
        "primary_active": len(active_primary),
        "deity_signal": deity_signal,
        "prince_vs_deity": relation,
        "inverted": inverted,
    }


def spearman_rank_correlation(xs: Sequence[float], ys: Sequence[float]) -> float | None:
    """Spearman rank correlation between two equal-length sequences, handling ties."""
    if len(xs) != len(ys) or len(xs) < 3:
        return None
    rx = _average_ranks(xs)
    ry = _average_ranks(ys)
    mx = math.fsum(rx) / len(rx)
    my = math.fsum(ry) / len(ry)
    num = math.fsum((a - mx) * (b - my) for a, b in zip(rx, ry))
    dx = math.sqrt(math.fsum((a - mx) ** 2 for a in rx))
    dy = math.sqrt(math.fsum((b - my) ** 2 for b in ry))
    if dx == 0.0 or dy == 0.0:
        return None
    return num / (dx * dy)


def _average_ranks(values: Sequence[float]) -> list[float]:
    indexed = sorted(enumerate(values), key=lambda pair: pair[1])
    ranks = [0.0] * len(values)
    i = 0
    while i < len(indexed):
        j = i
        while j + 1 < len(indexed) and indexed[j + 1][1] == indexed[i][1]:
            j += 1
        avg_rank = 0.5 * (i + j) + 1.0
        for k in range(i, j + 1):
            ranks[indexed[k][0]] = avg_rank
        i = j + 1
    return ranks


def _record_changed(a: GameRecord, b: GameRecord) -> bool:
    """Return True when two paired records on the same seed diverged."""
    if a.seats or b.seats:
        sa, sb = _record_seats(a), _record_seats(b)
        return len(sa) != len(sb) or any(_record_changed(x, y) for x, y in zip(sa, sb))
    return (
        a.win != b.win
        or a.alive != b.alive
        or a.turn != b.turn
        or a.victory != b.victory
        or a.metrics != b.metrics
    )


def _seed_wins(record: GameRecord) -> int:
    return sum(r.win for r in _record_seats(record))


def _two_sided_sign_binom_p(majority: int, total: int) -> float:
    """Exact two-sided binomial p-value for observing >= majority of total symmetric signs."""
    if total <= 0:
        return 1.0
    tail = sum(math.comb(total, k) for k in range(majority, total + 1)) / (2 ** total)
    return min(1.0, 2.0 * tail)


def _welch_z(xs: Sequence[float], ys: Sequence[float]) -> tuple[float, float, float, float]:
    """Return (mean_x, mean_y, mean_x - mean_y, welch_z) for two non-empty samples."""
    mx = math.fsum(xs) / len(xs)
    my = math.fsum(ys) / len(ys)
    vx = _sample_variance(xs, mx)
    vy = _sample_variance(ys, my)
    se = math.sqrt(
        (vx / len(xs) if len(xs) >= 2 else 0.0)
        + (vy / len(ys) if len(ys) >= 2 else 0.0)
    )
    delta = mx - my
    z = (delta / se) if se > 0.0 else 0.0
    return mx, my, delta, z


def summarize_paired_concordance(
    common_seeds: Sequence[int],
    on_map: dict[int, GameRecord],
    off_map: dict[int, GameRecord],
) -> dict[str, Any]:
    """Summarize paired map divergence, active-pair efficiency, and discordant win sign test."""
    n_pairs = len(common_seeds)
    if n_pairs == 0:
        raise ValueError("no overlapping seeds for paired concordance")
    changed_pairs = sum(1 for s in common_seeds if _record_changed(on_map[s], off_map[s]))
    active_share = changed_pairs / n_pairs
    paired_efficiency_x = (1.0 / active_share) if changed_pairs > 0 else None
    wins_gained = sum(1 for s in common_seeds if _seed_wins(on_map[s]) > _seed_wins(off_map[s]))
    wins_lost = sum(1 for s in common_seeds if _seed_wins(off_map[s]) > _seed_wins(on_map[s]))
    wins_tied = n_pairs - wins_gained - wins_lost
    win_sign_p = _two_sided_sign_binom_p(max(wins_gained, wins_lost), wins_gained + wins_lost)
    return {
        "changed_pairs": changed_pairs,
        "active_share": active_share,
        "inert": changed_pairs == 0,
        "paired_efficiency_x": paired_efficiency_x,
        "wins_gained": wins_gained,
        "wins_lost": wins_lost,
        "wins_tied": wins_tied,
        "win_sign_p": win_sign_p,
    }


def evaluate_paired_arm(
    profile: Profile,
    tag: str,
    baseline_records: Sequence[GameRecord],
    arm_records: Sequence[GameRecord],
    baseline_was_on: bool,
    replaced_siblings: Sequence[str],
    prince: PrinceRankingEntry | None,
    bootstrap_samples: int = DEFAULT_BOOTSTRAP_SAMPLES,
    bootstrap_seed: int = 20261222,
) -> dict[str, Any]:
    """Compare one paired candidate arm against the shared baseline, oriented ON minus OFF."""
    base_by_seed = cluster_records_by_seed(baseline_records)
    arm_by_seed = cluster_records_by_seed(arm_records)
    common_seeds = sorted(set(base_by_seed) & set(arm_by_seed))
    if not common_seeds:
        raise ValueError(f"no overlapping seeds between baseline and arm {tag}")

    on_map = base_by_seed if baseline_was_on else arm_by_seed
    off_map = arm_by_seed if baseline_was_on else base_by_seed
    concordance = summarize_paired_concordance(common_seeds, on_map, off_map)

    deltas: dict[str, MetricDelta] = {}
    for idx, key in enumerate(ALL_METRIC_KEYS):
        deltas[key] = paired_metric_delta(
            key,
            {s: on_map[s].metrics[key] for s in common_seeds},
            {s: off_map[s].metrics[key] for s in common_seeds},
            bootstrap_samples=bootstrap_samples,
            bootstrap_seed=bootstrap_seed + idx * 9973,
        )

    verdict = summarize_gene_verdict(profile, deltas, prince)
    arm_vs_base_comp_z = -verdict["composite_z"] if baseline_was_on else verdict["composite_z"]
    return {
        "tag": tag,
        "mode": "paired",
        "baseline_default_on": baseline_was_on,
        "replaced_siblings": list(replaced_siblings),
        "pairs": len(common_seeds),
        **concordance,
        "seed_first": common_seeds[0],
        "seed_last": common_seeds[-1],
        "arm_vs_base_composite_z": arm_vs_base_comp_z,
        "on_summary": summarize_records([on_map[s] for s in common_seeds]),
        "off_summary": summarize_records([off_map[s] for s in common_seeds]),
        "metrics": {k: v.to_dict() for k, v in deltas.items()},
        "prince": _prince_dict(prince),
        "verdict": verdict,
    }


def block_confirmation_status(
    zero_blocks: int,
    num_blocks: int,
    sign_flip: bool,
    sign_consistent: bool,
    pooled_signal: str,
) -> str:
    """What the blocks of one arm say together.

    "Confirmed" is for a pooled signal that clears `helps` or `hurts` with
    every block of that sign. A pooled lean with every block of one sign is
    what a rule that does nothing shows 13% of the time
    (docs/DEITY_GENE_SCREEN.md, "What the labels are worth"), so it stays
    `consistent-weak`.
    """
    if zero_blocks == num_blocks:
        return "inert"
    if sign_flip:
        return "sign-flip"
    if sign_consistent:
        if pooled_signal == "helps":
            return "confirmed-helps"
        if pooled_signal == "hurts":
            return "confirmed-hurts"
        return "consistent-weak"
    return "partial-inert"


def evaluate_multi_block_arm(
    profile: Profile,
    tag: str,
    block_runs: Sequence[dict[str, Any]],
    baseline_was_on: bool,
    replaced_siblings: Sequence[str],
    prince: PrinceRankingEntry | None,
    bootstrap_samples: int = DEFAULT_BOOTSTRAP_SAMPLES,
    bootstrap_seed: int = 20261222,
) -> dict[str, Any]:
    """Evaluate one arm across K >= 1 disjoint seed blocks with independent baselines, plus pooled."""
    if not block_runs:
        raise ValueError(f"no confirmation blocks provided for arm {tag}")

    seen_base_seeds: set[int] = set()
    seen_arm_seeds: set[int] = set()
    all_base_recs: list[GameRecord] = []
    all_arm_recs: list[GameRecord] = []
    block_evals: list[dict[str, Any]] = []

    for blk_pos, blk in enumerate(block_runs):
        b_recs: Sequence[GameRecord] = blk["baseline_records"]
        a_recs: Sequence[GameRecord] = blk["arm_records"]
        b_seeds = {r.seed for r in b_recs}
        a_seeds = {r.seed for r in a_recs}
        overlap_b = seen_base_seeds & b_seeds
        overlap_a = seen_arm_seeds & a_seeds
        if overlap_b or overlap_a:
            overlap = sorted(overlap_b | overlap_a)[:5]
            raise ValueError(
                f"confirmation blocks for `{tag}` share overlapping seeds: {overlap}"
            )
        seen_base_seeds.update(b_seeds)
        seen_arm_seeds.update(a_seeds)
        all_base_recs.extend(b_recs)
        all_arm_recs.extend(a_recs)

        ev = evaluate_paired_arm(
            profile=profile,
            tag=tag,
            baseline_records=b_recs,
            arm_records=a_recs,
            baseline_was_on=baseline_was_on,
            replaced_siblings=replaced_siblings,
            prince=prince,
            bootstrap_samples=bootstrap_samples,
            bootstrap_seed=bootstrap_seed + (blk_pos + 1) * 31337,
        )
        block_evals.append(
            {
                "block": int(blk.get("block", blk_pos)),
                "start_seed": int(blk.get("start_seed", ev["seed_first"])),
                "seed_first": ev["seed_first"],
                "seed_last": ev["seed_last"],
                "pairs": ev["pairs"],
                "changed_pairs": ev["changed_pairs"],
                "active_share": ev["active_share"],
                "inert": ev["inert"],
                "paired_efficiency_x": ev["paired_efficiency_x"],
                "wins_gained": ev["wins_gained"],
                "wins_lost": ev["wins_lost"],
                "wins_tied": ev["wins_tied"],
                "win_sign_p": ev["win_sign_p"],
                "composite_z": ev["verdict"]["composite_z"],
                "arm_vs_base_composite_z": ev["arm_vs_base_composite_z"],
                "best_metric": ev["verdict"]["best_metric"],
                "best_signed_z": ev["verdict"]["best_signed_z"],
                "deity_signal": ev["verdict"]["deity_signal"],
                "primary_metrics": {
                    k: {
                        "delta": ev["metrics"][k]["delta"],
                        "z": ev["metrics"][k]["z"],
                        "signed_z": ev["metrics"][k]["signed_z"],
                        "ci95": ev["metrics"][k]["ci95"],
                        "p_beneficial": ev["metrics"][k]["p_beneficial"],
                    }
                    for k in profile.primary_metrics
                    if k in ev["metrics"]
                },
            }
        )

    pooled = evaluate_paired_arm(
        profile=profile,
        tag=tag,
        baseline_records=all_base_recs,
        arm_records=all_arm_recs,
        baseline_was_on=baseline_was_on,
        replaced_siblings=replaced_siblings,
        prince=prince,
        bootstrap_samples=bootstrap_samples,
        bootstrap_seed=bootstrap_seed,
    )

    zs = [b["composite_z"] for b in block_evals]
    arm_zs = [b["arm_vs_base_composite_z"] for b in block_evals]
    pos_blocks = sum(1 for z in zs if z > 0.0)
    neg_blocks = sum(1 for z in zs if z < 0.0)
    zero_blocks = sum(1 for z in zs if z == 0.0)
    num_blocks = len(block_evals)
    sign_consistent = (pos_blocks == num_blocks) or (neg_blocks == num_blocks)
    sign_flip = (pos_blocks > 0) and (neg_blocks > 0)

    primary_metric_flips: list[dict[str, Any]] = []
    for mkey in profile.primary_metrics:
        m_szs = [
            b["primary_metrics"][mkey]["signed_z"]
            for b in block_evals
            if mkey in b["primary_metrics"]
        ]
        if any(z > 0.0 for z in m_szs) and any(z < 0.0 for z in m_szs):
            max_abs = max(abs(z) for z in m_szs)
            if max_abs >= BUTTERFLY_STRONG_FLIP_METRIC_Z:
                primary_metric_flips.append(
                    {
                        "metric": mkey,
                        "block_signed_zs": m_szs,
                        "max_abs_signed_z": max_abs,
                    }
                )

    max_abs_comp = max((abs(z) for z in zs), default=0.0)
    strong_sign_flip = (
        sign_flip and max_abs_comp >= BUTTERFLY_STRONG_FLIP_COMP_Z
    ) or bool(primary_metric_flips)

    status = block_confirmation_status(
        zero_blocks=zero_blocks,
        num_blocks=num_blocks,
        sign_flip=sign_flip,
        sign_consistent=sign_consistent,
        pooled_signal=pooled["verdict"]["deity_signal"],
    )

    pooled["block_confirmation"] = {
        "num_blocks": num_blocks,
        "block_composite_zs": zs,
        "arm_vs_base_composite_zs": arm_zs,
        "positive_blocks": pos_blocks,
        "negative_blocks": neg_blocks,
        "zero_blocks": zero_blocks,
        "sign_consistent": sign_consistent,
        "sign_flip": sign_flip,
        "strong_sign_flip": strong_sign_flip,
        "primary_metric_flips": primary_metric_flips,
        "max_block_spread": (max(zs) - min(zs)) if zs else 0.0,
        "status": status,
        "blocks": block_evals,
    }
    return pooled


def _same_sign_skew(
    arm_vs_base_zs: Sequence[float],
    *,
    threshold: float = BUTTERFLY_SAME_SIGN_THRESHOLD,
    min_arms: int = BUTTERFLY_MIN_ARMS,
) -> dict[str, Any]:
    """Measure whether active arms shift predominantly in one direction vs a shared baseline."""
    n_arms = len(arm_vs_base_zs)
    active = [float(z) for z in arm_vs_base_zs if z != 0.0]
    n_active = len(active)
    n_better = sum(1 for z in active if z > 0.0)
    n_worse = sum(1 for z in active if z < 0.0)
    majority = max(n_better, n_worse)
    frac = (majority / n_active) if n_active > 0 else 0.0
    if n_worse > n_better:
        direction = "worse-than-baseline"
    elif n_better > n_worse:
        direction = "better-than-baseline"
    else:
        direction = "balanced"
    mean_z = (math.fsum(active) / n_active) if n_active > 0 else 0.0
    binom_p = _two_sided_sign_binom_p(majority, n_active)
    flagged = (n_active >= min_arms) and (frac >= threshold)
    return {
        "n_arms": n_arms,
        "n_active": n_active,
        "n_better_than_baseline": n_better,
        "n_worse_than_baseline": n_worse,
        "same_sign_fraction": frac,
        "majority_direction": direction,
        "mean_arm_vs_base_z": mean_z,
        "binom_p": binom_p,
        "flagged": flagged,
    }


def _baseline_block_drift(
    profile: Profile,
    block_baseline_records: Sequence[tuple[int, Sequence[GameRecord]]],
    *,
    z_threshold: float = BASELINE_BLOCK_DRIFT_Z,
) -> list[dict[str, Any]]:
    """Flag primary metrics where independent block baselines differ by |Welch z| >= z_threshold."""
    drifts: list[dict[str, Any]] = []
    if len(block_baseline_records) < 2:
        return drifts
    for i in range(len(block_baseline_records)):
        bi, recs_i = block_baseline_records[i]
        if not recs_i:
            continue
        clusters_i = list(cluster_records_by_seed(recs_i).values())
        for j in range(i + 1, len(block_baseline_records)):
            bj, recs_j = block_baseline_records[j]
            if not recs_j:
                continue
            clusters_j = list(cluster_records_by_seed(recs_j).values())
            for mkey in profile.primary_metrics:
                xs = [r.metrics[mkey] for r in clusters_i]
                ys = [r.metrics[mkey] for r in clusters_j]
                mx, my, delta, z = _welch_z(xs, ys)
                if abs(z) >= z_threshold:
                    drifts.append(
                        {
                            "block_a": bi,
                            "block_b": bj,
                            "metric": mkey,
                            "mean_a": mx,
                            "mean_b": my,
                            "delta": delta,
                            "z": z,
                        }
                    )
    return drifts


def diagnose_butterfly_bias(
    profile: Profile,
    results: Sequence[dict[str, Any]],
    block_baseline_records: Sequence[tuple[int, Sequence[GameRecord]]] | None = None,
    *,
    same_sign_threshold: float = BUTTERFLY_SAME_SIGN_THRESHOLD,
    min_arms: int = BUTTERFLY_MIN_ARMS,
) -> dict[str, Any]:
    """Detect shared-baseline butterfly regression-to-the-mean and cross-block sign flips.

    Checks three signatures observed when a single shared baseline draws a lucky or
    unlucky trajectory (e.g. #9045 `rhai-5-live` Block 1):
      1. `>= same_sign_threshold` (default 80%) of active arms (with at least `min_arms`)
         shift in the same direction in `arm - baseline` coordinates within any block or pooled.
      2. Any arm flips `composite_z` sign between confirmation blocks (or flips a primary
         metric that reached `|signed_z| >= 1.5` in one block).
      3. Independent block baselines drift apart by `|Welch z| >= 2.5` on a primary metric.
    """
    multi_items = [r for r in results if r.get("block_confirmation")]
    num_blocks = (
        int(multi_items[0]["block_confirmation"]["num_blocks"]) if multi_items else 1
    )

    block_skews: list[dict[str, Any]] = []
    if multi_items and num_blocks > 1:
        for b_idx in range(num_blocks):
            b_zs = [
                r["block_confirmation"]["arm_vs_base_composite_zs"][b_idx]
                for r in multi_items
                if b_idx < len(r["block_confirmation"]["arm_vs_base_composite_zs"])
            ]
            block_num = int(multi_items[0]["block_confirmation"]["blocks"][b_idx]["block"])
            block_skews.append(
                {
                    "block": block_num,
                    **_same_sign_skew(
                        b_zs, threshold=same_sign_threshold, min_arms=min_arms
                    ),
                }
            )
    else:
        arm_zs = [
            float(
                r.get(
                    "arm_vs_base_composite_z",
                    -r["verdict"]["composite_z"]
                    if r.get("baseline_default_on")
                    else r["verdict"]["composite_z"],
                )
            )
            for r in results
        ]
        block_skews.append(
            {
                "block": 0,
                **_same_sign_skew(
                    arm_zs, threshold=same_sign_threshold, min_arms=min_arms
                ),
            }
        )

    pooled_zs = [
        float(
            r.get(
                "arm_vs_base_composite_z",
                -r["verdict"]["composite_z"]
                if r.get("baseline_default_on")
                else r["verdict"]["composite_z"],
            )
        )
        for r in results
    ]
    pooled_same_sign = _same_sign_skew(
        pooled_zs, threshold=same_sign_threshold, min_arms=min_arms
    )

    sign_flip_arms: list[dict[str, Any]] = []
    strong_sign_flip_arms: list[dict[str, Any]] = []
    for r in multi_items:
        bc = r["block_confirmation"]
        zs = bc["block_composite_zs"]
        entry = {
            "tag": r["tag"],
            "block_composite_zs": zs,
            "max_abs_block_z": max((abs(z) for z in zs), default=0.0),
            "strong": bool(bc["strong_sign_flip"]),
            "primary_metric_flips": bc["primary_metric_flips"],
        }
        if bc["sign_flip"]:
            sign_flip_arms.append(entry)
        if bc["strong_sign_flip"]:
            strong_sign_flip_arms.append(entry)

    baseline_drift = _baseline_block_drift(profile, block_baseline_records or ())

    reasons: list[str] = []
    for bs in block_skews:
        if bs["flagged"]:
            maj = max(bs["n_better_than_baseline"], bs["n_worse_than_baseline"])
            hint = (
                "lucky shared baseline"
                if bs["majority_direction"] == "worse-than-baseline"
                else "unlucky shared baseline"
            )
            reasons.append(
                f"Block {bs['block']}: {maj}/{bs['n_active']} "
                f"({100.0 * bs['same_sign_fraction']:.0f}%) active arms shifted "
                f"{bs['majority_direction']} (mean arm−base comp_z={bs['mean_arm_vs_base_z']:+.2f}, "
                f"p={bs['binom_p']:.3f}; possible {hint})"
            )
    if num_blocks > 1 and pooled_same_sign["flagged"]:
        maj = max(
            pooled_same_sign["n_better_than_baseline"],
            pooled_same_sign["n_worse_than_baseline"],
        )
        reasons.append(
            f"Pooled across {num_blocks} blocks: {maj}/{pooled_same_sign['n_active']} "
            f"({100.0 * pooled_same_sign['same_sign_fraction']:.0f}%) active arms shifted "
            f"{pooled_same_sign['majority_direction']} "
            f"(mean arm−base comp_z={pooled_same_sign['mean_arm_vs_base_z']:+.2f}, "
            f"p={pooled_same_sign['binom_p']:.3f})"
        )
    flipped_tags: set[str] = set()
    for sf in sign_flip_arms:
        flipped_tags.add(sf["tag"])
        zs_txt = ", ".join(f"B{i}={z:+.2f}" for i, z in enumerate(sf["block_composite_zs"]))
        label = "Strong cross-block sign flip" if sf["strong"] else "Cross-block sign flip"
        reasons.append(f"{label} on `{sf['tag']}` ({zs_txt})")
    for ssf in strong_sign_flip_arms:
        if ssf["tag"] not in flipped_tags and ssf["primary_metric_flips"]:
            bits = ", ".join(
                f"{mf['metric']} ({'/'.join(f'{z:+.2f}' for z in mf['block_signed_zs'])})"
                for mf in ssf["primary_metric_flips"]
            )
            reasons.append(f"Primary-metric cross-block sign flip on `{ssf['tag']}`: {bits}")
    for dr in baseline_drift:
        spec = METRICS[dr["metric"]]
        prec = spec.precision
        reasons.append(
            f"Baseline drift between Block {dr['block_a']} and Block {dr['block_b']} on "
            f"`{dr['metric']}` ({dr['mean_a']:.{prec}f}{spec.unit} vs "
            f"{dr['mean_b']:.{prec}f}{spec.unit}, Welch z={dr['z']:+.2f})"
        )

    return {
        "flagged": bool(reasons),
        "reasons": reasons,
        "same_sign_threshold": same_sign_threshold,
        "min_arms": min_arms,
        "blocks": block_skews,
        "pooled_same_sign": pooled_same_sign,
        "sign_flip_arms": sign_flip_arms,
        "strong_sign_flip_arms": strong_sign_flip_arms,
        "baseline_block_drift": baseline_drift,
    }


_PB12_GENERATOR: tuple[int, ...] = (1, 1, -1, 1, 1, 1, -1, -1, -1, 1, -1)


def _hadamard_columns(order: int) -> list[list[int]] | None:
    """Return an exact `order x (order - 1)` orthogonal +/-1 matrix for supported Hadamard orders."""
    if order == 12:
        g = list(_PB12_GENERATOR)
        return [g[-i:] + g[:-i] for i in range(11)] + [[-1] * 11]
    if order in (4, 8, 16, 32):
        mat = [[1]]
        while len(mat) < order:
            mat = [r + r for r in mat] + [r + [-x for x in r] for r in mat]
        return [r[1:] for r in mat]
    return None


def foldover_design_matrix(
    blocks: int,
    n_factors: int,
    seed: int,
) -> tuple[list[list[int]], str]:
    """Build a `blocks x n_factors` +/-1 block design for paired-seed foldover screening.

    Uses an exact Resolution-IV orthogonal Hadamard / Plackett-Burman matrix (orders
    4, 8, 12, 16, 32) whenever `n_factors <= blocks - 1`, so main effects are mutually
    orthogonal and unconfounded with all two-factor interactions. Falls back to
    balanced random foldover columns otherwise.
    """
    rng = random.Random(seed ^ 0x5A17_BEEF)
    had = _hadamard_columns(blocks)
    if had is not None and n_factors <= blocks - 1:
        col_indices = list(range(blocks - 1))
        rng.shuffle(col_indices)
        chosen = col_indices[:n_factors]
        row_order = list(range(blocks))
        rng.shuffle(row_order)
        flips = [rng.choice((-1, 1)) for _ in range(n_factors)]
        matrix = [
            [had[r][c] * flips[j] for j, c in enumerate(chosen)]
            for r in row_order
        ]
        return matrix, f"orthogonal-hadamard-{blocks}"
    matrix = [[0] * n_factors for _ in range(blocks)]
    for j in range(n_factors):
        half = blocks // 2
        col = [1] * half + [-1] * (blocks - half)
        if blocks % 2 == 1 and rng.random() < 0.5:
            col[-1] = 1
        rng.shuffle(col)
        for r in range(blocks):
            matrix[r][j] = col[r]
    return matrix, "balanced-random-foldover"


def evaluate_paired_random_blocks(
    profile: Profile,
    tags: Sequence[str],
    block_pairs: Sequence[tuple[set[str], list[GameRecord], set[str], list[GameRecord]]],
    prince_map: dict[str, PrinceRankingEntry],
    baseline_set: set[str],
    replaced_siblings_map: dict[str, list[str]] | None = None,
    bootstrap_samples: int = DEFAULT_BOOTSTRAP_SAMPLES,
    bootstrap_seed: int = 20261222,
) -> list[dict[str, Any]]:
    """Evaluate paired-seed foldover blocks where each block pairs genome A with complement B."""
    results: list[dict[str, Any]] = []
    replaced_map = replaced_siblings_map or {}
    for tag_idx, tag in enumerate(tags):
        on_by_seed: dict[int, GameRecord] = {}
        off_by_seed: dict[int, GameRecord] = {}
        for genome_a, recs_a, genome_b, recs_b in block_pairs:
            in_a = tag in genome_a
            in_b = tag in genome_b
            if in_a == in_b:
                continue
            map_a = cluster_records_by_seed(recs_a)
            map_b = cluster_records_by_seed(recs_b)
            for seed in sorted(set(map_a) & set(map_b)):
                if in_a:
                    on_by_seed[seed] = map_a[seed]
                    off_by_seed[seed] = map_b[seed]
                else:
                    on_by_seed[seed] = map_b[seed]
                    off_by_seed[seed] = map_a[seed]
        common = sorted(set(on_by_seed) & set(off_by_seed))
        if not common:
            continue
        deltas = {
            key: paired_metric_delta(
                key,
                {s: on_by_seed[s].metrics[key] for s in common},
                {s: off_by_seed[s].metrics[key] for s in common},
                bootstrap_samples=bootstrap_samples,
                bootstrap_seed=bootstrap_seed + tag_idx * 100003 + idx * 9973,
            )
            for idx, key in enumerate(ALL_METRIC_KEYS)
        }
        prince = prince_map.get(tag)
        verdict = summarize_gene_verdict(profile, deltas, prince)
        results.append(
            {
                "tag": tag,
                "mode": "paired-random",
                "baseline_default_on": tag in baseline_set,
                "replaced_siblings": list(replaced_map.get(tag, ())),
                "pairs": len(common),
                "seed_first": common[0],
                "seed_last": common[-1],
                "on_summary": summarize_records([on_by_seed[s] for s in common]),
                "off_summary": summarize_records([off_by_seed[s] for s in common]),
                "metrics": {k: v.to_dict() for k, v in deltas.items()},
                "prince": _prince_dict(prince),
                "verdict": verdict,
            }
        )
    return results


def diagnose_foldover_spillover(
    tags: Sequence[str],
    block_pairs: Sequence[tuple[set[str], list[GameRecord], set[str], list[GameRecord]]],
    *,
    min_factors: int = FOLDOVER_SPILLOVER_MIN_FACTORS,
    diverged_threshold: float = FOLDOVER_SPILLOVER_DIVERGED_THRESHOLD,
) -> dict[str, Any]:
    """Measure paired-seed foldover map divergence and flag multi-gene butterfly spillover."""
    grouped = group_candidate_families(tags)
    n_factors = len(grouped)
    total_pairs = 0
    diverged_pairs = 0
    for _genome_a, recs_a, _genome_b, recs_b in block_pairs:
        map_a = cluster_records_by_seed(recs_a)
        map_b = cluster_records_by_seed(recs_b)
        for seed in sorted(set(map_a) & set(map_b)):
            total_pairs += 1
            if _record_changed(map_a[seed], map_b[seed]):
                diverged_pairs += 1
    diverged_share = (diverged_pairs / total_pairs) if total_pairs else 0.0
    flagged = (n_factors >= min_factors) and (diverged_share >= diverged_threshold)
    note = (
        f"Co-toggled candidate genes ({n_factors} orthogonal factors) perturbed "
        f"{diverged_pairs}/{total_pairs} ({100.0 * diverged_share:.1f}%) "
        f"foldover map pairs, removing ON == OFF seed cancellation for sparse or late genes; "
        f"confirm candidates or test inertness with `--mode paired --confirm-blocks 2`."
        if flagged
        else None
    )
    return {
        "flagged": flagged,
        "n_candidates": len(tags),
        "n_factors": n_factors,
        "min_factors": min_factors,
        "diverged_threshold": diverged_threshold,
        "foldover_pairs": total_pairs,
        "foldover_diverged_pairs": diverged_pairs,
        "foldover_diverged_share": diverged_share,
        "recommended_followup": "--mode paired --confirm-blocks 2",
        "note": note,
    }


def evaluate_random_screen(
    profile: Profile,
    header: dict[str, Any],
    records: Sequence[GameRecord],
    prince_map: dict[str, PrinceRankingEntry],
    selected_tags: Sequence[str] | None = None,
    bootstrap_samples: int = DEFAULT_BOOTSTRAP_SAMPLES,
    bootstrap_seed: int = 20261222,
) -> list[dict[str, Any]]:
    """Evaluate a randomized multi-gene `gene_screen` JSONL across graded metrics."""
    header_genes: list[str] = list(header.get("genes") or [])
    index_by_tag = {tag: i for i, tag in enumerate(header_genes)}
    screened: list[str] = list(header.get("screened") or [])
    targets = list(selected_tags) if selected_tags else screened
    results: list[dict[str, Any]] = []
    for tag_idx, tag in enumerate(targets):
        if tag not in index_by_tag:
            continue
        bit_idx = index_by_tag[tag]
        on_recs = [r for r in records if len(r.genome) > bit_idx and r.genome[bit_idx] == "1"]
        off_recs = [r for r in records if len(r.genome) > bit_idx and r.genome[bit_idx] == "0"]
        if not on_recs or not off_recs:
            continue
        deltas = {
            key: unpaired_metric_delta(
                key,
                [r.metrics[key] for r in on_recs],
                [r.metrics[key] for r in off_recs],
                bootstrap_samples=bootstrap_samples,
                bootstrap_seed=bootstrap_seed + tag_idx * 100003 + idx * 9973,
            )
            for idx, key in enumerate(ALL_METRIC_KEYS)
        }
        prince = prince_map.get(tag)
        verdict = summarize_gene_verdict(profile, deltas, prince)
        results.append(
            {
                "tag": tag,
                "mode": "random",
                "baseline_default_on": prince.default_on if prince else None,
                "replaced_siblings": [],
                "pairs": 0,
                "n_on": len(on_recs),
                "n_off": len(off_recs),
                "on_summary": summarize_records(on_recs),
                "off_summary": summarize_records(off_recs),
                "metrics": {k: v.to_dict() for k, v in deltas.items()},
                "prince": _prince_dict(prince),
                "verdict": verdict,
            }
        )
    return results


def _prince_dict(entry: PrinceRankingEntry | None) -> dict[str, Any] | None:
    if entry is None:
        return None
    return {
        "rank": entry.rank,
        "default_on": entry.default_on,
        "diff_pp": entry.diff_pp,
        "p_positive_pct": entry.p_positive_pct,
        "versions": entry.versions,
        "batch_deltas": list(entry.batch_deltas),
    }


def rank_and_correlate(results: list[dict[str, Any]]) -> dict[str, Any]:
    """Attach Deity rank within the screened cohort and compute Prince-vs-Deity rank correlation."""
    ordered = sorted(
        results,
        key=lambda item: (item["verdict"]["composite_z"], item["verdict"]["best_signed_z"]),
        reverse=True,
    )
    for idx, item in enumerate(ordered, start=1):
        item["verdict"]["deity_rank"] = idx

    prince_vals: list[float] = []
    deity_vals: list[float] = []
    inversions: list[str] = []
    for item in ordered:
        prince = item.get("prince")
        if prince and prince.get("diff_pp") is not None:
            prince_vals.append(float(prince["diff_pp"]))
            deity_vals.append(float(item["verdict"]["composite_z"]))
        if item["verdict"].get("inverted"):
            inversions.append(item["tag"])
    rho = spearman_rank_correlation(prince_vals, deity_vals)
    return {
        "ranked_results": ordered,
        "spearman_rho_prince_vs_deity": rho,
        "inversion_count": len(inversions),
        "inversions": inversions,
    }


def profile_cli_args(
    profile: Profile,
    turns: int | None = None,
    difficulty: str | None = None,
    target_mix: str | None = None,
    extra_args: Sequence[str] = (),
) -> list[str]:
    """Build the `gene_screen` profile CLI flags with optional overrides."""
    args = list(profile.gene_screen_args)
    if turns is not None:
        args = _replace_or_append_flag(args, "--turns", str(turns))
    if difficulty is not None:
        args = _replace_or_append_flag(args, "--difficulty", difficulty)
    if target_mix is not None:
        args = _replace_or_append_flag(args, "--target-mix", target_mix)
    args.extend(extra_args)
    return args


def _replace_or_append_flag(args: list[str], flag: str, value: str) -> list[str]:
    out = list(args)
    for i, item in enumerate(out):
        if item == flag and i + 1 < len(out):
            out[i + 1] = value
            return out
    out.extend([flag, value])
    return out


def discover_gene_screen_binary(explicit: Path | None = None) -> Path:
    """Locate a built `gene_screen` binary, preferring the newest build."""
    if explicit is not None:
        if not explicit.is_file():
            raise FileNotFoundError(f"gene_screen binary not found: {explicit}")
        return explicit
    env_bin = os.environ.get("CIVVIS_GENE_SCREEN_BIN", "").strip()
    if env_bin:
        candidate = Path(env_bin)
        if candidate.is_file():
            return candidate
    candidates: list[Path] = []
    for rel in ("target/release/gene_screen", "target/games/gene_screen", "target/ci/gene_screen"):
        path = ROOT / rel
        if path.is_file() and os.access(path, os.X_OK):
            candidates.append(path)
    runs_dir = ROOT.parent / "civvis-runs"
    if runs_dir.is_dir():
        for found in runs_dir.glob("*/sources/*/target/release/gene_screen"):
            if found.is_file() and os.access(found, os.X_OK):
                candidates.append(found)
    if not candidates:
        raise FileNotFoundError(
            "no built `gene_screen` binary found; build with "
            "`nice -n 10 cargo build --profile games --features developer-tools --bin gene_screen --jobs 4` "
            "or pass --binary PATH"
        )
    candidates.sort(key=lambda p: p.stat().st_mtime, reverse=True)
    return candidates[0]


def _jsonl_has_seeds(path: Path, start_seed: int, games: int) -> bool:
    if not path.is_file():
        return False
    expected = set(range(start_seed, start_seed + games))
    seen: set[int] = set()
    try:
        with path.open("r", encoding="utf-8") as handle:
            for line in handle:
                obj = json.loads(line)
                if obj.get("kind") == "game":
                    seen.add(int(obj["seed"]))
    except (OSError, ValueError, KeyError):
        return False
    return expected.issubset(seen)


def _run_gene_screen_cmd(
    binary: Path,
    args: Sequence[str],
    nice_level: int = 10,
    dry_run: bool = False,
    label: str = "",
) -> list[str]:
    cmd = [str(binary), *args]
    if dry_run:
        return cmd

    if label:
        print(f"[deity_gene_screen] running {label}...", file=sys.stderr, flush=True)

    def _preexec() -> None:
        if nice_level > 0:
            try:
                os.nice(nice_level)
            except OSError:
                pass

    subprocess.run(
        cmd,
        check=True,
        preexec_fn=_preexec if os.name == "posix" else None,
    )
    if label:
        print(f"[deity_gene_screen] finished {label}", file=sys.stderr, flush=True)
    return cmd


def _write_tag_file(path: Path, tags: Sequence[str]) -> Path:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("\n".join(tags) + "\n", encoding="utf-8")
    return path


def _safe_slug(name: str) -> str:
    return re.sub(r"[^a-zA-Z0-9._-]+", "_", name).strip("_") or "arm"


def _fmt_delta(delta: dict[str, Any]) -> str:
    spec = METRICS[delta["metric"]]
    prec = spec.precision
    sign = "+" if delta["delta"] >= 0 else ""
    ci_lo, ci_hi = delta["ci95"]
    return (
        f"{sign}{delta['delta']:.{prec}f}{spec.unit} "
        f"[{ci_lo:+.{prec}f}, {ci_hi:+.{prec}f}] (z={delta['z']:+.2f})"
    )


def _fmt_short_delta(delta: dict[str, Any]) -> str:
    spec = METRICS[delta["metric"]]
    prec = spec.precision
    return f"{delta['delta']:+.{prec}f}{spec.unit} (z={delta['z']:+.2f})"


def _fmt_changed_cell(item: dict[str, Any]) -> str:
    suffix = ", inert" if item.get("inert") else ""
    return f"{item['changed_pairs']}/{item['pairs']} ({100.0 * item['active_share']:.1f}%{suffix})"


def _fmt_win_sign_cell(item: dict[str, Any]) -> str:
    return f"+{item['wins_gained']}/-{item['wins_lost']} (p={item['win_sign_p']:.4f})"


def render_markdown(report: dict[str, Any]) -> str:
    """Render a Deity gene screen report as a GitHub-flavored Markdown document."""
    profile_name = report["profile"]
    profile = PROFILES[profile_name]
    meta = report["meta"]
    lines: list[str] = [
        f"# Deity Graded Gene Screen — `{profile_name}`",
        "",
        f"- **Date (UTC):** {meta['generated_utc']}",
        f"- **Mode:** `{meta['mode']}`",
        f"- **Profile:** {profile.description}",
        f"- **Calibration note:** {profile.reference_note}",
    ]
    if meta.get("baseline_genome"):
        lines.append(f"- **Baseline:** {meta['baseline_genome']}")
    if meta.get("build"):
        b = meta["build"]
        lines.append(
            f"- **Binary:** commit `{b.get('commit', '?')[:12]}` · "
            f"genes sha `{b.get('genes_sha256', '?')[:12]}` · "
            f"binary sha `{b.get('binary_sha256', '?')[:12]}`"
        )
    confirm_blocks = int(meta.get("confirm_blocks") or 1)
    block_seeds = meta.get("block_seeds") or []
    if meta.get("games"):
        lines.append(
            f"- **Sample:** {meta['games']} paired maps per arm "
            f"(seeds `{meta.get('start_seed')}..{int(meta.get('start_seed', 0)) + int(meta['games']) - 1}`)"
            if meta["mode"] != "random"
            else f"- **Sample:** {meta['games']} games (start seed `{meta.get('start_seed')}`)"
        )
        if confirm_blocks > 1 and block_seeds:
            total_pairs = int(meta["games"]) * confirm_blocks
            seed_ranges = ", ".join(
                f"`{int(s)}..{int(s) + int(meta['games']) - 1}`" for s in block_seeds
            )
            lines[-1] = (
                f"- **Sample:** {total_pairs} paired maps per arm across {confirm_blocks} "
                f"independent blocks ({meta['games']}/block; seeds {seed_ranges})"
            )
    if report.get("baseline_summary") and report["baseline_summary"].get("games"):
        bs = report["baseline_summary"]
        bm = bs["means"]
        summary_label = (
            "Cohort mean (all foldover arms)"
            if meta["mode"] == "paired-random"
            else ("Cohort mean (random screen)" if meta["mode"] == "random" else "Baseline")
        )
        if confirm_blocks > 1 and meta["mode"] in ("paired", "bundle"):
            summary_label = f"Pooled baseline ({confirm_blocks} independent blocks)"
        lines.append(
            f"- **{summary_label}:** "
            f"win {bm['win_pp']:.1f}% ({bs['wins']}/{bs['games']}), "
            f"alive t80 {bm['alive_t80_pp']:.1f}%, alive t100 {bm['alive_t100_pp']:.1f}%, "
            f"cities lost t100 {bm['cities_lost_100']:.2f}, "
            f"score ratio {bm['score_ratio']:.3f}x, "
            f"turn margin {bm['turn_margin']:+.1f}t, "
            f"captures {bm['cities_taken']:.2f}, t100 prod {bm['t100_production']:.1f}"
        )
    for blk_base in report.get("block_baselines") or []:
        bbs = blk_base.get("summary") or {}
        if not bbs.get("games"):
            continue
        bbm = bbs["means"]
        seed_end = int(blk_base["start_seed"]) + int(blk_base.get("games", bbs["games"])) - 1
        lines.append(
            f"  - **Block {blk_base['block']} baseline** "
            f"(seeds `{blk_base['start_seed']}..{seed_end}`, "
            f"n={bbs['games']}): win {bbm['win_pp']:.1f}% ({bbs['wins']}/{bbs['games']}), "
            f"alive t80 {bbm['alive_t80_pp']:.1f}%, alive t100 {bbm['alive_t100_pp']:.1f}%, "
            f"cities lost t100 {bbm['cities_lost_100']:.2f}, "
            f"score ratio {bbm['score_ratio']:.3f}x, "
            f"turn margin {bbm['turn_margin']:+.1f}t, t100 prod {bbm['t100_production']:.1f}"
        )
    checks = (report.get("baseline_summary") or {}).get("field_check") or []
    if checks:
        lines.append("- **Field v live games:** " + ", ".join(
            f"{c['label']} {c['field']:.2f} (live {c['live']:.2f}{', **off**' if c['off'] else ''})" for c in checks))
        if any(c["off"] for c in checks):
            lines.append("- ⚠ **This field no longer treats the seat as live rivals do.** Refit it before "
                         "arming or dropping a rule on these numbers (docs/CHEAT_SCALE.md).")
    pcal = report.get("production_calibration") or (report.get("baseline_summary") or {}).get("production_calibration")
    if pcal:
        prefix = "- ⚠ " if pcal.get("drifted") else "- "
        lines.append(
            f"{prefix}**Turn-100 Production calibration:** field {pcal['field_mean']:.1f}/turn vs live "
            f"{pcal['live_mean']:.1f}/turn ({pcal['drift_pct']:+.1f}%, z={pcal['z']:+.2f}; "
            f"live-equivalent scale `{pcal['sim_to_live_scale']:.3f}x`)"
        )
    bb = report.get("butterfly_bias")
    if bb:
        if bb.get("flagged"):
            lines.append("- ⚠ **Shared-baseline butterfly-bias warning:**")
            for reason in bb.get("reasons") or []:
                lines.append(f"  - {reason}")
        elif len(bb.get("blocks") or []) > 1 or any(
            int(b.get("n_active", 0)) >= int(bb.get("min_arms", BUTTERFLY_MIN_ARMS))
            for b in bb.get("blocks") or []
        ):
            blk_bits = ", ".join(
                f"Block {b['block']}: {b['n_better_than_baseline']} better / "
                f"{b['n_worse_than_baseline']} worse vs baseline"
                for b in bb.get("blocks") or []
            )
            lines.append(
                f"- **Shared-baseline butterfly-bias check:** clean "
                f"({blk_bits}; 0 cross-block sign flips)"
            )
    if meta.get("design"):
        lines.append(f"- **Block design:** `{meta['design']}`")
    fs = report.get("foldover_spillover")
    if fs:
        lines.append(
            f"- **Foldover map divergence:** {fs['foldover_diverged_pairs']}/{fs['foldover_pairs']} "
            f"({100.0 * fs['foldover_diverged_share']:.1f}%) paired block maps diverged"
        )
        if fs.get("flagged"):
            lines.append(f"- ⚠ **Foldover butterfly-spillover diagnostic:** {fs['note']}")
    rho = report["summary"].get("spearman_rho_prince_vs_deity")
    if rho is not None:
        lines.append(
            f"- **Prince vs Deity rank correlation (Spearman ρ):** `{rho:+.3f}` · "
            f"**Inversions:** {report['summary']['inversion_count']} "
            f"({', '.join(f'`{t}`' for t in report['summary']['inversions']) or 'none'})"
        )
    lines.append("")

    # Primary comparison table
    primary = list(profile.primary_metrics)
    # The finish and Game Elo stand beside the verdict's own metrics and count toward none.
    shown = [*primary, *(k for k in ("finish_pp", "game_elo") if k not in primary)]
    has_blocks = any(item.get("block_confirmation") for item in report["results"])
    has_concordance = any("changed_pairs" in item for item in report["results"])
    header_cols = [
        "Deity Rank",
        "Gene",
        "Prince Rank / Default / Diff",
        *(("Changed", "Wins +/− (sign p)") if has_concordance else ()),
        *(METRICS[k].label for k in shown),
        "Comp z",
        *(("Block Comp z", "Blocks") if has_blocks else ()),
        "Prince vs Deity",
    ]
    lines.append("| " + " | ".join(header_cols) + " |")
    align_cols = [
        "---:",
        "---",
        "---",
        *(("---:", "---:") if has_concordance else ()),
        *("---:" for _ in shown),
        "---:",
    ]
    if has_blocks:
        align_cols.extend(["---", "---"])
    align_cols.append("---")
    lines.append("|" + "|".join(align_cols) + "|")

    for item in report["results"]:
        v = item["verdict"]
        prince = item.get("prince")
        if prince:
            dflt = "**on**" if prince["default_on"] else "off"
            diff = f"{prince['diff_pp']:+.2f}%" if prince.get("diff_pp") is not None else "—"
            p_cell = f"#{prince['rank']} · {dflt} · {diff}"
        else:
            p_cell = "—"
        tag_cell = f"`{item['tag']}`"
        if item.get("replaced_siblings"):
            tag_cell += f" (vs `{'`, `'.join(item['replaced_siblings'])}`)"
        row_cells = [
            str(v.get("deity_rank", "—")),
            tag_cell,
            p_cell,
            *((_fmt_changed_cell(item), _fmt_win_sign_cell(item)) if has_concordance else ()),
            *(_fmt_short_delta(item["metrics"][k]) for k in shown),
            f"{v['composite_z']:+.2f}",
        ]
        if has_blocks:
            bc = item.get("block_confirmation")
            if bc:
                b_zs_txt = " / ".join(
                    f"B{b['block']}:{b['composite_z']:+.2f}" for b in bc["blocks"]
                )
                status = bc["status"]
                if bc["sign_flip"]:
                    status_cell = f"**{status}** ({bc['positive_blocks']}+/{bc['negative_blocks']}-)"
                elif bc["sign_consistent"]:
                    status_cell = f"{status} ({bc['num_blocks']}/{bc['num_blocks']})"
                else:
                    status_cell = status
                row_cells.extend([b_zs_txt, status_cell])
            else:
                row_cells.extend(["—", "—"])
        row_cells.append(
            f"**{v['prince_vs_deity']}**" if v.get("inverted") else v["prince_vs_deity"]
        )
        lines.append("| " + " | ".join(row_cells) + " |")

    lines.extend(["", "## Detailed Graded Deltas (ON minus OFF, 95% Bootstrap CI)", ""])
    detail_metrics = list(
        dict.fromkeys(
            list(primary)
            + ["win_pp", "alive_t80_pp", "alive_t100_pp", "cities_lost_100", "score_ratio", "turn_margin", "cities_taken", "t100_production", "kd_ratio",
               "finish_pp", "game_elo"]
        )
    )
    for item in report["results"]:
        v = item["verdict"]
        note = ""
        if item.get("replaced_siblings"):
            note = f" — replaces default-on sibling(s): {', '.join(item['replaced_siblings'])}"
        lines.append(f"### `{item['tag']}` ({v['deity_signal']} · {v['prince_vs_deity']}){note}")
        lines.append("")
        if "changed_pairs" in item:
            eff = (
                f"{item['paired_efficiency_x']:.2f}x paired efficiency"
                if item.get("paired_efficiency_x") is not None
                else "inert on baseline genome"
            )
            lines.append(
                f"- **Paired concordance:** {item['changed_pairs']}/{item['pairs']} maps changed "
                f"({100.0 * item['active_share']:.1f}% active, {eff}) · "
                f"wins +{item['wins_gained']} / -{item['wins_lost']} "
                f"({item['wins_tied']} tied, two-sided sign-test p={item['win_sign_p']:.4f})"
            )
            lines.append("")
        bc = item.get("block_confirmation")
        if bc:
            lines.append(
                f"Per-block confirmation (`{bc['status']}`, "
                f"sign_consistent={bc['sign_consistent']}, "
                f"changed_pairs={item.get('changed_pairs', '?')}/{item['pairs']}):"
            )
            lines.append("")
            b_headers = [
                "Block",
                "Seeds",
                "Changed",
                "Wins +/−",
                "Comp z",
                "arm−base z",
                *(METRICS[k].label for k in primary),
                "Signal",
            ]
            lines.append("| " + " | ".join(b_headers) + " |")
            lines.append("|---:|---|---:|---:|---:|---:|" + "---:|" * len(primary) + "---|")
            for b in bc["blocks"]:
                b_cells = [
                    str(b["block"]),
                    f"`{b['seed_first']}..{b['seed_last']}`",
                    f"{b['changed_pairs']}/{b['pairs']} ({100.0 * b['active_share']:.1f}%)",
                    f"+{b['wins_gained']}/-{b['wins_lost']}",
                    f"{b['composite_z']:+.2f}",
                    f"{b['arm_vs_base_composite_z']:+.2f}",
                    *(
                        _fmt_short_delta(
                            {"metric": k, **b["primary_metrics"][k]}
                        )
                        for k in primary
                    ),
                    b["deity_signal"],
                ]
                lines.append("| " + " | ".join(b_cells) + " |")
            lines.append("")
        lines.append("| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |")
        lines.append("|---|---:|---:|---:|---:|")
        for key in detail_metrics:
            d = item["metrics"][key]
            spec = METRICS[key]
            prec = spec.precision
            lines.append(
                f"| {spec.label} | {d['mean_on']:.{prec}f}{spec.unit} | "
                f"{d['mean_off']:.{prec}f}{spec.unit} | {_fmt_delta(d)} | "
                f"{100.0 * d['p_beneficial']:.1f}% |"
            )
            if key == "t100_production" and item.get("t100_production_calibrated"):
                cal = item["t100_production_calibrated"]
                c_sign = "+" if cal["delta"] >= 0 else ""
                c_lo, c_hi = cal["ci95"]
                lines.append(
                    f"| t100 Prod Δ (live-cal `{cal['sim_to_live_scale']:.2f}x`) | "
                    f"{cal['mean_on']:.1f} | {cal['mean_off']:.1f} | "
                    f"{c_sign}{cal['delta']:.1f} [{c_lo:+.1f}, {c_hi:+.1f}] (z={cal['z']:+.2f}) | "
                    f"{100.0 * cal['p_beneficial']:.1f}% |"
                )
        lines.append("")
    return "\n".join(lines).rstrip() + "\n"


def _run_multi_block_paired(
    *,
    binary: Path,
    p_args: Sequence[str],
    work_dir: Path,
    baseline: Sequence[str],
    candidates: Sequence[str],
    families: dict[str, tuple[str, ...]],
    args: argparse.Namespace,
    confirm_blocks: int,
    block_stride: int,
    planned_cmds: list[list[str]],
) -> list[dict[str, Any]]:
    """Run K disjoint confirmation blocks for `--mode paired`, each with its own baseline."""
    base_genome_file = _write_tag_file(work_dir / "genome_baseline.txt", baseline)
    arm_specs: list[tuple[str, str, Path, bool, list[str]]] = []
    for tag in candidates:
        toggled, baseline_was_on, replaced = toggle_gene_in_genome(baseline, tag, families)
        slug = _safe_slug(tag)
        gfile = _write_tag_file(work_dir / f"genome_{slug}.txt", toggled)
        arm_specs.append((tag, slug, gfile, baseline_was_on, replaced))

    confirm_runs: list[dict[str, Any]] = []
    for blk_idx in range(confirm_blocks):
        blk_seed = args.start_seed + blk_idx * block_stride
        base_jsonl = work_dir / f"block_{blk_idx:02d}_baseline.jsonl"
        base_cmd_args = [
            *p_args,
            "--deployment-genome",
            "--live-genome", str(base_genome_file),
            "--games", str(args.games),
            "--start-seed", str(blk_seed),
            "--jobs", str(args.jobs),
            "--out", str(base_jsonl),
            "--quiet",
        ]
        if not (args.resume and _jsonl_has_seeds(base_jsonl, blk_seed, args.games)):
            planned_cmds.append(
                _run_gene_screen_cmd(
                    binary, base_cmd_args, args.nice, args.dry_run,
                    label=(
                        f"block {blk_idx + 1}/{confirm_blocks} baseline "
                        f"(0/{len(candidates)}, {args.games} games, "
                        f"seeds {blk_seed}..{blk_seed + args.games - 1})"
                    ),
                )
            )
        blk_arms: list[dict[str, Any]] = []
        for arm_i, (tag, slug, gfile, baseline_was_on, replaced) in enumerate(arm_specs, start=1):
            arm_jsonl = work_dir / f"block_{blk_idx:02d}_arm_{slug}.jsonl"
            arm_cmd_args = [
                *p_args,
                "--deployment-genome",
                "--live-genome", str(gfile),
                "--games", str(args.games),
                "--start-seed", str(blk_seed),
                "--jobs", str(args.jobs),
                "--out", str(arm_jsonl),
                "--quiet",
            ]
            if not (args.resume and _jsonl_has_seeds(arm_jsonl, blk_seed, args.games)):
                planned_cmds.append(
                    _run_gene_screen_cmd(
                        binary, arm_cmd_args, args.nice, args.dry_run,
                        label=(
                            f"block {blk_idx + 1}/{confirm_blocks} "
                            f"arm {arm_i}/{len(candidates)} `{tag}` ({args.games} games, "
                            f"seeds {blk_seed}..{blk_seed + args.games - 1})"
                        ),
                    )
                )
            blk_arms.append(
                {
                    "tag": tag,
                    "jsonl": str(arm_jsonl),
                    "baseline_was_on": baseline_was_on,
                    "replaced_siblings": replaced,
                }
            )
        confirm_runs.append(
            {
                "block": blk_idx,
                "start_seed": blk_seed,
                "games": args.games,
                "baseline_jsonl": str(base_jsonl),
                "arms": blk_arms,
            }
        )
    return confirm_runs


def _run_multi_block_bundle(
    *,
    binary: Path,
    p_args: Sequence[str],
    work_dir: Path,
    baseline: Sequence[str],
    treated: Sequence[str],
    label: str,
    with_tags: Sequence[str],
    without_tags: Sequence[str],
    replaced: Sequence[str],
    args: argparse.Namespace,
    confirm_blocks: int,
    block_stride: int,
    planned_cmds: list[list[str]],
) -> list[dict[str, Any]]:
    """Run K disjoint confirmation blocks for `--mode bundle`, each with its own baseline."""
    base_gfile = _write_tag_file(work_dir / "genome_baseline.txt", baseline)
    trt_gfile = _write_tag_file(work_dir / "genome_treated.txt", treated)
    confirm_runs: list[dict[str, Any]] = []
    for blk_idx in range(confirm_blocks):
        blk_seed = args.start_seed + blk_idx * block_stride
        base_jsonl = work_dir / f"block_{blk_idx:02d}_baseline.jsonl"
        trt_jsonl = work_dir / f"block_{blk_idx:02d}_arm_treated.jsonl"
        for arm_lbl, gfile, out_jsonl in (
            ("baseline", base_gfile, base_jsonl),
            (f"bundle `{label}`", trt_gfile, trt_jsonl),
        ):
            cmd_args = [
                *p_args,
                "--deployment-genome",
                "--live-genome", str(gfile),
                "--games", str(args.games),
                "--start-seed", str(blk_seed),
                "--jobs", str(args.jobs),
                "--out", str(out_jsonl),
                "--quiet",
            ]
            if not (args.resume and _jsonl_has_seeds(out_jsonl, blk_seed, args.games)):
                planned_cmds.append(
                    _run_gene_screen_cmd(
                        binary, cmd_args, args.nice, args.dry_run,
                        label=(
                            f"block {blk_idx + 1}/{confirm_blocks} {arm_lbl} "
                            f"({args.games} games, seeds {blk_seed}..{blk_seed + args.games - 1})"
                        ),
                    )
                )
        confirm_runs.append(
            {
                "block": blk_idx,
                "start_seed": blk_seed,
                "games": args.games,
                "baseline_jsonl": str(base_jsonl),
                "arms": [
                    {
                        "tag": label,
                        "jsonl": str(trt_jsonl),
                        "baseline_was_on": False,
                        "replaced_siblings": list(replaced),
                        "with_tags": list(with_tags),
                        "without_tags": list(without_tags),
                    }
                ],
            }
        )
    return confirm_runs


def _analyze_confirm_runs(
    *,
    profile: Profile,
    confirm_runs: Sequence[dict[str, Any]],
    prince_map: dict[str, PrinceRankingEntry],
    bootstrap_samples: int,
    bootstrap_seed: int,
) -> tuple[
    dict[str, Any] | None,
    dict[str, Any],
    list[dict[str, Any]],
    list[int],
    list[dict[str, Any]],
    dict[str, Any],
]:
    """Analyze multi-block independent confirmation runs and diagnose butterfly bias."""
    build_info: dict[str, Any] | None = None
    all_base_recs: list[GameRecord] = []
    block_base_pairs: list[tuple[int, Sequence[GameRecord]]] = []
    block_baselines: list[dict[str, Any]] = []
    block_seeds: list[int] = []
    arms_by_tag: dict[str, list[dict[str, Any]]] = {}
    arm_meta: dict[str, tuple[bool, Sequence[str]]] = {}
    arm_order: list[str] = []

    for blk_pos, blk in enumerate(confirm_runs):
        blk_idx = int(blk.get("block", blk_pos))
        base_header, base_records = extract_game_records(Path(blk["baseline_jsonl"]))
        if build_info is None:
            build_info = base_header.get("build")
        start_seed = int(
            blk.get("start_seed", min((r.seed for r in base_records), default=0))
        )
        block_seeds.append(start_seed)
        all_base_recs.extend(base_records)
        block_base_pairs.append((blk_idx, base_records))
        block_baselines.append(
            {
                "block": blk_idx,
                "start_seed": start_seed,
                "games": len({r.seed for r in base_records}),
                "summary": summarize_records(base_records, profile),
            }
        )
        for arm in blk["arms"]:
            tag = arm["tag"]
            _, arm_records = extract_game_records(Path(arm["jsonl"]))
            if tag not in arms_by_tag:
                arms_by_tag[tag] = []
                arm_order.append(tag)
                arm_meta[tag] = (
                    bool(arm.get("baseline_was_on", False)),
                    arm.get("replaced_siblings") or (),
                )
            arms_by_tag[tag].append(
                {
                    "block": blk_idx,
                    "start_seed": start_seed,
                    "baseline_records": base_records,
                    "arm_records": arm_records,
                }
            )

    baseline_summary = summarize_records(all_base_recs, profile)
    results: list[dict[str, Any]] = []
    for idx, tag in enumerate(arm_order):
        was_on, replaced = arm_meta[tag]
        results.append(
            evaluate_multi_block_arm(
                profile=profile,
                tag=tag,
                block_runs=arms_by_tag[tag],
                baseline_was_on=was_on,
                replaced_siblings=replaced,
                prince=prince_map.get(tag),
                bootstrap_samples=bootstrap_samples,
                bootstrap_seed=bootstrap_seed + idx * 100003,
            )
        )
    butterfly_bias = diagnose_butterfly_bias(
        profile, results, block_baseline_records=block_base_pairs
    )
    return (
        build_info,
        baseline_summary,
        block_baselines,
        block_seeds,
        results,
        butterfly_bias,
    )


def short_field_warning(profile: Profile, turns: int | None) -> str | None:
    """What to say of whole games on the 120-turn RHAI field: its rivals keep
    their Science past the turns they were fitted for and win by it some 40
    turns early, so a seat rarely wins there whatever it plays."""
    if profile.name != "rhai-5-live" or (turns or profile.default_turns) <= 130:
        return None
    return ("rhai-5-live is fitted to turn 120: in longer games its rivals win by Science near turn 130, "
            "where live ones do near 166. Play whole games on --profile rhai-5-live-whole.")


def run_screen(args: argparse.Namespace) -> dict[str, Any]:
    """Execute a Deity / rhai-5-live gene screen and produce a full report."""
    profile = PROFILES[args.profile]
    if warning := short_field_warning(profile, args.turns):
        print(f"warning: {warning}", file=sys.stderr)
    confirm_blocks = int(getattr(args, "confirm_blocks", DEFAULT_CONFIRM_BLOCKS))
    block_stride = int(getattr(args, "block_stride", DEFAULT_BLOCK_STRIDE))
    if confirm_blocks < 1:
        raise SystemExit("--confirm-blocks must be >= 1")
    if confirm_blocks > 1 and args.mode not in ("paired", "bundle"):
        raise SystemExit("--confirm-blocks > 1 is only supported in --mode paired and --mode bundle")
    if confirm_blocks > 1 and block_stride < args.games:
        raise SystemExit(
            f"--block-stride ({block_stride}) must be >= --games ({args.games}) "
            "so confirmation blocks use disjoint map seeds"
        )

    hosted = bool(getattr(args, "hosted", False))
    if hosted and args.binary:
        raise SystemExit("--hosted builds gene_screen from this checkout's commit: leave out --binary")
    if hosted and not args.work_dir:
        raise SystemExit("--hosted needs a --work-dir: the rows come back there, also after a cut")
    if hosted:
        binary = Path("gene_screen")
    else:
        binary = discover_gene_screen_binary(Path(args.binary) if args.binary else None)
    asked_for_a_plan = args.dry_run
    if hosted:
        # Every run is planned below, and all of them are played as one batch.
        args = argparse.Namespace(**{**vars(args), "dry_run": True})
    baseline, baseline_name = baseline_genome(args.baseline_genome)
    print(f"[deity_gene_screen] baseline: {baseline_name}", file=sys.stderr, flush=True)
    all_tags = load_screenable_tags()
    families = build_families(all_tags)
    prince_map = parse_prince_ranking(Path(args.ranking))
    p_args = profile_cli_args(
        profile,
        turns=args.turns,
        difficulty=args.difficulty,
        target_mix=args.target_mix,
        extra_args=args.extra_arg or (),
    )

    temp_ctx: tempfile.TemporaryDirectory[str] | None = None
    if args.work_dir:
        work_dir = Path(args.work_dir)
        work_dir.mkdir(parents=True, exist_ok=True)
    else:
        temp_ctx = tempfile.TemporaryDirectory(prefix="deity_gene_screen_")
        work_dir = Path(temp_ctx.name)

    try:
        planned_cmds: list[list[str]] = []
        manifest: dict[str, Any] = {
            "kind": "deity_gene_screen_manifest",
            "profile": profile.name,
            "baseline_genome": baseline_name,
            "mode": args.mode,
            "games": args.games,
            "start_seed": args.start_seed,
            "confirm_blocks": confirm_blocks,
            "block_stride": block_stride,
            "jobs": args.jobs,
            "binary": "built on GitHub's runners" if hosted else str(binary),
            "profile_args": p_args,
        }

        if args.mode == "paired" and confirm_blocks > 1:
            candidates = parse_tag_list(args.genes)
            if not candidates:
                raise SystemExit("--mode paired requires --genes TAG[,TAG,...]")
            unknown = [t for t in candidates if t not in set(all_tags)]
            if unknown:
                raise SystemExit(f"unknown screenable gene tag(s): {', '.join(unknown)}")
            manifest["confirm_runs"] = _run_multi_block_paired(
                binary=binary,
                p_args=p_args,
                work_dir=work_dir,
                baseline=baseline,
                candidates=candidates,
                families=families,
                args=args,
                confirm_blocks=confirm_blocks,
                block_stride=block_stride,
                planned_cmds=planned_cmds,
            )

        elif args.mode == "bundle" and confirm_blocks > 1:
            with_tags = parse_tag_list(args.with_genes)
            without_tags = parse_tag_list(args.without_genes)
            if not with_tags and not without_tags:
                raise SystemExit("--mode bundle requires --with and/or --without")
            known = set(all_tags)
            unknown = [t for t in (*with_tags, *without_tags) if t not in known]
            if unknown:
                raise SystemExit(f"unknown screenable gene tag(s): {', '.join(unknown)}")
            treated, replaced = apply_genome_bundle(baseline, with_tags, without_tags, families)
            label = args.label or "+".join(
                [*(f"+{t}" for t in with_tags), *(f"-{t}" for t in without_tags)]
            )
            manifest["confirm_runs"] = _run_multi_block_bundle(
                binary=binary,
                p_args=p_args,
                work_dir=work_dir,
                baseline=baseline,
                treated=treated,
                label=label,
                with_tags=with_tags,
                without_tags=without_tags,
                replaced=replaced,
                args=args,
                confirm_blocks=confirm_blocks,
                block_stride=block_stride,
                planned_cmds=planned_cmds,
            )

        elif args.mode == "paired":
            candidates = parse_tag_list(args.genes)
            if not candidates:
                raise SystemExit("--mode paired requires --genes TAG[,TAG,...]")
            unknown = [t for t in candidates if t not in set(all_tags)]
            if unknown:
                raise SystemExit(f"unknown screenable gene tag(s): {', '.join(unknown)}")

            base_genome_file = _write_tag_file(work_dir / "genome_baseline.txt", baseline)
            base_jsonl = work_dir / "arm_baseline.jsonl"
            base_cmd_args = [
                *p_args,
                "--deployment-genome",
                "--live-genome", str(base_genome_file),
                "--games", str(args.games),
                "--start-seed", str(args.start_seed),
                "--jobs", str(args.jobs),
                "--out", str(base_jsonl),
                "--quiet",
            ]
            if not (args.resume and _jsonl_has_seeds(base_jsonl, args.start_seed, args.games)):
                planned_cmds.append(
                    _run_gene_screen_cmd(
                        binary, base_cmd_args, args.nice, args.dry_run,
                        label=f"baseline (0/{len(candidates)}, {args.games} games)",
                    )
                )

            arm_entries: list[dict[str, Any]] = []
            for arm_i, tag in enumerate(candidates, start=1):
                toggled, baseline_was_on, replaced = toggle_gene_in_genome(baseline, tag, families)
                slug = _safe_slug(tag)
                gfile = _write_tag_file(work_dir / f"genome_{slug}.txt", toggled)
                arm_jsonl = work_dir / f"arm_{slug}.jsonl"
                arm_cmd_args = [
                    *p_args,
                    "--deployment-genome",
                    "--live-genome", str(gfile),
                    "--games", str(args.games),
                    "--start-seed", str(args.start_seed),
                    "--jobs", str(args.jobs),
                    "--out", str(arm_jsonl),
                    "--quiet",
                ]
                if not (args.resume and _jsonl_has_seeds(arm_jsonl, args.start_seed, args.games)):
                    planned_cmds.append(
                        _run_gene_screen_cmd(
                            binary, arm_cmd_args, args.nice, args.dry_run,
                            label=f"arm {arm_i}/{len(candidates)} `{tag}` ({args.games} games)",
                        )
                    )
                arm_entries.append(
                    {
                        "tag": tag,
                        "jsonl": str(arm_jsonl),
                        "baseline_was_on": baseline_was_on,
                        "replaced_siblings": replaced,
                    }
                )
            manifest["baseline_jsonl"] = str(base_jsonl)
            manifest["arms"] = arm_entries

        elif args.mode == "bundle":
            with_tags = parse_tag_list(args.with_genes)
            without_tags = parse_tag_list(args.without_genes)
            if not with_tags and not without_tags:
                raise SystemExit("--mode bundle requires --with and/or --without")
            known = set(all_tags)
            unknown = [t for t in (*with_tags, *without_tags) if t not in known]
            if unknown:
                raise SystemExit(f"unknown screenable gene tag(s): {', '.join(unknown)}")
            treated, replaced = apply_genome_bundle(baseline, with_tags, without_tags, families)
            label = args.label or "+".join(
                [*(f"+{t}" for t in with_tags), *(f"-{t}" for t in without_tags)]
            )
            base_gfile = _write_tag_file(work_dir / "genome_baseline.txt", baseline)
            trt_gfile = _write_tag_file(work_dir / "genome_treated.txt", treated)
            base_jsonl = work_dir / "arm_baseline.jsonl"
            trt_jsonl = work_dir / "arm_treated.jsonl"
            for gfile, out_jsonl in ((base_gfile, base_jsonl), (trt_gfile, trt_jsonl)):
                cmd_args = [
                    *p_args,
                    "--deployment-genome",
                    "--live-genome", str(gfile),
                    "--games", str(args.games),
                    "--start-seed", str(args.start_seed),
                    "--jobs", str(args.jobs),
                    "--out", str(out_jsonl),
                    "--quiet",
                ]
                if not (args.resume and _jsonl_has_seeds(out_jsonl, args.start_seed, args.games)):
                    planned_cmds.append(_run_gene_screen_cmd(binary, cmd_args, args.nice, args.dry_run))
            manifest["baseline_jsonl"] = str(base_jsonl)
            manifest["arms"] = [
                {
                    "tag": label,
                    "jsonl": str(trt_jsonl),
                    "baseline_was_on": False,
                    "replaced_siblings": replaced,
                    "with_tags": with_tags,
                    "without_tags": without_tags,
                }
            ]

        elif args.mode == "paired-random":
            candidates = parse_tag_list(args.genes)
            if not candidates:
                raise SystemExit("--mode paired-random requires --genes TAG[,TAG,...]")
            unknown = [t for t in candidates if t not in set(all_tags)]
            if unknown:
                raise SystemExit(f"unknown screenable gene tag(s): {', '.join(unknown)}")
            blocks = max(1, min(args.blocks, args.games))
            # Respect family mutual exclusion per block factor: group by family.
            grouped_candidates = group_candidate_families(candidates)
            design_matrix, design_name = foldover_design_matrix(
                blocks, len(grouped_candidates), args.start_seed
            )
            rng = random.Random(args.start_seed ^ 0x1234_5678)
            base_size = args.games // blocks
            rem = args.games % blocks
            cursor = args.start_seed
            base_set = set(baseline)
            replaced_map: dict[str, list[str]] = {
                tag: sorted(s for s in families.get(tag, ()) if s != tag and s in base_set)
                for tag in candidates
                if tag not in base_set
            }
            block_entries: list[dict[str, Any]] = []
            for b in range(blocks):
                n_games = base_size + (1 if b < rem else 0)
                with_a: list[str] = []
                without_a: list[str] = []
                with_b: list[str] = []
                without_b: list[str] = []
                for f_idx, group in enumerate(grouped_candidates):
                    sign = design_matrix[b][f_idx]
                    if len(group) == 1:
                        tag = group[0]
                        if sign > 0:
                            with_a.append(tag)
                            without_b.append(tag)
                        else:
                            without_a.append(tag)
                            with_b.append(tag)
                    else:
                        pick_a = group[0] if sign > 0 else group[1]
                        others = [t for t in group if t != pick_a]
                        pick_b = others[0] if len(others) == 1 else rng.choice(others)
                        with_a.append(pick_a)
                        without_a.extend(t for t in group if t != pick_a)
                        with_b.append(pick_b)
                        without_b.extend(t for t in group if t != pick_b)

                genome_a, _ = apply_genome_bundle(baseline, with_a, without_a, families)
                genome_b, _ = apply_genome_bundle(baseline, with_b, without_b, families)
                gfile_a = _write_tag_file(work_dir / f"block_{b:02d}_a.txt", genome_a)
                gfile_b = _write_tag_file(work_dir / f"block_{b:02d}_b.txt", genome_b)
                jsonl_a = work_dir / f"block_{b:02d}_a.jsonl"
                jsonl_b = work_dir / f"block_{b:02d}_b.jsonl"
                for arm_label, gfile, out_jsonl in (("A", gfile_a, jsonl_a), ("B", gfile_b, jsonl_b)):
                    cmd_args = [
                        *p_args,
                        "--deployment-genome",
                        "--live-genome", str(gfile),
                        "--games", str(n_games),
                        "--start-seed", str(cursor),
                        "--jobs", str(args.jobs),
                        "--out", str(out_jsonl),
                        "--quiet",
                    ]
                    if not (args.resume and _jsonl_has_seeds(out_jsonl, cursor, n_games)):
                        planned_cmds.append(
                            _run_gene_screen_cmd(
                                binary, cmd_args, args.nice, args.dry_run,
                                label=f"block {b + 1}/{blocks} arm {arm_label} ({n_games} games, seeds {cursor}..{cursor + n_games - 1})",
                            )
                        )
                block_entries.append(
                    {
                        "block": b,
                        "start_seed": cursor,
                        "games": n_games,
                        "genome_a": sorted(set(genome_a) & set(candidates)),
                        "genome_b": sorted(set(genome_b) & set(candidates)),
                        "jsonl_a": str(jsonl_a),
                        "jsonl_b": str(jsonl_b),
                    }
                )
                cursor += n_games
            manifest["genes"] = candidates
            manifest["design"] = design_name
            manifest["baseline_tags"] = sorted(base_set & set(candidates))
            manifest["replaced_siblings_map"] = replaced_map
            manifest["blocks"] = block_entries

        elif args.mode == "random":
            requested = parse_tag_list(args.genes)
            expanded = expand_random_screen_genes(requested, baseline, families) if requested else []
            base_gfile = _write_tag_file(work_dir / "genome_baseline.txt", baseline)
            out_jsonl = work_dir / "screen_random.jsonl"
            cmd_args = [
                *p_args,
                "--live-genome", str(base_gfile),
                "--p-on", str(args.p_on),
                "--p-default-on", str(args.p_default_on),
                "--games", str(args.games),
                "--start-seed", str(args.start_seed),
                "--jobs", str(args.jobs),
                "--out", str(out_jsonl),
                "--quiet",
            ]
            if expanded:
                cmd_args.extend(["--genes", ",".join(expanded)])
            if not (args.resume and _jsonl_has_seeds(out_jsonl, args.start_seed, args.games)):
                planned_cmds.append(_run_gene_screen_cmd(binary, cmd_args, args.nice, args.dry_run))
            manifest["random_jsonl"] = str(out_jsonl)
            manifest["genes"] = requested or expanded

        else:
            raise SystemExit(f"unsupported mode: {args.mode}")

        manifest_path = work_dir / "manifest.json"
        manifest_path.write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")

        if hosted and not asked_for_a_plan:
            try:
                hosted_games.play_all([cmd[1:] for cmd in planned_cmds])
            except hosted_games.Refused as why:
                raise SystemExit(f"--hosted: {why}") from why
        elif args.dry_run:
            return {
                "kind": "deity_gene_screen_dry_run",
                "profile": profile.name,
                "mode": args.mode,
                "commands": planned_cmds,
                "manifest": manifest,
            }

        return analyze_manifest(
            manifest,
            prince_map=prince_map,
            bootstrap_samples=args.bootstrap,
            bootstrap_seed=args.bootstrap_seed,
        )
    finally:
        if temp_ctx is not None:
            temp_ctx.cleanup()


def analyze_manifest(
    manifest: dict[str, Any],
    prince_map: dict[str, PrinceRankingEntry],
    bootstrap_samples: int = DEFAULT_BOOTSTRAP_SAMPLES,
    bootstrap_seed: int = 20261222,
) -> dict[str, Any]:
    """Analyze all runs recorded in a manifest dictionary."""
    profile = PROFILES[manifest["profile"]]
    mode = manifest["mode"]
    build_info: dict[str, Any] | None = None
    baseline_summary: dict[str, Any] | None = None
    block_baselines: list[dict[str, Any]] = []
    butterfly_bias: dict[str, Any] | None = None
    foldover_spillover: dict[str, Any] | None = None
    block_seeds: list[int] = []
    results: list[dict[str, Any]] = []

    if mode in ("paired", "bundle") and manifest.get("confirm_runs"):
        (
            build_info,
            baseline_summary,
            block_baselines,
            block_seeds,
            results,
            butterfly_bias,
        ) = _analyze_confirm_runs(
            profile=profile,
            confirm_runs=manifest["confirm_runs"],
            prince_map=prince_map,
            bootstrap_samples=bootstrap_samples,
            bootstrap_seed=bootstrap_seed,
        )
    elif mode in ("paired", "bundle"):
        base_header, base_records = extract_game_records(Path(manifest["baseline_jsonl"]))
        build_info = base_header.get("build")
        baseline_summary = summarize_records(base_records, profile)
        for idx, arm in enumerate(manifest["arms"]):
            _, arm_records = extract_game_records(Path(arm["jsonl"]))
            results.append(
                evaluate_paired_arm(
                    profile=profile,
                    tag=arm["tag"],
                    baseline_records=base_records,
                    arm_records=arm_records,
                    baseline_was_on=bool(arm.get("baseline_was_on", False)),
                    replaced_siblings=arm.get("replaced_siblings") or (),
                    prince=prince_map.get(arm["tag"]),
                    bootstrap_samples=bootstrap_samples,
                    bootstrap_seed=bootstrap_seed + idx * 100003,
                )
            )
        butterfly_bias = diagnose_butterfly_bias(profile, results)
    elif mode == "paired-random":
        block_pairs = []
        all_recs: list[GameRecord] = []
        for blk in manifest["blocks"]:
            hdr_a, recs_a = extract_game_records(Path(blk["jsonl_a"]))
            _, recs_b = extract_game_records(Path(blk["jsonl_b"]))
            if build_info is None:
                build_info = hdr_a.get("build")
            all_recs.extend(recs_a)
            all_recs.extend(recs_b)
            block_pairs.append((set(blk["genome_a"]), recs_a, set(blk["genome_b"]), recs_b))
        baseline_summary = summarize_records(all_recs, profile)
        results = evaluate_paired_random_blocks(
            profile=profile,
            tags=manifest["genes"],
            block_pairs=block_pairs,
            prince_map=prince_map,
            baseline_set=set(manifest.get("baseline_tags") or ()),
            replaced_siblings_map=manifest.get("replaced_siblings_map") or {},
            bootstrap_samples=bootstrap_samples,
            bootstrap_seed=bootstrap_seed,
        )
        foldover_spillover = diagnose_foldover_spillover(manifest["genes"], block_pairs)
    elif mode == "random":
        hdr, recs = extract_game_records(Path(manifest["random_jsonl"]))
        build_info = hdr.get("build")
        baseline_summary = summarize_records(recs, profile)
        results = evaluate_random_screen(
            profile=profile,
            header=hdr,
            records=recs,
            prince_map=prince_map,
            selected_tags=manifest.get("genes") or None,
            bootstrap_samples=bootstrap_samples,
            bootstrap_seed=bootstrap_seed,
        )
    else:
        raise ValueError(f"unsupported manifest mode: {mode}")

    summary = rank_and_correlate(results)
    prod_cal = (baseline_summary or {}).get("production_calibration")
    attach_calibrated_production(summary["ranked_results"], prod_cal)
    confirm_blocks = (
        len(manifest["confirm_runs"])
        if manifest.get("confirm_runs")
        else int(manifest.get("confirm_blocks") or 1)
    )
    report: dict[str, Any] = {
        "kind": "deity_gene_screen_report",
        "profile": profile.name,
        "meta": {
            "generated_utc": dt.datetime.now(dt.timezone.utc).strftime("%Y-%m-%d %H:%M UTC"),
            "mode": mode,
            "design": manifest.get("design"),
            "games": manifest.get("games"),
            "start_seed": manifest.get("start_seed"),
            "confirm_blocks": confirm_blocks,
            "block_stride": manifest.get("block_stride"),
            "block_seeds": block_seeds or ([manifest["start_seed"]] if manifest.get("start_seed") is not None else []),
            "profile_args": manifest.get("profile_args"),
            "baseline_genome": manifest.get("baseline_genome"),
            "build": build_info,
        },
        "baseline_summary": baseline_summary,
        "summary": {
            "spearman_rho_prince_vs_deity": summary["spearman_rho_prince_vs_deity"],
            "inversion_count": summary["inversion_count"],
            "inversions": summary["inversions"],
        },
        "results": summary["ranked_results"],
    }
    if block_baselines:
        report["block_baselines"] = block_baselines
    if butterfly_bias is not None:
        report["butterfly_bias"] = butterfly_bias
    if foldover_spillover is not None:
        report["foldover_spillover"] = foldover_spillover
    if prod_cal is not None:
        report["production_calibration"] = prod_cal
    return report


def _cmd_profiles(_args: argparse.Namespace) -> int:
    for name, prof in PROFILES.items():
        print(f"{name}")
        print(f"  {prof.description}")
        print(f"  flags:   {' '.join(prof.gene_screen_args)}")
        print(f"  metrics: {', '.join(prof.primary_metrics)}")
        print(f"  note:    {prof.reference_note}")
    return 0


def _cmd_run(args: argparse.Namespace) -> int:
    report = run_screen(args)
    if args.dry_run:
        if args.json:
            Path(args.json).write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
        print(f"DRY RUN: profile={report['profile']} mode={report['mode']} ({len(report['commands'])} command(s))")
        for cmd in report["commands"]:
            print("  " + " ".join(cmd))
        return 0
    _emit_report(report, args.json, args.markdown)
    return 0


def _cmd_analyze(args: argparse.Namespace) -> int:
    prince_map = parse_prince_ranking(Path(args.ranking))
    if args.manifest:
        manifest = json.loads(Path(args.manifest).read_text(encoding="utf-8"))
        report = analyze_manifest(
            manifest,
            prince_map=prince_map,
            bootstrap_samples=args.bootstrap,
            bootstrap_seed=args.bootstrap_seed,
        )
    elif args.random:
        if not args.profile:
            raise SystemExit("--random requires --profile")
        all_recs: list[GameRecord] = []
        hdr: dict[str, Any] | None = None
        for p in args.random:
            h, r = extract_game_records(Path(p))
            if hdr is None:
                hdr = h
            all_recs.extend(r)
        assert hdr is not None
        profile = PROFILES[args.profile]
        results = evaluate_random_screen(
            profile=profile,
            header=hdr,
            records=all_recs,
            prince_map=prince_map,
            selected_tags=parse_tag_list(args.genes) or None,
            bootstrap_samples=args.bootstrap,
            bootstrap_seed=args.bootstrap_seed,
        )
        summary = rank_and_correlate(results)
        base_summary = summarize_records(all_recs, profile)
        prod_cal = base_summary.get("production_calibration")
        attach_calibrated_production(summary["ranked_results"], prod_cal)
        report = {
            "kind": "deity_gene_screen_report",
            "profile": profile.name,
            "meta": {
                "generated_utc": dt.datetime.now(dt.timezone.utc).strftime("%Y-%m-%d %H:%M UTC"),
                "mode": "random",
                "games": len(all_recs),
                "start_seed": hdr.get("start_seed"),
                "build": hdr.get("build"),
            },
            "baseline_summary": base_summary,
            "summary": {
                "spearman_rho_prince_vs_deity": summary["spearman_rho_prince_vs_deity"],
                "inversion_count": summary["inversion_count"],
                "inversions": summary["inversions"],
            },
            "results": summary["ranked_results"],
        }
        if prod_cal is not None:
            report["production_calibration"] = prod_cal
    elif args.baseline and args.arm:
        if not args.profile:
            raise SystemExit("--baseline/--arm requires --profile")
        baseline_tags = set(baseline_genome(args.baseline_genome)[0])
        arm_entries = []
        for spec in args.arm:
            if "=" not in spec:
                raise SystemExit(f"--arm expects TAG=PATH, got {spec!r}")
            tag, path_text = spec.split("=", 1)
            arm_entries.append(
                {
                    "tag": tag.strip(),
                    "jsonl": path_text.strip(),
                    "baseline_was_on": tag.strip() in baseline_tags,
                    "replaced_siblings": [],
                }
            )
        manifest = {
            "profile": args.profile,
            "mode": "paired",
            "baseline_jsonl": args.baseline,
            "arms": arm_entries,
        }
        report = analyze_manifest(
            manifest,
            prince_map=prince_map,
            bootstrap_samples=args.bootstrap,
            bootstrap_seed=args.bootstrap_seed,
        )
    else:
        raise SystemExit("provide --manifest FILE, --random FILE [...], or --baseline FILE --arm TAG=FILE")
    _emit_report(report, args.json, args.markdown)
    return 0


def _emit_report(report: dict[str, Any], json_out: str | None, md_out: str | None) -> None:
    md = render_markdown(report)
    if json_out:
        out_path = Path(json_out)
        out_path.parent.mkdir(parents=True, exist_ok=True)
        out_path.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    if md_out:
        out_path = Path(md_out)
        out_path.parent.mkdir(parents=True, exist_ok=True)
        out_path.write_text(md, encoding="utf-8")
    print(md, end="")


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description="Deity and rhai-5-live graded gene screen evaluator.",
    )
    sub = parser.add_subparsers(dest="command", required=True)

    p_prof = sub.add_parser("profiles", help="List named Deity-calibrated evaluation profiles.")
    p_prof.set_defaults(func=_cmd_profiles)

    p_run = sub.add_parser("run", help="Run gene_screen on a Deity profile and evaluate graded metrics.")
    p_run.add_argument("--profile", required=True, choices=sorted(PROFILES))
    p_run.add_argument(
        "--mode",
        default="paired",
        choices=("paired", "bundle", "paired-random", "random"),
        help="Screening design (default: paired).",
    )
    p_run.add_argument("--genes", help="Comma-separated gene tags (for paired / paired-random / random).")
    p_run.add_argument("--with", dest="with_genes", help="Comma-separated gene tags to turn ON (bundle mode).")
    p_run.add_argument("--without", dest="without_genes", help="Comma-separated gene tags to turn OFF (bundle mode).")
    p_run.add_argument("--label", help="Human label for a bundle arm.")
    p_run.add_argument("--games", type=int, default=48, help="Games (or paired maps) per arm per block (default: 48).")
    p_run.add_argument("--start-seed", type=int, default=DEFAULT_START_SEED, help="Starting map seed.")
    p_run.add_argument(
        "--confirm-blocks",
        type=int,
        default=DEFAULT_CONFIRM_BLOCKS,
        help="Independent disjoint seed blocks per arm in paired/bundle modes (default: 1).",
    )
    p_run.add_argument(
        "--block-stride",
        type=int,
        default=DEFAULT_BLOCK_STRIDE,
        help="Seed offset between consecutive --confirm-blocks (default: 100000).",
    )
    p_run.add_argument("--jobs", type=int, default=4, help="Parallel worker threads for gene_screen (default: 4).")
    p_run.add_argument("--nice", type=int, default=10, help="POSIX niceness offset (default: 10).")
    p_run.add_argument("--blocks", type=int, default=8, help="Foldover blocks for --mode paired-random (default: 8).")
    p_run.add_argument("--p-on", type=float, default=0.5, help="On-probability for default-off genes in random mode.")
    p_run.add_argument("--p-default-on", type=float, default=0.5, help="On-probability for default-on genes in random mode.")
    p_run.add_argument("--turns", type=int, help="Override profile turn limit.")
    p_run.add_argument("--difficulty", help="Override profile difficulty rung.")
    p_run.add_argument("--target-mix", help="Override profile target mix.")
    p_run.add_argument("--extra-arg", action="append", help="Extra pass-through arg for gene_screen.")
    p_run.add_argument("--binary", help="Explicit path to gene_screen binary.")
    p_run.add_argument("--baseline-genome", help="What the seat plays: live (default: the default genes and "
                       "deploy/live-force-on.txt), live-<lane> (its lane's list too), defaults, or a file of tags.")
    p_run.add_argument("--work-dir", help="Directory to store arm JSONL files and manifest.json.")
    p_run.add_argument(
        "--hosted",
        action="store_true",
        help="Play the games on GitHub's runners (tools/hosted_games.py), at this checkout's "
             "commit, which must be pushed. --jobs and --nice then say nothing.",
    )
    p_run.add_argument("--resume", action="store_true", help="Reuse completed arm JSONLs in --work-dir.")
    p_run.add_argument("--ranking", default=str(DEFAULT_RANKING), help="Path to GENE_HEURISTIC_RANKING.md.")
    p_run.add_argument("--bootstrap", type=int, default=DEFAULT_BOOTSTRAP_SAMPLES, help="Bootstrap resamples (default: 2000).")
    p_run.add_argument("--bootstrap-seed", type=int, default=20261222, help="Deterministic bootstrap RNG seed.")
    p_run.add_argument("--json", help="Write full JSON report to this path.")
    p_run.add_argument("--markdown", help="Write Markdown report to this path.")
    p_run.add_argument("--dry-run", action="store_true", help="Print planned gene_screen commands without executing.")
    p_run.set_defaults(func=_cmd_run)

    p_an = sub.add_parser("analyze", help="Analyze existing gene_screen JSONL outputs or a run manifest.")
    p_an.add_argument("--manifest", help="Path to manifest.json produced by `run`.")
    p_an.add_argument("--profile", choices=sorted(PROFILES), help="Profile name (required without --manifest).")
    p_an.add_argument("--baseline", help="Baseline arm JSONL (for ad-hoc paired analysis).")
    p_an.add_argument("--arm", action="append", help="Candidate arm as TAG=PATH (repeatable).")
    p_an.add_argument("--baseline-genome", help="What the --baseline games played, as in `run`, to orient ON "
                      "minus OFF (default: live; say defaults for games from before 2026-12-25).")
    p_an.add_argument("--random", nargs="+", help="Randomized multi-gene screen JSONL file(s).")
    p_an.add_argument("--genes", help="Optional subset of tags to analyze in --random mode.")
    p_an.add_argument("--ranking", default=str(DEFAULT_RANKING), help="Path to GENE_HEURISTIC_RANKING.md.")
    p_an.add_argument("--bootstrap", type=int, default=DEFAULT_BOOTSTRAP_SAMPLES)
    p_an.add_argument("--bootstrap-seed", type=int, default=20261222)
    p_an.add_argument("--json", help="Write full JSON report to this path.")
    p_an.add_argument("--markdown", help="Write Markdown report to this path.")
    p_an.set_defaults(func=_cmd_analyze)

    return parser


def main(argv: Sequence[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    return int(args.func(args))


if __name__ == "__main__":
    raise SystemExit(main())
