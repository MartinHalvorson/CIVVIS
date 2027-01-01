#!/usr/bin/env python3
"""How many games were played: Home's game-count rows and the General
page's charts of them over time.

    general_page.py <source_tree>              print the record as JSON
    general_page.py <source_tree> <page.html>  write it into the page

Six streams of games (four primary rows and two indented subrows on Home),
in the order both Home and Charts/General show them:

- **self_play** ("CIVVIS self-play games"): CIVVIS against itself in the
  simulator — the games of the self-play tournaments, one report each under
  `docs/gene_screens/` (`self_play_page.reports`, `self_play_page.tournament`),
  the list the Tournaments page shows. A tournament's games are counted at
  the moment it ended: when it began plus the hours it played, where its
  report gives both; when it began, where it gives only that; and otherwise
  the end of the day in its file name, the day it was reported. A report
  with no day at all is in the total and in no day (`undated`).
- **firaxis_self_play** ("Firaxis self-play", beside CIVVIS self-play): what
  self-play could do before CIVVIS. Civilization VI itself with Firaxis's own
  AI in every seat and no CIVVIS agent in the game, such as six Firaxis AIs at
  one table (`civvis_seats == 0`, `firaxis_seats >= 2` on
  `hotseat_testing.jsonl`; `civ6_play.py --firaxis-self-play` plays one and
  records it there). Operator, 2026-12-20: "Firaxis self-play should represent
  the previous potential speed/ability of self-play games within firaxis. say
  like 6 firaxis ais competing in a hotseat game or whatever". Until that day
  the row counted the opposite table, CIVVIS on every seat
  (`civ6_hotseat.py --self-play`), which is one more Hot Seat test and is
  counted with them now.
- **firaxis** ("Firaxis Single Player Benchmarking"): single-seat verification
  games of a CIVVIS AI agent inside Civilization VI against the game's own AI.
  One line of `results.jsonl` on the `ledger` branch is one run
  (`home_rankings.results`); a game reloaded from its autosave is several
  runs and counts once, by its best run, and a game whose every run is
  `unfinished` is not a game. Multi-seat automated hotseat tables (whose
  `civ` joins multiple seats with `+`, or whose key starts with
  `civvis-t13-`) are counted under `hotseat_testing` instead so no game is
  counted twice.
- **hotseat_testing** ("Firaxis Hotseat Testing"): fully automated
  unattended Civilization VI Hot Seat games testing combinations of CIVVIS AI,
  Firaxis AI, and/or rival AI mods with no human playing: every table with a
  CIVVIS seat, a table of nothing but CIVVIS seats included. Read from
  `hotseat_testing.jsonl` on the `ledger` branch (every finished line that is
  not a Firaxis self-play game, `tools/hotseat_testing_ledger.py`) combined
  and deduplicated with multi-seat automated hotseat tables recorded on
  `results.jsonl`.
- **dev_playtesting** ("Dev Playtesting"): human playtesting games by `dev`
  on `people.jsonl` on the `ledger` branch (`tools/people_elo.py`) where
  `dev` played out at least the first 20 turns (`DEV_MIN_TURNS`), including
  centaur games where `dev` passed the reins to an AI after turn 20
  (`taken_over.turn >= 20`). Standing and centaur lines belonging to the
  same game (linked by `taken_over.tag` or shared start timestamp `at`)
  merge and count once. `data/dev_playtests.json` adds published playtests
  outside the ledger. For Playtests 4, 6 and 7 only the upload is available,
  so use its publication date until a game record is available.
- **centaur_games** ("Centaur Games", subrow under Dev Playtesting): subset of
  `dev_playtesting` games where `dev` played at least `DEV_MIN_TURNS` turns
  and handed the game off to a CIVVIS AI (`closer` set) to finish.

Both pages carry the same empty slot,
`<script type="application/json" id="general-data">null</script>`, and
`beta/publish.sh` fills it with what this prints. The record:

- **to**: the moment the record was read, `YYYY-MM-DDTHH:MM:SSZ`. Every
  window is counted back from it and not from the newest game, so a week in
  which nothing was played reads as none.
- **span**: the days in "the week", `SPAN`.
- **self_play**, **firaxis_self_play**, **firaxis**, **hotseat_testing**,
  **dev_playtesting**, and **centaur_games**, each `None` when its source
  cannot be read, else:
  - **week**: the games that ended in the `SPAN` days of 24 hours back from
    `to`.
  - **prior**: the games of the `SPAN` days before those.
  - **total**: every game, and **undated** those of them with no day.
  - **tournaments** on `self_play` counts reports contributing games to the total.
  - **from**: the UTC day of the first game (or `None` when no dated games
    exist), and **daily**: the games that ended on each UTC day from `from`
    to the day of `to`, a day with none included.
  - **videos**: count of videos posted to the CIVVIS YouTube channel
    (`https://www.youtube.com/@civvis`) demonstrating that kind of game.
  - **time**, on `self_play`, `firaxis_self_play`, `firaxis` and
    `hotseat_testing` alone, and only where it was measured: how long a game takes by the wall clock:
    **p**, the p10, p50 and p90 in seconds, **games**, the games they are
    read off, and **from** and **to**, the days those were played. The first
    two are CIVVIS Performance's own (`times`): self-play's newest benchmark
    hour, and the last week games were played against the Firaxis AI. A Hot
    Seat test's is `hotseat_time` and a Firaxis self-play game's
    `firaxis_self_play_time`, which also has **nine**, the p5 and p95: Home
    shows that row's middle game with the middle nine in ten under it.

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
import functools
import json
import pathlib
import re
import subprocess
import sys

import control_times
import fill_cache
import home_rankings
import page_slot
import performance_page
import self_play_page

SLOT = page_slot.named("general-data")

#: The days in "the week": seven days of 24 hours back from the moment the
#: record is read.
SPAN = 7

#: When a table's run began, as its tag ends: `...-20261220T082128Z`.
TAG_STAMP = re.compile(r"(\d{8}T\d{6})Z?$")
#: How far that may be from the game's own start in a game played in one go.
ONE_RUN = datetime.timedelta(minutes=5)
#: The fewest Hot Seat tests, or Firaxis self-play games, a time is read off.
TIMED_TABLES = 5

#: Ledger branch refs for automated hotseat testing and people's games.
HOTSEAT_TESTING_REF = "refs/remotes/origin/ledger:hotseat_testing.jsonl"
PEOPLE_REF = "refs/remotes/origin/ledger:people.jsonl"

#: Dev Playtesting counts `dev` games where `dev` played at least this many
#: turns before stopping or handing off to an AI (centaur games).
DEV_MIN_TURNS = 20
DEV_PERSON = "dev"

#: Count of videos posted to the CIVVIS YouTube channel
#: (`https://www.youtube.com/@civvis`, audited 2027-01-01, public videos only)
#: for each game stream so visitors can watch how each mode runs.
YOUTUBE_VIDEOS: dict[str, int] = {
    "self_play": 23,          # Simulator Performance Demos (PLPI7k77hCAR4)
    "firaxis_self_play": 0,   # Civilization VI with Firaxis's own AI in every seat
    "firaxis": 36 + 25 + 3,   # Lv 8 Deity Wins, Lv 1–7 Archive, tournaments 1, 3 and 4
    "hotseat_testing": 12 + 10 + 3 + 11 + 3,  # Series 1–2, 3, 4, 5 and 6
    "dev_playtesting": 13,    # PLBPAZbg8PjI4 excluding the setup guide, including all three parts of 2
    "centaur_games": 3,       # Playtest 2 Part 3, Playtests 11 and 12
}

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
    at = fill_cache.place("ledger_jsonl", source.resolve(), ref, lambda: fill_cache.revision(source, ref.split(":", 1)[0]))
    try:
        # A file the revision does not hold is not asked for again.
        return fill_cache.kept(at, lambda: _read_jsonl(source, ref), usable=lambda rows: rows is None or isinstance(rows, list))
    except OSError:
        return None


def _read_jsonl(source: pathlib.Path, ref: str) -> list[dict] | None:
    shown = subprocess.run(["git", "-C", str(source), "show", ref], capture_output=True, check=False)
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


def _seats(value: object) -> int | None:
    """A row's count of seats, or `None` when it is not a count (a flag is
    not one, though Python reads `False` as 0)."""
    return value if isinstance(value, int) and not isinstance(value, bool) else None


def _is_firaxis_self_play_row(row: dict) -> bool:
    """Whether a `hotseat_testing.jsonl` row is a Firaxis self-play game:
    Civilization VI itself with Firaxis's own AI in every seat (no CIVVIS seat,
    at least two of Firaxis's and no rival AI mod playing them, as
    `civ6_play.py --firaxis-self-play` records one). A table of nothing but
    CIVVIS seats (`civ6_hotseat.py --self-play`) is not one, and neither is a
    table an AI mod plays: each is a Hot Seat test."""
    firaxis_seats = _seats(row.get("firaxis_seats"))
    return (
        _seats(row.get("civvis_seats")) == 0
        and firaxis_seats is not None
        and firaxis_seats >= 2
        and not row.get("rival_mods")
    )


def _valid_hotseat_rows(hotseat_rows: list[dict] | None, *, self_play_only: bool) -> list[tuple[str, str, datetime.datetime | None]]:
    """Filtered, deduplicated `(tag, started, ended)` entries from `hotseat_testing.jsonl`."""
    seen_tags: set[str] = set()
    seen_starts: set[str] = set()
    out: list[tuple[str, str, datetime.datetime | None]] = []
    for row in hotseat_rows or ():
        if not isinstance(row, dict):
            continue
        if row.get("person") or row.get("person_seat") is not None or row.get("setup_fault"):
            continue
        result_kind = row.get("result_kind")
        if result_kind is not None and result_kind not in ("victory", "defeat", "time"):
            continue
        if _is_firaxis_self_play_row(row) != self_play_only:
            continue
        tag = str(row.get("tag") or "").strip()
        started = str(row.get("at") or "").strip()
        if (tag and tag in seen_tags) or (started and started in seen_starts):
            continue
        if tag:
            seen_tags.add(tag)
        if started:
            seen_starts.add(started)
        out.append((tag, started, moment(row.get("ended")) or moment(row.get("at"))))
    return out


def hotseat_time(hotseat_rows: list[dict] | None) -> dict | None:
    """How long a Hot Seat test takes from its start to its ending, or `None`
    with fewer than `TIMED_TABLES` to read it off. Home had "15–45 min" by
    hand until 2026-12-22, when the twelve played in one go had taken 2 to
    4.8 hours.

    A game picked up again after a stop keeps the start it had and takes the
    tag of the run that finished it (`tools/hotseat_testing_ledger.py`), so
    the hours it stood still are in its span: the longest is 35 hours. Such a
    game is left out, and so is one whose tag does not say when it began."""
    timed = []
    for tag, started, ended in _valid_hotseat_rows(hotseat_rows, self_play_only=False):
        stamp, began = TAG_STAMP.search(tag), moment(started)
        if not stamp or not began or not ended:
            continue
        try:
            run = datetime.datetime.strptime(stamp[1], "%Y%m%dT%H%M%S").replace(tzinfo=UTC)
        except ValueError:
            continue
        if abs(run - began) <= ONE_RUN and ended > began:
            timed.append(((ended - began).total_seconds(), ended))
    return _spread(timed)


def firaxis_self_play_time(hotseat_rows: list[dict] | None) -> dict | None:
    """How long a Firaxis self-play game takes, from launching Civilization VI
    to the game's ending, or `None` with fewer than `TIMED_TABLES` to read it
    off. The harness's own run clock timed each (`seconds`, the clock the games
    against the Firaxis AI are timed by). Home had "5.5–10 min" by hand until
    2026-12-26, the only two games timed by then.

    `nine` is the middle nine in ten (p5 and p95), the range Home shows under
    the middle game (operator 2026-12-26: "let's change our time estimate to 7
    minutes then on the website (range can be 5-10)"): of the twelve games
    timed that day, the fastest and the slowest."""
    clocked = {str(row.get("tag") or "").strip(): row.get("seconds") for row in hotseat_rows or () if isinstance(row, dict)}
    timed = []
    for tag, _, ended in _valid_hotseat_rows(hotseat_rows, self_play_only=True):
        secs = clocked.get(tag)
        if ended and isinstance(secs, (int, float)) and not isinstance(secs, bool) and secs > 0:
            timed.append((secs, ended))
    took = _spread(timed)
    if took:
        ordered = sorted(secs for secs, _ in timed)
        took["nine"] = [performance_page.percentile(ordered, p) for p in (5, 95)]
    return took


def _spread(timed: list[tuple[float, datetime.datetime]]) -> dict | None:
    """The `time` record of games given as `(seconds, ended)`, or `None` with
    fewer than `TIMED_TABLES` of them."""
    if len(timed) < TIMED_TABLES:
        return None
    took, days = sorted(secs for secs, _ in timed), sorted(ended.date().isoformat() for _, ended in timed)
    return {"p": [performance_page.percentile(took, p) for p in (10, 50, 90)], "games": len(timed),
            "from": days[0], "to": days[-1]}


def firaxis_self_play_games(
    hotseat_rows: list[dict] | None = None,
) -> list[tuple[datetime.datetime | None, int]]:
    """Every finished game of Civilization VI itself with Firaxis's own AI in
    every seat (`Firaxis self-play`, played by
    `civ6_play.py --firaxis-self-play`)."""
    return [(ended_at, 1) for _, _, ended_at in _valid_hotseat_rows(hotseat_rows, self_play_only=True)]


def _base_hotseat_tag(tag: str) -> str:
    """Strip `-contN` continuation suffixes so resumed runs deduplicate."""
    return re.sub(r"-cont\d+$", "", tag)


def hotseat_testing_games(
    rows: list[dict] | None,
    hotseat_rows: list[dict] | None = None,
) -> list[tuple[datetime.datetime | None, int]]:
    """Every finished automated hotseat testing game (`Firaxis Hotseat
    Testing`), combining the `hotseat_testing.jsonl` rows that are not Firaxis
    self-play games with multi-seat automated hotseat tables on
    `results.jsonl`, deduplicated by tag (ignoring `-contN` suffixes) and start
    time."""
    valid = _valid_hotseat_rows(hotseat_rows, self_play_only=False)
    seen_tags = {_base_hotseat_tag(tag) for tag, _, _ in valid if tag}
    games: list[tuple[datetime.datetime | None, int]] = [(ended_at, 1) for _, _, ended_at in valid]
    for key, ending in _finished_result_games(rows or []):
        if not is_hotseat_testing_result(key, ending):
            continue
        base = _base_hotseat_tag(key)
        if base in seen_tags:
            continue
        seen_tags.add(base)
        games.append((moment(ending.get("utc")), 1))
    return games


def playtests(source: pathlib.Path) -> list[dict]:
    """Supplement the site counts only. A filmed game uses the same tag or
    start as its ledger entry, so a later import still counts just once."""
    path = source / "data" / "dev_playtests.json"
    if not path.is_file():
        return []
    return [dict(row, person=DEV_PERSON) for row in json.loads(path.read_text(encoding="utf-8"))]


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


def _dev_game_groups(people_rows: list[dict]) -> list[list[dict]]:
    """Group `people.jsonl` lines belonging to the same `dev` game via
    `taken_over.tag`, shared `tag`, or shared start timestamp `at`."""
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
    return [groups[root] for root in sorted(groups)]


def dev_playtesting_games(
    people_rows: list[dict],
    *,
    min_turns: int = DEV_MIN_TURNS,
) -> list[tuple[datetime.datetime | None, int]]:
    """Every distinct `dev` game on `people.jsonl` where `dev` played at least
    `min_turns` turns (including centaur games where `dev` handed off to an AI
    at or after `min_turns`). Standing and centaur lines for the same game
    merge via `taken_over.tag`, shared `tag`, or shared start timestamp `at`.
    The standard site count includes the three early filmed playtests with
    no surviving turn logs."""
    games: list[tuple[datetime.datetime | None, int]] = []
    for group in _dev_game_groups(people_rows):
        # A published playtest without turn logs uses the upload date.
        # A later ledger entry takes precedence for both turns and date.
        if min_turns == DEV_MIN_TURNS and all(
            row.get("published") and row.get("video") and "turn" not in row for row in group
        ):
            games.append((moment(group[0]["published"]), 1))
            continue
        if max(_dev_turns(row) for row in group) < min_turns:
            continue
        whens = [
            at for at in (moment(row.get("ended")) or moment(row.get("at")) for row in group)
            if at is not None
        ]
        games.append((max(whens) if whens else None, 1))
    return games


def centaur_games(
    people_rows: list[dict],
    *,
    min_turns: int = DEV_MIN_TURNS,
) -> list[tuple[datetime.datetime | None, int]]:
    """Every distinct `dev` centaur game on `people.jsonl`: a game where `dev`
    played at least `min_turns` turns and handed it off to a CIVVIS AI
    (`closer` set) to close out."""
    games: list[tuple[datetime.datetime | None, int]] = []
    for group in _dev_game_groups(people_rows):
        if not any(str(row.get("closer") or "").strip() for row in group):
            continue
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
    tournaments = self_play_games(found or [], to)
    self_play = kind(tournaments, to)
    if self_play is not None:
        self_play["tournaments"] = sum(at is None or at <= to for at, _ in tournaments)
    firaxis = kind(firaxis_games(rows), to) if rows else None
    has_hotseat_source = hotseat_rows is not None or bool(rows)
    firaxis_self_play = (
        kind(firaxis_self_play_games(hotseat_rows), to, keep_empty=True)
        if has_hotseat_source else None
    )
    hotseat_testing = (
        kind(hotseat_testing_games(rows, hotseat_rows), to, keep_empty=True)
        if has_hotseat_source else None
    )
    dev_playtesting = (
        kind(dev_playtesting_games(people_rows), to, keep_empty=True)
        if people_rows is not None else None
    )
    centaur = (
        kind(centaur_games(people_rows), to, keep_empty=True)
        if people_rows is not None else None
    )
    parts = {
        "self_play": self_play,
        "firaxis_self_play": firaxis_self_play,
        "firaxis": firaxis,
        "hotseat_testing": hotseat_testing,
        "dev_playtesting": dev_playtesting,
        "centaur_games": centaur,
    }
    if all(part is None for part in parts.values()):
        return None
    for key, part in parts.items():
        if part is not None:
            part["videos"] = YOUTUBE_VIDEOS[key]
    return {"to": to.strftime(STAMP), "span": SPAN, **parts}


def times(source: pathlib.Path) -> dict[str, dict]:
    """How long a game of each kind takes, where the clone holds a measure of
    it: CIVVIS Performance's own readings, so the two pages cannot differ.
    Home had them by hand until 2026-12-22, "<1s–1 min" and "4–20 min", when
    the benchmark read 3.8 to 6.4 s and 10 to 31 min."""
    out = {}
    hour = performance_page.newest_hour(source)
    if hour:
        out["self_play"] = {"p": hour["p"], "games": hour["games"], "from": hour["taken"], "to": hour["taken"]}
    week = (control_times.control(source) or {}).get("week")
    if week:
        out["firaxis"] = {key: week[key] for key in ("p", "games", "from", "to")}
    return out


def general(source: pathlib.Path, to: datetime.datetime | None = None) -> dict | None:
    """The record for a source tree as of `to` (now, when not given). A
    kind whose source cannot be read is `None` in it."""
    to = to or datetime.datetime.now(UTC)
    rows = found = hotseat_rows = people_rows = None
    try:
        rows = home_rankings.results(source)
    except Exception as error:  # noqa: BLE001 - see the module's last paragraph
        print(f"general_page: the ledger's results could not be read ({error!r}); no Firaxis Single Player Benchmarking", file=sys.stderr)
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
    if people_rows is not None:
        try:
            people_rows = people_rows + playtests(source)
        except (OSError, TypeError, ValueError) as error:
            print(f"general_page: using the people ledger alone ({error!r})", file=sys.stderr)
    try:
        data = record(rows, found, to, hotseat_rows=hotseat_rows, people_rows=people_rows)
    except Exception as error:  # noqa: BLE001 - see the module's last paragraph
        print(f"general_page: the games could not be counted ({error!r}); no record", file=sys.stderr)
        return None
    try:
        measured = {**times(source), "hotseat_testing": hotseat_time(hotseat_rows),
                    "firaxis_self_play": firaxis_self_play_time(hotseat_rows)} if data else {}
        for key, took in measured.items():
            if data[key] and took:
                data[key]["time"] = took
    except Exception as error:  # noqa: BLE001 - see the module's last paragraph
        print(f"general_page: the games' times could not be read ({error!r}); Home keeps the ones it is written with", file=sys.stderr)
    return data


#: The page with its slot filled, or `None` when it has no slot.
fill = functools.partial(page_slot.fill, SLOT)


def said(data: dict) -> str:
    """The record in a line, for the publish log."""
    parts = []
    labels = (
        ("self_play", "CIVVIS self-play games"),
        ("firaxis_self_play", "Firaxis self-play"),
        ("firaxis", "Firaxis Single Player Benchmarking"),
        ("hotseat_testing", "Firaxis Hotseat Testing"),
        ("dev_playtesting", "Dev Playtesting"),
        ("centaur_games", "Centaur Games"),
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
    data = fill_cache.kept(fill_cache.place("general_page"), lambda: general(source))
    page.write_text(fill(text, data), encoding="utf-8")
    if data is None:
        print(f"general_page: no games to write into {page}", file=sys.stderr)
    else:
        print(f"general_page: wrote {said(data)} as of {data['to']} into {page}", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
