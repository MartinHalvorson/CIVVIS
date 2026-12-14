//! `banked-settler-resumes`: a city whose queue falls idle with Settler
//! production already banked takes the Settler back before any other
//! idle-queue claim.
//!
//! Live Deity, ten games of 2026-12-05 to 12-11 traced through
//! `events.jsonl`, turns 1 to 110. Twenty-two Settler builds were displaced
//! after they had started (the city's build menu kept the paused work in
//! `buildable[].pr`, 6 to 84 production), and six of them were never ordered
//! again: the banked production was simply abandoned. The strategic hint kept
//! asking for the Settler; the main path's idle-queue claims answered first.
//!
//! `civvis-t11-20261211T232732Z` (Rome, on the build that already carries
//! #6963) is the shape of it. Rome ordered a Settler at t31 and banked 10.
//! Walls replaced it at t32, at peace (the first invasion came at t170). When
//! the Walls finished, the hint said Settler at t37, t41 and t44, and the main
//! path ordered a Builder at t38, a Granary at t42 and the Settler only at
//! t45. The third city came fourteen turns late, at t56, and Rome ended with
//! five cities and a third of its rival's science at t100.
//!
//! The claim, opt-in: a city whose queue is empty, that has Settler work
//! banked (`City::production_progress` or, live, `Game::host_saved_work`),
//! that is not the plan's threatened city and that can produce the Settler,
//! puts the Settler back when the empire still wants one by the strategic
//! scorer's own gates: under the settlement target, inside the Settler
//! pipeline's width, the city at the host's Settler population and inside the
//! expansion window, with a practical site somewhere. It never displaces a
//! build in progress, and it runs only where the claim chain's growth claims
//! run (not under the war holds). Exact no-op with the gene off.
use super::*;

/// The progress key a Settler's banked work is kept under, in
/// `City::production_progress` and in `Game::host_saved_work`.
const SETTLER_PROGRESS_KEY: &str = "unit:settler";

impl AdvancedAi {
    /// Settler production banked in `cid`: the larger of the simulator's own
    /// progress and the host's saved work for the paused unit.
    pub(super) fn banked_settler_work(g: &Game, cid: u32) -> f64 {
        let own = g
            .cities
            .get(&cid)
            .and_then(|city| city.production_progress.get(SETTLER_PROGRESS_KEY))
            .copied()
            .unwrap_or(0.0);
        let host = g
            .host_saved_work
            .get(&cid)
            .and_then(|saved| saved.get(SETTLER_PROGRESS_KEY))
            .copied()
            .unwrap_or(0.0);
        own.max(host)
    }

    /// The claim. Puts a banked Settler back at the head of each idle queue
    /// that qualifies; see the module documentation.
    pub(super) fn claim_banked_settler(&mut self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        if !self.banked_settler_resumes {
            return;
        }
        let item = Self::early_settler_item();
        let settlement_target = self.settlement_target(plan);
        let mut cities = g.player_city_ids(pid);
        cities.sort_unstable();
        for cid in cities {
            let Some(city) = g.cities.get(&cid) else {
                continue;
            };
            let banked = Self::banked_settler_work(g, cid);
            if !city.queue.is_empty()
                || banked <= 0.0
                || plan.threatened_city == Some(cid)
                || (city.pop as f64) < crate::ai::HOST_SETTLER_MIN_POP
                || !g.can_produce(pid, cid, &item)
            {
                continue;
            }
            // The strategic scorer's Settler gates, asked again for every
            // city because each claim changes the count.
            let counts = self.counts(g, pid);
            let city_count = g.player_city_ids(pid).len();
            let in_flight_allowed =
                self.settler_pipeline_width(g, pid, settlement_target, city_count, counts.settlers);
            if city_count + counts.settlers >= settlement_target
                || counts.settlers >= in_flight_allowed
                || !self.settler_expansion_window_open(g, pid, cid)
                || !self.base.has_practical_settle_site(g, pid)
                // `settler-claims-ask-the-site-gate`: a free seat in this
                // city's reach, as the production arm asks. False with the
                // gene off.
                || self.settler_claim_gate_holds(g, pid, cid, counts.settlers, "banked")
            {
                continue;
            }
            let name = city.name.clone();
            if g.apply(
                pid,
                &Action::Produce {
                    city: cid,
                    item: item.clone(),
                },
            )
            .is_ok()
            {
                think!(self.journal(), Expansion, Decision,
                       "{name} takes its banked Settler back";
                       "{banked:.0} production is already in it and the empire is still \
                        {} short of its {settlement_target} cities",
                       settlement_target.saturating_sub(city_count + counts.settlers));
            }
        }
    }
}

#[cfg(test)]
mod tests;
