//! `feudalism-before-the-second-government`: after Political Philosophy (Tier 1
//! government), research Feudalism ahead of the Tier-2 government climb.
//!
//! ## Why
//!
//! After `political_philosophy`, `government-ladder-3` sends every lane to the
//! cheapest six-slot government (`divine_right` / Monarchy) via `mysticism ->
//! drama_poetry -> theology -> recorded_history -> civil_service ->
//! divine_right`, bypassing `feudalism` for 25–45 turns even though
//! `games_recreation` and `defensive_tactics` are already shared prerequisites
//! of `divine_right`.
//!
//! Taking the single 300-Culture `feudalism` civic immediately after
//! `defensive_tactics` unlocks:
//! - `serfdom` (+2 Builder charges, raising every Builder from 3 to 5 charges),
//! - `feudal_contract` (+50% production toward Medieval/Renaissance melee,
//!   anti-cavalry, and ranged units),
//! - +1 Food from Farm triangles and Plantations, and
//! - immediate access to `mercenaries` (`professional_army`), `guilds`, and
//!   `medieval_faires` (required anyway for Tier-3 governments and
//!   `the_enlightenment`).
//!
//! ## Rule
//!
//! In `civic_before_the_next_government` (after `political_philosophy`,
//! tourism/window goals, and a Religious founder's `theology`), if the seat
//! owns `political_philosophy` and does not yet own `feudalism`, return
//! `Some("feudalism")`.
//!
//! Exact no-op while the opt-in gene is off.

use super::*;

impl AdvancedAi {
    /// `feudalism-before-the-second-government`: return `Some("feudalism")`
    /// once Political Philosophy is owned and Feudalism is not yet adopted.
    /// `None` while the opt-in gene is off.
    pub(super) fn feudalism_before_second_government_goal(
        &self,
        g: &Game,
        pid: usize,
    ) -> Option<&'static str> {
        if !self.feudalism_before_the_second_government {
            return None;
        }
        let player = &g.players[pid];
        if player.is_barbarian || !player.alive {
            return None;
        }
        if !player
            .civics
            .contains(&crate::name!("political_philosophy"))
            || player.civics.contains(&crate::name!("feudalism"))
        {
            return None;
        }
        g.rules
            .civics
            .contains_key("feudalism")
            .then_some("feudalism")
    }
}

#[cfg(test)]
mod tests;
