#!/usr/bin/env python3
"""Report gene-screen outcomes by preassigned victory target, including adaptive.

Usage: python3 tools/gene_report_targets.py rows.jsonl --gene victory-portfolio --by-mask

The target is assigned before play. Portfolio phases and chosen objectives are
post-treatment diagnostics, never conditioning variables for the win contrast.
This report does not select genes or change the deployment ledger.
"""

from __future__ import annotations

import argparse
from collections import Counter, defaultdict
import hashlib
import json
import math
from pathlib import Path
import statistics


def _mean(values):
    return statistics.fmean(values) if values else None


def _median(values):
    return statistics.median(values) if values else None


def _contrast(rows):
    on = [r for r in rows if r["treatment"] is True]
    off = [r for r in rows if r["treatment"] is False]
    result = {"on_seats": len(on), "off_seats": len(off),
              "win_difference_pp": None, "cluster_se_pp": None,
              "interval_95_pp": None}
    if not on or not off:
        return result
    on_mean = _mean([float(r["win"]) for r in on])
    off_mean = _mean([float(r["win"]) for r in off])
    delta = on_mean - off_mean
    influence = defaultdict(float)
    for group, mean, sign in ((on, on_mean, 1.0), (off, off_mean, -1.0)):
        for row in group:
            influence[row["cluster"]] += sign * (float(row["win"]) - mean) / len(group)
    result["win_difference_pp"] = delta * 100
    result["games"] = len(influence)
    if len(influence) > 1:
        variance = sum(value * value for value in influence.values())
        se = math.sqrt(variance * len(influence) / (len(influence) - 1)) * 100
        # With constant outcomes the plug-in variance is zero even in a
        # tiny sample. Absence of observed variation is not exact certainty.
        if se > 0:
            result["cluster_se_pp"] = se
            result["interval_95_pp"] = [delta * 100 - 1.96 * se, delta * 100 + 1.96 * se]
    return result


_LAST = ("science", "culture", "military", "gold", "faith",
         "science_projects", "visitors", "diplomatic_points", "capitals")
_ALLOCATION = ("primary", "secondary", "other", "idle")


def _portfolio_reading(row):
    """Reduce the trace once. A batch can hold tens of thousands of long traces."""
    portfolio = row.get("victory_portfolio")
    if not isinstance(portfolio, dict):
        return None
    trace = portfolio.get("trace", [])
    last = trace[-1] if trace else {}
    # One equally weighted developed snapshot per seat, regardless of how
    # often the seat switched posture. An empty last allocation has no share.
    allocation = next((point["production_allocation"] for point in reversed(trace)
                       if point.get("phase") in ("buildup", "finish")
                       and isinstance(point.get("production_allocation"), dict)), {})
    total = sum(allocation.get(key, 0) for key in _ALLOCATION)
    shares = ({key: allocation.get(key, 0) / total
               for key in (*_ALLOCATION, "settlers_and_builders")} if total > 0 else {})
    # Losing games censor the forecast. Never substitute an opponent's finish.
    first_error = latest_error = None
    if row["win"]:
        for point in trace:
            if (point.get("primary") == row.get("victory")
                    and point.get("expected_finish") is not None and point["turn"] < row["turn"]):
                latest_error = row["turn"] - point["expected_finish"]
                if first_error is None:
                    first_error = latest_error
    return {
        "commitment": portfolio.get("first_commitment_turn"),
        "switches": portfolio.get("primary_switches"),
        "trace_points": len(trace),
        "dropped": portfolio.get("dropped_trace_points", 0),
        "cities": last.get("cities"),
        "bottleneck": last.get("bottleneck"),
        "last": {key: last[key] for key in _LAST if last.get(key) is not None},
        "shares": shares,
        "first_error": first_error,
        "latest_error": latest_error,
    }


def _diagnostics(rows):
    measured = [r["reading"] for r in rows if r["reading"] is not None]

    def present(field):
        return [r[field] for r in measured if r[field] is not None]

    def means(field):
        values = defaultdict(list)
        for reading in measured:
            for key, value in reading[field].items():
                values[key].append(value)
        return {key: _mean(items) for key, items in sorted(values.items())}

    bottlenecks = Counter(r["bottleneck"] for r in measured if r["bottleneck"])
    completed_errors, latest_errors = present("first_error"), present("latest_error")
    return {
        "measured_seats": len(measured),
        "missing_seats": len(rows) - len(measured),
        "commitment_turn_median": _median(present("commitment")),
        "primary_switches_mean": _mean(present("switches")),
        "last_observed_cities_mean": _mean(present("cities")),
        "trace_points": sum(r["trace_points"] for r in measured),
        "dropped_trace_points": sum(r["dropped"] for r in measured),
        "last_bottlenecks": dict(sorted(bottlenecks.items())),
        "last_observed_means": means("last"),
        "last_developed_allocation_shares": means("shares"),
        "allocation_scope": "observed queue production rates at each seat's last developed snapshot; not realized expenditure",
        "realized_same_lane_forecasts": len(completed_errors),
        "realized_finish_error_turns_mean": _mean(completed_errors),
        "realized_latest_finish_error_turns_mean": _mean(latest_errors),
        "realized_latest_finish_error_turns_mae": _mean([abs(error) for error in latest_errors]),
        "forecast_error_scope": "same-lane winners only; other outcomes are censored, not zero error",
    }


def _target_name(name):
    return {"religion": "religious", "diplomacy": "diplomatic"}.get(name, name)


def _mask_key(row):
    # A missing victories_off field is the empty mask in gene_screen. The
    # header describes the rotation, not the mask dealt to this game.
    closed = row.get("victories_off", [])
    if not isinstance(closed, list) or any(
        not isinstance(name, str) or not name or name == "none" or "+" in name for name in closed
    ):
        raise ValueError("invalid victories_off")
    return "+".join(sorted({_target_name(name) for name in closed})) or "none"


def _targets(groups, gene):
    targets = {}
    for target, group in sorted(groups.items()):
        endings = defaultdict(int)
        for row in group:
            if row["win"]: endings[row.get("victory", "unknown")] += 1
        entry = {"seats": len(group), "games": len({r["cluster"] for r in group}),
                 "wins": sum(r["win"] for r in group),
                 "win_rate": _mean([float(r["win"]) for r in group]),
                 "winning_conditions": dict(sorted(endings.items())),
                 "diagnostics": _diagnostics(group)}
        if gene:
            entry["gene_contrast"] = _contrast(group)
            entry["diagnostics_by_treatment"] = {
                name: _diagnostics([r for r in group if r["treatment"] is value])
                for name, value in (("on", True), ("off", False))
            }
        targets[target] = entry
    return targets


def analyze(paths, gene=None, *, by_mask=False):
    sources, seen = [], set()
    groups = defaultdict(list)
    masked = defaultdict(lambda: defaultdict(list))
    game_masks = {}
    for raw_path in paths:
        path = Path(raw_path)
        digest = hashlib.sha256()
        index, headers = None, []
        source_seats = 0
        with path.open("rb") as source:
            for line_number, raw in enumerate(source, 1):
                digest.update(raw)
                if not raw.strip():
                    continue
                try:
                    row = json.loads(raw)
                except (UnicodeDecodeError, json.JSONDecodeError) as exc:
                    raise ValueError(f"{path}:{line_number}: invalid JSON") from exc
                if row.get("kind") == "header":
                    genes = row.get("genes", [])
                    index = genes.index(gene) if gene and gene in genes else None
                    # Retain the full design, intended sample and build stamp;
                    # only omit bulky per-gene vectors from this summary.
                    headers.append({key: value for key, value in row.items()
                                    if key not in {"genes", "screened", "prior", "families"}})
                    continue
                if row.get("kind") != "game":
                    continue
                if not isinstance(row.get("win"), bool):
                    raise ValueError(f"{path}:{line_number}: missing Boolean outcome")
                if gene and index is None:
                    raise ValueError(f"{path}:{line_number}: {gene!r} is not in the active header")
                identity = (row["seed"], row.get("arm", 0), row["seat"])
                if identity in seen:
                    raise ValueError(f"duplicate seat observation: {identity}")
                seen.add(identity)
                target = _target_name(row.get("player_target") or "unknown")
                cluster = identity[:2]
                treatment = None
                if gene:
                    genome = row.get("genome", "")
                    if index >= len(genome) or genome[index] not in "01":
                        raise ValueError(f"{path}:{line_number}: missing gene assignment")
                    treatment = genome[index] == "1"
                seat = {"cluster": cluster, "win": row["win"], "treatment": treatment,
                        "victory": row.get("victory", "unknown"), "reading": _portfolio_reading(row)}
                groups[target].append(seat)
                if by_mask:
                    mask = _mask_key(row)
                    if game_masks.setdefault(cluster, mask) != mask:
                        raise ValueError(f"{path}:{line_number}: inconsistent victory masks for game {cluster}")
                    masked[mask][target].append(seat)
                source_seats += 1
        sources.append({"path": str(path), "sha256": digest.hexdigest(),
                        "measured_seats": source_seats, "headers": headers})
    if not seen:
        raise ValueError("no measured game seats")
    report = {"schema": "victory-target-report/v1", "gene": gene,
              "sources": sources, "seats": len(seen), "targets": _targets(groups, gene),
              "interpretation": "Targets are assigned before play. Choices and phases are descriptive post-treatment telemetry. SEs cluster shared winners by game; sparse cells do not establish a benefit."}
    if by_mask:
        counts = Counter(game_masks.values())
        report["by_mask"] = {
            mask: {"games": counts[mask], "seats": sum(map(len, subsets.values())),
                   "targets": _targets(subsets, gene)}
            for mask, subsets in sorted(masked.items())
        }
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("rows", nargs="+", type=Path)
    parser.add_argument("--gene")
    parser.add_argument("--by-mask", action="store_true",
                        help="also report each assigned target within each victory mask")
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    try:
        result = analyze(args.rows, args.gene, by_mask=args.by_mask)
    except (OSError, ValueError, KeyError) as exc:
        parser.error(str(exc))
    text = json.dumps(result, indent=2, allow_nan=False) + "\n"
    if args.out: args.out.write_text(text)
    else: print(text, end="")


if __name__ == "__main__":
    main()
