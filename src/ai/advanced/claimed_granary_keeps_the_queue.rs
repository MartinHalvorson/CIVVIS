//! `claimed-granary-keeps-the-queue`: the Granary `granary-claims-the-bound-queue`
//! puts at the head of a housing-bound city keeps the queue against the
//! science and culture claims that pass it today.
//!
//! **Why (live T11/T12 Lv 8: 91 Deity games launched 2026-12-05 00:00Z to
//! 2026-12-06 12:00Z).** From t40 to t100, half our city-turns (50-55%) grew
//! under the host's housing cut (growth halved one under the cap, quartered
//! at or over it; mean multiplier 0.69-0.71), and our cities held 4.1
//! citizens at t60 against the rivals' 6.6. The bound Granary claim fired
//! 1,663 times. On 790 of them a later writer took the head back on the same
//! turn, 739 of them a writer this gene covers:
//! - `domination-seat-raises-its-culture` (355), through
//!   [`AdvancedAi::domination_monument_passes`]: a Monument;
//! - `campus-and-library-before-the-claims` (326) and
//!   `campus-claims-the-free-slot` (166), both through
//!   [`AdvancedAi::campus_and_library_passes`]: a first Campus, a Library or
//!   a University goes ahead of the Granary;
//! - the Science Plaza's tier building and district
//!   (`plaza-serves-the-scientist-2` and `-3`, 61).
//!
//! From its first claim a city took a median 8 turns (p75 17, p90 34) to
//! finish a Granary the claim quoted at a median 5, and grew under the
//! housing cut on 8,254 of those city-turns. In
//! `civvis-t11-20261206T123110Z` Frankfurt (population 3, housing 3, growth a
//! quarter) claimed its Granary at t52; the Library took the head the same
//! turn, then a Man-at-Arms, a Hansa, a Builder and a Trader. The Granary
//! genes rank well (`housing-bound-city-builds-its-granary` +0.89 pp,
//! `granary-claims-the-bound-queue` +0.34 pp); the writers that pass it rank
//! +0.04 (`campus-and-library-before-the-claims`), -0.08
//! (`domination-seat-raises-its-culture`) and -0.22 pp
//! (`plaza-serves-the-scientist-3`).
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
