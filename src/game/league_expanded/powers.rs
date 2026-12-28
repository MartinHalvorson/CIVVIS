//! Leader and civilization effects in the BBG Expanded practice stack.
//! Match the drafted host leader as well as the civilization. A Maya or
//! Macedon seat on the other team can have a different leader.

use super::*;

impl Game {
    #[inline]
    pub(in crate::game) fn expanded_leader_is(&self, pid: usize, host: &str) -> bool {
        self.base_ruleset == BaseRuleset::CplPractice
            && self
                .observed_leader_types
                .get(&pid)
                .is_some_and(|id| id == host)
            && self.premier_leader(pid).is_some()
    }

    /// The league hook is TechBoostTriggered. Affordable technology,
    /// finishing research or repeating an existing Eureka gives nothing.
    pub(in crate::game) fn kinich_eureka(&mut self, pid: usize) {
        if self.expanded_leader_is(pid, "LEADER_LL_TEKINICH_II") {
            for id in self.player_unit_ids(pid) {
                let unit = self.units.get_mut(&id).unwrap();
                unit.hp = (unit.hp + 5).min(100);
                self.gain_xp(id, 2);
            }
        }
    }

    #[inline]
    pub(in crate::game) fn boreal_recon(&self, u: &Unit) -> bool {
        self.base_ruleset == BaseRuleset::CplPractice
            && self.players[u.owner].civ == "Thule"
            && self.expanded_leader_is(u.owner, "LEADER_LIME_THULE_DAVE")
            && self.rules.units[u.kind].promotion_class == "recon"
    }

    pub(in crate::game) fn boreal_tile(tile: &Tile) -> bool {
        matches!(tile.terrain.as_str(), "snow" | "tundra")
    }

    /// Both bonuses check the unit's plot, including hills and foreign
    /// territory. Attacking from a temperate tile into snow gives neither.
    #[inline]
    pub(in crate::game) fn expanded_strength(&self, u: &Unit) -> f64 {
        if self.base_ruleset != BaseRuleset::CplPractice {
            return 0.0;
        }
        if self.boreal_recon(u) && self.map.tiles.get(&u.pos).is_some_and(Self::boreal_tile) {
            return 5.0;
        }
        if self.players[u.owner].civ == "Maya"
            && self.expanded_leader_is(u.owner, "LEADER_LL_TEKINICH_II")
            && self.rules.units[u.kind].class == "military"
            && self.player_era(u.owner) >= 1
        {
            if let Some(capital) = self.home_capital(u.owner) {
                return if self.wdist(capital.pos, u.pos) <= 6 {
                    -2.0
                } else {
                    4.0
                };
            }
        }
        0.0
    }

    /// Olympia.sql grants one attack modifier for each city-state.
    #[inline]
    pub(in crate::game) fn olympias_attack(&self, u: &Unit) -> f64 {
        if self.base_ruleset != BaseRuleset::CplPractice
            || self.players[u.owner].civ != "Macedon"
            || !self.expanded_leader_is(u.owner, "LEADER_JFD_OLYMPIAS")
            || !matches!(
                self.rules.units[u.kind].promotion_class.as_str(),
                "melee" | "heavy_cavalry"
            )
        {
            return 0.0;
        }
        2.0 * self
            .players
            .iter()
            .filter(|p| p.alive && p.is_city_state() && self.suzerain_of(p.id) == Some(u.owner))
            .count() as f64
    }

    /// A first settlement at this site marks it even before Early Empire.
    /// The host requires two spare housing in each recipient city.
    pub(in crate::game) fn gothic_migration(&mut self, pid: usize, founded: u32, pos: Pos) {
        if self.base_ruleset != BaseRuleset::CplPractice
            || !self.has_ability(pid, "mer_gothic_migration")
            || self.players[pid]
                .counters
                .insert(format!("gothic_migration_{}_{}", pos.0, pos.1), 1)
                .is_some()
            || !self.players[pid]
                .civics
                .contains(&Name::new("early_empire"))
        {
            return;
        }
        for id in self.player_city_ids(pid) {
            let city = &self.cities[&id];
            if id != founded
                && self.wdist(city.pos, pos) <= 6
                && self.city_housing_headroom(city) > 1.0
            {
                self.cities.get_mut(&id).unwrap().pop += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests;
