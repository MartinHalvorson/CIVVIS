#!/usr/bin/env python3
"""Audit the CIVVIS gene registry, ranking table, and deploy force lists.

Reads ``src/ai/advanced/genes.rs`` (registry rows, kinds, deployment defaults),
``src/ai/advanced/gene_ledger.rs`` (mutually exclusive families and directional
clears), ``GENE_HEURISTIC_RANKING.md``, ``deploy/live-force-on.txt``,
``deploy/hotseat-force-on.txt``, and ``deploy/lane-force-on/*.txt``.

Reports four classes of genome and force-list health findings:

1. Same-family version collisions — intra-file duplicates in the same family,
   cross-file conflicts (``live`` vs ``hotseat`` or ``lane-force-on/*.txt``),
   and force-list overrides that clobber or co-activate alongside a different
   default-ON sibling in ``DEPLOYMENT_GENOME``.
2. Strongly negative forced-on genes — default-OFF tags dragged along by
   ``deploy/live-force-on.txt`` despite strongly negative win diff or low
   ``P(>0)`` in ``GENE_HEURISTIC_RANKING.md``.
3. Drift inventory and unarmed opportunities — already-default-ON tags still
   pinned in ``deploy/live-force-on.txt`` / ``deploy/hotseat-force-on.txt``,
   default-ON genes absent from ``live-force-on.txt``, lane-specific tags also
   leaking globally in ``live-force-on.txt``, and high-confidence default-OFF
   genes not armed anywhere.
4. Unknown, retired, or unforceable tags lingering in any deploy force list.

It also marks the rules the operator asked for (``OPERATOR_REQUESTS``) and says
which of them nothing arms.

Usage::

    python3 tools/genome_audit.py
    python3 tools/genome_audit.py --check-collisions
    python3 tools/genome_audit.py --check-collisions --check-deployment-collisions
    python3 tools/genome_audit.py --json
"""

from __future__ import annotations

import argparse
from dataclasses import dataclass
import json
from pathlib import Path
import re
import sys
from typing import Any

HERE = Path(__file__).resolve().parent
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))

import _common  # noqa: E402
import genes  # noqa: E402
import lane_force  # noqa: E402

REPO = HERE.parent
GENES_RS = Path("src/ai/advanced/genes.rs")
GENE_LEDGER_RS = Path("src/ai/advanced/gene_ledger.rs")
LEDGER_JSON = Path("docs/gene_ledger.json")
RANKING_MD = Path("GENE_HEURISTIC_RANKING.md")
LIVE_FORCE = Path("deploy/live-force-on.txt")
HOTSEAT_FORCE = Path("deploy/hotseat-force-on.txt")
LANE_FORCE_DIR = Path("deploy/lane-force-on")

#: Rules the operator asked for in so many words that only a deploy list turns
#: on: the day, and what was asked. A screen reads many of them as costly, so a
#: prune by ranking takes them for deadweight: ``monument-first`` went that way
#: on 2026-12-13 (#7531) and again, with ``no-city-limit``, on 2026-12-24
#: (#9045), though its registry comment said to keep it. Taking one off is the
#: operator's decision. Ask first, then write the answer in ``OPERATOR_REQUESTS_OFF``.
OPERATOR_REQUESTS: dict[str, tuple[str, str]] = {
    "army-edge-raids-the-neighbour": ("2026-12-08", "be more aggressive: scout out and disrupt our neighbors"),
    "camp-tile-buyout": ("2026-08-25", "buy the tile a barbarian outpost stands on"),
    "good-land-lifts-the-city-target": ("2026-11-09", "raise our city target up to 12 cities, on good land only"),
    "monument-first": ("2026-12-12", "a Monument sooner, and as a new city's first build"),
    "no-city-limit": ("2026-11-11", "remove the civvis city limit; go wide"),
    "quest-production": ("2026-08-26", "play the city-state quests for the Envoy they pay"),
    "ranged-hp-reserve": ("2026-09-10", "damage with archers while not taking fatal hits"),
}
#: The ones that are off, and why: the operator's answer, or that it is awaited.
OPERATOR_REQUESTS_OFF: dict[str, str] = {
    "monument-first": "off since #9045; the operator agreed on 2026-12-24 that it stays off for now: "
    "our seat ends with slightly more cities without it",
    "no-city-limit": "off since #9045; the operator agreed on 2026-12-24 that it stays off for now: "
    "more cities, less Production, no more survival or wins",
}

_UNESCAPED_PIPE = re.compile(r"(?<!\\)\|")
_ME_BASES_RE = re.compile(
    r"const\s+MUTUALLY_EXCLUSIVE_TREATMENT_FAMILY_BASES\s*:[^=]+=\s*&\[(.*?)\];",
    re.DOTALL,
)
_CLEARED_FN_RE = re.compile(
    r"fn\s+cleared_treatments\b.*?match\s+tag\s*\{(.*?)\n    \}",
    re.DOTALL,
)
_CLEARED_ARM_RE = re.compile(r'"([a-z0-9-]+)"\s*=>\s*&\[(.*?)\]', re.DOTALL)
_QUOTED_TAG_RE = re.compile(r'"([a-z0-9-]+)"')


@dataclass(frozen=True)
class RankingRow:
    rank: int
    tag: str
    description: str
    best_version: int | None
    total_versions: int | None
    default_on: bool
    p_gt_0: float | None
    batches: tuple[str, str, str]
    diff_pp: float | None
    compute_cost: str
    time_cost: str


def _extract_const_slice(text: str, name: str) -> str | None:
    pattern = re.compile(rf"(?:pub(?:\([^)]*\))?\s+)?const\s+{re.escape(name)}\b")
    match = pattern.search(text)
    if match is None:
        return None
    open_at = text.find("= &[", match.end())
    if open_at < 0:
        return None
    index = open_at + 4
    depth = 1
    while depth and index < len(text):
        ch = text[index]
        if ch == "[":
            depth += 1
        elif ch == "]":
            depth -= 1
        index += 1
    return text[open_at + 4 : index - 1]


def parse_deployment_genome(genes_rs_text: str, ledger_json_text: str | None = None) -> set[str]:
    """Parse ``DEPLOYMENT_GENOME`` from ``genes.rs`` (falling back to ``gene_ledger.json``)."""
    body = _extract_const_slice(genes_rs_text, "DEPLOYMENT_GENOME")
    if body is not None:
        return set(_QUOTED_TAG_RE.findall(_common.strip_rust_comments(body)))
    if ledger_json_text is not None:
        ledger = json.loads(ledger_json_text)
        return set((ledger.get("rules") or {}).get("deployment_genome") or ())
    return set()


def parse_gene_ledger_rules(gene_ledger_rs_text: str | None) -> tuple[set[str], dict[str, tuple[str, ...]]]:
    """Parse mutually exclusive family bases and directional ``cleared_treatments``."""
    if not gene_ledger_rs_text:
        return set(), {}
    clean = _common.strip_rust_comments(gene_ledger_rs_text)
    me_match = _ME_BASES_RE.search(clean)
    me_bases = set(_QUOTED_TAG_RE.findall(me_match.group(1))) if me_match else set()

    cleared: dict[str, tuple[str, ...]] = {}
    cl_match = _CLEARED_FN_RE.search(clean)
    if cl_match:
        for arm in _CLEARED_ARM_RE.finditer(cl_match.group(1)):
            cleared[arm.group(1)] = tuple(_QUOTED_TAG_RE.findall(arm.group(2)))
    return me_bases, cleared


def family_base(tag: str, me_bases: set[str] | frozenset[str] = frozenset()) -> str:
    """Canonical family base name for a gene tag.

    Recognizes bases that themselves end in a number (e.g. ``treasury-at-work-2``)
    when listed in ``me_bases``; otherwise strips a trailing ``-<n>`` for ``n >= 2``.
    """
    if tag in me_bases:
        return tag
    base, sep, version = tag.rpartition("-")
    if sep and base and version.isdigit() and int(version) >= 2:
        return base
    return tag


def _split_md_row(line: str) -> list[str]:
    stripped = line.strip()
    if stripped.startswith("|"):
        stripped = stripped[1:]
    if stripped.endswith("|"):
        stripped = stripped[:-1]
    return [part.replace(r"\|", "|").strip() for part in _UNESCAPED_PIPE.split(stripped)]


def _parse_optional_pct(cell: str) -> float | None:
    cleaned = cell.strip().rstrip("%").strip()
    if not cleaned or cleaned in ("-", "—", "N/A", "n/a"):
        return None
    try:
        return float(cleaned)
    except ValueError:
        return None


def parse_ranking(text: str) -> dict[str, RankingRow]:
    """Parse every ranked gene row from ``GENE_HEURISTIC_RANKING.md``."""
    rows: dict[str, RankingRow] = {}
    for line in text.splitlines():
        if not line.startswith("|"):
            continue
        cells = _split_md_row(line)
        if len(cells) < 12 or not cells[0].isdigit():
            continue
        tag = cells[1].strip("`").strip()
        if not tag:
            continue
        best_v: int | None = None
        total_v: int | None = None
        if "|" in cells[3]:
            left, _, right = cells[3].partition("|")
            if left.strip().isdigit():
                best_v = int(left.strip())
            if right.strip().isdigit():
                total_v = int(right.strip())
        default_text = cells[4].replace("*", "").strip().lower()
        default_on = default_text == "on"
        p_gt_0 = _parse_optional_pct(cells[5])
        batches = (cells[6], cells[7], cells[8])
        diff_pp = _parse_optional_pct(cells[11])
        compute_cost = cells[12] if len(cells) > 12 else ""
        time_cost = cells[13] if len(cells) > 13 else ""
        rows[tag] = RankingRow(
            rank=int(cells[0]),
            tag=tag,
            description=cells[2],
            best_version=best_v,
            total_versions=total_v,
            default_on=default_on,
            p_gt_0=p_gt_0,
            batches=batches,
            diff_pp=diff_pp,
            compute_cost=compute_cost,
            time_cost=time_cost,
        )
    return rows


def _collision_mechanism(
    forced_tag: str,
    other_tag: str,
    fam: str,
    me_bases: set[str],
    cleared_map: dict[str, tuple[str, ...]],
) -> str:
    """Classify how two versions of the same family interact at seat startup."""
    if fam in me_bases:
        return "mutually-exclusive-clobber"
    forced_clears_other = other_tag in cleared_map.get(forced_tag, ())
    other_clears_forced = forced_tag in cleared_map.get(other_tag, ())
    if forced_clears_other and other_clears_forced:
        return "mutually-exclusive-clobber"
    if forced_clears_other:
        return "clears-default"
    if other_clears_forced:
        return "dual-active-after-clear"
    return "co-active-siblings"


def _intra_file_collisions(
    source: str,
    tags: list[str],
    me_bases: set[str],
    cleared_map: dict[str, tuple[str, ...]],
) -> list[dict[str, Any]]:
    by_fam: dict[str, list[str]] = {}
    for tag in tags:
        by_fam.setdefault(family_base(tag, me_bases), []).append(tag)
    found: list[dict[str, Any]] = []
    for fam, members in sorted(by_fam.items()):
        if len(members) > 1:
            any_clear = any(
                other in cleared_map.get(tag, ())
                for tag in members
                for other in members
                if tag != other
            )
            mechanism = (
                "mutually-exclusive-clobber"
                if fam in me_bases
                else ("directional-clear" if any_clear else "co-active-siblings")
            )
            found.append(
                {
                    "source": source,
                    "family": fam,
                    "tags": members,
                    "mechanism": mechanism,
                }
            )
    return found


def _read_optional(path: Path) -> str | None:
    try:
        return path.read_text(encoding="utf-8")
    except OSError:
        return None


def audit_repo(
    repo: Path = REPO,
    *,
    neg_prob: float = 5.0,
    neg_diff: float = -0.25,
    opp_diff: float = 0.40,
    opp_prob: float = 95.0,
) -> dict[str, Any]:
    """Run the full genome and force-list audit on ``repo``."""
    genes_rs_text = (repo / GENES_RS).read_text(encoding="utf-8")
    ledger_json_text = _read_optional(repo / LEDGER_JSON)
    gene_ledger_rs_text = _read_optional(repo / GENE_LEDGER_RS)
    ranking_text = _read_optional(repo / RANKING_MD) or ""

    registry_rows = genes.genes_from_text(genes_rs_text)
    by_tag = {row.tag: row for row in registry_rows}
    deployment_genome = parse_deployment_genome(genes_rs_text, ledger_json_text)
    me_bases, cleared_map = parse_gene_ledger_rules(gene_ledger_rs_text)
    ranking = parse_ranking(ranking_text)

    live_text = _read_optional(repo / LIVE_FORCE) or ""
    hotseat_text = _read_optional(repo / HOTSEAT_FORCE) or ""
    live_tags = lane_force.parse(live_text)
    hotseat_tags = lane_force.parse(hotseat_text)
    lane_map: dict[str, list[str]] = {
        lane: lane_force.parse(path.read_text(encoding="utf-8"))
        for lane, path in lane_force.lane_files(repo / LANE_FORCE_DIR).items()
    }

    live_set = set(live_tags)
    hotseat_set = set(hotseat_tags)

    # ── Unknown & unforceable tags ──
    all_sources: list[tuple[str, list[str]]] = [
        ("deploy/live-force-on.txt", live_tags),
        ("deploy/hotseat-force-on.txt", hotseat_tags),
        *[(f"deploy/lane-force-on/{lane}.txt", tags) for lane, tags in sorted(lane_map.items())],
    ]
    unknown_tags: dict[str, list[str]] = {}
    unforceable_tags: dict[str, list[dict[str, str]]] = {}
    for source, tags in all_sources:
        unknown = sorted(tag for tag in tags if tag not in by_tag)
        if unknown:
            unknown_tags[source] = unknown
        unforceable = [
            {"tag": tag, "kind": by_tag[tag].kind}
            for tag in tags
            if tag in by_tag and (by_tag[tag].production or by_tag[tag].host_only)
        ]
        if unforceable:
            unforceable_tags[source] = unforceable

    # ── Same-family collisions ──
    intra_file: list[dict[str, Any]] = []
    for source, tags in all_sources:
        intra_file.extend(_intra_file_collisions(source, tags, me_bases, cleared_map))

    live_by_fam: dict[str, list[str]] = {}
    for tag in live_tags:
        live_by_fam.setdefault(family_base(tag, me_bases), []).append(tag)

    live_plus_hotseat: list[dict[str, Any]] = []
    for htag in hotseat_tags:
        fam = family_base(htag, me_bases)
        for ltag in live_by_fam.get(fam, ()):
            if ltag != htag:
                live_plus_hotseat.append(
                    {
                        "source": "live+hotseat",
                        "family": fam,
                        "live_tag": ltag,
                        "hotseat_tag": htag,
                        "mechanism": _collision_mechanism(htag, ltag, fam, me_bases, cleared_map),
                    }
                )

    live_plus_lane: list[dict[str, Any]] = []
    for lane, tags in sorted(lane_map.items()):
        for tag in tags:
            fam = family_base(tag, me_bases)
            for ltag in live_by_fam.get(fam, ()):
                if ltag == tag:
                    continue
                if lane_force.ADDITIVE_LANE_PAIRS.get(tag) == ltag:
                    continue
                live_plus_lane.append(
                    {
                        "source": f"live+lane/{lane}",
                        "family": fam,
                        "live_tag": ltag,
                        "lane_tag": tag,
                        "mechanism": _collision_mechanism(tag, ltag, fam, me_bases, cleared_map),
                    }
                )

    dep_by_fam: dict[str, list[str]] = {}
    for tag in sorted(deployment_genome):
        dep_by_fam.setdefault(family_base(tag, me_bases), []).append(tag)

    deployment_cross: list[dict[str, Any]] = []
    for source, tags in all_sources:
        for tag in tags:
            if tag in deployment_genome:
                continue
            fam = family_base(tag, me_bases)
            for dtag in dep_by_fam.get(fam, ()):
                if dtag == tag:
                    continue
                if source.startswith("deploy/lane-force-on/") and lane_force.ADDITIVE_LANE_PAIRS.get(tag) == dtag:
                    continue
                forced_row = ranking.get(tag)
                default_row = ranking.get(dtag)
                f_diff = forced_row.diff_pp if forced_row else None
                d_diff = default_row.diff_pp if default_row else None
                deployment_cross.append(
                    {
                        "source": source,
                        "family": fam,
                        "forced_tag": tag,
                        "default_on_tag": dtag,
                        "mechanism": _collision_mechanism(tag, dtag, fam, me_bases, cleared_map),
                        "forced_diff_pp": f_diff,
                        "forced_p_gt_0": forced_row.p_gt_0 if forced_row else None,
                        "default_diff_pp": d_diff,
                        "default_p_gt_0": default_row.p_gt_0 if default_row else None,
                        "forced_worse": (
                            f_diff is not None and d_diff is not None and f_diff < d_diff
                        ),
                    }
                )

    # ── Strongly negative forced-on default-OFF genes ──
    lanes_by_tag: dict[str, list[str]] = {}
    for lane, tags in sorted(lane_map.items()):
        for tag in tags:
            lanes_by_tag.setdefault(tag, []).append(lane)

    live_dep_cross_map = {
        c["forced_tag"]: c["default_on_tag"]
        for c in deployment_cross
        if c["source"] == "deploy/live-force-on.txt"
    }

    negative_forced_off: list[dict[str, Any]] = []
    for source, tags in (
        ("deploy/live-force-on.txt", live_tags),
        ("deploy/hotseat-force-on.txt", hotseat_tags),
    ):
        for tag in tags:
            if tag in deployment_genome:
                continue
            row = by_tag.get(tag)
            if row is None or not row.screenable:
                continue
            r = ranking.get(tag)
            if r is None or r.diff_pp is None:
                continue
            is_low_p = r.p_gt_0 is not None and r.p_gt_0 < neg_prob
            is_low_diff = r.diff_pp <= neg_diff
            if is_low_p or is_low_diff:
                negative_forced_off.append(
                    {
                        "source": source,
                        "tag": tag,
                        "rank": r.rank,
                        "diff_pp": r.diff_pp,
                        "p_gt_0": r.p_gt_0,
                        "batches": list(r.batches),
                        "kind": row.kind,
                        "in_lanes": lanes_by_tag.get(tag, []),
                        "operator_request": OPERATOR_REQUESTS.get(tag, (None,))[0],
                        "collides_with_default_on": (
                            live_dep_cross_map.get(tag)
                            if source == "deploy/live-force-on.txt"
                            else None
                        ),
                    }
                )
    negative_forced_off.sort(
        key=lambda item: (item["diff_pp"], item["p_gt_0"] or 100.0, item["source"], item["tag"])
    )

    # ── Drift inventory ──
    live_already_default_on = sorted(tag for tag in live_tags if tag in deployment_genome)
    live_default_off = sorted(
        tag
        for tag in live_tags
        if tag in by_tag and by_tag[tag].screenable and tag not in deployment_genome
    )
    missing_default_on = sorted(tag for tag in deployment_genome if tag not in live_set)
    hotseat_already_default_on = sorted(tag for tag in hotseat_tags if tag in deployment_genome)
    hotseat_already_in_live = sorted(tag for tag in hotseat_tags if tag in live_set)

    lane_leaks_in_live: list[dict[str, Any]] = []
    for tag in sorted(tag for tag in live_default_off if tag in lanes_by_tag):
        r = ranking.get(tag)
        lane_leaks_in_live.append(
            {
                "tag": tag,
                "lanes": lanes_by_tag[tag],
                "diff_pp": r.diff_pp if r else None,
                "p_gt_0": r.p_gt_0 if r else None,
            }
        )

    # ── High-confidence unarmed default-OFF opportunities ──
    armed_anywhere = live_set | hotseat_set | set(lanes_by_tag)
    armed_by_fam: dict[str, list[str]] = {}
    for tag in sorted(armed_anywhere):
        armed_by_fam.setdefault(family_base(tag, me_bases), []).append(tag)

    unarmed_opportunities: list[dict[str, Any]] = []
    for tag, r in ranking.items():
        if tag in deployment_genome or tag in armed_anywhere:
            continue
        if r.diff_pp is None:
            continue
        row = by_tag.get(tag)
        if row is None or not row.screenable:
            continue
        high_diff = r.diff_pp >= opp_diff
        high_prob = r.p_gt_0 is not None and r.p_gt_0 >= opp_prob and r.diff_pp > 0
        if high_diff or high_prob:
            fam = family_base(tag, me_bases)
            unarmed_opportunities.append(
                {
                    "tag": tag,
                    "rank": r.rank,
                    "diff_pp": r.diff_pp,
                    "p_gt_0": r.p_gt_0,
                    "batches": list(r.batches),
                    "kind": row.kind,
                    "family_default_on": dep_by_fam.get(fam, []),
                    "family_armed": armed_by_fam.get(fam, []),
                }
            )
    unarmed_opportunities.sort(
        key=lambda item: (-item["diff_pp"], -(item["p_gt_0"] or 0.0), item["tag"])
    )

    # ── Registry versioned families count ──
    reg_fams: dict[str, list[str]] = {}
    for row in registry_rows:
        reg_fams.setdefault(family_base(row.tag, me_bases), []).append(row.tag)
    versioned_families_count = sum(1 for members in reg_fams.values() if len(members) > 1)

    default_on_neg = sum(
        1 for r in ranking.values() if r.default_on and r.diff_pp is not None and r.diff_pp < 0
    )
    default_off_strong_pos = sum(
        1
        for r in ranking.values()
        if not r.default_on and r.diff_pp is not None and r.diff_pp >= opp_diff
    )

    lanes_summary = {}
    for lane, tags in sorted(lane_map.items()):
        in_live = [t for t in tags if t in live_set]
        in_live_off = [t for t in in_live if t not in deployment_genome]
        lanes_summary[lane] = {
            "total": len(tags),
            "already_default_on": sum(1 for t in tags if t in deployment_genome),
            "already_in_live": len(in_live),
            "already_in_live_default_off": len(in_live_off),
            "unknown": len(unknown_tags.get(f"deploy/lane-force-on/{lane}.txt", [])),
        }

    return {
        "thresholds": {
            "neg_prob": neg_prob,
            "neg_diff": neg_diff,
            "opp_diff": opp_diff,
            "opp_prob": opp_prob,
        },
        "summary": {
            "registry": {
                "total": len(registry_rows),
                "screenable": sum(1 for r in registry_rows if r.screenable),
                "host_only": sum(1 for r in registry_rows if r.host_only),
                "repair": sum(1 for r in registry_rows if r.repair),
                "production": sum(1 for r in registry_rows if r.production),
                "opt_in": sum(1 for r in registry_rows if r.opt_in),
                "deployment_genome": len(deployment_genome),
                "versioned_families": versioned_families_count,
            },
            "ranking": {
                "total_rows": len(ranking),
                "default_on": sum(1 for r in ranking.values() if r.default_on),
                "default_off": sum(1 for r in ranking.values() if not r.default_on),
                "default_on_negative_diff": default_on_neg,
                "default_off_strong_positive": default_off_strong_pos,
            },
            "live_force_on": {
                "total": len(live_tags),
                "already_default_on": len(live_already_default_on),
                "default_off_forced": len(live_default_off),
                "missing_default_on": len(missing_default_on),
                "host_only": sum(1 for t in live_tags if t in by_tag and by_tag[t].host_only),
                "production": sum(1 for t in live_tags if t in by_tag and by_tag[t].production),
                "unknown": len(unknown_tags.get("deploy/live-force-on.txt", [])),
            },
            "hotseat_force_on": {
                "total": len(hotseat_tags),
                "already_in_live": len(hotseat_already_in_live),
                "already_default_on": len(hotseat_already_default_on),
                "default_off_forced": sum(
                    1
                    for t in hotseat_tags
                    if t in by_tag and by_tag[t].screenable and t not in deployment_genome
                ),
                "unknown": len(unknown_tags.get("deploy/hotseat-force-on.txt", [])),
            },
            "lanes": lanes_summary,
        },
        "collisions": {
            "intra_file": intra_file,
            "live_plus_hotseat": live_plus_hotseat,
            "live_plus_lane": live_plus_lane,
            "deployment_cross": deployment_cross,
        },
        "negative_forced_off": negative_forced_off,
        "operator_requests_unarmed": sorted(
            tag
            for tag in OPERATOR_REQUESTS
            if tag in by_tag and tag not in deployment_genome and tag not in armed_anywhere
        ),
        "drift": {
            "live_already_default_on": live_already_default_on,
            "missing_default_on": missing_default_on,
            "hotseat_already_default_on": hotseat_already_default_on,
            "hotseat_already_in_live": hotseat_already_in_live,
            "lane_leaks_in_live": lane_leaks_in_live,
        },
        "unarmed_opportunities": unarmed_opportunities,
        "unknown_tags": unknown_tags,
        "unforceable_tags": unforceable_tags,
    }


def collision_failures(
    report: dict[str, Any], *, check_deployment_collisions: bool = False
) -> list[str]:
    """Return human-readable failure lines for collision/unknown enforcement."""
    failures: list[str] = []
    for source, tags in sorted(report["unknown_tags"].items()):
        failures.append(f"unknown/retired tags in {source}: {', '.join(tags)}")
    for item in report["collisions"]["intra_file"]:
        failures.append(
            f"intra-file family collision in {item['source']} "
            f"(family {item['family']}, {item['mechanism']}): {', '.join(item['tags'])}"
        )
    for item in report["collisions"]["live_plus_hotseat"]:
        failures.append(
            f"live+hotseat family collision (family {item['family']}, {item['mechanism']}): "
            f"live={item['live_tag']} vs hotseat={item['hotseat_tag']}"
        )
    for item in report["collisions"]["live_plus_lane"]:
        failures.append(
            f"{item['source']} family collision (family {item['family']}, {item['mechanism']}): "
            f"live={item['live_tag']} vs lane={item['lane_tag']}"
        )
    if check_deployment_collisions:
        for item in report["collisions"]["deployment_cross"]:
            if item["source"] in ("deploy/live-force-on.txt", "deploy/hotseat-force-on.txt"):
                failures.append(
                    f"deployment cross-collision in {item['source']} "
                    f"(family {item['family']}, {item['mechanism']}): "
                    f"forced={item['forced_tag']} vs default_on={item['default_on_tag']}"
                )
    return failures


def build_orthogonal_prune_plan(report: dict[str, Any]) -> dict[str, Any]:
    """Construct an operator-safe orthogonal prune and promotion screening plan.

    Separates deploy force-list actions into five non-overlapping tiers while
    never scheduling an ``OPERATOR_REQUESTS`` rule for removal:

    1. ``forced_worse_clobbers`` — force-list entries in ``live-force-on.txt``
       or ``hotseat-force-on.txt`` that override or co-activate alongside a
       higher-ranked ``DEPLOYMENT_GENOME`` sibling (``[FORCED WORSE]``).
       Dropping the forced override automatically restores the default-ON
       sibling.
    2. ``negative_forced_candidates`` — non-colliding, non-operator-requested
       default-OFF force-list entries failing ``neg_prob`` / ``neg_diff``.
    3. ``protected_operator_requests`` — negative forced entries protected by
       ``OPERATOR_REQUESTS`` (must never be removed without asking first).
    4. ``lane_leak_duplicates`` — default-OFF lane rules also forced globally
       in ``deploy/live-force-on.txt`` (excluding ``OPERATOR_REQUESTS``).
    5. ``orthogonal_unarmed_winners`` — high-confidence unarmed default-OFF
       rules whose family has zero default-ON and zero currently armed siblings.
    """
    col_cross = report["collisions"]["deployment_cross"]
    forced_worse_clobbers: list[dict[str, Any]] = []
    clobber_tags_by_source: dict[str, set[str]] = {}
    for item in sorted(col_cross, key=lambda x: (x["source"], x["forced_tag"])):
        if item["source"] not in ("deploy/live-force-on.txt", "deploy/hotseat-force-on.txt"):
            continue
        if not item.get("forced_worse"):
            continue
        if item["forced_tag"] in OPERATOR_REQUESTS:
            continue
        forced_worse_clobbers.append(item)
        clobber_tags_by_source.setdefault(item["source"], set()).add(item["forced_tag"])

    negative_forced_candidates: list[dict[str, Any]] = []
    protected_operator_requests: list[dict[str, Any]] = []
    for item in report["negative_forced_off"]:
        if item.get("operator_request") or item["tag"] in OPERATOR_REQUESTS:
            protected_operator_requests.append(item)
            continue
        if item["tag"] in clobber_tags_by_source.get(item["source"], set()):
            continue
        negative_forced_candidates.append(item)

    lane_leak_duplicates = [
        item
        for item in report["drift"]["lane_leaks_in_live"]
        if item["tag"] not in OPERATOR_REQUESTS
    ]

    orthogonal_unarmed_winners = [
        item
        for item in report["unarmed_opportunities"]
        if not item["family_default_on"] and not item["family_armed"]
    ]

    commands: dict[str, str] = {}
    live_clobbers = [
        item["forced_tag"]
        for item in forced_worse_clobbers
        if item["source"] == "deploy/live-force-on.txt"
    ]
    if live_clobbers:
        commands["screen_drop_forced_worse_clobbers"] = (
            "python3 tools/deity_gene_screen.py run --profile rhai-5-live --mode bundle "
            f"--without {','.join(live_clobbers)} --games 48 --jobs 6"
        )
    live_negatives = [
        item["tag"]
        for item in negative_forced_candidates
        if item["source"] == "deploy/live-force-on.txt"
    ]
    if live_negatives:
        commands["screen_drop_negative_forced"] = (
            "python3 tools/deity_gene_screen.py run --profile rhai-5-live --mode bundle "
            f"--without {','.join(live_negatives)} --games 48 --jobs 6"
        )
    if orthogonal_unarmed_winners:
        win_tags = [item["tag"] for item in orthogonal_unarmed_winners]
        commands["screen_add_orthogonal_winners"] = (
            "python3 tools/deity_gene_screen.py run --profile rhai-5-live --mode paired "
            f"--genes {','.join(win_tags)} --games 48 --jobs 6"
        )

    return {
        "forced_worse_clobbers": forced_worse_clobbers,
        "negative_forced_candidates": negative_forced_candidates,
        "protected_operator_requests": protected_operator_requests,
        "lane_leak_duplicates": lane_leak_duplicates,
        "orthogonal_unarmed_winners": orthogonal_unarmed_winners,
        "verification_commands": commands,
    }


def format_prune_plan(plan: dict[str, Any]) -> str:
    """Render an operator-safe orthogonal prune plan in plain text."""
    lines: list[str] = ["", "=== Orthogonal Prune & Deity Screening Plan ==="]
    clobbers = plan["forced_worse_clobbers"]
    lines.append(f"Tier 1 — Drop [FORCED WORSE] sibling clobbers ({len(clobbers)}):")
    for item in clobbers:
        fd = f"{item['forced_diff_pp']:+.2f}%" if item["forced_diff_pp"] is not None else "n/a"
        dd = f"{item['default_diff_pp']:+.2f}%" if item["default_diff_pp"] is not None else "n/a"
        lines.append(
            f"  - {item['source']}: drop {item['forced_tag']} ({fd}) -> restores "
            f"default-ON {item['default_on_tag']} ({dd}, {item['mechanism']})"
        )

    negs = plan["negative_forced_candidates"]
    lines.append(f"Tier 2 — Screen dropping negative forced-on default-OFF rules ({len(negs)}):")
    for item in negs:
        p_txt = f"{item['p_gt_0']:.1f}%" if item["p_gt_0"] is not None else "n/a"
        lane_note = f" [also in lanes: {','.join(item['in_lanes'])}]" if item["in_lanes"] else ""
        lines.append(
            f"  - {item['source']}: {item['tag']} (diff={item['diff_pp']:+.2f}%, P(>0)={p_txt}){lane_note}"
        )

    prot = plan["protected_operator_requests"]
    if prot:
        lines.append(f"Protected operator requests (kept unless operator approves removal: {len(prot)}):")
        for item in prot:
            lines.append(f"  - {item['tag']} (requested {item['operator_request']})")

    leaks = plan["lane_leak_duplicates"]
    lines.append(f"Tier 3 — Default-OFF lane tags duplicated globally in live-force-on ({len(leaks)}):")
    for item in leaks:
        lines.append(f"  - {item['tag']} (lanes: {','.join(item['lanes'])})")

    winners = plan["orthogonal_unarmed_winners"]
    lines.append(f"Tier 4 — Orthogonal unarmed winners with no active sibling ({len(winners)}):")
    for item in winners:
        p_txt = f"{item['p_gt_0']:.1f}%" if item["p_gt_0"] is not None else "n/a"
        lines.append(f"  - {item['tag']} (diff={item['diff_pp']:+.2f}%, P(>0)={p_txt})")

    cmds = plan["verification_commands"]
    if cmds:
        lines.append("Deity verification commands:")
        for key, cmd in cmds.items():
            lines.append(f"  [{key}] {cmd}")
    return "\n".join(lines)


def format_report(report: dict[str, Any], *, top: int = 25) -> str:
    """Render a concise human-readable audit summary."""
    s = report["summary"]
    reg = s["registry"]
    rnk = s["ranking"]
    live = s["live_force_on"]
    hs = s["hotseat_force_on"]
    col = report["collisions"]
    thr = report["thresholds"]

    lines: list[str] = []
    lines.append("=== CIVVIS Genome & Force-List Audit ===")
    lines.append(
        f"Registry: {reg['total']} genes ({reg['screenable']} screenable, "
        f"{reg['host_only']} host-only, {reg['repair']} repair, "
        f"{reg['production']} production, {reg['opt_in']} opt-in; "
        f"{reg['deployment_genome']} deployment-default ON, "
        f"{reg['versioned_families']} multi-version families)"
    )
    lines.append(
        f"Ranking:  {rnk['total_rows']} rows ({rnk['default_on']} default ON, "
        f"{rnk['default_off']} default OFF; {rnk['default_on_negative_diff']} default-ON "
        f"with diff < 0, {rnk['default_off_strong_positive']} default-OFF with "
        f"diff >= +{thr['opp_diff']:.2f}%)"
    )
    lines.append(
        f"Live list (deploy/live-force-on.txt): {live['total']} tags "
        f"({live['default_off_forced']} default-OFF forced, "
        f"{live['already_default_on']} already default-ON redundant, "
        f"{live['missing_default_on']} default-ON missing, {live['unknown']} unknown)"
    )
    lines.append(
        f"Hotseat list (deploy/hotseat-force-on.txt): {hs['total']} tags "
        f"({hs['default_off_forced']} default-OFF forced, "
        f"{hs['already_default_on']} already default-ON, "
        f"{hs['already_in_live']} already in live, {hs['unknown']} unknown)"
    )
    if s["lanes"]:
        lane_bits = [
            f"{name}={info['total']} ({info['already_in_live_default_off']} def-off in live)"
            for name, info in sorted(s["lanes"].items())
        ]
        lines.append("Lane lists: " + ", ".join(lane_bits))

    # 1. Collisions
    lines.append("")
    lines.append(
        f"1. Version-family collisions: "
        f"intra-file={len(col['intra_file'])}, "
        f"live+hotseat={len(col['live_plus_hotseat'])}, "
        f"live+lane={len(col['live_plus_lane'])}, "
        f"vs-deployment-genome={len(col['deployment_cross'])}"
    )
    for item in col["intra_file"]:
        lines.append(
            f"  [INTRA] {item['source']} family={item['family']} "
            f"({item['mechanism']}): {', '.join(item['tags'])}"
        )
    for item in col["live_plus_hotseat"]:
        lines.append(
            f"  [LIVE+HOTSEAT] family={item['family']} ({item['mechanism']}): "
            f"live={item['live_tag']} vs hotseat={item['hotseat_tag']}"
        )
    for item in col["live_plus_lane"]:
        lines.append(
            f"  [{item['source']}] family={item['family']} ({item['mechanism']}): "
            f"live={item['live_tag']} vs lane={item['lane_tag']}"
        )
    for item in col["deployment_cross"]:
        fd = f"{item['forced_diff_pp']:+.2f}%" if item["forced_diff_pp"] is not None else "n/a"
        fp = f"{item['forced_p_gt_0']:.1f}%" if item["forced_p_gt_0"] is not None else "n/a"
        dd = f"{item['default_diff_pp']:+.2f}%" if item["default_diff_pp"] is not None else "n/a"
        dp = f"{item['default_p_gt_0']:.1f}%" if item["default_p_gt_0"] is not None else "n/a"
        flag = " [FORCED WORSE]" if item["forced_worse"] else ""
        lines.append(
            f"  [DEPLOY-CROSS] {item['source']} family={item['family']} "
            f"({item['mechanism']}): forced={item['forced_tag']} ({fd}, P={fp}) "
            f"vs default={item['default_on_tag']} ({dd}, P={dp}){flag}"
        )

    # 2. Strongly negative forced-on default-OFF genes
    neg = report["negative_forced_off"]
    neg_live = sum(1 for item in neg if item["source"] == "deploy/live-force-on.txt")
    neg_hs = len(neg) - neg_live
    lines.append("")
    lines.append(
        f"2. Strongly negative forced-on default-OFF genes "
        f"(P(>0) < {thr['neg_prob']:.1f}% or diff <= {thr['neg_diff']:+.2f}%): "
        f"{len(neg)} (live={neg_live}, hotseat={neg_hs})"
    )
    for item in neg[:top]:
        p_txt = f"{item['p_gt_0']:5.1f}%" if item["p_gt_0"] is not None else "  n/a"
        extra: list[str] = []
        if item["source"] != "deploy/live-force-on.txt":
            extra.append(f"source:{Path(item['source']).name}")
        if item["collides_with_default_on"]:
            extra.append(f"collides:{item['collides_with_default_on']}")
        if item["in_lanes"]:
            extra.append(f"lanes:{','.join(item['in_lanes'])}")
        if item["operator_request"]:
            extra.append(f"the operator asked for it on {item['operator_request']}: ask before removing it")
        suffix = f"  [{'; '.join(extra)}]" if extra else ""
        lines.append(
            f"  {item['tag']:46s} diff={item['diff_pp']:+6.2f}%  P(>0)={p_txt}  "
            f"batches=({','.join(item['batches'])}){suffix}"
        )
    if len(neg) > top:
        lines.append(f"  ... ({len(neg) - top} more)")

    for tag in report["operator_requests_unarmed"]:
        day, words = OPERATOR_REQUESTS[tag]
        lines.append(
            f"  NOT ARMED: {tag}, asked for by the operator on {day} ({words}): "
            f"{OPERATOR_REQUESTS_OFF.get(tag, 'nobody wrote down why')}"
        )

    # 3. Drift & Unarmed Opportunities
    leaks = report["drift"]["lane_leaks_in_live"]
    opps = report["unarmed_opportunities"]
    lines.append("")
    lines.append(
        f"3. Drift & unarmed opportunities: "
        f"{live['already_default_on']} redundant default-ON in live-force-on, "
        f"{len(leaks)} default-OFF lane tags duplicated in live-force-on, "
        f"{len(opps)} unarmed high-confidence default-OFF genes"
    )
    for item in opps[:top]:
        p_txt = f"{item['p_gt_0']:5.1f}%" if item["p_gt_0"] is not None else "  n/a"
        fam_notes: list[str] = []
        if item["family_default_on"]:
            fam_notes.append(f"default_sibling={','.join(item['family_default_on'])}")
        if item["family_armed"]:
            fam_notes.append(f"armed_sibling={','.join(item['family_armed'])}")
        suffix = f"  [{'; '.join(fam_notes)}]" if fam_notes else ""
        lines.append(
            f"  {item['tag']:46s} diff={item['diff_pp']:+6.2f}%  P(>0)={p_txt}  "
            f"batches=({','.join(item['batches'])}){suffix}"
        )
    if len(opps) > top:
        lines.append(f"  ... ({len(opps) - top} more)")

    # 4. Unknown / Unforceable
    lines.append("")
    unk_count = sum(len(v) for v in report["unknown_tags"].values())
    unf_count = sum(len(v) for v in report["unforceable_tags"].values())
    lines.append(f"4. Unknown/retired tags: {unk_count}; unforceable tags: {unf_count}")
    for source, tags in sorted(report["unknown_tags"].items()):
        lines.append(f"  [UNKNOWN] {source}: {', '.join(tags)}")
    for source, items in sorted(report["unforceable_tags"].items()):
        desc = ", ".join(f"{x['tag']} ({x['kind']})" for x in items)
        lines.append(f"  [UNFORCEABLE] {source}: {desc}")

    return "\n".join(lines)


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description="Audit CIVVIS gene registry, ranking table, and deploy force lists."
    )
    parser.add_argument(
        "--repo",
        type=Path,
        default=REPO,
        help="Repository root to audit (default: checkout containing this tool).",
    )
    parser.add_argument(
        "--json",
        action="store_true",
        dest="as_json",
        help="Emit the complete audit report as JSON.",
    )
    parser.add_argument(
        "--check-collisions",
        action="store_true",
        help=(
            "Exit non-zero if any force list contains unknown/retired tags or "
            "intra-file, live+hotseat, or live+lane version-family collisions."
        ),
    )
    parser.add_argument(
        "--check-deployment-collisions",
        action="store_true",
        help=(
            "With --check-collisions, also fail when deploy/live-force-on.txt or "
            "deploy/hotseat-force-on.txt forces a version whose family already has "
            "a different version in DEPLOYMENT_GENOME."
        ),
    )
    parser.add_argument(
        "--neg-prob",
        type=float,
        default=5.0,
        help="Flag default-OFF forced genes with P(>0) strictly below this percent (default: 5.0).",
    )
    parser.add_argument(
        "--neg-diff",
        type=float,
        default=-0.25,
        help="Flag default-OFF forced genes with Diff <= this percentage point (default: -0.25).",
    )
    parser.add_argument(
        "--opp-diff",
        type=float,
        default=0.40,
        help="List unarmed default-OFF genes with Diff >= this percentage point (default: 0.40).",
    )
    parser.add_argument(
        "--opp-prob",
        type=float,
        default=95.0,
        help="List unarmed default-OFF genes with positive Diff and P(>0) >= this percent (default: 95.0).",
    )
    parser.add_argument(
        "--top",
        type=int,
        default=25,
        help="Maximum rows shown per table in text output (default: 25).",
    )
    parser.add_argument(
        "--prune-plan",
        action="store_true",
        help=(
            "Include an operator-safe orthogonal prune and Deity screening plan "
            "(preserving OPERATOR_REQUESTS and isolating [FORCED WORSE] clobbers)."
        ),
    )
    return parser


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    report = audit_repo(
        args.repo,
        neg_prob=args.neg_prob,
        neg_diff=args.neg_diff,
        opp_diff=args.opp_diff,
        opp_prob=args.opp_prob,
    )
    plan = build_orthogonal_prune_plan(report) if args.prune_plan else None
    if args.as_json:
        payload = dict(report)
        if plan is not None:
            payload["prune_plan"] = plan
        print(json.dumps(payload, indent=2))
    else:
        out = format_report(report, top=args.top)
        if plan is not None:
            out = out + "\n" + format_prune_plan(plan)
        print(out)

    if args.check_collisions:
        failures = collision_failures(
            report, check_deployment_collisions=args.check_deployment_collisions
        )
        if failures:
            for line in failures:
                print(f"ERROR: {line}", file=sys.stderr)
            return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
