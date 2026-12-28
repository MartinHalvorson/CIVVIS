//! What four leaders gain for the ten turns after a war of theirs begins.
//!
//! - **Cyrus**, `TRAIT_FALLBABYLON_SURPRISE_MOVEMENT`: 2 Movement for every
//!   unit after he declares a Surprise War. In the league his units have 3
//!   Strength when they attack instead, in any war.
//! - **Chandragupta**, `TRAIT_TERRITORIAL_WAR_MOVEMENT` and `_COMBAT`: 2
//!   Movement and 5 Strength after he declares a War of Territorial Expansion.
//! - **Robert the Bruce**, `TRAIT_LIBERATION_WAR_MOVEMENT` and `_PRODUCTION`:
//!   2 Movement, and twice the Production, after he declares a War of
//!   Liberation.
//! - **John Curtin**, `TRAIT_CITADELCIVILIZATION_*`: twice the Production after
//!   somebody declares war on him, and after he frees a city.
//!
//! And what a war of the first two is counted as: Cyrus's Surprise War weighs no
//! more than a Formal War, Chandragupta can declare a War of Territorial
//! Expansion with Military Training, and Robert one of Liberation with
//! Defensive Tactics.
//!
//! `docs/FIDELITY.md`, "The first ten turns of a leader's war", has what the
//! logged games showed.

use super::*;

/// `TurnsActive`, which does not scale with the speed of the game.
const TURNS_ACTIVE: i64 = 10;
const MOVEMENT: f64 = 2.0;
const PRODUCTION_PCT: f64 = 100.0;
const STRENGTH: f64 = 5.0;
/// The turn the current ten were earned on, and the last of them.
const SINCE: &str = "leader_war_since";
pub(super) const UNTIL: &str = "leader_war_until";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum WarLeader {
    Cyrus,
    Chandragupta,
    Robert,
    Curtin,
}

impl Game {
    /// Who of the four `pid` plays, if any. A game that observed no leader
    /// plays the one `data/civs.json` names.
    fn war_leader(&self, pid: usize) -> Option<WarLeader> {
        let (row, leader, by_default) = match self.players.get(pid)?.civ.as_str() {
            "Persia" => (WarLeader::Cyrus, "LEADER_CYRUS", true),
            "India" => (WarLeader::Chandragupta, "LEADER_CHANDRAGUPTA", false),
            "Scotland" => (WarLeader::Robert, "LEADER_ROBERT_THE_BRUCE", true),
            "Australia" => (WarLeader::Curtin, "LEADER_JOHN_CURTIN", true),
            _ => return None,
        };
        let plays = self
            .observed_leader_types
            .get(&pid)
            .map_or(by_default, |observed| observed == leader);
        (plays && self.uses_civ6_content(pid)).then_some(row)
    }

    /// What a war under `profile` counts as for `pid`, in the Grievances of its
    /// declaration and in War Weariness. `TRAIT_FALLBABYLON_WARMONGER_MAX` holds
    /// Cyrus to 100 percent, a Formal War's; of the rows only a Surprise War's is
    /// above that. What he takes in it is charged by the war's own row.
    pub(super) fn war_profile_of(
        &self,
        pid: usize,
        profile: CasusBelliProfile,
    ) -> CasusBelliProfile {
        if profile.id != "surprise_war" || self.war_leader(pid) != Some(WarLeader::Cyrus) {
            return profile;
        }
        CasusBelliProfile {
            declaration_multiplier: 1.0,
            capture_multiplier: 1.0,
            raze_multiplier: 1.0,
            ..profile
        }
    }

    /// The civic a War of Territorial Expansion waits for:
    /// `TRAIT_TERRITORIAL_WAR_PREREQ_OVERRIDE` is Chandragupta's.
    pub(super) fn territorial_war_civic(&self, pid: usize) -> Name {
        if self.war_leader(pid) == Some(WarLeader::Chandragupta) {
            crate::name!("military_training")
        } else {
            crate::name!("mobilization")
        }
    }

    /// The civic a War of Liberation waits for:
    /// `TRAIT_LIBERATION_WAR_PREREQ_OVERRIDE` is Robert's.
    pub(super) fn liberation_war_civic(&self, pid: usize) -> Name {
        if self.war_leader(pid) == Some(WarLeader::Robert) {
            crate::name!("defensive_tactics")
        } else {
            crate::name!("diplomatic_service")
        }
    }

    /// `declarer` chose a war of this kind on a major civilization. The two
    /// logged attacks of Cyrus on a city-state earned nothing.
    pub(super) fn leader_declared_war(&mut self, declarer: usize, casus_belli: &str) {
        let wanted = match self.war_leader(declarer) {
            Some(WarLeader::Cyrus) => "surprise_war",
            Some(WarLeader::Chandragupta) => "territorial_war",
            Some(WarLeader::Robert) => "liberation_war",
            Some(WarLeader::Curtin) | None => return,
        };
        if casus_belli == wanted {
            self.start_leader_war_turns(declarer);
        }
    }

    /// A civilization declared war on `pid`: as its target, or for an ally that
    /// `pid` attacked. A ruleset that pays Curtin nothing for it starts no
    /// turns, so the ones that run are always worth the amount below.
    pub(super) fn leader_war_received(&mut self, pid: usize) {
        if self.war_leader(pid) == Some(WarLeader::Curtin)
            && self
                .rules
                .abilities
                .trait_citadelcivilization_defensive_production
                > 0.0
        {
            self.start_leader_war_turns(pid);
        }
    }

    pub(super) fn leader_freed_a_city(&mut self, pid: usize) {
        if self.war_leader(pid) == Some(WarLeader::Curtin) {
            self.start_leader_war_turns(pid);
        }
    }

    /// Another ten turns do not add to the ones that run, they only end later.
    fn start_leader_war_turns(&mut self, pid: usize) {
        let turn = i64::from(self.turn);
        let running = self.leader_war_turns(pid).is_some();
        let counters = &mut self.players[pid].counters;
        if !running {
            counters.insert(SINCE.to_string(), turn);
        }
        counters.insert(UNTIL.to_string(), turn + TURNS_ACTIVE);
    }

    /// The turn they were earned on, while they run.
    #[inline]
    pub(super) fn leader_war_turns(&self, pid: usize) -> Option<i64> {
        let counters = &self.players[pid].counters;
        if !counters.has_leader_war() {
            return None;
        }
        let turn = i64::from(self.turn);
        (*counters.get(UNTIL)? >= turn).then(|| counters.get(SINCE).copied().unwrap_or(turn))
    }

    /// Movement for every unit, ships, Traders and Spies among them. It comes
    /// with the next turn's allowance, not in the turn of the declaration.
    #[inline]
    pub(super) fn leader_war_movement(&self, pid: usize) -> f64 {
        match self.leader_war_turns(pid) {
            Some(since) if since < i64::from(self.turn) => match self.war_leader(pid) {
                Some(WarLeader::Curtin) => 0.0,
                Some(WarLeader::Cyrus) => self.rules.abilities.trait_fallbabylon_surprise_movement,
                _ => MOVEMENT,
            },
            _ => 0.0,
        }
    }

    pub(super) fn leader_war_production_pct(&self, pid: usize) -> f64 {
        if self.leader_war_turns(pid).is_none() {
            return 0.0;
        }
        match self.war_leader(pid) {
            Some(WarLeader::Robert) => PRODUCTION_PCT,
            Some(WarLeader::Curtin) => {
                self.rules
                    .abilities
                    .trait_citadelcivilization_liberation_production_xp2
            }
            _ => 0.0,
        }
    }

    /// What Cyrus's units have for an attack, on a unit or a district.
    #[inline]
    pub(super) fn cyrus_attack_strength(&self, pid: usize) -> f64 {
        let strength = self.rules.abilities.trait_fallbabylon_combat_bonus;
        if strength > 0.0 && self.war_leader(pid) == Some(WarLeader::Cyrus) {
            strength
        } else {
            0.0
        }
    }

    #[inline]
    pub(super) fn leader_war_strength(&self, pid: usize) -> f64 {
        if self.leader_war_turns(pid).is_some()
            && self.war_leader(pid) == Some(WarLeader::Chandragupta)
        {
            STRENGTH
        } else {
            0.0
        }
    }
}

#[cfg(test)]
mod tests;
