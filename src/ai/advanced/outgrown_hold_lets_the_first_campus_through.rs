//! `outgrown-hold-lets-the-first-campus-through`: while
//! `outgrown-army-holds-the-claims` stands the economy's claims aside, the
//! empire's first Campus is still claimed, on a board of three or more living
//! majors at peace with every one of them.
//!
//! **Why (live Small, Emperor to Deity, 2026-12-10..13).** The outgrown-army
//! hold was written from Deity duels on Domination seats, where the
//! outgrowing neighbour declared in seven of eight games. On the six-major
//! Small boards the live seat plays, a Deity or Immortal neighbour outgrows
//! our army almost every game, and of about 45 neighbours whose buildup
//! raised the hold, about 8 declared within thirty turns. While it stands, the
//! free-slot Campus claim does not run, so the first Campus waits for an
//! idle queue the routine scorer happens to give it. Across the 22 Science
//! games at Emperor and above, the hold stood a mean 8.7 turns before the
//! empire's first Campus was placed in the 10 losses and 1.2 turns in the 12
//! wins. Over all 33 Small games at those levels the first Campus stood at a
//! median turn 56 in the 19 losses and turn 36 in the 14 wins. Deity civvis-20261213T162503Z (China, Science,
//! lost to a Technology victory at turn 179) read Portugal outgrowing it from
//! turn 26 to 109 and placed its first Campus at turn 77; Portugal never
//! declared. Our Science was a quarter of the best rival's at turn 60 in the
//! losses with the Diplomatic victory off.
//!
//! **The gene.** When the hold stands and no Campus of ours stands, is
//! placed or is queued, at peace with every major, with no city under threat,
//! on a board of [`FIRST_CAMPUS_THROUGH_MIN_MAJORS`] or more living majors,
//! the free-slot claim runs once: the city that finishes its first Campus
//! soonest takes it, over an idle queue or a head that claim may defer, with
//! every hold and gate of `campus-claims-the-free-slot` (or `-2`) as before.
//! The deterrent, which runs first, keeps the queues it took, and every other
//! claim the hold stands aside stays aside. The empire's later Campuses wait
//! for the hold as before.
//!
//! Off, nothing changes. Grep the journal for
//! `outgrown-hold-lets-the-first-campus-through:`.

use super::*;

/// The fewest living majors, our seat included, on whose board the gene lets
/// the first Campus through: the hold's evidence came from duels.
pub(crate) const FIRST_CAMPUS_THROUGH_MIN_MAJORS: usize = 3;

impl AdvancedAi {
    /// Shared board gate for `outgrown-hold-lets-the-first-campus-through`:
    /// gene on, major seat, no threatened city, three or more living majors,
    /// and at peace with every major.
    fn outgrown_hold_first_campus_board_open(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        if !self.outgrown_hold_lets_the_first_campus_through
            || self.base.minor
            || self.base.barb
            || plan.threatened_city.is_some()
        {
            return false;
        }
        let majors: Vec<usize> = g
            .players
            .iter()
            .filter(|player| {
                player.alive && !player.is_minor && !player.is_barbarian && !player.is_free_city
            })
            .map(|player| player.id)
            .collect();
        majors.len() >= FIRST_CAMPUS_THROUGH_MIN_MAJORS
            && !majors
                .iter()
                .any(|other| *other != pid && g.is_at_war(pid, *other))
    }

    /// Whether the empire's first Campus may be claimed through the
    /// outgrown-army hold this pass. The caller has already read the hold.
    /// False with the gene off.
    pub(super) fn outgrown_hold_lets_the_first_campus_through_open(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        if !self.outgrown_hold_first_campus_board_open(g, pid, plan) {
            return false;
        }
        !g.player_city_ids(pid).into_iter().any(|cid| {
            let city = &g.cities[&cid];
            g.city_has_district_family(city, crate::name!("campus"))
                || city.queue.iter().any(|item| {
                    matches!(item, Item::District { district, .. }
                        if g.district_family(*district) == "campus")
                })
        })
    }

    /// Whether `outgrown-hold-lets-the-first-campus-through` protects a
    /// queued first Campus in `cid` from governor rescoring while no Campus
    /// stands yet anywhere in the empire. False with the gene off.
    pub(super) fn outgrown_hold_holds_first_campus(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
    ) -> bool {
        self.outgrown_hold_first_campus_board_open(g, pid, plan)
            && !g.player_city_ids(pid).into_iter().any(|other| {
                other != cid
                    && g.city_has_district_family(&g.cities[&other], crate::name!("campus"))
            })
    }

    /// See the module: one free-slot Campus claim through the hold. Exact
    /// no-op with the gene off.
    pub(super) fn claim_first_campus_through_the_hold(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !self.outgrown_hold_lets_the_first_campus_through_open(g, pid, plan) {
            return;
        }
        if self.claim_one_free_slot_campus_through_hold(g, pid, plan) {
            think!(self.journal(), Cities, Decision,
                   "The empire's first Campus passes the outgrown-army hold";
                   "outgrown-hold-lets-the-first-campus-through: no Campus stands or is queued, \
                    and we are at peace on a board of three or more majors; the deterrent \
                    keeps its queues and the other claims still stand aside");
        }
    }
}

#[cfg(test)]
mod tests;
