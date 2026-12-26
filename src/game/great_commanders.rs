//! The generals and admirals standing on a live board.
//!
//! In the host a Great General is a unit, and gives +5 Combat Strength to its
//! owner's land units within two tiles; a Great Admiral does it for ships. Each
//! helps the units of its own era and the next (`AOE_CLASSICAL_REQUIREMENTS`
//! names Classical and Medieval). Gran Colombia's Comandante Generals help land
//! units of every era, and their +5 is another ability, so it adds to a
//! General's; two Generals are one +5.
//!
//! In a simulated game all three are units too (`field.rs`), and the list is kept in
//! step with them. On a live board the control mod saw them, and they are no
//! units of the board. Theirs were the commonest bonus missing on both sides of
//! a logged blow (`docs/FIDELITY.md`, "Generals and Admirals").

use super::*;

pub(super) mod field;

/// Whom a commander helps.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Leads {
    /// Great General: land units of this era and the next.
    Land(usize),
    /// Great Admiral: ships of this era and the next.
    Sea(usize),
    /// Comandante General: every land unit.
    EveryLandUnit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GreatCommander {
    pub owner: usize,
    pub pos: Pos,
    pub leads: Leads,
    /// The unit he is and who he is. A live board has neither.
    #[serde(default)]
    pub unit: Option<u32>,
    #[serde(default)]
    pub person: Option<Name>,
}

const AURA_RANGE: i32 = 2;
const AURA_STRENGTH: f64 = 5.0;
const AURA_MOVEMENT: f64 = 1.0;

impl Game {
    /// What `u` has from the commanders of its owner beside it.
    #[inline]
    pub(super) fn commander_strength(&self, u: &Unit) -> f64 {
        if self.great_commanders.is_empty() {
            return 0.0;
        }
        let (great, comandante) = self.commanders_of(u);
        AURA_STRENGTH * f64::from(u8::from(great.is_some()) + u8::from(comandante))
    }

    /// `ABILITY_GREAT_GENERAL_MOVEMENT` and `ABILITY_GREAT_ADMIRAL_MOVEMENT`. A
    /// Comandante has none to give: 654 logged Archers near one moved as far as
    /// 559 others.
    ///
    /// It counts in the unit's allowance, and so from the start of a turn it
    /// begins beside him: of 240 logged units that came to a General in the
    /// middle of a turn none could go a step farther in it. A General himself
    /// has what Military Organization adds
    /// (`MILITARYORGANIZATION_GREATGENERAL_MOVEMENT`).
    #[inline]
    pub(super) fn commander_movement(&self, u: &Unit) -> f64 {
        if self.great_commanders.is_empty() {
            0.0
        } else if u.kind == "great_general" {
            self.policy_effect(u.owner, crate::name!("great_general_movement"))
        } else if self.commanders_of(u).0.is_some() {
            AURA_MOVEMENT
        } else {
            0.0
        }
    }

    /// The first General or Admiral who helps `u`, and whether a Comandante
    /// does. The person's own unit is of no era: a General whom no card or
    /// Supply Convoy helped could move 4 on 217 of 227 logged turns.
    #[cold]
    #[inline(never)]
    fn commanders_of(&self, u: &Unit) -> (Option<GreatCommander>, bool) {
        // `ABILITY_GREAT_GENERAL_STRENGTH` and the Comandante's have every land
        // class but the robot's.
        if u.kind == "giant_death_robot" {
            return (None, false);
        }
        let domain = self.rules.units[u.kind].domain.as_deref();
        let of_era = |era: usize| {
            let unit = self.unit_era(u.kind.as_str());
            unit == era || unit == era + 1
        };
        let (mut great, mut comandante) = (None, false);
        for commander in self.great_commanders.iter() {
            if commander.owner != u.owner || self.wdist(commander.pos, u.pos) > AURA_RANGE {
                continue;
            }
            let helps = match commander.leads {
                Leads::Land(era) => domain.is_none() && of_era(era),
                Leads::Sea(era) => domain == Some("sea") && of_era(era),
                Leads::EveryLandUnit => {
                    comandante |= domain.is_none();
                    false
                }
            };
            if helps && great.is_none() {
                great = Some(*commander);
            }
        }
        (great, comandante)
    }

    /// A unit of `attacker`'s has killed another: the first time one of its
    /// owner's Generals or Admirals helped it to, that is a Historic Moment.
    pub(super) fn note_great_person_assisted_kill(&mut self, pid: usize, attacker: &Unit) {
        if self.great_commanders.is_empty() || self.rules.units[attacker.kind].class != "military" {
            return;
        }
        let Some((person, sea)) = self.commanders_of(attacker).0.and_then(|commander| {
            Some((commander.person?, matches!(commander.leads, Leads::Sea(_))))
        }) else {
            return;
        };
        let moment = if sea {
            "MOMENT_UNIT_KILLED_ASSISTED_BY_ADMIRAL"
        } else {
            "MOMENT_UNIT_KILLED_ASSISTED_BY_GENERAL"
        };
        self.first_historic_moment(pid, &format!("assisted_kill:{person}"), Some(moment), None);
    }
}

#[cfg(test)]
mod tests;
