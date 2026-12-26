//! What an ability is worth, for the abilities whose rule is code: the amount
//! of a shipped modifier under the modifier's own name, in lower case.
//!
//! An ability whose rule reads an `effects` key has its amount there, with the
//! unit, card or belief it belongs to. The rest say what they do in code, where
//! the amount used to stand too. One moves here when a ruleset CIVVIS plays
//! needs another: these are the ones Better Balanced Game, the league's rules
//! mod, changes. `tools/civ6_ability_values.py` holds every row, and the keyed
//! ones, to the shipped `ModifierArguments`.

use super::*;

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Abilities {
    /// Ambiorix: for each unit beside it that can fight.
    pub ambiorix_neighbor_combat: f64,
    /// Whether that is for Ranged units too: 1 or 0.
    pub ambiorix_ranged: f64,
    /// Melee units against anti-cavalry.
    pub anti_spear: f64,
    /// Khmer: Faith a citizen in a city with an Aqueduct.
    pub barays_faith_population: f64,
    /// Frederick Barbarossa: against a unit only one civilization has. His 7 against
    /// city-states are in `game/leader_combat.rs`.
    pub barbarossa_combat_bonus_vs_unique_units: f64,
    /// Alexander: percent of a killed unit's Strength, as Science.
    pub bbg_science_on_kills: f64,
    /// Gilgamesh: Influence a turn for each level of his strongest alliance.
    pub bbg_sumer_influence_point_per_alliance_level: f64,
    /// And Strength for his units, under the name the mod gives it.
    pub bbg_summer_combat_ally: f64,
    /// Tomyris: attacking a wounded unit, from the Medieval Era on; 0 where that is
    /// `tomyris_bonus_vs_wounded_units` the whole game.
    pub bbg_tomyris_bonus_vs_wounded_units_medieval_modifier: f64,
    /// Black Army: for each levied unit beside it.
    pub black_army_adjacent_levy: f64,
    /// Tiles from the Capital that make a city a colony to Colonial Offices and
    /// Colonial Taxes; 0 where another continent does.
    pub colony_distance_from_capital: f64,
    /// Monumentality in a Golden Age: percent off a Builder.
    pub commemoration_infrastructure_builder_discount_modifier: f64,
    /// The same off a Settler.
    pub commemoration_infrastructure_settler_discount_modifier: f64,
    /// Conquistador: beside a religious unit of its owner.
    pub conquistador_specific_unit_combat: f64,
    /// Digger: on land beside the Coast.
    pub digger_bonus_on_coast: f64,
    /// Digger: outside its owner's borders.
    pub digger_non_domestic_bonus: f64,
    /// Dromon: against units.
    pub dromon_combat_strength_against_units: f64,
    /// Garde Impériale: on the Capital's continent.
    pub garde_continent_combat: f64,
    /// Whether Genghis Khan's Strength and captures are for heavy cavalry too.
    pub genghis_khan_heavy_cavalry: f64,
    /// Ottomans: Siege units against a district.
    pub great_turkish_bombard_strength: f64,
    /// Hojo Tokimune: beside the Coast, and on it.
    pub hojo_tokimune_combat_bonus: f64,
    /// Hoplite: beside another Hoplite.
    pub hoplite_neighbor_combat_modifier: f64,
    /// Hypaspist: against a district.
    pub hypaspist_siege_bonus: f64,
    /// Whether Philip II's and Tomyris's bonuses reach every military unit.
    pub leader_all_combat_units: f64,
    /// Whether Ambiorix's, Hojo's and Lady Six Sky's reach a Warrior Monk.
    pub leader_warrior_monk: f64,
    /// Matthias Corvinus: Envoys for a levy.
    pub levy_military_two_free_envoys: f64,
    /// Ludwig: a Wonder's Culture for each district beside it.
    pub ludwig_wonder_adjacency: f64,
    /// Menelik II: on Hills.
    pub menelik_hills_combat: f64,
    /// Ayutthaya: percent of a building's cost, as Culture.
    pub minor_civ_ayutthaya_culture_complete_building: f64,
    /// Fez: Science a citizen of a city converted for the first time.
    pub minor_civ_fez_initiation_science_population: f64,
    /// Ngazargamu: percent off a land unit for each Encampment building.
    pub minor_civ_ngazargamu_armory_purchase_bonus: f64,
    /// Mapuche: against a civilization in a Golden Age.
    pub mod_ability_mapuche: f64,
    /// Whether Montezuma's Strength for luxuries reaches aircraft.
    pub montezuma_aircraft: f64,
    /// Monument to the Gods: the last era whose Wonders it helps with.
    pub monument_to_the_gods_end_era: f64,
    /// Lady Six Sky: near her Capital.
    pub mutal_near_capital_combat: f64,
    /// Nihang: for a Barracks, an Armory and a Military Academy, each.
    pub nihang_strength: f64,
    /// Philip II: against a player of another religion.
    pub philip_ii_combat_bonus_other_religion: f64,
    /// Redcoat: off the Capital's continent.
    pub redcoat_foreign_combat: f64,
    /// Science of its own that earns a Campus half of Rationalism.
    pub requires_campus_has_high_adjacency: f64,
    /// Citizens that earn a city the other half, of that card and of the three like it.
    pub requires_city_has_high_population: f64,
    /// Gold, for Free Market.
    pub requires_commercial_hub_has_high_adjacency: f64,
    /// Faith, for Simultaneum.
    pub requires_holy_site_has_high_adjacency: f64,
    /// Culture, for Grand Opera.
    pub requires_theater_square_has_high_adjacency: f64,
    /// Rough Rider: on Hills.
    pub rough_rider_bonus_on_hills: f64,
    /// Giant's Causeway: for a unit that has visited it.
    pub spear_of_fionn_adjust_combat_strength: f64,
    /// Steel: the outer defense of a city without walls.
    pub steel_unlock_urban_defenses: f64,
    /// Toa: to an enemy unit beside it.
    pub toa_negative_combat_modifier: f64,
    /// Tomyris: attacking a wounded unit.
    pub tomyris_bonus_vs_wounded_units: f64,
    /// Gilgamesh and his allies: against a common foe.
    pub trait_adjust_alliance_adjust_combat_strength: f64,
    /// The same two: how near a unit of the one learns from a fight of the other's; 0
    /// where it does not.
    pub trait_adjust_jointwar_experience: f64,
    /// Percent of what one of them pillages that the other gets as well.
    pub trait_adjust_jointwar_plunder: f64,
    /// John Curtin: percent of Production after a war is declared on him.
    pub trait_citadelcivilization_defensive_production: f64,
    /// The same after he frees a city.
    pub trait_citadelcivilization_liberation_production_xp2: f64,
    /// China: percentage points on an Inspiration.
    pub trait_civic_boost: f64,
    /// China: Inspirations of its era that a Wonder brings.
    pub trait_civic_boost_wonder_era: f64,
    /// Menelik II: percent of a city's Faith paid again as Science and as Culture, on
    /// Hills.
    pub trait_faith_into_science_hills: f64,
    /// The same on a resource he can see.
    pub trait_faith_into_science_resource: f64,
    /// Cyrus: attacking.
    pub trait_fallbabylon_combat_bonus: f64,
    /// Cyrus: Movement in the ten turns after he declares a Surprise War.
    pub trait_fallbabylon_surprise_movement: f64,
    /// Whether Ambiorix's Culture for a trained unit waits for Bronze Working.
    pub trait_grant_culture_unit_trained_bronze_working: f64,
    /// Tamar: percent of a killed unit's Strength, as Faith.
    pub trait_leader_faith_kills: f64,
    /// Lady Six Sky: Builders with a city near the Capital.
    pub trait_leader_nearby_cities_gain_builder: f64,
    /// Percent on the yields of such a city.
    pub trait_leader_nearby_cities_gain_yields: f64,
    /// And of one farther off.
    pub trait_leader_nearby_cities_lose_yields: f64,
    /// Cree: Traders that come with Pottery.
    pub trait_pottery_add_trader: f64,
    /// England: on each yield that Power adds to a building.
    pub trait_powered_buildings_more_production: f64,
    /// China: percentage points on a Eureka.
    pub trait_technology_boost: f64,
    /// China: Eurekas of its era that a Wonder brings.
    pub trait_technology_boost_wonder_era: f64,
    /// Lautaro: against a civilization in a Golden Age and the Free Cities.
    pub trait_toqui_combat_bonus_vs_golden_age_civ: f64,
    /// Whether Ba Trieu's Strength and Movement reach a Giant Death Robot.
    pub trieu_features_robot: f64,
    /// Ba Trieu: in Woods, Rainforest or Marsh at home.
    pub trieu_friendly_combat: f64,
    /// The same abroad.
    pub trieu_unfriendly_combat: f64,
    /// Her units' Movement there. At home they have 2 in every ruleset.
    pub trieu_unfriendly_movement: f64,
    /// Berserker: struck in melee.
    pub unit_weak_when_defending: f64,
    /// Varu: to an enemy unit beside it.
    pub varu_negative_combat_modifier: f64,
    /// Voi Chien: `trieu_unfriendly_movement`, where only they have it.
    pub voi_chien_unfriendly_movement: f64,
}
