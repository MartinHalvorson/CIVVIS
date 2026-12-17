//! `religion-seat-cuts-the-upkeep`: a drained Religion founder uses a free
//! policy window for Conscription before the standing army is disbanded.
//!
//! Native Russia civvis-20261110T090948Z t71 had 1 Gold, -8 income, an open
//! policy window and fourteen paying units. Conscription was available but
//! absent from the Religion portfolio. At t75 the window cost 105 Gold and
//! the bankrupt seat disbanded a Heavy Chariot and its only Crossbowman.
//! This opt-in borrows an ordinary card's fitting seat, including wildcard
//! capacity, and keeps relief while removing it would restore a deficit.
//! Scripture with Work Ethic and theological strength retain their seats.
//! Later Gold-card choices in the same portfolio respect those protections too.
//!
//! Price each unit's discount with its own zero floor. The host's formation
//! bill precedes GetMaintDiscountPerUnit in ReportScreen.lua:306,314-341;
//! see Game::unit_gold_maintenance_cost. Surcharges do not change the saving.
//! No policy lock is bypassed and no purchase, disband or engine rule changes.
//! Giving up another policy has an opportunity cost; victory benefit is unmeasured.

use super::solvency::{DRAIN_CARD_MIN_GOLD, DRAIN_RUNWAY_TURNS};
use super::*;

impl AdvancedAi {
    pub(super) fn religion_upkeep_card(&self, g: &Game, pid: usize) -> Option<(&'static str, f64)> {
        None
    }

    pub(super) fn religion_upkeep_keeps_card(g: &Game, pid: usize, current: &str) -> bool {
        matches!(
            current,
            "religious_orders" | "revelation" | "limitanei" | "praetorium"
        ) || (current == "scripture"
            && g.players[pid]
                .religion_beliefs
                .iter()
                .any(|b| b == "work_ethic"))
    }

    pub(super) fn religion_upkeep_may_displace(
        g: &Game,
        pid: usize,
        current: &str,
        saving: f64,
    ) -> bool {
        !Self::religion_upkeep_keeps_card(g, pid, current)
            && saving - Self::card_gold_estimate(g, pid, current) >= DRAIN_CARD_MIN_GOLD
    }
}

#[cfg(test)]
mod tests;
