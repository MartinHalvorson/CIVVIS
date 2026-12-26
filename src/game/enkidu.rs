//! Adventures of Enkidu: what Gilgamesh and an ally of his have of a war they
//! fight side by side.
//!
//! - `TRAIT_ATTACH_ALLIANCE_COMBAT_ADJUSTMENT`: 5 Combat Strength against the
//!   common foe (`leader_combat.rs`).
//! - `TRAIT_ADJUST_ALLIED_WAR_DISCOUNT`, 150: no Grievances for Gilgamesh when he
//!   declares war on somebody an ally of his already fights. 150 is what a
//!   Surprise War costs, the dearest of them.
//! - `TRAIT_ADJUST_JOINTWAR_EXPERIENCE`, 5: what a unit of one learns in a fight
//!   with a unit of the common foe, the units of the other learn too within five
//!   tiles of it.
//! - `TRAIT_ADJUST_JOINTWAR_PLUNDER`, 100: what one takes by pillaging the common
//!   foe, the other gets as well.
//!
//! The first is measured. The others follow the rows and the game's own text,
//! "May declare war on anyone at war with their allies without warmonger
//! penalties. When at war with a common foe, they and their allies share pillage
//! rewards and share combat experience gains if within 5 tiles": no logged
//! Gilgamesh had an ally near enough to show them (`docs/FIDELITY.md`).
//!
//! The league keeps the second alone, and pays his units and his Influence for
//! the level of his strongest alliance ([`Game::gilgamesh_alliance_level`]).

use super::*;

impl Game {
    pub(super) fn led_by_gilgamesh(&self, pid: usize) -> bool {
        self.led_by_default(pid, "Sumeria", "LEADER_GILGAMESH")
    }

    /// The allies who fight `foe` beside `pid`, where Gilgamesh is one of the two.
    #[inline]
    pub(super) fn comrades_against(
        &self,
        pid: usize,
        foe: usize,
    ) -> impl Iterator<Item = usize> + '_ {
        let alliances = &self.players[pid].alliances;
        let fighting =
            !alliances.is_empty() && !self.players[foe].is_barbarian && self.is_at_war(pid, foe);
        alliances
            .iter()
            .filter(move |(ally, alliance)| {
                fighting
                    && alliance.ends > self.turn
                    && (self.led_by_gilgamesh(pid) || self.led_by_gilgamesh(**ally))
                    && self.is_at_war(**ally, foe)
            })
            .map(|(ally, _)| *ally)
    }

    /// Gilgamesh is about to declare war on somebody an ally of his fights.
    pub(super) fn joins_an_allys_war(&self, declarer: usize, target: usize) -> bool {
        self.led_by_gilgamesh(declarer)
            && self.players[declarer]
                .alliances
                .iter()
                .any(|(ally, alliance)| alliance.ends > self.turn && self.is_at_war(*ally, target))
    }

    /// A unit of `foe` taught `uid` so much.
    pub(super) fn share_combat_experience(&mut self, uid: u32, foe: usize, gained: i64) {
        let Some((owner, ground)) = self.units.get(&uid).map(|unit| (unit.owner, unit.pos)) else {
            return;
        };
        let range = self.rules.abilities.trait_adjust_jointwar_experience as i32;
        if range == 0 || self.players[owner].alliances.is_empty() {
            return;
        }
        let comrades: Vec<usize> = self.comrades_against(owner, foe).collect();
        for comrade in comrades {
            for pupil in self.player_unit_ids(comrade) {
                if self.wdist(self.units[&pupil].pos, ground) <= range {
                    self.gain_xp(pupil, gained);
                }
            }
        }
    }

    /// `pid` took so much from `foe` by pillaging.
    pub(super) fn share_plunder(&mut self, pid: usize, foe: usize, yield_type: &str, amount: f64) {
        let percent = self.rules.abilities.trait_adjust_jointwar_plunder;
        if percent == 0.0 {
            return;
        }
        let comrades: Vec<usize> = self.comrades_against(pid, foe).collect();
        for comrade in comrades {
            self.credit_plunder(comrade, yield_type, amount * percent / 100.0);
        }
    }
}

#[cfg(test)]
mod tests;
