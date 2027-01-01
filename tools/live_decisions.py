#!/usr/bin/env python3
"""Which recorded live decisions a new `main` changes, and whether it still decides them all.

    python3 tools/live_decisions.py games --out /tmp/games
    python3 tools/live_decisions.py record --binary target/ci/civvis_orders --games /tmp/games --out new.json.gz
    python3 tools/live_decisions.py compare old.json.gz new.json.gz

`.github/workflows/live-decisions.yml` does this for `main` after each change to
the engine, the agent or the live gene lists, against the last `main` it
recorded. It puts the count on the commit as the status `live-decisions` and,
when a hundredth of the decisions or more moved, on the pull requests between.

Why: a change to the simulator's own world can move live play without anybody
meaning it to. #9603 dealt barbarians differently and moved 559 of 3,175 live
orders, because an idle soldier's post hangs on its unit's number (#9647).

A game is replayed as it was played: the decider sees each frame's events when
they came, keeps its memory from turn to turn, and has the genes a live seat of
that lane has at the checkout that records (`deploy/`). The orders are compared,
not the reasons; `compare_deciders.py` does that for a change that should move
nothing. A changed order is no fault: this says that it changed, never whether
it is better. The host's answers are the recorded ones, so an order that
changes early does not change the board after it.

Exit status of `compare`: 0, or 1 for a failed replay or mismatched boards.
"""

from __future__ import annotations

import argparse
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
import gzip
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
from typing import Any, Iterable, TextIO

from _common import repository_slug
import lane_force

REPO = Path(__file__).resolve().parent.parent
LEDGER = "origin/ledger"
#: Two games of each lane: the lanes play different genes.
GAMES_PER_LANE = 2
#: A shorter game says little, and a longer one mostly repeats its late turns.
SHORTEST_GAME = 100
LAST_TURN = 170
#: The share of moved decisions that is worth a note to the pull requests.
WORTH_A_NOTE = 0.01
CONTEXT = "live-decisions"
#: The decider's note when it could not read the frame (`no_board` in
#: `src/bin/civvis_orders/session.rs`). It orders nothing then, so two builds
#: that both lose the board would agree on every decision.
NO_BOARD = "no revealed terrain or no state yet"


def newest_games(rows: Iterable[dict], per_lane: int = GAMES_PER_LANE) -> list[dict]:
    """The newest long six-player Deity games of each lane, by the ledger's rows."""
    kept: dict[str, list[dict]] = {}
    for row in sorted(rows, key=lambda row: str(row.get("utc")), reverse=True):
        if (row.get("difficulty") == "DIFFICULTY_DEITY" and row.get("players") == 6
                and (row.get("turns") or 0) >= SHORTEST_GAME and row.get("target")):
            lane = kept.setdefault(row["target"], [])
            if len(lane) < per_lane:
                lane.append(row)
    return [row for lane in sorted(kept) for row in kept[lane]]


def ledger_file(path: str) -> bytes:
    return subprocess.run(["git", "show", f"{LEDGER}:{path}"], cwd=REPO, check=True,
                          capture_output=True).stdout


def fetch_games(out: Path, per_lane: int) -> int:
    """Leave each game's log in `out` as `<lane>--<tag>.gz`."""
    rows = [json.loads(line) for line in ledger_file("results.jsonl").splitlines() if line.strip()]
    out.mkdir(parents=True, exist_ok=True)
    games = newest_games(rows, per_lane)
    for row in games:
        log = ledger_file(f"runs/{row['tag']}/events.jsonl.gz")
        (out / f"{row['target']}--{row['tag']}.gz").write_bytes(log)
    return len(games)


def live_genes(lane: str, deploy: Path = REPO / "deploy") -> list[str]:
    """The genes this checkout forces on a live seat of `lane`, as the launcher adds them up."""
    tags = (deploy / "live-force-on.txt").read_text(encoding="utf-8").strip().split(",")
    own = lane_force.read(lane, deploy / "lane-force-on")
    return tags + lane_force.additions(own, tags)[0]


def orders_of(reply: dict) -> list[list[str]]:
    """The game's orders in a reply, sorted, without the verdicts on earlier ones."""
    return sorted(
        [str(order.get(key)) for key in ("kind", "verb", "subject", "x", "y")]
        for order in reply.get("orders") or []
        if not str(order.get("kind")).startswith(("order_", "turn_verified")))


def why_it_ended(said: str) -> str:
    """The panic and its message, or the last thing the decider said."""
    lines = [line.strip() for line in said.splitlines() if line.strip()]
    panics = [at for at, line in enumerate(lines) if "panicked at" in line]
    return " ".join(lines[panics[0]:panics[0] + 2] if panics else lines[-1:])


def answer_error(answer: Any, turn: int, frame: int, *, require_trace: bool = False) -> str:
    """Check the worker's board before attributing its orders to the request."""
    if not isinstance(answer, dict):
        return f"invalid reply on turn {turn}"
    if str(answer.get("note")).startswith(NO_BOARD):
        return f"no board on turn {turn}"
    # Older order-only servers may omit the trace. A full replay needs
    # integer identities on both levels (JSON false and 0 compare equal).
    if require_trace and ("turn" not in answer or "decision" not in answer):
        return f"missing decision trace on board {turn}.{frame}"
    reported = answer.get("turn", turn)
    if type(reported) is not int or reported != turn:
        return f"wrong turn for board {turn}.{frame}"
    if "decision" in answer:
        board = answer["decision"]
        if (not isinstance(board, dict)
                or type(board.get("turn")) is not int or board["turn"] != turn
                or type(board.get("frame")) is not int or board["frame"] != frame):
            return f"reply did not identify board {turn}.{frame}"
    orders = answer.get("orders")
    if not isinstance(orders, list) or not all(isinstance(order, dict) for order in orders):
        return f"invalid orders on board {turn}.{frame}"
    return ""


def worker_command(binary: Path, folder: str, lane: str) -> list[str]:
    command = [str(binary), "--mirror", folder, "--serve", "--fresh-board", "--victory", lane]
    for gene in live_genes(lane):
        command += ["--with", gene]
    return command


def _continues_opening(event: dict, turn: int) -> bool:
    """Only the opening terrain and its two export diagnostics can follow the state."""
    kind = event.get("kind")
    # The old visibility API note has no stamp. A full sweep omits frame zero.
    at = event.get("turn", turn if kind == "revealed_api" else None)
    frame = event.get("frame", 0)
    return (kind in ("tiles", "export_timing", "revealed_api")
            and type(at) is int and at == turn
            and type(frame) is int and frame == 0)


def growing_frames(recorded: Iterable[str], events: TextIO, last_turn: int | None = LAST_TURN,
                   *, skip_terminal: bool = False) -> Iterable[tuple[int, int]]:
    """Expose the next board only after the worker has answered the previous one."""
    # Older hosts wrote frame zero's state before its terrain. Detect that
    # layout at the start of the recording. Replans and current recordings
    # publish terrain first, so the state itself ends those boards.
    state_first = None
    pending = None
    for line in recorded:
        event = json.loads(line)
        if pending is not None:
            if _continues_opening(event, pending):
                events.write(line)
                continue
            events.flush()
            yield pending, 0
            pending = None

        kind = event.get("kind")
        if state_first is None and kind in ("state", "tiles"):
            state_first = kind == "state"
        if kind == "state" and last_turn is not None and event["turn"] > last_turn:
            break
        events.write(line)
        if kind == "state" and not (skip_terminal and event.get("terminal_snapshot")):
            frame = event.get("frame") or 0
            if state_first and frame == 0:
                pending = event["turn"]
            else:
                events.flush()
                yield event["turn"], frame
    if pending is not None:
        events.flush()
        yield pending, 0


def play(command: list[str], frames: Iterable[tuple[int, int]], said: TextIO,
         *, full_replies: bool = False) -> tuple[list[Any], str]:
    """Replay a worker, optionally requiring and keeping its full decision traces."""
    decisions = []
    trouble = ""
    with subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          stderr=said, text=True) as decider:
        for turn, frame in frames:
            try:
                decider.stdin.write(f"{turn}\n")
                decider.stdin.flush()
                line = decider.stdout.readline()
                answer = json.loads(line)
            except (BrokenPipeError, ValueError):
                trouble = f"no answer on turn {turn}"
                break
            trouble = answer_error(answer, turn, frame, require_trace=full_replies)
            if trouble:
                break
            if full_replies:
                decisions.append(line)
            else:
                decisions.append([turn, frame, orders_of(answer)])
        try:
            decider.stdin.close()
        except BrokenPipeError:
            pass
        if not trouble and decider.stdout.readline():
            trouble = "extra answer after the last frame"
    if decider.returncode or trouble:
        said.seek(0)
        trouble = "; ".join(filter(None, [trouble, f"exit {decider.returncode}", why_it_ended(said.read())]))[:400]
    return decisions, trouble


def replay(binary: Path, log: Path, last_turn: int = LAST_TURN) -> dict[str, Any]:
    """Decide the game in `log` frame by frame, as the live seat did."""
    lane, tag = log.name.removesuffix(".gz").split("--", 1)
    with tempfile.TemporaryDirectory() as folder, tempfile.TemporaryFile("w+") as said:
        command = worker_command(binary, folder, lane)
        with open(Path(folder) / "events.jsonl", "w", encoding="utf-8") as events, \
                gzip.open(log, "rt", encoding="utf-8") as recorded:
            decisions, trouble = play(command, growing_frames(recorded, events, last_turn), said)
    return {"game": tag, "lane": lane, "trouble": trouble, "decisions": decisions}


def record(binary: Path, games: Path, commit: str, jobs: int) -> dict[str, Any]:
    logs = sorted(games.glob("*--*.gz"))
    if not logs:
        raise SystemExit(f"no recorded game in {games}")
    with ThreadPoolExecutor(jobs) as pool:
        return {"commit": commit, "games": list(pool.map(lambda log: replay(binary, log), logs))}


def frame_error(before: list, after: list) -> str | None:
    """Reject a partial or shifted replay before counting even its first order."""
    if len(before) != len(after):
        return f"expected {len(before)} frames, received {len(after)}"
    for (turn, frame, _), (now, at, _) in zip(before, after):
        if turn != now or frame != at:
            return f"expected board {turn}.{frame}, received {now}.{at}"
    return None


def compare(old: dict, new: dict) -> dict[str, Any]:
    """How many decisions of the games both records hold were changed, and how."""
    before = {game["game"]: game for game in old["games"]}
    out: dict[str, Any] = {"old": old["commit"], "new": new["commit"], "games": 0, "decisions": 0,
                           "changed": 0, "kinds": Counter(), "examples": [], "lanes": {},
                           "trouble": []}
    for game in new["games"]:
        if game["trouble"] or not game["decisions"]:
            out["trouble"].append((game["game"], game["trouble"] or "no decisions"))
            continue
        earlier = before.get(game["game"])
        if earlier is None or earlier["trouble"]:
            continue
        if error := frame_error(earlier["decisions"], game["decisions"]):
            out["trouble"].append((game["game"], error))
            continue
        out["games"] += 1
        lane = out["lanes"].setdefault(game["lane"], [0, 0])
        for (turn, frame, was), (_, _, now) in zip(earlier["decisions"], game["decisions"]):
            out["decisions"] += 1
            lane[1] += 1
            if was == now:
                continue
            out["changed"] += 1
            lane[0] += 1
            gone, came = Counter(map(tuple, was)), Counter(map(tuple, now))
            gone, came = gone - came, came - gone
            for sign, orders in (("-", gone), ("+", came)):
                for order, count in orders.items():
                    out["kinds"][f"{sign}{order[0]}:{order[1].split(':')[0]}"] += count
            if len(out["examples"]) < 8:
                out["examples"].append((game["game"], turn, frame, sorted(gone)[:2], sorted(came)[:2]))
    return out


def line_of(result: dict) -> str:
    """The commit status: GitHub takes 140 characters."""
    if result["trouble"]:
        return f"Live replay failed for {len(result['trouble'])} recorded games"
    if not result["games"]:
        return "First record: no earlier one holds the same games"
    return (f"{result['changed']:,} of {result['decisions']:,} recorded live decisions "
            f"differ from {result['old'][:9]}")


def say(order: tuple) -> str:
    kind, verb, subject, x, y = order
    return " ".join(word for word in (kind, verb, subject, f"({x}, {y})" if x != "None" else "")
                    if word and word != "None")


def report(result: dict) -> str:
    out = [f"**{line_of(result)}** ({result['games']} games)", ""]
    out += [f"- `{game}` — {why}" for game, why in result["trouble"]]
    if result["changed"]:
        lanes = ", ".join(f"{lane} {moved} of {of}" for lane, (moved, of) in sorted(result["lanes"].items()))
        kinds = ", ".join(f"`{kind}` {count}" for kind, count in result["kinds"].most_common(10))
        out += [f"- By lane: {lanes}", f"- Orders gone (-) and new (+): {kinds}", "",
                "| Game | Turn | Before | After |", "|---|---:|---|---|"]
        for game, turn, frame, gone, came in result["examples"]:
            cells = [", ".join(map(say, side)).replace("|", "/") or "nothing" for side in (gone, came)]
            out.append(f"| `{game}` | {turn}.{frame} | {cells[0]} | {cells[1]} |")
    return "\n".join(out) + "\n"


def gh(*words: str, body: dict | None = None) -> Any:
    done = subprocess.run(["gh", "api", *words, *(["--input", "-"] if body else [])], check=True,
                          capture_output=True, text=True, input=json.dumps(body) if body else None)
    return json.loads(done.stdout or "null")


def pull_requests(slug: str, old: str, new: str) -> list[int]:
    """The merged pull requests from `old` to `new` that touch what a decision is made of."""
    found = []
    for commit in gh(f"repos/{slug}/compare/{old}...{new}")["commits"]:
        number = re.search(r"\(#(\d+)\)$", commit["commit"]["message"].splitlines()[0])
        files = gh(f"repos/{slug}/commits/{commit['sha']}").get("files") or []
        if number and any(file["filename"].startswith(("src/", "crates/", "deploy/", "data/")) for file in files):
            found.append(int(number[1]))
    return found


def note(result: dict, numbers: list[int], run: str) -> str:
    others = "this one" if len(numbers) == 1 else "one or more of " + ", ".join(f"#{n}" for n in numbers)
    return (f"**{result['changed']:,} of {result['decisions']:,} recorded live decisions changed** between "
            f"`{result['old'][:9]}` and `{result['new'][:9]}`, by {others}. If yours should not change live "
            f"play, look at the [examples]({run}): `tools/live_decisions.py` says how they are made. "
            "If it should, there is nothing to do.")


def publish(result: dict, run: str) -> None:
    """The status on the commit, and the note on the pull requests when enough moved."""
    slug = repository_slug()
    gh(f"repos/{slug}/statuses/{result['new']}", body={
        "state": "failure" if result["trouble"] else "success", "context": CONTEXT,
        "description": line_of(result)[:140], "target_url": run})
    if result["decisions"] and result["changed"] >= WORTH_A_NOTE * result["decisions"]:
        numbers = pull_requests(slug, result["old"], result["new"])
        for number in numbers:
            gh(f"repos/{slug}/issues/{number}/comments", body={"body": note(result, numbers, run)})


def read(path: Path) -> dict:
    with gzip.open(path, "rt", encoding="utf-8") as source:
        return json.load(source)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    tasks = parser.add_subparsers(dest="task", required=True)
    games = tasks.add_parser("games", help="fetch the recorded games")
    games.add_argument("--out", type=Path, required=True)
    games.add_argument("--per-lane", type=int, default=GAMES_PER_LANE)
    recording = tasks.add_parser("record", help="decide them with a build")
    recording.add_argument("--binary", type=Path, required=True)
    recording.add_argument("--games", type=Path, required=True)
    recording.add_argument("--out", type=Path, required=True)
    recording.add_argument("--commit", help="what the build was made from (default: HEAD)")
    recording.add_argument("--jobs", type=int, default=min(4, os.cpu_count() or 1))
    comparing = tasks.add_parser("compare", help="count what changed between two records")
    comparing.add_argument("old", type=Path)
    comparing.add_argument("new", type=Path)
    comparing.add_argument("--publish", metavar="RUN_URL", help="put it on the commit and the pull requests")
    args = parser.parse_args(argv)
    if args.task == "games":
        print(f"{fetch_games(args.out, args.per_lane)} games in {args.out}")
        return 0
    if args.task == "record":
        commit = args.commit or subprocess.run(["git", "rev-parse", "HEAD"], cwd=REPO, check=True,
                                               capture_output=True, text=True).stdout.strip()
        made = record(args.binary, args.games, commit, args.jobs)
        with gzip.open(args.out, "wt", encoding="utf-8") as sink:
            json.dump(made, sink, separators=(",", ":"))
        print(f"{len(made['games'])} games, {sum(len(g['decisions']) for g in made['games']):,} decisions")
        return 0
    new = read(args.new)
    result = compare(read(args.old) if args.old.is_file() else {"commit": "", "games": []}, new)
    print(report(result))
    if args.publish:
        publish(result, args.publish)
    return 1 if result["trouble"] else 0


if __name__ == "__main__":
    sys.exit(main())
