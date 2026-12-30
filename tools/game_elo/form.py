#!/usr/bin/env python3
"""How strong each agent is now, at each kind of table the ratings are measured at.

    python3 tools/game_elo/form.py            write data/strategy_elo_form.json
    python3 tools/game_elo/form.py --check    exit 1 when it is not what the logs say

The agents change every day and a published rating is the mean of its last four daily
runs, so it follows them days late: LeapOfFaith won 19%, 36%, 58% and 78% of its Prince
tables with six players in the runs of 2026-12-25 to 28. Neither does one number say how
an agent does with two players and with six, or with a victory turned off.

This reads the same logs a day at a time. Every agent's strength may drift from one run to
the next, by `DRIFT` or so, and each run's tables then say where it is. Only tables between
agents at Prince count, where nobody has a bonus. `tools/elo_run.py publish` runs it after
each refresh. `src/game_elo.rs` forecasts such tables with it, and shows it nowhere.

A table has one winner, so where its row says how everybody finished (`finish`), who came
ahead of whom among the others counts too, for less than the win.
"""
from __future__ import annotations

import json
import math
from pathlib import Path
import statistics
import sys

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "data" / "strategy_elo_form.json"
PER_LOGIT = 400 / math.log(10)
#: How far a strength may go from one daily run to the next, and how far one agent may be
#: from another before any game is read, as logarithms of the odds. 0.45 foretold the next
#: run best over the 13 setups, and 0.3 to 1.0 did nearly as well.
DRIFT, AT_FIRST = 0.45, 2.0
#: What each placing behind the winner counts, against a win's 1, and how much of a
#: strength shows in it. Coming second is not quite the skill of winning: counted whole,
#: the placings foretold winners worse than the wins alone (docs/ELO.md).
PLACING, SHOWS = 0.25, 0.4
#: The strengths are told from the middle agent, which is given this number. The site's own
#: rival is no agent of these logs, and `data/game_elo.json` has a number for it on this
#: scale. Told from `stock`, which wins next to nothing and so is poorly known, all the
#: others rose by 100 to 165 at one refresh, and that rival, whose number stood still, was
#: said to win 21% of the four-player tables where it had won 36% (docs/ELO.md).
MIDDLE_ELO = 1500.0
CONTINENTS = "continents6"
VICTORIES = ("science", "culture", "religious", "diplomatic", "domination")
#: Each setup's log, by the name the page's forecast knows it by: its players, and the
#: victories that end a game beside the Score (docs/ELO.md, `SETUPS` of `strategy_elo.rs`).
SETUPS = {
    "default4": ("", 4, VICTORIES),
    "default4_no_diplo": ("_no_diplo", 4, ("science", "culture", "religious", "domination")),
    CONTINENTS: (f"_{CONTINENTS}", 6, VICTORIES),
    f"{CONTINENTS}_no_diplo": (f"_{CONTINENTS}_no_diplo", 6, ("science", "culture", "religious", "domination")),
    f"{CONTINENTS}_no_diplo_religion": (f"_{CONTINENTS}_no_diplo_religion", 6, ("science", "culture", "domination")),
    f"{CONTINENTS}_science": (f"_{CONTINENTS}_science", 6, ("science",)),
    f"{CONTINENTS}_culture": (f"_{CONTINENTS}_culture", 6, ("culture",)),
    f"{CONTINENTS}_religion": (f"_{CONTINENTS}_religion", 6, ("religious",)),
    f"{CONTINENTS}_diplomacy": (f"_{CONTINENTS}_diplomacy", 6, ("diplomatic",)),
    f"{CONTINENTS}_domination": (f"_{CONTINENTS}_domination", 6, ("domination",)),
    f"{CONTINENTS}_score": (f"_{CONTINENTS}_score", 6, ()),
    "pangaea2": ("_pangaea2", 2, VICTORIES),
    "pangaea2_no_religion": ("_pangaea2_no_religion", 2, ("science", "culture", "diplomatic", "domination")),
}


def solve(matrix: list[list[float]], right: list[float]) -> list[float]:
    """`matrix` times what makes `right`; it is symmetric and positive."""
    size = len(right)
    rows = [[*row, value] for row, value in zip(matrix, right)]
    for at in range(size):
        pivot = rows[at]
        for below in rows[at + 1:]:
            part = below[at] / pivot[at]
            for column in range(at, size + 1):
                below[column] -= part * pivot[column]
    out = [0.0] * size
    for at in reversed(range(size)):
        out[at] = (rows[at][size] - sum(rows[at][other] * out[other] for other in range(at + 1, size))) / rows[at][at]
    return out


def inverse(matrix: list[list[float]]) -> list[list[float]]:
    size = len(matrix)
    return [solve(matrix, [float(row == column) for row in range(size)]) for column in range(size)]


def placings(game: dict, place: dict[str, int]) -> list[tuple[list[int], int, float, float]]:
    """What a table says of who is stronger, a choice at a time: the seats it was between,
    the one that came first of them, what that counts, and how much of a strength shows.
    The winner is chosen from everybody, and then each other seat from those it did not
    finish behind. Two that finished level are each chosen from the same seats."""
    seats, winner, finish = [place[seat] for seat in game["seats"]], game["winner"], game.get("finish")
    choices = [(seats, seats[winner], 1.0, 1.0)]
    if finish and None not in finish:
        others = [at for at in range(len(seats)) if at != winner]
        for at in others:
            behind = [seats[other] for other in others if finish[other] <= finish[at]]
            if len(behind) > 1:
                choices.append((behind, seats[at], PLACING, SHOWS))
    return choices


def read_run(tables: list[tuple[list[int], int, float, float]], before: list[float], doubt: list[list[float]]):
    """What a run's choices (`placings`) make of each strength, and the doubt left: the
    likeliest strengths, where `before` and its `doubt` (variances) were thought."""
    size, trust, now = len(before), inverse(doubt), list(before)
    for _ in range(100):
        slope = [-sum(trust[one][other] * (now[other] - before[other]) for other in range(size)) for one in range(size)]
        curve = [list(row) for row in trust]
        for seats, first, counts, shows in tables:
            top = max(now[seat] for seat in seats)
            worth = [math.exp(shows * (now[seat] - top)) for seat in seats]
            total = sum(worth)
            share = [value / total for value in worth]
            steep, bent = counts * shows, counts * shows * shows
            slope[first] += steep
            for one, mine in zip(seats, share):
                slope[one] -= steep * mine
                curve[one][one] += bent * mine
                for other, its in zip(seats, share):
                    curve[one][other] -= bent * mine * its
        step = solve(curve, slope)
        now = [value + max(-2.0, min(2.0, move)) for value, move in zip(now, step)]
        if max(map(abs, step)) < 1e-9:
            break
    return now, inverse(curve)


def form(log: list[dict]) -> dict[str, float]:
    """Each agent's strength after the newest run of `log`, in Elo points."""
    log = [game for game in log if game["kind"] == "pool" and game["rung"] == "prince" and game.get("winner") is not None]
    names = sorted({seat for game in log for seat in game["seats"]})
    place = {name: at for at, name in enumerate(names)}
    now = [0.0] * len(names)
    doubt = [[AT_FIRST**2 * (one == other) for other in range(len(names))] for one in range(len(names))]
    for order, run in enumerate(sorted({game["run"] for game in log})):
        if order:
            for at in range(len(names)):
                doubt[at][at] += DRIFT**2
        tables = [choice for game in log if game["run"] == run for choice in placings(game, place)]
        now, doubt = read_run(tables, now, doubt)
    middle = statistics.median(now)
    return {name: round(MIDDLE_ELO + PER_LOGIT * (now[place[name]] - middle), 0) for name in names}


def text() -> str:
    lines = []
    for name, (log, players, victories) in SETUPS.items():
        with open(ROOT / "data" / f"strategy_elo{log}_games.jsonl", encoding="utf-8") as games:
            strengths = form([json.loads(line) for line in games])
        lines.append(f' "{name}": ' + json.dumps({"players": players, "victories": victories, "elo": strengths}))
    return "{\n" + ",\n".join(lines) + "\n}\n"


def main(argv: list[str]) -> int:
    now = text()
    if argv != ["--check"]:
        OUT.write_text(now, encoding="utf-8")
        print(f"wrote {OUT.relative_to(ROOT)}")
    elif not OUT.exists() or OUT.read_text(encoding="utf-8") != now:
        print(f"{OUT.relative_to(ROOT)} is not what the logs say: run python3 tools/game_elo/form.py")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
