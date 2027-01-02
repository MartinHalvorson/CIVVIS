#!/usr/bin/env python3
"""Deal several live rules at once, say when the slot is idle, and read them back.

A real Civilization VI game used to carry one rule under test. It now carries
up to `MAX_RULES`, each dealt on or off by its own hash of the game's tag
(`civ6_civvis_climb.screen_arm`), so every game is evidence about all of them.

    python3 tools/live_screen.py check             # what this host's slot deals; exit 1 when a rule is idle
    python3 tools/live_screen.py check a,b,c       # the same for a list you are thinking of setting
    python3 tools/live_screen.py health [--json]   # read-only slot occupancy, queue depth, idle streak, top candidates
    python3 tools/live_screen.py refill --dry-run  # preview safe slot replenishment without mutating host files
    python3 tools/live_screen.py refill --apply    # explicitly refill slot atomically up to MAX_RULES
    python3 tools/live_screen.py read --since 2026-12-22        # every rule dealt since then
    python3 tools/live_screen.py read a b --since 2026-12-11    # these rules only
    python3 tools/live_screen.py power --since 2026-12-01       # games the grade needs against wins

THE SLOT. `deploy/live-screen-slot.txt` holds the versioned default tags on one
line, separated by commas (`docs/LIVE_SCREEN.md`); a non-empty local
`.civvis-live-screen-gene` file in the host's home directory overrides it.
`deal` decides which of them a game can carry.
Two rules that touch the same decision are never dealt together: with both on,
neither one's effect is its own. `deploy/live-screen-rules.txt` names the
decision of every rule that may share a game.

AN IDLE RULE IS LOUD. A rule that is also on the force list is played by every
game, so its coin decides nothing. That cost all of 2026-12-22 and only one log
line said so. Now `check` exits 1, the supervisor's log and the climb say
`LIVE SCREEN SLOT IDLE`, the game's summary keeps the reason (`screen_idle`),
and `tools/live_status.py` prints it first.

THE READING (`effects`). One regression over the games, for all the rules at
once: the result on each rule's arm, with the other rules' arms and the game's
setup (level, map, rival AI, lane, victories off) in the same fit. The coins
are independent, so this only removes the noise of an uneven deal. Intervals
use the HC3 error, which does not assume equal scatter in easy and hard setups.

THE GRADE (`grade`), 0 to 1 for every finished game: 0.3 of it is the result
and 0.7 the board at turn 150, our science, production, population and cities
against the best rival's. A win at turn 120 is 1 and an elimination at turn 90
is 0. It tells games apart that a win rate cannot. `power` measures what that
is worth on differences the ledger already holds. A rule that only acts late
(a victory lane's own endgame) shows in wins first: read both lines.
"""

from __future__ import annotations

import argparse
from collections.abc import Iterable
import datetime as dt
import itertools
import json
import math
import os
import random
import re
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

REPO = Path(__file__).resolve().parent.parent
MENU = REPO / "deploy" / "live-screen-rules.txt"
SLOT = Path.home() / ".civvis-live-screen-gene"
REPO_SLOT = REPO / "deploy" / "live-screen-slot.txt"
LOCAL_FORCE = Path.home() / ".civvis-live-force-on"
REPO_FORCE = REPO / "deploy" / "live-force-on.txt"

#: Every game plays about half the dealt rules away from the deployed seat, and
#: n rules make n(n-1)/2 pairs that could interfere. Four rules is six pairs.
MAX_RULES = 4
#: What a rule can decide. A rule may name several; two rules that share one
#: are never dealt together.
DECISIONS = ("army orders", "city production", "civics and policies", "congress", "diplomacy",
             "gold purchases", "religion", "research", "settling", "trade deals")
#: The words every tool prints for an idle rule, so one grep finds them all.
IDLE = "LIVE SCREEN SLOT IDLE"


# ─── The deal ────────────────────────────────────────────────────────────────

def split(word: str | None) -> list[str]:
    """The tags of a slot line or a `--screen-gene` word, each once, in order."""
    return list(dict.fromkeys(tag for tag in (word or "").split(",") if tag))


def menu(path: Path = MENU) -> dict[str, tuple[str, ...]]:
    """`{rule: the decisions it touches}` from the menu file: one rule a line,
    `tag = decision, decision`, `#` to the end of a line a note."""
    rules: dict[str, tuple[str, ...]] = {}
    for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        line = line.split("#", 1)[0].strip()
        if not line:
            continue
        tag, equals, words = (part.strip() for part in line.partition("="))
        decisions = tuple(word.strip() for word in words.split(",") if word.strip())
        unknown = [word for word in decisions if word not in DECISIONS]
        if not equals or not decisions or unknown or tag in rules:
            raise ValueError(f"{path.name}:{number}: expected `tag = decision`, once a tag, "
                             f"with decisions from {', '.join(DECISIONS)}: {line!r}")
        rules[tag] = decisions
    return rules


def deal(tags: list[str], with_=(), without=(), rules: dict | None = None,
         live_arm=None) -> tuple[list[str], dict[str, str]]:
    """The rules of `tags` a game can carry, and `{rule: why it is idle}` for
    the rest. The earlier rule of a pair that cannot share a game is kept."""
    import genes  # noqa: PLC0415 - the registry is read only when a rule is dealt
    import lane_force  # noqa: PLC0415

    live_arm = live_arm or genes.live_arm
    rules = menu() if rules is None else rules
    kept: list[str] = []
    idle: dict[str, str] = {}
    for tag in dict.fromkeys(tags):
        info = live_arm(tag)
        if info["arm_flag"] is None:
            idle[tag] = f"cannot be screened live: {info['reason']}"
        elif tag in with_:
            idle[tag] = ("it is on this host's force list, so every game plays it on (the batch's own arm wins); "
                         "take it off the list or out of the slot")
        elif tag in without:
            idle[tag] = "this batch withholds it, so every game plays it off (the batch's own arm wins)"
        elif len(kept) >= MAX_RULES:
            idle[tag] = f"a game carries at most {MAX_RULES} rules"
        else:
            reason = next(filter(None, (_clash(first, tag, rules, lane_force.family) for first in kept)), None)
            if reason:
                idle[tag] = reason
            else:
                kept.append(tag)
    return kept, idle


def _clash(first: str, second: str, rules: dict, family) -> str | None:
    """Why `second` may not share a game with `first`, or None."""
    if family(first) == family(second):
        return f"it is another version of {first}"
    unnamed = [tag for tag in (first, second) if tag not in rules]
    if unnamed:
        return (f"{' and '.join(unnamed)} not in deploy/{MENU.name}, so nothing says whether "
                f"it touches the same decision as {first if second in unnamed else second}")
    shared = [word for word in rules[second] if word in rules[first]]
    return f"it touches the same decision as {first}: {', '.join(shared)}" if shared else None


def arms_of(gene: str | None, arm: str | None) -> dict[str, str]:
    """`{rule: "on"|"off"}` from the paired `--screen-gene a,b --screen-arm on,off`."""
    tags, arms = split(gene), (arm or "").split(",") if arm else []
    if len(tags) != len(arms) or any(word not in ("on", "off") for word in arms):
        raise ValueError(f"--screen-gene {gene!r} and --screen-arm {arm!r} do not pair up")
    return dict(zip(tags, arms))


def idle_line(tag: str, reason: str) -> str:
    return f"⛔ {IDLE}: {tag} is dealt to no game: {reason}"


def host_slot(
    environ=None,
    *,
    slot_path: Path | None = None,
    repo_slot_path: Path | None = None,
    local_force_path: Path | None = None,
    repo_force_path: Path | None = None,
) -> tuple[list[str], list[str], str | None]:
    """This host's slot, the force list its next batch plays, and why the slot
    deals nothing at all (None when it names a rule): the reading of
    `resolve_screen_gene` in `tools/ops/civvis-game-supervisor.sh`."""
    environ = os.environ if environ is None else environ
    slot_file = SLOT if slot_path is None else Path(slot_path).expanduser()
    repo_slot = (
        Path(repo_slot_path)
        if repo_slot_path is not None
        else (REPO_SLOT if slot_path is None else None)
    )
    local_force = LOCAL_FORCE if local_force_path is None else Path(local_force_path).expanduser()
    repo_force = REPO_FORCE if repo_force_path is None else Path(repo_force_path).expanduser()
    text = slot_file.read_text(encoding="utf-8").rstrip("\n") if slot_file.is_file() else ""
    named = environ.get("CIVVIS_SCREEN_GENE", "")
    trouble = None
    if re.search(r"\s", text):
        trouble = f"{slot_file} holds a space or a second line; the slot is one line of tags with commas between"
    elif text and named and text != named:
        trouble = f"{slot_file} and CIVVIS_SCREEN_GENE name different rules"
    elif not text and not named:
        repo_text = repo_slot.read_text(encoding="utf-8").rstrip("\n") if repo_slot is not None and repo_slot.is_file() else ""
        if re.search(r"\s", repo_text):
            trouble = f"{repo_slot} holds a space or a second line; the slot is one line of tags with commas between"
        elif repo_text:
            text = repo_text
        else:
            trouble = f"{slot_file} names no rule"
    text = "" if trouble else text or named
    forced = environ.get("CIVVIS_WITH", "")
    for path in (Path(environ["CIVVIS_WITH_FILE"]) if environ.get("CIVVIS_WITH_FILE") else None,
                 local_force, repo_force):
        if not forced and path is not None and path.is_file():
            forced = path.read_text(encoding="utf-8").strip()
    return split(text), split(forced), trouble


def check(tags: list[str] | None = None, environ=None) -> tuple[list[str], list[str]]:
    """The lines `check` prints and, separately, the loud ones among them."""
    slot, forced, trouble = host_slot(environ)
    if tags is None:
        if trouble:
            loud = [f"⛔ {IDLE}: {trouble}, so live games compare nothing"]
            return loud, loud
        tags = slot
    kept, idle = deal(tags, forced)
    loud = [idle_line(tag, reason) for tag, reason in idle.items()]
    return [f"dealt: {tag}" for tag in kept] + loud, loud


# ─── Health & opt-in auto-replenishment ──────────────────────────────────────

#: Default number of newest finished games inspected for idle-streak health.
HEALTH_WINDOW = 20
#: Consecutive newest games dealt no rule that flips health into `"idle"`.
IDLE_STREAK_ALERT = 5
#: Minimum per-arm (`on` and `off`) finished games for `--retire-completed` slot rotation.
DEFAULT_MIN_ARM_GAMES = 25
#: Inter-game gap (seconds) above normal build/launch turnover counted as a long idle stall.
LONG_IDLE_GAP_S = 900.0
#: Valid one-line registry tag token for slot writes.
_TAG_RE = re.compile(r"^[a-z0-9][a-z0-9-]*$")
_STAMP_UTC_RE = re.compile(r"(20\d{2})(\d{2})(\d{2})T(\d{2})(\d{2})(\d{2})Z")


def _parse_utc_epoch(value: str | None) -> float | None:
    """Parse an ISO-8601 UTC timestamp or compact `YYYYMMDDTHHMMSSZ` tag stamp into epoch seconds."""
    if not value or not isinstance(value, str):
        return None
    text = value.strip()
    if not text:
        return None
    m = _STAMP_UTC_RE.search(text)
    if m and (len(text) == 16 or not ("-" in text and ":" in text)):
        try:
            yr, mo, dy, hr, mn, sc = (int(part) for part in m.groups())
            return dt.datetime(yr, mo, dy, hr, mn, sc, tzinfo=dt.timezone.utc).timestamp()
        except ValueError:
            pass
    try:
        iso = text[:-1] + "+00:00" if text.endswith(("Z", "z")) else text
        parsed = dt.datetime.fromisoformat(iso)
        if parsed.tzinfo is None:
            parsed = parsed.replace(tzinfo=dt.timezone.utc)
        return parsed.timestamp()
    except ValueError:
        if m:
            try:
                yr, mo, dy, hr, mn, sc = (int(part) for part in m.groups())
                return dt.datetime(yr, mo, dy, hr, mn, sc, tzinfo=dt.timezone.utc).timestamp()
            except ValueError:
                return None
        return None


def _summarize_idle_gaps(records: list[dict], *, long_gap_s: float = LONG_IDLE_GAP_S) -> dict:
    """Compute active runtime vs inter-game idle gap duty cycle across finished games."""
    spans: list[tuple[float, float]] = []
    for rec in records:
        start_ep = rec.get("started_epoch")
        finish_ep = rec.get("finished_epoch")
        if isinstance(start_ep, (int, float)) and isinstance(finish_ep, (int, float)) and finish_ep >= start_ep:
            spans.append((float(start_ep), float(finish_ep)))
    spans.sort(key=lambda pair: (pair[0], pair[1]))
    gaps: list[float] = []
    prev_end: float | None = None
    for start, end in spans:
        if prev_end is not None:
            gaps.append(max(0.0, start - prev_end))
        prev_end = max(prev_end, end) if prev_end is not None else end
    idle_gap_s = sum(gaps)
    # Parallel games contribute wall time once, even when one spans another.
    total_s = prev_end - spans[0][0] if prev_end is not None else 0.0
    active_s = total_s - idle_gap_s
    return {
        "measured_games": len(spans),
        "measured_gaps": len(gaps),
        "active_s": round(active_s, 1),
        "idle_gap_s": round(idle_gap_s, 1),
        "idle_share": round(idle_gap_s / total_s, 4) if total_s > 0 else None,
        "mean_gap_s": round(idle_gap_s / len(gaps), 1) if gaps else None,
        "max_gap_s": round(max(gaps), 1) if gaps else None,
        "long_idle_gaps": sum(1 for gap in gaps if gap >= long_gap_s),
        "long_gap_threshold_s": float(long_gap_s),
    }


def _git_readonly(repo: Path, *args: str, timeout: float = 30.0) -> bytes | None:
    try:
        completed = subprocess.run(
            ["git", "-C", str(repo), *args],
            capture_output=True,
            timeout=timeout,
            check=False,
            env={**os.environ, "GIT_NO_LAZY_FETCH": "1", "GIT_TERMINAL_PROMPT": "0"},
        )
    except (OSError, subprocess.SubprocessError):
        return None
    return completed.stdout if completed.returncode == 0 else None


def recent_screen_activity(
    *,
    cache: Path | None = None,
    ref: str | None = None,
    repo: Path = REPO,
    window: int = HEALTH_WINDOW,
    since: str | None = None,
) -> dict:
    """Read-only idle-streak and arm-count diagnostics over the newest finished games.

    Never pulls from the network. Reads either a local pulled runs cache
    (`cache`) or a local git ledger ref (`ref`, e.g. `refs/remotes/origin/ledger`).
    """
    out: dict = {
        "available": False,
        "source": None,
        "window": max(1, int(window)),
        "games": 0,
        "undealt_games": 0,
        "idle_streak": 0,
        "dealt_rules": {},
        "reported_idle": {},
        "idle_gaps": _summarize_idle_gaps([]),
    }
    records: list[dict] = []
    if cache is not None:
        cache_path = Path(cache).expanduser()
        if cache_path.is_dir():
            loaded = read_games(cache_path, since=since)
            records = [
                {
                    "tag": game["tag"],
                    "arms": dict(game.get("arms") or {}),
                    "idle": {},
                    "started_epoch": _parse_utc_epoch(game.get("started_utc") or game["tag"]),
                    "finished_epoch": _parse_utc_epoch(game.get("finished_utc")),
                }
                for game in reversed(loaded)
            ][: out["window"]]
            out["available"] = True
            out["source"] = f"cache:{cache_path}"
    elif ref:
        results_blob = _git_readonly(repo, "show", f"{ref}:results.jsonl")
        if results_blob is not None:
            import live_status  # noqa: PLC0415

            rows = live_status.parse_rows(results_blob.decode("utf-8", "replace"))
            counted = live_status.games(rows)
            if since:
                counted = [game for game in counted if launched_from({"tag": game["key"]}, since)]
            newest = sorted(
                counted,
                key=lambda game: str(live_status.last_segment(game).get("utc") or ""),
                reverse=True,
            )[: out["window"]]
            for game in newest:
                last = live_status.last_segment(game)
                # As in read_games, the launch owns the deal and the last
                # segment supplies the finish. A reload can omit the arms.
                clean_arms: dict[str, str] = {}
                tags = {str(row.get("tag") or game["key"]) for row in game["runs"]}
                final_tag = str(last.get("tag") or game["key"])
                tags.add(game["key"])
                start = None
                final = None
                for tag in sorted(tags, key=lambda t: (live_status.segment(t), t)):
                    if live_status.segment(tag) > live_status.segment(final_tag):
                        break
                    blob = _git_readonly(repo, "show", f"{ref}:runs/{tag}/summary.json")
                    if blob is None:
                        continue
                    try:
                        summary = json.loads(blob)
                    except ValueError:
                        continue
                    if not isinstance(summary, dict):
                        continue
                    if tag == game["key"]:
                        start = summary.get("started_utc")
                    if tag == final_tag:
                        final = summary
                    arms = summary.get("screen_arms") or {summary.get("screen_gene"): summary.get("screen_arm")}
                    for rule, arm in arms.items():
                        if rule and arm in ("on", "off"):
                            clean_arms.setdefault(str(rule), arm)
                if final is None:
                    continue
                clean_idle = {str(k): str(v) for k, v in (final.get("screen_idle") or {}).items()}
                records.append({
                    "tag": game["key"],
                    "arms": clean_arms,
                    "idle": clean_idle,
                    "started_epoch": _parse_utc_epoch(start or game["key"]),
                    "finished_epoch": _parse_utc_epoch(final.get("finished_utc") or str(last.get("utc") or "")),
                })
            out["available"] = True
            out["source"] = f"ref:{ref}"

    if not out["available"]:
        return out

    dealt_rules: dict[str, dict[str, int]] = {}
    reported_idle: dict[str, str] = {}
    undealt = 0
    streak = 0
    streak_open = True
    for rec in records:
        arms = rec["arms"]
        if not arms:
            undealt += 1
            if streak_open:
                streak += 1
        else:
            streak_open = False
            for rule, arm in arms.items():
                dealt_rules.setdefault(rule, {"on": 0, "off": 0})[arm] += 1
        for rule, reason in rec["idle"].items():
            reported_idle.setdefault(rule, reason)

    out["games"] = len(records)
    out["undealt_games"] = undealt
    out["idle_streak"] = streak
    out["dealt_rules"] = dealt_rules
    out["reported_idle"] = reported_idle
    out["idle_gaps"] = _summarize_idle_gaps(records)
    return out


def ranking_candidates(
    *,
    repo: Path = REPO,
    excluded: Iterable[str] = (),
    with_: Iterable[str] = (),
    without: Iterable[str] = (),
    menu_rules: dict[str, tuple[str, ...]] | None = None,
    live_arm=None,
    limit: int = 10,
    skip_family_collisions: bool = True,
) -> list[dict]:
    """Top eligible unarmed default-OFF candidates from `GENE_HEURISTIC_RANKING.md` / `genome_audit.py`.

    Skips candidates whose version family already has a default-ON or force-armed
    sibling (`skip_family_collisions=True`) so recommendations never suggest
    superseded or clobbering versions.
    """
    import genes  # noqa: PLC0415
    import genome_audit  # noqa: PLC0415

    probe_arm = live_arm or genes.live_arm
    rules_map = menu() if menu_rules is None else menu_rules
    skip_tags = set(excluded) | set(with_) | set(without)

    raw_opportunities: list[dict] = []
    try:
        audit = genome_audit.audit_repo(repo)
        raw_opportunities = list(audit.get("unarmed_opportunities") or ())
    except OSError:
        raw_opportunities = []

    if not raw_opportunities:
        ranking_file = Path(repo) / genome_audit.RANKING_MD
        if ranking_file.is_file():
            rows = genome_audit.parse_ranking(ranking_file.read_text(encoding="utf-8"))
            for tag, row in sorted(
                rows.items(),
                key=lambda item: (
                    -(item[1].diff_pp if item[1].diff_pp is not None else -999.0),
                    -(item[1].p_gt_0 if item[1].p_gt_0 is not None else 0.0),
                    item[0],
                ),
            ):
                if row.default_on or row.diff_pp is None or row.diff_pp <= 0.0:
                    continue
                raw_opportunities.append({
                    "tag": tag,
                    "rank": row.rank,
                    "diff_pp": row.diff_pp,
                    "p_gt_0": row.p_gt_0,
                    "batches": list(row.batches),
                    "kind": "opt_in",
                    "family_default_on": [],
                    "family_armed": [],
                })

    candidates: list[dict] = []
    for item in raw_opportunities:
        tag = str(item.get("tag") or "")
        if not tag or tag in skip_tags:
            continue
        fam_def = list(item.get("family_default_on") or ())
        fam_armed = list(item.get("family_armed") or ())
        if skip_family_collisions and (fam_def or fam_armed):
            continue
        info = probe_arm(tag)
        if info.get("arm_flag") is None:
            continue
        on_menu = tag in rules_map
        candidates.append({
            "tag": tag,
            "rank": item.get("rank"),
            "diff_pp": item.get("diff_pp"),
            "p_gt_0": item.get("p_gt_0"),
            "batches": list(item.get("batches") or ()),
            "kind": item.get("kind"),
            "on_menu": on_menu,
            "decisions": list(rules_map[tag]) if on_menu else [],
            "needs_menu_entry": not on_menu,
            "family_default_on": fam_def,
            "family_armed": fam_armed,
        })
        if len(candidates) >= max(1, int(limit)):
            break
    return candidates


def _ranking_diff_map(repo: Path) -> dict[str, float]:
    import genome_audit  # noqa: PLC0415

    ranking_file = Path(repo) / genome_audit.RANKING_MD
    if not ranking_file.is_file():
        return {}
    try:
        rows = genome_audit.parse_ranking(ranking_file.read_text(encoding="utf-8"))
    except OSError:
        return {}
    return {tag: row.diff_pp for tag, row in rows.items() if row.diff_pp is not None}


def health(
    *,
    slot_path: Path | None = None,
    repo_slot_path: Path | None = None,
    local_force_path: Path | None = None,
    repo_force_path: Path | None = None,
    menu_path: Path | None = None,
    repo: Path = REPO,
    environ=None,
    cache: Path | None = None,
    ref: str | None = None,
    window: int = HEALTH_WINDOW,
    since: str | None = None,
    idle_streak_alert: int = IDLE_STREAK_ALERT,
    candidate_limit: int = 10,
    strict: bool = False,
    live_arm=None,
    rules: dict[str, tuple[str, ...]] | None = None,
) -> dict:
    """Deterministic, read-only health & queue-depth diagnostics for the live screen slot."""
    env_map = os.environ if environ is None else environ
    resolved_slot = SLOT if slot_path is None else Path(slot_path).expanduser()
    resolved_repo_slot = (
        Path(repo_slot_path)
        if repo_slot_path is not None
        else (REPO_SLOT if slot_path is None else None)
    )
    slot_tags, forced_tags, trouble = host_slot(
        env_map,
        slot_path=slot_path,
        repo_slot_path=repo_slot_path,
        local_force_path=local_force_path,
        repo_force_path=repo_force_path,
    )
    local_text = resolved_slot.read_text(encoding="utf-8").rstrip("\n") if resolved_slot.is_file() else ""
    effective_slot = (
        resolved_repo_slot
        if (resolved_repo_slot is not None and not local_text and not env_map.get("CIVVIS_SCREEN_GENE") and resolved_repo_slot.is_file())
        else resolved_slot
    )
    withheld_tags = split(env_map.get("CIVVIS_WITHOUT", ""))
    rules_map = menu(MENU if menu_path is None else Path(menu_path)) if rules is None else rules

    dealt, idle = deal(
        slot_tags,
        with_=forced_tags,
        without=withheld_tags,
        rules=rules_map,
        live_arm=live_arm,
    ) if not trouble else ([], {})

    open_slots = max(0, MAX_RULES - len(dealt))
    menu_active = [tag for tag in rules_map if tag in dealt]
    menu_eligible: list[dict] = []
    menu_blocked: dict[str, str] = {}

    for tag, decisions in rules_map.items():
        if tag in dealt:
            continue
        trial_kept, trial_idle = deal(
            [*dealt, tag],
            with_=forced_tags,
            without=withheld_tags,
            rules=rules_map,
            live_arm=live_arm,
        )
        if tag in trial_kept:
            menu_eligible.append({"tag": tag, "decisions": list(decisions)})
        else:
            menu_blocked[tag] = trial_idle.get(tag, "ineligible")

    # Greedy orthogonal refill batch from the menu that fits inside open_slots.
    refill_kept, _ = deal(
        [*dealt, *(item["tag"] for item in menu_eligible)],
        with_=forced_tags,
        without=withheld_tags,
        rules=rules_map,
        live_arm=live_arm,
    )
    menu_refill_plan = [
        {"tag": tag, "decisions": list(rules_map[tag])}
        for tag in refill_kept
        if tag not in dealt
    ]

    recent = recent_screen_activity(cache=cache, ref=ref, repo=repo, window=window, since=since)
    top_ranking = ranking_candidates(
        repo=repo,
        excluded=dealt,
        with_=forced_tags,
        without=withheld_tags,
        menu_rules=rules_map,
        live_arm=live_arm,
        limit=candidate_limit,
    )

    next_candidate: dict | None = None
    if menu_refill_plan:
        first_menu = menu_refill_plan[0]
        next_candidate = {"source": "menu", **first_menu}
    elif top_ranking:
        next_candidate = {"source": "ranking", **top_ranking[0]}

    alerts: list[str] = []
    if trouble:
        alerts.append(f"⛔ {IDLE}: {trouble}, so live games compare nothing")
    elif not dealt:
        alerts.append(f"⛔ {IDLE}: slot deals 0 of {MAX_RULES} rules")
    for tag, reason in idle.items():
        alerts.append(idle_line(tag, reason))
    if recent["available"] and recent["games"] > 0 and recent["undealt_games"] > 0:
        alerts.append(
            f"⛔ {IDLE}: {recent['undealt_games']} of the newest {recent['games']} games "
            f"were dealt no rule (current idle streak: {recent['idle_streak']})"
        )
    for tag, reason in recent["reported_idle"].items():
        alerts.append(f"recent ledger: {idle_line(tag, reason)}")

    streak_breached = (
        recent["available"]
        and recent["games"] > 0
        and recent["idle_streak"] >= max(1, int(idle_streak_alert))
    )
    if trouble or not dealt or streak_breached:
        status = "idle"
    elif idle or (recent["available"] and recent["undealt_games"] > 0):
        status = "degraded"
    elif open_slots > 0 and (menu_refill_plan or top_ranking):
        status = "underfilled"
    else:
        status = "healthy"

    unhealthy = status == "idle" or bool(idle) or (strict and status in ("degraded", "underfilled"))
    return {
        "status": status,
        "exit_code": 1 if unhealthy else 0,
        "slot": {
            "path": str(effective_slot),
            "tags": slot_tags,
            "dealt": dealt,
            "idle": idle,
            "trouble": trouble,
            "active_count": len(dealt),
            "capacity": MAX_RULES,
            "open_slots": open_slots,
            "forced_count": len(forced_tags),
            "withheld": withheld_tags,
        },
        "queue": {
            "menu_total": len(rules_map),
            "menu_active": menu_active,
            "menu_eligible": menu_eligible,
            "menu_refill_plan": menu_refill_plan,
            "menu_blocked": menu_blocked,
            "remaining_eligible_count": len(menu_eligible),
        },
        "recent": recent,
        "ranking_candidates": top_ranking,
        "next_candidate": next_candidate,
        "alerts": alerts,
    }


def format_health(report: dict) -> str:
    """Human-readable diagnostics for `live_screen.py health`."""
    slot = report["slot"]
    queue = report["queue"]
    recent = report["recent"]
    lines = list(report["alerts"])
    lines.append(
        f"live screen health: {report['status'].upper()} — "
        f"{slot['active_count']}/{slot['capacity']} active slot(s) "
        f"({slot['open_slots']} open), {queue['remaining_eligible_count']} eligible queued menu rule(s)"
    )
    if slot["dealt"]:
        lines.append("  dealt: " + ", ".join(slot["dealt"]))
    if queue["menu_refill_plan"]:
        lines.append(
            "  ready to refill from menu: "
            + ", ".join(
                f"{item['tag']} ({'/'.join(item['decisions'])})"
                for item in queue["menu_refill_plan"]
            )
        )
    if recent["available"]:
        gaps = recent.get("idle_gaps") or {}
        gap_note = ""
        if gaps.get("idle_share") is not None:
            gap_note = (
                f", host_idle={100.0 * gaps['idle_share']:.1f}% "
                f"(max_gap={_format_age(gaps.get('max_gap_s'))}, "
                f"long_gaps={gaps.get('long_idle_gaps', 0)})"
            )
        lines.append(
            f"  recent ({recent['source']}): {recent['games']} newest games, "
            f"{recent['undealt_games']} undealt, idle_streak={recent['idle_streak']}{gap_note}"
        )
    if report["next_candidate"]:
        nxt = report["next_candidate"]
        extra = ""
        if nxt["source"] == "ranking" and nxt.get("diff_pp") is not None:
            extra = f" (rank #{nxt.get('rank')}, diff {nxt['diff_pp']:+.2f} pp, P>0 {nxt.get('p_gt_0')}%)"
        elif nxt.get("decisions"):
            extra = f" ({', '.join(nxt['decisions'])})"
        lines.append(f"  next top candidate [{nxt['source']}]: {nxt['tag']}{extra}")
    if report["ranking_candidates"]:
        top3 = ", ".join(
            f"{c['tag']} ({c['diff_pp']:+.2f}pp)" if c.get("diff_pp") is not None else c["tag"]
            for c in report["ranking_candidates"][:3]
        )
        lines.append(f"  top ranking unarmed candidates: {top3}")
    return "\n".join(lines)


#: Default self-play hold file inspected read-only for inline health reporting.
DEFAULT_HOLD_FILE = Path.home() / ".civvis-self-play-reserved.json"


def _format_age(seconds: float | None) -> str:
    """Compact human-readable duration such as `45s`, `12m`, `3.4h`, `2.1d`."""
    if seconds is None or not math.isfinite(seconds) or seconds < 0:
        return "unknown"
    if seconds < 90:
        return f"{int(round(seconds))}s"
    if seconds < 5400:
        return f"{seconds / 60.0:.0f}m"
    if seconds < 48 * 3600:
        return f"{seconds / 3600.0:.1f}h"
    return f"{seconds / 86400.0:.1f}d"


def _inspect_scoreboard_status(
    scoreboard_path: Path | None = None,
    *,
    max_age_s: float | None = None,
    now: float | None = None,
) -> dict:
    """Read-only scoreboard snapshot freshness summary for inline status output."""
    import scoreboard_scheduler  # noqa: PLC0415

    resolved = (
        scoreboard_scheduler.DEFAULT_SCOREBOARD
        if scoreboard_path is None
        else Path(scoreboard_path).expanduser()
    )
    limit = (
        float(scoreboard_scheduler.DEFAULT_MAX_SCOREBOARD_AGE_S)
        if max_age_s is None
        else float(max_age_s)
    )
    if not resolved.exists():
        return {
            "path": str(resolved),
            "status": "missing",
            "fresh": False,
            "age_s": None,
            "age_human": "missing",
            "max_age_s": limit,
            "embedded_utc": None,
            "reasons": [f"scoreboard snapshot missing ({resolved})"],
        }
    try:
        data = json.loads(resolved.read_text(encoding="utf-8"))
        if not isinstance(data, dict):
            raise ValueError("scoreboard snapshot root is not a JSON object")
        info = scoreboard_scheduler.inspect_scoreboard_freshness(
            str(resolved), data, max_age_s=limit, now=now
        )
    except (OSError, ValueError) as error:
        return {
            "path": str(resolved),
            "status": "unreadable",
            "fresh": False,
            "age_s": None,
            "age_human": "unreadable",
            "max_age_s": limit,
            "embedded_utc": None,
            "reasons": [f"scoreboard snapshot unreadable: {error}"],
        }
    age_s = info.get("age_s")
    is_fresh = bool(info.get("fresh"))
    return {
        "path": str(resolved),
        "status": "fresh" if is_fresh else "stale",
        "fresh": is_fresh,
        "age_s": age_s,
        "age_human": _format_age(age_s),
        "max_age_s": limit,
        "embedded_utc": info.get("embedded_utc"),
        "reasons": list(info.get("reasons") or ()),
    }


def _inspect_hold_reason(hold_path: Path | None, *, now: float | None = None) -> str | None:
    """Read-only check for an active self-play / cooldown hold file."""
    if hold_path is None:
        return None
    resolved = Path(hold_path).expanduser()
    if not resolved.is_file():
        return None
    try:
        payload = json.loads(resolved.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return None
    if not isinstance(payload, dict):
        return None
    now_epoch = dt.datetime.now(dt.timezone.utc).timestamp() if now is None else float(now)
    expires = payload.get("expires_epoch")
    if isinstance(expires, (int, float)) and not isinstance(expires, bool):
        remaining = float(expires) - now_epoch
        if remaining <= 0:
            return None
        owner = str(payload.get("owner") or payload.get("reason") or "hold")
        return f"active hold ({owner}, {_format_age(remaining)} left)"
    expires_utc = payload.get("expires_utc")
    if isinstance(expires_utc, str) and expires_utc.strip():
        try:
            iso = expires_utc.strip()
            if iso.endswith(("Z", "z")):
                iso = iso[:-1] + "+00:00"
            parsed = dt.datetime.fromisoformat(iso)
            if parsed.tzinfo is None:
                parsed = parsed.replace(tzinfo=dt.timezone.utc)
            remaining = parsed.timestamp() - now_epoch
            if remaining <= 0:
                return None
            owner = str(payload.get("owner") or payload.get("reason") or "hold")
            return f"active hold ({owner}, {_format_age(remaining)} left)"
        except ValueError:
            return None
    return None


def inline_health_summary(
    *,
    slot_path: Path | None = None,
    repo_slot_path: Path | None = None,
    local_force_path: Path | None = None,
    repo_force_path: Path | None = None,
    menu_path: Path | None = None,
    scoreboard_path: Path | None = None,
    hold_path: Path | None = None,
    repo: Path = REPO,
    environ=None,
    cache: Path | None = None,
    ref: str | None = None,
    window: int = HEALTH_WINDOW,
    since: str | None = None,
    candidate_limit: int = 5,
    max_scoreboard_age_s: float | None = None,
    now: float | None = None,
    live_arm=None,
    rules: dict[str, tuple[str, ...]] | None = None,
) -> dict:
    """Compact read-only health snapshot for inline rendering in `live_status.py`."""
    env_map = os.environ if environ is None else environ
    report = health(
        slot_path=slot_path,
        repo_slot_path=repo_slot_path,
        local_force_path=local_force_path,
        repo_force_path=repo_force_path,
        menu_path=menu_path,
        repo=repo,
        environ=env_map,
        cache=cache,
        ref=ref,
        window=window,
        since=since,
        candidate_limit=candidate_limit,
        live_arm=live_arm,
        rules=rules,
    )
    resolved_sb = scoreboard_path
    if resolved_sb is None and env_map.get("CIVVIS_SCOREBOARD_LIVE_FILE"):
        resolved_sb = Path(env_map["CIVVIS_SCOREBOARD_LIVE_FILE"])
    sb = _inspect_scoreboard_status(resolved_sb, max_age_s=max_scoreboard_age_s, now=now)
    resolved_hold = hold_path
    if resolved_hold is None and env_map.get("CIVVIS_SELF_PLAY_RESERVED_FILE"):
        resolved_hold = Path(env_map["CIVVIS_SELF_PLAY_RESERVED_FILE"])
    hold_reason = _inspect_hold_reason(resolved_hold, now=now)

    slot = report["slot"]
    queue = report["queue"]
    rules_map = menu(MENU if menu_path is None else Path(menu_path)) if rules is None else rules
    _, forced_tags, _ = host_slot(
        env_map,
        slot_path=slot_path,
        repo_slot_path=repo_slot_path,
        local_force_path=local_force_path,
        repo_force_path=repo_force_path,
    )
    withheld_tags = split(env_map.get("CIVVIS_WITHOUT", ""))
    queued_backlog = [
        tag for tag in rules_map
        if tag not in slot["dealt"]
        and deal([tag], with_=forced_tags, without=withheld_tags, rules=rules_map, live_arm=live_arm)[0] == [tag]
    ]
    next_wave_orthogonal, _ = deal(
        queued_backlog,
        with_=forced_tags,
        without=withheld_tags,
        rules=rules_map,
        live_arm=live_arm,
    )

    blocks: list[str] = []
    if slot["trouble"]:
        blocks.append(slot["trouble"])
    for tag, reason in slot["idle"].items():
        blocks.append(f"{tag}: {reason}")
    if sb["status"] == "stale":
        blocks.append(f"scoreboard stale ({sb['age_human']} > {_format_age(sb['max_age_s'])})")
    elif sb["status"] == "unreadable":
        blocks.append(sb["reasons"][0])
    if hold_reason:
        blocks.append(hold_reason)

    return {
        "status": report["status"],
        "occupancy": f"{slot['active_count']}/{slot['capacity']}",
        "active_count": slot["active_count"],
        "capacity": slot["capacity"],
        "open_slots": slot["open_slots"],
        "dealt": list(slot["dealt"]),
        "idle": dict(slot["idle"]),
        "trouble": slot["trouble"],
        "queued_orthogonal_count": len(queue["menu_refill_plan"]),
        "queued_eligible_count": queue["remaining_eligible_count"],
        "queued_backlog_count": len(queued_backlog),
        "ready_candidates": [item["tag"] for item in queue["menu_refill_plan"]],
        "next_wave_candidates": next_wave_orthogonal,
        "top_ranking_candidates": [c["tag"] for c in report["ranking_candidates"][:3]],
        "scoreboard": sb,
        "cooldown_or_hold": hold_reason,
        "idle_gaps": (report.get("recent") or {}).get("idle_gaps"),
        "blocks": blocks,
    }


def format_inline_health(summary: dict) -> list[str]:
    """Concise 1-2 line operator summary for inline display in `live_status.py`."""
    status = str(summary.get("status") or "unknown").upper()
    occ = summary.get("occupancy") or f"{summary.get('active_count', 0)}/{summary.get('capacity', MAX_RULES)}"
    open_slots = int(summary.get("open_slots", 0))
    queued_orth = int(summary.get("queued_orthogonal_count", 0))
    queued_elig = int(summary.get("queued_eligible_count", 0))
    queued_backlog = int(summary.get("queued_backlog_count", queued_elig))
    ready = list(summary.get("ready_candidates") or ())
    next_wave = list(summary.get("next_wave_candidates") or ())
    ranking = list(summary.get("top_ranking_candidates") or ())
    sb = summary.get("scoreboard") or {}
    sb_status = sb.get("status") or "missing"
    if sb_status == "fresh":
        sb_text = f"scoreboard fresh ({sb.get('age_human', '?')} old)"
    elif sb_status == "stale":
        sb_text = f"scoreboard STALE ({sb.get('age_human', '?')} > {_format_age(sb.get('max_age_s'))})"
    else:
        sb_text = f"scoreboard {sb_status}"

    parts = [f"live screen health: {status} {occ} slots ({open_slots} open)"]
    if open_slots > 0:
        parts.append(f"{queued_orth} queued orthogonal ({queued_elig} eligible)")
        if ready:
            parts.append("ready: " + ", ".join(ready[:MAX_RULES]))
        elif ranking:
            parts.append("top ranking: " + ", ".join(ranking[:3]))
    else:
        parts.append(f"{len(next_wave)} queued orthogonal next-wave ({queued_backlog} menu backlog)")
        if next_wave:
            parts.append("next: " + ", ".join(next_wave[:MAX_RULES]))
    parts.append(sb_text)
    gaps = summary.get("idle_gaps") or {}
    if gaps.get("idle_share") is not None:
        parts.append(
            f"host idle {100.0 * gaps['idle_share']:.0f}% "
            f"(max gap {_format_age(gaps.get('max_gap_s'))}, {gaps.get('long_idle_gaps', 0)} long)"
        )
    lines = ["; ".join(parts)]
    blocks = list(summary.get("blocks") or ())
    if blocks:
        lines.append("  block/cooldown: " + "; ".join(blocks))
    return lines


def plan_refill(
    *,
    slot_path: Path | None = None,
    local_force_path: Path | None = None,
    repo_force_path: Path | None = None,
    menu_path: Path | None = None,
    repo: Path = REPO,
    environ=None,
    max_rules: int = MAX_RULES,
    prefer: str = "menu",
    allow_ranking_fallback: bool = False,
    ignore_env: bool = False,
    retire_completed: bool = False,
    min_arm_games: int = DEFAULT_MIN_ARM_GAMES,
    cache: Path | None = None,
    ref: str | None = None,
    since: str | None = None,
    arm_counts: dict[str, dict[str, int]] | None = None,
    live_arm=None,
    rules: dict[str, tuple[str, ...]] | None = None,
) -> dict:
    """Compute a safe, validated slot-replenishment plan without mutating disk."""
    if max_rules < 1 or max_rules > MAX_RULES:
        raise ValueError(f"max_rules must be between 1 and {MAX_RULES}")
    if prefer not in ("menu", "ranking"):
        raise ValueError("prefer must be 'menu' or 'ranking'")
    if min_arm_games < 1:
        raise ValueError("min_arm_games must be at least 1")

    env_map = os.environ if environ is None else environ
    resolved_slot = SLOT if slot_path is None else Path(slot_path).expanduser()
    slot_tags, forced_tags, trouble = host_slot(
        env_map,
        slot_path=resolved_slot,
        local_force_path=local_force_path,
        repo_force_path=repo_force_path,
    )
    withheld_tags = split(env_map.get("CIVVIS_WITHOUT", ""))
    rules_map = menu(MENU if menu_path is None else Path(menu_path)) if rules is None else rules

    env_named = split(env_map.get("CIVVIS_SCREEN_GENE", ""))
    raw_before = (
        split(resolved_slot.read_text(encoding="utf-8").strip())
        if resolved_slot.is_file() and not re.search(r"\s", resolved_slot.read_text(encoding="utf-8").rstrip("\n"))
        else []
    )

    warnings: list[str] = []
    if trouble and "holds a space" in trouble:
        warnings.append(f"existing slot file had malformed whitespace ({resolved_slot}); rebuilding clean slot")
    elif env_named and not ignore_env:
        # Supervisor rejects slot files that disagree with CIVVIS_SCREEN_GENE env var.
        return {
            "slot_path": str(resolved_slot),
            "before": raw_before,
            "after": raw_before,
            "kept": [],
            "removed": {},
            "retired": {},
            "added": [],
            "source_by_tag": {},
            "changed": False,
            "open_slots_after": max(0, max_rules - len(raw_before)),
            "warnings": warnings,
            "error": (
                f"CIVVIS_SCREEN_GENE={','.join(env_named)} is set in environment; "
                "refusing to write a conflicting slot file (unset env or pass --ignore-env)"
            ),
        }

    kept, idle_existing = deal(
        raw_before,
        with_=forced_tags,
        without=withheld_tags,
        rules=rules_map,
        live_arm=live_arm,
    )
    kept = kept[:max_rules]
    removed = dict(idle_existing)
    retired: dict[str, dict[str, int]] = {}
    completed_tags: set[str] = set()
    if retire_completed:
        observed_counts = arm_counts
        if observed_counts is None:
            act = recent_screen_activity(cache=cache, ref=ref, repo=repo, window=10000, since=since)
            if not act["available"]:
                raise ValueError("--retire-completed requires a readable --cache or --ref")
            observed_counts = act["dealt_rules"]
        if observed_counts:
            for tag, counts in observed_counts.items():
                n_on = int((counts or {}).get("on", 0))
                n_off = int((counts or {}).get("off", 0))
                if n_on >= min_arm_games and n_off >= min_arm_games:
                    completed_tags.add(tag)
            still_active: list[str] = []
            for tag in kept:
                if tag in completed_tags:
                    c = observed_counts[tag]
                    n_on = int(c.get("on", 0))
                    n_off = int(c.get("off", 0))
                    retired[tag] = {"on": n_on, "off": n_off, "min_arm_games": min_arm_games}
                    removed[tag] = f"sample target reached ({n_on} on, {n_off} off >= {min_arm_games})"
                else:
                    still_active.append(tag)
            kept = still_active

    # Order menu candidates either by curated menu order or by GENE_HEURISTIC_RANKING.md diff_pp.
    menu_order = [tag for tag in rules_map if tag not in completed_tags]
    if prefer == "ranking":
        diffs = _ranking_diff_map(repo)
        order_index = {tag: idx for idx, tag in enumerate(menu_order)}
        menu_order.sort(key=lambda tag: (-(diffs.get(tag, -999.0)), order_index[tag]))

    proposed = list(kept)
    source_by_tag = {tag: "existing" for tag in kept}
    for tag in menu_order:
        if len(proposed) >= max_rules:
            break
        if tag in proposed:
            continue
        trial_kept, _ = deal(
            [*proposed, tag],
            with_=forced_tags,
            without=withheld_tags,
            rules=rules_map,
            live_arm=live_arm,
        )
        if tag in trial_kept:
            proposed.append(tag)
            source_by_tag[tag] = "menu"

    if not proposed and allow_ranking_fallback:
        fallback = ranking_candidates(
            repo=repo,
            excluded=completed_tags,
            with_=forced_tags,
            without=withheld_tags,
            menu_rules=rules_map,
            live_arm=live_arm,
            limit=5,
        )
        for cand in fallback:
            tag = cand["tag"]
            trial_kept, trial_idle = deal(
                [tag],
                with_=forced_tags,
                without=withheld_tags,
                rules=rules_map,
                live_arm=live_arm,
            )
            if trial_kept == [tag] and not trial_idle:
                proposed = [tag]
                source_by_tag[tag] = "ranking"
                warnings.append(
                    f"selected single unlisted ranking fallback '{tag}'; add it to "
                    f"deploy/{MENU.name} with its decision(s) to share slots with other rules"
                )
                break

    if proposed:
        verify_kept, verify_idle = deal(
            proposed,
            with_=forced_tags,
            without=withheld_tags,
            rules=rules_map,
            live_arm=live_arm,
        )
        if verify_kept != proposed or verify_idle:
            return {
                "slot_path": str(resolved_slot),
                "before": raw_before,
                "after": raw_before,
                "kept": kept,
                "removed": removed,
                "retired": retired,
                "added": [],
                "source_by_tag": source_by_tag,
                "changed": False,
                "open_slots_after": max(0, max_rules - len(raw_before)),
                "warnings": warnings,
                "error": f"refill validation failed: {verify_idle}",
            }

    added = [tag for tag in proposed if tag not in kept]
    changed = (proposed != raw_before) or (
        resolved_slot.is_file() and bool(re.search(r"\s", resolved_slot.read_text(encoding="utf-8").rstrip("\n")))
    )
    error = None
    if not proposed:
        error = (
            "no eligible menu rules available to fill an empty slot "
            "(add rules to deploy/live-screen-rules.txt or pass --allow-ranking-fallback)"
        )

    return {
        "slot_path": str(resolved_slot),
        "before": raw_before,
        "after": proposed,
        "kept": kept,
        "removed": removed,
        "retired": retired,
        "added": added,
        "source_by_tag": source_by_tag,
        "changed": changed,
        "open_slots_after": max(0, max_rules - len(proposed)),
        "warnings": warnings,
        "error": error,
    }


def apply_refill(plan: dict, *, slot_path: Path | None = None) -> Path:
    """Atomically write a validated refill plan to `slot_path`."""
    if plan.get("error"):
        raise ValueError(str(plan["error"]))
    tags = list(plan.get("after") or ())
    if not tags:
        raise ValueError("refusing to write an empty live-screen slot")
    for tag in tags:
        if not isinstance(tag, str) or not _TAG_RE.fullmatch(tag):
            raise ValueError(f"invalid live-screen tag {tag!r}")
    line = ",".join(tags) + "\n"
    if re.search(r"\s", line.rstrip("\n")):
        raise ValueError("serialized slot contains whitespace")

    target = Path(slot_path if slot_path is not None else plan["slot_path"]).expanduser()
    target.parent.mkdir(parents=True, exist_ok=True)
    temporary: str | None = None
    try:
        with tempfile.NamedTemporaryFile(
            "w",
            encoding="utf-8",
            dir=target.parent,
            prefix=f".{target.name}.",
            suffix=".tmp",
            delete=False,
        ) as handle:
            temporary = handle.name
            handle.write(line)
            handle.flush()
            os.fsync(handle.fileno())
        os.replace(temporary, target)
    except OSError:
        if temporary:
            Path(temporary).unlink(missing_ok=True)
        raise
    return target


def format_refill(plan: dict, *, applied: bool) -> str:
    mode = "APPLIED" if applied else "DRY-RUN"
    lines = [f"live screen refill [{mode}]: {plan['slot_path']}"]
    lines.append(f"  before: {','.join(plan['before']) or '<empty>'}")
    lines.append(f"  after:  {','.join(plan['after']) or '<empty>'}")
    if plan["added"]:
        lines.append("  added:  " + ", ".join(plan["added"]))
    if plan["removed"]:
        lines.append("  pruned: " + ", ".join(f"{k} ({v})" for k, v in plan["removed"].items()))
    for warning in plan["warnings"]:
        lines.append(f"  note:   {warning}")
    if plan["error"]:
        lines.append(f"  error:  {plan['error']}")
    elif not applied and plan["changed"]:
        lines.append("  (dry-run only; re-run with --apply to write atomically)")
    return "\n".join(lines)


# ─── The games ───────────────────────────────────────────────────────────────

#: The mark the grade reads and what the result weighs in it.
GRADE_TURN = 150
RESULT_SHARE = 0.3
#: Each comparison with the best rival: ours, theirs, and the amount added to
#: both so that an empty early board is not an infinite ratio.
BOARD = (("science", "rival_science", 5.0), ("production", "rival_production", 10.0),
         ("population", "rival_population", 5.0), ("cities", "rival_cities", 1.0))
#: The mean log ratio that reads 0 and 1: the 3rd and 97th percentile of the
#: 1,311 games that reached turn 150 between 2026-12-01 and 12-23. About a
#: twelfth of the best rival, and two and a half times it.
BOARD_FLOOR, BOARD_CEILING = -2.457, 0.945


def board(marks: dict | None, turn: int = GRADE_TURN) -> float | None:
    """The board at `turn` on 0..1, from a summary's `economy_marks`."""
    mark = (marks or {}).get(str(turn))
    if not isinstance(mark, dict) or any(mark.get(key) is None for row in BOARD for key in row[:2]):
        return None
    ratio = sum(math.log((max(mark[ours], 0) + floor) / (max(mark[theirs], 0) + floor))
                for ours, theirs, floor in BOARD) / len(BOARD)
    return min(1.0, max(0.0, (ratio - BOARD_FLOOR) / (BOARD_CEILING - BOARD_FLOOR)))


def grade(won: bool, last_turn: int, marks: dict | None) -> float | None:
    """0 to 1: the result and the board at `GRADE_TURN`. A game that was over
    by then has no such board and is graded on its result alone. None when it
    reached the turn and its summary kept no reading."""
    value = float(won) if last_turn < GRADE_TURN else board(marks)
    return None if value is None else RESULT_SHARE * won + (1 - RESULT_SHARE) * value


def read_games(root: Path, since: str | None = None) -> list[dict]:
    """Every finished game under a pulled ledger, from its summaries alone.

    A `-contN` run is a segment of its game: the result is the LAST segment's.
    Reading the first instead counted 28 games won after a reload as losses,
    which is most of the difference between the two published readings of
    `war-learns-the-castle`."""
    import civ6_ladder  # noqa: PLC0415
    import live_ledger  # noqa: PLC0415

    floor = re.sub(r"[-:]", "", since) if since else ""
    by_stem: dict[str, list[dict]] = {}
    for body in live_ledger.summaries(root):
        tag = str(body.get("tag") or body["_dir"].name)
        stamp = live_ledger.STAMP.search(tag)
        if floor and (stamp is None or stamp[0] < floor):
            continue
        body["tag"] = tag
        by_stem.setdefault(live_ledger.game_stem(tag), []).append(body)
    out = []
    for stem, segments in by_stem.items():
        segments.sort(key=lambda body: live_ledger.segment_index(body["tag"]))
        last = segments[-1]
        if (last.get("outcome") or {}).get("kind") not in ("victory", "defeat") and not last.get("abandoned"):
            continue  # stopped by the operator, a crash or a refused setup: no result
        marks: dict = {}
        arms: dict[str, str] = {}
        for body in segments:
            for turn, mark in (body.get("economy_marks") or {}).items():
                marks.setdefault(turn, mark)
            dealt = body.get("screen_arms") or {body.get("screen_gene"): body.get("screen_arm")}
            for tag, arm in dealt.items():
                if tag and arm in ("on", "off"):
                    arms.setdefault(tag, arm)
        won = civ6_ladder.is_win(last)
        turn = last.get("last_turn") or 0
        first_seg = segments[0]
        out.append({
            "tag": stem,
            "started_utc": first_seg.get("started_utc") or stem,
            "finished_utc": last.get("finished_utc") or "",
            "won": float(won),
            "grade": grade(won, turn, marks), "arms": arms,
            "level": str(last.get("difficulty") or "").removeprefix("DIFFICULTY_").lower(),
            "map": str(last.get("map_size") or ""), "lane": str(last.get("victory_target") or ""),
            "rival": "+".join(sorted(map(str, last.get("rival_mods") or []))) or "stock",
            "off": "+".join(sorted(map(str, last.get("victories_off") or []))) or "none",
        })
    return sorted(out, key=lambda game: game["finished_utc"])


# ─── The fit ─────────────────────────────────────────────────────────────────

#: What was decided before the first turn and moves the result: held equal.
SETUP = ("level", "map", "rival", "lane", "off")
#: A setup value with fewer games shares the reference value's column.
MIN_SETUP_GAMES = 8


def setup_columns(games: list[dict], skip=()) -> list[list[float]]:
    """An intercept and one 0/1 column for every setup value but the commonest."""
    columns = [[1.0] * len(games)]
    for key in SETUP:
        if key in skip:
            continue
        count: dict[str, int] = {}
        for game in games:
            count[game[key]] = count.get(game[key], 0) + 1
        for value in sorted(count, key=lambda v: (-count[v], v))[1:]:
            if count[value] >= MIN_SETUP_GAMES:
                columns.append([float(game[key] == value) for game in games])
    return columns


def _inverse(matrix: list[list[float]]) -> list[list[float]]:
    size = len(matrix)
    work = [row[:] + [float(i == j) for j in range(size)] for i, row in enumerate(matrix)]
    for i in range(size):
        pivot = max(range(i, size), key=lambda r: abs(work[r][i]))
        work[i], work[pivot] = work[pivot], work[i]
        lead = work[i][i]
        work[i] = [value / lead for value in work[i]]
        for r in range(size):
            if r != i and work[r][i]:
                factor = work[r][i]
                work[r] = [a - factor * b for a, b in zip(work[r], work[i])]
    return [row[size:] for row in work]


def fit(columns: list[list[float]], y: list[float]) -> list[tuple[float, float] | None]:
    """Least squares of `y` on `columns`: `(coefficient, HC3 standard error)`
    each, None for a column the ones before it already determine."""
    kept: list[int] = []
    basis: list[list[float]] = []
    for index, column in enumerate(columns):
        rest = column[:]
        for unit in basis:
            along = sum(a * b for a, b in zip(rest, unit))
            rest = [a - along * b for a, b in zip(rest, unit)]
        length = math.sqrt(sum(a * a for a in rest))
        if length > 1e-6 * math.sqrt(len(y)):
            kept.append(index)
            basis.append([a / length for a in rest])
    rows = list(zip(*(columns[index] for index in kept)))
    size = len(kept)
    inverse = _inverse([[sum(row[i] * row[j] for row in rows) for j in range(size)] for i in range(size)])
    moment = [sum(row[i] * value for row, value in zip(rows, y)) for i in range(size)]
    beta = [sum(a * b for a, b in zip(line, moment)) for line in inverse]
    spread = [0.0] * size
    for row, value in zip(rows, y):
        lift = [sum(a * b for a, b in zip(line, row)) for line in inverse]
        leverage = sum(a * b for a, b in zip(lift, row))
        if leverage < 1 - 1e-9:  # a game alone in its column says nothing about scatter
            scaled = (value - sum(a * b for a, b in zip(beta, row))) / (1 - leverage)
            for i in range(size):
                spread[i] += (lift[i] * scaled) ** 2
    out: list[tuple[float, float] | None] = [None] * len(columns)
    for place, index in enumerate(kept):
        out[index] = (beta[place], math.sqrt(spread[place]))
    return out


def effects(games: list[dict], rules: list[str], measure: str = "won") -> dict:
    """Each rule's effect on `measure`, on minus off, the others balanced, and
    the interaction of every pair dealt together. A game dealt no rule still
    says what its setup is worth: at 40 dealt games that cuts the error from
    0.136 to 0.104 (400 rules of no effect dealt over the ledger's games)."""
    used = [game for game in games if game[measure] is not None]
    dealt = sum(1 for game in used if any(rule in game["arms"] for rule in rules))
    out: dict = {"measure": measure, "games": dealt, "rules": {}, "pairs": {}}
    if dealt < 4:
        return out
    y = [game[measure] for game in used]
    columns = setup_columns(used)
    for rule in rules:  # games from before or after a rule's turn in the slot
        columns.append([float(rule in game["arms"]) for game in used])
    code = {rule: [{"on": 0.5, "off": -0.5}.get(game["arms"].get(rule), 0.0) for game in used] for rule in rules}
    first = len(columns)
    fitted = fit(columns + [code[rule] for rule in rules], y)
    for place, rule in enumerate(rules):
        arm = {side: [game[measure] for game in used if game["arms"].get(rule) == side] for side in ("on", "off")}
        found = fitted[first + place] if arm["on"] and arm["off"] else None
        out["rules"][rule] = {
            "on": len(arm["on"]), "off": len(arm["off"]),
            **{f"mean_{side}": sum(rows) / len(rows) if rows else None for side, rows in arm.items()},
            "effect": found and found[0], "error": found and found[1],
            "z": found[0] / found[1] if found and found[1] > 0 else None}
    for a, b in itertools.combinations(rules, 2):
        both = [x * z * 2 for x, z in zip(code[a], code[b])]
        if any(both):
            found = fit(columns + [code[rule] for rule in rules] + [both], y)[-1]
            out["pairs"][f"{a} x {b}"] = found[0] / found[1] if found and found[1] > 0 else None
    return out


#: The default window, and how far before `--since` the setup baseline reaches.
WINDOW_DAYS = 30


def days_before(since: str | None, days: int = WINDOW_DAYS) -> str:
    """The UTC day `days` before the day of `since` (a day or a stamp), or before now."""
    digits = re.sub(r"[^0-9]", "", since or "")[:8]
    day = (dt.datetime.strptime(digits, "%Y%m%d") if digits
           else dt.datetime.now(dt.timezone.utc))
    return (day - dt.timedelta(days=days)).strftime("%Y-%m-%d")


def launched_from(game: dict, since: str) -> bool:
    import live_ledger  # noqa: PLC0415
    stamp = live_ledger.STAMP.search(game["tag"])
    return stamp is not None and stamp[0] >= re.sub(r"[-:]", "", since)


def rules_dealt(games: list[dict]) -> list[str]:
    """Every rule the games were dealt, most games first."""
    count: dict[str, int] = {}
    for game in games:
        for rule in game["arms"]:
            count[rule] = count.get(rule, 0) + 1
    return sorted(count, key=lambda rule: (-count[rule], rule))


def two_sided_z(rules: int) -> float:
    """|z| that one of `rules` true nulls passes 5 times in 100 (Bonferroni)."""
    import live_ledger  # noqa: PLC0415
    return live_ledger.t_quantile(1000, 1 - 0.025 / max(rules, 1))


def render(reports: list[dict], rules: list[str]) -> str:
    bar = two_sided_z(len(rules))
    lines = [f"{len(rules)} rule(s); on minus off with the other rules and the setup balanced",
             f"{'rule':<46}{'measure':>8}{'on':>12}{'off':>12}{'raw':>8}{'balanced [95%]':>26}{'z':>7}"]
    for rule in rules:
        for report in reports:
            row = report["rules"].get(rule)
            if row is None:
                continue
            cells = [f"{row[f'mean_{side}']:.1%} ({row[side]})" if row[side] else "- (0)" for side in ("on", "off")]
            raw = f"{100 * (row['mean_on'] - row['mean_off']):+.1f}" if row["on"] and row["off"] else "-"
            if row["effect"] is None:
                fitted, z = "one arm, or tied to the setup", "-"
            else:
                half = 1.96 * row["error"]
                fitted = (f"{100 * row['effect']:+.1f} [{100 * (row['effect'] - half):+.1f}, "
                          f"{100 * (row['effect'] + half):+.1f}]")
                z = f"{row['z']:+.2f}" if row["z"] is not None else "-"
            lines.append(f"{rule:<46}{report['measure']:>8}{cells[0]:>12}{cells[1]:>12}{raw:>8}{fitted:>26}{z:>7}")
    lines += ["", f"A verdict needs |z| of {bar:.2f} or more"
                  + (f": {len(rules)} rules read together pass 1.96 by luck too often" if len(rules) > 1 else "")
                  + ". Read once, at the count set beforehand."]
    for report in reports:
        for pair, z in report["pairs"].items():
            if z is not None and abs(z) >= 2.5:
                lines.append(f"⚠ {report['measure']}: {pair} interact (z {z:+.1f}): "
                             "each effect depends on the other rule's arm")
    return "\n".join(lines)


# ─── What the grade is worth ─────────────────────────────────────────────────

LEVELS = ("prince", "king", "emperor", "immortal", "deity")


def contrasts(games: list[dict], least: int = 20) -> list[tuple[str, str, str]]:
    """`(setup field, value, value)` differences the ledger already holds:
    neighbouring levels, pairs of rival AIs, pairs of lanes."""
    count = {key: {} for key in ("level", "rival", "lane")}
    for game in games:
        for key in count:
            count[key][game[key]] = count[key].get(game[key], 0) + 1
    pairs = [("level", a, b) for a, b in zip(LEVELS, LEVELS[1:])]
    pairs += [(key, a, b) for key in ("rival", "lane") for a, b in itertools.combinations(sorted(count[key]), 2)]
    return [(key, a, b) for key, a, b in pairs if min(count[key].get(a, 0), count[key].get(b, 0)) >= least]


def power(games: list[dict], pairs: list[tuple[str, str, str]]) -> dict:
    """How much a game says about `pairs` through the grade against the result.

    The information in a game is (effect / scatter) squared, estimated without
    bias as (z squared - 1) / games. Its ratio is the number of times fewer
    games the grade needs for the same confidence."""
    total = {"won": 0.0, "grade": 0.0}
    clear = agree = 0
    for key, a, b in pairs:
        side = [game for game in games if game[key] in (a, b) and game["grade"] is not None]
        if len({game[key] for game in side}) < 2:
            continue
        columns = setup_columns(side, skip=(key,)) + [[float(game[key] == a) for game in side]]
        z = {}
        for measure in total:
            found = fit(columns, [game[measure] for game in side])[-1]
            z[measure] = found[0] / found[1] if found and found[1] > 0 else 0.0
            total[measure] += (z[measure] ** 2 - 1) / len(side)
        if abs(z["won"]) >= 1.96:
            clear += 1
            agree += (z["won"] > 0) == (z["grade"] > 0)
    return {"pairs": len(pairs), "clear": clear, "agree": agree,
            "ratio": total["grade"] / total["won"] if total["won"] > 0 else None}


def power_lines(games: list[dict], draws: int = 40, seed: int = 1) -> list[str]:
    """`power` for three groups of differences, each with the range that 90 of
    100 resamplings of the games fall in."""
    hard = [game for game in games if game["level"] in ("immortal", "deity")]
    lines = [f"{len(games)} finished games. How many times fewer games the grade needs than wins:"]
    for label, group, keys in (("levels and rival AIs", games, ("level", "rival")),
                               ("rival AIs, Immortal and Deity", hard, ("rival",)),
                               ("lanes (differences made late)", games, ("lane",))):
        pairs = [pair for pair in contrasts(group) if pair[0] in keys]
        whole = power(group, pairs)
        if whole["ratio"] is None:
            lines.append(f"  {label:<32} too few games")
            continue
        rng = random.Random(seed)
        drawn = sorted(ratio for ratio in (power([rng.choice(group) for _ in group], pairs)["ratio"]
                                           for _ in range(draws)) if ratio is not None)
        band = f"[{drawn[int(0.05 * len(drawn))]:.1f}, {drawn[int(0.95 * len(drawn))]:.1f}]" if drawn else "[-]"
        lines.append(f"  {label:<32} {whole['ratio']:.1f}x {band}   same sign as wins in "
                     f"{whole['agree']} of the {whole['clear']} differences wins can tell")
    return lines


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = ap.add_subparsers(dest="command", required=True)
    ck = sub.add_parser("check", help="what the slot deals on this host; exit 1 when a rule is idle")
    ck.add_argument("rules", nargs="?", default=None, help="a comma-separated list to try instead of the slot's")

    hl = sub.add_parser("health", help="read-only slot occupancy, queue depth, idle streak, and top candidates")
    hl.add_argument("--slot", type=Path, default=None, help="override slot file path (default: ~/.civvis-live-screen-gene)")
    hl.add_argument("--menu", type=Path, default=None, help="override menu file path (default: deploy/live-screen-rules.txt)")
    hl.add_argument("--cache", type=Path, default=None, help="optional local pulled runs cache for idle-streak check (no network)")
    hl.add_argument("--ref", default=None, help="optional local git ledger ref (e.g. refs/remotes/origin/ledger) for idle-streak check")
    hl.add_argument("--window", type=int, default=HEALTH_WINDOW, help=f"newest finished games to inspect (default: {HEALTH_WINDOW})")
    hl.add_argument("--since", default=None, help="first UTC launch day to count from --cache or --ref")
    hl.add_argument("--idle-streak-alert", type=int, default=IDLE_STREAK_ALERT,
                    help=f"idle streak threshold that marks health as idle (default: {IDLE_STREAK_ALERT})")
    hl.add_argument("--top", type=int, default=10, help="number of ranking candidates to include (default: 10)")
    hl.add_argument("--strict", action="store_true", help="also exit 1 when slot is degraded or underfilled")
    hl.add_argument("--json", action="store_true", help="emit machine-readable JSON diagnostics")

    rf = sub.add_parser("refill", help="safely preview or apply opt-in replenishment of the live-screen slot")
    rf_mode = rf.add_mutually_exclusive_group()
    rf_mode.add_argument("--dry-run", action="store_true", help="preview replenishment plan without writing (default)")
    rf_mode.add_argument("--apply", action="store_true", help="explicitly write the validated slot file atomically")
    rf.add_argument("--slot", type=Path, default=None, help="override slot file path (default: ~/.civvis-live-screen-gene)")
    rf.add_argument("--menu", type=Path, default=None, help="override menu file path (default: deploy/live-screen-rules.txt)")
    rf.add_argument("--max-rules", type=int, default=MAX_RULES, help=f"target active rules up to {MAX_RULES} (default: {MAX_RULES})")
    rf.add_argument("--prefer", choices=("menu", "ranking"), default="menu",
                    help="order eligible menu rules by menu order or GENE_HEURISTIC_RANKING.md diff (default: menu)")
    rf.add_argument("--allow-ranking-fallback", action="store_true",
                    help="if slot is empty and no menu rules are eligible, select 1 top-ranked unarmed gene")
    rf.add_argument("--ignore-env", action="store_true", help="ignore CIVVIS_SCREEN_GENE env conflict check")
    rf.add_argument("--retire-completed", action="store_true",
                    help="retire slot rules that reached >= --min-arm-games finished ON and OFF games")
    rf.add_argument("--min-arm-games", type=int, default=DEFAULT_MIN_ARM_GAMES,
                    help=f"per-arm ON and OFF sample floor for --retire-completed (default: {DEFAULT_MIN_ARM_GAMES})")
    rf.add_argument("--cache", type=Path, default=None, help="local pulled runs cache for --retire-completed")
    rf.add_argument("--ref", default=None, help="local git ledger ref for --retire-completed")
    rf.add_argument("--since", default=None, help="first UTC launch day to count from --cache or --ref")
    rf.add_argument("--json", action="store_true", help="emit JSON output")

    for name, words in (("read", "each dealt rule's effect"), ("power", "games the grade needs against wins")):
        each = sub.add_parser(name, help=words)
        if name == "read":
            each.add_argument("rules", nargs="*", help="only these rules (default: every rule dealt)")
        each.add_argument("--since", default=None,
                          help=f"games launched from this UTC day or stamp on (default: {WINDOW_DAYS} days ago)")
        each.add_argument("--cache", type=Path, default=None, help="where pulled runs live")
        each.add_argument("--no-pull", action="store_true", help="read the cache as it is")
        each.add_argument("--level", default=None, help="only this level, such as deity")
        each.add_argument("--lane", default=None, help="only this victory lane")
    args = ap.parse_args(argv)
    if args.command == "check":
        lines, loud = check(split(args.rules) if args.rules else None)
        print("\n".join(lines))
        return 1 if loud else 0
    if args.command == "health":
        report = health(
            slot_path=args.slot,
            menu_path=args.menu,
            cache=args.cache,
            ref=args.ref,
            window=args.window,
            since=args.since,
            idle_streak_alert=args.idle_streak_alert,
            candidate_limit=args.top,
            strict=args.strict,
        )
        if args.json:
            print(json.dumps(report, indent=2, sort_keys=True))
        else:
            print(format_health(report))
        return int(report["exit_code"])
    if args.command == "refill":
        try:
            plan = plan_refill(
                slot_path=args.slot,
                menu_path=args.menu,
                max_rules=args.max_rules,
                prefer=args.prefer,
                allow_ranking_fallback=args.allow_ranking_fallback,
                ignore_env=args.ignore_env,
                retire_completed=args.retire_completed,
                min_arm_games=args.min_arm_games,
                cache=args.cache,
                ref=args.ref,
                since=args.since,
            )
        except ValueError as error:
            print(f"live_screen: {error}", file=sys.stderr)
            return 2
        applied = False
        if args.apply:
            if plan["error"]:
                if args.json:
                    print(json.dumps({**plan, "applied": False}, indent=2, sort_keys=True))
                else:
                    print(format_refill(plan, applied=False), file=sys.stderr)
                return 2
            if plan["changed"] or not Path(plan["slot_path"]).exists():
                apply_refill(plan)
            applied = True
        if args.json:
            print(json.dumps({**plan, "applied": applied}, indent=2, sort_keys=True))
        else:
            print(format_refill(plan, applied=applied))
        return 2 if (plan["error"] and not args.dry_run) else 0
    import live_ledger  # noqa: PLC0415
    cache = args.cache or live_ledger.CACHE_DEFAULT
    since = args.since or days_before(None)
    # `read` also takes the month before: those games say what a setup is worth.
    start = days_before(since) if args.command == "read" else since
    if not args.no_pull:
        live_ledger.pull(cache, since=start, summaries_only=True)
    games = [game if launched_from(game, since) else {**game, "arms": {}} for game in read_games(cache, start)
             if (not args.level or game["level"] == args.level.lower())
             and (not args.lane or game["lane"] == args.lane)]
    if args.command == "power":
        print("\n".join(power_lines(games)))
        return 0
    rules = args.rules or rules_dealt(games)
    if not any(rule in game["arms"] for game in games for rule in rules):
        print("no finished game here was dealt " + (", ".join(rules) or "any rule"), file=sys.stderr)
        return 1
    print(render([effects(games, rules, measure) for measure in ("won", "grade")], rules))
    return 0


if __name__ == "__main__":
    sys.exit(main())
