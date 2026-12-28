//! Bolívar's Comandante Generals, `TRAIT_LEADER_COMANDANTE_GENERAL_GUARANTEE_*`.
//!
//! One joins Gran Colombia on the first turn of every world era from the
//! Classical on: ten there are, in no order, and none comes twice. He is a unit
//! like a Great General ([`super::great_commanders::field`]) and appears where
//! one would. Until he retires every land unit of his player's within 2 tiles
//! has 5 Strength more, of whatever era. His deed reaches 2 tiles as well: of 31
//! soldiers two tiles from Mariño or Páez when he retired, 29 fought with his
//! bonus afterwards. On a live board the host brings him, and the bridge plays
//! him.
//!
//! What one leaves with a unit stays with it: three bits of
//! [`Unit::wonder_lore`], which `game/wonder_visits.rs` shares.
//!
//! `docs/FIDELITY.md`, "What Kupe, Bolívar and Laurier were never given".

use super::*;

#[cfg(test)]
mod tests;

/// `ABILITY_COMMANDANTE_UNIT_STRENGTH_BUFF`.
const PIAR: u16 = 1 << 5;
/// `ABILITY_COMMANDANTE_CAVALRY_BUFF` and `_MELEE_ANTICAV_BUFF`. No unit is of
/// a class for both.
const COMRADE: u16 = 1 << 6;
/// `ABILITY_COMMANDANTE_UNIT_STR_VS_DISTRICTS`.
const MONTILLA: u16 = 1 << 7;
/// Those that count whatever the unit fights.
pub(super) const ANYWHERE: u16 = PIAR | COMRADE;

const PIAR_STRENGTH: f64 = 7.0;
const COMRADE_STRENGTH: f64 = 4.0;
const MONTILLA_STRENGTH: f64 = 4.0;
/// `GREAT_PERSON_INDIVIDUAL_RIBAS_DAMAGE_NEARBY_UNITS`.
const RIBAS_DAMAGE: i32 = 30;
/// `UnitCostPercent` 50 of the unit's Gold price, which is four times its
/// Production: 40 for a Warrior and 180 for a Crossbowman on Online.
const MACGREGOR_GOLD_PER_PRODUCTION: f64 = 2.0;

/// How far a deed and his leadership reach.
const REACH: i32 = 2;

/// `player.counters`, by [`Deed::name`], for everyone who has joined.
const COUNTER: &str = "comandante_general:";

pub(super) const KIND: &str = "comandante_general";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Deed {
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
    /// His key in [`crate::great_person_words::COMANDANTES`].
    fn id(self) -> &'static str {
        match self {
            Self::Marino => "santiago_marino",
            Self::Macgregor => "gregor_macgregor",
            Self::Montilla => "mariano_montilla",
            Self::Narino => "antonio_narino",
            Self::Paez => "jose_antonio_paez",
            Self::Piar => "manuel_piar",
            Self::Ribas => "jose_felix_ribas",
            Self::Santander => "francisco_de_paula_santander",
            Self::Sucre => "antonio_jose_de_sucre",
            Self::Urdaneta => "rafael_urdaneta",
        }
    }

    pub(super) fn of(person: Name) -> Option<Self> {
        DEEDS.into_iter().find(|deed| person == *deed.id())
    }

    pub(super) fn name(self) -> String {
        crate::pedia::title(self.id())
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
        self.players[pid].counters.insert(deed.counter(), 1);
        let at = self.commander_station(pid, KIND);
        if let Some(at) = at {
            let person = Name::new(deed.id());
            self.put_a_commander_on_the_map(pid, KIND, at, Leads::EveryLandUnit, person, 1);
        }
        self.note(
            pid,
            "People",
            format!("Comandante General {} joined", deed.name()),
            at,
        );
    }

    #[cfg(test)]
    pub(crate) fn a_comandante_for_a_test(&mut self, id: &str, at: Pos) -> u32 {
        let leads = Leads::EveryLandUnit;
        self.put_a_commander_on_the_map(0, KIND, at, leads, Name::new(id), 1);
        self.great_commanders.last().unwrap().unit.unwrap()
    }

    fn has_domain(&self, unit: &Unit, domain: Option<&str>) -> bool {
        self.rules.units[unit.kind].domain.as_deref() == domain
    }

    /// `CLASS_ALL_COMBAT_UNITS` of `DOMAIN_LAND`.
    fn fights_on_land(&self, unit: &Unit) -> bool {
        self.has_domain(unit, None) && self.rules.units[unit.kind].class == "military"
    }

    /// The units of `pid`'s within reach of `at` that `deed` is for.
    fn within_reach(&self, pid: usize, deed: Deed, at: Pos) -> Vec<u32> {
        let wanted = |unit: &Unit| {
            let class = self.rules.units[unit.kind].promotion_class.as_str();
            match deed {
                Deed::Paez => is_cavalry(class),
                Deed::Marino => is_foot(class),
                _ => self.fights_on_land(unit),
            }
        };
        self.units.with_owner_ids(pid, |units| {
            units
                .iter()
                .copied()
                .filter(|unit| {
                    let unit = &self.units[unit];
                    self.wdist(unit.pos, at) <= REACH && wanted(unit)
                })
                .collect()
        })
    }

    /// The soldier on `at` whom MacGregor or Piar can do his deed for.
    fn pupil(&self, pid: usize, deed: Deed, at: Pos) -> Option<u32> {
        self.unit_ids_at(at).iter().copied().find(|id| {
            let unit = &self.units[id];
            unit.owner == pid
                && self.fights_on_land(unit)
                && (deed != Deed::Macgregor || self.has_a_promotion_to_earn(*id))
        })
    }

    fn enemies_within_reach(&self, pid: usize, at: Pos) -> Vec<u32> {
        self.wdisk(at, REACH)
            .into_iter()
            .flat_map(|pos| self.units_at(pos))
            .filter(|unit| {
                let owner = self.units[unit].owner;
                owner != pid && self.is_at_war(pid, owner)
            })
            .collect()
    }

    /// The `ActionRequires` columns of the ten.
    pub(super) fn comandante_retires_at(&self, pid: usize, deed: Deed, at: Pos) -> bool {
        match deed {
            Deed::Santander | Deed::Narino => true,
            Deed::Sucre => !self
                .unit_ids_at(at)
                .iter()
                .any(|unit| self.rules.units[self.units[unit].kind].class == "military"),
            Deed::Macgregor | Deed::Piar => self.pupil(pid, deed, at).is_some(),
            Deed::Marino | Deed::Paez | Deed::Montilla | Deed::Urdaneta => {
                !self.within_reach(pid, deed, at).is_empty()
            }
            Deed::Ribas => self
                .enemies_within_reach(pid, at)
                .iter()
                .any(|unit| self.rules.units[self.units[unit].kind].class == "military"),
        }
    }

    /// The one of `places` where `deed` is worth the most.
    pub(super) fn best_comandante_place(
        &self,
        pid: usize,
        deed: Deed,
        places: &[Pos],
    ) -> Option<Pos> {
        let strength = |unit: u32| {
            let unit = &self.units[&unit];
            let spec = &self.rules.units[unit.kind];
            (spec.strength.max(spec.ranged_strength) + self.unit_formation_bonus(unit)).round()
                as i64
        };
        let worth = |at: Pos| match deed {
            Deed::Santander | Deed::Narino | Deed::Sucre => 0,
            Deed::Macgregor | Deed::Piar => self.pupil(pid, deed, at).map_or(0, strength),
            Deed::Ribas => self.enemies_within_reach(pid, at).len() as i64,
            Deed::Urdaneta => {
                let spent = |unit: &&u32| self.units[*unit].moves_left <= 0.0;
                self.within_reach(pid, deed, at)
                    .iter()
                    .filter(spent)
                    .count() as i64
            }
            Deed::Marino | Deed::Paez | Deed::Montilla => {
                self.within_reach(pid, deed, at).len() as i64
            }
        };
        places
            .iter()
            .map(|&at| (worth(at), Reverse(at)))
            .max()
            .filter(|(worth, _)| *worth > 0)
            .map(|(_, Reverse(at))| at)
    }

    /// Do `deed` at `at`, where it may be done.
    pub(super) fn comandante_acts(&mut self, pid: usize, deed: Deed, at: Pos) {
        match deed {
            Deed::Santander => self.add_to_counter(pid, "district_governor_titles"),
            Deed::Narino => {
                // `SINGLE_CITY_GRANT_UNIT_IN_NEAREST_CITY`.
                let nearest = self
                    .player_city_ids(pid)
                    .into_iter()
                    .min_by_key(|city| (self.wdist(self.cities[city].pos, at), *city));
                if let Some(city) = nearest {
                    self.place_new_unit("trader", pid, self.cities[&city].pos);
                }
                self.add_to_counter(pid, "great_person_trade_capacity");
            }
            Deed::Sucre => {
                if let Some(raised) = self.grant_strongest(pid, at, is_land_class) {
                    self.units.get_mut(&raised).unwrap().free_upkeep = true;
                    self.earn_next_promotion(raised);
                }
            }
            Deed::Macgregor => {
                if let Some(unit) = self.pupil(pid, deed, at) {
                    let price = self.rules.units[self.units[&unit].kind].cost;
                    self.earn_next_promotion(unit);
                    self.players[pid].gold +=
                        self.game_speed.scale(price) * MACGREGOR_GOLD_PER_PRODUCTION;
                }
            }
            Deed::Piar => {
                if let Some(unit) = self.pupil(pid, deed, at) {
                    self.units.get_mut(&unit).unwrap().wonder_lore |= PIAR;
                }
            }
            Deed::Marino | Deed::Paez => self.teach(pid, deed, COMRADE, at),
            Deed::Montilla => self.teach(pid, deed, MONTILLA, at),
            Deed::Ribas => {
                for id in self.enemies_within_reach(pid, at) {
                    let unit = self.units.get_mut(&id).unwrap();
                    unit.hp -= RIBAS_DAMAGE;
                    if unit.hp <= 0 {
                        self.remove_unit(id);
                    }
                }
            }
            Deed::Urdaneta => self.have_them_move_again(pid, at),
        }
        // `COMMANDANTE_HEAL_LLANERO_ON_RETIRE`, whoever retires.
        for id in self.within_reach(pid, Deed::Paez, at) {
            if self.units[&id].kind == "llanero" {
                self.units.get_mut(&id).unwrap().hp = 100;
            }
        }
    }

    fn add_to_counter(&mut self, pid: usize, counter: &str) {
        *self.players[pid]
            .counters
            .entry(counter.to_string())
            .or_insert(0) += 1;
    }

    fn teach(&mut self, pid: usize, deed: Deed, lore: u16, at: Pos) {
        for id in self.within_reach(pid, deed, at) {
            self.units.get_mut(&id).unwrap().wonder_lore |= lore;
        }
    }

    /// `PLAYER_UNITS_RESET_MOVES` on every unit of `DOMAIN_LAND` within reach.
    /// Builders, Settlers and Traders moved again too in the logged games, and
    /// everybody had their whole Movement back.
    fn have_them_move_again(&mut self, pid: usize, at: Pos) {
        let near: Vec<u32> = self
            .player_unit_ids(pid)
            .into_iter()
            .filter(|unit| {
                let unit = &self.units[unit];
                self.has_domain(unit, None) && self.wdist(unit.pos, at) <= REACH
            })
            .collect();
        for id in near {
            let (moves, attacks) = (self.unit_max_moves(id), self.unit_max_attacks(id));
            let unit = self.units.get_mut(&id).unwrap();
            unit.moves_left = unit.moves_left.max(moves);
            unit.attacks_left = attacks;
            unit.acted = false;
            unit.zoc_stopped = false;
        }
    }

    /// What Piar, Páez or Mariño left with `u`, whatever it fights.
    pub(super) fn comandante_strength(u: &Unit) -> f64 {
        let has = |bit: u16, strength: f64| {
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
