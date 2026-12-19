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

type ImprovementFilter<'a> = &'a dyn Fn(Name, Option<&crate::rules::ImprovementSpec>) -> bool;

type EmpireLocalTileRecord<'a> = (&'a mut Vec<u64>, &'a mut Vec<u32>, &'a mut Vec<(u64, u64)>);

/// The citizen plan: the jobs a city's citizens work. See
/// `game/city/citizens.rs`.
mod citizens;
pub(crate) use citizens::{CitizenRuleTables, CITY_WORK_RANGE};
/// Native competitions: opening, closing and scoring them. See
/// `game/city/competitions.rs`.
mod competitions;
/// District sites: where a city may place a district or a wonder. See
/// `game/city/district_sites.rs`.
mod district_sites;
/// Districts: families, yields, housing and amenity, and adjacency. See
/// `game/city/districts.rs`.
mod districts;
pub(in crate::game) use districts::with_district_adj_cache;
pub(crate) use districts::CachedDistrictAdj;
mod mining_civilizations;
/// Appeal and national parks. See `game/city/parks.rs`.
mod parks;
/// The production catalogue: what a city may produce, its costs, and what
/// blocks it. See `game/city/production.rs`.
mod production;
pub(crate) use production::ProductionRuleTables;
/// Rivers: river edges and components, dams, and the river Holy Site. See
/// `game/city/rivers.rs`.
mod rivers;
/// The two longest sources of a city's yields: its buildings and its trade
/// routes. See `game/city/yield_sources.rs`.
mod yield_sources;
pub(crate) use yield_sources::BuildingYieldTable;

#[cfg(test)]
thread_local! {
    /// Actual pantheon tile censuses, excluding zero-coefficient answers.
    static PANTHEON_TILE_CENSUSES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct CityYieldsBoardKey {
    rules_ptr: usize,
    cid: u32,
    owner: u16,
    /// Nonzero (`self.turn`) only while some tile on the map may still have
    /// active nuclear fallout (`fallout_until > self.turn`). Otherwise `0` so
    /// unchanged cities survive across turn boundaries while turn-gated
    /// governors, alliances, deals, congress effects, and `warlords_throne`
    /// are folded by their active status.
    fallout_turn: u32,
    world_era: u16,
    tiles_state_id: u64,
    tiles_len: u32,
    settings_sig: u64,
    city_sig: u64,
    owner_sig: u64,
    empire_cities_sig: u64,
    world_sig: u64,
}

type CityYieldsBoardKeyInfo = (
    CityYieldsBoardKey,
    bool,
    bool,
    bool,
    Option<std::sync::Arc<BTreeMap<u32, i64>>>,
);

struct CityYieldsKeptExtras {
    plan: Option<CitizenPlan>,
    luxuries: Option<BTreeMap<u32, i64>>,
    housing: Option<HousingSources>,
    local_amenities: Option<i64>,
    district_yields: Option<Vec<(Name, Pos, Yields)>>,
}

struct CityYieldsBoardEntry {
    key: CityYieldsBoardKey,
    secondary_tiles_state_id: u64,
    rules_weak: std::sync::Weak<crate::rules::Rules>,
    route_walk_sensitive: bool,
    local_tiles_sig: Option<(u64, u64)>,
    last_use: u32,
    yields: Yields,
    extras: Option<Box<CityYieldsKeptExtras>>,
}

struct CityYieldsBoardSet {
    /// 64-byte (single cache line) non-zero tag array of `key` ignoring
    /// `tiles_state_id` (`0` = empty slot) so Pass 1/2/3 probes skip
    /// non-matching ways without touching their 176-byte entries.
    tags: [u64; 8],
    ways: [Option<CityYieldsBoardEntry>; 8],
    clock: u32,
}

impl CityYieldsBoardSet {
    const EMPTY: Self = Self {
        tags: [0; 8],
        ways: [const { None }; 8],
        clock: 0,
    };

    #[inline]
    fn tick(&mut self) -> u32 {
        if self.clock == u32::MAX {
            for (i, slot) in self.ways.iter_mut().enumerate() {
                if let Some(e) = slot.as_mut() {
                    e.last_use = (i as u32) + 1;
                }
            }
            self.clock = 9;
        }
        self.clock += 1;
        self.clock
    }
}

const CITY_YIELDS_SET_COUNT: usize = 256;

#[inline]
fn city_yields_set_index(key: &CityYieldsBoardKey) -> usize {
    ((key.cid as usize).wrapping_mul(0x9E37_79B9) ^ (key.owner as usize).wrapping_mul(0x85EB_CA6B))
        & (CITY_YIELDS_SET_COUNT - 1)
}

#[inline]
fn city_yields_key_tag(key: &CityYieldsBoardKey) -> u64 {
    const M: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut h = (key.rules_ptr as u64)
        ^ ((u64::from(key.cid) << 32) | (u64::from(key.owner) << 16) | u64::from(key.world_era));
    h = (h ^ ((u64::from(key.fallout_turn) << 32) | u64::from(key.tiles_len))).wrapping_mul(M);
    h = (h ^ key.settings_sig).wrapping_mul(M);
    h = (h ^ key.city_sig).wrapping_mul(M);
    h = (h ^ key.owner_sig).wrapping_mul(M);
    h = (h ^ key.empire_cities_sig).wrapping_mul(M);
    h = (h ^ key.world_sig).wrapping_mul(M);
    h ^= h >> 32;
    if h == 0 {
        1
    } else {
        h
    }
}

thread_local! {
    static CITY_YIELDS_BOARD_CACHE: std::cell::RefCell<Box<[CityYieldsBoardSet]>> =
        std::cell::RefCell::new(
            (0..CITY_YIELDS_SET_COUNT)
                .map(|_| CityYieldsBoardSet::EMPTY)
                .collect::<Vec<_>>()
                .into_boxed_slice(),
        );
}

#[inline]
fn city_yields_cache_audit_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        std::env::var("CIVVIS_CITY_YIELDS_CACHE_AUDIT")
            .ok()
            .is_some_and(|v| !v.is_empty() && v != "0")
    })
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
        (12, b'A') if civ == "Antananarivo" => CS_BONUS_ANTANANARIVO,
        (6, b'T') if civ == "Taruga" => CS_BONUS_TARUGA,
        _ => 0,
    }
}

#[inline]
fn policy_city_yield_effects_sum(
    tables: &WorkedYieldTables,
    policies: &BTreeSet<Name>,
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
    seastead: Name,
    plantation: Name,
    fishing_boats: Name,
    fishery: Name,
    lake: Name,
    oasis: Name,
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
    science_pct_per_suzerain: Name,
    culture_pct_per_suzerain: Name,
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
    art_museum: Name,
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
            seastead: Name::new("seastead"),
            plantation: Name::new("plantation"),
            fishing_boats: Name::new("fishing_boats"),
            fishery: Name::new("fishery"),
            lake: Name::new("lake"),
            oasis: Name::new("oasis"),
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
            science_pct_per_suzerain: Name::new("science_pct_per_suzerain"),
            culture_pct_per_suzerain: Name::new("culture_pct_per_suzerain"),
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
            art_museum: Name::new("art_museum"),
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
    science_pct_per_suzerain: f64,
    culture_pct_per_suzerain: f64,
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
        self.science_pct_per_suzerain += other.science_pct_per_suzerain;
        self.culture_pct_per_suzerain += other.culture_pct_per_suzerain;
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
pub(in crate::game) const CS_BONUS_ANTANANARIVO: u16 = 1 << 13;
pub(in crate::game) const CS_BONUS_TARUGA: u16 = 1 << 14;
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
    | CS_BONUS_ANTANANARIVO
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
    happy_science_pct: f64,
    happy_production_pct: f64,
    has_platos_republic: bool,
    is_mali: bool,
    is_gaul: bool,
}

#[derive(Clone, Copy, Default)]
struct PantheonCityYields {
    pasture_culture: f64,
    fishing_boats_production: f64,
    camp_food: f64,
    camp_production: f64,
    quarry_faith: f64,
    plantation_culture: f64,
    resource_mine_faith: f64,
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
    /// Bitflags indexed by building `Name::id()` for `CITY_YIELDS_BOARD_CACHE`'s
    /// `empire_cities_sig`:
    /// - bit 0: regional/power/government-plaza/empire-wide effect (always hashed)
    /// - bit 1: amenity or worship-belief building (hashed when `cities > 4` or luxury congress)
    /// - bit 2: has Great Work slots (hashed when owner may hold Great Works)
    /// - bit 3: regional or power-plant building whose source city's power state
    ///   can affect other cities in range
    building_empire_flags: Vec<u8>,
    palace_yields: Yields,
    wonder_tile_yield_slot: Vec<Option<u16>>,
    wonder_tile_yield_entries: Vec<WonderTileYieldEffects>,
    wonder_non_regional_slot: Vec<u16>,
    wonder_non_regional_entries: Vec<Yields>,
    wonder_local_pct_slot: Vec<u16>,
    wonder_local_pct_entries: Vec<[f64; 4]>,
    policy_city_yield_slot: Vec<u16>,
    policy_city_yield_entries: Vec<PolicyCityYieldEffects>,
    /// Indexed by `belief.id()`: slot into `belief_city_yield_entries`.
    belief_city_yield_slot: Vec<u16>,
    /// Dense `[holy_building_culture, shrine_food, temple_food, wonder_faith, work_ethic]`.
    belief_city_yield_entries: Vec<[f64; 5]>,
    /// Indexed by `rules.beliefs.pantheon` position (`player_fast.pantheon_idx`).
    pantheon_city_yields: Vec<Option<PantheonCityYields>>,
    /// Indexed by `rules.beliefs.pantheon` position (`player_fast.pantheon_idx`):
    /// `[reeds_production, volcanic_geothermal_faith, breathtaking_appeal_faith]`.
    pantheon_tile_yields: Vec<Option<[f64; 3]>>,
    /// Indexed by `rules.civs` position (`player_fast.civ_idx`).
    civ_city_yields: Vec<Option<CivCityYields>>,
    /// Indexed by governor `Name::id()` (`u16::MAX` = absent).
    governor_yield_slot: Vec<u16>,
    governor_yield_entries: Vec<GovernorYieldEntry>,
    /// Indexed by governor `Name::id()` (`u16::MAX` = absent).
    governor_tile_yield_slot: Vec<u16>,
    governor_tile_yield_entries: Vec<GovernorTileYieldEntry>,
    /// True when any rule modifier in `rules.effect_index.granted_abilities`
    /// can grant `platos_republic` outside a civilization's innate ability.
    rules_grant_platos_republic: bool,
    /// Bitmask of `CS_BONUS_*` city-states present as implemented seats with a
    /// bonus in `rules.city_states.roster`.
    implemented_cs_bonus_mask: u16,
    /// Indexed by policy `Name::id()`: bit 0 = affects modeled city yields /
    /// amenities / housing / citizen plans / trade routes (`POLICY_FLAG_AFFECTS_YIELDS`),
    /// bit 1 = grants garrison amenity (`POLICY_FLAG_GARRISON_AMENITY`).
    policy_yield_flags: Vec<u8>,
    /// Indexed by unit `Name::id()`: true when `spec.class == "military"`.
    unit_is_military: Vec<bool>,
    /// Bitmask over `rules.techs` positions (`0..128`) whose presence can affect
    /// modeled city yields/amenities/routes (`u128::MAX` if `rules.techs.len() > 128`).
    yield_tech_bitmask: u128,
    /// Bitmask over `rules.civics` positions (`0..128`) whose presence can affect
    /// modeled city yields/amenities/routes (`u128::MAX` if `rules.civics.len() > 128`).
    yield_civic_bitmask: u128,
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
            feature_has_adj[id] = has_adj;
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
        let mut building_empire_flags = vec![0u8; building_tile_yield_slot.len()];
        let gov_plaza = names.government_plaza;
        let industrial_zone = crate::name!("industrial_zone");
        let entertainment_complex = crate::name!("entertainment_complex");
        let water_park = crate::name!("water_park");
        let harbor = crate::name!("harbor");
        let district_fam = |dname: Name| -> Name {
            let mut cur = dname;
            for _ in 0..rules.districts.len() {
                let Some(parent) = rules.districts.get_interned(cur).and_then(|s| s.replaces)
                else {
                    break;
                };
                cur = parent;
            }
            cur
        };
        for (&name, spec) in &rules.buildings {
            let id = name.id() as usize;
            if id >= building_food.len() {
                building_food.resize(id + 1, 0.0);
                building_empire_flags.resize(id + 1, 0);
            }
            building_food[id] = spec.yields.food;
            let dist_fam = spec.district.map(district_fam);
            // Mexico City grants +3 regional range to every Industrial Zone,
            // Entertainment Complex, and Water Park building (including Tier-1
            // buildings like Workshop/Arena with `regional_range == 0`); Cardiff
            // grants renewable Power per Harbor building.
            let is_regional_district = matches!(
                dist_fam,
                Some(f) if f == industrial_zone || f == entertainment_complex || f == water_park
            );
            let is_regional_or_power = spec.regional_range > 0
                || !spec.regional_group.is_empty()
                || spec.power != 0.0
                || is_regional_district;
            let mut eflags = 0u8;
            if is_regional_or_power
                || dist_fam == Some(gov_plaza)
                || dist_fam == Some(harbor)
                || spec.effects.iter_named().any(|(k, _)| {
                    let ks = k.as_str();
                    ks.contains("regional")
                        || ks.contains("power")
                        || ks.contains("empire")
                        || ks.contains("settler_production")
                        || ks.contains("adjacent")
                        || ks.contains("luxury")
                })
            {
                eflags |= 1;
            }
            if spec.amenity != 0.0
                || spec.worship_belief.is_some()
                || spec
                    .effects
                    .iter_named()
                    .any(|(k, _)| k.as_str().contains("amenit"))
            {
                eflags |= 2;
            }
            if !spec.great_work_slots.is_empty() {
                eflags |= 4;
            }
            if is_regional_or_power {
                eflags |= 8;
            }
            building_empire_flags[id] = eflags;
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
                } else if key == names.science_pct_per_suzerain {
                    e.science_pct_per_suzerain = value;
                    any = true;
                } else if key == names.culture_pct_per_suzerain {
                    e.culture_pct_per_suzerain = value;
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

        let mut belief_city_yield_slot: Vec<u16> = Vec::new();
        let mut belief_city_yield_entries: Vec<[f64; 5]> = Vec::new();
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
        for (_, spec) in &rules.beliefs.pantheon {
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
                has_platos_republic: spec.ability == "platos_republic",
                is_mali: cname.as_str() == "Mali",
                is_gaul: cname.as_str() == "Gaul",
                ..CivCityYields::default()
            };
            let mut any = c.has_platos_republic || c.is_mali || c.is_gaul;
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
                "Antananarivo" => CS_BONUS_ANTANANARIVO,
                "Taruga" => CS_BONUS_TARUGA,
                _ => 0,
            };
        }
        let non_city_yield_policy_effect = |k: &str| -> bool {
            k.starts_with("gpp_")
                || matches!(
                    k,
                    // Not `art_artifact_tourism_pct` or `music_tourism_pct`:
                    // a Great Work's Tourism decides which works each city
                    // houses, and a housed work pays its city Culture.
                    "great_people_pct"
                        | "incoming_tourism_pct"
                        | "rock_band_any_promotion"
                        | "rock_band_concert_tourism_pct"
                        | "trade_partner_tourism_pct"
                        | "block_foreign_rock_bands"
                        | "barbarian_combat"
                        | "city_defense"
                        | "city_ranged"
                        | "combat_vs_information_era"
                        | "different_religion_combat"
                        | "earlier_era_kill_gold_pct"
                        | "enemy_start_movement"
                        | "friendly_combat"
                        | "friendly_start_movement"
                        | "home_religious_strength"
                        | "pillage_yield_pct"
                        | "recon_xp_pct"
                        | "religious_strength"
                        | "unit_xp_pct"
                        | "wounded_penalty_reduction_pct"
                        | "builder_charges"
                        | "city_loyalty"
                        | "different_government_envoy_bonus"
                        | "diplomatic_favor_per_turn"
                        | "early_strategic_resource_rate"
                        | "enemy_spy_level"
                        | "favor_per_broadcast_center"
                        | "first_envoy_bonus"
                        | "foreign_continent_city_loyalty"
                        | "garrison_loyalty"
                        | "governor_loyalty"
                        | "industrial_strategic_resource_rate"
                        | "influence_per_turn"
                        | "modern_strategic_resource_rate"
                        | "no_grievance_decay"
                        | "no_influence"
                        | "no_settling"
                        | "nuclear_maintenance_discount_pct"
                        | "offensive_spy_level"
                        | "open_city_state_borders"
                        | "spaceport_aluminum"
                        | "spy_any_promotion"
                        | "spy_tech_boost_bonus"
                        | "spy_time_pct"
                        | "tile_purchase_discount_pct"
                        | "unit_maintenance_discount"
                        | "unit_maintenance_surcharge"
                        | "unit_purchase_cost_pct"
                        | "upgrade_gold_discount_pct"
                        | "upgrade_resource_discount_pct"
                )
        };
        let mut policy_yield_flags: Vec<u8> = Vec::new();
        for (&name, spec) in &rules.policies {
            let id = name.id() as usize;
            if id >= policy_yield_flags.len() {
                policy_yield_flags.resize(id + 1, POLICY_FLAG_AFFECTS_YIELDS);
            }
            let mut flags = 0u8;
            if spec.effects.get("garrison_amenity").copied().unwrap_or(0.0) != 0.0 {
                flags |= POLICY_FLAG_GARRISON_AMENITY;
            }
            if spec.effects.is_empty()
                || spec
                    .effects
                    .keys()
                    .any(|k| !non_city_yield_policy_effect(k.as_str()))
            {
                flags |= POLICY_FLAG_AFFECTS_YIELDS;
            }
            policy_yield_flags[id] = flags;
        }
        let mut unit_is_military: Vec<bool> = Vec::new();
        for (&name, spec) in &rules.units {
            let id = name.id() as usize;
            if id >= unit_is_military.len() {
                unit_is_military.resize(id + 1, false);
            }
            unit_is_military[id] = spec.class == "military";
        }

        let tf_table = crate::game::player_view::TerrainFlagsTable::get(rules);
        let yield_tech_bitmask = if rules.techs.len() <= 128 {
            let mut mask = 0u128;
            for (&tname, _) in &rules.techs {
                if tf_table
                    .tech_affects_yields
                    .get(tname.id() as usize)
                    .copied()
                    .unwrap_or(false)
                {
                    if let Some(idx) = rules.techs.position_of(tname) {
                        if idx < 128 {
                            mask |= 1u128 << idx;
                        }
                    }
                }
            }
            mask
        } else {
            u128::MAX
        };
        let yield_civic_bitmask = if rules.civics.len() <= 128 {
            let mut mask = 0u128;
            for (&cname, _) in &rules.civics {
                if tf_table
                    .civic_affects_yields
                    .get(cname.id() as usize)
                    .copied()
                    .unwrap_or(false)
                {
                    if let Some(idx) = rules.civics.position_of(cname) {
                        if idx < 128 {
                            mask |= 1u128 << idx;
                        }
                    }
                }
            }
            mask
        } else {
            u128::MAX
        };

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
            building_empire_flags,
            palace_yields,
            wonder_tile_yield_slot,
            wonder_tile_yield_entries,
            wonder_non_regional_slot,
            wonder_non_regional_entries,
            wonder_local_pct_slot,
            wonder_local_pct_entries,
            policy_city_yield_slot,
            policy_city_yield_entries,
            belief_city_yield_slot,
            belief_city_yield_entries,
            pantheon_city_yields,
            pantheon_tile_yields,
            civ_city_yields,
            governor_yield_slot,
            governor_yield_entries,
            governor_tile_yield_slot,
            governor_tile_yield_entries,
            rules_grant_platos_republic: rules
                .effect_index
                .granted_abilities
                .contains_key("platos_republic"),
            implemented_cs_bonus_mask,
            policy_yield_flags,
            unit_is_military,
            yield_tech_bitmask,
            yield_civic_bitmask,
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

const POLICY_FLAG_AFFECTS_YIELDS: u8 = 1;
const POLICY_FLAG_GARRISON_AMENITY: u8 = 2;

#[inline(always)]
fn test_bit_128(bits: u128, bit: u8) -> bool {
    let lo = bits as u64;
    let hi = (bits >> 64) as u64;
    let word = if bit < 64 { lo } else { hi };
    ((word >> (bit & 63)) & 1) != 0
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct OwnerTileYieldKey {
    pid: u16,
    has_auckland: bool,
    seat_epoch: u64,
    wonder_gen: u64,
    rules_ptr: usize,
}

#[derive(Clone)]
struct OwnerTileYieldCtx {
    locked_mask: u64,
    locked_stack: [Option<Name>; 16],
    locked_len: usize,
    locked_overflow: Vec<Name>,
    reeds_production: f64,
    volcanic_geothermal_faith: f64,
    breathtaking_faith: f64,
    auckland_production: f64,
    has_empire_marsh_or_lake_wonder: bool,
    empire_marsh_science: f64,
    empire_marsh_production: f64,
    empire_lake_food: f64,
    empire_lake_production: f64,
}

struct OwnerTileYieldSlot {
    key: OwnerTileYieldKey,
    rules_weak: std::sync::Weak<crate::rules::Rules>,
    ctx: OwnerTileYieldCtx,
}

const OWNER_TILE_YIELD_TLS_CAP: usize = 16;

thread_local! {
    static OWNER_TILE_YIELD_CTX_TLS: std::cell::RefCell<Vec<OwnerTileYieldSlot>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

#[derive(Default)]
pub(super) struct CityTileYieldContext {
    adj_mask: Option<Arc<AdjYieldNeighborMask>>,
    locked_mask: u64,
    locked_stack: [Option<Name>; 16],
    locked_len: usize,
    locked_overflow: Vec<Name>,
    imp_tree: std::cell::OnceCell<CityImpTreeBonuses>,
    reeds_production: f64,
    volcanic_geothermal_faith: f64,
    breathtaking_faith: f64,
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
        for c in self.cities.values() {
            if self.wdist(c.pos, u.pos) < 4 {
                return false;
            }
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
            built.max(400)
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

    /// Prefer a visible native city ranged strength. Otherwise use the owner
    /// history/model, with the base-three fallback when no ranged unit is known.
    pub fn city_ranged_strength(&self, cid: u32) -> f64 {
        if let Some(strength) = self.observed_city_ranged_strength.get(&cid) {
            return *strength;
        }
        let owner = self.cities[&cid].owner;
        let current = self
            .units
            .values()
            .filter(|u| u.owner == owner)
            .map(|u| self.rules.units[u.kind].ranged_strength)
            .fold(3.0, f64::max);
        let base = self.players[owner]
            .counters
            .get("strongest_ranged_built")
            .map(|v| *v as f64)
            .unwrap_or(current)
            .max(3.0);
        base + self.policy_effect(owner, crate::name!("city_ranged"))
    }

    pub fn city_strength(&self, cid: u32) -> f64 {
        if !self.observed_city_strength.is_empty() {
            if let Some(strength) = self.observed_city_strength.get(&cid) {
                return strength.max(0.0);
            }
        }
        let city = &self.cities[&cid];
        let owner = city.owner;
        let player = &self.players[owner];
        let city_state_bonus = self.city_state_envoy_strength(owner);
        let strongest_built = player
            .counters
            .get("strongest_unit_built")
            .map(|v| *v as f64)
            .unwrap_or_else(|| {
                self.units
                    .values()
                    .filter(|u| u.owner == owner)
                    .map(|u| self.rules.units[u.kind].strength)
                    .fold(20.0, f64::max)
            });
        let garrison = self
            .unit_ids_at(city.pos)
            .iter()
            .filter_map(|id| {
                let u = &self.units[id];
                (u.owner == owner && self.rules.units[u.kind].class == "military")
                    .then(|| self.unit_unembarked_strength(u) - city_state_bonus)
            })
            .fold(0.0, f64::max);
        let mut s = (strongest_built - 10.0).max(garrison).max(10.0);
        if city.wall_hp > 0 {
            // +3 combat strength per standing wall level (Civ 6)
            s += 3.0
                * city
                    .buildings
                    .iter()
                    .filter(|building| self.rules.buildings[building].outer_defense > 0)
                    .count() as f64;
        }
        s += 2.0 * self.city_defense_district_count(city) as f64;
        s += self.tile_defense_bonus(city.pos);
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
        let damaged_penalty = (10.0 - city.hp.clamp(0, 200) as f64 / 20.0).round();
        (s - damaged_penalty).max(0.0)
    }

    pub fn encampment_strength(&self, cid: u32) -> f64 {
        let city = &self.cities[&cid];
        let pos = self
            .city_district_family_position(city, crate::name!("encampment"))
            .unwrap_or(city.pos);
        self.district_strength_from_health(cid, pos, city.encampment_hp, city.encampment_wall_hp)
    }

    /// A city cannot heal when every adjacent passable tile is occupied by a
    /// hostile combat unit or covered by hostile ZOC. Off-map and impassable
    /// neighbors count as sealed sides of the siege ring.
    pub(super) fn city_under_siege(&self, cid: u32) -> bool {
        let city = &self.cities[&cid];
        self.governor_effect(city.owner, cid, crate::name!("city_siege_immunity")) <= 0.0
            && self.district_under_siege(city.owner, city.pos)
    }

    pub(super) fn home_continent(&self, pid: usize) -> Option<usize> {
        self.observed_city_palaces
            .iter()
            .filter(|(_, current)| **current)
            .filter_map(|(id, _)| self.cities.get(id))
            .find(|city| city.owner == pid)
            .or_else(|| {
                self.cities.values().find(|city| {
                    !self.observed_city_palaces.contains_key(&city.id)
                        && city.is_capital
                        && city.original_owner == pid
                })
            })
            .and_then(|city| self.map.get(city.pos))
            .and_then(|tile| tile.continent)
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
    /// and a district that is placed but not yet built.
    #[inline]
    pub(super) fn tile_pays_nothing(&self, tile: &crate::world::Tile) -> bool {
        tile.flooded || tile.fallout_until > self.turn || tile.district_foundation.is_some()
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
                    // `nazca_line`, `hacienda`, or `seastead`, reuse the existing
                    // bitset without scanning the whole map.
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
            None => self.build_adj_yield_mask_data(tables, tiles, nazca_line, hacienda, seastead),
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
        nazca_line: Name,
        hacienda: Name,
        seastead: Name,
    ) -> Arc<AdjYieldMaskData> {
        let tile_count = tiles.len();
        let has_adj = tables.feature_has_adj.as_slice();
        let adj = self.map.cached_neighbor_indices();
        let mut bits: Vec<u64> = Vec::new();
        let mut triggers: Vec<u32> = Vec::new();
        let mut has_any = false;
        let mut has_any_hacienda = false;
        let mut has_any_seastead = false;
        for (idx, tile) in tiles.iter().enumerate() {
            if let Some(imp) = tile.improvement {
                if imp == hacienda {
                    has_any_hacienda = true;
                } else if imp == seastead {
                    has_any_seastead = true;
                }
            }
            let is_trigger = match tile.feature {
                Some(f) if has_adj.get(f.id() as usize).copied().unwrap_or(false) => true,
                _ => tile.improvement == Some(nazca_line),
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
        let mut adjacent = |neighbor: &crate::world::Tile| {
            if let Some(feature) = neighbor.feature {
                let id = feature.id() as usize;
                if tables.feature_has_adj.get(id).copied().unwrap_or(false) {
                    if let Some(info) = tables.feature_info_ref(feature) {
                        yields.add(info.adjacent_yields);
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
        yields.faith += tile.disaster_faith;
        // What a storm's silt left behind. Gathering Storm's disasters are a
        // trade, not a pure loss: the ground they wreck comes back richer.
        yields.food += tile.disaster_food;
        yields.production += tile.disaster_production;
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
            locked_stack: [None; 16],
            locked_len: 0,
            locked_overflow: Vec::new(),
            reeds_production: 0.0,
            volcanic_geothermal_faith: 0.0,
            breathtaking_faith: 0.0,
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
                if out.locked_len < out.locked_stack.len() {
                    out.locked_stack[out.locked_len] = Some(name);
                    out.locked_len += 1;
                } else {
                    out.locked_overflow.push(name);
                }
            }
        }
        if player.pantheon.is_some() {
            if let Some((_, _, _, Some(p_idx), _, _)) = fast_ctx {
                if let Some(Some(pt)) = tables.pantheon_tile_yields.get(p_idx) {
                    out.reeds_production = pt[0];
                    out.volcanic_geothermal_faith = pt[1];
                    out.breathtaking_faith = pt[2];
                }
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
            }
        }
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
            ctx.locked_stack = o.locked_stack;
            ctx.locked_len = o.locked_len;
            if !o.locked_overflow.is_empty() {
                ctx.locked_overflow = o.locked_overflow.clone();
            }
            ctx.reeds_production = o.reeds_production;
            ctx.volcanic_geothermal_faith = o.volcanic_geothermal_faith;
            ctx.breathtaking_faith = o.breathtaking_faith;
            ctx.auckland_production = o.auckland_production;
            ctx.has_empire_marsh_or_lake_wonder = o.has_empire_marsh_or_lake_wonder;
            ctx.empire_marsh_science = o.empire_marsh_science;
            ctx.empire_marsh_production = o.empire_marsh_production;
            ctx.empire_lake_food = o.empire_lake_food;
            ctx.empire_lake_production = o.empire_lake_production;
        };
        if let Ok(pid_u16) = u16::try_from(pid) {
            let key = OwnerTileYieldKey {
                pid: pid_u16,
                has_auckland,
                seat_epoch: self.players.seat_epoch(pid).unwrap_or(0),
                wonder_gen: if self.cities.player_has_any_wonder(pid) {
                    self.cities.owner_generation(pid)
                } else {
                    0
                },
                rules_ptr: Arc::as_ptr(&self.rules) as usize,
            };
            let hit = OWNER_TILE_YIELD_CTX_TLS.with(|cell| {
                let mut lru = cell.borrow_mut();
                // A freed ruleset's address can come back as another one:
                // the slot answers only while its own rules are alive.
                if let Some(pos) = lru
                    .iter()
                    .position(|s| s.key == key && s.rules_weak.strong_count() > 0)
                {
                    if pos != 0 {
                        lru[..=pos].rotate_right(1);
                    }
                    apply_owner(&lru[0].ctx, ctx);
                    true
                } else {
                    false
                }
            });
            if !hit {
                let built =
                    self.build_owner_tile_yield_ctx(pid, player, tables, names, has_auckland);
                apply_owner(&built, ctx);
                OWNER_TILE_YIELD_CTX_TLS.with(|cell| {
                    let mut lru = cell.borrow_mut();
                    if lru.len() >= OWNER_TILE_YIELD_TLS_CAP {
                        if let Some(dead) =
                            lru.iter().position(|s| s.rules_weak.strong_count() == 0)
                        {
                            lru.remove(dead);
                        } else {
                            lru.pop();
                        }
                    }
                    lru.insert(
                        0,
                        OwnerTileYieldSlot {
                            key,
                            rules_weak: Arc::downgrade(&self.rules),
                            ctx: built,
                        },
                    );
                });
            }
        } else {
            let built = self.build_owner_tile_yield_ctx(pid, player, tables, names, has_auckland);
            apply_owner(&built, ctx);
        }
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
            for wonder in city.wonders.keys() {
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
        ctx.has_any_city_tile_bonus = ctx.reeds_production != 0.0
            || ctx.volcanic_geothermal_faith != 0.0
            || ctx.breathtaking_faith.to_bits() != 0
            || ctx.auckland_production != 0.0
            || ctx.has_established_governor
            || ctx.has_building_tile_effects
            || ctx.has_empire_marsh_or_lake_wonder
            || ctx.has_wonder_tile_effects;
        ctx.plain_land_has_bonus = ctx.breathtaking_faith.to_bits() != 0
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
                        yields.faith += tile.disaster_faith;
                        yields.food += tile.disaster_food;
                        yields.production += tile.disaster_production;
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
                            && (ctx.locked_stack[..ctx.locked_len].contains(&Some(resource))
                                || (!ctx.locked_overflow.is_empty()
                                    && ctx.locked_overflow.contains(&resource))))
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
        let seastead_name = names.seastead;
        let fishery_name = names.fishery;
        let lake_name = names.lake;
        let oasis_name = names.oasis;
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
        let need_fresh_water = !tile.has_river()
            && match city_ctx {
                Some((_, ctx)) => ctx.fresh_water_tile_food != 0.0,
                None => tile.owner_city.is_some(),
            };
        let need_preserve = tile.improvement.is_none()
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
        let mut adjacent_seasteads = 0usize;
        let mut adjacent_sea_resources = 0usize;
        let mut adjacent_fresh_water = false;
        let mut adjacent_preserve = false;
        let need_any_neighbor_extra = count_farms
            || count_haciendas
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
                            if count_seasteads && imp == seastead_name {
                                adjacent_seasteads += 1;
                            }
                        }
                    }
                }
                if need_any_neighbor_extra {
                    if count_sea_resources
                        && neighbor.resource.is_some()
                        && (tables.terrain_flag(neighbor.terrain) & WYT_T_WATER != 0)
                    {
                        adjacent_sea_resources += 1;
                    }
                    if need_fresh_water
                        && !adjacent_fresh_water
                        && (neighbor.terrain == lake_name || neighbor.feature == Some(oasis_name))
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
                if let Some((science, culture, gold, faith)) = tables.imp_appeal(improvement) {
                    let appeal = self.tile_appeal(pos).max(0) as f64;
                    yields.science += science / 100.0 * if science == 0.0 { 0.0 } else { appeal };
                    yields.culture += culture / 100.0 * if culture == 0.0 { 0.0 } else { appeal };
                    yields.gold += gold * if gold == 0.0 { 0.0 } else { appeal };
                    yields.faith += faith * if faith == 0.0 { 0.0 } else { appeal };
                }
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

            if is_coast_or_lake && ctx.auckland_production != 0.0 {
                yields.production += ctx.auckland_production;
            }

            if !tile.pillaged && ctx.has_established_governor {
                if ctx.unimproved_feature_gold != 0.0
                    && tile.improvement.is_none()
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
                    if tile.improvement.is_none() {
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
                if is_coast_or_lake {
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
            return yields;
        }

        let tf = tables.terrain_flag(tile.terrain);
        let ff = tables.feature_flag(tile.feature);
        let is_coast_or_lake = (tf & WYT_T_COAST_OR_LAKE) != 0;
        let is_floodplain = (ff & WYT_F_FLOODPLAIN) != 0;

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
        let lake_name = names.lake;
        let oasis_name = names.oasis;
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
                    if let Some(district) = adjacent.district {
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
            ImpYieldKind::Sphinx => {
                let effects = &self.rules.improvements["sphinx"].effects;
                yields.culture += self.tree_effect(pid, crate::name!("sphinx_culture"));
                if (tables.feature_flag(tile.feature) & WYT_F_FLOODPLAIN) != 0 {
                    yields.culture += effects.get("floodplains_culture").copied().unwrap_or(0.0);
                }
                if self
                    .nbrs(pos)
                    .iter()
                    .any(|neighbor| self.map.tiles[neighbor].wonder.is_some())
                {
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
                let effects = &self.rules.improvements["mound"].effects;
                let adjacent_districts = self
                    .nbrs(pos)
                    .iter()
                    .filter(|neighbor| self.map.tiles[neighbor].district.is_some())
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
                        self.map.tiles[neighbor].district.is_some()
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
                let adjacent_woods_rainforest = self
                    .nbrs(pos)
                    .iter()
                    .filter(|neighbor| {
                        matches!(
                            self.map.tiles[neighbor].feature.as_deref(),
                            Some("forest" | "jungle")
                        )
                    })
                    .count() as f64;
                yields.faith += if self.players[pid].civics.contains(&crate::name!("humanism")) {
                    adjacent_woods_rainforest
                        * effects
                            .get("adjacent_woods_rainforest_faith_after_humanism")
                            .copied()
                            .unwrap_or(0.0)
                } else {
                    (adjacent_woods_rainforest / 2.0).floor()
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
                        self.map.tiles[neighbor].district.is_some_and(|district| {
                            self.district_is_family(district, crate::name!("campus"))
                        })
                    })
                    .count() as f64;
                let holy_site_count = self
                    .nbrs(pos)
                    .iter()
                    .filter(|neighbor| {
                        self.map.tiles[neighbor].district.is_some_and(|district| {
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
                        self.map.tiles[neighbor].district.is_some_and(|district| {
                            self.district_is_family(district, crate::name!("entertainment_complex"))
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
                    if adjacent.district.is_some_and(|district| {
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
                let stadiums = self
                    .nbrs(pos)
                    .iter()
                    .filter(|neighbor| {
                        let adjacent = &self.map.tiles[neighbor];
                        adjacent.district.is_some_and(|district| {
                            self.district_is_family(district, crate::name!("entertainment_complex"))
                        }) && adjacent
                            .owner_city
                            .and_then(|city_id| self.cities.get(&city_id))
                            .is_some_and(|city| {
                                self.city_has_active_building_family(city, crate::name!("stadium"))
                            })
                    })
                    .count() as f64;
                yields.culture += stadiums
                    * effects
                        .get("adjacent_stadium_culture")
                        .copied()
                        .unwrap_or(0.0);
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
                        self.map.tiles[neighbor].district.is_some_and(|district| {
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
                for neighbor in self.nbrs(pos) {
                    let adjacent = &self.map.tiles[&neighbor];
                    if adjacent.district.is_some_and(|district| {
                        self.district_is_family(district, crate::name!("holy_site"))
                    }) {
                        yields.faith += effects
                            .get("adjacent_holy_site_faith")
                            .copied()
                            .unwrap_or(0.0);
                    }
                    if adjacent.improvement == Some(farm_name) && !adjacent.pillaged {
                        yields.food += effects.get("adjacent_farm_food").copied().unwrap_or(0.0);
                    }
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
                if self.nbrs(pos).iter().any(|neighbor| {
                    self.map.tiles[neighbor].district.is_some_and(|district| {
                        self.district_is_family(district, crate::name!("aqueduct"))
                    })
                }) {
                    yields.production += effects
                        .get("adjacent_aqueduct_production")
                        .copied()
                        .unwrap_or(0.0);
                } else if tile.has_river()
                    || self.nbrs(pos).iter().any(|neighbor| {
                        self.map.tiles[neighbor].terrain == lake_name
                            || self.map.tiles[neighbor].feature == Some(oasis_name)
                    })
                {
                    yields.production += effects
                        .get("fresh_water_production")
                        .copied()
                        .unwrap_or(0.0);
                }
                let adjacent_farms = self
                    .nbrs(pos)
                    .iter()
                    .filter(|neighbor| {
                        self.map.tiles[neighbor].improvement == Some(farm_name)
                            && !self.map.tiles[neighbor].pillaged
                    })
                    .count() as f64;
                yields.food += if self.players[pid]
                    .techs
                    .contains(&crate::name!("replaceable_parts"))
                {
                    adjacent_farms
                        * effects
                            .get("adjacent_farm_food_after_replaceable_parts")
                            .copied()
                            .unwrap_or(0.0)
                } else {
                    (adjacent_farms / 2.0).floor()
                        * effects
                            .get("adjacent_farm_pair_food")
                            .copied()
                            .unwrap_or(0.0)
                };
            }
            _ => {}
        }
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
            if tile.improvement.is_none() && tile.feature.is_some() {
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
                if tile.improvement.is_none() {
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
                city.wonders
                    .keys()
                    .map(|wonder| {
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
            if is_coast_or_lake {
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
            }
        });
        *q.air_patrols.borrow_mut() = None;
        *q.passage_improvements.borrow_mut() = None;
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
            if player.is_minor && !player.is_barbarian {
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
    /// have active nuclear fallout (`fallout_until > self.turn`), letting
    /// `CITY_YIELDS_BOARD_CACHE` survive unchanged across turn boundaries.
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

    #[inline(always)]
    fn board_key_mix(h: &mut u64, v: u64) {
        const MUL: u64 = 0x9E37_79B9_7F4A_7C15;
        let x = (*h ^ v).wrapping_mul(MUL);
        *h = x ^ (x >> 32);
    }

    #[inline(always)]
    fn board_key_mix_str(h: &mut u64, s: &str) {
        let mut sh = 0xcbf2_9ce4_8422_2325u64 ^ (s.len() as u64);
        for &b in s.as_bytes() {
            sh = (sh ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
        }
        Self::board_key_mix(h, sh);
    }

    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn compute_city_base_sig_uncached(
        &self,
        cid: u32,
        owner: usize,
        owner_u16: Option<u16>,
        city_slot: usize,
        city: &City,
        player: &Player,
        cities_gen: u64,
        seat_epoch: u64,
        pressure_players_epoch: u64,
        pressure_turn: u32,
    ) -> u64 {
        let mut city_sig = (u64::from(city.id) << 32)
            ^ (u64::from(city.pop as u32) << 16)
            ^ (u64::from(city.is_capital) << 1)
            ^ u64::from(city.encampment_pillaged);
        Self::board_key_mix(
            &mut city_sig,
            ((city.pos.0 as i64 as u64) << 32) | (city.pos.1 as u32 as u64),
        );
        Self::board_key_mix(&mut city_sig, city.original_owner as u64);
        Self::board_key_mix(
            &mut city_sig,
            ((city.occupied_from.unwrap_or(usize::MAX) as u64) << 32)
                ^ (city.captured_from.unwrap_or(usize::MAX) as u64),
        );
        Self::board_key_mix(
            &mut city_sig,
            Self::loyalty_yield_mult(city.loyalty).to_bits(),
        );
        Self::board_key_mix(
            &mut city_sig,
            u64::from(city.loyalty >= 100.0 - f64::EPSILON),
        );
        Self::board_key_mix(
            &mut city_sig,
            city.great_person_foreign_route_gold.to_bits(),
        );
        if !city.pressure.is_empty() {
            if let Some(rel) = self.city_religion(city) {
                Self::board_key_mix_str(&mut city_sig, rel);
                if let Some(founder) = self
                    .players
                    .iter()
                    .find(|p| p.religion.as_deref() == Some(rel))
                {
                    Self::board_key_mix(&mut city_sig, founder.religion_beliefs.len() as u64);
                    for &b in &founder.religion_beliefs {
                        Self::board_key_mix(&mut city_sig, u64::from(b.id()));
                    }
                }
            }
            if !player.alliances.is_empty() {
                if let Some(partner) = self.alliance_partner(owner, "religious", 3) {
                    if let Some(religion) = self.players[partner].religion.as_deref() {
                        Self::board_key_mix(
                            &mut city_sig,
                            self.religious_followers_in_city(city, religion).to_bits() ^ 0x51A1,
                        );
                    }
                }
            }
        }
        if !player.city_power.is_empty() {
            if let Some(&pwr) = player.city_power.get(&cid) {
                Self::board_key_mix(&mut city_sig, pwr.to_bits() ^ 0x5077_0001);
            }
        }
        if let Some(head) = city.queue.first() {
            match head {
                Item::Unit { unit } => {
                    Self::board_key_mix(&mut city_sig, (1u64 << 48) | u64::from(unit.id()));
                    if *unit == "settler" {
                        Self::board_key_mix(&mut city_sig, city.food.to_bits());
                    }
                }
                Item::Formation { unit, formation } => {
                    Self::board_key_mix(
                        &mut city_sig,
                        (2u64 << 48) | ((*formation as u64) << 32) | u64::from(unit.id()),
                    );
                }
                Item::Building { building } => {
                    Self::board_key_mix(&mut city_sig, (3u64 << 48) | u64::from(building.id()));
                }
                Item::District { district, pos } => {
                    Self::board_key_mix(&mut city_sig, (4u64 << 48) | u64::from(district.id()));
                    Self::board_key_mix(
                        &mut city_sig,
                        ((pos.0 as i64 as u64) << 32) | (pos.1 as u32 as u64),
                    );
                }
                Item::Wonder { wonder, pos } => {
                    Self::board_key_mix(&mut city_sig, (5u64 << 48) | u64::from(wonder.id()));
                    Self::board_key_mix(
                        &mut city_sig,
                        ((pos.0 as i64 as u64) << 32) | (pos.1 as u32 as u64),
                    );
                }
                Item::Project { project } => {
                    Self::board_key_mix(&mut city_sig, (6u64 << 48) | u64::from(project.id()));
                }
                Item::Repair { repair, pos } => {
                    Self::board_key_mix(&mut city_sig, (7u64 << 48) | u64::from(repair.id()));
                    Self::board_key_mix(
                        &mut city_sig,
                        ((pos.0 as i64 as u64) << 32) | (pos.1 as u32 as u64),
                    );
                }
                Item::Product { product } => {
                    Self::board_key_mix(&mut city_sig, (8u64 << 48) | u64::from(product.id()));
                }
            }
        }
        Self::board_key_mix(&mut city_sig, city.owned_tiles.len() as u64);
        for &pos in &city.owned_tiles {
            Self::board_key_mix(
                &mut city_sig,
                ((pos.0 as i64 as u64) << 32) | (pos.1 as u32 as u64),
            );
        }
        Self::board_key_mix(&mut city_sig, city.building_eras.len() as u64);
        for (&b, &era) in &city.building_eras {
            Self::board_key_mix(&mut city_sig, (u64::from(b.id()) << 32) | (era as u64));
        }
        Self::board_key_mix(&mut city_sig, city.districts.len() as u64);
        for &(d, ref positions) in &city.districts.0 {
            let did = u64::from(d.id());
            for &p in positions {
                Self::board_key_mix(&mut city_sig, did ^ ((p.0 as u64) << 16) ^ (p.1 as u64));
            }
        }
        Self::board_key_mix(&mut city_sig, city.buildings.len() as u64);
        for &b in &city.buildings {
            Self::board_key_mix(&mut city_sig, u64::from(b.id()));
        }
        Self::board_key_mix(&mut city_sig, city.pillaged_buildings.len() as u64);
        for &b in &city.pillaged_buildings {
            Self::board_key_mix(&mut city_sig, u64::from(b.id()));
        }
        Self::board_key_mix(&mut city_sig, city.wonders.len() as u64);
        for (&w, p) in &city.wonders {
            Self::board_key_mix(
                &mut city_sig,
                u64::from(w.id()) ^ ((p.0 as u64) << 16) ^ (p.1 as u64),
            );
        }
        Self::board_key_mix(&mut city_sig, city.products.len() as u64);
        for prod in &city.products {
            Self::board_key_mix_str(&mut city_sig, prod.as_str());
        }
        if let Some(directive) = player.city_directives.get(&cid) {
            Self::board_key_mix(
                &mut city_sig,
                ((directive.role as u64) << 2) | u64::from(directive.halt_growth) | 0x100,
            );
            Self::board_key_mix(&mut city_sig, directive.pressure.to_bits());
            Self::board_key_mix(&mut city_sig, directive.emphasis.food.to_bits());
            Self::board_key_mix(&mut city_sig, directive.emphasis.production.to_bits());
            Self::board_key_mix(&mut city_sig, directive.emphasis.gold.to_bits());
            Self::board_key_mix(&mut city_sig, directive.emphasis.science.to_bits());
            Self::board_key_mix(&mut city_sig, directive.emphasis.culture.to_bits());
            Self::board_key_mix(&mut city_sig, directive.emphasis.faith.to_bits());
        }
        if let Some(focus) = player.citizen_focus.get(&cid) {
            Self::board_key_mix(&mut city_sig, 0x200);
            Self::board_key_mix(&mut city_sig, focus.food.to_bits());
            Self::board_key_mix(&mut city_sig, focus.production.to_bits());
            Self::board_key_mix(&mut city_sig, focus.gold.to_bits());
            Self::board_key_mix(&mut city_sig, focus.science.to_bits());
            Self::board_key_mix(&mut city_sig, focus.culture.to_bits());
            Self::board_key_mix(&mut city_sig, focus.faith.to_bits());
        }
        city_sig ^= city_sig >> 29;
        if let Some(o16) = owner_u16 {
            if cid != u32::MAX {
                let mut table = self.query_memo.yields_city_base_sigs.borrow_mut();
                if table.len() <= city_slot {
                    table.resize(city_slot + 1, YieldsCityBaseSigEntry::EMPTY);
                }
                table[city_slot] = YieldsCityBaseSigEntry {
                    owner_cities_gen: cities_gen,
                    seat_epoch,
                    pressure_players_epoch,
                    city_base_sig: city_sig,
                    cid,
                    pressure_turn,
                    owner: o16,
                };
            }
        }
        city_sig
    }

    #[inline(never)]
    fn compute_owner_base_sig_uncached(
        &self,
        owner: usize,
        player: &Player,
        tables: &WorkedYieldTables,
        seat_epoch: u64,
        cities_loc_stamp: u64,
    ) -> Option<u64> {
        let (raw_tech_bits, raw_civic_bits) = self.player_tech_civic_bits(owner)?;
        let tech_bits = raw_tech_bits & tables.yield_tech_bitmask;
        let civic_bits = raw_civic_bits & tables.yield_civic_bitmask;
        let mut owner_sig = (self.barb_pid.unwrap_or(usize::MAX) as u64) << 16;
        Self::board_key_mix(&mut owner_sig, tech_bits as u64);
        Self::board_key_mix(&mut owner_sig, (tech_bits >> 64) as u64);
        Self::board_key_mix(&mut owner_sig, civic_bits as u64);
        Self::board_key_mix(&mut owner_sig, (civic_bits >> 64) as u64);
        Self::board_key_mix_str(&mut owner_sig, self.base_ruleset.id());
        Self::board_key_mix_str(&mut owner_sig, self.difficulty.as_str());
        Self::board_key_mix_str(&mut owner_sig, self.speed.as_str());
        Self::board_key_mix(&mut owner_sig, self.game_speed.scale(100.0).to_bits());
        if let Some(rung) = self.ai_yield_rung.as_deref() {
            Self::board_key_mix(&mut owner_sig, 1);
            Self::board_key_mix_str(&mut owner_sig, rung);
        }
        if let Some(late) = self.ai_late_science_pct {
            Self::board_key_mix(&mut owner_sig, (u64::from(late) << 1) | 1);
        }
        Self::board_key_mix(
            &mut owner_sig,
            self.home_continent(owner).map_or(u64::MAX, |c| c as u64),
        );
        if !player.governor_roster.is_empty() {
            let amani_owner = self
                .established_governor_city(owner, CityYieldNames::get().amani)
                .and_then(|gcid| self.cities.owner_of(gcid))
                .map_or(u64::MAX, |o| o as u64);
            Self::board_key_mix(&mut owner_sig, amani_owner ^ 0xA4A1);
        }
        Self::board_key_mix_str(&mut owner_sig, player.civ.as_str());
        Self::board_key_mix(
            &mut owner_sig,
            u64::from(player.is_minor)
                | (u64::from(player.is_barbarian) << 1)
                | (u64::from(player.is_free_city) << 2)
                | (u64::from(player.anarchy_turns) << 8)
                | ((self.player_era(owner) as u64) << 40),
        );
        Self::board_key_mix_str(&mut owner_sig, player.age.as_str());
        if let Some(gov) = player.government.as_deref() {
            Self::board_key_mix_str(&mut owner_sig, gov);
        }
        if let Some(pan) = player.pantheon.as_deref() {
            Self::board_key_mix_str(&mut owner_sig, pan);
        }
        if let Some(rel) = player.religion.as_deref() {
            Self::board_key_mix_str(&mut owner_sig, rel);
        }
        Self::board_key_mix(&mut owner_sig, player.bankruptcy_amenity_penalty as u64);
        Self::board_key_mix(
            &mut owner_sig,
            self.war_weariness_amenity_loss(owner) as u64,
        );
        Self::board_key_mix(&mut owner_sig, player.citizen_food_bias.to_bits());
        Self::board_key_mix(&mut owner_sig, player.dedications.len() as u64);
        for d in &player.dedications {
            Self::board_key_mix_str(&mut owner_sig, d.as_str());
        }
        Self::board_key_mix(&mut owner_sig, player.gp_claimed.len() as u64);
        for (k, &v) in &player.gp_claimed {
            Self::board_key_mix_str(&mut owner_sig, k.as_str());
            Self::board_key_mix(&mut owner_sig, v as u64);
        }
        Self::board_key_mix(&mut owner_sig, player.governors.len() as u64);
        for &gcid in &player.governors {
            Self::board_key_mix(&mut owner_sig, u64::from(gcid));
        }
        Self::board_key_mix(&mut owner_sig, player.governor_roster.len() as u64);
        for (&gname, gstate) in &player.governor_roster {
            let is_established = self
                .established_roster_governor(owner, gname, gstate)
                .is_some();
            let is_not_disabled = self.turn >= gstate.disabled_until;
            Self::board_key_mix(&mut owner_sig, u64::from(gname.id()));
            Self::board_key_mix(
                &mut owner_sig,
                (u64::from(gstate.city.unwrap_or(u32::MAX)) << 32)
                    | u64::from(is_established)
                    | (u64::from(is_not_disabled) << 1),
            );
            for promo in &gstate.promotions {
                Self::board_key_mix_str(&mut owner_sig, promo.as_str());
            }
        }
        let mut active_alliances = 0u64;
        for (&partner, a) in &player.alliances {
            if a.ends > self.turn {
                active_alliances += 1;
                Self::board_key_mix(&mut owner_sig, (partner as u64) ^ ((a.level as u64) << 16));
                Self::board_key_mix_str(&mut owner_sig, a.kind.as_str());
            }
        }
        Self::board_key_mix(&mut owner_sig, active_alliances);
        if player.counters.has_yield_rules() {
            if let Some(&until) = player.counters.get("warlords_throne_until") {
                Self::board_key_mix(
                    &mut owner_sig,
                    0x1001 | (u64::from(until >= self.turn as i64) << 16),
                );
            }
            for (tag, key) in [
                (0x1002u64, "great_person:library_science"),
                (0x1003, "great_person:university_science"),
                (0x1004, "great_person:research_lab_science"),
                (0x1005, "great_person:workshop_culture"),
                (0x1006, "great_person:strategic_destination_trade_gold"),
                (0x1007, "emergency_city_state_route_gold"),
            ] {
                if let Some(&v) = player.counters.get(key) {
                    Self::board_key_mix(&mut owner_sig, tag);
                    Self::board_key_mix(&mut owner_sig, v as u64);
                }
            }
            if player.counters.has_great_work_rules() {
                player
                    .counters
                    .for_each_rule_in_range("great_work:", "great_work;", |ks, v| {
                        Self::board_key_mix_str(&mut owner_sig, ks);
                        Self::board_key_mix(&mut owner_sig, v as u64);
                    });
            }
            if player.counters.has_trading_post_rules() {
                player.counters.for_each_rule_in_range(
                    "trading_post_city:",
                    "trading_post_city;",
                    |ks, v| {
                        Self::board_key_mix_str(&mut owner_sig, ks);
                        Self::board_key_mix(&mut owner_sig, v as u64);
                    },
                );
            }
        }
        Self::board_key_mix(&mut owner_sig, player.great_work_pieces.len() as u64);
        for piece in &player.great_work_pieces {
            Self::board_key_mix_str(&mut owner_sig, piece.kind.as_str());
            Self::board_key_mix(&mut owner_sig, piece.era as u64);
            Self::board_key_mix_str(&mut owner_sig, piece.creator.as_str());
        }

        let mut table = self.query_memo.yields_owner_sigs.borrow_mut();
        if table.len() <= owner {
            table.resize(self.players.len().max(owner + 1), None);
        }
        table[owner] = Some((seat_epoch, cities_loc_stamp, self.turn, owner_sig));
        Some(owner_sig)
    }

    #[cold]
    #[inline(never)]
    fn mix_active_congress_sig(&self) -> (u64, bool) {
        let mut congress_sig = 0u64;
        let mut has_luxury_congress = false;
        for eff in &self.active_congress_effects {
            if eff.expires > self.turn {
                if eff.resolution == "luxury_policy" {
                    has_luxury_congress = true;
                }
                Self::board_key_mix_str(&mut congress_sig, eff.resolution.as_str());
                Self::board_key_mix_str(&mut congress_sig, eff.outcome.as_str());
                Self::board_key_mix_str(&mut congress_sig, eff.target.as_str());
            }
        }
        (congress_sig, has_luxury_congress)
    }

    #[inline(never)]
    fn resolve_city_luxury_for_key(
        &self,
        owner: usize,
        cid: u32,
        kept: Option<&std::cell::RefCell<KeptDerivations>>,
    ) -> (i64, Option<std::sync::Arc<BTreeMap<u32, i64>>>) {
        let kept_lux = kept.and_then(|held_cell| {
            held_cell
                .borrow()
                .luxuries
                .get(&owner)
                .map(|m| m.get(&cid).copied().unwrap_or(0))
        });
        if let Some(v) = kept_lux {
            return (v, None);
        }
        let memo_lux = self.query_memo.lux_alloc.borrow().as_ref().and_then(|m| {
            m.get(&owner).map(|split| {
                let val = split.get(&cid).copied().unwrap_or(0);
                let cloned = kept.is_some().then(|| std::sync::Arc::new(split.clone()));
                (val, cloned)
            })
        });
        if let Some((val, cloned)) = memo_lux {
            return (val, cloned);
        }
        let split_arc = self.luxury_amenity_allocations_shared(owner);
        let val = split_arc.get(&cid).copied().unwrap_or(0);
        let mut fresh_lux_for_kept = None;
        let need_memo = self.query_memo.lux_alloc.borrow().is_some();
        if need_memo {
            if let Some(memo_map) = self.query_memo.lux_alloc.borrow_mut().as_mut() {
                if kept.is_some() {
                    memo_map.insert(owner, (*split_arc).clone());
                    fresh_lux_for_kept = Some(split_arc);
                } else {
                    let owned =
                        Arc::try_unwrap(split_arc).unwrap_or_else(|shared| (*shared).clone());
                    memo_map.insert(owner, owned);
                }
            }
        } else if kept.is_some() {
            fresh_lux_for_kept = Some(split_arc);
        }
        (val, fresh_lux_for_kept)
    }

    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn compute_empire_cities_sig_uncached(
        &self,
        owner: usize,
        player: &Player,
        tables: &WorkedYieldTables,
        cities_gen: u64,
        city_power_sid: u64,
        mode_flags: u8,
        may_have_gw: bool,
    ) -> u64 {
        let palace_cid = self.cities.palace_city_id(owner).unwrap_or(u32::MAX);
        let mut sig = u64::from(palace_cid) ^ (u64::from(mode_flags) << 56);
        self.cities.with_ids_for_owner(owner, |cids| {
            let bldg_mask = 1u8 | if may_have_gw { 4u8 } else { 0u8 };
            Self::board_key_mix(&mut sig, cids.len() as u64);
            for &ecid in cids {
                let Some(c) = self.cities.get(&ecid) else {
                    continue;
                };
                let cpos_bits = ((c.pos.0 as i64 as u64) << 32) | (c.pos.1 as u32 as u64);
                Self::board_key_mix(&mut sig, (u64::from(c.id) << 32) ^ cpos_bits);
                if !c.wonders.is_empty() {
                    Self::board_key_mix(
                        &mut sig,
                        (u64::from(c.id) << 32) ^ (c.wonders.len() as u64),
                    );
                    Self::board_key_mix(&mut sig, cpos_bits);
                    for (&w, p) in &c.wonders {
                        Self::board_key_mix(
                            &mut sig,
                            u64::from(w.id()) ^ ((p.0 as u64) << 16) ^ (p.1 as u64),
                        );
                    }
                }
                let mut has_regional_power_bldg = false;
                if !c.buildings.is_empty() {
                    for &b in &c.buildings {
                        let eflags = tables
                            .building_empire_flags
                            .get(b.id() as usize)
                            .copied()
                            .unwrap_or(1);
                        if (eflags & 8) != 0 {
                            has_regional_power_bldg = true;
                        }
                        if (eflags & bldg_mask) != 0 {
                            Self::board_key_mix(
                                &mut sig,
                                (u64::from(c.id) << 32) | u64::from(b.id()),
                            );
                            Self::board_key_mix(&mut sig, cpos_bits);
                        }
                    }
                }
                if !c.pillaged_buildings.is_empty() {
                    for &b in &c.pillaged_buildings {
                        let eflags = tables
                            .building_empire_flags
                            .get(b.id() as usize)
                            .copied()
                            .unwrap_or(1);
                        if (eflags & bldg_mask) != 0 {
                            Self::board_key_mix(
                                &mut sig,
                                (u64::from(c.id) << 32) | u64::from(b.id()) | 0x8000_0000,
                            );
                        }
                    }
                }
                if has_regional_power_bldg {
                    let cid_hi = u64::from(c.id) << 32;
                    for &(d, ref positions) in &c.districts.0 {
                        let d_base = cid_hi ^ u64::from(d.id()) ^ 0x5073_0000;
                        for &p in positions {
                            Self::board_key_mix(
                                &mut sig,
                                d_base ^ ((p.0 as u64) << 16) ^ (p.1 as u64),
                            );
                        }
                    }
                    if let Some(&pwr) = player.city_power.get(&c.id) {
                        Self::board_key_mix(&mut sig, cid_hi ^ pwr.to_bits() ^ 0x5077_0002);
                    }
                    if let Some(Item::Project { project }) = c.queue.first() {
                        Self::board_key_mix(
                            &mut sig,
                            cid_hi ^ u64::from(project.id()) ^ 0x5071_0000,
                        );
                    }
                }
            }
        });
        sig ^= sig >> 29;
        let mut table = self.query_memo.yields_empire_cities_sigs.borrow_mut();
        if table.len() <= owner {
            table.resize(self.players.len().max(owner + 1), None);
        }
        table[owner] = Some((cities_gen, city_power_sid, mode_flags, sig));
        sig
    }

    #[inline(never)]
    fn compute_world_sig_uncached(
        &self,
        owner: usize,
        player: &Player,
        players_epoch: u64,
        cities_loc_stamp: u64,
        congress_sig: u64,
    ) -> (u64, u64, u8, u64, u16) {
        let mut ws = congress_sig ^ 0x576F_726C_6431;
        let mut minor_mask = 0u64;
        let mut suz_mask = 0u64;
        let mut wflags = 0u8;
        let players_fit_mask = self.players.len() <= 64;
        if player.is_minor && !player.is_barbarian {
            let suz = self.suzerain_of(owner);
            Self::board_key_mix(&mut ws, (suz.unwrap_or(usize::MAX) as u64) ^ 0x4D49_4E53);
        } else if !player.is_minor && !player.is_barbarian {
            let l3_econ_ally = (!player.alliances.is_empty())
                .then(|| self.alliance_partner(owner, "economic", 3))
                .flatten();
            for m in &self.players {
                if m.is_minor && !m.is_barbarian {
                    let env = self.envoys_at(owner, m.id);
                    let suz = self.suzerain_of(m.id);
                    let is_own_suz = suz == Some(owner);
                    let is_ally_suz = l3_econ_ally.is_some() && suz == l3_econ_ally;
                    if env > 0 || is_own_suz || is_ally_suz {
                        Self::board_key_mix(
                            &mut ws,
                            ((m.id as u64) << 48)
                                ^ (u64::from(m.alive) << 40)
                                ^ (u64::from(is_own_suz) << 39)
                                ^ (u64::from(is_ally_suz) << 38)
                                ^ (env as u64),
                        );
                        Self::board_key_mix_str(&mut ws, m.civ.as_str());
                        if players_fit_mask {
                            minor_mask |= 1u64 << m.id;
                        } else {
                            minor_mask = u64::MAX;
                        }
                        if is_own_suz {
                            if players_fit_mask {
                                suz_mask |= 1u64 << m.id;
                            } else {
                                suz_mask = u64::MAX;
                            }
                        }
                        if (is_own_suz || is_ally_suz) && m.alive {
                            if m.civ == "Geneva" {
                                wflags |= 1;
                            } else if m.civ == "Antananarivo" {
                                wflags |= 2;
                            }
                        }
                    }
                }
            }
        }
        let amani_m = if !player.governor_roster.is_empty() {
            self.established_governor_city(owner, CityYieldNames::get().amani)
                .and_then(|amani_cid| self.cities.owner_of(amani_cid))
                .filter(|&m_id| self.players.get(m_id).is_some_and(|m| m.is_minor))
                .and_then(|m_id| u16::try_from(m_id).ok())
                .filter(|&v| v < u16::MAX)
                .unwrap_or(u16::MAX)
        } else {
            u16::MAX
        };
        if let Some(rel) = player.religion.as_deref() {
            if let Some(founder) = self
                .players
                .iter()
                .find(|p| p.religion.as_deref() == Some(rel))
            {
                Self::board_key_mix(
                    &mut ws,
                    ((founder.id as u64) << 16) ^ (founder.religion_beliefs.len() as u64),
                );
                for &b in &founder.religion_beliefs {
                    Self::board_key_mix(&mut ws, u64::from(b.id()));
                }
            }
        }
        let mut table = self.query_memo.yields_world_sigs.borrow_mut();
        if table.len() <= owner {
            table.resize(self.players.len().max(owner + 1), None);
        }
        table[owner] = Some((
            players_epoch,
            cities_loc_stamp,
            self.turn,
            congress_sig,
            ws,
            minor_mask,
            wflags,
            suz_mask,
            amani_m,
        ));
        (ws, minor_mask, wflags, suz_mask, amani_m)
    }

    #[cold]
    #[inline(never)]
    fn at_war_non_barb_slow(&self, owner: usize, player: &Player) -> bool {
        (!self.at_war.is_empty()
            || self.is_arena()
            || self.plays_to_the_last_civ()
            || player.is_free_city
            || self.barb_pid == Some(owner))
            && (self.at_war.iter().any(|&(a, b)| {
                let other_id = if a == owner {
                    b
                } else if b == owner {
                    a
                } else {
                    return false;
                };
                self.players
                    .get(other_id)
                    .is_some_and(|o| o.alive && !o.is_barbarian)
            }) || self.players.iter().any(|other| {
                other.id != owner
                    && other.alive
                    && !other.is_barbarian
                    && self.is_at_war(owner, other.id)
            }))
    }

    #[cold]
    #[inline(never)]
    fn mix_trade_deals_into_world_sig(&self, owner: usize, world_sig: &mut u64) {
        for deal in &self.active_trade_deals {
            if deal.ends > self.turn && (deal.from == owner || deal.to == owner) {
                Self::board_key_mix(world_sig, ((deal.from as u64) << 16) ^ (deal.to as u64));
                for (res, &amt) in &deal.offer.resources {
                    Self::board_key_mix_str(world_sig, res.as_str());
                    Self::board_key_mix(world_sig, amt as u64);
                }
                for (res, &amt) in &deal.request.resources {
                    Self::board_key_mix_str(world_sig, res.as_str());
                    Self::board_key_mix(world_sig, (amt as u64).rotate_left(17));
                }
            }
        }
    }

    #[inline(never)]
    fn mix_routes_into_world_sig(
        &self,
        cid: u32,
        owner: usize,
        city: &City,
        player: &Player,
        cities_loc_stamp: u64,
        world_sig: &mut u64,
    ) -> (bool, bool) {
        let mut has_outgoing_route = false;
        let sankore = CityYieldNames::get().university_of_sankore;
        for r in &self.routes {
            if r.origin != cid && r.dest != cid {
                continue;
            }
            Self::board_key_mix(
                world_sig,
                (u64::from(r.origin) << 32) ^ u64::from(r.dest) ^ ((r.owner as u64) << 16),
            );
            if r.dest == cid {
                if let Some(ro) = self.players.get(r.owner) {
                    Self::board_key_mix_str(world_sig, ro.civ.as_str());
                    Self::board_key_mix(
                        world_sig,
                        u64::from(ro.is_minor)
                            | (u64::from(ro.is_barbarian) << 1)
                            | (u64::from(ro.anarchy_turns) << 8),
                    );
                    if let Some(gov) = ro.government.as_deref() {
                        Self::board_key_mix_str(world_sig, gov);
                    }
                    for &p in &ro.policies {
                        Self::board_key_mix(world_sig, u64::from(p.id()));
                    }
                }
            }
            if r.origin == cid {
                has_outgoing_route = true;
                if let Some(dc) = self.cities.get(&r.dest) {
                    let dc_has_sankore =
                        !dc.wonders.is_empty() && dc.wonders.contains_key(&sankore);
                    Self::board_key_mix(
                        world_sig,
                        (u64::from(dc.id) << 32)
                            | ((dc.owner as u64) << 16)
                            | (u64::from(dc.pop as u32) << 48)
                            | (dc.districts.len() as u64)
                            | (u64::from(dc_has_sankore) << 62)
                            | (u64::from(dc.encampment_pillaged) << 63),
                    );
                    Self::board_key_mix(
                        world_sig,
                        ((dc.pos.0 as i64 as u64) << 32) | (dc.pos.1 as u32 as u64),
                    );
                    Self::board_key_mix(world_sig, dc.great_person_foreign_route_gold.to_bits());
                    for &(d, ref positions) in &dc.districts.0 {
                        let did = u64::from(d.id());
                        for &p in positions {
                            Self::board_key_mix(
                                world_sig,
                                did ^ ((p.0 as u64) << 16) ^ (p.1 as u64),
                            );
                        }
                    }
                    for &pos in &dc.owned_tiles {
                        Self::board_key_mix(
                            world_sig,
                            ((pos.0 as i64 as u64) << 32) | (pos.1 as u32 as u64),
                        );
                    }
                    if let Some(dp) = self.players.get(dc.owner) {
                        Self::board_key_mix_str(world_sig, dp.civ.as_str());
                        Self::board_key_mix(
                            world_sig,
                            u64::from(dp.is_minor) | (u64::from(dp.is_barbarian) << 1),
                        );
                    }
                }
            }
        }
        if has_outgoing_route
            && !city.pressure.is_empty()
            && self.player_can_have_cs_bonus(owner)
            && self.grants_city_state_unique_bonus(owner, "Chinguetti")
        {
            if let Some(religion) = player
                .religion
                .as_deref()
                .or_else(|| self.city_religion(city))
            {
                Self::board_key_mix(
                    world_sig,
                    self.religious_followers_in_city(city, religion).to_bits() ^ 0xC419,
                );
            }
        }
        let route_walk_sensitive = has_outgoing_route && {
            let tp = self.trading_post_route_ctx(owner);
            tp.free_own_posts || tp.has_foreign_posts || self.route_gold_wonder_stands()
        };
        if route_walk_sensitive {
            Self::board_key_mix(world_sig, cities_loc_stamp);
        }
        (has_outgoing_route, route_walk_sensitive)
    }

    #[inline(never)]
    fn city_yields_board_key(
        &self,
        cid: u32,
        kept: Option<&std::cell::RefCell<KeptDerivations>>,
    ) -> Option<CityYieldsBoardKeyInfo> {
        if self.is_arena()
            || self.query_memo.policy_reads_on.get()
            || self.query_memo.auditing_rival_yields.get()
            || self.query_memo.audits_rival_yields.get()
            || !self.observed_tile_yield_adjustments.is_empty()
            || !self.observed_city_worked_tiles.is_empty()
            || !self.observed_city_specialists.is_empty()
            || !self.observed_city_amenity_adjustments.is_empty()
            || !self.observed_city_housing_adjustments.is_empty()
            || !self.observed_route_yields.is_empty()
            || !self.observed_incoming_route_deltas.is_empty()
            || !self.observed_city_palaces.is_empty()
            || self.observed_great_work_housing.is_some()
            || !self.observed_appeal.is_empty()
            || !self.observed_fresh_water.is_empty()
            || (!self.game_modes.is_empty() && self.game_mode("monopolies"))
        {
            return None;
        }
        let tiles_state_id = self.map.tiles.state_id();
        if tiles_state_id == 0 {
            return None;
        }
        let city = self.cities.get(&cid)?;
        let owner = city.owner;
        let player = self.players.get(owner)?;
        if !player.attached_modifiers.is_empty()
            || !player.citizen_locks.is_empty()
            || !player.specialist_locks.is_empty()
        {
            return None;
        }
        let tables = worked_yield_tables(&self.rules);

        let mut settings_sig = (u64::from(self.human_seats.contains(&owner)) << 8)
            ^ (u64::from(self.handicap_exempt.contains(&owner)) << 9)
            ^ (u64::from(self.plays_to_the_last_civ()) << 10);
        if let Some(&cheat) = self.seat_cheat_levels.get(&owner) {
            Self::board_key_mix(&mut settings_sig, ((cheat as u64) << 1) | 1);
        }
        settings_sig ^= settings_sig >> 29;

        let players_epoch = self.players.epoch_beyond_sight();
        let cities_loc_stamp = self.cities.location_stamp();
        let seat_epoch = self.players.seat_epoch(owner).unwrap_or(0);
        let cities_gen = self.cities.owner_generation(owner);

        let (pressure_players_epoch, pressure_turn) = if city.pressure.is_empty() {
            (0, 0)
        } else {
            (players_epoch, self.turn)
        };
        let city_slot = (cid as usize) & 63;
        let owner_u16 = u16::try_from(owner).ok();
        let cached_city_sig = owner_u16.and_then(|o16| {
            self.query_memo
                .yields_city_base_sigs
                .borrow()
                .get(city_slot)
                .copied()
                .filter(|e| {
                    e.cid == cid
                        && e.owner == o16
                        && e.owner_cities_gen == cities_gen
                        && e.seat_epoch == seat_epoch
                        && e.pressure_players_epoch == pressure_players_epoch
                        && e.pressure_turn == pressure_turn
                })
                .map(|e| e.city_base_sig)
        });
        let mut city_sig = match cached_city_sig {
            Some(sig) => sig,
            None => self.compute_city_base_sig_uncached(
                cid,
                owner,
                owner_u16,
                city_slot,
                city,
                player,
                cities_gen,
                seat_epoch,
                pressure_players_epoch,
                pressure_turn,
            ),
        };
        let cached_owner_sig = self
            .query_memo
            .yields_owner_sigs
            .borrow()
            .get(owner)
            .copied()
            .flatten()
            .filter(|&(c_se, c_cl, c_turn, _)| {
                c_se == seat_epoch && c_cl == cities_loc_stamp && c_turn == self.turn
            });
        let owner_base_sig = match cached_owner_sig {
            Some((_, _, _, c_osig)) => c_osig,
            None => self.compute_owner_base_sig_uncached(
                owner,
                player,
                tables,
                seat_epoch,
                cities_loc_stamp,
            )?,
        };
        // Always fold `player.policies` outside the epoch-cached owner base so
        // scoped counterfactuals (`Players::mutate_policies_only`, which leaves
        // `seat_epoch` and `players_epoch` untouched) never observe a stale key.
        // Skip policies whose effects cannot alter modeled city yields so
        // counterfactual card toggles and live policy swaps share cache hits.
        let mut owner_sig = owner_base_sig;
        let mut has_garrison_policy = false;
        let mut yield_policy_count = 0u64;
        let not_anarchy = player.anarchy_turns == 0;
        let policy_flags = tables.policy_yield_flags.as_slice();
        for &p in &player.policies {
            let pid_u = p.id() as usize;
            let pf = policy_flags
                .get(pid_u)
                .copied()
                .unwrap_or(POLICY_FLAG_AFFECTS_YIELDS);
            if (pf & POLICY_FLAG_AFFECTS_YIELDS) != 0 {
                yield_policy_count += 1;
                Self::board_key_mix(&mut owner_sig, pid_u as u64);
                if not_anarchy && (pf & POLICY_FLAG_GARRISON_AMENITY) != 0 {
                    has_garrison_policy = true;
                }
            }
        }
        Self::board_key_mix(&mut owner_sig, yield_policy_count);
        owner_sig ^= owner_sig >> 29;
        if has_garrison_policy {
            let has_mil = self.unit_ids_at(city.pos).iter().any(|&uid| {
                let u = &self.units[&uid];
                u.owner == owner
                    && tables
                        .unit_is_military
                        .get(u.kind.id() as usize)
                        .copied()
                        .unwrap_or(false)
            });
            Self::board_key_mix(&mut city_sig, u64::from(has_mil) ^ 0x6A22);
            city_sig ^= city_sig >> 29;
        }

        let (congress_sig, has_luxury_congress) = if self.active_congress_effects.is_empty() {
            (0u64, false)
        } else {
            self.mix_active_congress_sig()
        };
        let may_have_gw = !player.great_work_pieces.is_empty()
            || !player.gp_claimed.is_empty()
            || player.counters.has_great_work_rules();
        let mode_flags = u8::from(has_luxury_congress) | (u8::from(may_have_gw) << 1);
        let city_power_sid = player.city_power.state_id();
        let need_luxury_split =
            has_luxury_congress || self.cities.with_ids_for_owner(owner, |cids| cids.len() > 4);
        // Decouple empire-wide luxury allocation from `empire_cities_sig`:
        // fold only `cid`'s own allocated luxury count into `city_sig` so pop,
        // district, project, religion, or garrison changes in other cities do
        // not invalidate `cid` when its luxury share is unchanged.
        let mut fresh_lux_for_kept: Option<std::sync::Arc<BTreeMap<u32, i64>>> = None;
        if need_luxury_split {
            let (lux_for_cid, fresh) = self.resolve_city_luxury_for_key(owner, cid, kept);
            fresh_lux_for_kept = fresh;
            Self::board_key_mix(&mut city_sig, (lux_for_cid as u64) ^ 0x4C55_5831);
            city_sig ^= city_sig >> 29;
        }
        let cached_empire_sig = self
            .query_memo
            .yields_empire_cities_sigs
            .borrow()
            .get(owner)
            .copied()
            .flatten()
            .filter(|&(c_cgen, c_cp, c_mf, _)| {
                c_cgen == cities_gen && c_cp == city_power_sid && c_mf == mode_flags
            });
        let empire_cities_sig = match cached_empire_sig {
            Some((_, _, _, c_sig)) => c_sig,
            None => self.compute_empire_cities_sig_uncached(
                owner,
                player,
                tables,
                cities_gen,
                city_power_sid,
                mode_flags,
                may_have_gw,
            ),
        };

        let cached_world_sig = self
            .query_memo
            .yields_world_sigs
            .borrow()
            .get(owner)
            .copied()
            .flatten()
            .filter(|&(c_pe, c_cl, c_turn, c_csig, _, _, _, _, _)| {
                c_pe == players_epoch
                    && c_cl == cities_loc_stamp
                    && c_turn == self.turn
                    && c_csig == congress_sig
            });
        let (mut world_sig, minor_ids_mask, owner_world_flags, suz_owned_mask, amani_minor) =
            match cached_world_sig {
                Some((_, _, _, _, c_wsig, c_mask, c_flags, c_suz_mask, c_amani)) => {
                    (c_wsig, c_mask, c_flags, c_suz_mask, c_amani)
                }
                None => self.compute_world_sig_uncached(
                    owner,
                    player,
                    players_epoch,
                    cities_loc_stamp,
                    congress_sig,
                ),
            };
        if !self.at_war.is_empty() && minor_ids_mask != 0 {
            if self.players.len() <= 64 {
                let mut bits = minor_ids_mask;
                while bits != 0 {
                    let m_id = bits.trailing_zeros() as usize;
                    bits &= bits - 1;
                    if self.is_at_war(owner, m_id) {
                        Self::board_key_mix(&mut world_sig, ((m_id as u64) << 16) ^ 0xA7A2);
                    }
                }
            } else {
                for m in &self.players {
                    if m.is_minor && !m.is_barbarian && self.is_at_war(owner, m.id) {
                        Self::board_key_mix(&mut world_sig, ((m.id as u64) << 16) ^ 0xA7A2);
                    }
                }
            }
        }
        if (owner_world_flags & 1) != 0 {
            Self::board_key_mix(
                &mut world_sig,
                u64::from(self.at_war_with_any_civilization(owner)) ^ 0x6E4E,
            );
        }
        if (owner_world_flags & 2) != 0 {
            Self::board_key_mix(
                &mut world_sig,
                (player.great_people.len().min(15) as u64) ^ 0xA47A,
            );
        }
        // Hash owned-tile stamps only for city-states suzerained by `owner`
        // (or hosting `owner`'s established Amani) so unrelated rival city
        // foundings/captures and redacted decision views share cache hits.
        if suz_owned_mask != 0 || amani_minor != u16::MAX {
            self.cities.with_vision_stamps(|city_stamps| {
                if self.players.len() <= 64 {
                    let mut bits = suz_owned_mask;
                    while bits != 0 {
                        let m_id = bits.trailing_zeros() as usize;
                        bits &= bits - 1;
                        Self::board_key_mix(
                            &mut world_sig,
                            ((m_id as u64) << 32) ^ city_stamps.owned(m_id) ^ 0x5023,
                        );
                    }
                } else {
                    for &(m_id, raw) in &player.envoys {
                        if raw >= 3 && self.suzerain_of(m_id) == Some(owner) {
                            Self::board_key_mix(
                                &mut world_sig,
                                ((m_id as u64) << 32) ^ city_stamps.owned(m_id) ^ 0x5023,
                            );
                        }
                    }
                }
                if amani_minor != u16::MAX {
                    let m_id = usize::from(amani_minor);
                    Self::board_key_mix(
                        &mut world_sig,
                        ((m_id as u64) << 32) ^ city_stamps.owned(m_id) ^ 0xA4A5,
                    );
                }
            });
        }
        if player.civ == "Canada" {
            Self::board_key_mix(&mut world_sig, cities_loc_stamp);
        }
        // Hash whether `owner` is at war with any living non-barbarian seat
        // (matching `citizen_strategy_with_food_inner`, including suzerain war
        // propagation for city-states).
        let at_war_non_barb = if let Some(mut mask) = self.war_mask_cached(owner) {
            let mut found = false;
            while mask != 0 {
                let idx = mask.trailing_zeros() as usize;
                mask &= mask - 1;
                if idx != owner && self.players[idx].alive && !self.players[idx].is_barbarian {
                    found = true;
                    break;
                }
            }
            found
        } else {
            self.at_war_non_barb_slow(owner, player)
        };
        if at_war_non_barb {
            Self::board_key_mix(&mut world_sig, 0xA7A2_0001);
        }
        // Hash active luxury trade deals touching `owner` only when `lux_for_cid`
        // was not already folded into `city_sig` (`!need_luxury_split`).
        if !need_luxury_split && !self.active_trade_deals.is_empty() {
            self.mix_trade_deals_into_world_sig(owner, &mut world_sig);
        }
        // Hash trade routes touching `cid` and their partner city/owner state.
        let (has_outgoing_route, route_walk_sensitive) = if !self.routes.is_empty() {
            self.mix_routes_into_world_sig(
                cid,
                owner,
                city,
                player,
                cities_loc_stamp,
                &mut world_sig,
            )
        } else {
            (false, false)
        };
        world_sig ^= world_sig >> 29;
        let fallout_turn = if self.map_max_fallout_until() > self.turn {
            self.turn
        } else {
            0
        };

        Some((
            CityYieldsBoardKey {
                rules_ptr: std::sync::Arc::as_ptr(&self.rules) as usize,
                cid,
                owner: owner as u16,
                fallout_turn,
                world_era: self.world_era as u16,
                tiles_state_id,
                tiles_len: self.map.tiles.len() as u32,
                settings_sig,
                city_sig,
                owner_sig,
                empire_cities_sig,
                world_sig,
            },
            has_outgoing_route,
            route_walk_sensitive,
            need_luxury_split,
            fresh_lux_for_kept,
        ))
    }

    #[inline]
    fn city_yields_key_matches_ignoring_tiles(
        a: &CityYieldsBoardKey,
        b: &CityYieldsBoardKey,
    ) -> bool {
        a.rules_ptr == b.rules_ptr
            && a.cid == b.cid
            && a.owner == b.owner
            && a.fallout_turn == b.fallout_turn
            && a.world_era == b.world_era
            && a.tiles_len == b.tiles_len
            && a.settings_sig == b.settings_sig
            && a.city_sig == b.city_sig
            && a.owner_sig == b.owner_sig
            && a.empire_cities_sig == b.empire_cities_sig
            && a.world_sig == b.world_sig
    }

    fn distant_tile_writes_leave_city_yields_unchanged(
        &self,
        cid: u32,
        owner: usize,
        has_outgoing_route: bool,
        need_luxury_split: bool,
        prev_tiles_state_id: u64,
    ) -> bool {
        let Some(writes) = self
            .map
            .tiles
            .single_writes_since_state(prev_tiles_state_id)
        else {
            return false;
        };
        if writes.len() > 256 {
            return false;
        }
        let tiles = self.map.tiles.values().as_slice();
        let adj = self.map.cached_neighbor_indices();

        // Hoist relevant city centers (only `cid` when `need_luxury_split`
        // already folded `lux_for_cid` into `city_sig`, otherwise every city
        // of `owner`) plus any past-ring-3 anchors and outgoing route dests.
        let mut centers_stack = [(0i32, 0i32); 32];
        let mut centers_len = 0usize;
        let mut centers_overflow: Vec<Pos> = Vec::new();
        let mut extra_anchors: Vec<Pos> = Vec::new();
        let mut regional_cids_stack = [0u32; 16];
        let mut regional_cids_len = 0usize;
        let mut regional_cids_overflow: Vec<u32> = Vec::new();
        if need_luxury_split {
            let tables = worked_yield_tables(&self.rules);
            let Some(target_city) = self.cities.get(&cid) else {
                return false;
            };
            centers_stack[0] = target_city.pos;
            centers_len = 1;
            for (_, positions) in &target_city.districts.0 {
                for &dpos in positions {
                    if self.wdist_capped(target_city.pos, dpos, 4) > 3 {
                        extra_anchors.push(dpos);
                    }
                }
            }
            for &wp in target_city.wonders.values() {
                if self.wdist_capped(target_city.pos, wp, 4) > 3 {
                    extra_anchors.push(wp);
                }
            }
            if let Some(&toa_pos) = target_city.wonders.get(&crate::name!("temple_artemis")) {
                centers_stack[centers_len] = toa_pos;
                centers_len += 1;
            }
            self.cities.with_ids_for_owner(owner, |cids| {
                for &ecid in cids {
                    if ecid == cid {
                        continue;
                    }
                    let Some(c) = self.cities.get(&ecid) else {
                        continue;
                    };
                    let has_reg = c.buildings.iter().any(|&b| {
                        (tables
                            .building_empire_flags
                            .get(b.id() as usize)
                            .copied()
                            .unwrap_or(1)
                            & 8)
                            != 0
                    });
                    if has_reg {
                        if regional_cids_len < regional_cids_stack.len() {
                            regional_cids_stack[regional_cids_len] = ecid;
                            regional_cids_len += 1;
                        } else {
                            regional_cids_overflow.push(ecid);
                        }
                        for (_, positions) in &c.districts.0 {
                            extra_anchors.extend_from_slice(positions);
                        }
                    }
                }
            });
        } else {
            self.cities.with_ids_for_owner(owner, |cids| {
                for &ecid in cids {
                    let Some(c) = self.cities.get(&ecid) else {
                        continue;
                    };
                    if centers_len < centers_stack.len() {
                        centers_stack[centers_len] = c.pos;
                        centers_len += 1;
                    } else {
                        centers_overflow.push(c.pos);
                    }
                    for (_, positions) in &c.districts.0 {
                        for &dpos in positions {
                            if self.wdist_capped(c.pos, dpos, 4) > 3 {
                                extra_anchors.push(dpos);
                            }
                        }
                    }
                    for &wp in c.wonders.values() {
                        if self.wdist_capped(c.pos, wp, 4) > 3 {
                            extra_anchors.push(wp);
                        }
                    }
                }
            });
        }
        let centers = &centers_stack[..centers_len];
        let regional_cids = &regional_cids_stack[..regional_cids_len];

        let mut route_dests_stack = [0u32; 16];
        let mut route_dests_len = 0usize;
        let mut route_dests_overflow: Vec<u32> = Vec::new();
        if has_outgoing_route {
            for r in &self.routes {
                if r.origin == cid {
                    if route_dests_len < route_dests_stack.len() {
                        route_dests_stack[route_dests_len] = r.dest;
                        route_dests_len += 1;
                    } else {
                        route_dests_overflow.push(r.dest);
                    }
                }
            }
        }
        let route_dests = &route_dests_stack[..route_dests_len];
        let owner_and_suz_mask = (!need_luxury_split && self.players.len() <= 64).then(|| {
            let mut mask = 1u64 << owner;
            for m in &self.players {
                if m.is_minor && self.suzerain_of(m.id) == Some(owner) {
                    mask |= 1u64 << m.id;
                }
            }
            mask
        });
        let is_owner_or_suzerained = |towner: usize| -> bool {
            if let Some(mask) = owner_and_suz_mask {
                (mask & (1u64 << towner)) != 0
            } else {
                towner == owner
                    || (self.players[towner].is_minor && self.suzerain_of(towner) == Some(owner))
            }
        };
        let national_park = crate::name!("national_park");

        for &(_, _, pos_opt) in writes {
            let Some(wpos) = pos_opt else {
                return false;
            };
            let Some(widx) = self.map.tiles.index_of(wpos) else {
                return false;
            };
            let tile = &tiles[widx];
            if tile.wonder.is_some() {
                return false;
            }
            if let Some(ocid) = tile.owner_city {
                if ocid == cid {
                    return false;
                }
                if has_outgoing_route
                    && (route_dests.contains(&ocid)
                        || (!route_dests_overflow.is_empty()
                            && route_dests_overflow.contains(&ocid)))
                {
                    return false;
                }
                if need_luxury_split {
                    if let Some(towner) = self.cities.owner_of(ocid) {
                        if towner == owner
                            && (tile.district.is_some()
                                || tile.improvement == Some(national_park)
                                || regional_cids.contains(&ocid)
                                || (!regional_cids_overflow.is_empty()
                                    && regional_cids_overflow.contains(&ocid)))
                        {
                            return false;
                        }
                    }
                } else if let Some(towner) = self.cities.owner_of(ocid) {
                    if is_owner_or_suzerained(towner) {
                        return false;
                    }
                }
            }
            // Any tile adjacent to a relevant owned plot can change appeal or
            // district adjacency even if placed past ring 4 in synthetic tests.
            let fallback_nbrs;
            let nbr_slice = match adj {
                Some(a) => a[widx].as_slice(),
                None => {
                    fallback_nbrs = self.map.neighbor_indices(widx);
                    fallback_nbrs.as_slice()
                }
            };
            let adj_to_relevant = if need_luxury_split {
                nbr_slice
                    .iter()
                    .any(|&nidx| tiles[nidx as usize].owner_city == Some(cid))
            } else {
                nbr_slice.iter().any(|&nidx| {
                    tiles[nidx as usize]
                        .owner_city
                        .and_then(|ocid| self.cities.owner_of(ocid))
                        .is_some_and(is_owner_or_suzerained)
                })
            };
            if adj_to_relevant {
                return false;
            }
            let near_city = centers
                .iter()
                .chain(centers_overflow.iter())
                .any(|&cpos| self.wdist_capped(wpos, cpos, 5) <= 4)
                || (!extra_anchors.is_empty()
                    && extra_anchors
                        .iter()
                        .any(|&apos| self.wdist_capped(wpos, apos, 2) <= 1));
            if near_city {
                return false;
            }
        }
        true
    }

    /// 128-bit order-independent signature of foreign destination cities' tiles
    /// for `cid`'s outgoing trade routes so Pass-3 cross-board reconciliation
    /// covers cities with outgoing routes when `!route_walk_sensitive`.
    fn city_route_dest_tiles_sig(&self, cid: u32, owner: usize, fallout_turn: u32) -> (u64, u64) {
        const MUL1: u64 = 0x9E37_79B9_7F4A_7C15;
        const MUL2: u64 = 0xBF58_476D_1CE4_E5B9;
        let tiles = self.map.tiles.values().as_slice();
        let mut seen_dests = [0u32; 16];
        let mut seen_len = 0usize;
        let mut seen_overflow: Vec<u32> = Vec::new();
        let mut h1 = 0x726F_7574_6531_0001u64;
        let mut h2 = 0x726F_7574_6532_0002u64;
        for r in &self.routes {
            if r.origin != cid {
                continue;
            }
            let dest = r.dest;
            if seen_dests[..seen_len].contains(&dest)
                || (!seen_overflow.is_empty() && seen_overflow.contains(&dest))
            {
                continue;
            }
            if seen_len < seen_dests.len() {
                seen_dests[seen_len] = dest;
                seen_len += 1;
            } else {
                seen_overflow.push(dest);
            }
            let Some(dc) = self.cities.get(&dest) else {
                continue;
            };
            if dc.owner == owner {
                continue;
            }
            h1 = (h1 ^ u64::from(dest)).wrapping_mul(MUL1);
            h2 = (h2 ^ u64::from(dest).rotate_left(17)).wrapping_mul(MUL2);
            let mut sum = (0u64, 0u64);
            for &pos in &dc.owned_tiles {
                if let Some(idx) = self.map.tiles.index_of(pos) {
                    let th = self.empire_local_tile_hash(idx, &tiles[idx], fallout_turn);
                    sum.0 = sum.0.wrapping_add(th.0);
                    sum.1 = sum.1.wrapping_add(th.1);
                }
            }
            for (_, positions) in &dc.districts.0 {
                for &dpos in positions {
                    if !dc.owned_tiles.contains(&dpos) {
                        if let Some(idx) = self.map.tiles.index_of(dpos) {
                            let th = self.empire_local_tile_hash(idx, &tiles[idx], fallout_turn);
                            sum.0 = sum.0.wrapping_add(th.0);
                            sum.1 = sum.1.wrapping_add(th.1);
                        }
                    }
                }
            }
            h1 = (h1 ^ sum.0).wrapping_mul(MUL1);
            h2 = (h2 ^ sum.1).wrapping_mul(MUL2);
        }
        (h1 ^ (h1 >> 29), h2 ^ (h2 >> 31))
    }

    /// 128-bit canonical signature of every tile that can affect `owner`'s
    /// modeled city yields when `!has_outgoing_route && !route_walk_sensitive`:
    /// every plot owned by `owner` (or a suzerained / Amani-hosted minor
    /// city-state), every city center / district / wonder plot of those cities,
    /// and every 1-ring neighbor of those plots (deduplicated in tile-index
    /// order), plus map dimensions and topology.
    ///
    /// Order-independent 128-bit hash of one tile's yield-relevant fields,
    /// keyed by its dense map index so an empire's local-tile signature can be
    /// summed commutatively (zero sorting) and updated in O(writes) via
    /// `single_writes_since_state`.
    #[inline]
    fn empire_local_tile_hash(&self, idx: usize, tile: &Tile, fallout_turn: u32) -> (u64, u64) {
        self.empire_local_tile_hash_with_owners(idx, tile, fallout_turn, None)
    }

    #[inline]
    fn empire_local_tile_hash_with_owners(
        &self,
        idx: usize,
        tile: &Tile,
        fallout_turn: u32,
        owner_table: Option<&[u16]>,
    ) -> (u64, u64) {
        const MUL1: u64 = 0x9E37_79B9_7F4A_7C15;
        const MUL2: u64 = 0xBF58_476D_1CE4_E5B9;
        #[inline(always)]
        fn mix2(h1: &mut u64, h2: &mut u64, v: u64) {
            *h1 = (*h1 ^ v).wrapping_mul(MUL1);
            *h2 = (*h2 ^ v.rotate_left(17)).wrapping_mul(MUL2);
        }
        let crate::world::Tile {
            pos,
            terrain,
            assumed_traversable,
            assumed_navigable,
            feature,
            hills,
            resource,
            improvement,
            improvement_owner,
            pillaged,
            district,
            district_foundation,
            wonder,
            owner_city,
            river_edges,
            riverside,
            cliff_edges,
            road,
            continent,
            disaster_faith,
            disaster_food,
            disaster_production,
            drought,
            coastal_lowland,
            flooded,
            submerged,
            fallout_until,
            storm,
        } = tile;
        #[inline(always)]
        fn pack_bool6(a: &[bool; 6]) -> u64 {
            let lo = u32::from_le_bytes([a[0] as u8, a[1] as u8, a[2] as u8, a[3] as u8]);
            ((u64::from(lo).wrapping_mul(0x0102_0408) >> 24) & 0xF)
                | (u64::from(a[4]) << 4)
                | (u64::from(a[5]) << 5)
        }
        let rbits = pack_bool6(river_edges);
        let cbits = pack_bool6(cliff_edges);
        let has_fallout = fallout_turn != 0 && *fallout_until > fallout_turn;
        let flags = u64::from(*hills)
            | (u64::from(*pillaged) << 1)
            | (u64::from(*riverside) << 2)
            | (u64::from(*drought) << 3)
            | (u64::from(*flooded) << 4)
            | (u64::from(*submerged) << 5)
            | (u64::from(*assumed_traversable) << 6)
            | (u64::from(*assumed_navigable) << 7)
            | (u64::from(has_fallout) << 8)
            | (rbits << 9)
            | (cbits << 15)
            | (u64::from(*road) << 21)
            | (u64::from(*coastal_lowland) << 29);
        let idx_and_oc = (idx as u32 as u64) | (u64::from(owner_city.unwrap_or(u32::MAX)) << 32);
        let mut h1 = 0x517C_C1B7_2722_0A95u64 ^ idx_and_oc.wrapping_mul(MUL1);
        let mut h2 = 0x94D0_49BB_1331_11EBu64 ^ idx_and_oc.wrapping_mul(MUL2);
        mix2(
            &mut h1,
            &mut h2,
            ((pos.0 as i64 as u64) << 32) | (pos.1 as u32 as u64),
        );
        mix2(
            &mut h1,
            &mut h2,
            u64::from(terrain.id()) | (u64::from(feature.map_or(u32::MAX, Name::id)) << 32),
        );
        mix2(
            &mut h1,
            &mut h2,
            u64::from(resource.map_or(u32::MAX, Name::id))
                | (u64::from(improvement.map_or(u32::MAX, Name::id)) << 32),
        );
        mix2(
            &mut h1,
            &mut h2,
            u64::from(district.map_or(u32::MAX, Name::id))
                | (u64::from(wonder.map_or(u32::MAX, Name::id)) << 32),
        );
        let oc_owner = match *owner_city {
            None => 0xFFFFu64,
            Some(oc) => match owner_table {
                Some(table) => table.get(oc as usize).copied().map_or(0xFFFFu64, u64::from),
                None => self.cities.owner_of(oc).map_or(0xFFFFu64, |o| o as u64),
            },
        };
        mix2(&mut h1, &mut h2, flags | (oc_owner << 40));
        if continent.is_some()
            || improvement_owner.is_some()
            || storm.is_some()
            || district_foundation.is_some()
        {
            let df = district_foundation
                .map_or(u64::MAX, |f| f.cost.to_bits() ^ u64::from(f.district.id()));
            mix2(
                &mut h1,
                &mut h2,
                (continent.map_or(0xFFFFu64, |c| c as u64) << 48)
                    ^ (improvement_owner.map_or(0xFFFFu64, |o| o as u64) << 32)
                    ^ u64::from(storm.map_or(u32::MAX, Name::id))
                    ^ df,
            );
        }
        if *disaster_faith != 0.0 || *disaster_food != 0.0 || *disaster_production != 0.0 {
            mix2(&mut h1, &mut h2, disaster_faith.to_bits());
            mix2(&mut h1, &mut h2, disaster_food.to_bits());
            mix2(&mut h1, &mut h2, disaster_production.to_bits());
        }
        h1 ^= h1 >> 29;
        h2 ^= h2 >> 31;
        (h1, h2)
    }

    #[inline]
    fn finalize_empire_local_tiles_sig(header: (u64, u64), sum: (u64, u64)) -> (u64, u64) {
        const MUL1: u64 = 0x9E37_79B9_7F4A_7C15;
        const MUL2: u64 = 0xBF58_476D_1CE4_E5B9;
        let mut h1 = (header.0 ^ sum.0).wrapping_mul(MUL1);
        let mut h2 = (header.1 ^ sum.1).wrapping_mul(MUL2);
        h1 ^= h1 >> 29;
        h2 ^= h2 >> 31;
        (h1, h2)
    }

    #[inline]
    fn empire_local_tiles_dim(&self) -> u64 {
        let topo_bits = match self.map.topology {
            crate::world::Topology::Rectangle => 0u64,
            crate::world::Topology::Cylinder => 1u64,
            crate::world::Topology::Mobius => 2u64,
            crate::world::Topology::Globe(f) => 3u64 | ((f as u32 as u64) << 4),
            crate::world::Topology::Solid(s, f) => {
                4u64 | ((s as u64) << 4) | ((f as u32 as u64) << 12)
            }
        };
        ((self.map.width as u32 as u64) << 32)
            | (self.map.height as u32 as u64)
            | (topo_bits << 56)
            | (u64::from(self.map.sphere().is_some()) << 60)
    }

    #[inline]
    fn empire_local_tiles_seats(&self, owner: usize) -> ([usize; 32], usize, Vec<usize>, u64) {
        let mut seat_ids = [0usize; 32];
        let mut seat_len = 0usize;
        let mut seat_overflow: Vec<usize> = Vec::new();
        let mut push_seat = |sid: usize| {
            if seat_ids[..seat_len].contains(&sid) || seat_overflow.contains(&sid) {
                return;
            }
            if seat_len < seat_ids.len() {
                seat_ids[seat_len] = sid;
                seat_len += 1;
            } else {
                seat_overflow.push(sid);
            }
        };
        push_seat(owner);
        let players_epoch = self.players.epoch_beyond_sight();
        let cities_loc_stamp = self.cities.location_stamp();
        let cached_suz = (self.players.len() <= 64)
            .then(|| {
                self.query_memo
                    .yields_world_sigs
                    .borrow()
                    .get(owner)
                    .copied()
                    .flatten()
                    .filter(|&(c_pe, c_cl, c_turn, _, _, _, _, _, _)| {
                        c_pe == players_epoch && c_cl == cities_loc_stamp && c_turn == self.turn
                    })
                    .map(|(_, _, _, _, _, _, _, suz_mask, amani_m)| (suz_mask, amani_m))
            })
            .flatten();
        if let Some((mut suz_mask, amani_m)) = cached_suz {
            while suz_mask != 0 {
                let m_id = suz_mask.trailing_zeros() as usize;
                suz_mask &= suz_mask - 1;
                push_seat(m_id);
            }
            if amani_m != u16::MAX {
                push_seat(usize::from(amani_m));
            }
        } else if let Some(player) = self.players.get(owner) {
            for &(m_id, raw) in &player.envoys {
                if raw >= 3 && self.suzerain_of(m_id) == Some(owner) {
                    push_seat(m_id);
                }
            }
            if !player.governor_roster.is_empty() {
                if let Some(amani_cid) =
                    self.established_governor_city(owner, CityYieldNames::get().amani)
                {
                    if let Some(m_id) = self.cities.owner_of(amani_cid) {
                        if self.players.get(m_id).is_some_and(|m| m.is_minor) {
                            push_seat(m_id);
                        }
                    }
                }
            }
        }
        // Content-addressed signature of every city plot, owned tile, district,
        // and wonder belonging to `seat_ids` (independent of per-`Cities`
        // mutation counters that reset when `player_decision_view` replaces
        // `view.cities`, and unaffected by unrelated player actions).
        const MUL1: u64 = 0x9E37_79B9_7F4A_7C15;
        const MUL2: u64 = 0xBF58_476D_1CE4_E5B9;
        let mut seats_content_sig = ((seat_len + seat_overflow.len()) as u64).wrapping_mul(MUL1);
        self.cities.with_vision_stamps(|city_stamps| {
            for &sid in seat_ids[..seat_len].iter().chain(seat_overflow.iter()) {
                seats_content_sig = (seats_content_sig ^ (sid as u64)).wrapping_mul(MUL1);
                seats_content_sig = (seats_content_sig ^ city_stamps.owned(sid)).wrapping_mul(MUL2);
                seats_content_sig =
                    (seats_content_sig ^ city_stamps.centres(sid)).wrapping_mul(MUL1);
                self.cities.with_ids_for_owner(sid, |cids| {
                    for &ecid in cids {
                        let Some(c) = self.cities.get(&ecid) else {
                            continue;
                        };
                        if !c.districts.is_empty() {
                            seats_content_sig = (seats_content_sig
                                ^ ((u64::from(ecid) << 32) | (c.districts.len() as u64)))
                                .wrapping_mul(MUL1);
                            for &(d, ref positions) in &c.districts.0 {
                                let did = u64::from(d.id());
                                for &dpos in positions {
                                    let dp =
                                        ((dpos.0 as i64 as u64) << 32) | (dpos.1 as u32 as u64);
                                    seats_content_sig =
                                        (seats_content_sig ^ dp ^ did).wrapping_mul(MUL2);
                                }
                            }
                        }
                        if !c.wonders.is_empty() {
                            seats_content_sig = (seats_content_sig
                                ^ ((u64::from(ecid) << 32)
                                    | (c.wonders.len() as u64)
                                    | (1u64 << 63)))
                                .wrapping_mul(MUL1);
                            for (&w, &wpos) in &c.wonders {
                                let wp = ((wpos.0 as i64 as u64) << 32) | (wpos.1 as u32 as u64);
                                seats_content_sig =
                                    (seats_content_sig ^ wp ^ u64::from(w.id())).wrapping_mul(MUL2);
                            }
                        }
                    }
                });
            }
        });
        seats_content_sig ^= seats_content_sig >> 29;
        (seat_ids, seat_len, seat_overflow, seats_content_sig)
    }

    /// Compute the exact 128-bit empire local-tiles signature from scratch,
    /// optionally recording the membership bitset and per-tile hashes for
    /// incremental O(writes) TLS updates.
    fn compute_empire_local_tiles_sig_fresh(
        &self,
        seat_ids: &[usize],
        seat_overflow: &[usize],
        dim: u64,
        fallout_turn: u32,
        record: Option<EmpireLocalTileRecord<'_>>,
    ) -> ((u64, u64), (u64, u64), (u64, u64)) {
        #[derive(Default)]
        struct LocalTilesScratch {
            gen: u32,
            seen: Vec<u32>,
        }
        thread_local! {
            static LOCAL_TILES_SCRATCH: std::cell::RefCell<LocalTilesScratch> =
                std::cell::RefCell::new(LocalTilesScratch::default());
        }
        let tiles = self.map.tiles.values().as_slice();
        let adj = self.map.cached_neighbor_indices();
        let mut record = record;
        if let Some((bits, indices, hashes)) = record.as_mut() {
            let word_count = tiles.len().div_ceil(64);
            bits.clear();
            bits.resize(word_count, 0);
            indices.clear();
            hashes.clear();
        }
        let (count, sum) = LOCAL_TILES_SCRATCH.with(|cell| {
            let mut scratch = cell.borrow_mut();
            if scratch.gen >= u32::MAX - 3 {
                scratch.seen.fill(0);
                scratch.gen = 1;
            } else {
                scratch.gen = scratch.gen.wrapping_add(2);
            }
            if scratch.seen.len() < tiles.len() {
                scratch.seen.resize(tiles.len(), 0);
            }
            let visited_gen = scratch.gen;
            let expanded_gen = visited_gen + 1;
            let mut count = 0u64;
            let mut sum = (0u64, 0u64);
            self.cities.with_owner_table(|owner_table| {
                let mut visit_unseen = |idx: usize, seen: &mut [u32]| {
                    seen[idx] = visited_gen;
                    count += 1;
                    let th = self.empire_local_tile_hash_with_owners(
                        idx,
                        &tiles[idx],
                        fallout_turn,
                        owner_table,
                    );
                    sum.0 = sum.0.wrapping_add(th.0);
                    sum.1 = sum.1.wrapping_add(th.1);
                    if let Some((bits, indices, hashes)) = record.as_mut() {
                        bits[idx >> 6] |= 1u64 << (idx & 63);
                        indices.push(idx as u32);
                        hashes.push(th);
                    }
                };
                let seen = scratch.seen.as_mut_slice();
                let grid = &self.map.tiles;
                let width = self.map.width;
                let height = self.map.height;
                let slot_slice = grid.slot_slice();
                let dense_flat = self.map.sphere().is_none()
                    && matches!(
                        self.map.topology,
                        crate::world::Topology::Cylinder | crate::world::Topology::Rectangle
                    )
                    && grid.is_complete_dense()
                    && width > 0
                    && height > 0
                    && slot_slice.len() == (width * height) as usize;
                let wraps = self.map.topology == crate::world::Topology::Cylinder;
                let mut mark_with_nbrs = |pos: Pos| {
                    let idx = if dense_flat {
                        if (pos.1 as u32) >= (height as u32) {
                            return;
                        }
                        let mut col = pos.0 + (pos.1 >> 1);
                        if (col as u32) >= (width as u32) {
                            if !wraps {
                                return;
                            }
                            col = col.rem_euclid(width);
                        }
                        slot_slice[(pos.1 * width + col) as usize] as usize
                    } else {
                        let Some(i) = grid.index_of(pos) else {
                            return;
                        };
                        i
                    };
                    let state = seen[idx];
                    if state == expanded_gen {
                        return;
                    }
                    if state < visited_gen {
                        visit_unseen(idx, seen);
                    }
                    seen[idx] = expanded_gen;
                    let fallback_nbrs;
                    let nbrs = match adj {
                        Some(a) => a[idx].as_slice(),
                        None => {
                            fallback_nbrs = self.map.neighbor_indices(idx);
                            fallback_nbrs.as_slice()
                        }
                    };
                    for &n in nbrs {
                        let ni = n as usize;
                        if seen[ni] < visited_gen {
                            visit_unseen(ni, seen);
                        }
                    }
                };
                for &sid in seat_ids.iter().chain(seat_overflow.iter()) {
                    self.cities.with_ids_for_owner(sid, |cids| {
                        for &ecid in cids {
                            let Some(c) = self.cities.get(&ecid) else {
                                continue;
                            };
                            mark_with_nbrs(c.pos);
                            for &pos in &c.owned_tiles {
                                mark_with_nbrs(pos);
                            }
                            for (_, positions) in &c.districts.0 {
                                for &dpos in positions {
                                    mark_with_nbrs(dpos);
                                }
                            }
                            for &wpos in c.wonders.values() {
                                mark_with_nbrs(wpos);
                            }
                        }
                    });
                }
            });
            (count, sum)
        });
        const MUL1: u64 = 0x9E37_79B9_7F4A_7C15;
        const MUL2: u64 = 0xBF58_476D_1CE4_E5B9;
        let h1 = ((0x517C_C1B7_2722_0A95u64 ^ dim).wrapping_mul(MUL1) ^ count).wrapping_mul(MUL1);
        let h2 = ((0x94D0_49BB_1331_11EBu64 ^ dim.rotate_left(17)).wrapping_mul(MUL2)
            ^ count.rotate_left(17))
        .wrapping_mul(MUL2);
        let header = (h1, h2);
        let sig = Self::finalize_empire_local_tiles_sig(header, sum);
        (header, sum, sig)
    }

    /// Cached per `(owner, board)` on `self.query_memo.yields_empire_tiles_sigs`
    /// and backed by a 32-slot incremental O(writes) TLS cache keyed on the exact
    /// empire+suzerained-minor city generations (unaffected by unrelated player
    /// actions) with recycled flat hash vectors so distant tile writes,
    /// speculative clones, and repeated queries avoid rescanning or rehashing.
    fn empire_local_tiles_sig(&self, owner: usize, fallout_turn: u32) -> (u64, u64) {
        let cities_gen = self.cities.generation();
        let players_epoch = self.players.epoch_beyond_sight();
        let grid = &self.map.tiles;
        let tiles_state_id = grid.state_id();
        let dim = self.empire_local_tiles_dim();
        let audit = city_yields_cache_audit_enabled();
        if !audit {
            if let Some(entry) = self
                .query_memo
                .yields_empire_tiles_sigs
                .borrow()
                .get(owner)
                .copied()
                .flatten()
            {
                if entry.cities_gen == cities_gen
                    && entry.players_epoch == players_epoch
                    && entry.turn == self.turn
                    && entry.tiles_state_id == tiles_state_id
                    && entry.fallout_turn == fallout_turn
                    && entry.dim == dim
                {
                    return entry.sig;
                }
            }
        }
        let (seat_ids, seat_len, seat_overflow, seats_gen_sig) =
            self.empire_local_tiles_seats(owner);
        let cities_loc_stamp = self.cities.location_stamp();
        let cached_entry = self
            .query_memo
            .yields_empire_tiles_sigs
            .borrow()
            .get(owner)
            .copied()
            .flatten();
        if let Some(entry) = cached_entry {
            if entry.seats_gen_sig == seats_gen_sig
                && entry.cities_loc_stamp == cities_loc_stamp
                && entry.tiles_state_id == tiles_state_id
                && entry.fallout_turn == fallout_turn
                && entry.dim == dim
            {
                if audit {
                    let (_, _, fresh) = self.compute_empire_local_tiles_sig_fresh(
                        &seat_ids[..seat_len],
                        &seat_overflow,
                        dim,
                        fallout_turn,
                        None,
                    );
                    assert_eq!(
                        entry.sig, fresh,
                        "CIVVIS_CITY_YIELDS_CACHE_AUDIT: stale memo empire_local_tiles_sig for seat {owner} turn {}",
                        self.turn
                    );
                } else if let Some(slot) = self
                    .query_memo
                    .yields_empire_tiles_sigs
                    .borrow_mut()
                    .get_mut(owner)
                    .and_then(Option::as_mut)
                {
                    slot.cities_gen = cities_gen;
                    slot.players_epoch = players_epoch;
                    slot.turn = self.turn;
                }
                return entry.sig;
            }
        }
        #[derive(Clone, Copy, PartialEq, Eq)]
        struct EmpireLocalTilesSigKey {
            owner: u16,
            seats_gen_sig: u64,
            cities_loc_stamp: u64,
            fallout_turn: u32,
            dim: u64,
            rules_ptr: usize,
            slot_ptr: usize,
            tiles_len: usize,
        }
        struct EmpireLocalTilesSigEntry {
            key: EmpireLocalTilesSigKey,
            rules_weak: std::sync::Weak<crate::rules::Rules>,
            slot_weak: std::sync::Weak<Vec<u32>>,
            grid_weak: crate::world::TileGridWeak,
            tiles_state_id: u64,
            member_bits: Vec<u64>,
            tile_indices: Vec<u32>,
            tile_hashes: Vec<(u64, u64)>,
            header: (u64, u64),
            sum: (u64, u64),
            sig: (u64, u64),
        }
        thread_local! {
            static EMPIRE_LOCAL_TILES_SIG_CACHE: std::cell::RefCell<
                Vec<EmpireLocalTilesSigEntry>,
            > = const { std::cell::RefCell::new(Vec::new()) };
        }
        const MAX_SIG_SLOTS: usize = 64;
        let sig = if tiles_state_id != 0 && owner <= usize::from(u16::MAX) {
            let slot_arc = grid.slot_arc();
            let cache_key = EmpireLocalTilesSigKey {
                owner: owner as u16,
                seats_gen_sig,
                cities_loc_stamp,
                fallout_turn,
                dim,
                rules_ptr: std::sync::Arc::as_ptr(&self.rules) as usize,
                slot_ptr: std::sync::Arc::as_ptr(slot_arc) as usize,
                tiles_len: grid.len(),
            };
            let tiles = grid.values().as_slice();
            let tls_sig = EMPIRE_LOCAL_TILES_SIG_CACHE.with(|cell| {
                let mut cache = cell.borrow_mut();
                // Pass 1: exact state_id hit.
                if let Some(pos) = cache.iter().position(|e| {
                    e.key == cache_key
                        && e.tiles_state_id == tiles_state_id
                        && e.rules_weak.strong_count() > 0
                        && e.slot_weak.strong_count() > 0
                        && e.grid_weak.matches(grid)
                }) {
                    if pos != 0 {
                        cache[..=pos].rotate_right(1);
                    }
                    return Some(cache[0].sig);
                }
                // Pass 2: incremental O(writes) reconciliation on the same write chain.
                for pos in 0..cache.len() {
                    let prev_state_id = {
                        let e = &cache[pos];
                        if e.key != cache_key
                            || e.rules_weak.strong_count() == 0
                            || e.slot_weak.strong_count() == 0
                            || !e.grid_weak.same_shape(grid)
                        {
                            continue;
                        }
                        e.tiles_state_id
                    };
                    let Some(writes) = grid.single_writes_since_state(prev_state_id) else {
                        continue;
                    };
                    if writes.len() > 256
                        || !writes
                            .iter()
                            .all(|&(_, _, p)| p.and_then(|pos| grid.index_of(pos)).is_some())
                    {
                        continue;
                    }
                    if pos != 0 {
                        cache[..=pos].rotate_right(1);
                    }
                    let e = &mut cache[0];
                    let mut touched_any = false;
                    for &(_, _, pos_opt) in writes {
                        let idx = pos_opt
                            .and_then(|p| grid.index_of(p))
                            .expect("validated tile index");
                        if (e.member_bits[idx >> 6] & (1u64 << (idx & 63))) != 0 {
                            let target = idx as u32;
                            if let Some(slot) = e.tile_indices.iter().position(|&i| i == target) {
                                let new_h =
                                    self.empire_local_tile_hash(idx, &tiles[idx], fallout_turn);
                                let old = &mut e.tile_hashes[slot];
                                e.sum.0 = e.sum.0.wrapping_sub(old.0).wrapping_add(new_h.0);
                                e.sum.1 = e.sum.1.wrapping_sub(old.1).wrapping_add(new_h.1);
                                *old = new_h;
                                touched_any = true;
                            }
                        }
                    }
                    if touched_any {
                        e.sig = Self::finalize_empire_local_tiles_sig(e.header, e.sum);
                    }
                    e.tiles_state_id = tiles_state_id;
                    e.grid_weak = grid.weak_token();
                    return Some(e.sig);
                }
                None
            });
            match tls_sig {
                Some(hit) => {
                    if city_yields_cache_audit_enabled() {
                        let (_, _, fresh) = self.compute_empire_local_tiles_sig_fresh(
                            &seat_ids[..seat_len],
                            &seat_overflow,
                            dim,
                            fallout_turn,
                            None,
                        );
                        assert_eq!(
                            hit, fresh,
                            "CIVVIS_CITY_YIELDS_CACHE_AUDIT: stale empire_local_tiles_sig for seat {owner} turn {}",
                            self.turn
                        );
                    }
                    hit
                }
                None => {
                    let (mut member_bits, mut tile_indices, mut tile_hashes) =
                        EMPIRE_LOCAL_TILES_SIG_CACHE.with(|cell| {
                            let mut cache = cell.borrow_mut();
                            let recycle_idx = cache
                                .iter()
                                .position(|e| {
                                    e.rules_weak.strong_count() == 0
                                        || e.slot_weak.strong_count() == 0
                                })
                                .or_else(|| {
                                    (cache.len() >= MAX_SIG_SLOTS).then(|| cache.len() - 1)
                                });
                            if let Some(idx) = recycle_idx {
                                let old = cache.remove(idx);
                                (old.member_bits, old.tile_indices, old.tile_hashes)
                            } else {
                                (Vec::new(), Vec::with_capacity(256), Vec::with_capacity(256))
                            }
                        });
                    let (header, sum, fresh) = self.compute_empire_local_tiles_sig_fresh(
                        &seat_ids[..seat_len],
                        &seat_overflow,
                        dim,
                        fallout_turn,
                        Some((&mut member_bits, &mut tile_indices, &mut tile_hashes)),
                    );
                    EMPIRE_LOCAL_TILES_SIG_CACHE.with(|cell| {
                        let mut cache = cell.borrow_mut();
                        if cache.len() >= MAX_SIG_SLOTS {
                            cache.pop();
                        }
                        cache.insert(
                            0,
                            EmpireLocalTilesSigEntry {
                                key: cache_key,
                                rules_weak: std::sync::Arc::downgrade(&self.rules),
                                slot_weak: std::sync::Arc::downgrade(slot_arc),
                                grid_weak: grid.weak_token(),
                                tiles_state_id,
                                member_bits,
                                tile_indices,
                                tile_hashes,
                                header,
                                sum,
                                sig: fresh,
                            },
                        );
                    });
                    fresh
                }
            }
        } else {
            self.compute_empire_local_tiles_sig_fresh(
                &seat_ids[..seat_len],
                &seat_overflow,
                dim,
                fallout_turn,
                None,
            )
            .2
        };
        let mut table = self.query_memo.yields_empire_tiles_sigs.borrow_mut();
        if table.len() <= owner {
            table.resize(owner + 1, None);
        }
        table[owner] = Some(YieldsEmpireTilesSigEntry {
            cities_gen,
            players_epoch,
            turn: self.turn,
            seats_gen_sig,
            cities_loc_stamp,
            tiles_state_id,
            fallout_turn,
            dim,
            sig,
        });
        sig
    }

    /// Modeled city yields (before any additive `observed_city_yield_adjustments`),
    /// backed by the thread-local 512×8-way `CITY_YIELDS_BOARD_CACHE` so both
    /// `city_yields_model` and `city_yields` (including kept-derivation views)
    /// share cached derivations across turns, actions, distant tile edits, and
    /// concurrent authoritative/redacted boards without evicting one another.
    fn city_yields_modeled_cached(
        &self,
        cid: u32,
        kept: Option<&std::cell::RefCell<KeptDerivations>>,
    ) -> Yields {
        let in_what_if = self.query_memo.in_what_if.get();
        let board_key = self.city_yields_board_key(cid, kept);
        let need_extras = kept.is_some();
        let mut matched_way_missing_extras: Option<(usize, u64)> = None;
        if let Some((
            key,
            has_outgoing_route,
            route_walk_sensitive,
            need_luxury_split,
            ref fresh_lux_for_kept,
        )) = board_key
        {
            let set_idx = city_yields_set_index(&key);
            let key_tag = city_yields_key_tag(&key);
            let owner = key.owner as usize;
            enum CacheProbe {
                Hit(Yields),
                NeedExtras(usize, u64),
                Miss,
            }
            let probe = CITY_YIELDS_BOARD_CACHE.with(|cell| {
                let mut sets = cell.borrow_mut();
                let set = &mut sets[set_idx];
                // Pass 1: exact match across all 8 ways, filtered by the
                // 64-byte single-cache-line `tags` array before touching any
                // 176-byte `CityYieldsBoardEntry`.
                // `match_kind`: 0 = Pass 1 exact, 1 = Pass 2 primary, 2 = Pass 2/3 secondary.
                let mut matched_way: Option<(usize, u8)> = None;
                for (w, &tag) in set.tags.iter().enumerate() {
                    if tag != key_tag {
                        continue;
                    }
                    if let Some(e) = set.ways[w].as_ref() {
                        if (e.key == key
                            || (e.secondary_tiles_state_id != 0
                                && e.secondary_tiles_state_id == key.tiles_state_id
                                && Self::city_yields_key_matches_ignoring_tiles(&e.key, &key)))
                            && e.rules_weak.strong_count() > 0
                        {
                            matched_way = Some((w, 0));
                            break;
                        }
                    }
                }
                if matched_way.is_none() && !route_walk_sensitive {
                    matched_way = self.city_yields_board_reconcile(
                        set,
                        cid,
                        owner,
                        &key,
                        key_tag,
                        has_outgoing_route,
                        need_luxury_split,
                    );
                }
                let Some((w, match_kind)) = matched_way else {
                    return CacheProbe::Miss;
                };
                if !in_what_if {
                    if match_kind == 1 {
                        if let Some(e) = set.ways[w].as_mut() {
                            e.key.tiles_state_id = key.tiles_state_id;
                        }
                    } else if match_kind == 2 {
                        if let Some(e) = set.ways[w].as_mut() {
                            e.secondary_tiles_state_id = key.tiles_state_id;
                        }
                    }
                }
                let hit_yields = {
                    let e = set.ways[w].as_ref().expect("matched city yields entry");
                    if need_extras {
                        let Some(extras) = e.extras.as_deref() else {
                            let preserved_secondary = if e.key.tiles_state_id != key.tiles_state_id
                            {
                                e.key.tiles_state_id
                            } else {
                                e.secondary_tiles_state_id
                            };
                            return CacheProbe::NeedExtras(w, preserved_secondary);
                        };
                        if let Some(held_cell) = kept {
                            let mut held = held_cell.borrow_mut();
                            if let Some(plan) = extras.plan.as_ref() {
                                match held.plans.entry(cid) {
                                    std::collections::btree_map::Entry::Occupied(_) => {
                                        let m = &self.query_memo;
                                        m.kept_plans_reused.set(m.kept_plans_reused.get() + 1);
                                    }
                                    std::collections::btree_map::Entry::Vacant(slot) => {
                                        slot.insert(plan.clone());
                                    }
                                }
                            }
                            let lux_in_memo = self
                                .query_memo
                                .lux_alloc
                                .borrow()
                                .as_ref()
                                .is_some_and(|m| m.contains_key(&owner));
                            if need_luxury_split {
                                // When `need_luxury_split` is true, this cache entry is keyed
                                // only on `cid`'s own luxury count (`lux_for_cid`), so
                                // `extras.luxuries` is omitted and must never populate
                                // `held.luxuries` or `query_memo.lux_alloc` for other cities.
                                match held.luxuries.entry(owner) {
                                    std::collections::btree_map::Entry::Occupied(entry) => {
                                        if !lux_in_memo {
                                            let m = &self.query_memo;
                                            m.kept_luxuries_reused
                                                .set(m.kept_luxuries_reused.get() + 1);
                                            if let Some(memo_lux) =
                                                self.query_memo.lux_alloc.borrow_mut().as_mut()
                                            {
                                                memo_lux.insert(owner, entry.get().clone());
                                            }
                                        }
                                    }
                                    std::collections::btree_map::Entry::Vacant(slot) => {
                                        if let Some(lux) = fresh_lux_for_kept.as_ref() {
                                            slot.insert((**lux).clone());
                                            if !lux_in_memo {
                                                if let Some(memo_lux) =
                                                    self.query_memo.lux_alloc.borrow_mut().as_mut()
                                                {
                                                    memo_lux.insert(owner, (**lux).clone());
                                                }
                                            }
                                        }
                                    }
                                }
                            } else if let Some(lux) = extras.luxuries.as_ref() {
                                match held.luxuries.entry(owner) {
                                    std::collections::btree_map::Entry::Occupied(_) => {
                                        if !lux_in_memo {
                                            let m = &self.query_memo;
                                            m.kept_luxuries_reused
                                                .set(m.kept_luxuries_reused.get() + 1);
                                        }
                                    }
                                    std::collections::btree_map::Entry::Vacant(slot) => {
                                        slot.insert(lux.clone());
                                    }
                                }
                                if !lux_in_memo {
                                    if let Some(memo_lux) =
                                        self.query_memo.lux_alloc.borrow_mut().as_mut()
                                    {
                                        memo_lux.insert(owner, lux.clone());
                                    }
                                }
                            }
                            if let Some(h) = extras.housing {
                                held.housing.entry(cid).or_insert(h);
                            }
                            if let Some(la) = extras.local_amenities {
                                held.local_amenities.entry(cid).or_insert(la);
                            }
                            if let Some(dy) = extras.district_yields.as_ref() {
                                held.district_yields
                                    .entry(cid)
                                    .or_insert_with(|| dy.clone());
                            }
                        }
                    }
                    e.yields
                };
                if !in_what_if {
                    let stamp = set.tick();
                    if let Some(e) = set.ways[w].as_mut() {
                        e.last_use = stamp;
                    }
                }
                CacheProbe::Hit(hit_yields)
            });
            match probe {
                CacheProbe::Hit(cached) => {
                    if city_yields_cache_audit_enabled() {
                        let prev_auditing = self.query_memo.auditing_rival_yields.replace(true);
                        let fresh = {
                            let _memo = self.city_yields_query_memo();
                            self.city_yields_inner(cid, None, false)
                        };
                        self.query_memo.auditing_rival_yields.set(prev_auditing);
                        let bits = |y: Yields| {
                            [
                                y.food.to_bits(),
                                y.production.to_bits(),
                                y.gold.to_bits(),
                                y.science.to_bits(),
                                y.culture.to_bits(),
                                y.faith.to_bits(),
                            ]
                        };
                        assert_eq!(
                            bits(cached),
                            bits(fresh),
                            "city_yields TLS cache mismatch for city {cid} turn {}",
                            self.turn
                        );
                    }
                    return cached;
                }
                CacheProbe::NeedExtras(w, secondary) => {
                    matched_way_missing_extras = Some((w, secondary));
                }
                CacheProbe::Miss => {}
            }
        }
        let _memo = self.city_yields_query_memo();
        let yields = self.city_yields_inner(cid, None, false);
        if !in_what_if {
            if let Some(info) = board_key {
                self.city_yields_board_store(cid, kept, yields, matched_way_missing_extras, info);
            }
        }
        yields
    }

    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn city_yields_board_reconcile(
        &self,
        set: &CityYieldsBoardSet,
        cid: u32,
        owner: usize,
        key: &CityYieldsBoardKey,
        key_tag: u64,
        has_outgoing_route: bool,
        need_luxury_split: bool,
    ) -> Option<(usize, u8)> {
        // Pass 2: Tier-2 distant-write reconciliation on either the
        // primary or secondary board chain so distant writes on both
        // the authoritative board and decision views stay O(writes).
        let mut best_candidate: Option<(usize, u32, u64, bool)> = None;
        for (w, &tag) in set.tags.iter().enumerate() {
            if tag != key_tag {
                continue;
            }
            let Some(e) = set.ways[w].as_ref() else {
                continue;
            };
            if e.route_walk_sensitive
                || e.rules_weak.strong_count() == 0
                || !Self::city_yields_key_matches_ignoring_tiles(&e.key, key)
            {
                continue;
            }
            if best_candidate.is_some_and(|(_, lu, _, _)| e.last_use <= lu) {
                continue;
            }
            if self
                .map
                .tiles
                .single_writes_since_state(e.key.tiles_state_id)
                .is_some_and(|ws| ws.len() <= 256)
            {
                best_candidate = Some((w, e.last_use, e.key.tiles_state_id, false));
            } else if e.secondary_tiles_state_id != 0
                && self
                    .map
                    .tiles
                    .single_writes_since_state(e.secondary_tiles_state_id)
                    .is_some_and(|ws| ws.len() <= 256)
            {
                best_candidate = Some((w, e.last_use, e.secondary_tiles_state_id, true));
            }
        }
        if let Some((w, _, prev_tiles_state_id, is_secondary)) = best_candidate {
            if self.distant_tile_writes_leave_city_yields_unchanged(
                cid,
                owner,
                has_outgoing_route,
                need_luxury_split,
                prev_tiles_state_id,
            ) {
                return Some((w, if is_secondary { 2 } else { 1 }));
            }
        }
        // Pass 3: cross-board local-tile reconciliation when Pass 1 and
        // Pass 2 miss on a different `write_chain`.
        let mut has_pass3_candidate = false;
        for (w, &tag) in set.tags.iter().enumerate() {
            if tag != key_tag {
                continue;
            }
            if let Some(e) = set.ways[w].as_ref() {
                if !e.route_walk_sensitive
                    && e.local_tiles_sig.is_some()
                    && e.rules_weak.strong_count() > 0
                    && Self::city_yields_key_matches_ignoring_tiles(&e.key, key)
                {
                    has_pass3_candidate = true;
                    break;
                }
            }
        }
        if has_pass3_candidate {
            let mut local_sig = self.empire_local_tiles_sig(owner, key.fallout_turn);
            if has_outgoing_route {
                let rsig = self.city_route_dest_tiles_sig(cid, owner, key.fallout_turn);
                local_sig = (
                    local_sig.0 ^ rsig.0.rotate_left(13),
                    local_sig.1 ^ rsig.1.rotate_left(29),
                );
            }
            for (w, &tag) in set.tags.iter().enumerate() {
                if tag != key_tag {
                    continue;
                }
                let Some(e) = set.ways[w].as_ref() else {
                    continue;
                };
                if !e.route_walk_sensitive
                    && e.local_tiles_sig == Some(local_sig)
                    && e.rules_weak.strong_count() > 0
                    && Self::city_yields_key_matches_ignoring_tiles(&e.key, key)
                {
                    return Some((w, 2));
                }
            }
        }
        None
    }

    #[inline(never)]
    fn city_yields_board_store(
        &self,
        cid: u32,
        kept: Option<&std::cell::RefCell<KeptDerivations>>,
        yields: Yields,
        matched_way_missing_extras: Option<(usize, u64)>,
        board_key: CityYieldsBoardKeyInfo,
    ) {
        let (key, has_outgoing_route, route_walk_sensitive, need_luxury_split, fresh_lux_for_kept) =
            board_key;
        let owner = key.owner as usize;
        if let (Some(held_cell), Some(lux)) = (kept, fresh_lux_for_kept) {
            held_cell
                .borrow_mut()
                .luxuries
                .entry(owner)
                .or_insert_with(|| Arc::try_unwrap(lux).unwrap_or_else(|shared| (*shared).clone()));
        }
        let local_tiles_sig = (!route_walk_sensitive).then(|| {
            let mut sig = self.empire_local_tiles_sig(owner, key.fallout_turn);
            if has_outgoing_route {
                let rsig = self.city_route_dest_tiles_sig(cid, owner, key.fallout_turn);
                sig = (
                    sig.0 ^ rsig.0.rotate_left(13),
                    sig.1 ^ rsig.1.rotate_left(29),
                );
            }
            sig
        });
        let set_idx = city_yields_set_index(&key);
        let key_tag = city_yields_key_tag(&key);
        let rules_weak = std::sync::Arc::downgrade(&self.rules);
        CITY_YIELDS_BOARD_CACHE.with(|cell| {
            let mut sets = cell.borrow_mut();
            let set = &mut sets[set_idx];
            let (slot_idx, secondary_tiles_state_id) = match matched_way_missing_extras {
                Some((w, sec)) => (w, sec),
                None => {
                    let mut target_way = None;
                    let mut same_chain_way = None;
                    let mut lru_way = 0usize;
                    let mut lru_use = u32::MAX;
                    for (w, s) in set.ways.iter().enumerate() {
                        match s {
                            None => {
                                target_way = Some(w);
                                break;
                            }
                            Some(e) if e.rules_weak.strong_count() == 0 => {
                                target_way = Some(w);
                                break;
                            }
                            Some(e) => {
                                if same_chain_way.is_none()
                                    && e.key.cid == key.cid
                                    && e.key.owner == key.owner
                                    && e.key.rules_ptr == key.rules_ptr
                                    && e.key.tiles_state_id != key.tiles_state_id
                                    && self
                                        .map
                                        .tiles
                                        .single_writes_since_state(e.key.tiles_state_id)
                                        .is_some()
                                {
                                    same_chain_way = Some(w);
                                }
                                if e.last_use < lru_use {
                                    lru_use = e.last_use;
                                    lru_way = w;
                                }
                            }
                        }
                    }
                    (target_way.or(same_chain_way).unwrap_or(lru_way), 0)
                }
            };
            let old_extras = set.ways[slot_idx].as_mut().and_then(|e| e.extras.take());
            let extras = kept.map(|held_cell| {
                let held = held_cell.borrow();
                let fresh = CityYieldsKeptExtras {
                    plan: held.plans.get(&cid).cloned(),
                    luxuries: (!need_luxury_split)
                        .then(|| held.luxuries.get(&owner).cloned())
                        .flatten(),
                    housing: held.housing.get(&cid).copied(),
                    local_amenities: held.local_amenities.get(&cid).copied(),
                    district_yields: held.district_yields.get(&cid).cloned(),
                };
                if let Some(mut boxed) = old_extras {
                    *boxed = fresh;
                    boxed
                } else {
                    Box::new(fresh)
                }
            });
            let stamp = set.tick();
            set.tags[slot_idx] = key_tag;
            set.ways[slot_idx] = Some(CityYieldsBoardEntry {
                key,
                secondary_tiles_state_id,
                rules_weak,
                route_walk_sensitive,
                local_tiles_sig,
                last_use: stamp,
                yields,
                extras,
            });
        });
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
        let mut yields = self.city_yields_modeled_cached(cid, kept);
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
        let prev_in_what_if = memo.in_what_if.replace(true);
        let result = what_if(self);
        let memo = &self.query_memo;
        memo.in_what_if.set(prev_in_what_if);
        memo.keeps_rival_yields.set(prev_keeps_rival);
        memo.keeps_own_yields.set(prev_keeps_own);
        *memo.rival_yields.borrow_mut() = rival;
        *memo.own_yields.borrow_mut() = own;
        memo.rival_yields_epoch.set(epoch);
        memo.own_yields_stamp.set(stamp);
        result
    }

    /// Derive every reused yield again and panic if the two differ. An
    /// instrument for tests and `civvis site-bench --audit-kept-yields`: it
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
            let stamp = self.own_settings_stamp();
            if memo.own_yields_stamp.get() != stamp {
                memo.own_yields.borrow_mut().clear();
                memo.own_yields_stamp.set(stamp);
            }
            Some(&memo.own_yields)
        } else {
            None
        }
    }

    /// The acting seat's policy deck and food bias, folded to one number.
    ///
    /// These are what an agent rearranges in place to ask what-if: the policy
    /// scorer seats a card, reads the empire and unseats it. Both writers
    /// call `board_written`; this is the second lock, so a what-if written
    /// tomorrow against the deck cannot read today's kept yields because
    /// somebody forgot to. FNV-1a over the interned card ids and the bias.
    fn own_settings_stamp(&self) -> u64 {
        let Some(seat) = self.players.get(self.current) else {
            return 0;
        };
        let mut stamp = 0xcbf2_9ce4_8422_2325_u64;
        let mut fold = |value: u64| {
            stamp = (stamp ^ value).wrapping_mul(0x0000_0100_0000_01b3);
        };
        for card in &seat.policies {
            fold(u64::from(card.id()));
        }
        fold(seat.policies.len() as u64);
        fold(seat.citizen_food_bias.to_bits());
        fold(seat.city_directives.len() as u64);
        stamp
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
            // Nothing kept may answer inside the comparison, or a stale
            // neighbour would vouch for a stale city.
            memo.auditing_rival_yields.set(true);
            let fresh = {
                let _memo = self.query_memo();
                self.city_yields_uncached(cid)
            };
            memo.auditing_rival_yields.set(false);
            assert!(
                fresh == kept,
                "a kept city yield went stale: city {cid} of seat {} on turn {} while seat {} \
                 acts. Kept {kept:?}, the board now gives {fresh:?}. Something wrote the board \
                 without an action, a tile write or `Game::board_written`.",
                self.cities[&cid].owner,
                self.turn,
                self.current,
            );
        }
        Some(kept)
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
        self.city_yields_modeled_cached(cid, None)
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
        let is_major = !player.is_minor && !player.is_barbarian;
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
        for &wonder in city.wonders.keys() {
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
                            // ScalingFactor 300 — triple Faith in a city following the religion.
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
            if city.buildings.contains(&names.art_museum)
                || city.buildings.contains(&names.archaeological_museum)
            {
                let pieces = self.housed_great_work_pieces(city.owner);
                let (_, theming_culture, _) = self.city_theming(
                    city.owner,
                    cid,
                    pieces.get(&cid).map(Vec::as_slice).unwrap_or(&[]),
                );
                ys.culture += theming_culture;
            }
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
        ys.science += 0.5 * city.pop as f64;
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
        let mut seen = [names.mine; 16];
        let mut seen_len = 0usize;
        let mut seen_overflow: Vec<Name> = Vec::new();
        let map_tiles = self.map.tiles.values().as_slice();
        for &position in &city.owned_tiles {
            let Some(idx) = self.map.tiles.index_of(position) else {
                continue;
            };
            let tile = &map_tiles[idx];
            let Some(resource) = tile.resource else {
                continue;
            };
            if !self.tile_connects_resource(tile, resource, position == city.pos) {
                continue;
            }
            if seen[..seen_len].contains(&resource)
                || (!seen_overflow.is_empty() && seen_overflow.contains(&resource))
            {
                continue;
            }
            if seen_len < seen.len() {
                seen[seen_len] = resource;
                seen_len += 1;
            } else {
                seen_overflow.push(resource);
            }
        }
        let unique_count = seen_len + seen_overflow.len();
        let per_resource = if self.has_tech(city.owner, names.industrialization) {
            2.0
        } else {
            1.0
        };
        ys.production += per_resource * unique_count as f64;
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
            if route.owner != city.owner {
                iys.gold += city.great_person_foreign_route_gold;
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

    #[inline(never)]
    fn add_religion_belief_city_yields(
        &self,
        city: &City,
        tables: &WorkedYieldTables,
        names: &CityYieldNames,
        ys: &mut Yields,
    ) {
        let Some(religion) = self.city_religion(city) else {
            return;
        };
        let Some(founder) = self.religion_founder(religion) else {
            return;
        };
        let beliefs = &self.players[founder].religion_beliefs;
        if beliefs.is_empty() {
            return;
        }
        let need_buildings = !city.buildings.is_empty();
        let need_wonders = !city.wonders.is_empty();
        let need_districts = !city.districts.is_empty();
        let mut choral_music = 0.0;
        let mut shrine_food = 0.0;
        let mut temple_food = 0.0;
        let mut wonder_faith = 0.0;
        let mut work_ethic = 0.0;
        for &belief in beliefs {
            if let Some(row) = tables.belief_city_yield(belief) {
                if need_buildings {
                    choral_music += row[0];
                    shrine_food += row[1];
                    temple_food += row[2];
                }
                if need_wonders {
                    wonder_faith += row[3];
                }
                if need_districts {
                    work_ethic += row[4];
                }
            }
        }
        if need_buildings && (choral_music != 0.0 || shrine_food != 0.0 || temple_food != 0.0) {
            for building in &city.buildings {
                let is_shrine = self.building_is_family(building, names.shrine);
                let is_temple = !is_shrine && self.building_is_family(building, names.temple);
                if (!is_shrine && !is_temple)
                    || city.pillaged_buildings.contains(building)
                    || !self.building_district_is_active(city, building)
                {
                    continue;
                }
                if is_shrine {
                    ys.culture += self.rules.buildings[building].yields.faith * choral_music;
                    ys.food += shrine_food;
                } else {
                    ys.culture += self.rules.buildings[building].yields.faith * choral_music;
                    ys.food += temple_food;
                }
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
    fn add_platos_republic_culture(&self, owner: usize, ys: &mut Yields) {
        let suz = self
            .players
            .iter()
            .filter(|m| m.is_minor && !m.is_barbarian && m.alive)
            .filter(|m| self.suzerain_of(m.id) == Some(owner))
            .count() as f64;
        ys.culture *= 1.0 + 0.05 * suz; // Surrounded by Glory
    }

    #[inline(never)]
    fn add_pantheon_city_yields(
        &self,
        city: &City,
        tables: &WorkedYieldTables,
        names: &CityYieldNames,
        p: &PantheonCityYields,
        ys: &mut Yields,
    ) {
        let map_tiles = self.map.tiles.values().as_slice();
        let res_classes = &tables.resource_class;
        let active_improvements = |improvement: Name, coefficient: f64| {
            // Counts are finite and nonnegative. Substituting +0 for an
            // unused count preserves the multiplication's signed zero; the
            // caller still performs its original multiplication and addition.
            if coefficient == 0.0 {
                return 0.0;
            }
            #[cfg(test)]
            PANTHEON_TILE_CENSUSES.with(|count| count.set(count.get() + 1));
            let mut total = 0usize;
            for &position in &city.owned_tiles {
                let tile = match self.map.tiles.index_of(position) {
                    Some(index) => &map_tiles[index],
                    None => &self.map.tiles[&position],
                };
                if !tile.pillaged && tile.improvement == Some(improvement) {
                    total += 1;
                }
            }
            total as f64
        };
        let improved_resource_tiles = |improvement: Option<Name>, class_mask: u8, needed: bool| {
            if !needed {
                return 0.0;
            }
            #[cfg(test)]
            PANTHEON_TILE_CENSUSES.with(|count| count.set(count.get() + 1));
            let mut total = 0usize;
            for &position in &city.owned_tiles {
                let tile = match self.map.tiles.index_of(position) {
                    Some(index) => &map_tiles[index],
                    None => &self.map.tiles[&position],
                };
                if tile.pillaged {
                    continue;
                }
                let matched = match improvement {
                    Some(wanted) => tile.improvement == Some(wanted),
                    // God of Craftsmen asks only that the resource be
                    // worked, whichever improvement works it.
                    None => tile.improvement.is_some(),
                };
                if !matched {
                    continue;
                }
                if let Some(resource) = tile.resource {
                    let rc = res_classes
                        .get(resource.id() as usize)
                        .copied()
                        .unwrap_or(0);
                    if rc != 0 && (class_mask & (1u8 << rc)) != 0 {
                        total += 1;
                    }
                }
            }
            total as f64
        };
        ys.culture += p.pasture_culture * active_improvements(names.pasture, p.pasture_culture);
        ys.production += p.fishing_boats_production
            * active_improvements(names.fishing_boats, p.fishing_boats_production);
        let camp_count = if p.camp_food != 0.0 || p.camp_production != 0.0 {
            active_improvements(names.camp, 1.0)
        } else {
            0.0
        };
        ys.food += p.camp_food * camp_count;
        ys.production += p.camp_production * camp_count;
        ys.faith += p.quarry_faith * active_improvements(names.quarry, p.quarry_faith);
        ys.culture +=
            p.plantation_culture * active_improvements(names.plantation, p.plantation_culture);
        ys.faith += p.resource_mine_faith
            * improved_resource_tiles(
                Some(names.mine),
                (1u8 << 1) | (1u8 << 2),
                p.resource_mine_faith != 0.0,
            );
        let improved_strategics = improved_resource_tiles(
            None,
            1u8 << 3,
            p.strategic_production != 0.0 || p.strategic_faith != 0.0,
        );
        ys.production += p.strategic_production * improved_strategics;
        ys.faith += p.strategic_faith * improved_strategics;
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
        has_palace: bool,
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
            .count()
            + usize::from(has_palace);
        for _ in 0..government_buildings {
            ys.add(per_building);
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
        for &wonder in city.wonders.keys() {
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
        if !player.governor_roster.is_empty() && self.city_governor_active(city.owner, city.id) {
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
            if let Some(source) = self
                .cities
                .values()
                .filter(|source| source.owner == city.owner)
                .find(|source| {
                    source
                        .wonders
                        .contains_key(&names.amundsen_scott_research_station)
                })
            {
                let required = self.rules.wonders[names.amundsen_scott_research_station]
                    .effects
                    .get_name(names.snow_condition_double)
                    .unwrap_or(0.0) as usize;
                let snow = self
                    .wdisk(source.pos, 3)
                    .into_iter()
                    .filter(|position| {
                        self.map.get(*position).is_some_and(|tile| {
                            tile.terrain == names.snow
                                && tile
                                    .owner_city
                                    .and_then(|owner_city| self.cities.get(&owner_city))
                                    .is_some_and(|owner_city| owner_city.owner == city.owner)
                        })
                    })
                    .count();
                if required > 0 && snow >= required {
                    science_pct *= 2.0;
                    production_pct *= 2.0;
                }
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
    fn add_foreign_and_suzerain_policy_pct_slow(
        &self,
        city: &City,
        names: &CityYieldNames,
        trace_policy_reads: bool,
        foreign_continent: &mut Option<bool>,
        pct: &mut Yields,
    ) -> (f64, f64) {
        if trace_policy_reads {
            if *foreign_continent
                .get_or_insert_with(|| self.on_foreign_continent(city.owner, city.pos))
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
                    .get_or_insert_with(|| self.on_foreign_continent(city.owner, city.pos))
            {
                pct.gold += fg;
                pct.production += fp_v;
            }
        }
        (
            self.policy_effect(city.owner, names.science_pct_per_suzerain),
            self.policy_effect(city.owner, names.culture_pct_per_suzerain),
        )
    }

    #[cold]
    #[inline(never)]
    fn add_suzerain_policy_pct(
        &self,
        owner: usize,
        science_pct_per_suzerain: f64,
        culture_pct_per_suzerain: f64,
        pct: &mut Yields,
    ) {
        let suzerains = self
            .players
            .iter()
            .filter(|minor| {
                minor.is_minor && !minor.is_barbarian && self.suzerain_of(minor.id) == Some(owner)
            })
            .count() as f64;
        pct.science += suzerains * science_pct_per_suzerain;
        pct.culture += suzerains * culture_pct_per_suzerain;
    }

    #[cold]
    #[inline(never)]
    fn add_cs_bonus_yield_pct(
        &self,
        city: &City,
        player: &Player,
        tables: &WorkedYieldTables,
        names: &CityYieldNames,
        cs_mask: u16,
        pct: &mut Yields,
    ) {
        if (cs_mask & CS_BONUS_GENEVA) != 0 && !self.at_war_with_any_civilization(city.owner) {
            pct.science += 15.0;
        }
        if !player.great_people.is_empty() && (cs_mask & CS_BONUS_ANTANANARIVO) != 0 {
            let great_people = player.great_people.len().min(15) as f64;
            pct.culture += 2.0 * great_people;
        }
        if (cs_mask & CS_BONUS_TARUGA) != 0 {
            // +5% Science per *different* improved Strategic resource the
            // city has, so two Iron mines are one resource, not two.
            let mut seen = [names.mine; 8];
            let mut seen_len = 0usize;
            let mut seen_overflow: Vec<Name> = Vec::new();
            let map_tiles = self.map.tiles.values().as_slice();
            let res_classes = &tables.resource_class;
            for &position in &city.owned_tiles {
                let Some(idx) = self.map.tiles.index_of(position) else {
                    continue;
                };
                let tile = &map_tiles[idx];
                if tile.pillaged {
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
                if seen[..seen_len].contains(&resource)
                    || (!seen_overflow.is_empty() && seen_overflow.contains(&resource))
                {
                    continue;
                }
                let Some(spec) = self.rules.resources.get_interned(resource) else {
                    continue;
                };
                let improved = tile.improvement.is_some_and(|improvement| {
                    spec.improvement == improvement.as_str()
                        || self
                            .rules
                            .improvements
                            .get_interned(improvement)
                            .is_some_and(|have| {
                                have.resources
                                    .iter()
                                    .any(|listed| listed == resource.as_str())
                            })
                });
                if improved {
                    if seen_len < seen.len() {
                        seen[seen_len] = resource;
                        seen_len += 1;
                    } else {
                        seen_overflow.push(resource);
                    }
                }
            }
            pct.science += 5.0 * (seen_len + seen_overflow.len()) as f64;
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
        let is_major = !player.is_minor && !player.is_barbarian;
        let (civ_idx, pantheon_idx, uses_civ6) = if is_major || player.pantheon.is_some() {
            self.player_fast_yield_ctx(city.owner)
                .map_or((None, None, false), |(_, _, c, p, _, u6)| (c, p, u6))
        } else {
            (None, None, false)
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
            ys.add(tables.palace_yields);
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
        }
        // A civilization whose signature ability is a flat yield in every city
        // pays it here, once per city, alongside the policy that does the same.
        let mut happy_science = 0.0;
        let mut happy_production = 0.0;
        let mut civ_platos_republic = false;
        let mut civ_is_mali = false;
        if is_major && uses_civ6 {
            if let Some(Some(cy)) = civ_idx.and_then(|idx| tables.civ_city_yields.get(idx)) {
                ys.food += cy.city_food;
                ys.production += cy.city_production;
                ys.gold += cy.city_gold;
                ys.science += cy.city_science;
                ys.culture += cy.city_culture;
                ys.faith += cy.city_faith;
                happy_science = cy.happy_science_pct;
                happy_production = cy.happy_production_pct;
                civ_platos_republic = cy.has_platos_republic;
                civ_is_mali = cy.is_mali;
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
                if !player.great_people.is_empty() {
                    wanted |= CS_BONUS_ANTANANARIVO;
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
        let est_gov =
            self.city_established_governor_yield_effects(city.owner, city.id, tables, names);
        if incoming_foreign_routes > 0.0 {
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
            && city.wonders.contains_key(&names.university_of_sankore)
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
        if !player.alliances.is_empty() {
            if let Some(partner) = self.alliance_partner(city.owner, "religious", 3) {
                if let Some(religion) = self.players[partner].religion.as_deref() {
                    ys.faith += self.religious_followers_in_city(city, religion);
                }
            }
        }
        let has_platos = is_major
            && (civ_platos_republic
                || ((tables.rules_grant_platos_republic || !player.attached_modifiers.is_empty())
                    && self.has_ability(city.owner, "platos_republic")));
        if has_platos {
            self.add_platos_republic_culture(city.owner, &mut ys);
        }
        if let Some(Some(p)) = pantheon_idx.and_then(|idx| tables.pantheon_city_yields.get(idx)) {
            self.add_pantheon_city_yields(city, tables, names, p, &mut ys);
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
        let governor_active = if !player.governor_roster.is_empty()
            && (eff.governor_production_per_pop != 0.0 || eff.governor_faith_per_pop != 0.0)
        {
            self.city_governor_active(city.owner, city.id)
        } else {
            false
        };
        if governor_active {
            ys.production += eff.governor_production_per_pop * city.pop as f64;
            ys.faith += eff.governor_faith_per_pop * city.pop as f64;
        }
        if eff.culture_per_district != 0.0 {
            ys.culture +=
                eff.culture_per_district * self.city_specialty_district_count(city) as f64;
        }
        if let Some(gov) = est_gov {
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
        if has_palace {
            ys.add(eff.capital_yields);
        }
        if eff.government_building_yields != Yields::default() {
            self.add_government_building_yields(
                city,
                has_palace,
                names,
                eff.government_building_yields,
                &mut ys,
            );
        }
        let district_production_pct = if eff.commercial_encampment_production_pct != 0.0
            && !city.districts.is_empty()
            && (self.city_has_active_district_family(city, names.commercial_hub)
                || self.city_has_active_district_family(city, names.encampment))
        {
            eff.commercial_encampment_production_pct
        } else {
            0.0
        };
        // ★★★★ PERCENTAGE MODIFIERS SUM; THEY DO NOT CHAIN.
        let mut pct = Yields::default();
        pct.production += eff.production_pct + district_production_pct;
        pct.science += eff.science_pct;
        pct.gold += eff.gold_pct;
        if let Some(gov) = est_gov {
            pct.gold += eff.governor_gold_pct;
            pct.science += gov.science_pct;
            pct.culture += gov.culture_pct;
        }
        // Dark Age cards buy their strength with an empire-wide penalty.
        if has_policy_effects {
            if let Some(fp) = fast_policies {
                pct.science += fp.city_science_pct;
                pct.culture += fp.city_culture_pct;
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
        if has_policy_effects {
            let (foreign_gold, foreign_prod, science_pct_per_suzerain, culture_pct_per_suzerain) =
                if let Some(fp) = fast_policies {
                    (
                        fp.foreign_continent_gold_pct,
                        fp.foreign_continent_production_pct,
                        fp.science_pct_per_suzerain,
                        fp.culture_pct_per_suzerain,
                    )
                } else {
                    let (sci_suz, cul_suz) = self.add_foreign_and_suzerain_policy_pct_slow(
                        city,
                        names,
                        trace_policy_reads,
                        &mut foreign_continent,
                        &mut pct,
                    );
                    (0.0, 0.0, sci_suz, cul_suz)
                };
            if (foreign_gold != 0.0 || foreign_prod != 0.0)
                && *foreign_continent
                    .get_or_insert_with(|| self.on_foreign_continent(city.owner, city.pos))
            {
                pct.gold += foreign_gold;
                pct.production += foreign_prod;
            }
            if science_pct_per_suzerain != 0.0 || culture_pct_per_suzerain != 0.0 {
                self.add_suzerain_policy_pct(
                    city.owner,
                    science_pct_per_suzerain,
                    culture_pct_per_suzerain,
                    &mut pct,
                );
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
        if happy_science != 0.0 || happy_production != 0.0 {
            let scottish_happiness = self.scottish_enlightenment_happiness_scale(city);
            pct.science += scottish_happiness * happy_science;
            pct.production += scottish_happiness * happy_production;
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
        if (cs_mask & (CS_BONUS_GENEVA | CS_BONUS_ANTANANARIVO | CS_BONUS_TARUGA)) != 0 {
            self.add_cs_bonus_yield_pct(city, player, tables, names, cs_mask, &mut pct);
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
        ys.science = apply(ys.science, pct.science);
        ys.culture = apply(ys.culture, pct.culture);
        ys.faith = apply(ys.faith, pct.faith);
        if apply_observation && !self.observed_city_yield_adjustments.is_empty() {
            if let Some(adjustment) = self.observed_city_yield_adjustments.get(&cid) {
                ys.add(*adjustment);
            }
        }
        ys
    }

    pub(super) fn forget_observed_palaces(&mut self, old: usize, new: usize) {
        Arc::make_mut(&mut Arc::make_mut(&mut self.host).observed_city_palaces).retain(|id, _| {
            self.cities
                .get(id)
                .is_some_and(|city| city.owner != old && city.owner != new)
        });
    }

    /// The host's current-capital flag for location-based rules. Without an
    /// observation, preserve the engine's existing capital-flag behavior.
    /// Domination and original-capital rules read `City::is_capital` directly.
    pub(super) fn city_capital_flag(&self, city: &City) -> bool {
        if !self.observed_city_palaces.is_empty() {
            if let Some(&has_palace) = self.observed_city_palaces.get(&city.id) {
                return has_palace;
            }
        }
        city.is_capital
    }

    /// The Palace occupies the original capital while it is controlled;
    /// after that city is captured it moves to another owned city. City-states
    /// likewise have a Palace even though their city is not an original
    /// capital for Domination Victory purposes.
    pub(crate) fn city_has_palace(&self, city: &City) -> bool {
        if !self.observed_city_palaces.is_empty() {
            if let Some(&has_palace) = self.observed_city_palaces.get(&city.id) {
                return has_palace;
            }
        }
        if city.is_capital
            && city.original_owner == city.owner
            && self.cities.get(&city.id).is_some_and(|candidate| {
                candidate.owner == city.owner
                    && candidate.original_owner == city.owner
                    && candidate.is_capital
            })
        {
            return true;
        }
        self.cities.palace_city_id(city.owner) == Some(city.id)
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
            || tile.district_foundation.is_some()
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
                .is_some_and(|owner| owner.is_minor && !owner.is_barbarian)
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
    fn valid_improvements_where(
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
            || t.district_foundation.is_some()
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
                    || resource_route;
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
            || tile.district_foundation.is_some()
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

    /// Exact completion awards for a district project in this city. Keeping
    /// this calculation shared lets AI search value the same whole-percent
    /// progression, Governor, government, and Congress modifiers that the
    /// authoritative completion path will eventually apply.
    pub(crate) fn project_completion_gpp_awards(
        &self,
        pid: usize,
        cid: u32,
        project: &str,
    ) -> BTreeMap<String, f64> {
        let Some(spec) = self.rules.projects.get(project) else {
            return BTreeMap::new();
        };
        let progress = self.game_progress_ratio(pid);
        let city_multiplier =
            1.0 + self.governor_effect(pid, cid, crate::name!("great_people_pct")) / 100.0;
        let empire_multiplier = 1.0
            + (self.gov_effects(pid).great_people_pct
                + self.policy_effect(pid, crate::name!("great_people_pct")))
                / 100.0;
        spec.completion_gpp
            .iter()
            .map(|(kind, base_points)| {
                // PointProgressionParam1=800: interpolate from the base
                // award to eight times that award, then floor before local
                // and empire modifiers.
                let points = (base_points * (1.0 + 7.0 * progress)).floor();
                let congress_multiplier = if self.congress_effect_active("patronage", "A", kind) {
                    2.0
                } else if self.congress_effect_active("patronage", "B", kind) {
                    0.0
                } else {
                    1.0
                };
                (
                    kind.clone(),
                    points * city_multiplier * empire_multiplier * congress_multiplier,
                )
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
        let researched_techs = self.players[pid]
            .techs
            .iter()
            .filter(|technology| self.rules.techs.contains_name(**technology))
            .count();
        let researched_civics = self.players[pid]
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

    /// Commit a unit's one-time strategic material at construction start.
    /// Pausing and later resuming the same unit retains that commitment.
    pub(super) fn commit_unit_resource(&mut self, pid: usize, cid: u32, item: &Item) -> bool {
        let unit = match item {
            Item::Unit { unit } | Item::Formation { unit, .. } => unit,
            _ => return true,
        };
        let spec = &self.rules.units[unit];
        let Some(resource) = spec.requires_resource else {
            return true;
        };
        let cost = self.unit_resource_cost(cid, item);
        if cost <= 0.0 || self.unit_resource_is_committed(cid, item) {
            return true;
        }
        let stock = self.strategic_stockpile(pid, resource);
        if stock + f64::EPSILON < cost {
            return false;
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
        // Firaxis attaches Tagma to Basil's leader trait, not Byzantium.
        // A known different native leader uses the Knight both when the
        // base unit is requested and when production scans the Tagma row.
        if matches!(unit.as_str(), "knight" | "tagma")
            && self.owns_civ_unique(pid, "Byzantium")
            && !self.byzantium_uses_basil_kit(pid)
        {
            return crate::name!("knight");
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

    /// Seat Gathering Storm's targeted aid request at its native trigger.
    /// Unlike congress competitions the affected empire receives aid and
    /// cannot score in its own request.
    pub(super) fn open_native_aid_request(
        &mut self,
        target: usize,
        trigger: NativeCompetitionTrigger,
    ) {
        if !self.native_competitions || self.competition.is_some() || !self.victory_eligible(target)
        {
            return;
        }
        let Some(competition) = Self::NATIVE_COMPETITIONS.iter().find(|competition| {
            competition.trigger == trigger
                // No aid request carries a civilization requirement today, so
                // this changes nothing now. It is here because the gate belongs
                // to the spec rather than to the congress path: a trait-gated
                // competition added on another trigger must not slip past it.
                && self.game_meets_competition_trait(competition)
                && self
                    .competition_lockout_until
                    .get(competition.kind)
                    .is_none_or(|until| self.turn >= *until)
        }) else {
            return;
        };
        let any_member_can_score = self
            .players
            .iter()
            .filter(|player| player.id != target && self.victory_eligible(player.id))
            .any(|player| self.can_score_competition(player.id, competition.kind));
        if !any_member_can_score {
            return;
        }
        self.competition = Some(Competition {
            kind: competition.kind.to_string(),
            ends: self.turn + self.standard_duration(competition.duration),
            target: Some(target),
            scores: BTreeMap::new(),
        });
        self.query_memo.producible.borrow_mut().clear();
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
mod wonder_progress_tests;

#[cfg(test)]
mod builder_ownership_tests;

#[cfg(test)]
mod pantheon_tile_count_tests;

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
    /// all move a city's yields, so each must reach the yields key. Printing
    /// did not, and a city's cached Culture outlived its owner learning it
    /// (`CIVVIS_CITY_YIELDS_CACHE_AUDIT`, 8-player Deity Islands, turn 108).
    #[test]
    fn great_work_tourism_reaches_the_city_yields_key() {
        let rules = crate::rules::Rules::shipped();
        let techs = &crate::game::player_view::TerrainFlagsTable::get(&rules).tech_affects_yields;
        assert!(techs[crate::name!("printing").id() as usize]);
        let flags = &worked_yield_tables(&rules).policy_yield_flags;
        for policy in ["heritage_tourism", "satellite_broadcasts"] {
            let id = Name::new(policy).id() as usize;
            assert_ne!(flags[id] & POLICY_FLAG_AFFECTS_YIELDS, 0, "{policy}");
        }
    }

    #[test]
    fn city_yields_board_key_no_xor_cancel_between_tech_and_civic() {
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
        // `scientific_theory` (sorted tech idx 63) and `mercenaries` (sorted civic
        // idx 34, which shifts to bit 63 under rotate_left(29)) must never cancel in
        // `owner_sig`.
        game.players[0]
            .techs
            .insert(crate::name!("scientific_theory"));
        game.players[0].civics.insert(crate::name!("mercenaries"));
        let after = game.city_yields(c0);
        let fresh = game.city_yields_inner(c0, None, false);
        assert_eq!(after.food.to_bits(), fresh.food.to_bits());
        assert!(
            after.food > before.food,
            "scientific_theory plantation food must invalidate cached city yields: before={before:?} after={after:?}"
        );
    }

    #[test]
    fn city_yields_board_key_tracks_minor_suzerain_war_and_rates_cache() {
        let mut game = Game::new_full(2, 28, 20, 779, 250, 2, false);
        let minor = game
            .players
            .iter()
            .find(|p| p.is_minor && !p.is_barbarian)
            .expect("minor city-state")
            .id;
        let mcid = game.cities.ids_for_owner(minor)[0];
        game.players[0].envoys.push((minor, 3));
        assert_eq!(game.suzerain_of(minor), Some(0));
        // Warm both CITY_YIELDS_BOARD_CACHE and PublicCityRatesCache at peace.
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
    fn city_yields_board_key_tracks_mexico_city_regional_workshop() {
        let mut game = Game::new_full(2, 28, 20, 780, 250, 2, false);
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
                    && game.wdist(p0, t.pos) == 4
            })
            .expect("nearby second city site")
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
                pos != p1 && !game.rules.is_water(&game.map.tiles[&pos]) && game.wdist(p0, pos) <= 3
            })
            .expect("IZ plot within 3 tiles of c0");
        game.map.tiles.get_mut(&iz_pos).unwrap().district = Some(crate::name!("industrial_zone"));
        game.cities
            .get_mut(&c1)
            .unwrap()
            .districts
            .insert(crate::name!("industrial_zone"), iz_pos);
        let minor = game
            .players
            .iter()
            .find(|p| p.is_minor && !p.is_barbarian)
            .expect("minor city-state")
            .id;
        game.players[minor].civ = "Mexico City".to_string();
        game.players[0].envoys.push((minor, 3));
        assert_eq!(game.suzerain_of(minor), Some(0));

        // Warm CITY_YIELDS_BOARD_CACHE for c0 before c1 finishes its Workshop.
        let before = game.city_yields(c0);
        game.cities
            .get_mut(&c1)
            .unwrap()
            .buildings
            .push(crate::name!("workshop"));
        let after = game.city_yields(c0);
        let fresh = game.city_yields_inner(c0, None, false);
        assert_eq!(after.production.to_bits(), fresh.production.to_bits());
        assert!(
            after.production > before.production,
            "Mexico City regional Workshop in c1 must invalidate c0's cached yields: before={before:?} after={after:?}"
        );
    }
}
