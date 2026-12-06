//! `statue-claim-outlasts-the-army-hold`: under the outgrown-army hold, the
//! Statue of Liberty's Harbor claim and the Diplomatic-point wonder claim
//! still run.
//!
//! **Why (live T11/T12 Deity, Online, Diplomatic victory on, 2026-12-06).**
//! `outgrown-army-holds-the-claims` (2026-12-05) folds into the claims'
//! `war_holds` in [`AdvancedAi::run_idle_queue_claims`], and both Statue
//! claims sit behind `!war_holds`. So while a neighbour at peace is read
//! outgrowing our army, no city of ours claims the Statue or its Harbor, even
//! though the wonder claim already skips a threatened or recently struck city
//! on its own, and the deterrent already spares a city building a wonder.
//! Before the hold shipped, the Diplomatic-on Deity wins of 2026-12-05/06
//! claimed the Statue the turn it was offered (101801Z, 135816Z, 151133Z,
//! 185601Z, 224849Z, 002753Z, 035623Z).
//! - civvis-t12-20261206T080428Z (Science seat, Real Strategy rivals): the
//!   Statue was offered in Ulm from t135 (47 turns). The hold read Mali at
//!   about 800 power against 3,400-4,000 and journalled every turn from t130
//!   to t149, while Ulm built four Builders. The claim came at t150, the first
//!   turn without the hold, at 42 turns. The seat lost at t170 on 18 points.
//! - civvis-t12-20261206T085240Z: held 11 turns of the Statue's window,
//!   claimed at t147, landed t180, won at t181.
//! - civvis-t11-20261206T070053Z: held t128-136 as Civil Engineering came.
//!   A one-shot replay of 080428Z at t136, t137 and t141 claims the Statue
//!   (its mirror carries no buildup latch, so no hold).
//!
//! **What the gene does.** While the outgrown-army hold holds (a met major at
//! peace outgrowing our army: `outgrown-army-holds-the-claims`), and only
//! then, the two Statue claims run as if the hold were off: the Harbor the
//! Statue needs (`diplo-seat-statue-harbor`) and the Diplomatic-point wonder
//! (`diplo-seat-wonder-claim`, with its own threatened-city and
//! recently-struck skips). Every other claim the hold stands aside stays held,
//! and the deterrent still trains in the other cities. A war that threatens a
//! home city (`threatened-war-holds-the-claims`) holds them as before. Off,
//! nothing changes.
//!
//! It acts (and journals) only in a game with the Diplomatic victory on, for a
//! seat one of the two claims serves (`diplo-seat-statue-harbor`'s seat or
//! `diplo-seat-wonder-claim`'s). Elsewhere both claims are no-ops anyway; the
//! first live carrier, civvis-t12-20261206T111016Z (a conquest-and-score
//! duel), journalled the line on every held pass from t64.

use super::*;

impl AdvancedAi {
    /// Whether the Statue's claims run this pass: always without a hold; under
    /// the claims' hold only when the gene is on, that hold is the
    /// outgrown-army one (`outgrown`), the Diplomatic victory is on and one of
    /// the two claims serves this seat. See the module.
    pub(super) fn statue_claims_run(&self, g: &Game, war_holds: bool, outgrown: bool) -> bool {
        if !war_holds {
            return true;
        }
        if !(self.statue_claim_outlasts_the_army_hold
            && outgrown
            && g.victory_conditions.diplomatic
            && (self.statue_harbor_seat(g) || self.diplo_wonder_claim_on(g)))
        {
            return false;
        }
        think!(self.journal(), Cities, Detail,
               "The Statue's claims run through the army hold";
               "statue-claim-outlasts-the-army-hold: the hold is the outgrown-army one, at \
                peace; the Statue's Harbor and wonder claims skip a threatened city on their own, \
                and the other claims stay held");
        true
    }
}

#[cfg(test)]
mod tests;
