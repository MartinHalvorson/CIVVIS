//! Give a Builder the idle Colonization slot once the production plan is known.
//!
//! `colonization-earns-its-slot-2` prices the opening queues against Urban
//! Planning. The strategic deck can retain Colonization even after the
//! last Settler has left, and an empty city can start a Builder later in
//! this same free policy window. Recheck both ends of the decision.

use super::*;

#[derive(Clone)]
pub(super) struct BuilderReview {
    turn: u32,
    pid: usize,
    government: String,
    confirmed_only: Option<Vec<u32>>,
}

fn settler_queued(g: &Game, pid: usize) -> bool {
    g.player_city_ids(pid).into_iter().any(|cid| {
        g.cities[&cid]
            .queue
            .iter()
            .any(|item| matches!(item, Item::Unit { unit } if unit == "settler"))
    })
}

fn confirmed_government(g: &Game, pid: usize) -> Option<&str> {
    let player = &g.players[pid];
    if g.host_policy_change_window(pid) != Some(true)
        || player.pending_government.is_some()
        || g.in_anarchy(pid)
    {
        return None;
    }
    player.government.as_deref()
}

impl AdvancedAi {
    /// Read the authoritative queues before release_foreign_production can
    /// pause a Settler on the planning clone. Each frame replaces the last.
    pub fn observe_native_builder_queue(&mut self, g: &Game, pid: usize, frame: u32) {
        self.native_builder_review = self.host_builder_review(g, pid, frame);
    }

    fn host_builder_review(&self, g: &Game, pid: usize, frame: u32) -> Option<BuilderReview> {
        if !self.colonization_earns_its_slot_2 {
            return None;
        }
        let government = confirmed_government(g, pid)?;
        // A refused production change leaves the host's old queue running.
        if settler_queued(g, pid) {
            return None;
        }
        // On a replan an earlier production order may have been refused
        // or withheld. Only credit Builders the host has actually started.
        let confirmed_only = (frame > 0).then(|| {
            g.player_city_ids(pid)
                .into_iter()
                .filter(|cid| {
                    matches!(g.cities[cid].queue.first(), Some(Item::Unit { unit }) if unit == "builder")
                })
                .collect()
        });
        Some(BuilderReview {
            turn: g.turn,
            pid,
            government: government.to_owned(),
            confirmed_only,
        })
    }

    pub(super) fn finish_host_builder_review(
        &self,
        g: &mut Game,
        pid: usize,
        review: BuilderReview,
    ) {
        let old = crate::name!("colonization");
        let cards = &g.players[pid].policies;
        let builder_cards = [
            crate::name!("public_works"),
            crate::name!("serfdom"),
            crate::name!("ilkum"),
        ];
        if review.turn != g.turn
            || review.pid != pid
            || !self.colonization_earns_its_slot_2
            || !cards.contains(&old)
            || builder_cards.iter().any(|card| cards.contains(card))
            || confirmed_government(g, pid) != Some(review.government.as_str())
            || settler_queued(g, pid)
        {
            return;
        }
        let Some(menu) = g.host_policy_choices.get(&pid) else {
            return;
        };
        // A vacancy belongs to the ordinary deck builder. Expropriation
        // keeps its slot even without Settlers because it discounts plots.
        let slots = g.gov_slots(pid);
        if cards.len() as i64 != slots.economic + slots.diplomatic + slots.military + slots.wildcard
        {
            return;
        }
        // Public Works pays for both speed and charges. Serfdom only
        // matters at completion. Ilkum cannot shorten a one-turn build.
        let Some(card) = builder_cards.into_iter().find(|card| menu.contains(card)) else {
            return;
        };
        let Some(turns) = g.player_city_ids(pid).into_iter().find_map(|cid| {
            let item @ Item::Unit { unit } = g.cities[&cid].queue.first()? else {
                return None;
            };
            if unit != "builder"
                || review
                    .confirmed_only
                    .as_ref()
                    .is_some_and(|ids| !ids.contains(&cid))
            {
                return None;
            }
            let turns = g.host_production_turns(cid, item)?;
            (turns.is_finite()
                && turns >= 1.0
                && (card != "ilkum" || turns > 1.0)
                && (card != "serfdom" || turns <= 2.0))
                .then_some(turns)
        }) else {
            return;
        };
        let remove = Action::UnslotPolicy { policy: old };
        let slot = Action::SlotPolicy { policy: card };
        let mut trial = g.speculative_clone();
        if trial.apply(pid, &remove).is_err() || trial.apply(pid, &slot).is_err() {
            return;
        }
        if g.apply(pid, &remove).is_ok() && g.apply(pid, &slot).is_ok() {
            think!(self.journal(), Policies, Decision, "Slotting {} for Colonization", plain(&card);
                   "No Settler in either queue. The host quotes {turns:.0} turns for a Builder.");
        }
    }
}

#[cfg(test)]
mod tests;
