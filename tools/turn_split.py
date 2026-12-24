#!/usr/bin/env python3
"""Where a turn goes when CIVVIS is at the controls of Civilization VI.

    tools/turn_split.py                 measure and print
    tools/turn_split.py --record        and write the reading
    tools/turn_split.py --ledger DIR    read the recordings through that clone

A game at the controls takes over a hundred times as long as one in the
simulator. This says what the time is spent on, so what there is to save can
be seen. A turn runs from the end of our turn before to the end of this one
(`rows` says which row that is) and has three parts (`PARTS`):

- **others**: Civilization VI plays the other seats, the city-states and the
  barbarians, until our units have their moves again (`moves_restored`);
- **deciding**: CIVVIS has the board and has not answered (`state` to the
  `orders` of the same frame, every frame of the turn);
- **orders**: the rest. Civilization VI carries out what CIVVIS ordered, with
  its deals and dialogs, and writes out the next board.

The rows are in each game's recording (`events.jsonl.gz` on the `ledger`
branch), stamped as the harness received them. The games are the ones the
computer control benchmark's reading holds (`beta/control_times.py`), of one
run each. A game is one voice: the figures are the mean over games of each
game's own mean, for the whole game and for every `STRETCH` turns of it.

`rivals` is the same three parts for each AI the other seats were played by:
Civilization VI's own, and each AI mod the ELO Rankings rate. A mod's games are
dealt over Lv 4 to Lv 8 and ours against the game's own AI were mostly Lv 8, so
each is read on the newest `RIVAL_GAMES` games of every level, the levels
counting alike, over turns 1 to `RIVAL_TURNS`, which most games reach.

A recording is about 8 MB and git keeps every one it fetches. Give `--ledger`
a clone made for it, and delete it after:

    git clone --shared --bare . DIR && git -C DIR remote set-url origin URL
    git -C DIR config remote.origin.promisor true

The reading is `data/performance/turn_split.json`, drawn on the CIVVIS
Performance page under the computer control chart. `docs/CONTROL_GAME_TIME.md`
is the write-up.
"""

from __future__ import annotations

import argparse
import collections
import concurrent.futures
import datetime
import gzip
import json
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "beta"))

#: The reading the page draws.
OUT = pathlib.Path("data/performance/turn_split.json")

#: The parts of a turn, in the order they are written down.
PARTS = ("others", "orders", "deciding")

#: The turns one column of the chart holds.
STRETCH = 25

#: A game counts in a stretch it played at least half of, and a stretch is
#: written down when this many games do: later ones are the long games alone.
MIN_GAMES = 20

#: The newest games of a level that speak for a rival, the fewest of them, and
#: the turns they are read over: a game counts that played four fifths of them.
RIVAL_GAMES, RIVAL_LEAST, RIVAL_TURNS = 10, 5, 150

#: The rows a turn is read from.
KINDS = ("end_turn_wait", "moves_restored", "state", "orders")
WANTED = re.compile(('"kind": ?"(?:' + "|".join(KINDS) + ')"').encode())

#: A row our control mod wrote, and when. The one it writes of a unit that
#: settles after the end of the turn was asked for (`turn_retry_settled`) is
#: not work of ours.
OURS = re.compile(rb'"ctx": ?"agent"')
STAMP = re.compile(rb'"utc": ?"([^"]+)"')
AFTER_ASKING = re.compile(rb'"kind": ?"turn_retry_settled"')


def moment(stamp: str) -> float:
    return datetime.datetime.fromisoformat(stamp.replace("Z", "+00:00")).timestamp()


def rows(recording: bytes) -> list[tuple[str, float, int, int]]:
    """A recording's rows of `KINDS`: the kind, when, the turn, the frame.

    ⭐ WHEN OUR TURN ENDS (2026-12-24). `end_turn_wait` is written once
    Civilization VI tells the mod our turn is over, and that can be long after
    the mod asked: the other seats are played meanwhile. The mod asks in the
    pass that wrote its last row, so a turn ends at that row. In 16 games of
    2026-12-23 the row came 0.9 s late in turns 2 to 10, and the other seats
    then took 0.05 s; where it came at once they took 1.2 s. The two together
    are the same either way up to turn 75. Taken at `end_turn_wait`, that time
    was ours: the published reading had the other seats at 0.31 s a turn in
    turns 1 to 25 and 1.14 s in the next 25."""
    out, last = [], None
    for line in recording.split(b"\n"):
        if WANTED.search(line):
            try:
                row = json.loads(line)
                if row.get("kind") in KINDS:
                    late = last if row["kind"] == "end_turn_wait" else None
                    out.append((row["kind"], late or moment(row["utc"]), int(row["turn"]), int(row.get("frame") or 0)))
            except (ValueError, KeyError, TypeError, AttributeError):
                continue
        if OURS.search(line) and not AFTER_ASKING.search(line):
            stamp = STAMP.search(line)
            try:
                last = moment(stamp[1].decode()) if stamp else last
            except ValueError:
                continue
    return out


def turns(read: list[tuple[str, float, int, int]]) -> dict[int, tuple[float, float, float]]:
    """Each turn's seconds by `PARTS`. A turn is left out when its beginning
    is not in the recording: the first, and one after a reload."""
    out, ended, back = {}, None, None
    asked: dict[int, float] = {}
    deciding = 0.0
    for kind, when, turn, frame in read:
        if kind == "end_turn_wait":
            if ended and back is not None and turn == ended[1] + 1:
                out[turn] = (back - ended[0], when - back - deciding, deciding)
            ended, back, asked, deciding = (when, turn), None, {}, 0.0
        elif kind == "moves_restored":
            back, asked, deciding = when, {}, 0.0
        elif kind == "state":
            # A turn with no unit to wait for has no `moves_restored`.
            if ended and back is None and turn == ended[1] + 1:
                back = when
            asked[frame] = when
        elif frame in asked:
            deciding += when - asked.pop(frame)
    return out


def mean(values: list[float]) -> float:
    return sum(values) / len(values)


def split(games: list[dict[int, tuple[float, float, float]]]) -> dict:
    """The figures of a set of games, each its `turns`."""
    def parts(held: list[list[tuple[float, float, float]]]) -> list[float]:
        return [round(mean([mean([turn[i] for turn in game]) for game in held]), 3) for i in range(len(PARTS))]

    games = [game for game in games if game]
    stretches: dict[int, list[list[tuple[float, float, float]]]] = collections.defaultdict(list)
    for game in games:
        held: dict[int, list[tuple[float, float, float]]] = collections.defaultdict(list)
        for turn, seconds in game.items():
            held[(turn - 1) // STRETCH].append(seconds)
        for stretch, seconds in held.items():
            if 2 * len(seconds) >= STRETCH:
                stretches[stretch].append(seconds)
    return {
        "games": len(games),
        "turns": sum(len(game) for game in games),
        "parts": list(PARTS),
        "a_turn": parts([list(game.values()) for game in games]),
        "stretches": [
            {"from": stretch * STRETCH + 1, "to": (stretch + 1) * STRETCH, "games": len(held), "a_turn": parts(held)}
            for stretch, held in sorted(stretches.items())
            if len(held) >= MIN_GAMES
        ],
    }


def timed_games(source: pathlib.Path) -> list[dict]:
    """Every game with a time, oldest first, as `control_times.game_times` reads
    it, with the `tags` of its runs and the AI `mod` it was against (`""` for
    Civilization VI's own)."""
    import control_times

    results = control_times.results(source) or []
    modded, against = control_times.rivals(source, results)
    busy = control_times.busy_games(source)
    runs: dict[str, list[dict]] = collections.defaultdict(list)
    for row in results:
        key = control_times.game_key(row)
        if key and row.get("utc"):
            runs[key].append(row)
    games = []
    for key, held in runs.items():
        mod = against.get(key, "")
        timed, _ = control_times.game_times(held, modded_tags=modded, busy=busy, against=against if mod else None)
        if timed and not timed[0]["busy"]:
            games.append({**timed[0], "tags": [row["tag"] for row in held], "mod": mod})
    return sorted(games, key=lambda game: (game["day"], game["tags"]))


def chosen(games: list[dict]) -> list[tuple[str, str]]:
    """The benchmark's reading as it stands: the tag and the day of each of
    its games that is one run by the harness's clock."""
    import control_times

    own = [game for game in games if not game["mod"]]
    return [(game["tags"][0], game["day"]) for game in control_times.reading(own, own[-1]["day"])
            if game["clocked"] and len(game["tags"]) == 1] if own else []


def faced(games: list[dict]) -> dict[str, dict[int, list[tuple[str, str]]]]:
    """The games each rival is read on, by its level: the newest `RIVAL_GAMES`
    of one run, by tag and day. `""` is Civilization VI's own AI."""
    held: dict[str, dict[int, list[tuple[str, str]]]] = collections.defaultdict(lambda: collections.defaultdict(list))
    for game in reversed(games):
        if game["clocked"] and len(game["tags"]) == 1 and game["level"] and (game["turns"] or 0) >= RIVAL_TURNS:
            of = held[game["mod"]][game["level"]]
            if len(of) < RIVAL_GAMES:
                of.append((game["tags"][0], game["day"]))
    return {mod: dict(levels) for mod, levels in held.items()}


def by_rival(levels: dict[str, dict[int, list[tuple[str, str]]]], read: dict[str, dict[int, tuple[float, float, float]]]) -> list[dict]:
    """Where a turn goes against each rival of `faced`, off each game's `turns`
    (`read`, by tag), the least time a turn first. The levels are those every
    rival read has `RIVAL_LEAST` games at; one without any is left out."""
    said: dict[str, dict[int, list[tuple[str, list[float]]]]] = {}
    for mod, of in levels.items():
        said[mod] = {}
        for level, games in of.items():
            held = [(day, [turn for number, turn in read.get(tag, {}).items() if number <= RIVAL_TURNS]) for tag, day in games]
            held = [(day, [mean([turn[i] for turn in game]) for i in range(len(PARTS))]) for day, game in held if 5 * len(game) >= 4 * RIVAL_TURNS]
            if len(held) >= RIVAL_LEAST:
                said[mod][level] = held
    said = {mod: of for mod, of in said.items() if len(of) > 1}
    shared = sorted(set.intersection(*map(set, said.values()))) if said else []
    out = []
    for mod, of in said.items() if shared else ():
        games = [game for level in shared for game in of[level]]
        out.append({
            "mod": mod, "games": len(games), "levels": shared, "from": min(day for day, _ in games), "to": max(day for day, _ in games),
            "a_turn": [round(mean([mean([parts[i] for _, parts in of[level]]) for level in shared]), 3) for i in range(len(PARTS))],
        })
    return sorted(out, key=lambda row: sum(row["a_turn"]))


def recorded(ledger: pathlib.Path, commit: str, tag: str) -> dict[int, tuple[float, float, float]]:
    """One game's turns, or none where its recording cannot be read."""
    found = subprocess.run(["git", "-C", str(ledger), "cat-file", "blob", f"{commit}:runs/{tag}/events.jsonl.gz"],
                           stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, check=False)
    try:
        return turns(rows(gzip.decompress(found.stdout))) if found.returncode == 0 else {}
    except (OSError, EOFError):
        return {}


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n", 1)[0])
    parser.add_argument("--record", action="store_true", help=f"write {OUT}")
    parser.add_argument("--ledger", type=pathlib.Path, default=ROOT, help="the clone the recordings are read through")
    parser.add_argument("--jobs", type=int, default=6)
    args = parser.parse_args(argv)
    commit = subprocess.run(["git", "-C", str(ROOT), "rev-parse", "refs/remotes/origin/ledger"],
                            stdout=subprocess.PIPE, text=True, check=True).stdout.strip()
    timed = timed_games(ROOT)
    games, rivals = chosen(timed), faced(timed)
    tags = sorted({tag for tag, _ in games} | {tag for levels in rivals.values() for of in levels.values() for tag, _ in of})
    with concurrent.futures.ProcessPoolExecutor(args.jobs) as pool:
        found = dict(zip(tags, pool.map(recorded, [args.ledger] * len(tags), [commit] * len(tags), tags)))
    read = [found[tag] for tag, _ in games]
    days = sorted(day for (_, day), game in zip(games, read) if game)
    if not days:
        print("turn_split: no recording could be read", file=sys.stderr)
        return 1
    reading = {"taken": datetime.datetime.now(datetime.timezone.utc).date().isoformat(), "from": days[0], "to": days[-1], **split(read),
               "rivals": by_rival(rivals, found), "rival_turns": RIVAL_TURNS}
    text = json.dumps(reading, indent=1) + "\n"
    if args.record:
        (ROOT / OUT).write_text(text, encoding="utf-8")
    print(text, end="")
    print(f"turn_split: {reading['games']} of {len(games)} games read", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
