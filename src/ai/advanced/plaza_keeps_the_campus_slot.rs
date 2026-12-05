//! `plaza-keeps-the-campus-slot`: on a Science aim, the Government Plaza
//! never takes the district slot a city's first Campus needs, and the
//! Plaza's tier buildings wait for their city's Campus.
//!
//! ## Why
//!
//! `plaza-serves-the-scientist-3` claims the Plaza district for the capital
//! once its Campus stands, "else the most productive city with a Plaza site".
//! While the capital still owes its Campus that fallback fires at t34-t70,
//! when every other city is small: in 6 of the 8 Lv 7-8 T11 games of
//! 2026-12-05 the reviewer flagged (`campus-buildout-stalled-after-science-switch`)
//! the Plaza went to a city of 1-3 specialty slots, 2-4 Production and no
//! Campus (`civvis-t11-20261205T032806Z` Faro: 1 slot, 2 Production, t34;
//! `041353Z` Mainz, `063058Z` Indrapura, `074430Z` Argos, `093945Z` Knossos,
//! all 3-4 Production and no Campus when the Plaza started). The Plaza took
//! that city's only slot, so its Campus waited for the city to grow, and then
//! `plaza-serves-the-scientist-2` put the Ancestral Hall (t42-t100) and the
//! Intelligence Agency (t86-t125) at the head of the same 3-7 Production city
//! for 30 to 70 turns. That rule only spared a first Campus already sitting
//! at the head, and `campus-claims-the-free-slot` had postponed it, so it
//! never was. Campuses stood at 0-2 at t50 and 1-3 at t75 in those games;
//! science trailed the rival 9.8 v 68.8 to 12.0 v 82.1 at t50.
//!
//! ## What the gene does
//!
//! Inert off. On:
//!
//! - the Plaza district claim (`claim_queue_for_the_plaza_district`) passes
//!   over any city that holds no Campus (standing or laid) and has fewer than
//!   two free specialty slots: a Plaza there would take the Campus's slot
//!   ([`AdvancedAi::plaza_takes_the_campus_slot`]). The capital path already
//!   waits for its Campus; the rule is the same everywhere.
//! - the tier claim (`claim_queue_for_the_plaza_tier`) skips a Plaza city
//!   with no Campus standing while one is still due there: its slots are full
//!   (growth opens the Campus's slot) or a Campus site is open
//!   ([`AdvancedAi::plaza_tier_waits_for_the_campus`]). A city with a free
//!   slot and no legal Campus tile builds its tier building as before.
//!
//! Nothing else changes: a city holding its Campus, or one with room for
//! both, is claimed exactly as before.

use super::*;

impl AdvancedAi {
    /// Specialty district slots `cid` has left: its capacity less the
    /// specialty districts standing and the foundations laid.
    fn plaza_city_free_specialty_slots(g: &Game, cid: u32) -> usize {
        let city = &g.cities[&cid];
        let foundations = city
            .owned_tiles
            .iter()
            .filter_map(|position| g.map.tiles[position].district_foundation.as_ref())
            .filter(|foundation| g.rules.districts[foundation.district].specialty)
            .count();
        g.city_specialty_district_capacity(city)
            .saturating_sub(g.city_specialty_district_count(city) + foundations)
    }

    /// Whether `cid` holds a Campus, standing or laid as a foundation.
    fn plaza_city_holds_a_campus(g: &Game, cid: u32) -> bool {
        let city = &g.cities[&cid];
        g.city_has_district_family(city, crate::name!("campus"))
            || city
                .owned_tiles
                .iter()
                .filter_map(|position| g.map.tiles[position].district_foundation.as_ref())
                .any(|foundation| g.district_family(foundation.district) == "campus")
    }

    /// The district claim (see the module): a Plaza in `cid` would take the
    /// slot its first Campus needs. Always false with the gene off.
    pub(super) fn plaza_takes_the_campus_slot(&self, g: &Game, cid: u32) -> bool {
        self.plaza_keeps_the_campus_slot
            && !Self::plaza_city_holds_a_campus(g, cid)
            && Self::plaza_city_free_specialty_slots(g, cid) < 2
    }

    /// The tier claim (see the module): the Plaza city `cid` has no Campus
    /// standing and one is still due there. Always false with the gene off.
    pub(super) fn plaza_tier_waits_for_the_campus(&self, g: &Game, pid: usize, cid: u32) -> bool {
        if !self.plaza_keeps_the_campus_slot
            || g.city_has_district_family(&g.cities[&cid], crate::name!("campus"))
        {
            return false;
        }
        Self::plaza_city_holds_a_campus(g, cid)
            || Self::plaza_city_free_specialty_slots(g, cid) == 0
            || !g
                .district_sites(cid, BasicAi::civ_district(g, pid, "campus"))
                .is_empty()
    }
}

#[cfg(test)]
mod tests;
