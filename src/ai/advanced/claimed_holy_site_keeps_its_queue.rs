//! `claimed-holy-site-keeps-its-queue`: the Holy Site a founded Religion seat
//! has just claimed stays at the head of its city's queue while the production
//! governor rescores the city.
//!
//! **Why (Series 5 Game 7, `rhai5-ffa-20261230T043713Z`, 2026-12-29).** The
//! Religion seat stood on three Holy Sites in nine cities at t105, with four
//! Campuses and four Theater Squares. `religion-seat-builds-holy-sites` had
//! claimed another on t50, t55, t57, t69, t77, t83 and t99. Each time the
//! governor replaced it in the same turn: "worth 216, displacing holy site at
//! 5" (an Archer), 179 to 9 (a Horseman), 51 to 11 (an Industrial Zone), 76 to
//! 6 (a Theater Square). The seat made 66 Faith a turn at t70, where the same
//! seat makes 130 in simulated games. The governor's price of a Holy Site is
//! that of any city's district; the claim knows what it is for.
//!
//! Replayed on that seat's recorded turns 44 to 105, the governor replaces a
//! claimed Holy Site 14 times without this rule and once with it. A simulated
//! turn is planned once, so the claim mostly survives there: 37 of 120 games
//! change, with Faith at t100 up 1.4% (z 1.4) and nothing else moved.
//!
//! The seat's Shrine and Temple, and the site that replaces a lost last one,
//! were kept through the rescoring already
//! ([`AdvancedAi::religion_seat_faith_building_reserved`],
//! [`AdvancedAi::religion_seat_recovery_site_reserved`]). The ordinary claim
//! was not.
//!
//! **What still goes first.** The claim takes only an idle queue, so nothing is
//! displaced. A threatened city, or one attacked in the last four turns, is
//! rescored as before, and so is a seat in economic recovery. Off, or on any
//! other seat, nothing changes.

use super::*;

impl AdvancedAi {
    /// Whether `item`, at the head of `cid`, is a Holy Site this Religion seat
    /// claimed for a city without one.
    pub(super) fn claimed_holy_site_holds(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        item: &Item,
    ) -> bool {
        if !self.claimed_holy_site_keeps_its_queue
            || !self.religion_seat_claims_holy_sites(g, pid)
            || !matches!(item, Item::District { district, .. }
                if g.district_family(*district) == "holy_site")
        {
            return false;
        }
        let city = &g.cities[&cid];
        plan.threatened_city != Some(cid)
            && (city.last_attacked == 0 || g.turn.saturating_sub(city.last_attacked) > 4)
            && !g.city_has_district_family(city, crate::name!("holy_site"))
            && Self::production_commitment_is_legal(g, pid, cid, item)
    }
}

#[cfg(test)]
mod tests;
