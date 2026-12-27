"""TEMPORARY, for one run of a draft: why a later look of a Workshop rival weighs production
again, in the recorded games, each decided by the strategy that played it."""
import gzip
import json
import re
import subprocess
import tempfile
from collections import Counter, defaultdict
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

PLAN = {"science": "moonshot", "culture": "tourist", "diplomatic": "swing", "domination": "siege",
        "religious": "holy", "civvis": "jack", "score": "foundry"}


def play(binary: Path, log: Path, plan: str):
    out = []
    with tempfile.TemporaryDirectory() as folder:
        command = [str(binary), "--mirror", folder, "--serve", "--fresh-board", "--workshop-agent", plan]
        with open(Path(folder) / "events.jsonl", "w", encoding="utf-8") as events, \
                gzip.open(log, "rt", encoding="utf-8") as recorded, \
                subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                 stderr=subprocess.DEVNULL, text=True) as decider:
            for line in recorded:
                event = json.loads(line)
                events.write(line)
                if event.get("kind") != "state":
                    continue
                events.flush()
                decider.stdin.write(f"{event['turn']}\n")
                decider.stdin.flush()
                answer = json.loads(decider.stdout.readline())
                why = re.search(r"production_why=([^\s;,\"]*)", answer["note"] if isinstance(answer["note"], str) else json.dumps(answer["note"]))
                released = re.search(r"\breleased=(\d+)", str(answer["note"]))
                out.append((event["turn"], why[1] if why else "?", int(released[1]) if released else 0,
                            sum(o["kind"] == "produce" for o in answer["orders"]),
                            sum(o["kind"] == "produce_next" for o in answer["orders"])))
            decider.stdin.close()
    return out


def check(binary: Path, games: Path, made: dict, jobs: int) -> None:
    logs = [p for p in sorted(games.glob("*--*.gz")) if p.name.split("--")[0] in PLAN]
    with ThreadPoolExecutor(jobs) as pool:
        got = list(pool.map(lambda log: play(binary, log, PLAN[log.name.split("--")[0]]), logs))
    looks, orders, parts, alone = Counter(), Counter(), defaultdict(lambda: [0, 0]), Counter()
    for log, game in zip(logs, got):
        turn, later, kept = None, 0, 0
        for t, why, released, produce, _ in game:
            first, turn = t != turn, t
            if first:
                continue
            later += 1
            kept += why == "kept"
            looks[why] += 1
            orders[why] += produce > 0
            for name in set(why.split("+")):
                parts[name][0] += 1
                parts[name][1] += produce > 0
            if released:
                alone["with a queue released"] += 1
        print(f"SAME game {log.name[:44]} {PLAN[log.name.split('--')[0]]}: later looks {later}, kept {kept}", flush=True)
    print(f"SAME later looks {sum(looks.values()):,}; {dict(alone)}", flush=True)
    for why, n in looks.most_common(45):
        print(f"SAME why {n:5} (with a production order {orders[why]:4}) {why}", flush=True)
    for name, (n, m) in sorted(parts.items(), key=lambda row: -row[1][0]):
        print(f"SAME part {n:5} (with a production order {m:4}) {name}", flush=True)
