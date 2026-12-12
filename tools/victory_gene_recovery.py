"""Reconstruct gene sets from two live summaries or compare paired science_race rows.

Run both on the same binary, with CIVVIS_COMMIT set to its source revision.
Use --strict-arm and check --arm before the games. For a Culture seat pass
--victory culture --stop-at-first-victory. The first winner is the result
even when a Science seat goes on to land its own expedition.

The plan reconstructs reported treatments. Some setters clear another
version's field even when both tags still appear in the report. Repeat
--restore TAG to add a separate trial with one requested version per
family, removing competing names from both the host and deployment lists.
For snapshots from before the forced-version reporting change, use
--resolve-current to compare the sets the supplied binary can seat.
The report keeps the original losses and shows every discrepancy.

    python3 tools/victory_gene_recovery.py plan before.json after.json \
        --binary target/release/science_race --out arms
    python3 tools/victory_gene_recovery.py compare base.jsonl restore.jsonl
"""

from __future__ import annotations

import argparse
import json
import math
import re
import statistics
import subprocess
from functools import lru_cache
from pathlib import Path

import lane_force


SETTINGS = ("commit", "shape", "field", "difficulty", "barbarians", "victories",
            "play_on", "seat")


def read(path: Path) -> dict[int, dict]:
    rows = {}
    with path.open() as stream:
        for line, raw in enumerate(stream, 1):
            row = json.loads(raw)
            seed = row["seed"]
            if seed in rows:
                raise ValueError(f"{path}:{line} duplicates seed {seed}")
            rows[seed] = row
    if not rows:
        raise ValueError(f"{path} has no games")
    return rows


def check(rows: dict[int, dict]) -> tuple[dict, dict]:
    first = next(iter(rows.values()))
    arm = first["arm"]
    settings = {k: first[k] for k in SETTINGS}
    lane = arm["victory"]
    if not settings["commit"]:
        raise ValueError("record CIVVIS_COMMIT for both arms")
    if arm["refused"] or not arm["hash"]:
        raise ValueError(f"unresolved arm {arm['label']}")
    if lane not in ("science", "culture") or lane not in settings["victories"].split(","):
        raise ValueError(f"need Science or Culture and its victory enabled, got {lane}")
    limit = int(settings["shape"].split()[-1])
    for seed, row in rows.items():
        if row["seed"] != seed:
            raise ValueError(f"seed key mismatch at {seed}")
        if row["arm"] != arm or any(row[k] != v for k, v in settings.items()):
            raise ValueError(f"mixed arm or settings at seed {seed}")
        if not 0 <= row["seat"] < len(row["civs"]):
            raise ValueError(f"invalid seat at seed {seed}")
        # A draw or elimination may have no first winner.
        result = row["first_victory"] or {}
        if not result and not row["eliminated"] and row["turn_end"] < limit:
            raise ValueError(f"incomplete game at seed {seed}")
        # A winner settles the win column, but a later landing still needs
        # the rest of the race. A short run would look like a failed flight.
        if (lane == "science" and row["play_on"] and row["finish"] is None
                and not row["eliminated"] and row["turn_end"] < limit):
            raise ValueError(f"incomplete play-on at seed {seed}")
        decision = result["turn"] if result else row["turn_end"]
        if (decision > row["turn_end"]
                or any(t > decision for t in row.get("milestones", {}).values())):
            raise ValueError(f"inconsistent decision timeline at seed {seed}")
        won = result.get("ours", False)
        if (row["won"] != won
                or (result and (result["seat"] == row["seat"]) != won)
                or row["won_science"] != (won and result["victory"] == "science")
                or row["won_culture"] != (won and result["victory"] == "culture")):
            raise ValueError(f"contradictory first victory at seed {seed}")
    return arm, settings


def sign_p(gained: int, lost: int) -> float:
    """Two-sided exact McNemar test conditional on the number of discordant pairs."""
    n = gained + lost
    tail = sum(math.comb(n, i) for i in range(min(gained, lost) + 1))
    return min(1.0, (2 * tail) / (1 << n))


@lru_cache(maxsize=512)
def discordance_interval(count: int, n: int) -> tuple[float, float]:
    """Clopper-Pearson interval for one direction, with 0.05/4 in each tail."""
    # Invert the binomial CDF. Work in logs for large batches and use the
    # smaller count to keep the sum short, including for unanimous outcomes.
    if count > n // 2:
        lo, hi = discordance_interval(n - count, n)
        return 1 - hi, 1 - lo
    log_choose = [math.lgamma(n + 1) - math.lgamma(i + 1) - math.lgamma(n - i + 1)
                  for i in range(count + 1)]

    def invert(k: int, tail: float) -> float:
        lo, hi = 0.0, 1.0
        for _ in range(50):
            p = (lo + hi) / 2
            yes, no = math.log(p), math.log1p(-p)
            cdf = math.fsum(math.exp(log_choose[i] + i * yes + (n - i) * no)
                            for i in range(k + 1))
            if cdf > tail:
                lo = p
            else:
                hi = p
        return (lo + hi) / 2

    return (invert(count - 1, 0.9875) if count else 0.0, invert(count, 0.0125))


def binary(pairs: list[tuple[bool, bool]]) -> dict:
    gained = sum(b and not a for a, b in pairs)
    lost = sum(a and not b for a, b in pairs)
    # A map can gain, lose or tie. Simultaneous bounds on the two discordant
    # probabilities give a conservative 95% interval for their difference,
    # including when all games tied. The sign test above is still the test.
    gl, gh = discordance_interval(gained, len(pairs))
    ll, lh = discordance_interval(lost, len(pairs))
    return dict(base=sum(a for a, _ in pairs), trial=sum(b for _, b in pairs),
                delta_pp=100 * (gained - lost) / len(pairs), gained=gained, lost=lost,
                conservative_ci95_pp=[100 * (gl - lh), 100 * (gh - ll)],
                exact_p=sign_p(gained, lost))


def paired(pairs: list[tuple[float, float]]) -> dict:
    """Mean difference and a descriptive paired normal interval."""
    diff = [b - a for a, b in pairs]
    if not diff:
        return {"n": 0}
    delta = statistics.fmean(diff)
    ci = None
    if len(diff) > 1:
        half = 1.96 * statistics.stdev(diff) / math.sqrt(len(diff))
        ci = [delta - half, delta + half]
    return dict(n=len(diff), base=statistics.fmean(a for a, _ in pairs),
                trial=statistics.fmean(b for _, b in pairs), delta=delta, ci95=ci)


def measurements(row: dict) -> dict:
    """Only count a fixed turn reached alive and before or at the decision."""
    lane = row["arm"]["victory"]
    result = row["first_victory"]
    out = {}
    if lane == "science" and row["play_on"]:
        # Retain unfinished flights and eliminated seats, including early losses.
        limit = int(row["shape"].split()[-1])
        out["landing_capped"] = min(row["finish"] or limit + 1, limit + 1)
    if lane == "culture" and result:
        out["tourist_pct_at_decision"] = result["our_culture"]["percent"]
        if "targeted_tourism" in result["our_culture"]:
            out["targeted_tourism"] = result["our_culture"]["targeted_tourism"]
    for turn in ("100", "150"):
        if turn not in row["marks"] or (result and int(turn) > result["turn"]):
            continue
        mark = row["marks"][turn][row["seat"]]
        if not mark["alive"]:
            continue
        fields = (("science", "techs", "campuses") if lane == "science"
                  else ("culture", "tourism", "theaters", "faith"))
        for key in ("cities", "pop", "production", *fields):
            out[f"{key}_{turn}"] = mark[key]
        if lane == "culture":
            for key in ("tourists", "target", "percent"):
                out[f"{key}_{turn}"] = mark["culture_race"][key]
    return out


def compare(base: dict[int, dict], trial: dict[int, dict]) -> dict:
    """Compare all games. Refuse a silent intersection or a change of opponents."""
    if not base or base.keys() != trial.keys():
        raise ValueError("need the same nonempty seed set on both sides")
    a, settings = check(base)
    b, other = check(trial)
    if settings != other or a["victory"] != b["victory"]:
        raise ValueError("revision, table or target differs between arms")
    if a["hash"] == b["hash"]:
        raise ValueError("the two arms report identical treatments")
    pairs = [(base[s], trial[s]) for s in sorted(base)]
    for left, right in pairs:
        if left["civs"] != right["civs"]:
            raise ValueError(f"civilizations differ at seed {left['seed']}")
    outcomes = {key: binary([(x[key], y[key]) for x, y in pairs])
                for key in ("won_" + a["victory"], "won")}
    if all(not r["first_victory"] or "our_alive" in r["first_victory"]
           for pair in pairs for r in pair):
        def survived(row):
            if row["first_victory"]:
                return row["first_victory"]["our_alive"]
            return not row["eliminated"]

        outcomes["survived_decision"] = binary([(survived(x), survived(y)) for x, y in pairs])
    # Every map stays in the denominator, even when a seat was eliminated
    # or the race was decided before the deadline.
    if all("milestones" in row for pair in pairs for row in pair):
        goals = ({"humanism": 100, "cold_war": 145, "targeted_tourism": 155}
                 if a["victory"] == "culture" else {"chemistry": 140, "rocketry": 150})
        for milestone, turn in goals.items():
            outcomes[f"{milestone}_by_{turn}"] = binary([
                (x["milestones"].get(milestone, math.inf) <= turn,
                 y["milestones"].get(milestone, math.inf) <= turn) for x, y in pairs])
    measures = [(measurements(x), measurements(y)) for x, y in pairs]
    fields = sorted({k for pair in measures for values in pair for k in values})
    metrics = {k: paired([(x[k], y[k]) for x, y in measures if k in x and k in y])
               for k in fields}
    return dict(n=len(pairs), base=a, trial=b, settings=settings, outcomes=outcomes, metrics=metrics)


def historical(summary: dict, defaults: set[str]) -> tuple[list[str], list[str]]:
    """Keep the recorded force order. Cover changes to the defaults on both sides."""
    genome = summary["genome_treatments"]
    targets = set(genome["treatments"])
    if not targets:
        raise ValueError("empty historical treatment list")
    forced = [t for t in genome["forced"] if t in targets]
    extra = [t for t in genome["treatments"] if t not in defaults and t not in forced]
    return extra + forced, sorted(defaults - targets)


def replacements(current: list[str], defaults: set[str], requested: set[str]):
    """Make the choice of version explicit, including any deployed sibling."""
    if any(not re.fullmatch(r"[a-z0-9]+(?:-[a-z0-9]+)*", t) for t in requested):
        raise ValueError("each --restore takes one gene name")
    families = {lane_force.family(t) for t in requested}
    if len(families) != len(requested):
        raise ValueError("request at most one version per family")
    others = {t for t in defaults | set(current)
              if lane_force.family(t) in families and t not in requested}
    keep = [t for t in current if t not in others]
    return keep + sorted(requested - set(keep)), sorted(defaults & others)


def plan(binary: Path, output: Path, snapshots: dict[str, dict],
         restore: tuple[str, ...] = (), *, resolve_current: bool = False) -> dict:
    """Write inputs for one offline comparison and check what the decider reports."""
    lane = snapshots["pre"]["victory_target"]
    if lane not in ("science", "culture") or any(
            r["victory_target"] != lane for r in snapshots.values()):
        raise ValueError("need summaries for the same Science or Culture target")
    output.mkdir(parents=True, exist_ok=False)
    resolved = {}

    def arm(name, add=(), remove=()):
        directory = output / name
        directory.mkdir()
        command = [str(binary), "--strict-arm", "--victory", lane, "--label", name]
        for option, tags in (("with", add), ("without", remove)):
            if tags:
                path = directory / (option + ".txt")
                path.write_text("\n".join(tags) + "\n")
                command.extend(["--" + option, str(path)])
        manifest = json.loads(subprocess.check_output([*command, "--arm"]))
        active = set(manifest["active"])
        if manifest["refused"] or len(active) != manifest["treatments"]:
            raise ValueError(f"unresolved arm {name}")
        (directory / "arm.json").write_text(json.dumps(manifest, indent=2) + "\n")
        resolved[name] = manifest["hash"]
        return active

    defaults = arm("deployment")
    common = lane_force.parse((lane_force.LANE_FORCE_DIR.parent / "live-force-on.txt").read_text())
    current = common + lane_force.additions(lane_force.read(lane), common)[0]
    base = arm("base", current)
    observed, recorded, differences = {}, {}, {}
    for name, summary in snapshots.items():
        expected = set(summary["genome_treatments"]["treatments"])
        found = arm(name, *historical(summary, defaults))
        if found != expected:
            if not resolve_current:
                raise ValueError(f"{name} cannot be reconstructed on this build, "
                                 f"only in snapshot {sorted(expected - found)}, "
                                 f"only on build {sorted(found - expected)}. "
                                 "Use --resolve-current to compare the build's resolved sets.")
            differences[name] = dict(snapshot_only=sorted(expected - found),
                                     build_only=sorted(found - expected))
        recorded[name] = expected
        observed[name] = found

    dropped = observed["pre"] - observed["post"]
    missing = dropped - base
    # A tag explicitly requested but missing from the reported set can be
    # shadowed by a later forced sibling. If the old seat actually played
    # both, replay its order. A setter can clear a sibling in one direction.
    shadowed = {lane_force.family(tag) for tag in current if tag in missing}
    joint = shadowed & {lane_force.family(tag) for tag in dropped & base}
    keep = [tag for tag in current if lane_force.family(tag) not in shadowed
            or (tag in missing and lane_force.family(tag) not in joint)]
    original, _ = historical(snapshots["pre"], defaults)
    keep.extend(tag for tag in original if tag in dropped and lane_force.family(tag) in joint)
    full = arm("full", keep + sorted(missing - set(keep)))
    if dropped - full:
        raise ValueError(f"unrestored treatments {sorted(dropped - full)}")
    withdraw = arm("withdraw", [t for t in current if t not in dropped],
                   sorted(defaults & dropped))
    if dropped & withdraw:
        raise ValueError(f"still present after withdrawal {sorted(dropped & withdraw)}")
    report = dict(target=lane, hashes=resolved, dropped=sorted(dropped),
                  already_present=len(dropped & base), missing=sorted(missing),
                  displaced=sorted(base - full), fallback=sorted(withdraw - base))
    if resolve_current:
        report["resolution"] = dict(recorded_dropped=sorted(recorded["pre"] - recorded["post"]),
                                    differences=differences)
    if restore:
        requested = set(restore)
        chosen = arm("selected", *replacements(current, defaults, requested))
        siblings = {lane_force.family(t) for t in requested}
        found = {t for t in chosen if lane_force.family(t) in siblings}
        if found != requested:
            raise ValueError(f"selected versions could not be isolated, got {sorted(found)}")
        report["selected"] = dict(requested=sorted(requested), added=sorted(chosen - base),
                                  displaced=sorted(base - chosen))
    return report


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    modes = parser.add_subparsers(dest="operation", required=True)
    games = modes.add_parser("compare", help="compare paired game files")
    games.add_argument("base", type=Path)
    games.add_argument("trial", type=Path)
    arms = modes.add_parser("plan", help="reconstruct arms from live summary.json snapshots")
    arms.add_argument("pre", type=Path)
    arms.add_argument("post", type=Path)
    arms.add_argument("--middle", type=Path)
    arms.add_argument("--restore", action="append", default=[], metavar="TAG",
                      help="also test this version in place of siblings, repeatable")
    arms.add_argument("--resolve-current", action="store_true",
                      help="compare build-resolved sets and report deviations from the snapshots")
    arms.add_argument("--binary", type=Path, required=True)
    arms.add_argument("--out", type=Path, required=True, help="new offline directory")
    args = parser.parse_args()
    try:
        if args.operation == "plan":
            snapshots = {k: json.loads(path.read_bytes()) for k in ("pre", "middle", "post")
                         if (path := getattr(args, k))}
            report = plan(args.binary, args.out, snapshots, tuple(args.restore),
                          resolve_current=args.resolve_current)
        else:
            report = compare(read(args.base), read(args.trial))
        print(json.dumps(report, indent=2, allow_nan=False))
    except (IndexError, KeyError, TypeError, ValueError, OSError, subprocess.CalledProcessError) as exc:
        parser.error(str(exc))


if __name__ == "__main__":
    main()
