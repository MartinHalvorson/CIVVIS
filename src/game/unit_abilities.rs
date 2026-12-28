//! What a unique unit fights with beside its numbers.
//!
//! Each row of [`UnitAbility`] is one shipped `UnitAbilities` row whose
//! modifiers are `ADJUST_PLAYER_STRENGTH_MODIFIER` or one of its counting
//! relatives. The parts of an exchange that read them:
//!
//! - [`Game::ability_strength`]: whatever the unit fights and wherever;
//! - [`Game::ability_ground_strength`]: by the tile under attack, for the
//!   attacker too, or by the unit's own where its requirement asks that
//!   (`friendly_ground`);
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
    Longbowman,
    MalonRaider,
    Mountie,
    Mustang,
    Nihang,
    Panzer,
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
            "longbowman" => Self::Longbowman,
            "malon_raider" => Self::MalonRaider,
            "mountie" => Self::Mountie,
            "nihang" => Self::Nihang,
            "panzer" => Self::Panzer,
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

    /// Whether a city that falls beside `u` takes its new owner's religion.
    pub(super) fn converts_a_fallen_city(&self, u: &Unit) -> bool {
        self.ability_of(u) == Some(UnitAbility::Conquistador)
    }

    /// What `u` has whatever it fights, and wherever. It joins its own strength,
    /// melee and ranged.
    #[inline]
    pub(super) fn ability_strength(&self, u: &Unit) -> f64 {
        let bonus = match self.ability_of(u) {
            None => 0.0,
            Some(ability) => self.ability_own_strength(ability, u),
        };
        if self.base_ruleset.uses_bbg() {
            bonus + self.before_political_philosophy(u)
        } else {
            bonus
        }
    }

    #[cold]
    #[inline(never)]
    fn ability_own_strength(&self, ability: UnitAbility, u: &Unit) -> f64 {
        match ability {
            // Each league General grants the ability to its owner's
            // Hetairoi within one tile, including its own. The ability is
            // on the cavalry before it attacks a unit or city.
            UnitAbility::Hetairoi
                if self.base_ruleset.uses_bbg()
                    && self.great_commanders.iter().any(|commander| {
                        matches!(commander.leads, Leads::Land(_))
                            && commander.owner == u.owner
                            && self.wdist(commander.pos, u.pos) <= 1
                    }) =>
            {
                5.0
            }
            // `CAROLEAN_UNUSED_MOVEMENT_COMBAT`.
            UnitAbility::Carolean => 3.0 * self.unused_movement(u),
            // `CONQUISTADOR_SPECIFIC_UNIT_COMBAT`, `IncludeCenter`.
            UnitAbility::Conquistador
                if self.beside(u, true, |other| {
                    self.is_friendly_player(u.owner, other.owner)
                        && self.rules.units[other.kind].class == "religious"
                }) > 0 =>
            {
                self.rules.abilities.conquistador_specific_unit_combat
            }
            // BBG replaces HUSZAR_ALLIES_COMBAT_BONUS with one modifier
            // per city-state for which the unit's owner is the suzerain.
            UnitAbility::Huszar => {
                if let Some(each) = self.rules.units[u.kind]
                    .effects
                    .get_name(crate::name!("combat_per_suzerain"))
                {
                    if !self.may_be_a_suzerain(u.owner) {
                        return 0.0;
                    }
                    return each
                        * self
                            .players
                            .iter()
                            .filter(|minor| {
                                minor.alive
                                    && minor.is_city_state()
                                    && self.suzerain_of(minor.id) == Some(u.owner)
                            })
                            .count() as f64;
                }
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
                    * self.beside(u, false, |other| {
                        other.owner == u.owner && other.levied_from.is_some()
                    }) as f64
            }
            // Expanded uses a single adjacency test for both units. An
            // additional neighbor never adds another bonus.
            UnitAbility::Longbowman | UnitAbility::Panzer => {
                let beside = self.beside(u, false, |other| {
                    other.kind == u.kind && self.is_friendly_player(u.owner, other.owner)
                }) > 0;
                match (ability, beside) {
                    (UnitAbility::Longbowman, true) => 4.0,
                    (UnitAbility::Panzer, false) => 3.0,
                    _ => 0.0,
                }
            }
            // `LLANERO_ADJACENCY_STRENGTH`.
            UnitAbility::Llanero => {
                2.0 * self.beside(u, false, |other| {
                    other.owner == u.owner && other.kind == u.kind
                }) as f64
            }
            // `NIHANG_FLANKED_BONUS`, Tegh: `PLOT_UNIT_FLANKED` counts the
            // fighting units of anybody else beside it, at war or not, and
            // asks for two.
            UnitAbility::Nihang if !u.promotions.is_empty() => {
                let tegh = self.promotion_effect(u, crate::name!("combat_when_flanked"));
                let flanked = tegh > 0.0
                    && self.beside(u, false, |other| {
                        other.owner != u.owner && self.rules.units[other.kind].class == "military"
                    }) > 1;
                f64::from(u8::from(flanked)) * tegh
            }
            // `JONG_BONUS_IN_FORMATION`.
            UnitAbility::Jong if u.linked_to.is_some() => 5.0,
            _ => 0.0,
        }
    }

    /// The Movement a unit has not used, parts of a point too. Fortifying here takes what
    /// is left, where the host leaves it, so a unit that only dug in has it all.
    fn unused_movement(&self, u: &Unit) -> f64 {
        if u.fortified && !u.moved && !u.acted {
            self.unit_max_moves(u.id)
        } else {
            u.moves_left
        }
    }

    /// How many other units stand beside `u`, or on its tile with `center`.
    pub(super) fn beside(&self, u: &Unit, center: bool, counts: impl Fn(&Unit) -> bool) -> usize {
        self.nbrs(u.pos)
            .into_iter()
            .chain(center.then_some(u.pos))
            .flat_map(|pos| self.unit_ids_at(pos))
            .filter(|id| {
                let other = &self.units[id];
                other.id != u.id && counts(other)
            })
            .count()
    }

    /// What `u` has from the place of the fight, `ground` being the tile under
    /// attack.
    #[inline]
    pub(super) fn ability_ground_strength(&self, u: &Unit, ground: Pos) -> f64 {
        match self.ability_of(u) {
            // OROMO_HILLS_COMBAT_BBG uses the same PLOT_IS_HILLS
            // requirement as Khevsureti, on the tile under attack.
            None if self.base_ruleset.uses_bbg()
                && u.kind == "oromo_cavalry"
                && self.map.get(ground).is_some_and(|tile| tile.hills) =>
            {
                4.0
            }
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
        match ability {
            // `UBOAT_OCEAN_COMBAT`.
            UnitAbility::UBoat if tile.terrain == "ocean" => 10.0,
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
            // `REDCOAT_FOREIGN_COMBAT`: anywhere but the home continent, and
            // the sea belongs to none.
            UnitAbility::Redcoat
                if self
                    .home_continent(u.owner)
                    .is_some_and(|home| tile.continent != Some(home)) =>
            {
                self.rules.abilities.redcoat_foreign_combat
            }
            // `GARDE_CONTINENT_COMBAT`.
            UnitAbility::GardeImperiale if self.on_home_continent(u.owner, ground) => {
                self.rules.abilities.garde_continent_combat
            }
            // `DIGGER_BONUS_ON_COAST` and `DIGGER_NON_DOMESTIC_BONUS`.
            UnitAbility::Digger => {
                let amounts = &self.rules.abilities;
                let coast = if self.on_the_coast(ground, tile) {
                    amounts.digger_bonus_on_coast
                } else {
                    0.0
                };
                let abroad = if self.territory_owner_at(ground) == Some(u.owner) {
                    0.0
                } else {
                    amounts.digger_non_domestic_bonus
                };
                coast + abroad
            }
            // BBG Base/Russia.sql moves both COSSACK_LOCAL_COMBAT tests
            // onto the owner. A strike out of Russian land keeps the bonus.
            UnitAbility::Cossack => {
                let tested = if self.base_ruleset.uses_bbg() {
                    u.pos
                } else {
                    ground
                };
                if self.on_own_land_or_from_beside_it(u, tested) {
                    5.0
                } else {
                    0.0
                }
            }
            // `MALON_RAIDER_TERRITORY_COMBAT_BONUS`: friendly territory, an
            // ally's and a city-state's of its own among it. BBG removes it.
            UnitAbility::MalonRaider
                if !self.base_ruleset.uses_bbg()
                    && self
                        .wdisk(ground, MALON_RANGE)
                        .into_iter()
                        .any(|pos| self.is_friendly_ground(u.owner, pos)) =>
            {
                5.0
            }
            // `ALL_PARK_COMBAT_BONUS` and `OWNER_PARK_COMBAT_BONUS`, of the
            // Mountie's own tile.
            UnitAbility::Mountie => {
                let (mut any, mut own) = (false, false);
                for pos in self.wdisk(u.pos, PARK_RANGE) {
                    let park = self
                        .map
                        .get(pos)
                        .and_then(|tile| tile.improvement)
                        .is_some_and(|improvement| improvement == "national_park");
                    any |= park;
                    own |= park && self.territory_owner_at(pos) == Some(u.owner);
                }
                5.0 * f64::from(u8::from(any) + u8::from(own))
            }
            // `HETAIROI_GREAT_GENERAL_COMBAT_BONUS`: a friendly
            // `UNIT_GREAT_GENERAL` of any era, and not a Comandante, on the tile
            // under attack or beside it.
            UnitAbility::Hetairoi
                if !self.base_ruleset.uses_bbg()
                    && self.great_commanders.iter().any(|commander| {
                        matches!(commander.leads, Leads::Land(_))
                            && self.is_friendly_player(u.owner, commander.owner)
                            && self.wdist(commander.pos, ground) <= 1
                    }) =>
            {
                5.0
            }
            _ => 0.0,
        }
    }

    /// What `u` has against this very unit.
    #[inline]
    pub(super) fn ability_matchup(&self, u: &Unit, opponent: &Unit, attacking: bool) -> f64 {
        let ability = match self.ability_of(u) {
            None => 0.0,
            Some(ability) => self.ability_strength_against(ability, opponent, attacking),
        };
        if self.base_ruleset.uses_bbg() {
            ability + self.league_matchup(u, opponent)
        } else {
            ability
        }
    }

    #[cold]
    #[inline(never)]
    fn ability_strength_against(
        &self,
        ability: UnitAbility,
        opponent: &Unit,
        attacking: bool,
    ) -> f64 {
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
            // `HULCHE_BONUS_VS_WOUNDED_UNITS`: `OPPONENT_IS_WOUNDED` looks at
            // the defender alone, so a Hul'che under attack has nothing.
            UnitAbility::Hulche if attacking && opponent.hp < 100 => 5.0,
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
        // `UNIT_STRONG_WHEN_ATTACKING`, whatever it attacks.
        let berserker = match self.ability_of(u) {
            Some(UnitAbility::Berserker) => 10.0,
            _ => 0.0,
        };
        berserker
            + self.ability_facing_district(u)
            + self.attack_card_strength(u)
            + self.cyrus_attack_strength(u.owner)
            + self.olympias_attack(u)
            + self.serasker_strength(u)
    }

    /// The part of it whose rows ask for `OPPONENT_IS_DISTRICT` and for no side,
    /// so that a unit has it under a district's fire too.
    pub(super) fn ability_facing_district(&self, u: &Unit) -> f64 {
        let ability = match self.ability_of(u) {
            // `GAESATAE_STRONG_AGAINST_DISTRICTS`.
            Some(UnitAbility::Gaesatae) => 5.0,
            Some(UnitAbility::Hypaspist) => self.rules.abilities.hypaspist_siege_bonus,
            // `ZEVEN_PROVINCIEN_BONUS_VS_DEF_DISTRICTS`.
            Some(UnitAbility::DeZevenProvincien) => 7.0,
            _ => 0.0,
        };
        let bonus = ability + Self::montilla_strength(u);
        if self.base_ruleset.uses_bbg() {
            // BBG_ARTILLERY_DEFENSIBLE_DISTRICTS grants every CLASS_SIEGE
            // unit +5. The sole requirement, OPPONENT_IS_DISTRICT, works
            // in both directions, just like the Shells promotion.
            let siege = if self.rules.units[u.kind].promotion_class == "siege" {
                5.0
            } else {
                0.0
            };
            bonus + siege - self.early_district_penalty(u)
        } else {
            bonus
        }
    }

    /// `UNIT_WEAK_WHEN_DEFENDING`: a Berserker under a melee blow, and not a shot.
    #[inline]
    pub(super) fn ability_struck_in_melee(&self, u: &Unit) -> f64 {
        if self.ability_of(u) == Some(UnitAbility::Berserker) {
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

mod league_classes;

#[cfg(test)]
mod tests;
