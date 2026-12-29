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

from .cpl_draft import LEADERS, MAPS, require
from .cpl_records import digest

SIM = "civvis-ffa-1"
STUDY = "civvis-ffa-study-1"
CAPTURE = "civvis-ffa-capture-1"
CHECKPOINTS = (30, 50, 80)
METRICS = ("cities", "pop", "raw_prod", "sci", "cul")
CONTEXT = ("mil", "cities_lost", "settlers", "builders", "routes", "met", "plaza", "monuments",
           "ch", "campus", "harbor", "ts", "iz", "techs", "civics", "era_score", "at_war")
ARMS = {"reference", "candidate", "baseline"}


def natural(value):
    return type(value) is int and value >= 0


def identifier(value):
    return isinstance(value, str) and bool(value.strip())


def valid_hash(value):
    return isinstance(value, str) and re.fullmatch("[0-9a-f]{64}", value)


def fingerprint(value):
    data = json.dumps(value, sort_keys=True, separators=(",", ":"), allow_nan=False)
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
        require(row["start_id"] == packet["opening"]["sha256"] and row["rules_id"] == packet["rules"]["sha256"]
                and row["settings"] == rules, "capture differs from the save or rules")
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
    require(isinstance(leaders, list) and len(leaders) == 10 and set(leaders) <= LEADERS
            and leaders[seat] == ref["leader"], "inconsistent leader lineup")
    same = ("format", "map", "seat", "civ", "leader", "leaders", "settings", "start_id", "rules_id")
    if ref["format"] == SIM:
        require(natural(ref["seed"]) and settings["profile"] == "cpl_practice", "invalid simulator setup")
        same += ("seed",)
    for row in arms.values():
        require(all(row[k] == ref[k] for k in same), "inconsistent board, seat or conditions")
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
        require(type(row["orders"]["aborted"]) is bool and type(result["finished"]) is bool
                and natural(result["turn"]) and result["turn"] >= row["samples"][-1]["turn"], "invalid result")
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


def compare(arms):
    samples = {role: {s["turn"]: s for s in row["samples"] if s["turn"] <= CHECKPOINTS[-1]}
               for role, row in arms.items()}
    common = sorted(samples["reference"].keys() & samples["candidate"].keys())
    changes = decision_changes(arms["reference"], arms["candidate"], common[-1])
    first_gap = None
    checkpoints = {}
    for turn in common:
        ref, trial = samples["reference"][turn], samples["candidate"][turn]
        delta = {key: round(trial[key] - ref[key], 5) for key in METRICS}
        behind = [k for k, d in delta.items() if d <= -(1 if k in ("cities", "pop") else max(1, ref[k] * 0.1))]
        if behind and first_gap is None:
            prior = [d for d in changes if d["turn"] < turn]
            first_gap = dict(turn=turn, metrics=behind, delta=delta, preceding=prior[-3:])
        if turn not in CHECKPOINTS:
            continue
        context = {k: round(trial[k] - ref[k], 5) for k in CONTEXT if k in trial and k in ref}
        detail = dict(reference={k: ref[k] for k in METRICS}, delta=delta, context_delta=context)
        if baseline := samples.get("baseline", {}).get(turn):
            detail["deficit_closed"] = {
                k: round(max(0, ref[k] - baseline[k]) - max(0, ref[k] - trial[k]), 5) for k in METRICS}
        checkpoints[turn] = detail
    return dict(first_decision=changes[0] if changes else None, first_gap=first_gap, checkpoints=checkpoints,
                missing=[t for t in CHECKPOINTS if t not in checkpoints], last_common_turn=common[-1])
