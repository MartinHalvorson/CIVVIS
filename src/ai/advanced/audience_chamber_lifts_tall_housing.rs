//! Opt-in gene `audience-chamber-lifts-tall-housing`: choose the Audience
//! Chamber (`+4` Housing and `+2` Amenities in every city with an established
//! Governor, `-2` Loyalty in cities without one) ahead of Ancestral Hall for
//! the Government Plaza Tier-1 slot once the empire's core expansion is
//! settled or crowded, and price its empire-wide Housing and Amenity payoff
//! inside `production-first`.
//!
//! **Why this matters.**
//! `plaza_serves_the_scientist_2` currently hard-codes `ancestral_hall` as the
//! Tier-1 Government Plaza building for Science, Diplomacy, Culture, Religion,
//! Score, and adaptive seats — even on crowded 6-player Deity maps where the
//! empire already holds 5+ cities or has at most 2 practical settle sites left
//! when Tier-1 Plaza starts (around turns 55–85). In that regime `ancestral_hall`
//! delivers 0–1 Builders and zero Housing for the rest of the game, whereas
//! `audience_chamber` delivers `+4 Housing` and `+2 Amenities` to every
//! Governor city (`+12` to `+24` Housing and `+6` to `+12` Amenities across
//! core cities), breaking the t75–100 Housing cap and helping core Campus,
//! Commercial Hub, and Theater cities reach `pop >= 15` (`Rationalism` /
//! `Free Market` / `Grand Opera`).
//!
//! Off by default (`audience_chamber_lifts_tall_housing = false`) and gated on
//! `self.plays_planning_rules()` for exact frozen/legacy rival parity.

use super::*;
use std::collections::BTreeSet;

/// Minimum city count at which the expansion wave is far enough along that
/// Audience Chamber's empire-wide `+4 Housing / +2 Amenities` in Governor
/// cities beats Ancestral Hall's Settler bonus.
const AUDIENCE_CHAMBER_CORE_CITIES: usize = 5;

/// Minimum city count when no practical settle sites remain.
const AUDIENCE_CHAMBER_CROWDED_MIN_CITIES: usize = 3;

/// Minimum loyalty required in non-governor cities before choosing Audience
/// Chamber (`-2` Loyalty penalty in cities without an established Governor).
const AUDIENCE_CHAMBER_MIN_LOYALTY: f64 = 75.0;

/// Housing headroom below which a city is considered housing-tight.
const AUDIENCE_CHAMBER_TIGHT_HEADROOM: f64 = 2.0;

impl AdvancedAi {
    /// Whether this empire should pick `audience_chamber` instead of
    /// `ancestral_hall` for its Government Plaza Tier-1 building.
    ///
    /// Exact `false` when the gene is off, on frozen/legacy seats, on minors
    /// or barbarians, on active Domination seats (which value conquest), or
    /// when any non-governor city is already loyalty-fragile.
    pub(super) fn audience_chamber_preferred(&self, g: &Game, pid: usize) -> bool {
        if !self.audience_chamber_lifts_tall_housing
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
        {
            return false;
        }
        if self.active_victory_target(g) == Some(VictoryTarget::Domination) {
            return false;
        }
        let city_ids = g.player_city_ids(pid);
        let n_cities = city_ids.len();
        if n_cities < AUDIENCE_CHAMBER_CROWDED_MIN_CITIES {
            return false;
        }
        let governed: BTreeSet<u32> = g.players[pid]
            .governor_roster
            .values()
            .filter_map(|state| state.city)
            .collect();
        // Never risk tipping a loyalty-fragile non-governor city into revolt.
        let loyalty_safe = city_ids
            .iter()
            .filter(|cid| !governed.contains(cid))
            .all(|cid| g.cities[cid].loyalty >= AUDIENCE_CHAMBER_MIN_LOYALTY);
        if !loyalty_safe {
            return false;
        }
        if n_cities >= AUDIENCE_CHAMBER_CORE_CITIES {
            return true;
        }
        if !self.base.has_practical_settle_site(g, pid) {
            return true;
        }
        let governors_known = g.players[pid].governor_roster.len().min(n_cities);
        let tight_cities = city_ids
            .iter()
            .filter(|cid| g.city_housing_headroom(&g.cities[cid]) < AUDIENCE_CHAMBER_TIGHT_HEADROOM)
            .count();
        n_cities >= 4 && governors_known >= 2 && tight_cities >= 2
    }

    /// Empire-wide Production-equivalent per-turn return of `audience_chamber`
    /// for `production-first`'s payback comparator (`0.0` when not preferred).
    pub(super) fn audience_chamber_production_first_gain(
        &self,
        g: &Game,
        pid: usize,
        learning: f64,
    ) -> f64 {
        if !self.audience_chamber_preferred(g, pid) {
            return 0.0;
        }
        let city_ids = g.player_city_ids(pid);
        let governed: BTreeSet<u32> = g.players[pid]
            .governor_roster
            .values()
            .filter_map(|state| state.city)
            .collect();
        // Score currently governed cities, or at least the top 2 core cities
        // (by population) that Governors will establish in.
        let mut target_cities: Vec<u32> = governed
            .iter()
            .copied()
            .filter(|cid| g.cities.get(cid).is_some_and(|c| c.owner == pid))
            .collect();
        if target_cities.len() < 2 {
            let mut by_pop: Vec<(i32, u32)> = city_ids
                .iter()
                .filter(|cid| !governed.contains(cid))
                .map(|cid| (g.cities[cid].pop, *cid))
                .collect();
            by_pop.sort_by_shared(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
            for (_, cid) in by_pop {
                if target_cities.len() >= 2 {
                    break;
                }
                target_cities.push(cid);
            }
        }
        let mut total = 0.0;
        for cid in target_cities {
            let city = &g.cities[&cid];
            let headroom = g.city_housing_headroom(city);
            // +4 Housing unlocks full growth in tight cities and gives lasting
            // headroom toward district slots and pop >= 15 multiplier cards.
            total += if headroom < AUDIENCE_CHAMBER_TIGHT_HEADROOM {
                2.4
            } else if headroom < 4.0 {
                1.2
            } else {
                0.5
            };
            total += super::production_first::cheer_for_building(g, cid, 2.0, learning);
        }
        total
    }
}

#[cfg(test)]
mod tests;
