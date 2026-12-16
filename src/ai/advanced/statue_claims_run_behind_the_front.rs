//! `statue-claims-run-behind-the-front`: under the threatened war's claim
//! hold, the Statue of Liberty's claims still run in the cities away from
//! the front: its Harbor, and the Statue itself whatever the points in hand.
//!
//! **Why (calibrated Deity proxy, 2026-12-16).** `threatened-war-holds-the-
//! claims` (in `deploy/live-force-on.txt`) stands every idle-queue claim
//! aside while a war with a major threatens a home city, the Statue's
//! Harbor claim included (`statue_claims_run`).
//! `statue-claim-outlasts-the-army-hold` lets that claim through only the
//! outgrown-army hold, at peace. With `--rival-war-pace 100` our seat is at
//! war for much of the late game. A trace of the Diplomatic lane (60 games,
//! seeds `2026121599000..029` and `2026121598000..029`, the live genome with
//! `diplo-seat-statue-harbor-2`) read the holds every five turns from t90:
//!
//! | Seat | Turns read | Threatened war's hold | Harbor-stage turns | Held among them |
//! |---|---|---|---|---|
//! | Won (24) | 380 | 22% | 17 | 12 |
//! | Lost (36) | 614 | 24% | 85 | 45 |
//!
//! A Harbor-stage turn is one where the Statue is open, the seat reaches
//! for it, a city of ours could build a Harbor with room for the Statue
//! within 15 turns, and none holds one. The losing seats spent five times
//! as many of those turns as the winners, and the hold took more than half
//! of them. Most of it fell in a few games, for long stretches:
//!
//! | Seed | Held from | Harbor | Civil Engineering | Result |
//! |---|---|---|---|---|
//! | `…99003` (China) | t125, every read to t170 | never | t162 | lost to Science at t173, 19 points |
//! | `…99015` (China) | t115-150 | t160 | t175 | lost to Science at t184, 17 points |
//! | `…99023` (Korea) | t130, t155-180 | never | t159 | lost to Science at t184, 19 points |
//!
//! The Statue's own claim has the same hold. Under it,
//! `diplo-seat-wonder-claim` admits the Statue in a rear city only when its
//! four points finish the game (`statue-claim-counts-to-twenty`, from 16
//! points). In the same trace, with Civil Engineering and a Statue Harbor in
//! hand and the Statue not started, the hold stood on these losing seats
//! for stretches like:
//!
//! | Seed | Held | Points | Statue started | Result |
//! |---|---|---|---|---|
//! | `…99001` (India) | t155-165 | 15 | t173 | lost |
//! | `…99022` (Mongolia) | t165-175 | 12-15 | never | lost |
//! | `…99018` (Indonesia) | t130-150 | 8-10 | t154 | won |
//! | `…98021` (Mapuche) | t125-150 | 8-10 | t156 | won |
//!
//! **What it does.** With the gene on, under the threatened war's hold (not
//! the outgrown-army hold, which `statue-claim-outlasts-the-army-hold`
//! already passes):
//!
//! - the Statue's Harbor claim runs among the rear cities: not the plan's
//!   threatened city, not hit within four turns, and under no visible or
//!   remembered hostile pressure (`rear_cities_under_the_war_hold`, the set
//!   `rear-cities-grow-through-the-war-hold` opens its growth claims to).
//!   A Statue Harbor at the front does not count as one already held;
//! - `diplo-seat-wonder-claim` admits the Statue in a rear city whatever the
//!   points in hand (still the Statue only, and still only when it finishes
//!   before the turn limit).
//!
//! Each claim's own holds and the production rule are unchanged. The Harbor
//! claim runs in the claim chain and in the live production hint's chain.
//! With no rear city, with the gene off, or with no hold, nothing changes.

use super::*;

impl AdvancedAi {
    /// The rear cities the Statue's Harbor claim may use under the
    /// threatened war's hold. `None` with the gene off, without that hold
    /// (`threatened`), with Diplomatic Victory off, when the seat does not
    /// reach for the Statue or it is gone, and when every city is at the
    /// front.
    pub(super) fn statue_harbor_rear(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        threatened: bool,
    ) -> Option<BTreeSet<u32>> {
        if !self.statue_claims_run_behind_the_front
            || !threatened
            || !g.victory_conditions.diplomatic
            || !self.statue_harbor_on()
            || !self.statue_harbor_seat(g)
            || !Self::statue_still_open(g)
        {
            return None;
        }
        let rear = self.rear_cities_under_the_war_hold(g, pid, plan);
        (!rear.is_empty()).then_some(rear)
    }

    /// The Statue's Harbor claim among the rear cities under the threatened
    /// war's hold. Exact no-op with the gene off; see the module.
    pub(super) fn claim_statue_harbor_behind_the_front(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        threatened: bool,
    ) {
        let Some(rear) = self.statue_harbor_rear(g, pid, plan, threatened) else {
            return;
        };
        self.claim_statue_harbor_in(g, pid, plan, Some(&rear));
    }

    /// Whether `diplo-seat-wonder-claim` admits the Statue in a rear city
    /// under the hold whatever the points in hand. Always false with the
    /// gene off or Diplomatic Victory off.
    pub(super) fn statue_runs_behind_the_front(&self, g: &Game) -> bool {
        self.statue_claims_run_behind_the_front && g.victory_conditions.diplomatic
    }
}
