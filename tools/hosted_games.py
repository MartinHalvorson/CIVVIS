#!/usr/bin/env python3
"""Play a study's games on GitHub's runners instead of on this machine.

    python3 tools/hosted_games.py play -- --difficulty deity --turns 120 \\
        --deployment-genome --live-genome genome.txt --games 96 --out arm.jsonl
    python3 tools/deity_gene_screen.py run --hosted --profile rhai-5-live ...
    python3 tools/hosted_games.py play --program clock_export --runs shapes.txt

`play` takes the arguments of one run of `gene_screen`, or of the program that
`--program` names (`PROGRAMS`), and leaves the file its `--out` names, with the
rows that run would have written here. Several runs go together with `--runs
FILE`, one run's arguments on a line, or from Python (`play_all`), which is what
`deity_gene_screen.py run --hosted` does with the arms of a test.

What happens: the arguments, and the files they name, go to
`.github/workflows/games-manual-only.yml`. One job builds the program at the
commit asked for (HEAD, which has to be on GitHub), a few jobs play a part of
every run each (`gene_screen --slice I/N`, or a range of the run's seeds), and
this tool fetches their rows and joins them. A game is nearly always the same
game there as on a Mac: on 2026-12-25 all of 200 Deity games agreed, and 119 of
120 clock games (docs/FLOAT_DETERMINISM.md). So play both arms of a paired test
on one kind of machine. The times on the rows are the runner's: never compare
those between machines.

The runners are the ones pull requests are checked on, forty at a time for
everybody. So a batch asks for few of them (`runners_for`), waits its turn
behind `BATCHES` others, and gets what is free when its build is done
(`share`, which the workflow asks): five minutes earlier says little.
"""

from __future__ import annotations

import argparse
import base64
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
from dataclasses import dataclass
import datetime as dt
import json
import math
import os
from pathlib import Path
import re
import secrets
import shlex
import subprocess
import sys
import tempfile
import time
from typing import Any, Callable, Sequence
import zlib

try:
    import fcntl
except ImportError:  # Windows, where nothing keeps two callers apart
    fcntl = None

ROOT = Path(__file__).resolve().parent.parent
WORKFLOW = "games-manual-only.yml"
#: GitHub's words for a request it refused because the hour's 5,000 are used up.
#: They belong to the account, and every session on every machine draws on them.
#: A batch waits hours for its turn and an hour for its games, and one refused
#: look used to end it: on 2026-12-27 07:22Z four batches of one computer, one
#: of them already playing, ended within two minutes.
LIMIT_REACHED = re.compile(r"rate limit (?:already )?exceeded|exceeded a secondary rate limit", re.IGNORECASE)
LIMIT_WAIT = 300
#: Longer than the hour after which GitHub counts from nothing again.
LIMIT_PATIENCE = 5400
#: A job of the workflow holds a runner, so there a refusal ends the look.
IN_THE_WORKFLOW = os.environ.get("GITHUB_ACTIONS") == "true"
#: Between two looks at a batch, or at the batches before it.
LOOK_SECONDS = 60
#: Held from the look for a free place until the batch is there to be counted.
START_LOCK = Path.home() / ".civvis-hosted-games.lock"
#: `gene_screen` flags that ask for something other than a batch of games.
NOT_A_BATCH = ("--analyze", "--list", "--append", "--slice", "--replay-game", "--replay-flip",
               "--replay-target", "--replay-family", "--journal")
#: The runner's own: where the rows go and how many games it plays at a time.
SET_THERE = {"--out": 1, "--jobs": 1, "--quiet": 0}
#: GitHub takes 65,535 characters of input for a run, over all of them.
MOST_INPUT = 60_000
#: The most runners one batch asks for, and how many batches go at a time. A
#: batch holds one runner for the four to six minutes of its build and the
#: others for about three, so three batches seldom play at the same moment.
MOST_RUNNERS = 10
BATCHES = 3
#: And how many while GitHub has runners to spare: ten free beyond the gate's
#: part. In an hour of 2026-12-28 (04:05Z on) that was so in 23 minutes of the
#: sixty, and a batch that needed eleven of them waited 112 minutes for a place.
BATCHES_IN_A_LULL = 8
#: How often a waiting batch counts the jobs, which asks GitHub about every run
#: under way: each so many looks.
LOOKS_A_COUNT = 3
#: The most runners all batches under way may *need* between them, however
#: long the gate's queue is. Three batches held 24 of the forty (2026-12-26
#: 02:22Z): in those two hours the gate's jobs waited .9 minutes (the middle
#: one) while games held four to nine runners, 2.0 while they held 10 to 15,
#: and 6.3 beyond that. That evening replayed with ten for the games: 327 s in
#: the middle, with five 122 s, with three 55 s (#10288).
MOST_NEEDED = 5
#: What a batch needs, at the end of its name, where the next one reads it.
NEEDS = re.compile(r"-needs(\d+)$")
#: After that a batch waits for a free place only: small ones started on other
#: computers could go before a large one for good.
LONGEST_WAIT = 7200
#: And this long in the workflow, where the wait holds a runner itself.
LONGEST_WAIT_THERE = 2400
#: How many jobs run at a time for the whole account, and how many of them stay
#: free for the gate: a pull request with Rust in it asks for about ten at once.
ALL_RUNNERS = 40
LEFT_FREE = 10
#: Seconds from one game's end to the next on a runner with its cores all busy:
#: 3.3 for Deity games of 120 turns (#9654).
SECONDS_A_GAME = 3.5
#: The same for a game played to its end, as the standard screen's are: 3,400 of
#: them took two runners 134 and 131 minutes (2026-12-27).
SECONDS_A_WHOLE_GAME = 4.7
#: The turns that number is for. Deity games against five RHAI rivals asked to
#: turn 150 took 3.9 to 4.9 seconds, and to turn 250 6.4 to 7.5 (2,200 games).
TURNS_OF_A_GAME = 120
CLOCK_SECONDS_A_GAME = 6.0
#: The tables of an Elo run: six seats to turn 250, or two that take less. 3,000
#: six-player ones took two runners 162 and 147 minutes (2026-12-27). At the 4.0
#: counted before, the slower was 18 minutes from the end of its job.
ELO_SECONDS_A_TABLE = 6.5
#: What a runner is asked to play for, and the most when the gate needs the
#: others. Some runners are half again as slow as others: of five with 600 games
#: to turn 150 each, three were done after 40 to 50 minutes and two were stopped
#: at 60 (2026-12-25). So the job ends after three hours.
SECONDS_A_RUNNER = 180
MOST_SECONDS_A_RUNNER = 100 * 60
#: The most play in one batch, over all its runners: ten for 35 minutes.
MOST_SECONDS_A_BATCH = MOST_RUNNERS * 35 * 60


@dataclass(frozen=True)
class Program:
    """A program whose games can be played in parts."""

    #: Where the flags it reads stand, each as a quoted word.
    source: tuple[str, ...]
    #: Flags that ask for something other than a batch of games.
    not_a_batch: tuple[str, ...]
    seconds_a_game: float
    #: Whether a game is its seed's alone: game K of a run is the first game of
    #: a run that starts K seeds later, and a row names its game by the seed.
    #: Such a program writes its rows to standard output, without a header; its
    #: `--out` is this tool's.
    by_seed: bool = False


PROGRAMS = {
    # Not by seed: a game's index decides its rivals, its seat and its draw.
    "gene_screen": Program(("src/bin/gene_screen.rs", "src/bin/gene_screen"), NOT_A_BATCH,
                           SECONDS_A_GAME),
    # What a clock costs is a question for one machine.
    "clock_export": Program(("src/bin/clock_export.rs",), ("--time-clocks",), CLOCK_SECONDS_A_GAME,
                            by_seed=True),
    # The stretches that `--list` prints (`elo_run.py play --hosted`).
    "strategy_elo": Program(("src/bin/strategy_elo.rs",), ("--list", "--one-seat"),
                            ELO_SECONDS_A_TABLE, by_seed=True),
    # The same tables, read as they go: what the Game Elo is fitted on.
    "odds_export": Program(("src/bin/odds_export.rs",), ("--replay",), ELO_SECONDS_A_TABLE,
                           by_seed=True),
}


class Refused(Exception):
    """The batch cannot be played, and why."""


# --- the plan: what goes to the runners -------------------------------------


def value_of(args: Sequence[str], flag: str) -> str | None:
    """The word after `flag`, as `gene_screen` reads it."""
    at = args.index(flag) if flag in args else -1
    return args[at + 1] if 0 <= at < len(args) - 1 else None


def games_of(args: Sequence[str]) -> int:
    games = value_of(args, "--games")
    if games is None or not games.isdigit() or int(games) == 0:
        raise Refused("say how many games: --games N")
    return int(games)


def first_seed_of(args: Sequence[str], program: str) -> int | None:
    """The seed of a run's first game, where its rows are told apart by seed."""
    if not PROGRAMS[program].by_seed:
        return None
    seed = value_of(args, "--start-seed")
    if seed is None or not seed.isdigit():
        raise Refused("say which games: --start-seed N")
    return int(seed)


def is_a_file(word: str) -> bool:
    try:
        return Path(word).is_file()
    except OSError:
        # A list of eighty genes is longer than a file name may be.
        return False


def plan_of(runs: Sequence[Sequence[str]], program: str = "gene_screen") -> dict[str, Any]:
    """The runs without what is set on the runner, their files inside."""
    files: list[str] = []
    planned = []
    for args in runs:
        for flag in PROGRAMS[program].not_a_batch:
            if flag in args:
                raise Refused(f"{flag} is not a batch of games: run it here")
        games_of(args)
        first_seed_of(args, program)
        if not value_of(args, "--out"):
            raise Refused("say where the rows go: --out FILE")
        kept: list[Any] = []
        skip = 0
        for word in args:
            if skip:
                skip -= 1
            elif word in SET_THERE:
                skip = SET_THERE[word]
            elif not word.startswith("--") and is_a_file(word):
                text = Path(word).read_text(encoding="utf-8")
                if text not in files:
                    files.append(text)
                kept.append({"file": files.index(text)})
            else:
                kept.append(word)
        planned.append(kept)
    return {"program": program, "runs": planned, "files": files}


def packed(plan: dict[str, Any]) -> str:
    text = base64.b64encode(zlib.compress(json.dumps(plan).encode(), 9)).decode()
    if len(text) > MOST_INPUT:
        raise Refused(f"the batch is {len(text):,} characters and GitHub takes {MOST_INPUT:,}: "
                      "play fewer arms at a time")
    return text


def unpacked(text: str) -> dict[str, Any]:
    return json.loads(zlib.decompress(base64.b64decode(text)))


def seconds_of(args: Sequence[str], program: str) -> float:
    """What one game of a run costs: more where it goes on for long. The screen's
    games go to their end unless `--turns` cuts them."""
    turns = value_of(args, "--turns") or ""
    if program == "gene_screen" and not turns:
        return SECONDS_A_WHOLE_GAME
    longer = int(turns) / TURNS_OF_A_GAME if turns.isdigit() else 1.0
    return PROGRAMS[program].seconds_a_game * max(1.0, longer)


def runners_for(games: int, seconds_a_game: float = SECONDS_A_GAME) -> tuple[int, int]:
    """How many runners a batch of `games` asks for, and how many it needs to
    be done before its jobs run out of time."""
    seconds = games * seconds_a_game
    needed = math.ceil(seconds / MOST_SECONDS_A_RUNNER)
    if seconds > MOST_SECONDS_A_BATCH:
        most = int(MOST_SECONDS_A_BATCH / seconds_a_game)
        raise Refused(f"{games:,} games are too many for one batch: at most {most:,}")
    return max(needed, min(math.ceil(seconds / SECONDS_A_RUNNER), MOST_RUNNERS)), needed


# --- on the runner -----------------------------------------------------------


def share(asked: int, least: int, busy: int) -> int:
    """How many of the runners a batch asked for it gets, with `busy` jobs
    running or waiting: what is free beyond the gate's part, and never fewer
    than it needs to be done in time, so that a busy hour makes a batch slow
    and not endless.

    Not a fifth of them either, which was two for a large batch and so six for
    `BATCHES` of them. A burst of pull requests fills the forty by itself: with
    two real ones (2026-12-24 21:20Z, 2026-12-25 04:00Z) played again, 38% and
    20% of the gate's jobs waited over five minutes while games held six
    runners, 2% and 9% while they held three."""
    return min(asked, max(ALL_RUNNERS - LEFT_FREE - busy, least))


def busy_runners(now: dt.datetime, enough: int | None = None) -> int:
    """The jobs that hold a runner or wait for one, over all workflows. With
    `enough`, more runs than that are not asked about: each has a job at least."""
    runs = [run for status in ("in_progress", "queued")
            for run in api(f"actions/runs?status={status}&per_page=100")["workflow_runs"]
            # GitHub lists a few dead runs as queued for good.
            if age(run, now) < 6 * 3600]
    if enough is not None and len(runs) > enough:
        return len(runs)
    with ThreadPoolExecutor(8) as pool:
        jobs = pool.map(lambda run: api(f"actions/runs/{run['id']}/jobs?per_page=100")["jobs"], runs)
        return sum(job["status"] in ("in_progress", "queued") for some in jobs for job in some)


def part_by_seed(args: Sequence[str], slice_: int, of: int) -> list[str]:
    """The run that is slice `slice_` of `of` of a run whose games are their
    seeds': a range of them, or nothing."""
    games, seed = games_of(args), int(value_of(args, "--start-seed") or 0)
    first, end = games * slice_ // of, games * (slice_ + 1) // of
    if first == end:
        return []
    part = list(args)
    part[part.index("--games") + 1] = str(end - first)
    part[part.index("--start-seed") + 1] = str(seed + first)
    return part


def play_slice(plan: dict[str, Any], index: int, of: int, binary: str, out: Path,
               run: Callable[..., Any] = subprocess.run) -> None:
    """Play this runner's games of every run, the rows of run K to `K.jsonl`."""
    out.mkdir(parents=True, exist_ok=True)
    by_seed = PROGRAMS[plan.get("program", "gene_screen")].by_seed
    names = []
    for number, text in enumerate(plan["files"]):
        path = out.parent / f"{out.name}-file-{number}.txt"
        path.write_text(text, encoding="utf-8")
        names.append(str(path))
    for number, planned in enumerate(plan["runs"]):
        args = [names[word["file"]] if isinstance(word, dict) else word for word in planned]
        # Turned by one for each run, so that the runs which do not divide
        # evenly leave their longer slices on different runners.
        slice_ = (index + number) % of
        jobs, rows = str(os.cpu_count() or 4), out / f"{number}.jsonl"
        if by_seed:
            args = part_by_seed(args, slice_, of)
            if not args:
                continue
            with rows.open("w", encoding="utf-8") as file:
                run([binary, *args, "--jobs", jobs], check=True, stdout=file)
        else:
            if slice_ >= games_of(args):
                continue
            run([binary, *args, "--slice", f"{slice_}/{of}", "--jobs", jobs,
                 "--out", str(rows), "--quiet"], check=True, stdout=subprocess.DEVNULL)
        print(f"run {number}: slice {slice_}/{of} played", flush=True)


# --- the rows back -----------------------------------------------------------


def joined(parts: Sequence[Path], games: int, name: str, first_seed: int | None = None) -> str:
    """The rows of one run from its slices, in the order of its games. With a
    `first_seed` a row's game is told by its seed, and there is no header."""
    header: str | None = None
    rows: dict[int, list[str]] = {}
    for part in parts:
        lines = part.read_text(encoding="utf-8").splitlines()
        if not lines:
            raise Refused(f"{name}: a runner sent an empty file")
        if first_seed is None:
            top = lines.pop(0)
            if header is None:
                header = top
            elif top != header:
                raise Refused(f"{name}: the runners' headers differ, so they did not play one batch")
        mine: dict[int, list[str]] = {}
        for line in lines:
            row = json.loads(line)
            game = row["game"] if first_seed is None else row["seed"] - first_seed
            mine.setdefault(int(game), []).append(line)
        twice = rows.keys() & mine.keys()
        if twice:
            raise Refused(f"{name}: game {min(twice)} was played twice")
        rows.update(mine)
    missing = sorted(set(range(games)) - rows.keys())
    if missing:
        raise Refused(f"{name}: {len(missing)} of {games} games did not come back")
    top_line = [] if header is None else [header]
    return "\n".join([*top_line, *(line for game in sorted(rows) for line in rows[game])]) + "\n"


# --- GitHub ------------------------------------------------------------------


def gh(*args: str, stdin: str | None = None) -> str:
    """`gh`, asked again when GitHub had a hiccup, and until the next hour's
    requests are there when this hour's are used up."""
    pauses, waited = [5, 20], 0
    while True:
        done = subprocess.run(["gh", *args], input=stdin, capture_output=True, text=True, cwd=ROOT)
        if done.returncode == 0:
            return done.stdout
        if LIMIT_REACHED.search(done.stderr) and waited < LIMIT_PATIENCE and not IN_THE_WORKFLOW:
            if not waited:
                say(f"this hour's requests to GitHub are used up: it asks again every {LIMIT_WAIT // 60} minutes")
            waited += LIMIT_WAIT
            time.sleep(LIMIT_WAIT)
        elif pauses and "HTTP 4" not in done.stderr:
            time.sleep(pauses.pop(0))
        else:
            break
    raise Refused(f"gh {' '.join(args[:2])}: {done.stderr.strip()[-400:]}")


def api(path: str, *args: str, stdin: str | None = None) -> Any:
    text = gh("api", f"repos/{{owner}}/{{repo}}/{path}", *args, stdin=stdin)
    return json.loads(text) if text.strip() else None


def git(*args: str) -> subprocess.CompletedProcess:
    return subprocess.run(["git", "-C", str(ROOT), *args], capture_output=True, text=True)


def commit_to_play(asked: str | None, program: str = "gene_screen") -> str:
    """The commit to build: one GitHub has, whose program can play a part."""
    if asked is None and git("status", "--porcelain", "--untracked-files=no").stdout.strip():
        raise Refused("this checkout has changes that are not committed, and the runners would "
                      "play without them: commit and push, or name a --commit")
    commit = git("rev-parse", "--verify", f"{asked or 'HEAD'}^{{commit}}").stdout.strip()
    if not commit:
        raise Refused(f"no such commit here: {asked}")
    part, where = ('"--start-seed"' if PROGRAMS[program].by_seed else '"--slice"'), PROGRAMS[program].source
    if git("grep", "-q", part, commit, "--", *where).returncode:
        raise Refused(f"{program} at {commit[:10]} cannot play a slice yet: merge main into it")
    try:
        api(f"commits/{commit}", "--jq", "{sha}")
    except Refused as why:
        raise Refused(f"GitHub does not have {commit[:10]}: push it first ({why})") from why
    return commit


def check_flags(runs: Sequence[Sequence[str]], commit: str, program: str = "gene_screen") -> None:
    """Refuse a flag that the program does not read at `commit`.

    It refuses one itself, but when its turn comes: on 2026-12-25 a second arm
    with a flag of another branch cost the build, the first arm and five
    runners. `gene_screen` knows the flags of its table (`gene_screen/flags.rs`),
    where this finds them; the retired ones there pass here and stop the run."""
    known = set(git("grep", "-hoE", '"--[a-z0-9-]+', commit, "--",
                    *PROGRAMS[program].source).stdout.split())
    unknown = sorted({word for args in runs for word in args
                      if word.startswith("--") and word not in SET_THERE and f'"{word}' not in known})
    if unknown:
        raise Refused(f"{program} at {commit[:10]} does not read {' '.join(unknown)}")


def age(run: dict[str, Any], now: dt.datetime) -> float:
    return (now - dt.datetime.fromisoformat(run["created_at"].replace("Z", "+00:00"))).total_seconds()


def say(text: str) -> None:
    print(f"[hosted_games] {text}", file=sys.stderr, flush=True)


@contextmanager
def one_start_at_a_time():
    """Hold this computer's other callers from looking for a free place until
    this one's run is there to be counted: three arms started together each saw
    the same free place, and five batches played (2026-12-25)."""
    with open(START_LOCK, "w", encoding="utf-8") as lock:
        if fcntl:
            try:
                fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            except BlockingIOError:
                say("another batch from this computer starts first: this one waits")
                fcntl.flock(lock, fcntl.LOCK_EX)
        yield


def needed_by(run: dict[str, Any]) -> int:
    """The runners a batch under way said it needs. An older copy of the tool
    says up to ten, and is given `MOST_NEEDED`."""
    said = NEEDS.search(run.get("display_title") or "")
    return min(int(said[1]), MOST_NEEDED) if said else 1


def a_lull() -> bool:
    """Whether GitHub has the runners of one more batch to spare: ten free
    beyond the gate's part, and so nobody waiting."""
    most = ALL_RUNNERS - LEFT_FREE - MOST_RUNNERS
    try:
        return busy_runners(dt.datetime.now(dt.timezone.utc), enough=most) <= most
    except Refused:
        return False


def my_turn(least: int) -> None:
    """Wait until fewer than `BATCHES` batches play, and those leave the
    `least` runners this one needs within `MOST_NEEDED`; or until GitHub has
    runners to spare, with up to `BATCHES_IN_A_LULL` of them."""
    told, began, looks = False, time.monotonic(), 0
    while True:
        runs = [run for run in api(f"actions/workflows/{WORKFLOW}/runs?per_page=30")["workflow_runs"]
                if run["status"] != "completed"]
        needed = sum(map(needed_by, runs))
        if len(runs) < BATCHES and (needed + least <= MOST_NEEDED
                                    or time.monotonic() - began > LONGEST_WAIT):
            return
        if len(runs) < BATCHES_IN_A_LULL and looks % LOOKS_A_COUNT == 0 and a_lull():
            return
        looks += 1
        if not told:
            say(f"{len(runs)} batches are playing on at least {needed} runners, and this one needs "
                f"{least}: it waits for its turn")
            told = True
        time.sleep(LOOK_SECONDS)


def wait_behind(run: int, least: int) -> None:
    """The same turn once more, in the workflow: wait until the batches that
    came before this one leave it `least` runners within `MOST_NEEDED`, or
    until GitHub has runners to spare.

    `my_turn` is only as new as the working copy that starts the batch: of the
    first five after it was merged, four came from older copies, and two of
    those held 17 runners while 112 gate jobs waited (2026-12-26 04:31Z)."""
    began, looks = time.monotonic(), 0
    while time.monotonic() - began < LONGEST_WAIT_THERE:
        before = sum(needed_by(other) for other in api(f"actions/workflows/{WORKFLOW}/runs?per_page=30")["workflow_runs"]
                     if other["status"] != "completed" and other["id"] < run)
        if before + least <= MOST_NEEDED or (looks % LOOKS_A_COUNT == 0 and a_lull()):
            return
        looks += 1
        say(f"the batches before this one need {before} runners, and this one {least}: it waits")
        time.sleep(60)


def start(plan: str, commit: str, runners: int, least: int, program: str) -> int:
    """Start the workflow and say which run it is."""
    batch = f"{commit[:10]}-{secrets.token_hex(4)}-needs{least}"
    inputs = {"batch": batch, "commit": commit, "program": program, "least": str(least),
              "runners": json.dumps(list(range(runners))), "plan": plan}
    api(f"actions/workflows/{WORKFLOW}/dispatches", "--method", "POST", "--input", "-",
        stdin=json.dumps({"ref": "main", "inputs": inputs}))
    for _ in range(24):
        time.sleep(5)
        runs = api(f"actions/workflows/{WORKFLOW}/runs?per_page=30")["workflow_runs"]
        for run in runs:
            if batch in run["display_title"]:
                return run["id"]
    raise Refused(f"GitHub took the batch {batch} and shows no run for it")


def finish(state: dict[str, Any]) -> None:
    """Wait for the run and write every file it was asked for."""
    run = state["run"]
    while True:
        now = api(f"actions/runs/{run}", "--jq", "{status, conclusion}")
        if now["status"] == "completed":
            break
        time.sleep(LOOK_SECONDS)
    if now["conclusion"] != "success":
        raise Refused(f"run {run} ended in {now['conclusion']}: `gh run view {run} --log-failed` "
                      f"has why; after `gh run rerun {run} --failed`, `fetch` brings its rows")
    with tempfile.TemporaryDirectory(prefix="hosted-games-") as folder:
        gh("run", "download", str(run), "--dir", folder, "--pattern", "games-*")
        texts = [joined(sorted(Path(folder).glob(f"games-*/{number}.jsonl")), wanted["games"],
                        Path(wanted["out"]).name, wanted.get("first_seed"))
                 for number, wanted in enumerate(state["runs"])]
    for wanted, text in zip(state["runs"], texts):
        out = Path(wanted["out"])
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_text(text, encoding="utf-8")


def play_all(runs: Sequence[Sequence[str]], commit: str | None = None,
             runners: int | None = None, program: str = "gene_screen") -> None:
    """Play every run of `runs` (its arguments, without the program) on
    GitHub's runners and leave the files their `--out` name."""
    if not runs:
        return
    plan = packed(plan_of(runs, program))
    games = sum(games_of(args) for args in runs)
    commit = commit_to_play(commit, program)
    check_flags(runs, commit, program)
    seconds = sum(games_of(args) * seconds_of(args, program) for args in runs)
    count, least = runners_for(games, seconds / games)
    if runners:
        count = max(1, min(runners, MOST_RUNNERS))
    # Each runner then has a game of the longest run, so none sends nothing.
    count = min(count, max(games_of(args) for args in runs))
    least = min(least, count)
    began = time.monotonic()
    with one_start_at_a_time():
        my_turn(least)
        run = start(plan, commit, count, least, program)
    state = {"run": run, "runs": [{"out": str(Path(value_of(args, "--out") or "").resolve()),
                                   "games": games_of(args),
                                   "first_seed": first_seed_of(args, program)} for args in runs]}
    kept = Path(state["runs"][0]["out"]).parent / f"hosted-run-{run}.json"
    kept.parent.mkdir(parents=True, exist_ok=True)
    kept.write_text(json.dumps(state, indent=1) + "\n", encoding="utf-8")
    say(f"run {run}: {games} games in {len(runs)} run(s) at {commit[:10]} on {count} runner(s), "
        "or fewer if the gate needs them")
    say(f"if this stops before the rows are here: python3 tools/hosted_games.py fetch {kept}")
    finish(state)
    say(f"{games} games are back after {(time.monotonic() - began) / 60:.1f} min")


def main(argv: Sequence[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=(__doc__ or "").splitlines()[0])
    sub = parser.add_subparsers(dest="command", required=True)
    play = sub.add_parser("play", help="play one run, or a list of them, on GitHub's runners")
    play.add_argument("--program", choices=PROGRAMS, default="gene_screen")
    play.add_argument("--runs", type=Path, help="a file with one run's arguments on each line")
    play.add_argument("--commit", help="the commit to build (default: HEAD, which must be pushed)")
    play.add_argument("--runners", type=int, help=f"at most {MOST_RUNNERS} (default: by the games)")
    play.add_argument("args", nargs=argparse.REMAINDER, help="-- and the program's arguments")
    fetch = sub.add_parser("fetch", help="bring the rows of a run that was started before")
    fetch.add_argument("state", type=Path, help="the hosted-run-*.json that `play` wrote")
    slice_ = sub.add_parser("slice", help="on a runner: play its part of the plan in $PLAN")
    slice_.add_argument("--index", type=int, required=True)
    slice_.add_argument("--of", type=int, required=True)
    slice_.add_argument("--binary", required=True)
    slice_.add_argument("--out", type=Path, required=True)
    share_ = sub.add_parser("share", help="on a runner: the runners this batch gets now")
    share_.add_argument("--asked", required=True, help="a JSON list, one number for each runner")
    share_.add_argument("--least", type=int, required=True)
    share_.add_argument("--run", type=int, help="wait first for the batches that came before this run")
    args = parser.parse_args(argv)
    try:
        if args.command == "slice":
            play_slice(unpacked(os.environ["PLAN"]), args.index, args.of, args.binary, args.out)
        elif args.command == "share":
            asked, args.least = len(json.loads(args.asked)), min(args.least, MOST_NEEDED)
            try:
                if args.run:
                    wait_behind(args.run, args.least)
                busy = busy_runners(dt.datetime.now(dt.timezone.utc))
            except Refused as error:
                # Most likely in a busy hour, so it is taken for one.
                say(f"the jobs cannot be counted, so no runner counts as free: {error}")
                busy = ALL_RUNNERS
            got = share(asked, args.least, busy)
            say(f"{busy} jobs run or wait for a runner: {got} of {asked} for this batch")
            print(json.dumps(list(range(got))))
        elif args.command == "fetch":
            finish(json.loads(args.state.read_text(encoding="utf-8")))
        else:
            alone = [word for word in args.args if word != "--"]
            listed = args.runs.read_text(encoding="utf-8").splitlines() if args.runs else []
            runs = [alone] if alone else []
            runs += filter(None, (shlex.split(line, comments=True) for line in listed))
            if not runs:
                raise Refused("say what to play: -- and a run's arguments, or --runs FILE")
            play_all(runs, args.commit, args.runners, args.program)
    except Refused as why:
        print(f"hosted_games: {why}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
