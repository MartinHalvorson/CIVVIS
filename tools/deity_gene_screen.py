#!/usr/bin/env python3
"""Deity and rhai-5-live graded gene screen evaluator.

Prices candidate genes on calibrated Deity fields — instead of Prince
self-play — using graded per-game metrics (survival to t80/t100, cities lost,
score ratio, turn margin to rival victory or win finish, foreign cities
captured, t100 production, combat K/D, and win rate) with paired bootstrap
95% confidence intervals and z-scores, cross-referenced against
`GENE_HEURISTIC_RANKING.md` to expose Prince-vs-Deity rank inversions.

Profiles:
  rhai-5-live               Deity 6P Continents vs RHAI v5.222 live-combat rivals
  deity-no-diplo-religion   Deity 6P Continents (no Diplomatic/Religious) vs calibrated Firaxis rivals
  deity-duel-domination     Deity 2P Pangaea Duel (Domination/Score) vs handicapped RHAI v5 rival

Modes:
  paired         Shared baseline on N seeds + one toggled arm per gene on the exact same seeds
  bundle         Paired A/B comparison of `--with` / `--without` toggles against baseline
  paired-random  Paired-seed foldover randomized multi-gene screen over seed blocks
  random         Single-batch randomized multi-gene screen (`gene_screen --genes ...`)

Examples:
  python3 tools/deity_gene_screen.py profiles
  python3 tools/deity_gene_screen.py run --profile rhai-5-live --mode paired \\
      --genes battle-planner,culture-building-debt,settle-sooner --games 48 --jobs 4
  python3 tools/deity_gene_screen.py run --profile deity-no-diplo-religion --mode bundle \\
      --with settle-sooner --without raids-cut-tourism --games 40 --jobs 4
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
DEFAULT_LEDGER = ROOT / "docs" / "gene_ledger.json"
DEFAULT_RANKING = ROOT / "GENE_HEURISTIC_RANKING.md"
DEFAULT_BOOTSTRAP_SAMPLES = 2000
DEFAULT_START_SEED = 92_000_000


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
)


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
        gene_screen_args=(
            "--difficulty", "deity",
            "--rivals", "firaxis-faithful",
            "--handicap", "rivals",
            "--rival-chairs", "5",
            "--rival-host-tactics",
            "--rival-mod", "rhai-5-live",
            "--rival-war-pace", "525",
            "--turns", "120",
            "--trace",
        ),
        primary_metrics=(
            "alive_t80_pp",
            "alive_t100_pp",
            "cities_lost_100",
            "score_ratio",
            "win_pp",
        ),
        default_turns=120,
        reference_note=(
            "War and friendship rates refitted 2026-12-24 to 36 live games against RHAI v5.222 "
            "(docs/CHEAT_SCALE.md)."
        ),
        live_reference=RHAI_LIVE_MARKS,
    ),
    "deity-no-diplo-religion": Profile(
        name="deity-no-diplo-religion",
        description=(
            "Deity 6P Continents with Diplomatic & Religious victories off vs calibrated "
            "Firaxis rivals (wins, turn margin, score ratio, captures, t100 production)."
        ),
        gene_screen_args=(
            "--difficulty", "deity",
            "--rivals", "firaxis-faithful",
            "--handicap", "rivals",
            "--rival-chairs", "5",
            "--rival-rung", "-2",
            "--rival-pace",
            "--rival-live-yields",
            "--rival-space-floor", "57",
            "--rival-victory-pace", "700",
            "--rival-lanes", "science:85,culture:5,own-choice:10",
            "--rival-host-tactics",
            "--rival-war-pace", "100",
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


def _field_marks(row: dict[str, Any], recorded: set[str]) -> dict[str, float]:
    """What the field did to the measured seat, for `field_check`. A game with
    no war on us, or no rival met, leaves the list out of its row, so a list is
    missing only when no row of the file carries it (`recorded`)."""
    marks = {"alive_100": 1.0 if _alive_at_turn(row, 100) else 0.0}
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
        rival_rows = [r for r in rows if r.get("kind") == "rival"]
        for m in measured_rows:
            others = rival_rows if rival_rows else [r for r in measured_rows if r.get("seat") != m.get("seat")]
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
                    field=_field_marks(m, recorded),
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


def summarize_records(records: Sequence[GameRecord], profile: Profile | None = None) -> dict[str, Any]:
    """Aggregate summary stats for one arm (baseline or treated); with its
    `profile`, also how the field compares with live games."""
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
    return {
        "games": n,
        "wins": wins,
        "eliminations": elims,
        "means": means,
        "our_win_turn_median": _median_int(our_win_turns),
        "rival_win_turn_median": _median_int(rival_win_turns),
        "rival_science_turn_median": _median_int(rival_sci_turns),
        "our_wins_by_victory": dict(sorted(our_by_vic.items())),
        "rival_wins_by_victory": dict(sorted(rival_by_vic.items())),
        "field_check": field_check(profile, records) if profile else [],
    }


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
    base_by_seed = {r.seed: r for r in baseline_records}
    arm_by_seed = {r.seed: r for r in arm_records}
    common_seeds = sorted(set(base_by_seed) & set(arm_by_seed))
    if not common_seeds:
        raise ValueError(f"no overlapping seeds between baseline and arm {tag}")

    on_map = base_by_seed if baseline_was_on else arm_by_seed
    off_map = arm_by_seed if baseline_was_on else base_by_seed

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
    return {
        "tag": tag,
        "mode": "paired",
        "baseline_default_on": baseline_was_on,
        "replaced_siblings": list(replaced_siblings),
        "pairs": len(common_seeds),
        "seed_first": common_seeds[0],
        "seed_last": common_seeds[-1],
        "on_summary": summarize_records([on_map[s] for s in common_seeds]),
        "off_summary": summarize_records([off_map[s] for s in common_seeds]),
        "metrics": {k: v.to_dict() for k, v in deltas.items()},
        "prince": _prince_dict(prince),
        "verdict": verdict,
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
            map_a = {r.seed: r for r in recs_a}
            map_b = {r.seed: r for r in recs_b}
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
    """Locate a built `gene_screen` binary, preferring the newest release build."""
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
    for rel in ("target/release/gene_screen", "target/ci/gene_screen"):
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
            "`nice -n 10 cargo build --release --features developer-tools --bin gene_screen --jobs 4` "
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
    if meta.get("build"):
        b = meta["build"]
        lines.append(
            f"- **Binary:** commit `{b.get('commit', '?')[:12]}` · "
            f"genes sha `{b.get('genes_sha256', '?')[:12]}` · "
            f"binary sha `{b.get('binary_sha256', '?')[:12]}`"
        )
    if meta.get("games"):
        lines.append(
            f"- **Sample:** {meta['games']} paired maps per arm "
            f"(seeds `{meta.get('start_seed')}..{int(meta.get('start_seed', 0)) + int(meta['games']) - 1}`)"
            if meta["mode"] != "random"
            else f"- **Sample:** {meta['games']} games (start seed `{meta.get('start_seed')}`)"
        )
    if report.get("baseline_summary") and report["baseline_summary"].get("games"):
        bs = report["baseline_summary"]
        bm = bs["means"]
        summary_label = (
            "Cohort mean (all foldover arms)"
            if meta["mode"] == "paired-random"
            else ("Cohort mean (random screen)" if meta["mode"] == "random" else "Baseline (`deployment_genome`)")
        )
        lines.append(
            f"- **{summary_label}:** "
            f"win {bm['win_pp']:.1f}% ({bs['wins']}/{bs['games']}), "
            f"alive t80 {bm['alive_t80_pp']:.1f}%, alive t100 {bm['alive_t100_pp']:.1f}%, "
            f"cities lost t100 {bm['cities_lost_100']:.2f}, "
            f"score ratio {bm['score_ratio']:.3f}x, "
            f"turn margin {bm['turn_margin']:+.1f}t, "
            f"captures {bm['cities_taken']:.2f}, t100 prod {bm['t100_production']:.1f}"
        )
    checks = (report.get("baseline_summary") or {}).get("field_check") or []
    if checks:
        lines.append("- **Field v live games:** " + ", ".join(
            f"{c['label']} {c['field']:.2f} (live {c['live']:.2f}{', **off**' if c['off'] else ''})" for c in checks))
        if any(c["off"] for c in checks):
            lines.append("- ⚠ **This field no longer treats the seat as live rivals do.** Refit it before "
                         "arming or dropping a rule on these numbers (docs/CHEAT_SCALE.md).")
    if meta.get("design"):
        lines.append(f"- **Block design:** `{meta['design']}`")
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
    header_cols = [
        "Deity Rank",
        "Gene",
        "Prince Rank / Default / Diff",
        *(METRICS[k].label for k in primary),
        "Comp z",
        "Prince vs Deity",
    ]
    lines.append("| " + " | ".join(header_cols) + " |")
    lines.append("|---:|---|---|" + "---:|" * (len(primary) + 1) + "---|")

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
            *(_fmt_short_delta(item["metrics"][k]) for k in primary),
            f"{v['composite_z']:+.2f}",
            f"**{v['prince_vs_deity']}**" if v.get("inverted") else v["prince_vs_deity"],
        ]
        lines.append("| " + " | ".join(row_cells) + " |")

    lines.extend(["", "## Detailed Graded Deltas (ON minus OFF, 95% Bootstrap CI)", ""])
    detail_metrics = list(
        dict.fromkeys(
            list(primary)
            + ["win_pp", "alive_t80_pp", "alive_t100_pp", "cities_lost_100", "score_ratio", "turn_margin", "cities_taken", "t100_production", "kd_ratio"]
        )
    )
    for item in report["results"]:
        v = item["verdict"]
        note = ""
        if item.get("replaced_siblings"):
            note = f" — replaces default-on sibling(s): {', '.join(item['replaced_siblings'])}"
        lines.append(f"### `{item['tag']}` ({v['deity_signal']} · {v['prince_vs_deity']}){note}")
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
        lines.append("")
    return "\n".join(lines).rstrip() + "\n"


def run_screen(args: argparse.Namespace) -> dict[str, Any]:
    """Execute a Deity / rhai-5-live gene screen and produce a full report."""
    profile = PROFILES[args.profile]
    binary = discover_gene_screen_binary(Path(args.binary) if args.binary else None)
    baseline = load_baseline_genome(Path(args.baseline_genome) if args.baseline_genome else None)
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
            "mode": args.mode,
            "games": args.games,
            "start_seed": args.start_seed,
            "jobs": args.jobs,
            "binary": str(binary),
            "profile_args": p_args,
        }

        if args.mode == "paired":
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
            grouped_candidates: list[list[str]] = []
            seen_fams: set[tuple[str, ...]] = set()
            for tag in candidates:
                fam = families.get(tag)
                if fam is not None:
                    if fam in seen_fams:
                        continue
                    seen_fams.add(fam)
                    grouped_candidates.append([t for t in candidates if t in fam])
                else:
                    grouped_candidates.append([tag])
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

        if args.dry_run:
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
    results: list[dict[str, Any]] = []

    if mode in ("paired", "bundle"):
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
    return {
        "kind": "deity_gene_screen_report",
        "profile": profile.name,
        "meta": {
            "generated_utc": dt.datetime.now(dt.timezone.utc).strftime("%Y-%m-%d %H:%M UTC"),
            "mode": mode,
            "design": manifest.get("design"),
            "games": manifest.get("games"),
            "start_seed": manifest.get("start_seed"),
            "profile_args": manifest.get("profile_args"),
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
            "baseline_summary": summarize_records(all_recs, profile),
            "summary": {
                "spearman_rho_prince_vs_deity": summary["spearman_rho_prince_vs_deity"],
                "inversion_count": summary["inversion_count"],
                "inversions": summary["inversions"],
            },
            "results": summary["ranked_results"],
        }
    elif args.baseline and args.arm:
        if not args.profile:
            raise SystemExit("--baseline/--arm requires --profile")
        baseline_tags = set(load_baseline_genome(Path(args.baseline_genome) if args.baseline_genome else None))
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
    p_run.add_argument("--games", type=int, default=48, help="Games (or paired maps) per arm (default: 48).")
    p_run.add_argument("--start-seed", type=int, default=DEFAULT_START_SEED, help="Starting map seed.")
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
    p_run.add_argument("--baseline-genome", help="Baseline genome file (default: docs/gene_ledger.json).")
    p_run.add_argument("--work-dir", help="Directory to store arm JSONL files and manifest.json.")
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
    p_an.add_argument("--baseline-genome", help="Baseline genome file to orient ON minus OFF.")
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
