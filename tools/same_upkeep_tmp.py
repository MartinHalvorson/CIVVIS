"""TEMPORARY, for one run of a draft: the recorded games decided by this branch and by main's
version of the files it changes. Every game twice by the ladder's agent and twice by a Workshop
plan: as it was recorded, and as the mod exports it today (with the civic tree, and without the
names of other players' technologies). What differs is named by key, not only counted."""
import collections
import gzip
import json
import shutil
import subprocess
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import live_decisions as live

REPO = Path(__file__).resolve().parents[1]
PLANS = ["holy", "siege", "jack", "tourist", "moonshot", "swing", "foundry"]
CODE = ["src", "crates", "data", "Cargo.toml", "Cargo.lock", "build.rs"]
CIVICS = sorted(("CIVIC_" + name.upper(), sorted("CIVIC_" + need.upper() for need in row["requires"]))
                for name, row in json.loads((REPO / "data/civics.json").read_text()).items() if row["era"] < 8)


def git(*words: str) -> str:
    done = subprocess.run(["git", *words], cwd=REPO, capture_output=True, text=True)
    if done.returncode:
        raise SystemExit(f"git {' '.join(words)[:200]}: {done.stderr[-600:]}")
    return done.stdout


def today(event: dict) -> str:
    for rival in event.get("rivals") or []:
        rival.pop("tech_names", None)
        rival.pop("civic_names", None)
    known = set(event.get("civics") or [])
    event["civic_tree"] = [dict(t=t, requires=needs, can_progress=t not in known and all(n in known for n in needs))
                           for t, needs in CIVICS]
    return json.dumps(event) + "\n"


def answers(binary: Path, log: Path, plan: str, new: bool) -> list[str]:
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
                state = event.get("kind") == "state"
                events.write(today(event) if state and new else line)
                if not state:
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
    tasks = [(log, PLANS[(2 * at + new) % len(PLANS)], bool(new)) for at, log in enumerate(logs) for new in (0, 1)]
    with ThreadPoolExecutor(jobs) as pool:
        return dict(zip([(log.name, plan, new) for log, plan, new in tasks],
                        pool.map(lambda task: answers(binary, *task), tasks)))


def apart(was: str, now: str) -> list[str]:
    """Where two answers differ, in words."""
    try:
        a, b = json.loads(was), json.loads(now)
    except ValueError:
        return [f"{was[:200]} | {now[:200]}"]
    out = []
    for key in sorted(set(a) | set(b)):
        x, y = a.get(key), b.get(key)
        if x == y:
            continue
        if isinstance(x, list) and isinstance(y, list):
            gone = [json.dumps(row)[:260] for row in x if row not in y]
            came = [json.dumps(row)[:260] for row in y if row not in x]
            out.append(f"{key}: main {gone[:4]} mine {came[:4]}" + ("" if gone or came else " (order only)"))
        elif isinstance(x, dict) and isinstance(y, dict):
            for name in sorted(set(x) | set(y)):
                if x.get(name) != y.get(name):
                    out.append(f"{key}.{name}: main {json.dumps(x.get(name))[:260]} mine {json.dumps(y.get(name))[:260]}")
        else:
            out.append(f"{key}: main {json.dumps(x)[:260]} mine {json.dumps(y)[:260]}")
    return out


def check(binary: Path, games: Path, made: dict, jobs: int) -> None:
    begun = time.time()
    mine = Path(tempfile.mkdtemp()) / "mine"
    shutil.copy(binary, mine)
    new = play(mine, games, jobs)
    print(f"SAME this branch: {sum(map(len, new.values())):,} answers in {time.time() - begun:.0f} s", flush=True)
    parents = [line.split()[1] for line in git("cat-file", "-p", "HEAD").splitlines() if line.startswith("parent ")]
    base = parents[0]
    git("fetch", "--quiet", "--depth", "1", "--filter=blob:none", "origin", base)
    changed = [line.split("\t") for line in git("diff", "--name-status", base, "HEAD", "--", *CODE).splitlines()]
    print(f"SAME main is {base}; this branch changes {changed}", flush=True)
    kept = [name for state, name in changed if state == "M"]
    for state, name in changed:
        if state == "A":
            (REPO / name).unlink()
        else:
            git("checkout", base, "--", name)
    begun = time.time()
    subprocess.run(["cargo", "build", "--profile", "ci", "--bin", "civvis_orders", "--locked"], cwd=REPO, check=True)
    print(f"SAME main: built in {time.time() - begun:.0f} s", flush=True)
    if mine.read_bytes() == Path(binary).read_bytes():
        raise SystemExit("SAME both programs are the same bytes: nothing was compared")
    result = live.compare(live.record(binary, games, base, jobs), made)
    print("SAME ladder:", live.line_of(result), flush=True)
    print(live.report(result))
    begun = time.time()
    old = play(Path(binary), games, jobs)
    print(f"SAME main: {sum(map(len, old.values())):,} answers in {time.time() - begun:.0f} s", flush=True)
    total, different, keys = 0, 0, collections.Counter()
    for task, was in old.items():
        now = new[task]
        total += max(len(was), len(now))
        odd = [at for at, pair in enumerate(zip(was, now)) if pair[0] != pair[1]]
        odd += list(range(min(len(was), len(now)), max(len(was), len(now))))
        different += len(odd)
        print(f"SAME {task[0]} {task[1]}{' as today' if task[2] else ''}: {len(was)} answers, {len(odd)} differ", flush=True)
        for number, at in enumerate(odd):
            words = apart(was[at] if at < len(was) else "none", now[at] if at < len(now) else "none")
            keys.update(word.split(":")[0] for word in words)
            if number < 6:
                turn = json.loads(was[at]).get("turn") if at < len(was) and was[at].startswith("{") else None
                print(f"   answer {at}, turn {turn}")
                for word in words[:6]:
                    print("     ", word[:900])
    print(f"SAME Workshop plans: {different} of {total:,} whole answers differ; by key {dict(keys)}", flush=True)
    git("checkout", "HEAD", "--", *kept)
    if different or result["changed"] or result["trouble"]:
        raise SystemExit("SAME: not the same")
