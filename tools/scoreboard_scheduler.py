#!/usr/bin/env python3
"""Uncertainty-driven scoreboard cell scheduler for live Civilization VI seats.

Reads the live scoreboard JSON (same schema as ``~/.civvis-scoreboard-live.json``,
produced by ``beta/elo_page.py``) and ranks every playable
``(column, opponent/mod, difficulty/cheat_level, agent)`` cell by exact
Bayesian expected information gain and expected 95% Elo margin reduction under
the Plackett-Luce / Bradley-Terry table model ``beta/elo_page.py`` fits.

    python3 tools/scoreboard_scheduler.py --report
    python3 tools/scoreboard_scheduler.py --next-policy
    python3 tools/scoreboard_scheduler.py --next-policy --single-player-only
    python3 tools/scoreboard_scheduler.py --next-policy --single-player-only --apply-policy ~/.civvis-verification-policy
    python3 tools/scoreboard_scheduler.py --next-policy --single-player-only \
        --refresh-cmd "python3 tools/refresh_scoreboard_snapshot.py --output {scoreboard}" \
        --apply-policy ~/.civvis-verification-policy
    python3 tools/scoreboard_scheduler.py --hotseat-batch --games 8
    python3 tools/scoreboard_scheduler.py --scoreboard PATH --top 15 --json

Why this exists: live Civilization VI verification plays one game at a time per
host, yet cells with 200-500 games still accumulate games while 0-game cells
(such as Firaxis Lv 9/10, ★★★★★ / ★★★★★★), one-sided lower/upper-bounded cells,
and wide ±400-509 Elo cells remain poorly pinned. Scheduling by expected margin
reduction focuses live host hours where each game buys the most statistical
precision.
"""

from __future__ import annotations

import argparse
import dataclasses
import datetime
import json
import math
import os
import re
import shlex
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from typing import Any, Iterable

#: Default live scoreboard snapshot path (read-only).
DEFAULT_SCOREBOARD = Path.home() / ".civvis-scoreboard-live.json"
#: Default maximum allowed scoreboard snapshot age (seconds) before
#: `--apply-policy` fails closed (24 hours; `0` disables).
DEFAULT_MAX_SCOREBOARD_AGE_S = 86400
#: Default timeout (seconds) for an optional `--refresh-cmd` hook.
DEFAULT_REFRESH_TIMEOUT_S = 120
#: Distinct non-zero exit code when a scoreboard snapshot fails freshness checks.
EXIT_STALE_SCOREBOARD = 3
#: Top-level snapshot timestamp keys inspected before falling back to `columns[].to`.
_SNAPSHOT_TIMESTAMP_KEYS: tuple[str, ...] = (
    "generated_utc",
    "updated_utc",
    "snapshot_utc",
    "refreshed_utc",
    "timestamp",
    "to",
)

#: Logistic Elo slope matching `beta/elo_page.py` (`LN = ln(10) / 400`).
LN = math.log(10.0) / 400.0
#: 95% two-sided normal quantile matching `beta/elo_page.py`.
MARGIN_Z = 1.96
#: Standard error of `elo_page.py`'s symmetric 1-win / 1-loss ghost prior
#: (`2 * 0.5 * 0.5 * LN^2 = 0.5 * LN^2` curvature).
PRIOR_OWN_SIGMA = 1.0 / (math.sqrt(0.5) * LN)
PRIOR_OWN_MARGIN = MARGIN_Z * PRIOR_OWN_SIGMA

#: 9-point Gauss-Hermite nodes and weights for E_{Z ~ N(0,1)}[f(Z)].
#: Computed from `H_9(x)` (physicist's form) and converted via z = sqrt(2) * x,
#: w_norm = w / sqrt(pi) so sum(w_norm) == 1.
_GH9_NODES_WEIGHTS: tuple[tuple[float, float], ...] = (
    (-4.512745863399782, 0.00004310652630718253),
    (-3.346960662010283, 0.004050449398290988),
    (-2.226669969666222, 0.06238192835390306),
    (-1.127772304457795, 0.2440975028949194),
    (0.0, 0.3788540256531587),
    (1.127772304457795, 0.2440975028949194),
    (2.226669969666222, 0.06238192835390306),
    (3.346960662010283, 0.004050449398290988),
    (4.512745863399782, 0.00004310652630718253),
)

#: Scoreboard column setups matching `beta/elo_page.py` and `tools/civ6_play.py`.
#: `est_minutes` estimates typical unattended Hot Seat wall-clock minutes per
#: game on each column (Online speed): 2P Duel domination finishes ~2x faster
#: than 6P Continents, and 6P Continents with Diplomatic/Religious open finishes
#: earlier than no-diplo and no-diplo-religion.
COLUMN_SPECS: dict[str, dict[str, Any]] = {
    "continents6": {
        "label": "6P Continents (all)",
        "map": "Continents.lua",
        "map_size": "MAPSIZE_SMALL",
        "players": 6,
        "rivals": 5,
        "speed": "GAMESPEED_ONLINE",
        "est_minutes": 18.0,
        "victories_off": (),
        "disabled_agents": frozenset(),
    },
    "continents6_no_diplo": {
        "label": "6P Continents (no diplo)",
        "map": "Continents.lua",
        "map_size": "MAPSIZE_SMALL",
        "players": 6,
        "rivals": 5,
        "speed": "GAMESPEED_ONLINE",
        "est_minutes": 20.0,
        "victories_off": ("VICTORY_DIPLOMATIC",),
        "disabled_agents": frozenset({"swing"}),
    },
    "continents6_no_diplo_religion": {
        "label": "6P Continents (no diplo/rel)",
        "map": "Continents.lua",
        "map_size": "MAPSIZE_SMALL",
        "players": 6,
        "rivals": 5,
        "speed": "GAMESPEED_ONLINE",
        "est_minutes": 24.0,
        "victories_off": ("VICTORY_DIPLOMATIC", "VICTORY_RELIGIOUS"),
        "disabled_agents": frozenset({"swing", "holy"}),
    },
    "pangaea2_domination": {
        "label": "2P Pangaea (domination)",
        "map": "Pangaea.lua",
        "map_size": "MAPSIZE_DUEL",
        "players": 2,
        "rivals": 1,
        "speed": "GAMESPEED_ONLINE",
        "est_minutes": 10.0,
        "victories_off": (
            "VICTORY_TECHNOLOGY",
            "VICTORY_CULTURE",
            "VICTORY_RELIGIOUS",
            "VICTORY_DIPLOMATIC",
        ),
        "disabled_agents": frozenset({"moonshot", "tourist", "holy", "swing"}),
    },
}

#: Mapping from scoreboard CIVVIS agent id to `CIVVIS_SEAT_VICTORY_MIX` lane.
AGENT_TO_VICTORY: dict[str, str] = {
    "jack": "civvis",
    "siege": "domination",
    "moonshot": "science",
    "tourist": "culture",
    "holy": "religious",
    "swing": "diplomatic",
    "tally": "score",
}

AGENT_DISPLAY_NAMES: dict[str, str] = {
    "jack": "JackOfAllTrades",
    "siege": "SiegeTheDay",
    "moonshot": "MoonshotFactory",
    "tourist": "CultureShock",
    "holy": "LeapOfFaith",
    "swing": "SwingVote",
    "tally": "RunUpTheScore",
}

#: Civ VI difficulty identifier for each rung. Levels 9 and 10 sit above Deity
#: via `tools/civ6_hotseat.py --difficulty DIFFICULTY_DEITY --firaxis-cheat-level 5|6`.
LEVEL_TO_DIFFICULTY: dict[int, str] = {
    4: "DIFFICULTY_PRINCE",
    5: "DIFFICULTY_KING",
    6: "DIFFICULTY_EMPEROR",
    7: "DIFFICULTY_IMMORTAL",
    8: "DIFFICULTY_DEITY",
    9: "DIFFICULTY_DEITY",
    10: "DIFFICULTY_DEITY",
}

LEVEL_NOTES: dict[int, str] = {
    4: "Lv 4 (Prince)",
    5: "Lv 5 (King)",
    6: "Lv 6 (Emperor)",
    7: "Lv 7 (Immortal)",
    8: "Lv 8 (Deity)",
    9: "Lv 9 (Deity+1)",
    10: "Lv 10 (Deity+2)",
}


def player_name(row: dict[str, Any], level: int) -> str:
    """A level's or a mod's row by the name every player goes by (`player`,
    `beta/elo_page.py`): "Lv 8 (Deity) Firaxis"."""
    return str(row.get("player") or f"{LEVEL_NOTES.get(level, f'Lv {level}')} {row.get('name') or 'Firaxis'}")


#: Priority multipliers encoding scoreboard coverage goals on top of exact
#: expected margin reduction (Elo):
#: - `UNPLAYED_MULTIPLIER`: filling an empty 0-game cell creates a brand-new
#:   rating where none exists (e.g. Firaxis Lv 9 / Lv 10).
#: - `BOUND_MULTIPLIER`: breaking a 0-win (`lower`) or 100%-win (`upper`) bound
#:   turns an open-ended inequality into a finite rating.
#: - `WIDE_MARGIN_THRESHOLD` / `WIDE_MARGIN_MULTIPLIER`: extra weight for cells
#:   still sitting at >=400 Elo margin.
UNPLAYED_MULTIPLIER = 1.65
BOUND_MULTIPLIER = 1.35
WIDE_MARGIN_THRESHOLD = 400.0
WIDE_MARGIN_MULTIPLIER = 1.15
#: Relative weight on simultaneous information gained on the paired seat.
JOINT_PARTNER_WEIGHT = 0.25


#: Policy keys owned by the between-game scoreboard conductor. Non-conductor
#: keys (such as `CIVVIS_TAG_PREFIX`, `CIVVIS_SEAT_LEADER`, `CIVVIS_LANE_FORCE`)
#: remain untouched when `--apply-policy` merges a new pick.
CONDUCTOR_MANAGED_KEYS: tuple[str, ...] = (
    "CIVVIS_SEAT_DIFFICULTY_MIX",
    "CIVVIS_SEAT_MAP",
    "CIVVIS_SEAT_MAP_SIZE",
    "CIVVIS_SEAT_PLAYERS",
    "CIVVIS_SEAT_VICTORY_MIX",
    "CIVVIS_VICTORIES_OFF",
    "CIVVIS_SEAT_RIVAL_MODS",
)
#: Policy keys cleared when the conductor takes ownership of seat selection so
#: an earlier block schedule cannot conflict with a single-cell pick.
CONDUCTOR_CLEARED_KEYS: tuple[str, ...] = (
    "CIVVIS_SEAT_DIFFICULTY_SCHEDULE",
)
CONDUCTOR_COMMENT_PREFIXES: tuple[str, ...] = (
    "# Scoreboard scheduler pick:",
    "# Status:",
    "# Note: Lv ",
    "#   python3 tools/civ6_hotseat.py",
)
VALID_DIFFICULTIES: frozenset[str] = frozenset({
    "DIFFICULTY_SETTLER",
    "DIFFICULTY_CHIEFTAIN",
    "DIFFICULTY_WARLORD",
    "DIFFICULTY_PRINCE",
    "DIFFICULTY_KING",
    "DIFFICULTY_EMPEROR",
    "DIFFICULTY_IMMORTAL",
    "DIFFICULTY_DEITY",
})
VALID_MAPS: frozenset[str] = frozenset(spec["map"] for spec in COLUMN_SPECS.values())
VALID_MAP_SIZES: frozenset[str] = frozenset({
    "MAPSIZE_DUEL",
    "MAPSIZE_TINY",
    "MAPSIZE_SMALL",
    "MAPSIZE_STANDARD",
    "MAPSIZE_LARGE",
    "MAPSIZE_HUGE",
})
VALID_VICTORIES: frozenset[str] = frozenset(AGENT_TO_VICTORY.values())
VALID_VICTORIES_OFF: frozenset[str] = frozenset({
    "VICTORY_TECHNOLOGY",
    "VICTORY_CULTURE",
    "VICTORY_RELIGIOUS",
    "VICTORY_DIPLOMATIC",
    "VICTORY_CONQUEST",
    "VICTORY_SCORE",
})
_RIVAL_MOD_RE = re.compile(r"^[a-z0-9][a-z0-9_-]*$")
_SHELL_META_RE = re.compile(r"[;|&`$()<>\r\x00]")


def cheat_stars(cheat: int) -> str:
    return "★" * max(0, int(cheat)) if cheat > 0 else "—"


def plackett_luce_win_prob(us_elo: float, rival_elo: float, rivals: int) -> float:
    """Win probability of one CIVVIS seat against `rivals` identical rivals."""
    diff = max(-2400.0, min(2400.0, rival_elo - us_elo))
    odds = max(1, rivals) * math.exp(LN * diff)
    return 1.0 / (1.0 + odds)


def expected_fisher_info(us_elo: float, rival_elo: float, rivals: int, sigma_elo: float) -> float:
    """Bayesian expected Fisher information `E[LN^2 * p(1 - p)]` for one game.

    Integrates over uncertainty `sigma_elo` in `(rival_elo - us_elo)` using
    9-point Gauss-Hermite quadrature so unplayed and wide-margin cells reflect
    their genuine posterior spread rather than collapsing at a point estimate.
    """
    sigma = max(0.0, float(sigma_elo))
    if sigma < 1.0:
        p = plackett_luce_win_prob(us_elo, rival_elo, rivals)
        return (LN * LN) * p * (1.0 - p)
    expected_pq = 0.0
    for node, weight in _GH9_NODES_WEIGHTS:
        p = plackett_luce_win_prob(us_elo, rival_elo + node * sigma, rivals)
        expected_pq += weight * p * (1.0 - p)
    return (LN * LN) * expected_pq


def estimate_column_margin_floor(rows: list[dict[str, Any]], column: str) -> float:
    """Estimate the shared anchor-variance margin floor in `column`.

    In `beta/elo_page.py`, every non-baseline cell's 95% margin is
    `MARGIN_Z * sqrt(var_anchor + var_own)`. High-sample interior cells reveal
    `var_anchor` once we subtract their own asymptotic sample variance
    `1 / ((n + 2) * 0.25 * LN^2)`.
    """
    estimates: list[float] = []
    min_positive: float | None = None
    for row in rows:
        if row.get("kind") in ("person", "centaur"):
            continue
        cell = (row.get("elo") or {}).get(column)
        if not isinstance(cell, dict) or cell.get("baseline"):
            continue
        margin = float(cell.get("margin") or 0.0)
        games = int(cell.get("games") or 0)
        if margin <= 0 or games <= 0:
            continue
        if min_positive is None or margin < min_positive:
            min_positive = margin
        if games >= 30 and not cell.get("bound"):
            v_total = (margin / MARGIN_Z) ** 2
            v_sample = 1.0 / ((games + 2.0) * 0.25 * LN * LN)
            v_floor = max(0.0, v_total - v_sample)
            estimates.append(MARGIN_Z * math.sqrt(v_floor))
    if estimates:
        floor = min(estimates)
    elif min_positive is not None:
        floor = min_positive * 0.70
    else:
        floor = 0.0
    if min_positive is not None:
        floor = min(floor, min_positive * 0.96)
    return max(0.0, floor)


def own_variance_and_margin(
    cell: dict[str, Any] | None, margin_floor: float
) -> tuple[float, float, float]:
    """Return `(v_own, v_floor, effective_margin)` for a scoreboard cell.

    A 0-game / missing cell carries the ghost-prior variance `PRIOR_OWN_SIGMA^2`.
    An observed cell decomposes its reported margin into shared anchor variance
    `v_floor` and cell-specific variance `v_own`, bounded below by its own
    asymptotic Fisher variance so saturated cells still decrease smoothly as 1/n.
    """
    v_floor = (margin_floor / MARGIN_Z) ** 2
    if not isinstance(cell, dict) or int(cell.get("games") or 0) <= 0:
        v_own = PRIOR_OWN_SIGMA ** 2
        return v_own, v_floor, MARGIN_Z * math.sqrt(v_floor + v_own)
    margin = float(cell.get("margin") or 0.0)
    games = int(cell.get("games") or 0)
    v_total = (margin / MARGIN_Z) ** 2
    # Lower bound on own variance from binomial/Plackett-Luce Fisher ceiling.
    v_asymptotic = 1.0 / ((games + 2.0) * 0.25 * LN * LN)
    v_own = max(v_total - v_floor, v_asymptotic)
    eff_margin = MARGIN_Z * math.sqrt(v_floor + v_own)
    return v_own, v_floor, eff_margin


def information_metrics(
    v_own: float, v_floor: float, fisher_info: float
) -> tuple[float, float]:
    """Return `(eig_bits, expected_margin_drop_elo)` for one additional game."""
    if v_own <= 0.0 or fisher_info <= 0.0:
        return 0.0, 0.0
    gain_ratio = v_own * fisher_info
    eig_bits = 0.5 * math.log1p(gain_ratio) / math.log(2.0)
    before = MARGIN_Z * math.sqrt(v_floor + v_own)
    after = MARGIN_Z * math.sqrt(v_floor + v_own / (1.0 + gain_ratio))
    return eig_bits, max(0.0, before - after)


def extrapolate_firaxis_elo(rows: list[dict[str, Any]], column: str, level: int) -> float:
    """Estimate Elo for an unplayed Firaxis level (e.g. Lv 9 or Lv 10) in `column`."""
    known: dict[int, float] = {}
    for row in rows:
        if row.get("kind") != "level":
            continue
        lvl = row.get("level")
        cell = (row.get("elo") or {}).get(column)
        if isinstance(lvl, int) and isinstance(cell, dict) and cell.get("elo") is not None:
            known[lvl] = float(cell["elo"])
    if level in known:
        return known[level]
    if 8 in known and 4 in known:
        step = max(80.0, (known[8] - known[4]) / 4.0)
        return round(known[8] + step * (level - 8), 1)
    if known:
        top_lvl = max(known)
        return round(known[top_lvl] + 220.0 * (level - top_lvl), 1)
    return 1000.0 + 220.0 * (level - 4)


def ensure_lv9_10_rows(rows: list[dict[str, Any]], columns: list[str]) -> list[dict[str, Any]]:
    """Return rows augmented with 0-game Firaxis Lv 9 (★★★★★) and Lv 10 (★★★★★★)
    rows when not yet present in the scoreboard snapshot."""
    existing_levels = {
        int(row["level"]) for row in rows
        if row.get("kind") == "level" and isinstance(row.get("level"), int)
    }
    augmented = list(rows)
    for level, cheat in ((9, 5), (10, 6)):
        if level not in existing_levels:
            augmented.append({
                "kind": "level",
                "level": level,
                "name": "Firaxis",
                "note": "",
                "cheat": cheat,
                "elo": {col: None for col in columns},
                "self": {col: None for col in columns},
            })
    return augmented


@dataclasses.dataclass(frozen=True)
class ScheduledCell:
    """One ranked scoreboard cell with its optimal matchup and policy metadata."""

    column: str
    kind: str  # "level", "mod", or "agent"
    target_id: str
    target_name: str
    opponent_mod: str  # "" for Firaxis stock AI
    difficulty_level: int  # 4..10
    cheat_level: int  # 0..6
    recommended_agent: str  # CIVVIS agent id ("jack", "holy", ...)
    recommended_victory: str  # CIVVIS victory lane ("civvis", "religious", ...)
    status: str  # "unplayed", "lower", "upper", "interior"
    elo: float | None
    estimated_elo: float
    margin: float
    games: int
    wins: int
    win_prob: float
    eig_bits: float
    partner_eig_bits: float
    expected_margin_drop: float
    priority: float
    single_player_supported: bool
    firaxis_cheat_level: int | None  # 5 for Lv 9, 6 for Lv 10, else None
    fisher_info: float = 0.0  # expected Fisher information E[LN^2 * p(1 - p)] in Elo^-2
    est_minutes: float = 18.0  # estimated wall-clock minutes per game in this column

    @property
    def games_per_hour(self) -> float:
        return 60.0 / max(1.0, float(self.est_minutes))

    @property
    def fisher_info_per_hour(self) -> float:
        return self.fisher_info * self.games_per_hour

    @property
    def eig_bits_per_hour(self) -> float:
        return self.eig_bits * self.games_per_hour

    @property
    def expected_margin_drop_per_hour(self) -> float:
        return self.expected_margin_drop * self.games_per_hour

    def to_dict(self) -> dict[str, Any]:
        payload = {
            **dataclasses.asdict(self),
            "cheat_stars": cheat_stars(self.cheat_level),
            "difficulty": LEVEL_TO_DIFFICULTY[self.difficulty_level],
            "recommended_agent_name": AGENT_DISPLAY_NAMES.get(self.recommended_agent, self.recommended_agent),
            "fisher_info_per_hour": round(self.fisher_info_per_hour, 10),
            "eig_bits_per_hour": round(self.eig_bits_per_hour, 4),
            "expected_margin_drop_per_hour": round(self.expected_margin_drop_per_hour, 2),
            "policy": policy_lines(self),
        }
        if self.firaxis_cheat_level is not None:
            cmd = hotseat_command(self)
            payload["hotseat_command"] = cmd
            payload["hotseat_shell_command"] = shlex.join(cmd)
        return payload


@dataclasses.dataclass(frozen=True)
class HotseatBatchStep:
    """One scheduled game in a ready-to-run Hot Seat Lv 9 / Lv 10 batch."""

    step: int
    column: str
    target_id: str
    target_name: str
    difficulty_level: int
    cheat_level: int
    firaxis_cheat_level: int
    recommended_agent: str
    recommended_victory: str
    status_before: str  # "unplayed", "lower", "upper", "interior", or "planned"
    prior_games: int
    prior_wins: int
    est_minutes: float
    win_prob: float
    fisher_info: float
    fisher_info_per_hour: float
    eig_bits: float
    eig_bits_per_hour: float
    expected_margin_drop: float
    expected_margin_drop_per_hour: float
    score_per_hour: float
    command: tuple[str, ...]

    def to_dict(self) -> dict[str, Any]:
        return {
            **dataclasses.asdict(self),
            "command": list(self.command),
            "shell_command": shlex.join(self.command),
            "cheat_stars": cheat_stars(self.cheat_level),
            "difficulty": LEVEL_TO_DIFFICULTY[self.difficulty_level],
            "recommended_agent_name": AGENT_DISPLAY_NAMES.get(
                self.recommended_agent, self.recommended_agent
            ),
        }


def _agent_pool(
    rows: list[dict[str, Any]], column: str, margin_floor: float
) -> list[dict[str, Any]]:
    """Playable unboosted CIVVIS agents with their Elo and own-variance in `column`."""
    pool = []
    for row in rows:
        if row.get("kind") != "agent" or int(row.get("cheat") or 0) != 0:
            continue
        agent_id = str(row.get("id") or "")
        if agent_id not in AGENT_TO_VICTORY:
            continue
        cell = (row.get("elo") or {}).get(column)
        v_own, _, _ = own_variance_and_margin(cell, margin_floor)
        elo = float(cell["elo"]) if isinstance(cell, dict) and cell.get("elo") is not None else 1500.0
        pool.append({"id": agent_id, "elo": elo, "v_own": v_own, "cell": cell})
    if not pool:
        pool.append({"id": "jack", "elo": 1500.0, "v_own": PRIOR_OWN_SIGMA ** 2, "cell": None})
    return pool


def _choose_agent_for_opponent(
    opponent_elo: float,
    opponent_v_own: float,
    opponent_bound: str,
    column: str,
    agents: list[dict[str, Any]],
    margin_floor: float,
) -> tuple[dict[str, Any], float, float, float]:
    """Pick the CIVVIS agent maximizing informative signal against an opponent.

    - Against a `lower`-bounded opponent (0 wins so far), prefers enabled-lane
      agents that maximize `E[p(1-p)]` and win probability `p` (breaking the
      0-win bound).
    - Against an `upper`-bounded opponent (100% wins so far), prefers enabled
      agents that maximize `E[p(1-p)]` and loss probability `(1-p)` (breaking
      the 100%-win bound).
    - Otherwise maximizes `eig_opponent + JOINT_PARTNER_WEIGHT * eig_agent`.
    """
    spec = COLUMN_SPECS[column]
    rivals = int(spec["rivals"])
    disabled = spec["disabled_agents"]
    enabled = [a for a in agents if a["id"] not in disabled]
    candidates = enabled or agents

    best = None
    v_floor = (margin_floor / MARGIN_Z) ** 2
    for agent in candidates:
        sigma_diff = math.sqrt(opponent_v_own + agent["v_own"])
        fisher = expected_fisher_info(agent["elo"], opponent_elo, rivals, sigma_diff)
        opp_eig, opp_drop = information_metrics(opponent_v_own, v_floor, fisher)
        ag_eig, _ = information_metrics(agent["v_own"], v_floor, fisher)
        p = plackett_luce_win_prob(agent["elo"], opponent_elo, rivals)
        score = opp_eig + JOINT_PARTNER_WEIGHT * ag_eig
        if opponent_bound == "lower":
            # Favor agents with higher chance of getting a first win.
            score *= 1.0 + 0.5 * p
        elif opponent_bound == "upper":
            # Favor agents with higher chance of testing a non-sweep outcome.
            score *= 1.0 + 0.5 * (1.0 - p)
        key = (score, opp_drop, agent["v_own"], agent["id"])
        if best is None or key > best[0]:
            best = (key, agent, fisher, p, ag_eig)
    assert best is not None
    _, chosen, fisher, p, ag_eig = best
    return chosen, fisher, p, ag_eig


def _choose_level_for_agent(
    agent_elo: float,
    agent_v_own: float,
    column: str,
    rows: list[dict[str, Any]],
    margin_floor: float,
) -> tuple[int, float, float, float, float]:
    """Pick the Firaxis level (Lv 4-8) that gives maximum information on `agent`."""
    rivals = int(COLUMN_SPECS[column]["rivals"])
    v_floor = (margin_floor / MARGIN_Z) ** 2
    levels = [
        row for row in rows
        if row.get("kind") == "level" and isinstance(row.get("level"), int) and 4 <= int(row["level"]) <= 8
    ]
    best = None
    for row in levels:
        lvl = int(row["level"])
        cell = (row.get("elo") or {}).get(column)
        opp_elo = float(cell["elo"]) if isinstance(cell, dict) and cell.get("elo") is not None else extrapolate_firaxis_elo(rows, column, lvl)
        opp_v_own, _, _ = own_variance_and_margin(cell, margin_floor)
        if isinstance(cell, dict) and cell.get("baseline"):
            opp_v_own = 0.0
        sigma_diff = math.sqrt(agent_v_own + opp_v_own)
        fisher = expected_fisher_info(agent_elo, opp_elo, rivals, sigma_diff)
        ag_eig, ag_drop = information_metrics(agent_v_own, v_floor, fisher)
        opp_eig, _ = information_metrics(opp_v_own, v_floor, fisher) if opp_v_own > 0 else (0.0, 0.0)
        p = plackett_luce_win_prob(agent_elo, opp_elo, rivals)
        score = ag_eig + JOINT_PARTNER_WEIGHT * opp_eig
        key = (score, ag_drop, -abs(p - 0.5), lvl)
        if best is None or key > best[0]:
            best = (key, lvl, opp_elo, fisher, p, opp_eig)
    if best is None:
        fisher = expected_fisher_info(agent_elo, 1800.0, rivals, math.sqrt(agent_v_own))
        return 8, 1800.0, fisher, plackett_luce_win_prob(agent_elo, 1800.0, rivals), 0.0
    _, lvl, opp_elo, fisher, p, opp_eig = best
    return lvl, opp_elo, fisher, p, opp_eig


def score_scoreboard(
    data: dict[str, Any],
    *,
    include_lv9_10: bool = True,
    single_player_only: bool = False,
    column_filter: str | None = None,
    kind_filter: str = "all",
    max_cheat: int | None = None,
    min_cheat: int | None = None,
) -> list[ScheduledCell]:
    """Score and rank every playable scoreboard cell by expected information gain."""
    raw_columns = [
        str(col["key"]) for col in (data.get("columns") or [])
        if isinstance(col, dict) and col.get("key") in COLUMN_SPECS
    ]
    columns = raw_columns or list(COLUMN_SPECS)
    if column_filter:
        if column_filter not in COLUMN_SPECS:
            raise ValueError(f"unknown column {column_filter!r}; known: {', '.join(COLUMN_SPECS)}")
        columns = [column_filter]

    base_rows = list(data.get("rows") or [])
    rows = ensure_lv9_10_rows(base_rows, columns) if include_lv9_10 else base_rows

    results: list[ScheduledCell] = []
    for column in columns:
        margin_floor = estimate_column_margin_floor(base_rows, column)
        v_floor = (margin_floor / MARGIN_Z) ** 2
        agents = _agent_pool(rows, column, margin_floor)

        for row in rows:
            kind = str(row.get("kind") or "")
            if kind not in ("level", "mod", "agent"):
                continue
            if kind_filter != "all" and kind != kind_filter:
                continue

            cheat = int(row.get("cheat") or 0)
            if max_cheat is not None and cheat > max_cheat:
                continue
            if min_cheat is not None and cheat < min_cheat:
                continue

            cell = (row.get("elo") or {}).get(column)
            if isinstance(cell, dict) and cell.get("baseline"):
                # Lv 4 Prince is the scale anchor (`margin: 0`).
                continue

            games = int(cell.get("games") or 0) if isinstance(cell, dict) else 0
            wins = int(cell.get("wins") or 0) if isinstance(cell, dict) else 0
            bound = str(cell.get("bound") or "") if isinstance(cell, dict) else ""
            raw_elo = float(cell["elo"]) if isinstance(cell, dict) and cell.get("elo") is not None else None
            v_own, _, eff_margin = own_variance_and_margin(cell, margin_floor)
            reported_margin = float(cell["margin"]) if isinstance(cell, dict) and games > 0 else round(eff_margin, 1)

            if games <= 0:
                status = "unplayed"
            elif bound in ("lower", "upper"):
                status = bound
            else:
                status = "interior"

            if kind in ("level", "mod"):
                level = int(row.get("level") or 8)
                opponent_mod = str(row.get("id") or "") if kind == "mod" else ""
                single_player_supported = not (kind == "level" and level >= 9)
                if single_player_only and not single_player_supported:
                    continue
                firaxis_cheat_level = level - 4 if (kind == "level" and level >= 9) else None
                est_elo = raw_elo if raw_elo is not None else extrapolate_firaxis_elo(base_rows, column, level)
                agent, fisher, win_prob, partner_eig = _choose_agent_for_opponent(
                    est_elo, v_own, bound, column, agents, margin_floor
                )
                eig_bits, margin_drop = information_metrics(v_own, v_floor, fisher)
                target_id = f"{opponent_mod or 'firaxis'}-lv{level}"
                target_name = player_name(row, level)
                rec_agent = agent["id"]
                rec_victory = AGENT_TO_VICTORY[rec_agent]
                diff_level = level
            else:
                agent_id = str(row.get("id") or "")
                if agent_id not in AGENT_TO_VICTORY or cheat > 0:
                    continue
                opponent_mod = ""
                single_player_supported = True
                firaxis_cheat_level = None
                est_elo = raw_elo if raw_elo is not None else 1500.0
                diff_level, _, fisher, win_prob, partner_eig = _choose_level_for_agent(
                    est_elo, v_own, column, base_rows, margin_floor
                )
                eig_bits, margin_drop = information_metrics(v_own, v_floor, fisher)
                target_id = agent_id
                target_name = str(row.get("name") or AGENT_DISPLAY_NAMES[agent_id])
                rec_agent = agent_id
                rec_victory = AGENT_TO_VICTORY[agent_id]

            multiplier = 1.0
            if status == "unplayed":
                multiplier *= UNPLAYED_MULTIPLIER
            elif status in ("lower", "upper"):
                multiplier *= BOUND_MULTIPLIER
            if reported_margin >= WIDE_MARGIN_THRESHOLD or status == "unplayed":
                multiplier *= WIDE_MARGIN_MULTIPLIER

            # Priority scales directly with expected Elo margin reduction plus
            # a small joint-information tiebreaker so paired seat gains count.
            priority = (margin_drop + JOINT_PARTNER_WEIGHT * partner_eig * 20.0) * multiplier

            results.append(ScheduledCell(
                column=column,
                kind=kind,
                target_id=target_id,
                target_name=target_name,
                opponent_mod=opponent_mod,
                difficulty_level=diff_level,
                cheat_level=cheat,
                recommended_agent=rec_agent,
                recommended_victory=rec_victory,
                status=status,
                elo=raw_elo,
                estimated_elo=round(est_elo, 1),
                margin=round(reported_margin, 1),
                games=games,
                wins=wins,
                win_prob=round(win_prob, 3),
                eig_bits=round(eig_bits, 4),
                partner_eig_bits=round(partner_eig, 4),
                expected_margin_drop=round(margin_drop, 2),
                priority=round(priority, 3),
                single_player_supported=single_player_supported,
                firaxis_cheat_level=firaxis_cheat_level,
                fisher_info=round(fisher, 10),
                est_minutes=float(COLUMN_SPECS[column]["est_minutes"]),
            ))

    results.sort(
        key=lambda item: (
            -item.priority,
            -item.expected_margin_drop,
            -item.eig_bits,
            item.games,
            item.column,
            item.target_id,
        )
    )
    return results


def hotseat_command(cell: ScheduledCell, *, fast_turns: bool = True) -> list[str]:
    """Ready-to-run `tools/civ6_hotseat.py` argv for a Hot Seat Lv 9 / Lv 10 cell."""
    if cell.firaxis_cheat_level is None:
        raise ValueError(f"cell {cell.target_id!r} in {cell.column!r} is not a Hot Seat Lv 9/10 cell")
    spec = COLUMN_SPECS[cell.column]
    difficulty = LEVEL_TO_DIFFICULTY[cell.difficulty_level]
    victories_off = ",".join(spec["victories_off"])
    cmd = [
        "python3",
        "tools/civ6_hotseat.py",
        "--players", str(spec["players"]),
        "--civvis-seats", "1",
        "--agents", cell.recommended_agent,
        "--map", str(spec["map"]),
        "--map-size", str(spec["map_size"]),
        "--speed", str(spec["speed"]),
        "--difficulty", difficulty,
        "--firaxis-cheat-level", str(cell.firaxis_cheat_level),
    ]
    if victories_off:
        cmd += ["--victories-off", victories_off]
    if fast_turns:
        cmd.append("--fast-turns")
    return cmd


def policy_lines(cell: ScheduledCell) -> list[str]:
    """Ready-to-apply `CIVVIS_SEAT_*` and `CIVVIS_VICTORIES_OFF` policy directives."""
    spec = COLUMN_SPECS[cell.column]
    difficulty = LEVEL_TO_DIFFICULTY[cell.difficulty_level]
    victories_off = ",".join(spec["victories_off"])
    lines = [
        f"# Scoreboard scheduler pick: {cell.target_name} ({cheat_stars(cell.cheat_level)}) in {cell.column}",
        f"# Status: {cell.status} | games={cell.games} wins={cell.wins} | margin=±{cell.margin:.0f} "
        f"| EIG={cell.eig_bits:.3f} bits | expected Δmargin={cell.expected_margin_drop:.1f} Elo | priority={cell.priority:.2f}",
        f"CIVVIS_SEAT_DIFFICULTY_MIX={difficulty}",
        f"CIVVIS_SEAT_MAP={spec['map']}",
        f"CIVVIS_SEAT_MAP_SIZE={spec['map_size']}",
        f"CIVVIS_SEAT_PLAYERS={spec['players']}",
        f"CIVVIS_SEAT_VICTORY_MIX={cell.recommended_victory}",
        f"CIVVIS_VICTORIES_OFF={victories_off}",
        f"CIVVIS_SEAT_RIVAL_MODS={cell.opponent_mod}",
    ]
    if cell.firaxis_cheat_level is not None:
        lines.append(
            f"# Note: Lv {cell.difficulty_level} ({cheat_stars(cell.cheat_level)}) requires Hot Seat handicap injection:"
        )
        lines.append(f"#   {shlex.join(hotseat_command(cell, fast_turns=False))}")
    return lines


def validate_policy_block(policy_text: str) -> dict[str, str]:
    """Strictly validate a conductor policy block before applying it to disk.

    Rejects missing keys, unknown keys, duplicate keys, malformed values, or
    shell metacharacters so a broken or truncated scheduler output can never
    corrupt `~/.civvis-verification-policy`.
    """
    if "\x00" in policy_text:
        raise ValueError("policy block contains NUL byte")
    parsed: dict[str, str] = {}
    for line_no, raw_line in enumerate(policy_text.splitlines(), 1):
        stripped = raw_line.strip()
        if not stripped or stripped.startswith("#"):
            continue
        if _SHELL_META_RE.search(stripped):
            raise ValueError(f"policy line {line_no} contains unsafe shell characters")
        key, sep, value = stripped.partition("=")
        if not sep:
            raise ValueError(f"policy line {line_no} is not KEY=VALUE: {stripped!r}")
        key = key.strip()
        value = value.strip()
        if key not in CONDUCTOR_MANAGED_KEYS:
            raise ValueError(f"unexpected conductor policy key {key!r}")
        if key in parsed:
            raise ValueError(f"duplicate conductor policy key {key!r}")
        parsed[key] = value

    missing = [key for key in CONDUCTOR_MANAGED_KEYS if key not in parsed]
    if missing:
        raise ValueError(f"policy block missing required key(s): {', '.join(missing)}")

    if parsed["CIVVIS_SEAT_DIFFICULTY_MIX"] not in VALID_DIFFICULTIES:
        raise ValueError(f"invalid CIVVIS_SEAT_DIFFICULTY_MIX={parsed['CIVVIS_SEAT_DIFFICULTY_MIX']!r}")
    if parsed["CIVVIS_SEAT_MAP"] not in VALID_MAPS:
        raise ValueError(f"invalid CIVVIS_SEAT_MAP={parsed['CIVVIS_SEAT_MAP']!r}")
    if parsed["CIVVIS_SEAT_MAP_SIZE"] not in VALID_MAP_SIZES:
        raise ValueError(f"invalid CIVVIS_SEAT_MAP_SIZE={parsed['CIVVIS_SEAT_MAP_SIZE']!r}")
    players_raw = parsed["CIVVIS_SEAT_PLAYERS"]
    if not players_raw.isdigit() or not (2 <= int(players_raw) <= 20):
        raise ValueError(f"invalid CIVVIS_SEAT_PLAYERS={players_raw!r}")
    if parsed["CIVVIS_SEAT_VICTORY_MIX"] not in VALID_VICTORIES:
        raise ValueError(f"invalid CIVVIS_SEAT_VICTORY_MIX={parsed['CIVVIS_SEAT_VICTORY_MIX']!r}")
    if parsed["CIVVIS_VICTORIES_OFF"]:
        for part in parsed["CIVVIS_VICTORIES_OFF"].split(","):
            if part not in VALID_VICTORIES_OFF:
                raise ValueError(f"invalid victory in CIVVIS_VICTORIES_OFF: {part!r}")
    if parsed["CIVVIS_SEAT_RIVAL_MODS"]:
        for part in parsed["CIVVIS_SEAT_RIVAL_MODS"].split(","):
            if not _RIVAL_MOD_RE.fullmatch(part):
                raise ValueError(f"invalid mod slug in CIVVIS_SEAT_RIVAL_MODS: {part!r}")
    return parsed


def merge_policy_text(existing_text: str, policy_block: str) -> str:
    """Merge a validated conductor policy block into an existing policy file.

    Preserves unrelated host settings (`CIVVIS_TAG_PREFIX`, `CIVVIS_SEAT_LEADER`,
    `CIVVIS_LANE_FORCE`, `CIVVIS_DIFFICULTY`, operator comments) while replacing
    only the conductor-managed seat directives and clearing any conflicting
    `CIVVIS_SEAT_DIFFICULTY_SCHEDULE`.
    """
    validate_policy_block(policy_block)
    replaced_keys = frozenset(CONDUCTOR_MANAGED_KEYS) | frozenset(CONDUCTOR_CLEARED_KEYS)
    preserved: list[str] = []
    for raw_line in existing_text.splitlines():
        stripped = raw_line.strip()
        if any(stripped.startswith(prefix) for prefix in CONDUCTOR_COMMENT_PREFIXES):
            continue
        code = raw_line.split("#", 1)[0].strip()
        key, sep, _ = code.partition("=")
        if sep and key.strip() in replaced_keys:
            continue
        preserved.append(raw_line)
    while preserved and not preserved[-1].strip():
        preserved.pop()
    new_lines = [line.rstrip() for line in policy_block.strip().splitlines()]
    combined = preserved + new_lines if preserved else new_lines
    return "\n".join(combined) + "\n"


def apply_policy_atomically(policy_path: Path, policy_block: str) -> dict[str, str]:
    """Validate `policy_block`, merge with `policy_path`, and replace atomically."""
    validated = validate_policy_block(policy_block)
    target = policy_path.expanduser()
    try:
        existing = target.read_text(encoding="utf-8")
    except FileNotFoundError:
        existing = ""
    merged = merge_policy_text(existing, policy_block)
    target.parent.mkdir(parents=True, exist_ok=True)
    temporary: str | None = None
    try:
        with tempfile.NamedTemporaryFile(
            "w", encoding="utf-8", dir=target.parent,
            prefix=f".{target.name}.", suffix=".tmp", delete=False,
        ) as handle:
            temporary = handle.name
            handle.write(merged)
            handle.flush()
            os.fsync(handle.fileno())
        os.replace(temporary, target)
    except OSError:
        if temporary:
            Path(temporary).unlink(missing_ok=True)
        raise
    return validated


def plan_hotseat_batch(
    data: dict[str, Any],
    *,
    games: int | None = None,
    budget_hours: float | None = None,
    column_filter: str | None = None,
    min_cheat: int | None = None,
    max_cheat: int | None = None,
    unrated_only: bool = False,
    fast_turns: bool = True,
) -> list[HotseatBatchStep]:
    """Build a ready-to-run Hot Seat schedule targeting Lv 9 / Lv 10 cells by Fisher info/hr.

    Prioritizes unrated (0-game) Lv 9 (`★★★★★`) and Lv 10 (`★★★★★★`) cells
    first in descending Bayesian Fisher information per hour (`E[LN^2 p(1-p)] *
    games_per_hour`), then updates each scheduled cell's posterior variance
    `v_own <- v_own / (1 + v_own * fisher)` so multi-game batches allocate extra
    games wherever marginal Fisher information per hour remains highest.
    """
    if games is not None and games < 1:
        raise ValueError("--games must be a positive integer")
    if budget_hours is not None and (not math.isfinite(budget_hours) or budget_hours <= 0.0):
        raise ValueError("--budget-hours must be a positive number")

    raw_columns = [
        str(col["key"]) for col in (data.get("columns") or [])
        if isinstance(col, dict) and col.get("key") in COLUMN_SPECS
    ]
    columns = raw_columns or list(COLUMN_SPECS)
    if column_filter:
        if column_filter not in COLUMN_SPECS:
            raise ValueError(f"unknown column {column_filter!r}; known: {', '.join(COLUMN_SPECS)}")
        columns = [column_filter]

    base_rows = list(data.get("rows") or [])
    rows = ensure_lv9_10_rows(base_rows, columns)

    states: list[dict[str, Any]] = []
    for column in columns:
        margin_floor = estimate_column_margin_floor(base_rows, column)
        v_floor = (margin_floor / MARGIN_Z) ** 2
        agents = _agent_pool(rows, column, margin_floor)
        est_minutes = float(COLUMN_SPECS[column]["est_minutes"])
        for row in rows:
            if row.get("kind") != "level":
                continue
            level = int(row.get("level") or 0)
            if level < 9:
                continue
            cheat = int(row.get("cheat") or (level - 4))
            if min_cheat is not None and cheat < min_cheat:
                continue
            if max_cheat is not None and cheat > max_cheat:
                continue
            cell = (row.get("elo") or {}).get(column)
            observed_games = int(cell.get("games") or 0) if isinstance(cell, dict) else 0
            if unrated_only and observed_games > 0:
                continue
            observed_wins = int(cell.get("wins") or 0) if isinstance(cell, dict) else 0
            bound = str(cell.get("bound") or "") if isinstance(cell, dict) else ""
            raw_elo = float(cell["elo"]) if isinstance(cell, dict) and cell.get("elo") is not None else None
            est_elo = raw_elo if raw_elo is not None else extrapolate_firaxis_elo(base_rows, column, level)
            v_own, _, _ = own_variance_and_margin(cell, margin_floor)
            status = "unplayed" if observed_games <= 0 else (bound if bound in ("lower", "upper") else "interior")
            states.append({
                "column": column,
                "level": level,
                "cheat": cheat,
                "firaxis_cheat_level": level - 4,
                "target_id": f"firaxis-lv{level}",
                "target_name": player_name(row, level),
                "est_elo": est_elo,
                "raw_elo": raw_elo,
                "v_own": v_own,
                "v_floor": v_floor,
                "margin_floor": margin_floor,
                "games": observed_games,
                "wins": observed_wins,
                "bound": bound,
                "status": status,
                "est_minutes": est_minutes,
                "agents": agents,
            })

    if not states:
        return []

    budget_minutes = budget_hours * 60.0 if budget_hours is not None else None
    if games is not None:
        max_steps = games
    elif budget_minutes is not None:
        max_steps = 10_000
    else:
        unrated_count = sum(1 for st in states if st["games"] == 0)
        max_steps = unrated_count if unrated_count > 0 else len(states)

    steps: list[HotseatBatchStep] = []
    spent_minutes = 0.0
    prior_var = PRIOR_OWN_SIGMA ** 2
    for step_idx in range(1, max_steps + 1):
        best: tuple[tuple[Any, ...], dict[str, Any], dict[str, Any], float, float, float, float, float] | None = None
        for st in states:
            if budget_minutes is not None and spent_minutes + st["est_minutes"] > budget_minutes + 1e-9:
                continue
            agent, fisher, win_prob, _partner_eig = _choose_agent_for_opponent(
                st["est_elo"], st["v_own"], st["bound"], st["column"], st["agents"], st["margin_floor"]
            )
            eig_bits, margin_drop = information_metrics(st["v_own"], st["v_floor"], fisher)
            games_per_hour = 60.0 / max(1.0, st["est_minutes"])
            fisher_per_hour = fisher * games_per_hour
            eig_per_hour = eig_bits * games_per_hour
            drop_per_hour = margin_drop * games_per_hour
            # Dimensionless Fisher information rate per hour weighted by remaining
            # cell uncertainty (`v_own / prior_var`) and coverage multiplier.
            multiplier = 1.0
            if st["status"] == "unplayed":
                multiplier *= UNPLAYED_MULTIPLIER
            elif st["status"] in ("lower", "upper"):
                multiplier *= BOUND_MULTIPLIER
            score_per_hour = fisher_per_hour * (st["v_own"] / prior_var) * multiplier
            unrated_tier = 1 if st["games"] == 0 else 0
            rank_key = (
                unrated_tier,
                score_per_hour,
                fisher_per_hour,
                eig_per_hour,
                -st["level"],
                st["column"],
                st["target_id"],
            )
            if best is None or rank_key > best[0]:
                best = (rank_key, st, agent, fisher, win_prob, eig_bits, margin_drop, score_per_hour)
        if best is None:
            break
        _, chosen, agent, fisher, win_prob, eig_bits, margin_drop, score_per_hour = best
        games_per_hour = 60.0 / max(1.0, chosen["est_minutes"])
        cell_view = ScheduledCell(
            column=chosen["column"],
            kind="level",
            target_id=chosen["target_id"],
            target_name=chosen["target_name"],
            opponent_mod="",
            difficulty_level=chosen["level"],
            cheat_level=chosen["cheat"],
            recommended_agent=agent["id"],
            recommended_victory=AGENT_TO_VICTORY[agent["id"]],
            status=chosen["status"],
            elo=chosen["raw_elo"],
            estimated_elo=round(chosen["est_elo"], 1),
            margin=round(MARGIN_Z * math.sqrt(chosen["v_floor"] + chosen["v_own"]), 1),
            games=chosen["games"],
            wins=chosen["wins"],
            win_prob=round(win_prob, 3),
            eig_bits=round(eig_bits, 4),
            partner_eig_bits=0.0,
            expected_margin_drop=round(margin_drop, 2),
            priority=round(score_per_hour * 1e6, 3),
            single_player_supported=False,
            firaxis_cheat_level=chosen["firaxis_cheat_level"],
            fisher_info=round(fisher, 10),
            est_minutes=chosen["est_minutes"],
        )
        cmd = tuple(hotseat_command(cell_view, fast_turns=fast_turns))
        steps.append(HotseatBatchStep(
            step=step_idx,
            column=chosen["column"],
            target_id=chosen["target_id"],
            target_name=chosen["target_name"],
            difficulty_level=chosen["level"],
            cheat_level=chosen["cheat"],
            firaxis_cheat_level=chosen["firaxis_cheat_level"],
            recommended_agent=agent["id"],
            recommended_victory=AGENT_TO_VICTORY[agent["id"]],
            status_before=chosen["status"],
            prior_games=chosen["games"],
            prior_wins=chosen["wins"],
            est_minutes=chosen["est_minutes"],
            win_prob=round(win_prob, 3),
            fisher_info=round(fisher, 10),
            fisher_info_per_hour=round(fisher * games_per_hour, 10),
            eig_bits=round(eig_bits, 4),
            eig_bits_per_hour=round(eig_bits * games_per_hour, 4),
            expected_margin_drop=round(margin_drop, 2),
            expected_margin_drop_per_hour=round(margin_drop * games_per_hour, 2),
            score_per_hour=round(score_per_hour * 1e6, 3),
            command=cmd,
        ))
        spent_minutes += chosen["est_minutes"]
        # Exact Laplace posterior variance update for sequential batch planning.
        chosen["v_own"] = chosen["v_own"] / (1.0 + chosen["v_own"] * fisher)
        chosen["games"] += 1
        if chosen["status"] == "unplayed":
            chosen["status"] = "planned"
            chosen["bound"] = ""
    return steps


def format_hotseat_batch(steps: list[HotseatBatchStep]) -> str:
    """Human-readable Hot Seat Lv 9 / Lv 10 schedule plus ready-to-run commands."""
    total_min = sum(step.est_minutes for step in steps)
    total_drop = sum(step.expected_margin_drop for step in steps)
    total_eig = sum(step.eig_bits for step in steps)
    lines = [
        f"Hot Seat Lv 9/10 Unrated Cell Planner — {len(steps)} game(s), "
        f"~{total_min / 60.0:.2f}h ({total_min:.0f} min), "
        f"total EIG={total_eig:.3f} bits, total Δmargin={total_drop:.1f} Elo",
        f"{'#':>2}  {'column':<29}  {'target':<34}  {'cheat':<6}  {'status':<8}  "
        f"{'agent':<15}  {'min':>4}  {'FI/hr(e-6)':>10}  {'EIG/hr':>6}  {'dElo/hr':>7}",
        "-" * 140,
    ]
    for step in steps:
        agent_name = AGENT_DISPLAY_NAMES.get(step.recommended_agent, step.recommended_agent)
        lines.append(
            f"{step.step:>2}  {step.column:<29}  {step.target_name[:34]:<34}  "
            f"{cheat_stars(step.cheat_level):<6}  {step.status_before:<8}  "
            f"{agent_name[:15]:<15}  {step.est_minutes:>4.0f}  "
            f"{step.fisher_info_per_hour * 1e6:>10.2f}  {step.eig_bits_per_hour:>6.3f}  "
            f"{step.expected_margin_drop_per_hour:>7.1f}"
        )
    lines.append("")
    lines.append("# Ready-to-run Hot Seat commands (sequential; run only when live verification is paused/held):")
    for step in steps:
        lines.append(
            f"# [{step.step}/{len(steps)}] {step.target_name} ({cheat_stars(step.cheat_level)}) "
            f"in {step.column} (~{step.est_minutes:.0f}m, FI/hr={step.fisher_info_per_hour * 1e6:.2f}e-6)"
        )
        lines.append(shlex.join(step.command))
    return "\n".join(lines)


def format_report(cells: list[ScheduledCell], *, top: int = 15) -> str:
    """Concise ranked table of the highest-value scoreboard cells to play next."""
    shown = cells[: max(1, top)]
    lines = [
        f"Scoreboard Uncertainty Scheduler — top {len(shown)} of {len(cells)} playable cells",
        f"{'#':>2}  {'prio':>6}  {'status':<8}  {'column':<29}  {'target':<34}  {'cheat':<6}  "
        f"{'record':>7}  {'margin':>6}  {'agent':<15}  {'EIG b':>6}  {'dElo':>5}",
        "-" * 146,
    ]
    for rank, cell in enumerate(shown, 1):
        record = "0/0" if cell.games == 0 else f"{cell.wins}/{cell.games}"
        agent_name = AGENT_DISPLAY_NAMES.get(cell.recommended_agent, cell.recommended_agent)
        lines.append(
            f"{rank:>2}  {cell.priority:>6.2f}  {cell.status:<8}  {cell.column:<29}  "
            f"{cell.target_name[:34]:<34}  {cheat_stars(cell.cheat_level):<6}  "
            f"{record:>7}  ±{cell.margin:>5.0f}  {agent_name[:15]:<15}  "
            f"{cell.eig_bits:>6.3f}  {cell.expected_margin_drop:>5.1f}"
        )
    if len(cells) > len(shown):
        saturated = cells[-min(5, len(cells) - len(shown)) :]
        lines.append("")
        lines.append("Most saturated cells (lowest value per host hour — deprioritize):")
        for cell in reversed(saturated):
            lines.append(
                f"  - {cell.column} | {cell.target_name} ({cell.wins}/{cell.games}, "
                f"±{cell.margin:.0f} Elo, EIG={cell.eig_bits:.4f} bits, Δ={cell.expected_margin_drop:.2f} Elo)"
            )
    return "\n".join(lines)


class StaleScoreboardError(RuntimeError):
    """Raised when a scoreboard snapshot fails the configured freshness guard."""

    def __init__(self, message: str, freshness: dict[str, Any]) -> None:
        super().__init__(message)
        self.freshness = freshness


def _format_utc(epoch: float) -> str:
    return datetime.datetime.fromtimestamp(epoch, datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def _parse_utc_timestamp(value: Any) -> float | None:
    """Parse an ISO-8601 UTC string or numeric Unix epoch into UTC seconds."""
    if isinstance(value, bool) or value is None:
        return None
    if isinstance(value, (int, float)):
        ts = float(value)
        return ts if math.isfinite(ts) and ts > 0.0 else None
    if not isinstance(value, str):
        return None
    text = value.strip()
    if not text:
        return None
    if text.endswith(("Z", "z")):
        text = text[:-1] + "+00:00"
    try:
        parsed = datetime.datetime.fromisoformat(text)
    except ValueError:
        return None
    if parsed.tzinfo is None:
        parsed = parsed.replace(tzinfo=datetime.timezone.utc)
    return parsed.timestamp()


def extract_scoreboard_timestamp(data: dict[str, Any]) -> tuple[float | None, str | None]:
    """Extract the snapshot's embedded UTC epoch timestamp and source field.

    Checks explicit top-level snapshot generation timestamps first, then falls
    back to the newest `columns[].to` watermark produced by `beta/elo_page.py`.
    """
    if not isinstance(data, dict):
        return None, None
    for key in _SNAPSHOT_TIMESTAMP_KEYS:
        ts = _parse_utc_timestamp(data.get(key))
        if ts is not None:
            return ts, key
    col_timestamps: list[float] = []
    for col in data.get("columns") or ():
        if isinstance(col, dict):
            ts = _parse_utc_timestamp(col.get("to"))
            if ts is not None:
                col_timestamps.append(ts)
    if col_timestamps:
        return max(col_timestamps), "columns[].to"
    return None, None


def inspect_scoreboard_freshness(
    path_str: str,
    data: dict[str, Any],
    *,
    max_age_s: float | None = None,
    now: float | None = None,
) -> dict[str, Any]:
    """Evaluate scoreboard snapshot freshness from both file mtime and embedded timestamp.

    When `max_age_s > 0`, this check fails closed: the snapshot is rejected if
    either its file mtime or its embedded timestamp exceeds `max_age_s`, or if
    neither timestamp is available to prove freshness (e.g. unstamped stdin).
    """
    if max_age_s is not None and (not math.isfinite(max_age_s) or max_age_s < 0.0):
        raise ValueError("--max-scoreboard-age-s must be a non-negative finite number")
    now_epoch = time.time() if now is None else float(now)

    mtime_epoch: float | None = None
    mtime_age_s: float | None = None
    if path_str != "-":
        stat_result = Path(path_str).expanduser().stat()
        mtime_epoch = float(stat_result.st_mtime)
        mtime_age_s = max(0.0, now_epoch - mtime_epoch)

    embedded_epoch, embedded_source = extract_scoreboard_timestamp(data)
    embedded_age_s = max(0.0, now_epoch - embedded_epoch) if embedded_epoch is not None else None

    observed_ages = [age for age in (mtime_age_s, embedded_age_s) if age is not None]
    effective_age_s = max(observed_ages) if observed_ages else None

    enforced = max_age_s is not None and max_age_s > 0.0
    reasons: list[str] = []
    if enforced:
        limit = float(max_age_s)
        if not observed_ages:
            reasons.append("no file mtime or embedded timestamp is available to prove freshness")
        else:
            if mtime_age_s is not None and mtime_age_s > limit:
                reasons.append(
                    f"file mtime is {mtime_age_s:.0f}s old ({_format_utc(mtime_epoch)}, limit {limit:.0f}s)"
                )
            if embedded_age_s is not None and embedded_age_s > limit:
                reasons.append(
                    f"embedded {embedded_source} is {embedded_age_s:.0f}s old "
                    f"({_format_utc(embedded_epoch)}, limit {limit:.0f}s)"
                )

    return {
        "fresh": not reasons,
        "enforced": enforced,
        "max_age_s": None if max_age_s is None else float(max_age_s),
        "age_s": None if effective_age_s is None else round(effective_age_s, 1),
        "mtime_age_s": None if mtime_age_s is None else round(mtime_age_s, 1),
        "mtime_utc": _format_utc(mtime_epoch) if mtime_epoch is not None else None,
        "embedded_age_s": None if embedded_age_s is None else round(embedded_age_s, 1),
        "embedded_utc": _format_utc(embedded_epoch) if embedded_epoch is not None else None,
        "embedded_source": embedded_source,
        "reasons": reasons,
    }


def run_refresh_command(
    refresh_cmd: str,
    scoreboard_path: Path,
    *,
    timeout_s: float = DEFAULT_REFRESH_TIMEOUT_S,
) -> None:
    """Invoke an explicit opt-in refresh command to regenerate a missing/stale scoreboard."""
    if not refresh_cmd or not refresh_cmd.strip():
        raise ValueError("--refresh-cmd must be a non-empty command")
    if not math.isfinite(timeout_s) or timeout_s <= 0.0:
        raise ValueError("--refresh-timeout-s must be a positive finite number")
    argv = [
        token.replace("{scoreboard}", str(scoreboard_path))
        for token in shlex.split(refresh_cmd)
    ]
    if not argv:
        raise ValueError("--refresh-cmd parsed to empty argv")
    env = {**os.environ, "CIVVIS_SCOREBOARD_PATH": str(scoreboard_path)}
    try:
        completed = subprocess.run(
            argv,
            capture_output=True,
            text=True,
            timeout=timeout_s,
            check=False,
            env=env,
        )
    except subprocess.TimeoutExpired as exc:
        raise RuntimeError(f"refresh command timed out after {timeout_s:.0f}s") from exc
    except OSError as exc:
        raise RuntimeError(f"refresh command could not start: {exc}") from exc
    if completed.returncode != 0:
        detail = (completed.stderr or completed.stdout or "").strip().splitlines()
        tail = f": {detail[-1]}" if detail else ""
        raise RuntimeError(f"refresh command exited {completed.returncode}{tail}")


def load_scoreboard(path_str: str) -> dict[str, Any]:
    if path_str == "-":
        return json.loads(sys.stdin.read())
    return json.loads(Path(path_str).expanduser().read_text(encoding="utf-8"))


def load_fresh_scoreboard(
    path_str: str,
    *,
    max_age_s: float | None = None,
    refresh_cmd: str | None = None,
    refresh_timeout_s: float = DEFAULT_REFRESH_TIMEOUT_S,
    now: float | None = None,
) -> tuple[dict[str, Any], dict[str, Any]]:
    """Load the scoreboard snapshot, optionally running `--refresh-cmd` once if
    missing or stale, and fail closed with `StaleScoreboardError` if still stale."""
    if max_age_s is not None and (not math.isfinite(max_age_s) or max_age_s < 0.0):
        raise ValueError("--max-scoreboard-age-s must be a non-negative finite number")
    if refresh_cmd and path_str == "-":
        raise ValueError("--refresh-cmd cannot be used with --scoreboard - (stdin)")

    refreshed = False
    scoreboard_path = Path(path_str).expanduser() if path_str != "-" else None

    try:
        data = load_scoreboard(path_str)
    except (OSError, ValueError) as first_error:
        if not refresh_cmd or scoreboard_path is None:
            raise
        try:
            run_refresh_command(refresh_cmd, scoreboard_path, timeout_s=refresh_timeout_s)
        except RuntimeError as refresh_error:
            raise RuntimeError(
                f"scoreboard snapshot unreadable ({first_error}) and refresh failed ({refresh_error})"
            ) from refresh_error
        refreshed = True
        data = load_scoreboard(path_str)

    freshness = inspect_scoreboard_freshness(path_str, data, max_age_s=max_age_s, now=now)
    if not freshness["fresh"] and refresh_cmd and not refreshed and scoreboard_path is not None:
        try:
            run_refresh_command(refresh_cmd, scoreboard_path, timeout_s=refresh_timeout_s)
        except RuntimeError as refresh_error:
            reason_text = "; ".join(freshness["reasons"])
            raise StaleScoreboardError(
                f"scoreboard snapshot {path_str} is stale ({reason_text}) and refresh failed ({refresh_error})",
                freshness,
            ) from refresh_error
        refreshed = True
        data = load_scoreboard(path_str)
        freshness = inspect_scoreboard_freshness(
            path_str, data, max_age_s=max_age_s, now=None if now is None else now
        )

    freshness["refreshed"] = refreshed
    if not freshness["fresh"]:
        reason_text = "; ".join(freshness["reasons"])
        suffix = " even after --refresh-cmd succeeded" if refreshed else ""
        raise StaleScoreboardError(
            f"scoreboard snapshot {path_str} is stale{suffix}: {reason_text}; "
            "refusing to apply stale policy (refresh snapshot or pass --max-scoreboard-age-s 0 to disable)",
            freshness,
        )
    return data, freshness


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument(
        "--scoreboard",
        default=str(DEFAULT_SCOREBOARD),
        help="path to scoreboard JSON (default: ~/.civvis-scoreboard-live.json, or '-' for stdin)",
    )
    parser.add_argument(
        "--max-scoreboard-age-s",
        type=float,
        default=None,
        metavar="SECONDS",
        help=(
            f"maximum allowed scoreboard age in seconds checked against file mtime and embedded timestamp "
            f"(default: {DEFAULT_MAX_SCOREBOARD_AGE_S} for --apply-policy; 0 disables)"
        ),
    )
    parser.add_argument(
        "--refresh-cmd",
        default=None,
        metavar="CMD",
        help=(
            "optional command invoked once if the scoreboard snapshot is missing or stale "
            "(receives CIVVIS_SCOREBOARD_PATH in env and optional {scoreboard} token; "
            "recommended target: 'python3 tools/refresh_scoreboard_snapshot.py --output {scoreboard}')"
        ),
    )
    parser.add_argument(
        "--refresh-timeout-s",
        type=float,
        default=DEFAULT_REFRESH_TIMEOUT_S,
        metavar="SECONDS",
        help=f"timeout in seconds for --refresh-cmd (default: {DEFAULT_REFRESH_TIMEOUT_S})",
    )
    parser.add_argument("--report", action="store_true", help="print ranked table of top-N highest-value cells")
    parser.add_argument("--next-policy", action="store_true", help="emit ready-to-apply CIVVIS_SEAT_* policy block")
    parser.add_argument(
        "--apply-policy",
        default=None,
        metavar="PATH",
        help="validate the selected --next-policy block and atomically merge it into PATH",
    )
    parser.add_argument(
        "--hotseat-batch",
        "--hotseat-plan",
        dest="hotseat_batch",
        action="store_true",
        help="emit a ready-to-run Hot Seat schedule targeting Lv 9/10 cells prioritized by Fisher info/hr",
    )
    parser.add_argument(
        "--games",
        type=int,
        default=None,
        help="number of games to plan for --hotseat-batch (default: all unrated Lv 9/10 cells)",
    )
    parser.add_argument(
        "--budget-hours",
        type=float,
        default=None,
        help="maximum estimated wall-clock hours for --hotseat-batch",
    )
    parser.add_argument(
        "--unrated-only",
        action="store_true",
        help="restrict --hotseat-batch to currently unrated (0-game) Lv 9/10 cells",
    )
    parser.add_argument(
        "--no-fast-turns",
        action="store_true",
        help="omit --fast-turns from emitted Hot Seat commands",
    )
    parser.add_argument("--json", action="store_true", help="emit ranked cells and policy recommendations as JSON")
    parser.add_argument("--top", type=int, default=15, help="number of cells to display in --report / --json (default: 15)")
    parser.add_argument("--rank", type=int, default=1, help="1-based rank to emit for --next-policy (default: 1)")
    parser.add_argument("--column", default=None, help="restrict to one scoreboard column")
    parser.add_argument("--kind", choices=("all", "level", "mod", "agent"), default="all", help="restrict row kind")
    parser.add_argument("--max-cheat", type=int, default=None, help="restrict to cells with cheat <= N (0 = fair play only)")
    parser.add_argument("--min-cheat", type=int, default=None, help="restrict to cells with cheat >= N")
    parser.add_argument("--no-lv9-10", action="store_true", help="do not synthesize unplayed Firaxis Lv 9/10 rows")
    parser.add_argument(
        "--single-player-only",
        action="store_true",
        help="exclude Hot Seat-only Lv 9/10 cells so the policy applies directly to civvis-game-supervisor.sh",
    )
    args = parser.parse_args(argv)
    if args.top < 1 or args.rank < 1:
        parser.error("--top and --rank must be positive integers")
    if args.games is not None and args.games < 1:
        parser.error("--games must be a positive integer")
    if args.budget_hours is not None and (not math.isfinite(args.budget_hours) or args.budget_hours <= 0.0):
        parser.error("--budget-hours must be a positive number")
    if args.max_scoreboard_age_s is not None and (
        not math.isfinite(args.max_scoreboard_age_s) or args.max_scoreboard_age_s < 0.0
    ):
        parser.error("--max-scoreboard-age-s must be a non-negative number")
    if not math.isfinite(args.refresh_timeout_s) or args.refresh_timeout_s <= 0.0:
        parser.error("--refresh-timeout-s must be a positive number")
    if args.refresh_cmd and args.scoreboard == "-":
        parser.error("--refresh-cmd cannot be combined with --scoreboard -")
    if args.apply_policy and args.hotseat_batch:
        parser.error("--apply-policy cannot be combined with --hotseat-batch")

    effective_max_age_s = (
        args.max_scoreboard_age_s
        if args.max_scoreboard_age_s is not None
        else (float(DEFAULT_MAX_SCOREBOARD_AGE_S) if args.apply_policy else 0.0)
    )

    try:
        data, freshness = load_fresh_scoreboard(
            args.scoreboard,
            max_age_s=effective_max_age_s,
            refresh_cmd=args.refresh_cmd,
            refresh_timeout_s=args.refresh_timeout_s,
        )
        if args.hotseat_batch:
            steps = plan_hotseat_batch(
                data,
                games=args.games,
                budget_hours=args.budget_hours,
                column_filter=args.column,
                min_cheat=args.min_cheat,
                max_cheat=args.max_cheat,
                unrated_only=args.unrated_only,
                fast_turns=not args.no_fast_turns,
            )
            if not steps:
                print("scoreboard_scheduler: no Hot Seat Lv 9/10 cells matched the filters", file=sys.stderr)
                return 1
            if args.json:
                total_minutes = round(sum(step.est_minutes for step in steps), 1)
                payload = {
                    "total_games": len(steps),
                    "estimated_minutes": total_minutes,
                    "estimated_hours": round(total_minutes / 60.0, 2),
                    "total_eig_bits": round(sum(step.eig_bits for step in steps), 4),
                    "total_expected_margin_drop": round(sum(step.expected_margin_drop for step in steps), 2),
                    "scoreboard_freshness": freshness,
                    "schedule": [step.to_dict() for step in steps],
                }
                print(json.dumps(payload, indent=2, sort_keys=True))
                return 0
            print(format_hotseat_batch(steps))
            return 0

        ranked = score_scoreboard(
            data,
            include_lv9_10=not args.no_lv9_10,
            single_player_only=args.single_player_only,
            column_filter=args.column,
            kind_filter=args.kind,
            max_cheat=args.max_cheat,
            min_cheat=args.min_cheat,
        )
    except StaleScoreboardError as error:
        print(f"scoreboard_scheduler: {error}", file=sys.stderr)
        return EXIT_STALE_SCOREBOARD
    except (OSError, ValueError, RuntimeError) as error:
        print(f"scoreboard_scheduler: {error}", file=sys.stderr)
        return 2

    if not ranked:
        print("scoreboard_scheduler: no playable cells matched the filters", file=sys.stderr)
        return 1

    idx = min(args.rank - 1, len(ranked) - 1)
    chosen_policy = policy_lines(ranked[idx])
    if args.apply_policy:
        try:
            apply_policy_atomically(Path(args.apply_policy), "\n".join(chosen_policy) + "\n")
        except (OSError, ValueError) as error:
            print(f"scoreboard_scheduler: failed to apply policy: {error}", file=sys.stderr)
            return 2

    if args.json:
        payload = {
            "total_cells": len(ranked),
            "scoreboard_freshness": freshness,
            "top": [cell.to_dict() for cell in ranked[: args.top]],
            "next_policy": chosen_policy,
        }
        print(json.dumps(payload, indent=2, sort_keys=True))
        return 0

    if args.next_policy or args.apply_policy:
        print("\n".join(chosen_policy))
        return 0

    print(format_report(ranked, top=args.top))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
