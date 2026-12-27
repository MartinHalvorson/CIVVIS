"""TEMPORARY, for one run of a draft: why a later look of a Workshop rival weighs production again, in the
recorded games, each decided by the strategy that played it, with the rival's own orders carried out."""
import gzip
import json
import re
import subprocess
import tempfile
from collections import Counter, defaultdict
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from carry_out_tmp import Carried

PLAN = {"science": "moonshot", "culture": "tourist", "diplomatic": "swing", "domination": "siege",
        "religious": "holy", "civvis": "jack", "score": "foundry"}


def play(binary: Path, log: Path, plan: str):
    out, own = [], Carried()
    with tempfile.TemporaryDirectory() as folder:
        command = [str(binary), "--mirror", folder, "--serve", "--fresh-board", "--workshop-agent", plan]
        with open(Path(folder) / "events.jsonl", "w", encoding="utf-8") as events, \
                gzip.open(log, "rt", encoding="utf-8") as recorded, \
                subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                 stderr=subprocess.DEVNULL, text=True) as decider:
            for line in recorded:
                event = json.loads(line)
                if event.get("kind") != "state":
                    events.write(line)
                    continue
                state = own.state(event)
                events.write(json.dumps(state, separators=(",", ":")) + "\n")
                events.flush()
                decider.stdin.write(f"{event['turn']}\n")
                decider.stdin.flush()
                answer = json.loads(decider.stdout.readline())
                if own.look > 1:
                    why = re.search(r"production_why=([^\s;,\"]*)", answer["note"])
                    earlier = Counter(order["kind"] for order in own.orders)
                    out.append((event["turn"], own.look, why[1] if why else "?", own.plain(), earlier,
                                [o for o in answer["orders"] if o["kind"] in ("produce", "purchase")],
                                "withheld_refused" in answer["note"]))
                own.answered(answer["orders"])
            decider.stdin.close()
    return out


def check(binary: Path, games: Path, made: dict, jobs: int) -> None:
    logs = [p for p in sorted(games.glob("*--*.gz")) if p.name.split("--")[0] in PLAN]
    with ThreadPoolExecutor(jobs) as pool:
        got = list(pool.map(lambda log: play(binary, log, PLAN[log.name.split("--")[0]]), logs))
    looks, orders, bought, parts = Counter(), Counter(), Counter(), defaultdict(lambda: [0, 0])
    plain = Counter()
    for log, game in zip(logs, got):
        for turn, look, why, simple, earlier, mine, refused in game:
            made_ = any(o["kind"] == "produce" for o in mine)
            looks[why] += 1
            orders[why] += made_
            bought[why] += any(o["kind"] == "purchase" for o in mine)
            if simple:
                plain[why] += 1
            for name in set(why.split("+")):
                parts[name][0] += 1
                parts[name][1] += made_
        kept = sum(row[2] == "kept" for row in game)
        print(f"SAME game {log.name[:44]} {PLAN[log.name.split('--')[0]]}: later looks {len(game)}, kept {kept}", flush=True)
    print(f"SAME later looks {sum(looks.values()):,}, kept {looks['kept']:,}; where everything ordered before is carried out: "
          f"{sum(plain.values()):,}, kept {plain['kept']:,}", flush=True)
    for why, n in looks.most_common(60):
        print(f"SAME why {n:5} (production order {orders[why]:4}, purchase {bought[why]:4}; carried out {plain[why]:4}) {why}", flush=True)
    for name, (n, m) in sorted(parts.items(), key=lambda row: -row[1][0]):
        print(f"SAME part {n:5} (production order {m:4}) {name}", flush=True)
