//! `claimed-granary-keeps-the-queue`: the Granary `granary-claims-the-bound-queue`
//! puts at the head of a housing-bound city keeps the queue against the
//! science and culture claims that pass it today.
//!
//! **Why (live T11/T12 Lv 8, 61 games of 2026-12-05/06).** From t40 to t100,
//! 52 to 58% of our city-turns grew under the host's housing cut (growth
//! halved one under the cap, quartered at or over it), and our cities held 4.1
//! citizens at t60 against the rivals' 6.2. The Granary claim fired 1,047
//! times. On 527 of them a later claim took the head back on the same turn:
//! - `campus-and-library-before-the-claims` (254) and
//!   `campus-claims-the-free-slot` (134), both through
//!   [`AdvancedAi::campus_and_library_passes`]: a first Campus, a Library or a
//!   University goes ahead of the Granary;
//! - `domination-seat-raises-its-culture` (194), through
//!   [`AdvancedAi::domination_monument_passes`]: a Monument;
//! - the Science Plaza's tier building and district
//!   (`plaza-serves-the-scientist-2` and `-3`, 47).
//!
//! From its first claim a city took a median 9 turns (p75 24, p90 39) to
//! finish a Granary the claim quoted at 3 to 6, under the housing cut on a
//! median 9 of those turns: 4,093 city-turns in 41 Deity games. In
//! `civvis-t11-20261206T123110Z` Frankfurt (population 3, housing 3, growth a
//! quarter) claimed its Granary at t52; the Library took the head the same
//! turn, then a Man-at-Arms, a Hansa, a Builder and a Trader. The Granary
//! genes rank well (`housing-bound-city-builds-its-granary` +0.89 pp,
//! `granary-claims-the-bound-queue` +0.34 pp); the three claims that pass it
//! rank +0.04, -0.08 and -0.12/-0.22 pp.
//!
//! **What the gene does.** While the head of a city is the Granary the bound
//! claim wants ([`AdvancedAi::bound_granary_holds`]: within one of its
//! housing, the Granary within `BOUND_GRANARY_MAX_STANDARD` standard turns,
//! not the threatened city, not attacked within four turns), those writers
//! leave it alone:
//! 1. `campus_and_library_passes` no longer names the Granary, so the first
//!    Campus (also through `campus-claims-the-free-slot`), the Library and
//!    the University wait for it.
//! 2. `domination_monument_passes` no longer names it.
//! 3. The Plaza's tier building and district skip the city.
//!
//! Everything else is unchanged: the Settler, Walls, the faith defence and
//! the other heads the bound claim already yields to keep their order, and a
//! city that is not housing-bound, or whose Granary is slower, passes as
//! before. The science item claims again once the Granary is done. Off,
//! nothing changes.
//!
//! Grep the journal for "goes ahead of the Granary" / "ahead of granary": with
//! the gene on, those lines no longer follow a "claims its Granary at its
//! housing" line for the same city and turn.

use super::*;

impl AdvancedAi {
    /// Whether `item` at the head of `cid` is the Granary the bound claim
    /// wants there and this gene keeps it against the science and culture
    /// claims. Always false with the gene off.
    pub(super) fn claimed_granary_holds(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        item: &Item,
    ) -> bool {
        self.claimed_granary_keeps_the_queue && self.bound_granary_holds(g, pid, cid, plan, item)
    }

    /// Whether the head of `cid`'s queue is a Granary this gene keeps.
    pub(super) fn claimed_granary_heads(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
    ) -> bool {
        self.claimed_granary_keeps_the_queue
            && g.cities.get(&cid).is_some_and(|city| {
                city.queue
                    .first()
                    .is_some_and(|head| self.bound_granary_holds(g, pid, cid, plan, head))
            })
    }
}
