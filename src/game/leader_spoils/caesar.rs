//! BBG's Julius Caesar, from LP/lp_rome_caesar.sql and bbg_script.lua.

use super::*;

impl Game {
    fn league_caesar(&self, pid: usize) -> bool {
        self.base_ruleset.uses_bbg() && self.led_by_caesar(pid)
    }

    // The strength modifier belongs to each earned promotion. Other abilities
    // in the unit's promotion set (such as the Spear of Fionn) pay nothing.
    pub(in crate::game) fn caesar_promotion_strength(&self, unit: &Unit) -> f64 {
        if unit.promotions.is_empty() || !self.league_caesar(unit.owner) {
            return 0.0;
        }
        unit.promotions
            .iter()
            .filter(|&&name| {
                self.rules.promotions.get_interned(name).is_some_and(|p| {
                    matches!(
                        p.class.as_str(),
                        "melee" | "ranged" | "siege" | "heavy_cavalry"
                    )
                })
            })
            .count() as f64
    }

    pub(in crate::game) fn caesar_experience(&self, pid: usize, kind: Name) -> f64 {
        if !self.league_caesar(pid) {
            return 0.0;
        }
        let spec = &self.rules.units[kind];
        if spec.class != "military" {
            return 0.0;
        }
        // The owner's first Medieval tech or civic replaces the three
        // early ability tags with CLASS_ALL_COMBAT_UNITS.
        if self.player_era(pid) >= 2 {
            return 1.0;
        }
        let eligible = match spec.promotion_class.as_str() {
            "melee" | "siege" => true,
            "heavy_cavalry" => kind != crate::name!("war_cart"),
            _ => kind == crate::name!("nihang") || kind == crate::name!("macana"),
        };
        if eligible {
            0.5
        } else {
            0.0
        }
    }

    // The grant requires BY_SETTLER and Code of Laws. Despite its name,
    // BBG_CITY_FOUNDER_NOT_CAPITAL_REQUIREMENTS has no capital exclusion.
    pub(in crate::game) fn caesar_founder_grant(&mut self, pid: usize, cid: u32) {
        if !self.league_caesar(pid)
            || self.host_gives_to(pid)
            || !self.players[pid]
                .civics
                .contains(&crate::name!("code_of_laws"))
        {
            return;
        }
        let city = &self.cities[&cid];
        if city.original_owner == pid {
            self.grant_strongest(pid, city.pos, |class| class == "melee");
        }
    }

    pub(in crate::game) fn caesar_adopts_code_of_laws(&mut self, pid: usize) {
        if self.league_caesar(pid) {
            for city in self.player_city_ids(pid) {
                self.caesar_founder_grant(pid, city);
            }
        }
    }

    // CS_CAPITAL_BBG marks cities founded by a non-major. The script sets
    // CAESAR_MAJOR_RECONQUEST_BBG only on plots without that mark. The
    // collection counts currently held cities whose original owner differs.
    pub(in crate::game) fn caesar_wildcard(&self, pid: usize) -> bool {
        self.league_caesar(pid)
            && self.cities.with_ids_for_owner(pid, |cities| {
                cities.iter().any(|cid| {
                    let founder = self.cities[cid].original_owner;
                    founder != pid && self.players.get(founder).is_some_and(|p| p.is_major())
                })
            })
    }
}

#[cfg(test)]
mod tests;
