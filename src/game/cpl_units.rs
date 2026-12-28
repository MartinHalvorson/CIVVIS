//! Unit traits in the accepted BBG Expanded stack. The unit overlay supplies
//! stats, unlocks, promotions, charges and successors. Only conditions that
//! need a specific seat, combat, city or plot are resolved here.
use super::*;

impl Game {
    /// LeaderTraits, distinct from CivilizationTraits. The same pair controls
    /// training, purchases, upgrades, starting units and the AI unit catalogue.
    pub(super) fn withheld_expanded_unit(&self, pid: usize) -> Option<(Name, Name)> {
        match self.players[pid].civ.as_str() {
            "Rome"
                if self.observed_leader_types.get(&pid).map(String::as_str)
                    != Some("LEADER_JULIUS_CAESAR") =>
            {
                Some((crate::name!("catapult"), crate::name!("onager")))
            }
            "Germany" if !self.led_by_default(pid, "Germany", "LEADER_BARBAROSSA") => {
                Some((crate::name!("tank"), crate::name!("panzer")))
            }
            "Poland" if !self.expanded_leader_is(pid, "LEADER_JFD_STANISLAW") => {
                Some((crate::name!("cavalry"), crate::name!("uhlan")))
            }
            "Goths" if !self.expanded_leader_is(pid, "LEADER_MER_THEODORIC") => {
                Some((crate::name!("swordsman"), crate::name!("militond")))
            }
            "Macedon" if self.expanded_leader_is(pid, "LEADER_JFD_OLYMPIAS") => {
                // The league keeps Horsemen available to both leaders.
                // Redirect a direct Hetairoi request for Olympias as well.
                Some((crate::name!("horseman"), crate::name!("hetairoi")))
            }
            _ => None,
        }
    }

    /// BBG_GADRAUHT_LOSE_POPULATION_IN_CITIES_WITHOUT_TEMPLE is the same
    /// create-unit modifier as the Janissary, with a different city test.
    pub(super) fn gadrauht_takes_a_citizen(&mut self, pid: usize, cid: u32) {
        let city = &self.cities[&cid];
        if self.owns_civ_unique(pid, "Goths")
            && city.pop >= 3
            && !self.city_has_building_family(city, crate::name!("temple"))
        {
            self.cities.get_mut(&cid).unwrap().pop -= 1;
        }
    }

    /// SUK_JAHAZI_AOE grants one ability within two tiles of a ship, including
    /// the embarked unit's own tile. Multiple ships grant the same ability.
    pub(super) fn jahazi_escort(&self, unit: &Unit) -> bool {
        self.map.disk(unit.pos, 2).into_iter().any(|pos| {
            self.unit_ids_at(pos).iter().any(|id| {
                let ship = &self.units[id];
                ship.owner == unit.owner && ship.kind == "jahazi"
            })
        })
    }

    /// GRENZER_TERRITORY_NEARBY_REQSET tests the subject of the blow.
    pub(super) fn grenzer_strength(&self, u: &Unit, ground: Pos) -> f64 {
        if self.base_ruleset == BaseRuleset::CplPractice
            && u.kind == "grenzer"
            && self
                .map
                .disk(ground, 3)
                .into_iter()
                .any(|p| self.is_friendly_ground(u.owner, p))
        {
            5.0
        } else {
            0.0
        }
    }

    pub(super) fn expanded_matchup(&self, u: &Unit, opponent: &Unit, attacking: bool) -> f64 {
        match u.kind.as_str() {
            // Macana promotes along Recon but its only combat class is
            // CLASS_MELEE, including ABILITY_ANTI_SPEAR.
            "macana" => {
                let other = &self.rules.units[opponent.kind];
                let mut bonus = 0.0;
                if other.strength > self.rules.units[u.kind].strength {
                    bonus += 5.0;
                }
                if other.promotion_class == "anti_cavalry" {
                    bonus += self.rules.abilities.anti_spear;
                }
                bonus
            }
            // URBAN_WARFARE_REQUIREMENTS, like the promotion, also applies
            // when defending in the district against a melee attacker.
            "militond" => {
                let other = &self.rules.units[opponent.kind];
                if (attacking || (other.ranged_strength == 0.0 && other.bombard_strength == 0.0))
                    && self.is_urban_ground(if attacking { opponent.pos } else { u.pos })
                {
                    5.0
                } else {
                    0.0
                }
            }
            _ => 0.0,
        }
    }

    /// The same Urban Warfare row applies to a melee strike on a district.
    pub(super) fn militond_district_strength(&self, u: &Unit) -> f64 {
        if self.base_ruleset == BaseRuleset::CplPractice && u.kind == "militond" {
            5.0
        } else {
            0.0
        }
    }

    pub(super) fn expanded_kill_yield(&mut self, u: &Unit, strength: f64) {
        match u.kind.as_str() {
            "macana" => self.players[u.owner].faith += self.one_time_yield(strength * 0.5),
            "gadrauht" => {
                self.players[u.owner].civic_overflow += self.one_time_yield(strength * 0.5)
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests;
