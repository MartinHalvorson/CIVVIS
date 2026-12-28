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
//! each civilization met, India too, that founded a religion and is at war with
//! nobody (`TRAIT_FAITH_PEACEFUL_FOUNDERS`), and double war weariness for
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

    /// BBG's EXTRA_BELIEF_MODIFIER attaches to Satyagraha. The Firaxis
    /// controller still sends a pair of beliefs, so only offer a third on
    /// simulator boards, including their simultaneous planning copies.
    pub(super) fn grants_third_founding_belief(&self, pid: usize) -> bool {
        self.base_ruleset.uses_bbg() && self.host_observed.is_empty() && self.satyagraha(pid)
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

    /// Whether `pid` is at war with another civilization or a city-state (`91de90` in the
    /// shipped library). The Barbarians and the Free Cities, whom everybody fights, do not
    /// count.
    pub(super) fn at_war_with_somebody(&self, pid: usize) -> bool {
        self.players.iter().any(|other| {
            other.alive
                && !other.is_free_city
                && self.barb_pid != Some(other.id)
                && self.is_at_war(pid, other.id)
        })
    }

    /// Faith a turn from the founders `pid` knows, itself included, that are at war with
    /// nobody (`9fe3b0`).
    pub(super) fn leader_peaceful_founder_faith(&self, pid: usize) -> f64 {
        if !self.satyagraha(pid) {
            return 0.0;
        }
        let founders = self
            .players
            .iter()
            .filter(|other| other.alive && other.religion.is_some())
            .filter(|other| self.has_met(pid, other.id) && !self.at_war_with_somebody(other.id))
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
}
