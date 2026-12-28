"""Compare like-for-like city yields offline. Never give work choices to an agent."""

import math
from pathlib import Path
import re

YIELDS = ("food", "production", "gold", "science", "culture", "faith")
# The host reads 1.296875 Culture for the modeled 1.30. Allow one
# fixed-point step plus the rounding of the four-decimal record.
TOLERANCE = 1 / 256 + 0.00005


def readback(folder: Path) -> dict:
    seats = {}
    complete = False
    with (folder / "Automation.log").open(errors="replace") as lines:
        for line in lines:
            if not line.startswith("CPLINCOME "):
                continue
            fields = line.split()[1:]
            if complete:
                raise ValueError("repeated opening income sample")
            if fields == ["complete"]:
                complete = True
                continue
            if len(fields) not in (3, 12) or fields[0] != "2" or not fields[1].isdecimal():
                raise ValueError("invalid opening income record")
            seat = int(fields[1])
            if seat in seats:
                raise ValueError("duplicate opening income seat")
            if fields[2:] == ["unsettled"]:
                seats[seat] = None
                continue
            if len(fields) != 12 or not all(re.fullmatch(r"-?[0-9]+", n) for n in fields[2:]):
                raise ValueError("invalid opening income line")
            nums = list(map(int, fields[2:]))
            seats[seat] = (nums[:2], nums[2:4], [n / 10000 for n in nums[4:]])
    if not complete:
        raise ValueError("missing opening income sample")
    return seats


def compare(folder: Path, grid: dict, results: list) -> dict:
    observed = readback(folder)
    order = list(range(8)) + [n for n, _ in grid["minor_seats"]]
    if len(order) != 20 or len(set(order)) != 20 or set(observed) != set(order):
        raise ValueError("unexpected seats in opening income sample")
    simulated = {r["seat"]: r for r in results}
    if len(simulated) != len(results) or not set(simulated) <= set(range(20)):
        raise ValueError("invalid simulator income seats")
    compared = 0
    moved = []
    unsettled = []
    idle = []
    for seat, native in enumerate(order):
        source = observed[native]
        if source is None:
            if seat >= 8:
                raise ValueError("unsettled city-state at income check")
            unsettled.append(seat)
            continue
        city, worked, values = source
        # No tile to compare when the only citizen works none. Report the seat.
        if worked == [-1, -1]:
            if not (0 <= city[0] < grid["width"] and 0 <= city[1] < grid["height"]):
                raise ValueError("invalid worker or city coordinates")
            idle.append(seat)
            continue
        if any(not (0 <= x < grid["width"] and 0 <= y < grid["height"]) for x, y in (city, worked)) or city == worked:
            raise ValueError("invalid worker or city coordinates")
        if seat < 8 and city != grid["starts"][seat]:
            moved.append(seat)
            continue
        row = simulated.get(seat)
        if row is None or row["center"] != city:
            raise ValueError(f"missing in-place city in seat {seat}")
        options = [candidate["yields"] for candidate in row["choices"] if candidate["plot"] == worked]
        if len(options) != 1 or len(options[0]) != len(YIELDS):
            raise ValueError(f"missing or duplicate worked plot in seat {seat}")
        for label, model, host in zip(YIELDS, options[0], values, strict=True):
            if type(model) not in (int, float) or not math.isfinite(model) or abs(model - host) > TOLERANCE:
                raise ValueError(f"opening {label} differs in seat {seat}: host {host}, simulator {model}")
        compared += 1
    return dict(cities=compared, city_states=12 - sum(seat >= 8 for seat in idle), idle=idle,
                major_moved=moved, major_unsettled=unsettled,
                yields_compared=compared * len(YIELDS))
