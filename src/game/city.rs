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

use super::emissions::Burner;
use super::notes::{AppliedTo, NoNotes, Notes, PaidBy, Speeds};
use super::*;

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
pub(in crate::game) use district_sites::DistrictPlacement;
/// Districts: families, yields, housing and amenity. See
/// `game/city/districts.rs`.
mod districts;
mod enemy_ground;
mod founding;
/// The minimum distance between City Centers depends on land connectivity.
pub(super) mod founding_range;
mod great_mountains;
mod last_best_west;
mod leader_land;
mod league_capital;
mod league_improvements;
#[cfg(test)]
mod league_leaders_tests;
mod mining_civilizations;
mod mother_russia;
mod natural_wonder_gifts;
mod pantheon_ground;
/// Appeal and national parks. See `game/city/parks.rs`.
pub(super) mod parks;
/// Canals and the two Wonders that cut a ship passage. See
/// `game/city/passages.rs`.
mod passages;
mod phantom;
/// The districts of one city, looked up once. See `game/city/placed_districts.rs`.
pub(in crate::game) mod placed_districts;
mod premier_structures;
/// The production catalogue: what a city may produce, its costs, and what
/// blocks it. See `game/city/production.rs`.
mod production;
pub(super) mod sunk_land;
pub(in crate::game) use production::Menu;
/// What a leader's own trait pays a city. See `game/city/leader_yields.rs`.
mod leader_yields;
pub(in crate::game) use leader_yields::LeaderYields;
/// Rivers: river edges and components, dams, and the river Holy Site. See
/// `game/city/rivers.rs`.
mod rivers;
/// What a tile pays, with all that its owner and its city add. See
/// `game/city/tile_yields.rs`.
mod tile_yields;
/// What a unique improvement would pay on a plot. See
/// `game/city/unique_improvement_pay.rs`.
mod unique_improvement_pay;
mod wonder_ground;
/// The two longest sources of a city's yields: its buildings and its trade
/// routes. See `game/city/yield_sources.rs`.
mod yield_sources;
pub(in crate::game) use tile_yields::CityTileBonuses;
use tile_yields::{BuildingTileYields, PantheonTileYields, WonderTileYields};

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
    knowledge: u64,
    civ_sig: u64,
    cs_sig: u64,
}

/// The improvements a Builder may build, each with its place in the ruleset.
pub(in crate::game) type BuilderImprovements = std::sync::Arc<Vec<(Name, usize)>>;

struct BuilderCandsTlsEntry {
    key: BuilderCandsTlsKey,
    rules_weak: std::sync::Weak<crate::rules::Rules>,
    cands: BuilderImprovements,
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
    ((key.civ_sig ^ key.cs_sig ^ key.knowledge) as usize) & 7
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
        (9, b'M') if civ == "Mogadishu" => CS_BONUS_MOGADISHU,
        (9, b'J') if civ == "Jerusalem" => CS_BONUS_JERUSALEM,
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
    pasture: Name,
    fishing_boats_production: Name,
    camp_food: Name,
    camp_production: Name,
    camp: Name,
    quarry: Name,
    shrine_production: Name,
    temple_production: Name,
    shrine_gold: Name,
    temple_gold: Name,
    mine: Name,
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
    unimproved_feature_gold: Name,
    strategic_resource_production: Name,
    city_park: Name,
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
            pasture: Name::new("pasture"),
            fishing_boats_production: Name::new("fishing_boats_production"),
            camp_food: Name::new("camp_food"),
            camp_production: Name::new("camp_production"),
            camp: Name::new("camp"),
            quarry: Name::new("quarry"),
            shrine_production: Name::new("shrine_production"),
            temple_production: Name::new("temple_production"),
            shrine_gold: Name::new("shrine_gold"),
            temple_gold: Name::new("temple_gold"),
            mine: Name::new("mine"),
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
            unimproved_feature_gold: Name::new("unimproved_feature_gold"),
            strategic_resource_production: Name::new("strategic_resource_production"),
            city_park: Name::new("city_park"),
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
pub(super) const EUPHORIC_AMENITIES: i64 = 8;

/// `YIELD_FOOD_CITY_TERRAIN_REPLACE` and `YIELD_PRODUCTION_CITY_TERRAIN_REPLACE`: the
/// least the ground under a City Center pays.
const CITY_CENTER_FOOD: f64 = 2.0;
const CITY_CENTER_PRODUCTION: f64 = 1.0;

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
    Conuco,
    HuntersHouse,
    Chemamull,
    GeothermalPlant,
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
            "conuco" => Self::Conuco,
            "hunters_house" => Self::HuntersHouse,
            "chemamull" => Self::Chemamull,
            "geothermal_plant" => Self::GeothermalPlant,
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
    // The two new titles apply to different sets of local buildings. Cache
    // their presence so ordinary cities pay no extra building lookups.
    campus_buildings: bool,
    industry_buildings: bool,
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
        self.campus_buildings |= other.campus_buildings;
        self.industry_buildings |= other.industry_buildings;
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
            } else if matches!(
                key.as_str(),
                "library_science" | "university_science" | "research_lab_science"
            ) {
                out.campus_buildings = true;
            } else if matches!(key.as_str(), "workshop_production" | "factory_production") {
                out.industry_buildings = true;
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
            || self.campus_buildings
            || self.industry_buildings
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
pub(in crate::game) const CS_BONUS_MOGADISHU: u16 = 1 << 15;
pub(in crate::game) const CS_BONUS_JERUSALEM: u16 = 1 << 14;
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
    | CS_BONUS_TARUGA
    | CS_BONUS_JERUSALEM
    | CS_BONUS_MOGADISHU;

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
    is_gaul: bool,
    leader: Option<leader_yields::LeaderYields>,
}

struct GovernorYieldEntry {
    base: CityGovernorYieldEffects,
    promotions: Vec<(String, CityGovernorYieldEffects)>,
}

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
    building_tile_yield_slot: Vec<Option<u16>>,
    building_tile_yield_entries: Vec<BuildingTileYields>,
    building_food: Vec<f64>,
    palace_yields: Yields,
    wonder_tile_yield_slot: Vec<Option<u16>>,
    wonder_tile_yield_entries: Vec<WonderTileYields>,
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
    /// shrine_production, temple_production, shrine_gold, temple_gold,
    /// follower_production_pct]`.
    belief_city_yield_entries: Vec<[f64; 10]>,
    /// Whether a belief pays a city for its followers alone, whatever stands in it.
    belief_pays_by_follower: bool,
    /// Indexed by `rules.beliefs.pantheon` position.
    pantheon_tile_yields: Vec<Option<PantheonTileYields>>,
    /// Indexed by `rules.civs` position ([`Game::civ6_place`]).
    civ_city_yields: Vec<Option<CivCityYields>>,
    /// Indexed by governor `Name::id()` (`u16::MAX` = absent).
    governor_yield_slot: Vec<u16>,
    governor_yield_entries: Vec<GovernorYieldEntry>,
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
        let mut resource_cereal = Vec::new();
        let mut resource_class = Vec::new();
        for (&name, spec) in &rules.resources {
            let id = name.id() as usize;
            if id >= resource_yield_slot.len() {
                resource_yield_slot.resize(id + 1, u16::MAX);
                resource_cereal.resize(id + 1, false);
                resource_class.resize(id + 1, 0);
            }
            if let Ok(slot) = u16::try_from(resource_yield_entries.len()) {
                if slot < u16::MAX {
                    resource_yield_slot[id] = slot;
                    resource_yield_entries.push(spec.yields);
                }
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
        let mut building_tile_yield_slot: Vec<Option<u16>> = Vec::new();
        let mut building_tile_yield_entries: Vec<BuildingTileYields> = Vec::new();
        for (&name, spec) in &rules.buildings {
            let id = name.id() as usize;
            if id >= building_tile_yield_slot.len() {
                building_tile_yield_slot.resize(id + 1, None);
            }
            if let Some(row) = BuildingTileYields::of(&spec.effects) {
                building_tile_yield_slot[id] = Some(building_tile_yield_entries.len() as u16);
                building_tile_yield_entries.push(row);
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
        let mut wonder_tile_yield_entries: Vec<WonderTileYields> = Vec::new();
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
            if let Some(row) = WonderTileYields::of(&spec.effects) {
                wonder_tile_yield_slot[id] = Some(wonder_tile_yield_entries.len() as u16);
                wonder_tile_yield_entries.push(row);
            }
            if !spec.effects.is_empty() {
                let mut local_pct = [0.0f64; 4];
                let mut has_local_pct = false;
                for (key, value) in spec.effects.iter_named() {
                    if key == names.city_production_pct {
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
        let mut belief_city_yield_entries: Vec<[f64; 10]> = Vec::new();
        let mut belief_pays_by_follower = false;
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
                    spec.effects
                        .get_name(crate::name!("follower_production_pct"))
                        .unwrap_or(0.0),
                ];
                belief_pays_by_follower |= row[9] != 0.0;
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

        let pantheon_tile_yields = rules
            .beliefs
            .pantheon
            .values()
            .map(|spec| PantheonTileYields::of(&spec.effects))
            .collect();

        let mut civ_city_yields: Vec<Option<CivCityYields>> = Vec::with_capacity(rules.civs.len());
        for (&cname, spec) in &rules.civs {
            let mut c = CivCityYields {
                is_gaul: cname.as_str() == "Gaul",
                leader: leader_yields::LeaderYields::of_civ(cname.as_str()),
                ..CivCityYields::default()
            };
            let mut any = c.is_gaul || c.leader.is_some();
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
        for (&gname, spec) in &rules.governors {
            let id = gname.id() as usize;
            if id >= governor_yield_slot.len() {
                governor_yield_slot.resize(id + 1, u16::MAX);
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
                "Mogadishu" => CS_BONUS_MOGADISHU,
                "Jerusalem" => CS_BONUS_JERUSALEM,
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
            belief_pays_by_follower,
            pantheon_tile_yields,
            civ_city_yields,
            governor_yield_slot,
            governor_yield_entries,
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
    fn belief_city_yield(&self, belief: Name) -> Option<&[f64; 10]> {
        let slot = *self.belief_city_yield_slot.get(belief.id() as usize)?;
        (slot != u16::MAX).then(|| &self.belief_city_yield_entries[slot as usize])
    }

    #[inline]
    fn governor_yield(&self, gname: Name) -> Option<&GovernorYieldEntry> {
        let slot = *self.governor_yield_slot.get(gname.id() as usize)?;
        (slot != u16::MAX).then(|| &self.governor_yield_entries[slot as usize])
    }

    #[inline]
    fn building_tile_yields(&self, building: Name) -> Option<&BuildingTileYields> {
        let slot = (*self.building_tile_yield_slot.get(building.id() as usize)?)?;
        Some(&self.building_tile_yield_entries[slot as usize])
    }

    #[inline]
    fn wonder_tile_yields(&self, wonder: Name) -> Option<&WonderTileYields> {
        let slot = (*self.wonder_tile_yield_slot.get(wonder.id() as usize)?)?;
        Some(&self.wonder_tile_yield_entries[slot as usize])
    }

    #[inline]
    fn imp_appeal(&self, imp: Name) -> Option<(f64, f64, f64, f64)> {
        let slot = *self.imp_appeal_slot.get(imp.id() as usize)?;
        (slot != u16::MAX).then(|| self.imp_appeal_entries[slot as usize])
    }

    /// The class of a resource as in `resource_class`, 0 for none.
    #[inline]
    fn class_of(&self, resource: Option<Name>) -> u8 {
        resource
            .and_then(|resource| self.resource_class.get(resource.id() as usize).copied())
            .unwrap_or(0)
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
    /// Not held, or the store below would keep the rules of 32 boards.
    rules: std::sync::Weak<crate::rules::Rules>,
    has_any: bool,
    has_any_hacienda: bool,
    has_any_outback: bool,
    has_any_seastead: bool,
    has_any_preserve: bool,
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

    #[inline]
    fn has_any_preserve(&self) -> bool {
        self.data.has_any_preserve
    }
}

#[inline]
fn with_worked_yield_tables<R>(
    rules: &crate::rules::Rules,
    f: impl FnOnce(&WorkedYieldTables) -> R,
) -> R {
    f(worked_yield_tables(rules))
}

impl City {
    /// How many of Kenzo Tange's charges reached the district at `plot`. A save
    /// from before [`City::tourist_districts`] knows only how many there were.
    pub(crate) fn tourism_charges_at(&self, plot: Pos) -> i16 {
        if self.tourist_districts.is_empty() {
            return self.keepsakes.adjacency_tourism;
        }
        (self.tourist_districts.iter())
            .find(|(at, _)| *at == plot)
            .map_or(0, |(_, charges)| *charges)
    }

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

/// `CIVVIS_KEPT_YIELDS_AUDIT=1`: see [`Game::audit_rival_yields`].
pub(super) fn audits_every_game() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        std::env::var_os("CIVVIS_KEPT_YIELDS_AUDIT").is_some_and(|on| !on.is_empty() && on != "0")
    })
}

impl Game {
    // -------------------------------------------------------- city helpers

    /// BBG's Housing Boom counts the City Center, the city's other
    /// working districts and its working Wonders.
    pub(in crate::game) fn housing_boom(&self, city: &City, effect: Name) -> f64 {
        if !self.base_ruleset.uses_bbg() {
            return 0.0;
        }
        let amount = self.governor_effect(city.owner, city.id, effect);
        if amount == 0.0 {
            return 0.0;
        }
        let districts = city
            .districts
            .iter()
            .filter(|&(&name, &pos)| self.district_is_active(city, name, pos))
            .count();
        amount * (1 + districts + city.working_wonders().count()) as f64
    }

    /// Shared by the Settler's opening scan and the actual founding. Natural
    /// wonders and Oasis block settlement (`Features.Settlement=false`).
    /// The four fire features in `GranColombia_Maya_Expansion2.xml` also
    /// prevent founding until the forest or jungle regrows.
    ///
    /// A City Center is a District, and a tile holds one of them or one Wonder, standing or
    /// begun. The third ring of a city is open to another across a channel, so without this
    /// a second city stood on the first one's Entertainment Complex (2026-12-27).
    pub fn terrain_allows_founding(&self, tile: &crate::world::Tile) -> bool {
        let built_on = tile.district.is_some()
            || tile.wonder.is_some()
            || tile.district_foundation.is_some()
            || tile.wonder_foundation.is_some();
        !built_on
            && !self.rules.is_water(tile)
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
        if !self.league_improvements_fit(u.owner, u.pos) || self.within_city_range(u.pos) {
            return false;
        }
        // A tile can still name a city that has since been razed or removed
        // (the live gene screen of 2026-10-19 panicked here, seed 99001+ on
        // `prey-is-declared-on`'s wars); a city that is gone owns nothing.
        let available = match t.owner_city.and_then(|oc| self.cities.get(&oc)) {
            Some(city) => city.owner == u.owner,
            None => !self.is_seen_to_be_anothers(u.owner, u.pos),
        };
        available && self.league_allows_settlement(u.owner, u.pos)
    }

    /// The City's Outer Defense hit points, including any Urban Defenses from Steel.
    pub fn city_max_wall_hp(&self, city: &City) -> i32 {
        if let Some(max) = self.observed_city_max_wall_hp.get(&city.id) {
            return (*max).max(0);
        }
        let built = self.city_built_wall_hp(city);
        if self.has_urban_defenses(city) {
            built.max(self.rules.abilities.steel_unlock_urban_defenses as i32)
        } else {
            built
        }
    }

    /// Whether `city` stands behind the Urban Defenses of Steel. The Free Cities study
    /// nothing: each keeps what its owner had as it left (`5600b8` and `2c1490` in the
    /// installed library).
    pub(in crate::game) fn has_urban_defenses(&self, city: &City) -> bool {
        if self.players[city.owner].is_free_city {
            (city.rebels.as_ref()).is_some_and(|rebels| rebels.urban_defenses)
        } else {
            self.tree_effect(city.owner, crate::name!("urban_defenses")) > 0.0
        }
    }

    fn city_built_wall_hp(&self, city: &City) -> i32 {
        city.buildings
            .iter()
            .map(|building| self.rules.buildings[building].outer_defense)
            .sum()
    }

    /// A standing wall protects the Center and each defending district with
    /// Buildings.OuterDefenseStrength. Each tier gives three in Gathering Storm.
    /// BBG changes two tiers and grants major leaders one adjustment per city
    /// with Ancient Walls (including a replacement), independent of Bastions.
    fn standing_wall_strength(&self, city: &City, wall_hp: i32) -> f64 {
        if wall_hp <= 0 {
            return 0.0;
        }
        let mut strength = 0.0;
        let mut adjustment = 0.0;
        for &building in &city.buildings {
            let Some(spec) = self.rules.buildings.get_interned(building) else {
                continue;
            };
            if spec.is_wall() {
                strength += spec
                    .effects
                    .get_name(crate::name!("outer_defense_strength"))
                    .unwrap_or(3.0);
                if let Some(amount) = spec.effects.get_name(crate::name!("major_wall_defense")) {
                    adjustment = amount;
                }
            }
        }
        if self.players[city.owner].is_major() {
            strength += adjustment;
        }
        strength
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

    /// What part of its wounds `owner`'s unit feels: half under National Identity.
    fn share_of_wounds_felt(&self, owner: usize) -> f64 {
        let spared = self.policy_effect(owner, crate::name!("wounded_penalty_reduction_pct"));
        1.0 - spared / 100.0
    }

    /// What part of a district's wounds count against it. The unit that holds it lends
    /// it National Identity, for its walls as for its health (`ad8bcc`, `ada5a8` and
    /// `4e5ad4` in the installed library). A Samurai's own rule is another and is not
    /// lent.
    pub(in crate::game) fn share_of_district_wounds_felt(&self, owner: usize, pos: Pos) -> f64 {
        let held = self.unit_ids_at(pos).iter().any(|id| {
            let unit = &self.units[id];
            let spec = &self.rules.units[unit.kind];
            unit.owner == owner && spec.class == "military" && spec.domain.as_deref() != Some("air")
        });
        if held {
            self.share_of_wounds_felt(owner)
        } else {
            1.0
        }
    }

    /// The strength a city strikes with (`docs/FIDELITY.md`, "The strength a city
    /// strikes with").
    pub fn city_ranged_strength(&self, cid: u32) -> f64 {
        let city = &self.cities[&cid];
        self.strike_from_behind_walls(cid, city.pos, city.wall_hp, self.city_max_wall_hp(city))
    }

    /// The strike of a city or its Encampment at `pos` behind walls with `wall_hp` left of `max`:
    /// up to ten less as the walls go, whatever its own health.
    pub(in crate::game) fn strike_from_behind_walls(
        &self,
        cid: u32,
        pos: Pos,
        wall_hp: i32,
        max: i32,
    ) -> f64 {
        let owner = self.cities[&cid].owner;
        let breached = if max > 0 {
            district_wounds(wall_hp, max) * self.share_of_district_wounds_felt(owner, pos)
        } else {
            0.0
        };
        // Bastions is in the printed figure, and the game adds it once more to the blow.
        let cards = self.policy_effect(owner, crate::name!("city_ranged"));
        (self.city_printed_ranged_strength(cid) + cards - breached).max(0.0)
    }

    /// The ranged strength the game prints for a city, Bastions in it. Prefer the
    /// host's own figure. Otherwise use the owner history/model, with the base-three
    /// fallback when no ranged unit is known.
    pub(crate) fn city_printed_ranged_strength(&self, cid: u32) -> f64 {
        if let Some(strength) = self.observed_city_ranged_strength.get(&cid) {
            return *strength;
        }
        let owner = self.cities[&cid].owner;
        let cards = self.policy_effect(owner, crate::name!("city_ranged"));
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
            .max(self.start_strengths(owner).1)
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
            - district_wounds(city.hp, 200)
                * self.share_of_district_wounds_felt(city.owner, city.pos))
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
        let mut s = self.militia_or_garrison_strength(city, city.pos);
        s += self.standing_wall_strength(city, city.wall_hp);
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
        s += self.foreign_governor_effect(city, crate::name!("garrison_strength"));
        s.max(0.0)
    }

    /// Who holds a City Center or an Encampment: ten less than the strongest
    /// unit its owner ever built, or the unit standing in it if that is more.
    /// A garrison counts its own strength and its corps or army's, less its
    /// wounds; what it would add in a fight of its own does not count. Neither
    /// half counts aircraft: Đà Lạt read 63 with a Bomber of 85 parked in it
    /// (civvis-20261223T082112Z, turn 152). A Giant Death Robot counts only
    /// where it stands ([`crate::rules::UnitSpec::arms_cities`]).
    ///
    /// A Free City goes by the units of whoever founded it (library `4e5a84`).
    pub(in crate::game) fn militia_or_garrison_strength(&self, city: &City, pos: Pos) -> f64 {
        let owner = city.owner;
        let trained_by = if self.players[owner].is_free_city {
            city.original_owner
        } else {
            owner
        };
        let strongest_built = self.players[trained_by]
            .counters
            .get("strongest_unit_built")
            .map(|v| *v as f64)
            .unwrap_or_else(|| {
                self.units
                    .values()
                    .filter(|u| u.owner == trained_by)
                    .map(|u| &self.rules.units[u.kind])
                    .filter(|spec| spec.arms_cities())
                    .map(|spec| spec.strength)
                    .fold(20.0, f64::max)
            })
            .max(self.start_strengths(trained_by).0);
        let garrison = self
            .unit_ids_at(pos)
            .iter()
            .filter_map(|id| {
                let u = &self.units[id];
                let spec = &self.rules.units[u.kind];
                (u.owner == owner
                    && spec.class == "military"
                    && spec.domain.as_deref() != Some("air"))
                .then(|| {
                    spec.strength + self.unit_formation_bonus(u)
                        - wounded_penalty(u.hp) * self.share_of_wounds_felt(owner)
                })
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
            && self.foreign_governor_effect(city, crate::name!("city_siege_immunity")) <= 0.0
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
            let mut yields = self.paying_tile_yields_with_tables(
                tables,
                pos,
                None,
                tile,
                false,
                false,
                None,
                |_| {},
            );
            if tile.drought {
                self.apply_drought_food_penalty(tile, &mut yields);
            }
            yields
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

    #[inline]
    fn is_a_preserve(&self, tile: &crate::world::Tile, names: &CityYieldNames) -> bool {
        tile.district
            .is_some_and(|district| self.district_is_family(district, names.preserve))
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
                        || (!data.has_any_preserve && self.is_a_preserve(tile, names))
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
                if cached.data.tile_count == tile_count && cached.data.rules.as_ptr() == rules_ptr {
                    if cached.epoch == epoch && cached.write_chain == write_chain {
                        return Arc::clone(cached);
                    }
                    // When only a small set of tiles was written since `cached`,
                    // inspect only those tiles; if none toggled `feature_has_adj`,
                    // `nazca_line`, `hacienda`, `outback_station`, `seastead` or a
                    // Preserve, reuse the existing bitset without scanning the whole map.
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
        let mut has_any_preserve = false;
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
            has_any_preserve |= self.is_a_preserve(tile, names);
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
            rules: Arc::downgrade(&self.rules),
            has_any,
            has_any_hacienda,
            has_any_outback,
            has_any_seastead,
            has_any_preserve,
            bits,
            triggers,
        })
    }

    #[cold]
    #[inline(never)]
    fn apply_drought_food_penalty(&self, tile: &crate::world::Tile, yields: &mut Yields) {
        let city = tile.owner_city.and_then(|city| self.cities.get(&city));
        if city.is_none_or(|city| !self.keeps_its_food_in_a_drought(city)) {
            yields.food = (yields.food - 1.0).max(0.0);
        }
    }

    /// What the plot pays anybody but for a drought, which comes last
    /// ([`Self::apply_drought_food_penalty`]). In the game's order (`af53b4` in its
    /// library): the plot's own ground, feature, silt, resource and improvement, then the
    /// least a City Center has, and only then what its neighbours and its owner add. So a
    /// city in the Desert beside Yosemite has 3 Food, and one with Petra 4.
    #[allow(clippy::too_many_arguments)]
    #[inline]
    fn paying_tile_yields_with_tables(
        &self,
        tables: &WorkedYieldTables,
        pos: Pos,
        tile_index: Option<usize>,
        tile: &crate::world::Tile,
        city_center: bool,
        need_visit: bool,
        adj_mask: Option<&AdjYieldNeighborMask>,
        mut visit: impl FnMut(&crate::world::Tile),
    ) -> Yields {
        let mut yields = tables.worked_tile_yields(&self.rules, tile);
        self.add_age_wonder_yields(tile, &mut yields);
        let mut ground_doubled = false;
        let mut from_neighbors = Yields::default();
        let mut adjacent = |neighbor: &crate::world::Tile| {
            if let Some(feature) = neighbor.feature {
                let id = feature.id() as usize;
                if tables.feature_has_adj.get(id).copied().unwrap_or(false) {
                    if let Some(info) = tables.feature_info_ref(feature) {
                        from_neighbors.add(info.adjacent_yields);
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
        if city_center {
            yields.food = yields.food.max(CITY_CENTER_FOOD);
            yields.production = yields.production.max(CITY_CENTER_PRODUCTION);
        }
        yields.add(from_neighbors);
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
                        || self.emissary_minor(pid).is_some()
                        || (!player.governor_roster.is_empty()
                            && player
                                .governor_roster
                                .get_interned(CityYieldNames::get().amani)
                                .is_some_and(|s| {
                                    s.city.is_some() && self.turn >= s.disabled_until
                                })))))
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
            // Improvement_BonusYieldChanges in the league's tree_effects.
            ImpYieldKind::Chemamull => {
                yields.production += self.tree_effect(pid, crate::name!("chemamull_production"));
            }
            ImpYieldKind::GeothermalPlant => {
                yields.production +=
                    self.tree_effect(pid, crate::name!("geothermal_plant_production"));
                yields.science += self.tree_effect(pid, crate::name!("geothermal_plant_science"));
            }
            ImpYieldKind::Conuco => self.conuco_yields(pid, pos, tile, yields),
            ImpYieldKind::HuntersHouse => self.hunters_house_yields(pid, pos, tile, yields),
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
                if !self.base_ruleset.uses_bbg()
                    || self.players[pid].techs.contains(&crate::name!("masonry"))
                {
                    yields.gold += adjacent
                        * self.rules.improvements["great_wall"]
                            .effects
                            .get("adjacent_great_wall_gold")
                            .copied()
                            .unwrap_or(0.0);
                }
                // Qin's two additional plot modifiers each test for any
                // adjacent wall. Two neighbors still qualify only once.
                if adjacent > 0.0
                    && self.base_ruleset.uses_bbg()
                    && self.led_by_the_first_emperor(pid)
                {
                    yields.gold += 1.0;
                    yields.faith += 1.0;
                } else if adjacent > 0.0
                    && self.base_ruleset.uses_bbg()
                    && self.owns_civ_unique(pid, "China")
                    && self.leader_yields(pid, LeaderYields::Yongle).is_some()
                {
                    // BBG_YONGLE_WALL_FOOD_ADJACENT is the only attached Food row.
                    yields.food += 1.0;
                }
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
                yields.gold += self.tree_effect(pid, crate::name!("golf_course_gold"));
                yields.culture += self.tree_effect(pid, crate::name!("golf_course_culture"));
                let effects = &self.rules.improvements["golf_course"].effects;
                for neighbor in self.nbrs(pos) {
                    let adjacent = &self.map.tiles[&neighbor];
                    if self.city_at(neighbor).is_some() {
                        yields.gold += effects
                            .get("adjacent_city_center_gold")
                            .copied()
                            .unwrap_or(0.0);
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
                if self.base_ruleset.uses_bbg() {
                    yields.science += self.tree_effect(pid, crate::name!("mission_science"));
                } else if self.players[pid]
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
                yields.culture += self.kinds_of_terrain_settled(pid) as f64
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
                if self.base_ruleset.uses_bbg() {
                    yields.food += self.tree_effect(pid, crate::name!("stepwell_food"));
                } else if self.players[pid]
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

    /// What a job a Builder is offered does: the change in what the tile pays a
    /// turn, and what a clearing or a harvest pays once.
    pub(crate) fn builder_job_change(
        &self,
        pid: usize,
        pos: Pos,
        job: Name,
    ) -> (Yields, BTreeMap<String, f64>) {
        let tile = &self.map.tiles[&pos];
        let mut after = *tile;
        match job.as_str() {
            "chop_woods" | "chop_rainforest" | "clear_marsh" => after.feature = None,
            "harvest_resource" => after.resource = None,
            "plant_woods" => after.feature = Some(crate::name!("forest")),
            _ => {
                return (
                    self.improvement_yield_change(pid, pos, job),
                    BTreeMap::new(),
                )
            }
        }
        let once = self.builder_operation_payout(pid, pos, &job);
        let mut gain = self.player_tile_yields(pid, pos, &after);
        gain.add_scaled(self.player_tile_yields(pid, pos, tile), -1.0);
        (gain, once.into_iter().collect())
    }

    /// CIVVIS's own tile model, before any host correction: what
    /// [`Self::workable_tile_yields`] pays on a native game, and the number the
    /// mirror measures the host's per-plot export against.
    pub fn modeled_tile_yields(&self, pos: Pos) -> Yields {
        self.memo.tile_yields.remembered(pos, || {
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

    /// An omniscient observation reads yields and appeal across the entire
    /// map. Reserve the active yield memo once and batch the appeal queries
    /// that do not need city or player modifiers.
    pub(crate) fn prepare_map_tile_queries(&self) {
        if let Some(mut yields) = self.memo.tile_yields.entries() {
            let more = self.map.tiles.len().saturating_sub(yields.len());
            yields.reserve(more);
        }
        self.prepare_unowned_appeal();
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
        if let Some(yields) = self.memo.yields.get(&cid) {
            return yields;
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
        self.memo.yields.keep(cid, yields);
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
    /// spectator session does, for the length of one seat's turn, and the live
    /// Civilization VI seat for the length of one plan; the gene screen and
    /// `simulate` do not, and play exactly as they did.
    ///
    /// [`Game::audit_rival_yields`] checks the answers: with it on, every
    /// reused yield is derived again and compared. It cannot check for a
    /// caller like the policy trace, which is why `site_bench`'s tests also
    /// play the same seed with and without and compare the saves.
    pub fn keep_rival_yields(&mut self, on: bool) {
        self.query_memo.keeps_rival_yields.set(on);
        if on && audits_every_game() {
            self.audit_rival_yields(true);
        }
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
        trail(format!("board_written {:p}", self));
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
    /// costs more than keeping nothing would. `CIVVIS_KEPT_YIELDS_AUDIT=1` has it on in
    /// every game that keeps yields, for `tools/self_checks.py`. There it checks one turn in
    /// three, which three games in a row share out, and not after a unit's steps, three
    /// orders in four: the next other order's check finds what they left, and names itself.
    pub fn audit_rival_yields(&mut self, on: bool) {
        (self.query_memo.audits_rival_yields).set(on || audits_every_game());
    }

    pub(in crate::game) fn audits_kept_yields(&self) -> bool {
        self.query_memo.audits_rival_yields.get()
            && (!audits_every_game() || (self.seed.wrapping_add(self.turn.into())) % 3 == 0)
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
        if self.audits_kept_yields() {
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
        if self.audits_kept_yields() {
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
        if self.audits_kept_yields() {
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
        if self.audits_kept_yields() {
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
        if self.audits_kept_yields() {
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
        if self.audits_kept_yields() {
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
        if self.audits_kept_yields() {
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
        if self.audits_kept_yields() {
            memo.auditing_rival_yields.set(true);
            let fresh = {
                let _memo = self.query_memo();
                self.amenity_kinds_uncached(pid)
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
        if self.audits_kept_yields() {
            memo.auditing_rival_yields.set(true);
            let fresh = {
                let _memo = self.query_memo();
                self.district_yields_uncached(dname, dpos)
            };
            memo.auditing_rival_yields.set(false);
            if fresh != kept {
                let trace = std::backtrace::Backtrace::force_capture().to_string();
                let frames: Vec<&str> = (trace.lines())
                    .filter(|line| line.contains("civvis"))
                    .take(40)
                    .collect();
                panic!(
                    "a kept district yield went stale: district {dname} at {dpos:?} in city {cid} of \
                     seat {owner} on turn {} while seat {} acts. Kept {kept:?}, board gives {fresh:?}.\n\
                     NOW {}\nFRAMES {}\nTRAIL {}",
                    self.turn,
                    self.current,
                    self.nan_madol_now(),
                    frames.join(" < "),
                    TRAIL.with(|t| t.borrow().iter().cloned().collect::<Vec<_>>().join("\n  ")),
                );
            }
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
            if self.audits_kept_yields() && dname == crate::name!("entertainment_complex") {
                trail(format!(
                    "keep city {cid} culture {} {}",
                    ys.culture,
                    self.nan_madol_now()
                ));
            }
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
        let center = self.modeled_tile_yields(city.pos);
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
        self.city_yields_noted(cid, weights, apply_observation, &mut NoNotes)
    }

    /// [`Self::city_yields_inner`], telling `notes` what each source paid.
    pub(in crate::game) fn city_yields_noted<N: Notes>(
        &self,
        cid: u32,
        weights: Option<Yields>,
        apply_observation: bool,
        notes: &mut N,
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
            let granted = Yields {
                production: f64::from(self.tactics.production),
                ..Yields::default()
            };
            notes.flat(PaidBy::CityCenter, &granted);
            return granted;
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
        let ys = self.city_yields_before_districts_with_cs(
            cid,
            weights,
            Some(cs_mask),
            tables,
            names,
            notes,
        );
        let base =
            self.city_yields_from_districts_to_palace_with_cs(cid, ys, Some(cs_mask), names, notes);
        self.city_yields_for_order_with_cs(
            cid,
            base,
            apply_observation,
            None,
            Some(cs_mask),
            tables,
            names,
            notes,
        )
    }

    /// What each worked tile and each specialist pays, for the notes alone.
    /// The tiles go under what has been built on them. A city's own rules can
    /// add to a tile, and that stays with the tiles as a whole.
    #[cold]
    #[inline(never)]
    fn note_the_citizens_work<N: Notes>(&self, city: &City, notes: &mut N) {
        let plan = self.city_citizen_plan(city.id);
        for &at in &plan.worked_tiles {
            let tile = &self.map.tiles[&at];
            let by = match tile.improvement {
                _ if self.tile_is_natural_wonder(tile) => PaidBy::NaturalWonders,
                Some(improvement) if !tile.pillaged => PaidBy::Improvement(improvement),
                _ => PaidBy::Tiles,
            };
            notes.part(by, self.workable_tile_yields(at));
        }
        let jobs = self.city_specialist_jobs(city);
        for family in &plan.specialists {
            if let Some((_, paid)) = jobs.iter().find(|(district, _)| district == family) {
                notes.part(PaidBy::Specialists, *paid);
            }
        }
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
        self.city_yields_before_districts_with_cs(cid, weights, None, tables, names, &mut NoNotes)
    }

    fn city_yields_before_districts_with_cs<N: Notes>(
        &self,
        cid: u32,
        weights: Option<Yields>,
        cs_mask: Option<u16>,
        tables: &WorkedYieldTables,
        names: &CityYieldNames,
        notes: &mut N,
    ) -> Yields {
        let city = &self.cities[&cid];
        let player = &self.players[city.owner];
        let is_major = player.is_major();
        let mut tile_bonuses: Option<CityTileBonuses> = None;
        let mut ys = Yields::default();
        let center_idx = self.map.tiles.index_of(city.pos);
        let center_tile = match center_idx {
            Some(idx) => &self.map.tiles.values().as_slice()[idx],
            None => &self.map.tiles[&city.pos],
        };
        let center = {
            let mut kept_yields = self.memo.tile_yields.entries();
            self.workable_tile_yields_for_city_with_memo(
                city,
                city.pos,
                center_idx,
                center_tile,
                tables,
                &mut tile_bonuses,
                kept_yields.as_deref_mut(),
                !self.observed_tile_yield_adjustments.is_empty(),
                cs_mask,
            )
        };
        ys.add(center);
        if self.league_founding_capital(city) {
            ys.production += self.league_capital_production(city.owner, center_tile);
        } else if self.duel_trades == Some(DuelTrades::CplFfa) {
            self.ffa_capital_minimum(city, center_tile, &mut ys);
        }
        if is_major {
            ys.add(self.leader_center_yields(city.owner, city.pos));
        }
        notes.flat(PaidBy::CityCenter, &ys);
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
                &mut tile_bonuses,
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
        if N::KEPT {
            self.note_the_citizens_work(city, notes);
        }
        notes.flat(PaidBy::Tiles, &ys);
        ys.gold += 0.5 * (city.pop as f64 - employed as f64).max(0.0);
        notes.flat(PaidBy::Unemployed, &ys);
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
        let names = CityYieldNames::get();
        self.city_yields_from_districts_to_palace_with_cs(cid, ys, None, names, &mut NoNotes)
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
        let pays = |pos: Pos| coastal(pos) && !city.sunk_land.is_inland_to_nan_madol(pos);
        if pays(city.pos) {
            ys.culture += 2.0;
        }
        for wonder_pos in self.wonder_plots(city) {
            if pays(wonder_pos) {
                ys.culture += 2.0;
            }
        }
    }

    #[cold]
    #[inline(never)]
    fn add_city_wonders_non_regional_yields<N: Notes>(
        &self,
        city: &City,
        ys: &mut Yields,
        notes: &mut N,
    ) {
        let tables = worked_yield_tables(&self.rules);
        let qin = self.base_ruleset.uses_bbg() && self.led_by_the_first_emperor(city.owner);
        for (&wonder, _) in city.working_wonders() {
            if qin {
                ys.food += 1.0;
            }
            if let Some(wy) = tables.wonder_non_regional_yield(wonder) {
                ys.add(wy);
            } else if (wonder.id() as usize) >= tables.wonder_non_regional_slot.len() {
                let spec = &self.rules.wonders[wonder];
                if spec.regional_range <= 0 {
                    ys.add(spec.yields);
                }
            }
            notes.flat(PaidBy::Wonder(wonder), ys);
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
            .memo
            .housed_works
            .peek(&city.owner)
            .is_some_and(|by_city| !by_city.contains_key(&cid));
        if known_no_works {
            return;
        }
        if let Some(works) = self.housed_great_works(city.owner).get(&cid) {
            let mut relic_faith: Option<f64> = None;
            let anshan = (cs_mask & CS_BONUS_ANSHAN) != 0
                && !(self.base_ruleset.uses_bbg()
                    && matches!(
                        self.observed_leader_types
                            .get(&city.owner)
                            .map(String::as_str),
                        Some("LEADER_ELEANOR_ENGLAND" | "LEADER_ELEANOR_FRANCE")
                    ));
            for (kind, count) in works {
                let count = *count as f64;
                match kind.as_str() {
                    "writing" | "art" | "religious_art" | "artifact" | "music" | "any" => {
                        ys.culture += self.rules.parameters.great_work(kind).culture * count
                    }
                    "relic" => {
                        let per_relic = *relic_faith.get_or_insert_with(|| {
                            let printed = self.rules.parameters.great_work("relic").faith;
                            let base = if (cs_mask & CS_BONUS_KANDY) != 0 {
                                1.5 * printed
                            } else {
                                printed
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

    fn city_yields_from_districts_to_palace_with_cs<N: Notes>(
        &self,
        cid: u32,
        mut ys: Yields,
        precomputed_cs_mask: Option<u16>,
        names: &CityYieldNames,
        notes: &mut N,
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
                    let mut wanted = CS_BONUS_NAN_MADOL | CS_BONUS_JERUSALEM;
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
                    notes.flat(PaidBy::District(dname), &ys);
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
        if (cs_mask & CS_BONUS_NAN_MADOL) != 0 && !self.base_ruleset.uses_bbg() {
            self.add_nan_madol_coastal_culture(city, names, &mut ys);
        }
        if (cs_mask & CS_BONUS_JERUSALEM) != 0
            && self.base_ruleset.uses_bbg()
            && self.city_has_active_district_family(city, names.holy_site)
        {
            ys.gold += 1.0;
        }
        notes.flat(PaidBy::Suzerain, &ys);
        self.add_building_yields_noted(city, &mut ys, notes);
        let skip_regional = self
            .memo
            .regional_slots
            .peek(&city.owner)
            .is_some_and(|slots| slots.is_empty());
        if !skip_regional {
            ys.add(self.regional_building_effects(city).0);
            if N::KEPT {
                for (building, paid) in self.regional_building_sources(city) {
                    notes.part(PaidBy::Regional(building), paid);
                }
            }
            notes.flat(PaidBy::Other, &ys);
        }
        if !city.wonders.is_empty() {
            self.add_city_wonders_non_regional_yields(city, &mut ys, notes);
        }
        if self.cities.player_has_any_wonder(city.owner) {
            ys.add(self.regional_wonder_effects(city).0);
            notes.flat(PaidBy::FarWonders, &ys);
        }
        // Products are economic Great Works: only Products backed by active
        // Stock Exchange/Seaport slots yield or confer their Industry effect.
        if !city.products.is_empty() {
            ys.add(self.city_product_yields(city));
            notes.flat(PaidBy::Products, &ys);
        }
        if may_have_great_works {
            self.add_housed_great_works_yields(cid, city, cs_mask, names, &mut ys);
            notes.flat(PaidBy::GreatWorks, &ys);
        }
        ys.science +=
            (self.rules.parameters.science_percentage_yield_per_pop / 100.0) * f64::from(city.pop);
        ys.culture += 0.3 * city.pop as f64;
        notes.flat(PaidBy::Population, &ys);
        ys
    }

    /// Continue the same non-arena city calculation in its original order.
    pub(crate) fn city_yields_from_palace(
        &self,
        cid: u32,
        ys: Yields,
        apply_observation: bool,
    ) -> Yields {
        self.city_yields_for_order(cid, ys, apply_observation, None)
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

    fn city_yields_for_order(
        &self,
        cid: u32,
        ys: Yields,
        apply_observation: bool,
        order: Option<OrderKind>,
    ) -> Yields {
        let tables = worked_yield_tables(&self.rules);
        let names = CityYieldNames::get();
        self.city_yields_for_order_with_cs(
            cid,
            ys,
            apply_observation,
            order,
            None,
            tables,
            names,
            &mut NoNotes,
        )
    }

    #[cold]
    #[inline(never)]
    fn add_johannesburg_production(&self, city: &City, names: &CityYieldNames, ys: &mut Yields) {
        let techs = &self.players[city.owner].techs;
        let resources = self.resources_improved_in(city);
        let industrial = techs.contains(&names.industrialization);
        if self.base_ruleset.uses_bbg() {
            // Each of the three BBG requirement sets matches any improved
            // member of its class. Another kind in that class adds nothing.
            let tables = worked_yield_tables(&self.rules);
            let mut classes = 0u8;
            for &(resource, _) in resources.iter() {
                let class = tables.class_of(Some(resource));
                if class != 0 {
                    classes |= 1 << class;
                }
            }
            let ballistics = techs.contains(&crate::name!("ballistics"));
            let per_class = 1 + u32::from(industrial) + u32::from(ballistics);
            ys.production += f64::from(per_class * classes.count_ones());
        } else {
            let per_resource = if industrial { 2.0 } else { 1.0 };
            ys.production += per_resource * resources.len() as f64;
        }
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
                iys.production += self.emergency_route_production(route.owner, city.owner);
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
                    iys.add(alliance.route_yields());
                }
            }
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

    /// Whether a belief of these rules pays a city by its followers alone, as the
    /// Work Ethic of the two older rule sets does.
    pub(super) fn a_belief_pays_by_follower(&self) -> bool {
        worked_yield_tables(&self.rules).belief_pays_by_follower
    }

    /// Adds what the city's religion pays to `ys`, and returns the percentage of
    /// Production it adds.
    #[inline(never)]
    fn add_religion_belief_city_yields(
        &self,
        city: &City,
        tables: &WorkedYieldTables,
        names: &CityYieldNames,
        ys: &mut Yields,
    ) -> f64 {
        let majority = self.city_religion(city);
        let beliefs = majority
            .and_then(|religion| self.religion_founder(religion))
            .map_or(&[][..], |founder| &self.players[founder].religion_beliefs);
        let dharma = self.gains_every_follower_belief(city.owner);
        if beliefs.is_empty() && !dharma {
            return 0.0;
        }
        let need_buildings = !city.buildings.is_empty();
        let need_wonders = !city.wonders.is_empty();
        let need_districts = !city.districts.is_empty();
        let mut choral_music = 0.0;
        let mut shrine = Yields::default();
        let mut temple = Yields::default();
        let mut wonder_faith = 0.0;
        let mut work_ethic = 0.0;
        let mut follower_production_pct = 0.0;
        let mut add = |religion: &str, belief: Name| {
            if let Some(row) = tables.belief_city_yield(belief) {
                if row[9] != 0.0 {
                    follower_production_pct += row[9] * self.followers_shown_in(city, religion);
                }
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
        let wait = self.beliefs_wait(city);
        // BBG adds this grant to every Follower belief. Its amount counts
        // the city's entire population, even when only a majority converted.
        if !wait
            && self.base_ruleset.uses_bbg()
            && self.seats_mvemba(city.owner)
            && beliefs
                .iter()
                .any(|&b| self.rules.beliefs.follower.get_interned(b).is_some())
        {
            ys.gold += f64::from(city.pop);
            ys.culture += 0.2 * f64::from(city.pop);
        }
        for &belief in beliefs.iter().filter(|_| !wait) {
            add(majority.unwrap_or_default(), belief);
        }
        if dharma {
            self.each_minority_follower_belief(city, |religion, belief, _| add(religion, belief));
        }
        if wait && need_districts && !self.holy_site_beliefs_wait(city) {
            let rows = (beliefs.iter()).filter_map(|&belief| tables.belief_city_yield(belief));
            work_ethic += rows.map(|row| row[4]).sum::<f64>();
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
        follower_production_pct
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
            let districts = self.working_specialty_districts(city) as f64;
            // BBG 7.5.1 modifies DISTRICTCULTURE and adds DISTRICTGOLD.
            if self.base_ruleset.uses_bbg() {
                ys.culture += 2.0 * districts;
                ys.gold += districts;
            } else {
                ys.culture += districts;
            }
        }
        ys.production += self.drums_production(city);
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
            ys.faith += specialty_faith * self.working_specialty_districts(city) as f64;
        }
        let power_plant_prod = gov.power_plant_production;
        let local = |building, effect: Name| {
            if self.city_has_active_building_family(city, building) {
                self.governor_effect(city.owner, city.id, effect)
            } else {
                0.0
            }
        };
        if gov.campus_buildings {
            ys.science += local(crate::name!("library"), crate::name!("library_science"))
                + local(
                    crate::name!("university"),
                    crate::name!("university_science"),
                )
                + local(
                    crate::name!("research_lab"),
                    crate::name!("research_lab_science"),
                );
        }
        if gov.industry_buildings {
            ys.production += local(
                crate::name!("workshop"),
                crate::name!("workshop_production"),
            ) + local(names.factory, crate::name!("factory_production"));
        }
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
    fn add_cs_bonus_yield_pct(&self, city: &City, cs_mask: u16, pct: &mut Yields) {
        if (cs_mask & CS_BONUS_GENEVA) != 0
            && !self.base_ruleset.uses_bbg()
            && !self.at_war_with_a_major(city.owner)
        {
            pct.science += 15.0;
        }
        if (cs_mask & CS_BONUS_TARUGA) != 0 {
            // +5% Science per *different* improved Strategic resource the
            // city has, so two Iron mines are one resource, not two. Any
            // improvement will do, as for Hattusa
            // (`REQUIREMENT_CITY_HAS_RESOURCE_TYPE_IMPROVED`), on a resource its
            // player can see.
            pct.science += 5.0 * self.kinds_improved_in(city, "strategic") as f64;
        }
    }

    #[cold]
    #[inline(never)]
    fn add_ongoing_project_yields(&self, city: &City, project: Name, ys: &mut Yields) {
        if let Some(spec) = self.rules.projects.get(project) {
            if self.project_has_active_district(city, spec) {
                let work = self.project_work_this_turn(city, project, ys.production);
                for (kind, percent) in &spec.ongoing_yields {
                    let amount = work * project_work::share_of_the_work(*percent);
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
    fn city_yields_for_order_with_cs<N: Notes>(
        &self,
        cid: u32,
        mut ys: Yields,
        apply_observation: bool,
        order: Option<OrderKind>,
        precomputed_cs_mask: Option<u16>,
        tables: &WorkedYieldTables,
        names: &CityYieldNames,
        notes: &mut N,
    ) -> Yields {
        let city = &self.cities[&cid];
        let player = &self.players[city.owner];
        let is_major = player.is_major();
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
                notes.flat(PaidBy::Palace, &ys);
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
        notes.flat(PaidBy::Policies, &ys);
        // A civilization whose signature ability is a flat yield in every city
        // pays it here, once per city, alongside the policy that does the same.
        let mut civ_science_pct = 0.0;
        let mut happy_science = 0.0;
        let mut happy_production = 0.0;
        let mut leader = None;
        if is_major {
            let civ = self.civ6_place(city.owner);
            if let Some(Some(cy)) = civ.and_then(|place| tables.civ_city_yields.get(place)) {
                ys.food += cy.city_food;
                ys.production += cy.city_production;
                ys.gold += cy.city_gold;
                ys.science += cy.city_science;
                ys.culture += cy.city_culture;
                ys.faith += cy.city_faith;
                civ_science_pct = cy.science_pct;
                happy_science = cy.happy_science_pct;
                happy_production = cy.happy_production_pct;
                leader = cy
                    .leader
                    .and_then(|row| self.leader_yields(city.owner, row));
            }
        }
        notes.flat(PaidBy::Civilization, &ys);
        let cs_mask = match precomputed_cs_mask {
            Some(mask) => mask,
            None => {
                let mut wanted = CS_BONUS_JOHANNESBURG | CS_BONUS_GENEVA | CS_BONUS_TARUGA;
                if !self.routes.is_empty() {
                    wanted |= CS_BONUS_SINGAPORE
                        | CS_BONUS_CHINGUETTI
                        | CS_BONUS_HUNZA
                        | CS_BONUS_KUMASI
                        | CS_BONUS_VENICE
                        | CS_BONUS_MOGADISHU;
                }
                self.city_yield_cs_bonus_mask(city.owner, wanted)
            }
        };
        if (cs_mask & CS_BONUS_JOHANNESBURG) != 0 {
            self.add_johannesburg_production(city, names, &mut ys);
        }
        if (cs_mask & CS_BONUS_SINGAPORE) != 0 && !self.base_ruleset.uses_bbg() {
            self.add_singapore_production(cid, city, &mut ys);
        }
        notes.flat(PaidBy::Suzerain, &ys);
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
            notes.flat(PaidBy::Policies, &ys);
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
            self.amani_route_bonus(city, &mut ys);
            notes.flat(PaidBy::TradeRoutes, &ys);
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
        self.expanded_city_yields(city, &mut ys);
        notes.flat(PaidBy::Civilization, &ys);
        // BBG Citadel of God attaches to cities, including the post itself,
        // when their center is within six tiles and they have a Holy Site.
        if self.base_ruleset.uses_bbg() && !player.governor_roster.is_empty() {
            if let Some(post) = self.established_governor_city(city.owner, crate::name!("moksha")) {
                if self.wdist(self.cities[&post].pos, city.pos) <= 6
                    && self.city_has_district_family(city, crate::name!("holy_site"))
                {
                    ys.faith += self.governor_effect(
                        city.owner,
                        post,
                        crate::name!("nearby_holy_site_faith"),
                    );
                }
            }
        }
        let est_gov =
            self.city_established_governor_yield_effects(city.owner, city.id, tables, names);
        if incoming_foreign_routes > 0.0 {
            let arrival = self.leader_foreign_arrival(city.owner);
            iys.gold +=
                incoming_foreign_routes * (arrival.gold + city.great_person_foreign_route_gold);
            iys.culture += incoming_foreign_routes * arrival.culture;
            if let Some(policy) = self.congress_side_on("trade_policy", city.owner) {
                iys.gold += policy.host_route_gold * incoming_foreign_routes;
            }
            if !city.wonders.is_empty() && city.wonder_works(&names.university_of_sankore) {
                iys.science += incoming_foreign_routes
                    * self.rules.wonders[names.university_of_sankore]
                        .effects
                        .get_name(names.incoming_route_city_science)
                        .unwrap_or(0.0);
            }
        }
        if incoming_routes > 0.0 {
            iys.gold += incoming_routes * self.leader_arrival_gold(city);
        }
        if iys != Yields::default() {
            notes.flat(PaidBy::Governors, &ys);
            ys.add(self.with_arrival_percents(city.owner, iys));
            notes.flat(PaidBy::TradeRoutes, &ys);
        }
        if let Some(gov) = est_gov {
            if gov.incoming_foreign_trade_gold != 0.0 {
                let passing = incoming_foreign_routes + self.foreign_routes_through(city);
                ys.gold += passing * gov.incoming_foreign_trade_gold;
                if self.base_ruleset.uses_bbg() && passing > 0.0 {
                    // Foreign Exchange uses the same routes as Land Acquisition,
                    // including a foreign route that continues beyond this city.
                    let mut bonus =
                        self.governor_effect(city.owner, cid, crate::name!("foreign_exchange"));
                    if player.techs.contains(&crate::name!("economics")) {
                        bonus += self.governor_effect(
                            city.owner,
                            cid,
                            crate::name!("economics_foreign_exchange"),
                        );
                    }
                    ys.science += passing * bonus;
                    ys.culture += passing * bonus;
                }
            }
        }
        notes.flat(PaidBy::Governors, &ys);
        if !player.is_minor {
            ys.add(self.envoy_yields_with_palace(city.owner, city, has_palace));
            notes.flat(PaidBy::Envoys, &ys);
        }
        let mut follower_production_pct = 0.0;
        if !city.pressure.is_empty()
            && (!city.buildings.is_empty()
                || !city.wonders.is_empty()
                || !city.districts.is_empty()
                || tables.belief_pays_by_follower
                || (self.base_ruleset.uses_bbg() && self.seats_mvemba(city.owner)))
        {
            follower_production_pct =
                self.add_religion_belief_city_yields(city, tables, names, &mut ys);
            notes.flat(PaidBy::Beliefs, &ys);
        }
        if !city.districts.is_empty()
            && !player.dedications.is_empty()
            && matches!(player.age.as_str(), "golden" | "heroic")
        {
            self.add_golden_dedication_city_yields(city, player, names, &mut ys);
            notes.flat(PaidBy::Dedications, &ys);
        }
        let eff = self.gov_effects(city.owner);
        ys.production += eff.production_per_pop * city.pop as f64;
        ys.faith += eff.faith_per_pop * city.pop as f64;
        if eff.culture_per_district != 0.0 {
            ys.culture += eff.culture_per_district * self.working_specialty_districts(city) as f64;
        }
        if let Some(gov) = est_gov {
            // Theocracy and Communism pay for a Governor once established,
            // not from arrival: 79 of 79 live postings, 2026-12-24.
            ys.production += eff.governor_production_per_pop * city.pop as f64;
            ys.faith += eff.governor_faith_per_pop * city.pop as f64;
            notes.flat(PaidBy::Government, &ys);
            ys.science += gov.science_per_pop * city.pop as f64;
            ys.culture += gov.culture_per_pop * city.pop as f64;
            ys.gold += gov.gold_per_pop * city.pop as f64;
            if gov.specialty_district_faith != 0.0
                || gov.power_plant_production != 0.0
                || gov.campus_buildings
                || gov.industry_buildings
                || gov.renewable_gold != 0.0
            {
                self.add_governor_special_city_yields(city, gov, names, &mut ys);
            }
            notes.flat(PaidBy::Governors, &ys);
            if self.base_ruleset.uses_bbg() {
                // The league's Audience Chamber: `GOV_TALL_FOOD_BUFF`.
                ys.food += self.paid_to_a_governed_city(city, crate::name!("governor_city_food"));
                notes.flat(PaidBy::FarBuildings, &ys);
            }
        }
        notes.flat(PaidBy::Government, &ys);
        if city.keepsakes.holy_site_science != 0 {
            // Hildegard of Bingen, Scripture's doubling included.
            ys.science += self.holy_site_faith_adjacency(city);
            notes.flat(PaidBy::GreatPeople, &ys);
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
        notes.flat(PaidBy::Government, &ys);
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
        pct.production += eff.production_pct + district_production_pct + follower_production_pct;
        pct.science += eff.science_pct;
        pct.gold += eff.gold_pct;
        if by_holdings {
            self.add_government_holding_pct(city, &eff, names, &mut pct);
        }
        if N::KEPT {
            let production = follower_production_pct;
            let paid = Yields {
                production,
                ..Yields::default()
            };
            notes.percent_part(PaidBy::Beliefs, paid);
        }
        if let Some(gov) = est_gov {
            pct.gold += eff.governor_gold_pct;
            notes.percent(PaidBy::Government, &pct);
            pct.science += gov.science_pct;
            pct.culture += gov.culture_pct;
            notes.percent(PaidBy::Governors, &pct);
        }
        notes.percent(PaidBy::Government, &pct);
        if let Some(row) = leader {
            self.add_leader_yield_pct(row, city, &mut pct);
        }
        self.expanded_city_percentages(city, &mut pct);
        notes.percent(PaidBy::Civilization, &pct);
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
            notes.percent(PaidBy::Policies, &pct);
        }
        let has_any_wonder = self.cities.player_has_any_wonder(city.owner);
        if !city.wonders.is_empty() {
            self.add_city_local_wonder_pct(city, tables, &mut pct);
        }
        let mut foreign_continent: Option<bool> = None;
        if has_any_wonder {
            self.add_empire_wonder_city_pct(city, player, names, &mut foreign_continent, &mut pct);
        }
        notes.percent(PaidBy::FarWonders, &pct);
        if !player.counters.is_empty()
            && player
                .counters
                .get("warlords_throne_until")
                .is_some_and(|until| *until >= self.turn as i64)
        {
            self.add_warlords_throne_pct(city, names, &mut pct);
            notes.percent(PaidBy::Building(crate::name!("warlords_throne")), &pct);
        }
        if self.macedon_conquest_active(city.owner) {
            pct.production += 20.0;
        }
        if player.counters.has_leader_war() {
            pct.production += self.leader_war_production_pct(city.owner);
        }
        notes.percent(PaidBy::Civilization, &pct);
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
            notes.percent(PaidBy::Policies, &pct);
        }
        if !city.products.is_empty()
            || (!self.game_modes.is_empty() && self.game_mode("monopolies"))
        {
            let economic_yields = self.city_resource_industry_effects(city).city_yield_pct;
            pct.add(economic_yields);
            notes.percent(PaidBy::Products, &pct);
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
        notes.percent(PaidBy::Civilization, &pct);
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
            notes.percent(PaidBy::GreatPeople, &pct);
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
        let order = order.unwrap_or_else(|| OrderKind::of(city.queue.first()));
        if N::KEPT {
            let unrest = (Self::loyalty_yield_mult(city.loyalty) - 1.0) * 100.0;
            let paid = Yields {
                food: 0.0,
                production: unrest,
                gold: unrest,
                science: unrest,
                culture: unrest,
                faith: unrest,
            };
            notes.percent_part(PaidBy::Loyalty, paid);
            let mut toward = Speeds::default();
            self.order_production_pct_noted(city, order, &mut toward);
            for (by, production) in toward.added {
                let paid = Yields {
                    production,
                    ..Yields::default()
                };
                notes.percent_part(by, paid);
            }
        }
        pct.production += self.order_production_pct(city, order);
        pct.gold += band;
        pct.science += band;
        pct.culture += band;
        pct.faith += band;
        notes.percent(PaidBy::Happiness, &pct);
        // `MINOR_CIV_PRODUCTION_PENALTY`: a city-state's cities carry -50%
        // Production in the same additive sum.
        if player.is_minor && !player.is_barbarian {
            pct.production -= 50.0;
            notes.percent(PaidBy::Civilization, &pct);
        }
        if (cs_mask & (CS_BONUS_GENEVA | CS_BONUS_TARUGA)) != 0 {
            self.add_cs_bonus_yield_pct(city, cs_mask, &mut pct);
            notes.percent(PaidBy::Suzerain, &pct);
        }
        if has_any_wonder {
            self.add_kilwa_yield_pct(city, &mut pct);
            notes.percent(PaidBy::FarWonders, &pct);
        }
        // The difficulty handicap is one more term of the same sum.
        let handicap = self.handicap_yield_pct(city.owner);
        pct.production += handicap.production;
        pct.gold += handicap.gold;
        pct.science += handicap.science;
        pct.culture += handicap.culture;
        pct.faith += handicap.faith;
        notes.percent(PaidBy::Difficulty, &pct);
        // The one application. A sum below -100 (Unrest on top of a Dark
        // Age card) pays nothing rather than a negative yield.
        let apply = |value: f64, percent: f64| value * (1.0 + percent / 100.0).max(0.0);
        ys.production = apply(ys.production, pct.production);
        notes.applied(AppliedTo::Production, &ys);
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
            notes.flat(PaidBy::Project, &ys);
        }
        ys.food = apply(ys.food, pct.food);
        ys.gold = apply(ys.gold, pct.gold);
        ys.faith = apply(ys.faith, pct.faith);
        notes.applied(AppliedTo::FoodGoldAndFaith, &ys);
        // Patron Saint reads finished Faith, as Menelik's modifier does.
        if self.base_ruleset.uses_bbg() && est_gov.is_some() {
            let faith = ys.faith.max(0.0) / 100.0;
            ys.science += faith
                * self.governor_effect(city.owner, cid, crate::name!("science_from_faith_pct"));
            ys.culture += faith
                * self.governor_effect(city.owner, cid, crate::name!("culture_from_faith_pct"));
            notes.flat(PaidBy::Governors, &ys);
        }
        if let Some(row) = leader {
            let share = self.faith_to_science_and_culture(row, city, ys.faith);
            ys.science += share;
            ys.culture += share;
            notes.flat(PaidBy::Civilization, &ys);
        }
        ys.science = apply(ys.science, pct.science);
        ys.culture = apply(ys.culture, pct.culture);
        notes.applied(AppliedTo::ScienceAndCulture, &ys);
        if apply_observation && !self.observed_city_yield_adjustments.is_empty() {
            if let Some(adjustment) = self.observed_city_yield_adjustments.get(&cid) {
                ys.add(*adjustment);
                notes.after(PaidBy::Host, *adjustment);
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
            if !self.unlocked(pid, &spec.tech, &spec.civic) {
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

    fn builder_cands_tls_key(&self, pid: usize, water: bool) -> Option<BuilderCandsTlsKey> {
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
            knowledge: self.knowledge_key(pid),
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
        tables: &WorkedYieldTables,
    ) -> Option<BuilderImprovements> {
        let kept = self.memo.builder_candidates.get(&(pid, water));
        kept.or_else(|| self.builder_improvement_candidates_memo_slow(pid, water, tables))
    }

    #[cold]
    #[inline(never)]
    fn builder_improvement_candidates_memo_slow(
        &self,
        pid: usize,
        water: bool,
        tables: &WorkedYieldTables,
    ) -> Option<BuilderImprovements> {
        let kept = &self.memo.builder_candidates;
        let tls_key = self.builder_cands_tls_key(pid, water);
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
                    self.fill_builder_improvement_candidates(pid, water, tables, |n, idx| {
                        fresh.push((n, idx))
                    });
                    assert_eq!(
                        cached.as_slice(),
                        fresh.as_slice(),
                        "builder_improvement_candidates TLS mismatch for pid={pid} water={water}"
                    );
                }
                kept.keep((pid, water), std::sync::Arc::clone(&cached));
                return Some(cached);
            }
        }
        if !kept.is_open() && tls_key.is_none() {
            return None;
        }
        let mut list = Vec::new();
        self.fill_builder_improvement_candidates(pid, water, tables, |n, idx| {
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
        kept.keep((pid, water), std::sync::Arc::clone(&built));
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
        // Modded host improvements and districts CIVVIS has no ruleset entry for:
        // rebuilt each sync so Builders never treat occupied modded tiles as bare ground.
        if (!self.host_unmapped_improvements.is_empty()
            && self.host_unmapped_improvements.contains(&pos))
            || (!self.host_unmapped_districts.is_empty()
                && self.host_unmapped_districts.contains(&pos))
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
        // "This improvement cannot be built while a drought is in progress": those a
        // drought plunders, and they alone.
        let parched = t.drought.then(|| self.what_a_drought_plunders()).flatten();
        let host_refused = |name: &Name| {
            refused.is_some_and(|names| names.contains(name))
                || parched.is_some_and(|names| names.contains(name))
        };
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
        let visible_resource =
            (t.resource).filter(|&resource| self.resource_visible_to(pid, resource));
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
            self.builder_improvement_candidates_memo(pid, water, tables)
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
                if (name == city_park_name
                    || (name == fishery_name && !self.base_ruleset.uses_bbg()))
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
                    || (name == farm_name && self.leader_farmland(pid, t));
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
                    && (!self.unlocked(pid, &spec.tech, &spec.civic)
                        || spec.unique_to.as_deref().is_some_and(|owner| {
                            !self.owns_civ_unique(pid, owner)
                                && (!can_cs || !self.grants_city_state_unique_bonus(pid, owner))
                        })))
                    || (t.hills && spec.flat_terrain.contains(&t.terrain))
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
                    if appeal < spec.min_appeal.unwrap_or(4)
                        || !nbrs!()
                            .iter()
                            .any(|&idx| self.makes_a_coast(&map_tiles[idx as usize]))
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
                // Check the actual leader even for a cached list of Builder
                // options, whose key deliberately describes a civilization.
                if (name == crate::name!("conuco")
                    && !self.expanded_leader_is(pid, "LEADER_CVS_ANACAONA"))
                    || (name == crate::name!("hunters_house")
                        && !self.expanded_leader_is(pid, "LEADER_LIME_THULE_DAVE"))
                {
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
            // The game asks only for an Archaeologist on the site (`bcb318`), and an
            // enemy's border stops nobody.
            owner != pid
                && !self.is_at_war(pid, owner)
                && !self.has_open_borders(pid, owner)
                && self.empire_wonder_effect(pid, crate::name!("archaeologist_open_borders")) <= 0.0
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
        let percent = self.game_progress_percent(pid);
        spec.completion_gpp
            .iter()
            .map(|(kind, base_points)| {
                // PointProgressionParam1=800: from the base award to eight
                // times it, a whole number. No log shows a project finished
                // under the resolution's other half, which stops the class.
                let points = if self.congress_effect_active("patronage", "B", kind) {
                    0.0
                } else {
                    (base_points * (100.0 + 7.0 * percent) / 100.0).floor()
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

    /// The strategic resource an offered order would still take: none where a
    /// paused build of it has paid already. A purchase pays every time.
    pub(crate) fn resource_still_to_pay(&self, action: &Action) -> f64 {
        match action {
            Action::Produce { city, item } if !self.unit_resource_is_committed(*city, item) => {
                self.unit_resource_cost(*city, item)
            }
            Action::Buy {
                city,
                unit,
                formation,
                ..
            } => self
                .purchase_resource(*city, *unit, *formation)
                .map_or(0.0, |(_, amount)| amount),
            _ => 0.0,
        }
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
        if self.rules.parameters.strategic_resources_are_sources {
            return true;
        }
        self.spend_strategic_resource(pid, resource, cost);
        self.cities
            .get_mut(&cid)
            .unwrap()
            .strategic_resource_commitments
            .insert(Self::item_progress_key(item), cost);
        let by = match item {
            Item::Project { .. } => Burner::Project,
            _ => Burner::Unit,
        };
        self.give_off_carbon(pid, resource, cost, by);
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
        let is_theirs = |unique: &&Name| {
            let owner = self.rules.units[**unique].unique_to.as_deref();
            owner.is_some_and(|owner| self.owns_civ_unique(pid, owner))
        };
        let replacements = self.rules.replacements_of(unit);
        replacements.iter().find(is_theirs).copied().unwrap_or(unit)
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
        mut district_plots: BTreeMap<u32, BTreeMap<Name, BTreeSet<Pos>>>,
    ) {
        // A site the board has no tile for cannot be weighed, let alone built on.
        for sites in district_plots.values_mut().flat_map(BTreeMap::values_mut) {
            sites.retain(|pos| self.map.tiles.contains_key(pos));
        }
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
        let mut game = Game::new_full(2, 28, 20, 782, 250, 2, false);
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

thread_local! {
    static TRAIL: std::cell::RefCell<std::collections::VecDeque<String>> =
        const { std::cell::RefCell::new(std::collections::VecDeque::new()) };
}

pub(in crate::game) fn trail(line: String) {
    TRAIL.with(|t| {
        let mut t = t.borrow_mut();
        if t.len() >= 90 {
            t.pop_front();
        }
        t.push_back(line);
    });
}

impl Game {
    pub(in crate::game) fn nan_madol_now(&self) -> String {
        let minor = self
            .players
            .iter()
            .find(|p| p.is_minor && p.civ == "Nan Madol");
        let rows: Vec<String> = (self.players.iter())
            .filter(|p| !p.is_minor)
            .map(|p| {
                let m = minor.map_or(0, |m| m.id);
                format!(
                    "p{} raw{:?} eff{} post{:?} gov{:?}",
                    p.id,
                    p.envoys.iter().find(|(x, _)| *x == m),
                    self.envoys_at(p.id, m),
                    self.emissary_minor(p.id),
                    p.governor_roster
                        .iter()
                        .map(|(n, g)| format!(
                            "{n}@{:?}/{}/{}",
                            g.city, g.assigned_turn, g.disabled_until
                        ))
                        .collect::<Vec<_>>(),
                )
            })
            .collect();
        format!(
            "[{:p} role {:?} turn {} current {} acting {} tiles {} players {}/{} minor {:?} alive {:?} suzerain {:?} uncached {:?} effects {:?} | {}]",
            self,
            self.planning_role,
            self.turn,
            self.current,
            self.query_memo.acting.get(),
            self.map.tiles.epoch(),
            self.players.epoch(),
            self.players.epoch_beyond_sight(),
            minor.map(|m| m.id),
            minor.map(|m| m.alive),
            minor.map(|m| self.suzerain_of(m.id)),
            minor.map(|m| self.suzerain_of_uncached(m.id)),
            self.active_congress_effects,
            rows.join("; "),
        )
    }
}
