//! `foreign-ministry-fuels-the-congress`: when Diplomatic Victory is enabled,
//! every non-Sweden Government Plaza lane picks the Foreign Ministry (+3
//! Diplomatic Favor/turn, -50% city-state levy cost, +4 levied unit strength)
//! as its Tier-2 Plaza building unless an active major war with a large Faith
//! bank urgently needs the Grand Master's Chapel.
//!
//! **Why (Series 3 Quick & 300-game live baseline).** In games with Diplomatic
//! Victory on, World Congress decides the majority of outcomes (`+2` Favor per
//! turn translates to roughly `+4 pp` wins on the Series 3 Quick table). Right
//! now `plaza_lane_plan` selects `foreign_ministry` only for
//! `VictoryTarget::Diplomacy`; `Science`, `Score`, and untargeted seats build
//! `intelligence_agency` (0 Favor/t), while `Culture` and `Religion` build
//! `grand_masters_chapel` (0 Favor/t) — permanently locking out the Foreign
//! Ministry's `+3` Favor/turn (200–350 extra Favor per game) and Nobel Peace
//! Prize points.
//!
//! **What it does.** When enabled on a planning seat (`plays_planning_rules`)
//! and `g.victory_conditions.diplomatic` is true:
//! - Inside `plaza_lane_plan`, switches Tier-2 to `DIPLOMAT_PLAZA_TIERS`
//!   (`["ancestral_hall", "foreign_ministry"]`) for every covered lane except
//!   Sweden (`kristina_builds_here`) and seats currently at war with a major
//!   while holding at least `CHAPEL_FAITH_BANK` (600) unspent Faith (which
//!   keep Grand Master's Chapel to convert Faith into defenders).
//! - When Diplomatic Victory is off (e.g. Science-only shapes), does nothing
//!   so `Science` retains `intelligence_agency` for Disrupt Rocketry spies.
//!
//! Off by default; `AdvancedAi::legacy()` and frozen rival chairs are
//! unchanged.

use super::*;

impl AdvancedAi {
    /// Whether `foreign-ministry-fuels-the-congress` switches a Government
    /// Plaza lane's Tier-2 building to `foreign_ministry` (+3 Favor/turn).
    pub(super) fn foreign_ministry_plaza_active(&self, g: &Game, pid: usize) -> bool {
        if !self.foreign_ministry_fuels_the_congress
            || !self.plays_planning_rules()
            || !g.victory_conditions.diplomatic
            || self.base.kristina_builds_here(g, pid)
        {
            return false;
        }
        // Keep Grand Master's Chapel available when a seat is actively fighting
        // a major war with a large unspent Faith bank that can buy defenders.
        let chapel_war_emergency = g.at_war_with_a_major(pid)
            && g.players[pid].faith >= super::faith_bank_raises_the_chapel::CHAPEL_FAITH_BANK;
        !chapel_war_emergency
    }
}

#[cfg(test)]
mod tests;
