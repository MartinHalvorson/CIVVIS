//! `war-hold-keeps-the-front-queues`: under `threatened-war-holds-the-claims`'
//! hold, the culture seat's district-slot claim
//! (`culture-seat-fills-its-district-slots`) and the denial Spy claim
//! (`science-denial-trains-spies`) take only cities away from the front, the
//! same rear test `rear-cities-grow-through-the-war-hold` reads.
//!
//! ## Why
//!
//! The hold stops the economy's idle-queue claims while a war with a major
//! threatens a home city, so those queues reach the war target, and
//! `rear-cities-grow-through-the-war-hold` reopens the growth claims in the
//! rear cities only; its module says the culture claims "stay held
//! everywhere". Two claims never read either. The slot claim runs whenever
//! the growth claims are open and skips only the plan's one threatened city
//! and cities hit within four turns; the Spy claim runs after the pass and
//! skips the same two.
//!
//! - T11 civvis-t11-20261205T013159Z (Lv 8 Deity, 6P, Diplomatic and
//!   Religious off, France on the Culture lane): Zulu declared at t66 at 2.5x
//!   our army; the plan read Recovery and the hold logged every turn to t91.
//!   At t85, Defend Paris short 250 power, Paris filled its free slot with a
//!   Commercial Hub ("culture-seat-fills-its-district-slots") and trained a
//!   Spy "against Zulu's space race" (`denial-spies-fill-every-slot`'s
//!   stand-in racer, 0 space projects); Toulouse, Lyon and La Rochelle
//!   trained three more Spies t89-t91. Zulu stormed Paris at t91 and the
//!   empire was eliminated at t121.
//! - Over 53 live Deity games (T7 12-02..05 and T11), 17 took a slot or Spy
//!   claim on a turn the hold was logged (14 slot, 46 Spy decisions in
//!   three-turn buckets); in 4 the claiming city fell within 15 turns
//!   (Paris t91, Khmer's three cities t97-t106, two late Korean cities).
//!
//! ## What the gene does
//!
//! While the hold reads (`threatened-war-holds-the-claims` on, a living major
//! at war with us, and `home_city_threatened`), a city that is not rear
//! (`rear_cities_under_the_war_hold`: the plan's threatened city, a city hit
//! within four turns, or one under visible or remembered hostile pressure)
//! takes neither claim. Rear cities still fill their slots and train the
//! Spies, so a real space race is still answered from behind the front.
//! With no hold, or the gene off, nothing changes. Journal:
//! "war-hold-keeps-the-front-queues:".

use super::*;

impl AdvancedAi {
    /// `war-hold-keeps-the-front-queues`: the cities of `pid` the gated claims
    /// may not take this turn: every city outside
    /// [`Self::rear_cities_under_the_war_hold`] while
    /// `threatened-war-holds-the-claims`' hold reads. `None` with this gene or
    /// that one off, at peace with every major, or with no home city
    /// threatened.
    pub(super) fn war_hold_front_cities(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> Option<BTreeSet<u32>> {
        if !self.war_hold_keeps_the_front_queues || !self.threatened_war_holds_the_claims {
            return None;
        }
        let at_war = g.players.iter().any(|other| {
            other.id != pid
                && other.alive
                && !other.is_minor
                && !other.is_barbarian
                && g.is_at_war(pid, other.id)
        });
        if !at_war || !Self::home_city_threatened(g, pid, plan) {
            return None;
        }
        let rear = self.rear_cities_under_the_war_hold(g, pid, plan);
        Some(
            g.player_city_ids(pid)
                .into_iter()
                .filter(|cid| !rear.contains(cid))
                .collect(),
        )
    }

    /// The journal line for a front city a gated claim passed over.
    pub(super) fn journal_war_hold_front_city(&self, g: &Game, cid: u32, claim: &str) {
        if let Some(city) = g.cities.get(&cid) {
            think!(self.journal(), Cities, Detail,
                   "{} keeps its queue for the war", city.name;
                   "war-hold-keeps-the-front-queues: the war holds the claims and the city is \
                    at the front, so it takes no {claim}");
        }
    }
}

#[cfg(test)]
mod tests;
