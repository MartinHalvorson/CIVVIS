//! `midgame-envoys-break-runaway-suzerainties` (opt-in): prizes taking over a
//! high-value City-State Suzerainty held by a visible table runaway (Science,
//! Diplomacy, Culture, or Religion leader) when the flip is within 3 Envoys
//! and we hold enough Envoys to take it cleanly.
//!
//! Flipping a runaway leader's Suzerainty is a double swing: it strips their
//! +1 Diplomatic Favor/turn and Suzerain yield multiplier (e.g., Geneva +15%
//! Science, Bologna +2 GPP, Auckland coastal Prod, Brussels +15% Wonder Prod)
//! and transfers both directly to us. Strictly reads public victory-progress
//! and public City-State Suzerain counts; zero hidden rival information.
//!
//! Off by default (`AdvancedAi::legacy()` and frozen rival chairs stay
//! bit-identical).

use super::*;

const RUNAWAY_SUZ_PROGRESS_FLOOR: i32 = 55;
const RUNAWAY_SUZ_DVP_FLOOR: i64 = 12;
const RUNAWAY_SUZ_MAX_NEEDED: i64 = 3;
const RUNAWAY_SUZ_SWING_PRIZE: i64 = 240;

impl AdvancedAi {
    fn envoy_holder_is_runaway(&self, g: &Game, pid: usize, holder: usize) -> bool {
        let Some(rival) = g.players.get(holder) else {
            return false;
        };
        if holder == pid
            || !rival.alive
            || !rival.is_major()
            || !g.has_met(pid, holder)
            || g.same_team(pid, holder)
            || g.alliance_with(pid, holder).is_some()
        {
            return false;
        }
        if self.rival_victory_pressure(g, holder).progress >= RUNAWAY_SUZ_PROGRESS_FLOOR {
            return true;
        }
        if g.victory_conditions.diplomatic && rival.dvp >= RUNAWAY_SUZ_DVP_FLOOR {
            return true;
        }
        if g.victory_conditions.science
            && rival.science_projects.iter().any(|p| {
                matches!(
                    p.as_str(),
                    "launch_earth_satellite"
                        | "launch_moon_landing"
                        | "launch_mars_colony"
                        | "launch_exoplanet_expedition"
                )
            })
        {
            return true;
        }
        false
    }

    /// Bonus score in `advanced_envoys` for breaking a runaway rival's narrow
    /// Suzerainty lead (`needed <= 3` and we have enough Envoys in hand).
    /// Zero when off, frozen, or not held by an unallied runaway rival.
    pub(super) fn runaway_suzerain_flip_bonus(
        &self,
        g: &Game,
        pid: usize,
        minor_id: usize,
        needed: i64,
    ) -> i64 {
        if !self.midgame_envoys_break_runaway_suzerainties || !self.plays_planning_rules() {
            return 0;
        }
        if needed <= 0 || needed > RUNAWAY_SUZ_MAX_NEEDED {
            return 0;
        }
        if g.players[pid].envoys_free < needed {
            return 0;
        }
        let Some(holder) = g.suzerain_of(minor_id) else {
            return 0;
        };
        if !self.envoy_holder_is_runaway(g, pid, holder) {
            return 0;
        }
        let type_weight: i64 = match g.players[minor_id].city_state_type.as_deref() {
            Some("scientific" | "industrial") => 60,
            Some("cultural" | "trade") => 40,
            _ => 0,
        };
        (RUNAWAY_SUZ_SWING_PRIZE + type_weight) / needed
    }
}

#[cfg(test)]
mod tests;
