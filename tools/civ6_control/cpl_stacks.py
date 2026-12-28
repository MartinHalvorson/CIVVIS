"""Locate possible Premier stacking issues on the boards an AI actually saw.

Read a native decider's events or a Workshop trial's private exchanges. No
opponent information is pulled from another seat. A snapshot cannot prove an
illegal attack or establish which side clicked first. See docs/CPL_CONDUCT.md.
"""

from __future__ import annotations

import argparse
from collections import defaultdict
import gzip
import json
from pathlib import Path

# Districts.xml:37, Expansion1_Districts_Major.xml:13,
# Expansion2_Districts_Major.xml:8 and KublaiKhan_Vietnam_Districts.xml:21.
BASES = {"DISTRICT_ENCAMPMENT", "DISTRICT_HARBOR", "DISTRICT_IKANDA", "DISTRICT_THANH",
         "DISTRICT_ROYAL_NAVY_DOCKYARD", "DISTRICT_COTHON"}
LAND = {"MELEE", "RECON", "ANTI_CAVALRY", "HEAVY_CAVALRY", "LIGHT_CAVALRY", "RANGED",
        "SIEGE", "GIANT_DEATH_ROBOT", "MONK", "NIHANG", "VAMPIRE"}


def layer(unit):
    kind = (unit.get("class") or "").removeprefix("PROMOTION_CLASS_")
    if kind.startswith("NAVAL_"):
        return "naval"
    if kind in LAND:
        return "land"
    if kind == "SUPPORT":
        return "support"
    if kind in {"APOSTLE", "INQUISITOR"} or unit["kind"] in {
            "UNIT_MISSIONARY", "UNIT_GURU", "UNIT_APOSTLE", "UNIT_INQUISITOR"}:
        return "religious"
    return None


def point(row):
    return row["x"], row["y"]


def close(a, b, wrap):
    """Within three hexes on the game's odd-row offset grid."""
    dy = a[1] - b[1]
    dx = a[0] - a[1] // 2 - b[0] + b[1] // 2
    return abs(dy) <= 3 and any(abs(x) <= 3 and abs(x + dy) <= 3
                                for x in ((dx - wrap, dx, dx + wrap) if wrap else (dx,)))


def groups(state):
    by_tile = defaultdict(list)
    seen = set()
    for unit in state["units"]:
        uid = unit["id"]
        if uid in seen:
            raise ValueError("repeated own unit")
        seen.add(uid)
        if category := layer(unit):
            by_tile[point(unit), category].append(uid)
    return {key: ids for key, ids in by_tile.items() if len(ids) > 1}


def facilities(state):
    for city in state["cities"]:
        yield point(city), "DISTRICT_CITY_CENTER"
        for district in city.get("districts", []):
            if district["type"] in BASES and district.get("complete") is True:
                yield point(district), district["type"]


def threatened(state, wrap):
    military = [point(unit) for other in state["rivals"] + state.get("minors", []) if other.get("at_war") is True
                for unit in other.get("units", []) if layer(unit) in ("land", "naval")]
    return [(pos, kind) for pos, kind in facilities(state) if any(close(pos, foe, wrap) for foe in military)]


def review_opening(state, wrap, active):
    crowded = groups(state)
    result = []
    for (pos, category), ids in sorted(crowded.items()):
        # Bound the review area. Troops on an unrelated front are irrelevant.
        site = sorted((pos != base, kind) for base, kind in active if close(pos, base, wrap))
        if site:
            nearby, kind = site[0]
            result.append(dict(tile=pos, layer=category, units=sorted(ids), facility=kind, on_site=not nearby))
    return result


def recordings(path, trial):
    if not trial:
        with (gzip.open if path.suffix == ".gz" else open)(path, "rb") as stream:
            for line in stream:
                yield "native", json.loads(line)
        return
    # Format written by workshop_benchmark.save_trial. Process each request
    # once, without retaining the full turn stream or using the reply.
    with gzip.open(path, "rb") as stream:
        header = json.loads(stream.readline())
        seats = set()
        total = 0
        for line in stream:
            seat, request, _ = json.loads(line)
            if type(seat) is not int or seat < 0:
                raise ValueError("invalid seat")
            seats.add(seat)
            total += 1
            stamp, *events = map(json.loads, request.splitlines())
            if not events or stamp["seat"] != seat or stamp["format"] != "tsv":
                raise ValueError("inconsistent Workshop header")
            last = events[-1]
            if (last["kind"] != "state" or last["run"] != f"embedded-p{seat}" or
                    (last["turn"], last.get("frame", 0)) != (stamp["turn"], stamp.get("frame", 0)) or
                    any(event.get("kind") == "state" for event in events[:-1])):
                raise ValueError("inconsistent Workshop board")
            for event in events:
                yield seat, event
        if total != header["frames"] or sorted(seats) != sorted(header["seats"]):
            raise ValueError("incomplete Workshop capture")


def review(records, wrap_x):
    widths, latest, active, runs = {}, {}, {}, {}
    findings = []
    finished = set()
    frames = openings = unknown = pressured = 0
    for seat, event in records:
        kind = event.get("kind")
        if kind == "tiles":
            width = event["width"]
            if type(width) is not int or width < 1 or widths.setdefault(seat, width) != width:
                raise ValueError("missing or inconsistent map width")
        # Civ VI can supply the victory snapshot at frame zero of a
        # turn already played. The decider never gets a move from it.
        if kind != "state":
            continue
        if event.get("terminal_snapshot") is True:
            finished.add(seat)
            continue
        if seat in finished:
            raise ValueError("recording restarts after a final scoreboard")
        frames += 1
        turn, frame = event["turn"], event.get("frame", 0)
        if (type(turn) is not int or type(frame) is not int or turn < 0 or frame < 0 or
                runs.setdefault(seat, event["run"]) != event["run"]):
            raise ValueError("inconsistent seat or decision frame")
        prior = latest.get(seat)
        if (prior and (turn, frame) <= prior) or (frame and (not prior or prior != (turn, frame - 1))):
            raise ValueError("a seat must start each turn at frame zero and advance in order")
        latest[seat] = (turn, frame)
        if frame == 0:
            if wrap_x and seat not in widths:
                raise ValueError("need the initial tiles for a wrapping map")
            openings += 1
            unknown += sum(layer(u) is None and max(u.get("combat", 0), u.get("ranged", 0)) > 0
                           for u in event["units"] if not (u.get("class") or "").startswith("PROMOTION_CLASS_AIR_"))
            wrap = widths[seat] if wrap_x else None
            sites = threatened(event, wrap)
            pressured += bool(sites)
            active[seat] = review_opening(event, wrap, sites)
            for item in active[seat]:
                item.update(seat=seat, turn=turn, still_together=None)
                findings.append(item)
        elif active[seat]:
            current = groups(event)
            for item in active[seat]:
                # The latest replan is still a pre-action board. A missing
                # unit or an empty tile is not evidence of a legal move.
                present = current.get((item["tile"], item["layer"]), ())
                item["still_together"] = len(set(item["units"]).intersection(present)) >= 2
    if not openings:
        raise ValueError("no opening boards")
    return dict(frames=frames, openings=openings, threatened=pressured, seats=len(latest), wrap_x=wrap_x,
                unclassified_own_combat=unknown, review=findings)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    source = parser.add_mutually_exclusive_group(required=True)
    source.add_argument("--events", type=Path, help="one native seat's events.jsonl or .jsonl.gz")
    source.add_argument("--trial", type=Path, help="one private --save-benchmark capture")
    parser.add_argument("--wrap-x", action=argparse.BooleanOptionalAction, required=True)
    args = parser.parse_args()
    try:
        report = review(recordings(args.events or args.trial, args.trial is not None), args.wrap_x)
    except (OSError, EOFError, ValueError, TypeError, KeyError, AttributeError) as exc:
        parser.error(f"cannot review these boards ({exc})")
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
