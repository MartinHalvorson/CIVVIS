#!/usr/bin/env python3
"""How often does a Hot Seat player lose a city soon after a war starts?

    python3 tools/hotseat_early_wars.py RUN_DIRECTORY [RUN_DIRECTORY ...]
    python3 tools/hotseat_early_wars.py --rows RUN_DIRECTORY

Supply separate games, each with config.json and <tag>-pN/events.jsonl logs.
Use the stock wrapping maps. The report counts observed peace-to-war changes
on turns 12 through 110 against major players outside the controlled seats.
It excludes our own logged declarations. An observation does not prove who
declared or who took a city. Two fronts can share the same loss.

Freeze the player's last view on the previous turn. Pick the city nearest
the rival's visible combat units, breaking ties by city ID. If there are
none, use the rival's visible cities. Without either, leave the front
unknown. Count both this city's loss and the loss of any prewar city from
the first turn at war through 20 turns later. A loss means the city ID
left the seat's holdings, for any reason. Retain incomplete follow-up
separately. These descriptive counts cannot establish the effect of walls.
"""

from __future__ import annotations

import argparse
import json
import sys
from collections import defaultdict
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from rhai_war_fit import WIDTH, hexdist  # noqa: E402

FIRST, LAST, FOLLOW = 12, 110, 20


def position(item):
    if isinstance(item, dict) and all(isinstance(item.get(k), int) for k in ("x", "y")):
        return item["x"], item["y"]
    return None


def fighters(units):
    return [pos for u in units or [] if (pos := position(u))
            and (u.get("combat") or u.get("ranged")) and not u.get("embarked")]


def exposure(before, rival, width):
    """All predictors come from the same prewar frame, even when a city falls immediately."""
    ours = {c["id"]: pos for c in before["cities"] if (pos := position(c))}
    enemies = fighters(rival.get("units"))
    bases = [pos for c in rival.get("cities") or [] if (pos := position(c))]
    points = enemies or bases
    nearby = sum(any(hexdist(p, c, width) <= 3 for c in ours.values()) for p in enemies)
    row = dict(front=None, basis="unknown", walls=None, nearby=nearby, guards=None)
    if ours and points:
        front = min(ours, key=lambda i: (min(hexdist(ours[i], p, width) for p in points), i))
        city = next(c for c in before["cities"] if c["id"] == front)
        capacity = city.get("max_wall_damage")
        row.update(front=front, basis="unit" if enemies else "city",
                   walls=None if capacity is None else capacity > 0,
                   guards=sum(hexdist(p, ours[front], width) <= 2
                              for p in fighters(before.get("units"))))
    power, other = before.get("military"), rival.get("military")
    row["power_ratio"] = other / power if power and other is not None else None
    return row


def outcome(frames, turn, cities):
    """Only score survival after observing the full window. Keep an observed loss across a gap."""
    missing, gone = False, set()
    for t in range(turn, turn + FOLLOW + 1):
        if t not in frames:
            missing = True
            continue
        gone.update(cities.difference(c["id"] for c in frames[t]["cities"]))
    return gone, missing


def openings(events, controlled, width):
    frames, orders = {}, set()
    for event in events:
        t = event.get("turn")
        if t is None or not FIRST - 1 <= t <= LAST + FOLLOW:
            continue
        if event["kind"] == "war":
            orders.add((t, event["target"]))
        elif event["kind"] == "state" and isinstance(event.get("cities"), list):
            frames[t] = event
    for turn in range(FIRST, LAST + 1):
        before, now = frames.get(turn - 1), frames.get(turn)
        if not before or not now or not before["cities"]:
            continue
        peace = {r["player"]: r for r in before["rivals"] if r.get("at_war") is False}
        for rival in now["rivals"]:
            player = rival["player"]
            if player in controlled or player not in peace or not rival.get("at_war"):
                continue
            if (turn - 1, player) in orders or (turn, player) in orders:
                continue
            row = exposure(before, peace[player], width)
            gone, gap = outcome(frames, turn, {c["id"] for c in before["cities"]})
            front = row["front"]
            yield dict(row, turn=turn, rival=player, gap=gap,
                       any_lost=True if gone else (None if gap else False),
                       front_lost=None if front is None or (gap and front not in gone)
                       else front in gone)


def records(path):
    with path.open(encoding="utf-8") as stream:
        for line in stream:
            event = json.loads(line)
            if event.get("kind") == "state" and event["turn"] > LAST + FOLLOW:
                break
            if event.get("kind") in ("state", "war"):
                yield event


def game(run):
    config = json.loads((run / "config.json").read_text())
    controlled = set(config["HotseatSeats"])
    if not controlled:
        raise ValueError(f"no Hot Seat players in {run.name}")
    width = WIDTH[config["MapSize"]]
    for seat in sorted(controlled):
        path = run / f"{run.name}-p{seat}" / "events.jsonl"
        for row in openings(records(path), controlled, width):
            yield dict(game=run.name, seat=seat, **row)


def count(sample, field):
    values = [r[field] for r in sample if r[field] is not None]
    return f"{sum(values)}/{len(values)}" if values else "-"


def band(n):
    if n is None:
        return "unknown"
    return str(n) if n < 3 else "3+"


def report(rows):
    groups = defaultdict(list)
    for row in rows:
        ratio = row["power_ratio"]
        power = ("unknown" if ratio is None else "<1.5" if ratio < 1.5
                else "1.5 to <3" if ratio < 3 else "3+")
        walls = {None: "unknown", False: "none", True: "present"}[row["walls"]]
        for key in ("all", f"front walls {walls}", f"rival power / ours {power}",
                    f"visible fighters within 3 tiles {band(row['nearby'])}",
                    f"our fighters within 2 of front {band(row['guards'])}"):
            groups[key].append(row)
    print(f"Early wars observed {len(rows)}, with follow-up gaps {sum(r['gap'] for r in rows)}")
    print("group                                    wars   any lost/known   front lost/known")
    for key, sample in sorted(groups.items()):
        any_city = count(sample, "any_lost")
        front = count(sample, "front_lost")
        print(f"{key:40} {len(sample):4} {any_city:>16} {front:>18}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("runs", type=Path, nargs="+")
    parser.add_argument("--rows", action="store_true", help="one JSON object per observed opening")
    args = parser.parse_args()
    try:
        rows = [row for run in dict.fromkeys(p.resolve() for p in args.runs) for row in game(run)]
    except (OSError, ValueError, KeyError) as exc:
        parser.error(f"cannot read Hot Seat games ({exc})")
    if args.rows:
        for row in rows:
            print(json.dumps(row, sort_keys=True))
    else:
        report(rows)


if __name__ == "__main__":
    main()
