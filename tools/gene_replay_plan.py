#!/usr/bin/env python3
"""Select one measured seat per map using only pregame assignments.

    python3 tools/gene_replay_plan.py --original worker.jsonl.gz --gene TAG \
        --target culture --per-cell 30 --salt culture-1 > plan.json

Each cell is a seat number and victory mask. Fix the salt and quota before
looking at results. Keep the plan for gene_replay_pairs.py --plan.
"""
from __future__ import annotations

import argparse
from collections import defaultdict
import hashlib
import json
from pathlib import Path

if __package__:
    from . import gene_replay_pairs as pairs
else:
    import gene_replay_pairs as pairs


def workers(paths):
    """Read independent workers in any completion order, including partial batches."""
    for path in paths:
        headers, pending = {}, {}
        with pairs.text_input(path) as source:
            for line in source:
                row = json.loads(line)
                if row["kind"] == "header":
                    pairs.register(headers, row)
                    yield row, None
                    continue
                pairs.require(headers and row["kind"] in ("game", "rival"),
                              "expected worker headers and unmodified rows")
                header = pairs.owner_of(headers, row)
                group = pending.setdefault(row["seed"], [])
                group.append(row)
                if len(group) == header["players"]:
                    yield header, pending.pop(row["seed"])
        pairs.require(headers and not pending, "missing header or incomplete game")


def prerequisites(header, gene, requires):
    genes = {tag: i for i, tag in enumerate(header["genes"])}
    pairs.require(gene in genes and all(gene not in family for family in header["families"]),
                  "unknown or versioned gene")
    groups = []
    for option in requires:
        options = [tag.strip() for tag in option.split(",")]
        for tag in options:
            pairs.require(tag in genes, f"unknown prerequisite {tag!r}")
            pairs.require(tag != gene, "a treatment cannot be its own prerequisite")
        groups.append([genes[tag] for tag in options])
    return groups


def balanced(candidates, cells, quota):
    """Take the lowest hashes, moving a map to a different seat only to fill a short cell."""
    choices = {cell: {} for cell in cells}
    eligible, owners = defaultdict(list), {}
    for key, seed, cell in sorted(candidates):
        eligible[cell].append((key, seed))
        if seed not in owners and len(choices[cell]) < quota:
            owners[seed] = cell
            choices[cell][seed] = key

    # A map can have several qualifying seats. Find an alternating path to a
    # free map, so a shared draw cannot strand a seat with fewer alternatives.
    def fill(cell, visited):
        if cell in visited:
            return False
        visited.add(cell)
        for key, seed in eligible[cell]:
            owner = owners.get(seed)
            if owner is None or fill(owner, visited):
                if owner is not None:
                    del choices[owner][seed]
                owners[seed] = cell
                choices[cell][seed] = key
                return True
        return False

    for cell, selected in choices.items():
        while len(selected) < quota:
            pairs.require(fill(cell, set()),
                          f"cannot fill {quota} distinct maps per cell at seat {cell[1]}, mask {cell[0]}")
    return [[seed, seat] for _, seed, seat in sorted(
        (key, seed, seat) for (_, seat), selected in choices.items() for seed, key in selected.items())]


def select(paths, gene, target, requires, per_cell, salt):
    pairs.require(pairs.integer(per_cell) and per_cell > 0, "expected a positive quota per cell")
    pairs.require(isinstance(salt, str) and salt.strip(), "expected a nonempty salt")
    config, ranges, draws = None, set(), {}
    candidates, masks = [], set()
    for header, rows in workers(paths):
        start = header["start_seed"]
        size = header["batch"]["target_games"]
        if rows is None:
            signature = pairs.worker(header)
            pairs.require(config is None or signature == config, "different builds or screen settings")
            config = signature
            groups = prerequisites(header, gene, requires)
            ranges.add((start, size))
            # Some settings may have no completed games in a cut worker.
            masks.update(header.get("victory_mask_games") or ["none"])
            continue
        game = rows[0]["game"]
        seed = start + game
        pairs.require(seed not in draws, f"duplicate original seed {seed}")
        roster = pairs.assignments(header, game, rows)
        draws[seed] = pairs.draw_digest(header, roster)
        mask = "+".join(roster[0][0][2]) or "none"
        pairs.require(mask in (header.get("victory_mask_games") or {"none"}),
                      f"unexpected victory mask {mask}")
        for row in rows:
            seat = row["seat"]
            assignment, bits = roster[seat]
            if row["kind"] != "game" or (target is not None and assignment[1] != target):
                continue
            if all(any(bits[i] == "1" for i in group) for group in groups):
                key = hashlib.sha256(f"{salt}|{seed}|{seat}".encode()).digest()
                candidates.append((key, seed, (mask, seat)))
    pairs.require(draws, "no complete maps")
    windows = sorted(ranges)
    pairs.require(all(start + size <= next_start
                      for (start, size), (next_start, _) in zip(windows, windows[1:])),
                  "overlapping worker ranges")
    settings = json.loads(config)
    cells = [(mask, seat) for mask in sorted(masks) for seat in range(settings["players"])]
    chosen = balanced(candidates, cells, per_cell)
    plan = dict(gene=gene, seats=chosen, binary_sha256=settings["build"]["binary_sha256"],
                selector=dict(target=target, requires=requires, per_cell=per_cell, salt=salt,
                              masks=sorted(masks), maps=len(draws), eligible_seats=len(candidates)),
                workers=[dict(start_seed=s, games=n) for s, n in windows])
    plan["draws_sha256"] = pairs.plan_digest(plan, config, draws)
    return plan


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--original", type=Path, action="append", required=True, help="worker JSONL or JSONL.gz")
    parser.add_argument("--gene", required=True, help="single unversioned gene to flip")
    parser.add_argument("--target", help="assigned victory target, for example culture")
    parser.add_argument("--requires", action="append", default=[], metavar="TAG[,TAG...]",
                        help="at least one enabled tag per group, repeat for multiple groups")
    parser.add_argument("--per-cell", type=int, required=True, help="maps per seat and victory mask")
    parser.add_argument("--salt", required=True, help="fixed label for deterministic sampling")
    args = parser.parse_args(argv)
    try:
        plan = select(args.original, args.gene, args.target, args.requires, args.per_cell, args.salt)
    except (OSError, EOFError, KeyError, TypeError, ValueError, AttributeError) as e:
        parser.error(str(e))
    print(json.dumps(plan, indent=2, sort_keys=True, allow_nan=False))


if __name__ == "__main__":
    main()
