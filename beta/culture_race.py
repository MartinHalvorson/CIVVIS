"""How close a Culture victory is at turn 150, ours and a rival's.

A Culture victory takes more visiting tourists than any other civ has domestic
ones, and the control mod writes both counts down every turn
(`civ6_ladder.culture_marks`). This says, level by level, how much of that the
games told to aim for Culture had at turn 150 and how much their closest rival
had; and of every game at the hardest level, how often a rival that far along
went on to win by Culture.

⭐ WHY (2026-12-24). The Diplomatic, Religious and space races each had a
chart and Culture none, though 534 Deity games had aimed for it and 5 were
won. At turn 150 the median one had 0.3% of the tourists it needed, its closest
rival 30%. Where a rival was past 60%, one then won by Culture in 43% of games;
under 40%, in 6%: what our AI can go by when it chooses whom to hold back.
"""

from __future__ import annotations

import math
import statistics

#: The turn read, as `civ6_ladder.culture_marks` spells it.
MARK = "150"

#: Where the lots of a rival's progress begin, in percent of a win.
STEPS = (0, 20, 40, 60, 80)

#: The fewest games for a level or a lot to be told.
FEWEST = 10


def quarters(figures: list[float]) -> list[float]:
    """The first quarter, the middle and the third quarter of some figures."""
    low, middle, high = statistics.quantiles(figures, n=4, method="inclusive")
    return [round(figure, 2) for figure in (low, middle, high)]


def race(games: list[dict], levels: tuple[int, ...]) -> dict | None:
    """For the page: a row for each of `levels`, hardest first, of its games
    that aimed for Culture: how many, how many of them CIVVIS won, how many
    reached the mark, and the `quarters` of our progress and of the closest
    rival's there (`None` under `FEWEST`). Then the `lots` of every game at
    the hardest level by its closest rival's progress (`STEPS`): the games and
    those a rival won by Culture. `games` hold the `level`, the `day`, whether
    it was `aimed` at Culture, `won` by CIVVIS and `lost` to a rival's Culture
    victory, and `ours` and `theirs`, the progress at the mark in percent,
    `None` where a game does not say."""
    aimed = [game for game in games if game["aimed"]]
    if not aimed:
        return None
    rows = []
    for level in sorted(levels, reverse=True):
        held = [game for game in aimed if game["level"] == level]
        read = [game for game in held if game["ours"] is not None and game["theirs"] is not None]
        told = len(read) >= FEWEST
        rows.append({"level": level, "games": len(held), "won": sum(game["won"] for game in held),
                     "won_culture": sum(game.get("won_culture", False) for game in held), "read": len(read),
                     "ours": quarters([game["ours"] for game in read]) if told else None,
                     "theirs": quarters([game["theirs"] for game in read]) if told else None})
    hardest = [game for game in games if game["level"] == max(levels) and game["theirs"] is not None]
    lots = []
    for start, end in zip(STEPS, (*STEPS[1:], math.inf)):
        lot = [game["lost"] for game in hardest if start <= game["theirs"] < end]
        lots.append([len(lot), sum(lot)])
    days = [game["day"] for game in (*aimed, *hardest) if game["day"]]
    return {"since": min(days), "to": max(days), "levels": rows, "steps": list(STEPS), "lots": lots}
