#!/usr/bin/env python3
"""How many games were played: the home page's two counts for the week, and
the General page's charts of them over time.

    general_page.py <source_tree>              print the record as JSON
    general_page.py <source_tree> <page.html>  write it into the page

Operator, 2026-12-11: "top of home add: CIVVIS->Firaxis Civ 6 Testing games
and the count (for the week) and to the right of that add CIVVIS self-play
games count for the week. Add the live charts for these over time a new
chart/General. but having these on the top of home is good for tracking."

Two kinds of game, counted the way the site already counts each:

- **firaxis**, the testing games: a CIVVIS AI agent inside Civilization VI
  against the game's own AI. One line of `results.jsonl` on the `ledger`
  branch is one run (`home_rankings.results`); a game reloaded from its
  autosave is several runs and counts once, by its best run, and a game
  whose every run is `unfinished` (a launch that never reached a board, or a
  game a harness or a person stopped) is not a game. That is
  `home_rankings.tournament_series`'s rule, asked here of every game on the
  ledger and not only a tournament's. A game is counted at the moment its
  best run was recorded (`utc`), which is when it ended.
- **self_play**, CIVVIS against itself in the simulator: the games of the
  self-play tournaments, one report each under `docs/gene_screens/`
  (`self_play_page.reports`, `self_play_page.tournament`), the list the
  Tournaments page shows. A tournament's games are counted at the moment it
  ended: when it began plus the hours it played, where its report gives
  both; when it began, where it gives only that; and otherwise the end of
  the day in its file name, the day it was reported. A report with no day at
  all is in the total and in no day (`undated`).

Both pages carry the same empty slot,
`<script type="application/json" id="general-data">null</script>`, and
`beta/publish.sh` fills it with what this prints. The record:

- **to**: the moment the record was read, `YYYY-MM-DDTHH:MM:SSZ`. Every
  window is counted back from it and not from the newest game, so a week in
  which nothing was played reads as none.
- **span**: the days in "the week", `SPAN`.
- **firaxis** and **self_play**, each `None` when it cannot be read, else:
  - **week**: the games that ended in the `SPAN` days of 24 hours back from
    `to`. The home page's figure.
  - **prior**: the games of the `SPAN` days before those.
  - **total**: every game, and **undated** those of them with no day.
  - **from**: the UTC day of the first game, and **daily**: the games that
    ended on each UTC day from `from` to the day of `to`, a day with none
    included, so the page adds up any stretch of days without reading a
    calendar.

`None` when neither kind can be read. A game recorded after `to` (a test's
`to`, or a clock that ran ahead) is not counted.

The ledger moves with every game and the reports with every published
batch, so nothing here is committed: each lane shows the counts as of its
build, and they are as live as the site's last publish. Like the other
pages' scripts this runs inside the script that publishes the whole site,
so what it cannot read costs the page that kind's figures, said on stderr,
and never costs the site its publish.
"""

from __future__ import annotations

import datetime
import json
import pathlib
import re
import sys

import home_rankings
import self_play_page

SLOT = re.compile(r'(<script type="application/json" id="general-data">)(.*?)(</script>)', re.S)

#: The days in "the week" (operator: "the count (for the week)"): seven days
#: of 24 hours back from the moment the record is read.
SPAN = 7

UTC = datetime.timezone.utc
DAY = datetime.timedelta(days=1)
STAMP = "%Y-%m-%dT%H:%M:%SZ"


def moment(stamp: object) -> datetime.datetime | None:
    """A result line's `utc`, `2026-12-12T04:41:21Z`, as a moment."""
    try:
        return datetime.datetime.strptime(str(stamp), STAMP).replace(tzinfo=UTC)
    except ValueError:
        return None


def firaxis_games(rows: list[dict]) -> list[tuple[datetime.datetime | None, int]]:
    """Every finished game on the ledger as `(when it ended, 1)`: a game
    once, by its best run, and not at all when no run of it finished."""
    runs: dict[str, list[dict]] = {}
    for row in rows:
        key = home_rankings.game_key(row) if isinstance(row, dict) else None
        if key and row.get("outcome") in home_rankings.OUTCOMES:
            runs.setdefault(key, []).append(row)
    games = []
    for key in sorted(runs):
        ending = min(runs[key], key=lambda row: home_rankings.OUTCOMES.index(row["outcome"]))
        if ending["outcome"] != "unfinished":
            games.append((moment(ending.get("utc")), 1))
    return games


def ended(row: dict, to: datetime.datetime) -> datetime.datetime | None:
    """When a self-play tournament ended, off its line of the Tournaments
    page's record (`self_play_page.tournament`), or `None` for one with no
    day (see the module's own account). A tournament reported by its day
    alone ended by the end of that day, which on the day the record is read
    (`to`) has not come yet: it ended by now."""
    try:
        if row.get("started"):
            began = datetime.datetime.strptime(row["started"], "%Y-%m-%d %H:%M").replace(tzinfo=UTC)
            hours = row.get("hours")
            return began + datetime.timedelta(hours=hours) if isinstance(hours, (int, float)) else began
        if row.get("date"):
            day = datetime.datetime.strptime(row["date"], "%Y-%m-%d").replace(tzinfo=UTC)
            return min(day + DAY - datetime.timedelta(seconds=1), to) if day <= to else day
    except (TypeError, ValueError):
        return None
    return None


def self_play_games(found: list[tuple[str, dict]], to: datetime.datetime) -> list[tuple[datetime.datetime | None, int]]:
    """Every self-play tournament as `(when it ended, its games)`, as of `to`."""
    games = []
    for name, report in found:
        row = self_play_page.tournament(name, report)
        if row["games"] > 0:
            games.append((ended(row, to), row["games"]))
    return games


def kind(games: list[tuple[datetime.datetime | None, int]], to: datetime.datetime) -> dict | None:
    """One kind's part of the record (`week`, `prior`, `total`, `undated`,
    `from`, `daily`) for its games, each `(when it ended, how many)`, as of
    `to`. `None` without a game."""
    today = to.date()
    dated = [(at, count) for at, count in games if at is not None and at <= to]
    undated = sum(count for at, count in games if at is None)
    if not dated and not undated:
        return None
    week = to - SPAN * DAY
    prior = week - SPAN * DAY
    out = {
        "week": sum(count for at, count in dated if at > week),
        "prior": sum(count for at, count in dated if prior < at <= week),
        "total": sum(count for _, count in dated) + undated,
        "undated": undated,
        "from": None,
        "daily": [],
    }
    if dated:
        first = min(at for at, _ in dated).date()
        daily = [0] * ((today - first).days + 1)
        for at, count in dated:
            daily[(at.date() - first).days] += count
        out["from"], out["daily"] = first.isoformat(), daily
    return out


def record(rows: list[dict] | None, found: list[tuple[str, dict]] | None, to: datetime.datetime) -> dict | None:
    """The pages' record as of `to`, for the ledger's result lines (`rows`)
    and the self-play reports (`found`); either may be `None` or empty, and
    its kind is then `None`. `None` when both are."""
    to = to.astimezone(UTC).replace(microsecond=0)
    firaxis = kind(firaxis_games(rows), to) if rows else None
    self_play = kind(self_play_games(found, to), to) if found else None
    if firaxis is None and self_play is None:
        return None
    return {"to": to.strftime(STAMP), "span": SPAN, "firaxis": firaxis, "self_play": self_play}


def general(source: pathlib.Path, to: datetime.datetime | None = None) -> dict | None:
    """The record for a source tree as of `to` (now, when not given). A
    kind that cannot be read is `None` in it."""
    to = to or datetime.datetime.now(UTC)
    rows = found = None
    try:
        rows = home_rankings.results(source)
    except Exception as error:  # noqa: BLE001 - see the module's last paragraph
        print(f"general_page: the ledger's results could not be read ({error!r}); no testing games", file=sys.stderr)
    try:
        found = self_play_page.reports(source)
    except Exception as error:  # noqa: BLE001 - see the module's last paragraph
        print(f"general_page: the self-play reports could not be read ({error!r}); no self-play games", file=sys.stderr)
    try:
        return record(rows, found, to)
    except Exception as error:  # noqa: BLE001 - see the module's last paragraph
        print(f"general_page: the games could not be counted ({error!r}); no record", file=sys.stderr)
        return None


def fill(page: str, data: dict | None) -> str | None:
    """The page with its slot filled, or `None` when it has no slot."""
    # `<` is escaped so nothing in the record can close the script element.
    text = json.dumps(data, ensure_ascii=False, separators=(",", ":")).replace("<", "\\u003c")
    filled, count = SLOT.subn(lambda m: m[1] + text + m[3], page, count=1)
    return filled if count else None


def said(data: dict) -> str:
    """The record in a line, for the publish log."""
    parts = []
    for key, name in (("firaxis", "testing games"), ("self_play", "self-play games")):
        part = data.get(key)
        parts.append(f"{part['week']} {name} in the last {data['span']} days ({part['total']} in all)" if part else f"no {name}")
    return ", ".join(parts)


def main(argv: list[str]) -> int:
    if len(argv) not in (2, 3):
        print(__doc__, file=sys.stderr)
        return 2
    source = pathlib.Path(argv[1])
    if len(argv) == 2:
        json.dump(general(source), sys.stdout, ensure_ascii=False, indent=2)
        print()
        return 0
    page = pathlib.Path(argv[2])
    text = page.read_text(encoding="utf-8")
    # The record is not read for a page with no place for it: a home page
    # from before 2026-12-11.
    if not SLOT.search(text):
        print(f"general_page: {page} has no games slot; left as it is", file=sys.stderr)
        return 0
    data = general(source)
    page.write_text(fill(text, data), encoding="utf-8")
    if data is None:
        print(f"general_page: no games to write into {page}", file=sys.stderr)
    else:
        print(f"general_page: wrote {said(data)} as of {data['to']} into {page}", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
