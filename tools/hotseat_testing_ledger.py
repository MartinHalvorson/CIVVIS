#!/usr/bin/env python3
"""The automated testing record: finished unattended Civilization VI Hot Seat
tables (CIVVIS AI, Firaxis AI and/or rival AI mods with no person playing)
and Firaxis self-play games (Firaxis's own AI in every seat), one line each
on the `ledger` branch. The website counts the tables as "Firaxis Hotseat
Testing" and the self-play games as "Firaxis self-play"
(`beta/general_page.py`).

    hotseat_testing_ledger.py record <run_dir> [--dry-run]
    hotseat_testing_ledger.py list

**The record** is `hotseat_testing.jsonl` at the root of the `ledger` branch,
beside `results.jsonl` (single-seat Firaxis Benchmarking) and `people.jsonl`
(human & centaur games). It uses the same GitHub contents API (`gh api`)
pattern as `tools/people_elo.py`: one compact JSONL file updated directly on
the branch tip without downloading gigabytes of ledger run blobs, with
compare-and-swap retries when two hosts finish at once.

What is recorded:
- Unattended hotseat games launched by `tools/civ6_hotseat.py`
  (`--civvis-seats` / `--self-play`) that reached a real ending (`victory`,
  `defeat`, or `time`) with no setup fault.
- Firaxis self-play games played by `tools/civ6_play.py --firaxis-self-play`:
  Civilization VI itself with the game's own AI in every seat, the measure of
  what self-play could do before CIVVIS (operator, 2026-12-20: "Firaxis
  self-play should represent the previous potential speed/ability of
  self-play games within firaxis. say like 6 firaxis ais competing in a
  hotseat game or whatever"). Its line has no CIVVIS seat and carries how
  long the game took (`firaxis_self_play_row`). These games count toward
  play time. Only verified free-for-alls with both CIVVIS and computer
  opponents can enter the leaderboard from this file (`beta/elo_page.py`).

For a free-for-all, the record keeps the independent team IDs the seats
reported. Compare the requested rivals (`rival_mods`), the game reading
(`rival_mods_active`) and the known AI mods found in the local saves
(`rival_mods_in_saves`). Count only an explicit `rival_mods_match_saves`
of true for a match corroborated by saves. Absent evidence stays unknown.

What is NOT recorded:
- Any game a person sat at (`person` / `person_seat` present), or an
  unattended continuation resumed from a person's game (centaur game —
  those belong on `people.jsonl` / Dev Playtesting).
- `--auto-human` test stub runs, aborted runs with no `result`, or runs that
  stopped on `setup_fault`.
"""

from __future__ import annotations

import argparse
import base64
import json
import re
import sys
from datetime import datetime
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parent
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))

import civ6_env  # noqa: E402
import people_elo  # noqa: E402
from civ6_control import rival_mods  # noqa: E402

#: The branch the record lives on (`civ6_ladder.LEDGER_BRANCH`).
LEDGER_BRANCH = people_elo.LEDGER_BRANCH
#: Automated hotseat testing record at the root of the ledger branch.
HOTSEAT_TESTING_PATH = "hotseat_testing.jsonl"
#: Result kinds that constitute a finished game.
FINISHED_KINDS = ("victory", "defeat", "time")
#: Civilization VI difficulty names in rung order (Lv 1 Settler .. Lv 8 Deity).
DIFFICULTY_RUNGS = (
    "DIFFICULTY_SETTLER", "DIFFICULTY_CHIEFTAIN", "DIFFICULTY_WARLORD", "DIFFICULTY_PRINCE",
    "DIFFICULTY_KING", "DIFFICULTY_EMPEROR", "DIFFICULTY_IMMORTAL", "DIFFICULTY_DEITY",
)
#: Prince's level: cheat-scale steps count above it (5 -> Lv 9, 6 -> Lv 10).
BASELINE_LEVEL = 4


def _difficulty_level(name: object) -> int | None:
    text = str(name or "").strip().upper()
    return DIFFICULTY_RUNGS.index(text) + 1 if text in DIFFICULTY_RUNGS else None


class NotRecorded(ValueError):
    """The run is not a finished automated hotseat testing game."""


def earlier_summaries(run_dir: Path) -> list[dict]:
    """Summaries of earlier runs in a `--resume` chain, nearest first."""
    earlier: list[dict] = []
    for run in people_elo.run_chain(run_dir)[1:]:
        try:
            earlier.append(json.loads((run / "summary.json").read_text(encoding="utf-8")))
        except (OSError, ValueError):
            continue
    return earlier


def confirmed_ffa_teams(runs: list[dict], seats: list[int], players: int) -> list[int] | None:
    """Confirm independent teams from the seats in the running game.

    Eliminated seats can be missing after a resume. Each session must have
    a reading and all controlled seats must agree across the saved game.
    An older record with no evidence stays unclassified.
    """
    if len(set(seats)) != len(seats) or any(not 0 <= seat < players for seat in seats):
        return None
    agreed = None
    seen: set[int] = set()
    for run in runs:
        if not isinstance(run, dict) or run.get("free_for_all") is not True:
            return None
        readings = run.get("seats")
        if run.get("players") != players or not isinstance(readings, dict):
            return None
        found = False
        for seat in seats:
            detail = readings.get(str(seat), readings.get(seat))
            if detail is None:
                continue
            if not isinstance(detail, dict) or detail.get("free_for_all") is not True:
                return None
            teams = detail.get("teams")
            if (not isinstance(teams, list) or len(teams) != players
                    or not all(type(team) is int and team >= 0 for team in teams)
                    or len(set(teams)) != players or (agreed is not None and agreed != teams)):
                return None
            agreed = teams
            seen.add(seat)
            found = True
        if not found:
            return None
    return list(agreed) if agreed is not None and seen == set(seats) else None


def game_row(summary: dict, *, earlier: list[dict] | None = None) -> dict:
    """Build one `hotseat_testing.jsonl` line from a finished unattended
    hotseat `summary.json`, or raise `NotRecorded`."""
    if not isinstance(summary, dict):
        raise NotRecorded("summary is not a JSON object")
    if summary.get("person") or summary.get("person_seat") is not None:
        raise NotRecorded("a person's table belongs on people.jsonl, not hotseat_testing.jsonl")
    for prev in earlier or ():
        if isinstance(prev, dict) and (prev.get("person") or prev.get("person_seat") is not None):
            raise NotRecorded("this table resumed a person's game (centaur game — belongs on people.jsonl)")
    if summary.get("setup_fault"):
        raise NotRecorded(f"the table stopped on a setup fault: {summary['setup_fault']}")
    tag = summary.get("tag")
    if not tag:
        raise NotRecorded("the summary has no tag")
    raw_seats = summary.get("civvis_seats")
    if not isinstance(raw_seats, list) or not raw_seats:
        raise NotRecorded("the summary names no CIVVIS seats: not an automated hotseat table")
    seats = [int(seat) for seat in raw_seats]
    agents = people_elo.table_agents(summary)
    result = summary.get("result") if isinstance(summary.get("result"), dict) else None
    if result is None:
        raise NotRecorded("the game declared no ending (stopped early or closed)")
    kind = result.get("kind")
    if kind not in FINISHED_KINDS:
        raise NotRecorded(f"the summary's ending is not a finished game: {result!r}")

    players = int(summary.get("players") or len(seats))
    firaxis_seats = max(0, players - len(seats))
    if kind == "victory":
        if result.get("ours"):
            won_seat = result.get("winner_seat")
            if won_seat is not None and int(won_seat) in seats:
                winner = agents[seats.index(int(won_seat))]
            else:
                winner = people_elo.CIVVIS
        else:
            winner = people_elo.FIRAXIS if firaxis_seats > 0 else "other"
        victory = result.get("victory_type") or result.get("victory")
    elif kind == "defeat":
        winner = people_elo.FIRAXIS if firaxis_seats > 0 else "other"
        victory = people_elo.ELIMINATION
    else:
        winner = "time"
        victory = "time"

    turn = result.get("turn") if result.get("turn") is not None else summary.get("turn")
    off = summary.get("victories_off")
    row = {
        "tag": str(tag),
        "at": summary.get("started") or summary.get("utc"),
        "ended": result.get("at") or summary.get("utc"),
        "players": players,
        "civvis_seats": len(seats),
        "firaxis_seats": firaxis_seats,
        "agents": agents,
        "winner": winner,
        "result_kind": kind,
        "victory": victory,
        "turn": turn,
        "map": summary.get("map"),
        "map_size": summary.get("map_size"),
        "speed": summary.get("speed"),
        "difficulty": summary.get("difficulty"),
        **({"rival_difficulty": summary["rival_difficulty"]} if summary.get("rival_difficulty") else {}),
        "victories_off": list(off) if isinstance(off, list) else None,
        "diplomatic": "VICTORY_DIPLOMATIC" not in off if isinstance(off, list) else None,
        "revision": summary.get("revision"),
    }
    if summary.get("rival_mods"):
        row["rival_mods"] = list(summary["rival_mods"])
    # The requested rival list alone cannot identify the opponents that played.
    # An empty readback means stock AI, a missing one means unknown.
    active = summary.get("rival_mods_active")
    runs = [summary, *(earlier or [])]
    if (isinstance(active, list) and all(isinstance(mod, str) and mod for mod in active)
            and all(isinstance(run, dict) and run.get("rival_mods_active") == active for run in runs)):
        row["rival_mods_active"] = list(active)
    teams = confirmed_ffa_teams(runs, seats, players)
    if teams is not None:
        row["free_for_all"] = True
        row["free_for_all_teams"] = teams
    elif all(isinstance(run, dict) and run.get("free_for_all") is False for run in runs):
        row["free_for_all"] = False
    genome = people_elo.genome_line(summary.get("genome"))
    if genome is not None:
        row["genome"] = genome
    if isinstance(summary.get("seat_cheat_levels"), dict) and summary["seat_cheat_levels"]:
        scl = {str(k): int(v) for k, v in summary["seat_cheat_levels"].items()}
        row["seat_cheat_levels"] = scl
        # Align each CIVVIS seat's cheat level 1-to-1 with `agents` so Elo
        # readers know which strategy received which handicap without guessing
        # slot numbers.
        row["agent_cheat_levels"] = [int(scl.get(str(seat), 0)) for seat in seats]
        if kind == "victory" and result.get("ours"):
            won_seat = result.get("winner_seat")
            if won_seat is not None and int(won_seat) in seats:
                row["winner_cheat_level"] = int(scl.get(str(int(won_seat)), 0))
    if isinstance(summary.get("firaxis_cheat_levels"), dict) and summary["firaxis_cheat_levels"]:
        fcl = {str(k): int(v) for k, v in summary["firaxis_cheat_levels"].items()}
        row["firaxis_cheat_levels"] = fcl
        base_level = _difficulty_level(summary.get("rival_difficulty") or summary.get("difficulty"))
        firaxis_slots = [slot for slot in range(players) if slot not in set(seats)]
        if base_level is not None and len(firaxis_slots) == firaxis_seats and firaxis_seats > 0:
            f_levels = [max(base_level, BASELINE_LEVEL + int(fcl[str(slot)])) if str(slot) in fcl else base_level
                        for slot in firaxis_slots]
            row["firaxis_levels"] = f_levels
            if winner == people_elo.FIRAXIS and result.get("winner_seat") is not None:
                won_seat = int(result["winner_seat"])
                if won_seat in firaxis_slots:
                    row["winner_firaxis_level"] = f_levels[firaxis_slots.index(won_seat)]
    return row


def whole_second(stamp: object) -> str | None:
    """A stamp as the record writes one, `2026-12-14T02:14:30Z`: the pages
    read no other shape, and the control harness stamps a row to the
    millisecond."""
    text = str(stamp or "").strip()
    if not text.endswith("Z"):
        return None
    try:
        datetime.strptime(text[:19], "%Y-%m-%dT%H:%M:%S")
    except ValueError:
        return None
    return text[:19] + "Z"


def is_firaxis_self_play(summary: object) -> bool:
    """Whether a `summary.json` is a Firaxis self-play run's
    (`civ6_play.py --firaxis-self-play` writes the block)."""
    return isinstance(summary, dict) and isinstance(summary.get("firaxis_self_play"), dict)


def firaxis_self_play_row(summary: dict) -> dict:
    """Build the `hotseat_testing.jsonl` line of one finished Firaxis
    self-play game from its run's `summary.json`, or raise `NotRecorded`.

    The line is a table's with no CIVVIS seat: `civvis_seats` 0 and every
    major a Firaxis seat, which is how the website tells it from a Hot Seat
    test. It adds the two times the speed timeline reads, `seconds` for the
    whole run and `play_seconds` from the first turn to the ending."""
    if not is_firaxis_self_play(summary):
        raise NotRecorded("the summary has no Firaxis self-play reading")
    reading = summary["firaxis_self_play"]
    tag = summary.get("tag")
    if not tag:
        raise NotRecorded("the summary has no tag")
    if reading.get("autoplay_started") is not True:
        raise NotRecorded("the game's own AI never took our seat: not a Firaxis self-play game")
    outcome = reading.get("outcome")
    if outcome == "victory":
        kind, winner = "victory", people_elo.FIRAXIS
        victory = reading.get("victory_type")
    elif outcome == "autoplay_end":
        # The autoplay ran out of turns with nobody having won.
        kind, winner, victory = "time", "time", "time"
    else:
        raise NotRecorded("the game declared no ending (stopped early or closed)")
    majors = [major for major in reading.get("majors") or () if isinstance(major, dict)]
    if len(majors) < 2:
        raise NotRecorded("the summary names fewer than two major seats")
    off = summary.get("victories_off")
    row = {
        "tag": str(tag),
        "at": whole_second(summary.get("started_utc")) or whole_second(reading.get("first_turn_utc")),
        "ended": whole_second(reading.get("outcome_utc")) or whole_second(summary.get("finished_utc")),
        "players": len(majors),
        "civvis_seats": 0,
        "firaxis_seats": len(majors),
        "agents": [],
        "winner": winner,
        "result_kind": kind,
        "victory": victory,
        "turn": reading.get("final_turn"),
        "map": summary.get("map"),
        "map_size": summary.get("map_size"),
        "speed": summary.get("speed"),
        "difficulty": summary.get("difficulty"),
        **({"rival_difficulty": summary["rival_difficulty"]} if summary.get("rival_difficulty") else {}),
        "victories_off": list(off) if isinstance(off, list) else None,
        "diplomatic": "VICTORY_DIPLOMATIC" not in off if isinstance(off, list) else None,
        "revision": summary.get("revision"),
        "seconds": reading.get("run_seconds"),
        "play_seconds": reading.get("play_seconds"),
    }
    won_by = [major.get("civ") for major in reading.get("winner") or () if isinstance(major, dict) and major.get("civ")]
    if won_by:
        row["winner_civ"] = won_by[0] if len(won_by) == 1 else won_by
    if summary.get("rival_mods"):
        row["rival_mods"] = list(summary["rival_mods"])
    return row


def add_saved_rivals(row: dict, runs: list[Path], saves: Path) -> None:
    """Check the known AI mods named in the saves of this free-for-all.

    Two six-player games reported RHAI alone while their saves also named
    CIVVIS Rivals. Keep the readings separate. A disagreement in any save
    counts, but only a readable save from every leg can establish agreement.
    """
    tags = {run.name for run in runs}
    checked: set[str] = set()
    found: set[str] = set()
    active = row.get("rival_mods_active")
    mismatch = False
    complete = True
    count = 0
    for path in saves.glob("*-T*.Civ6Save"):
        tag, _, turn = path.stem.rpartition("-T")
        if tag not in tags or not turn.isdecimal():
            continue
        try:
            if path.is_symlink() or not path.is_file():
                complete = False
                continue
            with path.open("rb") as stream:
                header = stream.read(65536)
        except OSError:
            complete = False
            continue
        ids = {uid.decode() for uid in re.findall(
            rb"([0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12})\x00", header.lower())}
        # Require a control save (civ6_control/mod/CivvisControl.modinfo).
        if not header.startswith(b"CIV6") or "4d2c8b16-7e05-49af-a3c1-6b90d5f2e841" not in ids:
            complete = False
            continue
        names = rival_mods.names_for_ids(ids, active)
        count += 1
        checked.add(tag)
        found.update(names)
        if active is not None and names != sorted(active):
            mismatch = True
    if count:
        row["rival_mods_in_saves"] = sorted(found)
        row["rival_saves_checked"] = count
        if mismatch:
            row["rival_mods_match_saves"] = False
        elif active is not None and complete and checked == tags:
            row["rival_mods_match_saves"] = True


def run_row(run_dir: Path) -> dict:
    """The line for the run in `run_dir`, whichever harness played it."""
    summary = json.loads((run_dir / "summary.json").read_text(encoding="utf-8"))
    if is_firaxis_self_play(summary):
        return firaxis_self_play_row(summary)
    row = game_row(summary, earlier=earlier_summaries(run_dir))
    if row.get("free_for_all"):
        add_saved_rivals(row, people_elo.run_chain(run_dir), civ6_env.saves_dir() / "Hotseat")
    return row


def parse_rows(text: str) -> dict[str, dict]:
    return people_elo.parse_rows(text)


def rows_text(rows: dict[str, dict]) -> str:
    return people_elo.rows_text(rows)


def gh_api(repo: Path, *args: str, body: bytes | None = None) -> tuple[int, bytes, str]:
    return people_elo.gh_api(repo, *args, body=body)


def branch_record(repo: Path, branch: str = LEDGER_BRANCH, api=gh_api) -> tuple[str, str | None]:
    """Read `hotseat_testing.jsonl` from `branch`, returning `(text, sha)` or
    `("", None)` before its first line."""
    where = f"repos/{{owner}}/{{repo}}/contents/{HOTSEAT_TESTING_PATH}?ref={branch}"
    code, out, err = api(repo, where)
    if code != 0:
        if "HTTP 404" in err:
            return "", None
        raise RuntimeError(f"the hotseat testing record could not be read: {err.strip()}")
    listed = json.loads(out)
    text = base64.b64decode(listed.get("content") or "").decode("utf-8", "replace")
    if not text and listed.get("size"):
        code, out, err = api(repo, "-H", "Accept: application/vnd.github.raw+json", where)
        if code != 0:
            raise RuntimeError(f"the hotseat testing record could not be read: {err.strip()}")
        text = out.decode("utf-8", "replace")
    return text, listed.get("sha")


def same_game(rows: dict[str, dict], row: dict) -> str | None:
    """Tag of another line holding this same game (a resumed run keeps the
    first run's `at` start timestamp)."""
    if not row.get("at"):
        return None
    for tag, held in rows.items():
        if tag != row.get("tag") and held.get("at") == row["at"]:
            return tag
    return None


def publish(row: dict, *, branch: str = LEDGER_BRANCH, repo: Path | None = None,
            api=gh_api, attempts: int = 3) -> str:
    """Append or update one finished automated hotseat game on the ledger
    branch. Returns `"published"`, `"already"`, or `"already, as TAG"`."""
    if not row.get("tag"):
        raise NotRecorded("the game has no tag to be recorded under")
    repo = Path(repo or REPO)
    last_error = ""
    for _ in range(max(1, attempts)):
        text, sha = branch_record(repo, branch, api)
        rows = parse_rows(text)
        if rows.get(row["tag"]) == row:
            return "already"
        held = same_game(rows, row)
        if held is not None:
            return f"already, as {held}"
        rows[row["tag"]] = row
        body = {
            "message": f"ledger: hotseat testing ({row['tag']})",
            "content": base64.b64encode(rows_text(rows).encode()).decode(),
            "branch": branch,
            **({"sha": sha} if sha else {}),
        }
        code, _, last_error = api(
            repo, "-X", "PUT", f"repos/{{owner}}/{{repo}}/contents/{HOTSEAT_TESTING_PATH}",
            "--input", "-", body=json.dumps(body).encode(),
        )
        if code == 0:
            return "published"
    raise RuntimeError(
        f"the hotseat testing record was not written after {attempts} attempts: {last_error.strip()}"
    )


def said(row: dict) -> str:
    """One recorded automated hotseat game as a readable line."""
    civvis = int(row.get("civvis_seats") or 0)
    firaxis = int(row.get("firaxis_seats") or 0)
    mods = f" ({', '.join(row['rival_mods'])})" if row.get("rival_mods") else ""
    if civvis:
        table = f"{civvis} CIVVIS" + (f" + {firaxis} Firaxis{mods}" if firaxis else "")
    else:
        table = f"{firaxis} Firaxis{mods} (Firaxis self-play)"
    how = str(row.get("victory") or row.get("result_kind") or "?").removeprefix("VICTORY_").lower()
    return (
        f"{row.get('ended') or row.get('at') or '?'}  {table}  "
        f"winner={row.get('winner') or '?'} ({how}, turn {row.get('turn') or '?'})  "
        f"[{row.get('tag')}]"
    )


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(
        description=__doc__.split("\n\n")[0],
        formatter_class=argparse.RawDescriptionHelpFormatter,
    )
    sub = ap.add_subparsers(dest="command", required=True)
    rec = sub.add_parser("record", help="put a finished automated hotseat game, or a finished "
                                        "Firaxis self-play game, on the ledger")
    rec.add_argument("run_dir", type=Path, help="the run folder (holds summary.json)")
    rec.add_argument("--dry-run", action="store_true", help="print the JSON line; push nothing")
    lst = sub.add_parser("list", help="list recorded automated hotseat games on the ledger")
    for parser in (rec, lst):
        parser.add_argument("--branch", default=LEDGER_BRANCH)
        parser.add_argument("--repo", type=Path, default=REPO)
    args = ap.parse_args(argv)
    if args.command == "record":
        try:
            row = run_row(args.run_dir)
        except (OSError, ValueError) as error:
            print(f"hotseat_testing_ledger: not recorded: {error}", file=sys.stderr)
            return 2
        if args.dry_run:
            print(json.dumps(row, sort_keys=True, indent=2))
            return 0
        state = publish(row, branch=args.branch, repo=args.repo)
        print(f"hotseat_testing_ledger: {state}: {said(row)}")
        return 0
    text, _ = branch_record(args.repo, args.branch)
    print("\n".join(said(row) for row in parse_rows(rows_text(parse_rows(text))).values())
          or "no hotseat testing games on record")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
