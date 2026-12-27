//! `every-lane-wins-winnable-competitions`: closes three concrete gaps that
//! caused CIVVIS seats across all eight lanes to miss 36.7% (238/648) of
//! winnable Aid Requests and lose 58 of 600 live-baseline games at 18-19 DVP:
//!
//! 1. **Aid Request Gold reserve (`aid_request_gold_held`)**: inside
//!    [`AdvancedAi::purchase_upkeep_floor`], holds back discretionary Gold
//!    spending for the exact finish-line gift (`gap + GOLD_RESERVE`, capped at
//!    200 Gold or 400 Gold inside the final two turns) during the last six
//!    turns of any active, peaceful, reachable Aid Request we do not yet lead,
//!    so discretionary purchases stop draining the treasury right before
//!    `ai::player::aid::choose` fires.
//! 2. **Multi-Aid-Request planning (`uses_multi_aid_request_planning`)**:
//!    evaluates *every* active Aid Request instead of only the earliest by
//!    deadline (`min_by_key`), so an already-led or at-war request never masks
//!    a second winnable request running at the same time.
//! 3. **All-lane smart racer competition claim
//!    (`every_lane_claims_racer_competition`)**: extends the proven racer rule
//!    (`Some(true)` in `diplo_competition_claim.rs`: claim `send_aid`,
//!    `train_athletes`, or `train_astronauts` only while trailing and able to
//!    finish in time, releasing the queue immediately once in sole first place)
//!    to the five lanes that currently return `None` on the live genome
//!    (`Diplomacy`, `Domination`, `Production`, `Score`, and adaptive `civvis`).
//!
//! Exact no-op when off, on `AdvancedAi::legacy()`, and on frozen rival chairs.

use super::*;

/// Turns before an Aid Request closes during which discretionary purchases
/// leave the finish-line gift in the treasury (3 turns ahead of
/// `aid::FINISH_WINDOW = 3` so Gold accumulates cleanly).
const AID_RESERVE_WINDOW: u32 = 6;

/// Matches `ai::player::aid::GOLD_RESERVE`.
const AID_GOLD_RESERVE: f64 = 10.0;

/// Matches `ai::player::aid::GIFT_MAX` and `LAST_GIFT_MAX`.
const AID_GIFT_MAX: f64 = 200.0;
const AID_LAST_GIFT_MAX: f64 = 400.0;

/// Matches `ai::player::aid::COLD_GIFT` (minimum gift for Unfriendly/Denounced
/// recipients on live Civ VI hosts).
const AID_COLD_GIFT: f64 = 30.0;

impl AdvancedAi {
    /// Whether `ai::player` should evaluate all running Aid Requests instead
    /// of only the earliest deadline.
    pub(crate) fn uses_multi_aid_request_planning(&self) -> bool {
        self.every_lane_wins_winnable_competitions && self.plays_planning_rules()
    }

    /// Whether every planning lane participates in the smart racer competition
    /// project claim (`Some(true)` in `diplo_competition_claim.rs`).
    pub(super) fn every_lane_claims_racer_competition(&self, g: &Game) -> bool {
        self.every_lane_wins_winnable_competitions
            && self.plays_planning_rules()
            && g.victory_conditions.diplomatic
    }

    fn send_aid_project_finishes_in(g: &Game, pid: usize, turns_left: u32) -> bool {
        g.player_city_ids(pid).into_iter().any(|cid| {
            let Some(item @ Item::Project { project }) = g.cities[&cid].queue.first() else {
                return false;
            };
            if project != "send_aid" {
                return false;
            }
            let production = g.city_yields(cid).production * g.item_prod_mult(pid, cid, Some(item));
            let remaining = g.item_remaining_cost_for_city(pid, cid, item);
            production.is_finite()
                && production > 0.0
                && remaining.is_finite()
                && (remaining / production).ceil() <= f64::from(turns_left)
        })
    }

    /// Gold held back from discretionary purchases for an imminent, winnable
    /// Aid Request gift (`+2` Diplomatic Victory Points + `100` Favor).
    /// Returns `0.0` when off, on legacy/frozen chairs, or when no reachable
    /// Aid Request needs a Gold gift within [`AID_RESERVE_WINDOW`] turns.
    pub(super) fn aid_request_gold_held(&self, g: &Game, pid: usize) -> f64 {
        if !self.every_lane_wins_winnable_competitions
            || !self.plays_planning_rules()
            || !g.victory_conditions.diplomatic
            || !g.players.get(pid).is_some_and(|player| player.is_major())
            || g.sends_no_aid_gift(pid)
        {
            return 0.0;
        }
        let gold = g.players[pid].gold;
        let income = g.players[pid].gold_per_turn.max(0.0);
        if !gold.is_finite() {
            return 0.0;
        }
        let mut held = 0.0_f64;

        // 1. Native engine Aid Requests (works on all seats).
        for running in &g.aid_requests {
            if running.ends <= g.turn || !running.admits(pid) {
                continue;
            }
            let turns_left = running.ends - g.turn;
            if turns_left > AID_RESERVE_WINDOW {
                continue;
            }
            let Some(target) = running.target else {
                continue;
            };
            if target == pid
                || !g
                    .players
                    .get(target)
                    .is_some_and(|player| player.alive && player.is_major())
                || !g.has_met(pid, target)
                || g.is_at_war(pid, target)
                || Self::send_aid_project_finishes_in(g, pid, turns_left)
            {
                continue;
            }
            let ours = running.scores.get(&pid).copied().unwrap_or(0.0);
            let rival_max = running
                .scores
                .iter()
                .filter(|(seat, _)| **seat != pid)
                .map(|(_, score)| *score)
                .filter(|score| score.is_finite())
                .fold(0.0, f64::max);
            if !ours.is_finite() || ours > rival_max {
                continue;
            }
            let amount = (rival_max - ours).floor() + 1.0 + (-ours).max(0.0).ceil();
            let cap = if turns_left <= 2 {
                AID_LAST_GIFT_MAX
            } else {
                AID_GIFT_MAX
            };
            let needed = amount + AID_GOLD_RESERVE;
            let reachable = gold + f64::from(turns_left.saturating_sub(1)) * income;
            if amount <= cap && needed <= reachable {
                held = held.max(needed);
            }
        }

        // 2. Live mirrored host Aid Requests (seat 0).
        if pid == 0 && g.aid_requests.is_empty() {
            for comp in &g.host_competitions {
                if !crate::ai::player::aid::is_aid(&comp.kind) || comp.ends <= g.turn {
                    continue;
                }
                let turns_left = comp.ends - g.turn;
                if turns_left > AID_RESERVE_WINDOW
                    || Self::send_aid_project_finishes_in(g, pid, turns_left)
                {
                    continue;
                }
                let ours = comp.ours;
                let rival_max = comp.rival.unwrap_or(comp.leader).max(0.0);
                if !ours.is_finite() || !rival_max.is_finite() || ours > rival_max {
                    continue;
                }
                let gap = (rival_max - ours).floor() + 1.0 + (-ours).max(0.0).ceil();
                // Reserve at least COLD_GIFT on live hosts where an Unfriendly
                // or Denounced recipient refuses 1-Gold gifts.
                let amount = gap.max(AID_COLD_GIFT);
                let cap = if turns_left <= 2 {
                    AID_LAST_GIFT_MAX
                } else {
                    AID_GIFT_MAX
                };
                let needed = amount + AID_GOLD_RESERVE;
                let reachable = gold + f64::from(turns_left.saturating_sub(1)) * income;
                if amount <= cap && needed <= reachable {
                    held = held.max(needed);
                }
            }
        }

        held
    }
}

#[cfg(test)]
mod tests;
