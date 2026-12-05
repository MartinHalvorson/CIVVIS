#!/usr/bin/env python3
"""Count only native-verified Deity games in the T9 Domination/Score duel."""

from __future__ import annotations

import argparse
from collections import Counter, defaultdict
import json
from pathlib import Path
import re

import live_status


PROFILE = {
    "difficulty": "DIFFICULTY_DEITY",
    "map": "Pangaea.lua",
    "size": "MAPSIZE_DUEL",
    "speed": "GAMESPEED_ONLINE",
    "players": 2,
    "max_turns": 250,
    "ruleset": "RULESET_EXPANSION_2",
    "modes": [],
    "victories": {"conquest": True, "score": True, "culture": False,
                  "technology": False, "religious": False, "diplomatic": False},
}
TAG = re.compile(r"(civvis-t9-[0-9]{8}T[0-9]{6}Z)(?:-cont[0-9]+)?")
VICTORIES = {"VICTORY_CONQUEST", "VICTORY_SCORE"}
TERMINAL = {"win", "rival_victory", "defeat"}


def agrees(actual, expected) -> bool:
    """JSON bool and int compare equal in Python but are different evidence."""
    if type(actual) is not type(expected):
        return False
    if isinstance(expected, dict):
        return actual.keys() == expected.keys() and all(agrees(actual[k], v) for k, v in expected.items())
    return actual == expected


def verify_seat(row: dict, seat, *, root=False) -> str | None:
    prefix = "native_root" if root else "native"
    if not isinstance(seat, dict) or any(not agrees(seat.get(k), v) for k, v in PROFILE.items()):
        return f"{prefix}_profile_mismatch"
    tag = row["tag"]
    leader = row.get("leader")
    if (seat.get("kind") != "seat" or seat.get("ctx") != "agent" or seat.get("run") != tag
            or not isinstance(leader, str) or not leader or seat.get("leader") != leader):
        return f"{prefix}_seat_identity_mismatch"
    return None


def verify(row: dict, summary: dict) -> str | None:
    problem = verify_seat(row, summary.get("seat"))
    if problem:
        return problem
    tag = row["tag"]
    event = summary.get("outcome")
    if not isinstance(event, dict) or event.get("ctx") != "agent" or event.get("run") != tag:
        return "no_native_terminal_event"
    victory = row.get("victory")
    is_defeat = row["outcome"] == "defeat"
    if is_defeat:
        if event.get("kind") != "defeat" or event.get("ours") is not True:
            return "native_verdict_mismatch"
    elif (event.get("kind") != "victory" or not isinstance(victory, str) or victory not in VICTORIES
          or event.get("victory_type") != victory or event.get("won") is not (row["outcome"] == "win")):
        return "native_verdict_mismatch"
    # The ledger uses absolute playable turns, including after a resumed segment.
    # Civ VI can emit the Score result on the tick after the last playable turn.
    turns = row.get("turns")
    event_turn = event.get("turn")
    if (type(turns) is not int or not 1 <= turns <= PROFILE["max_turns"]
            or not agrees(summary.get("last_turn"), turns) or type(event_turn) is not int):
        return "native_turn_mismatch"
    if event_turn != turns and not (not is_defeat and victory == "VICTORY_SCORE"
                                    and turns == PROFILE["max_turns"] and event_turn == turns + 1):
        return "native_turn_mismatch"
    return None


def summary_blob(published: dict[str, bytes], path: str, runs: Path | None) -> tuple[bytes | None, str | None]:
    if path in published:
        return published[path], "published_native_summary"
    if runs is not None:
        try:
            return (runs / path.removeprefix("runs/")).read_bytes(), "local_native_summary"
        except FileNotFoundError:
            pass
        except OSError:
            return b"", "local_native_summary"
    return None, None


def document(published: dict[str, bytes], tag: str, runs: Path | None) -> tuple[dict | None, str | None]:
    blob, evidence = summary_blob(published, f"runs/{tag}/summary.json", runs)
    if blob is not None:
        try:
            content = json.loads(blob)
            if isinstance(content, dict):
                return content, evidence
        except (ValueError, UnicodeError):
            pass
    return None, evidence


def verify_root(row: dict, game: str, resumed: dict, opening: dict) -> str | None:
    """The alive-major count can fall during a game. Prove the original board."""
    seat = opening.get("seat")
    problem = verify_seat({**row, "tag": game}, seat, root=True)
    if problem:
        return problem
    for key in ("map_seed", "game_seed"):
        if type(seat.get(key)) is not int or not agrees(resumed["seat"].get(key), seat[key]):
            return "native_root_seed_mismatch"
    return None


def audit(rows: list[dict], origin: dict, repo: Path, runs: Path | None = None) -> dict:
    grouped = defaultdict(list)
    for row in rows:
        tag = row.get("tag")
        match = TAG.fullmatch(tag) if isinstance(tag, str) else None
        if match and row.get("difficulty") == PROFILE["difficulty"]:
            grouped[match[1]].append(row)

    by_game = {game: [row for row in entries if str(row.get("outcome")) in TERMINAL]
               for game, entries in sorted(grouped.items())}
    paths = {f"runs/{tag}/summary.json" for game, entries in by_game.items()
             for row in entries for tag in (row["tag"], game)}
    published = dict(live_status.tree_blobs(repo, origin["ref"], sorted(paths))) if origin["ref"] else {}
    verified, deferred, excluded, rejected = [], {}, {}, {}
    for game, entries in by_game.items():
        if not entries:
            deferred[game] = sorted({str(row["outcome"]) for row in grouped[game] if row.get("outcome")})
            continue
        good, bad = [], {}
        opening, root_evidence = document(published, game, runs)
        for row in entries:
            continued = row["tag"] != game
            summary, evidence = document(published, row["tag"], runs) if continued else (opening, root_evidence)
            if summary is None:
                reason = "invalid_native_summary" if evidence else "no_native_summary"
            else:
                reason = verify(row, summary)
                if continued and not reason:
                    if opening is None:
                        reason = "invalid_native_root_summary" if root_evidence else "no_native_root_summary"
                    else:
                        reason = verify_root(row, game, summary, opening)
            if reason:
                bad.setdefault(row["tag"], set()).add(reason)
            else:
                good.append((row, evidence, {"root_evidence": root_evidence} if continued else {}))
        if bad:
            rejected[game] = {tag: sorted(reasons) for tag, reasons in sorted(bad.items())}
        if not good:
            excluded[game] = rejected[game]
            continue
        # A game may resume more than once. Apply the ledger's best-result rule
        # only after each candidate segment independently passed verification.
        row, evidence, starting_evidence = min(good, key=lambda entry: (live_status.OUTCOMES.index(entry[0]["outcome"]),
                                                                        entry[0]["tag"]))
        record = {k: row[k] for k in ("tag", "outcome", "victory", "turns", "leader", "utc") if k in row}
        verified.append({**record, "game": game, "evidence": evidence, **starting_evidence})

    wins = Counter()
    losses = Counter()
    by_leader = defaultdict(lambda: {"games": 0, "wins": 0})
    for record in verified:
        leader = by_leader[record["leader"]]
        leader["games"] += 1
        if record["outcome"] == "win":
            wins[record["victory"]] += 1
            leader["wins"] += 1
        elif record["outcome"] == "defeat":
            losses["defeat"] += 1
        else:
            losses[record["victory"]] += 1
    return {**origin, "profile": PROFILE, "exact_native_games": len(verified), "wins": sum(wins.values()),
            "win_types": dict(wins), "loss_types": dict(losses), "by_leader": dict(sorted(by_leader.items())),
            "unverified_or_wrong_profile": excluded, "without_terminal_result": deferred,
            "rejected_segments": rejected, "verified": verified}


def load(args: argparse.Namespace) -> tuple[list[dict], dict]:
    if not args.ref:
        return live_status.load(args)
    # Resolve once so the ledger and evidence cannot come from different
    # revisions if a publisher updates a named ref while we are reading it.
    commit = live_status.resolve(args.repo, args.ref)
    blob = live_status.show(args.repo, commit, live_status.RESULTS) if commit else None
    if blob is None:
        raise SystemExit(f"live_t9_status: {args.ref} has no {live_status.RESULTS} in {args.repo}")
    return live_status.parse_rows(blob.decode("utf-8", "replace")), {
        "source": f"{args.ref} {commit[:8]}", "ref": commit}


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    source = parser.add_mutually_exclusive_group()
    source.add_argument("--ref", help="read this Git ref without fetching")
    source.add_argument("--ledger", help="read this results.jsonl (- for stdin) instead of fetching")
    parser.add_argument("--repo", type=Path, default=live_status.REPO, help="clone that holds the ledger ref")
    parser.add_argument("--runs", type=Path, help="local directory containing <tag>/summary.json as a fallback")
    parser.add_argument("--fetch-timeout", type=float, default=600, metavar="SECONDS")
    parser.add_argument("--json", action="store_true", help="include verified games and exclusions")
    args = parser.parse_args(argv)
    rows, origin = load(args)
    report = audit(rows, origin, args.repo, args.runs)
    if args.json:
        print(json.dumps(report, indent=2))
    else:
        wins = report["win_types"]
        print(f"T9 Deity native verification | {report['wins']}/{report['exact_native_games']} wins "
              f"({wins.get('VICTORY_CONQUEST', 0)} Domination, {wins.get('VICTORY_SCORE', 0)} Score)")
        print(f"Not counted: {len(report['unverified_or_wrong_profile'])} unverified or wrong profile, "
              f"{len(report['without_terminal_result'])} without a ledger terminal result")
        if report["verified"]:
            latest = report["verified"][-1]
            print(f"Latest verified seat: {latest['leader']} {latest['outcome']} at turn {latest['turns']} "
                  f"({latest['tag']})")
        print(f"Source: {origin['source']}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
