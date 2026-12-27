"""TEMPORARY, for one run of a draft: the recorded games decided by this branch and by
main's version of the files it changes. Every answer has to be the same."""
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
    # The app's template world has cities. main lays the ground first and takes them off
    # afterwards, and with them whatever the host said was pillaged there. That repair goes
    # into main's side first, so that nothing else may differ. Then main as it is.
    mirror = REPO / "src/mirror.rs"
    text = mirror.read_text()
    lay = "    board::lay_terrain(&mut game, snapshot, blank);\n    game\n}"
    assert text.count(lay) == 1
    mirror.write_text(text.replace(lay, "    if !blank {\n        game.clear_mirror_cities();\n    }\n" + lay))
    wrong = False
    for repaired in (True, False):
        side = "main with the pillage repair" if repaired else "main as it is"
        if not repaired:
            git("checkout", base, "--", "src/mirror.rs")
        begun = time.time()
        subprocess.run(["cargo", "build", "--profile", "ci", "--bin", "civvis_orders", "--locked"], cwd=REPO, check=True)
        print(f"SAME {side}: built in {time.time() - begun:.0f} s", flush=True)
        if mine.read_bytes() == Path(binary).read_bytes():
            raise SystemExit("SAME both programs are the same bytes: nothing was compared")
        if repaired:
            result = live.compare(live.record(binary, games, base, jobs), made)
            print(f"SAME {side}, ladder:", live.line_of(result), flush=True)
            print(live.report(result))
            wrong |= bool(result["changed"] or result["trouble"])
        old = play(Path(binary), games, jobs)
        total = different = 0
        for task, was in old.items():
            now = new[task]
            total += max(len(was), len(now))
            apart = [at for at, pair in enumerate(zip(was, now)) if pair[0] != pair[1]]
            apart += list(range(min(len(was), len(now)), max(len(was), len(now))))
            different += len(apart)
            print(f"SAME {side}: {task[0]} {task[1]}: {len(was)} answers, {len(apart)} differ", flush=True)
            for at in apart[:2]:
                print("   main:", was[at][:700] if at < len(was) else None)
                print("   mine:", now[at][:700] if at < len(now) else None)
        print(f"SAME {side}, Workshop plans: {different} of {total:,} whole answers differ", flush=True)
        wrong |= repaired and different > 0
    git("checkout", "HEAD", "--", *kept)
    if wrong:
        raise SystemExit("SAME: not the same")
