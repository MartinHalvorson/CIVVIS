//! What India's traits make of Missionaries, Trade Routes, peace and war, row
//! by row from the shipped database.
//!
//! Dharma (`TRAIT_CIVILIZATION_DHARMA`, both of its leaders): a Missionary has
//! two more spreads (`TRAIT_MISSIONARY_SPREADS`), and India's own Trade Routes
//! carry twice the religious pressure in both directions
//! (`TRAIT_ORIGIN_DESTINATION_RELIGIOUS_PRESSURE`). Its Amenity for each
//! religion is in `leader_comforts.rs`.
//!
//! Satyagraha (`TRAIT_LEADER_SATYAGRAHA`, Gandhi alone): 5 Faith a turn for
//! each civilization met, India too, that founded a religion and is not at war
//! with India (`TRAIT_FAITH_PEACEFUL_FOUNDERS`), and double war weariness for
//! whoever fights India (`TRAIT_INCREASE_ENEMY_WAR_WEARINESS`).

use super::*;

#[cfg(test)]
mod tests;

/// `TRAIT_MISSIONARY_SPREADS`.
const DHARMA_SPREADS: i32 = 2;
/// `TRAIT_ORIGIN_DESTINATION_RELIGIOUS_PRESSURE`, +100%.
const DHARMA_ROUTE_PRESSURE: f64 = 2.0;
/// `TRAIT_FAITH_PEACEFUL_FOUNDERS`.
const SATYAGRAHA_FAITH: f64 = 5.0;
/// `TRAIT_INCREASE_ENEMY_WAR_WEARINESS`, +100%.
const SATYAGRAHA_WEARINESS: f64 = 2.0;

impl Game {
    fn dharma(&self, pid: usize) -> bool {
        self.has_ability(pid, "dharma")
    }

    /// Gandhi. India plays as him where no host has named its leader.
    fn satyagraha(&self, pid: usize) -> bool {
        self.dharma(pid)
            && self
                .observed_leader_types
                .get(&pid)
                .is_none_or(|leader| leader == "LEADER_GANDHI")
    }

    /// Spreads a religious unit of `pid` has beyond its own.
    pub(super) fn leader_spread_charges(&self, pid: usize, kind: &str) -> i32 {
        if kind == "missionary" && self.dharma(pid) {
            DHARMA_SPREADS
        } else {
            0
        }
    }

    /// What a Trade Route of `owner` multiplies its religious pressure by.
    pub(super) fn leader_route_pressure(&self, owner: usize) -> f64 {
        if self.dharma(owner) {
            DHARMA_ROUTE_PRESSURE
        } else {
            1.0
        }
    }

    /// Faith a turn from the founders `pid` is at peace with.
    pub(super) fn leader_peaceful_founder_faith(&self, pid: usize) -> f64 {
        if !self.satyagraha(pid) {
            return 0.0;
        }
        let founders = self
            .players
            .iter()
            .filter(|other| other.alive && other.religion.is_some())
            .filter(|other| self.has_met(pid, other.id) && !self.is_at_war(pid, other.id))
            .count();
        SATYAGRAHA_FAITH * founders as f64
    }

    /// What `foe` multiplies the war weariness of those who fight it by.
    pub(super) fn leader_enemy_weariness(&self, foe: usize) -> f64 {
        if self.satyagraha(foe) {
            SATYAGRAHA_WEARINESS
        } else {
            1.0
        }
    }

    /// The same for a blow `pid` is about to strike at `target`. Ask before
    /// the blow lands: it may leave no one there to tell who was fought.
    pub(super) fn leader_target_weariness(&self, pid: usize, target: Pos) -> f64 {
        let Some(foe) = self
            .players
            .iter()
            .map(|player| player.id)
            .find(|&foe| foe != pid && self.satyagraha(foe) && self.is_at_war(pid, foe))
        else {
            return 1.0;
        };
        let stands = self
            .unit_ids_at(target)
            .iter()
            .any(|unit| self.units[unit].owner == foe);
        let holds = self.cities.values().any(|city| {
            city.owner == foe
                && (city.pos == target || city.districts.iter().any(|(_, pos)| *pos == target))
        });
        if stands || holds {
            self.leader_enemy_weariness(foe)
        } else {
            1.0
        }
    }
}
