//! `congress-racers-keep-their-favor`: every seat whose lane races the World
//! Congress (`science-seat-races-the-congress`,
//! `culture-and-religion-race-the-congress`,
//! `domination-and-adaptive-race-the-congress`, or assigned Diplomacy) keeps
//! its Diplomatic Favor instead of selling it to rivals for Gold while
//! Diplomatic Victory is enabled and the treasury is solvent.
//!
//! **Why (600-game live-baseline forensic audit + live bridge audit).**
//! After `#10731` armed Congress racing across every lane, both the planner
//! (`diplomacy.rs`: `clear_surplus_market_deals`, Culture trade fallback, and
//! bilateral `strategic_bilateral_trade`) and the live bridge
//! (`civvis_orders.rs`: `plan_races_diplomacy`) still only protected Diplomatic
//! Favor for `VictoryTarget::Diplomacy`. Every other lane sold its Favor to
//! rivals — simultaneously emptying its own World Leader vote bank and arming
//! rivals with extra Congress votes. Across alive seats in 600 live-baseline
//! games, `diplomatic` averaged 4.21 World Leader DVP while Favor-selling
//! lanes trailed sharply (`culture` 3.38, `religious` 3.60, `civvis` 3.66,
//! `science` 3.72, `domination` 3.80).
//!
//! Exact no-op when off, on `AdvancedAi::legacy()`, on frozen rival chairs,
//! when Diplomatic Victory is disabled, or when the treasury is draining with
//! fewer than 10 turns of runway and no met rival has reached 12 DVP.

use super::*;

/// Turns of negative Gold income below which a draining treasury may still
/// sell Diplomatic Favor to avoid disbanding military units (matches
/// `FAVOR_DRAIN_RUNWAY_TURNS` in `civvis_orders.rs`).
const RACER_FAVOR_DRAIN_RUNWAY_TURNS: f64 = 10.0;

/// Rival DVP threshold at which even a draining treasury holds its Favor
/// (matches `FAVOR_DRAIN_HOLD_DVP` in `civvis_orders.rs`).
const RACER_FAVOR_DRAIN_HOLD_DVP: i64 = 12;

impl AdvancedAi {
    /// Whether this seat's dealt or active lane is armed to race the World
    /// Congress for Diplomatic Victory points (mirrors
    /// `diplomacy/live_world_leader.rs::races_the_congress`, falling back to
    /// `victory_target` when `set_keeps_its_assignment` was not called).
    pub(super) fn races_the_congress_for_favor(&self) -> bool {
        match self.dealt_lane.or(self.victory_target) {
            Some(VictoryTarget::Diplomacy) => true,
            Some(VictoryTarget::Culture | VictoryTarget::Religion) => {
                self.culture_and_religion_race_the_congress
            }
            Some(VictoryTarget::Science) => self.science_seat_races_the_congress,
            _ => self.domination_and_adaptive_race_the_congress,
        }
    }

    /// Whether `congress-racers-keep-their-favor` protects `pid`'s Diplomatic
    /// Favor from being sold to rivals on this turn.
    pub(super) fn racer_keeps_diplomatic_favor(&self, g: &Game, pid: usize) -> bool {
        if !self.congress_racers_keep_their_favor
            || !self.plays_planning_rules()
            || !g.victory_conditions.diplomatic
            || !self.races_the_congress_for_favor()
        {
            return false;
        }
        let Some(player) = g.players.get(pid) else {
            return false;
        };
        if !player.is_major() {
            return false;
        }
        let drained = player.gold_per_turn.is_finite()
            && player.gold_per_turn < 0.0
            && player.gold < -player.gold_per_turn * RACER_FAVOR_DRAIN_RUNWAY_TURNS;
        if drained {
            let rival_near_win = g.players.iter().any(|other| {
                other.id != pid
                    && other.alive
                    && other.is_major()
                    && g.has_met(pid, other.id)
                    && other.dvp >= RACER_FAVOR_DRAIN_HOLD_DVP
            });
            if !rival_near_win {
                return false;
            }
        }
        true
    }

    /// Public hook for the live `civvis_orders` bridge (`paid_diplomacy::favor`):
    /// holds live Favor sales on every Congress-racing lane just as the planner
    /// holds bilateral Favor sales.
    pub fn keeps_racer_favor_on_bridge(&self, g: &Game, pid: usize) -> bool {
        self.racer_keeps_diplomatic_favor(g, pid)
    }
}

#[cfg(test)]
mod tests;
