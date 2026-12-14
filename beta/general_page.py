#!/usr/bin/env python3
"""How many games were played: Home's four game-count tiles and the General
page's charts of them over time.

    general_page.py <source_tree>              print the record as JSON
    general_page.py <source_tree> <page.html>  write it into the page

Four kinds of game, in the order both Home and Charts/General show them:

- **self_play** ("CIVVIS self-play games"): CIVVIS against itself in the
  simulator — the games of the self-play tournaments, one report each under
  `docs/gene_screens/` (`self_play_page.reports`, `self_play_page.tournament`),
  the list the Tournaments page shows. A tournament's games are counted at
  the moment it ended: when it began plus the hours it played, where its
  report gives both; when it began, where it gives only that; and otherwise
  the end of the day in its file name, the day it was reported. A report
  with no day at all is in the total and in no day (`undated`).
- **firaxis** ("Firaxis Benchmarking"): single-seat verification games of a
  CIVVIS AI agent inside Civilization VI against the game's own AI. One line
  of `results.jsonl` on the `ledger` branch is one run
  (`home_rankings.results`); a game reloaded from its autosave is several
  runs and counts once, by its best run, and a game whose every run is
  `unfinished` is not a game. Multi-seat automated hotseat tables (whose
  `civ` joins multiple seats with `+`, or whose key starts with
  `civvis-t13-`) are counted under `hotseat_testing` instead so no game is
  counted twice.
- **hotseat_testing** ("CIVVIS AI x Firaxis Testing"): fully automated
  unattended Civilization VI Hot Seat games testing CIVVIS AI, Firaxis AI,
  and/or rival AI mods with no human playing. Read from
  `hotseat_testing.jsonl` on the `ledger` branch
  (`tools/hotseat_testing_ledger.py`) combined and deduplicated with
  multi-seat automated hotseat tables recorded on `results.jsonl`.
- **dev_playtesting** ("Dev Playtesting"): human playtesting games by `dev`
  on `people.jsonl` on the `ledger` branch (`tools/people_elo.py`) where
  `dev` played out at least the first 20 turns (`DEV_MIN_TURNS`), including
  centaur games where `dev` passed the reins to an AI after turn 20
  (`taken_over.turn >= 20`). Standing and centaur lines belonging to the
  same game (linked by `taken_over.tag` or shared start timestamp `at`)
  merge and count once.

Both pages carry the same empty slot,
`<script type="application/json" id="general-data">null</script>`, and
`beta/publish.sh` fills it with what this prints. The record:

- **to**: the moment the record was read, `YYYY-MM-DDTHH:MM:SSZ`. Every
  window is counted back from it and not from the newest game, so a week in
  which nothing was played reads as none.
- **span**: the days in "the week", `SPAN`.
- **self_play**, **firaxis**, **hotseat_testing**, and **dev_playtesting**,
  each `None` when its source cannot be read, else:
  - **week**: the games that ended in the `SPAN` days of 24 hours back from
    `to`.
  - **prior**: the games of the `SPAN` days before those.
  - **total**: every game, and **undated** those of them with no day.
  - **from**: the UTC day of the first game (or `None` when no dated games
    exist), and **daily**: the games that ended on each UTC day from `from`
    to the day of `to`, a day with none included.

`None` when no kind can be read. A game recorded after `to` (a test's `to`,
or a clock that ran ahead) is not counted.

The ledger moves with every game and the reports with every published batch,
so nothing here is committed: each lane shows the counts as of its build,
and they are as live as the site's last publish. Like the other pages'
scripts this runs inside the script that publishes the whole site, so what
it cannot read costs the page that kind's figures, said on stderr, and never
costs the site its publish.
"""

from __future__ import annotations

import datetime
import json
import pathlib
import re
import subprocess
import sys

import home_rankings
import self_play_page

SLOT = re.compile(r'(<script type="application/json" id="general-data">)(.*?)(</script>)', re.S)

#: The days in "the week": seven days of 24 hours back from the moment the
#: record is read.
SPAN = 7

#: Ledger branch refs for automated hotseat testing and people's games.
HOTSEAT_TESTING_REF = "refs/remotes/origin/ledger:hotseat_testing.jsonl"
PEOPLE_REF = "refs/remotes/origin/ledger:people.jsonl"

#: Dev Playtesting counts `dev` games where `dev` played at least this many
#: turns before stopping or handing off to an AI (centaur games).
DEV_MIN_TURNS = 20
DEV_PERSON = "dev"

UTC = datetime.timezone.utc
DAY = datetime.timedelta(days=1)
STAMP = "%Y-%m-%dT%H:%M:%SZ"


def moment(stamp: object) -> datetime.datetime | None:
    """A result line's `utc` / `ended` / `at`, `2026-12-12T04:41:21Z`, as a moment."""
    try:
        return datetime.datetime.strptime(str(stamp), STAMP).replace(tzinfo=UTC)
    except ValueError:
        return None


def ledger_jsonl(source: pathlib.Path, ref: str) -> list[dict] | None:
    """Read a JSONL file from a git ref on `source`, or `None` when absent or
    unreadable."""
    try:
        shown = subprocess.run(
            ["git", "-C", str(source), "show", ref], capture_output=True, check=False
        )
    except OSError:
        return None
    if shown.returncode != 0:
        return None
    rows: list[dict] = []
    for line in shown.stdout.decode("utf-8", "replace").splitlines():
        if not line.strip():
            continue
        try:
            parsed = json.loads(line)
        except ValueError:
            continue
        if isinstance(parsed, dict):
            rows.append(parsed)
    return rows


def is_hotseat_testing_result(key: str, ending: dict) -> bool:
    """Whether a finished `results.jsonl` game is a multi-seat automated
    hotseat table rather than a single-seat Firaxis Benchmarking run."""
    civ = str(ending.get("civ") or "")
    return "+" in civ or key.startswith("civvis-t13-")


def _finished_result_games(rows: list[dict]) -> list[tuple[str, dict]]:
    """Every finished game in `results.jsonl`, once by its best run."""
    runs: dict[str, list[dict]] = {}
    for row in rows:
        key = home_rankings.game_key(row) if isinstance(row, dict) else None
        if key and row.get("outcome") in home_rankings.OUTCOMES:
            runs.setdefault(key, []).append(row)
    finished: list[tuple[str, dict]] = []
    for key in sorted(runs):
        ending = min(runs[key], key=lambda row: home_rankings.OUTCOMES.index(row["outcome"]))
        if ending["outcome"] != "unfinished":
            finished.append((key, ending))
    return finished


def firaxis_games(rows: list[dict]) -> list[tuple[datetime.datetime | None, int]]:
    """Every finished single-seat Firaxis Benchmarking game on `results.jsonl`
    as `(when it ended, 1)`: a game once, by its best run, excluding
    multi-seat automated hotseat tables counted under `hotseat_testing`."""
    return [
        (moment(ending.get("utc")), 1)
        for key, ending in _finished_result_games(rows)
        if not is_hotseat_testing_result(key, ending)
    ]


def hotseat_testing_games(
    rows: list[dict] | None,
    hotseat_rows: list[dict] | None = None,
) -> list[tuple[datetime.datetime | None, int]]:
    """Every finished automated hotseat testing game (`CIVVIS AI x Firaxis
    Testing`), combining `hotseat_testing.jsonl` with multi-seat automated
    hotseat tables on `results.jsonl`, deduplicated by tag and start time."""
    seen_tags: set[str] = set()
    seen_starts: set[str] = set()
    games: list[tuple[datetime.datetime | None, int]] = []
    for row in hotseat_rows or ():
        if not isinstance(row, dict):
            continue
        if row.get("person") or row.get("person_seat") is not None or row.get("setup_fault"):
            continue
        result_kind = row.get("result_kind")
        if result_kind is not None and result_kind not in ("victory", "defeat", "time"):
            continue
        tag = str(row.get("tag") or "").strip()
        started = str(row.get("at") or "").strip()
        if (tag and tag in seen_tags) or (started and started in seen_starts):
            continue
        if tag:
            seen_tags.add(tag)
        if started:
            seen_starts.add(started)
        games.append((moment(row.get("ended")) or moment(row.get("at")), 1))
    for key, ending in _finished_result_games(rows or []):
        if not is_hotseat_testing_result(key, ending):
            continue
        if key in seen_tags:
            continue
        seen_tags.add(key)
        games.append((moment(ending.get("utc")), 1))
    return games


def _dev_turns(row: dict) -> int:
    """How many turns `dev` played in one `people.jsonl` line: the handover
    turn on a centaur line (`closer` set), else the line's `turn`."""
    if row.get("closer"):
        taken = row.get("taken_over") if isinstance(row.get("taken_over"), dict) else {}
        val = taken.get("turn")
    else:
        val = row.get("turn")
    if isinstance(val, (int, float)) and not isinstance(val, bool):
        return int(val)
    return 0


def dev_playtesting_games(
    people_rows: list[dict],
    *,
    min_turns: int = DEV_MIN_TURNS,
) -> list[tuple[datetime.datetime | None, int]]:
    """Every distinct `dev` game on `people.jsonl` where `dev` played at least
    `min_turns` turns (including centaur games where `dev` handed off to an AI
    at or after `min_turns`). Standing and centaur lines for the same game
    merge via `taken_over.tag`, shared `tag`, or shared start timestamp `at`."""
    items = [
        row for row in people_rows
        if isinstance(row, dict) and str(row.get("person") or "").strip().lower() == DEV_PERSON
    ]
    if not items:
        return []
    parent = list(range(len(items)))

    def find(i: int) -> int:
        while parent[i] != i:
            parent[i] = parent[parent[i]]
            i = parent[i]
        return i

    def union(a: int, b: int) -> None:
        ra, rb = find(a), find(b)
        if ra != rb:
            parent[max(ra, rb)] = min(ra, rb)

    by_tag: dict[str, int] = {}
    by_at: dict[str, int] = {}
    for i, row in enumerate(items):
        tag = str(row.get("tag") or "").strip()
        if tag:
            if tag in by_tag:
                union(i, by_tag[tag])
            else:
                by_tag[tag] = i
        started = str(row.get("at") or "").strip()
        if started:
            if started in by_at:
                union(i, by_at[started])
            else:
                by_at[started] = i
    for i, row in enumerate(items):
        taken = row.get("taken_over") if isinstance(row.get("taken_over"), dict) else {}
        source_tag = str(taken.get("tag") or "").strip()
        if source_tag and source_tag in by_tag:
            union(i, by_tag[source_tag])

    groups: dict[int, list[dict]] = {}
    for i, row in enumerate(items):
        groups.setdefault(find(i), []).append(row)

    games: list[tuple[datetime.datetime | None, int]] = []
    for root in sorted(groups):
        group = groups[root]
        if max(_dev_turns(row) for row in group) < min_turns:
            continue
        whens = [
            at for at in (moment(row.get("ended")) or moment(row.get("at")) for row in group)
            if at is not None
        ]
        games.append((max(whens) if whens else None, 1))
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


def kind(
    games: list[tuple[datetime.datetime | None, int]],
    to: datetime.datetime,
    *,
    keep_empty: bool = False,
) -> dict | None:
    """One kind's part of the record (`week`, `prior`, `total`, `undated`,
    `from`, `daily`) for its games, each `(when it ended, how many)`, as of
    `to`. `None` without a game unless `keep_empty` is true."""
    today = to.date()
    dated = [(at, count) for at, count in games if at is not None and at <= to]
    undated = sum(count for at, count in games if at is None)
    if not dated and not undated:
        if not keep_empty:
            return None
        return {"week": 0, "prior": 0, "total": 0, "undated": 0, "from": None, "daily": []}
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


def record(
    rows: list[dict] | None,
    found: list[tuple[str, dict]] | None,
    to: datetime.datetime,
    hotseat_rows: list[dict] | None = None,
    people_rows: list[dict] | None = None,
) -> dict | None:
    """The pages' record as of `to`, for the ledger's result lines (`rows`),
    the self-play reports (`found`), the automated hotseat testing ledger
    (`hotseat_rows`), and the people's ledger (`people_rows`). Any unreadable
    source is `None`. Returns `None` when no kind has a record."""
    to = to.astimezone(UTC).replace(microsecond=0)
    self_play = kind(self_play_games(found, to), to) if found else None
    firaxis = kind(firaxis_games(rows), to) if rows else None
    has_hotseat_source = hotseat_rows is not None or bool(rows)
    hotseat_testing = (
        kind(hotseat_testing_games(rows, hotseat_rows), to, keep_empty=True)
        if has_hotseat_source else None
    )
    dev_playtesting = (
        kind(dev_playtesting_games(people_rows), to, keep_empty=True)
        if people_rows is not None else None
    )
    if self_play is None and firaxis is None and hotseat_testing is None and dev_playtesting is None:
        return None
    return {
        "to": to.strftime(STAMP),
        "span": SPAN,
        "self_play": self_play,
        "firaxis": firaxis,
        "hotseat_testing": hotseat_testing,
        "dev_playtesting": dev_playtesting,
    }


def general(source: pathlib.Path, to: datetime.datetime | None = None) -> dict | None:
    """The record for a source tree as of `to` (now, when not given). A
    kind whose source cannot be read is `None` in it."""
    to = to or datetime.datetime.now(UTC)
    rows = found = hotseat_rows = people_rows = None
    try:
        rows = home_rankings.results(source)
    except Exception as error:  # noqa: BLE001 - see the module's last paragraph
        print(f"general_page: the ledger's results could not be read ({error!r}); no Firaxis Benchmarking", file=sys.stderr)
    try:
        found = self_play_page.reports(source)
    except Exception as error:  # noqa: BLE001 - see the module's last paragraph
        print(f"general_page: the self-play reports could not be read ({error!r}); no self-play games", file=sys.stderr)
    try:
        hotseat_rows = ledger_jsonl(source, HOTSEAT_TESTING_REF)
    except Exception as error:  # noqa: BLE001 - see the module's last paragraph
        print(f"general_page: the hotseat testing ledger could not be read ({error!r})", file=sys.stderr)
    try:
        people_rows = ledger_jsonl(source, PEOPLE_REF)
    except Exception as error:  # noqa: BLE001 - see the module's last paragraph
        print(f"general_page: the people ledger could not be read ({error!r}); no Dev Playtesting", file=sys.stderr)
    try:
        return record(rows, found, to, hotseat_rows=hotseat_rows, people_rows=people_rows)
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
    labels = (
        ("self_play", "CIVVIS self-play games"),
        ("firaxis", "Firaxis Benchmarking"),
        ("hotseat_testing", "CIVVIS AI x Firaxis Testing"),
        ("dev_playtesting", "Dev Playtesting"),
    )
    for key, name in labels:
        part = data.get(key)
        parts.append(
            f"{part['total']} {name} ({part['week']} in the last {data['span']} days)"
            if part else f"no {name}"
        )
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
