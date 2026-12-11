//! `byzantium-plays-its-lane`: Byzantium takes its lane like any other civ.
//! Its Taxis kit no longer overrides the plan.
//!
//! **Why (the self-play screen, 2026-12-08 to 12-11).** Byzantium is the
//! weakest civilization of the fifty by half: 5.6% ± 0.6 of 1,453 seats won,
//! against 10.6% for the next (Babylon) and 16.7% by symmetry. It loses on
//! every lane: Science 4.6% against 19.5% for every civ, Diplomatic 7.1%
//! against 33.4%, Culture 7.1% against 14.3%, and even Domination 4.7%
//! against 10.9%.
//!
//! Against everyone else (batches 2658 and 3fab), its empire reads:
//! - Science: 9.3 at t50 and 40 at t100, against 13.1 and 65.5.
//! - Cities: the third founded at a median t42, against t31; 2.5 cities at
//!   t60, against 3.3.
//! - Army: 599 at t100, against 377.
//! - Religion: founded at 99% of seats, against 65%.
//!
//! The one gene that softens any of this, `tagma-timing-needs-the-edge`,
//! nearly doubles it on those seats: 8.9% of 654 against 4.5% of 1,940,
//! z ≈ 3.6. Byzantium is one seat in fifty, so pooled over the pool the
//! effect is about 0.1 pp, and the screen's publication bar never sees it.
//!
//! **Its kit, shipped.** Ten branches read Taxis, or Basil's kit, ahead of
//! the lane:
//! - `pursue_religion` is forced on, and the Prophet race can never be
//!   skipped.
//! - Astrology is researched first while no religion stands, and the
//!   religion-race-closed and skip-the-race gates exempt it.
//! - `byzantium_tagma_production` queues religious production until a
//!   religion stands, then a Hippodrome in every city and two Tagmata per
//!   city plus two, whatever the plan.
//! - Divine Right is forced as the civic goal.
//! - The Tagma timing takes the plan to Conquest.
//! - It is a `military_civ`: Conquest from t35 at 1.1 times the strongest
//!   rival.
//! - The timed war is withheld while the kit is live.
//! - Apostles evangelize Conquest beliefs.
//! - Conquest prepends the Chivalry civics to the policy road.
//!
//! **With the gene on**, every one of those reads is false for this seat.
//! Byzantium then plays its lane through the same gates as any civ. Its
//! engine rules (Taxis's combat and religious strength, the kill pressure,
//! the Tagma and the Hippodrome) are unchanged: the gene moves decisions,
//! not rules. With the gene off, nothing moves.
//!
//! Grep the journal for `byzantium-plays-its-lane:`.

use super::AdvancedAi;
use crate::game::Game;

impl AdvancedAi {
    /// Whether this seat plays Byzantium's Taxis kit: it holds Taxis and the
    /// gene is off. Every AI read of `has_ability(pid, "taxis")` goes through
    /// here; the engine's own reads do not.
    pub(super) fn taxis_kit(&self, g: &Game, pid: usize) -> bool {
        !self.byzantium_plays_its_lane && g.has_ability(pid, "taxis")
    }

    /// [`Game::byzantium_uses_basil_kit`] for the AI's decisions: false with
    /// the gene on.
    pub(super) fn basil_kit(&self, g: &Game, pid: usize) -> bool {
        !self.byzantium_plays_its_lane && g.byzantium_uses_basil_kit(pid)
    }
}

#[cfg(test)]
mod tests;
