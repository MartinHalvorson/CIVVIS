//! BBG 7.5.1 reuses the religious dedication's identifier for Drums of War.
//! Keep the saved name and the quest table. Only one set of powers can be
//! active (sql/XP1/Other_XP1_or_XP2.sql, lines 89–155).
use super::*;

const RELIGIOUS: &str = "exodus_of_the_evangelists";

impl Game {
    pub(in crate::game) fn exodus_of_the_evangelists(&self, pid: usize) -> bool {
        !self.base_ruleset.uses_bbg() && self.dedication_active(pid, RELIGIOUS)
    }

    pub(in crate::game) fn drums_of_war(&self, pid: usize) -> bool {
        self.base_ruleset.uses_bbg() && self.dedication_active(pid, RELIGIOUS)
    }

    /// One city yield for CITY_HAS_ENCAMPMENT, then one building yield per
    /// working member of the four named families. No maintenance modifier.
    pub(in crate::game) fn drums_production(&self, city: &City) -> f64 {
        if !self.drums_of_war(city.owner)
            || !self.city_has_active_district_family(city, crate::name!("encampment"))
        {
            return 0.0;
        }
        let buildings = [
            crate::name!("barracks"),
            crate::name!("stable"),
            crate::name!("armory"),
            crate::name!("military_academy"),
        ];
        1.0 + buildings
            .into_iter()
            .filter(|&b| self.city_has_active_building_family(city, b))
            .count() as f64
    }
}

#[cfg(test)]
mod tests;
