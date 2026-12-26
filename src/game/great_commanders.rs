//! The generals and admirals standing on a live board.
//!
//! In the host a Great General is a unit, and gives +5 Combat Strength to its
//! owner's land units within two tiles; a Great Admiral does it for ships. Each
//! helps the units of its own era and the next (`AOE_CLASSICAL_REQUIREMENTS`
//! names Classical and Medieval). Gran Colombia's Comandante Generals help land
//! units of every era, and their +5 is another ability, so it adds to a
//! General's; two Generals are one +5.
//!
//! The engine uses a Great Person the turn it is recruited and keeps no unit,
//! so only a live board has any here, as the control mod saw them. Theirs were
//! the commonest bonus missing on both sides of a logged blow
//! (`docs/FIDELITY.md`, "Generals and Admirals").

use super::*;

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
}

const AURA_RANGE: i32 = 2;
const AURA_STRENGTH: f64 = 5.0;

impl Game {
    /// What `u` has from the commanders of its owner beside it.
    #[inline]
    pub(super) fn commander_strength(&self, u: &Unit) -> f64 {
        if self.great_commanders.is_empty() {
            0.0
        } else {
            self.commander_strength_of(u)
        }
    }

    #[cold]
    #[inline(never)]
    fn commander_strength_of(&self, u: &Unit) -> f64 {
        // `ABILITY_GREAT_GENERAL_STRENGTH` and the Comandante's have every land
        // class but the robot's.
        if u.kind == "giant_death_robot" {
            return 0.0;
        }
        let domain = self.rules.units[u.kind].domain.as_deref();
        let of_era = |era: usize| {
            let unit = self.unit_era(u.kind.as_str());
            unit == era || unit == era + 1
        };
        let (mut great, mut comandante) = (false, false);
        for commander in self.great_commanders.iter() {
            if commander.owner != u.owner || self.wdist(commander.pos, u.pos) > AURA_RANGE {
                continue;
            }
            match commander.leads {
                Leads::Land(era) => great |= domain.is_none() && of_era(era),
                Leads::Sea(era) => great |= domain == Some("sea") && of_era(era),
                Leads::EveryLandUnit => comandante |= domain.is_none(),
            }
        }
        AURA_STRENGTH * f64::from(u8::from(great) + u8::from(comandante))
    }
}

#[cfg(test)]
mod tests;
