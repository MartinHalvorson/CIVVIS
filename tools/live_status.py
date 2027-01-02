#!/usr/bin/env python3
"""Where CIVVIS stands against Civilization VI now, read from the live ledger.

    python3 tools/live_status.py                       the state, as text
    python3 tools/live_status.py --since 2026-11-22    games launched on or after a UTC day (`all`: every game)
    python3 tools/live_status.py --tag civvis-t8-      one tournament's games (repeatable)
    python3 tools/live_status.py --json                the same, for a page (`beta/publish.sh` writes status.json)
    python3 tools/live_status.py --markdown            the same, for a PR body or an issue
    python3 tools/live_status.py --ledger results.jsonl   a copy of the ledger instead of fetching one
    python3 tools/live_status.py --ledger results.jsonl --runs runs   with clock margin and reach from runs/<tag>/summary.json

⭐ THE DIRECTION DOCS CARRY NO NUMBER THIS PRINTS (`docs/ROADMAP.md`,
objective 8). `docs/ROADMAP.md` said for three months that the front line was
making Settler repeatable, while the live seat was winning one Deity game in
five; `README.md` said "Deity is fairly beat". Both were true once. A number
written into prose is true the day it is written, so the prose says what to
run, and this prints what is true today.

Where the numbers come from. The live seat appends every run it plays to the
`ledger` branch (`tools/civ6_ladder.py publish-run`), one line per run in
`results.jsonl`. By default the filtered ledger remote brings the branch
without its game logs. Read the results at that tracking ref, then try the
raw results file on GitHub if the refresh failed. A cached tracking ref is
the last resort. Use `--ref` to read a specific ref or `--ledger` for a file.

How a game is counted, exactly as the site's Tournaments page counts it
(`beta/home_rankings.tournament_series`, which `beta/tournaments_page.py`
draws; `tools/test_live_status.py` holds the two to one answer):

- A game is its root tag: a `<tag>-contN` continuation from an autosave is
  the same game.
- A game counts once, by its best run, in the order `OUTCOMES` lists: a win,
  then our elimination (`defeat`), a rival's victory, a game the harness
  conceded (`abandoned`), and `unfinished`.
- A game whose every run is `unfinished` (a launch that never reached a
  result) is not a game. It still occupied the host, so it counts towards
  the host's busy time below.
- A win is `outcome == "win"`; every other counted game is a loss.

By default only the benchmark setup counts towards the win rates: one CIVVIS
agent and five AI rivals (`players == 6`, a single civ in `civ`), on
`Continents.lua`. `--any-setup` counts every game. The window is the last
seven UTC days of the ledger, by the day a game was launched (the stamp in its
tag); `--since` moves it. The day tables use the day a game ENDED (`utc`),
as the Tournaments page's benchmark does.

Equal odds ("par") is one in the number of players, the share of wins a seat
would take if every seat were as strong. The interval is Wilson's at 95%, as
the Tournaments page draws it.

The level's record is also split by the lane the seat was assigned (the row's
`target`, `civ6_play.py --victory`) and, inside a lane, by the civilization
that played it. A lane is not the victory that ended the game: a science seat
that wins at the World Congress is a science-lane win, so each lane says which
victories its wins were. The level's one number is an average over lanes and
civilizations that stand far apart, and which of them the host deals is the
operator's choice (`tools/leader_ledger.py` holds the leader table's evidence
from a seat's own run directories). Each lane is split by the Diplomatic
setting too (`--no-victory-settings` leaves that out). It is read without
being asked for because the level's one number hides it: in the seven days to
2026-12-25 it was 17/62 at Lv 8, and that was 17/28 with the Diplomatic
victory open and 0/34 with it off. The same read separates stock Firaxis
rivals from games with rival mods. Only the counted seat's explicit empty
`rival_mods` list confirms stock. A missing readback stays unknown, even
when the game was launched as a stock game. Within the stock field the
report also separates games by all six standard victory switches. A game
with just Diplomatic off and one with Religious off as well have different
routes to a win, even for two seats both assigned Science.

Two graded readings per lane come from the run summaries, not the rows:
the clock margin (`tools/clock_margin.py`, the `clock_margin` every summary
since 2026-11-27 carries, read through `clock_margin.lane_margin`): how many
turns the seat's own lane was ahead of the rival's clock or behind it when the
game ended, and its turns short, which grade every game, losses included, so
a change shows its sign in tens of games where a win rate needs hundreds; and
the seat's reach (`civ6_ladder.reach_marks`, on summaries from hosts built at
or after ba9c3dd0): rivals met at turn 100, the share of the rivals' public
city count it had seen at turn 125, and the founded-religion games whose own
cities had all left that religion by turn 100. A game's reading is its last
segment's summary (the run that reached the end; a `-contN` resume is the
same game). `--runs DIR` is read whole; off the ledger tree only the level's
newest `--summaries` games are read (one `git cat-file --batch`), and the
output says how many were.

Which genes the live seat plays (the last section). `src/ai/advanced/genes.rs`
is the registry; `docs/gene_ledger.json`'s `deployment_genome` is what the
ledger turns on (compiled into `civvis_orders`, `gene_ledger.rs`); host-only
and repair rows are on unless the ledger holds them off; and
`deploy/live-force-on.txt` is the list the game supervisor
(`tools/ops/civvis-game-supervisor.sh`) reads at each batch boundary and
passes to every game as `--with` (`CIVVIS_WITH` → `civ6_civvis_climb.py
--with` → `civ6_play.py --civvis-with` → `civvis_orders --with`), unless the
host has a local override (`~/.civvis-live-force-on`) or a `CIVVIS_WITH`
environment. A seat whose assigned lane has a file in `deploy/lane-force-on/`
plays that file's tags on top (`tools/lane_force.py`), recorded apart as the
summary's `lane_forced`. So what a game REALLY played is read back from the game: each
finished run's `summary.json` on the ledger branch records the `forced` list
it was launched with and the decider's own `genome_treatments`. This prints
the newest one beside the file, and says when they differ.
"""

from __future__ import annotations

import argparse
import datetime as dt
import gzip
import json
import math
import os
import re
import subprocess
import sys
import urllib.request
import zlib
from pathlib import Path
from typing import Callable, NamedTuple

HERE = Path(__file__).resolve().parent
REPO = HERE.parent
sys.path.insert(0, str(HERE))
import _common  # noqa: E402
import live_screen  # noqa: E402

#: The ledger branch's record, straight from GitHub. The repository is asked
#: for, not written (`_common.repository_slug`): its owner is an account, and
#: an account's name is a person's.
RAW_URL = f"https://raw.githubusercontent.com/{_common.repository_slug()}/ledger/results.jsonl"
LEDGER_BRANCH = "ledger"
RESULTS = "results.jsonl"
TRACKING_REF = "refs/remotes/origin/ledger"

#: A run's ending, best first (`beta/home_rankings.OUTCOMES`): a game reloaded
#: from its autosave is several runs, and it ended the best way any of them did.
OUTCOMES = ["win", "defeat", "rival_victory", "abandoned", "unfinished"]

#: Civilization VI's ladder, lowest first; a rung's place is its level number.
RUNGS = ["settler", "chieftain", "warlord", "prince", "king", "emperor", "immortal", "deity"]

#: Civilization VI's victory types under the names its own screens use.
VICTORIES = {
    "VICTORY_TECHNOLOGY": "Science",
    "VICTORY_CULTURE": "Culture",
    "VICTORY_CONQUEST": "Domination",
    "VICTORY_RELIGIOUS": "Religious",
    "VICTORY_DIPLOMATIC": "Diplomatic",
    "VICTORY_SCORE": "Score",
}

#: The benchmark setup the win rates count by default.
SETUP = {"players": 6, "map": "Continents.lua"}
DEFAULT_DAYS = 7
DEFAULT_LEVEL = "deity"
Z95 = 1.96
STAMP = re.compile(r"(\d{4})(\d{2})(\d{2})T(\d{2})(\d{2})(\d{2})Z")
FAMILY = re.compile(r"\d{8}T\d{6}Z.*$")

GENES_RS = REPO / "src" / "ai" / "advanced" / "genes.rs"
GENE_LEDGER = REPO / "docs" / "gene_ledger.json"
FORCE_FILE = REPO / "deploy" / "live-force-on.txt"
MOD_ARMS_FILE = REPO / "deploy" / "live-mod-arms.txt"
#: The lane gene lists (`tools/lane_force.py`): a seat whose assigned lane has
#: a file here plays its genes on top of the force-on list.
LANE_FORCE_DIR = REPO / "deploy" / "lane-force-on"

#: How many of the level's newest games have their run summaries read off the
#: ledger tree by default (`--summaries`); a `--runs` directory is read whole.
SUMMARY_LIMIT = 100

#: How many of the level's newest games have their run summaries fetched from
#: GitHub's raw address of the ledger branch when no ledger tree is at hand
#: (`--ledger FILE`, or the ledger read off the raw address): about 43 KB each,
#: RAW_WORKERS at a time, RAW_DEADLINE seconds in all (`--raw-summaries`).
RAW_SUMMARY_LIMIT = 24
RAW_WORKERS = 8
RAW_TIMEOUT = 30.0
RAW_DEADLINE = 45.0

#: Seconds one request for the summaries a filtered clone lacks may take, and
#: the newest games of the window whose opponent is read (`opponents`).
TOP_UP_TIMEOUT = 60.0
OPPONENT_LIMIT = 400
#: This many of the newest games against one AI, and the report says so.
ONE_OPPONENT_RUN = 20

#: The clock margin's sign, in `tools/clock_margin.py`'s own words.
MARGIN_SIGN = ("margin = the rival's clock - our turns short: positive, we were ahead; "
               "at a rival's win it is minus our turns short")

#: The reach marks the status reads (`civ6_ladder.REACH_MARK_TURNS`).
REACH_MET_AT, REACH_SEEN_AT, REACH_FAITH_AT = "100", "125", "100"


# ─── Reading the ledger ──────────────────────────────────────────────────────


def parse_rows(text: str) -> list[dict]:
    """Every JSON object line of a `results.jsonl`; anything else is skipped."""
    rows = []
    for line in text.splitlines():
        line = line.strip()
        if not line:
            continue
        try:
            row = json.loads(line)
        except ValueError:
            continue
        if isinstance(row, dict):
            rows.append(row)
    return rows


def _git(repo: Path, *args: str, timeout: float = 120.0) -> subprocess.CompletedProcess:
    return subprocess.run(["git", "-C", str(repo), *args], capture_output=True,
                          timeout=timeout, check=False,
                          env={**os.environ, "GIT_NO_LAZY_FETCH": "1", "GIT_TERMINAL_PROMPT": "0"})


def show(repo: Path, ref: str, path: str) -> bytes | None:
    try:
        shown = _git(repo, "show", f"{ref}:{path}")
    except (OSError, subprocess.SubprocessError):
        return None
    return shown.stdout if shown.returncode == 0 else None


def resolve(repo: Path, ref: str) -> str | None:
    try:
        found = _git(repo, "rev-parse", "--verify", "--quiet", f"{ref}^{{commit}}")
    except (OSError, subprocess.SubprocessError):
        return None
    return found.stdout.decode().strip() or None if found.returncode == 0 else None


def load(args) -> tuple[list[dict], dict]:
    """The ledger's rows and where they came from: `{"source", "ref"}`, where
    `ref` is a commit holding the ledger tree (for the run summaries), or None."""
    repo = Path(args.repo)
    if args.ledger:
        text = sys.stdin.read() if args.ledger == "-" else Path(args.ledger).read_text(encoding="utf-8")
        return parse_rows(text), {"source": f"file {args.ledger}", "ref": None}
    if args.ref:
        commit = resolve(repo, args.ref)
        blob = show(repo, args.ref, RESULTS) if commit else None
        if blob is None:
            raise SystemExit(f"live_status: {args.ref} has no {RESULTS} in {repo}")
        return parse_rows(blob.decode("utf-8", "replace")), {"source": f"{args.ref} {commit[:8]}", "ref": commit}
    notes = []
    try:
        import civvis_collab
        fetched = civvis_collab.fetch_ledger_without_logs(repo, timeout=args.fetch_timeout)
        commit = resolve(repo, TRACKING_REF) if fetched else None
    except (ImportError, OSError, RuntimeError, subprocess.SubprocessError) as error:
        notes.append(f"filtered ledger fetch failed: {error}")
    else:
        if commit:
            blob = show(repo, commit, RESULTS)
            if blob is not None:
                return parse_rows(blob.decode("utf-8", "replace")), {
                    "source": f"origin/{LEDGER_BRANCH} {commit[:8]} (fetched)", "ref": commit}
        notes.append(f"filtered ledger refresh did not deliver {RESULTS}")
    try:
        with urllib.request.urlopen(RAW_URL, timeout=args.fetch_timeout) as answer:
            text = answer.read().decode("utf-8", "replace")
        for note in notes:
            print(f"live_status: {note}; read {RAW_URL}", file=sys.stderr)
        return parse_rows(text), {"source": RAW_URL, "ref": None}
    except OSError as error:
        notes.append(f"{RAW_URL} failed: {error}")
    commit = resolve(repo, TRACKING_REF)
    blob = show(repo, commit, RESULTS) if commit else None
    if blob is not None:
        for note in notes:
            print(f"live_status: {note}", file=sys.stderr)
        print(f"live_status: reading {TRACKING_REF} as this clone last fetched it; it may be stale",
              file=sys.stderr)
        return parse_rows(blob.decode("utf-8", "replace")), {
            "source": f"{TRACKING_REF} {commit[:8]} (NOT refreshed)", "ref": commit}
    raise SystemExit("live_status: no ledger could be read:\n  " + "\n  ".join(notes))


# ─── Counting games ──────────────────────────────────────────────────────────


def game_key(row: dict) -> str | None:
    """The game a run belongs to: its root tag, without a `-contN` resume."""
    key = row.get("game") or row.get("tag")
    return re.sub(r"-cont\d+$", "", key) if isinstance(key, str) and key else None


def level(difficulty) -> int | None:
    """A difficulty's level number: `DIFFICULTY_DEITY` is 8."""
    rung = str(difficulty or "").removeprefix("DIFFICULTY_").lower()
    return RUNGS.index(rung) + 1 if rung in RUNGS else None


def level_name(lv: int) -> str:
    return f"Lv {lv} {RUNGS[lv - 1].title()}"


def parse_utc(text) -> dt.datetime | None:
    try:
        return dt.datetime.strptime(str(text or ""), "%Y-%m-%dT%H:%M:%SZ").replace(tzinfo=dt.timezone.utc)
    except ValueError:
        return None


def launched_day(key: str, runs: list[dict]) -> str:
    """The UTC day a game was launched: the stamp in its tag, else the day of
    its earliest recorded run (`beta/home_rankings.began`)."""
    found = STAMP.search(key)
    if found:
        return f"{found[1]}-{found[2]}-{found[3]}"
    return min((str(row["utc"])[:10] for row in runs if row.get("utc")), default="")


def family(key: str) -> str:
    """A tag's family, its stamp and anything after cut off: `civvis-t8-`."""
    return FAMILY.sub("", key) or key


def games(rows: list[dict]) -> list[dict]:
    """Every counted game, oldest key first: `{"key", "row", "runs",
    "launched", "family"}`, where `row` is its best run."""
    grouped: dict[str, list[dict]] = {}
    for row in rows:
        key = game_key(row)
        if key and row.get("outcome") in OUTCOMES:
            grouped.setdefault(key, []).append(row)
    out = []
    for key in sorted(grouped):
        runs = grouped[key]
        best = min(runs, key=lambda row: OUTCOMES.index(row["outcome"]))
        if best["outcome"] == "unfinished":
            continue
        out.append({"key": key, "row": best, "runs": runs,
                    "launched": launched_day(key, runs), "family": family(key)})
    return out


def benchmark_setup(row: dict) -> bool:
    civ = str(row.get("civ") or "")
    return (all(row.get(field) == value for field, value in SETUP.items())
            and bool(civ) and "+" not in civ)


def wilson(wins: int, n: int, z: float = Z95) -> tuple[float, float] | None:
    """Wilson's 95% interval of a win rate, as fractions."""
    if not n:
        return None
    p = wins / n
    d = 1 + z * z / n
    centre = (p + z * z / (2 * n)) / d
    half = z * math.sqrt(p * (1 - p) / n + z * z / (4 * n * n)) / d
    return max(0.0, centre - half), min(1.0, centre + half)


def percentiles(values: list[float], points=(10, 25, 50, 75, 90)) -> dict | None:
    """Linear-interpolated percentiles (numpy's default), with `n`."""
    values = sorted(v for v in values if isinstance(v, (int, float)))
    if not values:
        return None
    out: dict = {"n": len(values)}
    for p in points:
        at = (len(values) - 1) * p / 100
        low = math.floor(at)
        high = min(low + 1, len(values) - 1)
        value = values[low] + (values[high] - values[low]) * (at - low)
        out[f"p{p}"] = round(value, 3)
    return out


def record(counted: list[dict]) -> dict:
    """Wins, games, rate, interval, par and the verdict against par."""
    n = len(counted)
    wins = sum(1 for game in counted if game["row"].get("outcome") == "win")
    pars = [1 / game["row"]["players"] for game in counted
            if isinstance(game["row"].get("players"), int) and game["row"]["players"] > 0]
    par = sum(pars) / len(pars) if pars else None
    interval = wilson(wins, n)
    verdict = None
    if interval and par is not None:
        verdict = "above par" if interval[0] > par else "below par" if interval[1] < par else "par within interval"
    return {
        "wins": wins, "games": n,
        "rate": round(wins / n, 4) if n else None,
        "interval": [round(interval[0], 4), round(interval[1], 4)] if interval else None,
        "par": round(par, 4) if par is not None else None,
        "verdict": verdict,
    }


def victory_name(row: dict) -> str:
    return VICTORIES.get(row.get("victory"), str(row.get("victory") or "unknown"))


def loss_cause(row: dict) -> str:
    outcome = row.get("outcome")
    if outcome == "rival_victory":
        return f"rival {victory_name(row)}"
    if outcome == "defeat":
        return "eliminated"
    return "conceded"


def tally(labels: list[str]) -> list[list]:
    counts: dict[str, int] = {}
    for label in labels:
        counts[label] = counts.get(label, 0) + 1
    return [[label, count] for label, count in sorted(counts.items(), key=lambda item: (-item[1], item[0]))]


class SeatSettings(NamedTuple):
    diplomatic: dict[str, bool]
    opponents: dict[str, str]
    disabled: dict[str, tuple[str, ...]]


def race_record(group: list[dict]) -> dict:
    losses = [loss_cause(g["row"]) for g in group if g["row"]["outcome"] != "win"]
    return {**record(group), "rival_science": losses.count("rival Science"),
            "eliminated": losses.count("eliminated")}


def opponent_records(at: list[dict], seats: SeatSettings) -> list[dict]:
    """Keep the official aggregate intact and show every game in one cell."""
    groups = {}
    for game in at:
        key = game["key"]
        opponent = seats.opponents.get(key, "unknown")
        value = seats.diplomatic.get(key)
        switch = "off" if value is False else "on" if value is True else "unknown"
        groups.setdefault((opponent, switch), []).append(game)
    return [{"opponents": opponent, "diplomatic": switch, **race_record(group)}
            for (opponent, switch), group in sorted(groups.items())]


def opponent_name(summary: dict | None) -> str | None:
    """The AI a game was played against, from the seat's own readback: "stock",
    the rival mod by its registry name, or None when it was not read. The game
    reports mod ids; one the registry does not know keeps its id."""
    seat = (summary or {}).get("seat")
    kind = opponent_kind(seat) if isinstance(seat, dict) else None
    if kind != "modded":
        return kind
    from civ6_control import rival_mods  # noqa: PLC0415 - stdlib-only sibling, read only when a mod was played
    names: dict[str, str] = {}
    for mod in rival_mods.REGISTRY.values():
        # Two releases of one mod share its id: the one pinned first names it.
        names.setdefault(mod.mod_id.lower(), mod.name)
    names[rival_mods.OWN_MOD_ID.lower()] = rival_mods.OWN_NAME
    names[rival_mods.TRIAL_MOD_ID.lower()] = rival_mods.TRIAL_NAME
    return " + ".join(sorted(names.get(mod.lower(), mod) for mod in seat["rival_mods"]))


#: What a summary says of the live screen (`civ6_play.screen_record`).
SCREEN_FIELDS = ("screen_gene", "screen_arm", "screen_arms", "screen_idle")
#: The newest games the live screen section reads.
SCREEN_GAMES = 20

#: Where `live_builds` looks a game's build up, how far back, and the age at
#: launch from which a build of `main` counts as old.
MAIN_REF = "refs/remotes/origin/main"
MAIN_COMMITS = 4000
STALE_BUILD_HOURS = 24


def live_screen_slot(counted: list[dict], by_key: dict[str, dict]) -> dict:
    """What the newest games were testing (`docs/LIVE_SCREEN.md`): every rule
    dealt with its games on and off, the games dealt none, and why a rule in
    the slot was dealt to none. A screen that went idle on 2026-12-22 cost a
    day of games because only a supervisor's log said so."""
    newest = sorted((game for game in counted if game["key"] in by_key),
                    key=lambda game: str(last_segment(game).get("utc") or ""), reverse=True)[:SCREEN_GAMES]
    rules: dict[str, dict[str, int]] = {}
    idle: dict[str, str] = {}
    undealt = 0
    for game in newest:
        summary = by_key[game["key"]]
        arms = summary.get("screen_arms") or (
            {summary["screen_gene"]: summary.get("screen_arm")} if summary.get("screen_gene") else {})
        undealt += not arms
        for rule, arm in arms.items():
            rules.setdefault(rule, {"on": 0, "off": 0})[arm if arm in ("on", "off") else "off"] += 1
        for rule, reason in (summary.get("screen_idle") or {}).items():
            idle.setdefault(rule, reason)  # the newest game's reason leads
    return {"games": len(newest), "undealt": undealt, "rules": rules, "idle": idle}


def main_commits(repo: Path) -> dict[str, dt.datetime]:
    """The newest commits of `main` as this clone last fetched it, each with
    the time it landed. Empty where the clone holds no `main`."""
    try:
        run = _git(repo, "log", f"--max-count={MAIN_COMMITS}", "--format=%H %ct", MAIN_REF)
    except (OSError, subprocess.SubprocessError):
        return {}
    if run.returncode != 0:
        return {}
    pairs = (line.split() for line in run.stdout.decode().splitlines())
    return {sha: dt.datetime.fromtimestamp(int(when), dt.timezone.utc) for sha, when in pairs}


def live_builds(counted: list[dict], by_key: dict[str, dict], commits: dict[str, dt.datetime]) -> dict | None:
    """Which builds played the newest games: how many of the games ran one
    that `main` does not hold, and how many one that was `STALE_BUILD_HOURS`
    old at launch. From 2026-12-23 04:20Z the only computer playing ran private
    builds for a day: its games paid twice for purchases a merged fix had
    already put right (#8805), and nothing said so."""
    if not commits:
        return None
    newest = sorted((game for game in counted if (by_key.get(game["key"]) or {}).get("decider_revisions")),
                    key=lambda game: str(last_segment(game).get("utc") or ""), reverse=True)[:SCREEN_GAMES]
    private: dict[str, int] = {}
    stale = 0
    for game in newest:
        build = str(by_key[game["key"]]["decider_revisions"][-1])
        landed = commits.get(build)
        stamp = re.search(r"\d{8}T\d{6}Z", str(last_segment(game).get("tag") or ""))
        if landed is None:
            private[build[:10]] = private.get(build[:10], 0) + 1
        elif stamp:
            launched = dt.datetime.strptime(stamp[0], "%Y%m%dT%H%M%SZ").replace(tzinfo=dt.timezone.utc)
            stale += launched - landed > dt.timedelta(hours=STALE_BUILD_HOURS)
    return {"games": len(newest), "not_on_main": sum(private.values()), "private": private, "stale": stale}


def build_lines(b: dict | None) -> list[str]:
    """The builds in words, only when the newest games did not play `main`."""
    out = []
    if b and b["not_on_main"]:
        named = ", ".join(f"{build} x{count}" for build, count in b["private"].items())
        out.append(f"⛔ LIVE GAMES NOT PLAYED BY MAIN: {b['not_on_main']} of the newest {b['games']} games ran a build "
                   f"this clone's main does not hold ({named}), so they do not test what was merged")
    if b and b["stale"]:
        out.append(f"⛔ LIVE GAMES PLAYED BY AN OLD BUILD: {b['stale']} of the newest {b['games']} games ran a build "
                   f"more than {STALE_BUILD_HOURS} h old when they were launched")
    return out


def collect_live_screen_health(
    *,
    repo: Path = REPO,
    slot_path: Path | None = None,
    repo_slot_path: Path | None = None,
    local_force_path: Path | None = None,
    repo_force_path: Path | None = None,
    menu_path: Path | None = None,
    scoreboard_path: Path | None = None,
    hold_path: Path | None = None,
    environ=None,
    cache: Path | None = None,
    ref: str | None = None,
    max_scoreboard_age_s: float | None = None,
    now: float | None = None,
    live_arm=None,
    rules: dict[str, tuple[str, ...]] | None = None,
) -> dict | None:
    """Fast, read-only inline screening health snapshot; degrades gracefully to None."""
    try:
        resolved_menu = menu_path if menu_path is not None else repo / "deploy" / "live-screen-rules.txt"
        resolved_repo_force = repo_force_path if repo_force_path is not None else repo / "deploy" / "live-force-on.txt"
        resolved_repo_slot = (
            repo_slot_path
            if repo_slot_path is not None
            else (repo / "deploy" / "live-screen-slot.txt" if slot_path is None else None)
        )
        return live_screen.inline_health_summary(
            slot_path=slot_path,
            repo_slot_path=resolved_repo_slot,
            local_force_path=local_force_path,
            repo_force_path=resolved_repo_force,
            menu_path=resolved_menu if resolved_menu.is_file() else live_screen.MENU,
            scoreboard_path=scoreboard_path,
            hold_path=hold_path if hold_path is not None else live_screen.DEFAULT_HOLD_FILE,
            repo=repo,
            environ=environ,
            cache=cache,
            ref=ref,
            max_scoreboard_age_s=max_scoreboard_age_s,
            now=now,
            live_arm=live_arm,
            rules=rules,
        )
    except Exception:  # noqa: BLE001 - screening health must never block live status
        return None


def screen_lines(s: dict | None, screen_health: dict | None = None) -> list[str]:
    """The live screen in words, the idle part first and loud, plus inline health."""
    out = []
    if s:
        if s["undealt"]:
            out.append(f"⛔ {live_screen.IDLE}: {s['undealt']} of the newest {s['games']} games were dealt no rule, "
                       "so nothing is learned from them (python3 tools/live_screen.py check)")
        out += [live_screen.idle_line(rule, reason) for rule, reason in s["idle"].items()]
        if s["rules"]:
            out.append(f"live screen, newest {s['games']} games: "
                       + "; ".join(f"{rule} on {n['on']} off {n['off']}" for rule, n in s["rules"].items())
                       + " (python3 tools/live_screen.py read)")
    if screen_health:
        out += live_screen.format_inline_health(screen_health)
    return out


def opponents(counted: list[dict], by_key: dict[str, dict]) -> dict:
    """The window's record by the AI it was played against, at every level.

    The live host changes the rival AI for days at a time, and the AIs are not
    equally strong: from 2026-12-20 every game was against `rhai-5`, and the
    win rate by day fell at every level with no change of ours behind it. A
    trend is only readable inside one row of this table."""
    named = {game["key"]: opponent_name(by_key.get(game["key"])) for game in counted}
    groups: dict[str, list[dict]] = {}
    for game in counted:
        groups.setdefault(named[game["key"]] or "not read", []).append(game)
    newest = sorted(counted, key=lambda game: str(last_segment(game).get("utc") or ""), reverse=True)
    latest = named[newest[0]["key"]] if newest else None
    run = 0
    for game in newest:
        if latest is None or named[game["key"]] != latest:
            break
        run += 1
    levels = sorted({lv for lv in (level(game["row"].get("difficulty")) for game in counted) if lv})
    ended = lambda group: sorted(str(last_segment(game).get("utc") or "")[:10] for game in group)  # noqa: E731
    return {
        "levels": levels, "latest": latest, "latest_run": run,
        "rows": [{"opponent": name, "first": ended(group)[0], "last": ended(group)[-1], **race_record(group),
                  "levels": {str(lv): {**record(at), "losses": tally([
                      loss_cause(g["row"]) for g in at if g["row"]["outcome"] != "win"])}
                      for lv in levels
                      for at in ([g for g in group if level(g["row"].get("difficulty")) == lv],)}}
                 for name, group in sorted(groups.items(), key=lambda item: (item[0] == "not read", -len(item[1])))],
    }


def ratios(rows: list[dict]) -> dict | None:
    return percentiles([row["score"] / row["rival_best"] for row in rows
                        if isinstance(row.get("score"), (int, float))
                        and isinstance(row.get("rival_best"), (int, float)) and row["rival_best"] > 0])


def stock_races(at: list[dict], seats: SeatSettings) -> list[dict]:
    """Each confirmed stock game counts once. An incomplete rules read stays separate."""
    groups = {}
    for game in at:
        key = game["key"]
        if seats.opponents.get(key) == "stock":
            groups.setdefault(seats.disabled.get(key), []).append(game)
    rows = []
    for disabled in sorted(groups, key=lambda value: (value is None, value)):
        group = groups[disabled]
        rows.append({"disabled": list(disabled) if disabled is not None else None,
                     **race_record(group), "score_ratio": ratios([g["row"] for g in group]),
                     "by_lane": by_lane(group)})
    return rows


def focus(counted: list[dict], lv: int, victory_settings: dict | Callable | None = None,
          read_summaries=None) -> dict:
    """The one level's detail: how it loses, when games end, how far behind.

    `read_summaries(games)`, when given, returns `game_summaries`' answer for
    the level's games, and the clock margin and reach are read from it."""
    at = [game for game in counted if level(game["row"].get("difficulty")) == lv]
    won = [game["row"] for game in at if game["row"]["outcome"] == "win"]
    lost = [game["row"] for game in at if game["row"]["outcome"] != "win"]
    turns: dict[str, dict | None] = {}
    for name in sorted({victory_name(row) for row in lost if row["outcome"] == "rival_victory"}):
        turns[f"rival {name} wins"] = percentiles(
            [row.get("turns") for row in lost if row["outcome"] == "rival_victory" and victory_name(row) == name])
    for name in sorted({victory_name(row) for row in won}):
        turns[f"our {name} wins"] = percentiles([row.get("turns") for row in won if victory_name(row) == name])
    turns["our eliminations"] = percentiles([row.get("turns") for row in lost if row["outcome"] == "defeat"])

    families: dict[str, list[dict]] = {}
    for game in at:
        families.setdefault(game["family"], []).append(game)
    out = {
        "level": lv,
        "name": level_name(lv),
        "record": record(at),
        "wins_by_victory": tally([victory_name(row) for row in won]),
        "losses": tally([loss_cause(row) for row in lost]),
        "turns": turns,
        "score_ratio": {"wins": ratios(won), "losses": ratios(lost)},
        "by_family": {name: record(group) for name, group in sorted(families.items())},
        "by_lane": by_lane(at),
        "by_day": by_day(at),
    }
    summaries = read_summaries(at) if read_summaries is not None else None
    if callable(victory_settings):
        victory_settings = victory_settings(at, summaries["by_key"] if summaries else {})
    if isinstance(victory_settings, SeatSettings):
        out["by_opponent"] = opponent_records(at, victory_settings)
        out["stock_races"] = stock_races(at, victory_settings)
        victory_settings = victory_settings.diplomatic
    if victory_settings is not None:
        known = {key: value for key, value in victory_settings.items() if type(value) is bool}
        out["diplomatic"] = {
            "off": record([game for game in at if known.get(game["key"]) is False]),
            "on": record([game for game in at if known.get(game["key"]) is True]),
            "unknown": sum(1 for game in at if game["key"] not in known),
        }
        for lane in out["by_lane"]:
            mine = [game for game in at if lane_name(game["row"]) == lane["lane"]]
            lane["diplomatic"] = {
                "off": record([game for game in mine if known.get(game["key"]) is False]),
                "on": record([game for game in mine if known.get(game["key"]) is True]),
            }
    if summaries is not None:
        out["summaries"] = summaries["source"]
        if summaries["by_key"]:
            lanes = [lane["lane"] for lane in out["by_lane"]]
            out["clock_margin"] = clock_by_lane(at, lanes, summaries["by_key"])
            out["clock_losses"] = clock_losses(at, summaries["by_key"])
            out["reach"] = reach_by_lane(at, lanes, summaries["by_key"])
    return out


def lane_name(row: dict) -> str:
    """The victory lane the seat was assigned: the ledger row's `target`."""
    return str(row.get("target") or "unassigned")


def civ_name(row: dict) -> str:
    """`CIVILIZATION_MALI` as `Mali`: the seat's civilization on the ledger row."""
    civ = str(row.get("civ") or "")
    return civ.removeprefix("CIVILIZATION_").replace("_", " ").title() or "unknown"


def by_lane(counted: list[dict]) -> list[dict]:
    """The level's record by the lane the seat was assigned, and inside each
    lane by the civilization that played it.

    A lane is the row's `target` (`civ6_play.py --victory`), not the victory
    that ended the game: a science seat that wins at the World Congress is a
    science-lane win, and `wins_by_victory` says how each lane's wins came.
    `eliminated` counts the games that ended with our defeat. Lanes and
    civilizations are listed by games played, most first."""
    lanes: dict[str, list[dict]] = {}
    for game in counted:
        lanes.setdefault(lane_name(game["row"]), []).append(game)
    out = []
    for lane, games_ in sorted(lanes.items(), key=lambda item: (-len(item[1]), item[0])):
        civs: dict[str, list[dict]] = {}
        for game in games_:
            civs.setdefault(civ_name(game["row"]), []).append(game)

        def eliminated(group: list[dict]) -> int:
            return sum(1 for game in group if game["row"].get("outcome") == "defeat")

        out.append({
            "lane": lane,
            **record(games_),
            "eliminated": eliminated(games_),
            "wins_by_victory": tally([victory_name(game["row"]) for game in games_
                                      if game["row"].get("outcome") == "win"]),
            "by_civ": [{"civ": civ, **record(group), "eliminated": eliminated(group)}
                       for civ, group in sorted(civs.items(), key=lambda item: (-len(item[1]), item[0]))],
        })
    return out


def by_day(counted: list[dict]) -> list[dict]:
    """Win/games by the UTC day a game ended."""
    days: dict[str, list[dict]] = {}
    for game in counted:
        days.setdefault(str(game["row"].get("utc") or "")[:10] or "unknown", []).append(game)
    return [{"day": day, **record(group)} for day, group in sorted(days.items())]


#: Hours without a finished game that the report opens with. A game takes 10 to
#: 60 minutes, and a build between two games up to 25.
QUIET_HOURS = 3.0


def quiet_line(rows: list[dict], now: dt.datetime, why: str | None = None,
               filed: tuple[dt.datetime, str] | None = None) -> str | None:
    """That no game has ended for a while, first in the report: 42 hours went
    by at a locked screen (2026-12-17) with nothing but a day's idle share to
    show for it. `why` is this computer's own answer, when it plays the games.
    `filed` is the ledger's newest entry (`newest_filed`): a test game that adds
    no row to `results.jsonl` still shows a computer at work."""
    ends = [end for end in (parse_utc(row.get("utc")) for row in rows) if end is not None]
    hours = (now - max(ends)).total_seconds() / 3600 if ends else 0.0
    if hours < QUIET_HOURS:
        return None
    other = ""
    if filed and filed[0] > max(ends) and filed[1] not in {row.get("tag") for row in rows}:
        other = (f"; {filed[1]} was filed {filed[0]:%Y-%m-%dT%H:%MZ} and is not counted here, "
                 "so a computer may be busy with test games")
    return (f"⛔ NO LIVE GAME HAS ENDED FOR {hours:.1f} h (the last at {max(ends):%Y-%m-%dT%H:%MZ})"
            + (f": {why}" if why else "") + other)


def newest_filed(repo: Path, ref: str | None) -> tuple[dt.datetime, str] | None:
    """When the ledger branch at `ref` last took a run, and which: its newest
    commit is `ledger: <run>`."""
    if not ref:
        return None
    try:
        shown = _git(repo, "log", "-1", "--format=%ct %s", ref)
    except (OSError, subprocess.SubprocessError):
        return None
    found = re.match(r"(\d+) ledger: (.+)", shown.stdout.decode("utf-8", "replace"))
    return (dt.datetime.fromtimestamp(int(found[1]), dt.timezone.utc), found[2].strip()) if found else None


def why_quiet() -> str | None:
    """Why the computer this runs on starts no game, as far as it can tell."""
    from civ6_control import gamelock, macos_window  # noqa: PLC0415 - read only on a host that plays
    held = gamelock.standing_hold() or gamelock.verification_intent_description()
    if held:
        return held
    return "its screen is locked; unlock it" if macos_window.screen_locked() else None


def throughput(rows: list[dict], since: str | None, through: dt.datetime | None) -> dict:
    """Finished games per UTC day and the share of wall time no game ran.

    Busy time is the union of every launch's `[utc - seconds, utc]`, finished
    or not (a launch that never reached a board still held the host). Only
    launches that recorded `seconds` can be placed, so the measured span starts
    at the first of them; a day's idle share is over the part of it inside the
    span."""
    finished = games(rows)
    per_day: dict[str, int] = {}
    for game in finished:
        day = str(game["row"].get("utc") or "")[:10]
        if day and (not since or day >= since):
            per_day[day] = per_day.get(day, 0) + 1
    spans = []
    for row in rows:
        end = parse_utc(row.get("utc"))
        seconds = row.get("seconds")
        if end is None or not isinstance(seconds, (int, float)) or seconds <= 0:
            continue
        start = end - dt.timedelta(seconds=float(seconds))
        if since and end.strftime("%Y-%m-%d") < since:
            continue
        spans.append((start, end))
    spans.sort()
    merged: list[list[dt.datetime]] = []
    for start, end in spans:
        if merged and start <= merged[-1][1]:
            merged[-1][1] = max(merged[-1][1], end)
        else:
            merged.append([start, end])
    out: dict = {"finished_per_day": [[day, count] for day, count in sorted(per_day.items())],
                 "launches_timed": len(spans)}
    if not merged:
        out.update({"idle_share": None, "span": None, "idle_by_day": []})
        return out
    first = merged[0][0]
    if since:
        first = max(first, dt.datetime.strptime(since, "%Y-%m-%d").replace(tzinfo=dt.timezone.utc))
    last = max(end for _, end in merged)
    if through is not None:
        last = max(last, through)
    wall = (last - first).total_seconds()
    busy = sum((min(end, last) - max(start, first)).total_seconds()
               for start, end in merged if end > first)
    days = []
    day = first.replace(hour=0, minute=0, second=0)
    while day < last:
        nxt = day + dt.timedelta(days=1)
        lo, hi = max(day, first), min(nxt, last)
        covered = (hi - lo).total_seconds()
        used = sum(max(0.0, (min(end, hi) - max(start, lo)).total_seconds()) for start, end in merged)
        if covered > 0:
            days.append([day.strftime("%Y-%m-%d"), round(1 - used / covered, 4), round(covered / 3600, 2)])
        day = nxt
    out.update({
        "idle_share": round(1 - busy / wall, 4) if wall > 0 else None,
        "span": [first.strftime("%Y-%m-%dT%H:%M:%SZ"), last.strftime("%Y-%m-%dT%H:%M:%SZ")],
        "idle_by_day": days,
    })
    return out


# ─── The diplomatic setting, read from each game's own seat event ────────────


def seat_event(blob: bytes) -> dict | None:
    """The first seat event, decompressing only as far as that event."""
    inflate = zlib.decompressobj(16 + zlib.MAX_WBITS)
    pending = b""
    for at in range(0, len(blob), 1 << 16):
        try:
            pending += inflate.decompress(blob[at:at + (1 << 16)])
        except zlib.error:
            return None
        *lines, pending = pending.split(b"\n")
        if inflate.eof and pending:
            # A complete gzip member can end on the final JSON object.
            lines.append(pending)
            pending = b""
        for line in lines:
            if b'"seat"' not in line:
                continue
            try:
                event = json.loads(line)
            except ValueError:
                continue
            if isinstance(event, dict) and event.get("kind") == "seat":
                return event
    return None


def seat_victories(blob: bytes) -> dict | None:
    victories = (seat_event(blob) or {}).get("victories")
    return victories if isinstance(victories, dict) else None


def opponent_kind(seat: dict) -> str | None:
    """The control mod checks every registered rival mod with IsModActive."""
    mods = seat.get("rival_mods")
    if not isinstance(mods, list) or any(not isinstance(mod, str) or not mod.strip() for mod in mods):
        return None
    return "modded" if mods else "stock"


def diplomatic_switch(victories) -> bool | None:
    """Only the game's explicit booleans distinguish off from unknown."""
    value = victories.get("diplomatic") if isinstance(victories, dict) else None
    return value if type(value) is bool else None


def read_switches(seat: dict, key: str, opponents: dict | None, disabled: dict | None) -> bool | None:
    """Keep the complete read and its opponent on the counted segment."""
    if opponents is not None and (kind := opponent_kind(seat)):
        opponents.setdefault(key, kind)
    victories = seat.get("victories")
    if disabled is not None and isinstance(victories, dict):
        # CivvisControlAgent.lua reads Game.IsVictoryEnabled for these six.
        switches = ("conquest", "culture", "diplomatic", "religious", "score", "technology")
        if all(type(victories.get(name)) is bool for name in switches):
            disabled[key] = tuple(name for name in switches if not victories[name])
    return diplomatic_switch(victories)


def diplomatic_settings(repo: Path, ref: str | None, runs_dir: Path | None,
                        keys: list[str], *, opponents: dict | None = None,
                        disabled: dict | None = None) -> dict[str, bool]:
    """Look up seat readbacks by run tag, locally first, then on the tree.

    civ6_play saves the seat event in summary.json. Older summaries may lack
    it, so only those runs need the much larger gzipped event log. Collect
    the opponent from those same seats, without loading historic logs just
    to find a field that older versions of the mod did not yet export.
    """
    found: dict[str, bool] = {}

    def from_summary(blob):
        return (_slim(blob) or {}).get("seat")

    def remember(key, seat):
        if not seat:
            return
        if (value := read_switches(seat, key, opponents, disabled)) is not None:
            found[key] = value

    readers = (("summary.json", from_summary), ("events.jsonl.gz", seat_event))
    if runs_dir:
        for key in keys:
            for name, read in readers:
                path = runs_dir / key / name
                if path.is_file():
                    remember(key, read(path.read_bytes()))
                    if key in found:
                        break
    if ref:
        for name, read in readers:
            paths = {f"runs/{key}/{name}": key for key in keys if key not in found}
            if not paths:
                break
            for path, blob in tree_blobs(repo, ref, list(paths)):
                remember(paths[path], read(blob))
    return found


def game_settings(repo: Path, ref: str | None, runs_dir: Path | None,
                  at: list[dict], by_key: dict, *, include_opponents=False) -> dict | SeatSettings:
    """Read the counted run's seat, falling back to the root for old resumes.

    Clock readings use the *last* segment. Reuse them only when it is the
    counted run, so a later replay cannot silently change a win's settings.
    """
    known = {}
    missing = {}
    opponents = {} if include_opponents else None
    disabled = {} if include_opponents else None
    tags = {}
    for game in at:
        key = game["key"]
        tag = game["row"].get("tag") or key
        tags[tag] = key
        if last_segment(game).get("tag") == tag:
            seat = by_key.get(key, {}).get("seat", {})
            value = read_switches(seat, tag, opponents, disabled)
            if value is not None:
                known[key] = value
                continue
        missing[tag] = key
    found = diplomatic_settings(repo, ref, runs_dir, list(missing), opponents=opponents, disabled=disabled)
    for tag, value in found.items():
        known[missing[tag]] = value
    roots = [key for tag, key in missing.items() if key != tag and key not in known]
    known.update(diplomatic_settings(repo, ref, runs_dir, roots))
    if opponents is not None and disabled is not None:
        # A saved game's victory rules persist. The active mods can change
        # at a restart, so never borrow a different segment's opponent.
        return SeatSettings(known, {tags[tag]: kind for tag, kind in opponents.items()},
                            {tags[tag]: rules for tag, rules in disabled.items()})
    return known


def tree_blobs(repo: Path, ref: str, paths: list[str]):
    """`(path, blob)` for each of `paths` the tree at `ref` holds, through one
    `git cat-file --batch`, one blob at a time; a path it lacks is skipped."""
    if not paths:
        return
    try:
        batch = subprocess.Popen(["git", "-C", str(repo), "cat-file", "--batch"],
                                 stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
                                 env={**os.environ, "GIT_NO_LAZY_FETCH": "1"})
    except OSError:
        return
    try:
        for path in paths:
            batch.stdin.write(f"{ref}:{path}\n".encode())
            batch.stdin.flush()
            header = batch.stdout.readline().decode().split()
            if len(header) != 3 or header[1] != "blob":
                continue
            blob = batch.stdout.read(int(header[2]))
            batch.stdout.read(1)
            yield path, blob
    finally:
        batch.stdin.close()
        batch.wait(timeout=30)
        batch.stdout.close()


def top_up(repo: Path, ref: str | None, paths: list[str], timeout: float = TOP_UP_TIMEOUT) -> int:
    """Fetch the files of `paths` this clone does not hold, in one request, and
    say how many it asked for. The managed ledger fetch is filtered
    (`civvis_collab.fetch_ledger_without_logs`), and once more than 500 small
    files are missing it brings the results table and no summary. `tree_blobs`
    then finds none, because nothing here may fetch file by file."""
    if not ref or not paths:
        return 0
    name = "origin-ledger"
    try:
        if _git(repo, "config", "--get", f"remote.{name}.url").returncode != 0:
            return 0
        listing = _git(repo, "ls-tree", "-r", ref, "--", *paths)
        wanted = [line.split()[2] for line in listing.stdout.decode().splitlines()]
        held = subprocess.run(["git", "-C", str(repo), "cat-file", "--batch-check=%(objectname) %(objecttype)"],
                              input="\n".join(wanted) + "\n", capture_output=True, text=True, check=False,
                              env={**os.environ, "GIT_NO_LAZY_FETCH": "1"})
        lacking = [line.split()[0] for line in held.stdout.splitlines() if line.endswith(" missing")]
        if lacking:
            subprocess.run(["git", "-C", str(repo), "-c", "gc.auto=0", "-c", "fetch.negotiationAlgorithm=noop",
                            "fetch", "--quiet", name, "--no-tags", "--no-write-fetch-head",
                            "--recurse-submodules=no", "--filter=blob:none", "--stdin"],
                           input="\n".join(lacking) + "\n", text=True, stdout=subprocess.DEVNULL,
                           stderr=subprocess.DEVNULL, timeout=timeout, check=False,
                           env={**os.environ, "GIT_TERMINAL_PROMPT": "0"})
        return len(lacking)
    except (OSError, subprocess.SubprocessError):
        return 0


# ─── The clock margin and the seat's reach, read from each game's summary ────


def segment(tag: str) -> int:
    """A run's place in its game: 0 for the root, N for a `-contN` resume."""
    found = re.search(r"-cont(\d+)$", tag)
    return int(found[1]) if found else 0


def last_segment(game: dict) -> dict:
    """The run of a game that reached its end: the last of its runs that is
    not `unfinished` (a `-contN` resume comes after the run it resumed). Its
    summary is the one whose end-of-game readings are the game's."""
    finished = [row for row in game["runs"] if row.get("outcome") != "unfinished"] or game["runs"]
    return max(finished, key=lambda row: (segment(str(row.get("tag") or "")), str(row.get("utc") or "")))


def _slim(blob: bytes) -> dict | None:
    """The fields of a `summary.json` the readings take; a summary is 40-70 KB
    and the rest is not kept."""
    try:
        summary = json.loads(blob)
    except ValueError:
        return None
    if not isinstance(summary, dict):
        return None
    result = {field: summary.get(field) for field in ("victory_target", "clock_margin", "reach_marks", "decider_revisions",
                                                   *SCREEN_FIELDS)}
    seat = summary.get("seat")
    if isinstance(seat, dict):
        result["seat"] = {key: seat[key] for key in ("victories", "rival_mods") if key in seat}
    return result


def raw_summaries(tags: list[str], fetch=None, deadline: float = RAW_DEADLINE) -> dict[str, bytes]:
    """`{tag: summary.json bytes}` off GitHub's raw address, RAW_WORKERS at a
    time; a tag that fails or is not back by `deadline` seconds is left out."""
    import concurrent.futures  # noqa: PLC0415 - only when summaries are fetched

    fetch = fetch or (lambda tag: raw_summary(tag, timeout=RAW_TIMEOUT))
    pool = concurrent.futures.ThreadPoolExecutor(max_workers=RAW_WORKERS)
    futures = {pool.submit(fetch, tag): tag for tag in tags}
    done, _ = concurrent.futures.wait(futures, timeout=deadline)
    pool.shutdown(wait=False, cancel_futures=True)
    out = {}
    for future in done:
        try:
            blob = future.result()
        except Exception:  # noqa: BLE001 - one unreadable summary is one game not read
            continue
        if blob is not None:
            out[futures[future]] = blob
    return out


def game_summaries(repo: Path, ref: str | None, runs_dir: Path | None, at: list[dict],
                   limit: int = SUMMARY_LIMIT, raw_limit: int = 0, fetch=None) -> dict:
    """Each game's run summary, from its last segment (`last_segment`):
    `{"by_key": {game key: summary fields}, "source": {...}}`.

    A local runs directory (`runs/<tag>/summary.json`) is read first, for
    every game; the ledger tree at `ref` is asked for the newest `limit` games
    the directory lacks, by the day their last segment ended, newest first.
    Without a tree, GitHub's raw address is asked for the newest `raw_limit`
    (`raw_summaries`; `fetch(tag)` stands in for it in tests)."""
    newest = sorted(((game, last_segment(game)) for game in at),
                    key=lambda pair: str(pair[1].get("utc") or ""), reverse=True)
    by_key: dict[str, dict] = {}
    from_runs = 0
    wanted: dict[str, str] = {}
    raw_wanted: dict[str, str] = {}
    for game, last in newest:
        tag = last.get("tag")
        if not isinstance(tag, str) or not tag:
            continue
        path = runs_dir / tag / "summary.json" if runs_dir else None
        if path is not None and path.is_file():
            summary = _slim(path.read_bytes())
            if summary is not None:
                by_key[game["key"]] = summary
                from_runs += 1
        elif ref and len(wanted) < limit:
            wanted[f"runs/{tag}/summary.json"] = game["key"]
        elif not ref and len(raw_wanted) < raw_limit:
            raw_wanted[tag] = game["key"]
    from_tree = 0
    top_up(repo, ref, list(wanted))
    for path, blob in tree_blobs(repo, ref, list(wanted)) if ref else ():
        summary = _slim(blob)
        if summary is not None:
            by_key[wanted[path]] = summary
            from_tree += 1
    from_raw = 0
    for tag, blob in (raw_summaries(list(raw_wanted), fetch) if raw_wanted else {}).items():
        summary = _slim(blob)
        if summary is not None:
            by_key[raw_wanted[tag]] = summary
            from_raw += 1
    return {"by_key": by_key, "source": {
        "games": len(at), "read": len(by_key), "segment": "last",
        "from_runs": from_runs, "runs_dir": str(runs_dir) if runs_dir else None,
        "from_ledger_tree": from_tree, "ledger_tree_asked": len(wanted),
        "ledger_tree_limit": limit if ref else None,
        "from_raw": from_raw, "raw_asked": len(raw_wanted),
        "raw_limit": raw_limit if not ref and raw_limit > 0 else None,
    }}


def quartiles(values: list) -> dict | None:
    """`n`, `p25`, `p50` and `p75` of the numbers in `values`."""
    return percentiles(values, points=(25, 50, 75))


def clock_by_lane(at: list[dict], lanes: list[str], by_key: dict[str, dict]) -> dict:
    """The seat's own lane margin and turns short per assigned lane, read by
    `clock_margin.lane_margin` off each game's summary.

    `carrying` counts the games whose summary has a reading for the lane;
    `with_clock_margin` the summaries with any reading. Older clocks may
    predate the Culture lane, which also needs both native tourist counts.
    `margin`, `turns_short` and `progress` are quartiles over the games where
    each is defined (`n`): turns short and margin are None where the seat made
    no progress over the pace window, and progress is always defined."""
    sys.path.insert(0, str(HERE))
    import clock_margin  # noqa: PLC0415 - stdlib-only sibling, read only when a summary is

    out = []
    for lane in lanes:
        mine = [game for game in at if lane_name(game["row"]) == lane]
        read = [by_key[game["key"]] for game in mine if game["key"] in by_key]
        margins = [m for m in map(clock_margin.lane_margin, read) if m is not None]
        out.append({
            "lane": lane, "games": len(mine), "summaries": len(read),
            "with_clock_margin": sum(1 for summary in read if isinstance(summary.get("clock_margin"), dict)),
            "carrying": len(margins),
            "margin": quartiles([m.get("margin") for m in margins]),
            "turns_short": quartiles([m.get("turns_short") for m in margins]),
            "progress": quartiles([m.get("progress") for m in margins]),
        })
    return {"sign": MARGIN_SIGN, "by_lane": out}


def best_lane(summary: dict) -> dict | None:
    """The game's reading for our best lane: of the lanes its `clock_margin`
    times, the fewest turns short (so the largest margin; one rival clock), or
    the most progress where no lane's turns short is defined. The rival's
    clock, `won` and `eliminated` beside it; None without a reading."""
    import clock_margin  # noqa: PLC0415 - only when summaries are read

    reading = clock_margin.summary_clock(summary)
    lanes = reading.get("lanes") if isinstance(reading, dict) else None
    if not isinstance(lanes, dict) or not lanes:
        return None
    timed = [(name, lane) for name, lane in lanes.items() if isinstance(lane, dict)]
    if not timed:
        return None
    short = [pair for pair in timed if isinstance(pair[1].get("turns_short"), (int, float))]
    name, lane = (min(short, key=lambda pair: pair[1]["turns_short"]) if short else
                  max(timed, key=lambda pair: pair[1].get("progress") or 0))
    return {"lane": name, "won": reading.get("won"), "eliminated": bool(reading.get("eliminated")),
            "rival_clock": reading.get("rival_clock"), **lane}


def clock_losses(at: list[dict], by_key: dict[str, dict]) -> dict:
    """The level's recent games by `clock_margin`, our best lane per game
    (`best_lane`), through `clock_margin.batch_summary`: the games carrying a
    reading, the summaries read without one (`no_margin_recorded`), and for
    the losses the median margin, the losses within 10 and 20 turns (turns
    short) and the losses where we were eliminated."""
    sys.path.insert(0, str(HERE))
    import clock_margin  # noqa: PLC0415 - stdlib-only sibling, read only when a summary is

    read = [by_key[game["key"]] for game in at if game["key"] in by_key]
    readings = [m for m in map(best_lane, read) if m is not None]
    losses = [m for m in readings if m.get("won") is False]
    batch = clock_margin.batch_summary(readings)
    lost = clock_margin.batch_summary(losses)
    return {
        "sign": MARGIN_SIGN, "lane": "best", "summaries": len(read),
        "carrying": len(readings), "no_margin_recorded": len(read) - len(readings),
        "wins": sum(1 for m in readings if m.get("won") is True),
        "losses": batch["losses"],
        "loss_margin": lost["margin"],
        "loss_turns_short": batch["loss_turns_short"],
        "losses_within_10": batch["losses_within_10"],
        "losses_within_20": batch["losses_within_20"],
        "losses_eliminated": sum(1 for m in losses if m["eliminated"]),
        "best_lane_in_losses": tally([m["lane"] for m in losses]),
    }


def reach_by_lane(at: list[dict], lanes: list[str], by_key: dict[str, dict]) -> dict:
    """The seat's reach per assigned lane, off each summary's `reach_marks`
    (`civ6_ladder._reach_reading`), for the religious lane and any lane where
    a summary carries it.

    `rivals_met_t100`: quartiles of the rivals met at the turn-100 mark.
    `rival_cities_seen_share_t125`: rival cities seen over the rivals' public
    city count at turn 125; a game whose total is None (a rival's count
    unreadable) or 0 is left out and counted in `t125_without_public_total`.
    `founded_t100`: games with a founded religion at turn 100
    (`own_cities_following` not None); `own_cities_left_religion_t100`: those
    where none of our cities still held it."""
    def boards(marks: list[dict], turn: str) -> list[dict]:
        found = [mark["at"].get(turn) for mark in marks if isinstance(mark.get("at"), dict)]
        return [board for board in found if isinstance(board, dict)]

    carrying = 0
    out = []
    for lane in lanes:
        mine = [by_key[game["key"]] for game in at if lane_name(game["row"]) == lane and game["key"] in by_key]
        marks = [summary["reach_marks"] for summary in mine if isinstance(summary.get("reach_marks"), dict)]
        carrying += len(marks)
        if not marks and lane != "religious":
            continue
        met = boards(marks, REACH_MET_AT)
        seen = boards(marks, REACH_SEEN_AT)
        shares = [b["rival_cities_seen"] / b["rival_cities_public"] for b in seen
                  if isinstance(b.get("rival_cities_public"), (int, float)) and b["rival_cities_public"] > 0
                  and isinstance(b.get("rival_cities_seen"), (int, float))]
        founded = [b for b in boards(marks, REACH_FAITH_AT) if isinstance(b.get("own_cities_following"), int)]
        out.append({
            "lane": lane, "carrying": len(marks),
            "rivals_met_t100": quartiles([b.get("rivals_met") for b in met]),
            "rival_cities_seen_share_t125": quartiles(shares),
            "t125_without_public_total": len(seen) - len(shares),
            "founded_t100": len(founded),
            "own_cities_left_religion_t100": sum(1 for b in founded if b["own_cities_following"] == 0),
        })
    return {"carrying": carrying, "by_lane": out}


# ─── The gene backlog and what the live seat really plays ────────────────────


def split_tags(text: str) -> list[str]:
    return [tag for tag in re.split(r"[,\s]+", text) if tag and not tag.startswith("#")]


def gene_backlog(registry_text: str | None, ledger: dict | None, force_text: str | None,
                 played: dict | None = None, lane_texts: dict[str, str] | None = None) -> dict:
    """Registry rows by kind, what is on by default, what the force-on file
    adds, what each lane file adds for its lane's seats (`lane_texts`: lane ->
    the file's text), the opt-ins nothing arms, and the armed set a game
    really played."""
    sys.path.insert(0, str(HERE))
    import genes as registry  # noqa: PLC0415 - stdlib-only sibling, read lazily

    if registry_text is None:
        return {"error": f"no registry at {GENES_RS.relative_to(REPO)}"}
    rows = registry.genes_from_text(registry_text)
    kinds: dict[str, int] = {}
    for row in rows:
        kinds[_kind(row)] = kinds.get(_kind(row), 0) + 1
    default_on = set(registry.deployment_genome(ledger or {}))
    known = {row.tag: row for row in rows}
    on_by_kind: dict[str, int] = {}
    for tag in default_on:
        if tag in known:
            on_by_kind[_kind(known[tag])] = on_by_kind.get(_kind(known[tag]), 0) + 1
    forced = split_tags(force_text) if force_text is not None else None
    out: dict = {
        "registry_rows": len(rows),
        "kinds": dict(sorted(kinds.items(), key=lambda item: -item[1])),
        "default_on": len(default_on & set(known)),
        "default_on_by_kind": dict(sorted(on_by_kind.items(), key=lambda item: -item[1])),
        "live_seat_default": len(registry.deployment_treatments(ledger or {}, rows)),
    }
    armed = set(forced or ())
    if forced is not None:
        out["force_file"] = {
            "tags": len(set(forced)),
            "opt_ins_it_adds": sum(1 for tag in set(forced) if tag in known and known[tag].opt_in
                                   and tag not in default_on),
            "already_default_on": sum(1 for tag in set(forced) if tag in default_on),
            "held_live_rows_it_restores": sum(1 for tag in set(forced) if tag in known and known[tag].live
                                              and tag not in default_on),
            "unknown": sorted(tag for tag in set(forced) if tag not in known),
        }
    if lane_texts:
        import lane_force  # noqa: PLC0415 - stdlib-only sibling, read lazily

        out["lane_force"] = {}
        listed = set(forced or ())
        for lane, text in sorted(lane_texts.items()):
            tags = lane_force.parse(text)
            out["lane_force"][lane] = {
                "tags": len(tags),
                "in_force_file": sum(1 for tag in tags if tag in listed),
                "already_default_on": sum(1 for tag in tags if tag in default_on),
                "unknown": sorted(tag for tag in tags if tag not in known),
            }
    out["armed_from"] = "deploy/live-force-on.txt" if forced is not None else None
    if played and isinstance(played.get("forced"), list):
        armed = set(played["forced"])
        out["armed_from"] = f"the forced list {played.get('tag')} played"
    out["opt_in_not_armed"] = sum(1 for row in rows if row.opt_in and row.tag not in default_on
                                  and row.tag not in armed)
    if played is not None:
        entry = dict(played)
        if forced is not None and isinstance(played.get("forced"), list):
            entry["vs_force_file"] = {
                "only_in_game": sorted(set(played["forced"]) - set(forced)),
                "only_in_file": sorted(set(forced) - set(played["forced"])),
            }
        out["played"] = entry
    return out


def _kind(row) -> str:
    return row.kind.removeprefix("Kind::").split("(")[0]


def raw_summary(tag: str, timeout: float = 120.0) -> bytes | None:
    """One run's `summary.json` from GitHub's raw address of the ledger branch."""
    try:
        with urllib.request.urlopen(RAW_URL.replace(RESULTS, f"runs/{tag}/summary.json"),
                                    timeout=timeout) as answer:
            return answer.read()
    except OSError:
        return None


def played_genome(repo: Path, ref: str | None, runs_dir: Path | None, rows: list[dict],
                  online: bool = False) -> dict | None:
    """What the newest finished game recorded it played: its `forced` list,
    `withheld` list and the decider's `genome_treatments`. Partial summaries
    (a run stopped before it wrote its own) carry none, so the newest run that
    has them is the one read: from a local runs directory, else the ledger
    tree at `ref`, else (`online`) GitHub's raw address."""
    candidates = sorted((row for row in rows if row.get("outcome") in OUTCOMES[:3] and row.get("tag")),
                        key=lambda row: str(row.get("utc") or ""), reverse=True)
    for row in candidates[:40 if (runs_dir or ref) else 5]:
        tag = row["tag"]
        blob = None
        path = runs_dir / tag / "summary.json" if runs_dir else None
        if path is not None and path.is_file():
            blob = path.read_bytes()
        elif ref:
            blob = show(repo, ref, f"runs/{tag}/summary.json")
        elif online:
            blob = raw_summary(tag)
        if blob is None:
            continue
        try:
            summary = json.loads(blob)
        except ValueError:
            continue
        if not isinstance(summary, dict) or ("forced" not in summary and "genome_treatments" not in summary):
            continue
        treatments = summary.get("genome_treatments") or {}
        return {
            "tag": tag,
            "utc": row.get("utc"),
            "forced": summary.get("forced"),
            "lane_forced": summary.get("lane_forced"),
            "victory_target": summary.get("victory_target"),
            "withheld": summary.get("withheld"),
            "mod_arms": summary.get("mod_arms"),
            "decider_forced": treatments.get("forced"),
            "decider_treatments": len(treatments["treatments"]) if isinstance(treatments.get("treatments"), list)
            else None,
        }
    return None


# ─── The whole status ────────────────────────────────────────────────────────


def status(rows: list[dict], *, since: str | None = "", tags: list[str] | None = None, any_setup: bool = False,
           focus_level: int = 8, victory_settings: dict | Callable | None = None, genes_section: dict | None = None,
           source: dict | None = None, read_summaries=None, read_opponents=None,
           commits: dict[str, dt.datetime] | None = None,
           live_screen_health: dict | Callable[[], dict | None] | None = None) -> dict:
    """Everything this prints, as one value. `since` is a `YYYY-MM-DD` UTC
    day, `None` for every game, or `""` for the default window.
    `read_summaries` is `focus`'s: the level's games in, their summaries out.
    `read_opponents` answers the same way for the whole window. `commits` is
    `main_commits`: without it nothing is said about the games' builds."""
    counted_all = games(rows)
    through = max((parse_utc(row.get("utc")) for row in rows if parse_utc(row.get("utc"))), default=None)
    if since == "" and through is not None:
        since = (through - dt.timedelta(days=DEFAULT_DAYS - 1)).strftime("%Y-%m-%d")
        window = f"the last {DEFAULT_DAYS} UTC days of the ledger"
    elif since:
        window = f"launched on or after {since}"
    else:
        since = None
        window = "every game on the ledger"
    in_window = [game for game in counted_all if not since or game["launched"] >= since]
    if tags:
        in_window = [game for game in in_window if any(game["key"].startswith(tag) for tag in tags)]
    counted = in_window if any_setup else [game for game in in_window if benchmark_setup(game["row"])]
    seen = {game["key"] for game in counted_all}
    never: dict[str, list[dict]] = {}
    for row in rows:
        key = game_key(row)
        if key and key not in seen and row.get("outcome") == "unfinished":
            never.setdefault(key, []).append(row)
    unfinished = sum(1 for key, runs in never.items() if (not since or launched_day(key, runs) >= since)
                     and (not tags or any(key.startswith(tag) for tag in tags)))
    levels = sorted({lv for lv in (level(game["row"].get("difficulty")) for game in counted) if lv})
    window_summaries = read_opponents(counted)["by_key"] if read_opponents else {}
    resolved_screen_health = live_screen_health() if callable(live_screen_health) else live_screen_health
    return {
        "source": (source or {}).get("source"),
        "through": through.strftime("%Y-%m-%dT%H:%M:%SZ") if through else None,
        "window": {"since": since, "means": window, "tags": tags or [],
                   "setup": "any" if any_setup else "1 CIVVIS + 5 AI rivals, 6P Continents.lua"},
        "counting": {"games": len(counted), "outside_setup": len(in_window) - len(counted),
                     "launches_never_finished": unfinished},
        "levels": [{"level": lv, "name": level_name(lv),
                    **record([game for game in counted if level(game["row"].get("difficulty")) == lv])}
                   for lv in levels],
        **({"opponents": opponents(counted, window_summaries),
            "live_screen": live_screen_slot(counted, window_summaries),
            "live_builds": live_builds(counted, window_summaries, commits or {})} if read_opponents else {}),
        **({"live_screen_health": resolved_screen_health} if resolved_screen_health is not None else {}),
        "focus": focus(counted, focus_level, victory_settings, read_summaries),
        "throughput": throughput(rows, since, through),
        "genes": genes_section,
    }


# ─── Rendering ───────────────────────────────────────────────────────────────


def pct(value) -> str:
    return "-" if value is None else f"{100 * value:.0f}%"


def interval_text(rec: dict) -> str:
    return "-" if not rec.get("interval") else f"{pct(rec['interval'][0])}-{pct(rec['interval'][1])}"


def stock_columns(row: dict) -> tuple[str, str, str]:
    disabled = "unknown" if row["disabled"] is None else ", ".join(row["disabled"]) or "none"
    ratio = row["score_ratio"]
    median = f"{ratio['p50']:.2f} (n={ratio['n']})" if ratio else "-"
    lanes = ", ".join(f"{lane['lane']} {lane['wins']}/{lane['games']}" for lane in row["by_lane"])
    return disabled, median, lanes


def turns_text(p: dict | None) -> str:
    if not p:
        return "none"
    return (f"n={p['n']:<4} p10 {p['p10']:.0f}  p25 {p['p25']:.0f}  median {p['p50']:.0f}  "
            f"p75 {p['p75']:.0f}  p90 {p['p90']:.0f}")


def ratio_text(p: dict | None) -> str:
    if not p:
        return "none"
    return f"n={p['n']:<4} median {p['p50']:.2f}  (p25 {p['p25']:.2f}, p75 {p['p75']:.2f})"


def quart_text(p: dict | None, digits: int = 0, percent: bool = False) -> str:
    """`median (p25..p75)`, or `-` with no value."""
    if not p:
        return "-"

    def fmt(value):
        return f"{100 * value:.0f}%" if percent else f"{value:.{digits}f}"

    return f"{fmt(p['p50'])} ({fmt(p['p25'])}..{fmt(p['p75'])})"


def summaries_unread(f: dict) -> str | None:
    """The one line said instead of the clock margin and reach when no run
    summary was read; None when one was."""
    if "clock_margin" in f:
        return None
    if "summaries" not in f:
        return ("clock margin and reach not read (they come from run summaries: --runs DIR, "
                "the ledger tree by --ref REF, or GitHub's raw address by --raw-summaries N)")
    s = f["summaries"]
    if s.get("error"):
        return f"clock margin and reach not read: {s['error']}"
    return (f"clock margin and reach not read: no run summary of the {s['games']} games was found "
            f"({summaries_source(s)}; --runs DIR or --ref REF to point at them)")


def summaries_source(s: dict) -> str:
    parts = []
    if s.get("runs_dir"):
        parts.append(f"{s['from_runs']} from {s['runs_dir']}")
    if s.get("ledger_tree_limit") is not None:
        parts.append(f"{s['from_ledger_tree']} from the ledger tree, which was asked for the newest "
                     f"{s['ledger_tree_asked']} games not found locally (at most {s['ledger_tree_limit']}: "
                     f"--summaries N)")
    if s.get("raw_limit") is not None:
        parts.append(f"{s['from_raw']} from GitHub's raw address of the ledger branch, which was asked for the "
                     f"newest {s['raw_asked']} games not found locally (at most {s['raw_limit']}: "
                     f"--raw-summaries N)")
    return "; ".join(parts) or "no source"


def reach_line(lane: dict) -> str:
    if not lane["carrying"]:
        return "no summary carries reach_marks yet"
    met, share = lane["rivals_met_t100"], lane["rival_cities_seen_share_t125"]
    return (f"{lane['carrying']} games carry it; rivals met at t{REACH_MET_AT}: median "
            f"{quart_text(met)}, n={met['n'] if met else 0}; rival cities seen at t{REACH_SEEN_AT}: median "
            f"{quart_text(share, percent=True)} of the public total, n={share['n'] if share else 0}"
            f" ({lane['t125_without_public_total']} without a total); every own city had left the founded "
            f"religion at t{REACH_FAITH_AT} in {lane['own_cities_left_religion_t100']} of "
            f"{lane['founded_t100']} founded-religion games")


def share_text(count: int, total: int) -> str:
    return f"{count} of {total} ({count / total:.0%})" if total else f"{count} of 0"


def loss_clock_lines(c: dict) -> list[str]:
    """The losses' clock margin, as sentences (text and markdown share them)."""
    head = (f"{c['carrying']} of {c['summaries']} games' summaries read carry clock_margin "
            f"({c['no_margin_recorded']} no margin recorded): {c['wins']} wins, {c['losses']} losses")
    if not c["losses"]:
        return [head]
    margin, short = c["loss_margin"], c["loss_turns_short"]
    lanes = ", ".join(f"{lane} {n}" for lane, n in c["best_lane_in_losses"])
    return [head,
            f"losses, our best lane per game ({lanes}): margin median "
            f"{margin['median'] if margin else '-'} (n={margin['n'] if margin else 0}, the losses whose turns "
            f"short is estimable), turns short median {short['median'] if short else '-'}",
            f"losses within 10 turns {share_text(c['losses_within_10'], c['losses'])}, within 20 turns "
            f"{share_text(c['losses_within_20'], c['losses'])}; eliminated "
            f"{share_text(c['losses_eliminated'], c['losses'])}"]


def summary_lines(f: dict) -> list[str]:
    """The clock margin and reach sections of the text."""
    unread = summaries_unread(f)
    if unread:
        return [f"  {unread}"]
    s, clock, reach = f["summaries"], f["clock_margin"], f["reach"]
    out = [f"  clock margin by lane, from each game's last run summary (the run that reached the end; "
           f"{s['read']} of {s['games']} games' summaries read: {summaries_source(s)})",
           f"    {clock['sign']}",
           "    median (p25..p75) over the games where each is defined (n)",
           f"    {'lane':<14}{'carry/games':>12}  {'margin':<18}{'n':>4}  {'turns short':<18}{'n':>4}  progress"]
    for lane in clock["by_lane"]:
        carry = f"{lane['carrying']}/{lane['games']}"
        if not lane["carrying"]:
            why = ("its summaries carry no reading for this lane" if lane["with_clock_margin"]
                   else "no summary read carries clock_margin")
            out.append(f"    {lane['lane']:<14}{carry:>12}  {why}")
            continue
        margin, short = lane["margin"], lane["turns_short"]
        out.append(f"    {lane['lane']:<14}{carry:>12}  {quart_text(margin):<18}{margin['n'] if margin else 0:>4}  "
                   f"{quart_text(short):<18}{short['n'] if short else 0:>4}  {quart_text(lane['progress'], 2)}")
    out.append("  clock margin of the losses (tools/clock_margin.py batch_summary, docs/CLOCK_MARGIN.md):")
    out += [f"    {line}" for line in loss_clock_lines(f["clock_losses"])]
    out.append("  reach (reach_marks, on summaries from a host built at or after ba9c3dd0):")
    if not reach["carrying"]:
        out.append("    no summary carries reach_marks yet")
    else:
        for lane in reach["by_lane"]:
            out.append(f"    {lane['lane']:<14}{reach_line(lane)}")
    return out


def opponent_cells(row: dict, levels: list[int]) -> list[str]:
    return [f"{rec['wins']}/{rec['games']}" if rec["games"] else "-"
            for rec in (row["levels"][str(lv)] for lv in levels)]


def level_by_opponent(o: dict | None, lv: int) -> list[dict]:
    """One level's record against each AI that was played there, most games
    first, or nothing when the level was played against one AI only.

    The level's own line adds unlike opponents together. In the seven days to
    2026-12-24 it read 12/52 at Lv 8 with 23 eliminations in 40 losses: every
    elimination was against `rhai-5` (3/37), and the other AIs had been beaten
    9 times in 15."""
    rows = [{"opponent": row["opponent"], **row["levels"][str(lv)]} for row in (o or {"rows": []})["rows"]
            if row["levels"].get(str(lv), {}).get("games")]
    return sorted(rows, key=lambda row: -row["games"]) if len(rows) > 1 else []


def losses_text(losses: list[list]) -> str:
    return ", ".join(f"{name} {count}" for name, count in losses) or "no losses"


def one_opponent_note(o: dict) -> str | None:
    if o["latest"] is None or o["latest_run"] < ONE_OPPONENT_RUN or len(o["rows"]) < 2:
        return None
    return (f"the newest {o['latest_run']} games are all against {o['latest']}: a change in the win rate by day "
            f"or level is a change of opponent until one row here shows it too")


def opponent_lines(o: dict) -> list[str]:
    """The record by rival AI, as text."""
    width = max([len(row["opponent"]) for row in o["rows"]] + [8]) + 2
    out = ["", "Record by the AI the seat played  (wins/games at each level; the game's own readback)",
           "  " + "rival AI".ljust(width) + "".join(f"Lv {lv}".rjust(9) for lv in o["levels"])
           + "      all  eliminated  days ended"]
    for row in o["rows"]:
        out.append("  " + row["opponent"].ljust(width)
                   + "".join(cell.rjust(9) for cell in opponent_cells(row, o["levels"]))
                   + f"{row['wins']}/{row['games']}".rjust(9) + str(row["eliminated"]).rjust(12)
                   + f"  {row['first']} to {row['last']}")
    note = one_opponent_note(o)
    return out + ([f"  NOTE: {note}"] if note else [])


def text(state: dict) -> str:
    f = state["focus"]
    out = [
        f"CIVVIS live status: {state['source']}, through {state['through']}",
        f"window: {state['window']['means']} ({state['window']['since'] or 'all'}); "
        f"setup: {state['window']['setup']}"
        + (f"; tags {', '.join(state['window']['tags'])}" if state['window']['tags'] else ""),
        f"counted: {state['counting']['games']} games (a game counts once, by its best run); "
        f"{state['counting']['outside_setup']} outside the setup; "
        f"{state['counting']['launches_never_finished']} launches never finished",
        *build_lines(state.get("live_builds")),
        *(screen_lines(state.get("live_screen"), state.get("live_screen_health"))
          if (state.get("live_screen") or state.get("live_screen_health")) else []),
        "",
        "Win rate by level  (par = equal odds, 1 in players; 95% Wilson interval)",
        f"  {'level':<14}{'wins/games':>11}{'rate':>7}{'95%':>11}{'par':>6}  vs par",
    ]
    for rec in state["levels"]:
        out.append(f"  {rec['name']:<14}{rec['wins']:>5}/{rec['games']:<5}{pct(rec['rate']):>7}"
                   f"{interval_text(rec):>11}{pct(rec['par']):>6}  {rec['verdict'] or '-'}")
    if state.get("opponents"):
        out += opponent_lines(state["opponents"])
    rec = f["record"]
    out += ["", f"{f['name']}: {rec['wins']}/{rec['games']} = {pct(rec['rate'])} "
                f"(95% {interval_text(rec)}, par {pct(rec['par'])}, {rec['verdict'] or 'no games'})"]
    if "diplomatic" in f:
        d = f["diplomatic"]
        out.append(f"  Diplomatic victory off: {d['off']['wins']}/{d['off']['games']} = {pct(d['off']['rate'])} "
                   f"(95% {interval_text(d['off'])}); on: {d['on']['wins']}/{d['on']['games']} = "
                   f"{pct(d['on']['rate'])}; setting unknown: {d['unknown']}")
    else:
        out.append("  Diplomatic setting not read (--no-victory-settings)")
    against = level_by_opponent(state.get("opponents"), f["level"])
    if against:
        out.append("  by the AI across the table, and how each was lost (the line above adds these together):")
        for row in against:
            out.append(f"    {row['opponent']:<22} {row['wins']:>3}/{row['games']:<4} {pct(row['rate']):>5}  "
                       f"95% {interval_text(row)}  ({losses_text(row['losses'])})")
    if f.get("by_opponent"):
        out.append("  Rival mods reported by the game")
        for row in f["by_opponent"]:
            out.append(f"    {row['opponents']:<8} Diplomatic {row['diplomatic']:<7} "
                       f"{row['wins']}/{row['games']} = {pct(row['rate'])} (95% {interval_text(row)})  "
                       f"rival Science {row['rival_science']}  eliminated {row['eliminated']}")
    if f.get("stock_races"):
        out.append("  Stock Firaxis games by disabled victories and assigned lane")
        for row in f["stock_races"]:
            disabled, median, lanes = stock_columns(row)
            out.append(f"    off [{disabled}]  {row['wins']}/{row['games']} = {pct(row['rate'])} "
                       f"(95% {interval_text(row)})  rival Science {row['rival_science']}  "
                       f"eliminated {row['eliminated']}  median score / best rival {median}")
            out.append(f"      {lanes}")
    out.append("  by UTC day the game ended:")
    for day in f["by_day"]:
        out.append(f"    {day['day']}  {day['wins']:>3}/{day['games']:<4} {pct(day['rate']):>5}")
    out.append("  by tag family:")
    for name, fam in f["by_family"].items():
        out.append(f"    {name:<22} {fam['wins']:>3}/{fam['games']:<4} {pct(fam['rate']):>5}")
    out.append("  by lane the seat was assigned (wins by the victory that ended the game):")
    for lane in f["by_lane"]:
        how = ", ".join(f"{name} {count}" for name, count in lane["wins_by_victory"]) or "no wins"
        split = ""
        if "diplomatic" in lane:
            d = lane["diplomatic"]
            split = (f"; Diplomatic off {d['off']['wins']}/{d['off']['games']}, "
                     f"on {d['on']['wins']}/{d['on']['games']}")
        out.append(f"    {lane['lane']:<22} {lane['wins']:>3}/{lane['games']:<4} {pct(lane['rate']):>5}  "
                   f"95% {interval_text(lane)}  eliminated {lane['eliminated']}  ({how}{split})")
    out.append("  by civilization in each lane (lanes of one civilization are not split):")
    for lane in f["by_lane"]:
        if len(lane["by_civ"]) < 2:
            continue
        for civ in lane["by_civ"]:
            out.append(f"    {lane['lane'] + ' / ' + civ['civ']:<28} {civ['wins']:>3}/{civ['games']:<4} "
                       f"{pct(civ['rate']):>5}  95% {interval_text(civ)}  eliminated {civ['eliminated']}")
    out.append("  wins by victory: " + (", ".join(f"{name} {count}" for name, count in f["wins_by_victory"]) or "none"))
    losses = sum(count for _, count in f["losses"])
    out.append(f"  losses ({losses}): " + (", ".join(
        f"{name} {count} ({pct(count / losses)})" for name, count in f["losses"]) or "none"))
    out.append("  turn the game ended:")
    for name, p in f["turns"].items():
        out.append(f"    {name:<22} {turns_text(p)}")
    out.append("  our score / best rival's:")
    out.append(f"    {'in wins':<22} {ratio_text(f['score_ratio']['wins'])}")
    out.append(f"    {'in losses':<22} {ratio_text(f['score_ratio']['losses'])}")
    out += summary_lines(f)
    t = state["throughput"]
    out += ["", "Live host throughput (every finished game in the window, any setup)"]
    idle = {day: (share, hours) for day, share, hours in t["idle_by_day"]}
    shown = t["finished_per_day"][-14:]
    if len(shown) < len(t["finished_per_day"]):
        out.append(f"  ({len(t['finished_per_day']) - len(shown)} earlier days in --json)")
    for day, count in shown:
        share = idle.get(day)
        out.append(f"  {day}  {count:>4} finished" + (f"   idle {pct(share[0])} of {share[1]:.1f} h"
                                                       if share else ""))
    out.append(f"  idle share of wall time: {pct(t['idle_share'])} over "
               + (f"{t['span'][0]} to {t['span'][1]}" if t["span"] else "no timed launch")
               + f" ({t['launches_timed']} launches with a recorded duration)")
    g = state.get("genes")
    if g:
        out += ["", "Gene backlog"]
        if "error" in g:
            out.append(f"  {g['error']}")
        else:
            out.append(f"  registry rows: {g['registry_rows']} ("
                       + ", ".join(f"{kind} {count}" for kind, count in g["kinds"].items()) + ")")
            out.append(f"  default on (gene ledger deployment genome): {g['default_on']} ("
                       + ", ".join(f"{kind} {count}" for kind, count in g["default_on_by_kind"].items())
                       + f"); the live seat's default genome, host-only and repair rows included: "
                         f"{g['live_seat_default']}")
            ff = g.get("force_file")
            if ff:
                out.append(f"  deploy/live-force-on.txt: {ff['tags']} tags; {ff['opt_ins_it_adds']} opt-ins it adds, "
                           f"{ff['already_default_on']} already on by default, {ff['held_live_rows_it_restores']} "
                           f"held live rows it restores, {len(ff['unknown'])} not in the registry")
            for lane, lf in (g.get("lane_force") or {}).items():
                out.append(f"  deploy/lane-force-on/{lane}.txt: {lf['tags']} tags for a seat assigned the "
                           f"{lane} lane, on top of the force-on list; {lf['in_force_file']} already in "
                           f"deploy/live-force-on.txt, {lf['already_default_on']} already on by default, "
                           f"{len(lf['unknown'])} not in the registry")
            out.append(f"  opt-in and not armed: {g['opt_in_not_armed']} (neither on by default nor in "
                       f"{g.get('armed_from') or 'any force-on list'})")
            for parent, children in (g.get("cannot_act") or {}).items():
                out.append(f"  ⚠ armed and can never act, because {parent} is off: {', '.join(children)} "
                           f"(python3 tools/silent_genes.py)")
            played = g.get("played")
            if played:
                vs = played.get("vs_force_file")
                forced = played.get("forced")
                effective = played.get("decider_forced")
                lane_forced = played.get("lane_forced")
                lane_words = (f" + {len(lane_forced)} from deploy/lane-force-on/"
                              f"{played.get('victory_target')}.txt" if lane_forced else "")
                out.append(f"  armed set the newest recorded game played ({played['tag']}, {played['utc']}): "
                           f"{len(forced) if isinstance(forced, list) else 'no'} tags forced at launch{lane_words} "
                           f"({len(effective) if isinstance(effective, list) else '?'} of them not already on), "
                           f"{played.get('decider_treatments') or '?'} treatments in the decider's genome")
                if vs is not None:
                    if not vs["only_in_game"] and not vs["only_in_file"]:
                        out.append("    equals deploy/live-force-on.txt")
                    else:
                        out.append(f"    DIFFERS from deploy/live-force-on.txt: {len(vs['only_in_game'])} only in the "
                                   f"game, {len(vs['only_in_file'])} only in the file. The seat plays a list "
                                   f"the repository does not hold (a host's ~/.civvis-live-force-on)")
                        if vs["only_in_file"]:
                            out.append("    in the file, not played: " + ", ".join(vs["only_in_file"][:10])
                                       + (" ..." if len(vs["only_in_file"]) > 10 else ""))
                        out.append("    (--json lists every tag)")
            else:
                out.append("  armed set the live seat played: not readable here (no run summary with a `forced` "
                           "list on the ledger tree read; --ref or --runs DIR to point at one)")
    return "\n".join(out) + "\n"


def summary_markdown(f: dict) -> list[str]:
    """The clock margin and reach sections of the markdown."""
    unread = summaries_unread(f)
    if unread:
        return ["", unread[0].upper() + unread[1:] + "."]
    s, clock, reach = f["summaries"], f["clock_margin"], f["reach"]
    out = ["", f"**{f['name']} clock margin by lane**, from each game's last run summary (the run that reached "
               f"the end; {s['read']} of {s['games']} games' summaries read: {summaries_source(s)}). "
               f"{clock['sign'][0].upper() + clock['sign'][1:]}. Median (p25..p75) over the games where each "
               f"is defined:", "",
           "| lane | carry / games | margin | n | turns short | n | progress |", "|---|---:|---:|---:|---:|---:|---:|"]
    for lane in clock["by_lane"]:
        margin, short = lane["margin"], lane["turns_short"]
        out.append(f"| {lane['lane']} | {lane['carrying']} / {lane['games']} | {quart_text(margin)} | "
                   f"{margin['n'] if margin else 0} | {quart_text(short)} | {short['n'] if short else 0} | "
                   f"{quart_text(lane['progress'], 2)} |")
    lines = loss_clock_lines(f["clock_losses"])
    out += ["", f"**{f['name']} clock margin of the losses** (`tools/clock_margin.py` `batch_summary`, "
                f"`docs/CLOCK_MARGIN.md`): " + "; ".join(lines) + "."]
    if not reach["carrying"]:
        out += ["", "Reach (`reach_marks`): no summary carries reach_marks yet."]
        return out
    out += ["", "**Reach** (`reach_marks`), median (p25..p75):", "",
            f"| lane | games carrying | rivals met at t{REACH_MET_AT} | rival cities seen at t{REACH_SEEN_AT}, "
            f"share of the public total (n; without a total) | founded-religion games with no own city "
            f"following at t{REACH_FAITH_AT} |",
            "|---|---:|---:|---:|---:|"]
    for lane in reach["by_lane"]:
        met, share = lane["rivals_met_t100"], lane["rival_cities_seen_share_t125"]
        out.append(f"| {lane['lane']} | {lane['carrying']} | {quart_text(met)} | "
                   f"{quart_text(share, percent=True)} ({share['n'] if share else 0}; "
                   f"{lane['t125_without_public_total']}) | {lane['own_cities_left_religion_t100']} of "
                   f"{lane['founded_t100']} |")
    return out


def markdown(state: dict) -> str:
    f = state["focus"]
    out = [
        f"**CIVVIS live status**, {state['source']}, through {state['through']}. "
        f"Window: {state['window']['means']} ({state['window']['since'] or 'all'}); "
        f"setup: {state['window']['setup']}"
        + (f"; tags {', '.join(state['window']['tags'])}" if state['window']['tags'] else "")
        + f". {state['counting']['games']} games, each counted once by its best run.",
        "",
        "| level | wins / games | rate | 95% | par | vs par |",
        "|---|---:|---:|---:|---:|---|",
    ]
    for rec in state["levels"]:
        out.append(f"| {rec['name']} | {rec['wins']} / {rec['games']} | {pct(rec['rate'])} | "
                   f"{interval_text(rec)} | {pct(rec['par'])} | {rec['verdict'] or '-'} |")
    if state.get("opponents"):
        o = state["opponents"]
        out += ["", "| rival AI | " + " | ".join(f"Lv {lv}" for lv in o["levels"]) + " | all | eliminated | days ended |",
                "|---|" + "---:|" * (len(o["levels"]) + 2) + "---|"]
        for row in o["rows"]:
            out.append(f"| {row['opponent']} | " + " | ".join(opponent_cells(row, o["levels"]))
                       + f" | {row['wins']}/{row['games']} | {row['eliminated']} | {row['first']} to {row['last']} |")
        note = one_opponent_note(o)
        if note:
            out += ["", f"**Note:** {note}."]
    against = level_by_opponent(state.get("opponents"), f["level"])
    if against:
        out += ["", f"**{f['name']}** by the AI across the table:", "",
                "| rival AI | wins / games | rate | 95% | how it was lost |", "|---|---:|---:|---:|---|"]
        for row in against:
            out.append(f"| {row['opponent']} | {row['wins']} / {row['games']} | {pct(row['rate'])} | "
                       f"{interval_text(row)} | {losses_text(row['losses'])} |")
    out += ["", f"**{f['name']}** by UTC day the game ended:", "", "| day | wins / games | rate |", "|---|---:|---:|"]
    for day in f["by_day"]:
        out.append(f"| {day['day']} | {day['wins']} / {day['games']} | {pct(day['rate'])} |")
    if "diplomatic" in f:
        d = f["diplomatic"]
        out += ["", f"Diplomatic victory off: {d['off']['wins']} / {d['off']['games']} ({pct(d['off']['rate'])}); "
                    f"on: {d['on']['wins']} / {d['on']['games']} ({pct(d['on']['rate'])}); unknown: {d['unknown']}."]
    if f.get("by_opponent"):
        out += ["", "| rival mods reported | Diplomatic | wins / games | rate | 95% | rival Science | eliminated |",
                "|---|---|---:|---:|---:|---:|---:|"]
        for row in f["by_opponent"]:
            out.append(f"| {row['opponents']} | {row['diplomatic']} | {row['wins']} / {row['games']} | "
                       f"{pct(row['rate'])} | {interval_text(row)} | {row['rival_science']} | {row['eliminated']} |")
    if f.get("stock_races"):
        out += ["", "**Stock Firaxis games** by disabled victories and assigned lane", "",
                "| victories off | wins / games | rate | 95% | rival Science | eliminated | "
                "median score / best rival | wins / games by lane |",
                "|---|---:|---:|---:|---:|---:|---:|---|"]
        for row in f["stock_races"]:
            disabled, median, lanes = stock_columns(row)
            out.append(f"| {disabled} | {row['wins']} / {row['games']} | {pct(row['rate'])} | "
                       f"{interval_text(row)} | {row['rival_science']} | {row['eliminated']} | {median} | {lanes} |")
    out += ["", f"**{f['name']}** by the lane the seat was assigned:", "",
            "| lane | wins / games | rate | 95% | eliminated | wins by victory |", "|---|---:|---:|---:|---:|---|"]
    for lane in f["by_lane"]:
        how = ", ".join(f"{name} {count}" for name, count in lane["wins_by_victory"]) or "none"
        out.append(f"| {lane['lane']} | {lane['wins']} / {lane['games']} | {pct(lane['rate'])} | "
                   f"{interval_text(lane)} | {lane['eliminated']} | {how} |")
    civ_rows = [(lane["lane"], civ) for lane in f["by_lane"] if len(lane["by_civ"]) > 1 for civ in lane["by_civ"]]
    if civ_rows:
        out += ["", "| lane | civilization | wins / games | rate | 95% | eliminated |", "|---|---|---:|---:|---:|---:|"]
        for lane, civ in civ_rows:
            out.append(f"| {lane} | {civ['civ']} | {civ['wins']} / {civ['games']} | {pct(civ['rate'])} | "
                       f"{interval_text(civ)} | {civ['eliminated']} |")
    losses = sum(count for _, count in f["losses"])
    out += ["", f"{f['name']} losses ({losses}): "
            + ", ".join(f"{name} {count} ({pct(count / losses)})" for name, count in f["losses"]) + ". Wins: "
            + (", ".join(f"{name} {count}" for name, count in f["wins_by_victory"]) or "none") + "."]
    out += ["", "| turn the game ended | n | p10 | p25 | median | p75 | p90 |", "|---|---:|---:|---:|---:|---:|---:|"]
    for name, p in f["turns"].items():
        if p:
            out.append(f"| {name} | {p['n']} | {p['p10']:.0f} | {p['p25']:.0f} | {p['p50']:.0f} | "
                       f"{p['p75']:.0f} | {p['p90']:.0f} |")
    ratio = f["score_ratio"]
    medians = [f"{ratio[side]['p50']:.2f} in {side}" for side in ("wins", "losses") if ratio[side]]
    if medians:
        out += ["", "Our score / best rival's, median: " + ", ".join(medians) + "."]
    out += summary_markdown(f)
    t = state["throughput"]
    per_day = ", ".join(f"{day[5:]} {count}" for day, count in t["finished_per_day"])
    out += ["", f"Finished games per UTC day: {per_day}. Idle share of wall time: {pct(t['idle_share'])}."]
    g = state.get("genes")
    if g and "error" not in g:
        ff = g.get("force_file") or {}
        out += ["", f"Genes: {g['registry_rows']} registry rows, {g['default_on']} on by default, "
                    f"{ff.get('tags', '?')} tags in `deploy/live-force-on.txt` ({ff.get('opt_ins_it_adds', '?')} "
                    f"opt-ins it adds), {g['opt_in_not_armed']} opt-ins not armed."]
    return "\n".join(out) + "\n"


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    source = parser.add_mutually_exclusive_group()
    source.add_argument("--ledger", metavar="PATH", help="read this results.jsonl (`-` for stdin) instead of fetching")
    source.add_argument("--ref", metavar="REF", help="read REF:results.jsonl without fetching "
                                                     "(e.g. refs/remotes/origin/ledger)")
    parser.add_argument("--repo", default=str(REPO), help="the clone to fetch into and read refs from")
    parser.add_argument("--fetch-timeout", type=float, default=600.0, metavar="SECONDS")
    parser.add_argument("--since", default="", metavar="YYYY-MM-DD",
                        help=f"games launched on or after this UTC day; `all` for every game "
                             f"(default: the last {DEFAULT_DAYS} UTC days of the ledger)")
    parser.add_argument("--tag", action="append", default=[], metavar="PREFIX",
                        help="only games whose tag starts with PREFIX (repeatable): civvis-t8-")
    parser.add_argument("--any-setup", action="store_true",
                        help="count every game, not only 1 CIVVIS + 5 AI on 6P Continents")
    parser.add_argument("--level", default=DEFAULT_LEVEL, choices=RUNGS,
                        help="the level the detail sections read (default: deity)")
    parser.add_argument("--victory-settings", action=argparse.BooleanOptionalAction, default=True,
                        help="split the level by rival mods and Diplomatic victory, and stock games by all six "
                             "victory switches from each recorded seat (summary first, event log if needed; default)")
    parser.add_argument("--runs", metavar="DIR", help="a local runs directory (runs/<tag>/summary.json, "
                                                      "`live_ledger.py pull` layout) to read before the ledger tree")
    parser.add_argument("--summaries", type=int, default=SUMMARY_LIMIT, metavar="N",
                        help=f"read the run summaries (clock margin, reach) of at most the level's newest N games "
                             f"off the ledger tree (default {SUMMARY_LIMIT}; 0: none). --runs DIR is read whole")
    parser.add_argument("--raw-summaries", type=int, default=RAW_SUMMARY_LIMIT, metavar="N",
                        help=f"without a ledger tree (--ledger FILE, or the ledger read off GitHub's raw "
                             f"address), fetch the run summaries of at most the level's newest N games from "
                             f"the raw address (default {RAW_SUMMARY_LIMIT}, {RAW_DEADLINE:.0f} s at most; 0: none)")
    parser.add_argument("--no-genes", action="store_true", help="leave out the gene backlog")
    parser.add_argument("--no-screen-health", action="store_true",
                        help="leave out inline live-screen slot and scoreboard freshness health")
    output = parser.add_mutually_exclusive_group()
    output.add_argument("--json", action="store_true")
    output.add_argument("--markdown", action="store_true")
    args = parser.parse_args(argv)

    since = args.since
    if since == "all":
        since = None
    elif since and not re.fullmatch(r"\d{4}-\d{2}-\d{2}", since):
        parser.error("--since takes YYYY-MM-DD or all")
    rows, origin = load(args)
    repo = Path(args.repo)
    runs_dir = Path(args.runs).expanduser() if args.runs else None
    focus_level = RUNGS.index(args.level) + 1
    settings = None
    if args.victory_settings:
        def settings(at, by_key):
            return game_settings(repo, origin["ref"], runs_dir, at, by_key, include_opponents=True)
    genes_section = None
    if not args.no_genes:
        try:
            ledger = json.loads(GENE_LEDGER.read_text(encoding="utf-8")) if GENE_LEDGER.is_file() else {}
            genes_section = gene_backlog(
                GENES_RS.read_text(encoding="utf-8") if GENES_RS.is_file() else None,
                ledger,
                FORCE_FILE.read_text(encoding="utf-8") if FORCE_FILE.is_file() else None,
                played_genome(repo, origin["ref"], runs_dir, rows, online=origin["source"] == RAW_URL),
                {path.stem: path.read_text(encoding="utf-8")
                 for path in sorted(LANE_FORCE_DIR.glob("*.txt"))})
            if not args.json and not args.markdown:  # two seconds of reading source, for the printed page
                import silent_genes  # noqa: PLC0415 - stdlib-only sibling, read lazily

                genes_section["cannot_act"] = silent_genes.silent(silent_genes.armed_tags(REPO))
        except Exception as error:  # noqa: BLE001 - the backlog must not cost the win rates
            genes_section = {"error": f"gene backlog unreadable: {error!r}"}
    tree = origin["ref"] if args.summaries > 0 else None
    read_summaries = None
    raw = max(args.raw_summaries, 0) if origin["ref"] is None else 0
    if runs_dir is not None or tree or raw:
        def read_summaries(at: list[dict]) -> dict:
            try:
                return game_summaries(repo, tree, runs_dir, at, max(args.summaries, 0), raw)
            except Exception as error:  # noqa: BLE001 - the summaries must not cost the win rates
                return {"by_key": {}, "source": {"games": len(at), "read": 0,
                                                 "error": f"run summaries unreadable: {error!r}"}}
    read_opponents = None
    if runs_dir is not None or tree:
        def read_opponents(at: list[dict]) -> dict:
            try:
                return game_summaries(repo, tree, runs_dir, at, OPPONENT_LIMIT)
            except Exception:  # noqa: BLE001 - the opponents must not cost the win rates
                return {"by_key": {}}
    screen_health = (
        None
        if args.no_screen_health
        else (lambda: collect_live_screen_health(repo=repo, ref=origin["ref"]))
    )
    state = status(rows, since=since, tags=args.tag, any_setup=args.any_setup, focus_level=focus_level,
                   victory_settings=settings, genes_section=genes_section, source=origin,
                   read_summaries=read_summaries, read_opponents=read_opponents,
                   commits=main_commits(repo) if read_opponents else None,
                   live_screen_health=screen_health)
    if args.json:
        print(json.dumps(state, indent=1, sort_keys=False))
    elif args.markdown:
        print(markdown(state), end="")
    else:
        plays = live_screen.SLOT.is_file()  # this computer plays the games: its own slot and its own reasons
        quiet = quiet_line(rows, dt.datetime.now(dt.timezone.utc), why_quiet() if plays else None,
                           newest_filed(repo, origin["ref"]))
        print("".join(f"{line}\n" for line in [quiet, *(live_screen.check()[1] if plays else [])] if line), end="")
        print(text(state), end="")
    return 0


if __name__ == "__main__":
    sys.exit(main())
