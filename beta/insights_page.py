#!/usr/bin/env python3
"""The figures of AI Insights' chart, on Unreviewed Gen AI Charts since 2026-12-04.

    insights_page.py <source_tree>              print the record as JSON
    insights_page.py <source_tree> <page.html>  write it into the page

AI Insights (`beta/insights.html`, at `<lane>/charts/ai-insights/`) was the
first page under Charts/ from 2026-11-24 (operator: "we want a new ai
insights"), and its first insight was the games against Civilization VI's
own AI switched between Lv 5 and Lv 8 (operator: "for the first
visualization, we should show the civvis vs lv 8 deity ai chart, switching
between lv 8, 7, 6, 5 to highlight that smarter ai picks up speed"). On
2026-12-04 that chart moved to Unreviewed Gen AI Charts (`beta/random.html`)
without its title and notes (operator: "move ai inishgt chart into unreviewed
gen ai charts. scra the title and notes"), and the page, with nothing left on
it, left the tree. The record and its slot, `insights-data`, kept their
names, so a lane pinned to a revision from before still fills its AI
Insights page with this, and main's fills the chart where it is now.

The record is under `speed`:

- **levels**, the games against Civilization VI's own AI at Lv 5 King, Lv 6
  Emperor, Lv 7 Immortal and Lv 8 Deity, in that order (`LEVELS`, the order
  the chart's switch lists them). Each is the level's every counted game: its
  number and name, the games, CIVVIS's wins among them, the days of its
  first and newest game, and per victory type the count on each turn from 1
  to 250 (a type nobody won at the level is left out). `median` is the turn
  by which half of the level's games were over, whoever won them.

The games are Win Analytics' own, counted by its own functions
(`research_page.level_groups`, `research_page.window`): one CIVVIS AI agent
inside Civilization VI against the game's AI, six players on a Continents
map at Online speed, played to the full 250 turns and ended in a victory,
CIVVIS's or the AI's. So this chart and the chart of the same name there
are drawn from the same games by construction, read off `results.jsonl` on
the ledger branch at publish. A level nobody has played is not in the
record, and the chart says so on that level's button.

Until the title went, a publish warned when a stronger level's games were
no sooner over than a weaker one's, since the title said they would be. The
chart claims nothing now, so it draws what the games say and nothing warns.

Like the site's other pages this runs inside the script that publishes the
whole site: what it cannot read costs the page its figures, said on stderr,
and never the publish.
"""

from __future__ import annotations

import json
import pathlib
import re
import sys

import home_rankings as ranks
import research_page

SLOT = re.compile(r'(<script type="application/json" id="insights-data">)(.*?)(</script>)', re.S)

#: The levels the chart switches between (operator 2026-11-24: "switching
#: between lv 8, 7, 6, 5"), in the order its switch lists them: from the
#: weakest up, and the first is the one it opens on (operator
#: 2026-11-25: "in smart ai picks up speed, list 5 6 7 8. default to 5 at
#: the top").
LEVELS = [5, 6, 7, 8]


def speed(source: pathlib.Path) -> dict | None:
    """The chart's games: every counted game against the AI at each
    of `LEVELS`, or `None` when none of them has one."""
    rows = ranks.results(source)
    if not rows:
        return None
    played = research_page.level_groups(rows, lambda tags: research_page.unmodded_limits(source, tags))
    levels = []
    for level in LEVELS:
        games = research_page.window(played.get(level) or [], None)
        if not games or not games["games"]:
            continue
        # The turn half of the level's games were over by: the median over
        # every victory type, off the same counts the page stacks.
        ended: dict[int, int] = {}
        for victory in games["victories"].values():
            for turn, count in enumerate(victory["turns"], start=1):
                if count:
                    ended[turn] = ended.get(turn, 0) + count
        levels.append(
            {
                "level": level,
                "rung": ranks.CIV6_RUNGS[level - 1].title(),
                "games": games["games"],
                "won": sum(victory["won"] for victory in games["victories"].values()),
                "from": games["from"],
                "to": games["to"],
                "median": research_page.median(ended),
                "victories": {
                    name: victory["turns"] for name, victory in games["victories"].items() if victory["games"]
                },
            }
        )
    return {"levels": levels} if levels else None


def record(source: pathlib.Path) -> dict | None:
    """The chart's record, or `None` when it has no figures."""
    out: dict = {"turns": research_page.TURNS, "victories": research_page.VICTORIES, "speed": None}
    try:
        out["speed"] = speed(source)
    except (ValueError, KeyError, TypeError, AttributeError, IndexError) as error:
        print(f"insights_page: no games against the game's AI ({error})", file=sys.stderr)
    return out if out["speed"] else None


def fill(page: str, data: dict | None) -> str | None:
    """The page with its slot filled, or `None` when it has no slot."""
    # `<` is escaped so no name or sentence can close the script element.
    text = json.dumps(data, ensure_ascii=False, separators=(",", ":")).replace("<", "\\u003c")
    filled, count = SLOT.subn(lambda m: m[1] + text + m[3], page, count=1)
    return filled if count else None


def main(argv: list[str]) -> int:
    if len(argv) not in (2, 3):
        print(__doc__, file=sys.stderr)
        return 2
    data = record(pathlib.Path(argv[1]))
    if len(argv) == 2:
        json.dump(data, sys.stdout, ensure_ascii=False, indent=2)
        print()
        return 0
    page = pathlib.Path(argv[2])
    filled = fill(page.read_text(encoding="utf-8"), data)
    if filled is None:
        print(f"insights_page: {page} has no insights slot; left as it is", file=sys.stderr)
        return 0
    page.write_text(filled, encoding="utf-8")
    if data is None:
        print(f"insights_page: no figures to write into {page}", file=sys.stderr)
    else:
        said = [f"Lv {level['level']} {level['games']}" for level in data["speed"]["levels"]]
        print(f"insights_page: wrote the games against the AI ({', '.join(said)}) into {page}", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
