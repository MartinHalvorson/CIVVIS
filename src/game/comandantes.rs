//! Bolívar's Comandante Generals, `TRAIT_LEADER_COMANDANTE_GENERAL_GUARANTEE_*`.
//!
//! One joins Gran Colombia in its capital on the first turn of every world era
//! from the Classical on: ten there are, in no order, and none comes twice. In
//! the host he stands on the map until he retires. The engine keeps no unit for
//! a Great Person ([`super::great_commanders`]), so here he retires as soon as
//! there is somebody his deed is for, and waits until then. On a live board
//! the host brings him, and the bridge plays him.
//!
//! What one leaves with a unit stays with it: three bits of
//! [`Unit::wonder_lore`], which `game/wonder_visits.rs` shares.
//!
//! `docs/FIDELITY.md`, "What Kupe, Bolívar and Laurier were never given".

use super::*;

#[cfg(test)]
mod tests;

/// `ABILITY_COMMANDANTE_UNIT_STRENGTH_BUFF`.
const PIAR: u8 = 1 << 5;
/// `ABILITY_COMMANDANTE_CAVALRY_BUFF` and `_MELEE_ANTICAV_BUFF`. No unit is of
/// a class for both.
const COMRADE: u8 = 1 << 6;
/// `ABILITY_COMMANDANTE_UNIT_STR_VS_DISTRICTS`.
const MONTILLA: u8 = 1 << 7;
/// Those that count whatever the unit fights.
pub(super) const ANYWHERE: u8 = PIAR | COMRADE;

const PIAR_STRENGTH: f64 = 7.0;
const COMRADE_STRENGTH: f64 = 4.0;
const MONTILLA_STRENGTH: f64 = 4.0;
/// `GREAT_PERSON_INDIVIDUAL_RIBAS_DAMAGE_NEARBY_UNITS`.
const RIBAS_DAMAGE: i32 = 30;
/// `UnitCostPercent` 50 of the unit's Gold price, which is four times its
/// Production: 40 for a Warrior and 180 for a Crossbowman on Online.
const MACGREGOR_GOLD_PER_PRODUCTION: f64 = 2.0;

/// `player.counters`, by [`Deed::name`]: 1 while he waits, 2 when he retired.
const COUNTER: &str = "comandante_general:";
const WAITS: i64 = 1;
const RETIRED: i64 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Deed {
    Marino,
    Macgregor,
    Montilla,
    Narino,
    Paez,
    Piar,
    Ribas,
    Santander,
    Sucre,
    Urdaneta,
}

const DEEDS: [Deed; 10] = [
    Deed::Marino,
    Deed::Macgregor,
    Deed::Montilla,
    Deed::Narino,
    Deed::Paez,
    Deed::Piar,
    Deed::Ribas,
    Deed::Santander,
    Deed::Sucre,
    Deed::Urdaneta,
];

impl Deed {
    fn name(self) -> &'static str {
        match self {
            Self::Marino => "Santiago Mariño",
            Self::Macgregor => "Gregor MacGregor",
            Self::Montilla => "Mariano Montilla",
            Self::Narino => "Antonio Nariño",
            Self::Paez => "José Antonio Páez",
            Self::Piar => "Manuel Piar",
            Self::Ribas => "José Félix Ribas",
            Self::Santander => "Francisco de Paula Santander",
            Self::Sucre => "Antonio José de Sucre",
            Self::Urdaneta => "Rafael Urdaneta",
        }
    }

    fn counter(self) -> String {
        format!("{COUNTER}{}", self.name())
    }
}

/// The classes that fight on land with Strength of their own.
fn is_land_class(class: &str) -> bool {
    is_cavalry(class) || is_foot(class) || matches!(class, "ranged" | "siege")
}

fn is_cavalry(class: &str) -> bool {
    matches!(class, "light_cavalry" | "heavy_cavalry")
}

fn is_foot(class: &str) -> bool {
    matches!(class, "melee" | "anti_cavalry")
}

impl Game {
    fn has_comandantes(&self, pid: usize) -> bool {
        self.led_by_default(pid, "Gran Colombia", "LEADER_SIMON_BOLIVAR")
            && !self.host_gives_to(pid)
    }

    /// The world has just entered an era.
    pub(super) fn a_comandante_joins(&mut self, pid: usize) {
        if !self.players[pid].alive || !self.has_comandantes(pid) {
            return;
        }
        let counters = &self.players[pid].counters;
        let left: Vec<Deed> = DEEDS
            .into_iter()
            .filter(|deed| !counters.contains_key(&deed.counter()))
            .collect();
        if left.is_empty() {
            return;
        }
        let deed = left[self.rng.below(left.len())];
        self.players[pid].counters.insert(deed.counter(), WAITS);
        self.note(
            pid,
            "People",
            format!("Comandante General {} joined", deed.name()),
            self.home_capital(pid).map(|city| city.pos),
        );
    }

    /// Everyone still waiting who has somebody to retire for by now.
    pub(super) fn comandantes_retire(&mut self, pid: usize) {
        if !self.has_comandantes(pid) {
            return;
        }
        for deed in DEEDS {
            let counter = deed.counter();
            if self.players[pid].counters.get(&counter) != Some(&WAITS) {
                continue;
            }
            if let Some(at) = self.comandante_acts(pid, deed) {
                self.players[pid].counters.insert(counter, RETIRED);
                self.heal_llaneros_beside(pid, at);
            }
        }
    }

    /// Where `deed` was done, or `None` while there is nobody it is for.
    fn comandante_acts(&mut self, pid: usize, deed: Deed) -> Option<Pos> {
        let home = self.home_capital(pid).map(|city| city.pos);
        match deed {
            Deed::Santander => {
                self.add_to_counter(pid, "district_governor_titles");
                home
            }
            Deed::Narino => {
                self.place_new_unit("trader", pid, home?)?;
                self.add_to_counter(pid, "great_person_trade_capacity");
                home
            }
            Deed::Sucre => {
                let raised = self.grant_strongest(pid, home?, is_land_class)?;
                self.units.get_mut(&raised).unwrap().free_upkeep = true;
                self.earn_next_promotion(raised);
                Some(self.units[&raised].pos)
            }
            Deed::Macgregor => {
                let unit = self.best_soldier(pid, 0)?;
                let price = self.rules.units[self.units[&unit].kind].cost;
                self.earn_next_promotion(unit);
                self.players[pid].gold +=
                    self.game_speed.scale(price) * MACGREGOR_GOLD_PER_PRODUCTION;
                Some(self.units[&unit].pos)
            }
            Deed::Piar => {
                let unit = self.best_soldier(pid, PIAR)?;
                let unit = self.units.get_mut(&unit).unwrap();
                unit.wonder_lore |= PIAR;
                Some(unit.pos)
            }
            Deed::Marino => self.teach_the_troops(pid, COMRADE, is_foot),
            Deed::Paez => self.teach_the_troops(pid, COMRADE, is_cavalry),
            Deed::Montilla => self.teach_the_troops(pid, MONTILLA, is_land_class),
            Deed::Ribas => self.strike_the_enemies_beside(pid),
            // He has everybody beside him move again, in the turn they have
            // moved in. A person without a unit is never there for that.
            Deed::Urdaneta => home,
        }
    }

    fn add_to_counter(&mut self, pid: usize, counter: &str) {
        *self.players[pid]
            .counters
            .entry(counter.to_string())
            .or_insert(0) += 1;
    }

    /// The land units `pid` can send a Comandante to.
    fn soldiers(&self, pid: usize) -> Vec<u32> {
        self.units.with_owner_ids(pid, |units| {
            units
                .iter()
                .copied()
                .filter(|unit| {
                    let unit = &self.units[unit];
                    is_land_class(&self.rules.units[unit.kind].promotion_class)
                        && !self.is_embarked(unit)
                })
                .collect()
        })
    }

    /// The strongest of them that has none of `lore` yet.
    fn best_soldier(&self, pid: usize, lore: u8) -> Option<u32> {
        self.soldiers(pid)
            .into_iter()
            .filter(|unit| self.units[unit].wonder_lore & lore == 0)
            .max_by_key(|&id| {
                let unit = &self.units[&id];
                let spec = &self.rules.units[unit.kind];
                let strength = spec.strength.max(spec.ranged_strength);
                (
                    (strength + self.unit_formation_bonus(unit)).round() as i64,
                    Reverse(id),
                )
            })
    }

    /// He goes to the unit with the most of `wanted` on its tile and beside it.
    fn teach_the_troops(&mut self, pid: usize, lore: u8, wanted: fn(&str) -> bool) -> Option<Pos> {
        let taught: Vec<(u32, Pos)> = self
            .soldiers(pid)
            .into_iter()
            .map(|id| (id, &self.units[&id]))
            .filter(|(_, unit)| wanted(&self.rules.units[unit.kind].promotion_class))
            .map(|(id, unit)| (id, unit.pos))
            .collect();
        let beside = |at: Pos| -> Vec<u32> {
            taught
                .iter()
                .filter(|(_, pos)| self.wdist(at, *pos) <= 1)
                .map(|(id, _)| *id)
                .collect()
        };
        let (_, _, at) = taught
            .iter()
            .map(|&(id, pos)| (beside(pos).len(), Reverse(id), pos))
            .max()?;
        for id in beside(at) {
            self.units.get_mut(&id).unwrap().wonder_lore |= lore;
        }
        Some(at)
    }

    /// He goes to the soldier with the most enemies beside.
    fn strike_the_enemies_beside(&mut self, pid: usize) -> Option<Pos> {
        let (_, _, at, struck) = self
            .soldiers(pid)
            .into_iter()
            .map(|id| {
                let at = self.units[&id].pos;
                let struck: Vec<u32> = self
                    .wdisk(at, 1)
                    .into_iter()
                    .flat_map(|pos| self.units_at(pos))
                    .filter(|unit| {
                        let owner = self.units[unit].owner;
                        owner != pid && self.is_at_war(pid, owner)
                    })
                    .collect();
                (struck.len(), Reverse(id), at, struck)
            })
            .max()
            .filter(|(enemies, ..)| *enemies > 0)?;
        for id in struck {
            let unit = self.units.get_mut(&id).unwrap();
            unit.hp -= RIBAS_DAMAGE;
            if unit.hp <= 0 {
                self.remove_unit(id);
            }
        }
        Some(at)
    }

    /// `COMMANDANTE_HEAL_LLANERO_ON_RETIRE`, whoever retires.
    fn heal_llaneros_beside(&mut self, pid: usize, at: Pos) {
        for id in self.soldiers(pid) {
            let unit = &self.units[&id];
            if unit.kind == crate::name!("llanero") && self.wdist(unit.pos, at) <= 1 {
                self.units.get_mut(&id).unwrap().hp = 100;
            }
        }
    }

    /// What Piar, Páez or Mariño left with `u`, whatever it fights.
    pub(super) fn comandante_strength(u: &Unit) -> f64 {
        let has = |bit: u8, strength: f64| {
            if u.wonder_lore & bit != 0 {
                strength
            } else {
                0.0
            }
        };
        has(PIAR, PIAR_STRENGTH) + has(COMRADE, COMRADE_STRENGTH)
    }

    /// What Montilla left with `u` against a city or an Encampment.
    #[inline]
    pub(super) fn montilla_strength(u: &Unit) -> f64 {
        if u.wonder_lore & MONTILLA != 0 {
            MONTILLA_STRENGTH
        } else {
            0.0
        }
    }
}
