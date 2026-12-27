"""TEMPORARY, for one run of a draft: every recorded game decided by the strategy that played it, by this branch
and by main side by side, on the same boards, with this branch's orders carried out between two looks of a turn."""
import gzip
import json
import shutil
import subprocess
import tempfile
import time
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import live_decisions as live
from carry_out_tmp import Carried

REPO = Path(__file__).resolve().parents[1]
CODE = ["src", "crates", "data", "Cargo.toml", "Cargo.lock", "build.rs"]
PLAN = {"science": "moonshot", "culture": "tourist", "diplomatic": "swing", "domination": "siege",
        "religious": "holy", "civvis": "jack", "score": "foundry"}


def git(*words: str) -> str:
    done = subprocess.run(["git", *words], cwd=REPO, capture_output=True, text=True)
    if done.returncode:
        raise SystemExit(f"git {' '.join(words)[:200]}: {done.stderr[-600:]}")
    return done.stdout


class Side:
    def __init__(self, binary: Path, plan: str) -> None:
        self.folder = tempfile.TemporaryDirectory()
        self.events = open(Path(self.folder.name) / "events.jsonl", "w", encoding="utf-8")
        self.decider = subprocess.Popen(
            [str(binary), "--mirror", self.folder.name, "--serve", "--fresh-board", "--workshop-agent", plan],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)

    def ask(self, turn: int) -> dict:
        self.events.flush()
        self.decider.stdin.write(f"{turn}\n")
        self.decider.stdin.flush()
        return json.loads(self.decider.stdout.readline())

    def close(self) -> None:
        self.decider.stdin.close()
        self.decider.wait()
        self.events.close()
        self.folder.cleanup()


def rows(answer: dict) -> Counter:
    return Counter((o["kind"], o.get("subject"), o.get("verb"), o.get("x"), o.get("y")) for o in answer["orders"])


def play(mine: Path, theirs: Path, log: Path) -> list:
    plan = PLAN[log.name.split("--")[0]]
    out, own = [], Carried()
    sides = Side(mine, plan), Side(theirs, plan)
    equal = True
    with gzip.open(log, "rt", encoding="utf-8") as recorded:
        for line in recorded:
            event = json.loads(line)
            state = event.get("kind") == "state"
            if state:
                line = json.dumps(own.state(event), separators=(",", ":")) + "\n"
                equal = equal or own.look == 1
            for side in sides:
                side.events.write(line)
            if not state:
                continue
            a, b = (side.ask(event["turn"]) for side in sides)
            out.append((event["turn"], own.look, equal, "production_kept" in a["note"], rows(b) - rows(a), rows(a) - rows(b)))
            equal = equal and rows(a) == rows(b)
            own.answered(a["orders"])
    for side in sides:
        side.close()
    return out


def check(binary: Path, games: Path, made: dict, jobs: int) -> None:
    mine = Path(tempfile.mkdtemp()) / "mine"
    shutil.copy(binary, mine)
    base = [line.split()[1] for line in git("cat-file", "-p", "HEAD").splitlines() if line.startswith("parent ")][0]
    git("fetch", "--quiet", "--depth", "1", "--filter=blob:none", "origin", base)
    changed = [line.split("\t") for line in git("diff", "--name-status", base, "HEAD", "--", *CODE).splitlines()]
    print(f"SAME main is {base}; this branch changes {changed}", flush=True)
    assert all(state == "M" for state, _ in changed)
    git("checkout", base, "--", *[name for _, name in changed])
    subprocess.run(["cargo", "build", "--profile", "ci", "--bin", "civvis_orders", "--locked"], cwd=REPO, check=True)
    if mine.read_bytes() == Path(binary).read_bytes():
        raise SystemExit("SAME both programs are the same bytes: nothing was compared")
    result = live.compare(live.record(binary, games, base, jobs), made)
    print("SAME ladder:", live.line_of(result), flush=True)
    logs = [p for p in sorted(games.glob("*--*.gz")) if p.name.split("--")[0] in PLAN]
    begun = time.time()
    with ThreadPoolExecutor(max(1, jobs // 2)) as pool:
        got = list(pool.map(lambda log: play(mine, Path(binary), log), logs))
    first = later = first_moved = used = kept = kept_moved = other_moved = 0
    gone, come, turns, shown = Counter(), Counter(), Counter(), 0
    for log, game in zip(logs, got):
        for turn, look, equal, stood, out, into in game:
            if look == 1:
                first += 1
                first_moved += bool(out or into)
                if out or into:
                    print(f"SAME first {log.name[:30]} T{turn} without {sorted(map(str, out))[:4]} with {sorted(map(str, into))[:4]}", flush=True)
                continue
            later += 1
            if not equal:
                continue
            used += 1
            kept += stood
            if not (out or into):
                continue
            if not stood:
                other_moved += 1
                continue
            kept_moved += 1
            for row, n in out.items():
                gone[row[0] if row[0] != "unit" else f"unit {row[2]}"] += n
            for row, n in into.items():
                come[row[0] if row[0] != "unit" else f"unit {row[2]}"] += n
            if {k[0] for k in out} - {"produce_next"} and shown < 60:
                shown += 1
                print(f"SAME example {log.name[:30]} T{turn} look {look} without {sorted(map(str, out))[:5]} with {sorted(map(str, into))[:5]}", flush=True)
    print(f"SAME first looks {first:,}, differ {first_moved}; later looks {later:,}, of them after equal looks {used:,}: "
          f"production kept in {kept:,}, there {kept_moved:,} differ; not kept and differ {other_moved}; {time.time() - begun:.0f} s", flush=True)
    print(f"SAME   orders gone: {gone.most_common(30)}", flush=True)
    print(f"SAME   orders new:  {come.most_common(30)}", flush=True)
    git("checkout", "HEAD", "--", *[name for _, name in changed])
