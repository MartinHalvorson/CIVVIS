//! Amani's BBG bonuses cross three boundaries. The route pays its origin,
//! the revealed resources go to her owner and the loyalty aura can start
//! from a city that belongs to an independent city-state.

use super::*;

impl Game {
    // BBG sets a pair of Boolean plot properties on the origin. Two
    // matching routes from the same city still switch on only one bonus.
    pub(super) fn amani_route_bonus(&self, city: &City, yields: &mut Yields) {
        let pid = city.owner;
        if !self.base_ruleset.uses_bbg() || self.players[pid].governor_roster.is_empty() {
            return;
        }
        let Some(post) = self.established_governor_city(pid, crate::name!("amani")) else {
            return;
        };
        let minor = self.cities[&post].owner;
        if self.players[minor].is_city_state()
            && self.routes.iter().any(|route| {
                route.owner == pid
                    && route.origin == city.id
                    && self.cities.owner_of(route.dest) == Some(minor)
            })
        {
            yields.food += self.governor_effect(pid, post, crate::name!("city_state_route_food"));
            yields.production +=
                self.governor_effect(pid, post, crate::name!("city_state_route_production"));
        }
    }

    // Visibility is checked by the single-resource and batch callers.
    // The host asks for neither a deposit nor a city-state post.
    pub(super) fn amani_strategics(&self, pid: usize) -> f64 {
        if !self.base_ruleset.uses_bbg() {
            return 0.0;
        }
        self.established_governor_city(pid, crate::name!("amani"))
            .map_or(0.0, |post| {
                self.governor_effect(pid, post, crate::name!("revealed_strategic_per_turn"))
            })
    }

    // Each of the three host requirements uses TEST_ANY. Even if two
    // buildings of one tier survive a transfer they only count once.
    pub(super) fn amani_plaza_bonus(&self, pid: usize, effect: Name) -> f64 {
        if !self.base_ruleset.uses_bbg() {
            return 0.0;
        }
        let Some(post) = self.established_governor_city(pid, crate::name!("amani")) else {
            return 0.0;
        };
        let amount = self.governor_effect(pid, post, effect);
        if amount == 0.0 {
            return 0.0;
        }
        let mut tiers = 0u8;
        self.cities.with_ids_for_owner(pid, |ids| {
            for cid in ids {
                let city = &self.cities[cid];
                for building in &city.buildings {
                    let Some(spec) = self.rules.buildings.get(building) else {
                        continue;
                    };
                    if (1..=3).contains(&spec.government_tier)
                        && !city.pillaged_buildings.contains(building)
                        && self.building_district_is_active(city, building)
                    {
                        tiers |= 1 << spec.government_tier;
                    }
                }
            }
        });
        amount * f64::from(tiers.count_ones())
    }
}

#[cfg(test)]
mod tests;
