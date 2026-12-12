//! `plaza-waits-for-the-backlog-builder`: the Science Plaza's claims leave a
//! city's queue to the worked backlog's Builder until it is trained.
//!
//! **Why (live T11/T12, 2026-12-05/06).** The worked backlog's Builder claim
//! (`backlog-builder-takes-the-queue`, `the-worked-backlog-gets-its-builder-first`)
//! puts a Builder at the head of the city that trains it soonest, usually
//! the capital. The Science seat's Plaza claims (`plaza-serves-the-scientist-2`
//! and `-3`) run later in the same frame. Their displacement rule
//! (`spies-steal-the-lead`'s) reads a Builder as routine work, so they put
//! the Intelligence Agency, the Ancestral Hall or the Plaza itself back over
//! it. Next frame the Builder claim asks again and loses again, and the
//! claim keeps choosing the same city, so the backlog waits for the whole
//! tier building.
//! - 42 of the T11/T12 games of 2026-12-05/06 show it, once each: the city
//!   lost its Builder on a median 5.5 turns (up to 19) while a median 12 of
//!   our worked tiles stood unimproved. The claim was the Ancestral Hall,
//!   then the Intelligence Agency (the Science tier list's first two).
//! - `civvis-t12-20261206T050254Z` t90-91: Buda, 12-13 worked tiles
//!   unimproved against 10-11 charges, a Builder 2.8 turns away, started
//!   the Intelligence Agency over it every frame.
//! - `civvis-t11-20261206T051152Z` t83-t142: Walata, up to 29 worked tiles
//!   unimproved, lost the Builder on 19 turns.
//!
//! A Builder is about three turns of the capital's queue; each of its
//! charges is a Farm, a Mine or a Lumber Mill on a tile already worked, for
//! the rest of the game.
//!
//! **What the gene does.** With a Builder at the head of a city's queue that
//! the backlog gene still holds ([`AdvancedAi::backlog_builder_holds`], the
//! test the governor's rescoring already honours), neither Plaza claim takes
//! that city's head: once a claim has chosen its city, it waits a turn
//! rather than move to another city. It journals the wait. Once the Builder
//! is trained, or the backlog no longer wants it, the claims run as before.
//! A city whose head is not that Builder is unaffected, and the gene never
//! queues a Builder itself.
//!
//! Under `near-done-work-finishes` an Ancestral Hall within two turns
//! finishes before a fresh Builder. In `civvis-t11-20261209T002910Z` t74
//! Sinope had paid 73 of 75. A prior writer had already changed its head,
//! so the city's saved work is what identifies the nearly complete Hall.
//! Its free Builder for every new city starts with the next founding.
//! Use the quick Builder's time limit for a paid Hall with a Settler
//! already out, too. Ulm in `civvis-t11-20261207T134427Z` t54 could finish
//! the Hall in five turns. Training a three-turn Builder first would take
//! it past the next founding on t61 at those rates.

use super::*;

impl AdvancedAi {
    /// Whether `cid`'s head is the worked backlog's Builder, still held by
    /// [`Self::backlog_builder_holds`], so the Plaza claim `what` waits for
    /// it. Journals the wait. Always false with the gene off.
    pub(super) fn plaza_waits_for_the_backlog_builder(
        &self,
        g: &Game,
        cid: u32,
        plan: &StrategicPlan,
        item: &Item,
    ) -> bool {
        if !self.plaza_waits_for_the_backlog_builder {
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
        if matches!(item, Item::Building { building } if *building == "ancestral_hall")
            && g.item_invested_production(cid, head) <= 0.0
            && g.item_invested_production(cid, item) > 0.0
        {
            let hall = self.production_build_turns(g, city.owner, cid, item);
            let near_done = self.near_done_work_finishes
                && hall <= super::near_done_work_finishes::NEAR_DONE_MAX_TURNS;
            // Do not let a Library passing on the Builder postpone a free
            // Builder. Compare both on the city's own production quotes.
            let quick_hall = self.science_campus_and_library_pass_the_claims
                && hall <= g.standard_duration(BasicAi::WORKED_BACKLOG_BUILDER_MAX_TURNS) as f64
                && (hall <= self.production_build_turns(g, city.owner, cid, head)
                    || g.player_unit_ids(city.owner)
                        .into_iter()
                        .any(|u| g.units[&u].kind == "settler"));
            if near_done || quick_hall {
                think!(self.journal(), Economy, Decision,
                       "{} finishes its Ancestral Hall before a fresh Builder", city.name;
                       "plaza-waits-for-the-backlog-builder: {hall:.1} turns of work left to unlock a free Builder in each new city");
                return false;
            }
        }
        let what = Self::plain_item(item);
        // The cover as the hold reads it: without this city's own Builder.
        let backlog = BasicAi::unimproved_worked_tiles(g, city.owner);
        let cover =
            BasicAi::builder_charge_cover(g, city.owner) - g.builder_charges(city.owner).max(1);
        think!(self.journal(), Economy, Decision,
               "{} trains its Builder before the {what}", city.name;
               "plaza-waits-for-the-backlog-builder: {backlog} worked tiles unimproved \
                against {cover} charges without it; the Plaza claim takes the queue \
                once the Builder is out");
        true
    }
}

#[cfg(test)]
mod tests;
