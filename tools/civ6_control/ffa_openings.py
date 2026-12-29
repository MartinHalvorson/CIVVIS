"""Review private, same-start FFA captures after play. See docs/CPL_FFA_OPENINGS.md."""

from __future__ import annotations

import argparse
import hashlib
import json
import math
import re
from collections import Counter, defaultdict
from pathlib import Path
from statistics import median

from .cpl_draft import CIVILIZATIONS, LEADERS, MAPS, require
from .cpl_records import digest

SIM = "civvis-ffa-1"
STUDY = "civvis-ffa-study-1"
CAPTURE = "civvis-ffa-capture-1"
CHECKPOINTS = (30, 50, 80)
METRICS = ("cities", "pop", "raw_prod", "sci", "cul")
CONTEXT = ("mil", "cities_lost", "units_lost_to_majors", "settlers", "builders", "builder_charges",
           "routes", "cap", "met", "plaza", "monuments", "ch", "campus", "harbor", "ts", "iz",
           "techs", "civics", "era_score", "at_war", "friends", "happy", "luxuries", "imports",
           "trades", "swaps")
COUNTS = ("forced", "dropped", "unplanned_seats", "lost_seats")
ARMS = {"reference", "candidate", "baseline"}


def natural(value):
    return type(value) is int and value >= 0


def identifier(value):
    return isinstance(value, str) and bool(value.strip())


def valid_hash(value):
    return isinstance(value, str) and re.fullmatch("[0-9a-f]{64}", value)


def fingerprint(value):
    data = json.dumps(value, sort_keys=True, separators=(",", ":"), allow_nan=False, ensure_ascii=False)
    return hashlib.sha256(data.encode()).hexdigest()


def unique_fields(items):
    record = dict(items)
    require(len(record) == len(items), "duplicate JSON field")
    return record


def decode(data):
    record = json.loads(data, object_pairs_hook=unique_fields)
    require(isinstance(record, dict), "expected a JSON object")
    return record


def evidence(root, receipt):
    """Only read local, nonempty regular files beneath the receipt directory."""
    name = receipt["file"]
    require(identifier(name) and not Path(name).is_absolute(), "expected a relative evidence file")
    path = root / name
    require(path.resolve().is_relative_to(root.resolve()) and not path.is_symlink() and path.is_file()
            and path.stat().st_size, "missing or invalid private evidence")
    require(digest(path) == receipt["sha256"], "private evidence digest mismatch")
    return path


def study(root, packet):
    """A human comparison needs its own captures, rules readback and untouched save."""
    keys = ["opening", "rules", "consent"]
    if "skill" in packet:
        keys.append("skill")
    files = {key: evidence(root, packet[key]) for key in keys}
    hashes = {packet[key]["sha256"] for key in keys}
    require(len(hashes) == len(keys), "reused evidence")
    rules = decode(files["rules"].read_bytes())
    require(packet["scope"] == "private-ffa-opening-review" and identifier(packet["participant"]),
            "missing private review permission")
    kind = "human_with_ffa_skill_file" if "skill" in files else "human_with_consent_file"
    captures = {}
    for receipt in packet["captures"]:
        row = decode(evidence(root, receipt).read_bytes())
        arm = row["arm"]
        require(arm in ARMS and arm not in captures and row["format"] == CAPTURE, "invalid private capture")
        require(receipt["sha256"] not in hashes, "reused capture evidence")
        require(row["start_id"] == packet["opening"]["sha256"] and row["rules_id"] == packet["rules"]["sha256"]
                and fingerprint(row["settings"]) == fingerprint(rules), "capture differs from the save or rules")
        if arm == "reference":
            require(row["pilot"] == "human" and row["agent"] == packet["participant"],
                    "human reference differs from the private receipt")
        else:
            require(row["pilot"] == "controller", "expected controller comparison")
        captures[arm] = row
    require(captures, "empty study")
    return kind, captures


def read_runs(paths):
    """Accept complete JSON objects or the simulator's per-arm JSON Lines."""
    simulations = defaultdict(dict)
    studies = []
    for path in paths:
        text = path.read_text(encoding="utf-8")
        require(text.strip(), "empty run file")
        try:
            rows = [decode(text)]
        except json.JSONDecodeError:
            rows = [decode(line) for line in text.splitlines() if line.strip()]
        for row in rows:
            if row["format"] == STUDY:
                studies.append(study(path.parent, row))
                continue
            require(row["format"] == SIM, "unsupported trace format")
            group = simulations[row["start_id"], row["rules_id"], row["settings"].get("refuse")]
            arm = row["arm"]
            require(arm in ARMS and arm not in group, "unexpected or repeated arm for this board")
            group[arm] = row
    studies.extend(("simulator_control", arms) for arms in simulations.values())
    seen = set()
    for kind, arms in studies:
        require({"reference", "candidate"} <= arms.keys(), "missing reference or candidate on this start")
        check_pair(arms)
        ref = arms["reference"]
        key = ref["start_id"], ref["rules_id"], ref["settings"].get("refuse")
        require(key not in seen, "duplicate board")
        seen.add(key)
    require(studies, "no pairs")
    return studies


def check_pair(arms):
    ref = arms["reference"]
    seat = ref["seat"]
    require(natural(seat) and seat < 10, "invalid focal seat")
    require(valid_hash(ref["start_id"]) and valid_hash(ref["rules_id"]), "expected full opening and rules digests")
    settings = ref["settings"]
    require(settings["terms"] == "cpl-ffa" and settings["observation"] == "player"
            and settings["teams"] is False and settings["majors"] == 10 and settings["speed"] == "online"
            and settings["turn_structure"] == "simultaneous" and settings["difficulty"] == "prince"
            and settings["bonuses"] == {str(i): 0 for i in range(10)}
            and settings.get("refuse") in (None, "pacts", "luxuries", "both"), "expected fair FFA settings")
    require(settings["map"] == ref["map"] and ref["map"] in (*MAPS, "highlands"), "unrecognized map")
    require(identifier(ref["civ"]) and ref["leader"] in LEADERS, "invalid focal identity")
    leaders = ref["leaders"]
    require(isinstance(leaders, list) and len(leaders) == len(set(leaders)) == 10 and all(k in LEADERS for k in leaders)
            and leaders[seat] == ref["leader"], "inconsistent leader lineup")
    same = ("format", "map", "seat", "civ", "leader", "leaders", "settings", "start_id", "rules_id")
    if ref["format"] == SIM:
        require(natural(ref["seed"]) and settings["profile"] == "cpl_practice", "invalid simulator setup")
        require(len({CIVILIZATIONS[k] for k in leaders}) == 10, "duplicate simulator civilization")
        same += ("seed",)
    for row in arms.values():
        require(natural(row["seat"]) and all(row[k] == ref[k] for k in same),
                "inconsistent board, seat or conditions")
        if row["format"] == SIM:
            require(natural(row["seed"]) and row["rules_id"] == fingerprint(row["settings"]),
                    "simulator settings digest mismatch")
        roster = row["roster"]
        require(isinstance(roster, list) and len(roster) == 10 and all(map(identifier, roster))
                and roster[seat] == row["agent"]
                and all(roster[i] == ref["roster"][i] for i in range(10) if i != seat), "opponents changed")
        validate_turns(row)
        require(row["samples"][0] == ref["samples"][0], "different opening observations")


def validate_turns(row):
    previous = 0
    require(row["samples"] and row["samples"][0]["turn"] == 1, "missing turn-one observation")
    for sample in row["samples"]:
        turn = sample["turn"]
        require(natural(turn) and turn > previous, "observations must increase strictly")
        previous = turn
        for key in (*METRICS, *CONTEXT):
            if key in CONTEXT and key not in sample:
                continue
            value = sample[key]
            require(type(value) in (int, float) and math.isfinite(value) and value >= 0, "invalid economy sample")
            if key in ("cities", "pop"):
                require(natural(value), "fractional city or population count")
    previous = 1
    require(isinstance(row["decisions"], list), "invalid decision trace")
    for action in row["decisions"]:
        require(natural(action["turn"]) and action["turn"] >= previous and identifier(action["kind"])
                and identifier(action["choice"]), "invalid or unordered decision")
        previous = action["turn"]
    if row["format"] == SIM:
        result = row["result"]
        require(all(natural(row["orders"].get(k, 0)) for k in COUNTS), "invalid order diagnostics")
        require(type(row["orders"]["aborted"]) is bool and type(result["finished"]) is bool
                and natural(result["turn"]) and result["turn"] >= max(previous, row["samples"][-1]["turn"]),
                "invalid result")
        if result["finished"]:
            winner = result["winner"]
            require(natural(winner) and winner < 10 and result["first"] is (winner == row["seat"]),
                    "invalid winner or first-place flag")
        else:
            require(result["winner"] is None and result["first"] is None, "unfinished game claims a finish")


def decision_changes(reference, candidate, before):
    """Ignore ordering of independent decisions on a simultaneous turn."""
    def index(row):
        choices = defaultdict(Counter)
        for action in row["decisions"]:
            if action["turn"] < before:
                choices[action["turn"], action["kind"]][action["choice"]] += 1
        return choices

    left, right = index(reference), index(candidate)
    changes = []
    for turn, kind in sorted(left.keys() | right.keys()):
        a, b = left[turn, kind], right[turn, kind]
        if a != b:
            changes.append(dict(turn=turn, kind=kind, reference_only=sorted((a - b).elements()),
                                candidate_only=sorted((b - a).elements())))
    return changes


def town_index(row):
    """Reconcile own-city observations with seat totals before attributing production."""
    if "towns" not in row:
        return None
    by_turn = {s["turn"]: {} for s in row["samples"]}
    for town in row["towns"]:
        pos, turn, prod = tuple(town["pos"]), town["turn"], town["production"]
        require(len(pos) == 2 and all(type(n) is int for n in pos) and turn in by_turn
                and pos not in by_turn[turn] and natural(town["pop"])
                and type(prod) in (float, int) and math.isfinite(prod), "bad or duplicate city observation")
        by_turn[turn][pos] = town
    for sample in row["samples"]:
        towns = by_turn[sample["turn"]].values()
        require(len(towns) == sample["cities"] and sum(t["pop"] for t in towns) == sample["pop"]
                and math.isclose(sum(t["production"] for t in towns), sample["raw_prod"],
                                 rel_tol=1e-5, abs_tol=1e-4), "city observations disagree with seat totals")
    return by_turn


def site_delta(left, right):
    """Separate sites in common from founding, relocation, capture and loss."""
    shared = left.keys() & right.keys()
    unmatched = sorted(left.keys() ^ right.keys())
    common = {p: right[p]["production"] - left[p]["production"] for p in shared}
    changes = sorted((value, p) for p, value in common.items() if value < 0)
    return dict(common_sites=len(shared), reference_only=len(left) - len(shared),
                candidate_only=len(right) - len(shared), common_production=round(sum(common.values()), 5),
                unmatched_production=round(sum(right[p]["production"] if p in right else -left[p]["production"]
                                               for p in unmatched), 5),
                largest_common_drops=[dict(pos=p, production=round(d, 5), pop=right[p]["pop"] - left[p]["pop"],
                                           reference_build=left[p].get("building"),
                                           candidate_build=right[p].get("building")) for d, p in changes[:3]])


def milestones(arms, horizon):
    rows = [arms[k] for k in ("reference", "candidate")]
    if not all("milestones" in row for row in rows):
        return None
    left, right = [row["milestones"] for row in rows]
    require(all(natural(t) and t > 0 for t in (*left.values(), *right.values())), "invalid milestone")
    out = {}
    for key in sorted(left.keys() | right.keys()):
        a, b = (m[key] if key in m and m[key] <= horizon else None for m in (left, right))
        if a != b:
            out[key] = dict(reference=a, candidate=b, delay=b - a if a and b else None)
    return out


def compare(arms):
    samples = {role: {s["turn"]: s for s in row["samples"] if s["turn"] <= CHECKPOINTS[-1]}
               for role, row in arms.items()}
    common = sorted(samples["reference"].keys() & samples["candidate"].keys())
    changes = decision_changes(arms["reference"], arms["candidate"], common[-1])
    first_choices = {}
    for change in changes:
        first_choices.setdefault(change["kind"], change)
    towns = {arm: town_index(row) for arm, row in arms.items()}
    left, right = towns["reference"], towns["candidate"]
    first_gap = None
    checkpoints = {}
    for turn in common:
        ref, trial = samples["reference"][turn], samples["candidate"][turn]
        delta = {key: round(trial[key] - ref[key], 5) for key in METRICS}
        context = {k: round(trial[k] - ref[k], 5) for k in CONTEXT if k in trial and k in ref}
        sites = site_delta(left[turn], right[turn]) if left is not None and right is not None else None
        behind = [k for k, d in delta.items() if d <= -1 and (k in ("cities", "pop") or -10 * d >= ref[k])]
        if behind and first_gap is None:
            prior = [d for d in changes if d["turn"] < turn]
            first_by_kind = {k: d["turn"] for k, d in first_choices.items() if d["turn"] < turn}
            first_gap = dict(turn=turn, metrics=behind, delta=delta, context_delta=context,
                             first_change_turns=first_by_kind, preceding=prior[-3:], sites=sites)
        if turn not in CHECKPOINTS:
            continue
        detail = dict(reference={k: ref[k] for k in METRICS}, delta=delta, context_delta=context, sites=sites)
        if baseline := samples.get("baseline", {}).get(turn):
            detail["baseline_delta"] = {k: round(baseline[k] - ref[k], 5) for k in METRICS}
            detail["deficit_closed"] = {
                k: round(max(0, ref[k] - baseline[k]) - max(0, ref[k] - trial[k]), 5) for k in METRICS}
        checkpoints[turn] = detail
    return dict(first_decision=changes[0] if changes else None, first_gap=first_gap, checkpoints=checkpoints,
                first_by_kind=first_choices, milestone_changes=milestones(arms, common[-1]),
                missing=[t for t in CHECKPOINTS if t not in checkpoints], last_common_turn=common[-1])


def clock_check(arms):
    """Turn 80 is sampled before orders, so the measured window ends with turn 79."""
    if not all("clock" in row for row in arms.values()):
        return "unmeasured"
    budgets, totals = {}, {}
    late = missed = False
    for arm, row in arms.items():
        budgets[arm] = []
        totals[arm] = 0
        for turn, timing in enumerate(row["clock"], 1):
            elapsed, limit, mistakes = (timing[k] for k in ("elapsed_ms", "limit_ms", "missed_defenses"))
            require(timing["turn"] == turn and natural(elapsed) and natural(limit) and limit > 0
                    and natural(mistakes), "invalid timing receipt")
            budgets[arm].append(limit)
            totals[arm] += elapsed
            late |= elapsed > limit
            missed |= arm == "candidate" and mistakes > 0
    if any(len(b) != CHECKPOINTS[-1] - 1 or b != budgets["reference"] for b in budgets.values()):
        return "incomplete_or_unequal_limits"
    if late or missed:
        return "over_budget" if late else "missed_defense"
    if "baseline" not in arms:
        return "within_limits"
    return "matched" if totals["candidate"] <= totals["baseline"] else "slower_than_baseline"


def outcome(arms):
    if arms["reference"]["format"] != SIM:
        return "opening_only"
    if any(row["orders"]["aborted"] for row in arms.values()):
        return "aborted"
    if not all(row["result"]["finished"] for row in arms.values()):
        return "partial"
    before, after = (arms[arm]["result"]["first"] for arm in ("reference", "candidate"))
    if before == after:
        return "both_first" if before else "neither_first"
    return "gained_first" if after else "lost_first"


def review(kind, arms):
    ref = arms["reference"]
    agents = {arm: row["agent"] for arm, row in arms.items()}
    condition = dict(reference_kind=kind, map=ref["map"], leader=ref["leader"], seat=ref["seat"],
                     refuse=ref["settings"].get("refuse"),
                     cohort=fingerprint([kind, ref["rules_id"], ref["settings"], ref["leaders"],
                                         ref["seat"], ref["roster"], agents]))
    if ref["format"] == SIM:
        condition["agents"] = agents
    case = compare(arms)
    case.update(condition=condition, outcome=outcome(arms), clock=clock_check(arms))
    case["identical_trace"] = all(ref.get(k) == arms["candidate"].get(k)
                                  for k in ("samples", "decisions", "towns", "milestones"))
    case["order_counts"] = {
        arm: {k: row["orders"].get(k, 0) for k in COUNTS}
        for arm, row in arms.items() if row["format"] == SIM}
    closed = [value for window in case["checkpoints"].values()
              for value in window.get("deficit_closed", {}).values()]
    eligible = (case["clock"] == "matched" and case["outcome"] != "aborted"
                and len(closed) == len(CHECKPOINTS) * len(METRICS))
    case["narrowed_without_widening"] = min(closed) >= 0 and max(closed) > 0 if eligible else None
    return case


def summarize(cases):
    outcomes = Counter(case["outcome"] for case in cases)
    scored = sum(outcomes[key] for key in ("both_first", "neither_first", "gained_first", "lost_first"))
    valid = [case for case in cases if case["outcome"] != "aborted"]
    windows = {}
    for turn in CHECKPOINTS:
        rows = [c["checkpoints"][turn] for c in valid if turn in c["checkpoints"]]
        if rows:
            windows[turn] = dict(pairs=len(rows),
                                 median_delta={k: median(row["delta"][k] for row in rows) for k in METRICS})
            sites = [r["sites"] for r in rows if r["sites"]]
            if sites:
                windows[turn]["site_pairs"] = len(sites)
                windows[turn]["median_site_delta"] = {
                    k: median(s[k] for s in sites) for k in ("common_production", "unmatched_production")}
    return dict(condition=cases[0]["condition"], pairs=len(cases), outcomes=outcomes, scored=scored,
                net_firsts=outcomes["gained_first"] - outcomes["lost_first"] if scored else None,
                identical_traces=sum(c["identical_trace"] for c in valid),
                checkpoints=windows, first_gap_counts=Counter(k for c in valid if c["first_gap"]
                                                            for k in c["first_gap"]["metrics"]),
                preceding_change_counts=Counter(k for c in valid if c["first_gap"]
                                                for k in c["first_gap"]["first_change_turns"]),
                clock_checks=Counter(c["clock"] for c in valid),
                measured_triples=sum(c["narrowed_without_widening"] is not None for c in valid),
                narrowed_without_widening=sum(c["narrowed_without_widening"] is True for c in valid))


def check_holdout(studies, path, expected):
    """Reject post-hoc substitutions, missing cases and overlap with submitted development traces."""
    require(valid_hash(expected) and digest(path) == expected, "holdout plan digest mismatch")
    plan = decode(path.read_bytes())
    require(plan["format"] == "civvis-ffa-holdout-1", "unknown holdout plan")
    training = read_runs([evidence(path.parent, file) for file in plan["development"]])
    reserved = plan["cases"]
    require(isinstance(reserved, list) and len(reserved) == len(studies), "incomplete holdout")
    maps, leaders, starts, seeds = set(), set(), set(), set()
    for _, arms in training:
        ref = arms["reference"]
        maps.add(ref["map"])
        leaders.update(ref["leaders"])
        starts.add(ref["start_id"])
        if ref["format"] == SIM:
            seeds.add(ref["seed"])
    actual = []
    for _, arms in studies:
        ref = arms["reference"]
        require(ref["map"] not in maps and ref["leader"] not in leaders, "development map or leader reused")
        require(ref["start_id"] not in starts, "repeated or exposed holdout board")
        starts.add(ref["start_id"])
        key = "seed" if ref["format"] == SIM else "start_id"
        if key == "seed":
            require(ref[key] not in seeds, "repeated or exposed holdout seed")
            seeds.add(ref[key])
        case = {k: ref[k] for k in ("map", "leader", "seat", key, "rules_id", "leaders", "roster")}
        case.update(refuse=ref["settings"].get("refuse"), agents={arm: row["agent"] for arm, row in arms.items()})
        actual.append(case)
    require(Counter(map(fingerprint, actual)) == Counter(map(fingerprint, reserved)), "unplanned holdout case")


def report(paths, *, holdout=None, expect=None, summary=False):
    require(bool(holdout) == bool(expect), "supply --holdout and --expect together")
    studies = read_runs(paths)
    if holdout:
        check_holdout(studies, holdout, expect)
    cases = [review(kind, arms) for kind, arms in studies]
    groups = defaultdict(list)
    for case in cases:
        groups[case["condition"]["cohort"]].append(case)
    result = dict(split="declared_holdout" if holdout else "development", pairs=len(cases),
                  cohorts=[summarize(group) for group in groups.values()])
    if not summary:
        result["cases"] = cases
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("runs", nargs="+", type=Path, help="private simulator JSONL or human study packet")
    parser.add_argument("--summary", action="store_true", help="omit case-level decisions")
    parser.add_argument("--holdout", type=Path, help="private plan of reserved starts")
    parser.add_argument("--expect", help="independently recorded SHA-256 of the plan")
    args = parser.parse_args()
    try:
        result = report(args.runs, holdout=args.holdout, expect=args.expect, summary=args.summary)
        print(json.dumps(result, indent=2, sort_keys=True, allow_nan=False))
    except (KeyError, TypeError, ValueError, OSError, IndexError, AttributeError, OverflowError) as exc:
        parser.error(f"invalid FFA evidence ({exc})")


if __name__ == "__main__":
    main()
