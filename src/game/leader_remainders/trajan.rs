//! Trajan's Column grants one City Center building per founded city.
//! BBG 7.5.1 sql/Base/Rome.sql gates the existing city modifier on Early Empire.

use super::*;

impl Game {
    fn has_trajans_column(&self, pid: usize) -> bool {
        self.has_ability(pid, "trajans_column")
            && self
                .observed_leader_types
                .get(&pid)
                .is_none_or(|leader| leader == "LEADER_TRAJAN")
    }

    /// An empty City Center gets a Monument. Use the same gate when
    /// forecasting a settlement's Loyalty and when founding it.
    pub(in crate::game) fn founds_with_a_monument(&self, pid: usize) -> bool {
        self.has_trajans_column(pid)
            && (!self.base_ruleset.uses_bbg()
                || self.players[pid]
                    .civics
                    .contains(&crate::name!("early_empire")))
    }

    /// The requirement changes for cities already founded, including the
    /// capital. Leaders.xml grants the cheapest building, so an existing
    /// Monument can leave a Granary as the cheapest available choice.
    pub(in crate::game) fn trajans_column_at_early_empire(&mut self, pid: usize) {
        if !self.base_ruleset.uses_bbg()
            || !self.players[pid].is_major()
            || !self.has_trajans_column(pid)
        {
            return;
        }
        for cid in self.player_city_ids(pid) {
            if self.cities[&cid].original_owner != pid {
                continue;
            }
            if let Some(item) = self.cheapest_building_in(pid, cid, crate::name!("city_center")) {
                if self.complete_item(pid, cid, &item) {
                    self.finish_purchased_building(cid, &item);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
