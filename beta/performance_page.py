#!/usr/bin/env python3
"""The Performance page's figures: how long the simulator takes to play a game.

    performance_page.py <source_tree>              print the record as JSON
    performance_page.py <source_tree> <page.html>  write it into the page
    performance_page.py --self-play <batches_dir> <out.json>
                                                rebuild the timing snapshot

The Performance page (`beta/performance.html`, served at
`<lane>/charts/civvis-performance/`, the address it states itself) is
CIVVIS's own page in the site list: the entry that
opens under CIVVIS (operator 2026-11-21: "performance should be a page
similar to the home/ and other similar pages (musings/research/) etc. we want
the civvis performance charts there. fastest game video. p1, p10, p50, p90,
p99 times for games for self-play games."). It carries nine things:

- **CIVVIS computer control: game speed over time**, at its top (operator
  2026-11-24: "we should be benchmarking our civvis computer control games
  time end to end and that number show flow through to a performance chart
  (civvis comptuer control games speed over time) and be a top chart for
  civvis performance"): how long one game takes with CIVVIS at the controls
  of Civilization VI itself, end to end, day by day. `control_times.control`
  works it out of the run ledger (`results.jsonl` on the `ledger` branch) as
  it stands when the site is published, so it moves with every finished game
  and nothing of it is committed.
- **how many times faster than a game played by hand**, under it
  (operator 2026-11-22: "at the top of civvis performance we want to
  calculate a multiplier on the theoretical and experimetnal throughput of
  the simualtor. and the calculations. baeline is 5 hrs for manually played
  game."): the readings of `data/performance/speedup_timeline.json`, the
  ledger the speed timeline under them is drawn from, as two tables with
  the sum beside every figure. `speedup_timeline.worked` works them out;
  nothing of them is written in the page. Under them the same benchmarks
  stand processor by processor (operator 2026-11-22: "we should have a
  table in civvis performance that has our benchmarks (and age) across each
  processor. we should also list the single thread score and multithread
  score from the website"): the processors of
  `data/performance/processors.json`, the one the benchmarks were run on as
  measured and every other worked out from the website's two scores.
- **the speed timeline**, the same figures as a line: each way of playing
  where its multiplier puts it, 1x at the right end, with the stops nothing
  has played yet and the goal past them. It was the home page's, over the
  videos, until 2026-11-24 (operator: "move the civvis performance timeline
  thing from home/ to the civvis performance section. middle of the page or
  so"). `speedup_timeline.timeline` works it out of the same ledger and it
  is the record's `timeline`. Under the line it says why the simulator's
  stop is so far from the real game's (operator 2026-11-24: "what is the
  main reason civvis is so much faster than firaxis civ 6? please try to
  explain that gap in the chart/timeline"): the two games as bars to one
  scale, the record's `timeline.gap`.
- **the headless game: fastest latency and highest throughput** (operator
  2026-12-09: "we should visibly benchmark headless game fastest latency and
  highest throughput"): the simulator with no screen to draw, at its two
  ends. Latency is one game from launching the program to its ending, one
  seat at a time on one thread and every seat planning at once; throughput is
  the games a second with a game on every core. Each is the record of
  `data/performance/headless_benchmark.json`, the runs of
  `tools/headless_benchmark.py`, for the standard game and two smaller ones,
  and the standard game's every-core figure is the games-per-minute record as
  well. `headless` reads them. `docs/HEADLESS_BENCHMARK.md` is the write-up.
- **each way of playing over time** (operator 2026-11-24: "in civvis
  performance, we should have charts studying the improvements rates of each
  of these over time"): a small chart for every stop of that line
  after the baseline, its readings by the day they were taken and the pace
  they have kept. `speedup_timeline.history` builds them from the same
  ledger, with the self-play tournament's batches beside the self-play
  benchmark.
- **the path through one game** (operator 2026-11-24: "we should try to
  reduce the path of civvis through civ 6 down to the computatoinal
  irreducability and should have a chart tracking the size/num of steps"):
  the actions of one self-play game from its first turn to its last, counted
  by `tools/path_steps.py` into `data/performance/path_steps.json`: how many
  steps, how many bytes, how many of the steps a unit's walk taken as one
  step would save, and what the same path costs with no agent deciding it.
  `path` reads the ledger. `docs/PATH_STEPS.md` is the write-up.
- **the fastest game on video**: the record videos of the site playing a
  complete game in real time, listed in
  `data/performance/fastest_game_videos.json`. The one with the shortest time
  is the page's video and the rest stand under it as the earlier records. A
  video is hosted on YouTube and the page links it (operator 2026-11-21:
  "website is a fast and light surface layer ... store the big stuff
  elsewhere"), so a new record is a line added to that file.
- **how long a self-play game takes**, at the 1st, 10th, 50th, 90th and 99th
  percentile: the wall-clock seconds of the gene-screen tournament batches'
  games, every seat a CIVVIS AI agent, six players on a Continents map at
  Online speed, 250 turns. The p10 is the time one game in ten beats, the p50
  the middle game, the p99 the time one game in a hundred runs past.
- **game time batch by batch**: the same five percentiles for every batch, so
  the chart shows the simulator getting faster build by build. The batches end
  on 2026-11-21; `days` carries it on from the benchmark hours, one a day
  (`daily_hours`, since 2026-12-23). It is drawn on
  Unreviewed Gen AI Charts since 2026-11-26, from this same record, as are the games
  by how long they took and the path's steps by kind.

The games are rows on the machine that plays them, not in the repository, so
the figures come from a snapshot, `data/performance/self_play_times.json`,
which `--self-play` rebuilds from the batch directories. A game is a seed:
every seat of a game writes a row with the same `secs`, the game's whole wall
time, and the first row of a seed is the game. A batch counts once it is
finished (its `analysis.json` is written); the batch still being played is
left out, because a few hundred of its games are too few for a 1st or a 99th
percentile to mean anything. Percentiles are nearest-rank on the games
themselves, taken when the snapshot is: the file holds the answers and a
coarse count of games per span of time for the chart, not the games.

These are a tournament's times, not a benchmark's: seven games are played at
once on one machine that is doing other work too, so a time moves with the
machine's load as well as with the code. The page says so.

Like the home page's tables this runs inside the script that publishes the
whole site, so what it cannot read costs the page its figures, said on
stderr, and never costs the site its publish. A lane is filled by its own
revision's copy of this script from its own revision's snapshot and record
videos (`fill` in `beta/publish.sh`): a refreshed snapshot or a new record
is on /test once it is on main, and on the front page once it is promoted.
"""

from __future__ import annotations

import datetime
import functools
import json
import math
import os
import pathlib
import re
import sys

import control_times
import elo_page
import page_slot
import self_play_hours
import speedup_timeline

SLOT = page_slot.named("performance-data")

#: The snapshot of the self-play games' times, in the source tree.
SELF_PLAY = pathlib.Path("data/performance/self_play_times.json")

#: The path through one game, reading by reading, in the source tree
#: (`tools/path_steps.py --record`).
PATH = pathlib.Path("data/performance/path_steps.json")

#: Where a turn goes at the controls of Civilization VI, measured from the
#: games' recordings (`tools/turn_split.py --record`).
TURN = pathlib.Path("data/performance/turn_split.json")

#: The parts of a turn the page has words for, in the file's order.
TURN_PARTS = ["others", "orders", "deciding"]

#: The headless benchmark's runs, in the source tree
#: (`tools/headless_benchmark.py --record`), and the games-per-minute runs
#: beside them, which are every-core runs of the standard game too.
HEADLESS = pathlib.Path("data/performance/headless_benchmark.json")
GAMES_PER_MINUTE = pathlib.Path("data/performance/games_per_minute.json")

#: The game the games-per-minute ledger's runs play, by its key in the
#: headless benchmark's.
STANDARD = "standard"

#: The two ways one game takes a turn, in the page's order.
MODES = ("sequential", "simultaneous")

#: How many kinds of step the page's chart of the newest reading names; the
#: rest stand together under one bar.
PATH_KINDS = 7

#: The record videos, in the source tree.
VIDEOS = pathlib.Path("data/performance/fastest_game_videos.json")

#: The percentiles the page shows, in its order (operator 2026-11-21: "p1,
#: p10, p50, p90, p99 times for games").
PERCENTILES = [1, 10, 50, 90, 99]

#: The windows, newest first: the newest finished batch, the batches that
#: finished in the last seven days counted back from it, and every batch.
WINDOWS = ["latest", "7", "all"]

#: The chart counts games in spans of time that each run 12% longer than the
#: one before, twenty to a tenfold: span `i` is 10^(i/20) seconds up to
#: 10^((i+1)/20). Game times spread over two and three tenfolds, and on even
#: spans of seconds the fast games would share one column.
SPANS_PER_TENFOLD = 20

#: The same for the spans a benchmark hour counts its games in
#: (`tools/self_play_hour.py` `SPANS_PER_TENFOLD`; a test holds them equal).
HOUR_SPANS_PER_TENFOLD = 40

#: A batch directory is named for the moment it began: `20261121T083532Z-db65`.
BATCH = re.compile(r"(\d{4})(\d{2})(\d{2})T\d{6}Z-[0-9a-f]+")

#: The table the snapshot keeps: a batch whose header says anything else is
#: left out, so the times are all of one kind of game.
SETUP = {"speed": "online", "turns": 250, "players": 6, "map": "continents", "all_seats": True}

#: A record video is a video on YouTube, named by its eleven-character id in
#: either of the two addresses YouTube gives for one.
VIDEO = re.compile(r"https://(?:www\.youtube\.com/watch\?v=|youtu\.be/)([\w-]{11})(?:[?&#].*)?")


def percentile(ordered: list[float], p: int) -> float:
    """The nearest-rank percentile of a sorted list: the smallest value with
    at least `p` percent of the values at or under it."""
    rank = max(1, math.ceil(p * len(ordered) / 100))
    return ordered[min(len(ordered), rank) - 1]


def span(secs: float, per_tenfold: int = SPANS_PER_TENFOLD) -> int:
    """The chart span a time falls in (see `SPANS_PER_TENFOLD`)."""
    return math.floor(per_tenfold * math.log10(secs))


def summary(games: list[tuple[float, int, str]]) -> dict:
    """What the page shows of a set of games, each `(secs, turn, victory)`:
    the five percentiles, the fastest game, the middle game's length in turns
    and in seconds a turn, and the games in each span of time."""
    ordered = sorted(secs for secs, _, _ in games)
    fastest = min(games)
    a_turn = sorted(secs / turn for secs, turn, _ in games)
    spans: dict[int, int] = {}
    for secs in ordered:
        spans[span(secs)] = spans.get(span(secs), 0) + 1
    return {
        "games": len(ordered),
        "p": [round(percentile(ordered, p), 1) for p in PERCENTILES],
        "fastest": {"secs": round(fastest[0], 1), "turn": fastest[1], "victory": fastest[2]},
        "slowest": round(ordered[-1], 1),
        "turns": int(percentile(sorted(turn for _, turn, _ in games), 50)),
        "a_turn": round(percentile(a_turn, 50), 3),
        "spans": {str(i): n for i, n in sorted(spans.items())},
    }


def batch_games(directory: pathlib.Path) -> tuple[list[tuple[float, int, str]], str] | None:
    """One batch's games as `(secs, turn, victory)`, a game per seed, and the
    commit its build was made from. `None` for a batch whose header is not
    the table in `SETUP`, or with no game that has a time."""
    games: dict[int, tuple[float, int, str]] = {}
    commit = ""
    for rows in sorted(directory.glob("rows*.jsonl")):
        with rows.open(encoding="utf-8") as lines:
            for line in lines:
                try:
                    row = json.loads(line)
                except ValueError:
                    continue
                if row.get("kind") == "header":
                    if any(row.get(key) != value for key, value in SETUP.items()):
                        return None
                    build = row.get("build")
                    commit = commit or str((build if isinstance(build, dict) else {}).get("commit") or "")
                    continue
                if row.get("kind") != "game" or row.get("seed") in games:
                    continue
                secs, turn = row.get("secs"), row.get("turn")
                if isinstance(secs, (int, float)) and math.isfinite(secs) and secs > 0 and isinstance(turn, int) and turn >= 1:
                    games[row["seed"]] = (float(secs), turn, str(row.get("victory") or ""))
    return (list(games.values()), commit) if games else None


def snapshot(batches: pathlib.Path) -> dict:
    """Every finished batch under a gene-screen state directory's `batches/`,
    oldest first, and the three windows, as the snapshot file holds them."""
    out, played = [], []
    for directory in sorted(p for p in batches.iterdir() if p.is_dir() and BATCH.fullmatch(p.name)):
        if not (directory / "analysis.json").is_file():
            continue  # still being played
        read = batch_games(directory)
        if not read:
            continue
        games, commit = read
        m = BATCH.fullmatch(directory.name)
        began = f"{m[1]}-{m[2]}-{m[3]}"
        newest = max(p.stat().st_mtime for p in directory.glob("rows*.jsonl"))
        ended = datetime.datetime.fromtimestamp(newest, datetime.timezone.utc).date().isoformat()
        entry = {"batch": directory.name, "began": began, "ended": max(began, ended), "commit": commit[:9], **summary(games)}
        # A batch is one point of the timeline; only a window is drawn as a
        # distribution, so only a window keeps its spans.
        del entry["spans"]
        out.append(entry)
        played.append((entry, games))
    windows = {}
    if played:
        newest = max(entry["ended"] for entry, _ in played)
        since = (datetime.date.fromisoformat(newest) - datetime.timedelta(days=6)).isoformat()
        latest = max(played, key=lambda pair: (pair[0]["ended"], pair[0]["batch"]))[0]["batch"]
        kept = {
            "latest": [pair for pair in played if pair[0]["batch"] == latest],
            "7": [pair for pair in played if pair[0]["ended"] >= since],
            "all": played,
        }
        for key in WINDOWS:
            games = [game for _, batch in kept[key] for game in batch]
            fastest = min(kept[key], key=lambda pair: min(pair[1]))[0]["batch"]
            windows[key] = {
                "from": min(entry["began"] for entry, _ in kept[key]),
                "to": max(entry["ended"] for entry, _ in kept[key]),
                "batches": [entry["batch"] for entry, _ in kept[key]],
                **summary(games),
            }
            windows[key]["fastest"]["batch"] = fastest
    return {
        "about": "How long each self-play game took, in wall-clock seconds: the 1st, 10th, 50th, 90th and 99th percentile "
        "of every finished batch and of three windows, a game per seed. `spans` counts a window's games in spans of time "
        "twenty to a tenfold (span i is 10^(i/20) s up to 10^((i+1)/20) s). "
        "Rebuilt by `beta/performance_page.py --self-play`; read by the Performance page.",
        "setup": "6 players, Continents, Online speed, 250 turns, every seat a CIVVIS AI agent; seven games at a time on one machine",
        "taken": datetime.datetime.now(datetime.timezone.utc).date().isoformat(),
        "percentiles": PERCENTILES,
        "spans_per_tenfold": SPANS_PER_TENFOLD,
        "windows": windows,
        "batches": out,
    }


def written(data: dict) -> str:
    """The snapshot as its file holds it: a line per window and per batch, so
    a refresh's diff is the windows and the batches it added."""
    head = {key: value for key, value in data.items() if key not in ("windows", "batches")}
    flat = lambda value: json.dumps(value, separators=(",", ":"))
    windows = [f'  {json.dumps(key)}: {flat(value)}' for key, value in data["windows"].items()]
    batches = [flat(batch) for batch in data["batches"]]
    return (
        json.dumps(head, indent=1)[:-2]
        + ',\n "windows": {\n' + ",\n".join(windows) + "\n },"
        + '\n "batches": [\n' + ",\n".join(batches) + "\n ]\n}\n"
    )


def videos(listed: object) -> list[dict]:
    """The record videos, fastest first (the newest first among equals): each
    its YouTube watch page, its id, the time it shows a game played in, as
    seconds and as its title words it, the day it was posted, and its title.
    An entry that is not a YouTube link with a time is left out, said on
    stderr."""
    out = []
    for entry in listed if isinstance(listed, list) else []:
        found = VIDEO.fullmatch(str(entry.get("video") or "")) if isinstance(entry, dict) else None
        seconds = entry.get("seconds") if isinstance(entry, dict) else None
        if not found or isinstance(seconds, bool) or not isinstance(seconds, (int, float)) or not seconds > 0:
            print(f"performance_page: a record video is not a YouTube link with a time; left out ({entry!r})", file=sys.stderr)
            continue
        out.append(
            {
                "id": found[1],
                "video": f"https://www.youtube.com/watch?v={found[1]}",
                "seconds": seconds,
                "time": str(entry.get("time") or f"{seconds:g} seconds"),
                "posted": str(entry.get("posted") or ""),
                "title": str(entry.get("title") or ""),
            }
        )
    return sorted(out, key=lambda v: (v["seconds"], [-ord(c) for c in v["posted"]]))


def path(source: pathlib.Path) -> dict | None:
    """The path through one game, for the page: `readings`, oldest build first,
    and the newest build's steps by kind. `None` when the revision has no
    ledger, or one that cannot be read.

    A reading has the day it was `taken`, the `build` it was taken on (ten
    characters of the commit) and the day that was `built`, the `games` it is the mean of, their `turns`,
    the `steps` of the path and the `bytes` it takes written down, `kept`,
    the steps there would be with each unit's walk as one step, and `saved`,
    the steps that would save (`kept + saved` is `steps`). Where the reading
    has them it has the `instructions` the game took and the
    `replay_instructions` the same path took with no agent deciding, with
    `replay_share`, the second over the first. `steps_error` and
    `instructions_error` are the standard errors of those two means.

    `kinds` are the newest reading's steps by kind, most first, the
    `PATH_KINDS` most common by name and the rest as one row (`rest: true`,
    with how many `kinds` it stands for). A one-hex move's row is split: the
    steps that stay (`kept`) and the ones a walk as one step would save
    (`saved`).
    """
    try:
        book = json.loads((source / PATH).read_text(encoding="utf-8"))
        readings = []
        in_order = sorted(book["readings"], key=lambda reading: reading.get("built") or reading["taken"])
        for taken in in_order:
            steps, saved = int(taken["steps"]), int(taken["hops"]) - int(taken["walks"])
            if steps <= 0 or saved < 0 or saved > steps:
                raise ValueError("a reading whose steps do not add up")
            row = {
                "taken": str(taken["taken"])[:10],
                "built": str(taken.get("built") or taken["taken"])[:10],
                "build": str(taken.get("build") or "")[:10],
                "games": int(taken["games"]),
                "turns": float(taken["turns"]),
                "steps": steps,
                "bytes": int(taken["bytes"]),
                "kept": steps - saved,
                "saved": saved,
            }
            if taken.get("instructions") and taken.get("replay_instructions"):
                row.update(
                    instructions=int(taken["instructions"]),
                    replay_instructions=int(taken["replay_instructions"]),
                    replay_share=round(taken["replay_instructions"] / taken["instructions"], 4),
                )
            row.update({key: int(taken[key]) for key in ("steps_error", "instructions_error") if taken.get(key)})
            readings.append(row)
        if not readings:
            return None
        newest = in_order[-1]
        counted = sorted(newest["kinds"].items(), key=lambda pair: -pair[1])
        kinds = []
        for kind, count in counted[:PATH_KINDS]:
            row = {"kind": str(kind), "steps": int(count)}
            if kind == "move":
                saved = readings[-1]["saved"]
                row.update(kept=int(count) - saved, saved=saved)
            kinds.append(row)
        rest = counted[PATH_KINDS:]
        if rest:
            kinds.append({"rest": True, "kinds": len(rest), "steps": int(sum(count for _, count in rest))})
        return {"readings": readings, "kinds": kinds, "setup": str(newest.get("setup") or "")}
    except (OSError, ValueError, KeyError, TypeError, AttributeError):
        return None


def _machine(run: dict) -> str:
    box = run.get("machine") or {}
    return f"{box['chip']}, {box['cores']} cores" if box.get("chip") and box.get("cores") else ""


def _latency(run: dict) -> dict:
    """A latency run as the page shows it: the fastest game's `seconds`,
    from the program's launch to its exit, with the `turn` it ended on and
    its `victory`; the `median` game; the `threads` a game played on, the
    `games` played and their mean `turns`; what a turn took by the games' own
    clocks (`ms_per_turn`); and the day, the build and the machine."""
    quick = run.get("fastest") or {}
    return {
        "seconds": float(run["fastest_seconds"]),
        "median": float(run["median_seconds"]),
        "turn": quick.get("turn"),
        "victory": str(quick.get("victory") or ""),
        "threads": int(run.get("threads") or 1),
        "games": len(run.get("games") or []),
        "turns": run.get("mean_turns"),
        "ms_per_turn": run.get("ms_per_turn"),
        "taken": str(run.get("taken") or "")[:10],
        "build": str((run.get("build") or {}).get("commit") or "")[:10],
        "machine": _machine(run),
        "quiesced": bool((run.get("conditions") or {}).get("quiesced")),
    }


#: The games `tools/headless_benchmark.py` times unless it is told otherwise.
LATENCY_GAMES = 12


def _newest(timed: list[dict]) -> dict:
    """The newest of a game's latency runs that played every seed, or of any
    of them where none did.

    The run with the fastest single game stood here, and that game is a lucky
    one: of the two runs of 2026-12-23 it kept the first for the standard game
    (1.86 s, median 3.21) over a build whose median was 2.84 and whose
    fastest was 2.14, beside duels of the second."""
    full = [run for run in timed if len(run.get("games") or []) >= LATENCY_GAMES]
    return max(full or timed, key=lambda run: str(run.get("taken") or ""))


def _throughput(run: dict) -> dict:
    """An every-core run as the page shows it: `games_per_second` and
    `games_per_minute`, the `workers` and the cores of processor time they
    had (`cores`), the `turns_per_second`, the middle game's seconds on its
    worker (`median`), and the day, the build and the machine."""
    return {
        "games_per_second": round(float(run["games_per_minute"]) / 60, 3),
        "games_per_minute": float(run["games_per_minute"]),
        "workers": int(run.get("workers") or 0),
        "cores": (run.get("conditions") or {}).get("workers_cpu_cores"),
        "turns_per_second": run.get("turns_per_second"),
        "turns": run.get("mean_turns"),
        "median": run.get("median_game_seconds"),
        "taken": str(run.get("taken") or "")[:10],
        "build": str((run.get("build") or {}).get("commit") or "")[:10],
        "machine": _machine(run),
        "quiesced": bool((run.get("conditions") or {}).get("quiesced")),
    }


def _hour(source: pathlib.Path, runs: list[dict]) -> list[dict]:
    """The self-play benchmark hour that finished the most games
    (`self_play_hours.best`) on the machine these every-core `runs` were
    played on, as one more of them: the tournament plays the standard game on
    every core, and an hour of it is a longer count than the test's few
    minutes. No run where the clone holds no hours of that machine."""
    chips = {str((run.get("machine") or {}).get("chip") or "") for run in runs} - {""}
    read = self_play_hours.best(speedup_timeline.benchmark_hours(source), chips.pop()) if len(chips) == 1 else None
    return [{
        "games_per_minute": round(read["games_an_hour"] / 60, 1),
        "workers": read["workers"],
        "conditions": {"workers_cpu_cores": read["cores"]},
        "turns_per_second": round(read["turns"] * read["games_an_hour"] / 3600, 1) if read["turns"] else None,
        "mean_turns": read["turns"],
        "median_game_seconds": read["p"][1],
        "taken": read["taken"],
        "build": {"commit": read["build"]},
        "machine": {"chip": read["machine"], "cores": read["machine_cores"]},
    }] if read else []


#: The machine the snapshot's batches were played on, by its chip: the hour
#: that stands beside them is one of the same machine's.
SELF_PLAY_CHIP = "Apple M5 Max"


def newest_hour(source: pathlib.Path) -> dict | None:
    """How long a self-play game takes now: the newest full benchmark hour
    (`self_play_hours.played`) of the machine the batches were played on,
    its games' p10, p50 and p90 by the wall clock, the middle game's own
    processor seconds (`cpu`), and what they were played under. `None` where
    the clone holds no such hour.

    The batches are a snapshot of one host's files and stand until somebody
    takes another: on 2026-12-22 the page still opened on a batch of
    2026-11-21, 92.6 s to the middle game, the day an hour of 11,105 games
    read 5.0."""
    full = self_play_hours.played(speedup_timeline.benchmark_hours(source), SELF_PLAY_CHIP)
    if not full:
        return None
    read = max(full, key=lambda hour: hour["taken"])
    return {"taken": read["taken"][:10], "games": read["games"], "minutes": round(read["minutes"]), "p": read["p"],
            "cpu": read["cpu_a_game"], "turns": read["turns"], "workers": read["workers"], "build": read["build"], "machine": read["machine"],
            **({"spans": read["spans"], "per_tenfold": HOUR_SPANS_PER_TENFOLD} if read.get("spans") else {})}


def daily_hours(source: pathlib.Path) -> list[dict]:
    """The game times of the days after the snapshot's batches, oldest day
    first: of each day's full hours on the batches' machine, the one whose
    middle game is the middle of them (nearest rank), as it was read. Empty
    where the clone holds no hours.

    The chart of batches ended on 2026-11-21, at 92.6 s, for a month in which
    the simulator became some eighteen times faster."""
    held: dict[str, list[dict]] = {}
    for read in self_play_hours.played(speedup_timeline.benchmark_hours(source), SELF_PLAY_CHIP):
        held.setdefault(read["taken"][:10], []).append(read)
    out = []
    for _, reads in sorted(held.items()):
        read = sorted(reads, key=lambda hour: (hour["p"][1], hour["taken"]))[(len(reads) - 1) // 2]
        out.append({"taken": read["taken"][:16], "games": read["games"], "p": read["p"], "turns": read["turns"],
                    "workers": read["workers"], "build": read["build"]})
    return out


def _behind(rows: list[dict], every_core: list[dict]) -> dict | None:
    """How far the simulator has come since the latencies were timed: the
    standard game's every-core record over the best of its runs up to that
    day, with the day (`taken`) and the factor (`times`). `None` while the
    latencies are as new as the record or nothing was won since."""
    timed = [cell["taken"] for row in rows for cell in row["latency"].values() if cell]
    record = next((row["throughput"] for row in rows if row["key"] == STANDARD), None)
    if not timed or not record or record["taken"] <= max(timed):
        return None
    before = [float(run["games_per_minute"]) for run in every_core if str(run.get("taken") or "")[:10] <= max(timed)]
    if not before or record["games_per_minute"] < 1.1 * max(before):
        return None
    return {"taken": max(timed), "times": speedup_timeline.times(record["games_per_minute"] / max(before))}


def _then(rows: list[dict], every_core: list[dict]) -> None:
    """Gives the standard game its run of the day the other games were
    counted (`throughput_then`), where its record is newer than all of
    theirs. That one is counted every six hours and they were counted once,
    so the records alone set a new simulator's six players beside an old
    one's duel. The run is its newest up to that day, not its best: the one
    of the build they were counted on, or the nearest to it."""
    record = next((row for row in rows if row["key"] == STANDARD and row["throughput"]), None)
    others = [row["throughput"]["taken"] for row in rows if row["key"] != STANDARD and row["throughput"]]
    if not record or not others or record["throughput"]["taken"] <= max(others):
        return
    before = [run for run in every_core if str(run.get("taken") or "")[:10] <= max(others)]
    if before:
        record["throughput_then"] = _throughput(max(before, key=lambda run: str(run["taken"])))


def _first(cell: dict | None, timed: list[dict]) -> dict | None:
    """The first of the latency runs the newest, `cell`, is one of, where it is
    of an earlier day: its `median` game, its day and its machine, and how
    many times as fast the newest's median game is (`times`) and a turn of
    it (`a_turn`, empty where a run has no such clock). The two differ where
    the games have grown shorter."""
    runs = [_latency(run) for run in timed]
    first = min(runs, key=lambda run: run["taken"], default=None)
    if not cell or not first or first["taken"] >= cell["taken"] or not first["median"] > cell["median"] > 0:
        return None
    turn = first["ms_per_turn"] / cell["ms_per_turn"] if first["ms_per_turn"] and cell["ms_per_turn"] else 0
    return {**{key: first[key] for key in ("median", "taken", "machine")}, "times": speedup_timeline.times(first["median"] / cell["median"]),
            "a_turn": speedup_timeline.times(turn) if turn > 1 else ""}


def headless(source: pathlib.Path) -> dict | None:
    """The headless benchmark, for the page (operator 2026-12-09: "we should
    visibly benchmark headless game fastest latency and highest
    throughput"): the record of every game the benchmark plays, and the two
    records of them all. `None` when the revision has no ledger, one that
    cannot be read, or one with no run.

    `rows` are the ledger's games in its order, each with its `key`, `name`
    and `about`, its `latency` in each way of taking a turn (`sequential`,
    `simultaneous`; `None` where none was run) and its every-core
    `throughput` (`None` likewise). A latency is its game's newest full run
    (`_newest`), so that the bars are of one build and of today's; a
    throughput is its game's record, the run with the most games a second.
    The standard game's
    every-core runs are the games-per-minute ledger's as well as this one's,
    since that test is this figure on that game, and the best self-play
    benchmark hour is one more (`_hour`).

    `throughput_then` is the standard game's own run of the day the others
    were counted, where its record is newer than all of theirs (`_then`).

    `latency` is the fastest game of every run, with the `key` and `name` of
    its game and its `mode`, and `throughput` the most games a second of all,
    with its game's. `behind` is how much faster the simulator has become
    since the latencies were timed (`_behind`), where it has. `first` is the
    standard game's first latency run, a seat at a time, where its newest is
    of a later day (`_first`)."""
    try:
        book = json.loads((source / HEADLESS).read_text(encoding="utf-8"))
        runs = [run for run in book["runs"] if isinstance(run, dict)]
        try:
            every_core = json.loads((source / GAMES_PER_MINUTE).read_text(encoding="utf-8"))["runs"]
        except (OSError, ValueError, KeyError, TypeError):
            every_core = []
        rows, quickest, most, standard, first = [], None, None, [], None
        for setup in book["setups"]:
            key = setup["key"]
            row: dict = {"key": str(key), "name": str(setup["name"]), "about": str(setup.get("about") or ""),
                         "latency": {mode: None for mode in MODES}, "throughput": None}
            for mode in MODES:
                timed = [run for run in runs if run.get("kind") == "latency" and run.get("setup") == key
                         and run.get("mode") == mode and float(run["fastest_seconds"]) > 0]
                if timed:
                    row["latency"][mode] = _latency(_newest(timed))
                    if key == STANDARD and mode == MODES[0]:
                        first = _first(row["latency"][mode], timed)
                    best = _latency(min(timed, key=lambda run: float(run["fastest_seconds"])))
                    if quickest is None or best["seconds"] < quickest["seconds"]:
                        quickest = {"key": row["key"], "name": row["name"], "mode": mode, **best}
            counted = [run for run in runs if run.get("kind") == "throughput" and run.get("setup") == key]
            if key == STANDARD:
                counted += [run for run in every_core if isinstance(run, dict)]
                counted += _hour(source, counted)
            counted = [run for run in counted if float(run.get("games_per_minute") or 0) > 0]
            if key == STANDARD:
                standard = counted
            if counted:
                row["throughput"] = _throughput(max(counted, key=lambda run: float(run["games_per_minute"])))
                if most is None or row["throughput"]["games_per_second"] > most["games_per_second"]:
                    most = {"key": row["key"], "name": row["name"], **row["throughput"]}
            rows.append(row)
        if quickest is None and most is None:
            return None
        shown = {"rows": rows, "latency": quickest, "throughput": most}
        _then(rows, standard)
        behind = _behind(rows, standard)
        if behind:
            shown["behind"] = behind
        if first:
            shown["first"] = first
        return shown
    except (OSError, ValueError, KeyError, TypeError, AttributeError):
        return None


def turn_split(source: pathlib.Path) -> dict | None:
    """Where a turn goes, for the page: the days and the number of `games` it
    is measured on, the mean seconds `a_turn` by `TURN_PARTS`, and the same
    for each of the game's `stretches`, first turn to last, and against each of
    the `rivals` over the first `rival_turns` turns: by name, `""` for
    Civilization VI's own AI. `None` when the revision has no such reading, or
    one that cannot be drawn."""
    def seconds(row: dict) -> list[float]:
        parts = [round(float(part), 3) for part in row["a_turn"]]
        if len(parts) != len(TURN_PARTS) or min(parts) < 0 or not sum(parts) > 0:
            raise ValueError("a turn whose parts are not seconds")
        return parts

    try:
        taken = json.loads((source / TURN).read_text(encoding="utf-8"))
        if taken["parts"] != TURN_PARTS:
            raise ValueError("a reading of other parts")
        stretches = [{"from": int(row["from"]), "to": int(row["to"]), "games": int(row["games"]), "a_turn": seconds(row)}
                     for row in taken["stretches"]]
        if not stretches:
            return None
        rivals = [{"name": elo_page.MODS[row["mod"]] if row["mod"] else "", "games": int(row["games"]), "levels": [min(row["levels"]), max(row["levels"])],
                   "a_turn": seconds(row)} for row in taken.get("rivals", ()) if not row["mod"] or row["mod"] in elo_page.MODS]
        return {"from": str(taken["from"]), "to": str(taken["to"]), "games": int(taken["games"]),
                "a_turn": seconds(taken), "stretches": stretches, "rivals": rivals, "rival_turns": int(taken.get("rival_turns", 0))}
    except (OSError, ValueError, KeyError, TypeError, AttributeError):
        return None


def performance(source: pathlib.Path) -> dict | None:
    """The record, or `None` when neither the times, nor a video, nor the
    speedup, nor the computer control games can be read."""
    out: dict = {"percentiles": PERCENTILES, "spans_per_tenfold": SPANS_PER_TENFOLD}
    # The computer control games are the run ledger's, read as it stands now.
    # A clone that never fetched the `ledger` branch has none, and anything
    # odd in the ledger costs the page this one part.
    try:
        out["control"] = control_times.control(source)
    except Exception as error:  # noqa: BLE001 - the ledger is written by every game, the site must still publish
        print(f"performance_page: the computer control games could not be timed ({error!r})", file=sys.stderr)
        out["control"] = None
    if out["control"] is None:
        print("performance_page: no computer control game times", file=sys.stderr)
    out["speedup"] = speedup_timeline.worked(source)
    if out["speedup"] is None:
        print("performance_page: no speedup readings", file=sys.stderr)
    # The same readings as a line, under the tables. It is `None` with them.
    out["timeline"] = speedup_timeline.timeline(source)
    out["history"] = speedup_timeline.history(source)
    out["headless"] = headless(source)
    if out["headless"] is None:
        print("performance_page: no headless benchmark runs", file=sys.stderr)
    out["path"] = path(source)
    if out["path"] is None:
        print("performance_page: no path readings", file=sys.stderr)
    out["turn"] = turn_split(source)
    if out["turn"] is None:
        print("performance_page: no reading of where a turn goes", file=sys.stderr)
    try:
        taken = json.loads((source / SELF_PLAY).read_text(encoding="utf-8"))
        windows = {key: taken["windows"][key] for key in WINDOWS if taken["windows"].get(key)}
        if not windows.get("all") or not taken["batches"]:
            raise ValueError("no finished batch")
        if taken.get("percentiles") != PERCENTILES or taken.get("spans_per_tenfold") != SPANS_PER_TENFOLD:
            raise ValueError("the snapshot was taken with other percentiles or spans; rebuild it")
        out.update(windows=windows, batches=taken["batches"], taken=str(taken.get("taken") or ""))
    except (OSError, ValueError, KeyError, TypeError, AttributeError) as error:
        print(f"performance_page: no self-play times ({error})", file=sys.stderr)
        out.update(windows={}, batches=[], taken="")
    out["hour"] = newest_hour(source)
    out["days"] = daily_hours(source)
    try:
        out["videos"] = videos(json.loads((source / VIDEOS).read_text(encoding="utf-8")).get("videos"))
    except (OSError, ValueError, AttributeError) as error:
        print(f"performance_page: no record videos ({error})", file=sys.stderr)
        out["videos"] = []
    return (
        out
        if out["windows"]
        or out["hour"]
        or out["videos"]
        or out["speedup"]
        or out["control"]
        or out.get("headless")
        or out.get("path")
        else None
    )


RANDOM_PERF_KEYS = ("batches", "days", "hour", "path", "spans_per_tenfold", "taken", "windows")
#: And of where a turn goes (`turn_split`), what it draws: each rival's.
RANDOM_TURN_KEYS = ("rivals", "rival_turns")


def for_page(data: dict | None, page: str) -> dict | None:
    """Trim the performance record to the keys `page` reads."""
    if not isinstance(data, dict):
        return data
    if 'id="rnd-perf-steps"' in page and 'id="perf-line"' not in page:
        kept = {k: data[k] for k in RANDOM_PERF_KEYS if k in data}
        if data.get("turn"):
            kept["turn"] = {k: data["turn"][k] for k in RANDOM_TURN_KEYS}
        return kept
    if "data.days" not in page:
        return {k: value for k, value in data.items() if k != "days"}
    return data


#: The page with its slot filled, or `None` when it has no slot.
fill = functools.partial(page_slot.fill, SLOT)


def main(argv: list[str]) -> int:
    if len(argv) == 4 and argv[1] == "--self-play":
        data = snapshot(pathlib.Path(argv[2]))
        out = pathlib.Path(argv[3])
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_text(written(data), encoding="utf-8")
        games = sum(b["games"] for b in data["batches"])
        print(f"performance_page: {games} self-play games in {len(data['batches'])} finished batches into {out}", file=sys.stderr)
        return 0
    if len(argv) not in (2, 3):
        print(__doc__, file=sys.stderr)
        return 2
    if len(argv) == 2:
        data = performance(pathlib.Path(argv[1]))
        json.dump(data, sys.stdout, ensure_ascii=False, indent=2)
        print()
        return 0
    page = pathlib.Path(argv[2])
    text = page.read_text(encoding="utf-8")
    if not SLOT.search(text):
        print(f"performance_page: {page} has no performance slot; left as it is", file=sys.stderr)
        return 0
    cache_dir = os.environ.get("CIVVIS_FILL_CACHE")
    data = None
    if cache_dir:
        cache_path = pathlib.Path(cache_dir) / "performance_page.json"
        if cache_path.is_file():
            try:
                data = json.loads(cache_path.read_text(encoding="utf-8"))
            except (OSError, ValueError):
                pass
        if data is None:
            data = performance(pathlib.Path(argv[1]))
            try:
                cache_path.parent.mkdir(parents=True, exist_ok=True)
                tmp = cache_path.with_suffix(".tmp")
                tmp.write_text(json.dumps(data, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")
                tmp.replace(cache_path)
            except OSError:
                pass
    else:
        data = performance(pathlib.Path(argv[1]))
    filled = fill(text, for_page(data, text))
    if filled is None:
        print(f"performance_page: {page} has no performance slot; left as it is", file=sys.stderr)
        return 0
    page.write_text(filled, encoding="utf-8")
    if data is None:
        print(f"performance_page: no figures to write into {page}", file=sys.stderr)
    else:
        games = data["windows"].get("all", {}).get("games", 0)
        speedup = ((data.get("speedup") or {}).get("answer") or {}).get("all") or "no"
        control = ((data.get("control") or {}).get("all") or {}).get("games", 0)
        print(
            f"performance_page: wrote {control} computer control games' times, {games} self-play games' times in"
            f" {len(data['batches'])} batches, {len(data['videos'])} videos and {speedup} speedup into {page}",
            file=sys.stderr,
        )
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
