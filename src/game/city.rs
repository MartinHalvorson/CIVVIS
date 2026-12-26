//! City helpers: what a city is worth, what it may hold and what it costs.
//!
//! Carved verbatim out of the `city helpers` section of the single
//! `impl Game` in `game.rs`.  Yields (`city_yields`, `city_yields_inner`,
//! `player_tile_yields`, the citizen plan), housing, amenities, appeal,
//! districts and their adjacency, national parks, rivers and dams, the
//! production catalogue and its prices, and the native competitions.
//!
//! This is the same inherent `impl Game`, in a child module: nothing about
//! the rules moved, only the text.  See `docs/VERSION_CONTROL.md`.

use super::*;
use crate::small_list::SmallList;

type ImprovementFilter<'a> = &'a dyn Fn(Name, Option<&crate::rules::ImprovementSpec>) -> bool;

/// The citizen plan: the jobs a city's citizens work. See
/// `game/city/citizens.rs`.
mod citizens;
pub(crate) use citizens::CITY_WORK_RANGE;
/// Native competitions: opening, closing and scoring them. See
/// `game/city/competitions.rs`.
mod competitions;
/// District sites: where a city may place a district or a wonder. See
/// `game/city/district_sites.rs`.
mod district_sites;
/// Districts: families, yields, housing and amenity, and adjacency. See
/// `game/city/districts.rs`.
mod districts;
mod founding;
/// The minimum distance between City Centers depends on land connectivity.
pub(super) mod founding_range;
pub(in crate::game) use districts::with_district_adj_cache;
pub(crate) use districts::CachedDistrictAdj;
pub(in crate::game) use districts::{LeaderAdjacency, LEADER_ADJACENCY_CIVS};
mod great_mountains;
mod last_best_west;
mod leader_land;
mod mining_civilizations;
mod mother_russia;
mod natural_wonder_gifts;
/// Appeal and national parks. See `game/city/parks.rs`.
mod parks;
/// Canals and the two Wonders that cut a ship passage. See
/// `game/city/passages.rs`.
mod passages;
/// The production catalogue: what a city may produce, its costs, and what
/// blocks it. See `game/city/production.rs`.
mod production;
pub(in crate::game) use production::Menu;
/// Rivers: river edges and components, dams, and the river Holy Site. See
/// `game/city/rivers.rs`.
mod rivers;
mod wonder_ground;
/// The two longest sources of a city's yields: its buildings and its trade
/// routes. See `game/city/yield_sources.rs`.
mod yield_sources;
pub(crate) use yield_sources::BuildingYieldTable;
/// What a leader's own trait pays a city. See `game/city/leader_yields.rs`.
mod leader_yields;
/// What a unique improvement would pay on a plot. See
/// `game/city/unique_improvement_pay.rs`.
mod unique_improvement_pay;

#[cfg(test)]
mod farmed_floodplain_tests;
#[cfg(test)]
mod fight_strength_tests;
#[cfg(test)]
mod improvement_neighbour_tests;
#[cfg(test)]
mod row_rules_tests;

/// What a City Center or an Encampment loses to its wounds: a tenth of a point
/// for each hundredth of its health gone, ten at the most.
pub(in crate::game) fn district_wounds(hp: i32, max: i32) -> f64 {
    10.0 * (1.0 - f64::from(hp.clamp(0, max)) / f64::from(max))
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct BuilderCandsTlsKey {
    rules_ptr: usize,
    tech_bits: u128,
    civic_bits: u128,
    civ_sig: u64,
    cs_sig: u64,
}

struct BuilderCandsTlsEntry {
    key: BuilderCandsTlsKey,
    rules_weak: std::sync::Weak<crate::rules::Rules>,
    cands: std::sync::Arc<Vec<(Name, usize)>>,
}

struct BuilderCandsTlsSet {
    ways: [Option<BuilderCandsTlsEntry>; 2],
    mru: u8,
}

impl BuilderCandsTlsSet {
    const EMPTY: Self = Self {
        ways: [None, None],
        mru: 0,
    };
}

#[inline]
fn builder_cands_set_index(key: &BuilderCandsTlsKey) -> usize {
    ((key.civ_sig ^ key.cs_sig ^ (key.tech_bits as u64) ^ (key.civic_bits as u64)) as usize) & 7
}

thread_local! {
    static BUILDER_CANDS_TLS: std::cell::RefCell<[BuilderCandsTlsSet; 8]> =
        const { std::cell::RefCell::new([BuilderCandsTlsSet::EMPTY; 8]) };
}

#[inline]
fn cs_bonus_bit_for_civ(civ: &str) -> u16 {
    let bytes = civ.as_bytes();
    if bytes.is_empty() {
        return 0;
    }
    match (bytes.len(), bytes[0]) {
        (9, b'N') if civ == "Nan Madol" => CS_BONUS_NAN_MADOL,
        (6, b'A') if civ == "Anshan" => CS_BONUS_ANSHAN,
        (5, b'K') if civ == "Kandy" => CS_BONUS_KANDY,
        (12, b'J') if civ == "Johannesburg" => CS_BONUS_JOHANNESBURG,
        (9, b'S') if civ == "Singapore" => CS_BONUS_SINGAPORE,
        (10, b'C') if civ == "Chinguetti" => CS_BONUS_CHINGUETTI,
        (5, b'H') if civ == "Hunza" => CS_BONUS_HUNZA,
        (6, b'K') if civ == "Kumasi" => CS_BONUS_KUMASI,
        (6, b'V') if civ == "Venice" => CS_BONUS_VENICE,
        (9, b'S') if civ == "Stockholm" => CS_BONUS_STOCKHOLM,
        (7, b'B') if civ == "Bologna" => CS_BONUS_BOLOGNA,
        (8, b'A') if civ == "Auckland" => CS_BONUS_AUCKLAND,
        (6, b'G') if civ == "Geneva" => CS_BONUS_GENEVA,
        (6, b'T') if civ == "Taruga" => CS_BONUS_TARUGA,
        _ => 0,
    }
}

#[inline]
fn policy_city_yield_effects_sum(
    tables: &WorkedYieldTables,
    policies: &NameSet,
) -> PolicyCityYieldEffects {
    let mut sum = PolicyCityYieldEffects::default();
    for &card in policies {
        if let Some(entry) = tables.policy_city_yield(card) {
            sum.add_assign(entry);
        }
    }
    sum
}

#[inline]
fn builder_cands_audit_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        std::env::var("CIVVIS_BUILDER_CANDS_AUDIT")
            .ok()
            .is_some_and(|v| !v.is_empty() && v != "0")
    })
}

struct CityYieldNames {
    nazca_line: Name,
    farm: Name,
    farm_food: Name,
    hacienda: Name,
    outback_station: Name,
    seastead: Name,
    plantation: Name,
    fishing_boats: Name,
    fishery: Name,
    lake: Name,
    preserve: Name,
    encampment: Name,
    capital_gold: Name,
    capital_faith: Name,
    city_food: Name,
    city_production: Name,
    city_gold: Name,
    city_science: Name,
    city_culture: Name,
    city_faith: Name,
    neighborhood: Name,
    neighborhood_gold: Name,
    neighborhood_food: Name,
    neighborhood_production: Name,
    neighborhood_breathtaking_food: Name,
    neighborhood_breathtaking_production: Name,
    holy_building_culture: Name,
    shrine_food: Name,
    temple_food: Name,
    shrine: Name,
    temple: Name,
    wonder_faith: Name,
    holy_site_production_from_adjacency: Name,
    holy_site: Name,
    pasture_culture: Name,
    pasture: Name,
    fishing_boats_production: Name,
    camp_food: Name,
    camp_production: Name,
    camp: Name,
    quarry_faith: Name,
    quarry: Name,
    plantation_culture: Name,
    resource_mine_faith: Name,
    resource_mine_gold: Name,
    fishing_boats_culture: Name,
    shrine_production: Name,
    temple_production: Name,
    shrine_gold: Name,
    temple_gold: Name,
    mine: Name,
    strategic_improved_production: Name,
    strategic_improved_faith: Name,
    quarry_production: Name,
    plantation_food: Name,
    plantation_gold: Name,
    camp_gold: Name,
    fishing_boats_food: Name,
    fishing_boats_gold: Name,
    lumber_mill_production: Name,
    oil_improvement_production: Name,
    farm_adjacency_food: Name,
    farm_pair_adjacency_food: Name,
    city_science_pct: Name,
    city_culture_pct: Name,
    holy_site_city_science_pct: Name,
    stock_exchange_city_gold_pct: Name,
    factory_city_production_pct: Name,
    empire_science_pct: Name,
    empire_production_pct: Name,
    foreign_continent_gold_pct: Name,
    foreign_continent_production_pct: Name,
    conquered_city_production_pct: Name,
    improved_strategic_production: Name,
    happy_science_pct: Name,
    happy_production_pct: Name,
    university_of_sankore: Name,
    incoming_route_city_science: Name,
    governor_foreign_continent_yields_pct: Name,
    science_per_pop: Name,
    culture_per_pop: Name,
    gold_per_pop: Name,
    specialty_district_faith: Name,
    power_plant_production: Name,
    renewable_gold: Name,
    science_pct: Name,
    culture_pct: Name,
    commercial_hub: Name,
    government_plaza: Name,
    diplomatic_quarter: Name,
    stock_exchange: Name,
    factory: Name,
    hydroelectric_dam: Name,
    allied_suzerain_trade_food: Name,
    allied_suzerain_trade_production: Name,
    incoming_foreign_trade_gold: Name,
    city_production_pct: Name,
    city_faith_pct: Name,
    reeds_production: Name,
    volcanic_geothermal_faith: Name,
    breathtaking_appeal_faith: Name,
    unimproved_feature_gold: Name,
    city_park: Name,
    cereal_resource_food: Name,
    fresh_water_tile_food: Name,
    coast_tile_food: Name,
    coast_tile_gold: Name,
    unimproved_coast_production: Name,
    coastal_resource_production: Name,
    rainforest_marsh_science: Name,
    reef_science: Name,
    coast_resource_science: Name,
    passable_feature_culture: Name,
    passable_feature_faith: Name,
    breathtaking_adjacent_food: Name,
    breathtaking_adjacent_production: Name,
    breathtaking_adjacent_gold: Name,
    breathtaking_adjacent_science: Name,
    breathtaking_adjacent_culture: Name,
    breathtaking_adjacent_faith: Name,
    charming_adjacent_food: Name,
    charming_adjacent_gold: Name,
    charming_adjacent_science: Name,
    charming_adjacent_faith: Name,
    city_floodplain_science: Name,
    city_floodplain_production: Name,
    city_coast_science: Name,
    city_coast_culture: Name,
    city_coast_faith: Name,
    city_desert_food: Name,
    city_desert_production: Name,
    city_desert_gold: Name,
    city_rainforest_culture: Name,
    city_rainforest_production: Name,
    city_tundra_food: Name,
    city_tundra_production: Name,
    city_tundra_culture: Name,
    city_mine_quarry_production: Name,
    amani: Name,
    archaeological_museum: Name,
    coast: Name,
    national_park: Name,
    antiquity_site: Name,
    shipwreck: Name,
    industry: Name,
    seaside_resort: Name,
    volcanic_soil: Name,
    archaeological_dig: Name,
    shipwreck_excavation: Name,
    hill_farms: Name,
    national_parks: Name,
    industrialization: Name,
    coal_power_plant: Name,
    oil_power_plant: Name,
    nuclear_power_plant: Name,
    amundsen_scott_research_station: Name,
    snow_condition_double: Name,
    snow: Name,
    capture_city_production_pct: Name,
    relic_faith_pct: Name,
    harbor: Name,
    campus: Name,
    rapid_deployment: Name,
}

impl CityYieldNames {
    #[inline]
    fn get() -> &'static Self {
        static NAMES: std::sync::OnceLock<CityYieldNames> = std::sync::OnceLock::new();
        NAMES.get_or_init(|| Self {
            nazca_line: Name::new("nazca_line"),
            farm: Name::new("farm"),
            farm_food: Name::new("farm_food"),
            hacienda: Name::new("hacienda"),
            outback_station: Name::new("outback_station"),
            seastead: Name::new("seastead"),
            plantation: Name::new("plantation"),
            fishing_boats: Name::new("fishing_boats"),
            fishery: Name::new("fishery"),
            lake: Name::new("lake"),
            preserve: Name::new("preserve"),
            encampment: Name::new("encampment"),
            capital_gold: Name::new("capital_gold"),
            capital_faith: Name::new("capital_faith"),
            city_food: Name::new("city_food"),
            city_production: Name::new("city_production"),
            city_gold: Name::new("city_gold"),
            city_science: Name::new("city_science"),
            city_culture: Name::new("city_culture"),
            city_faith: Name::new("city_faith"),
            neighborhood: Name::new("neighborhood"),
            neighborhood_gold: Name::new("neighborhood_gold"),
            neighborhood_food: Name::new("neighborhood_food"),
            neighborhood_production: Name::new("neighborhood_production"),
            neighborhood_breathtaking_food: Name::new("neighborhood_breathtaking_food"),
            neighborhood_breathtaking_production: Name::new("neighborhood_breathtaking_production"),
            holy_building_culture: Name::new("holy_building_culture"),
            shrine_food: Name::new("shrine_food"),
            temple_food: Name::new("temple_food"),
            shrine: Name::new("shrine"),
            temple: Name::new("temple"),
            wonder_faith: Name::new("wonder_faith"),
            holy_site_production_from_adjacency: Name::new("holy_site_production_from_adjacency"),
            holy_site: Name::new("holy_site"),
            pasture_culture: Name::new("pasture_culture"),
            pasture: Name::new("pasture"),
            fishing_boats_production: Name::new("fishing_boats_production"),
            camp_food: Name::new("camp_food"),
            camp_production: Name::new("camp_production"),
            camp: Name::new("camp"),
            quarry_faith: Name::new("quarry_faith"),
            quarry: Name::new("quarry"),
            plantation_culture: Name::new("plantation_culture"),
            resource_mine_faith: Name::new("resource_mine_faith"),
            resource_mine_gold: Name::new("resource_mine_gold"),
            fishing_boats_culture: Name::new("fishing_boats_culture"),
            shrine_production: Name::new("shrine_production"),
            temple_production: Name::new("temple_production"),
            shrine_gold: Name::new("shrine_gold"),
            temple_gold: Name::new("temple_gold"),
            mine: Name::new("mine"),
            strategic_improved_production: Name::new("strategic_improved_production"),
            strategic_improved_faith: Name::new("strategic_improved_faith"),
            quarry_production: Name::new("quarry_production"),
            plantation_food: Name::new("plantation_food"),
            plantation_gold: Name::new("plantation_gold"),
            camp_gold: Name::new("camp_gold"),
            fishing_boats_food: Name::new("fishing_boats_food"),
            fishing_boats_gold: Name::new("fishing_boats_gold"),
            lumber_mill_production: Name::new("lumber_mill_production"),
            oil_improvement_production: Name::new("oil_improvement_production"),
            farm_adjacency_food: Name::new("farm_adjacency_food"),
            farm_pair_adjacency_food: Name::new("farm_pair_adjacency_food"),
            city_science_pct: Name::new("city_science_pct"),
            city_culture_pct: Name::new("city_culture_pct"),
            holy_site_city_science_pct: Name::new("holy_site_city_science_pct"),
            stock_exchange_city_gold_pct: Name::new("stock_exchange_city_gold_pct"),
            factory_city_production_pct: Name::new("factory_city_production_pct"),
            empire_science_pct: Name::new("empire_science_pct"),
            empire_production_pct: Name::new("empire_production_pct"),
            foreign_continent_gold_pct: Name::new("foreign_continent_gold_pct"),
            foreign_continent_production_pct: Name::new("foreign_continent_production_pct"),
            conquered_city_production_pct: Name::new("conquered_city_production_pct"),
            improved_strategic_production: Name::new("improved_strategic_production"),
            happy_science_pct: Name::new("happy_science_pct"),
            happy_production_pct: Name::new("happy_production_pct"),
            university_of_sankore: Name::new("university_of_sankore"),
            incoming_route_city_science: Name::new("incoming_route_city_science"),
            governor_foreign_continent_yields_pct: Name::new(
                "governor_foreign_continent_yields_pct",
            ),
            science_per_pop: Name::new("science_per_pop"),
            culture_per_pop: Name::new("culture_per_pop"),
            gold_per_pop: Name::new("gold_per_pop"),
            specialty_district_faith: Name::new("specialty_district_faith"),
            power_plant_production: Name::new("power_plant_production"),
            renewable_gold: Name::new("renewable_gold"),
            science_pct: Name::new("science_pct"),
            culture_pct: Name::new("culture_pct"),
            commercial_hub: Name::new("commercial_hub"),
            government_plaza: Name::new("government_plaza"),
            diplomatic_quarter: Name::new("diplomatic_quarter"),
            stock_exchange: Name::new("stock_exchange"),
            factory: Name::new("factory"),
            hydroelectric_dam: Name::new("hydroelectric_dam"),
            allied_suzerain_trade_food: Name::new("allied_suzerain_trade_food"),
            allied_suzerain_trade_production: Name::new("allied_suzerain_trade_production"),
            incoming_foreign_trade_gold: Name::new("incoming_foreign_trade_gold"),
            city_production_pct: Name::new("city_production_pct"),
            city_faith_pct: Name::new("city_faith_pct"),
            reeds_production: Name::new("reeds_production"),
            volcanic_geothermal_faith: Name::new("volcanic_geothermal_faith"),
            breathtaking_appeal_faith: Name::new("breathtaking_appeal_faith"),
            unimproved_feature_gold: Name::new("unimproved_feature_gold"),
            city_park: Name::new("city_park"),
            cereal_resource_food: Name::new("cereal_resource_food"),
            fresh_water_tile_food: Name::new("fresh_water_tile_food"),
            coast_tile_food: Name::new("coast_tile_food"),
            coast_tile_gold: Name::new("coast_tile_gold"),
            unimproved_coast_production: Name::new("unimproved_coast_production"),
            coastal_resource_production: Name::new("coastal_resource_production"),
            rainforest_marsh_science: Name::new("rainforest_marsh_science"),
            reef_science: Name::new("reef_science"),
            coast_resource_science: Name::new("coast_resource_science"),
            passable_feature_culture: Name::new("passable_feature_culture"),
            passable_feature_faith: Name::new("passable_feature_faith"),
            breathtaking_adjacent_food: Name::new("breathtaking_adjacent_food"),
            breathtaking_adjacent_production: Name::new("breathtaking_adjacent_production"),
            breathtaking_adjacent_gold: Name::new("breathtaking_adjacent_gold"),
            breathtaking_adjacent_science: Name::new("breathtaking_adjacent_science"),
            breathtaking_adjacent_culture: Name::new("breathtaking_adjacent_culture"),
            breathtaking_adjacent_faith: Name::new("breathtaking_adjacent_faith"),
            charming_adjacent_food: Name::new("charming_adjacent_food"),
            charming_adjacent_gold: Name::new("charming_adjacent_gold"),
            charming_adjacent_science: Name::new("charming_adjacent_science"),
            charming_adjacent_faith: Name::new("charming_adjacent_faith"),
            city_floodplain_science: Name::new("city_floodplain_science"),
            city_floodplain_production: Name::new("city_floodplain_production"),
            city_coast_science: Name::new("city_coast_science"),
            city_coast_culture: Name::new("city_coast_culture"),
            city_coast_faith: Name::new("city_coast_faith"),
            city_desert_food: Name::new("city_desert_food"),
            city_desert_production: Name::new("city_desert_production"),
            city_desert_gold: Name::new("city_desert_gold"),
            city_rainforest_culture: Name::new("city_rainforest_culture"),
            city_rainforest_production: Name::new("city_rainforest_production"),
            city_tundra_food: Name::new("city_tundra_food"),
            city_tundra_production: Name::new("city_tundra_production"),
            city_tundra_culture: Name::new("city_tundra_culture"),
            city_mine_quarry_production: Name::new("city_mine_quarry_production"),
            amani: Name::new("amani"),
            archaeological_museum: Name::new("archaeological_museum"),
            coast: Name::new("coast"),
            national_park: Name::new("national_park"),
            antiquity_site: Name::new("antiquity_site"),
            shipwreck: Name::new("shipwreck"),
            industry: Name::new("industry"),
            seaside_resort: Name::new("seaside_resort"),
            volcanic_soil: Name::new("volcanic_soil"),
            archaeological_dig: Name::new("archaeological_dig"),
            shipwreck_excavation: Name::new("shipwreck_excavation"),
            hill_farms: Name::new("hill_farms"),
            national_parks: Name::new("national_parks"),
            industrialization: Name::new("industrialization"),
            coal_power_plant: Name::new("coal_power_plant"),
            oil_power_plant: Name::new("oil_power_plant"),
            nuclear_power_plant: Name::new("nuclear_power_plant"),
            amundsen_scott_research_station: Name::new("amundsen_scott_research_station"),
            snow_condition_double: Name::new("snow_condition_double"),
            snow: Name::new("snow"),
            capture_city_production_pct: Name::new("capture_city_production_pct"),
            relic_faith_pct: Name::new("relic_faith_pct"),
            harbor: Name::new("harbor"),
            campus: Name::new("campus"),
            rapid_deployment: Name::new("rapid_deployment"),
        })
    }
}

/// Amenities over a city's need at which it is Euphoric, a level the league's
/// rules add over Ecstatic. Its yields are Ecstatic's.
const EUPHORIC_AMENITIES: i64 = 8;

const WYT_T_WATER: u8 = 1;
const WYT_T_PASSABLE: u8 = 2;
const WYT_T_COAST_OR_LAKE: u8 = 4;
const WYT_T_UNKNOWN: u8 = 8;

const WYT_F_FLOODPLAIN: u8 = 1;
const WYT_F_REEDS: u8 = 2;
const WYT_F_VOLC_GEO: u8 = 4;
const WYT_F_JUNGLE_MARSH: u8 = 8;
const WYT_F_REEF: u8 = 16;
const WYT_F_IMPASSABLE: u8 = 32;

#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq)]
enum ImpYieldKind {
    Other = 0,
    Mine,
    Pasture,
    Quarry,
    Plantation,
    Camp,
    FishingBoats,
    Seastead,
    LumberMill,
    Oil,
    Farm,
    Pairidaeza,
    Sphinx,
    Kurgan,
    Mound,
    Monastery,
    ColossalHead,
    Mahavihara,
    Moai,
    Mekewap,
    TradingDome,
    Batey,
    RockHewnChurch,
    Ziggurat,
    GreatWall,
    Chateau,
    GolfCourse,
    Hacienda,
    IceHockeyRink,
    Kampung,
    Mission,
    NubianPyramid,
    OpenAirMuseum,
    OutbackStation,
    Polder,
    Stepwell,
    TerraceFarm,
}

impl ImpYieldKind {
    fn from_str(s: &str) -> Self {
        match s {
            "mine" => Self::Mine,
            "pasture" => Self::Pasture,
            "quarry" => Self::Quarry,
            "plantation" => Self::Plantation,
            "camp" => Self::Camp,
            "fishing_boats" => Self::FishingBoats,
            "seastead" => Self::Seastead,
            "lumber_mill" => Self::LumberMill,
            "oil_well" | "offshore_oil_rig" => Self::Oil,
            "farm" => Self::Farm,
            "pairidaeza" => Self::Pairidaeza,
            "sphinx" => Self::Sphinx,
            "kurgan" => Self::Kurgan,
            "mound" => Self::Mound,
            "monastery" => Self::Monastery,
            "colossal_head" => Self::ColossalHead,
            "mahavihara" => Self::Mahavihara,
            "moai" => Self::Moai,
            "mekewap" => Self::Mekewap,
            "trading_dome" => Self::TradingDome,
            "batey" => Self::Batey,
            "rock_hewn_church" => Self::RockHewnChurch,
            "ziggurat" => Self::Ziggurat,
            "great_wall" => Self::GreatWall,
            "chateau" => Self::Chateau,
            "golf_course" => Self::GolfCourse,
            "hacienda" => Self::Hacienda,
            "ice_hockey_rink" => Self::IceHockeyRink,
            "kampung" => Self::Kampung,
            "mission" => Self::Mission,
            "nubian_pyramid" => Self::NubianPyramid,
            "open_air_museum" => Self::OpenAirMuseum,
            "outback_station" => Self::OutbackStation,
            "polder" => Self::Polder,
            "stepwell" => Self::Stepwell,
            "terrace_farm" => Self::TerraceFarm,
            _ => Self::Other,
        }
    }
}

#[derive(Clone, Copy)]
struct FeatureYieldInfo {
    yields: Yields,
    adjacent_yields: Yields,
    natural_wonder: bool,
    doubles_adjacent_ground: bool,
}

/// One of the six yields a city makes, by its name in an effect key.
#[derive(Clone, Copy, Debug)]
enum CityYieldKind {
    Food,
    Production,
    Gold,
    Science,
    Culture,
    Faith,
}

impl CityYieldKind {
    fn named(name: &str) -> Option<Self> {
        Some(match name {
            "food" => Self::Food,
            "production" => Self::Production,
            "gold" => Self::Gold,
            "science" => Self::Science,
            "culture" => Self::Culture,
            "faith" => Self::Faith,
            _ => return None,
        })
    }

    fn of(self, yields: &mut Yields) -> &mut f64 {
        match self {
            Self::Food => &mut yields.food,
            Self::Production => &mut yields.production,
            Self::Gold => &mut yields.gold,
            Self::Science => &mut yields.science,
            Self::Culture => &mut yields.culture,
            Self::Faith => &mut yields.faith,
        }
    }
}

#[derive(Clone, Copy, Default)]
struct PolicyCityYieldEffects {
    capital_gold: f64,
    capital_faith: f64,
    city_production: f64,
    city_science_pct: f64,
    city_culture_pct: f64,
    holy_site_city_science_pct: f64,
    stock_exchange_city_gold_pct: f64,
    factory_city_production_pct: f64,
    foreign_continent_gold_pct: f64,
    foreign_continent_production_pct: f64,
    conquered_city_production_pct: f64,
    has_neighborhood_policy: bool,
    neighborhood_gold: f64,
    neighborhood_food: f64,
    neighborhood_production: f64,
    neighborhood_breathtaking_food: f64,
    neighborhood_breathtaking_production: f64,
}

impl PolicyCityYieldEffects {
    #[inline]
    fn add_assign(&mut self, other: &Self) {
        self.capital_gold += other.capital_gold;
        self.capital_faith += other.capital_faith;
        self.city_production += other.city_production;
        self.city_science_pct += other.city_science_pct;
        self.city_culture_pct += other.city_culture_pct;
        self.holy_site_city_science_pct += other.holy_site_city_science_pct;
        self.stock_exchange_city_gold_pct += other.stock_exchange_city_gold_pct;
        self.factory_city_production_pct += other.factory_city_production_pct;
        self.foreign_continent_gold_pct += other.foreign_continent_gold_pct;
        self.foreign_continent_production_pct += other.foreign_continent_production_pct;
        self.conquered_city_production_pct += other.conquered_city_production_pct;
        if other.has_neighborhood_policy {
            self.has_neighborhood_policy = true;
            self.neighborhood_gold += other.neighborhood_gold;
            self.neighborhood_food += other.neighborhood_food;
            self.neighborhood_production += other.neighborhood_production;
            self.neighborhood_breathtaking_food += other.neighborhood_breathtaking_food;
            self.neighborhood_breathtaking_production += other.neighborhood_breathtaking_production;
        }
    }
}

#[derive(Clone, Copy, Default)]
struct CityGovernorYieldEffects {
    incoming_foreign_trade_gold: f64,
    science_per_pop: f64,
    culture_per_pop: f64,
    gold_per_pop: f64,
    specialty_district_faith: f64,
    power_plant_production: f64,
    renewable_gold: f64,
    science_pct: f64,
    culture_pct: f64,
}

impl CityGovernorYieldEffects {
    #[inline]
    fn add_assign(&mut self, other: &Self) {
        self.incoming_foreign_trade_gold += other.incoming_foreign_trade_gold;
        self.science_per_pop += other.science_per_pop;
        self.culture_per_pop += other.culture_per_pop;
        self.gold_per_pop += other.gold_per_pop;
        self.specialty_district_faith += other.specialty_district_faith;
        self.power_plant_production += other.power_plant_production;
        self.renewable_gold += other.renewable_gold;
        self.science_pct += other.science_pct;
        self.culture_pct += other.culture_pct;
    }

    fn from_effects(effects: &crate::effect_map::EffectMap, names: &CityYieldNames) -> Self {
        let mut out = Self::default();
        if effects.is_empty() {
            return out;
        }
        for (key, value) in effects.iter_named() {
            if key == names.incoming_foreign_trade_gold {
                out.incoming_foreign_trade_gold += value;
            } else if key == names.science_per_pop {
                out.science_per_pop += value;
            } else if key == names.culture_per_pop {
                out.culture_per_pop += value;
            } else if key == names.gold_per_pop {
                out.gold_per_pop += value;
            } else if key == names.specialty_district_faith {
                out.specialty_district_faith += value;
            } else if key == names.power_plant_production {
                out.power_plant_production += value;
            } else if key == names.renewable_gold {
                out.renewable_gold += value;
            } else if key == names.science_pct {
                out.science_pct += value;
            } else if key == names.culture_pct {
                out.culture_pct += value;
            }
        }
        out
    }

    #[inline]
    fn is_non_zero(&self) -> bool {
        self.incoming_foreign_trade_gold != 0.0
            || self.science_per_pop != 0.0
            || self.culture_per_pop != 0.0
            || self.gold_per_pop != 0.0
            || self.specialty_district_faith != 0.0
            || self.power_plant_production != 0.0
            || self.renewable_gold != 0.0
            || self.science_pct != 0.0
            || self.culture_pct != 0.0
    }
}

pub(in crate::game) const CS_BONUS_NAN_MADOL: u16 = 1 << 0;
pub(in crate::game) const CS_BONUS_ANSHAN: u16 = 1 << 1;
pub(in crate::game) const CS_BONUS_KANDY: u16 = 1 << 2;
pub(in crate::game) const CS_BONUS_JOHANNESBURG: u16 = 1 << 3;
pub(in crate::game) const CS_BONUS_SINGAPORE: u16 = 1 << 4;
pub(in crate::game) const CS_BONUS_CHINGUETTI: u16 = 1 << 5;
pub(in crate::game) const CS_BONUS_HUNZA: u16 = 1 << 6;
pub(in crate::game) const CS_BONUS_KUMASI: u16 = 1 << 7;
pub(in crate::game) const CS_BONUS_VENICE: u16 = 1 << 8;
pub(in crate::game) const CS_BONUS_STOCKHOLM: u16 = 1 << 9;
pub(in crate::game) const CS_BONUS_BOLOGNA: u16 = 1 << 10;
pub(in crate::game) const CS_BONUS_AUCKLAND: u16 = 1 << 11;
pub(in crate::game) const CS_BONUS_GENEVA: u16 = 1 << 12;
pub(in crate::game) const CS_BONUS_TARUGA: u16 = 1 << 13;
const CS_BONUS_ALL_CITY_YIELDS: u16 = CS_BONUS_NAN_MADOL
    | CS_BONUS_ANSHAN
    | CS_BONUS_KANDY
    | CS_BONUS_JOHANNESBURG
    | CS_BONUS_SINGAPORE
    | CS_BONUS_CHINGUETTI
    | CS_BONUS_HUNZA
    | CS_BONUS_KUMASI
    | CS_BONUS_VENICE
    | CS_BONUS_AUCKLAND
    | CS_BONUS_GENEVA
    | CS_BONUS_TARUGA;

#[derive(Clone, Copy, Default)]
struct ImpTreeBonusRow {
    mine_production: f64,
    pasture_food: f64,
    pasture_production: f64,
    quarry_production: f64,
    plantation_food: f64,
    plantation_gold: f64,
    camp_food: f64,
    camp_production: f64,
    camp_gold: f64,
    fishing_boats_food: f64,
    fishing_boats_gold: f64,
    fishing_boats_production: f64,
    lumber_mill_production: f64,
    oil_improvement_production: f64,
    farm_adjacency_food: f64,
    farm_pair_adjacency_food: f64,
}

impl ImpTreeBonusRow {
    fn from_effects(effects: &BTreeMap<String, f64>) -> Option<Self> {
        if effects.is_empty() {
            return None;
        }
        let mut r = Self::default();
        let mut any = false;
        for (key, &value) in effects {
            match key.as_str() {
                "mine_production" => {
                    r.mine_production += value;
                    any = true;
                }
                "pasture_food" => {
                    r.pasture_food += value;
                    any = true;
                }
                "pasture_production" => {
                    r.pasture_production += value;
                    any = true;
                }
                "quarry_production" => {
                    r.quarry_production += value;
                    any = true;
                }
                "plantation_food" => {
                    r.plantation_food += value;
                    any = true;
                }
                "plantation_gold" => {
                    r.plantation_gold += value;
                    any = true;
                }
                "camp_food" => {
                    r.camp_food += value;
                    any = true;
                }
                "camp_production" => {
                    r.camp_production += value;
                    any = true;
                }
                "camp_gold" => {
                    r.camp_gold += value;
                    any = true;
                }
                "fishing_boats_food" => {
                    r.fishing_boats_food += value;
                    any = true;
                }
                "fishing_boats_gold" => {
                    r.fishing_boats_gold += value;
                    any = true;
                }
                "fishing_boats_production" => {
                    r.fishing_boats_production += value;
                    any = true;
                }
                "lumber_mill_production" => {
                    r.lumber_mill_production += value;
                    any = true;
                }
                "oil_improvement_production" => {
                    r.oil_improvement_production += value;
                    any = true;
                }
                "farm_adjacency_food" => {
                    r.farm_adjacency_food += value;
                    any = true;
                }
                "farm_pair_adjacency_food" => {
                    r.farm_pair_adjacency_food += value;
                    any = true;
                }
                _ => {}
            }
        }
        any.then_some(r)
    }
}

#[derive(Clone, Copy, Default)]
struct CivCityYields {
    city_food: f64,
    city_production: f64,
    city_gold: f64,
    city_science: f64,
    city_culture: f64,
    city_faith: f64,
    science_pct: f64,
    happy_science_pct: f64,
    happy_production_pct: f64,
    is_mali: bool,
    is_gaul: bool,
    leader: Option<leader_yields::LeaderYields>,
}

/// ★ A pantheon's improvement bonus is a plot yield in Civilization VI: every
/// one of these rows is `MODIFIER_CITY_PLOT_YIELDS_ADJUST_PLOT_YIELD`
/// (`EFFECT_ADJUST_PLOT_YIELD` on the city's plots), so it is paid only while
/// a citizen works the plot. CIVVIS once added it to the city per improved
/// plot in the territory, worked or not.
fn add_pantheon_plot_yields(
    p: &PantheonCityYields,
    improvement: Name,
    resource: Option<Name>,
    tables: &WorkedYieldTables,
    names: &CityYieldNames,
    ys: &mut Yields,
) {
    if improvement == names.pasture {
        ys.culture += p.pasture_culture;
    } else if improvement == names.fishing_boats {
        ys.production += p.fishing_boats_production;
        ys.culture += p.fishing_boats_culture;
    } else if improvement == names.camp {
        ys.food += p.camp_food;
        ys.production += p.camp_production;
        ys.gold += p.camp_gold;
    } else if improvement == names.quarry {
        ys.faith += p.quarry_faith;
        ys.production += p.quarry_production;
    } else if improvement == names.plantation {
        ys.culture += p.plantation_culture;
    }
    let class = resource
        .and_then(|resource| tables.resource_class.get(resource.id() as usize).copied())
        .unwrap_or(0);
    // Religious Idols: a Mine over a bonus or luxury resource.
    if improvement == names.mine && (class == 1 || class == 2) {
        ys.faith += p.resource_mine_faith;
        ys.gold += p.resource_mine_gold;
    }
    // God of Craftsmen: any improved strategic resource.
    if class == 3 {
        ys.production += p.strategic_production;
        ys.faith += p.strategic_faith;
    }
}

#[derive(Clone, Copy, Default)]
struct PantheonCityYields {
    pasture_culture: f64,
    fishing_boats_production: f64,
    camp_food: f64,
    camp_production: f64,
    camp_gold: f64,
    fishing_boats_culture: f64,
    quarry_faith: f64,
    quarry_production: f64,
    plantation_culture: f64,
    resource_mine_faith: f64,
    resource_mine_gold: f64,
    strategic_production: f64,
    strategic_faith: f64,
}

struct GovernorYieldEntry {
    base: CityGovernorYieldEffects,
    promotions: Vec<(String, CityGovernorYieldEffects)>,
}

#[derive(Clone, Copy, Default)]
struct GovernorTileYieldEffects {
    unimproved_feature_gold: f64,
    renewable_gold: f64,
    fishery: f64,
    city_park: f64,
}

impl GovernorTileYieldEffects {
    fn from_effects(effects: &crate::effect_map::EffectMap, names: &CityYieldNames) -> Self {
        if effects.is_empty() {
            return Self::default();
        }
        Self {
            unimproved_feature_gold: effects
                .get_name(names.unimproved_feature_gold)
                .unwrap_or(0.0),
            renewable_gold: effects.get_name(names.renewable_gold).unwrap_or(0.0),
            fishery: effects.get_name(names.fishery).unwrap_or(0.0),
            city_park: effects.get_name(names.city_park).unwrap_or(0.0),
        }
    }

    #[inline]
    fn is_non_zero(&self) -> bool {
        self.unimproved_feature_gold != 0.0
            || self.renewable_gold != 0.0
            || self.fishery != 0.0
            || self.city_park != 0.0
    }
}

struct GovernorTileYieldEntry {
    base: GovernorTileYieldEffects,
    promotions: Vec<(String, GovernorTileYieldEffects)>,
}

#[derive(Clone, Copy, Default)]
struct BuildingTileYieldEffects {
    cereal_resource_food: f64,
    fresh_water_tile_food: f64,
    coast_tile_food: f64,
    coast_tile_gold: f64,
    unimproved_coast_production: f64,
    coastal_resource_production: f64,
    rainforest_marsh_science: f64,
    reef_science: f64,
    coast_resource_science: f64,
    passable_feature_culture: f64,
    passable_feature_faith: f64,
    breathtaking_adjacent_food: f64,
    breathtaking_adjacent_production: f64,
    breathtaking_adjacent_gold: f64,
    breathtaking_adjacent_science: f64,
    breathtaking_adjacent_culture: f64,
    breathtaking_adjacent_faith: f64,
    charming_adjacent_food: f64,
    charming_adjacent_gold: f64,
    charming_adjacent_science: f64,
    charming_adjacent_faith: f64,
}

#[derive(Clone, Copy, Default)]
struct WonderTileYieldEffects {
    city_floodplain_science: f64,
    city_floodplain_production: f64,
    city_coast_science: f64,
    city_coast_culture: f64,
    city_coast_faith: f64,
    city_desert_food: f64,
    city_desert_production: f64,
    city_desert_gold: f64,
    city_rainforest_culture: f64,
    city_rainforest_production: f64,
    city_tundra_food: f64,
    city_tundra_production: f64,
    city_tundra_culture: f64,
    city_mine_quarry_production: f64,
}

const WYT_NO_BIT: u8 = 255;
const WYT_SLOW_BIT: u8 = 254;
type GatedResourceMeta = (Name, u8, u8, Option<Name>, Option<Name>);

pub(crate) struct WorkedYieldTables {
    terrain_yield_slot: Vec<u16>,
    terrain_yield_entries: Vec<Yields>,
    terrain_flags: Vec<u8>,
    feature_has_adj: Vec<bool>,
    feature_flags: Vec<u8>,
    feature_info_slot: Vec<u16>,
    feature_info_entries: Vec<FeatureYieldInfo>,
    resource_yield_slot: Vec<u16>,
    resource_yield_entries: Vec<Yields>,
    known_resources: Vec<bool>,
    /// `(resource_name, tech_bit, civic_bit, tech_name, civic_name)` where
    /// `WYT_NO_BIT` = no gate, `0..128` = bit index, `WYT_SLOW_BIT` = fallback.
    gated_resources: Vec<GatedResourceMeta>,
    resource_cereal: Vec<bool>,
    /// 0 = other, 1 = luxury, 2 = bonus, 3 = strategic (indexed by `Name::id()`).
    resource_class: Vec<u8>,
    improvement_yield_slot: Vec<u16>,
    improvement_yield_entries: Vec<Yields>,
    imp_yield_kind: Vec<ImpYieldKind>,
    imp_renewable: Vec<bool>,
    imp_unworkable: Vec<bool>,
    imp_appeal_slot: Vec<u16>,
    imp_appeal_entries: Vec<(f64, f64, f64, f64)>,
    land_improvements: Vec<(Name, usize)>,
    water_improvements: Vec<(Name, usize)>,
    builder_land_improvements: Vec<(Name, usize)>,
    builder_water_improvements: Vec<(Name, usize)>,
    park_builder_buildable: bool,
    improvement_has_replacement: Vec<bool>,
    improvement_replacements: Vec<(usize, String)>,
    imp_tree_fits_bits: bool,
    imp_tech_bitmask: u128,
    imp_civic_bitmask: u128,
    imp_tech_slot: [u16; 128],
    imp_civic_slot: [u16; 128],
    imp_tree_rows: Vec<ImpTreeBonusRow>,
    building_tile_yield_slot: Vec<Option<u16>>,
    building_tile_yield_entries: Vec<BuildingTileYieldEffects>,
    building_food: Vec<f64>,
    palace_yields: Yields,
    wonder_tile_yield_slot: Vec<Option<u16>>,
    wonder_tile_yield_entries: Vec<WonderTileYieldEffects>,
    wonder_non_regional_slot: Vec<u16>,
    wonder_non_regional_entries: Vec<Yields>,
    wonder_local_pct_slot: Vec<u16>,
    wonder_local_pct_entries: Vec<[f64; 4]>,
    policy_city_yield_slot: Vec<u16>,
    policy_city_yield_entries: Vec<PolicyCityYieldEffects>,
    /// What cards pay a city for having a district: the effect, the district
    /// and which yield. Empty in the shipped rules.
    policy_district_yields: Vec<(Name, Name, CityYieldKind)>,
    /// Indexed by `belief.id()`: slot into `belief_city_yield_entries`.
    belief_city_yield_slot: Vec<u16>,
    /// Dense `[holy_building_culture, shrine_food, temple_food, wonder_faith, work_ethic,
    /// shrine_production, temple_production, shrine_gold, temple_gold]`.
    belief_city_yield_entries: Vec<[f64; 9]>,
    /// Indexed by `rules.beliefs.pantheon` position (`player_fast.pantheon_idx`).
    pantheon_city_yields: Vec<Option<PantheonCityYields>>,
    /// Indexed by `rules.beliefs.pantheon` position (`player_fast.pantheon_idx`):
    /// `[reeds_production, volcanic_geothermal_faith, breathtaking_appeal_faith]`.
    pantheon_tile_yields: Vec<Option<[f64; 3]>>,
    /// The same for the plot tests of the league's pantheons.
    pantheon_ground: Vec<Option<PantheonGround>>,
    /// Indexed by `rules.civs` position (`player_fast.civ_idx`).
    civ_city_yields: Vec<Option<CivCityYields>>,
    /// Indexed by governor `Name::id()` (`u16::MAX` = absent).
    governor_yield_slot: Vec<u16>,
    governor_yield_entries: Vec<GovernorYieldEntry>,
    /// Indexed by governor `Name::id()` (`u16::MAX` = absent).
    governor_tile_yield_slot: Vec<u16>,
    governor_tile_yield_entries: Vec<GovernorTileYieldEntry>,
    /// Bitmask of `CS_BONUS_*` city-states present as implemented seats with a
    /// bonus in `rules.city_states.roster`.
    implemented_cs_bonus_mask: u16,
}

impl WorkedYieldTables {
    fn build(rules: &crate::rules::Rules) -> Self {
        let mut terrain_yield_slot: Vec<u16> = Vec::new();
        let mut terrain_yield_entries: Vec<Yields> = Vec::with_capacity(rules.terrains.len());
        let mut terrain_flags = Vec::new();
        for (&name, spec) in &rules.terrains {
            let id = name.id() as usize;
            if id >= terrain_yield_slot.len() {
                terrain_yield_slot.resize(id + 1, u16::MAX);
                terrain_flags.resize(id + 1, 0);
            }
            if let Ok(slot) = u16::try_from(terrain_yield_entries.len()) {
                if slot < u16::MAX {
                    terrain_yield_slot[id] = slot;
                    terrain_yield_entries.push(spec.yields);
                }
            }
            let mut flags = 0u8;
            if spec.water {
                flags |= WYT_T_WATER;
            }
            if spec.passable {
                flags |= WYT_T_PASSABLE;
            }
            if matches!(name.as_str(), "coast" | "lake") {
                flags |= WYT_T_COAST_OR_LAKE;
            }
            if spec.unknown {
                flags |= WYT_T_UNKNOWN;
            }
            terrain_flags[id] = flags;
        }

        let mut feature_has_adj = Vec::new();
        let mut feature_flags = Vec::new();
        let mut feature_info_slot: Vec<u16> = Vec::new();
        let mut feature_info_entries: Vec<FeatureYieldInfo> =
            Vec::with_capacity(rules.features.len());
        for (&name, spec) in &rules.features {
            let id = name.id() as usize;
            if id >= feature_info_slot.len() {
                feature_info_slot.resize(id + 1, u16::MAX);
                feature_has_adj.resize(id + 1, false);
                feature_flags.resize(id + 1, 0);
            }
            let adj = spec.adjacent_yields;
            let has_adj = adj.food != 0.0
                || adj.production != 0.0
                || adj.gold != 0.0
                || adj.science != 0.0
                || adj.culture != 0.0
                || adj.faith != 0.0;
            feature_has_adj[id] = has_adj || spec.doubles_adjacent_ground;
            let mut flags = 0u8;
            let s = name.as_str();
            if matches!(
                s,
                "floodplains" | "grassland_floodplains" | "plains_floodplains"
            ) {
                flags |= WYT_F_FLOODPLAIN;
            }
            if matches!(s, "marsh" | "oasis" | "floodplains") {
                flags |= WYT_F_REEDS;
            }
            if matches!(s, "geothermal_fissure" | "volcanic_soil") {
                flags |= WYT_F_VOLC_GEO;
            }
            if matches!(s, "jungle" | "marsh") {
                flags |= WYT_F_JUNGLE_MARSH;
            }
            if matches!(s, "reef" | "great_barrier_reef") {
                flags |= WYT_F_REEF;
            }
            if spec.impassable {
                flags |= WYT_F_IMPASSABLE;
            }
            feature_flags[id] = flags;
            if let Ok(slot) = u16::try_from(feature_info_entries.len()) {
                if slot < u16::MAX {
                    feature_info_slot[id] = slot;
                    feature_info_entries.push(FeatureYieldInfo {
                        yields: spec.yields,
                        adjacent_yields: adj,
                        natural_wonder: spec.natural_wonder,
                        doubles_adjacent_ground: spec.doubles_adjacent_ground,
                    });
                }
            }
        }

        let mut resource_yield_slot: Vec<u16> = Vec::new();
        let mut resource_yield_entries: Vec<Yields> = Vec::with_capacity(rules.resources.len());
        let mut known_resources = Vec::new();
        let mut gated_resources = Vec::new();
        let mut resource_cereal = Vec::new();
        let mut resource_class = Vec::new();
        for (&name, spec) in &rules.resources {
            let id = name.id() as usize;
            if id >= resource_yield_slot.len() {
                resource_yield_slot.resize(id + 1, u16::MAX);
                known_resources.resize(id + 1, false);
                resource_cereal.resize(id + 1, false);
                resource_class.resize(id + 1, 0);
            }
            if let Ok(slot) = u16::try_from(resource_yield_entries.len()) {
                if slot < u16::MAX {
                    resource_yield_slot[id] = slot;
                    resource_yield_entries.push(spec.yields);
                }
            }
            known_resources[id] = true;
            if spec.tech.is_some() || spec.civic.is_some() {
                let tb = match spec.tech {
                    None => WYT_NO_BIT,
                    Some(t) => match rules.techs.position_of(t) {
                        Some(idx) if idx < 128 => idx as u8,
                        _ => WYT_SLOW_BIT,
                    },
                };
                let cb = match spec.civic {
                    None => WYT_NO_BIT,
                    Some(c) => match rules.civics.position_of(c) {
                        Some(idx) if idx < 128 => idx as u8,
                        _ => WYT_SLOW_BIT,
                    },
                };
                gated_resources.push((name, tb, cb, spec.tech, spec.civic));
            }
            resource_cereal[id] = matches!(name.as_str(), "maize" | "rice" | "wheat");
            resource_class[id] = match spec.class.as_str() {
                "luxury" => 1,
                "bonus" => 2,
                "strategic" => 3,
                _ => 0,
            };
        }

        let mut improvement_yield_slot: Vec<u16> = Vec::new();
        let mut improvement_yield_entries: Vec<Yields> =
            Vec::with_capacity(rules.improvements.len());
        let mut imp_yield_kind = Vec::new();
        let mut imp_renewable = Vec::new();
        let mut imp_unworkable = Vec::new();
        let mut imp_appeal_slot: Vec<u16> = Vec::new();
        let mut imp_appeal_entries: Vec<(f64, f64, f64, f64)> = Vec::new();
        let mut land_improvements = Vec::new();
        let mut water_improvements = Vec::new();
        let mut builder_land_improvements = Vec::new();
        let mut builder_water_improvements = Vec::new();
        let mut park_builder_buildable = false;
        let industry = crate::name!("industry");
        let park = crate::name!("national_park");
        let mut improvement_has_replacement = vec![false; rules.improvements.len()];
        let mut improvement_replacements = Vec::new();
        for (spec_idx, (&name, spec)) in rules.improvements.iter().enumerate() {
            let id = name.id() as usize;
            if id >= improvement_yield_slot.len() {
                improvement_yield_slot.resize(id + 1, u16::MAX);
                imp_yield_kind.resize(id + 1, ImpYieldKind::Other);
                imp_renewable.resize(id + 1, false);
                imp_unworkable.resize(id + 1, false);
                imp_appeal_slot.resize(id + 1, u16::MAX);
            }
            if let Ok(slot) = u16::try_from(improvement_yield_entries.len()) {
                if slot < u16::MAX {
                    improvement_yield_slot[id] = slot;
                    improvement_yield_entries.push(spec.yields);
                }
            }
            let s = name.as_str();
            imp_yield_kind[id] = ImpYieldKind::from_str(s);
            imp_renewable[id] = matches!(
                s,
                "wind_farm" | "solar_farm" | "offshore_wind_farm" | "geothermal_plant"
            );
            if !spec.effects.is_empty() {
                imp_unworkable[id] = spec.effects.get("unworkable").copied().unwrap_or(0.0) > 0.0;
                let science = spec
                    .effects
                    .get("appeal_science_percent")
                    .copied()
                    .unwrap_or(0.0);
                let culture = spec
                    .effects
                    .get("appeal_culture_percent")
                    .copied()
                    .unwrap_or(0.0);
                let gold = spec.effects.get("appeal_gold").copied().unwrap_or(0.0);
                let faith = spec.effects.get("appeal_faith").copied().unwrap_or(0.0);
                if science != 0.0 || culture != 0.0 || gold != 0.0 || faith != 0.0 {
                    if let Ok(slot) = u16::try_from(imp_appeal_entries.len()) {
                        if slot < u16::MAX {
                            imp_appeal_slot[id] = slot;
                            imp_appeal_entries.push((science, culture, gold, faith));
                        }
                    }
                }
            }
            if name == industry || name == park {
                land_improvements.push((name, spec_idx));
                water_improvements.push((name, spec_idx));
                if spec.builder_buildable {
                    if name == park {
                        park_builder_buildable = true;
                    }
                    builder_land_improvements.push((name, spec_idx));
                    builder_water_improvements.push((name, spec_idx));
                }
            } else if !spec.unbuildable {
                if spec.water {
                    water_improvements.push((name, spec_idx));
                    if spec.builder_buildable {
                        builder_water_improvements.push((name, spec_idx));
                    }
                } else {
                    land_improvements.push((name, spec_idx));
                    if spec.builder_buildable {
                        builder_land_improvements.push((name, spec_idx));
                    }
                }
            }
            if let (Some(replaced), Some(unique_owner)) = (spec.replaces, spec.unique_to.as_deref())
            {
                if let Some(target_idx) = rules.improvements.position_of(replaced) {
                    improvement_has_replacement[target_idx] = true;
                    improvement_replacements.push((target_idx, unique_owner.to_string()));
                }
            }
        }
        land_improvements.sort();
        water_improvements.sort();
        builder_land_improvements.sort();
        builder_water_improvements.sort();

        let names = CityYieldNames::get();
        let imp_tree_fits_bits = rules.techs.len() <= 128 && rules.civics.len() <= 128;
        let mut imp_tech_bitmask = 0u128;
        let mut imp_civic_bitmask = 0u128;
        let mut imp_tech_slot = [0u16; 128];
        let mut imp_civic_slot = [0u16; 128];
        let mut imp_tree_rows: Vec<ImpTreeBonusRow> = Vec::new();
        if imp_tree_fits_bits {
            for (idx, (_, spec)) in rules.techs.iter().enumerate() {
                if let Some(row) = ImpTreeBonusRow::from_effects(&spec.effects) {
                    let slot = imp_tree_rows.len() as u16;
                    imp_tree_rows.push(row);
                    imp_tech_bitmask |= 1u128 << idx;
                    imp_tech_slot[idx] = slot;
                }
            }
            for (idx, (_, spec)) in rules.civics.iter().enumerate() {
                if let Some(row) = ImpTreeBonusRow::from_effects(&spec.effects) {
                    let slot = imp_tree_rows.len() as u16;
                    imp_tree_rows.push(row);
                    imp_civic_bitmask |= 1u128 << idx;
                    imp_civic_slot[idx] = slot;
                }
            }
        }
        let mut building_tile_yield_slot: Vec<Option<u16>> = Vec::new();
        let mut building_tile_yield_entries: Vec<BuildingTileYieldEffects> = Vec::new();
        for (&name, spec) in &rules.buildings {
            let id = name.id() as usize;
            if id >= building_tile_yield_slot.len() {
                building_tile_yield_slot.resize(id + 1, None);
            }
            if !spec.effects.is_empty() {
                let mut e = BuildingTileYieldEffects::default();
                let mut any = false;
                for (key, value) in spec.effects.iter_named() {
                    if key == names.cereal_resource_food {
                        e.cereal_resource_food += value;
                        any = true;
                    } else if key == names.fresh_water_tile_food {
                        e.fresh_water_tile_food += value;
                        any = true;
                    } else if key == names.coast_tile_food {
                        e.coast_tile_food += value;
                        any = true;
                    } else if key == names.coast_tile_gold {
                        e.coast_tile_gold += value;
                        any = true;
                    } else if key == names.unimproved_coast_production {
                        e.unimproved_coast_production += value;
                        any = true;
                    } else if key == names.coastal_resource_production {
                        e.coastal_resource_production += value;
                        any = true;
                    } else if key == names.rainforest_marsh_science {
                        e.rainforest_marsh_science += value;
                        any = true;
                    } else if key == names.reef_science {
                        e.reef_science += value;
                        any = true;
                    } else if key == names.coast_resource_science {
                        e.coast_resource_science += value;
                        any = true;
                    } else if key == names.passable_feature_culture {
                        e.passable_feature_culture += value;
                        any = true;
                    } else if key == names.passable_feature_faith {
                        e.passable_feature_faith += value;
                        any = true;
                    } else if key == names.breathtaking_adjacent_food {
                        e.breathtaking_adjacent_food += value;
                        any = true;
                    } else if key == names.breathtaking_adjacent_production {
                        e.breathtaking_adjacent_production += value;
                        any = true;
                    } else if key == names.breathtaking_adjacent_gold {
                        e.breathtaking_adjacent_gold += value;
                        any = true;
                    } else if key == names.breathtaking_adjacent_science {
                        e.breathtaking_adjacent_science += value;
                        any = true;
                    } else if key == names.breathtaking_adjacent_culture {
                        e.breathtaking_adjacent_culture += value;
                        any = true;
                    } else if key == names.breathtaking_adjacent_faith {
                        e.breathtaking_adjacent_faith += value;
                        any = true;
                    } else if key == names.charming_adjacent_food {
                        e.charming_adjacent_food += value;
                        any = true;
                    } else if key == names.charming_adjacent_gold {
                        e.charming_adjacent_gold += value;
                        any = true;
                    } else if key == names.charming_adjacent_science {
                        e.charming_adjacent_science += value;
                        any = true;
                    } else if key == names.charming_adjacent_faith {
                        e.charming_adjacent_faith += value;
                        any = true;
                    }
                }
                if any {
                    let slot = building_tile_yield_entries.len() as u16;
                    building_tile_yield_entries.push(e);
                    building_tile_yield_slot[id] = Some(slot);
                }
            }
        }
        let mut building_food = vec![0.0; building_tile_yield_slot.len()];
        for (&name, spec) in &rules.buildings {
            let id = name.id() as usize;
            if id >= building_food.len() {
                building_food.resize(id + 1, 0.0);
            }
            building_food[id] = spec.yields.food;
        }
        let palace_yields = rules
            .buildings
            .get_interned(crate::name!("palace"))
            .map_or_else(Yields::default, |spec| spec.yields);
        let mut wonder_tile_yield_slot: Vec<Option<u16>> = Vec::new();
        let mut wonder_tile_yield_entries: Vec<WonderTileYieldEffects> = Vec::new();
        let mut wonder_non_regional_slot: Vec<u16> = Vec::new();
        let mut wonder_non_regional_entries: Vec<Yields> = Vec::with_capacity(rules.wonders.len());
        let mut wonder_local_pct_slot: Vec<u16> = Vec::new();
        let mut wonder_local_pct_entries: Vec<[f64; 4]> = Vec::new();
        for (&name, spec) in &rules.wonders {
            let id = name.id() as usize;
            if id >= wonder_tile_yield_slot.len() {
                wonder_tile_yield_slot.resize(id + 1, None);
                wonder_non_regional_slot.resize(id + 1, u16::MAX);
                wonder_local_pct_slot.resize(id + 1, u16::MAX);
            }
            if spec.regional_range <= 0 {
                if let Ok(slot) = u16::try_from(wonder_non_regional_entries.len()) {
                    if slot < u16::MAX {
                        wonder_non_regional_slot[id] = slot;
                        wonder_non_regional_entries.push(spec.yields);
                    }
                }
            }
            if !spec.effects.is_empty() {
                let mut local_pct = [0.0f64; 4];
                let mut has_local_pct = false;
                let mut wt = WonderTileYieldEffects::default();
                let mut has_tile = false;
                for (key, value) in spec.effects.iter_named() {
                    if key == names.city_floodplain_science {
                        wt.city_floodplain_science += value;
                        has_tile = true;
                    } else if key == names.city_floodplain_production {
                        wt.city_floodplain_production += value;
                        has_tile = true;
                    } else if key == names.city_coast_science {
                        wt.city_coast_science += value;
                        has_tile = true;
                    } else if key == names.city_coast_culture {
                        wt.city_coast_culture += value;
                        has_tile = true;
                    } else if key == names.city_coast_faith {
                        wt.city_coast_faith += value;
                        has_tile = true;
                    } else if key == names.city_desert_food {
                        wt.city_desert_food += value;
                        has_tile = true;
                    } else if key == names.city_desert_production {
                        wt.city_desert_production += value;
                        has_tile = true;
                    } else if key == names.city_desert_gold {
                        wt.city_desert_gold += value;
                        has_tile = true;
                    } else if key == names.city_rainforest_culture {
                        wt.city_rainforest_culture += value;
                        has_tile = true;
                    } else if key == names.city_rainforest_production {
                        wt.city_rainforest_production += value;
                        has_tile = true;
                    } else if key == names.city_tundra_food {
                        wt.city_tundra_food += value;
                        has_tile = true;
                    } else if key == names.city_tundra_production {
                        wt.city_tundra_production += value;
                        has_tile = true;
                    } else if key == names.city_tundra_culture {
                        wt.city_tundra_culture += value;
                        has_tile = true;
                    } else if key == names.city_mine_quarry_production {
                        wt.city_mine_quarry_production += value;
                        has_tile = true;
                    } else if key == names.city_production_pct {
                        local_pct[0] += value;
                        has_local_pct = true;
                    } else if key == names.city_science_pct {
                        local_pct[1] += value;
                        has_local_pct = true;
                    } else if key == names.city_culture_pct {
                        local_pct[2] += value;
                        has_local_pct = true;
                    } else if key == names.city_faith_pct {
                        local_pct[3] += value;
                        has_local_pct = true;
                    }
                }
                if has_tile {
                    let slot = wonder_tile_yield_entries.len() as u16;
                    wonder_tile_yield_entries.push(wt);
                    wonder_tile_yield_slot[id] = Some(slot);
                }
                if has_local_pct {
                    if let Ok(slot) = u16::try_from(wonder_local_pct_entries.len()) {
                        if slot < u16::MAX {
                            wonder_local_pct_slot[id] = slot;
                            wonder_local_pct_entries.push(local_pct);
                        }
                    }
                }
            }
        }

        let mut policy_city_yield_slot: Vec<u16> = Vec::new();
        let mut policy_city_yield_entries: Vec<PolicyCityYieldEffects> = Vec::new();
        for (&name, spec) in &rules.policies {
            if spec.effects.is_empty() {
                continue;
            }
            let mut e = PolicyCityYieldEffects::default();
            let mut any = false;
            for (key, value) in spec.effects.iter_named() {
                if key == names.capital_gold {
                    e.capital_gold = value;
                    any = true;
                } else if key == names.capital_faith {
                    e.capital_faith = value;
                    any = true;
                } else if key == names.city_production {
                    e.city_production = value;
                    any = true;
                } else if key == names.city_science_pct {
                    e.city_science_pct = value;
                    any = true;
                } else if key == names.city_culture_pct {
                    e.city_culture_pct = value;
                    any = true;
                } else if key == names.holy_site_city_science_pct {
                    e.holy_site_city_science_pct = value;
                    any = true;
                } else if key == names.stock_exchange_city_gold_pct {
                    e.stock_exchange_city_gold_pct = value;
                    any = true;
                } else if key == names.factory_city_production_pct {
                    e.factory_city_production_pct = value;
                    any = true;
                } else if key == names.foreign_continent_gold_pct {
                    e.foreign_continent_gold_pct = value;
                    any = true;
                } else if key == names.foreign_continent_production_pct {
                    e.foreign_continent_production_pct = value;
                    any = true;
                } else if key == names.conquered_city_production_pct {
                    e.conquered_city_production_pct = value;
                    any = true;
                } else if key == names.neighborhood_gold {
                    e.neighborhood_gold = value;
                    e.has_neighborhood_policy = true;
                    any = true;
                } else if key == names.neighborhood_food {
                    e.neighborhood_food = value;
                    e.has_neighborhood_policy = true;
                    any = true;
                } else if key == names.neighborhood_production {
                    e.neighborhood_production = value;
                    e.has_neighborhood_policy = true;
                    any = true;
                } else if key == names.neighborhood_breathtaking_food {
                    e.neighborhood_breathtaking_food = value;
                    e.has_neighborhood_policy = true;
                    any = true;
                } else if key == names.neighborhood_breathtaking_production {
                    e.neighborhood_breathtaking_production = value;
                    e.has_neighborhood_policy = true;
                    any = true;
                }
            }
            if any {
                let id = name.id() as usize;
                if id >= policy_city_yield_slot.len() {
                    policy_city_yield_slot.resize(id + 1, u16::MAX);
                }
                if let Ok(slot) = u16::try_from(policy_city_yield_entries.len()) {
                    if slot < u16::MAX {
                        policy_city_yield_slot[id] = slot;
                        policy_city_yield_entries.push(e);
                    }
                }
            }
        }

        let policy_district_yields = rules
            .effect_index
            .policies
            .keys()
            .filter_map(|key| {
                let (district, kind) = key
                    .strip_prefix(crate::rules::DISTRICT_CITY_YIELD_PREFIX)?
                    .split_once(':')?;
                Some((
                    Name::new(key),
                    Name::new(district),
                    CityYieldKind::named(kind)?,
                ))
            })
            .collect();

        let mut belief_city_yield_slot: Vec<u16> = Vec::new();
        let mut belief_city_yield_entries: Vec<[f64; 9]> = Vec::new();
        for belief_map in [
            &rules.beliefs.founder,
            &rules.beliefs.follower,
            &rules.beliefs.enhancer,
            &rules.beliefs.worship,
        ] {
            for (&bname, spec) in belief_map {
                let id = bname.id() as usize;
                if id >= belief_city_yield_slot.len() {
                    belief_city_yield_slot.resize(id + 1, u16::MAX);
                }
                if belief_city_yield_slot[id] != u16::MAX || spec.effects.is_empty() {
                    continue;
                }
                let row = [
                    spec.effects
                        .get_name(names.holy_building_culture)
                        .unwrap_or(0.0),
                    spec.effects.get_name(names.shrine_food).unwrap_or(0.0),
                    spec.effects.get_name(names.temple_food).unwrap_or(0.0),
                    spec.effects.get_name(names.wonder_faith).unwrap_or(0.0),
                    spec.effects
                        .get_name(names.holy_site_production_from_adjacency)
                        .unwrap_or(0.0),
                    spec.effects
                        .get_name(names.shrine_production)
                        .unwrap_or(0.0),
                    spec.effects
                        .get_name(names.temple_production)
                        .unwrap_or(0.0),
                    spec.effects.get_name(names.shrine_gold).unwrap_or(0.0),
                    spec.effects.get_name(names.temple_gold).unwrap_or(0.0),
                ];
                if row.iter().any(|&v| v != 0.0) {
                    if let Ok(slot) = u16::try_from(belief_city_yield_entries.len()) {
                        if slot < u16::MAX {
                            belief_city_yield_slot[id] = slot;
                            belief_city_yield_entries.push(row);
                        }
                    }
                }
            }
        }

        let mut pantheon_city_yields: Vec<Option<PantheonCityYields>> =
            Vec::with_capacity(rules.beliefs.pantheon.len());
        let mut pantheon_tile_yields: Vec<Option<[f64; 3]>> =
            Vec::with_capacity(rules.beliefs.pantheon.len());
        let mut pantheon_ground = Vec::with_capacity(rules.beliefs.pantheon.len());
        for (_, spec) in &rules.beliefs.pantheon {
            pantheon_ground.push(PantheonGround::of(&spec.effects));
            if spec.effects.is_empty() {
                pantheon_city_yields.push(None);
                pantheon_tile_yields.push(None);
                continue;
            }
            let mut p = PantheonCityYields::default();
            let mut any = false;
            let mut pt = [0.0f64; 3];
            let mut any_tile = false;
            for (key, value) in spec.effects.iter_named() {
                if key == names.pasture_culture {
                    p.pasture_culture = value;
                    any = true;
                } else if key == names.fishing_boats_production {
                    p.fishing_boats_production = value;
                    any = true;
                } else if key == names.camp_food {
                    p.camp_food = value;
                    any = true;
                } else if key == names.camp_production {
                    p.camp_production = value;
                    any = true;
                } else if key == names.quarry_faith {
                    p.quarry_faith = value;
                    any = true;
                } else if key == names.quarry_production {
                    p.quarry_production = value;
                    any = true;
                } else if key == names.camp_gold {
                    p.camp_gold = value;
                    any = true;
                } else if key == names.fishing_boats_culture {
                    p.fishing_boats_culture = value;
                    any = true;
                } else if key == names.resource_mine_gold {
                    p.resource_mine_gold = value;
                    any = true;
                } else if key == names.plantation_culture {
                    p.plantation_culture = value;
                    any = true;
                } else if key == names.resource_mine_faith {
                    p.resource_mine_faith = value;
                    any = true;
                } else if key == names.strategic_improved_production {
                    p.strategic_production = value;
                    any = true;
                } else if key == names.strategic_improved_faith {
                    p.strategic_faith = value;
                    any = true;
                } else if key == names.reeds_production {
                    pt[0] = value;
                    any_tile = true;
                } else if key == names.volcanic_geothermal_faith {
                    pt[1] = value;
                    any_tile = true;
                } else if key == names.breathtaking_appeal_faith {
                    pt[2] = value;
                    any_tile = true;
                }
            }
            pantheon_city_yields.push(any.then_some(p));
            pantheon_tile_yields.push(any_tile.then_some(pt));
        }

        let mut civ_city_yields: Vec<Option<CivCityYields>> = Vec::with_capacity(rules.civs.len());
        for (&cname, spec) in &rules.civs {
            let mut c = CivCityYields {
                is_mali: cname.as_str() == "Mali",
                is_gaul: cname.as_str() == "Gaul",
                leader: leader_yields::LeaderYields::of_civ(cname.as_str()),
                ..CivCityYields::default()
            };
            let mut any = c.is_mali || c.is_gaul || c.leader.is_some();
            if !spec.effects.is_empty() {
                for (key, value) in spec.effects.iter_named() {
                    if key == names.city_food {
                        c.city_food = value;
                        any = true;
                    } else if key == names.city_production {
                        c.city_production = value;
                        any = true;
                    } else if key == names.city_gold {
                        c.city_gold = value;
                        any = true;
                    } else if key == names.city_science {
                        c.city_science = value;
                        any = true;
                    } else if key == names.city_culture {
                        c.city_culture = value;
                        any = true;
                    } else if key == names.city_faith {
                        c.city_faith = value;
                        any = true;
                    } else if key == names.science_pct {
                        c.science_pct = value;
                        any = true;
                    } else if key == names.happy_science_pct {
                        c.happy_science_pct = value;
                        any = true;
                    } else if key == names.happy_production_pct {
                        c.happy_production_pct = value;
                        any = true;
                    }
                }
            }
            civ_city_yields.push(any.then_some(c));
        }

        let mut governor_yield_slot: Vec<u16> = Vec::new();
        let mut governor_yield_entries: Vec<GovernorYieldEntry> =
            Vec::with_capacity(rules.governors.len());
        let mut governor_tile_yield_slot: Vec<u16> = Vec::new();
        let mut governor_tile_yield_entries: Vec<GovernorTileYieldEntry> =
            Vec::with_capacity(rules.governors.len());
        for (&gname, spec) in &rules.governors {
            let id = gname.id() as usize;
            if id >= governor_yield_slot.len() {
                governor_yield_slot.resize(id + 1, u16::MAX);
                governor_tile_yield_slot.resize(id + 1, u16::MAX);
            }
            let base = CityGovernorYieldEffects::from_effects(&spec.effects, names);
            let mut promotions = Vec::new();
            for (promo, pspec) in &spec.promotions {
                let pe = CityGovernorYieldEffects::from_effects(&pspec.effects, names);
                if pe.is_non_zero() {
                    promotions.push((promo.clone(), pe));
                }
            }
            if let Ok(slot) = u16::try_from(governor_yield_entries.len()) {
                if slot < u16::MAX {
                    governor_yield_slot[id] = slot;
                    governor_yield_entries.push(GovernorYieldEntry { base, promotions });
                }
            }

            let tbase = GovernorTileYieldEffects::from_effects(&spec.effects, names);
            let mut tpromos = Vec::new();
            for (promo, pspec) in &spec.promotions {
                let tpe = GovernorTileYieldEffects::from_effects(&pspec.effects, names);
                if tpe.is_non_zero() {
                    tpromos.push((promo.clone(), tpe));
                }
            }
            if let Ok(slot) = u16::try_from(governor_tile_yield_entries.len()) {
                if slot < u16::MAX {
                    governor_tile_yield_slot[id] = slot;
                    governor_tile_yield_entries.push(GovernorTileYieldEntry {
                        base: tbase,
                        promotions: tpromos,
                    });
                }
            }
        }

        let mut implemented_cs_bonus_mask = 0u16;
        for seat in &rules.city_states.roster {
            if !seat.implemented || seat.bonus.is_none() {
                continue;
            }
            implemented_cs_bonus_mask |= match seat.name.as_str() {
                "Nan Madol" => CS_BONUS_NAN_MADOL,
                "Anshan" => CS_BONUS_ANSHAN,
                "Kandy" => CS_BONUS_KANDY,
                "Johannesburg" => CS_BONUS_JOHANNESBURG,
                "Singapore" => CS_BONUS_SINGAPORE,
                "Chinguetti" => CS_BONUS_CHINGUETTI,
                "Hunza" => CS_BONUS_HUNZA,
                "Kumasi" => CS_BONUS_KUMASI,
                "Venice" => CS_BONUS_VENICE,
                "Stockholm" => CS_BONUS_STOCKHOLM,
                "Bologna" => CS_BONUS_BOLOGNA,
                "Auckland" => CS_BONUS_AUCKLAND,
                "Geneva" => CS_BONUS_GENEVA,
                "Taruga" => CS_BONUS_TARUGA,
                _ => 0,
            };
        }
        Self {
            terrain_yield_slot,
            terrain_yield_entries,
            terrain_flags,
            feature_has_adj,
            feature_flags,
            feature_info_slot,
            feature_info_entries,
            resource_yield_slot,
            resource_yield_entries,
            known_resources,
            gated_resources,
            resource_cereal,
            resource_class,
            improvement_yield_slot,
            improvement_yield_entries,
            imp_yield_kind,
            imp_renewable,
            imp_unworkable,
            imp_appeal_slot,
            imp_appeal_entries,
            land_improvements,
            water_improvements,
            builder_land_improvements,
            builder_water_improvements,
            park_builder_buildable,
            improvement_has_replacement,
            improvement_replacements,
            imp_tree_fits_bits,
            imp_tech_bitmask,
            imp_civic_bitmask,
            imp_tech_slot,
            imp_civic_slot,
            imp_tree_rows,
            building_tile_yield_slot,
            building_tile_yield_entries,
            building_food,
            palace_yields,
            wonder_tile_yield_slot,
            wonder_tile_yield_entries,
            wonder_non_regional_slot,
            wonder_non_regional_entries,
            wonder_local_pct_slot,
            wonder_local_pct_entries,
            policy_city_yield_slot,
            policy_city_yield_entries,
            policy_district_yields,
            belief_city_yield_slot,
            belief_city_yield_entries,
            pantheon_city_yields,
            pantheon_tile_yields,
            pantheon_ground,
            civ_city_yields,
            governor_yield_slot,
            governor_yield_entries,
            governor_tile_yield_slot,
            governor_tile_yield_entries,
            implemented_cs_bonus_mask,
        }
    }

    #[inline]
    pub(super) fn building_food(&self, rules: &crate::rules::Rules, building: Name) -> f64 {
        self.building_food
            .get(building.id() as usize)
            .copied()
            .unwrap_or_else(|| rules.buildings[building].yields.food)
    }

    #[inline]
    fn terrain_flag(&self, terrain: Name) -> u8 {
        self.terrain_flags
            .get(terrain.id() as usize)
            .copied()
            .unwrap_or(0)
    }

    #[inline]
    fn feature_flag(&self, feature: Option<Name>) -> u8 {
        feature
            .and_then(|f| self.feature_flags.get(f.id() as usize).copied())
            .unwrap_or(0)
    }

    #[inline]
    fn is_passable(&self, tile: &crate::world::Tile) -> bool {
        let tf = self.terrain_flag(tile.terrain);
        if tf & WYT_T_UNKNOWN != 0 {
            return tile.assumed_traversable;
        }
        (tf & WYT_T_PASSABLE != 0) && (self.feature_flag(tile.feature) & WYT_F_IMPASSABLE == 0)
    }

    #[inline]
    fn imp_kind(&self, imp: Name) -> ImpYieldKind {
        self.imp_yield_kind
            .get(imp.id() as usize)
            .copied()
            .unwrap_or(ImpYieldKind::Other)
    }

    #[inline]
    fn terrain_yield(&self, terrain: Name) -> Option<Yields> {
        let slot = *self.terrain_yield_slot.get(terrain.id() as usize)?;
        (slot != u16::MAX).then(|| self.terrain_yield_entries[slot as usize])
    }

    #[inline]
    fn feature_info_ref(&self, feature: Name) -> Option<&FeatureYieldInfo> {
        let slot = *self.feature_info_slot.get(feature.id() as usize)?;
        (slot != u16::MAX).then(|| &self.feature_info_entries[slot as usize])
    }

    #[inline]
    fn resource_yield(&self, res: Name) -> Option<Yields> {
        let slot = *self.resource_yield_slot.get(res.id() as usize)?;
        (slot != u16::MAX).then(|| self.resource_yield_entries[slot as usize])
    }

    #[inline]
    fn improvement_yield(&self, imp: Name) -> Option<Yields> {
        let slot = *self.improvement_yield_slot.get(imp.id() as usize)?;
        (slot != u16::MAX).then(|| self.improvement_yield_entries[slot as usize])
    }

    #[inline]
    fn wonder_non_regional_yield(&self, wonder: Name) -> Option<Yields> {
        let slot = *self.wonder_non_regional_slot.get(wonder.id() as usize)?;
        (slot != u16::MAX).then(|| self.wonder_non_regional_entries[slot as usize])
    }

    #[inline]
    fn wonder_local_pct_of(&self, wonder: Name) -> Option<&[f64; 4]> {
        let slot = *self.wonder_local_pct_slot.get(wonder.id() as usize)?;
        (slot != u16::MAX).then(|| &self.wonder_local_pct_entries[slot as usize])
    }

    #[inline]
    fn policy_city_yield(&self, card: Name) -> Option<&PolicyCityYieldEffects> {
        let slot = *self.policy_city_yield_slot.get(card.id() as usize)?;
        (slot != u16::MAX).then(|| &self.policy_city_yield_entries[slot as usize])
    }

    #[inline]
    fn belief_city_yield(&self, belief: Name) -> Option<&[f64; 5]> {
        let slot = *self.belief_city_yield_slot.get(belief.id() as usize)?;
        (slot != u16::MAX).then(|| &self.belief_city_yield_entries[slot as usize])
    }

    #[inline]
    fn governor_yield(&self, gname: Name) -> Option<&GovernorYieldEntry> {
        let slot = *self.governor_yield_slot.get(gname.id() as usize)?;
        (slot != u16::MAX).then(|| &self.governor_yield_entries[slot as usize])
    }

    #[inline]
    fn governor_tile_yield(&self, gname: Name) -> Option<&GovernorTileYieldEntry> {
        let slot = *self.governor_tile_yield_slot.get(gname.id() as usize)?;
        (slot != u16::MAX).then(|| &self.governor_tile_yield_entries[slot as usize])
    }

    #[inline]
    fn imp_appeal(&self, imp: Name) -> Option<(f64, f64, f64, f64)> {
        let slot = *self.imp_appeal_slot.get(imp.id() as usize)?;
        (slot != u16::MAX).then(|| self.imp_appeal_entries[slot as usize])
    }

    #[inline]
    fn is_renewable(&self, imp: Option<Name>) -> bool {
        imp.and_then(|i| self.imp_renewable.get(i.id() as usize).copied())
            .unwrap_or(false)
    }

    #[inline]
    fn is_natural_wonder(&self, feature: Option<Name>) -> bool {
        feature
            .and_then(|f| self.feature_info_ref(f))
            .is_some_and(|info| info.natural_wonder)
    }

    #[inline]
    pub(super) fn is_unworkable(&self, imp: Name) -> bool {
        self.imp_unworkable
            .get(imp.id() as usize)
            .copied()
            .unwrap_or(false)
    }

    #[inline]
    fn is_cereal(&self, res: Option<Name>) -> bool {
        res.and_then(|r| self.resource_cereal.get(r.id() as usize).copied())
            .unwrap_or(false)
    }

    /// What the bare ground of `t` pays: its terrain and its Hills. A Natural
    /// Wonder has none of its own under it.
    fn ground_yields(&self, rules: &crate::rules::Rules, t: &crate::world::Tile) -> Yields {
        let wonder = t.feature.is_some_and(|feature| {
            self.feature_info_ref(feature)
                .is_some_and(|info| info.natural_wonder)
        });
        if wonder {
            return Yields::default();
        }
        let mut ground = self
            .terrain_yield(t.terrain)
            .unwrap_or_else(|| rules.terrains[t.terrain].yields);
        if t.hills {
            ground.production += 1.0;
        }
        ground
    }

    #[inline]
    fn worked_tile_yields(&self, rules: &crate::rules::Rules, t: &crate::world::Tile) -> Yields {
        let mut ys = if let Some(f) = t.feature {
            match self.feature_info_ref(f) {
                Some(info) if info.natural_wonder => {
                    let mut base = Yields::default();
                    base.add(info.yields);
                    base
                }
                Some(info) => {
                    let mut base = self
                        .terrain_yield(t.terrain)
                        .unwrap_or_else(|| rules.terrains[t.terrain].yields);
                    if t.hills {
                        base.production += 1.0;
                    }
                    base.add(info.yields);
                    base
                }
                None => return rules.worked_tile_yields(t),
            }
        } else {
            let mut base = self
                .terrain_yield(t.terrain)
                .unwrap_or_else(|| rules.terrains[t.terrain].yields);
            if t.hills {
                base.production += 1.0;
            }
            base
        };
        if let Some(r) = t.resource {
            let ry = self
                .resource_yield(r)
                .unwrap_or_else(|| rules.resources[r].yields);
            ys.add(ry);
        }
        if let Some(i) = t.improvement {
            let iy = self
                .improvement_yield(i)
                .unwrap_or_else(|| rules.improvements[i].yields);
            ys.add(iy);
        }
        ys
    }
}

#[inline]
pub(super) fn worked_yield_tables(rules: &crate::rules::Rules) -> &WorkedYieldTables {
    rules
        .worked_yield_tables
        .get_or_init(|| WorkedYieldTables::build(rules))
}

/// Shared immutable bitset and sparse trigger indices backing
/// [`AdjYieldNeighborMask`]. Keeping these behind an inner `Arc` lets
/// incremental `writes_since` checks advance `(epoch, write_chain)` without
/// scanning the whole map or cloning bitsets when a tile write did not toggle
/// any `adjacent_yields` feature or `nazca_line` improvement.
struct AdjYieldMaskData {
    tile_count: usize,
    rules: Arc<crate::rules::Rules>,
    has_any: bool,
    has_any_hacienda: bool,
    has_any_outback: bool,
    has_any_seastead: bool,
    bits: Vec<u64>,
    triggers: Vec<u32>,
}

impl AdjYieldMaskData {
    #[inline]
    fn has(&self, index: usize) -> bool {
        self.has_any
            && self
                .bits
                .get(index >> 6)
                .is_some_and(|word| (word & (1u64 << (index & 63))) != 0)
    }

    #[inline]
    fn triggers(&self, index: usize) -> bool {
        self.has_any && self.triggers.binary_search(&(index as u32)).is_ok()
    }
}

/// Cross-view TLS LRU entry for [`AdjYieldMaskData`], keyed by the exact
/// `TileGrid::state_id()` and `Weak<Rules>` so fresh `player_decision_view`
/// and `speculative_clone` boards reuse the bitset (or update it incrementally
/// via `writes_since_state`) instead of rescanning the full map.
const ADJ_YIELD_MASK_TLS_CAP: usize = 32;

struct AdjYieldMaskTlsEntry {
    state_id: u64,
    rules: std::sync::Weak<crate::rules::Rules>,
    data: Arc<AdjYieldMaskData>,
}

thread_local! {
    static ADJ_YIELD_MASK_TLS: std::cell::RefCell<Vec<AdjYieldMaskTlsEntry>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Bitset marking every tile index adjacent to at least one feature with
/// `adjacent_yields` (Natural Wonders) or a `nazca_line` improvement.
/// Keyed by `(epoch, write_chain, tile_count, rules)` so clones share it
/// without recomputing and unrelated tile writes advance it incrementally via
/// `TileGrid::writes_since`.
pub(crate) struct AdjYieldNeighborMask {
    epoch: u64,
    write_chain: u64,
    data: Arc<AdjYieldMaskData>,
}

impl AdjYieldNeighborMask {
    #[inline]
    fn has(&self, index: usize) -> bool {
        self.data.has(index)
    }

    #[inline]
    fn has_any_hacienda(&self) -> bool {
        self.data.has_any_hacienda
    }

    #[inline]
    fn has_any_outback(&self) -> bool {
        self.data.has_any_outback
    }

    #[inline]
    fn has_any_seastead(&self) -> bool {
        self.data.has_any_seastead
    }
}

#[derive(Clone, Copy, Default)]
struct CityImpTreeBonuses {
    mine: Yields,
    pasture_food: f64,
    pasture_production: f64,
    quarry_production: f64,
    plantation_food: f64,
    plantation_gold: f64,
    camp_food: f64,
    camp_production: f64,
    camp_gold: f64,
    fishing_boats_food: f64,
    fishing_boats_gold: f64,
    fishing_boats_production: f64,
    lumber_mill_production: f64,
    oil_improvement_production: f64,
    farm_adjacency_food: f64,
    farm_pair_adjacency_food: f64,
}

#[inline]
fn with_worked_yield_tables<R>(
    rules: &crate::rules::Rules,
    f: impl FnOnce(&WorkedYieldTables) -> R,
) -> R {
    f(worked_yield_tables(rules))
}

#[inline(always)]
fn test_bit_128(bits: u128, bit: u8) -> bool {
    let lo = bits as u64;
    let hi = (bits >> 64) as u64;
    let word = if bit < 64 { lo } else { hi };
    ((word >> (bit & 63)) & 1) != 0
}

struct OwnerTileYieldCtx {
    locked_mask: u64,
    locked: SmallList<Option<Name>, 16>,
    reeds_production: f64,
    volcanic_geothermal_faith: f64,
    breathtaking_faith: f64,
    pantheon_ground: Option<PantheonGround>,
    pantheon_plots: Option<PantheonCityYields>,
    auckland_production: f64,
    has_empire_marsh_or_lake_wonder: bool,
    empire_marsh_science: f64,
    empire_marsh_production: f64,
    empire_lake_food: f64,
    empire_lake_production: f64,
}

#[derive(Default)]
pub(super) struct CityTileYieldContext {
    adj_mask: Option<Arc<AdjYieldNeighborMask>>,
    locked_mask: u64,
    locked: SmallList<Option<Name>, 16>,
    imp_tree: std::cell::OnceCell<CityImpTreeBonuses>,
    reeds_production: f64,
    volcanic_geothermal_faith: f64,
    breathtaking_faith: f64,
    pantheon_ground: Option<PantheonGround>,
    /// The pantheon's improvement bonuses, paid per worked plot.
    pantheon_plots: Option<PantheonCityYields>,
    auckland_production: f64,
    has_established_governor: bool,
    unimproved_feature_gold: f64,
    renewable_gold: f64,
    liang_fishery: bool,
    liang_city_park: bool,
    has_building_tile_effects: bool,
    cereal_resource_food: f64,
    fresh_water_tile_food: f64,
    coast_tile_food: f64,
    coast_tile_gold: f64,
    unimproved_coast_production: f64,
    coastal_resource_production: f64,
    rainforest_marsh_science: f64,
    reef_science: f64,
    coast_resource_science: f64,
    passable_feature_culture: f64,
    passable_feature_faith: f64,
    has_active_preserve: bool,
    breathtaking_adjacent_food: f64,
    breathtaking_adjacent_production: f64,
    breathtaking_adjacent_gold: f64,
    breathtaking_adjacent_science: f64,
    breathtaking_adjacent_culture: f64,
    breathtaking_adjacent_faith: f64,
    charming_adjacent_food: f64,
    charming_adjacent_gold: f64,
    charming_adjacent_science: f64,
    charming_adjacent_faith: f64,
    has_wonder_tile_effects: bool,
    has_empire_marsh_or_lake_wonder: bool,
    has_any_city_tile_bonus: bool,
    plain_land_has_bonus: bool,
    mother_russia: bool,
    last_best_west: bool,
    great_mountains: bool,
    leader_land: Option<leader_land::LeaderLand>,
    empire_marsh_science: f64,
    empire_marsh_production: f64,
    empire_lake_food: f64,
    empire_lake_production: f64,
    city_floodplain_science: f64,
    city_floodplain_production: f64,
    city_coast_science: f64,
    city_coast_culture: f64,
    city_coast_faith: f64,
    city_desert_food: f64,
    city_desert_production: f64,
    city_desert_gold: f64,
    city_rainforest_culture: f64,
    city_rainforest_production: f64,
    city_tundra_food: f64,
    city_tundra_production: f64,
    city_tundra_culture: f64,
    city_mine_quarry_production: f64,
}

impl City {
    /// Its Wonders that pay: every one it has but those in `ruined`.
    #[inline]
    pub(crate) fn working_wonders(&self) -> impl Iterator<Item = (&Name, &Pos)> {
        let whole = self.ruined.is_empty();
        self.wonders
            .iter()
            .filter(move |(wonder, _)| whole || !self.ruined.contains(*wonder))
    }

    #[inline]
    pub(crate) fn wonder_works(&self, wonder: &Name) -> bool {
        self.wonders.contains_key(wonder) && !self.ruined.contains(wonder)
    }
}

impl Game {
    // -------------------------------------------------------- city helpers

    /// Shared by the Settler's opening scan and the actual founding. Natural
    /// wonders and Oasis block settlement (`Features.Settlement=false`).
    /// The four fire features in `GranColombia_Maya_Expansion2.xml` also
    /// prevent founding until the forest or jungle regrows.
    pub(crate) fn terrain_allows_founding(&self, tile: &crate::world::Tile) -> bool {
        !self.rules.is_water(tile)
            && self.rules.is_passable(tile)
            && !self.tile_is_natural_wonder(tile)
            && !matches!(
                tile.feature.as_deref(),
                Some(
                    "oasis" | "burning_forest" | "burnt_forest" | "burning_jungle" | "burnt_jungle"
                )
            )
    }

    pub fn can_found_city(&self, uid: u32) -> bool {
        let u = &self.units[&uid];
        if self.players[u.owner].is_minor {
            return false;
        }
        // A site the host engine has already refused. Empty unless CIVVIS is driving
        // one; see `blocked_city_sites`.
        if self.blocked_city_sites.contains(&u.pos) {
            return false;
        }
        let t = &self.map.tiles[&u.pos];
        if !self.terrain_allows_founding(t) {
            return false;
        }
        if self.within_city_range(u.pos) {
            return false;
        }
        // A tile can still name a city that has since been razed or removed
        // (the live gene screen of 2026-10-19 panicked here, seed 99001+ on
        // `prey-is-declared-on`'s wars); a city that is gone owns nothing.
        if let Some(owner) = t
            .owner_city
            .and_then(|oc| self.cities.get(&oc))
            .map(|city| city.owner)
        {
            if owner != u.owner {
                return false;
            }
        }
        true
    }

    /// Gathering Storm grants 100 HP of Outer Defenses per wall level.
    pub fn city_max_wall_hp(&self, city: &City) -> i32 {
        if let Some(max) = self.observed_city_max_wall_hp.get(&city.id) {
            return (*max).max(0);
        }
        let built = self.city_built_wall_hp(city);
        if self.tree_effect(city.owner, crate::name!("urban_defenses")) > 0.0 {
            built.max(self.rules.abilities.steel_unlock_urban_defenses as i32)
        } else {
            built
        }
    }

    fn city_built_wall_hp(&self, city: &City) -> i32 {
        city.buildings
            .iter()
            .map(|building| self.rules.buildings[building].outer_defense)
            .sum()
    }

    pub(super) fn grant_urban_defenses(&mut self, pid: usize) {
        for cid in self.player_city_ids(pid) {
            // A native observation already supplies both capacity and health.
            if self.observed_city_max_wall_hp.contains_key(&cid) {
                continue;
            }
            let city = &self.cities[&cid];
            let max = self.city_max_wall_hp(city);
            let added = max - self.city_built_wall_hp(city);
            if added <= 0 {
                continue;
            }
            // Steel adds capacity but does not erase damage to old walls.
            let wall_hp = (city.wall_hp + added).min(max);
            let districts: Vec<_> = self
                .defending_districts(city)
                .filter(|state| !state.pillaged)
                .collect();
            self.cities.get_mut(&cid).unwrap().wall_hp = wall_hp;
            for mut state in districts {
                state.wall_hp = (state.wall_hp + added).min(max);
                self.set_defending_district_state(cid, state);
            }
        }
    }

    /// The strength a city strikes with: the one it prints, less its wounds
    /// (`docs/FIDELITY.md`, "The strength a city strikes with").
    pub fn city_ranged_strength(&self, cid: u32) -> f64 {
        let hp = self.cities[&cid].hp;
        (self.city_printed_ranged_strength(cid) - district_wounds(hp, 200)).max(0.0)
    }

    /// The ranged strength a city or its Encampment starts from, wounds aside.
    /// Prefer the host's own figure, which leaves out Bastions. Otherwise use
    /// the owner history/model, with the base-three fallback when no ranged
    /// unit is known.
    pub(crate) fn city_printed_ranged_strength(&self, cid: u32) -> f64 {
        let owner = self.cities[&cid].owner;
        let cards = self.policy_effect(owner, crate::name!("city_ranged"));
        if let Some(strength) = self.observed_city_ranged_strength.get(&cid) {
            return *strength + cards;
        }
        let current = self
            .units
            .values()
            .filter(|u| u.owner == owner)
            .map(|u| &self.rules.units[u.kind])
            .filter(|spec| spec.arms_cities())
            .map(|spec| spec.ranged_strength)
            .fold(3.0, f64::max);
        let base = self.players[owner]
            .counters
            .get("strongest_ranged_built")
            .map(|v| *v as f64)
            .unwrap_or(current)
            .max(3.0);
        base + cards
    }

    /// The strength a city defends with: the one on its banner, the ground it
    /// stands on and its owner's difficulty bonus, less its wounds. The host
    /// adds these three to a blow and prints none of them on the banner
    /// (`docs/FIDELITY.md`, "The strength a city fights with").
    pub fn city_strength(&self, cid: u32) -> f64 {
        let city = &self.cities[&cid];
        (self.city_banner_strength(cid)
            + self.tile_defense_bonus(city.pos)
            + self.handicap_combat_strength(city.owner)
            - district_wounds(city.hp, 200))
        .max(0.0)
    }

    /// The strength on a city's banner: the host's own figure where the board
    /// carries it, and the host's sum otherwise.
    pub(crate) fn city_banner_strength(&self, cid: u32) -> f64 {
        if !self.observed_city_strength.is_empty() {
            if let Some(strength) = self.observed_city_strength.get(&cid) {
                return strength.max(0.0);
            }
        }
        let city = &self.cities[&cid];
        let owner = city.owner;
        let player = &self.players[owner];
        let city_state_bonus = self.city_state_envoy_strength(owner);
        let mut s = self.militia_or_garrison_strength(owner, city.pos);
        if city.wall_hp > 0 {
            // +3 combat strength per standing wall level (Civ 6)
            s += 3.0
                * city
                    .buildings
                    .iter()
                    .filter(|building| self.rules.is_wall(**building))
                    .count() as f64;
        }
        s += 2.0 * self.city_defense_district_count(city) as f64;
        if self.city_has_palace(city) {
            s += 3.0;
        }
        if !player.policies.is_empty()
            || !player.attached_modifiers.is_empty()
            || self.query_memo.policy_reads_on.get()
        {
            s += self.policy_effect(owner, crate::name!("city_defense"));
        }
        if !player.governor_roster.is_empty() {
            s += self.governor_effect(owner, city.id, crate::name!("garrison_strength"));
        }
        s += city_state_bonus;
        s.max(0.0)
    }

    /// Who holds a City Center or an Encampment: ten less than the strongest
    /// unit its owner ever built, or the unit standing in it if that is more.
    /// A garrison counts its own strength and its corps or army's, less its
    /// wounds; what it would add in a fight of its own does not count. Neither
    /// half counts aircraft: Đà Lạt read 63 with a Bomber of 85 parked in it
    /// (civvis-20261223T082112Z, turn 152). A Giant Death Robot counts only
    /// where it stands ([`crate::rules::UnitSpec::arms_cities`]).
    pub(in crate::game) fn militia_or_garrison_strength(&self, owner: usize, pos: Pos) -> f64 {
        let strongest_built = self.players[owner]
            .counters
            .get("strongest_unit_built")
            .map(|v| *v as f64)
            .unwrap_or_else(|| {
                self.units
                    .values()
                    .filter(|u| u.owner == owner)
                    .map(|u| &self.rules.units[u.kind])
                    .filter(|spec| spec.arms_cities())
                    .map(|spec| spec.strength)
                    .fold(20.0, f64::max)
            });
        let garrison = self
            .unit_ids_at(pos)
            .iter()
            .filter_map(|id| {
                let u = &self.units[id];
                let spec = &self.rules.units[u.kind];
                (u.owner == owner
                    && spec.class == "military"
                    && spec.domain.as_deref() != Some("air"))
                .then(|| spec.strength + self.unit_formation_bonus(u) - wounded_penalty(u.hp))
            })
            .fold(0.0, f64::max);
        (strongest_built - 10.0).max(garrison).max(10.0)
    }

    /// A city cannot heal when every adjacent passable tile is occupied by a
    /// hostile combat unit or covered by hostile ZOC. Off-map and impassable
    /// neighbors count as sealed sides of the siege ring.
    pub(super) fn city_under_siege(&self, cid: u32) -> bool {
        let city = &self.cities[&cid];
        self.governor_effect(city.owner, cid, crate::name!("city_siege_immunity")) <= 0.0
            && self.district_under_siege(city.owner, city.pos)
    }

    /// Whether two plots share a continent (both known and equal); water and
    /// unknown ground are on no continent and never match.
    pub(super) fn same_continent(&self, a: Pos, b: Pos) -> bool {
        match (
            self.map.get(a).and_then(|tile| tile.continent),
            self.map.get(b).and_then(|tile| tile.continent),
        ) {
            (Some(x), Some(y)) => x == y,
            _ => false,
        }
    }

    pub(super) fn on_foreign_continent(&self, pid: usize, position: Pos) -> bool {
        self.home_continent(pid).is_some_and(|home| {
            self.map
                .get(position)
                .and_then(|tile| tile.continent)
                .is_some_and(|continent| continent != home)
        })
    }

    /// Whether a city here is a colony to Colonial Offices and Colonial Taxes:
    /// on another continent than the Capital, or, where a ruleset gives a
    /// distance, that many tiles from it.
    pub(super) fn is_colony_ground(&self, pid: usize, position: Pos) -> bool {
        let least = self.rules.abilities.colony_distance_from_capital as i32;
        if least == 0 {
            return self.on_foreign_continent(pid, position);
        }
        self.home_capital(pid)
            .is_some_and(|capital| self.wdist(capital.pos, position) >= least)
    }

    pub(super) fn city_has_building_family(&self, city: &City, family: impl AsName) -> bool {
        city.buildings
            .iter()
            .any(|building| self.building_is_family(building, family))
    }

    pub(crate) fn building_is_family(&self, building: impl AsName, family: impl AsName) -> bool {
        let (building, family) = (building.as_name(), family.as_name());
        building == family
            || self
                .rules
                .buildings
                .get_interned(building)
                .is_some_and(|spec| spec.replaces == Some(family))
    }

    pub(super) fn city_has_active_building_family(&self, city: &City, family: impl AsName) -> bool {
        // The family test first: it fails for nearly every building, and the
        // district-activity walk it spares reads every district in the city.
        city.buildings.iter().any(|building| {
            self.building_is_family(building, family)
                && !city.pillaged_buildings.contains(building)
                && self.building_district_is_active(city, building)
        })
    }

    /// Ground that pays nothing at all whoever holds it: a flooded lowland
    /// waiting on a Flood Barrier, a plot inside a nuclear accident's fallout,
    /// and a district or wonder that is placed but not yet built.
    #[inline]
    pub(super) fn tile_pays_nothing(&self, tile: &crate::world::Tile) -> bool {
        tile.flooded || tile.fallout_until > self.turn || tile.is_a_building_site()
    }

    /// ★★★★★ WHAT THE GROUND ITSELF PAYS, before any owner's techs and civics.
    ///
    /// The ruleset's worked yield, a neighbouring feature's adjacency (Vesuvius,
    /// Yosemite), the permanent fertility a disaster left behind, and drought.
    /// None of it depends on who holds the plot — and every bit of it was
    /// invisible on a plot nobody held.
    ///
    /// [`Self::modeled_tile_yields`] used to hand an unowned tile straight to
    /// `Rules::worked_tile_yields`, which knows the catalogue and nothing else.
    /// A tile an eruption had enriched therefore read at its bare figure for
    /// every settle score, every Builder choice and every draw of the board
    /// until somebody's border finally reached it — and Volcanic Soil has no
    /// yields of its own, so the enrichment was the whole of what that plot was
    /// worth.
    pub(super) fn ground_tile_yields(&self, pos: Pos, tile: &crate::world::Tile) -> Yields {
        if self.tile_pays_nothing(tile) {
            return Yields::default();
        }
        with_worked_yield_tables(&self.rules, |tables| {
            self.paying_tile_yields_with_tables(tables, pos, None, tile, false, None, |_| {})
        })
    }

    #[inline]
    fn tile_triggers_adj_yield(
        tile: &crate::world::Tile,
        tables: &WorkedYieldTables,
        nazca_line: Name,
    ) -> bool {
        (tile.feature.is_some_and(|f| {
            tables
                .feature_has_adj
                .get(f.id() as usize)
                .copied()
                .unwrap_or(false)
        })) || tile.improvement == Some(nazca_line)
    }

    fn adj_yield_neighbor_mask(&self, tables: &WorkedYieldTables) -> Arc<AdjYieldNeighborMask> {
        let epoch = self.map.tiles.epoch();
        let write_chain = self.map.tiles.write_chain();
        let state_id = self.map.tiles.state_id();
        let tiles = self.map.tiles.values().as_slice();
        let tile_count = tiles.len();
        let names = CityYieldNames::get();
        let nazca_line = names.nazca_line;
        let hacienda = names.hacienda;
        let outback = names.outback_station;
        let seastead = names.seastead;
        let rules_ptr = Arc::as_ptr(&self.rules);
        let written_unchanged = |written: &[(u64, u64, Option<Pos>)],
                                 data: &AdjYieldMaskData|
         -> bool {
            for &(_, _, pos_opt) in written {
                let Some(pos) = pos_opt else {
                    return false;
                };
                if let Some(idx) = self.map.tiles.index_of(pos) {
                    let tile = &tiles[idx];
                    let imp = tile.improvement;
                    if Self::tile_triggers_adj_yield(tile, tables, nazca_line) != data.triggers(idx)
                        || (!data.has_any_hacienda && imp == Some(hacienda))
                        || (!data.has_any_outback && imp == Some(outback))
                        || (!data.has_any_seastead && imp == Some(seastead))
                    {
                        return false;
                    }
                }
            }
            true
        };
        let mut reused_data = {
            let borrowed = self.query_memo.adj_yield_neighbors.borrow();
            if let Some(cached) = borrowed.as_ref() {
                if cached.data.tile_count == tile_count
                    && Arc::ptr_eq(&cached.data.rules, &self.rules)
                {
                    if cached.epoch == epoch && cached.write_chain == write_chain {
                        return Arc::clone(cached);
                    }
                    // When only a small set of tiles was written since `cached`,
                    // inspect only those tiles; if none toggled `feature_has_adj`,
                    // `nazca_line`, `hacienda`, `outback_station`, or `seastead`,
                    // reuse the existing bitset without scanning the whole map.
                    if let Some(written) =
                        self.map.tiles.single_writes_since_chain(cached.write_chain)
                    {
                        if written_unchanged(written, &cached.data) {
                            Some(Arc::clone(&cached.data))
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                } else {
                    None
                }
            } else {
                None
            }
        };
        let mut tls_hit_exact = false;
        if reused_data.is_none() && state_id != 0 {
            reused_data = ADJ_YIELD_MASK_TLS.with(|cell| {
                let mut lru = cell.borrow_mut();
                if let Some(pos) = lru.iter().position(|e| {
                    e.state_id == state_id
                        && e.data.tile_count == tile_count
                        && e.rules.as_ptr() == rules_ptr
                        && e.rules.strong_count() > 0
                }) {
                    if pos != 0 {
                        let entry = lru.remove(pos);
                        lru.insert(0, entry);
                    }
                    tls_hit_exact = true;
                    return Some(Arc::clone(&lru[0].data));
                }
                for entry in lru.iter() {
                    if entry.state_id == 0
                        || entry.data.tile_count != tile_count
                        || entry.rules.as_ptr() != rules_ptr
                        || entry.rules.strong_count() == 0
                    {
                        continue;
                    }
                    if let Some(written) = self.map.tiles.single_writes_since_state(entry.state_id)
                    {
                        if written_unchanged(written, &entry.data) {
                            return Some(Arc::clone(&entry.data));
                        }
                    }
                }
                None
            });
        }
        let data = match reused_data {
            Some(data) => data,
            None => self.build_adj_yield_mask_data(tables, tiles, names),
        };
        if state_id != 0 && !tls_hit_exact {
            ADJ_YIELD_MASK_TLS.with(|cell| {
                let mut lru = cell.borrow_mut();
                if let Some(pos) = lru.iter().position(|e| {
                    e.state_id == state_id
                        && e.data.tile_count == tile_count
                        && e.rules.as_ptr() == rules_ptr
                        && e.rules.strong_count() > 0
                }) {
                    lru[pos].data = Arc::clone(&data);
                    if pos != 0 {
                        let entry = lru.remove(pos);
                        lru.insert(0, entry);
                    }
                } else {
                    if lru.len() >= ADJ_YIELD_MASK_TLS_CAP {
                        lru.pop();
                    }
                    lru.insert(
                        0,
                        AdjYieldMaskTlsEntry {
                            state_id,
                            rules: Arc::downgrade(&self.rules),
                            data: Arc::clone(&data),
                        },
                    );
                }
            });
        }
        let mask = Arc::new(AdjYieldNeighborMask {
            epoch,
            write_chain,
            data,
        });
        *self.query_memo.adj_yield_neighbors.borrow_mut() = Some(Arc::clone(&mask));
        mask
    }

    #[cold]
    #[inline(never)]
    fn build_adj_yield_mask_data(
        &self,
        tables: &WorkedYieldTables,
        tiles: &[crate::world::Tile],
        names: &CityYieldNames,
    ) -> Arc<AdjYieldMaskData> {
        let tile_count = tiles.len();
        let has_adj = tables.feature_has_adj.as_slice();
        let adj = self.map.cached_neighbor_indices();
        let mut bits: Vec<u64> = Vec::new();
        let mut triggers: Vec<u32> = Vec::new();
        let mut has_any = false;
        let mut has_any_hacienda = false;
        let mut has_any_outback = false;
        let mut has_any_seastead = false;
        for (idx, tile) in tiles.iter().enumerate() {
            if let Some(imp) = tile.improvement {
                if imp == names.hacienda {
                    has_any_hacienda = true;
                } else if imp == names.outback_station {
                    has_any_outback = true;
                } else if imp == names.seastead {
                    has_any_seastead = true;
                }
            }
            let is_trigger = match tile.feature {
                Some(f) if has_adj.get(f.id() as usize).copied().unwrap_or(false) => true,
                _ => tile.improvement == Some(names.nazca_line),
            };
            if is_trigger {
                if !has_any {
                    has_any = true;
                    bits.resize(tile_count.div_ceil(64), 0);
                }
                triggers.push(idx as u32);
                let fallback_nbrs;
                let nbrs = match adj {
                    Some(a) => a[idx].as_slice(),
                    None => {
                        fallback_nbrs = self.map.neighbor_indices(idx);
                        fallback_nbrs.as_slice()
                    }
                };
                for &nb in nbrs {
                    let nb = nb as usize;
                    if let Some(word) = bits.get_mut(nb >> 6) {
                        *word |= 1u64 << (nb & 63);
                    }
                }
            }
        }
        Arc::new(AdjYieldMaskData {
            tile_count,
            rules: Arc::clone(&self.rules),
            has_any,
            has_any_hacienda,
            has_any_outback,
            has_any_seastead,
            bits,
            triggers,
        })
    }

    #[cold]
    #[inline(never)]
    fn apply_drought_food_penalty(&self, tile: &crate::world::Tile, yields: &mut Yields) {
        let drought_food_protected = tile
            .owner_city
            .and_then(|city| self.cities.get(&city))
            .is_some_and(|city| self.city_disaster_protected(city, "drought_protection"))
            || (!tile.pillaged
                && tile.improvement.is_some_and(|improvement| {
                    self.rules.improvements[improvement]
                        .effects
                        .get("drought_food_protection")
                        .copied()
                        .unwrap_or(0.0)
                        > 0.0
                }));
        if !drought_food_protected {
            yields.food = (yields.food - 1.0).max(0.0);
        }
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    fn paying_tile_yields_with_tables(
        &self,
        tables: &WorkedYieldTables,
        pos: Pos,
        tile_index: Option<usize>,
        tile: &crate::world::Tile,
        need_visit: bool,
        adj_mask: Option<&AdjYieldNeighborMask>,
        mut visit: impl FnMut(&crate::world::Tile),
    ) -> Yields {
        let mut yields = tables.worked_tile_yields(&self.rules, tile);
        self.add_age_wonder_yields(tile, &mut yields);
        let mut ground_doubled = false;
        let mut adjacent = |neighbor: &crate::world::Tile| {
            if let Some(feature) = neighbor.feature {
                let id = feature.id() as usize;
                if tables.feature_has_adj.get(id).copied().unwrap_or(false) {
                    if let Some(info) = tables.feature_info_ref(feature) {
                        yields.add(info.adjacent_yields);
                        ground_doubled |= info.doubles_adjacent_ground;
                    }
                }
            }
            visit(neighbor);
        };
        if let Some(index) = tile_index.or_else(|| self.map.tiles.index_of(pos)) {
            let scan_neighbors = need_visit
                || match adj_mask {
                    Some(mask) => mask.has(index),
                    None => self.adj_yield_neighbor_mask(tables).has(index),
                };
            if scan_neighbors {
                let tiles = self.map.tiles.values().as_slice();
                let fallback_nbrs;
                let nbr_slice = match self.map.cached_neighbor_indices() {
                    Some(adj) => adj[index].as_slice(),
                    None => {
                        fallback_nbrs = self.map.neighbor_indices(index);
                        fallback_nbrs.as_slice()
                    }
                };
                for &neighbor in nbr_slice {
                    adjacent(&tiles[neighbor as usize]);
                }
            }
        } else {
            // A projection can supply a center outside the stored grid.
            for neighbor in self.nbrs(pos) {
                adjacent(&self.map.tiles[&neighbor]);
            }
        }
        if ground_doubled {
            yields.add(tables.ground_yields(&self.rules, tile));
        }
        yields.faith += tile.disaster_faith;
        // What a storm's silt left behind. Gathering Storm's disasters are a
        // trade, not a pure loss: the ground they wreck comes back richer.
        yields.food += tile.disaster_food;
        yields.production += tile.disaster_production;
        yields.science += f64::from(tile.disaster_science);
        yields.culture += f64::from(tile.disaster_culture);
        if tile.drought {
            self.apply_drought_food_penalty(tile, &mut yields);
        }
        yields
    }

    fn add_pasture_research(&self, pid: usize, yields: &mut Yields) {
        yields.food += self.tree_effect(pid, crate::name!("pasture_food"));
        yields.production += self.tree_effect(pid, crate::name!("pasture_production"));
    }

    /// The line attributed to a Pasture in a live tile's breakdown. Keep
    /// host adjustments and unrelated bonuses in the ground total only.
    pub(crate) fn pasture_yields(&self, tile: &crate::world::Tile, owner: Option<usize>) -> Yields {
        if tile.pillaged || self.tile_pays_nothing(tile) {
            return Yields::default();
        }
        let mut yields = self.rules.improvements[crate::name!("pasture")].yields;
        if let Some(pid) = owner {
            self.add_pasture_research(pid, &mut yields);
        }
        yields
    }

    #[inline]
    pub(super) fn player_can_have_cs_bonus(&self, pid: usize) -> bool {
        let player = &self.players[pid];
        (!player.is_minor || !player.alliances.is_empty())
            && (!player.alliances.is_empty()
                || (!player.is_minor
                    && player.alive
                    && (player.envoys.iter().any(|&(_, n)| n >= 3)
                        || (!player.governor_roster.is_empty()
                            && player
                                .governor_roster
                                .get_interned(CityYieldNames::get().amani)
                                .is_some_and(|s| {
                                    s.city.is_some() && self.turn >= s.disabled_until
                                })))))
    }

    #[inline(never)]
    fn build_owner_tile_yield_ctx(
        &self,
        pid: usize,
        player: &Player,
        tables: &WorkedYieldTables,
        names: &CityYieldNames,
        has_auckland: bool,
    ) -> OwnerTileYieldCtx {
        let mut out = OwnerTileYieldCtx {
            locked_mask: 0,
            locked: SmallList::new(None),
            reeds_production: 0.0,
            volcanic_geothermal_faith: 0.0,
            breathtaking_faith: 0.0,
            pantheon_ground: None,
            pantheon_plots: None,
            auckland_production: 0.0,
            has_empire_marsh_or_lake_wonder: false,
            empire_marsh_science: 0.0,
            empire_marsh_production: 0.0,
            empire_lake_food: 0.0,
            empire_lake_production: 0.0,
        };
        if self.cities.player_has_any_wonder(pid) {
            out.empire_marsh_science =
                self.empire_wonder_effect(pid, crate::name!("empire_marsh_science"));
            out.empire_marsh_production =
                self.empire_wonder_effect(pid, crate::name!("empire_marsh_production"));
            out.empire_lake_food = self.empire_wonder_effect(pid, crate::name!("empire_lake_food"));
            out.empire_lake_production =
                self.empire_wonder_effect(pid, crate::name!("empire_lake_production"));
            out.has_empire_marsh_or_lake_wonder = out.empire_marsh_science != 0.0
                || out.empire_marsh_production != 0.0
                || out.empire_lake_food != 0.0
                || out.empire_lake_production != 0.0;
        }
        let fast_ctx = self.player_fast_yield_ctx(pid);
        let tech_civic_bits = fast_ctx.map(|(tb, cb, _, _, _, _)| (tb, cb));
        for &(name, tb, cb, tech, civic) in &tables.gated_resources {
            let unlocked = if let Some((tbits, cbits)) = tech_civic_bits {
                let t_ok = match tb {
                    WYT_NO_BIT => true,
                    b if b < 128 => test_bit_128(tbits, b),
                    _ => tech.is_none_or(|t| self.has_tech_with_bits(pid, tech_civic_bits, t)),
                };
                if !t_ok {
                    false
                } else {
                    match cb {
                        WYT_NO_BIT => true,
                        b if b < 128 => test_bit_128(cbits, b),
                        _ => {
                            civic.is_none_or(|c| self.has_civic_with_bits(pid, tech_civic_bits, c))
                        }
                    }
                }
            } else {
                self.unlocked_with_bits(pid, None, &tech, &civic)
            };
            if !unlocked {
                out.locked_mask |= 1u64 << (name.id() & 63);
                out.locked.push(Some(name));
            }
        }
        if player.pantheon.is_some() {
            if let Some((_, _, _, Some(p_idx), _, _)) = fast_ctx {
                if let Some(Some(pt)) = tables.pantheon_tile_yields.get(p_idx) {
                    out.reeds_production = pt[0];
                    out.volcanic_geothermal_faith = pt[1];
                    out.breathtaking_faith = pt[2];
                }
                out.pantheon_ground = tables.pantheon_ground.get(p_idx).copied().flatten();
                out.pantheon_plots = tables.pantheon_city_yields.get(p_idx).copied().flatten();
            } else if let Some(effects) = self
                .player_pantheon_spec(pid)
                .map(|belief| &belief.effects)
                .filter(|effects| !effects.is_empty())
            {
                for (key, value) in effects.iter_named() {
                    if key == names.reeds_production {
                        out.reeds_production = value;
                    } else if key == names.volcanic_geothermal_faith {
                        out.volcanic_geothermal_faith = value;
                    } else if key == names.breathtaking_appeal_faith {
                        out.breathtaking_faith = value;
                    }
                }
                out.pantheon_ground = PantheonGround::of(effects);
                out.pantheon_plots = self.player_pantheon_plots(pid, tables);
            }
        }
        out.pantheon_plots = self.with_card_plots(pid, out.pantheon_plots, names);
        if has_auckland {
            let era = fast_ctx.map_or_else(|| self.player_era(pid), |(_, _, _, _, e, _)| e);
            out.auckland_production = if era >= 4 { 2.0 } else { 1.0 };
        }
        out
    }

    #[inline(never)]
    fn fill_city_tile_yield_context(
        &self,
        city: &City,
        cs_mask: Option<u16>,
        ctx: &mut CityTileYieldContext,
    ) {
        let pid = city.owner;
        let player = &self.players[pid];
        let tables = worked_yield_tables(&self.rules);
        let names = CityYieldNames::get();
        ctx.adj_mask = Some(self.adj_yield_neighbor_mask(tables));
        let has_auckland = match cs_mask {
            Some(mask) => (mask & CS_BONUS_AUCKLAND) != 0,
            None => {
                (self.city_yield_cs_bonus_mask(pid, CS_BONUS_AUCKLAND) & CS_BONUS_AUCKLAND) != 0
            }
        };
        let apply_owner = |o: &OwnerTileYieldCtx, ctx: &mut CityTileYieldContext| {
            ctx.locked_mask = o.locked_mask;
            ctx.locked = o.locked.clone();
            ctx.reeds_production = o.reeds_production;
            ctx.volcanic_geothermal_faith = o.volcanic_geothermal_faith;
            ctx.breathtaking_faith = o.breathtaking_faith;
            ctx.pantheon_ground = o.pantheon_ground;
            ctx.pantheon_plots = o.pantheon_plots;
            ctx.auckland_production = o.auckland_production;
            ctx.has_empire_marsh_or_lake_wonder = o.has_empire_marsh_or_lake_wonder;
            ctx.empire_marsh_science = o.empire_marsh_science;
            ctx.empire_marsh_production = o.empire_marsh_production;
            ctx.empire_lake_food = o.empire_lake_food;
            ctx.empire_lake_production = o.empire_lake_production;
        };
        let built = self.build_owner_tile_yield_ctx(pid, player, tables, names, has_auckland);
        apply_owner(&built, ctx);
        if !player.governor_roster.is_empty() {
            let mut unimproved_feature_gold = 0.0;
            let mut renewable_gold = 0.0;
            let mut fishery = 0.0;
            let mut city_park = 0.0;
            let mut any_est = false;
            for (&gname, state) in &player.governor_roster {
                if state.city != Some(city.id)
                    || self
                        .established_roster_governor(pid, gname, state)
                        .is_none()
                {
                    continue;
                }
                any_est = true;
                if let Some(entry) = tables.governor_tile_yield(gname) {
                    unimproved_feature_gold += entry.base.unimproved_feature_gold;
                    renewable_gold += entry.base.renewable_gold;
                    fishery += entry.base.fishery;
                    city_park += entry.base.city_park;
                    if !state.promotions.is_empty() && !entry.promotions.is_empty() {
                        for (promo, pe) in &entry.promotions {
                            if state.promotions.contains(promo) {
                                unimproved_feature_gold += pe.unimproved_feature_gold;
                                renewable_gold += pe.renewable_gold;
                                fishery += pe.fishery;
                                city_park += pe.city_park;
                            }
                        }
                    }
                } else {
                    let spec = &self.rules.governors[&gname];
                    let base = GovernorTileYieldEffects::from_effects(&spec.effects, names);
                    unimproved_feature_gold += base.unimproved_feature_gold;
                    renewable_gold += base.renewable_gold;
                    fishery += base.fishery;
                    city_park += base.city_park;
                    if !state.promotions.is_empty() {
                        for (promo, pspec) in &spec.promotions {
                            if pspec.effects.is_empty() || !state.promotions.contains(promo) {
                                continue;
                            }
                            let pe = GovernorTileYieldEffects::from_effects(&pspec.effects, names);
                            unimproved_feature_gold += pe.unimproved_feature_gold;
                            renewable_gold += pe.renewable_gold;
                            fishery += pe.fishery;
                            city_park += pe.city_park;
                        }
                    }
                }
            }
            if any_est {
                ctx.has_established_governor = true;
                ctx.unimproved_feature_gold = unimproved_feature_gold;
                ctx.renewable_gold = renewable_gold;
                ctx.liang_fishery = fishery > 0.0;
                ctx.liang_city_park = city_park > 0.0;
            }
        }
        if !city.buildings.is_empty() {
            let mut any_b_tile = false;
            let b_slots = &tables.building_tile_yield_slot;
            let b_entries = &tables.building_tile_yield_entries;
            for building in &city.buildings {
                let Some(slot) = b_slots.get(building.id() as usize).copied().flatten() else {
                    continue;
                };
                if city.pillaged_buildings.contains(building)
                    || !self.building_district_is_active(city, building)
                {
                    continue;
                }
                any_b_tile = true;
                let e = &b_entries[slot as usize];
                ctx.cereal_resource_food += e.cereal_resource_food;
                ctx.fresh_water_tile_food += e.fresh_water_tile_food;
                ctx.coast_tile_food += e.coast_tile_food;
                ctx.coast_tile_gold += e.coast_tile_gold;
                ctx.unimproved_coast_production += e.unimproved_coast_production;
                ctx.coastal_resource_production += e.coastal_resource_production;
                ctx.rainforest_marsh_science += e.rainforest_marsh_science;
                ctx.reef_science += e.reef_science;
                ctx.coast_resource_science += e.coast_resource_science;
                ctx.passable_feature_culture += e.passable_feature_culture;
                ctx.passable_feature_faith += e.passable_feature_faith;
                ctx.breathtaking_adjacent_food += e.breathtaking_adjacent_food;
                ctx.breathtaking_adjacent_production += e.breathtaking_adjacent_production;
                ctx.breathtaking_adjacent_gold += e.breathtaking_adjacent_gold;
                ctx.breathtaking_adjacent_science += e.breathtaking_adjacent_science;
                ctx.breathtaking_adjacent_culture += e.breathtaking_adjacent_culture;
                ctx.breathtaking_adjacent_faith += e.breathtaking_adjacent_faith;
                ctx.charming_adjacent_food += e.charming_adjacent_food;
                ctx.charming_adjacent_gold += e.charming_adjacent_gold;
                ctx.charming_adjacent_science += e.charming_adjacent_science;
                ctx.charming_adjacent_faith += e.charming_adjacent_faith;
            }
            let has_preserve_bonus = ctx.breathtaking_adjacent_food != 0.0
                || ctx.breathtaking_adjacent_production != 0.0
                || ctx.breathtaking_adjacent_gold != 0.0
                || ctx.breathtaking_adjacent_science != 0.0
                || ctx.breathtaking_adjacent_culture != 0.0
                || ctx.breathtaking_adjacent_faith != 0.0
                || ctx.charming_adjacent_food != 0.0
                || ctx.charming_adjacent_gold != 0.0
                || ctx.charming_adjacent_science != 0.0
                || ctx.charming_adjacent_faith != 0.0;
            if has_preserve_bonus && !city.districts.is_empty() {
                ctx.has_active_preserve =
                    self.city_has_active_district_family(city, names.preserve);
            }
            ctx.has_building_tile_effects = any_b_tile;
        }
        if !city.wonders.is_empty() {
            let w_slots = &tables.wonder_tile_yield_slot;
            let w_entries = &tables.wonder_tile_yield_entries;
            for (wonder, _) in city.working_wonders() {
                let Some(slot) = w_slots.get(wonder.id() as usize).copied().flatten() else {
                    continue;
                };
                ctx.has_wonder_tile_effects = true;
                let e = &w_entries[slot as usize];
                ctx.city_floodplain_science += e.city_floodplain_science;
                ctx.city_floodplain_production += e.city_floodplain_production;
                ctx.city_coast_science += e.city_coast_science;
                ctx.city_coast_culture += e.city_coast_culture;
                ctx.city_coast_faith += e.city_coast_faith;
                ctx.city_desert_food += e.city_desert_food;
                ctx.city_desert_production += e.city_desert_production;
                ctx.city_desert_gold += e.city_desert_gold;
                ctx.city_rainforest_culture += e.city_rainforest_culture;
                ctx.city_rainforest_production += e.city_rainforest_production;
                ctx.city_tundra_food += e.city_tundra_food;
                ctx.city_tundra_production += e.city_tundra_production;
                ctx.city_tundra_culture += e.city_tundra_culture;
                ctx.city_mine_quarry_production += e.city_mine_quarry_production;
            }
        }
        ctx.mother_russia = self.has_mother_russia(pid);
        ctx.last_best_west = self.has_last_best_west(pid);
        ctx.great_mountains = self.has_great_mountains(pid);
        ctx.leader_land = self.leader_land(pid);
        ctx.has_any_city_tile_bonus = ctx.reeds_production != 0.0
            || ctx.mother_russia
            || ctx.last_best_west
            || ctx.great_mountains
            || ctx.leader_land.is_some()
            || ctx.pantheon_plots.is_some()
            || ctx.pantheon_ground.is_some()
            || ctx.volcanic_geothermal_faith != 0.0
            || ctx.breathtaking_faith.to_bits() != 0
            || ctx.auckland_production != 0.0
            || ctx.has_established_governor
            || ctx.has_building_tile_effects
            || ctx.has_empire_marsh_or_lake_wonder
            || ctx.has_wonder_tile_effects;
        ctx.plain_land_has_bonus = ctx.breathtaking_faith.to_bits() != 0
            || ctx.pantheon_ground.is_some()
            || ctx.mother_russia
            || ctx.great_mountains
            || ctx.fresh_water_tile_food != 0.0
            || ctx.has_active_preserve
            || ctx.has_wonder_tile_effects;
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    pub(super) fn workable_tile_yields_for_city_with_memo(
        &self,
        city: &City,
        pos: Pos,
        tile_index: Option<usize>,
        tile: &crate::world::Tile,
        tables: &WorkedYieldTables,
        ctx: &mut Option<CityTileYieldContext>,
        tile_memo: Option<&mut crate::fast_map::FastMap<Pos, Yields>>,
        has_tile_adj: bool,
        cs_mask: Option<u16>,
    ) -> Yields {
        let modeled = if let Some(memo) = tile_memo {
            if let Some(&cached) = memo.get(&pos) {
                cached
            } else {
                let value = self.compute_workable_tile_yields(
                    city, pos, tile_index, tile, tables, ctx, cs_mask,
                );
                memo.insert(pos, value);
                value
            }
        } else {
            self.compute_workable_tile_yields(city, pos, tile_index, tile, tables, ctx, cs_mask)
        };
        if has_tile_adj {
            self.corrected_tile_yields(pos, modeled)
        } else {
            modeled
        }
    }

    #[allow(clippy::too_many_arguments)]
    #[inline(never)]
    fn compute_workable_tile_yields(
        &self,
        city: &City,
        pos: Pos,
        tile_index: Option<usize>,
        tile: &crate::world::Tile,
        tables: &WorkedYieldTables,
        ctx: &mut Option<CityTileYieldContext>,
        cs_mask: Option<u16>,
    ) -> Yields {
        if tile.owner_city == Some(city.id) {
            if ctx.is_none() {
                *ctx = Some(CityTileYieldContext::default());
                self.fill_city_tile_yield_context(city, cs_mask, ctx.as_mut().unwrap());
            }
            let ctx = ctx.as_ref().unwrap();
            if tile.improvement.is_none()
                && tile.resource.is_none()
                && !tile.drought
                && !self.tile_pays_nothing(tile)
            {
                if let Some(index) = tile_index {
                    if ctx.adj_mask.as_deref().is_some_and(|m| !m.has(index))
                        && (!ctx.has_any_city_tile_bonus
                            || (tile.feature.is_none()
                                && !ctx.plain_land_has_bonus
                                && (tables.terrain_flag(tile.terrain)
                                    & (WYT_T_COAST_OR_LAKE | WYT_T_WATER))
                                    == 0))
                    {
                        let mut yields = tables.worked_tile_yields(&self.rules, tile);
                        self.add_age_wonder_yields(tile, &mut yields);
                        yields.faith += tile.disaster_faith;
                        yields.food += tile.disaster_food;
                        yields.production += tile.disaster_production;
                        yields.science += f64::from(tile.disaster_science);
                        yields.culture += f64::from(tile.disaster_culture);
                        return yields;
                    }
                }
            }
            let unworked;
            let eff_tile = if tile.pillaged && tile.improvement.is_some() {
                unworked = crate::world::Tile {
                    improvement: None,
                    ..*tile
                };
                &unworked
            } else {
                tile
            };
            self.player_tile_yields_with_city_using_tables(
                tables,
                city.owner,
                pos,
                tile_index,
                eff_tile,
                Some((city, ctx)),
            )
        } else {
            self.modeled_tile_yields_uncached(tile)
        }
    }

    pub(super) fn player_tile_yields(
        &self,
        pid: usize,
        pos: Pos,
        tile: &crate::world::Tile,
    ) -> Yields {
        self.player_tile_yields_with_city(pid, pos, tile, None)
    }

    fn city_imp_tree_bonuses<'a>(
        &self,
        pid: usize,
        ctx: &'a CityTileYieldContext,
    ) -> &'a CityImpTreeBonuses {
        ctx.imp_tree.get_or_init(|| {
            let tables = worked_yield_tables(&self.rules);
            let player = &self.players[pid];
            if player.techs.is_empty() && player.civics.is_empty() {
                let mut mine = Yields {
                    production: -0.0,
                    ..Yields::default()
                };
                if self.owns_civ_unique(pid, "Mali") {
                    mine.gold += 4.0;
                    mine.production -= 1.0;
                } else if self.owns_civ_unique(pid, "Gaul") {
                    mine.culture += 1.0;
                }
                CityImpTreeBonuses {
                    mine,
                    pasture_food: -0.0,
                    pasture_production: -0.0,
                    quarry_production: -0.0,
                    plantation_food: -0.0,
                    plantation_gold: -0.0,
                    camp_food: -0.0,
                    camp_production: -0.0,
                    camp_gold: -0.0,
                    fishing_boats_food: -0.0,
                    fishing_boats_gold: -0.0,
                    fishing_boats_production: -0.0,
                    lumber_mill_production: -0.0,
                    oil_improvement_production: -0.0,
                    farm_adjacency_food: -0.0,
                    farm_pair_adjacency_food: -0.0,
                }
            } else if tables.imp_tree_fits_bits {
                if let Some((tb, cb)) = self.player_tech_civic_bits(pid) {
                    let mut b = CityImpTreeBonuses {
                        mine: Yields {
                            production: -0.0,
                            ..Yields::default()
                        },
                        pasture_food: -0.0,
                        pasture_production: -0.0,
                        quarry_production: -0.0,
                        plantation_food: -0.0,
                        plantation_gold: -0.0,
                        camp_food: -0.0,
                        camp_production: -0.0,
                        camp_gold: -0.0,
                        fishing_boats_food: -0.0,
                        fishing_boats_gold: -0.0,
                        fishing_boats_production: -0.0,
                        lumber_mill_production: -0.0,
                        oil_improvement_production: -0.0,
                        farm_adjacency_food: -0.0,
                        farm_pair_adjacency_food: -0.0,
                    };
                    let mut apply_row = |row: &ImpTreeBonusRow| {
                        if row.mine_production != 0.0 {
                            b.mine.production += row.mine_production;
                        }
                        if row.pasture_food != 0.0 {
                            b.pasture_food += row.pasture_food;
                        }
                        if row.pasture_production != 0.0 {
                            b.pasture_production += row.pasture_production;
                        }
                        if row.quarry_production != 0.0 {
                            b.quarry_production += row.quarry_production;
                        }
                        if row.plantation_food != 0.0 {
                            b.plantation_food += row.plantation_food;
                        }
                        if row.plantation_gold != 0.0 {
                            b.plantation_gold += row.plantation_gold;
                        }
                        if row.camp_food != 0.0 {
                            b.camp_food += row.camp_food;
                        }
                        if row.camp_production != 0.0 {
                            b.camp_production += row.camp_production;
                        }
                        if row.camp_gold != 0.0 {
                            b.camp_gold += row.camp_gold;
                        }
                        if row.fishing_boats_food != 0.0 {
                            b.fishing_boats_food += row.fishing_boats_food;
                        }
                        if row.fishing_boats_gold != 0.0 {
                            b.fishing_boats_gold += row.fishing_boats_gold;
                        }
                        if row.fishing_boats_production != 0.0 {
                            b.fishing_boats_production += row.fishing_boats_production;
                        }
                        if row.lumber_mill_production != 0.0 {
                            b.lumber_mill_production += row.lumber_mill_production;
                        }
                        if row.oil_improvement_production != 0.0 {
                            b.oil_improvement_production += row.oil_improvement_production;
                        }
                        if row.farm_adjacency_food != 0.0 {
                            b.farm_adjacency_food += row.farm_adjacency_food;
                        }
                        if row.farm_pair_adjacency_food != 0.0 {
                            b.farm_pair_adjacency_food += row.farm_pair_adjacency_food;
                        }
                    };
                    let mut tm = tb & tables.imp_tech_bitmask;
                    while tm != 0 {
                        let bit = tm.trailing_zeros() as usize;
                        tm &= tm - 1;
                        apply_row(&tables.imp_tree_rows[tables.imp_tech_slot[bit] as usize]);
                    }
                    let mut cm = cb & tables.imp_civic_bitmask;
                    while cm != 0 {
                        let bit = cm.trailing_zeros() as usize;
                        cm &= cm - 1;
                        apply_row(&tables.imp_tree_rows[tables.imp_civic_slot[bit] as usize]);
                    }
                    if let Some(Some(cy)) = self
                        .player_civ_and_pantheon_idx(pid)
                        .and_then(|(civ_idx, _)| civ_idx)
                        .and_then(|idx| tables.civ_city_yields.get(idx))
                    {
                        if (cy.is_mali || cy.is_gaul) && self.uses_civ6_content(pid) {
                            if cy.is_mali {
                                b.mine.gold += 4.0;
                                b.mine.production -= 1.0;
                            } else if cy.is_gaul {
                                b.mine.culture += 1.0;
                            }
                        }
                    } else if self.owns_civ_unique(pid, "Mali") {
                        b.mine.gold += 4.0;
                        b.mine.production -= 1.0;
                    } else if self.owns_civ_unique(pid, "Gaul") {
                        b.mine.culture += 1.0;
                    }
                    b
                } else {
                    let names = CityYieldNames::get();
                    CityImpTreeBonuses {
                        mine: self.mine_yield_changes(pid),
                        pasture_food: self.tree_effect(pid, crate::name!("pasture_food")),
                        pasture_production: self
                            .tree_effect(pid, crate::name!("pasture_production")),
                        quarry_production: self.tree_effect(pid, names.quarry_production),
                        plantation_food: self.tree_effect(pid, names.plantation_food),
                        plantation_gold: self.tree_effect(pid, names.plantation_gold),
                        camp_food: self.tree_effect(pid, names.camp_food),
                        camp_production: self.tree_effect(pid, names.camp_production),
                        camp_gold: self.tree_effect(pid, names.camp_gold),
                        fishing_boats_food: self.tree_effect(pid, names.fishing_boats_food),
                        fishing_boats_gold: self.tree_effect(pid, names.fishing_boats_gold),
                        fishing_boats_production: self
                            .tree_effect(pid, names.fishing_boats_production),
                        lumber_mill_production: self.tree_effect(pid, names.lumber_mill_production),
                        oil_improvement_production: self
                            .tree_effect(pid, names.oil_improvement_production),
                        farm_adjacency_food: self.tree_effect(pid, names.farm_adjacency_food),
                        farm_pair_adjacency_food: self
                            .tree_effect(pid, names.farm_pair_adjacency_food),
                    }
                }
            } else {
                let names = CityYieldNames::get();
                CityImpTreeBonuses {
                    mine: self.mine_yield_changes(pid),
                    pasture_food: self.tree_effect(pid, crate::name!("pasture_food")),
                    pasture_production: self.tree_effect(pid, crate::name!("pasture_production")),
                    quarry_production: self.tree_effect(pid, names.quarry_production),
                    plantation_food: self.tree_effect(pid, names.plantation_food),
                    plantation_gold: self.tree_effect(pid, names.plantation_gold),
                    camp_food: self.tree_effect(pid, names.camp_food),
                    camp_production: self.tree_effect(pid, names.camp_production),
                    camp_gold: self.tree_effect(pid, names.camp_gold),
                    fishing_boats_food: self.tree_effect(pid, names.fishing_boats_food),
                    fishing_boats_gold: self.tree_effect(pid, names.fishing_boats_gold),
                    fishing_boats_production: self.tree_effect(pid, names.fishing_boats_production),
                    lumber_mill_production: self.tree_effect(pid, names.lumber_mill_production),
                    oil_improvement_production: self
                        .tree_effect(pid, names.oil_improvement_production),
                    farm_adjacency_food: self.tree_effect(pid, names.farm_adjacency_food),
                    farm_pair_adjacency_food: self.tree_effect(pid, names.farm_pair_adjacency_food),
                }
            }
        })
    }

    fn player_tile_yields_with_city(
        &self,
        pid: usize,
        pos: Pos,
        tile: &crate::world::Tile,
        city_ctx: Option<(&City, &CityTileYieldContext)>,
    ) -> Yields {
        let tables = worked_yield_tables(&self.rules);
        self.player_tile_yields_with_city_using_tables(tables, pid, pos, None, tile, city_ctx)
    }

    fn player_tile_yields_with_city_using_tables(
        &self,
        tables: &WorkedYieldTables,
        pid: usize,
        pos: Pos,
        tile_index: Option<usize>,
        tile: &crate::world::Tile,
        city_ctx: Option<(&City, &CityTileYieldContext)>,
    ) -> Yields {
        if self.tile_pays_nothing(tile) {
            return Yields::default();
        }
        // A citizen in Xi’an worked the same Plains for 1/1 on turns 7–8
        // and 2/2 on turn 9 when Animal Husbandry revealed Horses. Project
        // the owner's knowledge before applying resource-dependent bonuses
        // or drought. The deposit and any existing improvement stay put.
        if let Some(resource) = tile.resource {
            let hidden = match city_ctx {
                Some((_, ctx)) => {
                    let id = resource.id() as usize;
                    !tables.known_resources.get(id).copied().unwrap_or(false)
                        || ((ctx.locked_mask & (1u64 << (id & 63))) != 0
                            && ctx.locked.contains(&Some(resource)))
                }
                None => !self.resource_visible_to(pid, resource),
            };
            if hidden {
                return self.player_tile_yields_hidden_resource(
                    tables, pid, pos, tile_index, tile, city_ctx,
                );
            }
        }
        // Count the player's active Nazca Lines and common improvement/city
        // neighbor predicates while reading the ground. Apply each bonus in
        // the original yield order.
        self.player_tile_yields_with_city_tables(tables, pid, pos, tile_index, tile, city_ctx)
    }

    #[cold]
    #[inline(never)]
    fn player_tile_yields_hidden_resource(
        &self,
        tables: &WorkedYieldTables,
        pid: usize,
        pos: Pos,
        tile_index: Option<usize>,
        tile: &crate::world::Tile,
        city_ctx: Option<(&City, &CityTileYieldContext)>,
    ) -> Yields {
        let ground = crate::world::Tile {
            resource: None,
            ..*tile
        };
        self.player_tile_yields_with_city_tables(tables, pid, pos, tile_index, &ground, city_ctx)
    }

    #[inline(never)]
    fn player_tile_yields_with_city_tables(
        &self,
        tables: &WorkedYieldTables,
        pid: usize,
        pos: Pos,
        tile_index: Option<usize>,
        tile: &crate::world::Tile,
        city_ctx: Option<(&City, &CityTileYieldContext)>,
    ) -> Yields {
        let names = CityYieldNames::get();
        let nazca_line = names.nazca_line;
        let farm_name = names.farm;
        let hacienda_name = names.hacienda;
        let outback_name = names.outback_station;
        let seastead_name = names.seastead;
        let fishery_name = names.fishery;
        let lake_name = names.lake;
        let preserve_name = names.preserve;

        let imp_kind = tile.improvement.map(|imp| tables.imp_kind(imp));
        let cached_tree = imp_kind.and_then(|kind| {
            city_ctx.and_then(|(_, ctx)| {
                matches!(
                    kind,
                    ImpYieldKind::Mine
                        | ImpYieldKind::Pasture
                        | ImpYieldKind::Quarry
                        | ImpYieldKind::Plantation
                        | ImpYieldKind::Camp
                        | ImpYieldKind::FishingBoats
                        | ImpYieldKind::LumberMill
                        | ImpYieldKind::Oil
                        | ImpYieldKind::Farm
                )
                .then(|| self.city_imp_tree_bonuses(pid, ctx))
            })
        });
        let adj_mask = city_ctx.and_then(|(_, ctx)| ctx.adj_mask.as_deref());
        let (count_farms, farm_uncached, count_haciendas, count_seasteads, count_sea_resources) =
            match imp_kind {
                Some(ImpYieldKind::Farm) => {
                    let (cf, fu) = if let Some(t) = cached_tree {
                        (
                            t.farm_adjacency_food > 0.0 || t.farm_pair_adjacency_food != 0.0,
                            None,
                        )
                    } else {
                        let mech = self.tree_effect(pid, names.farm_adjacency_food);
                        let pair = if mech > 0.0 {
                            0.0
                        } else {
                            self.tree_effect(pid, names.farm_pair_adjacency_food)
                        };
                        (mech > 0.0 || pair != 0.0, Some((mech, pair)))
                    };
                    (cf, fu, false, false, false)
                }
                Some(ImpYieldKind::Plantation) => (
                    false,
                    None,
                    adj_mask.is_none_or(AdjYieldNeighborMask::has_any_hacienda),
                    false,
                    false,
                ),
                Some(ImpYieldKind::FishingBoats) => (
                    false,
                    None,
                    false,
                    adj_mask.is_none_or(AdjYieldNeighborMask::has_any_seastead),
                    false,
                ),
                Some(_) => (
                    false,
                    None,
                    false,
                    false,
                    !tile.pillaged && tile.improvement == Some(fishery_name),
                ),
                None => (false, None, false, false, false),
            };
        let count_outbacks = matches!(imp_kind, Some(ImpYieldKind::Pasture))
            && adj_mask.is_none_or(AdjYieldNeighborMask::has_any_outback);
        let need_fresh_water = !tile.has_river()
            && match city_ctx {
                Some((_, ctx)) => ctx.fresh_water_tile_food != 0.0,
                None => tile.owner_city.is_some(),
            };
        let need_preserve = parks::is_unimproved(tile)
            && tile.district.is_none()
            && tile.wonder.is_none()
            && match city_ctx {
                Some((_, ctx)) => ctx.has_active_preserve,
                None => tile.owner_city.is_some(),
            };
        let tile_not_pillaged = !tile.pillaged;

        let mut lines = 0usize;
        let mut adjacent_farms = 0usize;
        let mut adjacent_haciendas = 0usize;
        let mut adjacent_outbacks = 0usize;
        let mut adjacent_seasteads = 0usize;
        let mut adjacent_sea_resources = 0usize;
        let mut adjacent_fresh_water = false;
        let mut adjacent_preserve = false;
        let need_any_neighbor_extra = count_farms
            || count_haciendas
            || count_outbacks
            || count_seasteads
            || count_sea_resources
            || need_fresh_water
            || need_preserve;
        let mut yields = self.paying_tile_yields_with_tables(
            tables,
            pos,
            tile_index,
            tile,
            need_any_neighbor_extra,
            adj_mask,
            |neighbor| {
                if !neighbor.pillaged {
                    if let Some(imp) = neighbor.improvement {
                        if imp == nazca_line
                            && tile_not_pillaged
                            && neighbor
                                .owner_city
                                .and_then(|city_id| self.cities.owner_of(city_id))
                                == Some(pid)
                        {
                            lines += 1;
                        }
                        if need_any_neighbor_extra {
                            if count_farms && imp == farm_name {
                                adjacent_farms += 1;
                            }
                            if count_haciendas && imp == hacienda_name {
                                adjacent_haciendas += 1;
                            }
                            if count_outbacks && imp == outback_name {
                                adjacent_outbacks += 1;
                            }
                            if count_seasteads && imp == seastead_name {
                                adjacent_seasteads += 1;
                            }
                        }
                    }
                }
                if need_any_neighbor_extra {
                    if count_sea_resources
                        && (neighbor.resource)
                            .is_some_and(|resource| self.resource_pays_beside(pid, resource))
                        && (tables.terrain_flag(neighbor.terrain) & WYT_T_WATER != 0)
                    {
                        adjacent_sea_resources += 1;
                    }
                    if need_fresh_water
                        && !adjacent_fresh_water
                        && self.rules.is_fresh_water_source(neighbor)
                    {
                        adjacent_fresh_water = true;
                    }
                    if need_preserve
                        && !adjacent_preserve
                        && neighbor.owner_city == tile.owner_city
                        && !neighbor.pillaged
                        && neighbor.district.is_some_and(|district| {
                            self.district_is_family(district, preserve_name)
                        })
                    {
                        adjacent_preserve = true;
                    }
                }
            },
        );
        if let Some(imp_kind) = imp_kind {
            match imp_kind {
                ImpYieldKind::Other => {}
                ImpYieldKind::Mine => {
                    if let Some(t) = cached_tree {
                        yields.add(t.mine);
                    } else {
                        yields.add(self.mine_yield_changes(pid));
                    }
                }
                ImpYieldKind::Pasture => {
                    if let Some(t) = cached_tree {
                        yields.food += t.pasture_food;
                        yields.production += t.pasture_production;
                    } else {
                        self.add_pasture_research(pid, &mut yields);
                    }
                    // `Pasture_Outback_Production` asks who owns the Pasture
                    // for Steam Power and nobody for the Outback Station.
                    if adjacent_outbacks > 0
                        && self.players[pid]
                            .techs
                            .contains(&crate::name!("steam_power"))
                    {
                        yields.production += adjacent_outbacks as f64
                            * self.rules.improvements[outback_name]
                                .effects
                                .get("adjacent_pasture_production_after_steam_power")
                                .copied()
                                .unwrap_or(0.0);
                    }
                }
                ImpYieldKind::Quarry => {
                    yields.production += match cached_tree {
                        Some(t) => t.quarry_production,
                        None => self.tree_effect(pid, names.quarry_production),
                    };
                }
                ImpYieldKind::Plantation => {
                    if let Some(t) = cached_tree {
                        yields.food += t.plantation_food;
                        yields.gold += t.plantation_gold;
                    } else {
                        yields.food += self.tree_effect(pid, names.plantation_food);
                        yields.gold += self.tree_effect(pid, names.plantation_gold);
                    }
                    if adjacent_haciendas > 0 {
                        let adjacent_haciendas = adjacent_haciendas as f64;
                        let hacienda = &self.rules.improvements[hacienda_name].effects;
                        yields.production += if self.has_civic(pid, names.rapid_deployment) {
                            adjacent_haciendas
                                * hacienda
                                    .get("adjacent_hacienda_production_after_rapid_deployment")
                                    .copied()
                                    .unwrap_or(0.0)
                        } else {
                            (adjacent_haciendas / 2.0).floor()
                                * hacienda
                                    .get("adjacent_hacienda_pair_production")
                                    .copied()
                                    .unwrap_or(0.0)
                        };
                    }
                }
                ImpYieldKind::Camp => {
                    if let Some(t) = cached_tree {
                        yields.food += t.camp_food;
                        yields.production += t.camp_production;
                        yields.gold += t.camp_gold;
                    } else {
                        yields.food += self.tree_effect(pid, names.camp_food);
                        yields.production += self.tree_effect(pid, names.camp_production);
                        yields.gold += self.tree_effect(pid, names.camp_gold);
                    }
                }
                ImpYieldKind::FishingBoats => {
                    if let Some(t) = cached_tree {
                        yields.food += t.fishing_boats_food;
                        yields.gold += t.fishing_boats_gold;
                        yields.production += t.fishing_boats_production;
                    } else {
                        yields.food += self.tree_effect(pid, names.fishing_boats_food);
                        yields.gold += self.tree_effect(pid, names.fishing_boats_gold);
                        // Colonialism's +1 Production (Improvement_BonusYieldChanges,
                        // the row a duplicate Id hid from the audit — see
                        // civ6_fidelity.py TABLE_KEYS).
                        yields.production += self.tree_effect(pid, names.fishing_boats_production);
                    }
                    // Each adjacent Seastead lifts its neighbouring Fishing Boats.
                    if adjacent_seasteads > 0 {
                        yields.production += adjacent_seasteads as f64
                            * self.rules.improvements[seastead_name]
                                .effects
                                .get("adjacent_fishing_boats_production")
                                .copied()
                                .unwrap_or(0.0);
                    }
                }
                ImpYieldKind::Seastead
                | ImpYieldKind::Pairidaeza
                | ImpYieldKind::Sphinx
                | ImpYieldKind::Kurgan
                | ImpYieldKind::Mound
                | ImpYieldKind::Monastery
                | ImpYieldKind::ColossalHead
                | ImpYieldKind::Mahavihara
                | ImpYieldKind::Moai
                | ImpYieldKind::Mekewap
                | ImpYieldKind::TradingDome
                | ImpYieldKind::Batey
                | ImpYieldKind::RockHewnChurch
                | ImpYieldKind::Ziggurat
                | ImpYieldKind::GreatWall
                | ImpYieldKind::Chateau
                | ImpYieldKind::GolfCourse
                | ImpYieldKind::Hacienda
                | ImpYieldKind::IceHockeyRink
                | ImpYieldKind::Kampung
                | ImpYieldKind::Mission
                | ImpYieldKind::NubianPyramid
                | ImpYieldKind::OpenAirMuseum
                | ImpYieldKind::OutbackStation
                | ImpYieldKind::Polder
                | ImpYieldKind::Stepwell
                | ImpYieldKind::TerraceFarm => {
                    self.apply_unique_improvement_tile_yields(
                        tables,
                        pid,
                        pos,
                        tile,
                        imp_kind,
                        &mut yields,
                    );
                }
                ImpYieldKind::LumberMill => {
                    yields.production += match cached_tree {
                        Some(t) => t.lumber_mill_production,
                        None => self.tree_effect(pid, names.lumber_mill_production),
                    };
                }
                ImpYieldKind::Oil => {
                    yields.production += match cached_tree {
                        Some(t) => t.oil_improvement_production,
                        None => self.tree_effect(pid, names.oil_improvement_production),
                    };
                }
                ImpYieldKind::Farm => {
                    let adjacent_farms = adjacent_farms as f64;
                    // Farms_MedievalAdjacency pays Feudalism +1 Food per TWO
                    // adjacent Farms and carries ObsoleteTech
                    // TECH_REPLACEABLE_PARTS; Farms_MechanizedAdjacency then pays
                    // +1 per Farm. The second replaces the first rather than
                    // stacking with it, exactly as Stirrups does to the Kurgan.
                    let mechanized = match cached_tree {
                        Some(t) => t.farm_adjacency_food,
                        None => farm_uncached
                            .map(|(m, _)| m)
                            .unwrap_or_else(|| self.tree_effect(pid, names.farm_adjacency_food)),
                    };
                    if mechanized > 0.0 {
                        yields.food += adjacent_farms * mechanized;
                    } else {
                        let pair = match cached_tree {
                            Some(t) => t.farm_pair_adjacency_food,
                            None => farm_uncached.map(|(_, p)| p).unwrap_or_else(|| {
                                self.tree_effect(pid, names.farm_pair_adjacency_food)
                            }),
                        };
                        yields.food += (adjacent_farms / 2.0).floor() * pair;
                    }
                }
            }
        }
        // Nazca Lines deliberately have no workable yield of their own. Their
        // value is the pattern they create around them, so apply every active
        // neighbouring line to this tile rather than teaching the governor to
        // work an unworkable geoglyph.
        if lines > 0 {
            self.apply_nazca_line_tile_yields(tables, pid, tile, nazca_line, lines, &mut yields);
        }
        if !tile.pillaged {
            if let Some(improvement) = tile.improvement {
                self.add_improvement_appeal_yields(tables, pos, improvement, &mut yields);
            }
        }

        let city = match city_ctx {
            Some((city, _)) => city,
            None => {
                let Some(city) = tile
                    .owner_city
                    .and_then(|city_id| self.cities.get(&city_id))
                    .filter(|city| city.owner == pid)
                else {
                    return yields;
                };
                city
            }
        };

        if let Some((_, ctx)) = city_ctx {
            if !ctx.has_any_city_tile_bonus {
                if !tile.pillaged {
                    if let Some(imp) = tile.improvement {
                        if imp == fishery_name || imp == names.city_park {
                            self.apply_governor_improvement_tile_yields(
                                imp,
                                fishery_name,
                                names.city_park,
                                adjacent_sea_resources,
                                ctx.liang_fishery,
                                ctx.liang_city_park,
                                &mut yields,
                            );
                        }
                    }
                }
                return yields;
            }
            let tf = tables.terrain_flag(tile.terrain);
            let ff = tables.feature_flag(tile.feature);
            let is_coast_or_lake = (tf & WYT_T_COAST_OR_LAKE) != 0;
            let is_floodplain = (ff & WYT_F_FLOODPLAIN) != 0;

            if ctx.reeds_production != 0.0 && (ff & WYT_F_REEDS) != 0 {
                yields.production += ctx.reeds_production;
            }
            if ctx.volcanic_geothermal_faith != 0.0 && (ff & WYT_F_VOLC_GEO) != 0 {
                yields.faith += ctx.volcanic_geothermal_faith;
            }
            if ctx.breathtaking_faith.to_bits() != 0 {
                yields.faith += if self.tile_appeal(pos) >= 4 {
                    ctx.breathtaking_faith
                } else {
                    0.0
                };
            }
            if let Some(ground) = &ctx.pantheon_ground {
                self.add_pantheon_ground(ground, city.pos, pos, tile, &mut yields);
            }
            if let (Some(p), false, Some(imp)) =
                (ctx.pantheon_plots, tile.pillaged, tile.improvement)
            {
                add_pantheon_plot_yields(&p, imp, tile.resource, tables, names, &mut yields);
            }

            if is_coast_or_lake && ctx.auckland_production != 0.0 {
                yields.production += ctx.auckland_production;
            }

            if !tile.pillaged && ctx.has_established_governor {
                if ctx.unimproved_feature_gold != 0.0
                    && parks::is_unimproved(tile)
                    && tile.feature.is_some()
                {
                    yields.gold += ctx.unimproved_feature_gold;
                }
                if ctx.renewable_gold != 0.0 && tables.is_renewable(tile.improvement) {
                    yields.gold += ctx.renewable_gold;
                }
            }

            if !tile.pillaged {
                if let Some(imp) = tile.improvement {
                    if imp == fishery_name || imp == names.city_park {
                        self.apply_governor_improvement_tile_yields(
                            imp,
                            fishery_name,
                            names.city_park,
                            adjacent_sea_resources,
                            ctx.liang_fishery,
                            ctx.liang_city_park,
                            &mut yields,
                        );
                    }
                }
            }

            if ctx.has_building_tile_effects {
                if ctx.cereal_resource_food != 0.0 && tables.is_cereal(tile.resource) {
                    yields.food += ctx.cereal_resource_food;
                }
                if ctx.fresh_water_tile_food != 0.0 && (tile.has_river() || adjacent_fresh_water) {
                    yields.food += ctx.fresh_water_tile_food;
                }
                if is_coast_or_lake {
                    yields.food += ctx.coast_tile_food;
                    yields.gold += ctx.coast_tile_gold;
                    if parks::is_unimproved(tile) {
                        yields.production += ctx.unimproved_coast_production;
                    }
                }
                if ctx.coastal_resource_production != 0.0
                    && (tf & WYT_T_WATER) != 0
                    && tile.resource.is_some()
                {
                    yields.production += ctx.coastal_resource_production;
                }
                if ctx.rainforest_marsh_science != 0.0 && (ff & WYT_F_JUNGLE_MARSH) != 0 {
                    yields.science += ctx.rainforest_marsh_science;
                }
                if ctx.reef_science != 0.0 && (ff & WYT_F_REEF) != 0 {
                    yields.science += ctx.reef_science;
                }
                if ctx.coast_resource_science != 0.0 && is_coast_or_lake && tile.resource.is_some()
                {
                    yields.science += ctx.coast_resource_science;
                }
                if (ctx.passable_feature_culture != 0.0 || ctx.passable_feature_faith != 0.0)
                    && tile.feature.is_some()
                    && tables.is_passable(tile)
                {
                    yields.culture += ctx.passable_feature_culture;
                    yields.faith += ctx.passable_feature_faith;
                }
                if adjacent_preserve {
                    let appeal = self.tile_appeal(pos);
                    if appeal >= 4 {
                        yields.food += ctx.breathtaking_adjacent_food;
                        yields.production += ctx.breathtaking_adjacent_production;
                        yields.gold += ctx.breathtaking_adjacent_gold;
                        yields.science += ctx.breathtaking_adjacent_science;
                        yields.culture += ctx.breathtaking_adjacent_culture;
                        yields.faith += ctx.breathtaking_adjacent_faith;
                    } else if appeal >= 2 {
                        yields.food += ctx.charming_adjacent_food;
                        yields.gold += ctx.charming_adjacent_gold;
                        yields.science += ctx.charming_adjacent_science;
                        yields.faith += ctx.charming_adjacent_faith;
                    }
                }
            }

            if ctx.has_empire_marsh_or_lake_wonder {
                if tile.feature == Some(crate::name!("marsh")) {
                    yields.science += ctx.empire_marsh_science;
                    yields.production += ctx.empire_marsh_production;
                }
                if tile.terrain == lake_name {
                    yields.food += ctx.empire_lake_food;
                    yields.production += ctx.empire_lake_production;
                }
            }
            if ctx.has_wonder_tile_effects {
                if is_floodplain {
                    yields.science += ctx.city_floodplain_science;
                    yields.production += ctx.city_floodplain_production;
                }
                // `HALICARNASSUS_MAUSOLEUM_YIELD_MODIFIER` leaves lakes out.
                if is_coast_or_lake && tile.terrain != crate::name!("lake") {
                    yields.science += ctx.city_coast_science;
                    yields.culture += ctx.city_coast_culture;
                    yields.faith += ctx.city_coast_faith;
                }
                if tile.terrain == crate::name!("desert") && !is_floodplain {
                    yields.food += ctx.city_desert_food;
                    yields.production += ctx.city_desert_production;
                    yields.gold += ctx.city_desert_gold;
                }
                if tile.feature == Some(crate::name!("jungle")) {
                    yields.culture += ctx.city_rainforest_culture;
                    yields.production += ctx.city_rainforest_production;
                }
                if tile.terrain == crate::name!("tundra") {
                    yields.food += ctx.city_tundra_food;
                    yields.production += ctx.city_tundra_production;
                    yields.culture += ctx.city_tundra_culture;
                }
                if matches!(
                    tile.improvement,
                    Some(imp) if imp == crate::name!("mine") || imp == crate::name!("quarry")
                ) {
                    yields.production += ctx.city_mine_quarry_production;
                }
            }
            if ctx.mother_russia {
                Self::add_mother_russia_plot(city, pos, tile, &mut yields);
            }
            if let (true, false, Some(imp)) = (ctx.last_best_west, tile.pillaged, tile.improvement)
            {
                yields.add(Self::last_best_west_plot(tile.terrain, imp));
            }
            if let (Some(land), false, Some(imp)) =
                (ctx.leader_land, tile.pillaged, tile.improvement)
            {
                yields.add(self.leader_land_plot(land, pos, tile.resource, imp));
            }
            if let Some(land) = ctx.leader_land {
                yields.add(Self::leader_ground_yields(land, tile));
            }
            if ctx.great_mountains {
                self.add_great_mountains_plot(pos, tile, &mut yields);
            }
            return yields;
        }

        let tf = tables.terrain_flag(tile.terrain);
        let ff = tables.feature_flag(tile.feature);
        let is_coast_or_lake = (tf & WYT_T_COAST_OR_LAKE) != 0;
        let is_floodplain = (ff & WYT_F_FLOODPLAIN) != 0;

        if let (false, Some(imp)) = (tile.pillaged, tile.improvement) {
            let plots = self.player_pantheon_plots(pid, tables);
            if let Some(p) = self.with_card_plots(pid, plots, names) {
                add_pantheon_plot_yields(&p, imp, tile.resource, tables, names, &mut yields);
            }
        }
        self.apply_tile_city_bonuses_without_ctx(
            pid,
            pos,
            tile,
            city,
            is_coast_or_lake,
            is_floodplain,
            adjacent_sea_resources,
            adjacent_fresh_water,
            adjacent_preserve,
            &mut yields,
        );
        if self.has_mother_russia(pid) {
            Self::add_mother_russia_plot(city, pos, tile, &mut yields);
        }
        if let (false, Some(imp)) = (tile.pillaged, tile.improvement) {
            yields.add(self.last_best_west_yields(pid, tile.terrain, imp));
            yields.add(self.leader_land_yields(pid, pos, tile.resource, imp));
        }
        if let Some(land) = self.leader_land(pid) {
            yields.add(Self::leader_ground_yields(land, tile));
        }
        if self.has_great_mountains(pid) {
            self.add_great_mountains_plot(pos, tile, &mut yields);
        }
        yields
    }

    #[cold]
    #[inline(never)]
    fn apply_nazca_line_tile_yields(
        &self,
        tables: &WorkedYieldTables,
        pid: usize,
        tile: &crate::world::Tile,
        nazca_line: Name,
        lines: usize,
        yields: &mut Yields,
    ) {
        if lines > 0 {
            let effects = &self.rules.improvements[nazca_line].effects;
            for _ in 0..lines {
                yields.faith += effects.get("adjacent_tile_faith").copied().unwrap_or(0.0);
                if tile.resource.is_some() {
                    yields.faith += effects
                        .get("adjacent_resource_faith")
                        .copied()
                        .unwrap_or(0.0);
                }
                if tile.terrain == crate::name!("desert")
                    && self.players[pid]
                        .civics
                        .contains(&crate::name!("civil_service"))
                {
                    yields.food += effects
                        .get("adjacent_desert_food_after_civil_service")
                        .copied()
                        .unwrap_or(0.0);
                }
                if (tables.terrain_flag(tile.terrain) & WYT_T_WATER == 0)
                    && !tile.hills
                    && self.players[pid]
                        .techs
                        .contains(&crate::name!("mass_production"))
                {
                    yields.production += effects
                        .get("adjacent_flat_production_after_mass_production")
                        .copied()
                        .unwrap_or(0.0);
                }
            }
        }
    }

    #[cold]
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn apply_governor_improvement_tile_yields(
        &self,
        imp: Name,
        fishery_name: Name,
        city_park_name: Name,
        adjacent_sea_resources: usize,
        liang_fishery: bool,
        liang_city_park: bool,
        yields: &mut Yields,
    ) {
        if imp == fishery_name {
            let effects = &self.rules.improvements[imp].effects;
            yields.food += adjacent_sea_resources as f64
                * effects
                    .get("adjacent_sea_resource_food")
                    .copied()
                    .unwrap_or(0.0);
            if liang_fishery {
                yields.production += effects.get("liang_production").copied().unwrap_or(0.0);
            }
        } else if imp == city_park_name && liang_city_park {
            let spec = &self.rules.improvements[imp];
            let total = spec
                .effects
                .get("liang_total_culture")
                .copied()
                .unwrap_or(spec.yields.culture);
            yields.culture += (total - spec.yields.culture).max(0.0);
        }
    }

    #[cold]
    #[inline(never)]
    fn apply_unique_improvement_tile_yields(
        &self,
        tables: &WorkedYieldTables,
        pid: usize,
        pos: Pos,
        tile: &crate::world::Tile,
        imp_kind: ImpYieldKind,
        yields: &mut Yields,
    ) {
        let names = CityYieldNames::get();
        let farm_name = names.farm;
        let hacienda_name = names.hacienda;
        let plantation_name = names.plantation;
        let fishing_boats_name = names.fishing_boats;
        match imp_kind {
            ImpYieldKind::Seastead => {
                let effects = &self.rules.improvements["seastead"].effects;
                let adjacent_boats = self
                    .nbrs(pos)
                    .iter()
                    .filter(|neighbor| {
                        self.map.tiles[neighbor].improvement == Some(fishing_boats_name)
                            && !self.map.tiles[neighbor].pillaged
                    })
                    .count() as f64;
                yields.production += adjacent_boats
                    * effects
                        .get("adjacent_fishing_boats_production")
                        .copied()
                        .unwrap_or(0.0);
                let adjacent_reefs = self
                    .nbrs(pos)
                    .iter()
                    .filter(|neighbor| {
                        self.map.tiles[neighbor].feature == Some(crate::name!("reef"))
                    })
                    .count() as f64;
                yields.culture +=
                    adjacent_reefs * effects.get("adjacent_reef_culture").copied().unwrap_or(0.0);
            }
            ImpYieldKind::Pairidaeza => {
                let effects = &self.rules.improvements["pairidaeza"].effects;
                for neighbor in self.nbrs(pos) {
                    let adjacent = &self.map.tiles[&neighbor];
                    if self.city_at(neighbor).is_some() {
                        yields.gold += effects
                            .get("adjacent_city_center_gold")
                            .copied()
                            .unwrap_or(0.0);
                    }
                    if let Some(district) = adjacent.working_district() {
                        if self.district_is_family(district, crate::name!("commercial_hub")) {
                            yields.gold += effects
                                .get("adjacent_commercial_hub_gold")
                                .copied()
                                .unwrap_or(0.0);
                        } else if self.district_is_family(district, crate::name!("holy_site")) {
                            yields.culture += effects
                                .get("adjacent_holy_site_culture")
                                .copied()
                                .unwrap_or(0.0);
                        } else if self.district_is_family(district, crate::name!("theater_square"))
                        {
                            yields.culture += effects
                                .get("adjacent_theater_square_culture")
                                .copied()
                                .unwrap_or(0.0);
                        }
                    }
                }
                if self.players[pid]
                    .civics
                    .contains(&crate::name!("diplomatic_service"))
                {
                    yields.culture += effects
                        .get("culture_after_diplomatic_service")
                        .copied()
                        .unwrap_or(0.0);
                }
            }
            ImpYieldKind::NubianPyramid => self.add_nubian_pyramid_districts(pos, yields),
            ImpYieldKind::Sphinx => {
                let effects = &self.rules.improvements["sphinx"].effects;
                yields.culture += self.tree_effect(pid, crate::name!("sphinx_culture"));
                if (tables.feature_flag(tile.feature) & WYT_F_FLOODPLAIN) != 0 {
                    yields.culture += effects.get("floodplains_culture").copied().unwrap_or(0.0);
                }
                // `REQUIREMENT_PLOT_ADJACENT_TO_WONDER`: one its own player holds.
                let holder = |tile: &Tile| self.cities.get(&tile.owner_city?).map(|c| c.owner);
                let ours = holder(tile);
                if self.nbrs(pos).iter().any(|neighbor| {
                    let beside = &self.map.tiles[neighbor];
                    beside.wonder.is_some() && holder(beside) == ours
                }) {
                    yields.faith += effects.get("adjacent_wonder_faith").copied().unwrap_or(0.0);
                }
            }
            ImpYieldKind::Kurgan => {
                // +1 Faith per adjacent Pasture, which Stirrups obsoletes in
                // favour of a +2 rule rather than stacking with it.
                let effects = &self.rules.improvements["kurgan"].effects;
                let per_pasture = if self.players[pid].techs.contains(&crate::name!("stirrups")) {
                    effects
                        .get("adjacent_pasture_faith_after_stirrups")
                        .copied()
                        .unwrap_or(0.0)
                } else {
                    effects
                        .get("adjacent_pasture_faith")
                        .copied()
                        .unwrap_or(0.0)
                };
                yields.faith += per_pasture
                    * self
                        .nbrs(pos)
                        .iter()
                        .filter(|neighbor| {
                            self.map.tiles[neighbor].improvement == Some(crate::name!("pasture"))
                                && !self.map.tiles[neighbor].pillaged
                        })
                        .count() as f64;
            }
            ImpYieldKind::Mound => {
                // `OtherDistrictAdjacent` takes a City Center, as it does for
                // the Monastery below.
                let effects = &self.rules.improvements["mound"].effects;
                let adjacent_districts = self
                    .nbrs(pos)
                    .iter()
                    .filter(|neighbor| {
                        self.map.tiles[neighbor].working_district().is_some()
                            || self.city_at(**neighbor).is_some()
                    })
                    .count() as f64;
                if self.players[pid]
                    .techs
                    .contains(&crate::name!("replaceable_parts"))
                {
                    yields.food += adjacent_districts
                        * effects
                            .get("adjacent_district_food_after_replaceable_parts")
                            .copied()
                            .unwrap_or(0.0);
                } else if self.players[pid]
                    .civics
                    .contains(&crate::name!("feudalism"))
                {
                    yields.food += (adjacent_districts / 2.0).floor()
                        * effects
                            .get("adjacent_district_pair_food_after_feudalism")
                            .copied()
                            .unwrap_or(0.0);
                }
            }
            ImpYieldKind::Monastery => {
                let effects = &self.rules.improvements["monastery"].effects;
                let adjacent_districts = self
                    .nbrs(pos)
                    .iter()
                    .filter(|neighbor| {
                        self.map.tiles[neighbor].working_district().is_some()
                            || self.city_at(**neighbor).is_some()
                    })
                    .count() as f64;
                yields.faith += (adjacent_districts / 2.0).floor()
                    * effects
                        .get("adjacent_district_pair_faith")
                        .copied()
                        .unwrap_or(0.0);
            }
            ImpYieldKind::ColossalHead => {
                let effects = &self.rules.improvements["colossal_head"].effects;
                let beside = |feature: Name| {
                    self.nbrs(pos)
                        .iter()
                        .filter(|neighbor| self.map.tiles[neighbor].feature == Some(feature))
                        .count() as f64
                };
                let woods = beside(crate::name!("forest"));
                let rainforest = beside(crate::name!("jungle"));
                yields.faith += if self.players[pid].civics.contains(&crate::name!("humanism")) {
                    (woods + rainforest)
                        * effects
                            .get("adjacent_woods_rainforest_faith_after_humanism")
                            .copied()
                            .unwrap_or(0.0)
                } else {
                    // A row for each feature: one of each is no pair.
                    ((woods / 2.0).floor() + (rainforest / 2.0).floor())
                        * effects
                            .get("adjacent_woods_rainforest_pair_faith")
                            .copied()
                            .unwrap_or(0.0)
                };
            }
            ImpYieldKind::Mahavihara => {
                let effects = &self.rules.improvements["mahavihara"].effects;
                let campus_count = self
                    .nbrs(pos)
                    .iter()
                    .filter(|neighbor| {
                        self.map.tiles[neighbor]
                            .working_district()
                            .is_some_and(|district| {
                                self.district_is_family(district, crate::name!("campus"))
                            })
                    })
                    .count() as f64;
                let holy_site_count = self
                    .nbrs(pos)
                    .iter()
                    .filter(|neighbor| {
                        self.map.tiles[neighbor]
                            .working_district()
                            .is_some_and(|district| {
                                self.district_is_family(district, crate::name!("holy_site"))
                            })
                    })
                    .count() as f64;
                let campus_key = if self.players[pid]
                    .techs
                    .contains(&crate::name!("scientific_theory"))
                {
                    "adjacent_campus_science_after_scientific_theory"
                } else {
                    "adjacent_campus_science"
                };
                yields.science += campus_count * effects.get(campus_key).copied().unwrap_or(0.0);
                yields.faith += holy_site_count
                    * effects
                        .get("adjacent_holy_site_faith")
                        .copied()
                        .unwrap_or(0.0);
            }
            ImpYieldKind::Moai => {
                let effects = &self.rules.improvements["moai"].effects;
                let adjacent_moai = self
                    .nbrs(pos)
                    .iter()
                    .filter(|neighbor| {
                        self.map.tiles[neighbor].improvement.as_deref() == Some("moai")
                            && !self.map.tiles[neighbor].pillaged
                    })
                    .count() as f64;
                yields.culture += if self.players[pid]
                    .civics
                    .contains(&crate::name!("medieval_faires"))
                {
                    adjacent_moai
                        * effects
                            .get("adjacent_moai_culture_after_medieval_faires")
                            .copied()
                            .unwrap_or(0.0)
                } else {
                    (adjacent_moai / 2.0).floor()
                        * effects
                            .get("adjacent_moai_pair_culture")
                            .copied()
                            .unwrap_or(0.0)
                };
                if tile.feature.as_deref() == Some("volcanic_soil")
                    || self.nbrs(pos).iter().any(|neighbor| {
                        self.map.tiles[neighbor].feature.as_deref() == Some("volcanic_soil")
                    })
                {
                    yields.culture += effects
                        .get("volcanic_adjacent_or_on_culture")
                        .copied()
                        .unwrap_or(0.0);
                }
                if self.nbrs(pos).iter().any(|neighbor| {
                    (tables.terrain_flag(self.map.tiles[neighbor].terrain) & WYT_T_COAST_OR_LAKE)
                        != 0
                }) {
                    yields.culture += effects
                        .get("adjacent_coast_lake_culture")
                        .copied()
                        .unwrap_or(0.0);
                }
            }
            ImpYieldKind::Mekewap => {
                let effects = &self.rules.improvements["mekewap"].effects;
                let adjacent_resource_count = |class: &str| {
                    self.nbrs(pos)
                        .iter()
                        .filter(|neighbor| {
                            self.map.tiles[neighbor]
                                .resource
                                .as_ref()
                                .is_some_and(|resource| {
                                    self.rules
                                        .resources
                                        .get_interned(*resource)
                                        .is_some_and(|spec| spec.class == class)
                                })
                        })
                        .count() as f64
                };
                let bonus = adjacent_resource_count("bonus");
                let luxury = adjacent_resource_count("luxury");
                if self.players[pid]
                    .civics
                    .contains(&crate::name!("conservation"))
                {
                    yields.food += bonus
                        * effects
                            .get("adjacent_bonus_food_after_conservation")
                            .copied()
                            .unwrap_or(0.0);
                } else {
                    yields.food += (bonus / 2.0).floor()
                        * effects
                            .get("adjacent_bonus_pair_food")
                            .copied()
                            .unwrap_or(0.0);
                }
                if luxury > 0.0 {
                    yields.gold += effects.get("adjacent_luxury_gold").copied().unwrap_or(0.0);
                }
                if self.players[pid]
                    .techs
                    .contains(&crate::name!("cartography"))
                {
                    yields.gold += luxury
                        * effects
                            .get("adjacent_luxury_gold_after_cartography")
                            .copied()
                            .unwrap_or(0.0);
                }
                if self.players[pid]
                    .civics
                    .contains(&crate::name!("civil_service"))
                {
                    yields.production += effects
                        .get("production_after_civil_service")
                        .copied()
                        .unwrap_or(0.0);
                }
            }
            ImpYieldKind::TradingDome => {
                let adjacent_luxuries = self
                    .nbrs(pos)
                    .iter()
                    .filter(|neighbor| {
                        self.map.tiles[neighbor]
                            .resource
                            .as_ref()
                            .is_some_and(|resource| {
                                self.rules.resources[resource].class == "luxury"
                            })
                    })
                    .count() as f64;
                yields.gold += adjacent_luxuries
                    * self.rules.improvements["trading_dome"]
                        .effects
                        .get("adjacent_luxury_gold")
                        .copied()
                        .unwrap_or(0.0);
            }
            ImpYieldKind::Batey => {
                let effects = &self.rules.improvements["batey"].effects;
                let late = self.players[pid]
                    .civics
                    .contains(&crate::name!("exploration"));
                let bonus_resources = self
                    .nbrs(pos)
                    .iter()
                    .filter(|neighbor| {
                        self.map.tiles[neighbor]
                            .resource
                            .as_ref()
                            .filter(|resource| self.resource_visible_to(pid, resource))
                            .and_then(|resource| self.rules.resources.get_interned(*resource))
                            .is_some_and(|resource| resource.class == "bonus")
                    })
                    .count() as f64;
                let entertainment_complexes = self
                    .nbrs(pos)
                    .iter()
                    .filter(|neighbor| {
                        self.map.tiles[neighbor]
                            .working_district()
                            .is_some_and(|district| {
                                self.district_is_family(
                                    district,
                                    crate::name!("entertainment_complex"),
                                )
                            })
                    })
                    .count() as f64;
                let bonus_key = if late {
                    "adjacent_bonus_culture_after_exploration"
                } else {
                    "adjacent_bonus_culture"
                };
                let district_key = if late {
                    "adjacent_entertainment_complex_culture_after_exploration"
                } else {
                    "adjacent_entertainment_complex_culture"
                };
                yields.culture += bonus_resources * effects.get(bonus_key).copied().unwrap_or(0.0)
                    + entertainment_complexes * effects.get(district_key).copied().unwrap_or(0.0);
            }
            ImpYieldKind::RockHewnChurch => {
                let effects = &self.rules.improvements["rock_hewn_church"].effects;
                yields.faith += self
                    .nbrs(pos)
                    .iter()
                    .filter(|neighbor| {
                        let adjacent = &self.map.tiles[neighbor];
                        adjacent.hills || adjacent.terrain == "mountain"
                    })
                    .count() as f64
                    * effects
                        .get("adjacent_hill_mountain_faith")
                        .copied()
                        .unwrap_or(0.0);
            }
            ImpYieldKind::Ziggurat => {
                yields.culture += self.tree_effect(pid, crate::name!("ziggurat_culture"));
                if tile.has_river() {
                    yields.culture += self.rules.improvements["ziggurat"]
                        .effects
                        .get("river_culture")
                        .copied()
                        .unwrap_or(0.0);
                }
            }
            ImpYieldKind::GreatWall => {
                let adjacent = self
                    .nbrs(pos)
                    .iter()
                    .filter(|neighbor| {
                        self.map.tiles[neighbor].improvement.as_deref() == Some("great_wall")
                            && !self.map.tiles[neighbor].pillaged
                    })
                    .count() as f64;
                yields.culture +=
                    adjacent * self.tree_effect(pid, crate::name!("great_wall_culture_adjacency"));
                yields.gold += adjacent
                    * self.rules.improvements["great_wall"]
                        .effects
                        .get("adjacent_great_wall_gold")
                        .copied()
                        .unwrap_or(0.0);
            }
            ImpYieldKind::Chateau => {
                let effects = &self.rules.improvements["chateau"].effects;
                let wonders = self
                    .nbrs(pos)
                    .iter()
                    .filter(|neighbor| self.map.tiles[neighbor].wonder.is_some())
                    .count() as f64;
                let wonder_key = if self.players[pid].techs.contains(&crate::name!("flight")) {
                    "adjacent_wonder_culture_after_flight"
                } else {
                    "adjacent_wonder_culture"
                };
                yields.culture += wonders * effects.get(wonder_key).copied().unwrap_or(0.0);
                if tile.has_river() {
                    yields.gold += effects.get("river_gold").copied().unwrap_or(0.0);
                }
            }
            ImpYieldKind::GolfCourse => {
                let effects = &self.rules.improvements["golf_course"].effects;
                for neighbor in self.nbrs(pos) {
                    let adjacent = &self.map.tiles[&neighbor];
                    if self.city_at(neighbor).is_some() {
                        yields.culture += effects
                            .get("adjacent_city_center_culture")
                            .copied()
                            .unwrap_or(0.0);
                    }
                    if adjacent.working_district().is_some_and(|district| {
                        self.district_is_family(district, crate::name!("entertainment_complex"))
                    }) {
                        yields.culture += effects
                            .get("adjacent_entertainment_complex_culture")
                            .copied()
                            .unwrap_or(0.0);
                    }
                }
            }
            ImpYieldKind::Hacienda => {
                let effects = &self.rules.improvements["hacienda"].effects;
                let adjacent_plantations = self
                    .nbrs(pos)
                    .iter()
                    .filter(|neighbor| {
                        self.map.tiles[neighbor].improvement == Some(plantation_name)
                            && !self.map.tiles[neighbor].pillaged
                    })
                    .count() as f64;
                yields.food += if self.players[pid]
                    .techs
                    .contains(&crate::name!("replaceable_parts"))
                {
                    adjacent_plantations
                        * effects
                            .get("adjacent_plantation_food_after_replaceable_parts")
                            .copied()
                            .unwrap_or(0.0)
                } else {
                    (adjacent_plantations / 2.0).floor()
                        * effects
                            .get("adjacent_plantation_pair_food")
                            .copied()
                            .unwrap_or(0.0)
                };
                let adjacent_haciendas = self
                    .nbrs(pos)
                    .iter()
                    .filter(|neighbor| {
                        self.map.tiles[neighbor].improvement == Some(hacienda_name)
                            && !self.map.tiles[neighbor].pillaged
                    })
                    .count() as f64;
                yields.production += if self.players[pid]
                    .civics
                    .contains(&crate::name!("rapid_deployment"))
                {
                    adjacent_haciendas
                        * effects
                            .get("adjacent_hacienda_production_after_rapid_deployment")
                            .copied()
                            .unwrap_or(0.0)
                } else {
                    (adjacent_haciendas / 2.0).floor()
                        * effects
                            .get("adjacent_hacienda_pair_production")
                            .copied()
                            .unwrap_or(0.0)
                };
            }
            ImpYieldKind::IceHockeyRink => {
                let effects = &self.rules.improvements["ice_hockey_rink"].effects;
                let adjacent_tundra_snow = self
                    .nbrs(pos)
                    .iter()
                    .filter(|neighbor| {
                        matches!(self.map.tiles[neighbor].terrain.as_str(), "tundra" | "snow")
                    })
                    .count() as f64;
                yields.culture += adjacent_tundra_snow
                    * effects
                        .get("adjacent_tundra_snow_culture")
                        .copied()
                        .unwrap_or(0.0);
                // One Stadium or more: the bonus is paid once.
                let stadium = self.nbrs(pos).iter().any(|neighbor| {
                    let adjacent = &self.map.tiles[neighbor];
                    adjacent.working_district().is_some_and(|district| {
                        self.district_is_family(district, crate::name!("entertainment_complex"))
                    }) && adjacent
                        .owner_city
                        .and_then(|city_id| self.cities.get(&city_id))
                        .is_some_and(|city| {
                            self.city_has_active_building_family(city, crate::name!("stadium"))
                        })
                });
                if stadium {
                    yields.culture += effects
                        .get("adjacent_stadium_culture")
                        .copied()
                        .unwrap_or(0.0);
                }
                if self.players[pid]
                    .civics
                    .contains(&crate::name!("professional_sports"))
                {
                    yields.food += effects
                        .get("food_after_professional_sports")
                        .copied()
                        .unwrap_or(0.0);
                    yields.production += effects
                        .get("production_after_professional_sports")
                        .copied()
                        .unwrap_or(0.0);
                }
            }
            ImpYieldKind::Kampung => {
                let effects = &self.rules.improvements["kampung"].effects;
                let boats = self
                    .nbrs(pos)
                    .iter()
                    .filter(|neighbor| {
                        self.map.tiles[neighbor].improvement == Some(fishing_boats_name)
                            && !self.map.tiles[neighbor].pillaged
                    })
                    .count() as f64;
                yields.food += boats
                    * effects
                        .get("adjacent_fishing_boats_food")
                        .copied()
                        .unwrap_or(0.0);
                if self.players[pid]
                    .civics
                    .contains(&crate::name!("civil_engineering"))
                {
                    yields.production += effects
                        .get("production_after_civil_engineering")
                        .copied()
                        .unwrap_or(0.0);
                }
            }
            ImpYieldKind::Mission => {
                let effects = &self.rules.improvements["mission"].effects;
                if self.on_foreign_continent(pid, pos) {
                    yields.faith += effects
                        .get("foreign_continent_faith")
                        .copied()
                        .unwrap_or(0.0);
                    yields.food += effects
                        .get("foreign_continent_food")
                        .copied()
                        .unwrap_or(0.0);
                    yields.production += effects
                        .get("foreign_continent_production")
                        .copied()
                        .unwrap_or(0.0);
                }
                let adjacent_religious_science = self
                    .nbrs(pos)
                    .iter()
                    .filter(|neighbor| {
                        self.map.tiles[neighbor]
                            .working_district()
                            .is_some_and(|district| {
                                self.district_is_family(district, crate::name!("campus"))
                                    || self.district_is_family(district, crate::name!("holy_site"))
                            })
                    })
                    .count() as f64;
                yields.science += adjacent_religious_science
                    * effects
                        .get("adjacent_campus_holy_site_science")
                        .copied()
                        .unwrap_or(0.0);
                if self.players[pid]
                    .civics
                    .contains(&crate::name!("cultural_heritage"))
                {
                    yields.science += effects
                        .get("science_after_cultural_heritage")
                        .copied()
                        .unwrap_or(0.0);
                }
            }
            ImpYieldKind::OpenAirMuseum => {
                let effects = &self.rules.improvements["open_air_museum"].effects;
                let terrain_count = tile
                    .owner_city
                    .and_then(|city_id| self.cities.get(&city_id))
                    .map(|city| {
                        city.owned_tiles
                            .iter()
                            .map(|position| self.map.tiles[position].terrain)
                            .collect::<BTreeSet<_>>()
                            .len() as f64
                    })
                    .unwrap_or(0.0);
                yields.culture += terrain_count
                    * effects
                        .get("city_distinct_terrain_culture")
                        .copied()
                        .unwrap_or(0.0);
            }
            ImpYieldKind::OutbackStation => {
                let effects = &self.rules.improvements["outback_station"].effects;
                let adjacent_pastures = self
                    .nbrs(pos)
                    .iter()
                    .filter(|neighbor| {
                        self.map.tiles[neighbor].improvement == Some(crate::name!("pasture"))
                            && !self.map.tiles[neighbor].pillaged
                    })
                    .count() as f64;
                yields.food += adjacent_pastures
                    * effects.get("adjacent_pasture_food").copied().unwrap_or(0.0);
                let adjacent_outbacks = self
                    .nbrs(pos)
                    .iter()
                    .filter(|neighbor| {
                        self.map.tiles[neighbor].improvement.as_deref() == Some("outback_station")
                            && !self.map.tiles[neighbor].pillaged
                    })
                    .count() as f64;
                if self.players[pid]
                    .techs
                    .contains(&crate::name!("steam_power"))
                {
                    yields.production += (adjacent_outbacks / 2.0).floor()
                        * effects
                            .get("adjacent_outback_pair_production_after_steam_power")
                            .copied()
                            .unwrap_or(0.0);
                }
                if self.players[pid]
                    .civics
                    .contains(&crate::name!("rapid_deployment"))
                {
                    yields.food += (adjacent_outbacks / 2.0).floor()
                        * effects
                            .get("adjacent_outback_pair_food_after_rapid_deployment")
                            .copied()
                            .unwrap_or(0.0);
                }
            }
            ImpYieldKind::Polder => {
                let effects = &self.rules.improvements["polder"].effects;
                let adjacent_polders = self
                    .nbrs(pos)
                    .iter()
                    .filter(|neighbor| {
                        self.map.tiles[neighbor].improvement.as_deref() == Some("polder")
                            && !self.map.tiles[neighbor].pillaged
                    })
                    .count() as f64;
                if self.players[pid]
                    .techs
                    .contains(&crate::name!("replaceable_parts"))
                {
                    yields.food += adjacent_polders
                        * effects
                            .get("adjacent_polder_food_after_replaceable_parts")
                            .copied()
                            .unwrap_or(0.0);
                    yields.production += adjacent_polders
                        * effects
                            .get("adjacent_polder_production_after_replaceable_parts")
                            .copied()
                            .unwrap_or(0.0);
                } else {
                    yields.food += adjacent_polders
                        * effects.get("adjacent_polder_food").copied().unwrap_or(0.0);
                }
                if self.players[pid]
                    .civics
                    .contains(&crate::name!("civil_engineering"))
                {
                    yields.gold += effects
                        .get("gold_after_civil_engineering")
                        .copied()
                        .unwrap_or(0.0);
                }
            }
            ImpYieldKind::Stepwell => {
                let effects = &self.rules.improvements["stepwell"].effects;
                // Each asks whether there is one beside it, and pays once.
                let neighbors = self.nbrs(pos);
                let beside = |test: &dyn Fn(&Tile) -> bool| {
                    neighbors.iter().any(|at| test(&self.map.tiles[at]))
                };
                if beside(&|tile| {
                    tile.working_district().is_some_and(|district| {
                        self.district_is_family(district, crate::name!("holy_site"))
                    })
                }) {
                    yields.faith += effects
                        .get("adjacent_holy_site_faith")
                        .copied()
                        .unwrap_or(0.0);
                }
                if beside(&|tile| tile.improvement == Some(farm_name) && !tile.pillaged) {
                    yields.food += effects.get("adjacent_farm_food").copied().unwrap_or(0.0);
                }
                if self.players[pid]
                    .civics
                    .contains(&crate::name!("feudalism"))
                {
                    yields.faith += effects.get("faith_after_feudalism").copied().unwrap_or(0.0);
                }
                if self.players[pid]
                    .civics
                    .contains(&crate::name!("professional_sports"))
                {
                    yields.food += effects
                        .get("food_after_professional_sports")
                        .copied()
                        .unwrap_or(0.0);
                }
            }
            ImpYieldKind::TerraceFarm => {
                let effects = &self.rules.improvements["terrace_farm"].effects;
                let adjacent_mountains = self
                    .nbrs(pos)
                    .iter()
                    .filter(|neighbor| self.map.tiles[neighbor].terrain == "mountain")
                    .count() as f64;
                yields.food += adjacent_mountains
                    * effects
                        .get("adjacent_mountain_food")
                        .copied()
                        .unwrap_or(0.0);
                let adjacent_aqueducts = self
                    .nbrs(pos)
                    .iter()
                    .filter(|neighbor| {
                        self.map.tiles[neighbor]
                            .working_district()
                            .is_some_and(|district| {
                                self.district_is_family(district, crate::name!("aqueduct"))
                            })
                    })
                    .count() as f64;
                if adjacent_aqueducts > 0.0 {
                    yields.production += adjacent_aqueducts
                        * effects
                            .get("adjacent_aqueduct_production")
                            .copied()
                            .unwrap_or(0.0);
                } else if tile.has_river()
                    || self
                        .nbrs(pos)
                        .iter()
                        .any(|neighbor| self.rules.is_fresh_water_source(&self.map.tiles[neighbor]))
                {
                    yields.production += effects
                        .get("fresh_water_production")
                        .copied()
                        .unwrap_or(0.0);
                }
                // Terrace Farms feed each other as Farms do, on the same civic
                // and technology, and take nothing from a Farm.
                let adjacent_terraces = self
                    .nbrs(pos)
                    .iter()
                    .filter(|neighbor| {
                        self.map.tiles[neighbor].improvement == Some(crate::name!("terrace_farm"))
                            && !self.map.tiles[neighbor].pillaged
                    })
                    .count() as f64;
                if self.players[pid]
                    .techs
                    .contains(&crate::name!("replaceable_parts"))
                {
                    yields.food += adjacent_terraces
                        * effects
                            .get("adjacent_terrace_farm_food_after_replaceable_parts")
                            .copied()
                            .unwrap_or(0.0);
                } else if self.players[pid]
                    .civics
                    .contains(&crate::name!("feudalism"))
                {
                    yields.food += (adjacent_terraces / 2.0).floor()
                        * effects
                            .get("adjacent_terrace_farm_pair_food_after_feudalism")
                            .copied()
                            .unwrap_or(0.0);
                }
            }
            _ => {}
        }
    }

    /// The seat's pantheon improvement bonuses, if it has any.
    /// The pantheon's plot bonuses with what a policy card pays for a plot
    /// (Resource Management in the league's rules) added to them.
    fn with_card_plots(
        &self,
        pid: usize,
        plots: Option<PantheonCityYields>,
        names: &CityYieldNames,
    ) -> Option<PantheonCityYields> {
        let production = self.policy_effect(pid, names.improved_strategic_production);
        if production == 0.0 {
            return plots;
        }
        let mut plots = plots.unwrap_or_default();
        plots.strategic_production += production;
        Some(plots)
    }

    fn player_pantheon_plots(
        &self,
        pid: usize,
        tables: &WorkedYieldTables,
    ) -> Option<PantheonCityYields> {
        let pantheon = self.players.get(pid)?.pantheon.as_deref()?;
        let index = self
            .rules
            .beliefs
            .pantheon
            .iter()
            .position(|(name, _)| name.as_str() == pantheon)?;
        tables.pantheon_city_yields.get(index).copied().flatten()
    }

    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn apply_tile_city_bonuses_without_ctx(
        &self,
        pid: usize,
        pos: Pos,
        tile: &crate::world::Tile,
        city: &City,
        is_coast_or_lake: bool,
        is_floodplain: bool,
        adjacent_sea_resources: usize,
        adjacent_fresh_water: bool,
        adjacent_preserve: bool,
        yields: &mut Yields,
    ) {
        let names = CityYieldNames::get();
        let fishery_name = names.fishery;
        let lake_name = names.lake;
        let preserve_name = names.preserve;
        let player = &self.players[pid];
        if player.pantheon.is_some() {
            if let Some(effects) = self
                .player_pantheon_spec(pid)
                .map(|belief| &belief.effects)
                .filter(|effects| !effects.is_empty())
            {
                // ★ Lady of the Reeds and Marshes, Goddess of Fire and Earth Goddess
                // are ONE modifier over three plot tests — every one of them is
                // `MODIFIER_CITY_PLOT_YIELDS_ADJUST_PLOT_YIELD` with a
                // `REQUIREMENTSET_TEST_ANY` subject and a `CITY_FOLLOWS_PANTHEON`
                // owner — so the engine asks the plot once and the belief supplies
                // the amount.
                if matches!(
                    tile.feature.as_deref(),
                    Some("marsh" | "oasis" | "floodplains")
                ) {
                    yields.production += effects
                        .get_name(crate::name!("reeds_production"))
                        .unwrap_or(0.0);
                }
                if matches!(
                    tile.feature.as_deref(),
                    Some("geothermal_fissure" | "volcanic_soil")
                ) {
                    yields.faith += effects
                        .get_name(crate::name!("volcanic_geothermal_faith"))
                        .unwrap_or(0.0);
                }
                let breathtaking_faith = effects
                    .get_name(crate::name!("breathtaking_appeal_faith"))
                    .unwrap_or(0.0);
                // A positive-zero bonus pays nothing at any appeal. Keep -0.0 on
                // the original conditional path so its floating-point sign is retained.
                yields.faith += if breathtaking_faith.to_bits() != 0 && self.tile_appeal(pos) >= 4 {
                    breathtaking_faith
                } else {
                    0.0
                };
                if let Some(ground) = PantheonGround::of(effects) {
                    self.add_pantheon_ground(&ground, city.pos, pos, tile, yields);
                }
            }
        }

        if is_coast_or_lake
            && self.player_can_have_cs_bonus(pid)
            && self.grants_city_state_unique_bonus(pid, "Auckland")
        {
            // `REQUIRES_PLAYER_IS_INDUSTRIAL_ERA` is
            // `REQUIREMENT_PLAYER_ERA_AT_LEAST`: the suzerain's own era.
            yields.production += if self.player_era(pid) >= 4 { 2.0 } else { 1.0 };
        }

        if !tile.pillaged
            && !player.governor_roster.is_empty()
            && self.city_has_established_governor(pid, city.id)
        {
            if parks::is_unimproved(tile) && tile.feature.is_some() {
                yields.gold +=
                    self.governor_effect(pid, city.id, crate::name!("unimproved_feature_gold"));
            }
            if matches!(
                tile.improvement.as_deref(),
                Some("wind_farm" | "solar_farm" | "offshore_wind_farm" | "geothermal_plant")
            ) {
                yields.gold += self.governor_effect(pid, city.id, crate::name!("renewable_gold"));
            }
        }

        if !tile.pillaged {
            if let Some(imp) = tile.improvement {
                if imp == fishery_name {
                    let effects = &self.rules.improvements[imp].effects;
                    yields.food += adjacent_sea_resources as f64
                        * effects
                            .get("adjacent_sea_resource_food")
                            .copied()
                            .unwrap_or(0.0);
                    if !player.governor_roster.is_empty()
                        && self.governor_effect(pid, city.id, crate::name!("fishery")) > 0.0
                    {
                        yields.production +=
                            effects.get("liang_production").copied().unwrap_or(0.0);
                    }
                } else if imp == crate::name!("city_park")
                    && !player.governor_roster.is_empty()
                    && self.governor_effect(pid, city.id, crate::name!("city_park")) > 0.0
                {
                    let spec = &self.rules.improvements[imp];
                    let total = spec
                        .effects
                        .get("liang_total_culture")
                        .copied()
                        .unwrap_or(spec.yields.culture);
                    yields.culture += (total - spec.yields.culture).max(0.0);
                }
            }
        }

        if !city.buildings.is_empty() {
            // The Water Mill names three resources and asks nothing of the tile
            // beyond carrying one: WATERMILL_* ship a RESOURCE_TYPE_MATCHES each
            // for Maize, Rice and Wheat, with no improvement requirement.
            if matches!(tile.resource.as_deref(), Some("maize" | "rice" | "wheat")) {
                yields.food +=
                    self.city_building_effect(city, crate::name!("cereal_resource_food"));
            }
            let fresh_water_food =
                self.city_building_effect(city, crate::name!("fresh_water_tile_food"));
            if fresh_water_food != 0.0 && (tile.has_river() || adjacent_fresh_water) {
                yields.food += fresh_water_food;
            }
            if is_coast_or_lake {
                yields.food += self.city_building_effect(city, crate::name!("coast_tile_food"));
                yields.gold += self.city_building_effect(city, crate::name!("coast_tile_gold"));
                if parks::is_unimproved(tile) {
                    yields.production += self
                        .city_building_effect(city, crate::name!("unimproved_coast_production"));
                }
            }
            if self.rules.is_water(tile) && tile.resource.is_some() {
                yields.production +=
                    self.city_building_effect(city, crate::name!("coastal_resource_production"));
            }
            if matches!(tile.feature.as_deref(), Some("jungle" | "marsh")) {
                yields.science +=
                    self.city_building_effect(city, crate::name!("rainforest_marsh_science"));
            }
            if matches!(tile.feature.as_deref(), Some("reef" | "great_barrier_reef")) {
                yields.science += self.city_building_effect(city, crate::name!("reef_science"));
            }
            if is_coast_or_lake && tile.resource.is_some() {
                yields.science +=
                    self.city_building_effect(city, crate::name!("coast_resource_science"));
            }
            if tile.feature.is_some() && self.rules.is_passable(tile) {
                yields.culture +=
                    self.city_building_effect(city, crate::name!("passable_feature_culture"));
                yields.faith +=
                    self.city_building_effect(city, crate::name!("passable_feature_faith"));
            }

            if adjacent_preserve
                && !city.districts.is_empty()
                && self.city_has_active_district_family(city, preserve_name)
            {
                let appeal = self.tile_appeal(pos);
                if appeal >= 4 {
                    yields.food +=
                        self.city_building_effect(city, crate::name!("breathtaking_adjacent_food"));
                    yields.production += self.city_building_effect(
                        city,
                        crate::name!("breathtaking_adjacent_production"),
                    );
                    yields.gold +=
                        self.city_building_effect(city, crate::name!("breathtaking_adjacent_gold"));
                    yields.science += self
                        .city_building_effect(city, crate::name!("breathtaking_adjacent_science"));
                    yields.culture += self
                        .city_building_effect(city, crate::name!("breathtaking_adjacent_culture"));
                    yields.faith += self
                        .city_building_effect(city, crate::name!("breathtaking_adjacent_faith"));
                } else if appeal >= 2 {
                    yields.food +=
                        self.city_building_effect(city, crate::name!("charming_adjacent_food"));
                    yields.gold +=
                        self.city_building_effect(city, crate::name!("charming_adjacent_gold"));
                    yields.science +=
                        self.city_building_effect(city, crate::name!("charming_adjacent_science"));
                    yields.faith +=
                        self.city_building_effect(city, crate::name!("charming_adjacent_faith"));
                }
            }
        }

        // Tile-changing wonder effects. City-scoped keys apply only in the
        // constructing city; empire keys apply to every owned worked tile.
        if tile.feature == Some(crate::name!("marsh")) {
            yields.science += self.empire_wonder_effect(pid, crate::name!("empire_marsh_science"));
            yields.production +=
                self.empire_wonder_effect(pid, crate::name!("empire_marsh_production"));
        }
        if tile.terrain == lake_name {
            yields.food += self.empire_wonder_effect(pid, crate::name!("empire_lake_food"));
            yields.production +=
                self.empire_wonder_effect(pid, crate::name!("empire_lake_production"));
        }
        if !city.wonders.is_empty() {
            let city_wonder_effect = |effect: Name| {
                city.working_wonders()
                    .map(|(wonder, _)| {
                        self.rules.wonders[wonder]
                            .effects
                            .get_name(effect)
                            .unwrap_or(0.0)
                    })
                    .sum::<f64>()
            };
            if is_floodplain {
                yields.science += city_wonder_effect(crate::name!("city_floodplain_science"));
                yields.production += city_wonder_effect(crate::name!("city_floodplain_production"));
            }
            // `HALICARNASSUS_MAUSOLEUM_YIELD_MODIFIER` leaves lakes out.
            if is_coast_or_lake && tile.terrain != crate::name!("lake") {
                yields.science += city_wonder_effect(crate::name!("city_coast_science"));
                yields.culture += city_wonder_effect(crate::name!("city_coast_culture"));
                yields.faith += city_wonder_effect(crate::name!("city_coast_faith"));
            }
            if tile.terrain == crate::name!("desert") && !is_floodplain {
                yields.food += city_wonder_effect(crate::name!("city_desert_food"));
                yields.production += city_wonder_effect(crate::name!("city_desert_production"));
                yields.gold += city_wonder_effect(crate::name!("city_desert_gold"));
            }
            if tile.feature == Some(crate::name!("jungle")) {
                yields.culture += city_wonder_effect(crate::name!("city_rainforest_culture"));
                yields.production += city_wonder_effect(crate::name!("city_rainforest_production"));
            }
            if tile.terrain == crate::name!("tundra") {
                yields.food += city_wonder_effect(crate::name!("city_tundra_food"));
                yields.production += city_wonder_effect(crate::name!("city_tundra_production"));
                yields.culture += city_wonder_effect(crate::name!("city_tundra_culture"));
            }
            if matches!(
                tile.improvement,
                Some(imp) if imp == crate::name!("mine") || imp == crate::name!("quarry")
            ) {
                yields.production +=
                    city_wonder_effect(crate::name!("city_mine_quarry_production"));
            }
        }
    }

    /// What a citizen working this plot actually collects: CIVVIS's own tile
    /// model plus whatever the host says it owes on top. Terrain, Hills,
    /// feature, resource and improvement only — a district's or a wonder's
    /// yields are the city's, not the ground's, and are added by their own
    /// readers.
    ///
    /// Public so the observation the spectator board is drawn from can publish
    /// this exact number rather than re-deriving one beside it (`obs::tile_json`),
    /// and so `civvis-orders --dump-mirror` can print it per plot beside the
    /// host's own reading.
    pub fn workable_tile_yields(&self, pos: Pos) -> Yields {
        self.corrected_tile_yields(pos, self.modeled_tile_yields(pos))
    }

    #[inline]
    fn corrected_tile_yields(&self, pos: Pos, mut yields: Yields) -> Yields {
        // A mirrored board pays the tile what the host pays it; see
        // `observed_tile_yield_adjustments`. Empty on a native game.
        if !self.observed_tile_yield_adjustments.is_empty() {
            if let Some(adjustment) = self.observed_tile_yield_adjustments.get(&pos) {
                yields.add(*adjustment);
            }
        }
        yields
    }

    /// Local yield change from placing an improvement, including researched
    /// bonuses and the loss of any feature the operation removes. Compare
    /// modeled yields on both sides so host corrections cancel rather than
    /// becoming an invented improvement bonus. This is a read-only forecast;
    /// callers still check legality and resource/adjacency effects separately.
    pub(crate) fn improvement_yield_change(
        &self,
        pid: usize,
        pos: Pos,
        improvement: Name,
    ) -> Yields {
        let tile = &self.map.tiles[&pos];
        let mut before = tile.clone();
        if before.pillaged {
            before.improvement = None;
        }
        let mut after = tile.clone();
        after.improvement = Some(improvement);
        after.pillaged = false;
        if self.rules.improvements[improvement].removes_feature {
            after.feature = None;
        }
        let mut gain = self.player_tile_yields(pid, pos, &after);
        gain.add_scaled(self.player_tile_yields(pid, pos, &before), -1.0);
        gain
    }

    /// CIVVIS's own tile model, before any host correction: what
    /// [`Self::workable_tile_yields`] pays on a native game, and the number the
    /// mirror measures the host's per-plot export against.
    pub fn modeled_tile_yields(&self, pos: Pos) -> Yields {
        crate::game::remembered(&self.query_memo.tile_yields, pos, || {
            self.modeled_tile_yields_uncached(&self.map.tiles[&pos])
        })
    }

    /// Project a still-hidden deposit as bare ground before applying drought,
    /// flooding and other rules. Subtracting a resource from the finished
    /// total can leave negative yields. Keep this out of the position cache.
    pub(crate) fn unrevealed_tile_yields(&self, tile: &crate::world::Tile) -> Yields {
        let mut visible = *tile;
        visible.resource = None;
        self.corrected_tile_yields(tile.pos, self.modeled_tile_yields_uncached(&visible))
    }

    fn modeled_tile_yields_uncached(&self, tile: &crate::world::Tile) -> Yields {
        let pos = tile.pos;
        let owner = tile
            .owner_city
            .and_then(|city| self.cities.get(&city))
            .map(|city| city.owner);
        if !tile.pillaged || tile.improvement.is_none() {
            return owner
                .map(|pid| self.player_tile_yields(pid, pos, tile))
                .unwrap_or_else(|| self.ground_tile_yields(pos, tile));
        }
        let mut unworked = tile.clone();
        unworked.improvement = None;
        owner
            .map(|pid| self.player_tile_yields(pid, pos, &unworked))
            .unwrap_or_else(|| self.ground_tile_yields(pos, &unworked))
    }

    /// An omniscient observation reads yields and appeal across the entire
    /// map. Reserve the active yield memo once and batch the appeal queries
    /// that do not need city or player modifiers.
    pub(crate) fn prepare_map_tile_queries(&self) {
        if let Some(yields) = self.query_memo.tile_yields.borrow_mut().as_mut() {
            yields.reserve(self.map.tiles.len().saturating_sub(yields.len()));
        }
        self.prepare_unowned_appeal();
    }

    /// Open a memo scope for the expensive read-only queries.
    ///
    /// A candidate loop that scores dozens of purchases asks the same handful
    /// of cities for their yields over and over, and a route search asks the
    /// same unit how it moves once per tile it considers. Both answers cost
    /// tens of microseconds to derive. While the returned guard is alive the
    /// game cannot be mutated, so both can simply be reused.
    #[inline(never)]
    fn enter_query_memo_outermost(&self) {
        #[inline(always)]
        fn take_masked<K, V>(
            spare: &mut crate::fast_map::FastMap<K, V>,
            mask: u32,
            bit: u32,
        ) -> Option<crate::fast_map::FastMap<K, V>> {
            if (mask & (1u32 << bit)) != 0 {
                Some(std::mem::take(spare))
            } else {
                Some(crate::fast_map::FastMap::default())
            }
        }
        let q = &self.query_memo;
        q.memo_active
            .set(q.memo_active.get() | MEMO_ACTIVE_YIELDS | MEMO_ACTIVE_MOVEMENT);
        QUERY_MEMO_SPARES.with(|cell| {
            let mut spares = cell.borrow_mut();
            let s = &mut *spares;
            let mask = s.populated_mask;
            if mask == 0 {
                *q.yields.borrow_mut() = Some(crate::fast_map::FastMap::default());
                *q.appeal.borrow_mut() = Some(crate::fast_map::FastMap::default());
                *q.tile_yields.borrow_mut() = Some(crate::fast_map::FastMap::default());
                *q.district_yields.borrow_mut() = Some(crate::fast_map::FastMap::default());
                *q.traversal.borrow_mut() = Some(crate::fast_map::FastMap::default());
                *q.movement.borrow_mut() = Some(crate::fast_map::FastMap::default());
                *q.amenities.borrow_mut() = Some(crate::fast_map::FastMap::default());
                *q.housing.borrow_mut() = Some(crate::fast_map::FastMap::default());
                *q.unit_territory_access.borrow_mut() = Some(crate::fast_map::FastMap::default());
                *q.lux_alloc.borrow_mut() = Some(crate::fast_map::FastMap::default());
                *q.lux_names.borrow_mut() = Some(crate::fast_map::FastMap::default());
                *q.suzerain.borrow_mut() = Some(crate::fast_map::FastMap::default());
                *q.regional.borrow_mut() = Some(crate::fast_map::FastMap::default());
                *q.tree_effects.borrow_mut() = Some(crate::fast_map::FastMap::default());
                *q.builder_candidates.borrow_mut() = Some(crate::fast_map::FastMap::default());
                *q.purchase_price.borrow_mut() = Some(crate::fast_map::FastMap::default());
                *q.worked_backlog.borrow_mut() = Some(crate::fast_map::FastMap::default());
                *q.production_backlog.borrow_mut() = Some(crate::fast_map::FastMap::default());
                *q.housed_works.borrow_mut() = Some(crate::fast_map::FastMap::default());
                *q.housed_pieces.borrow_mut() = Some(crate::fast_map::FastMap::default());
                *q.gw_slots.borrow_mut() = Some(crate::fast_map::FastMap::default());
                *q.gw_housing.borrow_mut() = Some(crate::fast_map::FastMap::default());
                *q.powered.borrow_mut() = Some(crate::fast_map::FastMap::default());
                *q.national_parks.borrow_mut() = Some(crate::fast_map::FastMap::default());
                *q.regional_slots.borrow_mut() = Some(crate::fast_map::FastMap::default());
                *q.wonder_effects.borrow_mut() = Some(crate::fast_map::FastMap::default());
                *q.tourism.borrow_mut() = Some(crate::fast_map::FastMap::default());
                *q.domestic_tourists.borrow_mut() = Some(crate::fast_map::FastMap::default());
                *q.yield_extras.borrow_mut() = Some(crate::fast_map::FastMap::default());
            } else {
                s.populated_mask = 0;
                *q.yields.borrow_mut() = take_masked(&mut s.yields, mask, 0);
                *q.appeal.borrow_mut() = take_masked(&mut s.appeal, mask, 1);
                *q.tile_yields.borrow_mut() = take_masked(&mut s.tile_yields, mask, 2);
                *q.district_yields.borrow_mut() = take_masked(&mut s.district_yields, mask, 3);
                *q.traversal.borrow_mut() = take_masked(&mut s.traversal, mask, 4);
                *q.movement.borrow_mut() = take_masked(&mut s.movement, mask, 5);
                *q.amenities.borrow_mut() = take_masked(&mut s.amenities, mask, 6);
                *q.housing.borrow_mut() = take_masked(&mut s.housing, mask, 7);
                *q.unit_territory_access.borrow_mut() =
                    take_masked(&mut s.unit_territory_access, mask, 8);
                *q.lux_alloc.borrow_mut() = take_masked(&mut s.lux_alloc, mask, 9);
                *q.lux_names.borrow_mut() = take_masked(&mut s.lux_names, mask, 10);
                *q.suzerain.borrow_mut() = take_masked(&mut s.suzerain, mask, 11);
                *q.regional.borrow_mut() = take_masked(&mut s.regional, mask, 12);
                *q.tree_effects.borrow_mut() = take_masked(&mut s.tree_effects, mask, 13);
                *q.builder_candidates.borrow_mut() =
                    take_masked(&mut s.builder_candidates, mask, 14);
                *q.purchase_price.borrow_mut() = take_masked(&mut s.purchase_price, mask, 15);
                *q.worked_backlog.borrow_mut() = take_masked(&mut s.worked_backlog, mask, 16);
                *q.production_backlog.borrow_mut() =
                    take_masked(&mut s.production_backlog, mask, 17);
                *q.housed_works.borrow_mut() = take_masked(&mut s.housed_works, mask, 18);
                *q.housed_pieces.borrow_mut() = take_masked(&mut s.housed_pieces, mask, 19);
                *q.gw_slots.borrow_mut() = take_masked(&mut s.gw_slots, mask, 20);
                *q.gw_housing.borrow_mut() = take_masked(&mut s.gw_housing, mask, 21);
                *q.powered.borrow_mut() = take_masked(&mut s.powered, mask, 22);
                *q.national_parks.borrow_mut() = take_masked(&mut s.national_parks, mask, 23);
                *q.regional_slots.borrow_mut() = take_masked(&mut s.regional_slots, mask, 24);
                *q.wonder_effects.borrow_mut() = take_masked(&mut s.wonder_effects, mask, 25);
                *q.tourism.borrow_mut() = take_masked(&mut s.tourism, mask, 26);
                *q.domestic_tourists.borrow_mut() = take_masked(&mut s.domestic_tourists, mask, 27);
                *q.yield_extras.borrow_mut() = take_masked(&mut s.yield_extras, mask, 28);
            }
        });
        *q.air_patrols.borrow_mut() = None;
    }

    #[inline(never)]
    fn enter_movement_query_memo_outermost(&self) {
        let q = &self.query_memo;
        q.memo_active
            .set(q.memo_active.get() | MEMO_ACTIVE_MOVEMENT);
        QUERY_MEMO_SPARES.with(|cell| {
            let mut spares = cell.borrow_mut();
            let s = &mut *spares;
            *q.traversal.borrow_mut() =
                take_query_spare(&mut s.traversal, &mut s.populated_mask, 4);
            *q.movement.borrow_mut() = take_query_spare(&mut s.movement, &mut s.populated_mask, 5);
            *q.unit_territory_access.borrow_mut() =
                take_query_spare(&mut s.unit_territory_access, &mut s.populated_mask, 8);
            *q.suzerain.borrow_mut() = take_query_spare(&mut s.suzerain, &mut s.populated_mask, 11);
            *q.tree_effects.borrow_mut() =
                take_query_spare(&mut s.tree_effects, &mut s.populated_mask, 13);
        });
    }

    #[inline(never)]
    fn enter_city_yields_query_memo_outermost(&self) {
        #[inline(always)]
        fn take_masked<K, V>(
            spare: &mut crate::fast_map::FastMap<K, V>,
            mask: u32,
            bit: u32,
        ) -> Option<crate::fast_map::FastMap<K, V>> {
            if (mask & (1u32 << bit)) != 0 {
                Some(std::mem::take(spare))
            } else {
                Some(crate::fast_map::FastMap::default())
            }
        }
        const CITY_YIELDS_MASK: u32 = (1 << 0)
            | (1 << 1)
            | (1 << 3)
            | (1 << 6)
            | (1 << 7)
            | (1 << 9)
            | (1 << 10)
            | (1 << 11)
            | (1 << 12)
            | (1 << 13)
            | (1 << 18)
            | (1 << 19)
            | (1 << 20)
            | (1 << 21)
            | (1 << 22)
            | (1 << 23)
            | (1 << 24)
            | (1 << 25);
        let q = &self.query_memo;
        q.memo_active.set(q.memo_active.get() | MEMO_ACTIVE_YIELDS);
        QUERY_MEMO_SPARES.with(|cell| {
            let mut spares = cell.borrow_mut();
            let s = &mut *spares;
            let mask = s.populated_mask;
            if (mask & CITY_YIELDS_MASK) == 0 {
                *q.yields.borrow_mut() = Some(crate::fast_map::FastMap::default());
                *q.appeal.borrow_mut() = Some(crate::fast_map::FastMap::default());
                *q.district_yields.borrow_mut() = Some(crate::fast_map::FastMap::default());
                *q.amenities.borrow_mut() = Some(crate::fast_map::FastMap::default());
                *q.housing.borrow_mut() = Some(crate::fast_map::FastMap::default());
                *q.lux_alloc.borrow_mut() = Some(crate::fast_map::FastMap::default());
                *q.lux_names.borrow_mut() = Some(crate::fast_map::FastMap::default());
                *q.suzerain.borrow_mut() = Some(crate::fast_map::FastMap::default());
                *q.regional.borrow_mut() = Some(crate::fast_map::FastMap::default());
                *q.tree_effects.borrow_mut() = Some(crate::fast_map::FastMap::default());
                *q.housed_works.borrow_mut() = Some(crate::fast_map::FastMap::default());
                *q.housed_pieces.borrow_mut() = Some(crate::fast_map::FastMap::default());
                *q.gw_slots.borrow_mut() = Some(crate::fast_map::FastMap::default());
                *q.gw_housing.borrow_mut() = Some(crate::fast_map::FastMap::default());
                *q.powered.borrow_mut() = Some(crate::fast_map::FastMap::default());
                *q.national_parks.borrow_mut() = Some(crate::fast_map::FastMap::default());
                *q.regional_slots.borrow_mut() = Some(crate::fast_map::FastMap::default());
                *q.wonder_effects.borrow_mut() = Some(crate::fast_map::FastMap::default());
            } else {
                s.populated_mask = mask & !CITY_YIELDS_MASK;
                *q.yields.borrow_mut() = take_masked(&mut s.yields, mask, 0);
                *q.appeal.borrow_mut() = take_masked(&mut s.appeal, mask, 1);
                *q.district_yields.borrow_mut() = take_masked(&mut s.district_yields, mask, 3);
                *q.amenities.borrow_mut() = take_masked(&mut s.amenities, mask, 6);
                *q.housing.borrow_mut() = take_masked(&mut s.housing, mask, 7);
                *q.lux_alloc.borrow_mut() = take_masked(&mut s.lux_alloc, mask, 9);
                *q.lux_names.borrow_mut() = take_masked(&mut s.lux_names, mask, 10);
                *q.suzerain.borrow_mut() = take_masked(&mut s.suzerain, mask, 11);
                *q.regional.borrow_mut() = take_masked(&mut s.regional, mask, 12);
                *q.tree_effects.borrow_mut() = take_masked(&mut s.tree_effects, mask, 13);
                *q.housed_works.borrow_mut() = take_masked(&mut s.housed_works, mask, 18);
                *q.housed_pieces.borrow_mut() = take_masked(&mut s.housed_pieces, mask, 19);
                *q.gw_slots.borrow_mut() = take_masked(&mut s.gw_slots, mask, 20);
                *q.gw_housing.borrow_mut() = take_masked(&mut s.gw_housing, mask, 21);
                *q.powered.borrow_mut() = take_masked(&mut s.powered, mask, 22);
                *q.national_parks.borrow_mut() = take_masked(&mut s.national_parks, mask, 23);
                *q.regional_slots.borrow_mut() = take_masked(&mut s.regional_slots, mask, 24);
                *q.wonder_effects.borrow_mut() = take_masked(&mut s.wonder_effects, mask, 25);
            }
        });
    }

    #[inline]
    pub fn query_memo(&self) -> QueryMemo<'_> {
        let outermost = (self.query_memo.memo_active.get() & MEMO_ACTIVE_YIELDS) == 0;
        if outermost {
            self.enter_query_memo_outermost();
        }
        QueryMemo {
            game: self,
            outermost,
            kind: QueryMemoKind::Full,
        }
    }

    /// Lightweight query memo for pathfinding scopes that only read traversal,
    /// movement, territory access, suzerainty, and tech/civic tree effects.
    /// Avoids installing and tearing down the 23 city/yield/tourism/great-work
    /// maps on every standalone route search.
    #[inline]
    pub(crate) fn movement_query_memo(&self) -> QueryMemo<'_> {
        let outermost = (self.query_memo.memo_active.get() & MEMO_ACTIVE_MOVEMENT) == 0;
        if outermost {
            self.enter_movement_query_memo_outermost();
        }
        QueryMemo {
            game: self,
            outermost,
            kind: QueryMemoKind::Movement,
        }
    }

    /// Lightweight query memo for standalone single-city yield derivations.
    /// Leaves `tile_yields` disabled (avoiding one-shot map inserts/parks) and
    /// skips the 9 movement/production/tourism maps never read by `city_yields_inner`.
    #[inline]
    pub(super) fn city_yields_query_memo(&self) -> QueryMemo<'_> {
        let outermost = (self.query_memo.memo_active.get() & MEMO_ACTIVE_YIELDS) == 0;
        if outermost {
            self.enter_city_yields_query_memo_outermost();
        }
        QueryMemo {
            game: self,
            outermost,
            kind: QueryMemoKind::CityYields,
        }
    }

    /// Epoch-validated fold of every non-barbarian minor city-state's id and
    /// current suzerain, cached on `query_memo` across repeated attack-envelope
    /// belligerence fingerprint checks.
    pub(crate) fn minor_suzerain_fold(&self) -> u64 {
        let pe = self.players.epoch_beyond_sight();
        let cl = self.cities.location_stamp();
        let turn = self.turn;
        if let Some((cpe, ccl, cturn, fold)) = self.query_memo.minor_suzerain_fold.get() {
            if cpe == pe && ccl == cl && cturn == turn {
                return fold;
            }
        }
        const SEED: u64 = 0x9e37_79b9_7f4a_7c15;
        let mut hash = SEED;
        let mut mix = |value: u64| {
            hash = (hash ^ value).wrapping_mul(SEED);
            hash ^= hash >> 29;
        };
        for player in self.players.iter() {
            if player.is_city_state() {
                mix(player.id as u64);
                mix(self
                    .suzerain_of(player.id)
                    .map_or(u64::MAX, |seat| seat as u64));
            }
        }
        self.query_memo
            .minor_suzerain_fold
            .set(Some((pe, cl, turn, hash)));
        hash
    }

    /// Sound upper bound on `tile.fallout_until` across `self.map.tiles`,
    /// tracked incrementally via zero-allocation `single_writes_since_state`
    /// in a 64-slot MRU TLS cache. When `<= self.turn`, no tile on the map can
    /// have active nuclear fallout (`fallout_until > self.turn`).
    #[inline]
    pub(super) fn map_max_fallout_until(&self) -> u32 {
        let grid = &self.map.tiles;
        let state_id = grid.state_id();
        if state_id != 0 {
            let (cached_state, cached_max) = self.query_memo.yields_max_fallout.get();
            if cached_state == state_id {
                return cached_max;
            }
        }
        self.map_max_fallout_until_miss(grid, state_id)
    }

    #[cold]
    #[inline(never)]
    fn map_max_fallout_until_miss(&self, grid: &crate::world::TileGrid, state_id: u64) -> u32 {
        struct FalloutMaxEntry {
            grid_weak: crate::world::TileGridWeak,
            state_id: u64,
            chain: u64,
            tiles_len: usize,
            max_fallout: u32,
        }
        const FALLOUT_TLS_CAP: usize = 64;
        thread_local! {
            static FALLOUT_MAX_TLS: std::cell::RefCell<Vec<FalloutMaxEntry>> =
                const { std::cell::RefCell::new(Vec::new()) };
        }
        let chain = grid.write_chain();
        let tiles_len = grid.len();
        let tiles = grid.values().as_slice();
        let max_fallout = FALLOUT_MAX_TLS.with(|cell| {
            let mut slots = cell.borrow_mut();
            if let Some(pos) = slots.iter().position(|e| {
                e.tiles_len == tiles_len
                    && e.chain == chain
                    && e.state_id == state_id
                    && e.grid_weak.matches(grid)
            }) {
                if pos != 0 {
                    slots[..=pos].rotate_right(1);
                }
                return slots[0].max_fallout;
            }
            if state_id != 0 {
                let mut delta: Option<(usize, bool, u32)> = None;
                for (pos, e) in slots.iter().enumerate() {
                    if e.state_id == 0 || e.tiles_len != tiles_len {
                        continue;
                    }
                    let Some(writes) = grid.single_writes_since_state(e.state_id) else {
                        continue;
                    };
                    let mut max_f = e.max_fallout;
                    for &(_, _, pos_opt) in writes {
                        if let Some(idx) = pos_opt.and_then(|wpos| grid.index_of(wpos)) {
                            max_f = max_f.max(tiles[idx].fallout_until);
                        }
                    }
                    delta = Some((pos, e.chain == chain || e.grid_weak.matches(grid), max_f));
                    break;
                }
                if let Some((pos, same_chain, max_fallout)) = delta {
                    if same_chain {
                        if pos != 0 {
                            slots[..=pos].rotate_right(1);
                        }
                        let e = &mut slots[0];
                        e.state_id = state_id;
                        e.chain = chain;
                        e.grid_weak = grid.weak_token();
                        e.max_fallout = max_fallout;
                    } else {
                        if slots.len() >= FALLOUT_TLS_CAP {
                            slots.pop();
                        }
                        slots.insert(
                            0,
                            FalloutMaxEntry {
                                grid_weak: grid.weak_token(),
                                state_id,
                                chain,
                                tiles_len,
                                max_fallout,
                            },
                        );
                    }
                    return max_fallout;
                }
            }
            let max_fallout = tiles.iter().map(|t| t.fallout_until).max().unwrap_or(0);
            if let Some(pos) = slots
                .iter()
                .position(|e| e.tiles_len == tiles_len && e.chain == chain)
            {
                if pos != 0 {
                    slots[..=pos].rotate_right(1);
                }
                let e = &mut slots[0];
                e.grid_weak = grid.weak_token();
                e.state_id = state_id;
                e.max_fallout = max_fallout;
            } else {
                if slots.len() >= FALLOUT_TLS_CAP {
                    slots.pop();
                }
                slots.insert(
                    0,
                    FalloutMaxEntry {
                        grid_weak: grid.weak_token(),
                        state_id,
                        chain,
                        tiles_len,
                        max_fallout,
                    },
                );
            }
            max_fallout
        });
        if state_id != 0 {
            self.query_memo
                .yields_max_fallout
                .set((state_id, max_fallout));
        }
        max_fallout
    }

    /// `cid`'s modeled yields on this board, inside one query memo.
    fn city_yields_modeled(&self, cid: u32) -> Yields {
        let _memo = self.city_yields_query_memo();
        self.city_yields_inner(cid, None, false)
    }

    pub fn city_yields(&self, cid: u32) -> Yields {
        if let Some(memo) = self.query_memo.yields.borrow().as_ref() {
            if let Some(yields) = memo.get(&cid) {
                return *yields;
            }
        }
        let kept = self.kept_yields_for(cid);
        if let Some(kept) = kept {
            if let Some(yields) = self.kept_city_yields(kept, cid) {
                return yields;
            }
        }
        let mut yields = self.city_yields_modeled(cid);
        if !self.is_arena() && !self.observed_city_yield_adjustments.is_empty() {
            if let Some(adjustment) = self.observed_city_yield_adjustments.get(&cid) {
                yields.add(*adjustment);
            }
        }
        if let Some(memo) = self.query_memo.yields.borrow_mut().as_mut() {
            memo.insert(cid, yields);
        }
        if let Some(kept) = kept {
            kept.borrow_mut().yields.insert(cid, yields);
        }
        yields
    }

    /// Keep the city yields of every seat but the acting one from one
    /// read-only pass to the next, until the board changes.
    ///
    /// ★★★★ TEN PASSES A TURN EACH PRICED EVERY CITY IN THE WORLD. A seat's
    /// turn asks what its rivals' cities yield over and over — the culture
    /// forecast, the lane table, the culture-defence floor, the catch-up
    /// investments, the spaceport race — and each pass derives all of them
    /// again, because a `QueryMemo` lasts one pass and a mutable borrow
    /// separates one pass from the next. On the world civvis.ai plays that
    /// was 38% of the stepping thread (`docs/SIMULATOR_PERFORMANCE.md`,
    /// 2026-11-11). Most of those passes change nothing: a city with work
    /// queued is not given more, so the board the tenth pass reads is the
    /// board the first one read.
    ///
    /// What is kept is dropped:
    ///
    /// * **By every action,** at both ends of `apply`, successful or refused,
    ///   and it is never read or filled while one is in flight: the rules
    ///   read yields half-way through changing the board. The one exception
    ///   is `Action::Produce`, which names what one of the acting seat's own
    ///   cities builds next and reaches nothing of another seat's; `apply`
    ///   carries the argument.
    /// * **By every tile write,** through the tile grid's epoch, which every
    ///   `get_mut` moves whoever calls it.
    /// * **By [`Game::board_written`],** which is what a caller that writes
    ///   anything else about the board without an action must call.
    ///
    /// And it never answers while `trace_policy_reads` is recording, because
    /// that caller reads which questions a derivation asked, and a kept
    /// answer asks none.
    ///
    /// A clone keeps nothing, and it is off unless a driver turns it on. The
    /// spectator session does, for the length of one seat's turn; the live
    /// Civilization VI seat, the gene screen and `simulate` do not, and play
    /// exactly as they did.
    ///
    /// [`Game::audit_rival_yields`] checks the answers: with it on, every
    /// reused yield is derived again and compared. It cannot check for a
    /// caller like the policy trace, which is why `site_bench`'s tests also
    /// play the same seed with and without and compare the saves.
    pub fn keep_rival_yields(&mut self, on: bool) {
        self.query_memo.keeps_rival_yields.set(on);
        self.board_written();
    }

    /// Keep the acting seat's own city yields as well.
    ///
    /// Separate from the rivals' because more can change them without an
    /// action. An agent weighs its own empire by rearranging it in place: the
    /// policy scorer seats a card, reads the empire and unseats it, and the
    /// governor passes write the food bias and the city directives. So its
    /// own cities are kept on stricter terms:
    ///
    /// * every action drops them, `Produce` included — a city's yields read
    ///   its own queue (the citizen plan, a running project, the envoy bonus);
    /// * the seat's policy deck, food bias and directive count are folded
    ///   into a stamp that is read back on every lookup
    ///   (`own_settings_stamp`), so a what-if against the deck is noticed
    ///   whether or not anybody reported it;
    /// * and the writers report anyway, through [`Game::board_written`].
    ///
    /// Has no effect unless [`Game::keep_rival_yields`] is on.
    pub fn keep_own_yields(&mut self, on: bool) {
        self.query_memo.keeps_own_yields.set(on);
        self.board_written();
    }

    /// Resume keeping rival and own city yields using entries already populated
    /// during decision-view construction, without clearing them.
    pub(crate) fn resume_kept_yields(&mut self) {
        self.query_memo.keeps_rival_yields.set(true);
        self.query_memo.keeps_own_yields.set(true);
    }

    /// Drop any pre-populated decision-view yields and reset keeping counters
    /// (used when a seat explicitly requests `ViewYields::Derived`).
    pub(crate) fn discard_precomputed_yields(&mut self) {
        self.query_memo.keeps_rival_yields.set(false);
        self.query_memo.keeps_own_yields.set(false);
        self.board_written();
        self.query_memo.rival_yields_reused.set(0);
        self.query_memo.rival_yields_derived.set(0);
        self.query_memo.kept_plans_reused.set(0);
        self.query_memo.kept_luxuries_reused.set(0);
    }

    /// Something about the board was written without an action and without
    /// touching a tile. Drops what [`Game::keep_rival_yields`] holds.
    pub fn board_written(&mut self) {
        self.query_memo.rival_yields.borrow_mut().clear();
        self.query_memo.own_yields.borrow_mut().clear();
    }

    /// Governor preferences or per-city directives changed for `owner` only.
    /// Drops `owner`'s kept yields and citizen plans while leaving every other
    /// seat's cached rival derivations warm.
    pub(crate) fn owner_yields_written(&mut self, owner: usize) {
        if self.current == owner {
            self.query_memo.own_yields.borrow_mut().clear();
        }
        let mut rival = self.query_memo.rival_yields.borrow_mut();
        if !rival.yields.is_empty()
            || !rival.plans.is_empty()
            || !rival.housing.is_empty()
            || !rival.local_amenities.is_empty()
            || !rival.district_yields.is_empty()
            || rival.luxuries.contains_key(&owner)
        {
            self.cities.with_ids_for_owner(owner, |cids| {
                for cid in cids {
                    rival.forget_city(*cid);
                }
            });
            rival.luxuries.remove(&owner);
        }
    }

    /// Run `what_if`, which may rearrange the board in place and must put it
    /// back exactly as it found it, then hand back what
    /// [`Game::keep_rival_yields`] held before it, with the tile epoch and
    /// settings stamp they were checked against.
    ///
    /// `what_if` still calls `board_written` around every rearrangement, so
    /// nothing read under a rearranged board answers anything; what it
    /// derives on the restored board is dropped too, since the held maps
    /// replace it. The board after equals the board before, so every held
    /// entry is as exact as it was. A deck what-if that runs every turn (see
    /// `ai/deck_queue.rs`) otherwise left nothing to reuse.
    pub(crate) fn keeping_yields_across<T>(&mut self, what_if: impl FnOnce(&mut Self) -> T) -> T {
        let memo = &self.query_memo;
        let rival = std::mem::take(&mut *memo.rival_yields.borrow_mut());
        let own = std::mem::take(&mut *memo.own_yields.borrow_mut());
        let (epoch, stamp) = (memo.rival_yields_epoch.get(), memo.own_yields_stamp.get());
        // Pause persistent yield keeping while `what_if` runs speculative
        // rearrangements (`board_written` clears them after every card anyway),
        // so counterfactual reads do not hash `own_settings_stamp` or clone
        // `CitizenPlan` / luxury-split maps just to discard them immediately.
        let prev_keeps_rival = memo.keeps_rival_yields.replace(false);
        let prev_keeps_own = memo.keeps_own_yields.replace(false);
        let result = what_if(self);
        let memo = &self.query_memo;
        memo.keeps_rival_yields.set(prev_keeps_rival);
        memo.keeps_own_yields.set(prev_keeps_own);
        *memo.rival_yields.borrow_mut() = rival;
        *memo.own_yields.borrow_mut() = own;
        memo.rival_yields_epoch.set(epoch);
        memo.own_yields_stamp.set(stamp);
        result
    }

    /// Derive every reused yield again, and every kept one after each action,
    /// and panic if the two differ. An instrument for tests and `civvis site-bench --audit-kept-yields`: it
    /// costs more than keeping nothing would.
    pub fn audit_rival_yields(&mut self, on: bool) {
        self.query_memo.audits_rival_yields.set(on);
    }

    /// How many rival city yields were answered from what was kept, and how
    /// many were derived while keeping was on.
    pub fn rival_yields_reused(&self) -> (u64, u64) {
        (
            self.query_memo.rival_yields_reused.get(),
            self.query_memo.rival_yields_derived.get(),
        )
    }

    /// How many citizen plans and how many luxury splits were answered from
    /// what was kept beside the yields. See [`KeptDerivations`].
    pub fn kept_plans_reused(&self) -> (u64, u64) {
        (
            self.query_memo.kept_plans_reused.get(),
            self.query_memo.kept_luxuries_reused.get(),
        )
    }

    /// Which kept map answers for this city right now, if either does.
    fn kept_yields_for(&self, cid: u32) -> Option<&std::cell::RefCell<KeptDerivations>> {
        self.kept_derivations_for(self.cities.get(&cid)?.owner)
    }

    /// Which kept map answers for `owner`'s cities right now, if either does.
    /// Every condition on reading or filling anything kept is here, and the
    /// two locks that are read back rather than reported (the tile grid's
    /// epoch and the acting seat's settings) are checked here on every ask.
    pub(in crate::game) fn kept_derivations_for(
        &self,
        owner: usize,
    ) -> Option<&std::cell::RefCell<KeptDerivations>> {
        let memo = &self.query_memo;
        if !memo.keeps_rival_yields.get()
            || memo.acting.get() != 0
            || memo.auditing_rival_yields.get()
            // ⚠ A kept answer skips the derivation, and one caller reads the
            // derivation's *questions*, not its answer: `trace_policy_reads`
            // records every policy effect a sweep asks so the policy scorer
            // can call a card inert. A sweep answered from what was kept asks
            // nothing, every card reads as inert, and the seat stops changing
            // its deck. Nothing is reused while a trace is recording.
            || memo.policy_reads_on.get()
        {
            return None;
        }
        let epoch = self.map.tiles.epoch();
        if memo.rival_yields_epoch.get() != epoch {
            memo.rival_yields.borrow_mut().clear();
            memo.own_yields.borrow_mut().clear();
            memo.rival_yields_epoch.set(epoch);
        }
        if owner != self.current {
            Some(&memo.rival_yields)
        } else if memo.keeps_own_yields.get() {
            // The two settings an agent writes on its own seat most, read
            // back rather than trusted to be reported.
            let stamp = self.own_settings_stamp(self.current);
            if memo.own_yields_stamp.get() != stamp {
                memo.own_yields.borrow_mut().clear();
                memo.own_yields_stamp.set(stamp);
            }
            Some(&memo.own_yields)
        } else {
            None
        }
    }

    fn kept_city_yields(
        &self,
        held: &std::cell::RefCell<KeptDerivations>,
        cid: u32,
    ) -> Option<Yields> {
        let memo = &self.query_memo;
        let kept = held.borrow().yields.get(&cid).copied();
        let Some(kept) = kept else {
            memo.rival_yields_derived
                .set(memo.rival_yields_derived.get() + 1);
            return None;
        };
        memo.rival_yields_reused
            .set(memo.rival_yields_reused.get() + 1);
        if memo.audits_rival_yields.get() {
            self.assert_still_derived(
                cid,
                kept,
                "Something wrote the board without an action, a tile write or \
                 `Game::board_written`.",
            );
        }
        Some(kept)
    }

    /// With the audit on, every yield still kept once `action` is over must be
    /// what the board gives, whether or not anybody goes on to read it.
    pub(in crate::game) fn audit_kept_after(&self, action: &Action) {
        let memo = &self.query_memo;
        if !memo.keeps_rival_yields.get()
            || memo.acting.get() != 0
            || memo.rival_yields_epoch.get() != self.map.tiles.epoch()
        {
            return;
        }
        let own = memo.own_yields_stamp.get() == self.own_settings_stamp(self.current);
        for held in [Some(&memo.rival_yields), own.then_some(&memo.own_yields)]
            .into_iter()
            .flatten()
        {
            let kept = held.borrow().yields.clone();
            for (cid, kept) in kept {
                if self.cities.contains_key(&cid) {
                    self.assert_still_derived(cid, kept, &format!("{action:?} left it so."));
                }
            }
        }
    }

    /// Derive `cid`'s yields again and panic, giving `why`, unless they are
    /// `kept`. Nothing kept may answer inside the comparison, or a stale
    /// neighbour would vouch for a stale city.
    fn assert_still_derived(&self, cid: u32, kept: Yields, why: &str) {
        let memo = &self.query_memo;
        memo.auditing_rival_yields.set(true);
        let fresh = {
            let _memo = self.query_memo();
            self.city_yields_uncached(cid)
        };
        memo.auditing_rival_yields.set(false);
        assert!(
            fresh == kept,
            "a kept city yield went stale: city {cid} of seat {} on turn {} while seat {} \
             acts. Kept {kept:?}, the board now gives {fresh:?}. {why}",
            self.cities[&cid].owner,
            self.turn,
            self.current,
        );
    }

    /// The citizen plan kept for this city, if one is and may answer.
    ///
    /// With [`Game::audit_rival_yields`] on, the plan is worked out again
    /// with nothing kept allowed to answer, and the two must be equal.
    pub(in crate::game) fn kept_citizen_plan(&self, cid: u32) -> Option<CitizenPlan> {
        let held = self.kept_yields_for(cid)?;
        let kept = held.borrow().plans.get(&cid).cloned()?;
        let memo = &self.query_memo;
        memo.kept_plans_reused.set(memo.kept_plans_reused.get() + 1);
        if memo.audits_rival_yields.get() {
            memo.auditing_rival_yields.set(true);
            let fresh = {
                let _memo = self.query_memo();
                self.city_citizen_plan_weighted(cid, None)
            };
            memo.auditing_rival_yields.set(false);
            assert!(
                fresh == kept,
                "a kept citizen plan went stale: city {cid} of seat {} on turn {} while seat {} \
                 acts. Kept {kept:?}, the board now gives {fresh:?}.",
                self.cities[&cid].owner,
                self.turn,
                self.current,
            );
        }
        Some(kept)
    }

    /// Keep this city's citizen plan beside its yields, if anything is being
    /// kept for it right now.
    pub(in crate::game) fn keep_citizen_plan(&self, cid: u32, plan: &CitizenPlan) {
        if let Some(held) = self.kept_yields_for(cid) {
            held.borrow_mut().plans.insert(cid, plan.clone());
        }
    }

    /// Owned version of [`Self::keep_citizen_plan`] that inserts `plan` without
    /// cloning its `String`/`Vec` buffers.
    pub(in crate::game) fn keep_citizen_plan_owned(&self, cid: u32, plan: CitizenPlan) {
        if let Some(held) = self.kept_yields_for(cid) {
            held.borrow_mut().plans.insert(cid, plan);
        }
    }

    /// Borrow a kept citizen plan's slices long enough to copy out only what a
    /// caller needs without cloning `CitizenStrategy::focus` or unused vectors.
    /// The closure MUST NOT call into any `keep_*` / `kept_*` helper that could
    /// mutably borrow `KeptDerivations`.
    pub(in crate::game) fn with_kept_citizen_plan_shallow<R>(
        &self,
        cid: u32,
        f: impl FnOnce(&CitizenPlan) -> R,
    ) -> Option<R> {
        let held = self.kept_yields_for(cid)?;
        let memo = &self.query_memo;
        if memo.audits_rival_yields.get() {
            let kept = self.kept_citizen_plan(cid)?;
            return Some(f(&kept));
        }
        let borrow = held.borrow();
        let kept = borrow.plans.get(&cid)?;
        memo.kept_plans_reused.set(memo.kept_plans_reused.get() + 1);
        Some(f(kept))
    }

    /// The luxury split kept for `pid`'s empire, if one is and may answer.
    /// Audited the way [`Self::kept_citizen_plan`] is.
    pub(in crate::game) fn kept_luxury_split(&self, pid: usize) -> Option<BTreeMap<u32, i64>> {
        let held = self.kept_derivations_for(pid)?;
        let kept = held.borrow().luxuries.get(&pid).cloned()?;
        let memo = &self.query_memo;
        memo.kept_luxuries_reused
            .set(memo.kept_luxuries_reused.get() + 1);
        if memo.audits_rival_yields.get() {
            memo.auditing_rival_yields.set(true);
            let fresh = {
                let _memo = self.query_memo();
                self.luxury_amenity_allocations_uncached(pid)
            };
            memo.auditing_rival_yields.set(false);
            assert!(
                fresh == kept,
                "a kept luxury split went stale: seat {pid} on turn {} while seat {} acts. \
                 Kept {kept:?}, the board now gives {fresh:?}.",
                self.turn,
                self.current,
            );
        }
        Some(kept)
    }

    /// Single-city lookup into `pid`'s kept luxury split without cloning the
    /// whole `BTreeMap` when no audit is running.
    pub(in crate::game) fn kept_luxury_for_city(&self, pid: usize, cid: u32) -> Option<i64> {
        let held = self.kept_derivations_for(pid)?;
        let memo = &self.query_memo;
        if memo.audits_rival_yields.get() {
            return self
                .kept_luxury_split(pid)
                .map(|kept| kept.get(&cid).copied().unwrap_or(0));
        }
        let borrowed = held.borrow();
        let kept = borrowed.luxuries.get(&pid)?;
        memo.kept_luxuries_reused
            .set(memo.kept_luxuries_reused.get() + 1);
        Some(kept.get(&cid).copied().unwrap_or(0))
    }

    /// Keep `pid`'s luxury split, if anything is being kept for it right now.
    pub(in crate::game) fn keep_luxury_split(&self, pid: usize, split: &BTreeMap<u32, i64>) {
        if let Some(held) = self.kept_derivations_for(pid) {
            held.borrow_mut().luxuries.insert(pid, split.clone());
        }
    }

    /// Housing breakdown kept for `city` (must be the stored city in `self.cities`).
    /// Audited under [`Game::audit_rival_yields`].
    pub(in crate::game) fn kept_housing_sources(&self, city: &City) -> Option<HousingSources> {
        let held = self.kept_derivations_for(city.owner)?;
        let kept = held.borrow().housing.get(&city.id).copied()?;
        let memo = &self.query_memo;
        if memo.audits_rival_yields.get() {
            memo.auditing_rival_yields.set(true);
            let fresh = {
                let _memo = self.query_memo();
                self.city_housing_sources_uncached(city)
            };
            memo.auditing_rival_yields.set(false);
            assert!(
                fresh == kept,
                "a kept city housing breakdown went stale: city {} of seat {} on turn {} while seat {} \
                 acts. Kept {kept:?}, the board now gives {fresh:?}.",
                city.id,
                city.owner,
                self.turn,
                self.current,
            );
        }
        Some(kept)
    }

    /// Keep `city`'s housing breakdown beside its yields, if keeping is active.
    pub(in crate::game) fn keep_housing_sources(&self, city: &City, sources: HousingSources) {
        if let Some(held) = self.kept_derivations_for(city.owner) {
            held.borrow_mut().housing.insert(city.id, sources);
        }
    }

    /// Local amenities kept for `city` (must be the stored city in `self.cities`).
    /// Audited under [`Game::audit_rival_yields`].
    pub(in crate::game) fn kept_local_amenities(&self, city: &City) -> Option<i64> {
        let held = self.kept_derivations_for(city.owner)?;
        let kept = held.borrow().local_amenities.get(&city.id).copied()?;
        let memo = &self.query_memo;
        if memo.audits_rival_yields.get() {
            memo.auditing_rival_yields.set(true);
            let fresh = {
                let _memo = self.query_memo();
                self.city_local_amenities_uncached(city)
            };
            memo.auditing_rival_yields.set(false);
            assert!(
                fresh == kept,
                "a kept city local-amenity count went stale: city {} of seat {} on turn {} while seat {} \
                 acts. Kept {kept}, the board now gives {fresh}.",
                city.id,
                city.owner,
                self.turn,
                self.current,
            );
        }
        Some(kept)
    }

    /// Keep `city`'s local amenities beside its yields, if keeping is active.
    pub(in crate::game) fn keep_local_amenities(&self, city: &City, amenities: i64) {
        if let Some(held) = self.kept_derivations_for(city.owner) {
            held.borrow_mut().local_amenities.insert(city.id, amenities);
        }
    }

    /// Keep a batch of local amenity counts for cities owned by `pid`.
    pub(in crate::game) fn keep_local_amenities_batch(&self, pid: usize, entries: &[(u32, i64)]) {
        if entries.is_empty() {
            return;
        }
        if let Some(held) = self.kept_derivations_for(pid) {
            let mut map = held.borrow_mut();
            for &(cid, amenities) in entries {
                map.local_amenities.insert(cid, amenities);
            }
        }
    }

    /// Distinct empire luxury names kept for `pid`, if keeping is active.
    /// Audited under [`Game::audit_rival_yields`].
    pub(in crate::game) fn kept_luxury_names(&self, pid: usize) -> Option<Arc<BTreeSet<Name>>> {
        let held = self.kept_derivations_for(pid)?;
        let kept = held.borrow().luxury_names.get(&pid).cloned()?;
        let memo = &self.query_memo;
        if memo.audits_rival_yields.get() {
            memo.auditing_rival_yields.set(true);
            let fresh = {
                let _memo = self.query_memo();
                self.empire_luxury_names_uncached(pid)
            };
            memo.auditing_rival_yields.set(false);
            assert!(
                fresh == *kept,
                "a kept empire luxury set went stale: seat {pid} on turn {} while seat {} acts. \
                 Kept {kept:?}, the board now gives {fresh:?}.",
                self.turn,
                self.current,
            );
        }
        Some(kept)
    }

    /// Keep `pid`'s distinct luxury names, if keeping is active.
    pub(in crate::game) fn keep_luxury_names(&self, pid: usize, names: &Arc<BTreeSet<Name>>) {
        if let Some(held) = self.kept_derivations_for(pid) {
            held.borrow_mut()
                .luxury_names
                .insert(pid, Arc::clone(names));
        }
    }

    /// Yields kept for an active built district `(dname, dpos)` of city `cid`
    /// owned by `owner`. Audited under [`Game::audit_rival_yields`].
    pub(in crate::game) fn kept_district_yields(
        &self,
        owner: usize,
        cid: u32,
        dname: Name,
        dpos: Pos,
    ) -> Option<Yields> {
        let held = self.kept_derivations_for(owner)?;
        let kept = held
            .borrow()
            .district_yields
            .get(&cid)?
            .iter()
            .find_map(|&(n, p, ys)| (n == dname && p == dpos).then_some(ys))?;
        let memo = &self.query_memo;
        if memo.audits_rival_yields.get() {
            memo.auditing_rival_yields.set(true);
            let fresh = {
                let _memo = self.query_memo();
                self.district_yields_uncached(dname, dpos)
            };
            memo.auditing_rival_yields.set(false);
            assert!(
                fresh == kept,
                "a kept district yield went stale: district {dname} at {dpos:?} in city {cid} of \
                 seat {owner} on turn {} while seat {} acts. Kept {kept:?}, board gives {fresh:?}.",
                self.turn,
                self.current,
            );
        }
        Some(kept)
    }

    /// Keep yields for an active built district `(dname, dpos)` of city `cid`.
    pub(in crate::game) fn keep_district_yields(
        &self,
        owner: usize,
        cid: u32,
        dname: Name,
        dpos: Pos,
        ys: Yields,
    ) {
        if let Some(held) = self.kept_derivations_for(owner) {
            let mut map = held.borrow_mut();
            let list = map.district_yields.entry(cid).or_default();
            if let Some(existing) = list.iter_mut().find(|(n, p, _)| *n == dname && *p == dpos) {
                existing.2 = ys;
            } else {
                list.push((dname, dpos, ys));
            }
        }
    }

    /// Yields this city would produce if its citizens were assigned under
    /// `weights` instead of its own appetites.
    ///
    /// `None` is exactly what the city actually produces, so this is additive
    /// and changes no behaviour; it is never on the cached path. It exists so
    /// an instrument can bound the food available to a capital without the
    /// engine adopting a different governor — see `docs/OPENINGS.md`.
    pub fn city_yields_weighted(&self, cid: u32, weights: Yields) -> Yields {
        self.city_yields_inner(cid, Some(weights), true)
    }

    pub(super) fn city_yields_uncached(&self, cid: u32) -> Yields {
        self.city_yields_inner(cid, None, true)
    }

    /// The modeled yield before a live-host correction. Mirror reconciliation
    /// uses this to derive the additive correction without reading itself.
    pub fn city_yields_model(&self, cid: u32) -> Yields {
        self.city_yields_modeled(cid)
    }

    /// The tile-level ledger behind [`Self::city_yields_model`]: the centre as
    /// CIVVIS floors it (2 Food / 1 Production minimum), then every worked
    /// tile with the yields it pays this city, then every assigned specialist
    /// with the yields its slot pays, then every standing district's own
    /// yields. Whatever the model total holds beyond the sum of these is
    /// buildings, routes, policies and the rest.
    ///
    /// Diagnostic only — nothing decides on it. It exists so the yield-fidelity
    /// instrument (`tools/civ6_yield_drift.py`) can diff CIVVIS's tile model
    /// against the host's own per-plot export and name the tile, specialist or
    /// district a gap lives on, rather than only its size per city.
    pub fn city_yield_ledger(&self, cid: u32) -> CityYieldLedger {
        let city = &self.cities[&cid];
        let _memo = self.query_memo();
        let mut center = self.modeled_tile_yields(city.pos);
        center.food = center.food.max(2.0);
        center.production = center.production.max(1.0);
        let plan = self.city_citizen_plan(cid);
        let tiles = plan
            .worked_tiles
            .iter()
            .map(|pos| (*pos, self.modeled_tile_yields(*pos)))
            .collect();
        let tile_adjustments = std::iter::once(city.pos)
            .chain(plan.worked_tiles.iter().copied())
            .filter_map(|pos| {
                self.observed_tile_yield_adjustments
                    .get(&pos)
                    .map(|adjustment| (pos, *adjustment))
            })
            .collect();
        let jobs = self.city_specialist_jobs(city);
        let specialists = plan
            .specialists
            .iter()
            .map(|family| {
                let yields = jobs
                    .iter()
                    .find(|(district, _)| district == family)
                    .map(|(_, yields)| *yields)
                    .unwrap_or_default();
                (family.clone(), yields)
            })
            .collect();
        let districts = city
            .districts
            .iter()
            .filter(|(dname, dpos)| {
                let (dname, dpos): (&Name, &Pos) = (dname, dpos);
                !(self.map.tiles[dpos].pillaged
                    || (self.district_is_family(dname, crate::name!("encampment"))
                        && city.encampment_pillaged))
            })
            .map(|(dname, dpos)| {
                let (dname, dpos): (&Name, &Pos) = (dname, dpos);
                (dname.to_string(), *dpos, self.district_yields(dname, *dpos))
            })
            .collect();
        CityYieldLedger {
            center,
            tiles,
            tile_adjustments,
            specialists,
            districts,
        }
    }

    pub(super) fn city_yields_inner(
        &self,
        cid: u32,
        weights: Option<Yields>,
        apply_observation: bool,
    ) -> Yields {
        // An arena's city is a unit tap, not a settlement. It collects the
        // one flat Production figure both sides are granted and nothing else:
        // no Food, so it never grows and the two sides cannot drift apart in
        // size; no Gold or Science, which the arena grants per side in
        // `begin_turn` so that a side without a city still gets them. This
        // sits in the shared inner routine deliberately — the AI's weighted
        // and model views read the same truth as the turn does, so nothing
        // plans against tile yields the arena will never pay out.
        if self.is_arena() {
            return Yields {
                production: f64::from(self.tactics.production),
                ..Yields::default()
            };
        }
        // A city's yields reach for two empire-wide derivations — its Amenity
        // band and its housed Great Works. Opening a scope here means they are
        // taken once per city rather than once per lookup, and nests harmlessly
        // inside a caller that already holds one. When this call opens the
        // outermost scope for just one city, leave `tile_yields` disabled so
        // `city_citizen_plan_jobs_for_yields` does not allocate, hash-insert,
        // and immediately discard a one-shot tile-yield map.
        let _amenity_memo = self.city_yields_query_memo();
        let owner = self.cities[&cid].owner;
        let tables = worked_yield_tables(&self.rules);
        let names = CityYieldNames::get();
        let cs_mask = self.city_yield_cs_bonus_mask(owner, CS_BONUS_ALL_CITY_YIELDS);
        let ys =
            self.city_yields_before_districts_with_cs(cid, weights, Some(cs_mask), tables, names);
        let base = self.city_yields_from_districts_to_palace_with_cs(cid, ys, Some(cs_mask), names);
        self.city_yields_for_training_with_cs(
            cid,
            base,
            apply_observation,
            None,
            Some(cs_mask),
            tables,
            names,
        )
    }

    /// The running total through worked tiles, specialists, districts,
    /// buildings, works and population. This can itself depend on policies.
    /// A policy review records those reads before continuing the sum.
    pub(crate) fn city_yields_before_palace(&self, cid: u32, weights: Option<Yields>) -> Yields {
        let ys = self.city_yields_before_districts(cid, weights);
        self.city_yields_from_districts_to_palace(cid, ys)
    }

    /// First half of [`Self::city_yields_before_palace`]: city center,
    /// worked-tile & specialist citizen plan, and unemployed citizen Gold.
    pub(crate) fn city_yields_before_districts(&self, cid: u32, weights: Option<Yields>) -> Yields {
        let tables = worked_yield_tables(&self.rules);
        let names = CityYieldNames::get();
        self.city_yields_before_districts_with_cs(cid, weights, None, tables, names)
    }

    fn city_yields_before_districts_with_cs(
        &self,
        cid: u32,
        weights: Option<Yields>,
        cs_mask: Option<u16>,
        tables: &WorkedYieldTables,
        names: &CityYieldNames,
    ) -> Yields {
        let city = &self.cities[&cid];
        let player = &self.players[city.owner];
        let is_major = player.is_major();
        let mut city_ctx: Option<CityTileYieldContext> = None;
        let mut ys = Yields::default();
        let center_idx = self.map.tiles.index_of(city.pos);
        let center_tile = match center_idx {
            Some(idx) => &self.map.tiles.values().as_slice()[idx],
            None => &self.map.tiles[&city.pos],
        };
        let mut center = {
            let mut memo_guard = self.query_memo.tile_yields.borrow_mut();
            self.workable_tile_yields_for_city_with_memo(
                city,
                city.pos,
                center_idx,
                center_tile,
                tables,
                &mut city_ctx,
                memo_guard.as_mut(),
                !self.observed_tile_yield_adjustments.is_empty(),
                cs_mask,
            )
        };
        center.food = center.food.max(2.0);
        center.production = center.production.max(1.0);
        ys.add(center);
        if is_major {
            ys.add(self.desert_center_yields(city.owner, city.pos));
        }
        let trace_policy_reads = self.query_memo.policy_reads_on.get();
        // Collectivism's COLLECTIVISM_FARM_FOOD_MODIFIER is a plot yield on
        // Farm plots, so it is paid where a citizen works one.
        let farm_food = if !player.policies.is_empty()
            || !player.attached_modifiers.is_empty()
            || trace_policy_reads
        {
            self.policy_effect(city.owner, names.farm_food)
        } else {
            0.0
        };
        // A public rival city has just its free center in owned_tiles and
        // no buildings to offer specialist slots. No choice of weights can
        // employ anyone there. A recorded assignment still takes precedence.
        let employed = if city.owned_tiles.as_slice() == [city.pos]
            && city.buildings.is_empty()
            && !self.observed_city_worked_tiles.contains_key(&cid)
        {
            0
        } else {
            self.add_citizen_plan_yields(
                cid,
                center,
                weights,
                farm_food,
                &mut city_ctx,
                cs_mask,
                &mut ys,
            )
        };
        // A citizen with no tile and no slot still pays half a Gold. Measured
        // on live Rome (run civvis-20260816T200454Z): with every workable plot
        // taken and no specialist slot, the host's Gold ledger read "+0.5 from
        // Population" for one unemployed citizen (t81-96), "+1" for two
        // (t97-106) and nothing once new plots were worked (t107) — the only
        // per-citizen Gold in the game, and nothing in the other five ledgers.
        ys.gold += 0.5 * (city.pop as f64 - employed as f64).max(0.0);
        ys
    }

    /// Second half of [`Self::city_yields_before_palace`]: districts, Nan
    /// Madol, buildings, regional effects, wonders, products, Great Works, and
    /// population Science/Culture, added in exact original order onto `ys`.
    /// Resolve a subset of city-state unique bonuses in one pass over the
    /// living minor roster, skipping `grants_city_state_unique_bonus` scans
    /// for city-states not present in this game.
    pub(in crate::game) fn city_yield_cs_bonus_mask(&self, pid: usize, wanted_mask: u16) -> u16 {
        let implemented = worked_yield_tables(&self.rules).implemented_cs_bonus_mask;
        let wanted_mask = wanted_mask & implemented;
        if wanted_mask == 0 || !self.player_can_have_cs_bonus(pid) {
            return 0;
        }
        let has_sovereignty_b = !self.active_congress_effects.is_empty()
            && self.active_congress_effects.iter().any(|e| {
                e.expires > self.turn && e.resolution == "sovereignty" && e.outcome == "B"
            });
        if !has_sovereignty_b && self.turn != u32::MAX {
            let players_epoch = self.players.epoch_beyond_sight();
            let cities_loc_stamp = self.cities.location_stamp();
            if let Some(entry) = self
                .query_memo
                .yields_cs_bonus_masks
                .borrow()
                .get(pid)
                .copied()
            {
                if entry.turn == self.turn
                    && entry.players_epoch == players_epoch
                    && entry.cities_loc_stamp == cities_loc_stamp
                {
                    return entry.mask & wanted_mask;
                }
            }
            let full = self.city_yield_cs_bonus_mask_uncached(pid, implemented, false);
            let mut table = self.query_memo.yields_cs_bonus_masks.borrow_mut();
            if table.len() <= pid {
                table.resize(pid + 1, YieldsCsBonusMaskEntry::EMPTY);
            }
            table[pid] = YieldsCsBonusMaskEntry {
                players_epoch,
                cities_loc_stamp,
                turn: self.turn,
                mask: full,
            };
            return full & wanted_mask;
        }
        self.city_yield_cs_bonus_mask_uncached(pid, wanted_mask, true)
    }

    fn city_yield_cs_bonus_mask_uncached(
        &self,
        pid: usize,
        wanted_mask: u16,
        has_congress: bool,
    ) -> u16 {
        let player = &self.players[pid];
        let has_alliances = !player.alliances.is_empty();
        let mut economic_partner: Option<Option<usize>> = None;
        let mut found = 0u16;
        let check_minor =
            |minor: &Player, found: &mut u16, economic_partner: &mut Option<Option<usize>>| {
                if !minor.is_minor || !minor.alive || minor.is_barbarian {
                    return;
                }
                let bit = cs_bonus_bit_for_civ(&minor.civ);
                if (wanted_mask & bit) == 0 || (*found & bit) != 0 {
                    return;
                }
                if !has_alliances && self.envoys_at(pid, minor.id) < 3 {
                    return;
                }
                let suzerain = self.suzerain_of(minor.id);
                let matched = if suzerain == Some(pid) {
                    true
                } else if has_alliances && suzerain.is_some() {
                    let partner = *economic_partner
                        .get_or_insert_with(|| self.alliance_partner(pid, "economic", 3));
                    partner.is_some() && suzerain == partner
                } else {
                    false
                };
                if !matched {
                    return;
                }
                if has_congress {
                    let Some(seat) = self
                        .rules
                        .city_states
                        .roster
                        .iter()
                        .find(|seat| seat.name == minor.civ.as_str())
                        .filter(|seat| seat.implemented && seat.bonus.is_some())
                    else {
                        return;
                    };
                    if self.congress_effect_active("sovereignty", "B", &seat.kind) {
                        return;
                    }
                }
                *found |= bit;
            };
        if !has_alliances {
            let amani_owner = if !player.governor_roster.is_empty() {
                self.established_governor_city(pid, CityYieldNames::get().amani)
                    .and_then(|cid| self.cities.get(&cid))
                    .map(|c| c.owner)
            } else {
                None
            };
            for &(minor_id, raw) in &player.envoys {
                if raw < 3 && amani_owner != Some(minor_id) {
                    continue;
                }
                if let Some(minor) = self.players.get(minor_id) {
                    check_minor(minor, &mut found, &mut economic_partner);
                    if found == wanted_mask {
                        break;
                    }
                }
            }
            if found != wanted_mask {
                if let Some(minor_id) = amani_owner {
                    if let Some(minor) = self.players.get(minor_id) {
                        check_minor(minor, &mut found, &mut economic_partner);
                    }
                }
            }
            return found;
        }
        for minor in &self.players {
            check_minor(minor, &mut found, &mut economic_partner);
            if found == wanted_mask {
                break;
            }
        }
        found
    }

    pub(crate) fn city_yields_from_districts_to_palace(&self, cid: u32, ys: Yields) -> Yields {
        self.city_yields_from_districts_to_palace_with_cs(cid, ys, None, CityYieldNames::get())
    }

    #[cold]
    #[inline(never)]
    fn add_nan_madol_coastal_culture(&self, city: &City, names: &CityYieldNames, ys: &mut Yields) {
        let coast_name = names.coast;
        let lake_name = names.lake;
        let map_tiles = self.map.tiles.values().as_slice();
        let adj = self.map.cached_neighbor_indices();
        let coastal = |pos: Pos| {
            if let Some(idx) = self.map.tiles.index_of(pos) {
                let t = map_tiles[idx].terrain;
                if t == coast_name || t == lake_name {
                    return true;
                }
                let fallback_nbrs;
                let nbr_slice = match adj {
                    Some(a) => a[idx].as_slice(),
                    None => {
                        fallback_nbrs = self.map.neighbor_indices(idx);
                        fallback_nbrs.as_slice()
                    }
                };
                nbr_slice.iter().any(|&nb| {
                    let nt = map_tiles[nb as usize].terrain;
                    nt == coast_name || nt == lake_name
                })
            } else {
                let t = self.map.tiles[&pos].terrain;
                t == coast_name
                    || t == lake_name
                    || self.nbrs(pos).iter().any(|neighbor| {
                        let nt = self.map.tiles[neighbor].terrain;
                        nt == coast_name || nt == lake_name
                    })
            }
        };
        if coastal(city.pos) {
            ys.culture += 2.0;
        }
        for wonder_pos in city.wonders.values() {
            if coastal(*wonder_pos) {
                ys.culture += 2.0;
            }
        }
    }

    #[cold]
    #[inline(never)]
    fn add_city_wonders_non_regional_yields(&self, city: &City, ys: &mut Yields) {
        let tables = worked_yield_tables(&self.rules);
        for (&wonder, _) in city.working_wonders() {
            if let Some(wy) = tables.wonder_non_regional_yield(wonder) {
                ys.add(wy);
            } else if (wonder.id() as usize) >= tables.wonder_non_regional_slot.len() {
                let spec = &self.rules.wonders[wonder];
                if spec.regional_range <= 0 {
                    ys.add(spec.yields);
                }
            }
        }
    }

    #[cold]
    #[inline(never)]
    fn add_housed_great_works_yields(
        &self,
        cid: u32,
        city: &City,
        cs_mask: u16,
        names: &CityYieldNames,
        ys: &mut Yields,
    ) {
        let known_no_works = self
            .query_memo
            .housed_works
            .borrow()
            .as_ref()
            .and_then(|memo| memo.get(&city.owner))
            .is_some_and(|by_city| !by_city.contains_key(&cid));
        if known_no_works {
            return;
        }
        if let Some(works) = self.housed_great_works(city.owner).get(&cid) {
            let mut relic_faith: Option<f64> = None;
            let anshan = (cs_mask & CS_BONUS_ANSHAN) != 0;
            for (kind, count) in works {
                let count = *count as f64;
                match kind.as_str() {
                    "writing" => ys.culture += 2.0 * count,
                    "art" | "religious_art" | "artifact" => ys.culture += 3.0 * count,
                    "music" | "any" => ys.culture += 4.0 * count,
                    "relic" => {
                        let per_relic = *relic_faith.get_or_insert_with(|| {
                            let base = if (cs_mask & CS_BONUS_KANDY) != 0 {
                                6.0
                            } else {
                                4.0
                            };
                            // Reliquaries: `MODIFIER_SINGLE_CITY_ADJUST_GREATWORK_YIELD` on Relics,
                            // ScalingFactor 300 of the whole: triple Faith (+200%) in a
                            // city following the religion.
                            base * (1.0
                                + self.city_religion_belief_effect(city, names.relic_faith_pct)
                                    / 100.0)
                        });
                        ys.faith += per_relic * count;
                    }
                    _ => {}
                }
                if anshan {
                    match kind.as_str() {
                        "writing" => ys.science += 2.0 * count,
                        "artifact" | "relic" => ys.science += count,
                        _ => {}
                    }
                }
            }
            let art: usize = ["art", "religious_art"]
                .iter()
                .filter_map(|kind| works.get(*kind))
                .sum();
            if art >= 2
                || city.buildings.contains(&names.archaeological_museum)
                || self.players[city.owner]
                    .great_work_pieces
                    .iter()
                    .any(|piece| piece.doubles_tourism)
                || self.themes_its_own_halls(city.owner)
            {
                if let Some(pieces) = self.housed_great_work_pieces(city.owner).get(&cid) {
                    let extras = self.great_work_extras(city.owner, cid, pieces);
                    ys.culture += extras.culture;
                    ys.faith += extras.faith;
                }
            }
            ys.add(self.leader_great_work_yields(city.owner, cid, works));
        }
    }

    fn city_yields_from_districts_to_palace_with_cs(
        &self,
        cid: u32,
        mut ys: Yields,
        precomputed_cs_mask: Option<u16>,
        names: &CityYieldNames,
    ) -> Yields {
        let city = &self.cities[&cid];
        let player = &self.players[city.owner];
        let observed_works = city.owner == 0 && self.observed_great_work_housing.is_some();
        let may_have_great_works = observed_works
            || ((!city.buildings.is_empty()
                || !city.wonders.is_empty()
                || self.city_has_palace(city))
                && (!player.gp_claimed.is_empty() || player.counters.has_great_work_rules()));
        let cs_mask = match precomputed_cs_mask {
            Some(mask) => mask,
            None => {
                if self.player_can_have_cs_bonus(city.owner) {
                    let mut wanted = CS_BONUS_NAN_MADOL;
                    if may_have_great_works {
                        wanted |= CS_BONUS_ANSHAN | CS_BONUS_KANDY;
                    }
                    self.city_yield_cs_bonus_mask(city.owner, wanted)
                } else {
                    0
                }
            }
        };
        if !city.districts.is_empty() {
            let map_tiles = self.map.tiles.values().as_slice();
            for &(dname, ref positions) in &city.districts.0 {
                if city.encampment_pillaged && self.district_is_family(dname, names.encampment) {
                    continue;
                }
                for &dpos in positions {
                    let idx_opt = self.map.tiles.index_of(dpos);
                    let tile = match idx_opt {
                        Some(index) => &map_tiles[index],
                        None => &self.map.tiles[&dpos],
                    };
                    if tile.pillaged {
                        continue;
                    }
                    ys.add(self.district_yields_for_city(city, dname, dpos, idx_opt));
                }
            }
        }
        // Nan Madol's `MODIFIER_PLAYER_DISTRICTS_ADJUST_YIELD_CHANGE` reaches
        // every district plot on or beside Coast — the City Center and each
        // wonder's plot included, which `district_yields` above never sees.
        // The host's culture ledger on live run civvis-20260816T155856Z read
        // "+2 from City Center" in Rome and "+2 from Wonder" in Mediolanum
        // beside the specialty districts the model already paid, two Culture
        // short in every coastal city for a hundred turns.
        if (cs_mask & CS_BONUS_NAN_MADOL) != 0 {
            self.add_nan_madol_coastal_culture(city, names, &mut ys);
        }
        self.add_building_yields(city, &mut ys);
        let skip_regional = self
            .query_memo
            .regional_slots
            .borrow()
            .as_ref()
            .and_then(|memo| memo.get(&city.owner))
            .is_some_and(|slots| slots.is_empty());
        if !skip_regional {
            ys.add(self.regional_building_effects(city).0);
        }
        if !city.wonders.is_empty() {
            self.add_city_wonders_non_regional_yields(city, &mut ys);
        }
        if self.cities.player_has_any_wonder(city.owner) {
            ys.add(self.regional_wonder_effects(city).0);
        }
        // Products are economic Great Works: only Products backed by active
        // Stock Exchange/Seaport slots yield or confer their Industry effect.
        if !city.products.is_empty() {
            ys.add(self.city_product_yields(city));
        }
        if may_have_great_works {
            self.add_housed_great_works_yields(cid, city, cs_mask, names, &mut ys);
        }
        ys.science +=
            (self.rules.parameters.science_percentage_yield_per_pop / 100.0) * f64::from(city.pop);
        ys.culture += 0.3 * city.pop as f64;
        ys
    }

    /// Continue the same non-arena city calculation in its original order.
    pub(crate) fn city_yields_from_palace(
        &self,
        cid: u32,
        ys: Yields,
        apply_observation: bool,
    ) -> Yields {
        self.city_yields_for_training(cid, ys, apply_observation, None)
    }

    #[inline(never)]
    fn city_established_governor_yield_effects(
        &self,
        pid: usize,
        cid: u32,
        tables: &WorkedYieldTables,
        names: &CityYieldNames,
    ) -> Option<CityGovernorYieldEffects> {
        let roster = &self.players[pid].governor_roster;
        if roster.is_empty() {
            return None;
        }
        let mut out = CityGovernorYieldEffects::default();
        let mut any = false;
        for (&gname, state) in roster {
            if state.city != Some(cid)
                || self
                    .established_roster_governor(pid, gname, state)
                    .is_none()
            {
                continue;
            }
            any = true;
            if let Some(entry) = tables.governor_yield(gname) {
                out.add_assign(&entry.base);
                if !state.promotions.is_empty() && !entry.promotions.is_empty() {
                    for (promo, pe) in &entry.promotions {
                        if state.promotions.contains(promo) {
                            out.add_assign(pe);
                        }
                    }
                }
            } else {
                let spec = &self.rules.governors[&gname];
                out.add_assign(&CityGovernorYieldEffects::from_effects(
                    &spec.effects,
                    names,
                ));
                if !state.promotions.is_empty() {
                    for (promo, pspec) in &spec.promotions {
                        if state.promotions.contains(promo) {
                            out.add_assign(&CityGovernorYieldEffects::from_effects(
                                &pspec.effects,
                                names,
                            ));
                        }
                    }
                }
            }
        }
        any.then_some(out)
    }

    fn city_yields_for_training(
        &self,
        cid: u32,
        ys: Yields,
        apply_observation: bool,
        training: Option<bool>,
    ) -> Yields {
        let tables = worked_yield_tables(&self.rules);
        let names = CityYieldNames::get();
        self.city_yields_for_training_with_cs(
            cid,
            ys,
            apply_observation,
            training,
            None,
            tables,
            names,
        )
    }

    #[cold]
    #[inline(never)]
    fn add_johannesburg_production(&self, city: &City, names: &CityYieldNames, ys: &mut Yields) {
        let mut seen = SmallList::<Name, 16>::new(names.mine);
        let map_tiles = self.map.tiles.values().as_slice();
        for &position in &city.owned_tiles {
            let Some(idx) = self.map.tiles.index_of(position) else {
                continue;
            };
            let tile = &map_tiles[idx];
            let Some(resource) = tile.resource else {
                continue;
            };
            // Only an improvement counts, not the City Center standing on a
            // resource: 158 of 158 live city-turns, 2026-12-24.
            if !self.tile_connects_resource(tile, resource, false) {
                continue;
            }
            seen.push_new(resource);
        }
        let per_resource = if self.has_tech(city.owner, names.industrialization) {
            2.0
        } else {
            1.0
        };
        ys.production += per_resource * seen.len() as f64;
    }

    #[cold]
    #[inline(never)]
    fn add_singapore_production(&self, cid: u32, city: &City, ys: &mut Yields) {
        let mut partner_mask = 0u64;
        let mut partner_overflow: Vec<usize> = Vec::new();
        for route in &self.routes {
            if route.origin != cid {
                continue;
            }
            let Some(owner) = self.cities.owner_of(route.dest) else {
                continue;
            };
            if owner == city.owner
                || self.players[owner].is_minor
                || self.players[owner].is_barbarian
            {
                continue;
            }
            if owner < 64 {
                partner_mask |= 1u64 << owner;
            } else if !partner_overflow.contains(&owner) {
                partner_overflow.push(owner);
            }
        }
        let partner_count = partner_mask.count_ones() as usize + partner_overflow.len();
        ys.production += 2.0 * partner_count as f64;
    }

    #[cold]
    #[inline(never)]
    fn add_neighborhood_policy_yields(
        &self,
        city: &City,
        names: &CityYieldNames,
        fast_policies: Option<PolicyCityYieldEffects>,
        ys: &mut Yields,
    ) {
        for &(district, ref positions) in &city.districts.0 {
            if !self.district_is_family(district, names.neighborhood) {
                continue;
            }
            for &position in positions {
                if !self.district_is_active(city, district, position) {
                    continue;
                }
                if let Some(fp) = fast_policies {
                    ys.gold += fp.neighborhood_gold;
                    let appeal = self.tile_appeal(position);
                    if appeal >= 2 {
                        ys.food += fp.neighborhood_food;
                        ys.production += fp.neighborhood_production;
                    }
                    if appeal >= 4 {
                        ys.food += fp.neighborhood_breathtaking_food;
                        ys.production += fp.neighborhood_breathtaking_production;
                    }
                } else {
                    ys.gold += self.policy_effect(city.owner, names.neighborhood_gold);
                    let appeal = self.tile_appeal(position);
                    if appeal >= 2 {
                        ys.food += self.policy_effect(city.owner, names.neighborhood_food);
                        ys.production +=
                            self.policy_effect(city.owner, names.neighborhood_production);
                    }
                    if appeal >= 4 {
                        ys.food +=
                            self.policy_effect(city.owner, names.neighborhood_breathtaking_food);
                        ys.production += self
                            .policy_effect(city.owner, names.neighborhood_breathtaking_production);
                    }
                }
            }
        }
    }

    #[inline(never)]
    fn scan_city_routes_for_yields(
        &self,
        cid: u32,
        city: &City,
        player: &Player,
        names: &CityYieldNames,
    ) -> (bool, f64, f64, Yields) {
        let mut derived_incoming_routes = 0.0;
        let mut derived_incoming_foreign_routes = 0.0;
        let mut iys = Yields::default();
        let mut has_outgoing_route = false;
        for route in &self.routes {
            if route.origin == cid {
                has_outgoing_route = true;
            }
            if route.dest != cid {
                continue;
            }
            derived_incoming_routes += 1.0;
            if route.owner != city.owner {
                derived_incoming_foreign_routes += 1.0;
            }
            if self.government_trade_partner(route.owner, city.owner) {
                let government = self.gov_effects(route.owner);
                iys.food += government.allied_suzerain_trade_food;
                iys.production += government.allied_suzerain_trade_production;
                iys.gold += government.allied_suzerain_trade_gold;
                // ...and the destination half, paid to the city receiving it.
                iys.food += self.policy_effect(route.owner, names.allied_suzerain_trade_food);
                iys.production +=
                    self.policy_effect(route.owner, names.allied_suzerain_trade_production);
            }
            if !player.alliances.is_empty() {
                if let Some(alliance) = self.alliance_with(city.owner, route.owner) {
                    match alliance.kind.as_str() {
                        "research" => iys.science += 1.0,
                        "cultural" => iys.culture += 1.0,
                        "economic" => iys.gold += 2.0,
                        "religious" => iys.faith += 1.0,
                        _ => {}
                    }
                }
            }
            iys.add(self.leader_route_gift(route.owner, city));
        }
        (
            has_outgoing_route,
            derived_incoming_routes,
            derived_incoming_foreign_routes,
            iys,
        )
    }

    #[cold]
    #[inline(never)]
    fn apply_observed_incoming_route_deltas(
        &self,
        cid: u32,
        derived_incoming_routes: f64,
        derived_incoming_foreign_routes: f64,
    ) -> (f64, f64) {
        self.observed_incoming_route_deltas
            .get(&cid)
            .map(|(foreign_delta, domestic_delta)| {
                let foreign = (derived_incoming_foreign_routes + *foreign_delta as f64).max(0.0);
                let domestic = (derived_incoming_routes - derived_incoming_foreign_routes
                    + *domestic_delta as f64)
                    .max(0.0);
                (foreign + domestic, foreign)
            })
            .unwrap_or((derived_incoming_routes, derived_incoming_foreign_routes))
    }

    #[inline(never)]
    fn add_religion_belief_city_yields(
        &self,
        city: &City,
        tables: &WorkedYieldTables,
        names: &CityYieldNames,
        ys: &mut Yields,
    ) {
        let beliefs = self
            .city_religion(city)
            .and_then(|religion| self.religion_founder(religion))
            .map_or(&[][..], |founder| &self.players[founder].religion_beliefs);
        let dharma = self.gains_every_follower_belief(city.owner);
        if beliefs.is_empty() && !dharma {
            return;
        }
        let need_buildings = !city.buildings.is_empty();
        let need_wonders = !city.wonders.is_empty();
        let need_districts = !city.districts.is_empty();
        let mut choral_music = 0.0;
        let mut shrine = Yields::default();
        let mut temple = Yields::default();
        let mut wonder_faith = 0.0;
        let mut work_ethic = 0.0;
        let mut add = |belief: Name| {
            if let Some(row) = tables.belief_city_yield(belief) {
                if need_buildings {
                    choral_music += row[0];
                    shrine.food += row[1];
                    temple.food += row[2];
                    shrine.production += row[5];
                    temple.production += row[6];
                    shrine.gold += row[7];
                    temple.gold += row[8];
                }
                if need_wonders {
                    wonder_faith += row[3];
                }
                if need_districts {
                    work_ethic += row[4];
                }
            }
        };
        for &belief in beliefs {
            add(belief);
        }
        if dharma {
            self.each_minority_follower_belief(city, |belief, _| add(belief));
        }
        let pays = |building: &Yields| *building != Yields::default();
        if need_buildings && (choral_music != 0.0 || pays(&shrine) || pays(&temple)) {
            for building in &city.buildings {
                let is_shrine = self.building_is_family(building, names.shrine);
                let is_temple = !is_shrine && self.building_is_family(building, names.temple);
                if (!is_shrine && !is_temple)
                    || city.pillaged_buildings.contains(building)
                    || !self.building_district_is_active(city, building)
                {
                    continue;
                }
                // Choral Music pays a flat 2 for a Shrine and 4 for a Temple,
                // so a Prasat's 6 Faith earns the Temple's 4.
                let (family, paid) = if is_shrine {
                    (names.shrine, shrine)
                } else {
                    (names.temple, temple)
                };
                ys.culture += self.rules.buildings[&family].yields.faith * choral_music;
                ys.add(paid);
            }
        }
        if need_wonders && wonder_faith > 0.0 {
            ys.faith += wonder_faith * city.wonders.len() as f64;
        }
        if need_districts && work_ethic > 0.0 {
            let mut faith_sum = 0.0;
            for &(district, ref positions) in &city.districts.0 {
                if !self.district_is_family(district, names.holy_site) {
                    continue;
                }
                for &position in positions {
                    if self.district_is_active(city, district, position) {
                        faith_sum += self
                            .district_yields_for_city(city, district, position, None)
                            .faith;
                    }
                }
            }
            ys.production += faith_sum * work_ethic;
        }
    }

    #[cold]
    #[inline(never)]
    fn add_golden_dedication_city_yields(
        &self,
        city: &City,
        player: &Player,
        names: &CityYieldNames,
        ys: &mut Yields,
    ) {
        let mut has_pen = false;
        let mut has_free_inquiry = false;
        let mut has_heartbeat = false;
        for d in &player.dedications {
            match d.len() {
                19 if d == "pen_brush_and_voice" => has_pen = true,
                12 if d == "free_inquiry" => has_free_inquiry = true,
                18 if d == "heartbeat_of_steam" => has_heartbeat = true,
                _ => {}
            }
        }
        if has_pen {
            let mut active = 0usize;
            for &(district, ref positions) in &city.districts.0 {
                for &position in positions {
                    if self.district_is_active(city, district, position) {
                        active += 1;
                    }
                }
            }
            ys.culture += active as f64;
        }
        if has_free_inquiry {
            let commercial_hub = names.commercial_hub;
            let harbor = names.harbor;
            for &(district, ref positions) in &city.districts.0 {
                let family = self.district_family(district);
                if family != commercial_hub && family != harbor {
                    continue;
                }
                let base_gold = self.rules.districts[&district].yields.gold;
                for &position in positions {
                    if !self.district_is_active(city, district, position) {
                        continue;
                    }
                    let total = self.district_yields(district, position);
                    ys.science += (total.gold - base_gold).max(0.0);
                }
            }
        }
        // Heartbeat of Steam's Golden Age half is
        // `COMMEMORATION_INUDSTRIAL_GA_CAMPUS_MODIFIER`: every Campus grants
        // Production equal to its Science adjacency (the wonder +10% lives with
        // production). It was paying +1 Science per Industrial Zone building,
        // which no row grants. Measured on live run civvis-20260816T132247Z:
        // the host's ledgers read "+10 from Campus" under PRODUCTION in Cumae
        // and "+8 from Campus" in Arretium for the whole Golden Age, the largest
        // persistent gaps of the game.
        if has_heartbeat {
            let campus = names.campus;
            for &(district, ref positions) in &city.districts.0 {
                if self.district_family(district) != campus {
                    continue;
                }
                let base_science = self.rules.districts[&district].yields.science;
                for &position in positions {
                    if !self.district_is_active(city, district, position) {
                        continue;
                    }
                    let total = self.district_yields(district, position);
                    ys.production += (total.science - base_science).max(0.0);
                }
            }
        }
    }

    #[cold]
    #[inline(never)]
    fn add_governor_special_city_yields(
        &self,
        city: &City,
        gov: CityGovernorYieldEffects,
        names: &CityYieldNames,
        ys: &mut Yields,
    ) {
        let specialty_faith = gov.specialty_district_faith;
        if specialty_faith != 0.0 {
            let mut active_specialty_districts = 0usize;
            for &(district, ref positions) in &city.districts.0 {
                if !self.rules.districts[&district].specialty {
                    continue;
                }
                for &position in positions {
                    if self.district_is_active(city, district, position) {
                        active_specialty_districts += 1;
                    }
                }
            }
            ys.faith += specialty_faith * active_specialty_districts as f64;
        }
        let power_plant_prod = gov.power_plant_production;
        if power_plant_prod != 0.0 {
            let coal_pp = names.coal_power_plant;
            let oil_pp = names.oil_power_plant;
            let nuclear_pp = names.nuclear_power_plant;
            if city.buildings.iter().any(|building| {
                (*building == coal_pp || *building == oil_pp || *building == nuclear_pp)
                    && !city.pillaged_buildings.contains(building)
                    && self.building_district_is_active(city, building)
            }) {
                ys.production += power_plant_prod;
            }
        }
        let renewable_gold = gov.renewable_gold;
        if renewable_gold != 0.0
            && self.city_has_active_building_family(city, names.hydroelectric_dam)
        {
            ys.gold += renewable_gold;
        }
    }

    #[cold]
    #[inline(never)]
    fn add_government_building_yields(
        &self,
        city: &City,
        names: &CityYieldNames,
        per_building: Yields,
        ys: &mut Yields,
    ) {
        let gov_plaza = names.government_plaza;
        let dip_quarter = names.diplomatic_quarter;
        let government_buildings = city
            .buildings
            .iter()
            .filter(|building| {
                self.rules.buildings[building]
                    .district
                    .is_some_and(|district| {
                        let family = self.district_family(district);
                        family == gov_plaza || family == dip_quarter
                    })
                    && !city.pillaged_buildings.contains(*building)
                    && self.building_district_is_active(city, building)
            })
            .count();
        for _ in 0..government_buildings {
            ys.add(per_building);
        }
    }

    /// What a government of the league's rules pays a city for its districts
    /// and buildings, flat.
    #[cold]
    #[inline(never)]
    fn add_government_holding_yields(
        &self,
        city: &City,
        eff: &crate::rules::GovEffects,
        ys: &mut Yields,
    ) {
        for district in [
            crate::name!("government_plaza"),
            crate::name!("diplomatic_quarter"),
        ] {
            if self.city_has_active_district_family(city, district) {
                ys.add(eff.government_district_yields);
            }
        }
        if eff.monument_yields != Yields::default()
            && self.city_has_active_building_family(city, crate::name!("monument"))
            && self.city_specialty_district_count(city) > 0
        {
            ys.add(eff.monument_yields);
        }
        if eff.renaissance_walls_culture != 0.0
            && self.city_has_active_building_family(city, crate::name!("renaissance_walls"))
        {
            ys.culture += eff.renaissance_walls_culture;
        }
    }

    /// ... and in percent, for its districts and its Amenities.
    #[cold]
    #[inline(never)]
    fn add_government_holding_pct(
        &self,
        city: &City,
        eff: &crate::rules::GovEffects,
        names: &CityYieldNames,
        pct: &mut Yields,
    ) {
        if self.city_has_active_district_family(city, names.campus) {
            pct.science += eff.campus_science_pct;
        }
        if self.city_has_active_district_family(city, names.commercial_hub) {
            pct.gold += eff.commercial_hub_gold_pct;
        }
        if eff.euphoric_yield_pct != 0.0 && self.city_amenity_surplus(city) >= EUPHORIC_AMENITIES {
            pct.gold += eff.euphoric_yield_pct;
            pct.culture += eff.euphoric_yield_pct;
            pct.faith += eff.euphoric_yield_pct;
        }
    }

    #[cold]
    #[inline(never)]
    fn add_slow_policy_yield_pct(
        &self,
        city: &City,
        names: &CityYieldNames,
        trace_policy_reads: bool,
        pct: &mut Yields,
    ) {
        pct.science += self.policy_effect(city.owner, names.city_science_pct);
        pct.culture += self.policy_effect(city.owner, names.city_culture_pct);
        if city.original_owner != city.owner {
            pct.production += self.policy_effect(city.owner, names.conquered_city_production_pct);
        }
        // Monasticism
        if !city.districts.is_empty() {
            if trace_policy_reads {
                if self.city_has_active_district_family(city, names.holy_site) {
                    pct.science += self.policy_effect(city.owner, names.holy_site_city_science_pct);
                }
            } else {
                let monasticism = self.policy_effect(city.owner, names.holy_site_city_science_pct);
                if monasticism != 0.0 && self.city_has_active_district_family(city, names.holy_site)
                {
                    pct.science += monasticism;
                }
            }
        }
        // Robber Barons
        if !city.buildings.is_empty() {
            if trace_policy_reads {
                if self.city_has_active_building_family(city, names.stock_exchange) {
                    pct.gold += self.policy_effect(city.owner, names.stock_exchange_city_gold_pct);
                }
                if self.city_has_active_building_family(city, names.factory) {
                    pct.production +=
                        self.policy_effect(city.owner, names.factory_city_production_pct);
                }
            } else {
                let stock_exchange_gold =
                    self.policy_effect(city.owner, names.stock_exchange_city_gold_pct);
                if stock_exchange_gold != 0.0
                    && self.city_has_active_building_family(city, names.stock_exchange)
                {
                    pct.gold += stock_exchange_gold;
                }
                let factory_prod =
                    self.policy_effect(city.owner, names.factory_city_production_pct);
                if factory_prod != 0.0 && self.city_has_active_building_family(city, names.factory)
                {
                    pct.production += factory_prod;
                }
            }
        }
    }

    #[cold]
    #[inline(never)]
    fn add_city_local_wonder_pct(&self, city: &City, tables: &WorkedYieldTables, pct: &mut Yields) {
        let mut local_prod = 0.0;
        let mut local_sci = 0.0;
        let mut local_cul = 0.0;
        let mut local_faith = 0.0;
        for (&wonder, _) in city.working_wonders() {
            if let Some(row) = tables.wonder_local_pct_of(wonder) {
                local_prod += row[0];
                local_sci += row[1];
                local_cul += row[2];
                local_faith += row[3];
            }
        }
        pct.production += local_prod;
        pct.science += local_sci;
        pct.culture += local_cul;
        pct.faith += local_faith;
    }

    #[cold]
    #[inline(never)]
    fn add_empire_wonder_city_pct(
        &self,
        city: &City,
        player: &Player,
        names: &CityYieldNames,
        foreign_continent: &mut Option<bool>,
        pct: &mut Yields,
    ) {
        if !player.governor_roster.is_empty()
            && self.city_has_established_governor(city.owner, city.id)
        {
            let abroad =
                self.empire_wonder_effect(city.owner, names.governor_foreign_continent_yields_pct);
            if abroad != 0.0
                && *foreign_continent
                    .get_or_insert_with(|| self.on_foreign_continent(city.owner, city.pos))
            {
                pct.production += abroad;
                pct.gold += abroad;
                pct.faith += abroad;
            }
        }
        let mut science_pct = self.empire_wonder_effect(city.owner, names.empire_science_pct);
        let mut production_pct = self.empire_wonder_effect(city.owner, names.empire_production_pct);
        if science_pct != 0.0 || production_pct != 0.0 {
            // `AMUNDSEN_SNOW_*`: doubled in a city with Snow plots about it,
            // wherever the station stands. Snow Hills count. The row asks for
            // five, but `REQUIREMENT_CITY_HAS_X_TERRAIN_TYPE` starts its count
            // at one, so four are enough.
            let required = self.rules.wonders[names.amundsen_scott_research_station]
                .effects
                .get_name(names.snow_condition_double)
                .unwrap_or(0.0) as usize;
            if required > 0
                && self.held_plots_about(city, |tile| tile.terrain == names.snow) + 1 >= required
            {
                science_pct *= 2.0;
                production_pct *= 2.0;
            }
        }
        pct.science += science_pct;
        pct.production += production_pct;
    }

    #[cold]
    #[inline(never)]
    fn add_warlords_throne_pct(&self, city: &City, names: &CityYieldNames, pct: &mut Yields) {
        let capture_pct = self
            .cities
            .values()
            .filter(|source| source.owner == city.owner)
            .map(|source| self.city_building_effect(source, names.capture_city_production_pct))
            .sum::<f64>();
        pct.production += capture_pct;
    }

    #[cold]
    #[inline(never)]
    fn add_foreign_policy_pct_slow(
        &self,
        city: &City,
        names: &CityYieldNames,
        trace_policy_reads: bool,
        foreign_continent: &mut Option<bool>,
        pct: &mut Yields,
    ) {
        if trace_policy_reads {
            if *foreign_continent.get_or_insert_with(|| self.is_colony_ground(city.owner, city.pos))
            {
                pct.gold += self.policy_effect(city.owner, names.foreign_continent_gold_pct);
                pct.production +=
                    self.policy_effect(city.owner, names.foreign_continent_production_pct);
            }
        } else {
            let fg = self.policy_effect(city.owner, names.foreign_continent_gold_pct);
            let fp_v = self.policy_effect(city.owner, names.foreign_continent_production_pct);
            if (fg != 0.0 || fp_v != 0.0)
                && *foreign_continent
                    .get_or_insert_with(|| self.is_colony_ground(city.owner, city.pos))
            {
                pct.gold += fg;
                pct.production += fp_v;
            }
        }
    }

    #[cold]
    #[inline(never)]
    fn add_cs_bonus_yield_pct(
        &self,
        city: &City,
        tables: &WorkedYieldTables,
        names: &CityYieldNames,
        cs_mask: u16,
        pct: &mut Yields,
    ) {
        if (cs_mask & CS_BONUS_GENEVA) != 0 && !self.at_war_with_a_major(city.owner) {
            pct.science += 15.0;
        }
        if (cs_mask & CS_BONUS_TARUGA) != 0 {
            // +5% Science per *different* improved Strategic resource the
            // city has, so two Iron mines are one resource, not two. Any
            // improvement will do, as for Hattusa
            // (`REQUIREMENT_CITY_HAS_RESOURCE_TYPE_IMPROVED`), on a resource its
            // player can see.
            let mut seen = SmallList::<Name, 8>::new(names.mine);
            let map_tiles = self.map.tiles.values().as_slice();
            let res_classes = &tables.resource_class;
            for &position in &city.owned_tiles {
                let Some(idx) = self.map.tiles.index_of(position) else {
                    continue;
                };
                let tile = &map_tiles[idx];
                if tile.improvement.is_none() || tile.pillaged {
                    continue;
                }
                let Some(resource) = tile.resource else {
                    continue;
                };
                if res_classes
                    .get(resource.id() as usize)
                    .copied()
                    .unwrap_or(0)
                    != 3
                {
                    continue;
                }
                if !seen.contains(&resource) && self.resource_visible_to(city.owner, resource) {
                    seen.push(resource);
                }
            }
            pct.science += 5.0 * seen.len() as f64;
        }
    }

    #[cold]
    #[inline(never)]
    fn add_ongoing_project_yields(&self, city: &City, project: Name, ys: &mut Yields) {
        if let Some(spec) = self.rules.projects.get(project) {
            if self.project_has_active_district(city, spec) {
                for (kind, percent) in &spec.ongoing_yields {
                    let amount = ys.production * percent / 100.0;
                    match kind.as_str() {
                        "science" => ys.science += amount,
                        "culture" => ys.culture += amount,
                        "gold" => ys.gold += amount,
                        "faith" => ys.faith += amount,
                        "food" => ys.food += amount,
                        "production" => ys.production += amount,
                        _ => {}
                    }
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn city_yields_for_training_with_cs(
        &self,
        cid: u32,
        mut ys: Yields,
        apply_observation: bool,
        training: Option<bool>,
        precomputed_cs_mask: Option<u16>,
        tables: &WorkedYieldTables,
        names: &CityYieldNames,
    ) -> Yields {
        let city = &self.cities[&cid];
        let player = &self.players[city.owner];
        let is_major = player.is_major();
        let (civ_idx, uses_civ6) = if is_major || player.pantheon.is_some() {
            self.player_fast_yield_ctx(city.owner)
                .map_or((None, false), |(_, _, c, _, _, u6)| (c, u6))
        } else {
            (None, false)
        };
        let trace_policy_reads = self.query_memo.policy_reads_on.get();
        let has_policy_effects = !player.policies.is_empty()
            || !player.attached_modifiers.is_empty()
            || trace_policy_reads;
        let fast_policies =
            if has_policy_effects && player.attached_modifiers.is_empty() && !trace_policy_reads {
                let sum = if player.anarchy_turns == 0 {
                    policy_city_yield_effects_sum(tables, &player.policies)
                } else {
                    PolicyCityYieldEffects::default()
                };
                Some(sum)
            } else {
                None
            };
        let has_palace = self.city_has_palace(city);
        if has_palace {
            if !city.ruined.contains(&crate::name!("palace")) {
                ys.add(tables.palace_yields);
            }
            if has_policy_effects {
                if let Some(fp) = fast_policies {
                    ys.gold += fp.capital_gold;
                    ys.faith += fp.capital_faith;
                } else {
                    ys.gold += self.policy_effect(city.owner, names.capital_gold);
                    ys.faith += self.policy_effect(city.owner, names.capital_faith);
                }
            }
        }
        if has_policy_effects {
            if let Some(fp) = fast_policies {
                ys.production += fp.city_production;
            } else {
                ys.production += self.policy_effect(city.owner, names.city_production);
            }
            for &(effect, district, kind) in &tables.policy_district_yields {
                let amount = self.policy_effect(city.owner, effect);
                if amount != 0.0 && self.city_has_active_district_family(city, district) {
                    *kind.of(&mut ys) += amount;
                }
            }
        }
        // A civilization whose signature ability is a flat yield in every city
        // pays it here, once per city, alongside the policy that does the same.
        let mut civ_science_pct = 0.0;
        let mut happy_science = 0.0;
        let mut happy_production = 0.0;
        let mut civ_is_mali = false;
        let mut leader = None;
        if is_major && uses_civ6 {
            if let Some(Some(cy)) = civ_idx.and_then(|idx| tables.civ_city_yields.get(idx)) {
                ys.food += cy.city_food;
                ys.production += cy.city_production;
                ys.gold += cy.city_gold;
                ys.science += cy.city_science;
                ys.culture += cy.city_culture;
                ys.faith += cy.city_faith;
                civ_science_pct = cy.science_pct;
                happy_science = cy.happy_science_pct;
                happy_production = cy.happy_production_pct;
                civ_is_mali = cy.is_mali;
                leader = cy
                    .leader
                    .and_then(|row| self.leader_yields(city.owner, row));
            }
        }
        let cs_mask = match precomputed_cs_mask {
            Some(mask) => mask,
            None => {
                let mut wanted = CS_BONUS_JOHANNESBURG | CS_BONUS_GENEVA | CS_BONUS_TARUGA;
                if !self.routes.is_empty() {
                    wanted |= CS_BONUS_SINGAPORE
                        | CS_BONUS_CHINGUETTI
                        | CS_BONUS_HUNZA
                        | CS_BONUS_KUMASI
                        | CS_BONUS_VENICE;
                }
                self.city_yield_cs_bonus_mask(city.owner, wanted)
            }
        };
        if (cs_mask & CS_BONUS_JOHANNESBURG) != 0 {
            self.add_johannesburg_production(city, names, &mut ys);
        }
        if (cs_mask & CS_BONUS_SINGAPORE) != 0 {
            self.add_singapore_production(cid, city, &mut ys);
        }
        // Public Transport pays per Neighborhood, not once per city, and its
        // Food and Production are banded by that district's own tile Appeal:
        // PUBLICTRANSPORT_NEIGHBORHOOD_GOLD is unconditional, the Charming
        // rows need PLOT_IS_APPEAL_BETWEEN MinimumAppeal 2, and the
        // Breathtaking rows another at 4, which stack.
        if !city.districts.is_empty()
            && has_policy_effects
            && fast_policies.is_none_or(|fp| fp.has_neighborhood_policy)
        {
            self.add_neighborhood_policy_yields(city, names, fast_policies, &mut ys);
        }
        // Merchant Confederation's Gold per Envoy, an Emergency's Gold per
        // Envoy and Raj's yields per tributary are PLAYER-level income
        // (`MODIFIER_PLAYER_ADJUST_YIELD_CHANGE_PER_USED_INFLUENCE_TOKEN`,
        // `..._PER_TRIBUTARY`), collected on the top bar beside the city sum —
        // never a line of any city's ledger. They used to be paid into the
        // Palace city here; measured on live run civvis-20260816T155856Z the
        // capital read 44 Gold modelled against 17 reported for thirty turns,
        // the whole of it 27 placed Envoys under Merchant Confederation, while
        // the host's own capital ledger carried no such line. They now sit in
        // `player_policy_yields`, read by every consumer of the per-turn
        // figure alongside founder-belief income.
        let (has_outgoing_route, derived_incoming_routes, derived_incoming_foreign_routes, mut iys) =
            if !self.routes.is_empty() {
                self.scan_city_routes_for_yields(cid, city, player, names)
            } else {
                (false, 0.0, 0.0, Yields::default())
            };
        if has_outgoing_route {
            self.add_trade_route_yields(cid, city, &mut ys, Some(cs_mask));
        }
        // A mirrored host can report that a foreign route enters this city
        // while its origin city remains outside our visibility. Such a route
        // cannot be materialized in `self.routes`, so prefer the host's
        // aggregate `(foreign, domestic)` count whenever one is available.
        // Native games leave the observation empty and keep the derived path.
        let (incoming_routes, incoming_foreign_routes) =
            if !self.observed_incoming_route_deltas.is_empty() {
                self.apply_observed_incoming_route_deltas(
                    cid,
                    derived_incoming_routes,
                    derived_incoming_foreign_routes,
                )
            } else {
                (derived_incoming_routes, derived_incoming_foreign_routes)
            };
        if let Some(row) = leader {
            self.add_leader_yields(row, city, &mut ys);
        }
        let est_gov =
            self.city_established_governor_yield_effects(city.owner, city.id, tables, names);
        if incoming_foreign_routes > 0.0 {
            let arrival = self.leader_foreign_arrival(city.owner);
            iys.gold +=
                incoming_foreign_routes * (arrival.gold + city.great_person_foreign_route_gold);
            iys.culture += incoming_foreign_routes * arrival.culture;
            if let Some(gov) = est_gov {
                iys.gold += incoming_foreign_routes * gov.incoming_foreign_trade_gold;
            }
            // World Congress Trade Policy A.
            if !self.active_congress_effects.is_empty()
                && self.congress_effect_active("trade_policy", "A", &city.owner.to_string())
            {
                iys.gold += 4.0 * incoming_foreign_routes;
            }
        }
        ys.add(iys);
        if incoming_routes > 0.0
            && !city.wonders.is_empty()
            && city.wonder_works(&names.university_of_sankore)
        {
            ys.science += incoming_routes
                * self.rules.wonders[names.university_of_sankore]
                    .effects
                    .get_name(names.incoming_route_city_science)
                    .unwrap_or(0.0);
        }
        if !player.is_minor {
            ys.add(self.envoy_yields_with_palace(city.owner, city, has_palace));
        }
        if !city.pressure.is_empty()
            && (!city.buildings.is_empty()
                || !city.wonders.is_empty()
                || !city.districts.is_empty())
        {
            self.add_religion_belief_city_yields(city, tables, names, &mut ys);
        }
        if !city.districts.is_empty()
            && !player.dedications.is_empty()
            && matches!(player.age.as_str(), "golden" | "heroic")
        {
            self.add_golden_dedication_city_yields(city, player, names, &mut ys);
        }
        let eff = self.gov_effects(city.owner);
        ys.production += eff.production_per_pop * city.pop as f64;
        ys.faith += eff.faith_per_pop * city.pop as f64;
        if eff.culture_per_district != 0.0 {
            ys.culture +=
                eff.culture_per_district * self.city_specialty_district_count(city) as f64;
        }
        if let Some(gov) = est_gov {
            // Theocracy and Communism pay for a Governor once established,
            // not from arrival: 79 of 79 live postings, 2026-12-24.
            ys.production += eff.governor_production_per_pop * city.pop as f64;
            ys.faith += eff.governor_faith_per_pop * city.pop as f64;
            ys.science += gov.science_per_pop * city.pop as f64;
            ys.culture += gov.culture_per_pop * city.pop as f64;
            ys.gold += gov.gold_per_pop * city.pop as f64;
            if gov.specialty_district_faith != 0.0
                || gov.power_plant_production != 0.0
                || gov.renewable_gold != 0.0
            {
                self.add_governor_special_city_yields(city, gov, names, &mut ys);
            }
        }
        if city.keepsakes.holy_site_science != 0 {
            // Hildegard of Bingen, Scripture's doubling included.
            ys.science += self.holy_site_faith_adjacency(city);
        }
        if has_palace {
            ys.add(eff.capital_yields);
        }
        if eff.government_building_yields != Yields::default() {
            self.add_government_building_yields(
                city,
                names,
                eff.government_building_yields,
                &mut ys,
            );
        }
        let by_holdings = eff.pays_a_city_by_what_it_holds();
        if by_holdings {
            self.add_government_holding_yields(city, &eff, &mut ys);
        }
        // `CORPORATE_LIBERTARIANISM_COMMERCIAL_HUB_PRODUCTION` and
        // `_ENCAMPMENT_PRODUCTION`: two rows, and a city with both has both.
        let district_production_pct =
            if eff.commercial_encampment_production_pct != 0.0 && !city.districts.is_empty() {
                let holds = [names.commercial_hub, names.encampment]
                    .into_iter()
                    .filter(|family| self.city_has_active_district_family(city, *family));
                eff.commercial_encampment_production_pct * holds.count() as f64
            } else {
                0.0
            };
        // ★★★★ PERCENTAGE MODIFIERS SUM; THEY DO NOT CHAIN.
        let mut pct = Yields::default();
        pct.production += eff.production_pct + district_production_pct;
        pct.science += eff.science_pct;
        pct.gold += eff.gold_pct;
        if by_holdings {
            self.add_government_holding_pct(city, &eff, names, &mut pct);
        }
        if let Some(gov) = est_gov {
            pct.gold += eff.governor_gold_pct;
            pct.science += gov.science_pct;
            pct.culture += gov.culture_pct;
        }
        if let Some(row) = leader {
            self.add_leader_yield_pct(row, city, &mut pct);
        }
        // Dark Age cards buy their strength with an empire-wide penalty.
        if has_policy_effects {
            if let Some(fp) = fast_policies {
                pct.science += fp.city_science_pct;
                pct.culture += fp.city_culture_pct;
                if city.original_owner != city.owner {
                    pct.production += fp.conquered_city_production_pct;
                }
                if !city.districts.is_empty()
                    && fp.holy_site_city_science_pct != 0.0
                    && self.city_has_active_district_family(city, names.holy_site)
                {
                    pct.science += fp.holy_site_city_science_pct;
                }
                if !city.buildings.is_empty() {
                    if fp.stock_exchange_city_gold_pct != 0.0
                        && self.city_has_active_building_family(city, names.stock_exchange)
                    {
                        pct.gold += fp.stock_exchange_city_gold_pct;
                    }
                    if fp.factory_city_production_pct != 0.0
                        && self.city_has_active_building_family(city, names.factory)
                    {
                        pct.production += fp.factory_city_production_pct;
                    }
                }
            } else {
                self.add_slow_policy_yield_pct(city, names, trace_policy_reads, &mut pct);
            }
        }
        let has_any_wonder = self.cities.player_has_any_wonder(city.owner);
        if !city.wonders.is_empty() {
            self.add_city_local_wonder_pct(city, tables, &mut pct);
        }
        let mut foreign_continent: Option<bool> = None;
        if has_any_wonder {
            self.add_empire_wonder_city_pct(city, player, names, &mut foreign_continent, &mut pct);
        }
        if !player.counters.is_empty()
            && player
                .counters
                .get("warlords_throne_until")
                .is_some_and(|until| *until >= self.turn as i64)
        {
            self.add_warlords_throne_pct(city, names, &mut pct);
        }
        if player.counters.has_leader_war() {
            pct.production += self.leader_war_production_pct(city.owner);
        }
        if has_policy_effects {
            let (foreign_gold, foreign_prod) = if let Some(fp) = fast_policies {
                (
                    fp.foreign_continent_gold_pct,
                    fp.foreign_continent_production_pct,
                )
            } else {
                self.add_foreign_policy_pct_slow(
                    city,
                    names,
                    trace_policy_reads,
                    &mut foreign_continent,
                    &mut pct,
                );
                (0.0, 0.0)
            };
            if (foreign_gold != 0.0 || foreign_prod != 0.0)
                && *foreign_continent
                    .get_or_insert_with(|| self.is_colony_ground(city.owner, city.pos))
            {
                pct.gold += foreign_gold;
                pct.production += foreign_prod;
            }
        }
        if !city.products.is_empty()
            || (!self.game_modes.is_empty() && self.game_mode("monopolies"))
        {
            let economic_yields = self.city_resource_industry_effects(city).city_yield_pct;
            pct.add(economic_yields);
        }
        // No age multiplies yields. Gathering Storm's `Modifiers` carry no
        // yield term keyed on PLAYER_HAS_GOLDEN_AGE or a Dark Age beyond the
        // named commemorations (and Suleiman's trait, Tsikhe); the ×1.10 /
        // ×0.95 this line used to apply, and Sky and Stars' ×1.10 in
        // Aerodrome/Spaceport cities (`COMMEMORATION_AERONAUTICAL_GA_*` grants
        // tech boosts, air-unit XP and Aluminum, no yield), were CIVVIS's own.
        let band = (self.amenity_yield_mult(city) - 1.0) * 100.0;
        // Scottish Enlightenment is separate from the ordinary amenity band:
        // its four live modifiers add +5% Science and Production at Happy,
        // then +10% at Ecstatic. Like every other city-yield modifier, these
        // are terms in Civ VI's one additive percentage sum, not a chained
        // multiplier over the ordinary +10% / +20% Happiness bonus.
        pct.science += civ_science_pct;
        if happy_science != 0.0 || happy_production != 0.0 {
            let scottish_happiness = self.scottish_enlightenment_happiness_scale(city);
            pct.science += scottish_happiness * happy_science;
            pct.production += scottish_happiness * happy_production;
        }
        // Ibn Khaldun, `EFFECT_ADJUST_CITY_HAPPINESS_YIELD` on five yields and
        // not on Food: 2% where a city is happy and 4% where it is ecstatic.
        // The host's own band went from 10% to 12% the turn after Mahendraparvata
        // used him (civvis-20261223T060358Z, turn 83). Phanom Rung, founded on
        // turn 88, stayed at 10% and 20%.
        if city.keepsakes.happiness_yield_pct != 0 {
            let khaldun =
                f64::from(city.keepsakes.happiness_yield_pct) * self.happiness_scale(city);
            pct.science += khaldun;
            pct.culture += khaldun;
            pct.faith += khaldun;
            pct.gold += khaldun;
            pct.production += khaldun;
        }
        // Loyalty bands the non-Food yields only. `LoyaltyLevels.YieldChange`
        // (-25% / -50% / -100%) never reaches Food; the level's `GrowthChange`
        // (0.75 / 0.25 / 0) is what a disloyal city pays, and
        // `loyalty_growth_mult` applies it where food becomes citizens. Measured
        // on the host's own per-yield ledgers (runs civvis-20260816T040537Z and
        // T045316Z, 59 city-turns in a loyalty band): "from Disloyal" /
        // "from Wavering Loyalty" appears on culture, faith, gold, production
        // and science every time and on food never — a city in Unrest read
        // "+7 from Worked Tiles", total 7, while the model paid it **0**.
        let band = band + (Self::loyalty_yield_mult(city.loyalty) - 1.0) * 100.0;
        pct.production += band;
        // TRAIT_LESS_UNIT_PRODUCTION is on the city's Production ledger.
        // At t44 of civvis-t11-20261208T215049Z a Settler earned 11 base
        // with -10% Amenities and -30% here, giving 6.6. Colonization
        // then applied to that rate, for 10 progress. The building penalty
        // instead belongs to item_prod_mult and leaves the ledger alone.
        if is_major
            && training.unwrap_or_else(|| {
                matches!(
                    city.queue.first(),
                    Some(Item::Unit { .. } | Item::Formation { .. })
                )
            })
            && (civ_is_mali || (civ_idx.is_none() && self.owns_civ_unique(city.owner, "Mali")))
        {
            pct.production -= 30.0;
        }
        pct.gold += band;
        pct.science += band;
        pct.culture += band;
        pct.faith += band;
        // `MINOR_CIV_PRODUCTION_PENALTY`: a city-state's cities carry -50%
        // Production in the same additive sum.
        if player.is_minor && !player.is_barbarian {
            pct.production -= 50.0;
        }
        if (cs_mask & (CS_BONUS_GENEVA | CS_BONUS_TARUGA)) != 0 {
            self.add_cs_bonus_yield_pct(city, tables, names, cs_mask, &mut pct);
        }
        if has_any_wonder {
            self.add_kilwa_yield_pct(city, &mut pct);
        }
        // The difficulty handicap is one more term of the same sum.
        let handicap = self.handicap_yield_pct(city.owner);
        pct.production += handicap.production;
        pct.gold += handicap.gold;
        pct.science += handicap.science;
        pct.culture += handicap.culture;
        pct.faith += handicap.faith;
        // The one application. A sum below -100 (Unrest on top of a Dark
        // Age card) pays nothing rather than a negative yield.
        let apply = |value: f64, percent: f64| value * (1.0 + percent / 100.0).max(0.0);
        ys.production = apply(ys.production, pct.production);
        // A running district project converts a share of the city's
        // PRODUCTION RATE into its yield every turn — Firaxis
        // `Project_YieldConversions.PercentOfProductionRate` (Commercial Hub
        // Investment 30% Gold; Campus/Theater/Holy Site 15%; Encampment and
        // Harbor 15% Gold) — and the host's own ledger files it as a base
        // line ("+7.7 from Commercial Hub Investment" on 26 Production, Rome,
        // run civvis-20260816T223457Z t112) that the Amenity band then scales
        // with the rest. It used to be paid only at turn processing, so the
        // city's yield read short of the host for every project turn.
        if let Some(Item::Project { project }) = city.queue.first() {
            self.add_ongoing_project_yields(city, *project, &mut ys);
        }
        ys.food = apply(ys.food, pct.food);
        ys.gold = apply(ys.gold, pct.gold);
        ys.faith = apply(ys.faith, pct.faith);
        if let Some(row) = leader {
            let share = self.faith_to_science_and_culture(row, city, ys.faith);
            ys.science += share;
            ys.culture += share;
        }
        ys.science = apply(ys.science, pct.science);
        ys.culture = apply(ys.culture, pct.culture);
        if apply_observation && !self.observed_city_yield_adjustments.is_empty() {
            if let Some(adjustment) = self.observed_city_yield_adjustments.get(&cid) {
                ys.add(*adjustment);
            }
        }
        ys
    }

    pub(super) fn can_establish_industry(&self, pid: usize, pos: Pos) -> bool {
        if !self.game_mode("monopolies") {
            return false;
        }
        let Some(tile) = self.map.get(pos) else {
            return false;
        };
        let Some(city_id) = tile.owner_city else {
            return false;
        };
        let city = &self.cities[&city_id];
        let Some(resource) = tile.resource.as_deref() else {
            return false;
        };
        let Some(spec) = self.rules.resources.get(resource) else {
            return false;
        };
        if city.owner != pid
            || spec.class != "luxury"
            || !self.rules.improvements["industry"]
                .resources
                .iter()
                .any(|candidate| candidate == resource)
            || self.rules.is_water(tile)
            || !self.players[pid].techs.contains(&crate::name!("currency"))
            || tile.improvement.as_deref() != Some(spec.improvement.as_str())
            || tile.pillaged
            || tile.flooded
            || tile.submerged
            || tile.district.is_some()
            || tile.is_a_building_site()
            || tile.wonder.is_some()
            || self.city_at(pos).is_some()
            || self.city_economic_improvement(city).is_some()
            || self.empire_has_economic_improvement(pid, resource)
        {
            return false;
        }
        // Both qualifying copies must be connected, and the Builder replaces
        // the existing resource improvement with the Industry.
        self.controlled_resource_count(pid, resource) >= 2
    }

    pub(super) fn builder_may_improve_territory(&self, pid: usize, territory_owner: usize) -> bool {
        territory_owner == pid
            || (self
                .players
                .get(territory_owner)
                .is_some_and(|owner| owner.is_city_state())
                && self.suzerain_of(territory_owner) == Some(pid))
    }

    /// Whether a tile carries one of the map's natural wonders. Districts,
    /// world wonders and city sites all have to leave those tiles alone, and
    /// so does every Builder improvement bar the National Park.
    pub fn tile_is_natural_wonder(&self, tile: &crate::world::Tile) -> bool {
        tile.feature.is_some_and(|feature| {
            self.rules
                .features
                .get_interned(feature)
                .is_some_and(|spec| spec.natural_wonder)
        })
    }

    pub fn valid_improvements(&self, pid: usize, pos: Pos) -> Vec<Name> {
        self.valid_improvements_where(pid, pos, |_, _| true)
    }

    /// [`Game::valid_improvements`] ∩ `only`, in the same (sorted) order,
    /// without deciding the improvements outside `only`: each one is a
    /// separate set of pure reads of this tile and the empire, so skipping
    /// it changes nothing about the rest. A unit with a build list of one or
    /// two scans the whole map for a job (`special_improver_step`), and
    /// deciding every improvement in the ruleset on every tile to keep one
    /// was most of that scan.
    pub fn valid_improvements_among(
        &self,
        pid: usize,
        pos: Pos,
        only: Option<&[Name]>,
    ) -> Vec<Name> {
        self.valid_improvements_where(pid, pos, |name, _| {
            only.is_none_or(|only| only.contains(&name))
        })
    }

    /// The [`Game::valid_improvements`] a Builder makes (`builder_buildable`),
    /// in the same order, without deciding the rest: see
    /// [`Game::valid_improvements_among`].
    ///
    /// ★ Every Builder job scan asked for the whole list and then dropped
    /// what no Builder makes. One of those is the National Park, and deciding
    /// it walks the park rhombi around the tile (`national_park_site_at`) on
    /// every tile of every empire past Conservation: 0.46% of a gene-screen
    /// game, for an answer each caller threw away.
    pub fn valid_builder_improvements(&self, pid: usize, pos: Pos) -> Vec<Name> {
        let mut out = Vec::new();
        self.valid_improvements_visit_inner(pid, pos, true, None, &mut |name| {
            out.push(name);
            true
        });
        debug_assert!(out.windows(2).all(|w| w[0] <= w[1]));
        out
    }

    /// Whether [`Game::valid_builder_improvements`] would offer at least one
    /// improvement on `pos`, stopping at the first match without allocating.
    pub fn has_valid_builder_improvement(&self, pid: usize, pos: Pos) -> bool {
        let mut found = false;
        self.valid_improvements_visit_inner(pid, pos, true, None, &mut |_| {
            found = true;
            false
        });
        found
    }

    fn fill_builder_improvement_candidates(
        &self,
        pid: usize,
        water: bool,
        unlock_bits: Option<(u128, u128)>,
        tables: &WorkedYieldTables,
        mut push: impl FnMut(Name, usize),
    ) {
        let industry = crate::name!("industry");
        let park = crate::name!("national_park");
        let has_monopolies = self.game_mode("monopolies");
        let can_cs = self.player_can_have_cs_bonus(pid);
        let source = if water {
            &tables.builder_water_improvements
        } else {
            &tables.builder_land_improvements
        };
        for &(name, spec_idx) in source {
            if name == industry {
                if has_monopolies {
                    push(name, spec_idx);
                }
                continue;
            }
            if name == park {
                push(name, spec_idx);
                continue;
            }
            let spec = self.rules.improvements.value_at(spec_idx).unwrap();
            if !self.unlocked_with_bits(pid, unlock_bits, &spec.tech, &spec.civic) {
                continue;
            }
            if spec.unique_to.as_deref().is_some_and(|owner| {
                !self.owns_civ_unique(pid, owner)
                    && (!can_cs || !self.grants_city_state_unique_bonus(pid, owner))
            }) {
                continue;
            }
            if tables.improvement_has_replacement[spec_idx]
                && tables
                    .improvement_replacements
                    .iter()
                    .any(|(target_idx, owner)| {
                        *target_idx == spec_idx && self.owns_civ_unique(pid, owner)
                    })
            {
                continue;
            }
            push(name, spec_idx);
        }
    }

    fn builder_cands_tls_key(
        &self,
        pid: usize,
        water: bool,
        unlock_bits: Option<(u128, u128)>,
    ) -> Option<BuilderCandsTlsKey> {
        let (tech_bits, civic_bits) = unlock_bits?;
        let player = self.players.get(pid)?;
        if !player.attached_modifiers.is_empty() {
            return None;
        }
        const MUL: u64 = 0x9E37_79B9_7F4A_7C15;
        let mix_str = |h: &mut u64, s: &str| {
            let mut sh = 0xcbf2_9ce4_8422_2325u64 ^ (s.len() as u64);
            for &b in s.as_bytes() {
                sh = (sh ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
            }
            *h = (*h ^ sh).wrapping_mul(MUL);
        };
        let has_monopolies = self.game_mode("monopolies");
        let can_cs = self.player_can_have_cs_bonus(pid);
        let uses_civ6 = self.uses_civ6_content(pid);
        let mut civ_sig = u64::from(player.is_minor)
            | (u64::from(player.is_barbarian) << 1)
            | (u64::from(has_monopolies) << 2)
            | (u64::from(can_cs) << 3)
            | (u64::from(uses_civ6) << 4)
            | (u64::from(water) << 5);
        mix_str(&mut civ_sig, player.civ.as_str());
        let mut cs_sig = 0u64;
        if can_cs {
            let has_alliances = !player.alliances.is_empty();
            let mut economic_partner: Option<Option<usize>> = None;
            for minor in &self.players {
                if !minor.is_minor || !minor.alive || minor.is_barbarian {
                    continue;
                }
                if !has_alliances && self.envoys_at(pid, minor.id) < 3 {
                    continue;
                }
                let suz = self.suzerain_of(minor.id);
                let matched = if suz == Some(pid) {
                    true
                } else if has_alliances && suz.is_some() {
                    let partner = *economic_partner
                        .get_or_insert_with(|| self.alliance_partner(pid, "economic", 3));
                    partner.is_some() && suz == partner
                } else {
                    false
                };
                if matched {
                    mix_str(&mut cs_sig, minor.civ.as_str());
                }
            }
            if cs_sig != 0 && !self.active_congress_effects.is_empty() {
                for eff in &self.active_congress_effects {
                    if eff.expires > self.turn
                        && eff.resolution == "sovereignty"
                        && eff.outcome == "B"
                    {
                        mix_str(&mut cs_sig, eff.target.as_str());
                    }
                }
            }
        }
        Some(BuilderCandsTlsKey {
            rules_ptr: std::sync::Arc::as_ptr(&self.rules) as usize,
            tech_bits,
            civic_bits,
            civ_sig,
            cs_sig,
        })
    }

    /// Pre-filtered builder-buildable improvements unlocked and available to
    /// `pid` for `water` or land plots, cached across tile scans within a
    /// `QueryMemo` and across passes in a 16-slot MRU TLS ring.
    fn builder_improvement_candidates_memo(
        &self,
        pid: usize,
        water: bool,
        unlock_bits: Option<(u128, u128)>,
        tables: &WorkedYieldTables,
    ) -> Option<std::sync::Arc<Vec<(Name, usize)>>> {
        let has_memo = {
            let guard = self.query_memo.builder_candidates.borrow();
            match guard.as_ref() {
                Some(memo) => {
                    if let Some(cached) = memo.get(&(pid, water)) {
                        return Some(std::sync::Arc::clone(cached));
                    }
                    true
                }
                None => false,
            }
        };
        self.builder_improvement_candidates_memo_slow(pid, water, unlock_bits, tables, has_memo)
    }

    #[cold]
    #[inline(never)]
    fn builder_improvement_candidates_memo_slow(
        &self,
        pid: usize,
        water: bool,
        unlock_bits: Option<(u128, u128)>,
        tables: &WorkedYieldTables,
        has_memo: bool,
    ) -> Option<std::sync::Arc<Vec<(Name, usize)>>> {
        let tls_key = self.builder_cands_tls_key(pid, water, unlock_bits);
        if let Some(key) = tls_key {
            let set_idx = builder_cands_set_index(&key);
            let hit = BUILDER_CANDS_TLS.with(|cell| {
                let mut sets = cell.borrow_mut();
                let set = &mut sets[set_idx];
                for (w, slot) in set.ways.iter().enumerate() {
                    if let Some(e) = slot {
                        if e.key == key && e.rules_weak.strong_count() > 0 {
                            set.mru = w as u8;
                            return Some(std::sync::Arc::clone(&e.cands));
                        }
                    }
                }
                None
            });
            if let Some(cached) = hit {
                if builder_cands_audit_enabled() {
                    let mut fresh = Vec::new();
                    self.fill_builder_improvement_candidates(
                        pid,
                        water,
                        unlock_bits,
                        tables,
                        |n, idx| fresh.push((n, idx)),
                    );
                    assert_eq!(
                        cached.as_slice(),
                        fresh.as_slice(),
                        "builder_improvement_candidates TLS mismatch for pid={pid} water={water}"
                    );
                }
                if has_memo {
                    if let Some(memo) = self.query_memo.builder_candidates.borrow_mut().as_mut() {
                        memo.insert((pid, water), std::sync::Arc::clone(&cached));
                    }
                }
                return Some(cached);
            }
        }
        if !has_memo && tls_key.is_none() {
            return None;
        }
        let mut list = Vec::new();
        self.fill_builder_improvement_candidates(pid, water, unlock_bits, tables, |n, idx| {
            list.push((n, idx));
        });
        let built = std::sync::Arc::new(list);
        if let Some(key) = tls_key {
            let set_idx = builder_cands_set_index(&key);
            let rules_weak = std::sync::Arc::downgrade(&self.rules);
            BUILDER_CANDS_TLS.with(|cell| {
                let mut sets = cell.borrow_mut();
                let set = &mut sets[set_idx];
                let victim = usize::from(set.mru ^ 1);
                set.ways[victim] = Some(BuilderCandsTlsEntry {
                    key,
                    rules_weak,
                    cands: std::sync::Arc::clone(&built),
                });
                set.mru = victim as u8;
            });
        }
        if has_memo {
            if let Some(memo) = self.query_memo.builder_candidates.borrow_mut().as_mut() {
                memo.insert((pid, water), std::sync::Arc::clone(&built));
            }
        }
        Some(built)
    }

    /// [`Game::valid_improvements`] limited to the improvements `keep`
    /// accepts, in the same order, deciding no other. `keep` is handed each
    /// improvement's spec as the ruleset holds it (`None` for a name the
    /// ruleset does not list), so a test of the spec costs no lookup.
    pub(super) fn valid_improvements_where(
        &self,
        pid: usize,
        pos: Pos,
        keep: impl Fn(Name, Option<&crate::rules::ImprovementSpec>) -> bool,
    ) -> Vec<Name> {
        let mut out = Vec::new();
        self.valid_improvements_visit_inner(pid, pos, false, Some(&keep), &mut |name| {
            out.push(name);
            true
        });
        debug_assert!(out.windows(2).all(|w| w[0] <= w[1]));
        out
    }

    /// `BuildInLine` and `BuildOnFrontier`: "Must be built in a line along the
    /// borders of your empire." In 57 live games of China 276 of 280 segments
    /// touched land that was not their owner's when first seen, none ever had
    /// more than two others beside it, and those two never touched each other.
    fn wall_may_stand(&self, pid: usize, pos: Pos) -> bool {
        let beside_walls = |at: Pos| -> Vec<Pos> {
            self.nbrs(at)
                .into_iter()
                .filter(|next| {
                    self.map
                        .get(*next)
                        .is_some_and(|tile| tile.improvement == Some(crate::name!("great_wall")))
                })
                .collect()
        };
        let walls = beside_walls(pos);
        walls.len() <= 2
            && walls.iter().all(|wall| beside_walls(*wall).len() < 2)
            && !(walls.len() == 2 && self.wdist(walls[0], walls[1]) == 1)
            && self
                .nbrs(pos)
                .into_iter()
                .any(|next| self.tile_owner(next) != Some(pid))
    }

    #[inline(never)]
    fn valid_improvements_visit_inner(
        &self,
        pid: usize,
        pos: Pos,
        builder_prefiltered: bool,
        keep: Option<ImprovementFilter<'_>>,
        on_valid: &mut dyn FnMut(Name) -> bool,
    ) {
        // Ground the host engine has already refused to improve. Empty unless CIVVIS
        // is driving one; see `blocked_improvement_sites`. Gated here because this is
        // the single chokepoint every improvement decision passes through, so one
        // check routes the planner around the tile everywhere at once.
        if !self.blocked_improvement_sites.is_empty()
            && self.blocked_improvement_sites.contains(&pos)
        {
            return;
        }
        // A Great Person is standing there. The host will not let a builder end
        // its move on that plot, so an improvement it "could" build there is one
        // it walks toward forever; see `great_person_plots`.
        if !self.great_person_plots.is_empty() && self.great_person_plots.contains_key(&pos) {
            return;
        }
        let Some(pos_index) = self.map.tiles.index_of(pos) else {
            return;
        };
        let map_tiles = self.map.tiles.values().as_slice();
        let t = &map_tiles[pos_index];
        let names = CityYieldNames::get();
        let park = names.national_park;
        if t.flooded
            || t.district.is_some()
            || t.is_a_building_site()
            || t.wonder.is_some()
            || t.improvement == Some(park)
            || self.city_id_at_index(pos_index).is_some()
        {
            return;
        }
        // A natural wonder is permanent terrain in Civ VI: nothing a Builder
        // can do removes or covers one. Without this the map quietly loses
        // wonders as the game runs, because a Farm sites itself on the
        // Pantanal's grassland or Uluru's desert like any other tile and
        // clears the feature on the way in.
        let tables = worked_yield_tables(&self.rules);
        if builder_prefiltered
            && !tables.park_builder_buildable
            && t.improvement.is_some()
            && t.resource.is_none()
        {
            return;
        }
        let keep_matches = |name: Name, spec: Option<&crate::rules::ImprovementSpec>| match keep {
            Some(f) => f(name, spec),
            None => spec.is_some_and(|spec| spec.builder_buildable),
        };
        let natural_wonder = tables.is_natural_wonder(t.feature);
        let refused = (!self.blocked_improvements.is_empty())
            .then(|| self.blocked_improvements.get(&pos))
            .flatten();
        let host_refused = |name: &Name| refused.is_some_and(|names| names.contains(name));
        if !natural_wonder
            && t.resource
                .is_some_and(|r| r == names.antiquity_site || r == names.shipwreck)
        {
            if let Some(excavation) = self.valid_excavation(pid, pos) {
                let excavation = Name::new(&excavation);
                if !host_refused(&excavation)
                    && keep_matches(excavation, self.rules.improvements.get_interned(excavation))
                {
                    let _ = on_valid(excavation);
                }
                return;
            }
        }
        // A remembered or disposable planning tile can outlive its city.
        // Without the city, ownership is unknown and no Builder permission
        // can be inferred from the stale handle.
        let (oc, territory_owner) = match t.owner_city {
            Some(oc) => {
                let Some(owner) = self.cities.owner_of(oc) else {
                    return;
                };
                (Some(oc), Some(owner))
            }
            None => (None, None),
        };
        let unlock_bits = self.player_tech_civic_bits(pid);
        let visible_resource = t.resource.filter(|&resource| {
            self.rules
                .resources
                .get_interned(resource)
                .is_some_and(|spec| {
                    self.unlocked_with_bits(pid, unlock_bits, &spec.tech, &spec.civic)
                })
        });
        let visible_resource_str = visible_resource.map(Name::as_str);
        let visible_resource_stock =
            visible_resource.map(|resource| self.rules.resources[resource].improvement.as_str());
        let water = (tables.terrain_flag(t.terrain) & WYT_T_WATER) != 0;
        // Whether a strategic deposit here would be connected by a candidate
        // and is not by whatever stands on it now: the one replacement the
        // agent can carry out (`improvement_replacement_started`).
        //
        // ★ Two of its three terms are the tile's, not the candidate's: that
        // the deposit is strategic, and that what stands on it does not
        // connect it. They were asked again for every improvement in the
        // ruleset, the second through a lookup of the standing improvement by
        // name each time. Both are settled once here, and only where an
        // improvement stands, which is the only place the loop asks. The
        // candidate's own term reads the spec the loop already holds; looking
        // the candidate up by its name found that same spec.
        let replaceable_deposit = t.improvement.and_then(|current| {
            let resource = visible_resource?;
            let deposit = &self.rules.resources[resource];
            let resource_str = resource.as_str();
            let connected_by_current = deposit.improvement == current.as_str()
                || self
                    .rules
                    .improvements
                    .get_interned(current)
                    .is_some_and(|spec| spec.resources.iter().any(|r| r == resource_str));
            (deposit.class == "strategic" && !connected_by_current)
                .then_some((resource_str, deposit.improvement.as_str()))
        });
        let connects_strategic = |candidate: &str, spec: &crate::rules::ImprovementSpec| {
            replaceable_deposit.is_some_and(|(resource, deposit_improvement)| {
                deposit_improvement == candidate || spec.resources.iter().any(|r| r == resource)
            })
        };
        // Only a park may enclose a natural wonder. On improved ground
        // ordinary work requires a new strategic connection. The two
        // special operations have their own site tests and precede that
        // restriction, so keep them in the same order as the rules table.
        let industry = names.industry;
        let special_site = |name| {
            if name == park {
                self.tree_effect(pid, names.national_parks) > 0.0
                    && self.national_park_site_at(pid, pos).is_some()
            } else {
                name == industry && !natural_wonder && self.can_establish_industry(pid, pos)
            }
        };
        if natural_wonder || (t.improvement.is_some() && replaceable_deposit.is_none()) {
            if builder_prefiltered
                && !tables.park_builder_buildable
                && (natural_wonder || self.game_modes.is_empty() || !self.game_mode("monopolies"))
            {
                return;
            }
            for name in [industry, park] {
                if let Some(spec) = self.rules.improvements.get_interned(name) {
                    if keep_matches(name, Some(spec))
                        && !host_refused(&name)
                        && special_site(name)
                        && !on_valid(name)
                    {
                        return;
                    }
                }
            }
            return;
        }
        // Hoist tile-invariant territory, neighbor-index, and appeal state once
        // outside the ruleset scan so non-matching improvements bail immediately.
        let (may_improve_territory, foreign_hostile_or_self) = match territory_owner {
            Some(owner) if owner == pid => (Some(true), true),
            Some(owner) => (
                Some(self.builder_may_improve_territory(pid, owner)),
                self.is_at_war(pid, owner),
            ),
            None => (None, true),
        };
        let blocked_outside_site = territory_owner.is_none()
            && !self.blocked_city_sites.is_empty()
            && self.blocked_city_sites.contains(&pos);
        if may_improve_territory == Some(false) && foreign_hostile_or_self {
            return;
        }
        let can_cs = self.player_can_have_cs_bonus(pid);
        let adj_cached = self.map.cached_neighbor_indices();
        let mut fallback_nbrs = None;
        macro_rules! nbrs {
            () => {
                match adj_cached {
                    Some(a) => a[pos_index].as_slice(),
                    None => fallback_nbrs
                        .get_or_insert_with(|| self.map.neighbor_indices(pos_index))
                        .as_slice(),
                }
            };
        }
        let mut cached_appeal: Option<i32> = None;
        let fishery_name = names.fishery;
        let city_park_name = names.city_park;
        let seaside_resort_name = names.seaside_resort;
        let volcanic_soil_name = names.volcanic_soil;
        let farm_name = names.farm;
        let archaeological_dig_name = names.archaeological_dig;
        let shipwreck_excavation_name = names.shipwreck_excavation;
        let player = &self.players[pid];
        // Whether another Artifact has a slot anywhere in the empire — an
        // empire-wide Great Work assignment, so it is asked once for this
        // tile rather than once per excavation improvement on it.
        let mut artifact_home: Option<bool> = None;
        let prefiltered_memo = if builder_prefiltered {
            self.builder_improvement_candidates_memo(pid, water, unlock_bits, tables)
        } else {
            None
        };
        let candidates_prefiltered = prefiltered_memo.is_some();
        let candidates: &[(Name, usize)] = if let Some(ref list) = prefiltered_memo {
            list.as_slice()
        } else if builder_prefiltered {
            if water {
                &tables.builder_water_improvements
            } else {
                &tables.builder_land_improvements
            }
        } else if water {
            &tables.water_improvements
        } else {
            &tables.land_improvements
        };
        {
            for &(name, spec_idx) in candidates {
                let spec = self.rules.improvements.value_at(spec_idx).unwrap();
                if (!builder_prefiltered && !keep_matches(name, Some(spec))) || host_refused(&name)
                {
                    continue;
                }
                if name == industry || name == park {
                    if special_site(name) && !on_valid(name) {
                        return;
                    }
                    continue;
                }
                // Territory and resource-only gates are pure disqualifiers that
                // eliminate most non-matching improvements before terrain/feature,
                // unlock, or neighbor scans.
                if spec.requires_foreign_territory {
                    if foreign_hostile_or_self
                        || (spec.requires_open_borders
                            && territory_owner
                                .is_none_or(|owner| !self.has_open_borders(pid, owner)))
                    {
                        continue;
                    }
                } else if let Some(allowed) = may_improve_territory {
                    if !allowed {
                        continue;
                    }
                } else if !spec.can_build_outside_territory || blocked_outside_site {
                    continue;
                }
                match (visible_resource_str, visible_resource_stock) {
                    (Some(resource), Some(stock_improvement)) => {
                        if stock_improvement != name.as_str()
                            && !spec.resources.iter().any(|candidate| candidate == resource)
                        {
                            continue;
                        }
                    }
                    (None, _) if spec.resource_only => continue,
                    // An undiscovered deposit cannot veto an otherwise legal
                    // improvement: the player's observed board has no resource
                    // here and must agree with execution until it is revealed.
                    _ => {}
                }
                // A Builder works on bare ground. The host refuses to build over
                // another improvement: across 101 live logs (2026-11-10), 98 such
                // orders failed and 7 worked. Removing one first is a separate
                // operation, which the agent performs only for a strategic deposit.
                if t.improvement.is_some() && !connects_strategic(name.as_str(), spec) {
                    continue;
                }
                if (name == fishery_name || name == city_park_name)
                    && oc.is_none_or(|city| self.governor_effect(pid, city, name) <= 0.0)
                {
                    continue;
                }
                // Every disqualifier below is a pure read of this tile, this
                // improvement and the empire, so the order they are asked in
                // cannot change the answer, only the work. The tile-local siting
                // tests refuse most (tile, improvement) pairs outright and run
                // first; the empire lookups (the unlock state, the city-state
                // unique-bonus walk) and the six-neighbour scans run only for a
                // pair that could stand here at all. Before this staging the
                // neighbour scans ran for every improvement on every tile, and
                // `grants_city_state_unique_bonus` for every unique improvement
                // on every tile a Builder considered.
                let seaside_volcanic =
                    name == seaside_resort_name && t.feature == Some(volcanic_soil_name);
                // Civ 6 sites an improvement through any one of three routes —
                // a valid terrain, a valid feature, or a valid resource. Farms
                // stand on grassland OR on desert floodplains OR on wheat;
                // Lumber Mills list no terrain at all, so only their feature
                // route exists. An improvement listing none of the three is
                // unrestricted (governor and appeal specials gate elsewhere).
                let feature_route = t.feature.as_ref().is_some_and(|feature| {
                    spec.feature.contains(feature)
                        || (!spec.feature_after_civic.is_empty()
                            && spec
                                .feature_after_civic
                                .get(feature.as_str())
                                .is_some_and(|civic| player.civics.contains(civic)))
                });
                let resource_route = visible_resource_str.is_some_and(|resource| {
                    visible_resource_stock == Some(name.as_str())
                        || spec.resources.iter().any(|candidate| candidate == resource)
                });
                let unrestricted =
                    spec.terrain.is_empty() && spec.feature.is_empty() && spec.resources.is_empty();
                let sited = unrestricted
                    || spec.terrain.contains(&t.terrain)
                    || feature_route
                    || resource_route
                    || (name == farm_name && self.last_best_west_farmland(pid, t));
                // Firaxis evaluates a featured plot through Improvement_ValidFeatures
                // (or a compatible resource), not through the terrain hidden below it.
                // Treating the underlying Hills as sufficient offered Mines on Woods;
                // the live engine refused both attempts in the turn-150 Poland trace.
                let incompatible_feature = t.feature.is_some() && !feature_route && !resource_route;
                if t.improvement == Some(name)
                    || (spec.requires_hills && !t.hills)
                    || (spec.hills_or_resource && !t.hills && visible_resource.is_none())
                    || (spec.hills_or_resource_or_feature
                        && !t.hills
                        && visible_resource.is_none()
                        && !feature_route)
                    || (spec.hills_or_feature && !t.hills && !feature_route)
                    || incompatible_feature
                    || (!sited && !seaside_volcanic)
                {
                    continue;
                }
                if (!candidates_prefiltered
                    && (!self.unlocked_with_bits(pid, unlock_bits, &spec.tech, &spec.civic)
                        || spec.unique_to.as_deref().is_some_and(|owner| {
                            !self.owns_civ_unique(pid, owner)
                                && (!can_cs || !self.grants_city_state_unique_bonus(pid, owner))
                        })))
                    || (spec.requires_flat
                        && t.hills
                        && !seaside_volcanic
                        && !(name == farm_name && self.tree_effect(pid, names.hill_farms) > 0.0))
                    || (spec.removes_feature
                        && !feature_route
                        && t.feature
                            .as_deref()
                            .is_some_and(|feature| !self.feature_removal_unlocked(pid, feature)))
                {
                    continue;
                }
                if let Some(minimum) = spec.min_appeal {
                    let appeal = *cached_appeal.get_or_insert_with(|| self.tile_appeal(pos));
                    if appeal < minimum {
                        continue;
                    }
                }
                if name == seaside_resort_name {
                    let appeal = *cached_appeal.get_or_insert_with(|| self.tile_appeal(pos));
                    if appeal < 4
                        || !nbrs!()
                            .iter()
                            .any(|&idx| self.rules.is_water(&map_tiles[idx as usize]))
                    {
                        continue;
                    }
                }
                if !spec.same_adjacent_valid
                    && nbrs!()
                        .iter()
                        .any(|&idx| map_tiles[idx as usize].improvement == Some(name))
                {
                    continue;
                }
                if name == crate::name!("great_wall") && !self.wall_may_stand(pid, pos) {
                    continue;
                }
                if !spec.requires_adjacent_resource_classes.is_empty()
                    && !nbrs!().iter().any(|&idx| {
                        map_tiles[idx as usize]
                            .resource
                            .as_ref()
                            .filter(|resource| self.resource_visible_to(pid, resource))
                            .and_then(|resource| self.rules.resources.get_interned(*resource))
                            .is_some_and(|resource| {
                                spec.requires_adjacent_resource_classes
                                    .iter()
                                    .any(|class| class == &resource.class)
                            })
                    })
                {
                    continue;
                }
                if spec.requires_adjacent_passable_land > 0
                    && nbrs!()
                        .iter()
                        .filter(|&&idx| {
                            let tile = &map_tiles[idx as usize];
                            !self.rules.is_water(tile) && self.rules.is_passable(tile)
                        })
                        .count()
                        < spec.requires_adjacent_passable_land
                {
                    continue;
                }
                if spec.requires_adjacent_water_resource
                    && !nbrs!().iter().any(|&idx| {
                        let tile = &map_tiles[idx as usize];
                        self.rules.is_water(tile)
                            && tile
                                .resource
                                .is_some_and(|resource| self.resource_visible_to(pid, resource))
                    })
                {
                    continue;
                }
                if !spec.forbids_adjacent_features.is_empty()
                    && nbrs!().iter().any(|&idx| {
                        map_tiles[idx as usize].feature.is_some_and(|feature| {
                            spec.forbids_adjacent_features.contains(&feature)
                        })
                    })
                {
                    continue;
                }
                if spec.one_per_city
                    && oc.is_none_or(|city| {
                        self.cities[&city]
                            .owned_tiles
                            .iter()
                            .any(|position| self.map.tiles[position].improvement == Some(name))
                    })
                {
                    continue;
                }
                // Unique replacements suppress their base improvement for that civ.
                if !candidates_prefiltered
                    && tables.improvement_has_replacement[spec_idx]
                    && tables
                        .improvement_replacements
                        .iter()
                        .any(|(target_idx, owner)| {
                            *target_idx == spec_idx && self.owns_civ_unique(pid, owner)
                        })
                {
                    continue;
                }
                // Whether the empire has a slot for another Artifact is asked
                // last, of a tile a dig could stand on. It assigns every Great
                // Work the player owns across every slot it has, twice, and asked
                // before the siting tests it ran for every bare tile a Builder
                // considered (0.7% of a late site game). It is a pure read like
                // the rest, so where it stands changes only the work.
                if (name == archaeological_dig_name || name == shipwreck_excavation_name)
                    && !*artifact_home.get_or_insert_with(|| {
                        self.can_house_additional_great_work(pid, "artifact")
                    })
                {
                    continue;
                }
                if !on_valid(name) {
                    return;
                }
            }
        }
    }

    pub(super) fn valid_excavation(&self, pid: usize, pos: Pos) -> Option<String> {
        self.excavation_at(pid, pos)
            .filter(|_| self.can_house_additional_great_work(pid, "artifact"))
    }

    /// The excavation this hex offers, leaving aside whether the empire has
    /// anywhere to put another Artifact. That last question is about the
    /// empire, not the hex — it assigns every Great Work the player owns
    /// across every slot in every city, twice — so a caller sweeping the map
    /// asks it once rather than at every tile.
    pub(super) fn excavation_at(&self, pid: usize, pos: Pos) -> Option<String> {
        let tile = self.map.get(pos)?;
        if tile.flooded
            || tile.submerged
            || tile.improvement.as_deref() == Some("national_park")
            || tile.district.is_some()
            || tile.is_a_building_site()
            || tile.wonder.is_some()
            || self.city_at(pos).is_some()
        {
            return None;
        }
        let improvement = match tile.resource.as_deref()? {
            "antiquity_site" => "archaeological_dig",
            "shipwreck" => "shipwreck_excavation",
            _ => return None,
        };
        let spec = &self.rules.improvements[improvement];
        if !self.resource_visible_to(pid, tile.resource.unwrap())
            || !self.unlocked(pid, &spec.tech, &spec.civic)
            || self.rules.is_water(tile) != spec.water
        {
            return None;
        }
        let territory_owner = tile
            .owner_city
            .and_then(|city| self.cities.get(&city))
            .map(|city| city.owner);
        if territory_owner.is_some_and(|owner| {
            owner != pid
                && (self.is_at_war(pid, owner)
                    || (!self.has_open_borders(pid, owner)
                        && self
                            .empire_wonder_effect(pid, crate::name!("archaeologist_open_borders"))
                            <= 0.0))
        }) {
            return None;
        }
        Some(improvement.to_string())
    }

    /// The Great Person points a district project pays when it is finished, the
    /// one figure the completion and the AI's price of the project read. They
    /// grow with the game's progress and with nothing else: no government,
    /// Governor or Patronage resolution raises them (`docs/FIDELITY.md`, "Great
    /// Person bonuses add up").
    pub(crate) fn project_completion_gpp_awards(
        &self,
        pid: usize,
        project: &str,
    ) -> BTreeMap<String, f64> {
        let Some(spec) = self.rules.projects.get(project) else {
            return BTreeMap::new();
        };
        let progress = self.game_progress_ratio(pid);
        spec.completion_gpp
            .iter()
            .map(|(kind, base_points)| {
                // PointProgressionParam1=800: from the base award to eight
                // times it, a whole number. No log shows a project finished
                // under the resolution's other half, which stops the class.
                let points = if self.congress_effect_active("patronage", "B", kind) {
                    0.0
                } else {
                    (base_points * (1.0 + 7.0 * progress)).floor()
                };
                (kind.clone(), points)
            })
            .collect()
    }

    pub(super) fn city_active_project_effect(&self, city: &City, effect: &str) -> f64 {
        let Some(Item::Project { project }) = city.queue.first() else {
            return 0.0;
        };
        self.rules.projects.get(project).map_or(0.0, |spec| {
            if self.project_has_active_district(city, spec) {
                spec.effects.get(effect).copied().unwrap_or(0.0)
            } else {
                0.0
            }
        })
    }

    /// COST_PROGRESSION_GAME_PROGRESS and district scaling both use the
    /// civilization's farther-advanced tree, truncated to a whole percent.
    pub(super) fn game_progress_ratio(&self, pid: usize) -> f64 {
        self.player_fast_progress(pid)
            .unwrap_or_else(|| self.count_progress(&self.players[pid]))
    }

    /// [`Self::game_progress_ratio`], counted. Every plot price and district
    /// cost asks for it, so it is kept with what else is read off a seat's
    /// technologies and civics.
    pub(super) fn count_progress(&self, player: &Player) -> f64 {
        let researched_techs = player
            .techs
            .iter()
            .filter(|technology| self.rules.techs.contains_name(**technology))
            .count();
        let researched_civics = player
            .civics
            .iter()
            .filter(|civic| self.rules.civics.contains_name(**civic))
            .count();
        let progress = (researched_techs as f64 / self.rules.techs.len().max(1) as f64)
            .max(researched_civics as f64 / self.rules.civics.len().max(1) as f64);
        (100.0 * progress).floor() / 100.0
    }

    pub(super) fn converted_power_plant(project: &str) -> Option<&'static str> {
        match project {
            "convert_reactor_to_coal" => Some("coal_power_plant"),
            "convert_reactor_to_oil" => Some("oil_power_plant"),
            "convert_reactor_to_uranium" => Some("nuclear_power_plant"),
            _ => None,
        }
    }

    pub(crate) fn item_progress_key(item: &Item) -> String {
        match item {
            Item::Formation { unit, formation } => format!("formation:{unit}:{formation}"),
            Item::Unit { unit } => format!("unit:{unit}"),
            Item::Building { building } => format!("building:{building}"),
            Item::District { district, pos } => {
                format!("district:{district}:{},{}", pos.0, pos.1)
            }
            Item::Wonder { wonder, pos } => format!("wonder:{wonder}:{},{}", pos.0, pos.1),
            Item::Repair { repair, pos } => {
                format!("repair:{repair}:{},{}", pos.0, pos.1)
            }
            Item::Project { project } => format!("project:{project}"),
            Item::Product { product } => format!("product:{product}"),
        }
    }

    #[inline]
    pub(crate) fn with_item_progress_key<R>(item: &Item, f: impl FnOnce(&str) -> R) -> R {
        use std::fmt::Write as _;
        struct StackBuf {
            buf: [u8; 96],
            len: usize,
            overflow: bool,
        }
        impl std::fmt::Write for StackBuf {
            #[inline]
            fn write_str(&mut self, s: &str) -> std::fmt::Result {
                let b = s.as_bytes();
                if self.len + b.len() <= self.buf.len() {
                    self.buf[self.len..self.len + b.len()].copy_from_slice(b);
                    self.len += b.len();
                    Ok(())
                } else {
                    self.overflow = true;
                    Err(std::fmt::Error)
                }
            }
        }
        let mut sb = StackBuf {
            buf: [0; 96],
            len: 0,
            overflow: false,
        };
        let res = match item {
            Item::Formation { unit, formation } => write!(sb, "formation:{unit}:{formation}"),
            Item::Unit { unit } => write!(sb, "unit:{unit}"),
            Item::Building { building } => write!(sb, "building:{building}"),
            Item::District { district, pos } => {
                write!(sb, "district:{district}:{},{}", pos.0, pos.1)
            }
            Item::Wonder { wonder, pos } => write!(sb, "wonder:{wonder}:{},{}", pos.0, pos.1),
            Item::Repair { repair, pos } => write!(sb, "repair:{repair}:{},{}", pos.0, pos.1),
            Item::Project { project } => write!(sb, "project:{project}"),
            Item::Product { product } => write!(sb, "product:{product}"),
        };
        if res.is_ok() && !sb.overflow {
            if let Ok(s) = std::str::from_utf8(&sb.buf[..sb.len]) {
                return f(s);
            }
        }
        let owned = Self::item_progress_key(item);
        f(owned.as_str())
    }

    pub(super) fn unit_resource_is_committed(&self, cid: u32, item: &Item) -> bool {
        let commitments = &self.cities[&cid].strategic_resource_commitments;
        if commitments.is_empty() {
            return false;
        }
        let cost = self.unit_resource_cost(cid, item);
        cost > 0.0
            && Self::with_item_progress_key(item, |key| commitments.get(key).copied())
                .is_some_and(|amount| amount >= cost)
    }

    /// Commit a unit's or a project's one-time strategic material at
    /// construction start. Pausing and later resuming the same item retains
    /// that commitment.
    pub(super) fn commit_unit_resource(&mut self, pid: usize, cid: u32, item: &Item) -> bool {
        let resource = match item {
            Item::Unit { unit } | Item::Formation { unit, .. } => {
                self.rules.units[unit].requires_resource
            }
            Item::Project { project } => self.rules.projects[project].requires_resource,
            _ => None,
        };
        let Some(resource) = resource else {
            return true;
        };
        let cost = self.unit_resource_cost(cid, item);
        if cost <= 0.0 || self.unit_resource_is_committed(cid, item) {
            return true;
        }
        let stock = self.strategic_stockpile(pid, resource);
        if stock + f64::EPSILON < cost {
            // A project the host's menu still lists has been paid for there
            // (`project_resource_ready`).
            return matches!(item, Item::Project { .. }) && self.host_buildable.contains_key(&cid);
        }
        self.players[pid]
            .strategic_resources
            .insert(Name::new(&resource), stock - cost);
        self.cities
            .get_mut(&cid)
            .unwrap()
            .strategic_resource_commitments
            .insert(Self::item_progress_key(item), cost);
        true
    }

    /// Resolve a generic upgrade target to this civilization's unique
    /// replacement. For example, Nubian Slingers advance to Pitati Archers
    /// instead of creating Archers that Nubia is not allowed to train.
    pub fn player_unit_replacement(&self, pid: usize, unit: impl AsName) -> Name {
        let unit = unit.as_name();
        // On an arena with unique units switched off, no civilization has a
        // replacement — which has to be said here and not only at the build
        // menu, because this function is also what *suppresses* a stock unit
        // for the civ that replaces it. Refusing the Hoplite alone would
        // leave Greece unable to field a Spearman either.
        if self.is_arena() && !self.tactics.unique_units {
            return unit;
        }
        // Firaxis attaches some units to a leader's trait, not the civilization's:
        // Tagma is Basil's. Another leader fields the ordinary unit both when that
        // is requested and when production scans the unique row.
        if let Some((base, unique)) = self.withheld_leader_unit(pid) {
            if unit == base || unit == unique {
                return base;
            }
        }
        let owned = |name: &Name| {
            self.rules.units[*name]
                .unique_to
                .as_deref()
                .is_some_and(|owner| self.owns_civ_unique(pid, owner))
        };
        let replacement = self
            .rules
            .unit_replacements
            .get_interned(unit)
            .into_iter()
            .flatten()
            .find(|name| owned(name))
            .copied()
            .unwrap_or(unit);
        debug_assert_eq!(
            replacement,
            self.rules
                .units
                .iter()
                .find(|(name, spec)| spec.replaces == Some(unit) && owned(name))
                .map(|(name, _)| *name)
                .unwrap_or(unit),
            "Rules::unit_replacements is built at load; a unit added after load is missing"
        );
        replacement
    }

    /// Direct, currently unlocked successor for one unit kind. Upgrade
    /// actions deliberately advance one link per turn, matching Civ VI and
    /// preserving the production-cost basis of every intermediate step.
    pub fn unit_upgrade_target(&self, pid: usize, unit: impl AsName) -> Option<Name> {
        let base = self.rules.units[unit.as_name()].upgrade_to?;
        let target = self.player_unit_replacement(pid, base);
        let spec = self.rules.units.get(&target)?;
        (spec.buildable && self.unlocked(pid, &spec.tech, &spec.civic)).then_some(target)
    }

    /// Whether a game *opening* in `era` fields this unit: the knowledge
    /// [`Self::open_in_start_era`] grants for that era — everything of the
    /// eras before it — covers the unit's unlocking technology and civic. A
    /// unit with no gate is every era's. This is what caps each rung of an
    /// era-pool army at its own age.
    pub(super) fn unit_within_era(&self, unit: Name, era: usize) -> bool {
        let Some(spec) = self.rules.units.get(&unit) else {
            return false;
        };
        let known = |gate: &Option<Name>, tree: &SpecMap<crate::rules::TechSpec>| {
            gate.as_ref()
                .and_then(|name| tree.get(name))
                .is_none_or(|entry| entry.era < era)
        };
        known(&spec.tech, &self.rules.techs) && known(&spec.civic, &self.rules.civics)
    }

    /// Replace the host's menus (see [`Game::host_buildable`]). Mirror input
    /// like `replace_blocked_production`, and for the same reason it clears a
    /// production menu memoised before the export arrived.
    pub(crate) fn replace_host_menus(
        &mut self,
        buildable: BTreeMap<u32, BTreeMap<String, HostMenuEntry>>,
        purchasable: BTreeMap<u32, BTreeMap<String, HostPurchaseEntry>>,
        district_plots: BTreeMap<u32, BTreeMap<Name, BTreeSet<Pos>>>,
    ) {
        self.host_buildable = Arc::new(buildable);
        self.host_purchasable = Arc::new(purchasable);
        self.host_district_plots = Arc::new(district_plots);
        self.query_memo.producible.borrow_mut().clear();
    }

    /// Replace the host's saved work on paused items (see
    /// [`Game::host_saved_work`]). Mirror input, refreshed with the menus.
    pub(crate) fn replace_host_saved_work(&mut self, saved: BTreeMap<u32, BTreeMap<String, f64>>) {
        self.host_saved_work = Arc::new(saved);
    }
}

/// The tie-break between two equally valued citizen jobs. It was the text
/// `tile:{x:+06}:{y:+06}` or `specialist:{district}:{index:03}`, formatted for
/// every workable plot of every plan and cloned for every pair each swap pass
/// compared. The derived order is that text's order: `specialist` sorts before
/// `tile`, and past a coordinate's sign (`+` before `-`) the zero-padded digits
/// rise with the magnitude, so a coordinate compares as `(negative, |value|)`.
/// Specialists are few and keep their text.
#[cfg(test)]
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum CitizenJobKey {
    Specialist(String),
    Tile((bool, u32), (bool, u32)),
}

#[cfg(test)]
impl CitizenJobKey {
    fn tile(pos: Pos) -> Self {
        let part = |value: i32| (value < 0, value.unsigned_abs());
        CitizenJobKey::Tile(part(pos.0), part(pos.1))
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod hidden_resource_improvement_tests;

#[cfg(test)]
mod hidden_resource_yield_tests;

#[cfg(test)]
mod hidden_resource_district_tests;

#[cfg(test)]
mod hidden_resource_wonder_tests;
#[cfg(test)]
mod menu_rules_tests;
#[cfg(test)]
mod site_clearing_tests;
#[cfg(test)]
mod wonder_progress_tests;

#[cfg(test)]
mod builder_ownership_tests;

#[cfg(test)]
mod pantheon_plot_tests;

#[cfg(test)]
mod pantheon_appeal_query_tests;

#[cfg(test)]
mod tile_appeal_yield_tests;

#[cfg(test)]
mod builder_improvements_tests;

#[cfg(test)]
mod adj_yield_mask_tests {
    use super::*;

    #[test]
    fn incremental_adj_yield_mask_tracks_unrelated_and_trigger_writes() {
        let mut game = Game::new_full(2, 24, 16, 777, 250, 0, false);
        let tables = worked_yield_tables(&game.rules);
        let initial = game.adj_yield_neighbor_mask(tables);
        let pos = game
            .map
            .tiles
            .values()
            .find(|t| !game.rules.is_water(t) && t.feature.is_none() && t.improvement.is_none())
            .unwrap()
            .pos;
        let idx = game.map.tiles.index_of(pos).unwrap();
        // Unrelated tile write (farm) reuses the underlying bitset Arc.
        game.map.tiles.get_mut(&pos).unwrap().improvement = Some(crate::name!("farm"));
        let after_farm = game.adj_yield_neighbor_mask(tables);
        assert!(Arc::ptr_eq(&initial.data, &after_farm.data));

        // Placing a nazca_line toggles trigger bit and marks neighbors.
        game.map.tiles.get_mut(&pos).unwrap().improvement = Some(crate::name!("nazca_line"));
        let after_nazca = game.adj_yield_neighbor_mask(tables);
        assert!(!Arc::ptr_eq(&after_farm.data, &after_nazca.data));
        assert!(after_nazca.data.triggers(idx));
        for &nb in game.map.neighbor_indices(idx).as_slice() {
            assert!(after_nazca.has(nb as usize));
        }

        // Removing nazca_line clears the trigger bit and agrees with fresh rebuild.
        game.map.tiles.get_mut(&pos).unwrap().improvement = None;
        let after_clear = game.adj_yield_neighbor_mask(tables);
        assert!(!after_clear.data.triggers(idx));
        *game.query_memo.adj_yield_neighbors.borrow_mut() = None;
        let fresh = game.adj_yield_neighbor_mask(tables);
        assert_eq!(after_clear.data.has_any, fresh.data.has_any);
        assert_eq!(after_clear.data.bits, fresh.data.bits);
        assert_eq!(after_clear.data.triggers, fresh.data.triggers);
    }

    /// ★ A Great Work's Tourism decides which works each city houses, and a
    /// housed work pays its city Culture: Printing (Writing Tourism +100%),
    /// Heritage Tourism (Art and Artifacts) and Satellite Broadcasts (Music)
    /// all move a city's yields. Printing was once left out of the techs a kept
    /// rate is dropped for, and a city's Culture outlived its owner learning it
    /// (8-player Deity Islands, turn 108).
    #[test]
    fn great_work_tourism_reaches_the_kept_city_rates() {
        let rules = crate::rules::Rules::shipped();
        let techs = &crate::game::player_view::TerrainFlagsTable::get(&rules).tech_affects_yields;
        assert!(techs[crate::name!("printing").id() as usize]);
    }

    #[test]
    fn city_yields_follow_a_tech_and_a_civic_learned_together() {
        let mut game = Game::new_full(2, 24, 16, 778, 250, 0, false);
        let settler = *game
            .units
            .keys()
            .find(|id| game.units[id].owner == 0 && game.units[id].kind == "settler")
            .expect("starting settler");
        let start_pos = game.units[&settler].pos;
        game.found_city_for(0, start_pos, None);
        let c0 = game.cities.ids_for_owner(0)[0];
        let tile_pos = game.cities[&c0]
            .owned_tiles
            .iter()
            .copied()
            .find(|&p| {
                p != game.cities[&c0].pos
                    && !game.rules.is_water(&game.map.tiles[&p])
                    && game.map.tiles[&p].terrain != crate::name!("mountain")
            })
            .expect("workable land tile");
        {
            let t = game.map.tiles.get_mut(&tile_pos).unwrap();
            t.terrain = crate::name!("grassland");
            t.hills = false;
            t.feature = None;
            t.resource = Some(crate::name!("wine"));
            t.improvement = Some(crate::name!("plantation"));
            t.pillaged = false;
        }
        game.cities.get_mut(&c0).unwrap().pop = 4;
        let before = game.city_yields(c0);
        game.players[0]
            .techs
            .insert(crate::name!("scientific_theory"));
        game.players[0].civics.insert(crate::name!("mercenaries"));
        let after = game.city_yields(c0);
        let fresh = game.city_yields_inner(c0, None, false);
        assert_eq!(after.food.to_bits(), fresh.food.to_bits());
        assert!(
            after.food > before.food,
            "scientific_theory adds plantation food: before={before:?} after={after:?}"
        );
    }

    #[test]
    fn city_yields_and_kept_rates_follow_a_suzerains_war() {
        let mut game = Game::new_full(2, 28, 20, 779, 250, 2, false);
        let minor = game
            .players
            .iter()
            .find(|p| p.is_city_state())
            .expect("minor city-state")
            .id;
        let mcid = game.cities.ids_for_owner(minor)[0];
        game.players[0].envoys.push((minor, 3));
        assert_eq!(game.suzerain_of(minor), Some(0));
        // Fill PublicCityRatesCache at peace.
        let _ = game.city_yields(mcid);
        let v_peace = game.player_decision_view(0);
        // Suzerain declares war on player 1 -> minor inherits war via suzerain.
        game.at_war.insert((0, 1));
        let cached_war = game.city_yields(mcid);
        let fresh_war = game.city_yields_inner(mcid, None, false);
        assert_eq!(cached_war.food.to_bits(), fresh_war.food.to_bits());
        assert_eq!(
            cached_war.production.to_bits(),
            fresh_war.production.to_bits()
        );
        let v_war = game.player_decision_view(0);
        let v_war_fresh = game.clone().player_decision_view(0);
        assert_eq!(
            v_war.observed_city_yield_adjustments,
            v_war_fresh.observed_city_yield_adjustments
        );
        let _ = v_peace;
    }

    #[test]
    fn city_yields_follow_a_factory_mexico_city_stretches() {
        let mut game = Game::new_full(2, 28, 20, 781, 250, 2, false);
        let settler = *game
            .units
            .keys()
            .find(|id| game.units[id].owner == 0 && game.units[id].kind == "settler")
            .expect("starting settler");
        let p0 = game.units[&settler].pos;
        game.found_city_for(0, p0, None);
        let c0 = game.cities.ids_for_owner(0)[0];
        let p1 = game
            .map
            .tiles
            .values()
            .find(|t| {
                !game.rules.is_water(t)
                    && t.terrain != crate::name!("mountain")
                    && t.owner_city.is_none()
                    && game.wdist(p0, t.pos) == 9
            })
            .expect("second city site past a Factory's own reach")
            .pos;
        game.found_city_for(0, p1, None);
        let c1 = *game
            .cities
            .ids_for_owner(0)
            .iter()
            .find(|&&cid| cid != c0)
            .expect("second city");
        let iz_pos = game.cities[&c1]
            .owned_tiles
            .iter()
            .copied()
            .find(|&pos| {
                pos != p1
                    && !game.rules.is_water(&game.map.tiles[&pos])
                    && (7..=9).contains(&game.wdist(p0, pos))
            })
            .expect("IZ plot 7 to 9 tiles from c0");
        game.map.tiles.get_mut(&iz_pos).unwrap().district = Some(crate::name!("industrial_zone"));
        game.cities
            .get_mut(&c1)
            .unwrap()
            .districts
            .insert(crate::name!("industrial_zone"), iz_pos);
        let minor = game
            .players
            .iter()
            .find(|p| p.is_city_state())
            .expect("minor city-state")
            .id;
        game.players[minor].civ = "Mexico City".to_string();
        game.players[0].envoys.push((minor, 3));
        assert_eq!(game.suzerain_of(minor), Some(0));

        let before = game.city_yields(c0);
        game.cities
            .get_mut(&c1)
            .unwrap()
            .buildings
            .push(crate::name!("factory"));
        let after = game.city_yields(c0);
        let fresh = game.city_yields_inner(c0, None, false);
        assert_eq!(after.production.to_bits(), fresh.production.to_bits());
        assert!(
            after.production > before.production,
            "a Factory in c1 reaches c0 under Mexico City: before={before:?} after={after:?}"
        );
    }
}
