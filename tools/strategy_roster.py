"""Named CIVVIS opponents and their live plans, in src/strategies.rs roster order."""

from __future__ import annotations

import json
import random
import sys
from pathlib import Path

AGENTS = {
    "jack": ("JackOfAllTrades", "civvis"),
    "siege": ("SiegeTheDay", "domination"),
    "moonshot": ("MoonshotFactory", "science"),
    "tourist": ("CultureShock", "culture"),
    "holy": ("LeapOfFaith", "religious"),
    "swing": ("SwingVote", "diplomatic"),
    "tally": ("RunUpTheScore", "score"),
    "forward": ("ForwardSettle", "expansion"),
    "foundry": ("HammerTime", "production"),
}
AGENT_HANDLES = {key: name for key, (name, _) in AGENTS.items()}
AGENT_LANES = {key: lane for key, (_, lane) in AGENTS.items()}


def ranked(ratings: dict, excluded=()) -> list[str]:
    """An opening awaiting its first result still gets a turn at the end."""
    eligible = (key for key in AGENTS if key not in excluded)
    return sorted(eligible, key=lambda key: -ratings.get(key, {}).get("elo", float("-inf")))


def series_agents(ratings: dict, game: int, seats: int = 5, excluded=()) -> list[str]:
    """Keep the top three and cycle the remaining seats in consecutive pairs
    (one at a four-seat table). Shuffle seats separately from selection."""
    order = ranked(ratings, excluded)
    if game < 1 or not 1 <= seats <= len(order):
        raise ValueError("expected a positive game number and enough eligible strategies")
    fixed = min(3, seats)
    hand, rest = order[:fixed], order[fixed:]
    count = seats - fixed
    start = (game - 1) * count
    hand.extend(rest[i % len(rest)] for i in range(start, start + count))
    random.Random(f"CIVVIS series game {game}").shuffle(hand)
    return hand


if __name__ == "__main__":
    # The ten-player league lobby disables Diplomatic victory.
    source = Path(__file__).resolve().parents[1] / "data" / "strategy_elo.json"
    ratings = json.loads(source.read_text(encoding="utf-8"))["ratings"]
    print(",".join(series_agents(ratings, int(sys.argv[1]), excluded={"swing"})))
