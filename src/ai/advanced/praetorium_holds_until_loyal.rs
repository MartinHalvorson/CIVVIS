//! `praetorium-holds-until-loyal`: once Praetorium sits in the deck, it stays
//! there until every city of ours with an established Governor is Loyal again
//! (above [`PRAETORIUM_HOLD_LOYALTY`]).
//!
//! **Why (live T11/T12 Lv 8, 2026-12-05/06).** The deck puts Praetorium (+2
//! Loyalty a turn in each governed city) ahead of the portfolio while
//! [`AdvancedAi::loyalty_policy_needed`] reads a governed city within
//! `LOYALTY_POLICY_TRIGGER_TURNS` turns of revolt at its measured rate. That
//! rate already includes the card. Once the card's own +2 turns the rate
//! positive, or stretches the runway past twenty turns, the next policy
//! window reads "not needed" and hands the slot back to the portfolio, and
//! the city resumes bleeding.
//! - Across 132 T11/T12 runs the card left the deck 30 times while a city
//!   held an established Governor. In 21 of those, a governed city stood at
//!   or below 75 Loyalty, and in 9 of the 21 the city flipped within twenty
//!   turns. In 4 of the 9 the card left the turn the city flipped; the other
//!   5 flipped 4 to 19 turns after the drop.
//! - `civvis-t11-20261205T085649Z` t113: Antioch, at 41.6 Loyalty with Magnus
//!   seated, read +1.7 a turn with the card; Merchant Confederation took the
//!   slot back, the rate fell to -0.3 and then -1.5, the card returned at
//!   t123 and Antioch flipped at t131.
//! - `civvis-t11-20261206T035623Z` t134: Ratumacos, at 21.5 with Victor,
//!   read +4.9; the card left in that window, the rate fell to -6.5 and the
//!   city flipped at t138.
//! - `civvis-t11-20261205T184514Z` t127-t132: Heidelberg (49-61 Loyalty)
//!   swapped the card in and out every turn as its runway crossed twenty.
//!
//! A card can change only in a policy window (a civic, a new government), so
//! a card dropped too early waits for the next window to come back.
//!
//! **What the gene does.** With Praetorium in the deck and a city of ours
//! that has an established Governor at or below [`PRAETORIUM_HOLD_LOYALTY`]
//! (Wavering or worse, `Game::loyalty_state`), the deck pass reads the card
//! as needed, so it keeps its seat. It journals the city that holds it. "In
//! the deck" counts the deck the turn began with
//! (`AdvancedAi::turn_start_policies`): the base governor's deck pass runs
//! first and unslots Praetorium, and the advanced pass puts a needed card
//! back. The gene never brings in a card the turn did not begin with; the
//! existing trigger still does that.
//! Once every governed city is Loyal again, the ordinary portfolio decides.
//!
//! Off, nothing changes.

use super::*;
#[allow(unused_imports)]
use crate::chipcheck::{ChipCmp as _, PlatMath as _};

/// The Loyalty at or below which a governed city keeps Praetorium in the
/// deck: the engine's Loyal band starts above 75 (`Game::loyalty_state`), and
/// below it the city also loses a share of its yields.
pub(crate) const PRAETORIUM_HOLD_LOYALTY: f64 = 75.0;

impl AdvancedAi {
    /// The city that keeps Praetorium in the deck: with the gene on and the
    /// card slotted (now, or when this turn began), the city of ours with an established Governor and the
    /// lowest Loyalty at or below [`PRAETORIUM_HOLD_LOYALTY`]. `None`
    /// otherwise.
    pub(super) fn praetorium_hold_city(&self, g: &Game, pid: usize) -> Option<u32> {
        // The base governor's deck pass runs first in the turn and unslots a
        // card it does not price, Praetorium among them; the deck this turn
        // began with is the one the host holds.
        let card = crate::name!("praetorium");
        if !self.praetorium_holds_until_loyal
            || !(g.players[pid].policies.contains(&card)
                || self.turn_start_policies.contains(&card))
        {
            return None;
        }
        g.player_city_ids(pid)
            .into_iter()
            .filter(|city| g.governor_effect(pid, *city, "loyalty") > 0.0)
            .filter(|city| {
                let loyalty = g.cities[city].loyalty;
                loyalty.is_finite() && loyalty <= PRAETORIUM_HOLD_LOYALTY
            })
            .min_by(|left, right| {
                g.cities[left]
                    .loyalty
                    .chip_cmp(&g.cities[right].loyalty)
                    .then(left.cmp(right))
            })
    }

    /// Whether the held Praetorium stays in the deck for
    /// [`Self::praetorium_hold_city`]; journals the city when it does. The
    /// deck pass asks only when [`Self::loyalty_policy_needed`] reads no
    /// need.
    pub(super) fn praetorium_keeps_its_seat(&self, g: &Game, pid: usize) -> bool {
        let Some(cid) = self.praetorium_hold_city(g, pid) else {
            return false;
        };
        let city = &g.cities[&cid];
        think!(self.journal(), Policies, Decision,
               "Praetorium stays for {}", city.name;
               "praetorium-holds-until-loyal: {:.1} Loyalty under an established Governor, \
                {:+.1} a turn with the card; it keeps its seat until the city is Loyal \
                (above {PRAETORIUM_HOLD_LOYALTY:.0})",
               city.loyalty, g.city_loyalty_per_turn(city));
        true
    }
}
