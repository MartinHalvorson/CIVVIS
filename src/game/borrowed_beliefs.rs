//! The beliefs Mvemba a Nzinga takes from the religion of his cities
//! (`TRAIT_GAINS_FOUNDER_BELIEF_MAJORITY_RELIGION`).
//!
//! What a belief gives the founder alone hangs on one test, whether the player
//! founded the religion (`REQUIREMENT_PLAYER_IS_RELIGION_FOUNDER`), and Mvemba
//! passes it for the religion that most of his cities follow. The game asks
//! once and keeps the answer:
//!
//! - of a player, on the day the religion takes the belief on. Yields, the
//!   discount of Holy Order and Missionary Zeal are his for good if the
//!   majority was there that day, and never if it came later;
//! - of a unit, on that day or when the unit is made, whichever is later. That
//!   is Just War and Defender of the Faith.
//!
//! What he is paid follows the religion most of his cities have now, and stops
//! while they have none. `docs/FIDELITY.md`, "Mvemba shares a belief if his
//! cities were there first".
//!
//! BBG removes the sharing trait. It pays each converted city in
//! `add_religion_belief_city_yields`. Ignore any copies in older league saves.

use super::*;

impl Game {
    /// `founder`'s religion has just taken on `belief`.
    pub(super) fn share_new_belief(&mut self, founder: usize, belief: Name) {
        if self.base_ruleset.uses_bbg() {
            return;
        }
        let sharers: Vec<usize> = (0..self.players.len())
            .filter(|&pid| pid != founder && self.shares_the_religion_of(pid, founder))
            .collect();
        for pid in sharers {
            self.players[pid].borrowed_beliefs.push(belief);
            if self.is_a_combat_belief(belief) {
                for uid in self.player_unit_ids(pid) {
                    let unit = self.units.get_mut(&uid).expect("a listed unit");
                    unit.shared_beliefs.push(belief);
                }
            }
        }
    }

    /// A unit is asked anew when it is made, and an upgrade makes a new one.
    pub(super) fn share_beliefs_with_new_unit(&mut self, uid: u32) {
        let owner = self.units[&uid].owner;
        if self.base_ruleset.uses_bbg() || !self.seats_mvemba(owner) {
            return;
        }
        let shared: Vec<Name> = self
            .majority_religion_of(owner)
            .and_then(|religion| self.religion_founder(religion))
            .filter(|&founder| self.shares_the_religion_of(owner, founder))
            .map(|founder| {
                self.players[founder]
                    .religion_beliefs
                    .iter()
                    .copied()
                    .filter(|&belief| self.is_a_combat_belief(belief))
                    .collect()
            })
            .unwrap_or_default();
        self.units
            .get_mut(&uid)
            .expect("the new unit")
            .shared_beliefs = shared;
    }

    /// The religion whose cities and followers pay `pid`, and the beliefs that
    /// say how much: the one founded, or what Mvemba shares.
    pub(super) fn religion_that_pays(&self, pid: usize) -> Option<(&str, &[Name])> {
        let player = &self.players[pid];
        if let Some(religion) = player.religion.as_deref() {
            let founder = self.religion_founder(religion)?;
            let beliefs = self.players[founder].religion_beliefs.as_slice();
            return Some((religion, beliefs));
        }
        if player.borrowed_beliefs.is_empty() || self.base_ruleset.uses_bbg() {
            return None;
        }
        let beliefs = player.borrowed_beliefs.as_slice();
        Some((self.majority_religion_of(pid)?, beliefs))
    }

    /// The religion `unit` fights for, and the beliefs it fights by.
    pub(super) fn religion_fought_for<'a>(
        &'a self,
        unit: &'a Unit,
    ) -> Option<(&'a str, &'a [Name])> {
        if self.players[unit.owner].religion.is_some() {
            return self.religion_that_pays(unit.owner);
        }
        if unit.shared_beliefs.is_empty() || self.base_ruleset.uses_bbg() {
            return None;
        }
        let beliefs = unit.shared_beliefs.as_slice();
        Some((self.majority_religion_of(unit.owner)?, beliefs))
    }

    fn shares_the_religion_of(&self, pid: usize, founder: usize) -> bool {
        self.seats_mvemba(pid)
            && self.players[pid].religion.is_none()
            && self.players[founder].religion.is_some()
            && self.majority_religion_of(pid) == self.players[founder].religion.as_deref()
    }

    fn is_a_combat_belief(&self, belief: Name) -> bool {
        [
            crate::name!("friendly_city_combat_strength"),
            crate::name!("foreign_city_combat_strength"),
            crate::name!("friendly_city_defense_strength"),
        ]
        .into_iter()
        .any(|effect| self.belief_effect(belief, effect) != 0.0)
    }
}

#[cfg(test)]
mod tests;
