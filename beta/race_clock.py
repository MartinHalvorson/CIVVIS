"""How long a Deity game stays open: the share no rival has won yet, turn by
turn, and the turns CIVVIS won its own.

⭐ WHY (2026-12-24). Rivals' victories end most Deity games, and no chart said
by which turn CIVVIS has to win. Over 2,070 games a rival had won 2.5% by turn
150, half by turn 185 and 90% by turn 200; the ten turns from 185 to 195 took
33 games in 100. It was the same clock in October, November and early December,
and within 1.1 points at every turn with the games CIVVIS conceded or was
eliminated from left out. CIVVIS's own Science wins came at turn 191 in the
middle, when 31% of the games are open, its Religious ones at 167, when 88% are.

A game CIVVIS won, or left early, does not say when a rival would have won it.
Until then it was open, so it counts among the open games up to its last turn
and drops out (Kaplan and Meier's estimate), and each kind of rival's victory
is given its part of the games lost (Aalen and Johansen's).
"""

from __future__ import annotations

import math

#: The turn the chart begins at. No rival had won before turn 108.
FIRST = 100
#: The fewest rivals' victories the clock is read off.
FEWEST = 50
Z = 1.96


def clock(games: list[tuple[int, bool, int]], kinds: int, turns: int, score: int) -> dict | None:
    """For the page: `open`, the percent of games no rival has won by the end
    of each turn from `from` to `turns`, `give` its 95% range either side,
    `lost` the percent a rival has won by each of the `kinds` victories, and
    `won` the turns of CIVVIS's own by kind. A game is its last turn, whether
    CIVVIS won it and the victory it ended in, counted from 1, 0 for none.

    A victory on Score (`score`, its number) before the last turn is that of a
    game set to end sooner: its clock ran out, and no rival was quick. Under
    `FEWEST` rivals' victories it is those counts alone, and `None` with no
    game."""
    ends: dict[int, list[int]] = {}
    left: dict[int, int] = {}
    won: list[list[int]] = [[] for _ in range(kinds)]
    for turn, ours, how in games:
        turn = min(turn, turns)
        left[turn] = left.get(turn, 0) + 1
        if ours and how:
            won[how - 1].append(turn)
        elif not ours and how and not (how == score and turn < turns):
            ends.setdefault(turn, [0] * kinds)[how - 1] += 1
    beaten = sum(map(sum, ends.values()))
    if beaten < FEWEST:
        return {"games": len(games), "beaten": beaten, "fewest": FEWEST} if games else None
    playing, still, variance, lost = len(games), 1.0, 0.0, [0.0] * kinds
    out: dict = {"games": len(games), "beaten": beaten, "from": FIRST, "open": [], "give": [], "lost": [[] for _ in range(kinds)], "won": [sorted(at) for at in won]}
    for turn in range(turns + 1):
        by = ends.get(turn)
        if by:
            for kind, n in enumerate(by):
                lost[kind] += still * n / playing
            n = sum(by)
            still *= 1 - n / playing
            variance += n / (playing * (playing - n)) if playing > n else 0.0
        playing -= left.get(turn, 0)
        if turn >= FIRST:
            out["open"].append(round(100 * still, 1))
            out["give"].append(round(100 * Z * still * math.sqrt(variance), 1))
            for kind in range(kinds):
                out["lost"][kind].append(round(100 * lost[kind], 1))
    return out
