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
import json
import math
import sys
from pathlib import Path
from typing import Any

#: Default live scoreboard snapshot path (read-only).
DEFAULT_SCOREBOARD = Path.home() / ".civvis-scoreboard-live.json"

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
COLUMN_SPECS: dict[str, dict[str, Any]] = {
    "continents6": {
        "label": "6P Continents (all)",
        "map": "Continents.lua",
        "map_size": "MAPSIZE_SMALL",
        "players": 6,
        "rivals": 5,
        "speed": "GAMESPEED_ONLINE",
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
}

AGENT_DISPLAY_NAMES: dict[str, str] = {
    "jack": "JackOfAllTrades",
    "siege": "SiegeTheDay",
    "moonshot": "MoonshotMaven",
    "tourist": "TouristTrap",
    "holy": "HolyRoller",
    "swing": "SwingVote",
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
    4: "Lv 4 Prince",
    5: "Lv 5 King",
    6: "Lv 6 Emperor",
    7: "Lv 7 Immortal",
    8: "Lv 8 Deity",
    9: "Lv 9",
    10: "Lv 10",
}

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
                "name": "Firaxis AI",
                "note": LEVEL_NOTES[level],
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

    def to_dict(self) -> dict[str, Any]:
        return {
            **dataclasses.asdict(self),
            "cheat_stars": cheat_stars(self.cheat_level),
            "difficulty": LEVEL_TO_DIFFICULTY[self.difficulty_level],
            "recommended_agent_name": AGENT_DISPLAY_NAMES.get(self.recommended_agent, self.recommended_agent),
            "policy": policy_lines(self),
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
                target_name = f"{row.get('name', 'Firaxis AI')} {row.get('note', LEVEL_NOTES.get(level, f'Lv {level}'))}".strip()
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
        hotseat_cmd = [
            "python3 tools/civ6_hotseat.py",
            f"--players {spec['players']}",
            "--civvis-seats 1",
            f"--agents {cell.recommended_agent}",
            f"--map {spec['map']}",
            f"--map-size {spec['map_size']}",
            f"--difficulty {difficulty}",
            f"--firaxis-cheat-level {cell.firaxis_cheat_level}",
        ]
        if victories_off:
            hotseat_cmd.append(f"--victories-off {victories_off}")
        lines.append(
            f"# Note: Lv {cell.difficulty_level} ({cheat_stars(cell.cheat_level)}) requires Hot Seat handicap injection:"
        )
        lines.append(f"#   {' '.join(hotseat_cmd)}")
    return lines


def format_report(cells: list[ScheduledCell], *, top: int = 15) -> str:
    """Concise ranked table of the highest-value scoreboard cells to play next."""
    shown = cells[: max(1, top)]
    lines = [
        f"Scoreboard Uncertainty Scheduler — top {len(shown)} of {len(cells)} playable cells",
        f"{'#':>2}  {'prio':>6}  {'status':<8}  {'column':<29}  {'target':<32}  {'cheat':<6}  "
        f"{'record':>7}  {'margin':>6}  {'agent':<15}  {'EIG b':>6}  {'dElo':>5}",
        "-" * 144,
    ]
    for rank, cell in enumerate(shown, 1):
        record = "0/0" if cell.games == 0 else f"{cell.wins}/{cell.games}"
        agent_name = AGENT_DISPLAY_NAMES.get(cell.recommended_agent, cell.recommended_agent)
        lines.append(
            f"{rank:>2}  {cell.priority:>6.2f}  {cell.status:<8}  {cell.column:<29}  "
            f"{cell.target_name[:32]:<32}  {cheat_stars(cell.cheat_level):<6}  "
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


def load_scoreboard(path_str: str) -> dict[str, Any]:
    if path_str == "-":
        return json.loads(sys.stdin.read())
    return json.loads(Path(path_str).expanduser().read_text(encoding="utf-8"))


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument(
        "--scoreboard",
        default=str(DEFAULT_SCOREBOARD),
        help="path to scoreboard JSON (default: ~/.civvis-scoreboard-live.json, or '-' for stdin)",
    )
    parser.add_argument("--report", action="store_true", help="print ranked table of top-N highest-value cells")
    parser.add_argument("--next-policy", action="store_true", help="emit ready-to-apply CIVVIS_SEAT_* policy block")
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

    try:
        data = load_scoreboard(args.scoreboard)
        ranked = score_scoreboard(
            data,
            include_lv9_10=not args.no_lv9_10,
            single_player_only=args.single_player_only,
            column_filter=args.column,
            kind_filter=args.kind,
            max_cheat=args.max_cheat,
            min_cheat=args.min_cheat,
        )
    except (OSError, ValueError) as error:
        print(f"scoreboard_scheduler: {error}", file=sys.stderr)
        return 2

    if not ranked:
        print("scoreboard_scheduler: no playable cells matched the filters", file=sys.stderr)
        return 1

    if args.json:
        payload = {
            "total_cells": len(ranked),
            "top": [cell.to_dict() for cell in ranked[: args.top]],
            "next_policy": policy_lines(ranked[min(args.rank - 1, len(ranked) - 1)]),
        }
        print(json.dumps(payload, indent=2, sort_keys=True))
        return 0

    if args.next_policy:
        idx = min(args.rank - 1, len(ranked) - 1)
        print("\n".join(policy_lines(ranked[idx])))
        return 0

    print(format_report(ranked, top=args.top))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
