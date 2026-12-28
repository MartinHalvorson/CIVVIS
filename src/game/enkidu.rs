//! Adventures of Enkidu: what Gilgamesh and an ally of his have of a war they
//! fight side by side.
//!
//! - `TRAIT_ATTACH_ALLIANCE_COMBAT_ADJUSTMENT`: 5 Combat Strength against the
//!   common foe (`leader_combat.rs`).
//! - `TRAIT_ADJUST_ALLIED_WAR_DISCOUNT`, 150: no Grievances for Gilgamesh when he
//!   declares war on somebody an ally of his already fights. 150 is what a
//!   Surprise War costs, the dearest of them.
//! - `TRAIT_ADJUST_JOINTWAR_EXPERIENCE`, 5: what a unit of one learns in a fight
//!   with a unit of the common foe, one unit of an ally learns too: the nearest
//!   that can fight, within five tiles of the tile that was attacked.
//! - `TRAIT_ADJUST_JOINTWAR_PLUNDER`, 100: what one takes by pillaging the common
//!   foe, the other gets as well.
//!
//! The first is measured. The second follows the row and the game's own text,
//! "May declare war on anyone at war with their allies without warmonger
//! penalties". The last two are read in the installed library, which shares more
//! than the text says ([`Game::company_against`]): no logged Gilgamesh had an ally
//! near enough to show them (`docs/FIDELITY.md`).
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

    /// Who shares in what is taken from `foe` in the war Gilgamesh fights with it:
    /// he, and each ally of his who fights it too. The game asks nothing of the
    /// one who took it, so a stranger's fight teaches them as well. Of two leaders
    /// called Gilgamesh the last counts.
    fn company_against(&self, foe: usize) -> Vec<usize> {
        if self.players[foe].is_barbarian {
            return Vec::new();
        }
        let fights = |pid: usize| self.players[pid].alive && self.is_at_war(pid, foe);
        let Some(host) = (0..self.players.len())
            .rev()
            .find(|pid| self.led_by_gilgamesh(*pid) && fights(*pid))
        else {
            return Vec::new();
        };
        let ally = |pid: &usize| {
            self.players[host]
                .alliances
                .get(pid)
                .is_some_and(|alliance| alliance.ends > self.turn)
        };
        (0..self.players.len())
            .filter(|pid| *pid == host || (ally(pid) && fights(*pid)))
            .collect()
    }

    /// A unit of `foe` taught `uid` so much, in a fight for `ground`.
    pub(super) fn share_combat_experience(
        &mut self,
        uid: u32,
        foe: usize,
        ground: Pos,
        gained: i64,
    ) {
        let range = self.rules.abilities.trait_adjust_jointwar_experience as i32;
        if range == 0 {
            return;
        }
        let Some(owner) = self.units.get(&uid).map(|unit| unit.owner) else {
            return;
        };
        let nearest = self
            .company_against(foe)
            .into_iter()
            .filter(|pid| *pid != owner)
            .flat_map(|pid| self.player_unit_ids(pid))
            .filter(|uid| self.can_fight(&self.units[uid]) && !self.promotion_pending(*uid))
            .map(|uid| (self.wdist(self.units[&uid].pos, ground), uid))
            .filter(|(away, _)| *away <= range)
            .min_by_key(|(away, _)| *away);
        if let Some((_, pupil)) = nearest {
            self.gain_xp(pupil, gained);
        }
    }

    /// `pid` took so much from `foe` by pillaging.
    pub(super) fn share_plunder(&mut self, pid: usize, foe: usize, yield_type: &str, amount: f64) {
        let percent = self.rules.abilities.trait_adjust_jointwar_plunder;
        if percent == 0.0 {
            return;
        }
        for comrade in self.company_against(foe) {
            if comrade != pid {
                self.credit_plunder(comrade, yield_type, amount * percent / 100.0);
            }
        }
    }
}

#[cfg(test)]
mod tests;
