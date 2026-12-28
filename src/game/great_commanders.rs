//! The generals and admirals standing on a live board.
//!
//! In the host a Great General is a unit, and gives +5 Combat Strength to its
//! owner's land units within two tiles; a Great Admiral does it for ships. Each
//! helps the units of its own era and the next (`AOE_CLASSICAL_REQUIREMENTS`
//! names Classical and Medieval). BBG also grants Modern commanders an
//! Information-era reach and lets every General lead Warrior Monks and
//! Nihangs. Gran Colombia's Comandante Generals help land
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
    /// Great General of this era, leading land units.
    Land(usize),
    /// Great Admiral of this era, leading ships.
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

    /// [`Self::commander_movement`] of a unit and of the one linked to it, if any.
    #[inline]
    pub(super) fn commanded_movement(&self, u: &Unit, peer: Option<&Arc<Unit>>) -> [f64; 2] {
        if self.great_commanders.is_empty() {
            return [0.0; 2];
        }
        let peer = peer.map_or(0.0, |peer| self.commander_movement(peer));
        [self.commander_movement(u), peer]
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
        let spec = &self.rules.units[u.kind];
        let domain = spec.domain.as_deref();
        let league = self.base_ruleset.uses_bbg();
        let of_era = |era: usize| {
            const MODERN: usize = 5;
            const INFORMATION: usize = 7;
            if league {
                // Both abilities require a tagged combat class. In particular,
                // a Mobile SAM is Information era but has only support tags.
                if spec.class != "military" {
                    return false;
                }
                // The seven AOE era sets, Classical through Information,
                // accept these two classes independently of their unlock.
                if (1..=INFORMATION).contains(&era)
                    && matches!(u.kind.as_str(), "warrior_monk" | "nihang")
                {
                    return true;
                }
            }
            // AOE_MODERN_REQUIREMENTS is shared by land and sea.
            let unit = self.unit_era(u.kind.as_str());
            unit == era || unit == era + 1 || (league && era == MODERN && unit == INFORMATION)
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

    /// A soldier of `pid`'s has killed another with the help of a General, a Comandante or an
    /// Admiral. The nearest of them without such a kill yet has a Historic Moment for it.
    /// Whether one had.
    pub(super) fn note_great_person_assisted_kill(&mut self, pid: usize, attacker: &Unit) -> bool {
        if self.great_commanders.is_empty() {
            return false;
        }
        let (great, comandante) = self.commanders_of(attacker);
        let nearest = (self.great_commanders.iter())
            .filter(|commander| {
                commander.owner == attacker.owner
                    && match commander.leads {
                        Leads::EveryLandUnit => comandante,
                        leads => great.is_some_and(|great| {
                            std::mem::discriminant(&great.leads) == std::mem::discriminant(&leads)
                        }),
                    }
            })
            .filter_map(|commander| {
                let key = format!("assisted_kill:{}", commander.person?);
                let paid = format!("historic_moment:{key}");
                let distance = self.wdist(commander.pos, attacker.pos);
                (distance <= AURA_RANGE && !self.players[pid].counters.contains_key(&paid))
                    .then_some((distance, matches!(commander.leads, Leads::Sea(_)), key))
            })
            .min_by_key(|(distance, ..)| *distance);
        let Some((_, sea, key)) = nearest else {
            return false;
        };
        let moment = if sea {
            "MOMENT_UNIT_KILLED_ASSISTED_BY_ADMIRAL"
        } else {
            "MOMENT_UNIT_KILLED_ASSISTED_BY_GENERAL"
        };
        self.first_historic_moment(pid, &key, Some(moment), None);
        true
    }
}

#[cfg(test)]
mod tests;
