"""TEMPORARY, for one run of this draft: the recorded live games on a map that ends just west of our first cities.
Everything west of that edge is taken out of the recording. Taken out before the pull request is ready."""
from __future__ import annotations

from collections import Counter
from concurrent.futures import ThreadPoolExecutor
import gzip
import json
from pathlib import Path
import subprocess
import tempfile
import time

XS = {"x", "from_x", "origin_x", "destination_x", "dest_x", "unit_x", "target_x"}
PAIRS = {"at", "from", "want", "sent", "issued_want", "queued_dest", "aim", "hostile_pos", "site", "threat_pos"}
REPORTS = {"order_verified", "order_failed", "order_unverified"}
PLANS = ("holy", "siege", "jack", "tourist", "moonshot", "swing", "foundry", "forward")


def played(job: tuple[Path, Path, str, bool]) -> tuple[str, Counter, list, str]:
    binary, game, plan, walls = job
    rows = [json.loads(line) for line in gzip.open(game, "rt") if line.strip()]
    width = next(row["width"] for row in rows if row.get("kind") == "tiles")
    own = [city["x"] for row in rows if row.get("kind") == "state" and row["turn"] <= 60 for city in row.get("cities") or []]
    cut = (own[0] + min((x - own[0] + width // 2) % width - width // 2 for x in own) - 3) % width

    def beyond(x: int) -> bool:
        return (x - cut) % width > width * 6 // 10

    def move(thing, key=None):
        if isinstance(thing, dict):
            if isinstance(thing.get("x"), int) and thing["x"] >= 0 and beyond(thing["x"]):
                return None
            out = {}
            for name, value in thing.items():
                if name in XS and type(value) is int and value >= 0:
                    out[name] = (value - cut) % width
                elif name in PAIRS and isinstance(value, list) and len(value) == 2 and all(type(v) is int for v in value):
                    out[name] = [(value[0] - cut) % width, value[1]]
                elif name == "swap_plots" and isinstance(value, list):
                    out[name] = [[(x - cut) % width, y] for x, y in value if not beyond(x)]
                elif name in ("historic_moments", "public_stats"):
                    out[name] = value
                else:
                    moved = move(value, name)
                    if moved is not None or value is None:
                        out[name] = moved
            return out
        if isinstance(thing, list):
            return [moved for moved in map(move, thing) if moved is not None]
        return thing

    count, across, began, stopped = Counter(), [], time.time(), ""
    with tempfile.TemporaryDirectory() as folder, tempfile.TemporaryFile("w+") as said:
        with open(folder + "/events.jsonl", "w") as events, subprocess.Popen(
            [binary, "--mirror", folder, "--serve", "--fresh-board", "--workshop-agent", plan],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=said, text=True,
        ) as engine:
            for row in rows:
                row = move(row)
                if row is None:
                    continue
                if row.get("kind") == "seat" and walls:
                    row["walled"] = True
                events.write(json.dumps(row, separators=(",", ":")) + "\n")
                if row.get("kind") != "state":
                    continue
                events.flush()
                engine.stdin.write(f"{row['turn']}\n")
                engine.stdin.flush()
                answer = engine.stdout.readline()
                if not answer:
                    stopped = f"stopped on turn {row['turn']}"
                    break
                count["boards"] += 1
                units = {unit["id"]: unit for unit in row.get("units") or []}
                orders = json.loads(answer).get("orders") or []
                count["silent"] += not orders
                for order in orders:
                    if order["kind"] in REPORTS:
                        continue
                    count["orders"] += 1
                    unit = units.get(order.get("subject")) if order["kind"] == "unit" else None
                    pos = (order["x"], order["y"]) if type(order.get("x")) is int else None
                    if not unit or not pos or pos[1] < 0:
                        continue
                    count["at the edge"] += unit["x"] < 3
                    count["off the map"] += not 0 <= pos[0] < width
                    # Half the world in one order: over the seam, or over the edge.
                    if abs(pos[0] - unit["x"]) > width // 2:
                        across.append((row["turn"], unit["kind"], (unit["x"], unit["y"]), order["verb"], pos))
            engine.stdin.close()
        said.seek(0)
        text = said.read()
    if not stopped and "panicked" in text:
        stopped = "a panic"
    if stopped:
        stopped += ": " + " | ".join(line for line in text.splitlines() if "panicked" in line or "overflow" in line)[:400]
    count["seconds"] = round(time.time() - began)
    return f"{game.name[:36]:36} {plan:8} {'walls' if walls else 'joins'}", count, across, stopped


def trial(binary: Path, games: Path, jobs: int) -> None:
    found = sorted(games.glob("**/*.gz"))
    work = [(binary, game, PLANS[(i + k) % len(PLANS)], walls)
            for i, game in enumerate(found) for k in (0, 3) for walls in (False, True)]
    print(f"TRIAL {len(found)} games, {len(work)} runs", flush=True)
    total: dict[bool, Counter] = {False: Counter(), True: Counter()}
    with ThreadPoolExecutor(jobs) as pool:
        for job, (name, count, across, stopped) in zip(work, pool.map(played, work)):
            total[job[3]].update(count)
            total[job[3]]["across the edge"] += len(across)
            total[job[3]]["stopped"] += bool(stopped)
            print("TRIAL", name, dict(count), "across", len(across), across[:3], stopped, flush=True)
    for walls, count in total.items():
        print("TRIAL TOTAL", "walls" if walls else "joins", dict(count), flush=True)
