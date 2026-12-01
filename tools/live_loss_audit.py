#!/usr/bin/env python3
"""Review Firaxis losses by victory, using one benchmark cohort at a time.

    python3 tools/live_loss_audit.py --tag civvis-t8- --since all
    python3 tools/live_loss_audit.py --setup duel --tag civvis-t9- --since all
    python3 tools/live_loss_audit.py --ref origin/ledger --json

Read the same ledger and count the same games as live_status. For each exact
victory-switch configuration, report both losses per enabled game and share
of losses. Read the counted run's summary, never the summary of a different
ending. Compare terminal evidence across all available summaries and inspect
a turn-stratified sample of native replays per loss type. Missing readings
are not zeroes, and the sample suggests causes, not treatment effects.
"""

from __future__ import annotations

import argparse
from collections import Counter, defaultdict
import datetime as dt
import gzip
import io
import json
import math
from pathlib import Path
import statistics
import sys

import civ6_ladder
import live_status as live

TYPES = live.VICTORIES
SWITCHES = {key: key.removeprefix("VICTORY_").lower() for key in TYPES}
OTHER_ENDINGS = ("Eliminated", "Conceded", "Unclassified")
DUEL = {"players": 2, "map": "Pangaea.lua"}
DUEL_SWITCHES = {"conquest": True, "score": True, "technology": False,
                 "religious": False, "culture": False, "diplomatic": False}
REPLAY_EVENTS = ("state", "seat", "victory", "defeat", "city_lost",
                 "spy_mission_result", "wc_outcome", "wc_ballot_verdict")
LANE_GUIDE = {
    "Science": "Separate the research deficit from denial execution: time Rocketry, "
               "Spaceports, Spy arrival and landed Disrupt Rocketry before using a stronger war response.",
    "Culture": "Compare our domestic tourists with the winner's visiting tourists "
               "and the highest other defender's bar. Test earlier culture output and denial of the "
               "actual tourism leader, not just the highest-score rival.",
    "Domination": "Start at the first invasion and first city loss, then check the original "
                  "capital. Replay earlier garrisons, walls and useful upgrades on that front.",
    "Religious": "Watch the winning faith's city majorities, especially in our own "
                 "empire. Test purchases and legal interceptions before the last majority changes.",
    "Diplomatic": "Start with the winner's points before the decisive Congress. "
                  "Separate missed ballots, favor and vote targeting from wonder or competition points.",
    "Score": "Compare score and city counts before the cap, not only at the tally. "
             "Test earlier expansion, city retention and closing conquests separately.",
    "Eliminated": "Diagnose city survival and army trades separately. A player defeat "
                  "does not tell us that a named rival won Domination.",
    "Conceded": "Review the harness stop separately. This was not a Firaxis victory.",
    "Unclassified": "Find the terminal native event before proposing a victory-specific change.",
}


def read_number(value):
    if type(value) in (int, float) and math.isfinite(value) and value >= 0:
        return value
    return None


def compact(values):
    readings = [x for x in map(read_number, values) if x is not None]
    return {"n": len(readings), "median": round(statistics.median(readings), 2) if readings else None}


def loss_type(row):
    if row["outcome"] == "rival_victory":
        return TYPES.get(row.get("victory"), "Unclassified")
    return {"defeat": "Eliminated", "abandoned": "Conceded"}.get(row["outcome"])


def matches_setup(row, setup):
    if setup == "continents":
        return live.benchmark_setup(row)
    civ = row.get("civ")
    return (isinstance(civ, str) and bool(civ) and "+" not in civ
            and all(row.get(field) == value for field, value in DUEL.items()))


def switches(seat):
    known = seat.get("victories", {})
    if not isinstance(known, dict):
        known = {}
    return {TYPES[key]: known.get(switch) if type(known.get(switch)) is bool else None
            for key, switch in SWITCHES.items()}


def read_summary(blob):
    try:
        decoded = json.loads(blob)
    except (ValueError, UnicodeError):
        return None
    return decoded if isinstance(decoded, dict) else None


def read_artifacts(repo, ref, runs, tags, filenames):
    """Yield one artifact at a time, preferring local logs, then ledger blobs."""
    wanted = {}
    for tag in dict.fromkeys(tags):
        for name in filenames:
            path = runs / tag / name if runs else None
            if path is not None and path.is_file():
                yield tag, name, path
                break
        else:
            if ref:
                wanted[f"runs/{tag}/{filenames[0]}"] = tag
    for path, blob in live.tree_blobs(repo, ref, list(wanted)):
        yield wanted[path], filenames[0], blob


def summary_metrics(row, summary):
    marks = summary or {}
    launch = marks.get("launch_marks") or {}
    tech = marks.get("tech_marks") or {}
    culture = marks.get("culture_marks") or {}
    # Legacy marks are first at-or-after, not exact turn numbers. A resumed
    # slice can fill t100/t150 with the same later board: omit those marks.
    root = not live.segment(row.get("tag") or "")
    combat = marks.get("combat") or {}
    invasion = marks.get("first_invasion") or {}
    terminal = marks.get("outcome") or {}
    rival_best = read_number(row.get("rival_best"))
    score = read_number(row.get("score"))
    return {
        "end_turn": terminal.get("turn") if read_number(terminal.get("turn")) is not None else
        row.get("turns") if root else None,
        "own_score_over_best_observed": score / rival_best if score is not None and rival_best else None,
        "own_techs_at_or_after_100": (tech.get("100") or {}).get("techs") if root else None,
        "best_observed_techs_at_or_after_100": (tech.get("100") or {}).get("rival_techs") if root else None,
        "own_domestic_tourists_at_or_after_100": (culture.get("100") or {}).get("domestic") if root else None,
        "first_observed_spaceport_turn": launch.get("spaceport_turn"),
        "own_launches_at_end": launch.get("launches_completed"),
        "first_observed_major_invasion": invasion.get("turn"),
        "cities_lost_in_counted_run": combat.get("cities_lost"),
        "cities_captured_in_counted_run": combat.get("cities_taken"),
    }


def events(handle):
    wanted = tuple(f'"kind"{sep}"{kind}"'.encode() for kind in REPLAY_EVENTS for sep in (":", ": "))
    for line in handle:
        if not any(marker in line for marker in wanted):
            continue
        event = read_summary(line)
        if event is not None and event.get("kind") in REPLAY_EVENTS:
            yield event


def readings(board, winner, religion):
    rivals = [r for r in (board.get("rivals") or []) if isinstance(r, dict)]
    rival = next((r for r in rivals if r.get("player") == winner), None) if winner is not None else None
    ours = board.get("cities")
    known = [r.get("domestic_tourists") for r in rivals if r is not rival]
    known.append(board.get("domestic_tourists"))
    domestics = [n for n in map(read_number, known) if n is not None]
    return {
        "turn": board["turn"],
        "rivals_met": len(rivals) if "rivals" in board else None,
        "own_cities": len(ours) if isinstance(ours, list) else None,
        "own_cities_in_winning_faith": sum(isinstance(c, dict) and c.get("religion") == religion for c in ours)
        if religion and isinstance(ours, list) else None,
        "other_observed_majors_in_winning_faith": sum(r.get("religion") == religion for r in rivals
                                                    if r is not rival) if religion else None,
        "highest_observed_domestic_defense_against_winner": max(domestics, default=None)
        if rival is not None else None,
        "own": seat_reading(board),
        "winner": seat_reading(rival) if rival is not None else None,
    }


def seat_reading(seat):
    public = seat.get("public_stats") or {}
    projects = seat.get("science_projects")
    return {
        **{k: read_number(seat.get(k)) for k in ("score", "science", "culture", "military", "dvp",
            "domestic_tourists", "foreign_tourists", "science_victory_points", "science_victory_points_per_turn")},
        "cities_public": read_number(public.get("city_count")),
        "population": read_number(public.get("population")),
        "production": read_number(public.get("production")),
        "wonders": read_number(public.get("wonder_count")),
        "space_launches": sorted(civ6_ladder._stages_completed(projects)) if isinstance(projects, list) else None,
    }


def replay(items, row, configured_seat):
    """Extract the response timeline. Unmet rivals never get filled by a proxy."""
    first = {}
    last = terminal = None
    seat = configured_seat
    city_losses, spy_results, congress, ballots = [], [], [], []
    capital = capital_missing_turn = None
    for e in items:
        kind, turn = e.get("kind"), e.get("turn")
        if kind == "seat":
            seat = e
        elif kind == "state" and type(turn) is int:
            first.setdefault(turn, e)
            last = e
            cities = e.get("cities")
            if not isinstance(cities, list):
                continue
            cities = [c for c in cities if isinstance(c, dict)]
            if capital is None and type(seat.get("local_player")) is int:
                capital = next((c.get("id") for c in cities if c.get("original_capital") is True
                                and c.get("original_owner") == seat["local_player"]), None)
            if capital is not None and capital_missing_turn is None and not any(c.get("id") == capital for c in cities):
                capital_missing_turn = turn
        elif (kind == "victory" and row["outcome"] == "rival_victory" and e.get("won") is False
              and (e.get("victory_type") == row.get("victory") or loss_type(row) == "Unclassified")):
            terminal = e
            break
        elif kind == "defeat" and e.get("ours") is True and row["outcome"] == "defeat":
            terminal = e
            break
        elif kind == "city_lost":
            city_losses.append({k: e.get(k) for k in ("turn", "city", "name", "at_war_when_held",
                                                    "wall_damage_when_held", "loyalty_when_held")}
                               | {"our_original_capital": e.get("city") == capital if capital is not None else None})
        elif kind == "spy_mission_result" and e.get("ours") is True:
            spy_results.append({k: e.get(k) for k in ("turn", "completion_turn", "operation", "target_player",
                                "city_name", "succeeded", "spy_fate", "district_pillaged")})
        elif kind == "wc_outcome":
            congress.append({k: e.get(k) for k in ("turn", "dvp", "favor", "resolutions", "proposals")})
        elif kind == "wc_ballot_verdict":
            ballots.append({k: e.get(k) for k in ("turn", "resolution", "registered", "asked", "recorded",
                                                  "option_matches", "target_matches")})
    if last is None:
        return None
    # TeamVictory publishes a team, not a player. A verified solo duel has
    # exactly one opponent. For the standard solo 6P seats, the matching
    # player index is a candidate only if the local seat has the same mapping.
    known = {r["player"]: r for b in first.values() for r in (b.get("rivals") or [])
             if isinstance(r, dict) and type(r.get("player")) is int}
    known.update({r["player"]: r for r in (last.get("rivals") or [])
                  if isinstance(r, dict) and type(r.get("player")) is int})
    winner = basis = None
    if terminal and terminal.get("kind") == "victory":
        team = terminal.get("team")
        if seat.get("players") == 2 and len(known) == 1:
            winner, basis = next(iter(known)), "only rival in duel"
        elif contenders := [pid for pid, rival in known.items()
                            if type(team) is int and rival.get("team") == team]:
            if len(contenders) == 1:
                winner, basis = contenders[0], "reported team"
        elif (type(team) is int and team in known and type(terminal.get("local_team")) is int
              and terminal.get("local_team") == terminal.get("local_player")):
            winner, basis = team, "matching team/seat index (solo-seat assumption)"
    religion = next((r.get("type") for r in (last.get("religions") or [])
                     if isinstance(r, dict) and winner is not None and r.get("founder") == winner), None)
    early = {str(t): readings(first[t], winner, religion) for t in (50, 75, 100, 125, 150, 175, 200, 225)
             if t in first}
    # On the winning turn use the last published board, not the opening board.
    first_rocket = first_launch = first_expedition = first_vote = first_majority = None
    for t, board in sorted({**first, last["turn"]: last}.items()):
        if religion and first_majority is None:
            cities = board.get("cities")
            if isinstance(cities, list) and sum(isinstance(c, dict) and c.get("religion") == religion
                                                 for c in cities) * 2 > len(cities):
                first_majority = t
        rival = next((r for r in (board.get("rivals") or []) if isinstance(r, dict)
                      and winner is not None and r.get("player") == winner), None)
        if rival is None:
            continue
        if "TECH_ROCKETRY" in (rival.get("tech_names") or []) and first_rocket is None:
            first_rocket = t
        stages = civ6_ladder._stages_completed(rival.get("science_projects") or [])
        if stages and first_launch is None:
            first_launch = t
        if "exoplanet_expedition" in stages and first_expedition is None:
            first_expedition = t
        dvp = read_number(rival.get("dvp"))
        if dvp is not None and dvp >= 18 and first_vote is None:
            first_vote = t
    mark = min(first)
    disruptions = [s | {"targeted_winner": s["target_player"] == winner if winner is not None
                        and type(s["target_player"]) is int else None}
                   for s in spy_results if s["operation"] == "UNITOPERATION_SPY_DISRUPT_ROCKETRY"]
    return {
        "from": mark, "through": last["turn"], "terminal_observed": terminal is not None,
        "winner": (known.get(winner) or {}).get("civ"), "winner_basis": basis, "winning_faith": religion,
        "winner_first_observed_rocketry": first_rocket, "winner_first_observed_launch": first_launch,
        "winner_first_observed_expedition": first_expedition, "winner_first_observed_18_dvp": first_vote,
        "first_board_missing_original_capital": capital_missing_turn,
        "first_observed_home_majority_for_winning_faith": first_majority,
        "city_losses": city_losses, "disrupt_rocketry_results": disruptions,
        "observed_own_spy_missions": len(spy_results), "congress_sessions": congress, "ballot_readbacks": ballots,
        "marks": early, "last": readings(last, winner, religion),
    }


def sample_losses(group, limit):
    """Spread by ending turn, not convenience, including both ends if possible."""
    if not limit:
        return []
    ordered = sorted(group, key=lambda g: (read_number(g["metrics"]["end_turn"]) is None,
                                          g["metrics"]["end_turn"] or 0, g["game"]))
    n = min(limit, len(ordered))
    if n <= 1:
        return ordered[len(ordered) // 2:len(ordered) // 2 + n]
    return [ordered[round(i * (len(ordered) - 1) / (n - 1))] for i in range(n)]


def audit(rows, summaries, setup, level, since, tags, replay_per_loss, gene=None):
    through = max((str(r["utc"]) for r in rows if live.parse_utc(r.get("utc")) is not None), default=None)
    if since == "" and through:
        since = (live.parse_utc(through) - dt.timedelta(days=live.DEFAULT_DAYS - 1)).date().isoformat()
    selected = select(rows, setup, level, since, tags)
    by_setup = defaultdict(list)
    examples = []
    for g in selected:
        row = g["row"]
        tag = row.get("tag")
        summary = summaries.get(tag)
        seat = (summary or {}).get("seat") or {}
        actual = switches(seat)
        genome = (summary or {}).get("genome_treatments")
        played = genome.get("treatments") if isinstance(genome, dict) else None
        armed = gene in played if gene and isinstance(played, list) else None
        # A terminal outcome contradicting its recorded switch is evidence of
        # inconsistent data, not a verified enabled-game rate.
        label = TYPES.get(row.get("victory"))
        conflict = label is not None and actual[label] is False
        key = (g["family"], seat.get("speed"), seat.get("ruleset"), seat.get("max_turns"),
               tuple(sorted(seat.get("modes") or [])), tuple(actual.values()), armed)
        details = {"game": g["key"], "tag": tag, "seat": seat, "outcome": row["outcome"],
                   "loss": loss_type(row), "lane": live.lane_name(row), "summary": summary is not None,
                   "our_civ": row.get("civ"), "our_leader": row.get("leader"), "victory": label,
                   "switch_conflict": conflict, "metrics": summary_metrics(row, summary)}
        by_setup[key].append(details)
    cohorts = []
    for key, group in by_setup.items():
        family, speed, ruleset, max_turns, modes, enabled, armed = key
        actual = dict(zip(TYPES.values(), enabled))
        losses = [g for g in group if g["loss"]]
        lanes = Counter(g["lane"] for g in group)
        findings = {}
        for label in (*TYPES.values(), *OTHER_ENDINGS):
            subset = [g for g in losses if g["loss"] == label]
            n = len(subset)
            denominator = len(group) if label in OTHER_ENDINGS or actual[label] is True else None
            sample = sample_losses(subset, replay_per_loss)
            examples.extend(sample)
            findings[label] = {
                "losses": n, "enabled_games": denominator if label in actual else None,
                "per_game": round(n / denominator, 4) if denominator else None,
                "share_of_losses": round(n / len(losses), 4) if losses else None,
                "by_assigned_lane": {lane: {"losses": sum(g["lane"] == lane for g in subset), "games": games}
                                     for lane, games in sorted(lanes.items())},
                "metrics": {name: compact(g["metrics"][name] for g in subset)
                            for name in group[0]["metrics"]},
                "next_check": LANE_GUIDE[label], "replay_cases": sample,
            }
        cohorts.append({"family": family, "speed": speed, "ruleset": ruleset, "max_turns": max_turns,
                        "modes": modes, "victories": actual, "games": len(group), "losses": len(losses),
                        "wins": len(group) - len(losses), "summaries": sum(g["summary"] for g in group),
                        "wins_by_victory": dict(Counter(g["victory"] or "Unknown" for g in group if not g["loss"])),
                        "gene_enabled": armed,
                        "switch_conflicts": sum(g["switch_conflict"] for g in group),
                        "verified_duel": setup == "duel" and speed == "GAMESPEED_ONLINE"
                        and actual == switches({"victories": DUEL_SWITCHES})
                        and all(g["seat"].get("size") == "MAPSIZE_DUEL" and not g["switch_conflict"] for g in group),
                        "findings": findings})
    return {"setup": setup, "level": level, "since": since or None, "through": through, "tags": tags, "gene": gene,
            "cohorts": sorted(cohorts, key=lambda c: (c["family"], -c["games"])),
            "games": len(selected)}, examples


def select(rows, setup, level, since, tags):
    return [g for g in live.games(rows)
            if live.level(g["row"].get("difficulty")) == level and matches_setup(g["row"], setup)
            and (not since or g["launched"] >= since)
            and (not tags or any(g["key"].startswith(prefix) for prefix in tags))]


def render(report):
    lines = [f"{live.level_name(report['level'])} | {report['setup']} | "
             f"{report['since'] or 'all launch dates'} to {report['through'] or '?'} | {report['games']} games",
             f"Ledger {report['source']}"]
    if not report["cohorts"]:
        lines.append("No matching games.")
    for cohort in report["cohorts"]:
        active = ", ".join(k for k, value in cohort["victories"].items() if value is True) or "none verified"
        unknown = ", ".join(k for k, value in cohort["victories"].items() if value is None)
        lines += ["", f"{cohort['family']}  {cohort['speed'] or '? speed'}  {cohort['ruleset'] or '? ruleset'}"
                  f"  cap {cohort['max_turns'] or '?'}  modes {', '.join(cohort['modes']) or 'none recorded'}"
                  + ("  [verified duel]" if cohort["verified_duel"] else ""),
                  f"{cohort['wins']}/{cohort['games']} wins; {cohort['summaries']} summaries; "
                  f"{cohort['switch_conflicts']} outcomes contradict their switch",
                  f"Verified enabled: {active}" + (f". Unread: {unknown}" if unknown else ""),
                  "Loss type          count   rate/game   share   median end [n]"]
        if report["gene"]:
            armed = {True: "on", False: "off", None: "unread"}[cohort["gene_enabled"]]
            lines.insert(-1, f"Recorded {report['gene']}: {armed}")
        for name, f in cohort["findings"].items():
            turn = f["metrics"]["end_turn"]
            rate = "-" if f["per_game"] is None else f"{f['per_game']:.1%}"
            share = "-" if f["share_of_losses"] is None else f"{f['share_of_losses']:.1%}"
            end = "-" if turn["median"] is None else f"{turn['median']:g} [{turn['n']}]"
            lines.append(f"{name:<16} {f['losses']:>6} {rate:>11} {share:>7}   {end}")
        for name, f in cohort["findings"].items():
            if not f["losses"]:
                continue
            lines.append(f"  {name} — {f['next_check']}")
            for field, value in f["metrics"].items():
                if field != "end_turn" and value["n"]:
                    lines.append(f"    {field}: {value['median']:g} [n={value['n']}]")
            for case in f["replay_cases"]:
                evidence = case.get("replay")
                if not evidence:
                    lines.append(f"    {case['tag']}: no readable replay")
                    continue
                lines.append(f"    {case['tag']}: t{evidence['from']}-{evidence['through']}, "
                             f"rival {evidence['winner'] or 'unidentified'}, "
                             f"terminal {'read' if evidence['terminal_observed'] else 'unread'}; see --json")
                if name == "Science":
                    disruptions = evidence["disrupt_rocketry_results"]
                    hits = sum(m["targeted_winner"] is True and m["succeeded"] is True for m in disruptions)
                    lines.append(f"      first observed rival launch {evidence['winner_first_observed_launch']}; "
                                 f"{hits}/{len(disruptions)} observed Disrupt Rocketry results hit that rival")
    return "\n".join(lines) + "\n"


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    origin = parser.add_mutually_exclusive_group()
    origin.add_argument("--ledger", help="read a results.jsonl file instead of fetching")
    origin.add_argument("--ref", help="read the ledger at this ref without fetching")
    parser.add_argument("--repo", default=str(live.REPO))
    parser.add_argument("--runs", type=Path, help="directory containing <tag>/summary.json and events")
    parser.add_argument("--fetch-timeout", type=float, default=600)
    parser.add_argument("--setup", choices=("continents", "duel"), default="continents")
    parser.add_argument("--level", choices=live.RUNGS, default=live.DEFAULT_LEVEL)
    parser.add_argument("--tag", action="append", default=[])
    parser.add_argument("--since", default="", help="UTC launch date, or all (default: last 7 UTC days)")
    parser.add_argument("--replay-per-loss", type=int, default=3, help="number per loss type per cohort (0: no events)")
    parser.add_argument("--gene", help="split cohorts by this tag in the decider's recorded genome (unread stays separate)")
    parser.add_argument("--json", action="store_true")
    args = parser.parse_args(argv)
    if args.replay_per_loss < 0:
        parser.error("--replay-per-loss must be nonnegative")
    since = None if args.since == "all" else args.since
    if since and (len(since) != 10 or live.parse_utc(since + "T00:00:00Z") is None):
        parser.error("--since takes YYYY-MM-DD or all")
    rows, origin = live.load(args)
    if since == "":
        times = [t for r in rows if (t := live.parse_utc(r.get("utc"))) is not None]
        since = (max(times) - dt.timedelta(days=live.DEFAULT_DAYS - 1)).date().isoformat() if times else None
    repo, ref = Path(args.repo), origin["ref"]
    difficulty = live.RUNGS.index(args.level) + 1
    selected = select(rows, args.setup, difficulty, since, args.tag)
    tags = [g["row"]["tag"] for g in selected if g["row"].get("tag")]
    summaries = {}
    for tag, _, blob in read_artifacts(repo, ref, args.runs, tags, ("summary.json",)):
        try:
            summary = read_summary(blob.read_bytes() if isinstance(blob, Path) else blob)
        except OSError:
            continue
        if summary is not None:
            summaries[tag] = summary
    report, examples = audit(rows, summaries, args.setup, difficulty, since, args.tag, args.replay_per_loss, args.gene)
    report["source"] = origin["source"]
    by_tag = {g["tag"]: g for g in examples if g["tag"]}
    entries = {g["row"].get("tag"): g["row"] for g in selected}
    for tag, name, blob in read_artifacts(repo, ref, args.runs, by_tag, ("events.jsonl.gz", "events.jsonl")):
        try:
            if name.endswith(".gz"):
                stream = gzip.open(blob, "rb") if isinstance(blob, Path) else gzip.GzipFile(fileobj=io.BytesIO(blob))
            else:
                stream = blob.open("rb")
            with stream as handle:
                by_tag[tag]["replay"] = replay(events(handle), entries[tag], by_tag[tag]["seat"])
        except (OSError, EOFError):
            by_tag[tag]["replay"] = None
    for case in examples:
        case.pop("seat")
    for cohort in report["cohorts"]:
        for finding in cohort["findings"].values():
            finding["replays_read"] = sum(bool(case.get("replay")) for case in finding["replay_cases"])
    print(json.dumps(report, indent=2) if args.json else render(report), end="\n" if args.json else "")
    return 0


if __name__ == "__main__":
    sys.exit(main())
