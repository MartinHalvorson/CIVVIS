//! What a unique unit fights with beside its numbers.
//!
//! Each row of [`UnitAbility`] is one shipped `UnitAbilities` row whose
//! modifiers are `ADJUST_PLAYER_STRENGTH_MODIFIER` or one of its counting
//! relatives. The parts of an exchange that read them:
//!
//! - [`Game::ability_strength`]: whatever the unit fights and wherever;
//! - [`Game::ability_ground_strength`]: by the tile under attack, for the
//!   attacker too, as [`Game::ground_strength`] says of every plot requirement;
//! - [`Game::ability_matchup`]: by the unit it faces;
//! - [`Game::ability_against_district`]: striking a city or an Encampment;
//! - [`Game::ability_struck_in_melee`]: defending against a melee blow.
//!
//! Together they count each modifier once in any exchange. The abilities that
//! are only a number (experience, Flanking, a free promotion) are `effects` in
//! `data/units.json`. `docs/FIDELITY.md`, "What unique units fight with", has
//! the shipped modifier behind each.
//!
//! A unit with no row pays one table read ([`UnitPowerTable::ability_of`]).

use super::great_commanders::Leads;
use super::*;

/// One unit type has one row at most.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::game) enum UnitAbility {
    Berserker,
    BlackArmy,
    Carolean,
    Conquistador,
    Cossack,
    DeZevenProvincien,
    Digger,
    Dromon,
    Gaesatae,
    GardeImperiale,
    Hetairoi,
    Highlander,
    Hulche,
    Huszar,
    Hypaspist,
    Jong,
    Khevsureti,
    Llanero,
    MalonRaider,
    Mountie,
    Mustang,
    Redcoat,
    RoughRider,
    SabumKibittum,
    UBoat,
}

impl UnitAbility {
    pub(in crate::game) fn of_kind(kind: &str) -> Option<Self> {
        Some(match kind {
            "berserker" => Self::Berserker,
            "black_army" => Self::BlackArmy,
            "carolean" => Self::Carolean,
            "conquistador" => Self::Conquistador,
            "cossack" => Self::Cossack,
            "de_zeven_provincien" => Self::DeZevenProvincien,
            "digger" => Self::Digger,
            "dromon" => Self::Dromon,
            "gaesatae" => Self::Gaesatae,
            "garde_imperiale" => Self::GardeImperiale,
            "hetairoi" => Self::Hetairoi,
            "highlander" => Self::Highlander,
            "hulche" => Self::Hulche,
            "huszar" => Self::Huszar,
            "hypaspist" => Self::Hypaspist,
            "jong" => Self::Jong,
            "khevsureti" => Self::Khevsureti,
            "llanero" => Self::Llanero,
            "malon_raider" => Self::MalonRaider,
            "mountie" => Self::Mountie,
            "p51_mustang" => Self::Mustang,
            "redcoat" => Self::Redcoat,
            "rough_rider" => Self::RoughRider,
            "sabum_kibittum" => Self::SabumKibittum,
            "u_boat" => Self::UBoat,
            _ => return None,
        })
    }
}

/// `NEAR_FRIENDLY_TERRITORY`, `MaxRange`.
const MALON_RANGE: i32 = 4;
/// `UNIT_PARK_REQUIREMENT` and `UNIT_OWNER_PARK_REQUIREMENT`, `MaxDistance`.
const PARK_RANGE: i32 = 2;

impl Game {
    #[inline]
    fn ability_of(&self, u: &Unit) -> Option<UnitAbility> {
        UnitPowerTable::get(&self.rules).ability_of(u.kind)
    }

    /// What `u` has whatever it fights, and wherever. It joins its own strength,
    /// melee and ranged, so an embarked unit defends without it, as it does
    /// without Oligarchy's.
    #[inline]
    pub(super) fn ability_strength(&self, u: &Unit) -> f64 {
        match self.ability_of(u) {
            None => 0.0,
            Some(ability) => self.ability_own_strength(ability, u),
        }
    }

    #[cold]
    #[inline(never)]
    fn ability_own_strength(&self, ability: UnitAbility, u: &Unit) -> f64 {
        match ability {
            // `CAROLEAN_UNUSED_MOVEMENT_COMBAT`.
            UnitAbility::Carolean => 3.0 * self.unused_movement(u).floor(),
            // `CONQUISTADOR_SPECIFIC_UNIT_COMBAT`, `IncludeCenter`.
            UnitAbility::Conquistador
                if self.beside_own(u, true, |other| {
                    self.rules.units[other.kind].class == "religious"
                }) > 0 =>
            {
                self.rules.abilities.conquistador_specific_unit_combat
            }
            // `HUSZAR_ALLIES_COMBAT_BONUS`.
            UnitAbility::Huszar => {
                let allies = self.players[u.owner]
                    .alliances
                    .values()
                    .filter(|alliance| alliance.ends > self.turn)
                    .count();
                3.0 * allies as f64
            }
            // `BLACK_ARMY_ADJACENT_LEVY`.
            UnitAbility::BlackArmy => {
                self.rules.abilities.black_army_adjacent_levy
                    * self.beside_own(u, false, |other| other.levied_from.is_some()) as f64
            }
            // `LLANERO_ADJACENCY_STRENGTH`.
            UnitAbility::Llanero => {
                2.0 * self.beside_own(u, false, |other| other.kind == u.kind) as f64
            }
            // `JONG_BONUS_IN_FORMATION`.
            UnitAbility::Jong if u.linked_to.is_some() => 5.0,
            // `HETAIROI_GREAT_GENERAL_COMBAT_BONUS`: `UNIT_GREAT_GENERAL` of any
            // era, and not a Comandante. Only a live board has any standing.
            UnitAbility::Hetairoi
                if self.great_commanders.iter().any(|commander| {
                    commander.owner == u.owner
                        && matches!(commander.leads, Leads::Land(_))
                        && self.wdist(commander.pos, u.pos) <= 1
                }) =>
            {
                5.0
            }
            _ => 0.0,
        }
    }

    /// Whole points of Movement a unit has not used. Fortifying here takes what
    /// is left, where the host leaves it, so a unit that only dug in has it all.
    fn unused_movement(&self, u: &Unit) -> f64 {
        if u.fortified && !u.moved && !u.acted {
            self.unit_max_moves(u.id)
        } else {
            u.moves_left
        }
    }

    /// How many of its owner's other units stand beside `u`, or on its tile
    /// with `center`.
    fn beside_own(&self, u: &Unit, center: bool, counts: impl Fn(&Unit) -> bool) -> usize {
        self.nbrs(u.pos)
            .into_iter()
            .chain(center.then_some(u.pos))
            .flat_map(|pos| self.unit_ids_at(pos))
            .filter(|id| {
                let other = &self.units[id];
                other.id != u.id && other.owner == u.owner && counts(other)
            })
            .count()
    }

    /// What `u` has from the tile under attack.
    #[inline]
    pub(super) fn ability_ground_strength(&self, u: &Unit, ground: Pos) -> f64 {
        match self.ability_of(u) {
            None => 0.0,
            Some(ability) => self.ability_strength_over(ability, u, ground),
        }
    }

    #[cold]
    #[inline(never)]
    fn ability_strength_over(&self, ability: UnitAbility, u: &Unit, ground: Pos) -> f64 {
        let Some(tile) = self.map.get(ground) else {
            return 0.0;
        };
        // `UBOAT_OCEAN_COMBAT`. The others are land units and the ground they
        // name is land: under attack over water, they are embarked.
        if ability == UnitAbility::UBoat {
            return if tile.terrain == "ocean" { 10.0 } else { 0.0 };
        }
        if self.rules.is_water(tile) {
            return 0.0;
        }
        let owned = |tile: &Tile| {
            tile.owner_city.and_then(|cid| self.cities.owner_of(cid)) == Some(u.owner)
        };
        let within = |range: i32, holds: &dyn Fn(&Tile) -> bool| {
            holds(tile)
                || self
                    .wdisk(ground, range)
                    .into_iter()
                    .filter_map(|pos| self.map.get(pos))
                    .any(holds)
        };
        match ability {
            // `KHEVSURETI_HILLS_BUFF`.
            UnitAbility::Khevsureti if tile.hills => 7.0,
            // `ROUGH_RIDER_BONUS_ON_HILLS`.
            UnitAbility::RoughRider if tile.hills => {
                self.rules.abilities.rough_rider_bonus_on_hills
            }
            // `HIGHLANDER_COMBAT_BONUS_FOREST_AND_HILLS`, a TEST_ANY of the two.
            UnitAbility::Highlander
                if tile.hills || tile.feature.is_some_and(|feature| feature == "forest") =>
            {
                5.0
            }
            // `REDCOAT_FOREIGN_COMBAT`.
            UnitAbility::Redcoat if self.on_foreign_continent(u.owner, ground) => {
                self.rules.abilities.redcoat_foreign_combat
            }
            // `GARDE_CONTINENT_COMBAT`.
            UnitAbility::GardeImperiale if self.on_home_continent(u.owner, ground) => {
                self.rules.abilities.garde_continent_combat
            }
            // `DIGGER_BONUS_ON_COAST` and `DIGGER_NON_DOMESTIC_BONUS`.
            UnitAbility::Digger => {
                let amounts = &self.rules.abilities;
                let coast = if self.on_the_coast(u, ground, tile) {
                    amounts.digger_bonus_on_coast
                } else {
                    0.0
                };
                coast
                    + if owned(tile) {
                        0.0
                    } else {
                        amounts.digger_non_domestic_bonus
                    }
            }
            // `COSSACK_LOCAL_COMBAT`, a TEST_ANY of in and beside.
            UnitAbility::Cossack if within(1, &owned) => 5.0,
            // `MALON_RAIDER_TERRITORY_COMBAT_BONUS`.
            UnitAbility::MalonRaider if within(MALON_RANGE, &owned) => 5.0,
            // `ALL_PARK_COMBAT_BONUS` and `OWNER_PARK_COMBAT_BONUS`.
            UnitAbility::Mountie => {
                let park = |tile: &Tile| {
                    tile.improvement
                        .is_some_and(|improvement| improvement == "national_park")
                };
                if within(PARK_RANGE, &|tile| park(tile) && owned(tile)) {
                    10.0
                } else if within(PARK_RANGE, &park) {
                    5.0
                } else {
                    0.0
                }
            }
            _ => 0.0,
        }
    }

    /// Whether `position` is on the continent of `pid`'s Capital.
    pub(super) fn on_home_continent(&self, pid: usize, position: Pos) -> bool {
        self.home_capital(pid)
            .is_some_and(|capital| self.same_continent(capital.pos, position))
    }

    /// What `u` has against this very unit.
    #[inline]
    pub(super) fn ability_matchup(&self, u: &Unit, opponent: &Unit, attacking: bool) -> f64 {
        match self.ability_of(u) {
            None => 0.0,
            Some(ability) => self.ability_strength_against(ability, u, opponent, attacking),
        }
    }

    #[cold]
    #[inline(never)]
    fn ability_strength_against(
        &self,
        ability: UnitAbility,
        u: &Unit,
        opponent: &Unit,
        attacking: bool,
    ) -> f64 {
        if !attacking && self.is_embarked(u) {
            return 0.0;
        }
        match ability {
            // `UNIT_STRONG_WHEN_ATTACKING`.
            UnitAbility::Berserker if attacking => 10.0,
            // `SABUM_KIBITTUM_ANTI_CAVALRY`, by promotion class: the War Cart,
            // which other anti-cavalry has nothing against, is Heavy Cavalry.
            UnitAbility::SabumKibittum
                if matches!(
                    self.rules.units[opponent.kind].promotion_class.as_str(),
                    "light_cavalry" | "heavy_cavalry"
                ) =>
            {
                17.0
            }
            // `HULCHE_BONUS_VS_WOUNDED_UNITS`.
            UnitAbility::Hulche if opponent.hp < 100 => 5.0,
            // `DROMON_COMBAT_STRENGTH_AGAINST_UNITS`: all but a district.
            UnitAbility::Dromon => self.rules.abilities.dromon_combat_strength_against_units,
            _ => 0.0,
        }
    }

    /// `ABILITY_TWILIGHT_VALOR_ATTACK_BONUS`: what its owner's card gives `u` when
    /// it attacks, whatever it attacks. The ability goes by the unit's class, and
    /// the War Cart is a Heavy Cavalry unit without the class tag.
    #[inline]
    pub(super) fn attack_card_strength(&self, u: &Unit) -> f64 {
        let strength = self.policy_effect(u.owner, crate::name!("melee_attack_strength"));
        if strength != 0.0
            && u.kind != "war_cart"
            && matches!(
                self.rules.units[u.kind].promotion_class.as_str(),
                "melee"
                    | "anti_cavalry"
                    | "light_cavalry"
                    | "heavy_cavalry"
                    | "naval_melee"
                    | "recon"
                    | "nihang"
            )
        {
            strength
        } else {
            0.0
        }
    }

    /// What `u` has striking a City Center or an Encampment. These name an
    /// opponent and no side, but each text says attacking, and the city's own
    /// strike is priced without them.
    #[inline]
    pub(super) fn ability_against_district(&self, u: &Unit) -> f64 {
        let ability = match self.ability_of(u) {
            // `GAESATAE_STRONG_AGAINST_DISTRICTS`.
            Some(UnitAbility::Gaesatae) => 5.0,
            Some(UnitAbility::Hypaspist) => self.rules.abilities.hypaspist_siege_bonus,
            // `ZEVEN_PROVINCIEN_BONUS_VS_DEF_DISTRICTS`.
            Some(UnitAbility::DeZevenProvincien) => 7.0,
            // `UNIT_STRONG_WHEN_ATTACKING`, whatever it attacks.
            Some(UnitAbility::Berserker) => 10.0,
            _ => 0.0,
        };
        ability
            + self.attack_card_strength(u)
            + self.serasker_strength(u)
            + Self::montilla_strength(u)
    }

    /// `UNIT_WEAK_WHEN_DEFENDING`: a Berserker under a melee blow, and not a shot.
    #[inline]
    pub(super) fn ability_struck_in_melee(&self, u: &Unit) -> f64 {
        if self.ability_of(u) == Some(UnitAbility::Berserker) && !self.is_embarked(u) {
            self.rules.abilities.unit_weak_when_defending
        } else {
            0.0
        }
    }

    /// `ANTI_FIGHTER_AIRCRAFT_COMBAT_BONUS`: a P-51 against a fighter.
    #[inline]
    pub(super) fn ability_against_fighter(&self, u: &Unit) -> f64 {
        if self.ability_of(u) == Some(UnitAbility::Mustang) {
            5.0
        } else {
            0.0
        }
    }

    /// `VARU_NEGATIVE_COMBAT` and `TOA_NEGATIVE_COMBAT`: what an enemy's Varu
    /// beside a unit takes from it, and a Toa. Each is one modifier with a
    /// `SubjectStackLimit` of 1, so a second of the same kind takes no more.
    pub(super) fn enemy_beside_penalty(&self, u: &Unit) -> f64 {
        if !self
            .players
            .iter()
            .any(|player| matches!(player.civ.as_str(), "India" | "Maori"))
        {
            return 0.0;
        }
        let (mut varu, mut toa) = (false, false);
        for pos in self.nbrs(u.pos) {
            for id in self.unit_ids_at(pos) {
                let other = &self.units[id];
                let seen = if other.kind == "varu" {
                    &mut varu
                } else if other.kind == "toa" {
                    &mut toa
                } else {
                    continue;
                };
                *seen = *seen || self.is_at_war(other.owner, u.owner);
            }
        }
        let amounts = &self.rules.abilities;
        let worth = |beside: bool, amount: f64| if beside { -amount } else { 0.0 };
        worth(varu, amounts.varu_negative_combat_modifier)
            + worth(toa, amounts.toa_negative_combat_modifier)
    }

    /// `ADJUST_UNIT_POST_COMBAT_YIELD` of the unit that won: a Mandekalu's Gold,
    /// and a Rough Rider's Culture on the continent of its Capital.
    pub(super) fn ability_kill_yields(&mut self, attacker: &Unit, fell: Pos, strength: f64) {
        let effects = &self.rules.units[attacker.kind].effects;
        if effects.is_empty() {
            return;
        }
        let share = |effect: Name| strength * effects.get_name(effect).unwrap_or(0.0) / 100.0;
        let gold = share(crate::name!("gold_on_kill_strength_pct"));
        let culture = share(crate::name!("culture_on_home_continent_kill_strength_pct"));
        if gold > 0.0 {
            self.players[attacker.owner].gold += self.one_time_yield(gold);
        }
        if culture > 0.0 && self.on_home_continent(attacker.owner, fell) {
            self.players[attacker.owner].civic_overflow += self.one_time_yield(culture);
        }
    }

    /// A Flanking or Support multiplier: the shipped `Percent` of the unit's own
    /// kind and of its promotions, added up. Both are kept as `1 + Percent`.
    pub(super) fn percent_multiplier(&self, u: &Unit, effect: Name) -> f64 {
        let effects = &self.rules.units[u.kind].effects;
        let of_kind = if effects.is_empty() {
            1.0
        } else {
            effects.get_name(effect).unwrap_or(1.0).max(1.0)
        };
        of_kind - 1.0 + self.promotion_effect(u, effect).max(1.0)
    }
}

#[cfg(test)]
mod tests;
