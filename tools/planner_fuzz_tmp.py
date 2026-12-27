"""TEMPORARY, for the runs of this draft: recorded live games changed as other mods, unusual setups or bad luck would
change them, fed to the rivals' engine. A stop, a hang or a runaway is what it looks for. Never merged."""
from __future__ import annotations

from collections import Counter, defaultdict
from concurrent.futures import ThreadPoolExecutor
import gzip
import json
from pathlib import Path
import random
import re
import resource
import select
import subprocess
import tempfile
import threading
import time
from typing import Any

from live_decisions import LAST_TURN, why_it_ended

MISSING = ("EXPANSION_1", "STANDARD")
PLANS = ("holy", "siege", "tourist", "moonshot", "swing", "foundry", "jack", "forward")
MODES = ("BARBARIAN_CLANS", "SECRETSOCIETIES", "HEROES", "ZOMBIES", "TREE_RANDOMIZER", "DRAMATICAGES", "APOCALYPSE",
         "MONOPOLIES")
SPEEDS = {"ONLINE": 250, "QUICK": 330, "STANDARD": 500, "EPIC": 750, "MARATHON": 1500}
ERAS = ("ANCIENT", "CLASSICAL", "MEDIEVAL", "RENAISSANCE", "INDUSTRIAL", "MODERN", "ATOMIC", "INFORMATION", "FUTURE")
MAPS = ("Continents.lua", "Pangaea.lua", "InlandSea.lua", "Tilted_Axis.lua", "Island_Plates.lua", "Fractal.lua",
        "Europe_Large.Civ6Map", "Somebody_elses_map.lua", "")
LEVELS = ("SETTLER", "CHIEFTAIN", "WARLORD", "PRINCE", "KING", "EMPEROR", "IMMORTAL", "DEITY", "OF_ANOTHER_MOD")
SEED_SECONDS = 150
WINS = ("conquest", "culture", "diplomatic", "religious", "score", "technology")


# ---- changed games
KINDS = ("UNIT|BUILDING|DISTRICT|IMPROVEMENT|RESOURCE|TERRAIN|FEATURE|TECH|CIVIC|POLICY|GOVERNMENT|BELIEF|CIVILIZATION|"
         "LEADER|GREAT_PERSON|PROJECT|PROMOTION|ERA|CONTINENT|GOVERNOR|EMERGENCY|GAMESPEED|MAPSIZE|RULESET|RELIGION|"
         "ROUTE|VICTORY|WC|COMMEMORATION|GREATWORK|YIELD|OPERATION|UNITOPERATION|UNITCOMMAND|WMD|ALLIANCE|DIPLOACTION|"
         "HISTORIC|AGENDA|RESOLUTION")
TYPE = re.compile(rf"^(?:{KINDS})[A-Z0-9_]*_[A-Z0-9_]+$")
WILD = re.compile(r"-?[0-9]+|[A-Z][A-Z0-9_]+")
FIXED = ("kind", "turn", "frame", "ctx", "run", "t")


def field(path: str, key: str) -> str:
    return f"{path}.{'*' if WILD.fullmatch(key) else key}"


def thin(log: Path) -> list[dict]:
    """Every look of every third turn, and all other rows."""
    rows = []
    with gzip.open(log, "rt", encoding="utf-8") as recorded:
        for line in recorded:
            event = json.loads(line)
            if event.get("kind") == "state":
                if event["turn"] > LAST_TURN:
                    break
                if event["turn"] % 3:
                    continue
            rows.append(event)
    return rows


def shapes(rows: list[dict]) -> tuple[dict, list[str]]:
    fields: dict[str, Counter] = defaultdict(Counter)
    names: set[str] = set()

    def walk(value: Any, path: str) -> None:
        if isinstance(value, dict):
            for key, one in value.items():
                at = field(path, key)
                fields[at][type(one).__name__] += 1
                if TYPE.match(key):
                    names.add(key)
                walk(one, at)
        elif isinstance(value, list):
            for one in value:
                walk(one, path + "[]")
        elif isinstance(value, str) and TYPE.match(value):
            names.add(value)

    for row in rows:
        walk(row, row.get("kind", "?"))
    return dict(fields), sorted(names)


def setup(r: random.Random) -> dict[str, Any]:
    """A lobby nobody may have tried: what the seat row says, and what every board does."""
    seat: dict[str, Any] = {"computer": True}
    board: dict[str, Any] = {}
    if r.random() < 0.5:
        seat["modes"] = [f"GAMEMODE_{mode}" for mode in r.sample(MODES, r.choice([1, 2, 8]))]
    if r.random() < 0.4:
        speed = r.choice(list(SPEEDS))
        seat["speed"], seat["max_turns"] = f"GAMESPEED_{speed}", SPEEDS[speed]
    if r.random() < 0.3:
        seat["max_turns"] = r.choice([0, 1, 40, 100, 5000])
    if r.random() < 0.4:
        off = r.choice([0.3, 0.7, 1.0])
        seat["victories"] = {win: r.random() >= off for win in WINS}
    if r.random() < 0.3:
        seat["walled"] = True
    if r.random() < 0.3:
        seat["start_era"] = f"ERA_{r.choice(ERAS)}"
    if r.random() < 0.3:
        seat["map"] = r.choice(MAPS)
    if r.random() < 0.3:
        seat["difficulty"] = f"DIFFICULTY_{r.choice(LEVELS)}"
    for name, share in (("person", 0.7), ("played_on", 0.1), ("no_minors", 0.1), ("no_hostiles", 0.1), ("twins", 0.1),
                        ("alone", 0.05)):
        if r.random() < share:
            board[name] = True
    return {"seat": seat, "board": board}


def planned(seed: int, games: list[tuple[str, list[dict], dict, list[str]]]) -> tuple[dict, random.Random, list[dict]]:
    r = random.Random(seed)
    tag, rows, fields, names = games[r.randrange(len(games))]
    m: dict[str, Any] = {"game": tag, "plan": r.choice(PLANS), "rename": {}, "drop": [], "null": [], "num": {},
                         "thin": {}, "off": 0.0, "text": False, "ruleset": r.choice([None, None, *MISSING])}
    if r.random() < 0.6:
        m["setup"] = setup(r)
    free = sorted(p for p in fields if p.count(".") > 1 or p.split(".")[1] not in FIXED)
    state = [p for p in free if p.startswith(("state.", "tiles.", "seat."))]
    for op in r.sample(["mod", "swap", "gone", "drop", "null", "num", "thin", "off", "text"], r.choice([1, 1, 2, 3])):
        k = r.choice([1, 2, 5, 15, 60])
        if op == "mod":
            for name in r.sample(names, min(k * 2, len(names))):
                m["rename"][name] = f"{name.split('_')[0]}_MOD_{r.randrange(999)}_{r.choice(['GREAT_THING', 'X'])}"
        elif op == "swap":
            by = defaultdict(list)
            for name in names:
                by[name.split("_")[0]].append(name)
            for name in r.sample(names, min(k, len(names))):
                m["rename"][name] = r.choice(by[name.split("_")[0]])
        elif op == "gone":
            m["rename"].update({name: "" for name in r.sample(names, min(k, len(names)))})
        elif op in ("drop", "null"):
            m[op] += r.sample(state, min(k, len(state)))
        elif op == "num":
            numbers = [p for p in state if set(fields[p]) & {"int", "float"} and p not in ("tiles.width", "tiles.height")]
            for p in r.sample(numbers, min(k, len(numbers))):
                m["num"][p] = (r.choice([0, -1, 1, 2, 7, 40, 255, 1000, 100000, 2000000000, -1000]), r.choice([1.0, 0.2, 0.02]))
        elif op == "thin":
            lists = [p for p in state if "list" in fields[p] and not p.startswith("tiles.")]
            m["thin"].update({p: r.choice([0.1, 0.5, 1.0]) for p in r.sample(lists, min(k, len(lists)))})
        elif op == "off":
            m["off"] = r.choice([0.003, 0.03])
        else:
            m["text"] = True
    return m, r, rows


def changed(m: dict, r: random.Random, rows: list[dict]) -> list[tuple[int, str]]:
    drop, null, num, thinned, rename, off = set(m["drop"]), set(m["null"]), m["num"], m["thin"], m["rename"], m["off"]

    def go(value: Any, path: str) -> Any:
        if isinstance(value, dict):
            new = {}
            for key, one in value.items():
                at = field(path, key)
                if at in drop:
                    continue
                if at in null:
                    new[key] = None
                    continue
                if at in num and isinstance(one, (int, float)) and not isinstance(one, bool) and r.random() < num[at][1]:
                    one = num[at][0]
                if off and key in ("x", "y") and isinstance(one, int) and not path.startswith("tiles") and r.random() < off:
                    one = r.choice([-1, -9999, 0, 500])
                if m["text"] and key in ("name", "city_name") and isinstance(one, str):
                    one = f'\u00dcn\u00ef "{one}"\\ \u65e5\u672c %d\t'
                key = rename.get(key, key)
                if key:
                    new[key] = go(one, at)
            return new
        if isinstance(value, list):
            part = thinned.get(path, 0)
            return [go(one, path + "[]") for one in value if not part or r.random() >= part]
        return rename.get(value, value) if isinstance(value, str) else value

    out = []
    lobby, whose = m.get("setup") or {"seat": {}, "board": {}}, {}
    for row in rows:
        event = go(row, row.get("kind", "?"))
        event.update({key: row[key] for key in FIXED if key in row})
        if row.get("kind") == "seat":
            event.update(lobby["seat"])
            whose = {key: event.get(key) for key in ("civ", "leader") if event.get(key)}
            if lobby["board"].get("no_minors"):
                event["city_states"] = 0
        elif row.get("kind") == "state":
            has = lobby["board"].get
            rivals = event.get("rivals") if isinstance(event.get("rivals"), list) else []
            if has("alone"):
                event["rivals"] = rivals = []
            for at, rival in enumerate(rivals):
                if isinstance(rival, dict):
                    if at == 0 and has("person"):
                        rival["person"] = True
                    if has("twins"):
                        rival.update(whose)
            if has("no_minors"):
                event["minors"] = []
            if has("no_hostiles"):
                event["hostiles"] = []
            if has("played_on"):
                event["played_on"] = True
        if row.get("kind") == "seat" and m["ruleset"]:
            event["ruleset"] = f"RULESET_{m['ruleset']}"
        out.append((row["turn"] if row.get("kind") == "state" else 0,
                    json.dumps(event, separators=(",", ":"), ensure_ascii=False)))
    return out


def fed(binary: Path, lines: list[tuple[int, str]], plan: str) -> tuple[str, int, int, float, str]:
    why, boards, orders, slowest, started, at = "", 0, 0, 0.0, time.time(), 0
    with tempfile.TemporaryDirectory() as folder, tempfile.TemporaryFile("w+") as said:
        command = [str(binary), "--mirror", folder, "--serve", "--fresh-board", "--workshop-agent", plan]
        with open(Path(folder) / "events.jsonl", "w", encoding="utf-8") as events, \
                subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=said,
                                 preexec_fn=lambda: resource.setrlimit(resource.RLIMIT_AS, (4 << 30, 4 << 30))) as decider:
            for turn, line in lines:
                events.write(line + "\n")
                if not turn:
                    continue
                events.flush()
                began = time.time()
                try:
                    decider.stdin.write(f"{turn}\n".encode())
                    decider.stdin.flush()
                    if not select.select([decider.stdout], [], [], 90)[0]:
                        why = f"HANG at turn {turn}"
                        decider.kill()
                        break
                    answer = json.loads(decider.stdout.readline())
                except (BrokenPipeError, ValueError):
                    why = f"no answer at turn {turn}"
                    break
                if time.time() - began > slowest:
                    slowest, at = time.time() - began, turn
                boards += 1
                if time.time() - started > SEED_SECONDS:
                    why = f"SLOW at turn {turn}: {boards} boards in {SEED_SECONDS} s, slowest {slowest:.1f} s at turn {at}"
                    decider.kill()
                    break
                orders += len(answer.get("orders") or [])
            try:
                decider.stdin.close()
            except BrokenPipeError:
                pass
        said.seek(0)
        text = said.read()
        if "panicked at" in text or why or decider.returncode:
            why = "; ".join(filter(None, [why, f"exit {decider.returncode}", why_it_ended(text)]))[:500]
    return why, boards, orders, slowest, text[-300:]


def fuzz(binary: Path, games: Path, jobs: int, first: int, seconds: float) -> None:
    loaded = []
    for log in sorted(games.glob("*--*.gz"))[::2]:
        rows = thin(log)
        loaded.append((log.name[:44], rows, *shapes(rows)))
    ends, lock, seeds = time.time() + seconds, threading.Lock(), iter(range(first, first + 100000))
    done: Counter = Counter()
    places: Counter = Counter()
    told = [time.time()]
    print(f"FUZZ begins with {len(loaded)} games, {sum(len(g[1]) for g in loaded)} rows", flush=True)

    def work() -> None:
        while time.time() < ends:
            with lock:
                seed = next(seeds)
            m, r, rows = planned(seed, loaded)
            why, boards, orders, slowest, _ = fed(binary, changed(m, r, rows), m["plan"])
            brief = {key: (len(value) if isinstance(value, (dict, list)) and len(value) > 3 else value)
                     for key, value in m.items() if value}
            with lock:
                done["seeds"] += 1
                done["boards"] += boards
                done["orders"] += orders
                if time.time() - told[0] > 120:
                    told[0] = time.time()
                    print(f"FUZZ so far {dict(done)}", flush=True)
                if why or slowest > 20:
                    done["found"] += 1
                    where = re.search(r"panicked at ([^ ]+)", why)
                    where = where[1].rstrip(":") if where else (why or "slow").split(" at turn")[0][:60]
                    places[where] += 1
                    if places[where] <= 4:
                        print(f"FUZZ {seed}: {why} | {boards} boards, slowest {slowest:.1f} s | {json.dumps(brief)[:900]}",
                              flush=True)

    with ThreadPoolExecutor(jobs) as pool:
        for worker in [pool.submit(work) for _ in range(jobs)]:
            worker.result()
    print(f"FUZZ {dict(done)}, seeds {first} to {next(seeds) - 1}", flush=True)
    for where, count in places.most_common():
        print(f"FUZZ place {count} x {where}", flush=True)
