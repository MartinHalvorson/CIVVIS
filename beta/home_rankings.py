#!/usr/bin/env python3
"""The site's two rankings, and the home page's fastest game, read from the
lane's own revision.

    home_rankings.py <source_tree>              print the rankings as JSON
    home_rankings.py <source_tree> <page.html>  write them into the page

The rankings stood on the home page until 2026-11-22, when the operator moved
them to Charts ("move 2 charts on home/ to charts/"): Win Analytics
(`beta/research.html`) carries one empty slot,
`<script type="application/json" id="rankings-data">null</script>`, and
`beta/publish.sh` fills it with what this prints. A home page from before the
move has the same slot and is filled the same way. Two rankings:

- **Winningest civs**: our AI's wins and losses as each civ in the
  verification games against Civilization VI's own AI, best win rate first.
  Only the Lv 8 (Deity) games that began on or after 2026-11-16 count
  (`CIVS_LEVEL`, `CIVS_SINCE`). Read from `results.jsonl` on the `ledger` branch, where
  `tools/civ6_ladder.py publish-run` adds a line as each game finishes, so
  it is the one ranking that is not a property of the lane's revision: both
  lanes show the record as it stood when the site was built.
- **Player strategies**: the Civ AI Agents by published Elo, from
  `data/strategy_elo.json` (written by `strategy_elo`, see `docs/ELO.md`),
  with their handles and tilts from `strategies::ROSTER`, and Civilization
  VI's difficulty rungs in between as the scale's landmarks.

The page once listed the head of the heuristic gene ranking as well. It does
not any more; `GENE_HEURISTIC_RANKING.md` is the place to read that.

It also carried the Tournaments table until 2026-11-21, when the operator gave
tournaments a page of their own between Home and CIVVIS
(`beta/tournaments.html`, `beta/tournaments_page.py`). `tournament_series`
still lives here, because that page, the live mirror's Mode line and a lane
pinned to a home page that still has the card all count the same series.

The home page (`beta/landing.html`) is six videos now, and one of them
follows a record: the fastest game is whichever video leads
`data/performance/fastest_game_videos.json`, the list the Performance page
shows. The page carries a second slot for it,
`<script type="application/json" id="home-videos">null</script>`, which is
filled here too (`videos`), so a new record reaches both pages from its one
line in that file.

The Firaxis Civ 6 AI benchmark — the four win-rate tables Win Analytics opens
on — stood on the home page from 2026-11-24 until 2026-12-13, when it moved
to the bottom of Tournaments (`beta/tournaments.html`). Its record stays in
the `home-benchmark` slot filled here (`benchmark`) with what
`research_page.tournament_rates` works out for Win Analytics, so Tournaments,
Win Analytics, and pinned older home revisions all read the same count.

Over the benchmark, since 2026-11-27, stands ELO Rankings (operator: "put the
elo chart at the top of home/ too, above the benchmarks"). Its record is not
this script's: `beta/elo_page.py` writes ELO Rankings' own into the page's
`elo-data` slot, after this has filled the other two.

The speed timeline that stood over them until 2026-11-24 is CIVVIS
Performance's now (operator: "move the civvis performance timeline thing
from home/ to the civvis performance section"), and `beta/performance_page.py`
writes its figures there.

Nothing here is committed as a copy. The page once kept a hand-synced battle
catalog and it went the way such copies go; this is derived at publish time
from the same files the engine embeds, so it cannot drift from them.

A revision that predates the Elo file (the stable lane is routinely pinned
to an older one) simply gets that ranking as `null`, and the page shows what
it has. So does a clone that has never fetched the `ledger` branch.
"""

from __future__ import annotations

import hashlib
import json
import os
import pathlib
import re
import subprocess
import sys

import performance_page

#: How many civs the table shows: the ones that have won, best win rate first.
TOP_CIVS = 25

#: The games the civ table counts (operator 2026-11-19: "our winningest civs
#: ranking should be by win %. and just limited to lv 8 games, starting from
#: 11/16"): the ones played at this Civilization VI level, Deity, that began
#: on or after this day. The day is UTC, as every stamp in the ledger is.
CIVS_LEVEL = 8
CIVS_SINCE = "2026-11-16"

#: The verification games' results, one JSON line per recorded run, as the
#: clone last fetched them. The publish workflow's checkout fetches every
#: branch, so the site is built from the record of a few minutes before.
RESULTS_REF = "refs/remotes/origin/ledger:results.jsonl"

#: Games whose result measures no agent of ours, left out of every table that
#: reads `results`: each entry names its games (the `game` of their result
#: lines, so a game reloaded from its autosave goes whole) and why. The
#: first: from #8076 the decider panicked on every live board at war, the
#: seat sent no orders, and Civilization VI played on without it; 2026-12-16
#: every live game on the host that played those builds ended so, a loss
#: our agent never played.
VOID_GAMES = pathlib.Path("data/void_games.json")

#: A recorded run's ending, best first: a game reloaded from its autosave is
#: several runs, and it ended the best way any of them did. The last is a
#: harness or a person stopping the game, which is not a result.
OUTCOMES = ["win", "defeat", "rival_victory", "abandoned", "unfinished"]
LOSSES = {"defeat", "rival_victory", "abandoned"}

#: Civilization VI's victory types under the names its own screens use.
VICTORIES = {
    "VICTORY_TECHNOLOGY": "Science",
    "VICTORY_CULTURE": "Culture",
    "VICTORY_CONQUEST": "Domination",
    "VICTORY_RELIGIOUS": "Religious",
    "VICTORY_DIPLOMATIC": "Diplomatic",
    "VICTORY_SCORE": "Score",
}

#: Civilization VI's own ladder, lowest first: the order pooled rungs are named
#: in, and a rung's place in it is its level number (Settler is Lv 1, Deity
#: Lv 8). `home_rankings_test.py` holds it equal to `strategies::CIV6_RUNGS`.
# Half-width of the 95% interval in standard deviations (`strategies::MARGIN_Z`).
MARGIN_Z = 1.96

CIV6_RUNGS = ["settler", "chieftain", "warlord", "prince", "king", "emperor", "immortal", "deity"]

SLOT = re.compile(
    r'(<script type="application/json" id="rankings-data">)(.*?)(</script>)', re.S
)


def roster(source: pathlib.Path) -> dict[str, dict[str, str]]:
    """`strategies::ROSTER` by id: the handle and tilt a person is shown."""
    path = source / "src" / "strategies.rs"
    if not path.is_file():
        return {}
    rows = re.finditer(
        r'id:\s*"([^"]+)",\s*handle:\s*"([^"]+)",\s*tilt:\s*"([^"]+)"',
        path.read_text(encoding="utf-8"),
    )
    return {m[1]: {"name": m[2], "tilt": m[3]} for m in rows}


def strategies(source: pathlib.Path, published: pathlib.Path = pathlib.Path("data/strategy_elo.json")) -> dict | None:
    """The Player strategies ranking from one published fit: the stock
    game's, or (ELO Rankings) the one with the Diplomatic victory off,
    `data/strategy_elo_no_diplo.json`."""
    path = source / published
    if not path.is_file():
        return None
    published = json.loads(path.read_text(encoding="utf-8"))
    ratings = published.get("ratings") or {}
    names = roster(source)
    rows = []
    for key, rating in ratings.items():
        if key.startswith("civ6:"):
            continue
        shown = names.get(key, {"name": key, "tilt": ""})
        rows.append(
            {
                "kind": "agent",
                "id": key,
                "name": shown["name"],
                "tilt": shown["tilt"],
                "elo": rating["elo"],
                "sd": rating.get("sd", 0.0),
                # The 95% margin of error: the file's own, or 1.96 sd for a
                # file written before `strategy_elo` published one.
                "margin": rating.get("margin95", round(MARGIN_Z * rating.get("sd", 0.0))),
                "games": rating.get("games", 0),
                "wins": rating.get("wins", 0),
                "bound": rating.get("bound", ""),
            }
        )
    # The rungs as a person is shown them: `ladder` is the monotone pooling of
    # the raw fit, and rungs the tables cannot tell apart share one Elo, so
    # they share one row here.
    pooled: dict[float, list[str]] = {}
    for rung, elo in (published.get("ladder") or {}).items():
        pooled.setdefault(elo, []).append(rung)
    for elo, rungs in pooled.items():
        rungs.sort(key=lambda rung: CIV6_RUNGS.index(rung) if rung in CIV6_RUNGS else len(CIV6_RUNGS))
        measured = [ratings.get(f"civ6:{rung}", {}) for rung in rungs]
        bounds = {rating.get("bound", "") for rating in measured}
        rows.append(
            {
                "kind": "rung",
                "name": " · ".join(rung.title() for rung in rungs),
                "levels": [CIV6_RUNGS.index(rung) + 1 for rung in rungs if rung in CIV6_RUNGS],
                "elo": elo,
                # The 95% margin of error, as an agent's row carries it. Rungs
                # sharing a row show the widest of theirs, and the pinned rung
                # has none: it is where the scale is set.
                "margin": max(
                    (
                        rating.get("margin95", round(MARGIN_Z * rating.get("sd", 0.0)))
                        for rating in measured
                    ),
                    default=0,
                ),
                "bound": bounds.pop() if len(bounds) == 1 else "",
            }
        )
    # Strongest first; at a tie the agent stands above the rung it equals.
    rows.sort(key=lambda row: (-row["elo"], row["kind"] != "agent", row["name"]))
    runs = [run for run in published.get("runs") or [] if isinstance(run, dict)]
    return {
        "tables": published.get("tables"),
        "players": published.get("players"),
        "turns": published.get("turns"),
        # Rating runs in the window; their labels begin with the run's date.
        "runs": len(runs),
        "latest_run": (runs[-1].get("run") or "")[:10] if runs else "",
        "rows": rows,
    }


def _results_cache_path(source: pathlib.Path) -> pathlib.Path | None:
    cache_dir = os.environ.get("CIVVIS_FILL_CACHE")
    if not cache_dir:
        return None
    rev = subprocess.run(
        ["git", "-C", str(source), "rev-parse", "--verify", "--quiet", "refs/remotes/origin/ledger"],
        capture_output=True, text=True, check=False,
    )
    if rev.returncode != 0 or not rev.stdout.strip():
        return None
    void_path = source / VOID_GAMES
    void_sig = ""
    try:
        st = void_path.stat()
        void_sig = f"{st.st_size}:{st.st_mtime_ns}"
    except OSError:
        pass
    h = hashlib.sha256(f"{source.resolve()}\0{rev.stdout.strip()}\0{void_sig}".encode("utf-8")).hexdigest()[:16]
    return pathlib.Path(cache_dir) / f"results_{h}.json"


def results(source: pathlib.Path) -> list[dict] | None:
    """The verification games' result lines, less the games `VOID_GAMES`
    names, or `None` when this clone holds no ledger (or its ledger predates
    the results file)."""
    cache_path = _results_cache_path(source)
    if cache_path and cache_path.is_file():
        try:
            cached = json.loads(cache_path.read_text(encoding="utf-8"))
            if isinstance(cached, list):
                return cached or None
        except (OSError, ValueError):
            pass
    try:
        shown = subprocess.run(
            ["git", "-C", str(source), "show", RESULTS_REF], capture_output=True, check=False
        )
    except OSError:
        return None
    if shown.returncode != 0:
        return None
    rows = []
    for line in shown.stdout.decode("utf-8", "replace").splitlines():
        try:
            row = json.loads(line)
        except ValueError:
            continue
        if isinstance(row, dict):
            rows.append(row)
    void = void_games(source)
    rows = [row for row in rows if str(row.get("game") or row.get("tag")) not in void]
    if cache_path:
        try:
            cache_path.parent.mkdir(parents=True, exist_ok=True)
            tmp = cache_path.with_suffix(".tmp")
            tmp.write_text(json.dumps(rows, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")
            tmp.replace(cache_path)
        except OSError:
            pass
    return rows or None


def void_games(source: pathlib.Path) -> frozenset[str]:
    """The games `VOID_GAMES` leaves out of the record, by the `game` of their
    result lines; none when the file is missing or unreadable."""
    try:
        told = json.loads((source / VOID_GAMES).read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return frozenset()
    entries = told.get("voids") if isinstance(told, dict) else None
    return frozenset(
        str(game)
        for entry in entries or []
        if isinstance(entry, dict)
        for game in entry.get("games") or []
    )


def civ_name(civ: str, names: list[str]) -> str:
    """A civ under the engine's own name for it (`data/civs.json`), from the
    host's type: `CIVILIZATION_GRAN_COLOMBIA` is Gran Colombia. Two types do
    not title-case into the name, `CIVILIZATION_OTTOMAN` (Ottomans) and
    `CIVILIZATION_BABYLON_STK` (Babylon); both differ only past the name's
    end, and a type with no such match keeps its plain reading."""
    plain = civ.removeprefix("CIVILIZATION_").replace("_", " ").title()
    if plain in names:
        return plain
    near = [name for name in names if name.startswith(plain) or plain.startswith(name + " ")]
    return near[0] if len(near) == 1 else plain


def level(difficulty: str | None) -> int | None:
    """A difficulty's level number: `DIFFICULTY_DEITY` is 8."""
    rung = (difficulty or "").removeprefix("DIFFICULTY_").lower()
    return CIV6_RUNGS.index(rung) + 1 if rung in CIV6_RUNGS else None


def began(key: str, runs: list[dict]) -> str:
    """The day a game began, `YYYY-MM-DD` in UTC: the stamp in its tag, which
    is when it was launched (`civvis-20261116T050606Z`), and for a tag with
    no stamp the earliest day any of its runs was recorded."""
    m = re.search(r"(\d{4})(\d{2})(\d{2})T\d{6}Z", key)
    if m:
        return f"{m[1]}-{m[2]}-{m[3]}"
    return min((str(row["utc"])[:10] for row in runs if row.get("utc")), default="")


def civ_ranking(
    rows: list[dict],
    names: list[str],
    civ6_level: int | None = CIVS_LEVEL,
    since: str | None = CIVS_SINCE,
    *,
    modded_tags: frozenset[str] = frozenset(),
    tables: dict[str, str | None] | None = None,
    aims: dict[str, str | None] | None = None,
    by_cohort: dict | None = None,
    limit: int | None = TOP_CIVS,
) -> dict | None:
    """Wins and losses per civ over the recorded games, best win rate first.

    Only standard 6-player Continents games against unmodded Firaxis AI played
    at `civ6_level` that began on or after `since` count; `None` for either
    counts every level, or every day. A game counts once, however many runs it
    took, and counts as a win, a loss (a rival's victory, our elimination, or
    a game the harness conceded early), or nothing: a game somebody stopped
    has no result. Ties in win rate go to the civ with more wins, which is the
    same rate over more games.

    With `tables` and `aims`, each run's victories (`research_page.rate_table`)
    and the one it aimed for (`research_page.aimed`) under its tag, a civ has its `par`, the win rate of the games its own were begun
    among (`research_page.cohort`), and the ranking its `spread`: whether the
    civs differ by more than luck. `by_cohort` is then given every civ's games
    and wins in each cohort, by its name.
    """
    games: dict[str, list[dict]] = {}
    for row in rows:
        if civ6_level is not None and level(row.get("difficulty")) != civ6_level:
            continue
        raw_key = row.get("game") or row.get("tag")
        key = re.sub(r"-cont\d+$", "", raw_key) if isinstance(raw_key, str) else raw_key
        if key and row.get("outcome") in OUTCOMES:
            games.setdefault(key, []).append(row)
    civs: dict[str, dict] = {}
    total = {"wins": 0, "losses": 0, "unfinished": 0, "unattributed_wins": 0}
    through = ""
    held: dict[tuple, list[int]] = {}
    owns: dict[str, dict] = {}
    if tables is not None:
        import research_page  # it reads this module
    for key, runs in games.items():
        if since and began(key, runs) < since:
            continue
        if any(
            row.get("rival_mods")
            or row.get("tag") in modded_tags
            or row.get("game") in modded_tags
            or key in modded_tags
            or row.get("mode") == "hotseat"
            or "+" in str(row.get("civ") or "")
            or (isinstance(row.get("players"), int) and not isinstance(row.get("players"), bool) and row["players"] != 6)
            or (isinstance(row.get("map"), str) and row["map"] and row["map"] != "Continents.lua")
            for row in runs
        ):
            continue
        ending = min(runs, key=lambda row: OUTCOMES.index(row["outcome"]))
        outcome = ending["outcome"]
        if outcome == "unfinished":
            total["unfinished"] += 1
            continue
        through = max(through, max(str(row.get("utc") or "")[:10] for row in runs))
        total["wins" if outcome == "win" else "losses"] += 1
        civ = next((row["civ"] for row in runs if row.get("civ")), None)
        if tables is not None:
            table, aim = (next((found[row["tag"]] for row in runs if found.get(row.get("tag"))), None) for found in (tables, aims or {}))
            among = research_page.cohort(table, began(key, runs), aim)
            for tallies in (held, owns.setdefault(civ, {})) if civ else (held,):
                tally = tallies.setdefault(among, [0, 0])
                tally[0] += 1
                tally[1] += outcome == "win"
        if civ is None:
            total["unattributed_wins"] += outcome == "win"
            continue
        tally = civs.setdefault(civ, {"wins": 0, "losses": 0, "won": {}})
        if outcome in LOSSES:
            tally["losses"] += 1
            continue
        tally["wins"] += 1
        won = (level(ending.get("difficulty")) or 0, VICTORIES.get(ending.get("victory"), ""))
        tally["won"][won] = tally["won"].get(won, 0) + 1
    if not total["wins"] + total["losses"]:
        return None
    ranked = []
    for civ, tally in civs.items():
        # Highest level first, then the victory's name: "Lv 8 Culture", and
        # "Lv 5 Diplomatic ×2" for a pairing won more than once.
        won = [
            " ".join(part for part in (f"Lv {lv}" if lv else "", victory) if part)
            + (f" \u00d7{count}" if count > 1 else "")
            for (lv, victory), count in sorted(tally["won"].items(), key=lambda item: (-item[0][0], item[0][1]))
        ]
        ranked.append(
            {
                "civ": civ,
                "name": civ_name(civ, names),
                "wins": tally["wins"],
                "losses": tally["losses"],
                "best": max((lv for lv, _ in tally["won"]), default=0) or None,
                "won": won,
            }
        )
        if tables is not None:
            own = owns[civ]
            expected = sum(n * held[among][1] / held[among][0] for among, (n, _) in own.items())
            ranked[-1]["par"] = round(expected / sum(n for n, _ in own.values()), 4)
    ranked.sort(key=lambda row: (row["wins"] + row["losses"] < 10, -row["wins"] / (row["wins"] + row["losses"]), -row["wins"], row["name"]))
    if by_cohort is not None:
        by_cohort.update({civ_name(civ, names): own for civ, own in owns.items()})
    winners = [row for row in ranked if row["wins"]]
    listed = winners if limit is None else winners[:limit]
    return {
        "level": civ6_level,
        "since": since,
        "games": total["wins"] + total["losses"],
        "wins": total["wins"],
        "unfinished": total["unfinished"],
        "unattributed_wins": total["unattributed_wins"],
        "played": len(ranked),
        "winners": len(winners),
        "through": through or None,
        "rows": listed,
        **({"spread": research_page.spread({civ_name(civ, names): own for civ, own in owns.items()}, held)} if tables is not None else {}),
    }


_MODDED_TAGS_MEMO: dict[tuple[str, str], dict[str, bool]] = {}


def _ledger_rev(source: pathlib.Path) -> str | None:
    rev = subprocess.run(
        ["git", "-C", str(source), "rev-parse", "--verify", "--quiet", "refs/remotes/origin/ledger"],
        capture_output=True, text=True, check=False,
    )
    return rev.stdout.strip() if rev.returncode == 0 and rev.stdout.strip() else None


def _modded_run_tags(source: pathlib.Path, tags: list[str]) -> frozenset[str]:
    """Subset of `tags` whose ledger `summary.json` names `rival_mods`.

    Queries only the requested tags not yet cached (never scanning unrequested
    ledger runs), uses a fast byte pre-filter before `json.loads`, and caches
    results incrementally per `(source, ledger_rev)` in-process and under
    `CIVVIS_FILL_CACHE`. Sets `GIT_NO_LAZY_FETCH=1` so partial developer clones
    do not block over HTTPS; CI's `publish-fetch.sh` pre-fetches every summary
    and strips that variable via its git shim.
    """
    if not tags:
        return frozenset()
    rev = _ledger_rev(source)
    if not rev:
        return frozenset()
    memo_key = (str(source.resolve()), rev)
    checked = _MODDED_TAGS_MEMO.get(memo_key)
    cache_dir = os.environ.get("CIVVIS_FILL_CACHE")
    cache_path = None
    if cache_dir:
        h = hashlib.sha256(f"{memo_key[0]}\0{rev}".encode("utf-8")).hexdigest()[:16]
        cache_path = pathlib.Path(cache_dir) / f"modded_tags_{h}.json"
    if checked is None:
        checked = {}
        if cache_path and cache_path.is_file():
            try:
                cached = json.loads(cache_path.read_text(encoding="utf-8"))
                if isinstance(cached, dict):
                    checked = {str(k): bool(v) for k, v in cached.items()}
            except (OSError, ValueError):
                pass
        _MODDED_TAGS_MEMO[memo_key] = checked
    wanted = sorted({t for t in tags if isinstance(t, str) and t})
    missing = [t for t in wanted if t not in checked]
    if missing:
        try:
            import research_page
        except ImportError:
            return frozenset(t for t in wanted if checked.get(t))
        trees = research_page.run_trees(source)
        to_read = [t for t in missing if t in trees]
        for t in missing:
            if t not in trees:
                checked[t] = False
        if to_read:
            asked = "".join(research_page.SUMMARY_IN_RUN.format(tree=trees[t]) for t in to_read).encode()
            env = {**os.environ, "GIT_NO_LAZY_FETCH": "1"}
            try:
                shown = subprocess.run(
                    ["git", "-C", str(source), "cat-file", "--batch"],
                    input=asked, capture_output=True, check=False, env=env,
                )
            except OSError:
                return frozenset(t for t in wanted if checked.get(t))
            out, at = shown.stdout, 0
            for tag in to_read:
                end = out.find(b"\n", at)
                if end < 0:
                    break
                head = out[at:end].split()
                at = end + 1
                if len(head) != 3 or not head[2].isdigit():
                    checked[tag] = False
                    continue
                size = int(head[2])
                body, at = out[at : at + size], at + size + 1
                is_modded = False
                if b'"rival_mods"' in body and b'"rival_mods": []' not in body and b'"rival_mods":[]' not in body:
                    try:
                        summary = json.loads(body)
                        is_modded = isinstance(summary, dict) and bool(summary.get("rival_mods"))
                    except ValueError:
                        is_modded = False
                checked[tag] = is_modded
        if cache_path:
            try:
                cache_path.parent.mkdir(parents=True, exist_ok=True)
                tmp = cache_path.with_suffix(".tmp")
                tmp.write_text(json.dumps(checked, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")
                tmp.replace(cache_path)
            except OSError:
                pass
    return frozenset(t for t in wanted if checked.get(t))


def civs(source: pathlib.Path, by_cohort: dict | None = None) -> dict | None:
    """The civ table, or `None` when there is no record to draw it from.
    `by_cohort` is given each civ's games and wins in each cohort, the civs
    with no win among them, which the table leaves out.

    The other ranking reads files of the revision being published, which
    CI has already held to their shape. This one reads a branch every
    finished game writes to and nothing tests, from inside the script that
    publishes the whole site. A line it cannot count therefore costs the
    page its civ table, said on stderr, and never costs the site its publish.
    """
    rows = results(source)
    if rows is None:
        return None
    try:
        path = source / "data" / "civs.json"
        names = list(json.loads(path.read_text(encoding="utf-8"))) if path.is_file() else []
        candidate_tags = sorted(
            {
                str(row["tag"])
                for row in rows
                if isinstance(row.get("tag"), str)
                and (CIVS_LEVEL is None or level(row.get("difficulty")) == CIVS_LEVEL)
                and (not CIVS_SINCE or began(game_key(row) or str(row["tag"]), [row]) >= CIVS_SINCE)
            }
        )
        modded_tags = _modded_run_tags(source, candidate_tags)
        import research_page  # it reads this module

        tables, aims = (research_page.summaries(source, candidate_tags, read) for read in (research_page.rate_table, research_page.aimed))
        return civ_ranking(rows, names, modded_tags=modded_tags, tables=tables, aims=aims, by_cohort=by_cohort, limit=None)
    except Exception as error:  # noqa: BLE001 - see above
        print(f"home_rankings: the ledger's results could not be ranked ({error!r}); no civ table", file=sys.stderr)
        return None


def game_key(row: dict) -> str | None:
    """The game a run belongs to: its root tag, without a `-contN` resume."""
    key = row.get("game") or row.get("tag")
    return re.sub(r"-cont\d+$", "", key) if isinstance(key, str) else None


def when(tag: str) -> str:
    """A run tag's start as `YYYY-MM-DD HH:MMZ`: `civvis-20261119T184500Z`."""
    m = re.search(r"(\d{4})(\d{2})(\d{2})T(\d{2})(\d{2})\d{2}Z", tag)
    return f"{m[1]}-{m[2]}-{m[3]} {m[4]}:{m[5]}Z" if m else tag


def played_with(said: dict, victories: dict, *, strict: bool = False) -> bool:
    """Whether a game was played with the victory switches a definition names
    (`victories`, `{"religious": false}`), as its run summary says them
    (`said`, `research_page.victories`). A switch the summary does not
    report is on: every victory is, unless the game was set up without it,
    and every game was before the first with one off."""
    if strict:
        return all(said.get(victory) is bool(on) for victory, on in victories.items())
    return all((said.get(victory) is not False) == bool(on) for victory, on in victories.items())


def tournament_series(rows: list[dict], tournaments: list[dict], detail: bool = False,
                      switches=lambda tags: {}, *, enforce_victories: bool = True) -> list[dict] | None:
    """Each tournament's series: consecutive blocks of `series_size` finished games.

    A tournament counts every game whose tag sorts at or after its `start` (and
    before its `end`, if it has one) and whose result line matches every `match`
    field (difficulty, players, map). A definition that names `victories`
    counts only the games played with those switches (`played_with`), which a
    result line does not say and the game's run summary does: `switches`
    answers each run's (`research_page.victories_of`), asked of the run a game
    ended in and, where that one has no summary, of its first. Without it every
    switch reads as on. A series has an end once it holds
    `series_size` games, or once its definition's `end` closes it short.
    A game counts once, by its best run (`OUTCOMES`); a game whose every run is
    `unfinished` (a launch that never reached a board) is not a game. Each series is a
    tournament with its own number (`id`), counted from 1 in the order the
    series began across every definition; the live mirror's Mode reads
    "Tournament <id>: <wins>-<losses>" from the same count. Newest first.

    A definition's `categories` are definitions of their own, of games played
    under its tags and told apart by their switches (operator 2026-11-27: "add
    a third category to the tournament for lv 8 deity no diplo no religion":
    the benchmark's conductor plays them and tags them as the benchmark's, so
    the benchmark names the Religious victory on and its category names it
    off). A category is no tournament: its series carries its place in its
    definition's `categories` (`category`, `None` on a tournament's), has no
    number (`id` is `None`) and is listed after every tournament's series, so
    the numbers and the newest tournament are the same with or without it. It
    sits inside its definition so that a reader walking the list of
    definitions finds no new one.

    An `indefinite` definition is one series that never fills (operator
    2026-11-22: "please add an indefinite tourney - whenever we have no other
    tourney, we run lv 6, lv 7, lv 8 (x 2) games"): its `size` is `None` and
    its `end` only bounds the tags it counts. A tournament played between its
    games (a tag past that `end`) pauses it, it does not close it.

    With `detail` each series also carries what the Tournaments page
    (`beta/tournaments_page.py`) draws beyond the table: the place of its
    definition in the list (`definition`) and its games in the order they were
    played (`played`, each a game's tag and the result line of its best run).
    The home page's table never asks for it.
    """
    defined = [(place, None, spec) for place, spec in enumerate(tournaments)]
    defined += [(place, number, category) for place, spec in enumerate(tournaments)
                for number, category in enumerate(spec.get("categories") or []) if isinstance(category, dict)]
    held = []
    for _, _, spec in defined:
        start = str(spec.get("start") or "")
        end = str(spec.get("end") or "")
        prefix = str(spec.get("prefix") or "")
        included = set(spec.get("include_games") or ())
        match = spec.get("match") or {}
        games: dict[str, list[dict]] = {}
        for row in rows:
            key = game_key(row)
            if (key and (key in included or (key >= start and (not end or key < end)
                                              and key.startswith(prefix)))
                    and row.get("outcome") in OUTCOMES
                    and all(row.get(field) == value for field, value in match.items())):
                games.setdefault(key, []).append(row)
        finished = []
        for key in sorted(games):
            ending = min(games[key], key=lambda row: OUTCOMES.index(row["outcome"]))
            if ending["outcome"] != "unfinished":
                finished.append((key, ending))
        held.append(finished)
    # The switches of every game a definition naming them holds, read in one
    # pass.
    asked = sorted({tag for (_, _, spec), finished in zip(defined, held)
                    if enforce_victories and spec.get("victories")
                    for key, ending in finished for tag in (ending.get("tag") or key, key)})
    said = switches(asked) if asked else {}
    out = []
    for (place, category, spec), finished in zip(defined, held):
        indefinite = bool(spec.get("indefinite"))
        size = None if indefinite else int(spec.get("series_size") or 10)
        end = str(spec.get("end") or "")
        if enforce_victories and spec.get("victories"):
            finished = [(key, ending) for key, ending in finished if played_with(
                said.get(ending.get("tag") or key, said.get(key)) or {}, spec["victories"],
                strict=bool(spec.get("strict_victories")))]
        blocks = [0] if indefinite and finished else list(range(0, len(finished), size or 1))
        for number, first in enumerate(blocks, 1):
            block = finished[first:] if indefinite else finished[first:first + size]
            wins = sum(1 for _, ending in block if ending["outcome"] == "win")
            last = max(str(ending.get("utc") or "") for _, ending in block)
            # A definition closed by its `end` closes its last series too, full
            # or not (the operator restarted the tournament), once a game past
            # that end has been played after the series' last one. An `end`
            # that is a tag prefix another table owns (`civvis-t`) closes
            # nothing on its own: the games played after that table still
            # sort before it and form the next series.
            closed = not indefinite and (len(block) == size or bool(
                end and first == blocks[-1] and any(
                    (game_key(row) or "") >= end and str(row.get("utc") or "") > last
                    for row in rows)))
            out.append({
                "tournament": spec.get("name") or "",
                "series": number,
                "start": when(block[0][0]),
                "end": (last[:16].replace("T", " ") + "Z") if closed and last else None,
                "games": len(block),
                "size": size,
                "wins": wins,
                "losses": len(block) - wins,
                "conditions": spec.get("conditions") or "",
                # The operator's word on the definition (Tournament 2 scrapped,
                # operator 2026-11-20), the same on each of its series.
                "note": spec.get("note") or "",
                "category": category,
                **({"definition": place, "played": block} if detail else {}),
            })
    if not out:
        return None
    out.sort(key=lambda row: (row["start"], row["tournament"]))
    begun = [row for row in out if row["category"] is None]
    for number, row in enumerate(begun, 1):
        row["id"] = number
    for row in out:
        row.setdefault("id", None)
    out.reverse()
    out.sort(key=lambda row: row["category"] is not None)
    return out


def tournaments(source: pathlib.Path) -> list[dict] | None:
    """The Tournaments table, or `None` without definitions or a ledger.

    Like the civ table it reads the ledger branch, so a line it cannot count
    costs the page this table, said on stderr, never the site its publish.
    """
    path = source / "data" / "tournaments.json"
    if not path.is_file():
        return None
    rows = results(source)
    if rows is None:
        return None
    # Read here and not at the top of the file: that module reads this one.
    import research_page

    try:
        specs = json.loads(path.read_text(encoding="utf-8")).get("tournaments") or []
        return tournament_series(rows, specs, switches=lambda tags: research_page.victories_of(source, tags))
    except Exception as error:  # noqa: BLE001 - see above
        print(f"home_rankings: the tournaments could not be read ({error!r}); no tournament table", file=sys.stderr)
        return None


def rankings(source: pathlib.Path) -> dict:
    return {"civs": civs(source), "strategies": strategies(source), "tournaments": tournaments(source)}


#: The home page's Tournaments card as pages up to 2026-11-21 carried it. The
#: table lives on the Tournaments page now (`beta/tournaments.html`, filled by
#: `beta/tournaments_page.py`), and only a page that still has the card is
#: sent its rows: a lane pinned to an older revision keeps the table it shows.
TOURNAMENTS_CARD = 'id="rank-tournaments"'


def for_page(page: str, data: dict) -> dict:
    """The rankings this page has a place for."""
    if TOURNAMENTS_CARD in page:
        return data
    return {key: value for key, value in data.items() if key != "tournaments"}


#: The home page's own slot: the videos of its six that follow a record.
VIDEOS_SLOT = re.compile(
    r'(<script type="application/json" id="home-videos">)(.*?)(</script>)', re.S
)


def videos(source: pathlib.Path) -> dict | None:
    """The home page's videos that follow a record: `fastest`, the fastest
    game on video, which is the record the Performance page leads with
    (`performance_page.videos`, fewest seconds first). With it the game the
    record played, when its line in the list says (`setup`, "4P Tennis Ball,
    Online"): the tile's second line (operator 2026-11-24: "first video can
    be "Fastest recorded CIVVIS self-play game" subtitle 4P Tennis Ball,
    Online"). And the record's time, short, for the end of the tile's
    title (operator 2026-11-25: "throw a time on fastest recorded civvis
    game home/.:: <6s"): `short`, "<6s" for a game the list says was played
    "under 6 seconds", "9s" for one in 9. `None` when the revision has no
    list of records or the list has no video."""
    try:
        listed = json.loads((source / performance_page.VIDEOS).read_text(encoding="utf-8"))["videos"]
    except (OSError, ValueError, KeyError, TypeError):
        return None
    records = performance_page.videos(listed)
    if not records:
        return None
    fastest = {key: records[0][key] for key in ("id", "title", "time")}
    fastest["short"] = ("<" if fastest["time"].startswith("under ") else "") + f"{records[0]['seconds']:g}s"
    for entry in listed:
        if isinstance(entry, dict) and entry.get("setup") and str(entry.get("video") or "").endswith("v=" + fastest["id"]):
            fastest["setup"] = str(entry["setup"])
    return {"fastest": fastest}


#: The home page's slot for the Firaxis Civ 6 AI benchmark, over its videos.
BENCHMARK_SLOT = re.compile(
    r'(<script type="application/json" id="home-benchmark">)(.*?)(</script>)', re.S
)


def _fill_cache_key(source: pathlib.Path, name: str) -> pathlib.Path | None:
    cache_dir = os.environ.get("CIVVIS_FILL_CACHE")
    if not cache_dir:
        return None
    parts = [str(source.resolve())]
    try:
        rev = subprocess.run(
            ["git", "-C", str(source), "rev-parse", "--verify", RESULTS_REF.split(":", 1)[0]],
            capture_output=True, text=True, check=False, timeout=5,
        )
        parts.append(rev.stdout.strip() if rev.returncode == 0 else "no-ledger")
    except (OSError, subprocess.TimeoutExpired):
        parts.append("no-ledger")
    for rel in (pathlib.Path("data/tournaments.json"), pathlib.Path("data/strategy_elo.json"), VOID_GAMES):
        p = source / rel
        if p.is_file():
            st = p.stat()
            parts.append(f"{rel}:{st.st_size}:{st.st_mtime_ns}")
    digest = hashlib.sha256("\0".join(parts).encode("utf-8")).hexdigest()[:16]
    return pathlib.Path(cache_dir) / f"{name}_{digest}.json"


def benchmark(source: pathlib.Path) -> dict | None:
    """The Firaxis Civ 6 AI benchmark as the home page shows it: the record
    Win Analytics is given as `tournament_rates` (CIVVIS's win rate at each
    level over the tournaments' games, with the Diplomatic victory allowed,
    with it off, and at Deity with the Religious victory off as well), and
    with it the levels' names (`rungs`: `8` is Deity), which that page has
    from its level picker and this one has nowhere else. `None` when the
    run ledger or the tournaments cannot be read."""
    cache_path = _fill_cache_key(source, "home_benchmark")
    if cache_path and cache_path.is_file():
        try:
            return json.loads(cache_path.read_text(encoding="utf-8"))
        except (OSError, ValueError):
            pass
    # Read here and not at the top of the file: that module reads this one.
    import research_page

    rates = research_page.tournament_rates(source, results(source))
    out = {**rates, "rungs": {str(level): CIV6_RUNGS[level - 1].title() for level in research_page.RATE_LEVELS}} if rates else None
    if cache_path:
        try:
            cache_path.parent.mkdir(parents=True, exist_ok=True)
            tmp = cache_path.with_suffix(".tmp")
            tmp.write_text(json.dumps(out, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")
            tmp.replace(cache_path)
        except OSError:
            pass
    return out


#: Tournaments' slot for our win rate against each AI mod, under the
#: Firaxis benchmark.
MOD_BENCHMARK_SLOT = re.compile(
    r'(<script type="application/json" id="mod-benchmark">)(.*?)(</script>)', re.S
)


def mod_benchmark(source: pathlib.Path, rows: list[dict] | None = None) -> dict | None:
    """Our seat's win rate at each level against each AI mod the ELO Rankings
    rate, as Tournaments shows it under the Firaxis benchmark (operator
    2026-12-15: "please make sure you are updating the website civvis.ai
    wins tables with your elo results as well as the elo stuff"). The games
    are the ones the ELO Rankings read for the mods' rows
    (`elo_page.mod_games`: T12, one rated mod at the table, the category its
    run summary gives), and each mod's record is the benchmark's four tables
    (`research_page.win_rates`) over its own games alone, so no mod's games
    move another's rate or the Firaxis benchmark's. `mods` lists them in the
    ELO Rankings' order (`elo_page.MODS`), each with its name there, and
    leaves out a mod with no game; `rungs` names the levels. `None` without
    a game against a mod, or when the ledger or the tournaments cannot be
    read."""
    # Read here and not at the top of the file: both modules read this one.
    import elo_page
    import research_page

    try:
        rows = results(source) if rows is None else rows
        if not rows:
            return None
        specs = json.loads((source / research_page.TOURNAMENTS).read_text(encoding="utf-8")).get("tournaments") or []
        bench_mods = [g for g in (elo_page.benchmark_games(source, rows) or []) if g.get("mod")]
        games = [*bench_mods, *elo_page.mod_games(source, rows, specs)]
    except (OSError, ValueError, KeyError, TypeError, AttributeError) as error:
        print(f"home_rankings: no win rates against the AI mods ({error})", file=sys.stderr)
        return None
    mods = []
    for mod, name in elo_page.MODS.items():
        rates = research_page.win_rates(
            [(game["at"], game["level"], game["won"], game["table"]) for game in games if game.get("mod") == mod]
        )
        if rates:
            mods.append({"mod": mod, "name": name, **rates})
    if not mods:
        return None
    return {
        "games": sum(entry["games"] for entry in mods),
        "to": max(entry["to"] for entry in mods),
        "mods": mods,
        "rungs": {str(level): CIV6_RUNGS[level - 1].title() for level in research_page.RATE_LEVELS},
    }


def fill(page: str, data: dict | None, slot: re.Pattern[str] = SLOT) -> str | None:
    """The page with its slot filled, or `None` when it has no slot."""
    # `<` is escaped so no name or sentence can close the script element.
    text = json.dumps(data, ensure_ascii=False, separators=(",", ":")).replace("<", "\\u003c")
    filled, count = slot.subn(lambda m: m[1] + text + m[3], page, count=1)
    return filled if count else None


def main(argv: list[str]) -> int:
    if len(argv) not in (2, 3):
        print(__doc__, file=sys.stderr)
        return 2
    source = pathlib.Path(argv[1])
    if len(argv) == 2:
        json.dump(rankings(source), sys.stdout, ensure_ascii=False, indent=2)
        print()
        return 0
    page = pathlib.Path(argv[2])
    text = page.read_text(encoding="utf-8")
    shown = []
    # The rankings, on the page that has their slot: Win Analytics, or a
    # home page from before they moved there. They are not read for a page
    # with no place for them.
    if SLOT.search(text):
        data = for_page(text, rankings(source))
        text = fill(text, data)
        shown += [name for name, value in data.items() if value] or ["no rankings"]
    # The home page's fastest game, on the page that has its slot.
    if VIDEOS_SLOT.search(text):
        records = videos(source)
        text = fill(text, records, VIDEOS_SLOT)
        shown.append("the fastest game's video" if records else "no video")
    # The home page's Firaxis Civ 6 AI benchmark, on the page that has its
    # slot.
    if BENCHMARK_SLOT.search(text):
        rates = benchmark(source)
        text = fill(text, rates, BENCHMARK_SLOT)
        shown.append("the Firaxis AI benchmark" if rates else "no Firaxis AI benchmark")
    # Under it on Tournaments, our win rate against each AI mod, on the page
    # that has its slot.
    if MOD_BENCHMARK_SLOT.search(text):
        mods = mod_benchmark(source)
        text = fill(text, mods, MOD_BENCHMARK_SLOT)
        shown.append("the AI mods' win rates" if mods else "no AI mod win rates")
    if not shown:
        # A page with none of the slots: nothing to fill.
        print(f"home_rankings: {page} has no rankings slot and no videos slot; left as it is", file=sys.stderr)
        return 0
    page.write_text(text, encoding="utf-8")
    print(f"home_rankings: wrote {', '.join(shown)} into {page}", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
