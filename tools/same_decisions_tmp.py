"""TEMPORARY, for one run of a draft: the recorded games decided by this branch and by
main's version of the files it changes, and which orders differ."""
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

REPO = Path(__file__).resolve().parents[1]
PLANS = ["holy", "siege", "jack", "tourist", "moonshot", "swing", "foundry"]
CODE = ["src", "crates", "data", "Cargo.toml", "Cargo.lock", "build.rs"]


def git(*words: str) -> str:
    done = subprocess.run(["git", *words], cwd=REPO, capture_output=True, text=True)
    if done.returncode:
        raise SystemExit(f"git {' '.join(words)[:200]}: {done.stderr[-600:]}")
    return done.stdout


def answers(binary: Path, log: Path, plan: str) -> list[str]:
    """Every answer of the Workshop's `plan` on the recorded game, as it was written."""
    out: list[str] = []
    with tempfile.TemporaryDirectory() as folder, tempfile.TemporaryFile("w+") as said:
        command = [str(binary), "--mirror", folder, "--serve", "--fresh-board", "--workshop-agent", plan]
        with open(Path(folder) / "events.jsonl", "w", encoding="utf-8") as events, \
                gzip.open(log, "rt", encoding="utf-8") as recorded, \
                subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                 stderr=said, text=True) as decider:
            for line in recorded:
                event = json.loads(line)
                events.write(line)
                if event.get("kind") != "state":
                    continue
                events.flush()
                try:
                    decider.stdin.write(f"{event['turn']}\n")
                    decider.stdin.flush()
                    out.append(decider.stdout.readline())
                except BrokenPipeError:
                    out.append("stopped")
                    break
            try:
                decider.stdin.close()
            except BrokenPipeError:
                pass
        if decider.returncode:
            said.seek(0)
            out.append(f"exit {decider.returncode}: {live.why_it_ended(said.read())}")
    return out


def play(binary: Path, games: Path, jobs: int) -> dict:
    logs = sorted(games.glob("*--*.gz"))
    tasks = [(log, PLANS[(2 * at + more) % len(PLANS)]) for at, log in enumerate(logs) for more in (0, 1)]
    with ThreadPoolExecutor(jobs) as pool:
        return dict(zip([(log.name, plan) for log, plan in tasks],
                        pool.map(lambda task: answers(binary, *task), tasks)))


def rows(answer: str) -> Counter:
    said = json.loads(answer)
    return Counter((o["kind"], o.get("subject"), o.get("verb"), o.get("x"), o.get("y")) for o in said["orders"])


def report(new: dict, old: dict) -> None:
    looks, moved, kept, stopped = Counter(), Counter(), 0, 0
    gone, come = {1: Counter(), 2: Counter()}, {1: Counter(), 2: Counter()}
    shown = 0
    for key, mine in new.items():
        turn = None
        for a, b in zip(mine, old[key]):
            if not a.startswith("{") or not b.startswith("{"):
                stopped += 1
                print("SAME stopped", key, a[:300], b[:300], flush=True)
                continue
            said = json.loads(a)
            look = 1 if said["turn"] != turn else 2
            turn = said["turn"]
            looks[look] += 1
            kept += "production_kept" in said["note"]
            mine_, theirs = rows(a), rows(b)
            if mine_ == theirs:
                continue
            moved[look] += 1
            out, into = theirs - mine_, mine_ - theirs
            for row, n in out.items():
                gone[look][row[0] if row[0] != "unit" else f"unit {row[2]}"] += n
            for row, n in into.items():
                come[look][row[0] if row[0] != "unit" else f"unit {row[2]}"] += n
            if look == 2 and set(k[0] for k in out) - {"produce_next"} and shown < 40:
                shown += 1
                print(f"SAME example {key[0][:34]} {key[1]} T{turn} without {sorted(map(str, out))[:6]} with {sorted(map(str, into))[:6]}", flush=True)
    print(f"SAME looks: first {looks[1]:,}, later {looks[2]:,}; production kept in {kept:,}; stopped {stopped}", flush=True)
    for look, name in ((1, "first"), (2, "later")):
        print(f"SAME {name} looks that differ: {moved[look]:,} of {looks[look]:,}", flush=True)
        print(f"SAME   orders gone: {gone[look].most_common(25)}", flush=True)
        print(f"SAME   orders new:  {come[look].most_common(25)}", flush=True)


def check(binary: Path, games: Path, made: dict, jobs: int) -> None:
    begun = time.time()
    mine = Path(tempfile.mkdtemp()) / "mine"
    shutil.copy(binary, mine)
    new = play(mine, games, jobs)
    print(f"SAME this branch: {sum(map(len, new.values())):,} answers in {time.time() - begun:.0f} s", flush=True)
    base = [line.split()[1] for line in git("cat-file", "-p", "HEAD").splitlines() if line.startswith("parent ")][0]
    git("fetch", "--quiet", "--depth", "1", "--filter=blob:none", "origin", base)
    changed = [line.split("\t") for line in git("diff", "--name-status", base, "HEAD", "--", *CODE).splitlines()]
    print(f"SAME main is {base}; this branch changes {changed}", flush=True)
    kept = [name for state, name in changed if state == "M"]
    git("checkout", base, "--", *kept)
    for state, name in changed:
        if state == "A":
            (REPO / name).unlink()
        elif state != "M":
            git("checkout", base, "--", name)
    begun = time.time()
    subprocess.run(["cargo", "build", "--profile", "ci", "--bin", "civvis_orders", "--locked"], cwd=REPO, check=True)
    print(f"SAME main built in {time.time() - begun:.0f} s", flush=True)
    if mine.read_bytes() == Path(binary).read_bytes():
        raise SystemExit("SAME both programs are the same bytes: nothing was compared")
    old_made = live.record(binary, games, base, jobs)
    result = live.compare(old_made, made)
    print("SAME ladder:", live.line_of(result))
    print(live.report(result))
    old = play(Path(binary), games, jobs)
    report(new, old)
    git("checkout", "HEAD", "--", *kept)
    if result["changed"] or result["trouble"]:
        raise SystemExit("SAME: the ladder's decisions moved")
