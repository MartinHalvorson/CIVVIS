//! `claims-wait-for-the-backlog-builder`: the capital's Monument claim and
//! the bound-housing Granary claim leave the worked backlog's Builder at its
//! city's head while [`AdvancedAi::backlog_builder_holds`] still holds it,
//! as `plaza-waits-for-the-backlog-builder` does for the Plaza claims.
//!
//! ## Why
//!
//! Live Immortal Norway `civvis-t12-20261212T040643Z`: no city trained a
//! Builder in 73 turns. Two were bought (t15, t44), six tile improvements in
//! fifty turns, and the capital worked 6 to 9 Production all game. Replayed
//! at t40 with the game's forced genome (`civvis_orders --mirror --resumed
//! --explain`), Nidaros's idle queue went, in one turn:
//!
//! - "Nidaros trains a Builder before the other claims |
//!   the-worked-backlog-gets-its-builder-first: 2 worked tiles unimproved
//!   against 0 charges";
//! - "Nidaros claims its Monument for the civics |
//!   capital-monument-after-the-second-city: ... ahead of builder";
//! - "Nidaros claims its Granary at its housing |
//!   granary-claims-the-bound-queue: ... ahead of monument".
//!
//! The displaced Builder stays in the queue, and its charges count as the
//! backlog's cover, so from t41 the backlog claim stood down while the
//! Monument, the Granary and a finishing Archer went ahead of it every turn.
//!
//! Across 18 live Deity event logs (2026-12-05..12), the five wins made 1, 4,
//! 5, 5 and 7 Builders by t50 (mean 4.4) and t50 Production 25-53; the
//! thirteen losses made 2 to 4 (mean 2.4) and 8-36. Weighted by Production,
//! t1-t60 spent 11% on Builders in the wins and 3% in the losses.
//!
//! ## What the gene does
//!
//! Before either claim takes a head, a head that is the backlog's Builder
//! (`backlog_builder_holds`: the worked backlog still runs ahead of the
//! charges without this city's own Builder) keeps the queue, and the journal
//! says so. The claim comes back when the Builder is out. Off, nothing reads
//! it.

use super::*;

impl AdvancedAi {
    /// Whether `cid`'s head is the worked backlog's Builder, still held by
    /// [`Self::backlog_builder_holds`], so the claim `what` waits for it.
    /// Journals the wait. Always false with the gene off.
    pub(super) fn claim_waits_for_the_backlog_builder(
        &self,
        g: &Game,
        cid: u32,
        plan: &StrategicPlan,
        what: &str,
    ) -> bool {
        if !self.claims_wait_for_the_backlog_builder {
            return false;
        }
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        let Some(head) = city.queue.first() else {
            return false;
        };
        if !self.backlog_builder_holds(g, city.owner, cid, plan, head) {
            return false;
        }
        // The cover as the hold reads it: without this city's own Builder.
        let backlog = BasicAi::unimproved_worked_tiles(g, city.owner);
        let cover =
            BasicAi::builder_charge_cover(g, city.owner) - g.builder_charges(city.owner).max(1);
        think!(self.journal(), Economy, Decision,
               "{} trains its Builder before the {what}", city.name;
               "claims-wait-for-the-backlog-builder: {backlog} worked tiles unimproved \
                against {cover} charges without it; the claim takes the queue once the \
                Builder is out");
        true
    }
}

#[cfg(test)]
mod tests;
