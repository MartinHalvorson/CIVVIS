//! The planning board contains observations, never authoritative hidden state.
//! Keep this inside Game so derived indexes can be rebuilt after redaction.
use super::visibility::{GridSight, SightSet};
use super::*;
use std::cell::RefCell;

type ViewIndexScratch = (Vec<usize>, Vec<usize>);
type DeltaViewScratch = (Vec<usize>, Vec<(usize, Pos, Tile, u8)>);

const DELTA_PATCH_FLIPPED_UNKNOWN: u8 = 1;
const DELTA_PATCH_FRONTIER_DIRTY: u8 = 2;

thread_local! {
    static VIEW_INDEX_SCRATCH: RefCell<ViewIndexScratch> =
        const { RefCell::new((Vec::new(), Vec::new())) };
    static DELTA_VIEW_SCRATCH: RefCell<DeltaViewScratch> =
        const { RefCell::new((Vec::new(), Vec::new())) };
}

enum RememberedTileSource<'a> {
    Own(&'a TileMemory),
    Merged(&'a BTreeMap<Pos, (u32, &'a RememberedTile)>),
}

pub(super) const VIEW_T_UNKNOWN: u8 = 1;
pub(super) const VIEW_T_WATER: u8 = 2;
pub(super) const VIEW_T_PASSABLE: u8 = 4;

pub(crate) struct TerrainFlagsTable {
    pub(super) terrain_flags: Vec<u8>,
    pub(super) impassable_feature: Vec<bool>,
    pub(super) known_resources: Vec<bool>,
    pub(super) resource_non_bonus: Vec<bool>,
    pub(super) gated_resources: Vec<(Name, Option<Name>, Option<Name>)>,
    pub(super) strategic_resources: Vec<Name>,
    pub(super) improvement_city_loyalty: Vec<f64>,
    pub(super) improvement_has_power: Vec<bool>,
    pub(super) mission_foreign_continent_loyalty: f64,
    pub(super) building_loyalty_per_turn: Vec<f64>,
    pub(super) building_has_no_gov_loyalty: Vec<bool>,
    pub(super) district_loyalty: Vec<(f64, f64)>,
    pub(super) unit_is_military: Vec<bool>,
    pub(super) policy_has_garrison_amenity: Vec<bool>,
    pub(super) building_is_regional_candidate: Vec<bool>,
    pub(super) building_is_regional_power: Vec<bool>,
    pub(super) district_is_shared: Vec<bool>,
    pub(super) wonder_is_route_gold: Vec<bool>,
    pub(super) route_gold_wonders: Vec<Name>,
    pub(super) tech_affects_yields: Vec<bool>,
    pub(super) civic_affects_yields: Vec<bool>,
    pub(super) pantheon_names: Vec<Name>,
}

struct ViewNames {
    unknown: Name,
    spaceport: Name,
    encampment: Name,
    amani: Name,
    settler: Name,
    feitoria: Name,
    national_park: Name,
    foreign_city_loyalty: Name,
    barracks: Name,
    stable: Name,
    armory: Name,
    military_academy: Name,
}

impl ViewNames {
    #[inline]
    fn get() -> &'static Self {
        static NAMES: std::sync::OnceLock<ViewNames> = std::sync::OnceLock::new();
        NAMES.get_or_init(|| Self {
            unknown: crate::name!("unknown"),
            spaceport: crate::name!("spaceport"),
            encampment: crate::name!("encampment"),
            amani: crate::name!("amani"),
            settler: crate::name!("settler"),
            feitoria: crate::name!("feitoria"),
            national_park: crate::name!("national_park"),
            foreign_city_loyalty: crate::name!("foreign_city_loyalty"),
            barracks: crate::name!("barracks"),
            stable: crate::name!("stable"),
            armory: crate::name!("armory"),
            military_academy: crate::name!("military_academy"),
        })
    }
}

impl TerrainFlagsTable {
    pub(super) fn get(rules: &Rules) -> &Self {
        rules.terrain_flags_table.get_or_init(|| Self::build(rules))
    }

    fn build(rules: &Rules) -> Self {
        let mut terrain_flags: Vec<u8> = Vec::new();
        for (&name, spec) in &rules.terrains {
            let id = name.id() as usize;
            if id >= terrain_flags.len() {
                terrain_flags.resize(id + 1, 0);
            }
            let mut f = 0u8;
            if spec.unknown {
                f |= VIEW_T_UNKNOWN;
            }
            if spec.water {
                f |= VIEW_T_WATER;
            }
            if spec.passable {
                f |= VIEW_T_PASSABLE;
            }
            terrain_flags[id] = f;
        }
        let mut impassable_feature: Vec<bool> = Vec::new();
        for (&name, spec) in &rules.features {
            if spec.impassable {
                let id = name.id() as usize;
                if id >= impassable_feature.len() {
                    impassable_feature.resize(id + 1, false);
                }
                impassable_feature[id] = true;
            }
        }
        let mut known_resources: Vec<bool> = Vec::new();
        let mut resource_non_bonus: Vec<bool> = Vec::new();
        let mut gated_resources: Vec<(Name, Option<Name>, Option<Name>)> = Vec::new();
        let mut strategic_resources: Vec<Name> = Vec::new();
        for (&name, spec) in &rules.resources {
            let id = name.id() as usize;
            if id >= known_resources.len() {
                known_resources.resize(id + 1, false);
            }
            known_resources[id] = true;
            if spec.class != "bonus" {
                if id >= resource_non_bonus.len() {
                    resource_non_bonus.resize(id + 1, false);
                }
                resource_non_bonus[id] = true;
            }
            if spec.tech.is_some() || spec.civic.is_some() {
                gated_resources.push((name, spec.tech, spec.civic));
            }
            if spec.class == "strategic" {
                strategic_resources.push(name);
            }
        }
        let mut improvement_city_loyalty: Vec<f64> = Vec::new();
        let mut improvement_has_power: Vec<bool> = Vec::new();
        for (&name, spec) in &rules.improvements {
            if !spec.effects.is_empty() {
                if let Some(&val) = spec.effects.get("city_loyalty") {
                    if val != 0.0 {
                        let id = name.id() as usize;
                        if id >= improvement_city_loyalty.len() {
                            improvement_city_loyalty.resize(id + 1, 0.0);
                        }
                        improvement_city_loyalty[id] = val;
                    }
                }
                if spec.effects.get("power").copied().unwrap_or(0.0) != 0.0 {
                    let id = name.id() as usize;
                    if id >= improvement_has_power.len() {
                        improvement_has_power.resize(id + 1, false);
                    }
                    improvement_has_power[id] = true;
                }
            }
        }
        let mission_foreign_continent_loyalty = rules
            .improvements
            .get_interned(crate::name!("mission"))
            .and_then(|spec| spec.effects.get("foreign_continent_city_loyalty").copied())
            .unwrap_or(0.0);
        let mut building_loyalty_per_turn: Vec<f64> = Vec::new();
        let mut building_has_no_gov_loyalty: Vec<bool> = Vec::new();
        let loyalty_per_turn_name = crate::name!("loyalty_per_turn");
        let no_gov_loyalty_name = crate::name!("no_governor_loyalty");
        for (&name, spec) in &rules.buildings {
            if !spec.effects.is_empty() {
                if let Some(val) = spec.effects.get_name(loyalty_per_turn_name) {
                    if val != 0.0 {
                        let id = name.id() as usize;
                        if id >= building_loyalty_per_turn.len() {
                            building_loyalty_per_turn.resize(id + 1, 0.0);
                        }
                        building_loyalty_per_turn[id] = val;
                    }
                }
                if let Some(val) = spec.effects.get_name(no_gov_loyalty_name) {
                    if val != 0.0 {
                        let id = name.id() as usize;
                        if id >= building_has_no_gov_loyalty.len() {
                            building_has_no_gov_loyalty.resize(id + 1, false);
                        }
                        building_has_no_gov_loyalty[id] = true;
                    }
                }
            }
        }
        let mut district_loyalty: Vec<(f64, f64)> = Vec::new();
        for (&name, spec) in &rules.districts {
            let foreign = if spec.effects.is_empty() {
                0.0
            } else {
                spec.effects
                    .get("foreign_continent_loyalty")
                    .copied()
                    .unwrap_or(0.0)
            };
            if spec.loyalty != 0.0 || foreign != 0.0 {
                let id = name.id() as usize;
                if id >= district_loyalty.len() {
                    district_loyalty.resize(id + 1, (0.0, 0.0));
                }
                district_loyalty[id] = (spec.loyalty, foreign);
            }
        }
        let mut unit_is_military: Vec<bool> = Vec::new();
        for (&name, spec) in &rules.units {
            if spec.class == "military" {
                let id = name.id() as usize;
                if id >= unit_is_military.len() {
                    unit_is_military.resize(id + 1, false);
                }
                unit_is_military[id] = true;
            }
        }
        let mut policy_has_garrison_amenity: Vec<bool> = Vec::new();
        let garrison_amenity = crate::name!("garrison_amenity");
        for (&name, spec) in &rules.policies {
            if !spec.effects.is_empty()
                && spec
                    .effects
                    .get_name(garrison_amenity)
                    .is_some_and(|v| v != 0.0)
            {
                let id = name.id() as usize;
                if id >= policy_has_garrison_amenity.len() {
                    policy_has_garrison_amenity.resize(id + 1, false);
                }
                policy_has_garrison_amenity[id] = true;
            }
        }
        let mut building_is_regional_candidate: Vec<bool> = Vec::new();
        let mut building_is_regional_power: Vec<bool> = Vec::new();
        let mut shared_district_families: Vec<Name> = Vec::new();
        let stadium = crate::name!("stadium");
        let market = crate::name!("market");
        let industrial_zone = crate::name!("industrial_zone");
        let entertainment_complex = crate::name!("entertainment_complex");
        let water_park = crate::name!("water_park");
        let government_plaza = crate::name!("government_plaza");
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
            let is_regional_power = spec.regional_range > 0
                || name == stadium
                || spec.district.is_some_and(|d| {
                    let f = district_fam(d);
                    f == industrial_zone || f == entertainment_complex || f == water_park
                });
            let is_reg = is_regional_power
                || name == market
                || !spec.great_work_slots.is_empty()
                || spec
                    .district
                    .is_some_and(|d| district_fam(d) == government_plaza);
            if is_reg {
                let id = name.id() as usize;
                if id >= building_is_regional_candidate.len() {
                    building_is_regional_candidate.resize(id + 1, false);
                }
                building_is_regional_candidate[id] = true;
                if let Some(d) = spec.district {
                    let f = district_fam(d);
                    if !shared_district_families.contains(&f) {
                        shared_district_families.push(f);
                    }
                }
            }
            if is_regional_power {
                let id = name.id() as usize;
                if id >= building_is_regional_power.len() {
                    building_is_regional_power.resize(id + 1, false);
                }
                building_is_regional_power[id] = true;
            }
        }
        let mut district_is_shared: Vec<bool> = Vec::new();
        for &dname in rules.districts.keys() {
            let f = district_fam(dname);
            if shared_district_families.contains(&f) {
                let id = dname.id() as usize;
                if id >= district_is_shared.len() {
                    district_is_shared.resize(id + 1, false);
                }
                district_is_shared[id] = true;
            }
        }
        let route_mult_key = crate::name!("route_district_gold_multiplier");
        let mut route_gold_wonders: Vec<Name> = Vec::new();
        let mut wonder_is_route_gold: Vec<bool> = Vec::new();
        for (&wname, spec) in &rules.wonders {
            if !spec.effects.is_empty() && spec.effects.get_name(route_mult_key).is_some() {
                route_gold_wonders.push(wname);
                let id = wname.id() as usize;
                if id >= wonder_is_route_gold.len() {
                    wonder_is_route_gold.resize(id + 1, false);
                }
                wonder_is_route_gold[id] = true;
            }
        }
        // ★ A Great Work's Tourism decides which works each city houses
        // (`housed_great_works_with_counts` fills the best slots first), and
        // a housed work pays its city Culture. So Printing's
        // `writing_tourism_pct` moves city yields although it names Tourism:
        // it was skipped here, and a city's cached Culture outlived its owner
        // learning Printing (8-player Deity Islands, turn 108).
        let non_yield_tree_effect = |k: &str| {
            k.starts_with("harvest_")
                || k.starts_with("chop_")
                || k.starts_with("gdr_")
                || k.ends_with("_embark")
                || k.ends_with("_tourism")
                || (k.ends_with("_tourism_pct") && k != "writing_tourism_pct")
                || matches!(
                    k,
                    "clear_marsh"
                        | "naval_movement"
                        | "ocean_navigation"
                        | "diplomatic_visibility"
                        | "urban_defenses"
                        | "spy_capacity"
                        | "unit_co2_reduction_pct"
                        | "laser_station_projects"
                        | "project_production_pct_per_completion"
                        | "trade_route_capacity"
                        | "flanking_support"
                        | "open_borders"
                        | "hill_farms"
                        | "plant_woods"
                        | "national_parks"
                        | "corps_fleets"
                        | "armies_armadas"
                        | "airport_transfer"
                        | "governor_titles"
                        | "governor_titles_per_completion"
                        | "diplomatic_favor_per_completion"
                )
        };
        let mut tech_affects_yields: Vec<bool> = Vec::new();
        let mut civic_affects_yields: Vec<bool> = Vec::new();
        let mark = |tbl: &mut Vec<bool>, name: Name| {
            let id = name.id() as usize;
            if id >= tbl.len() {
                tbl.resize(id + 1, false);
            }
            tbl[id] = true;
        };
        for (&name, spec) in &rules.techs {
            if spec
                .effects
                .keys()
                .any(|k| !non_yield_tree_effect(k.as_str()))
            {
                mark(&mut tech_affects_yields, name);
            }
        }
        for (&name, spec) in &rules.civics {
            if spec
                .effects
                .keys()
                .any(|k| !non_yield_tree_effect(k.as_str()))
            {
                mark(&mut civic_affects_yields, name);
            }
        }
        for spec in rules.resources.values() {
            if let Some(t) = spec.tech {
                mark(&mut tech_affects_yields, t);
            }
            if let Some(c) = spec.civic {
                mark(&mut civic_affects_yields, c);
            }
        }
        for name in [
            crate::name!("apprenticeship"),
            crate::name!("stirrups"),
            crate::name!("castles"),
            crate::name!("cartography"),
            crate::name!("gunpowder"),
            crate::name!("industrialization"),
            crate::name!("scientific_theory"),
            crate::name!("flight"),
            crate::name!("replaceable_parts"),
            crate::name!("steel"),
            crate::name!("plastics"),
            crate::name!("rocketry"),
            crate::name!("synthetic_materials"),
            crate::name!("robotics"),
            crate::name!("cybernetics"),
            crate::name!("smart_materials"),
            crate::name!("predictive_systems"),
            crate::name!("mass_production"),
            crate::name!("steam_power"),
            crate::name!("currency"),
            crate::name!("electricity"),
        ] {
            mark(&mut tech_affects_yields, name);
        }
        for name in [
            crate::name!("feudalism"),
            crate::name!("mercantilism"),
            crate::name!("colonialism"),
            crate::name!("natural_history"),
            crate::name!("globalization"),
            crate::name!("rapid_deployment"),
            crate::name!("civil_service"),
            crate::name!("diplomatic_service"),
            crate::name!("humanism"),
            crate::name!("medieval_faires"),
            crate::name!("conservation"),
            crate::name!("exploration"),
            crate::name!("professional_sports"),
            crate::name!("civil_engineering"),
            crate::name!("cultural_heritage"),
        ] {
            mark(&mut civic_affects_yields, name);
        }
        let pantheon_names: Vec<Name> = rules.beliefs.pantheon.keys().copied().collect();
        Self {
            terrain_flags,
            impassable_feature,
            known_resources,
            resource_non_bonus,
            gated_resources,
            strategic_resources,
            improvement_city_loyalty,
            improvement_has_power,
            mission_foreign_continent_loyalty,
            building_loyalty_per_turn,
            building_has_no_gov_loyalty,
            district_loyalty,
            unit_is_military,
            policy_has_garrison_amenity,
            building_is_regional_candidate,
            building_is_regional_power,
            district_is_shared,
            wonder_is_route_gold,
            route_gold_wonders,
            tech_affects_yields,
            civic_affects_yields,
            pantheon_names,
        }
    }
}

type StrategicIncomeMap = Arc<BTreeMap<usize, BTreeMap<Name, f64>>>;

#[derive(Default)]
pub(in crate::game) struct PublicCityRatesCache {
    initialized: bool,
    rules_ptr: usize,
    last_write_chain: u64,
    global_tile_epoch: u64,
    owner_tile_epoch: Vec<u64>,
    owner_shared_tile_epoch: Vec<u64>,
    city_tile_epoch: crate::fast_map::FastMap<u32, u64>,
    max_fallout_until: u32,
    entries: Vec<Option<PublicCityRatesEntry>>,
    view_tiles: Vec<Option<CachedViewTiles>>,
    view_loyalty: Vec<Option<CachedObservedLoyalty>>,
    view_modeled: Vec<Option<CachedViewModeled>>,
    view_rivals: Vec<Vec<Option<CachedRedactedRival>>>,
    own_redacted_player: Vec<Option<CachedOwnRedactedAside>>,
    rival_public_stats: Vec<Option<CachedRivalPublicStats>>,
    zero_strategic_income: Vec<Option<(usize, StrategicIncomeMap)>>,
    strategic_income: Vec<Option<CachedStrategicIncome>>,
}

struct CachedStrategicIncome {
    rules_ptr: usize,
    turn: u32,
    players_epoch: u64,
    own_full_epoch: u64,
    cities_gen: u64,
    src_write_chain: u64,
    view_tiles_sid: u64,
    locked_mask: u64,
    locked_len: usize,
    at_war_stamp: u64,
    suzerained_stamp: u64,
    adjustments: StrategicIncomeMap,
}

struct CachedOwnRedactedAside {
    rules_ptr: usize,
    aside_epoch: u64,
    aside_ptr: usize,
    mem_content_epoch: u64,
    locked_resources: Vec<Name>,
    redacted_aside: Option<SharedAside>,
    seat_full_epoch: u64,
    redacted_player: Option<Arc<Player>>,
}

struct CachedRivalPublicStats {
    rules_ptr: usize,
    turn: u32,
    start_era: usize,
    seat_epoch: u64,
    players_epoch: u64,
    cities_gen: u64,
    score: i64,
    tech_era: usize,
    foreign_tourists: usize,
    domestic_tourists: usize,
    majority_religion: Option<String>,
    mil_rules_ptr: usize,
    mil_vision_epoch: u64,
    mil_observer: usize,
    mil_foreign_epoch: u64,
    mil_seat_epoch: u64,
    /// The rival's Gold when `military_power` was read: the figure folds in
    /// a share of the treasury (`MILITARY_TREASURY_SHARE`), and no unit or
    /// seat epoch moves when only Gold does.
    mil_gold_bits: u64,
    military_power: f64,
}

struct CachedRedactedRival {
    rules_ptr: usize,
    known: bool,
    seat_epoch: u64,
    met_minors_hash: u64,
    cities_gen: u64,
    player: Arc<Player>,
}

impl Players {
    /// Replace seat `index` with a pre-allocated redacted `Arc<Player>`,
    /// advancing the roster epochs identically to [`Players::replace`] without
    /// allocating or dropping a fresh `Player` on cache hits.
    #[inline]
    fn replace_arc(&mut self, index: usize, player: Arc<Player>) {
        self.mark_written();
        self.3[index] = self.3[index].wrapping_add(1);
        self.0[index] = (player, self.2);
    }

    #[inline]
    fn arc_at(&self, index: usize) -> Arc<Player> {
        Arc::clone(&self.0[index].0)
    }

    #[inline]
    fn replace_aside_for_view(&mut self, index: usize, aside: SharedAside) {
        self.mark_written();
        let next = self.2;
        self.3[index] = self.3[index].wrapping_add(1);
        let (seat, epoch) = &mut self.0[index];
        *epoch = next;
        Arc::make_mut(seat).aside = aside;
    }
}

struct CachedViewTiles {
    rules_ptr: usize,
    src_write_chain: u64,
    mem_epoch: u64,
    visible_bits: TileBits,
    locked_resources: Vec<Name>,
    view_cities_owners_stamp: u64,
    diplomacy_borders_stamp: u64,
    unseen_border_cids: Vec<(u32, Option<usize>)>,
    /// `(tile_idx, pos, foreign_owner)` sorted by `tile_idx` for all foreign
    /// unseen-city border tiles, letting diplomacy changes rebuild `closed_borders`
    /// in O(border tiles) without rebuilding `view_tiles`.
    unseen_border_tiles: Vec<(usize, Pos, usize)>,
    view_tiles: crate::world::TileGrid,
    unknown_indices: Vec<usize>,
    known_indices: Vec<usize>,
    tile_wonders: Vec<Name>,
    tile_wonder_indices: Vec<usize>,
    foreign_spaceports: Vec<(u32, Pos)>,
    foreign_defending_districts: Vec<(u32, Name, Pos)>,
    unseen_major_borders: Vec<Pos>,
    unseen_major_border_indices: Vec<usize>,
    closed_borders: Vec<Pos>,
    closed_border_indices: Vec<usize>,
    max_fallout_until: u32,
}

struct CachedObservedLoyalty {
    rules_ptr: usize,
    shared_stamp: u64,
    per_city: Vec<(u32, u64, f64)>,
    values: Arc<BTreeMap<u32, f64>>,
}

type PerCityYieldRecord = (u32, u64, i64, crate::rules::Yields);
type PartialCitySlot = (u32, u64, i64, Option<crate::rules::Yields>);
type OwnModeledWithLux = (Vec<(u32, crate::rules::Yields)>, Option<BTreeMap<u32, i64>>);

struct CachedViewOwnModeled {
    rules_ptr: usize,
    stamp: u64,
    shared_empire_stamp: u64,
    per_city: Vec<PerCityYieldRecord>,
    own_kept: Option<(KeptDerivations, u64)>,
}

struct CachedViewRivalModeled {
    rules_ptr: usize,
    stamp: u64,
    rate: (f64, f64),
    city_rates: Vec<(f64, f64)>,
    kept_yields: Vec<(u32, crate::rules::Yields)>,
    kept_plans: Vec<(u32, CitizenPlan)>,
    kept_lux: Option<BTreeMap<u32, i64>>,
    has_kept: bool,
}

#[derive(Default)]
struct CachedViewModeled {
    rules_ptr: usize,
    last_view_tiles_chain: u64,
    own_shared_tile_epoch: u64,
    own_tile_epoch: u64,
    own_city_tile_epoch: crate::fast_map::FastMap<u32, u64>,
    own: Option<CachedViewOwnModeled>,
    rivals: Vec<Option<CachedViewRivalModeled>>,
}

/// Bitflags summarizing yield-relevant fields that existed on a tile *before*
/// a view-tile update so removals/overwrites invalidate the same owners as adds.
const VIEW_DELTA_OLD_NON_BONUS: u8 = 1;
const VIEW_DELTA_OLD_SHARED: u8 = 2;
const VIEW_DELTA_OLD_ANY_RESOURCE: u8 = 4;

struct ViewTilesDelta {
    prev_chain: u64,
    /// `(pos, old_owner_city, old_flags)` for every tile whose redacted contents changed.
    entries: Vec<(Pos, Option<u32>, u8)>,
    force_global_reset: bool,
}

struct RedactedViewTilesResult {
    tile_wonders: Vec<Name>,
    foreign_spaceports: Vec<PosAndCity>,
    foreign_defending_districts: Vec<(u32, Name, Pos)>,
    unseen_major_borders: Vec<Pos>,
    closed_borders: Vec<Pos>,
    view_tiles_delta: Option<ViewTilesDelta>,
    max_fallout_until: u32,
}

type PosAndCity = (u32, Pos);

struct FreshRedactedViewTiles {
    res: RedactedViewTilesResult,
    unseen_border_cids: Vec<(u32, Option<usize>)>,
    unseen_border_tiles: Vec<(usize, Pos, usize)>,
    unseen_major_border_indices: Vec<usize>,
    closed_border_indices: Vec<usize>,
    tile_wonder_indices: Vec<usize>,
    unknown_indices: Vec<usize>,
    known_indices: Vec<usize>,
}

type CachedAmenitySnapshot = (Vec<(u32, i64)>, BTreeMap<u32, i64>);
type ViewModeledSweep = (Vec<(u32, crate::rules::Yields)>, Vec<(usize, (f64, f64))>);
type PendingOwnModeled = (
    u64,
    u64,
    Vec<PerCityYieldRecord>,
    Option<(KeptDerivations, u64)>,
);

#[derive(Clone, Copy)]
struct OwnerRatesStamp {
    stamp: u64,
    shared_empire_stamp: u64,
    player_fast_key: u64,
    player_stamp: u64,
    per_city_player_stamp: u64,
    need_garrison: bool,
    cities_gen_key: u64,
    shared_cities_stamp: u64,
    cities_stamp: u64,
}

struct PublicCityRatesEntry {
    stamps: OwnerRatesStamp,
    per_city: Vec<PerCityYieldRecord>,
    amenities: Option<CachedAmenitySnapshot>,
}

#[derive(Default)]
struct ViewRivalStampCtx {
    default_ai_handicap_hash: std::cell::Cell<Option<u64>>,
    suzerain_of_minor: Vec<Option<usize>>,
    at_war_stamp: Vec<StampMix>,
    deals_stamp: Vec<StampMix>,
    routes_stamp: Vec<StampMix>,
    routed_with_pid: Vec<bool>,
}

#[derive(Default)]
struct ViewRatesContext {
    global_stamp: u64,
    default_ai_handicap_hash: std::cell::Cell<Option<u64>>,
    chinguetti_suzerains: Vec<usize>,
    suzerain_of_minor: Vec<Option<usize>>,
    suzerained_stamp: Vec<StampMix>,
    at_war_any: Vec<bool>,
    at_war_stamp: Vec<StampMix>,
    deals_stamp: Vec<StampMix>,
    routes_stamp: Vec<StampMix>,
    city_routes_stamp: crate::fast_map::FastMap<u32, StampMix>,
    dest_route_hash: crate::fast_map::FastMap<u32, u64>,
    has_outgoing_route: Vec<bool>,
    gov_policy_hash: Vec<Option<u64>>,
}

#[inline]
fn public_rate_audit_enabled() -> bool {
    use std::sync::atomic::{AtomicU8, Ordering};
    static STATE: AtomicU8 = AtomicU8::new(0);
    match STATE.load(Ordering::Relaxed) {
        1 => false,
        2 => true,
        _ => {
            #[cold]
            fn init() -> bool {
                let on = std::env::var_os("CIVVIS_PUBLIC_RATE_AUDIT")
                    .is_some_and(|v| !v.is_empty() && v != "0");
                STATE.store(if on { 2 } else { 1 }, Ordering::Relaxed);
                on
            }
            init()
        }
    }
}

#[derive(Clone, Copy)]
struct StampMix(u64);

impl StampMix {
    #[inline]
    fn new(seed: u64) -> Self {
        Self(seed)
    }

    #[inline]
    fn u64(&mut self, v: u64) {
        self.0 = (self.0.rotate_left(5) ^ v).wrapping_mul(0x517c_c1b7_2722_0a95);
    }

    #[inline]
    fn usize(&mut self, v: usize) {
        self.u64(v as u64);
    }

    #[inline]
    fn bool(&mut self, v: bool) {
        self.u64(u64::from(v));
    }

    #[inline]
    fn pos(&mut self, p: Pos) {
        self.u64(((p.0 as u32 as u64) << 32) | (p.1 as u32 as u64));
    }

    #[inline]
    fn bytes(&mut self, s: &[u8]) {
        self.usize(s.len());
        let (chunks, rem) = s.as_chunks::<8>();
        for chunk in chunks {
            self.u64(u64::from_le_bytes(*chunk));
        }
        if !rem.is_empty() {
            let mut tail = [0u8; 8];
            tail[..rem.len()].copy_from_slice(rem);
            self.u64(u64::from_le_bytes(tail));
        }
    }

    #[inline]
    fn finish(self) -> u64 {
        let mut x = self.0;
        x ^= x >> 33;
        x = x.wrapping_mul(0xff51_afd7_ed55_8ccd);
        x ^= x >> 33;
        x
    }
}

#[derive(Default)]
struct FrontierScratch {
    seen: Vec<u8>,
    land_edge: Vec<usize>,
    sea_edge: Vec<usize>,
    next: Vec<usize>,
    affected_unknown: Vec<usize>,
    search_unknown: Vec<usize>,
    bfs_cur: Vec<usize>,
}

thread_local! {
    static FRONTIER_SCRATCH: RefCell<FrontierScratch> = RefCell::new(FrontierScratch::default());
    static VIEW_RATES_CTX: RefCell<ViewRatesContext> = RefCell::new(ViewRatesContext::default());
    static VIEW_RIVAL_STAMP_CTX: RefCell<ViewRivalStampCtx> = RefCell::new(ViewRivalStampCtx::default());
}

impl ViewRivalStampCtx {
    fn populate(&mut self, view: &Game, met_minors: &[usize]) -> u64 {
        let n = view.players.len();
        self.default_ai_handicap_hash.set(None);
        self.suzerain_of_minor.clear();
        self.suzerain_of_minor.resize(n, None);
        let mut suz_h = StampMix::new(0x7673_757a_3031);
        suz_h.usize(met_minors.len());
        for &minor in met_minors {
            let suz = view.suzerain_of(minor);
            if minor < n {
                self.suzerain_of_minor[minor] = suz;
            }
            suz_h.usize(minor);
            suz_h.u64(suz.map_or(u64::MAX, |s| s as u64));
        }
        let view_suzerains_stamp = suz_h.finish();

        self.at_war_stamp.clear();
        self.at_war_stamp.resize(n, StampMix::new(0x7677_6172_3031));
        for &(a, b) in &view.at_war {
            if a < n {
                self.at_war_stamp[a].usize(a);
                self.at_war_stamp[a].usize(b);
            }
            if b < n && b != a {
                self.at_war_stamp[b].usize(a);
                self.at_war_stamp[b].usize(b);
            }
        }
        self.deals_stamp.clear();
        self.deals_stamp.resize(n, StampMix::new(0x7664_6561_3031));
        for deal in &view.active_trade_deals {
            if deal.ends > view.turn {
                let hash_deal = |slot: &mut StampMix| {
                    slot.u64(u64::from(deal.id));
                    slot.usize(deal.from);
                    slot.usize(deal.to);
                    for (res, &amt) in &deal.offer.resources {
                        slot.bytes(res.as_bytes());
                        slot.u64(amt as i64 as u64);
                    }
                    for (res, &amt) in &deal.request.resources {
                        slot.bytes(res.as_bytes());
                        slot.u64(amt as i64 as u64);
                    }
                };
                if deal.from < n {
                    hash_deal(&mut self.deals_stamp[deal.from]);
                }
                if deal.to < n && deal.to != deal.from {
                    hash_deal(&mut self.deals_stamp[deal.to]);
                }
            }
        }
        self.routes_stamp.clear();
        self.routes_stamp.resize(n, StampMix::new(0x7672_7465_3031));
        self.routed_with_pid.clear();
        self.routed_with_pid.resize(n, false);
        for r in &view.routes {
            if let Some(dest_owner) = view.cities.owner_of(r.dest) {
                if dest_owner < n {
                    let slot = &mut self.routes_stamp[dest_owner];
                    slot.u64(u64::from(r.origin));
                    slot.u64(u64::from(r.dest));
                    slot.usize(r.owner);
                    slot.u64(u64::from(r.ends));
                    self.routed_with_pid[dest_owner] = true;
                }
            }
        }
        view_suzerains_stamp
    }
}

impl ViewRatesContext {
    #[inline(never)]
    fn populate(&mut self, game: &Game, global_stamp: u64) {
        let n = game.players.len();
        self.global_stamp = global_stamp;
        self.default_ai_handicap_hash.set(None);
        self.chinguetti_suzerains.clear();
        self.suzerain_of_minor.clear();
        self.suzerain_of_minor.resize(n, None);
        self.suzerained_stamp.clear();
        self.suzerained_stamp.resize(n, StampMix::new(0xdead_0004));
        self.at_war_any.clear();
        self.at_war_any.resize(n, false);
        self.at_war_stamp.clear();
        self.at_war_stamp.resize(n, StampMix::new(0xdead_0003));
        self.deals_stamp.clear();
        self.deals_stamp.resize(n, StampMix::new(0xdead_0005));
        self.routes_stamp.clear();
        self.routes_stamp.resize(n, StampMix::new(0xdead_0006));
        self.city_routes_stamp.clear();
        self.has_outgoing_route.clear();
        self.has_outgoing_route.resize(n, false);
        self.gov_policy_hash.clear();
        self.gov_policy_hash.resize(n, None);

        let amani = ViewNames::get().amani;
        let mut suz_minors_stack = [(0usize, 0usize); 32];
        let mut suz_minors_len = 0usize;
        let mut suz_minors_overflow: Vec<(usize, usize)> = Vec::new();
        for p in game.players.iter() {
            if p.is_city_state() {
                if let Some(s) = game.suzerain_of(p.id) {
                    self.suzerain_of_minor[p.id] = Some(s);
                    if suz_minors_overflow.is_empty() && suz_minors_len < suz_minors_stack.len() {
                        suz_minors_stack[suz_minors_len] = (p.id, s);
                        suz_minors_len += 1;
                    } else {
                        if suz_minors_overflow.is_empty() {
                            suz_minors_overflow
                                .extend_from_slice(&suz_minors_stack[..suz_minors_len]);
                        }
                        suz_minors_overflow.push((p.id, s));
                    }
                    if p.alive {
                        if s < n {
                            self.suzerained_stamp[s].usize(p.id);
                        }
                        if p.civ == "Chinguetti" && !self.chinguetti_suzerains.contains(&s) {
                            self.chinguetti_suzerains.push(s);
                        }
                    }
                }
            } else if p.is_major()
                && !p.governor_roster.is_empty()
                && p.id < n
                && p.governor_roster
                    .get(amani)
                    .is_some_and(|st| st.city.is_some() && !st.promotions.is_empty())
            {
                if let Some((_, amani_minor)) =
                    game.amani_city_state_for_effect(p.id, "luxury_resources")
                {
                    self.suzerained_stamp[p.id].u64(0x414d_414e);
                    self.suzerained_stamp[p.id].usize(amani_minor);
                }
            }
        }

        if !game.at_war.is_empty() {
            for &(a, b) in &game.at_war {
                if a < n {
                    self.at_war_stamp[a].usize(a);
                    self.at_war_stamp[a].usize(b);
                    if b < n {
                        self.at_war_stamp[a].bool(game.players[b].alive);
                    }
                }
                if b < n && b != a {
                    self.at_war_stamp[b].usize(a);
                    self.at_war_stamp[b].usize(b);
                    if a < n {
                        self.at_war_stamp[b].bool(game.players[a].alive);
                    }
                }
                if a < n && b < n && a != b {
                    let pa = &game.players[a];
                    let pb = &game.players[b];
                    if pa.alive
                        && !pa.is_barbarian
                        && pb.alive
                        && !pb.is_barbarian
                        && (pa.team.is_none() || pa.team != pb.team)
                    {
                        self.at_war_any[a] = true;
                        self.at_war_any[b] = true;
                    }
                }
            }
            // Derived city-state wars: when a minor's suzerain `s` is at war
            // with `enemy`, `enemy` is also at war with that minor (disabling
            // envoy yields from that minor and activating wartime citizen
            // weights), provided `enemy` is not itself a minor controlled by a
            // different suzerain (`is_at_war_via_suzerain`). Fold those derived
            // pairs into `at_war_stamp` so suzerainty flips invalidate affected
            // belligerents.
            let suz_minors: &[(usize, usize)] = if suz_minors_overflow.is_empty() {
                &suz_minors_stack[..suz_minors_len]
            } else {
                &suz_minors_overflow
            };
            for &(minor, s) in suz_minors {
                if !self.at_war_any[s] {
                    continue;
                }
                for &(a, b) in &game.at_war {
                    let enemy = if a == s {
                        Some(b)
                    } else if b == s {
                        Some(a)
                    } else {
                        None
                    };
                    if let Some(enemy) = enemy.filter(|&e| e < n && e != minor) {
                        if self.suzerain_of_minor[enemy].is_none() {
                            self.at_war_stamp[enemy].u64(0x5355_5a01);
                            self.at_war_stamp[enemy].usize(minor);
                            self.at_war_stamp[enemy].bool(game.players[minor].alive);
                            self.at_war_stamp[minor].u64(0x5355_5a02);
                            self.at_war_stamp[minor].usize(enemy);
                            self.at_war_stamp[minor].bool(game.players[enemy].alive);
                        }
                    }
                }
            }
        }
        // Level-3 Economic Alliances relay a partner's city-state unique bonuses,
        // so fold the partner's suzerained minors into the seat's stamp.
        for p in game.players.iter() {
            if p.is_major() && p.id < n && !p.alliances.is_empty() {
                for (&partner, al) in &p.alliances {
                    if partner < n && al.ends > game.turn && al.level >= 3 && al.kind == "economic"
                    {
                        let partner_suz = self.suzerained_stamp[partner].finish();
                        self.suzerained_stamp[p.id].u64(0x4543_4f4e);
                        self.suzerained_stamp[p.id].usize(partner);
                        self.suzerained_stamp[p.id].u64(partner_suz);
                    }
                }
            }
        }

        for deal in &game.active_trade_deals {
            if deal.ends <= game.turn {
                continue;
            }
            let mut dh = StampMix::new(0x6465_616c_3031);
            dh.u64(u64::from(deal.id));
            dh.usize(deal.from);
            dh.usize(deal.to);
            dh.usize(deal.offer.resources.len());
            for (res, &amt) in &deal.offer.resources {
                dh.bytes(res.as_bytes());
                dh.u64(amt as i64 as u64);
            }
            dh.usize(deal.request.resources.len());
            for (res, &amt) in &deal.request.resources {
                dh.bytes(res.as_bytes());
                dh.u64(amt as i64 as u64);
            }
            let df = dh.finish();
            if deal.from < n {
                self.deals_stamp[deal.from].u64(df);
            }
            if deal.to < n && deal.to != deal.from {
                self.deals_stamp[deal.to].u64(df);
            }
        }

        if !game.routes.is_empty() {
            let loc_stamp = game.cities.location_stamp();
            self.dest_route_hash.clear();
            for r in &game.routes {
                let orig_owner = game.cities.get(&r.origin).map(|c| c.owner);
                let dest_city = game.cities.get(&r.dest);
                let dest_owner = dest_city.map(|c| c.owner);
                if let Some(oo) = orig_owner {
                    if oo < n {
                        self.has_outgoing_route[oo] = true;
                    }
                }
                let t0 = Some(r.owner);
                let t1 = orig_owner.filter(|&o| o != r.owner);
                let t2 = dest_owner.filter(|&o| o != r.owner && Some(o) != orig_owner);
                let mut bh = StampMix::new(0x726f_7574_6531);
                bh.u64(u64::from(r.origin));
                bh.u64(u64::from(r.dest));
                bh.usize(r.owner);
                bh.u64(u64::from(r.ends));
                let base_h = bh.finish();
                let owner_gov_h = if (t1.is_some() || t2.is_some()) && r.owner < n {
                    *self.gov_policy_hash[r.owner].get_or_insert_with(|| {
                        let mut gh = StampMix::new(0x676f_7670_3031);
                        game.hash_player_gov_and_policies(&mut gh, r.owner);
                        gh.finish()
                    })
                } else {
                    0
                };
                let dest_h = if let Some(dc) = dest_city {
                    *self.dest_route_hash.entry(dc.id).or_insert_with(|| {
                        let mut dh = StampMix::new(0x6465_7374_3031);
                        dh.u64(u64::from(dc.id));
                        dh.usize(dc.owner);
                        dh.pos(dc.pos);
                        dh.u64(dc.pop as i64 as u64);
                        dh.usize(dc.owned_tiles.len());
                        dh.bool(dc.encampment_pillaged);
                        dh.u64(dc.great_person_foreign_route_gold.to_bits());
                        dh.usize(dc.districts.len());
                        for (&d, &dpos) in &dc.districts {
                            dh.u64(u64::from(d.id()));
                            dh.pos(dpos);
                            dh.bool(game.map.get(dpos).is_some_and(|t| t.pillaged));
                        }
                        if !dc.wonders.is_empty() {
                            dh.usize(dc.wonders.len());
                            for (&w, &wpos) in &dc.wonders {
                                dh.u64(u64::from(w.id()));
                                dh.pos(wpos);
                            }
                        }
                        dh.u64(dc.atheist_pressure.to_bits());
                        dh.usize(dc.pressure.len());
                        for (rel, amt) in &dc.pressure {
                            dh.bytes(rel.as_bytes());
                            dh.u64(amt.to_bits());
                        }
                        dh.finish()
                    })
                } else {
                    0
                };
                // Per-city route stamp so adding/modifying a route only
                // invalidates the origin and destination cities, not siblings.
                {
                    let orig_slot = self
                        .city_routes_stamp
                        .entry(r.origin)
                        .or_insert_with(|| StampMix::new(0x6372_7431));
                    orig_slot.u64(base_h);
                    orig_slot.u64(dest_h);
                    orig_slot.u64(loc_stamp);
                    if orig_owner.is_some_and(|oo| oo != r.owner) {
                        orig_slot.u64(owner_gov_h);
                    }
                }
                {
                    let dest_slot = self
                        .city_routes_stamp
                        .entry(r.dest)
                        .or_insert_with(|| StampMix::new(0x6372_7431));
                    dest_slot.u64(base_h);
                    if dest_owner.is_some_and(|do_| do_ != r.owner) {
                        dest_slot.u64(owner_gov_h);
                    }
                }
                for p in [t0, t1, t2].into_iter().flatten() {
                    if p >= n {
                        continue;
                    }
                    self.routes_stamp[p].u64(base_h);
                    if r.owner != p {
                        self.routes_stamp[p].u64(owner_gov_h);
                    }
                    if dest_owner.is_some_and(|do_| do_ != p) {
                        self.routes_stamp[p].u64(dest_h);
                    }
                }
            }
            if self.has_outgoing_route.iter().any(|&b| b) {
                for (has_out, stamp) in self
                    .has_outgoing_route
                    .iter()
                    .zip(self.routes_stamp.iter_mut())
                {
                    if *has_out {
                        stamp.u64(loc_stamp);
                    }
                }
            }
        }
    }

    #[inline]
    fn need_follower_counts(&self, game: &Game, other: usize) -> bool {
        if self.chinguetti_suzerains.contains(&other) {
            return true;
        }
        let player = &game.players[other];
        if player.alliances.is_empty() {
            return false;
        }
        game.alliance_partner(other, "religious", 3).is_some()
            || (!self.chinguetti_suzerains.is_empty()
                && game
                    .alliance_partner(other, "economic", 3)
                    .is_some_and(|partner| self.chinguetti_suzerains.contains(&partner)))
    }
}

#[inline]
fn with_rules_terrain_flags<R>(rules: &Rules, f: impl FnOnce(&[u8], &[bool]) -> R) -> R {
    let cached = TerrainFlagsTable::get(rules);
    f(&cached.terrain_flags, &cached.impassable_feature)
}

/// A grid visits positions in the same order as the map of sightings.
/// Walk past each earlier coordinate once. The border pass can ask about an
/// earlier position again, so a backwards query uses the original lookup
/// and leaves the forward walk in place.
#[cfg(test)]
fn tile_memory_reader<'a, T>(memory: &'a BTreeMap<Pos, T>) -> impl FnMut(&Pos) -> Option<&'a T> {
    let mut entries = memory.iter();
    let mut next = entries.next();
    let mut last = None;
    move |pos| {
        if last.is_some_and(|previous| *pos < previous) {
            return memory.get(pos);
        }
        last = Some(*pos);
        while let Some((key, value)) = next {
            if key >= pos {
                return (key == pos).then_some(value);
            }
            next = entries.next();
        }
        None
    }
}

impl Game {
    /// `rules` plus the synthetic unknown terrain the decision view needs.
    /// Every seat builds a view every turn, and adding that one terrain to a
    /// private copy deep-cloned the whole ruleset each time. A replaced
    /// ruleset is a different `Arc`, and the reference held here makes
    /// `Arc::make_mut` copy the source rather than edit it in place, so a
    /// changed ruleset can never be served from this cell.
    fn rules_with_unknown_terrain(&self) -> Arc<Rules> {
        {
            let cached = self.view_rules.borrow();
            if let Some((source, derived)) = cached.as_ref() {
                if Arc::ptr_eq(source, &self.rules) {
                    return Arc::clone(derived);
                }
            }
        }
        let mut derived = (*self.rules).clone();
        derived.enable_unknown_terrain();
        let derived = Arc::new(derived);
        *self.view_rules.borrow_mut() = Some((Arc::clone(&self.rules), Arc::clone(&derived)));
        derived
    }

    /// A disposable decision board. Hidden terrain uses the same explicit
    /// unknown/prior representation as the Civilization VI mirror. Last-seen
    /// cities and terrain come from the observer's memory, not today's world.
    pub fn player_decision_view(&self, pid: usize) -> Self {
        // The authoritative board is only read here. Share one memo for
        // the seat's sight, its loyalty and the met cities' yield readings.
        let _memo = self.query_memo();
        let bits = self.player_vision_frame(pid);
        self.decision_view_with_sight_bits(
            pid,
            &GridSight::new(&self.map.tiles, &bits),
            Some(&bits),
        )
    }

    #[cfg(test)]
    fn decision_view_with_sight(&self, pid: usize, visible: &impl SightSet) -> Self {
        self.decision_view_with_sight_bits(pid, visible, None)
    }

    fn decision_view_with_sight_bits(
        &self,
        pid: usize,
        visible: &impl SightSet,
        visible_bits: Option<&TileBits>,
    ) -> Self {
        let (mut view, foreign_spaceports) =
            self.player_decision_view_inner(pid, visible, visible_bits);
        // Espionage checks the city's districts, not just its map tiles.
        // Restore only pads already on the redacted map with a known parent
        // city. Neither a hidden city nor a pad under unexplored fog is read.
        if !foreign_spaceports.is_empty() {
            let spaceport = crate::name!("spaceport");
            let mut invalidated_rivals: Vec<(u32, usize)> = Vec::new();
            for (cid, pos) in foreign_spaceports {
                if let Some(city) = view.cities.get_mut(&cid) {
                    let had = city
                        .districts
                        .iter()
                        .any(|(d, p)| *d == spaceport && *p == pos);
                    city.districts.insert(spaceport, pos);
                    if !had {
                        invalidated_rivals.push((city.id, city.owner));
                    }
                }
            }
            if !invalidated_rivals.is_empty() {
                let mut rival = view.query_memo.rival_yields.borrow_mut();
                for (cid, owner) in invalidated_rivals {
                    rival.yields.remove(&cid);
                    rival.plans.remove(&cid);
                    rival.luxuries.remove(&owner);
                }
            }
        }
        self.quote_trade_routes(pid, &mut view);
        view.concert_halls = self.revealed_concert_halls(pid, &view);
        let closed_to_bands = self.hosts_closed_to_bands(pid, &view);
        if !closed_to_bands.is_empty() {
            view.rock_band_barred_hosts = closed_to_bands;
        }
        view.deal_quotes = self.quoted_deals(pid);
        view.treaty_terms = self.shown_treaty_terms(pid);
        view
    }

    /// Build a disposable decision-view shell from `self` without cloning
    /// collections that [`Self::player_decision_view_inner`] immediately
    /// replaces, clears, or filters (`units`, `cities`, `occ`, `city_by_pos`,
    /// `wars`, `barb_*`, `storms`, `droughts`, `fires`, `log`, `chronicle`
    /// records, `spies`, `routes`, deals, `at_war`, `peace_treaties`).
    #[inline(never)]
    fn clone_for_decision_view(&self, pid: usize, visible: &impl SightSet) -> Self {
        let seed = (self.turn as u64).wrapping_mul(0x9e3779b9) ^ pid as u64;
        let pending_deals: Vec<DiplomaticDeal> = self
            .pending_deals
            .iter()
            .filter(|deal| deal.from == pid || deal.to == pid)
            .cloned()
            .collect();
        let next_deal_id = pending_deals
            .iter()
            .map(|d| d.id)
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        let mut congress = self.congress_session_for(pid);
        if let Some(session) = congress.as_mut() {
            for resolution in &mut session.resolutions {
                resolution.ballots.retain(|seat, _| *seat == pid);
            }
        }
        Self {
            rules: self.rules_with_unknown_terrain(),
            vision: self.vision.clone(),
            vision_frames: self.vision_frames.clone(),
            routing: self.routing.clone(),
            route_scratch: self.route_scratch.clone(),
            query_memo: self.query_memo.clone(),
            view_rules: self.view_rules.clone(),
            attack_reach_cache: self.attack_reach_cache.clone(),
            remembered_under: self.remembered_under.clone(),
            track_fog_memory: self.track_fog_memory,
            track_war_ledger: self.track_war_ledger,
            planning_role: self.planning_role,
            observed_by: Some(pid),
            concert_halls: BTreeMap::new(),
            client_luxuries: None,
            deal_quotes: None,
            treaty_terms: None,
            visibility_batch: self.visibility_batch.clone(),
            visibility_suppressed: self.visibility_suppressed,
            rng: Rng::new(seed),
            seed,
            difficulty: self.difficulty.clone(),
            barbarian_difficulty: self.barbarian_difficulty.clone(),
            speed: self.speed.clone(),
            mods: self.mods.clone(),
            human_seats: self.human_seats.clone(),
            handicap_exempt: self.handicap_exempt.clone(),
            seat_cheat_levels: self.seat_cheat_levels.clone(),
            ai_yield_rung: self.ai_yield_rung.clone(),
            ai_space_project_cost_pct: self.ai_space_project_cost_pct,
            ai_late_science_pct: self.ai_late_science_pct,
            ai_yield_curve: self.ai_yield_curve,
            ai_space_tech_floor: self.ai_space_tech_floor,
            ai_luxury_sale_pct: self.ai_luxury_sale_pct,
            ai_leaves_the_statue: self.ai_leaves_the_statue,
            ai_statue_opens: self.ai_statue_opens,
            ai_contests_diplomacy: self.ai_contests_diplomacy,
            ai_theological_attack_pct: self.ai_theological_attack_pct,
            base_ruleset: self.base_ruleset,
            start_era: self.start_era,
            future_era: self.future_era,
            turn_structure: self.turn_structure,
            moon_deposits: self.moon_deposits.clone(),
            map_script: self.map_script,
            leader_pool: self.leader_pool,
            map_poles: self.map_poles,
            game_speed: self.game_speed,
            max_turns: self.max_turns,
            turn: self.turn,
            current: self.current,
            winner: self.winner,
            victory_type: self.victory_type.clone(),
            decided: self.decided.clone(),
            victory_conditions: self.victory_conditions,
            mercy_rule: self.mercy_rule,
            mercy_lanes: self.mercy_lanes.clone(),
            required_victory_types: self.required_victory_types,
            tactics: self.tactics,
            arena_flags: self.arena_flags.clone(),
            victories_won: self.victories_won.clone(),
            next_id: self.next_id,
            map: self.map.clone(),
            players: self.players.clone(),
            units: Units::default(),
            spies: self
                .spies
                .iter()
                .filter(|(_, spy)| spy.owner == pid)
                .map(|(k, v)| (*k, v.clone()))
                .collect(),
            cities: Cities::default(),
            at_war: self
                .at_war
                .iter()
                .copied()
                .filter(|(a, b)| {
                    *a == pid || *b == pid || (self.has_met(pid, *a) && self.has_met(pid, *b))
                })
                .collect(),
            peace_treaties: self
                .peace_treaties
                .iter()
                .filter(|((a, b), _)| *a == pid || *b == pid)
                .map(|(k, v)| (*k, *v))
                .collect(),
            wars: CowMap::new(),
            chronicle: Chronicle {
                turn_stats: Arc::clone(&self.chronicle.turn_stats),
                disasters: self.chronicle.disasters.clone(),
                ..Chronicle::default()
            },
            barb_pid: self.barb_pid,
            barb_camps: self
                .barb_camps
                .keys()
                .copied()
                .filter(|pos| visible.sees_tile(*pos))
                .map(|pos| (pos, 0))
                .collect(),
            barb_naval_camps: self
                .barb_naval_camps
                .iter()
                .copied()
                .filter(|pos| visible.sees_tile(*pos))
                .collect(),
            barb_camp_guards: CowMap::new(),
            barb_scout_homes: CowMap::new(),
            barb_raider_homes: CowMap::new(),
            barb_scout_targets: CowMap::new(),
            barb_camp_targets: CowMap::new(),
            barb_alerted_until: CowMap::new(),
            barb_raid_stages: CowMap::new(),
            barb_boldness: CowMap::new(),
            barb_next_recruit: CowMap::new(),
            barb_camp_sites: CowMap::new(),
            routes: self
                .routes
                .iter()
                .filter(|route| route.owner == pid)
                .cloned()
                .collect(),
            world_era: self.world_era,
            world_era_since: self.world_era_since,
            world_era_countdown_end: self.world_era_countdown_end,
            climate_phase: self.climate_phase,
            forest_at_start: self.forest_at_start,
            deforestation_points: self.deforestation_points,
            deforestation_turns: self.deforestation_turns,
            meteor_strikes: self.meteor_strikes,
            disaster_intensity: self.disaster_intensity,
            disaster_frequency: self.disaster_frequency,
            game_modes: self.game_modes.clone(),
            storms: Vec::new(),
            droughts: Vec::new(),
            fires: Vec::new(),
            black_swans: self.black_swans.clone(),
            retired_great_people: self.retired_great_people.clone(),
            great_person_offer_costs: self.great_person_offer_costs.clone(),
            pending_deals,
            active_trade_deals: self
                .active_trade_deals
                .iter()
                .filter(|deal| deal.from == pid || deal.to == pid)
                .cloned()
                .collect(),
            next_deal_id,
            congress,
            next_regular_congress: self.next_regular_congress,
            active_congress_effects: self.active_congress_effects.clone(),
            competition: self.competition.clone(),
            aid_requests: self.aid_requests.clone(),
            competition_lockout_until: self.competition_lockout_until.clone(),
            native_competitions: self.native_competitions,
            last_special_session: self.last_special_session,
            pending_emergencies: self.pending_emergencies.clone(),
            active_emergencies: self.active_emergencies.clone(),
            occ: pos_map::UnitIndex::default(),
            city_by_pos: pos_map::CityIndex::default(),
            log: Default::default(),
            host: Arc::clone(&self.host),
        }
    }

    fn player_decision_view_inner(
        &self,
        pid: usize,
        visible: &impl SightSet,
        visible_bits: Option<&TileBits>,
    ) -> (Self, Vec<(u32, Pos)>) {
        let viewers = self.visibility_viewers(pid);
        // What each hex was last seen as across every viewer's memory: the
        // newest sighting, a later viewer winning a tie. With one viewer —
        // every seat with no team-mate or sharing ally — that is the seat's
        // own memory, read in place; with several, references into theirs.
        // It used to be a fresh map of copies of every remembered tile, built
        // for each of the 2,000-odd views a gene-screen game builds, though
        // the view copies only the tiles it does not see.
        let merged: Option<BTreeMap<Pos, (u32, &RememberedTile)>> =
            (viewers.len() > 1).then(|| {
                let mut tiles = BTreeMap::new();
                for &viewer in &viewers {
                    let memory = &self.players[viewer].remembered_tiles;
                    for (pos, tile) in memory.iter() {
                        let stamp = memory.seen_turn(pos);
                        if tiles.get(pos).is_none_or(|(old, _)| stamp >= *old) {
                            tiles.insert(*pos, (stamp, tile));
                        }
                    }
                }
                tiles
            });
        let remembered_source = match merged.as_ref() {
            Some(map) => RememberedTileSource::Merged(map),
            None => RememberedTileSource::Own(&self.players[pid].remembered_tiles),
        };
        let tf_table = TerrainFlagsTable::get(&self.rules);
        let view_names = ViewNames::get();
        let mut locked_stack = [view_names.unknown; 16];
        let mut locked_len = 0usize;
        let mut locked_mask = 0u64;
        let mut locked_overflow: Vec<Name> = Vec::new();
        let tech_civic_bits = self.player_tech_civic_bits(pid);
        for &(name, tech, civic) in &tf_table.gated_resources {
            if !self.unlocked_with_bits(pid, tech_civic_bits, &tech, &civic) {
                locked_mask |= 1u64 << (name.id() & 63);
                if locked_len < locked_stack.len() {
                    locked_stack[locked_len] = name;
                    locked_len += 1;
                } else {
                    locked_overflow.push(name);
                }
            }
        }
        let any_hidden_res = locked_len > 0;
        let locked_slice = &locked_stack[..locked_len];
        let known_resources = &tf_table.known_resources;
        let resource_hidden = |r: Name| {
            let id = r.id() as usize;
            !known_resources.get(id).copied().unwrap_or(false)
                || ((locked_mask & (1u64 << (id & 63))) != 0
                    && (locked_slice.contains(&r)
                        || (!locked_overflow.is_empty() && locked_overflow.contains(&r))))
        };
        let mut remembered = BTreeMap::new();
        if viewers.len() == 1 {
            let viewer = *viewers.iter().next().unwrap();
            for (id, city) in &self.players[viewer].remembered_cities {
                if city.owner == pid || visible.sees_tile(city.pos) {
                    continue;
                }
                remembered.insert(*id, city.clone());
            }
        } else {
            for &viewer in &viewers {
                for (id, city) in &self.players[viewer].remembered_cities {
                    if city.owner == pid || visible.sees_tile(city.pos) {
                        continue;
                    }
                    if remembered
                        .get(id)
                        .is_none_or(|old: &RememberedCity| city.seen_turn >= old.seen_turn)
                    {
                        remembered.insert(*id, city.clone());
                    }
                }
            }
        }
        for city in self
            .cities
            .values()
            .filter(|c| c.owner != pid && visible.sees_tile(c.pos))
        {
            remembered.insert(city.id, self.remember_city_for_viewer(city, pid, visible));
        }
        // A fort can be seen while its center stays under fog.
        for memory in remembered.values_mut() {
            self.refresh_defending_district_memory(memory, visible);
        }
        let mut view = self.clone_for_decision_view(pid, visible);
        view.occ.clear();
        view.observed_settlement_loyalty = self
            .observed_settlement_loyalty
            .as_ref()
            .filter(|reading| reading.player == pid)
            .cloned();
        // The chooser exposes which pantheons remain available, including
        // those taken by unmet civilizations, without exposing their owners.
        {
            let mut missing_pantheons = [view_names.unknown; 16];
            let mut missing_len = 0usize;
            let mut missing_overflow: Vec<Name> = Vec::new();
            for p in self.players.iter() {
                let Some(pan_str) = p.pantheon.as_deref() else {
                    continue;
                };
                let pan_name = self
                    .player_civ_and_pantheon_idx(p.id)
                    .and_then(|(_, idx)| idx)
                    .and_then(|idx| tf_table.pantheon_names.get(idx).copied())
                    .unwrap_or_else(|| Name::new(pan_str));
                if !view.blocked_pantheons.contains(&pan_name) {
                    if missing_overflow.is_empty() && missing_len < missing_pantheons.len() {
                        missing_pantheons[missing_len] = pan_name;
                        missing_len += 1;
                    } else {
                        if missing_overflow.is_empty() {
                            missing_overflow.extend_from_slice(&missing_pantheons[..missing_len]);
                        }
                        missing_overflow.push(pan_name);
                    }
                }
            }
            if !missing_overflow.is_empty() {
                Arc::make_mut(&mut view.blocked_pantheons).extend(missing_overflow);
            } else if missing_len > 0 {
                Arc::make_mut(&mut view.blocked_pantheons)
                    .extend(missing_pantheons[..missing_len].iter().copied());
            }
        }
        let mut any_hidden_unit_on_own_tile = false;
        {
            let mut kept_units: crate::idmap::IdMap<Arc<Unit>> = crate::idmap::IdMap::new();
            for (&id, unit_arc) in self.units.0.iter() {
                if unit_arc.owner == pid {
                    kept_units.insert(id, Arc::clone(unit_arc));
                } else if visible.sees_tile(unit_arc.pos) {
                    if self.unit_visible_to(id, pid) {
                        let mut unit = (**unit_arc).clone();
                        // Seeing a unit is not access to its owner's investment ledger,
                        // training infrastructure, levy expiry, or hidden escort handle.
                        unit.damage_dealt = 0;
                        unit.production_cost = 0.0;
                        unit.xp_bonus_pct = 0.0;
                        unit.free_upkeep = false;
                        unit.extra_first_promotion = false;
                        unit.linked_to = None;
                        unit.levied_from = None;
                        unit.levied_until = 0;
                        kept_units.insert(id, Arc::new(unit));
                    } else if !any_hidden_unit_on_own_tile
                        && self.map.get(unit_arc.pos).is_some_and(|t| {
                            t.owner_city
                                .is_some_and(|cid| self.cities.owner_of(cid) == Some(pid))
                        })
                    {
                        any_hidden_unit_on_own_tile = true;
                    }
                }
            }
            view.units = Units::from_shared_map(kept_units);
        }
        let own_cities = self.player_city_ids(pid);
        let carry_yields = view.current == pid;
        // Hold one memo on the immutable authoritative board across the
        // loyalty sweep, public empire reads, and final own/rival yield
        // calibration so `self.city_yields` derived for loyalty is reused
        // verbatim and empire-wide luxury/regional tables are computed once.
        let _self_memo = self.query_memo();
        let use_rates_cache = self.can_use_public_city_rates_cache();
        let rates_ctx = use_rates_cache.then(|| {
            let fallout_active = self.sync_public_city_rates_tiles();
            let gs = self.public_city_rates_global_stamp(fallout_active);
            let mut ctx = VIEW_RATES_CTX.with(|cell| std::mem::take(&mut *cell.borrow_mut()));
            ctx.populate(self, gs);
            ctx
        });
        let mut own_city_sigs: Vec<(u32, u64)> = Vec::new();
        let mut own_lux_opt: Option<BTreeMap<u32, i64>> = None;
        let (own_resolved_stamps, own_cache_stamp) = if let Some(ctx) = rates_ctx.as_ref() {
            if !own_cities.is_empty() {
                let (stamps, full_hit, shared_hit) =
                    self.resolve_owner_rates_stamp(pid, ctx, &mut own_city_sigs);
                let seeded = if full_hit {
                    self.preseed_own_city_cache(pid, stamps.stamp)
                } else {
                    if shared_hit && !self.game_mode("monopolies") {
                        own_lux_opt = self.preseed_own_city_cache_partial(
                            pid,
                            stamps.shared_empire_stamp,
                            &own_city_sigs,
                        );
                    }
                    false
                };
                (Some(stamps), (!seeded).then_some(stamps))
            } else {
                (None, None)
            }
        } else {
            (None, None)
        };
        // Derive own city yields before loyalty while `_self_memo` is warm so
        // `PublicCityRatesCache` reuses unchanged cities and warms amenities /
        // luxury allocations before `resolve_observed_city_loyalty` checks them.
        // When `carry_yields` is active on an unkept authoritative board, capture
        // the per-city `KeptDerivations` produced for any newly derived own city so
        // `compute_or_reuse_view_modeled` can bridge locally equivalent cities
        // straight into `view` without running `city_yields_inner` a second time.
        let capture_self_kept = carry_yields
            && use_rates_cache
            && !own_cities.is_empty()
            && !self.query_memo.keeps_rival_yields.get()
            && !self.query_memo.keeps_own_yields.get();
        let (observed_own, mut self_kept_opt) = if capture_self_kept {
            let prev_reused = self.query_memo.rival_yields_reused.get();
            let prev_derived = self.query_memo.rival_yields_derived.get();
            let prev_plans_reused = self.query_memo.kept_plans_reused.get();
            let prev_lux_reused = self.query_memo.kept_luxuries_reused.get();
            let prev_epoch = self.query_memo.rival_yields_epoch.get();
            let prev_stamp = self.query_memo.own_yields_stamp.get();
            self.query_memo.keeps_rival_yields.set(true);
            self.query_memo.keeps_own_yields.set(true);
            let yields: Vec<crate::rules::Yields> =
                own_cities.iter().map(|id| self.city_yields(*id)).collect();
            let kept = std::mem::take(&mut *self.query_memo.own_yields.borrow_mut());
            let kept_stamp = self.query_memo.own_yields_stamp.get();
            self.query_memo.rival_yields.borrow_mut().clear();
            self.query_memo.keeps_rival_yields.set(false);
            self.query_memo.keeps_own_yields.set(false);
            self.query_memo.rival_yields_reused.set(prev_reused);
            self.query_memo.rival_yields_derived.set(prev_derived);
            self.query_memo.kept_plans_reused.set(prev_plans_reused);
            self.query_memo.kept_luxuries_reused.set(prev_lux_reused);
            self.query_memo.rival_yields_epoch.set(prev_epoch);
            self.query_memo.own_yields_stamp.set(prev_stamp);
            (yields, Some((kept, kept_stamp)))
        } else {
            let yields: Vec<crate::rules::Yields> =
                own_cities.iter().map(|id| self.city_yields(*id)).collect();
            (yields, None)
        };
        let self_lux_for_bridge: Option<BTreeMap<u32, i64>> = own_lux_opt.clone().or_else(|| {
            self.query_memo
                .lux_alloc
                .borrow()
                .as_ref()
                .and_then(|m| m.get(&pid).cloned())
        });
        // Owners can read their city's total loyalty rate even when the
        // population producing its pressure is outside their observations.
        // Capture that readback before removing hidden cities and rival data.
        view.observed_city_loyalty_per_turn =
            self.resolve_observed_city_loyalty(pid, &own_cities, &observed_own, use_rates_cache);
        if let Some(own_stamp) = own_cache_stamp {
            if own_city_sigs.is_empty() && !own_cities.is_empty() {
                let existing = {
                    let cache = self.query_memo.public_city_rates.borrow();
                    cache
                        .entries
                        .get(pid)
                        .and_then(Option::as_ref)
                        .filter(|e| e.stamps.cities_gen_key == own_stamp.cities_gen_key)
                        .map(|e| {
                            e.per_city
                                .iter()
                                .map(|&(cid, sig, _, _)| (cid, sig))
                                .collect()
                        })
                };
                if let Some(sigs) = existing {
                    own_city_sigs = sigs;
                }
            }
            self.store_own_city_cache(
                pid,
                own_stamp,
                &own_city_sigs,
                own_lux_opt.as_ref(),
                &own_cities,
                &observed_own,
            );
        }
        for id in &own_cities {
            view.cities.insert(*id, self.cities[id].clone());
        }
        let n_players = self.players.len();
        let mut has_view_city_stack = [false; 32];
        let mut has_view_city_overflow: Vec<bool> = if n_players > has_view_city_stack.len() {
            vec![false; n_players]
        } else {
            Vec::new()
        };
        let has_view_city: &mut [bool] = if has_view_city_overflow.is_empty() {
            &mut has_view_city_stack[..n_players]
        } else {
            &mut has_view_city_overflow
        };
        if !remembered.is_empty() {
            let view_cities = &mut view.cities;
            let host = Arc::make_mut(&mut view.host);
            let obs_wall = Arc::make_mut(&mut host.observed_city_max_wall_hp);
            let obs_str_arc = &mut host.observed_city_strength;
            for city in remembered.values() {
                if city.owner < has_view_city.len() {
                    has_view_city[city.owner] = true;
                }
                let mut shown = public_city(city);
                self.show_city_religion(&mut shown);
                view_cities.insert(city.id, shown);
                obs_wall.insert(city.id, city.wall_max);
                if visible.sees_tile(city.pos) {
                    Arc::make_mut(obs_str_arc).insert(city.id, self.city_banner_strength(city.id));
                }
            }
        }
        let RedactedViewTilesResult {
            tile_wonders,
            foreign_spaceports,
            foreign_defending_districts,
            unseen_major_borders,
            closed_borders,
            view_tiles_delta,
            max_fallout_until: view_max_fallout_until,
        } = self.populate_redacted_view_tiles(
            &mut view,
            pid,
            &viewers,
            visible,
            visible_bits,
            any_hidden_res,
            locked_slice,
            &locked_overflow,
            &resource_hidden,
            &own_cities,
            &remembered,
            &remembered_source,
        );
        let view_tiles_sid = view.map.tiles.state_id();
        if view_tiles_sid != 0 {
            view.query_memo
                .yields_max_fallout
                .set((view_tiles_sid, view_max_fallout_until));
        }
        let view_has_route_gold_wonder = !tile_wonders.is_empty()
            && tile_wonders
                .iter()
                .any(|w| tf_table.route_gold_wonders.contains(w));
        view.query_memo.route_gold_wonders.set(Some((
            view.map.tiles.write_chain(),
            view_has_route_gold_wonder,
        )));
        for (cid, kind, pos) in foreign_defending_districts {
            if let Some(city_mut) = view.cities.get_mut(&cid) {
                city_mut.districts.insert(kind, pos);
            }
        }
        if !unseen_major_borders.is_empty() || !closed_borders.is_empty() {
            let host = Arc::make_mut(&mut view.host);
            host.unseen_major_borders.extend(unseen_major_borders);
            host.closed_borders.extend(closed_borders);
        }
        let mut foreign_stack = [0u32; 32];
        let mut foreign_len = 0usize;
        let mut foreign_overflow: Vec<u32> = Vec::new();
        for city in view.cities.values() {
            if city.owner != pid
                && (!city.districts.is_empty() || !city.defending_districts.is_empty())
            {
                if foreign_overflow.is_empty() && foreign_len < foreign_stack.len() {
                    foreign_stack[foreign_len] = city.id;
                    foreign_len += 1;
                } else {
                    if foreign_overflow.is_empty() {
                        foreign_overflow.extend_from_slice(&foreign_stack[..foreign_len]);
                    }
                    foreign_overflow.push(city.id);
                }
            }
        }
        let foreign_slice: &[u32] = if foreign_overflow.is_empty() {
            &foreign_stack[..foreign_len]
        } else {
            &foreign_overflow
        };
        for &cid in foreign_slice {
            view.restore_other_defending_districts(cid);
        }
        let n_players = view.players.len();
        let mut city_counts_stack = [0usize; 32];
        let mut city_counts_overflow: Vec<usize> = if n_players > city_counts_stack.len() {
            vec![0usize; n_players]
        } else {
            Vec::new()
        };
        let city_counts: &mut [usize] = if city_counts_overflow.is_empty() {
            &mut city_counts_stack[..n_players]
        } else {
            &mut city_counts_overflow
        };
        let mut met_minors_stack = [0usize; 32];
        let mut met_minors_len = 0usize;
        let mut met_minors_overflow: Vec<usize> = Vec::new();
        for minor in self.players.iter() {
            if minor.is_city_state() && self.has_met(pid, minor.id) {
                if met_minors_overflow.is_empty() && met_minors_len < met_minors_stack.len() {
                    met_minors_stack[met_minors_len] = minor.id;
                    met_minors_len += 1;
                } else {
                    if met_minors_overflow.is_empty() {
                        met_minors_overflow.extend_from_slice(&met_minors_stack[..met_minors_len]);
                    }
                    met_minors_overflow.push(minor.id);
                }
            }
        }
        let met_minors: &[usize] = if met_minors_overflow.is_empty() {
            &met_minors_stack[..met_minors_len]
        } else {
            &met_minors_overflow
        };
        // A finished World Wonder is public. Civilization VI notifies every
        // player (`NOTIFICATION_WONDER_COMPLETED`,
        // Base/Assets/Gameplay/Data/Notifications.xml:233), unmet builders
        // included: "An unmet player has finished building the world wonder
        // {1_WonderName}." (Base/Assets/Text/en_US/Notifications_Text.xml:690)
        // — and the wonder leaves every build list at once. Redacting the
        // builder's city above also redacted that fact, so every wonder
        // standing in an unseen city read as available: the planner ordered
        // it, the authoritative board refused the order, and the city ended
        // its turn with an empty queue and its Production lost. Carry the set,
        // never the owner, on the world-unique block the live bridge fills
        // from the host's own "no location anywhere" answer.
        let host = Arc::make_mut(&mut view.host);
        let mut missing_wonders: Vec<Name> = Vec::new();
        for city in self.cities.values() {
            if city.owner < n_players {
                city_counts[city.owner] += 1;
            }
            if !city.wonders.is_empty() {
                for &wonder in city.wonders.keys() {
                    if !host.host_unavailable_wonders.contains(&wonder) {
                        missing_wonders.push(wonder);
                    }
                }
            }
            if self.has_met(pid, city.owner)
                && !view
                    .cities
                    .get(&city.id)
                    .is_some_and(|seen| seen.owner == city.owner)
            {
                host.unseen_city_owners.insert(city.owner);
            }
        }
        for &wonder in &tile_wonders {
            if !host.host_unavailable_wonders.contains(&wonder) {
                missing_wonders.push(wonder);
            }
        }
        if !missing_wonders.is_empty() {
            Arc::make_mut(&mut host.host_unavailable_wonders).extend(missing_wonders);
        }
        let obs_military = Arc::make_mut(&mut host.observed_military_power);
        let obs_score = Arc::make_mut(&mut host.observed_score);
        let obs_public = Arc::make_mut(&mut host.observed_public_empire_stats);
        let rules_ptr = Arc::as_ptr(&self.rules) as usize;
        let cities_gen = self.cities.generation();
        let players_epoch = self.players.epoch_beyond_sight();
        let units_vision_epoch = self.units.vision_epoch();
        let units_foreign_epoch = self.units.foreign_epoch_for(pid);
        let can_cache_rival_stats = !self.is_arena()
            && self.observed_military_power.is_empty()
            && self.observed_score.is_empty()
            && self.observed_public_empire_stats.is_empty()
            && self.observed_majority_religion.is_empty();
        let met_minors_hash = {
            let mut h: u64 = 0xcbf29ce484222325;
            for &minor in met_minors {
                h ^= minor as u64;
                h = h.wrapping_mul(0x100000001b3);
            }
            h ^ ((met_minors.len() as u64) << 48)
        };
        for (other, &city_count) in city_counts.iter().enumerate() {
            if other == pid {
                continue;
            }
            let source = &self.players[other];
            let known = self.has_met(pid, other) || source.is_barbarian;
            let seat_epoch = self.players.seat_epoch(other).unwrap_or(0);
            let key_met_minors =
                if known && (!source.envoys.is_empty() || !source.governor_roster.is_empty()) {
                    met_minors_hash
                } else {
                    0
                };
            let key_cities_gen = if known && !source.governor_roster.is_empty() {
                cities_gen
            } else {
                0
            };
            let player_arc = {
                let mut cache_guard = self.query_memo.public_city_rates.borrow_mut();
                let cache = &mut *cache_guard;
                if cache.view_rivals.len() <= pid {
                    cache.view_rivals.resize_with(pid + 1, Vec::new);
                }
                let row = &mut cache.view_rivals[pid];
                if row.len() <= other {
                    row.resize_with(other + 1, || None);
                }
                let slot = &mut row[other];
                if let Some(entry) = slot.as_mut() {
                    if entry.rules_ptr == rules_ptr
                        && entry.known == known
                        && entry.seat_epoch == seat_epoch
                        && entry.met_minors_hash == key_met_minors
                        && entry.cities_gen == key_cities_gen
                    {
                        Arc::clone(&entry.player)
                    } else if !known
                        && !entry.known
                        && entry.rules_ptr == rules_ptr
                        && entry.player.is_minor == source.is_minor
                        && entry.player.is_barbarian == source.is_barbarian
                        && entry.player.is_free_city == source.is_free_city
                        && entry.player.religion == source.religion
                        && entry.player.religion_beliefs == source.religion_beliefs
                    {
                        entry.seat_epoch = seat_epoch;
                        entry.met_minors_hash = key_met_minors;
                        entry.cities_gen = key_cities_gen;
                        Arc::clone(&entry.player)
                    } else if entry.known == known && Arc::strong_count(&entry.player) == 1 {
                        let p = Arc::make_mut(&mut entry.player);
                        p.is_minor = source.is_minor;
                        p.is_barbarian = source.is_barbarian;
                        p.is_free_city = source.is_free_city;
                        if p.religion != source.religion {
                            p.religion.clone_from(&source.religion);
                        }
                        if p.religion_beliefs != source.religion_beliefs {
                            p.religion_beliefs.clone_from(&source.religion_beliefs);
                        }
                        if known {
                            if p.civ != source.civ {
                                p.civ.clone_from(&source.civ);
                            }
                            p.alive = source.alive;
                            p.team = source.team;
                            if p.government != source.government {
                                p.government.clone_from(&source.government);
                            }
                            p.borders_enforced = Some(self.enforces_borders(other));
                            p.levy_contract = source.levy_contract;
                            p.gold = source.gold;
                            p.gold_per_turn = source.gold_per_turn;
                            if p.age != source.age {
                                p.age.clone_from(&source.age);
                            }
                            if p.pantheon != source.pantheon {
                                p.pantheon.clone_from(&source.pantheon);
                            }
                            if !met_minors.is_empty()
                                && (!source.envoys.is_empty() || !source.governor_roster.is_empty())
                            {
                                p.envoys.clear();
                                for &minor in met_minors {
                                    let count = self.envoys_at(other, minor);
                                    if count > 0 {
                                        p.envoys.push((minor, count));
                                    }
                                }
                            } else if !p.envoys.is_empty() {
                                p.envoys.clear();
                            }
                            p.dvp = source.dvp;
                            p.diplomatic_favor = source.diplomatic_favor;
                            if p.science_projects != source.science_projects {
                                p.science_projects.clone_from(&source.science_projects);
                            }
                            p.exoplanet_distance = source.exoplanet_distance;
                            if let Some(&until) = source.friends_until.get(&pid) {
                                if p.friends_until.get(&pid) != Some(&until) {
                                    p.friends_until.clear();
                                    p.friends_until.insert(pid, until);
                                }
                            } else if !p.friends_until.is_empty() {
                                p.friends_until.clear();
                            }
                            if let Some(&until) = source.open_borders_until.get(&pid) {
                                if p.open_borders_until.get(&pid) != Some(&until) {
                                    p.open_borders_until.clear();
                                    p.open_borders_until.insert(pid, until);
                                }
                            } else if !p.open_borders_until.is_empty() {
                                p.open_borders_until.clear();
                            }
                            if let Some(alliance) = source.alliances.get(&pid) {
                                if p.alliances.get(&pid) != Some(alliance) {
                                    p.alliances.clear();
                                    p.alliances.insert(pid, alliance.clone());
                                }
                            } else if !p.alliances.is_empty() {
                                p.alliances.clear();
                            }
                            let state = source.observed_diplomatic_state.get(&pid);
                            if p.observed_diplomatic_state.get(&pid) != state {
                                p.observed_diplomatic_state.clear();
                                if let Some(state) = state {
                                    p.observed_diplomatic_state.insert(pid, state.clone());
                                }
                            }
                            let mission = source.diplomatic_missions.get(&pid);
                            if p.diplomatic_missions.get(&pid) != mission {
                                p.diplomatic_missions.clear();
                                if let Some(mission) = mission {
                                    p.diplomatic_missions.insert(pid, mission.clone());
                                }
                            }
                        }
                        entry.rules_ptr = rules_ptr;
                        entry.seat_epoch = seat_epoch;
                        entry.met_minors_hash = key_met_minors;
                        entry.cities_gen = key_cities_gen;
                        Arc::clone(&entry.player)
                    } else {
                        let arc = Arc::new(
                            self.build_redacted_rival_player(pid, other, source, known, met_minors),
                        );
                        *slot = Some(CachedRedactedRival {
                            rules_ptr,
                            known,
                            seat_epoch,
                            met_minors_hash: key_met_minors,
                            cities_gen: key_cities_gen,
                            player: Arc::clone(&arc),
                        });
                        arc
                    }
                } else {
                    let arc = Arc::new(
                        self.build_redacted_rival_player(pid, other, source, known, met_minors),
                    );
                    *slot = Some(CachedRedactedRival {
                        rules_ptr,
                        known,
                        seat_epoch,
                        met_minors_hash: key_met_minors,
                        cities_gen: key_cities_gen,
                        player: Arc::clone(&arc),
                    });
                    arc
                }
            };
            // Not `view.players[other] = player`, which copies the seat it
            // is about to overwrite. See `Players::replace`.
            view.players.replace_arc(other, player_arc);
            if known {
                let (mil_power, score, tech_era, foreign_t, domestic_t) = if can_cache_rival_stats {
                    let gold_bits = self.players.get(other).map_or(0, |p| p.gold.to_bits());
                    let (cached_stats, cached_mil) = {
                        let cache = self.query_memo.public_city_rates.borrow();
                        let entry = cache.rival_public_stats.get(other).and_then(Option::as_ref);
                        let stats_hit = entry.and_then(|e| {
                            (e.rules_ptr == rules_ptr
                                && e.turn == self.turn
                                && e.start_era == self.start_era
                                && e.seat_epoch == seat_epoch
                                && e.players_epoch == players_epoch
                                && e.cities_gen == cities_gen)
                                .then_some((
                                    e.score,
                                    e.tech_era,
                                    e.foreign_tourists,
                                    e.domestic_tourists,
                                ))
                        });
                        let mil_hit = entry.and_then(|e| {
                            (e.mil_rules_ptr == rules_ptr
                                && e.mil_gold_bits == gold_bits
                                && e.mil_seat_epoch == seat_epoch
                                && (e.mil_vision_epoch == units_vision_epoch
                                    || (e.mil_observer == pid
                                        && e.mil_foreign_epoch == units_foreign_epoch)))
                                .then_some(e.military_power)
                        });
                        (stats_hit, mil_hit)
                    };
                    let mil_power = if let Some(hit) = cached_mil {
                        if public_rate_audit_enabled() {
                            assert_eq!(hit.to_bits(), self.military_power(other).to_bits());
                        }
                        hit
                    } else {
                        self.military_power(other)
                    };
                    let (score, tech_era, foreign_t, domestic_t) = if let Some(hit) = cached_stats {
                        if public_rate_audit_enabled() {
                            assert_eq!(hit.0, self.score(other));
                            assert_eq!(hit.1, self.colonial_war_era(other));
                            assert_eq!(hit.2, self.foreign_tourists(other).max(0) as usize);
                            assert_eq!(hit.3, self.domestic_tourists(other).max(0) as usize);
                        }
                        hit
                    } else {
                        let score = self.score(other);
                        let tech_era = self.colonial_war_era(other);
                        let foreign_t = self.foreign_tourists(other).max(0) as usize;
                        let domestic_t = self.domestic_tourists(other).max(0) as usize;
                        let maj_rel = self.majority_religion_of(other).map(str::to_string);
                        let mut cache_guard = self.query_memo.public_city_rates.borrow_mut();
                        let cache = &mut *cache_guard;
                        if cache.rival_public_stats.len() <= other {
                            cache.rival_public_stats.resize_with(other + 1, || None);
                        }
                        cache.rival_public_stats[other] = Some(CachedRivalPublicStats {
                            rules_ptr,
                            turn: self.turn,
                            start_era: self.start_era,
                            seat_epoch,
                            players_epoch,
                            cities_gen,
                            score,
                            tech_era,
                            foreign_tourists: foreign_t,
                            domestic_tourists: domestic_t,
                            majority_religion: maj_rel,
                            mil_rules_ptr: rules_ptr,
                            mil_vision_epoch: units_vision_epoch,
                            mil_observer: pid,
                            mil_foreign_epoch: units_foreign_epoch,
                            mil_seat_epoch: seat_epoch,
                            mil_gold_bits: gold_bits,
                            military_power: mil_power,
                        });
                        (score, tech_era, foreign_t, domestic_t)
                    };
                    if cached_stats.is_some() && cached_mil.is_none() {
                        let mut cache_guard = self.query_memo.public_city_rates.borrow_mut();
                        let cache = &mut *cache_guard;
                        if let Some(Some(entry)) = cache.rival_public_stats.get_mut(other) {
                            entry.mil_rules_ptr = rules_ptr;
                            entry.mil_vision_epoch = units_vision_epoch;
                            entry.mil_observer = pid;
                            entry.mil_foreign_epoch = units_foreign_epoch;
                            entry.mil_seat_epoch = seat_epoch;
                            entry.mil_gold_bits = gold_bits;
                            entry.military_power = mil_power;
                        }
                    }
                    (mil_power, score, tech_era, foreign_t, domestic_t)
                } else {
                    (
                        self.military_power(other),
                        self.score(other),
                        self.colonial_war_era(other),
                        self.foreign_tourists(other).max(0) as usize,
                        self.domestic_tourists(other).max(0) as usize,
                    )
                };
                obs_military.insert(other, mil_power);
                obs_score.insert(other, score);
                obs_public.insert(
                    other,
                    ObservedPublicEmpireStats {
                        city_count: self
                            .observed_public_empire_stats
                            .get(&other)
                            .and_then(|stats| stats.city_count)
                            .or(Some(city_count)),
                        techs: Some(source.techs.len()),
                        tech_era: Some(tech_era),
                        civics: Some(source.civics.len()),
                        foreign_tourists: Some(foreign_t),
                        domestic_tourists: Some(domestic_t),
                        science_victory_points: Some(self.science_victory_points(other)),
                        science_victory_points_needed: Some(
                            self.science_victory_points_needed(other),
                        ),
                        science_victory_points_per_turn: Some(self.exoplanet_speed(other)),
                        ..Default::default()
                    },
                );
            }
        }
        // IDs are opaque execution handles. Preserve the allocator so actions
        // referring to a city founded earlier in this plan remain replayable.
        for unit in view.units.values() {
            view.occ.push(&view.map.tiles, unit.pos, unit.id);
        }
        for city in view.cities.values() {
            view.city_by_pos.insert(&view.map.tiles, city.pos, city.id);
        }
        // Unrevealed resources are hidden even on remembered terrain. Reuse the
        // cached redacted own `SharedAside` (and `Arc<Player>` when the full
        // seat is unchanged) so repeated decision views across non-sight actions
        // skip `PlayerAside`/`TileMemory` chunk cloning and resource scanning.
        let own_full_epoch = self.players.seat_full_epoch(pid).unwrap_or(0);
        if any_hidden_res {
            let own_player = &self.players[pid];
            let aside_epoch = own_player.aside.epoch();
            let aside_ptr = own_player.aside.as_ptr();
            let mem_content_epoch = own_player.remembered_tiles.content_epoch();
            let rules_ptr = Arc::as_ptr(&self.rules) as usize;
            let locked_total_len = locked_slice.len() + locked_overflow.len();
            enum OwnRedactHit {
                PlayerArc(Arc<Player>),
                AsideOnly(SharedAside),
                TilesOnly(crate::world::TileMemory),
                NoHidden,
                Miss,
            }
            let hit = {
                let mut cache = self.query_memo.public_city_rates.borrow_mut();
                if let Some(Some(c)) = cache.own_redacted_player.get_mut(pid) {
                    let locked_matches = c.rules_ptr == rules_ptr
                        && c.locked_resources.len() == locked_total_len
                        && c.locked_resources[..locked_slice.len()] == *locked_slice
                        && c.locked_resources[locked_slice.len()..] == *locked_overflow;
                    if locked_matches && c.aside_epoch == aside_epoch && c.aside_ptr == aside_ptr {
                        if let Some(ra) = c.redacted_aside.as_ref() {
                            if c.seat_full_epoch == own_full_epoch {
                                if let Some(arc) = c.redacted_player.as_ref() {
                                    OwnRedactHit::PlayerArc(Arc::clone(arc))
                                } else {
                                    OwnRedactHit::AsideOnly(ra.clone())
                                }
                            } else {
                                OwnRedactHit::AsideOnly(ra.clone())
                            }
                        } else {
                            OwnRedactHit::NoHidden
                        }
                    } else if locked_matches && c.mem_content_epoch == mem_content_epoch {
                        if let Some(ra) = c.redacted_aside.as_ref() {
                            OwnRedactHit::TilesOnly(ra.0.remembered_tiles.clone())
                        } else {
                            c.aside_epoch = aside_epoch;
                            c.aside_ptr = aside_ptr;
                            OwnRedactHit::NoHidden
                        }
                    } else {
                        OwnRedactHit::Miss
                    }
                } else {
                    OwnRedactHit::Miss
                }
            };
            match hit {
                OwnRedactHit::PlayerArc(arc) => {
                    view.players.replace_arc(pid, arc);
                }
                OwnRedactHit::AsideOnly(aside) => {
                    view.players.replace_aside_for_view(pid, aside);
                    let player_arc = view.players.arc_at(pid);
                    if let Some(Some(c)) = self
                        .query_memo
                        .public_city_rates
                        .borrow_mut()
                        .own_redacted_player
                        .get_mut(pid)
                    {
                        c.seat_full_epoch = own_full_epoch;
                        c.redacted_player = Some(player_arc);
                    }
                }
                OwnRedactHit::TilesOnly(redacted_tiles) => {
                    view.players[pid].remembered_tiles = redacted_tiles;
                    let redacted_aside = view.players[pid].aside.clone();
                    let player_arc = view.players.arc_at(pid);
                    if let Some(Some(c)) = self
                        .query_memo
                        .public_city_rates
                        .borrow_mut()
                        .own_redacted_player
                        .get_mut(pid)
                    {
                        c.aside_epoch = aside_epoch;
                        c.aside_ptr = aside_ptr;
                        c.redacted_aside = Some(redacted_aside);
                        c.seat_full_epoch = own_full_epoch;
                        c.redacted_player = Some(player_arc);
                    }
                }
                OwnRedactHit::NoHidden => {}
                OwnRedactHit::Miss => {
                    let (redacted_aside, redacted_player) = if self.players[pid]
                        .remembered_tiles
                        .has_hidden_resource(resource_hidden)
                    {
                        view.players[pid]
                            .remembered_tiles
                            .redact_resources(resource_hidden);
                        (
                            Some(view.players[pid].aside.clone()),
                            Some(view.players.arc_at(pid)),
                        )
                    } else {
                        (None, None)
                    };
                    let mut locked_resources = Vec::with_capacity(locked_total_len);
                    locked_resources.extend_from_slice(locked_slice);
                    locked_resources.extend_from_slice(&locked_overflow);
                    let mut cache = self.query_memo.public_city_rates.borrow_mut();
                    if cache.own_redacted_player.len() <= pid {
                        cache.own_redacted_player.resize_with(pid + 1, || None);
                    }
                    cache.own_redacted_player[pid] = Some(CachedOwnRedactedAside {
                        rules_ptr,
                        aside_epoch,
                        aside_ptr,
                        mem_content_epoch,
                        locked_resources,
                        redacted_aside,
                        seat_full_epoch: own_full_epoch,
                        redacted_player,
                    });
                }
            }
        } else if self
            .query_memo
            .public_city_rates
            .borrow()
            .own_redacted_player
            .get(pid)
            .is_some_and(Option::is_some)
        {
            self.query_memo
                .public_city_rates
                .borrow_mut()
                .own_redacted_player[pid] = None;
        }
        // Own gross strategic income is public (shipped Gathering Storm
        // TopPanel_Expansion2.lua:50-64), even when a source's infrastructure
        // is redacted. Preserve the reading, not foreign owned-tile ledgers.
        // Reconcile against the raw model: an inherited host adjustment may
        // already clamp to zero and cannot safely be adjusted a second time.
        // The modeled part remains live for own improvement counterfactuals.
        view.observed_strategic_income_adjustments =
            if self.observed_strategic_income_adjustments.is_empty() {
                let own_player = &self.players[pid];
                let has_potential_cs_diff = own_player.envoys.iter().any(|&(_, c)| c >= 3)
                    || own_player
                        .governor_roster
                        .get(view_names.amani)
                        .is_some_and(|s| s.city.is_some())
                    || !own_player.alliances.is_empty();
                if visible_bits.is_some()
                    && !has_potential_cs_diff
                    && !self.query_memo.policy_reads_on.get()
                {
                    let zero_arc = self.cached_zero_strategic_income(pid, rules_ptr, tf_table);
                    if public_rate_audit_enabled() {
                        let expected = self.compute_strategic_income_adjustments_uncached(
                            &view,
                            pid,
                            tech_civic_bits,
                            tf_table,
                        );
                        assert_eq!(*zero_arc, expected);
                    }
                    zero_arc
                } else {
                    let locked_total_len = locked_slice.len() + locked_overflow.len();
                    let src_write_chain = self.map.tiles.write_chain();
                    let strat_cache_key = (visible_bits.is_some()
                        && viewers.len() == 1
                        && view_tiles_sid != 0
                        && !self.query_memo.policy_reads_on.get())
                    .then(|| {
                        rates_ctx.as_ref().map(|ctx| {
                            (
                                ctx.at_war_stamp[pid].finish(),
                                ctx.suzerained_stamp[pid].finish(),
                            )
                        })
                    })
                    .flatten();
                    let cached_strat = strat_cache_key.and_then(|(at_war_s, suz_s)| {
                        let cache = self.query_memo.public_city_rates.borrow();
                        cache
                            .strategic_income
                            .get(pid)
                            .and_then(Option::as_ref)
                            .filter(|e| {
                                e.rules_ptr == rules_ptr
                                    && e.turn == self.turn
                                    && e.players_epoch == players_epoch
                                    && e.own_full_epoch == own_full_epoch
                                    && e.cities_gen == cities_gen
                                    && e.src_write_chain == src_write_chain
                                    && e.view_tiles_sid == view_tiles_sid
                                    && e.locked_mask == locked_mask
                                    && e.locked_len == locked_total_len
                                    && e.at_war_stamp == at_war_s
                                    && e.suzerained_stamp == suz_s
                            })
                            .map(|e| Arc::clone(&e.adjustments))
                    });
                    if let Some(hit) = cached_strat {
                        if public_rate_audit_enabled() {
                            let expected = self.compute_strategic_income_adjustments_uncached(
                                &view,
                                pid,
                                tech_civic_bits,
                                tf_table,
                            );
                            assert_eq!(*hit, expected);
                        }
                        hit
                    } else {
                        let mut unlocked_buf = [view_names.unknown; 16];
                        let mut unlocked_len = 0usize;
                        let mut unlocked_overflow: Vec<Name> = Vec::new();
                        for &resource in &tf_table.strategic_resources {
                            if let Some(spec) = self.rules.resources.get_interned(resource) {
                                if self.unlocked_with_bits(
                                    pid,
                                    tech_civic_bits,
                                    &spec.tech,
                                    &spec.civic,
                                ) {
                                    if unlocked_len < unlocked_buf.len() {
                                        unlocked_buf[unlocked_len] = resource;
                                        unlocked_len += 1;
                                    } else {
                                        unlocked_overflow.push(resource);
                                    }
                                }
                            }
                        }
                        let computed = if unlocked_len == 0 && unlocked_overflow.is_empty() {
                            self.cached_zero_strategic_income(pid, rules_ptr, tf_table)
                        } else {
                            let mut all_unlocked: Vec<Name> =
                                Vec::with_capacity(unlocked_len + unlocked_overflow.len());
                            all_unlocked.extend_from_slice(&unlocked_buf[..unlocked_len]);
                            all_unlocked.extend_from_slice(&unlocked_overflow);
                            let self_rates =
                                self.modeled_strategic_resource_rates_batch(pid, &all_unlocked);
                            let view_rates =
                                view.modeled_strategic_resource_rates_batch(pid, &all_unlocked);
                            let all_zero = self_rates
                                .iter()
                                .zip(view_rates.iter())
                                .all(|(&(_, s), &(_, v))| (s - v) == 0.0);
                            if all_zero {
                                self.cached_zero_strategic_income(pid, rules_ptr, tf_table)
                            } else {
                                let mut map: BTreeMap<Name, f64> = tf_table
                                    .strategic_resources
                                    .iter()
                                    .map(|&resource| (resource, 0.0))
                                    .collect();
                                for ((resource, s_rate), (_, v_rate)) in
                                    self_rates.into_iter().zip(view_rates)
                                {
                                    map.insert(resource, s_rate - v_rate);
                                }
                                Arc::new(BTreeMap::from([(pid, map)]))
                            }
                        };
                        if let Some((at_war_s, suz_s)) = strat_cache_key {
                            let mut cache = self.query_memo.public_city_rates.borrow_mut();
                            if cache.strategic_income.len() <= pid {
                                cache.strategic_income.resize_with(pid + 1, || None);
                            }
                            cache.strategic_income[pid] = Some(CachedStrategicIncome {
                                rules_ptr,
                                turn: self.turn,
                                players_epoch,
                                own_full_epoch,
                                cities_gen,
                                src_write_chain,
                                view_tiles_sid,
                                locked_mask,
                                locked_len: locked_total_len,
                                at_war_stamp: at_war_s,
                                suzerained_stamp: suz_s,
                                adjustments: Arc::clone(&computed),
                            });
                        }
                        computed
                    }
                }
            } else {
                let strategic_income: BTreeMap<Name, f64> = tf_table
                    .strategic_resources
                    .iter()
                    .map(|&resource| {
                        (
                            resource,
                            self.strategic_resource_rate(pid, resource.as_str())
                                - view.modeled_strategic_resource_rate(pid, resource.as_str()),
                        )
                    })
                    .collect();
                Arc::new(BTreeMap::from([(pid, strategic_income)]))
            };
        // The player can read actual yields in its city panels even when a
        // modifier depends on off-screen infrastructure. Preserve that reading
        // as a correction, just as the live mirror does, without revealing the
        // hidden infrastructure that caused it.
        //
        // A city's modelled yields read only that city's own correction
        // (`city_yields_inner`), and each met rival's public science/culture
        // reads only that rival's cities (`player_yield_extras_inner(..., false)`),
        // so both the own-city readings and every met rival's public rates can
        // share one memo on `view` (and one on `self`) before any correction is
        // written. That computes luxury allocations, national parks, regional
        // slots, and suzerains once per view instead of once per met rival.
        let met_others: Vec<usize> = (0..view.players.len())
            .filter(|&other| other != pid && self.has_met(pid, other))
            .collect();
        // Before the calibration below: a correction taken without these
        // Luxuries would already hold the Amenity band they buy.
        view.client_luxuries = self.client_luxuries_for(pid, &view);
        // Populate `view`'s kept city yields, citizen plans, and luxury splits
        // during this mandatory calibration sweep so `ViewYieldKeeping::begin`
        // can reuse them instead of re-deriving every city on pass one.
        if carry_yields {
            view.keep_rival_yields(true);
            view.keep_own_yields(true);
        }
        let (modeled_own, modeled_others) = self.compute_or_reuse_view_modeled(
            &mut view,
            pid,
            &own_cities,
            &observed_own,
            self_kept_opt.as_mut(),
            self_lux_for_bridge.as_ref(),
            any_hidden_unit_on_own_tile,
            &met_others,
            has_view_city,
            met_minors,
            carry_yields,
            rates_ctx.as_ref(),
            own_resolved_stamps,
            &own_city_sigs,
            view_has_route_gold_wonder,
            view_tiles_delta.as_ref(),
        );
        let (observed_others, rival_religions) = {
            let _memo = self.query_memo();
            let others: Vec<(f64, f64)> = if !met_others.is_empty() {
                if let Some(ctx) = rates_ctx.as_ref() {
                    met_others
                        .iter()
                        .map(|&other| self.public_science_and_culture_cached(other, ctx))
                        .collect()
                } else {
                    met_others
                        .iter()
                        .map(|&other| self.public_science_and_culture(other))
                        .collect()
                }
            } else {
                Vec::new()
            };
            let religions: Vec<Option<String>> = if can_cache_rival_stats {
                let cache = self.query_memo.public_city_rates.borrow();
                met_others
                    .iter()
                    .map(|&other| {
                        let seat_epoch = self.players.seat_epoch(other).unwrap_or(0);
                        if let Some(entry) = cache
                            .rival_public_stats
                            .get(other)
                            .and_then(Option::as_ref)
                            .filter(|e| {
                                e.rules_ptr == rules_ptr
                                    && e.turn == self.turn
                                    && e.start_era == self.start_era
                                    && e.seat_epoch == seat_epoch
                                    && e.players_epoch == players_epoch
                                    && e.cities_gen == cities_gen
                            })
                        {
                            if public_rate_audit_enabled() {
                                assert_eq!(
                                    entry.majority_religion.as_deref(),
                                    self.majority_religion_of(other)
                                );
                            }
                            entry.majority_religion.clone()
                        } else {
                            self.majority_religion_of(other).map(str::to_string)
                        }
                    })
                    .collect()
            } else {
                met_others
                    .iter()
                    .map(|&other| self.majority_religion_of(other).map(str::to_string))
                    .collect()
            };
            (others, religions)
        };
        if let Some(ctx) = rates_ctx {
            VIEW_RATES_CTX.with(|cell| {
                *cell.borrow_mut() = ctx;
            });
        }
        drop(_self_memo);
        for ((id, modeled), observed) in modeled_own.into_iter().zip(observed_own) {
            let had_prior = view.observed_city_yield_adjustments.contains_key(&id);
            let applied = {
                let correction = Arc::make_mut(&mut view.observed_city_yield_adjustments)
                    .entry(id)
                    .or_default();
                correction.food += observed.food - modeled.food;
                correction.production += observed.production - modeled.production;
                correction.science += observed.science - modeled.science;
                correction.culture += observed.culture - modeled.culture;
                correction.gold += observed.gold - modeled.gold;
                correction.faith += observed.faith - modeled.faith;
                *correction
            };
            if carry_yields {
                let mut own = view.query_memo.own_yields.borrow_mut();
                if !had_prior {
                    let mut adjusted = modeled;
                    adjusted.add(applied);
                    own.yields.insert(id, adjusted);
                } else {
                    own.yields.remove(&id);
                }
            }
        }
        for (((other, (modeled_science, modeled_culture)), (science, culture)), religion) in
            modeled_others
                .into_iter()
                .zip(observed_others)
                .zip(rival_religions)
        {
            let correction = Arc::make_mut(&mut view.observed_yield_adjustments)
                .entry(other)
                .or_default();
            correction.science += science - modeled_science;
            correction.culture += culture - modeled_culture;
            if let Some(religion) = religion {
                Arc::make_mut(&mut view.observed_majority_religion).insert(other, religion);
            }
        }
        view.set_fog_memory(false);
        if carry_yields {
            // Pause keeping until the caller opts in (`ViewYieldKeeping::begin`),
            // while keeping the calibrated yields, citizen plans, and luxury splits.
            view.query_memo.keeps_rival_yields.set(false);
            view.query_memo.keeps_own_yields.set(false);
        }
        (view, foreign_spaceports)
    }

    #[cold]
    #[inline(never)]
    fn build_redacted_rival_player(
        &self,
        pid: usize,
        other: usize,
        source: &Player,
        known: bool,
        met_minors: &[usize],
    ) -> Player {
        let mut player = Player::new(
            other,
            if known { &source.civ } else { CIV_NAMES[0] },
            source.is_minor,
        );
        player.is_barbarian = source.is_barbarian;
        player.is_free_city = source.is_free_city;
        // The religion overview is global. Preserve its public founding
        // and belief pool while an unmet founder's civilization stays
        // anonymous, as LiveMirror::apply_player_religion does.
        player.religion = source.religion.clone();
        player.religion_beliefs = source.religion_beliefs.clone();
        if known {
            player.alive = source.alive;
            player.team = source.team;
            player.government = source.government.clone();
            player.borders_enforced = Some(self.enforces_borders(other));
            // The city-state panel shows an active levy (`HasLevyActive`).
            player.levy_contract = source.levy_contract;
            player.gold = source.gold;
            player.gold_per_turn = source.gold_per_turn;
            player.age = source.age.clone();
            player.pantheon = source.pantheon.clone();
            // The city-state panel exposes effective delegations (shipped
            // CityStates.lua:1458, GetTokensReceived), including Amani.
            // Rival governors stay private; copying raw placements would
            // erase their public bonus, invent ties and lose derived wars.
            // Enumerate minors: Puppeteer can contribute without a raw row.
            if !met_minors.is_empty()
                && (!source.envoys.is_empty() || !source.governor_roster.is_empty())
            {
                player.envoys = met_minors
                    .iter()
                    .filter_map(|&minor| {
                        let count = self.envoys_at(other, minor);
                        (count > 0).then_some((minor, count))
                    })
                    .collect();
            }
            player.dvp = source.dvp;
            player.diplomatic_favor = source.diplomatic_favor;
            // The victory panel exposes tourist counts, not the exact
            // hidden accumulators behind their next threshold. Counts
            // are provided through observed_public_empire_stats below.
            player.science_projects = source.science_projects.clone();
            player.exoplanet_distance = source.exoplanet_distance;
            // These are bilateral facts known by the observing party.
            if let Some(&until) = source.friends_until.get(&pid) {
                player.friends_until.insert(pid, until);
            }
            if let Some(&until) = source.open_borders_until.get(&pid) {
                player.open_borders_until.insert(pid, until);
            }
            if let Some(alliance) = source.alliances.get(&pid) {
                player.alliances.insert(pid, alliance.clone());
            }
            // The diplomacy screen shows what a met leader thinks of us. Set by
            // the live mirror and by a screen's rivals; no other board has it.
            if let Some(state) = source.observed_diplomatic_state.get(&pid) {
                player.observed_diplomatic_state.insert(pid, state.clone());
            }
            // Their Delegation or Embassy with us: the envoy is announced to us
            // and we answer it (`DiplomacyStatements_Delegation.xml:203`,
            // `LOC_DIPLO_DELEGATION_CHOICE_POSITIVE`). It lifts their sight of
            // us, and pays our Diplomatic Quarter. The live mirror fills it in
            // (`their_delegation`, `their_embassy`). What a rival has at a third
            // court is on no screen of ours, so it stays out.
            if let Some(mission) = source.diplomatic_missions.get(&pid) {
                player.diplomatic_missions.insert(pid, mission.clone());
            }
        }
        player
    }

    fn cached_zero_strategic_income(
        &self,
        pid: usize,
        rules_ptr: usize,
        tf_table: &TerrainFlagsTable,
    ) -> Arc<BTreeMap<usize, BTreeMap<Name, f64>>> {
        {
            let cache = self.query_memo.public_city_rates.borrow();
            if let Some(Some((rp, arc))) = cache.zero_strategic_income.get(pid) {
                if *rp == rules_ptr {
                    return Arc::clone(arc);
                }
            }
        }
        let map: BTreeMap<Name, f64> = tf_table
            .strategic_resources
            .iter()
            .map(|&resource| (resource, 0.0))
            .collect();
        let arc = Arc::new(BTreeMap::from([(pid, map)]));
        let mut cache = self.query_memo.public_city_rates.borrow_mut();
        if cache.zero_strategic_income.len() <= pid {
            cache.zero_strategic_income.resize_with(pid + 1, || None);
        }
        cache.zero_strategic_income[pid] = Some((rules_ptr, Arc::clone(&arc)));
        arc
    }

    #[cold]
    #[inline(never)]
    fn compute_strategic_income_adjustments_uncached(
        &self,
        view: &Game,
        pid: usize,
        tech_civic_bits: Option<(u128, u128)>,
        tf_table: &TerrainFlagsTable,
    ) -> BTreeMap<usize, BTreeMap<Name, f64>> {
        let unlocked: Vec<Name> = tf_table
            .strategic_resources
            .iter()
            .copied()
            .filter(|&resource| {
                self.rules
                    .resources
                    .get_interned(resource)
                    .is_some_and(|spec| {
                        self.unlocked_with_bits(pid, tech_civic_bits, &spec.tech, &spec.civic)
                    })
            })
            .collect();
        let mut map: BTreeMap<Name, f64> = tf_table
            .strategic_resources
            .iter()
            .map(|&resource| (resource, 0.0))
            .collect();
        if !unlocked.is_empty() {
            let self_rates = self.modeled_strategic_resource_rates_batch(pid, &unlocked);
            let view_rates = view.modeled_strategic_resource_rates_batch(pid, &unlocked);
            for ((resource, s_rate), (_, v_rate)) in self_rates.into_iter().zip(view_rates) {
                map.insert(resource, s_rate - v_rate);
            }
        }
        BTreeMap::from([(pid, map)])
    }

    /// A met rival's two public rates. Keep the same order on both boards
    /// and return only the two columns that the observer can read.
    fn public_science_and_culture(&self, pid: usize) -> (f64, f64) {
        let _memo = self.query_memo();
        let extras = self.player_yield_extras_inner(pid, false);
        let (mut science, mut culture) = (extras.science, extras.culture);
        for cid in self.player_city_ids(pid) {
            let yields = self.city_yields(cid);
            science += yields.science;
            culture += yields.culture;
        }
        (science, culture)
    }

    #[inline]
    fn can_use_public_city_rates_cache(&self) -> bool {
        !self.is_arena()
            && !self.query_memo.policy_reads_on.get()
            && !self.query_memo.audits_rival_yields.get()
            && self.observed_city_yield_adjustments.is_empty()
            && self.observed_city_amenity_adjustments.is_empty()
            && self.observed_city_housing_adjustments.is_empty()
            && self.observed_tile_yield_adjustments.is_empty()
            && self.observed_city_worked_tiles.is_empty()
            && self.observed_city_specialists.is_empty()
            && self.observed_city_palaces.is_empty()
            && self.observed_route_yields.is_empty()
            && self.observed_route_posts.is_empty()
            && self.observed_incoming_route_deltas.is_empty()
            && self.observed_great_work_housing.is_none()
            && self.observed_appeal.is_empty()
            && self.observed_fresh_water.is_empty()
    }

    /// Reconcile `query_memo.public_city_rates` with tile writes since the last
    /// check, invalidating only affected owners for ordinary local writes.
    /// Returns whether any fallout tile or nuclear strike can expire on `self.turn`.
    fn sync_public_city_rates_tiles(&self) -> bool {
        let rules_ptr = Arc::as_ptr(&self.rules) as usize;
        let cur_chain = self.map.tiles.write_chain();
        let n_players = self.players.len();
        let mut cache_guard = self.query_memo.public_city_rates.borrow_mut();
        let cache = &mut *cache_guard;
        if cache.owner_tile_epoch.len() < n_players {
            cache.owner_tile_epoch.resize(n_players, 0);
        }
        if cache.owner_shared_tile_epoch.len() < n_players {
            cache.owner_shared_tile_epoch.resize(n_players, 0);
        }
        if !cache.initialized || cache.rules_ptr != rules_ptr {
            cache.entries.clear();
            cache.city_tile_epoch.clear();
            cache.view_tiles.clear();
            cache.view_loyalty.clear();
            cache.view_modeled.clear();
            cache.rival_public_stats.clear();
            cache.zero_strategic_income.clear();
            cache.strategic_income.clear();
            cache.global_tile_epoch = cache.global_tile_epoch.wrapping_add(1);
            cache.rules_ptr = rules_ptr;
            cache.last_write_chain = cur_chain;
            cache.max_fallout_until = self
                .map
                .tiles
                .values()
                .map(|t| t.fallout_until)
                .max()
                .unwrap_or(0);
            cache.initialized = true;
            return cache.max_fallout_until >= self.turn
                || !self.chronicle.nuclear_strikes.is_empty();
        }
        if cache.last_write_chain == cur_chain {
            return cache.max_fallout_until >= self.turn
                || !self.chronicle.nuclear_strikes.is_empty();
        }
        let Some(written) = self
            .map
            .tiles
            .single_writes_since_chain(cache.last_write_chain)
        else {
            cache.entries.clear();
            cache.city_tile_epoch.clear();
            cache.global_tile_epoch = cache.global_tile_epoch.wrapping_add(1);
            cache.last_write_chain = cur_chain;
            cache.max_fallout_until = self
                .map
                .tiles
                .values()
                .map(|t| t.fallout_until)
                .max()
                .unwrap_or(0);
            return cache.max_fallout_until >= self.turn
                || !self.chronicle.nuclear_strikes.is_empty();
        };
        if written.iter().any(|&(_, _, pos)| pos.is_none()) {
            cache.entries.clear();
            cache.global_tile_epoch = cache.global_tile_epoch.wrapping_add(1);
            cache.last_write_chain = cur_chain;
            cache.max_fallout_until = self
                .map
                .tiles
                .values()
                .map(|t| t.fallout_until)
                .max()
                .unwrap_or(0);
            return cache.max_fallout_until >= self.turn
                || !self.chronicle.nuclear_strikes.is_empty();
        }
        cache.last_write_chain = cur_chain;
        let tf_table = TerrainFlagsTable::get(&self.rules);
        let feitoria = crate::name!("feitoria");
        let national_park = crate::name!("national_park");
        let amani = crate::name!("amani");
        let monopolies_mode = self.game_mode("monopolies");
        let mut global_cleared = false;
        let mut route_impassable_bumped = false;
        for &(_, _, pos_opt) in written {
            let Some(pos) = pos_opt else {
                unreachable!("checked above");
            };
            let Some(tile) = self.map.get(pos) else {
                cache.entries.clear();
                cache.city_tile_epoch.clear();
                cache.global_tile_epoch = cache.global_tile_epoch.wrapping_add(1);
                global_cleared = true;
                continue;
            };
            if tile.fallout_until > cache.max_fallout_until {
                cache.max_fallout_until = tile.fallout_until;
            }
            if global_cleared {
                continue;
            }
            let owner_city_obj = tile.owner_city.and_then(|cid| self.cities.get(&cid));
            let owner_is_minor = owner_city_obj.is_some_and(|c| self.players[c.owner].is_minor);
            let non_bonus_resource = tile.resource.is_some_and(|r| {
                tf_table
                    .resource_non_bonus
                    .get(r.id() as usize)
                    .copied()
                    .unwrap_or(false)
            });
            let is_national_park = tile.improvement == Some(national_park);
            let is_route_gold_wonder = tile.wonder.is_some_and(|w| {
                tf_table
                    .wonder_is_route_gold
                    .get(w.id() as usize)
                    .copied()
                    .unwrap_or(false)
            });
            let global_impact = is_route_gold_wonder
                || tile.submerged
                || tile.improvement == Some(feitoria)
                || (is_national_park && owner_city_obj.is_none())
                || (monopolies_mode && non_bonus_resource);
            if global_impact {
                cache.entries.clear();
                cache.city_tile_epoch.clear();
                cache.global_tile_epoch = cache.global_tile_epoch.wrapping_add(1);
                global_cleared = true;
                continue;
            }
            let is_shared_district = tile.district.is_some_and(|d| {
                tf_table
                    .district_is_shared
                    .get(d.id() as usize)
                    .copied()
                    .unwrap_or(false)
            });
            let is_power_tile = tile.improvement.is_some_and(|imp| {
                tf_table
                    .improvement_has_power
                    .get(imp.id() as usize)
                    .copied()
                    .unwrap_or(false)
            });
            let mut touched_owner_mask = 0u64;
            let mut touched_shared_mask = 0u64;
            let bump_owner = |owner: usize, mask: &mut u64, epochs: &mut [u64]| {
                if owner < 64 {
                    if (*mask & (1u64 << owner)) != 0 {
                        return;
                    }
                    *mask |= 1u64 << owner;
                }
                if let Some(ep) = epochs.get_mut(owner) {
                    *ep = ep.wrapping_add(1);
                }
            };
            let bump_deal_partners_local =
                |subject: usize, touched_owner_mask: &mut u64, owner_tile_epoch: &mut [u64]| {
                    for deal in &self.active_trade_deals {
                        if deal.ends > self.turn {
                            let partner = if deal.from == subject {
                                Some(deal.to)
                            } else if deal.to == subject {
                                Some(deal.from)
                            } else {
                                None
                            };
                            if let Some(partner) = partner {
                                bump_owner(partner, touched_owner_mask, owner_tile_epoch);
                            }
                        }
                    }
                };
            if !route_impassable_bumped
                && !self.routes.is_empty()
                && tile.feature.is_some_and(|f| {
                    tf_table
                        .impassable_feature
                        .get(f.id() as usize)
                        .copied()
                        .unwrap_or(false)
                })
            {
                route_impassable_bumped = true;
                for route in &self.routes {
                    let ep = cache.city_tile_epoch.entry(route.origin).or_insert(0);
                    *ep = ep.wrapping_add(1);
                    bump_owner(
                        route.owner,
                        &mut touched_owner_mask,
                        &mut cache.owner_tile_epoch,
                    );
                }
            }
            if let Some(cid) = tile.owner_city {
                if let Some(city) = owner_city_obj {
                    let owner = city.owner;
                    bump_owner(owner, &mut touched_owner_mask, &mut cache.owner_tile_epoch);
                    if is_shared_district
                        || is_power_tile
                        || is_national_park
                        || tile.wonder.is_some()
                    {
                        bump_owner(
                            owner,
                            &mut touched_shared_mask,
                            &mut cache.owner_shared_tile_epoch,
                        );
                    }
                    if non_bonus_resource {
                        bump_deal_partners_local(
                            owner,
                            &mut touched_owner_mask,
                            &mut cache.owner_tile_epoch,
                        );
                    }
                    if owner_is_minor && tile.resource.is_some() {
                        if let Some(suz) = self.suzerain_of(owner) {
                            bump_owner(suz, &mut touched_owner_mask, &mut cache.owner_tile_epoch);
                            bump_deal_partners_local(
                                suz,
                                &mut touched_owner_mask,
                                &mut cache.owner_tile_epoch,
                            );
                        }
                        for p in self.players.iter() {
                            if p.is_major()
                                && p.governor_roster.get(amani).is_some_and(|st| {
                                    st.city.is_some() && !st.promotions.is_empty()
                                })
                                && self
                                    .amani_city_state_for_effect(p.id, "luxury_resources")
                                    .is_some_and(|(_, m)| m == owner)
                            {
                                bump_owner(
                                    p.id,
                                    &mut touched_owner_mask,
                                    &mut cache.owner_tile_epoch,
                                );
                                bump_deal_partners_local(
                                    p.id,
                                    &mut touched_owner_mask,
                                    &mut cache.owner_tile_epoch,
                                );
                            }
                        }
                    }
                }
                for route in &self.routes {
                    if route.dest == cid {
                        let ep = cache.city_tile_epoch.entry(route.origin).or_insert(0);
                        *ep = ep.wrapping_add(1);
                        bump_owner(
                            route.owner,
                            &mut touched_owner_mask,
                            &mut cache.owner_tile_epoch,
                        );
                    }
                }
            }
            for c in self.cities.values() {
                if tile.owner_city == Some(c.id) || self.wdist_capped(c.pos, pos, 5) <= 5 {
                    let ep = cache.city_tile_epoch.entry(c.id).or_insert(0);
                    *ep = ep.wrapping_add(1);
                    bump_owner(
                        c.owner,
                        &mut touched_owner_mask,
                        &mut cache.owner_tile_epoch,
                    );
                }
            }
        }
        cache.max_fallout_until >= self.turn || !self.chronicle.nuclear_strikes.is_empty()
    }

    fn public_city_rates_global_stamp(&self, fallout_active: bool) -> u64 {
        let mut h = StampMix::new(0x7075_626c_6963_3031);
        h.usize(self.world_era);
        for eff in &self.active_congress_effects {
            if eff.expires > self.turn {
                h.bytes(eff.resolution.as_bytes());
                h.bytes(eff.outcome.as_bytes());
                h.bytes(eff.target.as_bytes());
            }
        }
        h.u64(0xdead_0002);
        h.usize(self.active_emergencies.len());
        for em in &self.active_emergencies {
            h.u64(u64::from(em.id));
            h.bytes(em.kind.as_bytes());
            h.usize(em.target);
            h.bool(em.ends > self.turn);
        }
        h.usize(self.players.len());
        h.bool(self.plays_to_the_last_civ());
        for p in self.players.iter() {
            h.bool(p.alive);
            h.bool(p.is_minor);
            h.bool(p.is_barbarian);
            h.bool(p.is_free_city);
            h.u64(p.team.map_or(u64::MAX, |t| t as u64));
            if let Some(rel) = p.religion.as_deref() {
                h.bytes(rel.as_bytes());
            } else {
                h.u64(0);
            }
            h.u64(p.holy_city.map_or(u64::MAX, u64::from));
            h.usize(p.religion_beliefs.len());
            for &b in &p.religion_beliefs {
                h.u64(u64::from(b.id()));
            }
        }
        h.bool(
            self.ai_late_science_pct.is_some_and(|_| {
                self.turn >= self.standard_duration(AI_LATE_SCIENCE_FROM_STANDARD)
            }),
        );
        if let Some(curve) = self.ai_yield_curve {
            for factor in [curve.production, curve.science, curve.culture] {
                h.u64(factor.to_bits());
            }
        }
        h.usize(self.game_modes.len());
        h.bool(self.game_mode("monopolies"));
        if fallout_active {
            h.u64(u64::from(self.turn));
        }
        h.finish()
    }

    fn hash_player_gov_and_policies(&self, h: &mut StampMix, pid: usize) {
        let p = &self.players[pid];
        h.bool(p.anarchy_turns > 0);
        if let Some(gov) = p.government.as_deref() {
            h.bytes(gov.as_bytes());
        } else {
            h.u64(0);
        }
        h.usize(p.policies.len());
        for &card in &p.policies {
            h.u64(u64::from(card.id()));
        }
        h.usize(p.attached_modifiers.len());
        for m in &p.attached_modifiers {
            h.bytes(m.as_bytes());
        }
    }

    #[inline]
    pub(crate) fn unit_kind_is_military(&self, kind: Name) -> bool {
        TerrainFlagsTable::get(&self.rules)
            .unit_is_military
            .get(kind.id() as usize)
            .copied()
            .unwrap_or(false)
    }

    fn public_city_rates_player_fast_key(&self, other: usize) -> u64 {
        let mut h = StampMix::new(0x7066_6b65_7931);
        h.usize(other);
        h.u64(self.players.seat_epoch(other).unwrap_or(u64::MAX));
        let player = &self.players[other];
        if player.counters.has_yield_rules() {
            if let Some(&until) = player.counters.get("warlords_throne_until") {
                h.bool(until >= self.turn as i64);
            }
            if player.counters.has_leader_war() {
                h.bool(self.leader_war_turns(other).is_some());
            }
        }
        if !player.governor_roster.is_empty() {
            for (&gname, state) in &player.governor_roster {
                h.u64(u64::from(gname.id()));
                h.bool(self.turn >= state.disabled_until);
                h.u64(
                    self.established_roster_governor(other, gname, state)
                        .map_or(u64::MAX, u64::from),
                );
            }
        }
        if !player.alliances.is_empty() {
            for (&partner, alliance) in &player.alliances {
                let active = alliance.ends > self.turn;
                h.usize(partner);
                h.bool(active);
                if active {
                    h.u64(self.players.seat_epoch(partner).unwrap_or(u64::MAX));
                }
            }
        }
        h.finish()
    }

    #[inline(never)]
    fn public_city_rates_player_stamp(&self, other: usize) -> (u64, u64) {
        let mut h = StampMix::new(0x7073_7461_6d70);
        let player = &self.players[other];
        h.bytes(player.civ.as_bytes());
        h.bool(player.alive);
        h.bool(player.is_minor);
        h.bool(player.is_barbarian);
        h.bool(player.is_free_city);
        let tf_table = TerrainFlagsTable::get(&self.rules);
        let tech_yields = &tf_table.tech_affects_yields;
        let civic_yields = &tf_table.civic_affects_yields;
        h.usize(self.player_era(other));
        for &t in &player.techs {
            if tech_yields.get(t.id() as usize).copied().unwrap_or(false) {
                h.u64(u64::from(t.id()));
            }
        }
        h.u64(0xdead_0011);
        for &c in &player.civics {
            if civic_yields.get(c.id() as usize).copied().unwrap_or(false) {
                h.u64(u64::from(c.id()));
            }
        }
        h.u64(0xdead_0012);
        self.hash_player_gov_and_policies(&mut h, other);
        h.bytes(player.age.as_bytes());
        h.usize(player.dedications.len());
        for d in &player.dedications {
            h.bytes(d.as_bytes());
        }
        if let Some(pan) = player.pantheon.as_deref() {
            h.bytes(pan.as_bytes());
        } else {
            h.u64(0);
        }
        if let Some(soc) = player.secret_society.as_deref() {
            h.bytes(soc.as_bytes());
        } else {
            h.u64(0);
        }
        h.usize(player.envoys.len());
        for &(m, cnt) in &player.envoys {
            h.usize(m);
            h.u64(cnt as u64);
        }
        if player.mass_driver_site.is_some()
            || player.mass_driver_ore.is_some()
            || player.mass_driver_shots != 0
        {
            if let Some(pos) = player.mass_driver_site {
                h.pos(pos);
            } else {
                h.u64(u64::MAX);
            }
            h.u64(
                player
                    .mass_driver_ore
                    .map_or(u64::MAX, |n| u64::from(n.id())),
            );
            h.u64(player.mass_driver_shots as u64);
        }
        h.u64(0xdead_0005);
        h.u64(self.war_weariness_stamp(other));
        h.u64(player.bankruptcy_amenity_penalty as u64);
        h.u64(player.citizen_food_bias.to_bits());
        // Keep `city_directives.len()` in the shared stamp so `own_settings_stamp`
        // (which folds `city_directives.len()`) stays invariant across partial hits,
        // while per-city directive/lock/focus payloads live in per-city `city_sig`.
        h.usize(player.city_directives.len());
        let mut pch = StampMix::new(0x7063_7365_3031);
        pch.usize(player.city_directives.len());
        for (&cid, dir) in &player.city_directives {
            pch.u64(u64::from(cid));
            pch.u64(dir.emphasis.food.to_bits());
            pch.u64(dir.emphasis.production.to_bits());
            pch.u64(dir.emphasis.gold.to_bits());
            pch.u64(dir.emphasis.science.to_bits());
            pch.u64(dir.emphasis.culture.to_bits());
            pch.u64(dir.emphasis.faith.to_bits());
            pch.bytes(dir.role.as_str().as_bytes());
            pch.u64(dir.pressure.to_bits());
            pch.bool(dir.halt_growth);
        }
        pch.usize(player.citizen_locks.len());
        for (&cid, locks) in &player.citizen_locks {
            pch.u64(u64::from(cid));
            pch.usize(locks.len());
            for &pos in locks {
                pch.pos(pos);
            }
        }
        pch.usize(player.specialist_locks.len());
        for (&cid, locks) in &player.specialist_locks {
            pch.u64(u64::from(cid));
            pch.usize(locks.len());
            for (dist, &cnt) in locks {
                pch.bytes(dist.as_bytes());
                pch.usize(cnt);
            }
        }
        pch.usize(player.citizen_focus.len());
        for (&cid, focus) in &player.citizen_focus {
            pch.u64(u64::from(cid));
            pch.u64(focus.food.to_bits());
            pch.u64(focus.production.to_bits());
            pch.u64(focus.gold.to_bits());
            pch.u64(focus.science.to_bits());
            pch.u64(focus.culture.to_bits());
            pch.u64(focus.faith.to_bits());
        }
        pch.usize(player.city_power.len());
        for (&cid, &pwr) in &player.city_power {
            pch.u64(u64::from(cid));
            pch.u64(pwr.to_bits());
        }
        h.usize(player.great_people.len().min(15));
        h.usize(player.gp_claimed.len());
        for (kind, &cnt) in &player.gp_claimed {
            h.bytes(kind.as_bytes());
            h.u64(cnt as u64);
        }
        h.usize(player.great_work_pieces.len());
        for piece in &player.great_work_pieces {
            h.bytes(piece.kind.as_bytes());
            h.usize(piece.era);
            h.bytes(piece.creator.as_bytes());
            h.usize(piece.object.map_or(0, |object| object.id() as usize + 1));
            h.usize(piece.in_art_museum.map_or(0, |held| 1 + usize::from(held)));
            h.bool(piece.doubles_tourism);
        }
        if player.counters.has_yield_rules() {
            if let Some(&until) = player.counters.get("warlords_throne_until") {
                h.u64(0x1001);
                h.bool(until >= self.turn as i64);
            }
            if player.counters.has_leader_war() {
                h.u64(0x100a);
                h.bool(self.leader_war_turns(player.id).is_some());
            }
            for (tag, key) in [
                (0x1002u64, "great_person:library_science"),
                (0x1003, "great_person:university_science"),
                (0x1004, "great_person:research_lab_science"),
                (0x1005, "great_person:workshop_culture"),
                (0x1006, "great_person:strategic_destination_trade_gold"),
                (0x1007, "emergency_city_state_route_gold"),
                (0x1008, "great_person:factory_production"),
            ] {
                if let Some(&v) = player.counters.get(key) {
                    h.u64(tag);
                    h.u64(v as u64);
                }
            }
            if player.counters.has_great_work_rules() {
                player
                    .counters
                    .for_each_rule_in_range("great_work:", "great_work;", |k, v| {
                        h.bytes(k.as_bytes());
                        h.u64(v as u64);
                    });
            }
            if player.counters.has_trading_post_rules() {
                player.counters.for_each_rule_in_range(
                    "trading_post_city:",
                    "trading_post_city;",
                    |k, v| {
                        h.bytes(k.as_bytes());
                        h.u64(v as u64);
                    },
                );
            }
        }
        h.u64(0xdead_0007);

        h.usize(player.governors.len());
        for &cid in &player.governors {
            h.u64(u64::from(cid));
        }
        h.usize(player.governor_roster.len());
        for (&gname, state) in &player.governor_roster {
            h.u64(u64::from(gname.id()));
            h.u64(state.city.map_or(u64::MAX, u64::from));
            h.bool(self.turn >= state.disabled_until);
            h.u64(
                self.established_roster_governor(other, gname, state)
                    .map_or(u64::MAX, u64::from),
            );
            h.usize(state.promotions.len());
            for promo in &state.promotions {
                h.bytes(promo.as_bytes());
            }
        }
        h.usize(player.alliances.len());
        for (&partner, alliance) in &player.alliances {
            h.usize(partner);
            h.bytes(alliance.kind.as_bytes());
            let active = alliance.ends > self.turn;
            h.bool(active);
            h.u64(alliance.level as i64 as u64);
            if active {
                if let Some(rel) = self.players[partner].religion.as_deref() {
                    h.bytes(rel.as_bytes());
                } else {
                    h.u64(0);
                }
                self.hash_player_gov_and_policies(&mut h, partner);
            }
        }
        (h.finish(), pch.finish())
    }

    #[inline(never)]
    fn public_city_rates_cities_stamp(
        &self,
        other: usize,
        ctx: &ViewRatesContext,
        need_follower_counts: bool,
        need_garrison: bool,
        out_city_sigs: &mut Vec<(u32, u64)>,
    ) -> (u64, u64) {
        let mut shared_h = StampMix::new(0x6369_7479_3031);
        let mut full_fold = StampMix::new(0x6c6f_6361_3031);
        let settler_name = ViewNames::get().settler;
        let tf_table = TerrainFlagsTable::get(&self.rules);
        let reg_bldg = &tf_table.building_is_regional_candidate;
        let reg_power = &tf_table.building_is_regional_power;
        let unit_is_military = &tf_table.unit_is_military;
        let has_any_routes = !ctx.city_routes_stamp.is_empty();
        let owner_player = &self.players[other];
        let has_directives = !owner_player.city_directives.is_empty();
        let has_cit_locks = !owner_player.citizen_locks.is_empty();
        let has_spec_locks = !owner_player.specialist_locks.is_empty();
        let has_cit_focus = !owner_player.citizen_focus.is_empty();
        let has_city_power = !owner_player.city_power.is_empty();
        // India's cities follow every religion with a follower, not only the
        // majority: an Amenity from each, and each one's follower belief.
        let reads_every_faith = self.gains_every_follower_belief(other);
        let cache = self.query_memo.public_city_rates.borrow();
        out_city_sigs.clear();
        self.cities.with_ids_for_owner(other, |cids| {
            shared_h.usize(cids.len());
            out_city_sigs.reserve(cids.len());
            for &cid in cids {
                let c = &self.cities[&cid];
                // Cross-city state that can affect sibling cities of `other`
                // (excluding luxury allocations, which are resolved per-city
                // from `luxury_amenity_allocations` on partial hits).
                shared_h.u64(u64::from(c.id));
                shared_h.pos(c.pos);
                shared_h.bool(c.is_capital);
                shared_h.usize(c.original_owner);
                let mut any_reg = false;
                let mut any_reg_power = false;
                for &b in &c.buildings {
                    if reg_bldg.get(b.id() as usize).copied().unwrap_or(false) {
                        shared_h.u64(u64::from(b.id()));
                        shared_h.bool(c.pillaged_buildings.contains(&b));
                        any_reg = true;
                        if !any_reg_power
                            && reg_power.get(b.id() as usize).copied().unwrap_or(false)
                        {
                            any_reg_power = true;
                        }
                    }
                }
                if any_reg_power {
                    shared_h.bool(self.city_is_powered(c));
                }
                if any_reg {
                    shared_h.u64(c.keepsakes.stamp());
                }
                if any_reg {
                    shared_h.usize(c.districts.len());
                    for &(d, ref positions) in &c.districts.0 {
                        for &dpos in positions {
                            shared_h.u64(u64::from(d.id()));
                            shared_h.pos(dpos);
                        }
                    }
                }
                if !c.wonders.is_empty() {
                    shared_h.usize(c.wonders.len());
                    for (&w, &wpos) in &c.wonders {
                        shared_h.u64(u64::from(w.id()));
                        shared_h.pos(wpos);
                    }
                } else {
                    shared_h.u64(0);
                }
                for ruin in &c.ruined {
                    shared_h.u64((1u64 << 63) ^ u64::from(ruin.id()));
                }

                // Complete per-city signature: everything local to `cid` plus
                // its per-city tile epoch, garrison flag, and touching routes.
                let mut ch = StampMix::new(0x636c_6f63_3031);
                ch.u64(u64::from(c.id));
                ch.pos(c.pos);
                ch.u64(c.pop as i64 as u64);
                ch.u64(c.occupied_from.map_or(u64::MAX, |o| o as u64));
                ch.u64(c.captured_from.map_or(u64::MAX, |o| o as u64));
                ch.bool(c.is_capital);
                ch.usize(c.original_owner);
                ch.usize(c.owned_tiles.len());
                ch.bool(c.encampment_pillaged);
                ch.bool(c.center_pillaged);
                ch.u64(cache.city_tile_epoch.get(&cid).copied().unwrap_or(0));

                ch.usize(c.buildings.len());
                for &b in &c.buildings {
                    ch.u64(u64::from(b.id()));
                }
                ch.usize(c.pillaged_buildings.len());
                for &b in &c.pillaged_buildings {
                    ch.u64(u64::from(b.id()));
                }
                for ruin in &c.ruined {
                    ch.u64((1u64 << 63) ^ u64::from(ruin.id()));
                }
                ch.usize(c.districts.len());
                for &(d, ref positions) in &c.districts.0 {
                    for &dpos in positions {
                        ch.u64(u64::from(d.id()));
                        ch.pos(dpos);
                    }
                }
                ch.usize(c.wonders.len());
                for (&w, &wpos) in &c.wonders {
                    ch.u64(u64::from(w.id()));
                    ch.pos(wpos);
                }
                ch.usize(c.products.len());
                for prod in &c.products {
                    ch.bytes(prod.as_bytes());
                }
                if need_follower_counts {
                    ch.u64(c.atheist_pressure.to_bits());
                    ch.usize(c.pressure.len());
                    for (rel, amt) in &c.pressure {
                        ch.bytes(rel.as_bytes());
                        ch.u64(amt.to_bits());
                    }
                } else if let Some(rel) = self.city_religion(c) {
                    ch.bytes(rel.as_bytes());
                } else {
                    ch.u64(0);
                }
                if reads_every_faith {
                    for religion in self.religions_followed_in(c) {
                        ch.bytes(religion.as_bytes());
                    }
                }
                if matches!(c.queue.first(), Some(Item::Unit { unit }) if *unit == settler_name) {
                    ch.u64(c.food.to_bits());
                }
                ch.u64(Self::loyalty_yield_mult(c.loyalty).to_bits());
                ch.bool(c.loyalty >= 100.0 - f64::EPSILON);
                ch.u64(u64::from(c.reactor_age));
                ch.u64(c.great_person_foreign_route_gold.to_bits());
                ch.u64(c.keepsakes.stamp());
                ch.usize(c.building_eras.len());
                for (&b, &era) in &c.building_eras {
                    ch.u64(u64::from(b.id()));
                    ch.usize(era);
                }
                match c.queue.first() {
                    None => ch.u64(0),
                    Some(Item::Formation { unit, formation }) => {
                        ch.u64(1);
                        ch.u64(u64::from(unit.id()));
                        ch.u64(u64::from(*formation));
                    }
                    Some(Item::Unit { unit }) => {
                        ch.u64(2);
                        ch.u64(u64::from(unit.id()));
                    }
                    Some(Item::Building { building }) => {
                        ch.u64(3);
                        ch.u64(u64::from(building.id()));
                    }
                    Some(Item::District { district, pos }) => {
                        ch.u64(4);
                        ch.u64(u64::from(district.id()));
                        ch.pos(*pos);
                    }
                    Some(Item::Wonder { wonder, pos }) => {
                        ch.u64(5);
                        ch.u64(u64::from(wonder.id()));
                        ch.pos(*pos);
                    }
                    Some(Item::Repair { repair, pos }) => {
                        ch.u64(6);
                        ch.u64(u64::from(repair.id()));
                        ch.pos(*pos);
                    }
                    Some(Item::Project { project }) => {
                        ch.u64(7);
                        ch.u64(u64::from(project.id()));
                    }
                    Some(Item::Product { product }) => {
                        ch.u64(8);
                        ch.u64(u64::from(product.id()));
                    }
                }
                if need_garrison {
                    let occupants = self
                        .map
                        .tiles
                        .index_of(c.pos)
                        .map(|idx| self.occ.get_index(idx))
                        .unwrap_or(&[]);
                    let has_garrison = occupants.iter().any(|id| {
                        let u = &self.units[id];
                        u.owner == other
                            && unit_is_military
                                .get(u.kind.id() as usize)
                                .copied()
                                .unwrap_or(false)
                    });
                    ch.bool(has_garrison);
                }
                if has_any_routes {
                    if let Some(rs) = ctx.city_routes_stamp.get(&cid) {
                        ch.u64(rs.finish());
                    }
                }
                if has_directives {
                    if let Some(dir) = owner_player.city_directives.get(&cid) {
                        ch.u64(0x101);
                        ch.u64(dir.emphasis.food.to_bits());
                        ch.u64(dir.emphasis.production.to_bits());
                        ch.u64(dir.emphasis.gold.to_bits());
                        ch.u64(dir.emphasis.science.to_bits());
                        ch.u64(dir.emphasis.culture.to_bits());
                        ch.u64(dir.emphasis.faith.to_bits());
                        ch.bytes(dir.role.as_str().as_bytes());
                        ch.u64(dir.pressure.to_bits());
                        ch.bool(dir.halt_growth);
                    }
                }
                if has_cit_locks {
                    if let Some(locks) = owner_player.citizen_locks.get(&cid) {
                        ch.u64(0x102);
                        ch.usize(locks.len());
                        for &pos in locks {
                            ch.pos(pos);
                        }
                    }
                }
                if has_spec_locks {
                    if let Some(locks) = owner_player.specialist_locks.get(&cid) {
                        ch.u64(0x103);
                        ch.usize(locks.len());
                        for (dist, &cnt) in locks {
                            ch.bytes(dist.as_bytes());
                            ch.usize(cnt);
                        }
                    }
                }
                if has_cit_focus {
                    if let Some(focus) = owner_player.citizen_focus.get(&cid) {
                        ch.u64(0x104);
                        ch.u64(focus.food.to_bits());
                        ch.u64(focus.production.to_bits());
                        ch.u64(focus.gold.to_bits());
                        ch.u64(focus.science.to_bits());
                        ch.u64(focus.culture.to_bits());
                        ch.u64(focus.faith.to_bits());
                    }
                }
                if has_city_power {
                    if let Some(&pwr) = owner_player.city_power.get(&cid) {
                        ch.u64(0x105);
                        ch.u64(pwr.to_bits());
                    }
                }
                let csig = ch.finish();
                out_city_sigs.push((cid, csig));
                full_fold.u64(csig);
            }
        });
        let shared_cities_stamp = shared_h.finish();
        let mut full_h = StampMix::new(shared_cities_stamp);
        full_h.u64(full_fold.finish());
        (shared_cities_stamp, full_h.finish())
    }

    #[inline]
    fn hash_yields(y: crate::rules::Yields) -> u64 {
        let mut h = StampMix::new(0x6861_6e64_3031);
        h.u64(y.food.to_bits());
        h.u64(y.production.to_bits());
        h.u64(y.gold.to_bits());
        h.u64(y.science.to_bits());
        h.u64(y.culture.to_bits());
        h.u64(y.faith.to_bits());
        h.finish()
    }

    #[allow(clippy::too_many_arguments)]
    fn combine_owner_rates_stamp(
        &self,
        other: usize,
        ctx: &ViewRatesContext,
        global_tile_epoch: u64,
        owner_shared_tile_epoch: u64,
        owner_tile_epoch: u64,
        player_stamp: u64,
        shared_cities_stamp: u64,
        cities_stamp: u64,
    ) -> (u64, u64) {
        let mut h = StampMix::new(ctx.global_stamp);
        h.usize(other);
        h.u64(global_tile_epoch);
        h.u64(owner_shared_tile_epoch);
        let handicap_hash = if !self.seat_cheat_levels.is_empty() {
            Self::hash_yields(self.handicap_yield_pct(other))
        } else if !self.takes_handicap(other) || self.is_human_seat(other) {
            0u64
        } else {
            match ctx.default_ai_handicap_hash.get() {
                Some(cached) => cached,
                None => {
                    let computed = Self::hash_yields(self.handicap_yield_pct(other));
                    ctx.default_ai_handicap_hash.set(Some(computed));
                    computed
                }
            }
        };
        h.u64(handicap_hash);
        let suzerain = ctx.suzerain_of_minor[other];
        h.u64(suzerain.map_or(u64::MAX, |s| s as u64));
        let at_war_any = ctx.at_war_any[other] || suzerain.is_some_and(|s| ctx.at_war_any[s]);
        h.bool(at_war_any);
        h.u64(ctx.at_war_stamp[other].finish());
        if let Some(s) = suzerain {
            h.u64(ctx.at_war_stamp[s].finish());
        }
        h.u64(ctx.suzerained_stamp[other].finish());
        h.u64(ctx.deals_stamp[other].finish());
        h.u64(player_stamp);
        let mut shared_h = h;
        shared_h.u64(shared_cities_stamp);
        h.u64(owner_tile_epoch);
        h.u64(ctx.routes_stamp[other].finish());
        h.u64(cities_stamp);
        let full = h.finish();
        let shared = if self.game_mode("monopolies") {
            full
        } else {
            shared_h.finish()
        };
        (shared, full)
    }

    fn resolve_owner_rates_stamp(
        &self,
        other: usize,
        ctx: &ViewRatesContext,
        out_city_sigs: &mut Vec<(u32, u64)>,
    ) -> (OwnerRatesStamp, bool, bool) {
        let player_fast_key = self.public_city_rates_player_fast_key(other);
        let need_follower_counts = ctx.need_follower_counts(self, other);
        let owner_city_gen = self.cities.owner_generation(other);
        let (prev, global_tile_epoch, owner_shared_tile_epoch, owner_tile_epoch) = {
            let cache = self.query_memo.public_city_rates.borrow();
            (
                cache
                    .entries
                    .get(other)
                    .and_then(Option::as_ref)
                    .map(|e| e.stamps),
                cache.global_tile_epoch,
                cache
                    .owner_shared_tile_epoch
                    .get(other)
                    .copied()
                    .unwrap_or(0),
                cache.owner_tile_epoch.get(other).copied().unwrap_or(0),
            )
        };
        let player_unchanged = prev.is_some_and(|p| p.player_fast_key == player_fast_key);
        let need_garrison = if player_unchanged {
            prev.unwrap().need_garrison
        } else {
            let owner = &self.players[other];
            !owner.attached_modifiers.is_empty()
                || (owner.anarchy_turns == 0 && !owner.policies.is_empty() && {
                    let garrison_pol =
                        &TerrainFlagsTable::get(&self.rules).policy_has_garrison_amenity;
                    owner
                        .policies
                        .iter()
                        .any(|p| garrison_pol.get(p.id() as usize).copied().unwrap_or(false))
                })
        };
        let (player_stamp, per_city_player_stamp) = if player_unchanged {
            let p = prev.unwrap();
            (p.player_stamp, p.per_city_player_stamp)
        } else {
            self.public_city_rates_player_stamp(other)
        };
        let mut cgk = StampMix::new(0x6367_6b31);
        cgk.u64(owner_city_gen);
        cgk.bool(need_follower_counts);
        cgk.bool(need_garrison);
        cgk.u64(owner_tile_epoch);
        cgk.u64(per_city_player_stamp);
        cgk.u64(ctx.routes_stamp[other].finish());
        if need_garrison {
            cgk.u64(self.units.sight_epoch());
        }
        let cities_gen_key = cgk.finish();
        let (shared_cities_stamp, cities_stamp) = match prev {
            Some(p) if p.cities_gen_key == cities_gen_key => {
                out_city_sigs.clear();
                (p.shared_cities_stamp, p.cities_stamp)
            }
            _ => self.public_city_rates_cities_stamp(
                other,
                ctx,
                need_follower_counts,
                need_garrison,
                out_city_sigs,
            ),
        };
        let (shared_empire_stamp, stamp) = self.combine_owner_rates_stamp(
            other,
            ctx,
            global_tile_epoch,
            owner_shared_tile_epoch,
            owner_tile_epoch,
            player_stamp,
            shared_cities_stamp,
            cities_stamp,
        );
        let resolved = OwnerRatesStamp {
            stamp,
            shared_empire_stamp,
            player_fast_key,
            player_stamp,
            per_city_player_stamp,
            need_garrison,
            cities_gen_key,
            shared_cities_stamp,
            cities_stamp,
        };
        let full_hit = prev.is_some_and(|p| p.stamp == stamp);
        let shared_hit =
            !full_hit && prev.is_some_and(|p| p.shared_empire_stamp == shared_empire_stamp);
        if full_hit {
            let prev = prev.unwrap();
            if prev.player_fast_key != player_fast_key || prev.cities_gen_key != cities_gen_key {
                let mut cache_guard = self.query_memo.public_city_rates.borrow_mut();
                let cache = &mut *cache_guard;
                if let Some(Some(entry)) = cache.entries.get_mut(other) {
                    entry.stamps = resolved;
                }
            }
        }
        (resolved, full_hit, shared_hit)
    }

    #[inline]
    fn credit_kept_yield_reuses(&self, owner: usize, city_ids: impl Iterator<Item = u32>) {
        if !self.query_memo.keeps_rival_yields.get() {
            return;
        }
        if let Some(held) = self.kept_derivations_for(owner) {
            let yields = &held.borrow().yields;
            if !yields.is_empty() {
                let mut hits = 0u64;
                for cid in city_ids {
                    if yields.contains_key(&cid) {
                        hits += 1;
                    }
                }
                if hits > 0 {
                    self.query_memo
                        .rival_yields_reused
                        .set(self.query_memo.rival_yields_reused.get() + hits);
                }
            }
        }
    }

    #[inline(never)]
    fn preseed_own_city_cache(&self, pid: usize, stamp: u64) -> bool {
        let cached = {
            let cache = self.query_memo.public_city_rates.borrow();
            cache
                .entries
                .get(pid)
                .and_then(Option::as_ref)
                .filter(|entry| entry.stamps.stamp == stamp && entry.amenities.is_some())
                .map(|entry| {
                    let yields: Vec<(u32, crate::rules::Yields)> = entry
                        .per_city
                        .iter()
                        .map(|&(cid, _, _, y)| (cid, y))
                        .collect();
                    (yields, entry.amenities.clone().unwrap())
                })
        };
        let Some((city_yields, (local_amenities, lux_alloc))) = cached else {
            return false;
        };
        if public_rate_audit_enabled() {
            let fresh_lux = self.luxury_amenity_allocations_uncached(pid);
            assert_eq!(
                lux_alloc, fresh_lux,
                "CIVVIS_PUBLIC_RATE_AUDIT own lux_alloc mismatch on turn {} for seat {}",
                self.turn, pid
            );
            for &(cid, local_am) in &local_amenities {
                let fresh_am = self.city_local_amenities_uncached(&self.cities[&cid]);
                assert_eq!(
                    local_am, fresh_am,
                    "CIVVIS_PUBLIC_RATE_AUDIT own local_amenities mismatch on turn {} city {}",
                    self.turn, cid
                );
            }
            for &(cid, y) in &city_yields {
                let fresh_y = self.city_yields_uncached(cid);
                assert_eq!(
                    (
                        y.food.to_bits(),
                        y.production.to_bits(),
                        y.gold.to_bits(),
                        y.science.to_bits(),
                        y.culture.to_bits(),
                        y.faith.to_bits(),
                    ),
                    (
                        fresh_y.food.to_bits(),
                        fresh_y.production.to_bits(),
                        fresh_y.gold.to_bits(),
                        fresh_y.science.to_bits(),
                        fresh_y.culture.to_bits(),
                        fresh_y.faith.to_bits(),
                    ),
                    "CIVVIS_PUBLIC_RATE_AUDIT own city_yields mismatch on turn {} city {}",
                    self.turn,
                    cid
                );
            }
        }
        if let Some(map) = self.query_memo.yields.borrow_mut().as_mut() {
            for &(cid, y) in &city_yields {
                map.insert(cid, y);
            }
        }
        self.credit_kept_yield_reuses(pid, city_yields.iter().map(|&(cid, _)| cid));
        if let Some(map) = self.query_memo.amenities.borrow_mut().as_mut() {
            for &(cid, am) in &local_amenities {
                map.insert(cid, am);
            }
        }
        if let Some(map) = self.query_memo.lux_alloc.borrow_mut().as_mut() {
            map.insert(pid, lux_alloc);
        }
        true
    }

    #[inline(never)]
    fn preseed_own_city_cache_partial(
        &self,
        pid: usize,
        shared_empire_stamp: u64,
        city_sigs: &[(u32, u64)],
    ) -> Option<BTreeMap<u32, i64>> {
        if city_sigs.is_empty() {
            return None;
        }
        let has_matching_entry = {
            let cache = self.query_memo.public_city_rates.borrow();
            cache
                .entries
                .get(pid)
                .and_then(Option::as_ref)
                .is_some_and(|entry| {
                    entry.stamps.shared_empire_stamp == shared_empire_stamp
                        && entry.per_city.len() == city_sigs.len()
                        && entry
                            .per_city
                            .iter()
                            .zip(city_sigs)
                            .all(|(a, b)| a.0 == b.0)
                })
        };
        if !has_matching_entry {
            return None;
        }
        let lux_alloc = crate::game::remembered(&self.query_memo.lux_alloc, pid, || {
            self.luxury_amenity_allocations_uncached(pid)
        });
        let unchanged = {
            let cache = self.query_memo.public_city_rates.borrow();
            cache
                .entries
                .get(pid)
                .and_then(Option::as_ref)
                .filter(|entry| {
                    entry.stamps.shared_empire_stamp == shared_empire_stamp
                        && entry.per_city.len() == city_sigs.len()
                })
                .map(|entry| {
                    let prev_locals = entry.amenities.as_ref().map(|(l, _)| l.as_slice());
                    let mut out_y = Vec::with_capacity(city_sigs.len());
                    let mut out_am = Vec::new();
                    for (i, &(cid, csig)) in city_sigs.iter().enumerate() {
                        let cur_lux = lux_alloc.get(&cid).copied().unwrap_or(0);
                        let prev = entry.per_city[i];
                        if prev.0 == cid && prev.1 == csig && prev.2 == cur_lux {
                            out_y.push((cid, prev.3));
                            if let Some(locals) = prev_locals {
                                if let Some(&(lcid, lam)) = locals.get(i) {
                                    if lcid == cid {
                                        out_am.push((cid, lam));
                                    }
                                }
                            }
                        }
                    }
                    (out_y, out_am)
                })
        };
        if let Some((unchanged_yields, unchanged_amenities)) = unchanged {
            if let Some(map) = self.query_memo.yields.borrow_mut().as_mut() {
                for &(cid, y) in &unchanged_yields {
                    map.insert(cid, y);
                }
            }
            if !unchanged_amenities.is_empty() {
                if let Some(map) = self.query_memo.amenities.borrow_mut().as_mut() {
                    for &(cid, am) in &unchanged_amenities {
                        map.insert(cid, am);
                    }
                }
            }
            self.credit_kept_yield_reuses(pid, unchanged_yields.iter().map(|&(cid, _)| cid));
        }
        Some(lux_alloc)
    }

    fn capture_memo_amenities(&self, owner: usize, cids: &[u32]) -> Option<CachedAmenitySnapshot> {
        let lux_alloc = self
            .query_memo
            .lux_alloc
            .borrow()
            .as_ref()
            .and_then(|m| m.get(&owner).cloned())?;
        let am_borrow = self.query_memo.amenities.borrow();
        let am_map = am_borrow.as_ref()?;
        let mut locals = Vec::with_capacity(cids.len());
        for &cid in cids {
            let &val = am_map.get(&cid)?;
            locals.push((cid, val));
        }
        Some((locals, lux_alloc))
    }

    #[allow(clippy::too_many_arguments)]
    fn store_own_city_cache(
        &self,
        pid: usize,
        stamps: OwnerRatesStamp,
        city_sigs: &[(u32, u64)],
        lux_opt: Option<&BTreeMap<u32, i64>>,
        own_cities: &[u32],
        own_yields: &[crate::rules::Yields],
    ) {
        let amenities = self.capture_memo_amenities(pid, own_cities);
        let lux_ref = lux_opt.or_else(|| amenities.as_ref().map(|(_, l)| l));
        let per_city: Vec<PerCityYieldRecord> = own_cities
            .iter()
            .copied()
            .zip(own_yields.iter().copied())
            .enumerate()
            .map(|(i, (cid, y))| {
                let csig = city_sigs
                    .get(i)
                    .filter(|&&(id, _)| id == cid)
                    .map_or(0, |&(_, s)| s);
                let lux = lux_ref.and_then(|m| m.get(&cid).copied()).unwrap_or(0);
                (cid, csig, lux, y)
            })
            .collect();
        let mut cache_guard = self.query_memo.public_city_rates.borrow_mut();
        let cache = &mut *cache_guard;
        if cache.entries.len() <= pid {
            cache.entries.resize_with(pid + 1, || None);
        }
        cache.entries[pid] = Some(PublicCityRatesEntry {
            stamps,
            per_city,
            amenities,
        });
    }

    fn public_science_and_culture_cached(
        &self,
        other: usize,
        ctx: &ViewRatesContext,
    ) -> (f64, f64) {
        if self.cities.with_ids_for_owner(other, <[u32]>::is_empty) {
            let extras = self.player_yield_extras_inner(other, false);
            return (extras.science, extras.culture);
        }
        let mut city_sigs: Vec<(u32, u64)> = Vec::new();
        let (stamps, full_hit, shared_hit) =
            self.resolve_owner_rates_stamp(other, ctx, &mut city_sigs);
        if full_hit {
            let cached = {
                let cache = self.query_memo.public_city_rates.borrow();
                cache
                    .entries
                    .get(other)
                    .and_then(Option::as_ref)
                    .filter(|entry| entry.stamps.stamp == stamps.stamp)
                    .map(|entry| {
                        let extras = self.player_yield_extras_inner(other, false);
                        let (mut science, mut culture) = (extras.science, extras.culture);
                        for &(_, _, _, y) in &entry.per_city {
                            science += y.science;
                            culture += y.culture;
                        }
                        self.credit_kept_yield_reuses(
                            other,
                            entry.per_city.iter().map(|&(cid, _, _, _)| cid),
                        );
                        (science, culture)
                    })
            };
            if let Some(cached) = cached {
                if public_rate_audit_enabled() {
                    let fresh = self.public_science_and_culture(other);
                    assert_eq!(
                        (cached.0.to_bits(), cached.1.to_bits()),
                        (fresh.0.to_bits(), fresh.1.to_bits()),
                        "CIVVIS_PUBLIC_RATE_AUDIT mismatch on turn {} for owner {}: cached={:?} fresh={:?}",
                        self.turn,
                        other,
                        cached,
                        fresh,
                    );
                }
                return cached;
            }
        }
        // Per-city partial hit: shared empire state matches; compute luxury
        // allocations once and recompute `city_yields` only for cities whose
        // per-city signature or luxury allotment changed.
        if shared_hit && !city_sigs.is_empty() && !self.game_mode("monopolies") {
            let has_match = {
                let cache = self.query_memo.public_city_rates.borrow();
                cache
                    .entries
                    .get(other)
                    .and_then(Option::as_ref)
                    .is_some_and(|entry| {
                        entry.stamps.shared_empire_stamp == stamps.shared_empire_stamp
                            && entry.per_city.len() == city_sigs.len()
                            && entry
                                .per_city
                                .iter()
                                .zip(&city_sigs)
                                .all(|(a, b)| a.0 == b.0)
                    })
            };
            if has_match {
                let lux_alloc = crate::game::remembered(&self.query_memo.lux_alloc, other, || {
                    self.luxury_amenity_allocations_uncached(other)
                });
                let slots = {
                    let cache = self.query_memo.public_city_rates.borrow();
                    cache
                        .entries
                        .get(other)
                        .and_then(Option::as_ref)
                        .filter(|entry| {
                            entry.stamps.shared_empire_stamp == stamps.shared_empire_stamp
                                && entry.per_city.len() == city_sigs.len()
                        })
                        .map(|entry| {
                            let prev_locals = entry.amenities.as_ref().map(|(l, _)| l.as_slice());
                            let mut kept_am = Vec::new();
                            let slots: Vec<PartialCitySlot> = city_sigs
                                .iter()
                                .enumerate()
                                .map(|(i, &(cid, csig))| {
                                    let cur_lux = lux_alloc.get(&cid).copied().unwrap_or(0);
                                    let prev = entry.per_city[i];
                                    if prev.0 == cid && prev.1 == csig && prev.2 == cur_lux {
                                        if let Some(locals) = prev_locals {
                                            if let Some(&(lcid, lam)) = locals.get(i) {
                                                if lcid == cid {
                                                    kept_am.push((cid, lam));
                                                }
                                            }
                                        }
                                        (cid, csig, cur_lux, Some(prev.3))
                                    } else {
                                        (cid, csig, cur_lux, None)
                                    }
                                })
                                .collect();
                            (slots, kept_am)
                        })
                };
                if let Some((slots, kept_am)) = slots {
                    if !kept_am.is_empty() {
                        if let Some(map) = self.query_memo.amenities.borrow_mut().as_mut() {
                            for &(cid, am) in &kept_am {
                                map.insert(cid, am);
                            }
                        }
                    }
                    self.credit_kept_yield_reuses(
                        other,
                        slots.iter().filter_map(|&(cid, _, _, y)| y.map(|_| cid)),
                    );
                    let per_city: Vec<PerCityYieldRecord> = slots
                        .into_iter()
                        .map(|(cid, csig, cur_lux, cached_y)| {
                            (
                                cid,
                                csig,
                                cur_lux,
                                cached_y.unwrap_or_else(|| self.city_yields(cid)),
                            )
                        })
                        .collect();
                    let extras = self.player_yield_extras_inner(other, false);
                    let (mut science, mut culture) = (extras.science, extras.culture);
                    for &(_, _, _, y) in &per_city {
                        science += y.science;
                        culture += y.culture;
                    }
                    let cids: Vec<u32> = per_city.iter().map(|&(cid, _, _, _)| cid).collect();
                    let amenities = self.capture_memo_amenities(other, &cids);
                    let mut cache_guard = self.query_memo.public_city_rates.borrow_mut();
                    let cache = &mut *cache_guard;
                    if cache.entries.len() <= other {
                        cache.entries.resize_with(other + 1, || None);
                    }
                    cache.entries[other] = Some(PublicCityRatesEntry {
                        stamps,
                        per_city,
                        amenities,
                    });
                    if public_rate_audit_enabled() {
                        let fresh = self.public_science_and_culture(other);
                        assert_eq!(
                            (science.to_bits(), culture.to_bits()),
                            (fresh.0.to_bits(), fresh.1.to_bits()),
                            "CIVVIS_PUBLIC_RATE_AUDIT partial mismatch on turn {} for owner {}: got=({}, {}) fresh={:?}",
                            self.turn,
                            other,
                            science,
                            culture,
                            fresh,
                        );
                    }
                    return (science, culture);
                }
            }
        }
        if city_sigs.is_empty() {
            let existing = {
                let cache = self.query_memo.public_city_rates.borrow();
                cache
                    .entries
                    .get(other)
                    .and_then(Option::as_ref)
                    .filter(|e| e.stamps.cities_gen_key == stamps.cities_gen_key)
                    .map(|e| {
                        e.per_city
                            .iter()
                            .map(|&(cid, sig, _, _)| (cid, sig))
                            .collect()
                    })
            };
            if let Some(sigs) = existing {
                city_sigs = sigs;
            }
        }
        let cids: Vec<u32> = self.cities.with_ids_for_owner(other, |ids| ids.to_vec());
        let yields_vec: Vec<crate::rules::Yields> =
            cids.iter().map(|&cid| self.city_yields(cid)).collect();
        let extras = self.player_yield_extras_inner(other, false);
        let (mut science, mut culture) = (extras.science, extras.culture);
        for &y in &yields_vec {
            science += y.science;
            culture += y.culture;
        }
        let amenities = self.capture_memo_amenities(other, &cids);
        let lux_from_memo = self
            .query_memo
            .lux_alloc
            .borrow()
            .as_ref()
            .and_then(|m| m.get(&other).cloned());
        let lux_ref = amenities
            .as_ref()
            .map(|(_, l)| l)
            .or(lux_from_memo.as_ref());
        let per_city: Vec<PerCityYieldRecord> = cids
            .iter()
            .copied()
            .zip(yields_vec)
            .enumerate()
            .map(|(i, (cid, y))| {
                let csig = city_sigs
                    .get(i)
                    .filter(|&&(id, _)| id == cid)
                    .map_or(0, |&(_, s)| s);
                let lux = lux_ref.and_then(|m| m.get(&cid).copied()).unwrap_or(0);
                (cid, csig, lux, y)
            })
            .collect();
        let mut cache_guard = self.query_memo.public_city_rates.borrow_mut();
        let cache = &mut *cache_guard;
        if cache.entries.len() <= other {
            cache.entries.resize_with(other + 1, || None);
        }
        cache.entries[other] = Some(PublicCityRatesEntry {
            stamps,
            per_city,
            amenities,
        });
        (science, culture)
    }

    pub(super) fn begin_turn_rate_audit_enabled() -> bool {
        public_rate_audit_enabled()
    }

    pub(super) fn cached_owner_city_science_culture_sums(&self, other: usize) -> (f64, f64) {
        if self.cities.with_ids_for_owner(other, <[u32]>::is_empty) {
            return (0.0, 0.0);
        }
        let has_entry = self.can_use_public_city_rates_cache()
            && self
                .query_memo
                .public_city_rates
                .borrow()
                .entries
                .get(other)
                .is_some_and(Option::is_some);
        if has_entry {
            let fallout_active = self.sync_public_city_rates_tiles();
            let gs = self.public_city_rates_global_stamp(fallout_active);
            let mut ctx = VIEW_RATES_CTX.with(|cell| std::mem::take(&mut *cell.borrow_mut()));
            ctx.populate(self, gs);
            let mut scratch_local = Vec::new();
            let (stamps, is_hit, _) =
                self.resolve_owner_rates_stamp(other, &ctx, &mut scratch_local);
            VIEW_RATES_CTX.with(|cell| {
                *cell.borrow_mut() = ctx;
            });
            if is_hit {
                let hit = {
                    let cache = self.query_memo.public_city_rates.borrow();
                    cache
                        .entries
                        .get(other)
                        .and_then(Option::as_ref)
                        .filter(|entry| entry.stamps.stamp == stamps.stamp)
                        .map(|entry| {
                            let (mut sci, mut cul) = (0.0, 0.0);
                            for &(_, _, _, y) in &entry.per_city {
                                sci += y.science;
                                cul += y.culture;
                            }
                            (sci, cul)
                        })
                };
                if let Some(sums) = hit {
                    if public_rate_audit_enabled() {
                        let fresh = self.cities.with_ids_for_owner(other, |cids| {
                            let (mut sci, mut cul) = (0.0, 0.0);
                            for &cid in cids {
                                let y = self.city_yields_uncached(cid);
                                sci += y.science;
                                cul += y.culture;
                            }
                            (sci, cul)
                        });
                        assert_eq!(
                            (sums.0.to_bits(), sums.1.to_bits()),
                            (fresh.0.to_bits(), fresh.1.to_bits()),
                            "CIVVIS_PUBLIC_RATE_AUDIT alliance city sums mismatch on turn {} for owner {}",
                            self.turn,
                            other
                        );
                    }
                    return sums;
                }
            }
        }
        let _memo = self.query_memo();
        self.cities.with_ids_for_owner(other, |cids| {
            let (mut sci, mut cul) = (0.0, 0.0);
            for &cid in cids {
                let y = self.city_yields(cid);
                sci += y.science;
                cul += y.culture;
            }
            (sci, cul)
        })
    }

    fn observed_loyalty_stamps(
        &self,
        pid: usize,
        own_cities: &[u32],
        observed_own: &[crate::rules::Yields],
        out_city_sigs: &mut Vec<(u32, u64)>,
    ) -> u64 {
        let mut h = StampMix::new(0x6c6f_7961_6c74);
        let player = &self.players[pid];
        let tf_table = TerrainFlagsTable::get(&self.rules);
        h.usize(pid);
        h.bytes(player.civ.as_bytes());
        h.bool(player.alive);
        h.bool(player.is_minor);
        h.bool(player.is_free_city);
        h.u64(player.team.map_or(u64::MAX, |t| t as u64));
        if let Some(rel) = player.religion.as_deref() {
            h.bytes(rel.as_bytes());
        } else {
            h.u64(0);
        }
        self.hash_player_gov_and_policies(&mut h, pid);
        if !player.governor_roster.is_empty() {
            h.usize(player.governor_roster.len());
            for (&gname, state) in &player.governor_roster {
                h.u64(u64::from(gname.id()));
                h.u64(state.city.map_or(u64::MAX, u64::from));
                h.bool(self.turn >= state.disabled_until);
                h.u64(
                    self.established_roster_governor(pid, gname, state)
                        .map_or(u64::MAX, u64::from),
                );
                h.usize(state.promotions.len());
                for promo in &state.promotions {
                    h.bytes(promo.as_bytes());
                }
            }
        } else {
            h.u64(0);
        }
        let preslav = self.player_can_have_cs_bonus(pid)
            && self.grants_city_state_unique_bonus(pid, "Preslav");
        h.bool(preslav);
        let congress_delta: i8 = if !self.active_congress_effects.is_empty() {
            let pid_str = pid.to_string();
            if self.congress_effect_active("migration_treaty", "A", &pid_str) {
                -1
            } else if self.congress_effect_active("migration_treaty", "B", &pid_str) {
                1
            } else {
                0
            }
        } else {
            0
        };
        h.u64(congress_delta as i64 as u64);
        for em in &self.active_emergencies {
            if em.ends > self.turn && em.target == pid {
                h.u64(u64::from(em.id));
                h.u64(u64::from(em.city));
            }
        }
        let view_names = ViewNames::get();
        let amani = view_names.amani;
        let foreign_city_loyalty = view_names.foreign_city_loyalty;
        let self_has_alliances = !player.alliances.is_empty();
        let mut major_mask = 0u64;
        for p in self.players.iter() {
            if p.id < 64 && p.is_major() {
                major_mask |= 1u64 << p.id;
            }
            h.bytes(p.age.as_bytes());
            h.bool(p.alive);
            h.u64(p.team.map_or(u64::MAX, |t| t as u64));
            if p.id != pid {
                h.bool(
                    self_has_alliances
                        && !p.alliances.is_empty()
                        && self
                            .alliance_with(pid, p.id)
                            .is_some_and(|a| a.kind == "cultural"),
                );
                let griev = if p.grievances.is_empty() {
                    0.0
                } else {
                    p.grievances.get(&pid).copied().unwrap_or(0.0)
                };
                h.u64(griev.to_bits());
                if !p.governor_roster.is_empty() {
                    let amani_city = self.established_governor_city(p.id, amani);
                    h.u64(amani_city.map_or(u64::MAX, u64::from));
                    if let Some(cid) = amani_city {
                        if let Some(ac) = self.cities.get(&cid) {
                            h.pos(ac.pos);
                        } else {
                            h.u64(u64::MAX);
                        }
                        h.u64(
                            self.governor_effect(p.id, cid, foreign_city_loyalty)
                                .to_bits(),
                        );
                    }
                }
            }
        }
        let mut own_positions_buf = [(0i32, 0i32); 32];
        let mut own_positions_vec: Vec<Pos> = Vec::new();
        let mut own_min_r = i32::MAX;
        let mut own_max_r = i32::MIN;
        let own_positions: &[Pos] = if own_cities.len() <= own_positions_buf.len() {
            for (i, &cid) in own_cities.iter().enumerate() {
                let p = self.cities[&cid].pos;
                own_positions_buf[i] = p;
                own_min_r = own_min_r.min(p.1);
                own_max_r = own_max_r.max(p.1);
            }
            &own_positions_buf[..own_cities.len()]
        } else {
            own_positions_vec.reserve(own_cities.len());
            for &cid in own_cities {
                let p = self.cities[&cid].pos;
                own_positions_vec.push(p);
                own_min_r = own_min_r.min(p.1);
                own_max_r = own_max_r.max(p.1);
            }
            &own_positions_vec
        };
        let flat_row_filter = self.map.sphere().is_none() && !own_positions.is_empty();
        let row_lo = own_min_r.saturating_sub(9);
        let row_hi = own_max_r.saturating_add(9);
        let has_any_wonder = self.cities.player_has_any_wonder(pid);
        h.bool(has_any_wonder);
        let no_gov_tbl = &tf_table.building_has_no_gov_loyalty;
        h.usize(own_cities.len());
        for &cid in own_cities {
            let city = &self.cities[&cid];
            // Own cities' pressure-emitting fields and empire-wide loyalty sources
            // (wonders, no-governor-loyalty buildings, capital continent).
            h.u64(u64::from(city.id));
            h.pos(city.pos);
            h.u64(city.pop as i64 as u64);
            h.bool(city.is_capital);
            h.usize(city.original_owner);
            let proj_id = match city.queue.first() {
                Some(Item::Project { project }) => project.id(),
                _ => u32::MAX,
            };
            h.u64(u64::from(proj_id));
            if has_any_wonder && !city.wonders.is_empty() {
                h.usize(city.wonders.len());
                for (&w, &wpos) in &city.wonders {
                    h.u64(u64::from(w.id()));
                    h.pos(wpos);
                }
            } else {
                h.u64(0);
            }
            if !city.buildings.is_empty() && !no_gov_tbl.is_empty() {
                for &b in &city.buildings {
                    if no_gov_tbl.get(b.id() as usize).copied().unwrap_or(false) {
                        h.u64(u64::from(b.id()));
                        h.bool(city.pillaged_buildings.contains(&b));
                        h.bool(self.building_district_is_active(city, b));
                    }
                }
            }
        }
        // Hash only foreign major cities within distance 9 of any own city (the
        // sole external cities that can project citizen pressure onto `pid`).
        for source in self.cities.values() {
            if source.owner == pid {
                continue;
            }
            if source.owner < 64 {
                if (major_mask & (1u64 << source.owner)) == 0 {
                    continue;
                }
            } else {
                let owner = &self.players[source.owner];
                if !owner.is_major() {
                    continue;
                }
            }
            if flat_row_filter && (source.pos.1 < row_lo || source.pos.1 > row_hi) {
                continue;
            }
            if !own_positions
                .iter()
                .any(|&opos| self.wdist_capped(source.pos, opos, 9) <= 9)
            {
                continue;
            }
            h.u64(u64::from(source.id));
            h.usize(source.owner);
            h.pos(source.pos);
            h.u64(source.pop as i64 as u64);
            h.bool(source.is_capital);
            h.usize(source.original_owner);
            let proj_id = match source.queue.first() {
                Some(Item::Project { project }) => project.id(),
                _ => u32::MAX,
            };
            h.u64(u64::from(proj_id));
        }
        let global_tile_epoch = self.query_memo.public_city_rates.borrow().global_tile_epoch;
        h.u64(global_tile_epoch);
        let shared_stamp = h.finish();

        // Per-city local loyalty signatures: changing one city's garrison,
        // amenities, starvation, monument, religion, or tiles only recomputes
        // that city while siblings reuse their cached loyalty values.
        let unit_is_military = &tf_table.unit_is_military;
        let bldg_loyalty = &tf_table.building_loyalty_per_turn;
        let dist_loyalty = &tf_table.district_loyalty;
        let has_founded_religion = player.religion.is_some();
        let cannot_starve_base = !self.is_arena()
            && self.observed_city_yield_adjustments.is_empty()
            && player.attached_modifiers.is_empty()
            && (self.game_modes.is_empty() || !self.game_mode("monopolies"));
        let barracks = view_names.barracks;
        let stable = view_names.stable;
        let armory = view_names.armory;
        let military_academy = view_names.military_academy;
        let cache = self.query_memo.public_city_rates.borrow();
        out_city_sigs.clear();
        out_city_sigs.reserve(own_cities.len());
        for (idx, &cid) in own_cities.iter().enumerate() {
            let city = &self.cities[&cid];
            let mut ch = StampMix::new(0x6c6f_6361_6c31);
            ch.u64(u64::from(cid));
            ch.u64(city.occupied_from.map_or(u64::MAX, |o| o as u64));
            ch.u64(city.keepsakes.stamp());
            if has_any_wonder {
                ch.u64(city.loyalty.to_bits());
            }
            ch.u64(Self::happiness_loyalty_delta(self.city_amenity_surplus(city)).to_bits());
            let starving = !(city.pop <= 1 && cannot_starve_base)
                && observed_own[idx].food + f64::EPSILON < 2.0 * city.pop as f64;
            ch.bool(starving);
            let tile_units = self.unit_ids_at(city.pos);
            let garrison_formation = if tile_units.is_empty() {
                None
            } else {
                tile_units
                    .iter()
                    .filter(|uid| {
                        let u = &self.units[uid];
                        u.owner == pid
                            && unit_is_military
                                .get(u.kind.id() as usize)
                                .copied()
                                .unwrap_or(false)
                    })
                    .map(|uid| self.units[uid].formation)
                    .max()
            };
            ch.u64(garrison_formation.map_or(u64::MAX, u64::from));
            if has_founded_religion {
                if let Some(rel) = self.city_religion(city) {
                    ch.bytes(rel.as_bytes());
                } else {
                    ch.u64(0);
                }
            }
            if !city.districts.0.is_empty() && !dist_loyalty.is_empty() {
                for &(d, ref positions) in &city.districts.0 {
                    if let Some(&(base, foreign)) = dist_loyalty.get(d.id() as usize) {
                        if base != 0.0 || foreign != 0.0 {
                            for &dpos in positions {
                                ch.u64(u64::from(d.id()));
                                ch.pos(dpos);
                                ch.bool(self.district_is_active(city, d, dpos));
                            }
                        }
                    }
                }
            }
            if !city.buildings.is_empty() {
                let has_pillaged = !city.pillaged_buildings.is_empty();
                for &b in &city.buildings {
                    if bldg_loyalty
                        .get(b.id() as usize)
                        .copied()
                        .is_some_and(|v| v != 0.0)
                    {
                        ch.u64(u64::from(b.id()));
                        ch.bool(has_pillaged && city.pillaged_buildings.contains(&b));
                        ch.bool(self.building_district_is_active(city, b));
                    }
                }
                if preslav {
                    ch.bool(
                        self.city_has_building_family(city, barracks)
                            || self.city_has_building_family(city, stable),
                    );
                    ch.bool(self.city_has_building_family(city, armory));
                    ch.bool(self.city_has_building_family(city, military_academy));
                }
            }
            ch.usize(city.owned_tiles.len());
            ch.u64(cache.city_tile_epoch.get(&cid).copied().unwrap_or(0));
            out_city_sigs.push((cid, ch.finish()));
        }
        shared_stamp
    }

    #[inline(never)]
    fn resolve_observed_city_loyalty(
        &self,
        pid: usize,
        own_cities: &[u32],
        observed_own: &[crate::rules::Yields],
        use_rates_cache: bool,
    ) -> Arc<BTreeMap<u32, f64>> {
        if own_cities.is_empty() {
            return Arc::new(BTreeMap::new());
        }
        let rules_ptr = Arc::as_ptr(&self.rules) as usize;
        let can_cache = use_rates_cache && self.observed_city_loyalty_per_turn.is_empty();
        let mut city_sigs: Vec<(u32, u64)> = Vec::new();
        let shared_stamp = can_cache
            .then(|| self.observed_loyalty_stamps(pid, own_cities, observed_own, &mut city_sigs));
        if let Some(shared) = shared_stamp {
            enum LoyaltyLookup {
                Full(Arc<BTreeMap<u32, f64>>),
                Partial(Vec<(u32, u64, Option<f64>)>),
                Miss,
            }
            let lookup = {
                let cache = self.query_memo.public_city_rates.borrow();
                match cache
                    .view_loyalty
                    .get(pid)
                    .and_then(Option::as_ref)
                    .filter(|e| {
                        e.rules_ptr == rules_ptr
                            && e.shared_stamp == shared
                            && e.per_city.len() == city_sigs.len()
                    }) {
                    Some(e) => {
                        let all_match = e
                            .per_city
                            .iter()
                            .zip(&city_sigs)
                            .all(|(&(ecid, esig, _), &(cid, sig))| ecid == cid && esig == sig);
                        if all_match {
                            LoyaltyLookup::Full(Arc::clone(&e.values))
                        } else {
                            let slots = e
                                .per_city
                                .iter()
                                .zip(&city_sigs)
                                .map(|(&(ecid, esig, eval), &(cid, sig))| {
                                    if ecid == cid && esig == sig {
                                        (cid, sig, Some(eval))
                                    } else {
                                        (cid, sig, None)
                                    }
                                })
                                .collect();
                            LoyaltyLookup::Partial(slots)
                        }
                    }
                    None => LoyaltyLookup::Miss,
                }
            };
            match lookup {
                LoyaltyLookup::Full(values) => {
                    if public_rate_audit_enabled() {
                        let loyalty_ctx = self.loyalty_empire_ctx(pid);
                        let fresh: BTreeMap<u32, f64> = own_cities
                            .iter()
                            .map(|id| {
                                (
                                    *id,
                                    self.city_loyalty_per_turn_with_ctx(
                                        &self.cities[id],
                                        Some(&loyalty_ctx),
                                    ),
                                )
                            })
                            .collect();
                        assert_eq!(values.len(), fresh.len());
                        for (&cid, &cached_val) in values.iter() {
                            assert_eq!(
                                cached_val.to_bits(),
                                fresh[&cid].to_bits(),
                                "CIVVIS_PUBLIC_RATE_AUDIT loyalty mismatch on turn {} seat {} city {}",
                                self.turn,
                                pid,
                                cid
                            );
                        }
                    }
                    return values;
                }
                LoyaltyLookup::Partial(slots) => {
                    let loyalty_ctx = self.loyalty_empire_ctx(pid);
                    let mut per_city = Vec::with_capacity(slots.len());
                    let mut map = BTreeMap::new();
                    for (cid, sig, cached_val) in slots {
                        let val = cached_val.unwrap_or_else(|| {
                            self.city_loyalty_per_turn_with_ctx(
                                &self.cities[&cid],
                                Some(&loyalty_ctx),
                            )
                        });
                        per_city.push((cid, sig, val));
                        map.insert(cid, val);
                    }
                    let values = Arc::new(map);
                    if public_rate_audit_enabled() {
                        for (&cid, &cached_val) in values.iter() {
                            let fresh = self.city_loyalty_per_turn_with_ctx(
                                &self.cities[&cid],
                                Some(&loyalty_ctx),
                            );
                            assert_eq!(
                                cached_val.to_bits(),
                                fresh.to_bits(),
                                "CIVVIS_PUBLIC_RATE_AUDIT partial loyalty mismatch on turn {} seat {} city {}",
                                self.turn,
                                pid,
                                cid
                            );
                        }
                    }
                    let mut cache_guard = self.query_memo.public_city_rates.borrow_mut();
                    let cache = &mut *cache_guard;
                    if cache.view_loyalty.len() <= pid {
                        cache.view_loyalty.resize_with(pid + 1, || None);
                    }
                    cache.view_loyalty[pid] = Some(CachedObservedLoyalty {
                        rules_ptr,
                        shared_stamp: shared,
                        per_city,
                        values: Arc::clone(&values),
                    });
                    return values;
                }
                LoyaltyLookup::Miss => {}
            }
        }
        let loyalty_ctx = self.loyalty_empire_ctx(pid);
        let mut map = BTreeMap::new();
        let mut per_city = Vec::with_capacity(own_cities.len());
        for (i, &id) in own_cities.iter().enumerate() {
            let val = self.city_loyalty_per_turn_with_ctx(&self.cities[&id], Some(&loyalty_ctx));
            map.insert(id, val);
            if let Some(&(cid, sig)) = city_sigs.get(i) {
                debug_assert_eq!(cid, id);
                per_city.push((cid, sig, val));
            }
        }
        let values = Arc::new(map);
        if let Some(shared) = shared_stamp {
            let mut cache_guard = self.query_memo.public_city_rates.borrow_mut();
            let cache = &mut *cache_guard;
            if cache.view_loyalty.len() <= pid {
                cache.view_loyalty.resize_with(pid + 1, || None);
            }
            cache.view_loyalty[pid] = Some(CachedObservedLoyalty {
                rules_ptr,
                shared_stamp: shared,
                per_city,
                values: Arc::clone(&values),
            });
        }
        values
    }

    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn populate_redacted_view_tiles<'a>(
        &self,
        view: &mut Game,
        pid: usize,
        viewers: &BTreeSet<usize>,
        visible: &impl SightSet,
        visible_bits: Option<&TileBits>,
        any_hidden_res: bool,
        locked_slice: &[Name],
        locked_overflow: &[Name],
        resource_hidden: &impl Fn(Name) -> bool,
        own_cities: &[u32],
        remembered: &BTreeMap<u32, RememberedCity>,
        remembered_source: &RememberedTileSource<'a>,
    ) -> RedactedViewTilesResult {
        let rules_ptr = Arc::as_ptr(&self.rules) as usize;
        let unknown_terrain = crate::name!("unknown");
        let can_cache = viewers.len() == 1 && viewers.contains(&pid) && visible_bits.is_some();
        let src_write_chain = self.map.tiles.write_chain();
        let mem_epoch = if can_cache {
            self.players[pid].remembered_tiles.content_epoch()
        } else {
            0
        };
        let (view_cities_owners_stamp, diplomacy_borders_stamp) = if can_cache {
            let mut ch = StampMix::new(0x7663_6974_7931);
            ch.usize(own_cities.len());
            for &cid in own_cities {
                ch.u64(u64::from(cid));
                ch.usize(pid);
            }
            ch.usize(remembered.len());
            for city in remembered.values() {
                ch.u64(u64::from(city.id));
                ch.usize(city.owner);
            }
            let mut dh = StampMix::new(0x6469_706c_3031);
            dh.usize(self.players.len());
            for p in self.players.iter() {
                if p.id == pid {
                    continue;
                }
                dh.bool(p.is_minor);
                dh.bool(p.is_barbarian);
                dh.bool(self.is_at_war(pid, p.id));
                dh.bool(self.has_open_borders(pid, p.id));
            }
            (ch.finish(), dh.finish())
        } else {
            (0, 0)
        };

        if let Some(cur_bits) = visible_bits.filter(|_| can_cache) {
            let src_tiles = self.map.tiles.values().as_slice();
            let locked_total_len = locked_slice.len() + locked_overflow.len();
            let cached_hit = {
                let mut cache_guard = self.query_memo.public_city_rates.borrow_mut();
                let cache = &mut *cache_guard;
                if let Some(Some(cached)) = cache.view_tiles.get_mut(pid) {
                    let base_matches = cached.rules_ptr == rules_ptr
                        && cached.view_cities_owners_stamp == view_cities_owners_stamp
                        && cached.locked_resources.len() == locked_total_len
                        && cached.locked_resources[..locked_slice.len()] == *locked_slice
                        && cached.locked_resources[locked_slice.len()..] == *locked_overflow
                        && cached.view_tiles.len() == src_tiles.len()
                        && cached
                            .unseen_border_cids
                            .iter()
                            .all(|&(cid, owner)| self.cities.owner_of(cid) == owner);
                    if base_matches && cached.diplomacy_borders_stamp != diplomacy_borders_stamp {
                        // Diplomacy changes only alter `closed_borders` for existing
                        // foreign unseen-city border tiles, never `view_tiles`.
                        cached.closed_borders.clear();
                        cached.closed_border_indices.clear();
                        for &(idx, pos, owner) in &cached.unseen_border_tiles {
                            if !self.is_at_war(pid, owner) && !self.has_open_borders(pid, owner) {
                                cached.closed_borders.push(pos);
                                cached.closed_border_indices.push(idx);
                            }
                        }
                        cached.diplomacy_borders_stamp = diplomacy_borders_stamp;
                    }
                    if base_matches
                        && cached.src_write_chain == src_write_chain
                        && cached.mem_epoch == mem_epoch
                        && cached.visible_bits.words() == cur_bits.words()
                    {
                        view.map.tiles = cached.view_tiles.clone();
                        Some(RedactedViewTilesResult {
                            tile_wonders: cached.tile_wonders.clone(),
                            foreign_spaceports: cached.foreign_spaceports.clone(),
                            foreign_defending_districts: cached.foreign_defending_districts.clone(),
                            unseen_major_borders: cached.unseen_major_borders.clone(),
                            closed_borders: cached.closed_borders.clone(),
                            view_tiles_delta: None,
                            max_fallout_until: cached.max_fallout_until,
                        })
                    } else if base_matches {
                        self.try_delta_patch_view_tiles(
                            cached,
                            view,
                            pid,
                            cur_bits,
                            src_write_chain,
                            mem_epoch,
                            any_hidden_res,
                            resource_hidden,
                            unknown_terrain,
                        )
                    } else {
                        None
                    }
                } else {
                    None
                }
            };
            if let Some(res) = cached_hit {
                if public_rate_audit_enabled() {
                    let mut check_tiles = self.map.clone();
                    let FreshRedactedViewTiles { res: fresh_res, .. } = self
                        .build_redacted_view_tiles_fresh(
                            &mut check_tiles,
                            &view.rules,
                            &view.cities,
                            pid,
                            visible,
                            any_hidden_res,
                            resource_hidden,
                            remembered_source,
                        );
                    let got = view.map.tiles.values().as_slice();
                    let exp = check_tiles.tiles.values().as_slice();
                    assert_eq!(got.len(), exp.len());
                    for (i, (a, b)) in got.iter().zip(exp.iter()).enumerate() {
                        assert!(
                            a.same_contents(b),
                            "CIVVIS_PUBLIC_RATE_AUDIT view tile mismatch on turn {} seat {} idx {} pos {:?}",
                            self.turn,
                            pid,
                            i,
                            a.pos
                        );
                    }
                    assert_eq!(res.tile_wonders, fresh_res.tile_wonders);
                    assert_eq!(res.foreign_spaceports, fresh_res.foreign_spaceports);
                    assert_eq!(
                        res.foreign_defending_districts,
                        fresh_res.foreign_defending_districts
                    );
                    assert_eq!(res.unseen_major_borders, fresh_res.unseen_major_borders);
                    assert_eq!(res.closed_borders, fresh_res.closed_borders);
                }
                return res;
            }
        }

        let FreshRedactedViewTiles {
            mut res,
            unseen_border_cids,
            unseen_border_tiles,
            unseen_major_border_indices,
            closed_border_indices,
            tile_wonder_indices,
            unknown_indices,
            known_indices,
        } = self.build_redacted_view_tiles_fresh(
            &mut view.map,
            &view.rules,
            &view.cities,
            pid,
            visible,
            any_hidden_res,
            resource_hidden,
            remembered_source,
        );
        if let Some(cur_bits) = visible_bits.filter(|_| can_cache) {
            let mut locked_resources =
                Vec::with_capacity(locked_slice.len() + locked_overflow.len());
            locked_resources.extend_from_slice(locked_slice);
            locked_resources.extend_from_slice(locked_overflow);
            let mut cache_guard = self.query_memo.public_city_rates.borrow_mut();
            let cache = &mut *cache_guard;
            if cache.view_tiles.len() <= pid {
                cache.view_tiles.resize_with(pid + 1, || None);
            }
            // Diff against the previous cached view tiles (when compatible) so
            // `sync_view_modeled_tiles` keeps unchanged own/rival modeled entries
            // across fresh tile rebuilds (e.g. newly remembered cities or techs).
            if let Some(prev_cached) = cache.view_tiles[pid].as_ref() {
                if prev_cached.rules_ptr == rules_ptr
                    && prev_cached.view_tiles.len() == view.map.tiles.len()
                {
                    let tf_table = TerrainFlagsTable::get(&self.rules);
                    let old_slice = prev_cached.view_tiles.values().as_slice();
                    let new_slice = view.map.tiles.values().as_slice();
                    let prev_chain = prev_cached.view_tiles.write_chain();
                    let has_routes = !view.routes.is_empty();
                    let mut entries = Vec::new();
                    let mut force_global = false;
                    let mut too_many = false;
                    for (old_t, new_t) in old_slice.iter().zip(new_slice.iter()) {
                        if old_t.same_contents(new_t) {
                            continue;
                        }
                        if entries.len() >= 512 {
                            too_many = true;
                            break;
                        }
                        if Self::tile_change_is_view_global(old_t, new_t, tf_table, has_routes) {
                            force_global = true;
                            break;
                        }
                        let old_flags = Self::tile_old_delta_flags(old_t, tf_table);
                        entries.push((new_t.pos, old_t.owner_city, old_flags));
                    }
                    if !too_many {
                        res.view_tiles_delta = Some(ViewTilesDelta {
                            prev_chain,
                            entries,
                            force_global_reset: force_global,
                        });
                    }
                }
            }
            cache.view_tiles[pid] = Some(CachedViewTiles {
                rules_ptr,
                src_write_chain,
                mem_epoch,
                visible_bits: cur_bits.clone(),
                locked_resources,
                view_cities_owners_stamp,
                diplomacy_borders_stamp,
                unseen_border_cids,
                unseen_border_tiles,
                view_tiles: view.map.tiles.clone(),
                unknown_indices,
                known_indices,
                tile_wonders: res.tile_wonders.clone(),
                tile_wonder_indices,
                foreign_spaceports: res.foreign_spaceports.clone(),
                foreign_defending_districts: res.foreign_defending_districts.clone(),
                unseen_major_borders: res.unseen_major_borders.clone(),
                unseen_major_border_indices,
                closed_borders: res.closed_borders.clone(),
                closed_border_indices,
                max_fallout_until: res.max_fallout_until,
            });
        } else {
            VIEW_INDEX_SCRATCH.with(|s| {
                *s.borrow_mut() = (unknown_indices, known_indices);
            });
        }
        res
    }

    #[inline]
    fn tile_old_delta_flags(tile: &Tile, tf_table: &TerrainFlagsTable) -> u8 {
        let mut flags = 0u8;
        if let Some(r) = tile.resource {
            flags |= VIEW_DELTA_OLD_ANY_RESOURCE;
            if tf_table
                .resource_non_bonus
                .get(r.id() as usize)
                .copied()
                .unwrap_or(false)
            {
                flags |= VIEW_DELTA_OLD_NON_BONUS;
            }
        }
        let is_shared_dist = tile.district.is_some_and(|d| {
            tf_table
                .district_is_shared
                .get(d.id() as usize)
                .copied()
                .unwrap_or(false)
        });
        let is_power = tile.improvement.is_some_and(|imp| {
            tf_table
                .improvement_has_power
                .get(imp.id() as usize)
                .copied()
                .unwrap_or(false)
        });
        if is_shared_dist
            || is_power
            || tile.wonder.is_some()
            || tile.improvement == Some(crate::name!("national_park"))
        {
            flags |= VIEW_DELTA_OLD_SHARED;
        }
        flags
    }

    #[inline]
    fn tile_change_is_view_global(
        old_t: &Tile,
        new_t: &Tile,
        tf_table: &TerrainFlagsTable,
        has_routes: bool,
    ) -> bool {
        let feitoria = crate::name!("feitoria");
        let is_route_wonder = |w: Option<Name>| {
            w.is_some_and(|name| {
                tf_table
                    .wonder_is_route_gold
                    .get(name.id() as usize)
                    .copied()
                    .unwrap_or(false)
            })
        };
        if old_t.submerged != new_t.submerged
            || is_route_wonder(old_t.wonder)
            || is_route_wonder(new_t.wonder)
            || (old_t.improvement == Some(feitoria)) != (new_t.improvement == Some(feitoria))
        {
            return true;
        }
        if has_routes && old_t.feature != new_t.feature {
            let old_imp = old_t.feature.is_some_and(|f| {
                tf_table
                    .impassable_feature
                    .get(f.id() as usize)
                    .copied()
                    .unwrap_or(false)
            });
            if old_imp {
                return true;
            }
        }
        false
    }

    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn try_delta_patch_view_tiles(
        &self,
        cached: &mut CachedViewTiles,
        view: &mut Game,
        pid: usize,
        cur_bits: &TileBits,
        src_write_chain: u64,
        mem_epoch: u64,
        any_hidden_res: bool,
        resource_hidden: &impl Fn(Name) -> bool,
        unknown_terrain: Name,
    ) -> Option<RedactedViewTilesResult> {
        let src_written = self
            .map
            .tiles
            .single_writes_since_chain(cached.src_write_chain)?;
        if src_written.len() > 1024 {
            return None;
        }
        let mem = &self.players[pid].remembered_tiles;
        let mem_written = mem.writes_since(cached.mem_epoch)?;
        if mem_written.len() > 256 {
            return None;
        }
        let src_tiles = self.map.tiles.values().as_slice();
        let prev_words = cached.visible_bits.words();
        let cur_words = cur_bits.words();
        let word_len = prev_words.len().max(cur_words.len());
        let mut wonders_dirty = false;
        let view_names = ViewNames::get();
        let spaceport = view_names.spaceport;
        let encampment = view_names.encampment;
        let tf_table = TerrainFlagsTable::get(&self.rules);
        let prev_view_chain = cached.view_tiles.write_chain();
        let has_routes = !view.routes.is_empty();
        let mut delta_entries: Vec<(Pos, Option<u32>, u8)> = Vec::new();
        let mut delta_force_global = false;
        let mut pending_border_cids: Vec<(u32, Option<usize>)> = Vec::new();
        let mut pending_border_tiles: Vec<(usize, Pos, Option<usize>)> = Vec::new();
        let mut pending_major_borders: Vec<(usize, Pos, bool)> = Vec::new();
        let mut pending_closed_borders: Vec<(usize, Pos, bool)> = Vec::new();
        let mut pending_foreign_spaceports: Vec<(Pos, Option<u32>)> = Vec::new();
        let mut pending_foreign_defending: Vec<(Pos, Option<(u32, Name)>)> = Vec::new();
        let mut patch_max_fallout = cached.max_fallout_until;
        let mut border_masks: Option<(u64, u64)> = None;
        let patched_ok = DELTA_VIEW_SCRATCH.with(|cell| {
            let mut scratch = cell.borrow_mut();
            let (dirty_indices, patches) = &mut *scratch;
            dirty_indices.clear();
            patches.clear();
            if prev_words.len() == cur_words.len() {
                for (w, (&pw, &cw)) in prev_words.iter().zip(cur_words.iter()).enumerate() {
                    let mut diff = pw ^ cw;
                    while diff != 0 {
                        let bit = diff.trailing_zeros() as usize;
                        diff &= diff - 1;
                        let idx = w * 64 + bit;
                        if idx < src_tiles.len() {
                            dirty_indices.push(idx);
                            if dirty_indices.len() > 512 {
                                return false;
                            }
                        }
                    }
                }
            } else {
                for w in 0..word_len {
                    let pw = prev_words.get(w).copied().unwrap_or(0);
                    let cw = cur_words.get(w).copied().unwrap_or(0);
                    let mut diff = pw ^ cw;
                    while diff != 0 {
                        let bit = diff.trailing_zeros() as usize;
                        diff &= diff - 1;
                        let idx = w * 64 + bit;
                        if idx < src_tiles.len() {
                            dirty_indices.push(idx);
                            if dirty_indices.len() > 512 {
                                return false;
                            }
                        }
                    }
                }
            }
            let has_cached_wonders = !cached.tile_wonder_indices.is_empty();
            for &(_, _, pos_opt) in src_written.iter() {
                let Some(pos) = pos_opt else {
                    return false;
                };
                let Some(idx) = self.map.tiles.index_of(pos) else {
                    return false;
                };
                if !wonders_dirty
                    && (src_tiles[idx].wonder.is_some()
                        || (has_cached_wonders && cached.tile_wonder_indices.contains(&idx)))
                {
                    wonders_dirty = true;
                }
                if cur_bits.contains(idx) {
                    dirty_indices.push(idx);
                }
            }
            for &pos in mem_written.iter() {
                let Some(idx) = self.map.tiles.index_of(pos) else {
                    return false;
                };
                dirty_indices.push(idx);
            }
            dirty_indices.sort_unstable();
            dirty_indices.dedup();
            if dirty_indices.len() > 512 {
                return false;
            }

            let mut frontier_dirty = false;
            let mut any_unknown_flip = false;
            {
                let prev_tiles = cached.view_tiles.values().as_slice();
                let is_own_city = |cid: u32| view.cities.owner_of(cid) == Some(pid);
                for &idx in dirty_indices.iter() {
                    let src = &src_tiles[idx];
                    let pos = src.pos;
                    let prev = &prev_tiles[idx];
                    let prev_unknown = prev.terrain == unknown_terrain;
                    let (mut new_tile, is_seen, remembered_owner) = if cur_bits.contains(idx) {
                        let mut tile = *src;
                        if any_hidden_res && tile.resource.is_some_and(resource_hidden) {
                            tile.resource = None;
                        }
                        (tile, true, None)
                    } else if let Some(known_tile) = mem.get(&pos) {
                        let mut tile = known_tile.tile;
                        if any_hidden_res && tile.resource.is_some_and(resource_hidden) {
                            tile.resource = None;
                        }
                        (tile, false, known_tile.owner)
                    } else {
                        if !prev_unknown {
                            return false;
                        }
                        // An unexplored tile written under fog remains unknown with its
                        // existing `assumed_traversable` / `assumed_navigable` frontier flags.
                        continue;
                    };
                    // Unseen city borders redact `owner_city` to `None` and update
                    // `unseen_border_cids` / `unseen_major_borders` / `closed_borders`
                    // in place so discovering or re-observing rival borders stays on
                    // the O(delta) patch path instead of rebuilding all tiles.
                    let mut want_major_border = false;
                    let mut want_closed_border = false;
                    let mut want_border_owner: Option<usize> = None;
                    if let Some(cid) = new_tile.owner_city {
                        if view.cities.owner_of(cid).is_none() {
                            let border_owner = if is_seen {
                                let o = self.cities.owner_of(cid);
                                if !cached.unseen_border_cids.iter().any(|&(id, _)| id == cid)
                                    && !pending_border_cids.iter().any(|&(id, _)| id == cid)
                                {
                                    pending_border_cids.push((cid, o));
                                }
                                o
                            } else {
                                remembered_owner
                            };
                            new_tile.owner_city = None;
                            if let Some(owner) = border_owner.filter(|owner| *owner != pid) {
                                want_border_owner = Some(owner);
                                if owner < 64 {
                                    let (major_mask, closed_mask) = *border_masks
                                        .get_or_insert_with(|| {
                                            let mut mm = 0u64;
                                            let mut cm = 0u64;
                                            let lim = self.players.len().min(64);
                                            for o in 0..lim {
                                                if o == pid {
                                                    continue;
                                                }
                                                let p = &self.players[o];
                                                if p.is_major() {
                                                    mm |= 1u64 << o;
                                                }
                                                if !self.is_at_war(pid, o)
                                                    && !self.has_open_borders(pid, o)
                                                {
                                                    cm |= 1u64 << o;
                                                }
                                            }
                                            (mm, cm)
                                        });
                                    let bit = 1u64 << owner;
                                    want_major_border = (major_mask & bit) != 0;
                                    want_closed_border = (closed_mask & bit) != 0;
                                } else {
                                    if self.players[owner].is_major() {
                                        want_major_border = true;
                                    }
                                    if !self.is_at_war(pid, owner)
                                        && !self.has_open_borders(pid, owner)
                                    {
                                        want_closed_border = true;
                                    }
                                }
                            }
                        }
                    }
                    let (prev_border_owner, had_major, had_closed) =
                        if prev.owner_city.is_none() && !cached.unseen_border_tiles.is_empty() {
                            match cached
                                .unseen_border_tiles
                                .binary_search_by_key(&idx, |&(i, _, _)| i)
                            {
                                Ok(at) => (
                                    Some(cached.unseen_border_tiles[at].2),
                                    cached
                                        .unseen_major_border_indices
                                        .binary_search(&idx)
                                        .is_ok(),
                                    cached.closed_border_indices.binary_search(&idx).is_ok(),
                                ),
                                Err(_) => (None, false, false),
                            }
                        } else {
                            (None, false, false)
                        };
                    if want_border_owner != prev_border_owner {
                        pending_border_tiles.push((idx, pos, want_border_owner));
                    }
                    if want_major_border != had_major {
                        pending_major_borders.push((idx, pos, want_major_border));
                    }
                    if want_closed_border != had_closed {
                        pending_closed_borders.push((idx, pos, want_closed_border));
                    }
                    if new_tile.same_contents(prev) {
                        continue;
                    }
                    let now_unknown = new_tile.terrain == unknown_terrain;
                    if !prev_unknown && now_unknown {
                        return false;
                    }
                    let foreign_involved = prev.owner_city.is_some_and(|cid| !is_own_city(cid))
                        || new_tile.owner_city.is_some_and(|cid| !is_own_city(cid));
                    if foreign_involved
                        && (prev.owner_city != new_tile.owner_city
                            || prev.district != new_tile.district)
                    {
                        let foreign_sp = |t: &Tile| -> Option<u32> {
                            let cid = t.owner_city?;
                            if is_own_city(cid) || t.district != Some(spaceport) {
                                return None;
                            }
                            Some(cid)
                        };
                        let foreign_def = |t: &Tile| -> Option<(u32, Name)> {
                            let cid = t.owner_city?;
                            let kind = t.district?;
                            if !is_own_city(cid)
                                && self.district_has_defenses(kind)
                                && !self.district_is_family(kind, encampment)
                            {
                                Some((cid, kind))
                            } else {
                                None
                            }
                        };
                        let old_sp = foreign_sp(prev);
                        let new_sp = foreign_sp(&new_tile);
                        if old_sp != new_sp {
                            pending_foreign_spaceports.push((pos, new_sp));
                        }
                        let old_def = foreign_def(prev);
                        let new_def = foreign_def(&new_tile);
                        if old_def != new_def {
                            pending_foreign_defending.push((pos, new_def));
                        }
                    }
                    if patches.len() >= 256 || cached.view_tiles.index_of(pos) != Some(idx) {
                        return false;
                    }
                    if !delta_force_global
                        && Self::tile_change_is_view_global(prev, &new_tile, tf_table, has_routes)
                    {
                        delta_force_global = true;
                    }
                    let old_flags = Self::tile_old_delta_flags(prev, tf_table);
                    delta_entries.push((pos, prev.owner_city, old_flags));
                    let flipped_from_unknown = prev_unknown && !now_unknown;
                    let mut pflags = 0u8;
                    if flipped_from_unknown {
                        pflags |= DELTA_PATCH_FLIPPED_UNKNOWN;
                        any_unknown_flip = true;
                    }
                    if flipped_from_unknown
                        || prev.terrain != new_tile.terrain
                        || prev.feature != new_tile.feature
                    {
                        pflags |= DELTA_PATCH_FRONTIER_DIRTY;
                        frontier_dirty = true;
                    }
                    if new_tile.fallout_until > patch_max_fallout {
                        patch_max_fallout = new_tile.fallout_until;
                    }
                    patches.push((idx, pos, new_tile, pflags));
                }
            }

            if !patches.is_empty() {
                if frontier_dirty {
                    // Swap `cached.view_tiles` into `view.map.tiles` so the in-place
                    // patch + local frontier BFS run directly on the unique `Arc<Vec<Tile>>`
                    // without allocating or copying a fresh 540 KB tile buffer.
                    std::mem::swap(&mut view.map.tiles, &mut cached.view_tiles);
                    let bulk_ok = if let Some((neighbors, tiles)) =
                        view.map.indexed_tiles_bulk_mut()
                    {
                        let mut frontier_changed_stack = [0usize; 64];
                        let mut frontier_changed_len = 0usize;
                        let mut frontier_changed_overflow: Vec<usize> = Vec::new();
                        let mut flipped_stack = [0usize; 64];
                        let mut flipped_len = 0usize;
                        let mut flipped_overflow: Vec<usize> = Vec::new();
                        for &(idx, _, tile, pflags) in patches.iter() {
                            tiles[idx] = tile;
                            if (pflags & DELTA_PATCH_FLIPPED_UNKNOWN) != 0 {
                                cached.known_indices.push(idx);
                                if flipped_overflow.is_empty() && flipped_len < flipped_stack.len()
                                {
                                    flipped_stack[flipped_len] = idx;
                                    flipped_len += 1;
                                } else {
                                    if flipped_overflow.is_empty() {
                                        flipped_overflow
                                            .extend_from_slice(&flipped_stack[..flipped_len]);
                                    }
                                    flipped_overflow.push(idx);
                                }
                            }
                            if (pflags & DELTA_PATCH_FRONTIER_DIRTY) != 0 {
                                if frontier_changed_overflow.is_empty()
                                    && frontier_changed_len < frontier_changed_stack.len()
                                {
                                    frontier_changed_stack[frontier_changed_len] = idx;
                                    frontier_changed_len += 1;
                                } else {
                                    if frontier_changed_overflow.is_empty() {
                                        frontier_changed_overflow.extend_from_slice(
                                            &frontier_changed_stack[..frontier_changed_len],
                                        );
                                    }
                                    frontier_changed_overflow.push(idx);
                                }
                            }
                        }
                        if any_unknown_flip {
                            // `cached.unknown_indices` and `flipped` are both sorted
                            // ascending; remove flipped indices without touching `tiles`.
                            let flipped: &[usize] = if flipped_overflow.is_empty() {
                                &flipped_stack[..flipped_len]
                            } else {
                                &flipped_overflow
                            };
                            if flipped.len() == 1 {
                                if let Ok(pos) = cached.unknown_indices.binary_search(&flipped[0]) {
                                    cached.unknown_indices.remove(pos);
                                }
                            } else {
                                let unknown = &mut cached.unknown_indices;
                                let len = unknown.len();
                                let start = unknown.partition_point(|&u| u < flipped[0]);
                                let mut read = start;
                                let mut write = start;
                                let mut fi = 0usize;
                                let flen = flipped.len();
                                while read < len && fi < flen {
                                    let u = unknown[read];
                                    while fi < flen && flipped[fi] < u {
                                        fi += 1;
                                    }
                                    if fi < flen && flipped[fi] == u {
                                        fi += 1;
                                    } else {
                                        if write != read {
                                            unknown[write] = u;
                                        }
                                        write += 1;
                                    }
                                    read += 1;
                                }
                                if read < len {
                                    if write != read {
                                        unknown.copy_within(read..len, write);
                                    }
                                    write += len - read;
                                }
                                unknown.truncate(write);
                            }
                        }
                        let frontier_changed: &[usize] = if frontier_changed_overflow.is_empty() {
                            &frontier_changed_stack[..frontier_changed_len]
                        } else {
                            &frontier_changed_overflow
                        };
                        Self::update_decision_view_frontier_delta_in_place(
                            neighbors,
                            tiles,
                            &view.rules,
                            6,
                            &cached.known_indices,
                            &cached.unknown_indices,
                            frontier_changed,
                            unknown_terrain,
                        );
                        true
                    } else {
                        false
                    };
                    if !bulk_ok {
                        std::mem::swap(&mut view.map.tiles, &mut cached.view_tiles);
                        return false;
                    }
                    cached.view_tiles = view.map.tiles.clone();
                } else {
                    // Mutate `cached.view_tiles` directly before cloning for `view`:
                    // once the prior decision view has dropped, `Arc::strong_count == 1`
                    // so `Arc::make_mut` updates tiles in place with zero 540 KB copy.
                    for &(_, pos, tile, _) in patches.iter() {
                        if let Some(slot) = cached.view_tiles.get_mut(&pos) {
                            *slot = tile;
                        }
                    }
                    view.map.tiles = cached.view_tiles.clone();
                }
            } else {
                view.map.tiles = cached.view_tiles.clone();
            }
            true
        });
        if !patched_ok {
            return None;
        }
        if !pending_border_cids.is_empty() {
            cached.unseen_border_cids.extend(pending_border_cids);
        }
        for (idx, pos, owner_opt) in pending_border_tiles {
            match (
                cached
                    .unseen_border_tiles
                    .binary_search_by_key(&idx, |&(i, _, _)| i),
                owner_opt,
            ) {
                (Ok(at), Some(owner)) => cached.unseen_border_tiles[at] = (idx, pos, owner),
                (Err(at), Some(owner)) => cached.unseen_border_tiles.insert(at, (idx, pos, owner)),
                (Ok(at), None) => {
                    cached.unseen_border_tiles.remove(at);
                }
                (Err(_), None) => {}
            }
        }
        for (pos, sp_opt) in pending_foreign_spaceports {
            match (
                cached
                    .foreign_spaceports
                    .binary_search_by_key(&pos, |&(_, p)| p),
                sp_opt,
            ) {
                (Ok(at), Some(cid)) => cached.foreign_spaceports[at] = (cid, pos),
                (Err(at), Some(cid)) => cached.foreign_spaceports.insert(at, (cid, pos)),
                (Ok(at), None) => {
                    cached.foreign_spaceports.remove(at);
                }
                (Err(_), None) => {}
            }
        }
        for (pos, def_opt) in pending_foreign_defending {
            match (
                cached
                    .foreign_defending_districts
                    .binary_search_by_key(&pos, |&(_, _, p)| p),
                def_opt,
            ) {
                (Ok(at), Some((cid, kind))) => {
                    cached.foreign_defending_districts[at] = (cid, kind, pos)
                }
                (Err(at), Some((cid, kind))) => {
                    cached
                        .foreign_defending_districts
                        .insert(at, (cid, kind, pos));
                }
                (Ok(at), None) => {
                    cached.foreign_defending_districts.remove(at);
                }
                (Err(_), None) => {}
            }
        }
        for (idx, pos, add) in pending_major_borders {
            if add {
                if let Err(at) = cached.unseen_major_border_indices.binary_search(&idx) {
                    cached.unseen_major_border_indices.insert(at, idx);
                    cached.unseen_major_borders.insert(at, pos);
                }
            } else if let Ok(at) = cached.unseen_major_border_indices.binary_search(&idx) {
                cached.unseen_major_border_indices.remove(at);
                cached.unseen_major_borders.remove(at);
            }
        }
        for (idx, pos, add) in pending_closed_borders {
            if add {
                if let Err(at) = cached.closed_border_indices.binary_search(&idx) {
                    cached.closed_border_indices.insert(at, idx);
                    cached.closed_borders.insert(at, pos);
                }
            } else if let Ok(at) = cached.closed_border_indices.binary_search(&idx) {
                cached.closed_border_indices.remove(at);
                cached.closed_borders.remove(at);
            }
        }
        if wonders_dirty {
            cached.tile_wonders.clear();
            cached.tile_wonder_indices.clear();
            for (idx, src) in src_tiles.iter().enumerate() {
                if let Some(wonder) = src.wonder {
                    cached.tile_wonders.push(wonder);
                    cached.tile_wonder_indices.push(idx);
                }
            }
        }
        cached.src_write_chain = src_write_chain;
        cached.mem_epoch = mem_epoch;
        cached.visible_bits = cur_bits.clone();
        cached.max_fallout_until = patch_max_fallout;
        Some(RedactedViewTilesResult {
            tile_wonders: cached.tile_wonders.clone(),
            foreign_spaceports: cached.foreign_spaceports.clone(),
            foreign_defending_districts: cached.foreign_defending_districts.clone(),
            unseen_major_borders: cached.unseen_major_borders.clone(),
            closed_borders: cached.closed_borders.clone(),
            view_tiles_delta: (!delta_entries.is_empty()).then_some(ViewTilesDelta {
                prev_chain: prev_view_chain,
                entries: delta_entries,
                force_global_reset: delta_force_global,
            }),
            max_fallout_until: cached.max_fallout_until,
        })
    }

    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn build_redacted_view_tiles_fresh<'a>(
        &self,
        target_map: &mut WorldMap,
        view_rules: &Arc<Rules>,
        view_cities: &Cities,
        pid: usize,
        visible: &impl SightSet,
        any_hidden_res: bool,
        resource_hidden: &impl Fn(Name) -> bool,
        remembered_source: &RememberedTileSource<'a>,
    ) -> FreshRedactedViewTiles {
        // Redacting into a fresh tile buffer preserves tile order without
        // first memmoving the entire shared `Arc<Vec<Tile>>` via `make_mut`
        // only to overwrite every non-visible tile.
        let mut tile_wonders: Vec<Name> = Vec::new();
        let mut tile_wonder_indices: Vec<usize> = Vec::new();
        let mut foreign_spaceports: Vec<(u32, Pos)> = Vec::new();
        let mut foreign_defending_districts: Vec<(u32, Name, Pos)> = Vec::new();
        let mut unseen_major_borders: Vec<Pos> = Vec::new();
        let mut unseen_major_border_indices: Vec<usize> = Vec::new();
        let mut closed_borders: Vec<Pos> = Vec::new();
        let mut closed_border_indices: Vec<usize> = Vec::new();
        let mut unseen_border_cids: Vec<(u32, Option<usize>)> = Vec::new();
        let mut unseen_border_tiles: Vec<(usize, Pos, usize)> = Vec::new();
        let (mut unknown_indices, mut known_indices) =
            VIEW_INDEX_SCRATCH.with(|s| std::mem::take(&mut *s.borrow_mut()));
        unknown_indices.clear();
        known_indices.clear();
        let view_names = ViewNames::get();
        let unknown_terrain = view_names.unknown;
        let mut unknown_template = Tile::new((0, 0));
        unknown_template.terrain = unknown_terrain;
        let spaceport = view_names.spaceport;
        let encampment = view_names.encampment;
        let mut border_masks: Option<(u64, u64)> = None;
        let src_tiles = self.map.tiles.values().as_slice();
        let tile_count = src_tiles.len();
        // Both `src_tiles` and `remembered_source` (`TileMemory::iter()` /
        // `BTreeMap::iter()`) are strictly ordered by ascending `Pos`. A single
        // two-pointer sorted merge resolves unseen remembered tiles in O(1)
        // sequential comparisons with zero scratch allocation, zero coordinate
        // hashing/folding, and zero scatter/gather writes.
        enum MemCursor<'a> {
            Own(crate::world::TileMemoryIter<'a>),
            Merged(std::collections::btree_map::Iter<'a, Pos, (u32, &'a RememberedTile)>),
        }
        impl<'a> MemCursor<'a> {
            #[inline]
            fn next_entry(&mut self) -> Option<(Pos, &'a RememberedTile)> {
                match self {
                    Self::Own(it) => it.next().map(|(&pos, entry)| (pos, entry)),
                    Self::Merged(it) => it.next().map(|(&pos, &(_, entry))| (pos, entry)),
                }
            }
        }
        let mut mem_cursor = match remembered_source {
            RememberedTileSource::Own(memory) => MemCursor::Own(memory.iter()),
            RememberedTileSource::Merged(map) => MemCursor::Merged(map.iter()),
        };
        let mut mem_next = mem_cursor.next_entry();
        let mut new_tiles = Vec::with_capacity(tile_count);
        let mut max_fallout_until = 0u32;
        for (index, src) in src_tiles.iter().enumerate() {
            if let Some(wonder) = src.wonder {
                tile_wonders.push(wonder);
                tile_wonder_indices.push(index);
            }
            let pos = src.pos;
            let (mut tile, is_seen, remembered_owner) = if visible.sees_index(index, pos) {
                let mut tile = *src;
                // Strategic resources below our discovery technology must not
                // become visible merely because the model knows their type.
                if any_hidden_res && tile.resource.is_some_and(resource_hidden) {
                    tile.resource = None;
                }
                if tile.terrain == unknown_terrain {
                    unknown_indices.push(index);
                } else {
                    known_indices.push(index);
                }
                (tile, true, None)
            } else {
                while let Some((mpos, _)) = mem_next {
                    if mpos < pos {
                        mem_next = mem_cursor.next_entry();
                    } else {
                        break;
                    }
                }
                if let Some((mpos, known_entry)) = mem_next {
                    if mpos == pos {
                        mem_next = mem_cursor.next_entry();
                        let mut tile = known_entry.tile;
                        if any_hidden_res && tile.resource.is_some_and(resource_hidden) {
                            tile.resource = None;
                        }
                        if tile.terrain == unknown_terrain {
                            unknown_indices.push(index);
                        } else {
                            known_indices.push(index);
                        }
                        (tile, false, known_entry.owner)
                    } else {
                        let mut tile = unknown_template;
                        tile.pos = pos;
                        unknown_indices.push(index);
                        new_tiles.push(tile);
                        // A probe is an assumption, never knowledge of hidden terrain.
                        continue;
                    }
                } else {
                    let mut tile = unknown_template;
                    tile.pos = pos;
                    unknown_indices.push(index);
                    new_tiles.push(tile);
                    // A probe is an assumption, never knowledge of hidden terrain.
                    continue;
                }
            };
            if let Some(cid) = tile.owner_city {
                if let Some(city_owner) = view_cities.owner_of(cid) {
                    if city_owner != pid {
                        if let Some(kind) = tile.district {
                            if kind == spaceport {
                                foreign_spaceports.push((cid, pos));
                            }
                            if self.district_has_defenses(kind)
                                && !self.district_is_family(kind, encampment)
                            {
                                foreign_defending_districts.push((cid, kind, pos));
                            }
                        }
                    }
                } else {
                    let owner = if is_seen {
                        let o = self.cities.owner_of(cid);
                        if !unseen_border_cids.iter().any(|&(id, _)| id == cid) {
                            unseen_border_cids.push((cid, o));
                        }
                        o
                    } else {
                        remembered_owner
                    };
                    tile.owner_city = None;
                    if let Some(owner) = owner.filter(|owner| *owner != pid) {
                        unseen_border_tiles.push((index, pos, owner));
                        if owner < 64 {
                            let (major_mask, closed_mask) =
                                *border_masks.get_or_insert_with(|| {
                                    let mut mm = 0u64;
                                    let mut cm = 0u64;
                                    let lim = self.players.len().min(64);
                                    for o in 0..lim {
                                        if o == pid {
                                            continue;
                                        }
                                        let p = &self.players[o];
                                        if p.is_major() {
                                            mm |= 1u64 << o;
                                        }
                                        if !self.is_at_war(pid, o) && !self.has_open_borders(pid, o)
                                        {
                                            cm |= 1u64 << o;
                                        }
                                    }
                                    (mm, cm)
                                });
                            let bit = 1u64 << owner;
                            if (major_mask & bit) != 0 {
                                unseen_major_borders.push(pos);
                                unseen_major_border_indices.push(index);
                            }
                            if (closed_mask & bit) != 0 {
                                closed_borders.push(pos);
                                closed_border_indices.push(index);
                            }
                        } else {
                            if self.players[owner].is_major() {
                                unseen_major_borders.push(pos);
                                unseen_major_border_indices.push(index);
                            }
                            if !self.is_at_war(pid, owner) && !self.has_open_borders(pid, owner) {
                                closed_borders.push(pos);
                                closed_border_indices.push(index);
                            }
                        }
                    }
                }
            }
            if tile.fallout_until > max_fallout_until {
                max_fallout_until = tile.fallout_until;
            }
            new_tiles.push(tile);
        }
        target_map.tiles.replace_tiles_in_order(new_tiles);
        Self::grow_decision_view_frontier_on_map(
            target_map,
            view_rules,
            6,
            &known_indices,
            &unknown_indices,
        );
        FreshRedactedViewTiles {
            res: RedactedViewTilesResult {
                tile_wonders,
                foreign_spaceports,
                foreign_defending_districts,
                unseen_major_borders,
                closed_borders,
                view_tiles_delta: None,
                max_fallout_until,
            },
            unseen_border_cids,
            unseen_border_tiles,
            unseen_major_border_indices,
            closed_border_indices,
            tile_wonder_indices,
            unknown_indices,
            known_indices,
        }
    }

    fn sync_view_modeled_tiles(
        &self,
        view: &Game,
        pid: usize,
        rules_ptr: usize,
        need_route_walk: bool,
        view_tiles_delta: Option<&ViewTilesDelta>,
    ) -> (u64, u64) {
        let cur_chain = view.map.tiles.write_chain();
        let mut cache_guard = self.query_memo.public_city_rates.borrow_mut();
        let cache = &mut *cache_guard;
        if cache.view_modeled.len() <= pid {
            cache.view_modeled.resize_with(pid + 1, || None);
        }
        let slot = cache.view_modeled[pid].get_or_insert_with(CachedViewModeled::default);
        let reset_all = |slot: &mut CachedViewModeled, cur_chain: u64| -> (u64, u64) {
            slot.own = None;
            slot.rivals.clear();
            slot.own_city_tile_epoch.clear();
            slot.own_shared_tile_epoch = slot.own_shared_tile_epoch.wrapping_add(1);
            slot.own_tile_epoch = slot.own_tile_epoch.wrapping_add(1);
            slot.last_view_tiles_chain = cur_chain;
            (slot.own_shared_tile_epoch, slot.own_tile_epoch)
        };
        if slot.rules_ptr != rules_ptr {
            slot.rules_ptr = rules_ptr;
            return reset_all(slot, cur_chain);
        }
        if slot.last_view_tiles_chain == cur_chain {
            return (slot.own_shared_tile_epoch, slot.own_tile_epoch);
        }
        let single_writes_opt: Option<&[(u64, u64, Option<Pos>)]>;
        let delta_entries_opt: Option<&[(Pos, Option<u32>, u8)]>;
        if let Some(delta) = view_tiles_delta.filter(|d| d.prev_chain == slot.last_view_tiles_chain)
        {
            if delta.force_global_reset {
                return reset_all(slot, cur_chain);
            }
            delta_entries_opt = Some(delta.entries.as_slice());
            single_writes_opt = None;
        } else if let Some(w) = view
            .map
            .tiles
            .single_writes_since_chain(slot.last_view_tiles_chain)
            .filter(|w| w.iter().all(|&(_, _, p)| p.is_some()))
        {
            delta_entries_opt = None;
            single_writes_opt = Some(w);
        } else {
            return reset_all(slot, cur_chain);
        }
        slot.last_view_tiles_chain = cur_chain;
        let tf_table = TerrainFlagsTable::get(&view.rules);
        let view_names = ViewNames::get();
        let feitoria = view_names.feitoria;
        let national_park = view_names.national_park;
        let amani = view_names.amani;
        let monopolies_mode = !view.game_modes.is_empty() && view.game_mode("monopolies");
        let pid_has_promoted_amani = view.players[pid]
            .governor_roster
            .get(amani)
            .is_some_and(|st| st.city.is_some() && !st.promotions.is_empty());
        let mut own_shared_dirty = false;
        let mut own_dirty = false;
        let mut any_rival = slot.rivals.iter().any(Option::is_some);
        let written_len = delta_entries_opt
            .map(<[(Pos, Option<u32>, u8)]>::len)
            .unwrap_or_else(|| single_writes_opt.map_or(0, <[(u64, u64, Option<Pos>)]>::len));
        for wi in 0..written_len {
            let (pos, old_owner_city, old_flags) = if let Some(s) = delta_entries_opt {
                s[wi]
            } else {
                (single_writes_opt.unwrap()[wi].2.unwrap(), None, 0u8)
            };
            let Some(tile) = view.map.get(pos) else {
                return reset_all(slot, cur_chain);
            };
            let owner_city_obj = tile.owner_city.and_then(|cid| view.cities.get(&cid));
            let old_owner_city_obj = old_owner_city
                .filter(|&ocid| Some(ocid) != tile.owner_city)
                .and_then(|cid| view.cities.get(&cid));
            let minor_owner =
                owner_city_obj.and_then(|c| view.players[c.owner].is_minor.then_some(c.owner));
            let old_minor_owner =
                old_owner_city_obj.and_then(|c| view.players[c.owner].is_minor.then_some(c.owner));
            let non_bonus_resource = tile.resource.is_some_and(|r| {
                tf_table
                    .resource_non_bonus
                    .get(r.id() as usize)
                    .copied()
                    .unwrap_or(false)
            });
            let any_non_bonus = non_bonus_resource || (old_flags & VIEW_DELTA_OLD_NON_BONUS) != 0;
            let any_resource =
                tile.resource.is_some() || (old_flags & VIEW_DELTA_OLD_ANY_RESOURCE) != 0;
            let is_national_park = tile.improvement == Some(national_park);
            let is_route_gold_wonder = tile.wonder.is_some_and(|w| {
                tf_table
                    .wonder_is_route_gold
                    .get(w.id() as usize)
                    .copied()
                    .unwrap_or(false)
            });
            // Distant impassable terrain/features only have non-local impact via
            // `route_walk`, which is invoked only when `need_route_walk` is true.
            let global_impact = tile.submerged
                || tile.improvement == Some(feitoria)
                || is_route_gold_wonder
                || (is_national_park && owner_city_obj.is_none())
                || (monopolies_mode && any_non_bonus)
                || (need_route_walk
                    && (tile.feature.is_some_and(|f| {
                        tf_table
                            .impassable_feature
                            .get(f.id() as usize)
                            .copied()
                            .unwrap_or(false)
                    }) || (tf_table
                        .terrain_flags
                        .get(tile.terrain.id() as usize)
                        .copied()
                        .unwrap_or(0)
                        & VIEW_T_PASSABLE)
                        == 0));
            if global_impact {
                return reset_all(slot, cur_chain);
            }
            let minor_suz = minor_owner.and_then(|m| view.suzerain_of(m));
            let old_minor_suz = old_minor_owner.and_then(|m| view.suzerain_of(m));
            let is_shared_district = tile.district.is_some_and(|d| {
                tf_table
                    .district_is_shared
                    .get(d.id() as usize)
                    .copied()
                    .unwrap_or(false)
            });
            let is_power_tile = tile.improvement.is_some_and(|imp| {
                tf_table
                    .improvement_has_power
                    .get(imp.id() as usize)
                    .copied()
                    .unwrap_or(false)
            });
            if !own_shared_dirty {
                if let Some(c) = owner_city_obj.filter(|c| c.owner == pid) {
                    own_dirty = true;
                    let ep = slot.own_city_tile_epoch.entry(c.id).or_insert(0);
                    *ep = ep.wrapping_add(1);
                    if is_shared_district
                        || is_power_tile
                        || is_national_park
                        || tile.wonder.is_some()
                    {
                        own_shared_dirty = true;
                    }
                }
                if let Some(c) = old_owner_city_obj.filter(|c| c.owner == pid) {
                    own_dirty = true;
                    let ep = slot.own_city_tile_epoch.entry(c.id).or_insert(0);
                    *ep = ep.wrapping_add(1);
                    if (old_flags & VIEW_DELTA_OLD_SHARED) != 0 {
                        own_shared_dirty = true;
                    }
                }
                if !own_shared_dirty && !own_dirty {
                    let amani_hit = any_resource
                        && pid_has_promoted_amani
                        && (minor_owner.is_some() || old_minor_owner.is_some())
                        && view
                            .amani_city_state_for_effect(pid, "luxury_resources")
                            .is_some_and(|(_, am)| {
                                minor_owner == Some(am) || old_minor_owner == Some(am)
                            });
                    let suz_hit =
                        any_resource && (minor_suz == Some(pid) || old_minor_suz == Some(pid));
                    let deal_hit = any_non_bonus
                        && !view.active_trade_deals.is_empty()
                        && view
                            .active_trade_deals
                            .iter()
                            .any(|d| d.ends > view.turn && (d.from == pid || d.to == pid));
                    if suz_hit || amani_hit || deal_hit {
                        own_dirty = true;
                    }
                }
                if !own_shared_dirty {
                    if !view.routes.is_empty()
                        && (tile.owner_city.is_some() || old_owner_city.is_some())
                    {
                        for r in &view.routes {
                            if tile.owner_city == Some(r.dest) || old_owner_city == Some(r.dest) {
                                own_dirty = true;
                                let ep = slot.own_city_tile_epoch.entry(r.origin).or_insert(0);
                                *ep = ep.wrapping_add(1);
                            }
                        }
                    }
                    view.cities.with_ids_for_owner(pid, |cids| {
                        for &cid in cids {
                            if view.wdist_capped(view.cities[&cid].pos, pos, 5) <= 5 {
                                own_dirty = true;
                                let ep = slot.own_city_tile_epoch.entry(cid).or_insert(0);
                                *ep = ep.wrapping_add(1);
                            }
                        }
                    });
                }
            }
            if any_rival {
                for city in [owner_city_obj, old_owner_city_obj].into_iter().flatten() {
                    if city.owner != pid {
                        if let Some(entry) = slot.rivals.get_mut(city.owner) {
                            *entry = None;
                        }
                    }
                }
                if any_resource {
                    for suz in [minor_suz, old_minor_suz].into_iter().flatten() {
                        if suz != pid {
                            if let Some(entry) = slot.rivals.get_mut(suz) {
                                *entry = None;
                            }
                        }
                    }
                }
                if any_non_bonus && !view.active_trade_deals.is_empty() {
                    for deal in &view.active_trade_deals {
                        if deal.ends > view.turn {
                            let counterparty = if deal.from == pid { deal.to } else { deal.from };
                            if let Some(entry) = slot.rivals.get_mut(counterparty) {
                                *entry = None;
                            }
                        }
                    }
                }
                for (other, entry) in slot.rivals.iter_mut().enumerate() {
                    if entry.is_none() {
                        continue;
                    }
                    let nearby = view.cities.with_ids_for_owner(other, |cids| {
                        cids.iter()
                            .any(|cid| view.wdist_capped(view.cities[cid].pos, pos, 5) <= 5)
                    });
                    if nearby {
                        *entry = None;
                    }
                }
                any_rival = slot.rivals.iter().any(Option::is_some);
            }
            if own_shared_dirty && !any_rival {
                break;
            }
        }
        if own_shared_dirty {
            slot.own = None;
            slot.own_city_tile_epoch.clear();
            slot.own_shared_tile_epoch = slot.own_shared_tile_epoch.wrapping_add(1);
            slot.own_tile_epoch = slot.own_tile_epoch.wrapping_add(1);
        } else if own_dirty {
            slot.own_tile_epoch = slot.own_tile_epoch.wrapping_add(1);
        }
        (slot.own_shared_tile_epoch, slot.own_tile_epoch)
    }

    fn hash_view_public_city(view: &Game, h: &mut StampMix, c: &City, need_follower_counts: bool) {
        h.u64(u64::from(c.id));
        h.usize(c.owner);
        h.pos(c.pos);
        h.u64(c.pop as i64 as u64);
        h.bool(c.is_capital);
        h.usize(c.original_owner);
        h.u64(c.occupied_from.map_or(u64::MAX, |o| o as u64));
        h.bool(c.encampment_pillaged);
        h.bool(c.center_pillaged);
        h.usize(c.districts.len());
        for &(d, ref positions) in &c.districts.0 {
            for &dpos in positions {
                h.u64(u64::from(d.id()));
                h.pos(dpos);
            }
        }
        h.usize(c.defending_districts.len());
        for d in &c.defending_districts {
            h.u64(u64::from(d.kind.id()));
            h.pos(d.pos);
            h.bool(d.pillaged);
        }
        if need_follower_counts {
            h.u64(c.atheist_pressure.to_bits());
            h.usize(c.pressure.len());
            for (rel, amt) in &c.pressure {
                h.bytes(rel.as_bytes());
                h.u64(amt.to_bits());
            }
        } else if let Some(rel) = view.city_religion(c) {
            h.bytes(rel.as_bytes());
        } else {
            h.u64(0);
        }
        // As in `public_city_rates_cities_stamp`.
        if view.gains_every_follower_belief(c.owner) {
            for religion in view.religions_followed_in(c) {
                h.bytes(religion.as_bytes());
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn view_own_modeled_stamps(
        view: &Game,
        pid: usize,
        own_shared_empire_stamp: u64,
        own_full_stamp: u64,
        view_suzerains_stamp: u64,
        own_shared_tile_epoch: u64,
        own_tile_epoch: u64,
        need_route_walk: bool,
        need_follower_counts: bool,
    ) -> (u64, u64) {
        let mut base = StampMix::new(0x766f_776e_3031);
        base.u64(own_shared_tile_epoch);
        base.u64(view_suzerains_stamp);
        if view.game_mode("monopolies") {
            for city in view.cities.values() {
                if city.owner != pid {
                    Self::hash_view_public_city(view, &mut base, city, need_follower_counts);
                }
            }
        } else if !view.routes.is_empty() {
            if need_route_walk {
                base.u64(view.cities.location_stamp());
            }
            for r in &view.routes {
                if let Some(city) = view.cities.get(&r.dest) {
                    if city.owner != pid {
                        Self::hash_view_public_city(view, &mut base, city, need_follower_counts);
                        let dp = &view.players[city.owner];
                        base.bytes(dp.civ.as_bytes());
                        base.bool(dp.is_minor);
                        base.bool(dp.is_barbarian);
                    }
                }
            }
        }
        let base_hash = base.finish();
        let mut sh = StampMix::new(base_hash);
        sh.u64(own_shared_empire_stamp);
        let mut fh = StampMix::new(base_hash);
        fh.u64(own_tile_epoch);
        fh.u64(own_full_stamp);
        (sh.finish(), fh.finish())
    }

    #[allow(clippy::too_many_arguments)]
    fn view_rival_modeled_stamp(
        view: &Game,
        pid: usize,
        other: usize,
        global_stamp: u64,
        view_suzerains_stamp: u64,
        own_rates_stamp: Option<u64>,
        rctx: &ViewRivalStampCtx,
        unit_is_military: &[bool],
        need_follower_counts: bool,
    ) -> u64 {
        let mut h = StampMix::new(global_stamp);
        h.usize(other);
        h.u64(view_suzerains_stamp);
        let handicap_hash = if !view.seat_cheat_levels.is_empty() {
            Self::hash_yields(view.handicap_yield_pct(other))
        } else if !view.takes_handicap(other) || view.is_human_seat(other) {
            0u64
        } else {
            match rctx.default_ai_handicap_hash.get() {
                Some(cached) => cached,
                None => {
                    let computed = Self::hash_yields(view.handicap_yield_pct(other));
                    rctx.default_ai_handicap_hash.set(Some(computed));
                    computed
                }
            }
        };
        h.u64(handicap_hash);
        let p = &view.players[other];
        h.bytes(p.civ.as_bytes());
        h.bool(p.alive);
        h.bool(p.is_minor);
        h.bool(p.is_barbarian);
        h.bool(p.is_free_city);
        h.u64(p.team.map_or(u64::MAX, |t| t as u64));
        if let Some(gov) = p.government.as_deref() {
            h.bytes(gov.as_bytes());
        } else {
            h.u64(0);
        }
        h.bytes(p.age.as_bytes());
        if let Some(pan) = p.pantheon.as_deref() {
            h.bytes(pan.as_bytes());
        } else {
            h.u64(0);
        }
        if let Some(rel) = p.religion.as_deref() {
            h.bytes(rel.as_bytes());
        } else {
            h.u64(0);
        }
        h.usize(p.religion_beliefs.len());
        for &b in &p.religion_beliefs {
            h.u64(u64::from(b.id()));
        }
        h.usize(p.envoys.len());
        for &(m, cnt) in &p.envoys {
            h.usize(m);
            h.u64(cnt as u64);
        }
        let mut allied_or_routed_with_pid = rctx.routed_with_pid[other];
        if let Some(al) = p.alliances.get(&pid) {
            let active = al.ends > view.turn;
            h.bytes(al.kind.as_bytes());
            h.u64(al.level as i64 as u64);
            h.bool(active);
            if active {
                allied_or_routed_with_pid = true;
            }
        } else {
            h.u64(0);
        }
        let suzerain = if p.is_city_state() {
            rctx.suzerain_of_minor[other]
        } else {
            None
        };
        h.u64(suzerain.map_or(u64::MAX, |s| s as u64));
        h.u64(rctx.at_war_stamp[other].finish());
        if let Some(s) = suzerain {
            h.u64(rctx.at_war_stamp[s].finish());
        }
        h.u64(rctx.deals_stamp[other].finish());
        h.u64(rctx.routes_stamp[other].finish());
        if allied_or_routed_with_pid {
            h.u64(own_rates_stamp.unwrap_or(u64::MAX));
            if own_rates_stamp.is_none() {
                h.u64(view.players.seat_epoch(pid).unwrap_or(u64::MAX));
                h.u64(view.cities.generation());
            }
        }
        view.cities.with_ids_for_owner(other, |cids| {
            h.usize(cids.len());
            for &cid in cids {
                let c = &view.cities[&cid];
                Self::hash_view_public_city(view, &mut h, c, need_follower_counts);
                let occupants = view
                    .map
                    .tiles
                    .index_of(c.pos)
                    .map(|idx| view.occ.get_index(idx))
                    .unwrap_or(&[]);
                let has_garrison = occupants.iter().any(|id| {
                    let u = &view.units[id];
                    u.owner == other
                        && unit_is_military
                            .get(u.kind.id() as usize)
                            .copied()
                            .unwrap_or(false)
                });
                h.bool(has_garrison);
            }
        });
        h.finish()
    }

    /// True when empire-wide inputs to `pid`'s own city yields match between
    /// `self` and `view` (modulo per-city luxury allotment, routes, and local tiles).
    fn can_bridge_own_yields_to_view(
        &self,
        view: &Game,
        pid: usize,
        any_hidden_unit_on_own_tile: bool,
    ) -> bool {
        if any_hidden_unit_on_own_tile || self.game_mode("monopolies") {
            return false;
        }
        let player = &self.players[pid];
        if player.alliances.values().any(|a| a.ends > self.turn) {
            return false;
        }
        for m in self.players.iter() {
            if !m.is_city_state() {
                continue;
            }
            let s_suz = self.suzerain_of(m.id);
            let v_suz = view.suzerain_of(m.id);
            if (s_suz == Some(pid) || v_suz == Some(pid))
                && (s_suz != v_suz || m.alive != view.players[m.id].alive)
            {
                return false;
            }
            let s_env = self.envoys_at(pid, m.id);
            let v_env = view.envoys_at(pid, m.id);
            if s_env != v_env
                || (s_env > 0 && self.is_at_war(pid, m.id) != view.is_at_war(pid, m.id))
            {
                return false;
            }
        }
        true
    }

    /// True when `view` sees identical local tile and route inputs to `self` for
    /// `pid`'s own city `cid`, guaranteeing `view.city_yields(cid) == self.city_yields(cid)`.
    fn own_city_view_equiv(
        &self,
        view: &Game,
        pid: usize,
        cid: u32,
        need_route_walk: bool,
        temple_artemis: Name,
    ) -> bool {
        let city = &self.cities[&cid];
        if city.wonders.contains_key(&temple_artemis) {
            return false;
        }
        for r in &self.routes {
            if r.dest == cid && r.owner != pid {
                return false;
            }
            if r.origin == cid && (need_route_walk || view.cities.owner_of(r.dest) != Some(pid)) {
                return false;
            }
        }
        let src_tiles = self.map.tiles.values().as_slice();
        let view_tiles = view.map.tiles.values().as_slice();
        if src_tiles.len() != view_tiles.len() {
            return false;
        }
        let Some(adj) = self.map.cached_neighbor_indices() else {
            return false;
        };
        let check_with_nbrs = |pos: Pos| -> bool {
            let Some(idx) = self.map.tiles.index_of(pos) else {
                return false;
            };
            if !src_tiles[idx].same_contents(&view_tiles[idx]) {
                return false;
            }
            for &nb in adj[idx].as_slice() {
                let nb = nb as usize;
                if !src_tiles[nb].same_contents(&view_tiles[nb]) {
                    return false;
                }
            }
            true
        };
        for &pos in &city.owned_tiles {
            if !check_with_nbrs(pos) {
                return false;
            }
        }
        for (_, positions) in &city.districts.0 {
            for &dpos in positions {
                if !check_with_nbrs(dpos) {
                    return false;
                }
            }
        }
        for &wpos in city.wonders.values() {
            if !check_with_nbrs(wpos) {
                return false;
            }
        }
        true
    }

    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn compute_or_reuse_view_modeled(
        &self,
        view: &mut Game,
        pid: usize,
        own_cities: &[u32],
        observed_own: &[crate::rules::Yields],
        mut self_kept_opt: Option<&mut (KeptDerivations, u64)>,
        self_lux_for_bridge: Option<&BTreeMap<u32, i64>>,
        any_hidden_unit_on_own_tile: bool,
        met_others: &[usize],
        has_view_city: &[bool],
        met_minors: &[usize],
        carry_yields: bool,
        rates_ctx: Option<&ViewRatesContext>,
        own_resolved_stamps: Option<OwnerRatesStamp>,
        own_city_sigs: &[(u32, u64)],
        view_has_route_gold_wonder: bool,
        view_tiles_delta: Option<&ViewTilesDelta>,
    ) -> ViewModeledSweep {
        let Some(ctx) = rates_ctx else {
            let _memo = view.query_memo();
            let own: Vec<(u32, crate::rules::Yields)> = own_cities
                .iter()
                .map(|id| (*id, view.city_yields(*id)))
                .collect();
            let others: Vec<(usize, (f64, f64))> = met_others
                .iter()
                .map(|&other| {
                    let rate = if has_view_city[other] {
                        view.public_science_and_culture(other)
                    } else {
                        let extras = view.player_yield_extras_inner(other, false);
                        (extras.science, extras.culture)
                    };
                    (other, rate)
                })
                .collect();
            return (own, others);
        };

        let rules_ptr = Arc::as_ptr(&self.rules) as usize;
        let need_route_walk = !view.routes.is_empty() && {
            view_has_route_gold_wonder || {
                let tp = view.trading_post_route_ctx(pid);
                tp.free_own_posts || tp.has_foreign_posts
            }
        };
        let (own_shared_tile_epoch, own_tile_epoch) =
            self.sync_view_modeled_tiles(view, pid, rules_ptr, need_route_walk, view_tiles_delta);

        let mut rctx = VIEW_RIVAL_STAMP_CTX.with(|cell| std::mem::take(&mut *cell.borrow_mut()));
        let view_suzerains_stamp = rctx.populate(view, met_minors);

        // 1. Own modeled yields on `view`
        let own_need_followers = ctx.need_follower_counts(view, pid);
        let own_stamps = (!own_cities.is_empty())
            .then(|| {
                own_resolved_stamps.map(|ors| {
                    Self::view_own_modeled_stamps(
                        view,
                        pid,
                        ors.shared_empire_stamp,
                        ors.stamp,
                        view_suzerains_stamp,
                        own_shared_tile_epoch,
                        own_tile_epoch,
                        need_route_walk,
                        own_need_followers,
                    )
                })
            })
            .flatten();
        let own_hit = own_stamps.and_then(|(_, full_stamp)| {
            let cache = self.query_memo.public_city_rates.borrow();
            cache
                .view_modeled
                .get(pid)
                .and_then(Option::as_ref)
                .and_then(|vm| vm.own.as_ref())
                .filter(|e| {
                    e.rules_ptr == rules_ptr
                        && e.stamp == full_stamp
                        && (!carry_yields || e.own_kept.is_some())
                })
                .map(|e| {
                    let yields: Vec<(u32, crate::rules::Yields)> =
                        e.per_city.iter().map(|&(cid, _, _, y)| (cid, y)).collect();
                    (yields, e.own_kept.clone())
                })
        });

        let mut own_computed_to_store: Option<PendingOwnModeled> = None;
        let modeled_own: Vec<(u32, crate::rules::Yields)> = if let Some((cached_own, cached_kept)) =
            own_hit
        {
            if carry_yields {
                if let Some((kept, kept_stamp)) = cached_kept {
                    view.query_memo
                        .kept_answer_for_epoch(view.map.tiles.epoch());
                    *view.query_memo.own_yields.borrow_mut() = kept;
                    view.query_memo.own_yields_stamp.set(kept_stamp);
                }
            }
            if public_rate_audit_enabled() {
                let mut check = view.clone();
                if carry_yields {
                    check.keep_rival_yields(true);
                    check.keep_own_yields(true);
                }
                let _m = check.query_memo();
                for &(cid, y) in &cached_own {
                    let fresh = check.city_yields(cid);
                    assert_eq!(
                        (
                            y.food.to_bits(),
                            y.production.to_bits(),
                            y.gold.to_bits(),
                            y.science.to_bits(),
                            y.culture.to_bits(),
                            y.faith.to_bits(),
                        ),
                        (
                            fresh.food.to_bits(),
                            fresh.production.to_bits(),
                            fresh.gold.to_bits(),
                            fresh.science.to_bits(),
                            fresh.culture.to_bits(),
                            fresh.faith.to_bits(),
                        ),
                        "CIVVIS_PUBLIC_RATE_AUDIT view modeled_own mismatch on turn {} seat {} city {}",
                        self.turn,
                        pid,
                        cid
                    );
                }
                if carry_yields {
                    let fresh_lux = check.luxury_amenity_allocations_uncached(pid);
                    let got = view.query_memo.own_yields.borrow();
                    let exp = check.query_memo.own_yields.borrow();
                    if let Some(got_lux) = got.luxuries.get(&pid) {
                        assert_eq!(*got_lux, fresh_lux);
                    } else {
                        assert!(exp.luxuries.is_empty());
                    }
                    assert_eq!(got.plans.len(), exp.plans.len());
                }
            }
            cached_own
        } else if own_cities.is_empty() {
            Vec::new()
        } else {
            // Per-city partial hit on `CachedViewOwnModeled` when shared empire
            // state matches; compute luxury allocations once on `view` and
            // re-derive only cities whose per-city signature, view-side local
            // tile epoch, or luxury share changed.
            let sigs: Vec<(u32, u64)> = {
                let cache = self.query_memo.public_city_rates.borrow();
                let view_city_epochs = cache
                    .view_modeled
                    .get(pid)
                    .and_then(Option::as_ref)
                    .map(|vm| &vm.own_city_tile_epoch);
                let mix_view_sig = |cid: u32, csig: u64| -> u64 {
                    let v_ep = view_city_epochs
                        .and_then(|m| m.get(&cid).copied())
                        .unwrap_or(0);
                    let mut h = StampMix::new(csig);
                    h.u64(v_ep);
                    h.finish()
                };
                if !own_city_sigs.is_empty() {
                    own_city_sigs
                        .iter()
                        .map(|&(cid, csig)| (cid, mix_view_sig(cid, csig)))
                        .collect()
                } else {
                    cache
                        .entries
                        .get(pid)
                        .and_then(Option::as_ref)
                        .map(|e| {
                            e.per_city
                                .iter()
                                .map(|&(cid, csig, _, _)| (cid, mix_view_sig(cid, csig)))
                                .collect()
                        })
                        .unwrap_or_default()
                }
            };
            let has_partial = own_stamps
                .filter(|_| !sigs.is_empty() && !view.game_mode("monopolies"))
                .is_some_and(|(shared_stamp, _)| {
                    let cache = self.query_memo.public_city_rates.borrow();
                    cache
                        .view_modeled
                        .get(pid)
                        .and_then(Option::as_ref)
                        .and_then(|vm| vm.own.as_ref())
                        .is_some_and(|e| {
                            e.rules_ptr == rules_ptr
                                && e.shared_empire_stamp == shared_stamp
                                && e.per_city.len() == sigs.len()
                                && (!carry_yields || e.own_kept.is_some())
                                && e.per_city.iter().zip(&sigs).all(|(a, b)| a.0 == b.0)
                        })
                });
            let (own, view_lux_opt): OwnModeledWithLux = if has_partial {
                let _memo = view.query_memo();
                let view_lux = crate::game::remembered(&view.query_memo.lux_alloc, pid, || {
                    view.luxury_amenity_allocations_uncached(pid)
                });
                let shared_stamp = own_stamps.unwrap().0;
                let partial = {
                    let cache = self.query_memo.public_city_rates.borrow();
                    cache
                        .view_modeled
                        .get(pid)
                        .and_then(Option::as_ref)
                        .and_then(|vm| vm.own.as_ref())
                        .filter(|e| {
                            e.rules_ptr == rules_ptr
                                && e.shared_empire_stamp == shared_stamp
                                && e.per_city.len() == sigs.len()
                        })
                        .map(|e| {
                            let mut slots = Vec::with_capacity(sigs.len());
                            let mut changed_cids = Vec::new();
                            for (i, &(cid, csig)) in sigs.iter().enumerate() {
                                let cur_lux = view_lux.get(&cid).copied().unwrap_or(0);
                                let prev = e.per_city[i];
                                if prev.0 == cid && prev.1 == csig && prev.2 == cur_lux {
                                    slots.push((cid, Some(prev.3)));
                                } else {
                                    slots.push((cid, None));
                                    changed_cids.push(cid);
                                }
                            }
                            (slots, changed_cids, e.own_kept.clone())
                        })
                };
                if let Some((slots, changed_cids, kept_opt)) = partial {
                    let mut had_lux_seeded = false;
                    if carry_yields {
                        if let Some((mut kept, kept_stamp)) = kept_opt {
                            for &cid in &changed_cids {
                                kept.yields.remove(&cid);
                                kept.plans.remove(&cid);
                                kept.housing.remove(&cid);
                                kept.district_yields.remove(&cid);
                                kept.local_amenities.remove(&cid);
                            }
                            kept.luxuries.insert(pid, view_lux.clone());
                            // The empire's luxury names are the empire's, not
                            // a city's: a changed city can add one (a new
                            // Quarry on Gypsum), so the cached set goes with
                            // the split it was derived beside.
                            kept.luxury_names.clear();
                            had_lux_seeded = true;
                            {
                                let am_borrow = view.query_memo.amenities.borrow();
                                if let Some(am_map) = am_borrow.as_ref() {
                                    for &(cid, _) in &sigs {
                                        if let Some(&am) = am_map.get(&cid) {
                                            kept.local_amenities.insert(cid, am);
                                        }
                                    }
                                }
                            }
                            view.query_memo
                                .kept_answer_for_epoch(view.map.tiles.epoch());
                            *view.query_memo.own_yields.borrow_mut() = kept;
                            view.query_memo.own_yields_stamp.set(kept_stamp);
                        }
                    }
                    let temple_artemis = crate::name!("temple_artemis");
                    let can_bridge_emp = !changed_cids.is_empty()
                        && self.can_bridge_own_yields_to_view(
                            view,
                            pid,
                            any_hidden_unit_on_own_tile,
                        );
                    let self_lux_ref = can_bridge_emp.then(|| {
                        self_lux_for_bridge.cloned().unwrap_or_else(|| {
                            crate::game::remembered(&self.query_memo.lux_alloc, pid, || {
                                self.luxury_amenity_allocations_uncached(pid)
                            })
                        })
                    });
                    let mut bridged_any_partial = false;
                    let own: Vec<(u32, crate::rules::Yields)> = slots
                        .into_iter()
                        .enumerate()
                        .map(|(i, (cid, cached_y))| {
                            if let Some(y) = cached_y {
                                return (cid, y);
                            }
                            if let Some(self_lux) = self_lux_ref.as_ref() {
                                let same_lux = self_lux.get(&cid).copied().unwrap_or(0)
                                    == view_lux.get(&cid).copied().unwrap_or(0);
                                let kept_ready = !carry_yields
                                    || self_kept_opt
                                        .as_deref()
                                        .is_some_and(|(k, _)| k.plans.contains_key(&cid));
                                if same_lux
                                    && kept_ready
                                    && self.own_city_view_equiv(
                                        view,
                                        pid,
                                        cid,
                                        need_route_walk,
                                        temple_artemis,
                                    )
                                {
                                    bridged_any_partial = true;
                                    if carry_yields {
                                        if let Some((sk, sk_stamp)) = self_kept_opt.as_deref_mut() {
                                            view.query_memo
                                                .kept_answer_for_epoch(view.map.tiles.epoch());
                                            let mut vk = view.query_memo.own_yields.borrow_mut();
                                            if let Some(v) = sk.yields.remove(&cid) {
                                                vk.yields.insert(cid, v);
                                            }
                                            if let Some(v) = sk.plans.remove(&cid) {
                                                vk.plans.insert(cid, v);
                                            }
                                            if let Some(v) = sk.housing.remove(&cid) {
                                                vk.housing.insert(cid, v);
                                            }
                                            if let Some(v) = sk.local_amenities.remove(&cid) {
                                                vk.local_amenities.insert(cid, v);
                                            }
                                            if let Some(v) = sk.district_yields.remove(&cid) {
                                                vk.district_yields.insert(cid, v);
                                            }
                                            view.query_memo.own_yields_stamp.set(*sk_stamp);
                                        }
                                    }
                                    return (cid, observed_own[i]);
                                }
                            }
                            (cid, view.city_yields(cid))
                        })
                        .collect();
                    if carry_yields && bridged_any_partial && !had_lux_seeded {
                        view.query_memo
                            .own_yields
                            .borrow_mut()
                            .luxuries
                            .insert(pid, view_lux.clone());
                    }
                    if public_rate_audit_enabled() {
                        let mut check = view.clone();
                        if carry_yields {
                            check.keep_rival_yields(true);
                            check.keep_own_yields(true);
                        }
                        let _m = check.query_memo();
                        for &(cid, y) in &own {
                            let fresh = check.city_yields(cid);
                            assert_eq!(
                                (
                                    y.food.to_bits(),
                                    y.production.to_bits(),
                                    y.gold.to_bits(),
                                    y.science.to_bits(),
                                    y.culture.to_bits(),
                                    y.faith.to_bits(),
                                ),
                                (
                                    fresh.food.to_bits(),
                                    fresh.production.to_bits(),
                                    fresh.gold.to_bits(),
                                    fresh.science.to_bits(),
                                    fresh.culture.to_bits(),
                                    fresh.faith.to_bits(),
                                ),
                                "CIVVIS_PUBLIC_RATE_AUDIT partial view modeled_own mismatch on turn {} seat {} city {}",
                                self.turn,
                                pid,
                                cid
                            );
                        }
                    }
                    (own, Some(view_lux))
                } else {
                    let own = own_cities
                        .iter()
                        .map(|id| (*id, view.city_yields(*id)))
                        .collect();
                    (own, Some(view_lux))
                }
            } else {
                let _memo = view.query_memo();
                let temple_artemis = crate::name!("temple_artemis");
                let can_bridge_emp =
                    self.can_bridge_own_yields_to_view(view, pid, any_hidden_unit_on_own_tile);
                let (view_lux_opt_pre, self_lux_pre) = if can_bridge_emp {
                    let vl = crate::game::remembered(&view.query_memo.lux_alloc, pid, || {
                        view.luxury_amenity_allocations_uncached(pid)
                    });
                    let sl = self_lux_for_bridge.cloned().unwrap_or_else(|| {
                        crate::game::remembered(&self.query_memo.lux_alloc, pid, || {
                            self.luxury_amenity_allocations_uncached(pid)
                        })
                    });
                    (Some(vl), Some(sl))
                } else {
                    (None, None)
                };
                let mut any_bridged = false;
                let own: Vec<(u32, crate::rules::Yields)> = own_cities
                    .iter()
                    .enumerate()
                    .map(|(i, &cid)| {
                        if let (Some(vl), Some(sl)) =
                            (view_lux_opt_pre.as_ref(), self_lux_pre.as_ref())
                        {
                            let same_lux = sl.get(&cid).copied().unwrap_or(0)
                                == vl.get(&cid).copied().unwrap_or(0);
                            let kept_ready = !carry_yields
                                || self_kept_opt
                                    .as_deref()
                                    .is_some_and(|(k, _)| k.plans.contains_key(&cid));
                            if same_lux
                                && kept_ready
                                && self.own_city_view_equiv(
                                    view,
                                    pid,
                                    cid,
                                    need_route_walk,
                                    temple_artemis,
                                )
                            {
                                any_bridged = true;
                                if carry_yields {
                                    if let Some((sk, sk_stamp)) = self_kept_opt.as_deref_mut() {
                                        view.query_memo
                                            .kept_answer_for_epoch(view.map.tiles.epoch());
                                        let mut vk = view.query_memo.own_yields.borrow_mut();
                                        if let Some(v) = sk.yields.remove(&cid) {
                                            vk.yields.insert(cid, v);
                                        }
                                        if let Some(v) = sk.plans.remove(&cid) {
                                            vk.plans.insert(cid, v);
                                        }
                                        if let Some(v) = sk.housing.remove(&cid) {
                                            vk.housing.insert(cid, v);
                                        }
                                        if let Some(v) = sk.local_amenities.remove(&cid) {
                                            vk.local_amenities.insert(cid, v);
                                        }
                                        if let Some(v) = sk.district_yields.remove(&cid) {
                                            vk.district_yields.insert(cid, v);
                                        }
                                        view.query_memo.own_yields_stamp.set(*sk_stamp);
                                    }
                                }
                                return (cid, observed_own[i]);
                            }
                        }
                        (cid, view.city_yields(cid))
                    })
                    .collect();
                if carry_yields {
                    if let Some(vl) = view_lux_opt_pre.as_ref() {
                        view.query_memo
                            .own_yields
                            .borrow_mut()
                            .luxuries
                            .insert(pid, vl.clone());
                    }
                }
                if any_bridged && public_rate_audit_enabled() {
                    let mut check = view.clone();
                    if carry_yields {
                        check.keep_rival_yields(true);
                        check.keep_own_yields(true);
                    }
                    let _m = check.query_memo();
                    for &(cid, y) in &own {
                        let fresh = check.city_yields(cid);
                        assert_eq!(
                            (
                                y.food.to_bits(),
                                y.production.to_bits(),
                                y.gold.to_bits(),
                                y.science.to_bits(),
                                y.culture.to_bits(),
                                y.faith.to_bits(),
                            ),
                            (
                                fresh.food.to_bits(),
                                fresh.production.to_bits(),
                                fresh.gold.to_bits(),
                                fresh.science.to_bits(),
                                fresh.culture.to_bits(),
                                fresh.faith.to_bits(),
                            ),
                            "CIVVIS_PUBLIC_RATE_AUDIT bridged view modeled_own mismatch on turn {} seat {} city {}",
                            self.turn,
                            pid,
                            cid
                        );
                    }
                    if carry_yields {
                        let fresh_lux = check.luxury_amenity_allocations_uncached(pid);
                        let got = view.query_memo.own_yields.borrow();
                        let exp = check.query_memo.own_yields.borrow();
                        if let Some(got_lux) = got.luxuries.get(&pid) {
                            assert_eq!(*got_lux, fresh_lux);
                        } else {
                            assert!(exp.luxuries.is_empty());
                        }
                        assert_eq!(got.plans, exp.plans);
                        assert_eq!(got.housing, exp.housing);
                        assert_eq!(got.local_amenities, exp.local_amenities);
                        assert_eq!(got.district_yields, exp.district_yields);
                    }
                }
                let lux = view_lux_opt_pre.or_else(|| {
                    view.query_memo
                        .lux_alloc
                        .borrow()
                        .as_ref()
                        .and_then(|m| m.get(&pid).cloned())
                });
                (own, lux)
            };
            if let Some((shared_stamp, full_stamp)) = own_stamps {
                let per_city: Vec<PerCityYieldRecord> = own
                    .iter()
                    .enumerate()
                    .map(|(i, &(cid, y))| {
                        let csig = sigs
                            .get(i)
                            .filter(|&&(id, _)| id == cid)
                            .map_or(0, |&(_, s)| s);
                        let lux = view_lux_opt
                            .as_ref()
                            .and_then(|m| m.get(&cid).copied())
                            .unwrap_or(0);
                        (cid, csig, lux, y)
                    })
                    .collect();
                let kept_snap = carry_yields.then(|| {
                    (
                        view.query_memo.own_yields.borrow().clone(),
                        view.query_memo.own_yields_stamp.get(),
                    )
                });
                own_computed_to_store = Some((full_stamp, shared_stamp, per_city, kept_snap));
            }
            own
        };

        // 2. Rival modeled yields on `view`
        let unit_is_military = &TerrainFlagsTable::get(&view.rules).unit_is_military;
        let own_player_stamp = own_resolved_stamps.map(|s| s.player_stamp);
        let mut modeled_others: Vec<(usize, (f64, f64))> = Vec::with_capacity(met_others.len());
        let mut missed_rivals: Vec<(usize, usize, u64)> = Vec::new();
        for &other in met_others {
            if !has_view_city[other] {
                let rate = if view.players[other].religion.is_some()
                    && view.founder_belief_has_science_or_culture(other)
                {
                    let extras = view.founder_belief_yields(other);
                    (extras.science, extras.culture)
                } else {
                    (0.0, 0.0)
                };
                modeled_others.push((other, rate));
                continue;
            }
            let r_stamp = Self::view_rival_modeled_stamp(
                view,
                pid,
                other,
                ctx.global_stamp,
                view_suzerains_stamp,
                own_player_stamp,
                &rctx,
                unit_is_military,
                ctx.need_follower_counts(view, other),
            );
            let r_hit = {
                let cache = self.query_memo.public_city_rates.borrow();
                cache
                    .view_modeled
                    .get(pid)
                    .and_then(Option::as_ref)
                    .and_then(|vm| vm.rivals.get(other))
                    .and_then(Option::as_ref)
                    .filter(|e| {
                        e.rules_ptr == rules_ptr
                            && e.stamp == r_stamp
                            && (!carry_yields || e.has_kept)
                    })
                    .map(|e| {
                        // Rivals in `view` have empty `policies`/`attached_modifiers`,
                        // so `player_yield_extras_inner` can only be non-zero for
                        // Science/Culture when `other` has a founder belief paying
                        // Science or Culture.
                        let rate = if view.players[other].religion.is_some()
                            && view.founder_belief_has_science_or_culture(other)
                        {
                            let extras = view.founder_belief_yields(other);
                            let (mut science, mut culture) = (extras.science, extras.culture);
                            for &(s, c) in &e.city_rates {
                                science += s;
                                culture += c;
                            }
                            (science, culture)
                        } else {
                            e.rate
                        };
                        if carry_yields {
                            view.query_memo
                                .kept_answer_for_epoch(view.map.tiles.epoch());
                            let mut rv = view.query_memo.rival_yields.borrow_mut();
                            for &(cid, y) in &e.kept_yields {
                                rv.yields.insert(cid, y);
                            }
                            for (cid, p) in &e.kept_plans {
                                rv.plans.insert(*cid, p.clone());
                            }
                            if let Some(lux) = e.kept_lux.as_ref() {
                                rv.luxuries.insert(other, lux.clone());
                            }
                        }
                        rate
                    })
            };
            if let Some(rate) = r_hit {
                if public_rate_audit_enabled() {
                    let mut check = view.clone();
                    if carry_yields {
                        check.keep_rival_yields(true);
                    }
                    let fresh = check.public_science_and_culture(other);
                    assert_eq!(
                        (rate.0.to_bits(), rate.1.to_bits()),
                        (fresh.0.to_bits(), fresh.1.to_bits()),
                        "CIVVIS_PUBLIC_RATE_AUDIT view modeled_other mismatch on turn {} seat {} rival {}: cached={:?} fresh={:?}",
                        self.turn,
                        pid,
                        other,
                        rate,
                        fresh
                    );
                }
                modeled_others.push((other, rate));
            } else {
                let out_idx = modeled_others.len();
                modeled_others.push((other, (0.0, 0.0)));
                missed_rivals.push((out_idx, other, r_stamp));
            }
        }

        let mut rivals_to_store: Vec<(usize, CachedViewRivalModeled)> = Vec::new();
        if !missed_rivals.is_empty() {
            let _memo = view.query_memo();
            for (out_idx, other, r_stamp) in missed_rivals {
                let (rate, city_rates) = if view.players[other].religion.is_some()
                    && view.founder_belief_has_science_or_culture(other)
                {
                    let extras = view.founder_belief_yields(other);
                    let (mut science, mut culture) = (extras.science, extras.culture);
                    let mut city_rates: Vec<(f64, f64)> = Vec::new();
                    for cid in view.player_city_ids(other) {
                        let yields = view.city_yields(cid);
                        city_rates.push((yields.science, yields.culture));
                        science += yields.science;
                        culture += yields.culture;
                    }
                    ((science, culture), city_rates)
                } else {
                    (view.public_science_and_culture(other), Vec::new())
                };
                modeled_others[out_idx].1 = rate;
                let (kept_yields, kept_plans, kept_lux, has_kept) = if carry_yields {
                    let rv = view.query_memo.rival_yields.borrow();
                    let mut ky = Vec::new();
                    let mut kp = Vec::new();
                    view.cities.with_ids_for_owner(other, |cids| {
                        for &cid in cids {
                            if let Some(&y) = rv.yields.get(&cid) {
                                ky.push((cid, y));
                            }
                            if let Some(p) = rv.plans.get(&cid) {
                                kp.push((cid, p.clone()));
                            }
                        }
                    });
                    let kl = rv.luxuries.get(&other).cloned();
                    (ky, kp, kl, true)
                } else {
                    (Vec::new(), Vec::new(), None, false)
                };
                rivals_to_store.push((
                    other,
                    CachedViewRivalModeled {
                        rules_ptr,
                        stamp: r_stamp,
                        rate,
                        city_rates,
                        kept_yields,
                        kept_plans,
                        kept_lux,
                        has_kept,
                    },
                ));
            }
        }

        VIEW_RIVAL_STAMP_CTX.with(|cell| {
            *cell.borrow_mut() = rctx;
        });

        if own_computed_to_store.is_some() || !rivals_to_store.is_empty() {
            let mut cache_guard = self.query_memo.public_city_rates.borrow_mut();
            let cache = &mut *cache_guard;
            if cache.view_modeled.len() <= pid {
                cache.view_modeled.resize_with(pid + 1, || None);
            }
            let vm = cache.view_modeled[pid].get_or_insert_with(CachedViewModeled::default);
            vm.rules_ptr = rules_ptr;
            vm.last_view_tiles_chain = view.map.tiles.write_chain();
            if let Some((stamp, shared_empire_stamp, per_city, own_kept)) = own_computed_to_store {
                vm.own = Some(CachedViewOwnModeled {
                    rules_ptr,
                    stamp,
                    shared_empire_stamp,
                    per_city,
                    own_kept,
                });
            }
            for (other, entry) in rivals_to_store {
                if vm.rivals.len() <= other {
                    vm.rivals.resize_with(other + 1, || None);
                }
                vm.rivals[other] = Some(entry);
            }
        }

        (modeled_own, modeled_others)
    }

    /// Domain-specific exploration priors, derived only from known terrain.
    ///
    /// Every decision view ends with this, and a seat builds up to three
    /// views a turn, so it runs a few thousand times a game. What has been
    /// reached is a table in the map's own order, one flag a tile: it used
    /// to be an ordered set of positions, filled with every known tile of
    /// the domain and then searched once for every neighbour the flood
    /// looked at, twice a call, and that was 2.5% of a gene-screen game
    /// (`docs/SIMULATOR_PERFORMANCE.md`, 2026-11-15).
    ///
    /// The indexed walk must preserve even the writes that end up changing
    /// nothing. A query can depend on the order of those writes as well as
    /// on the final terrain. The ordered-set test compares both.
    pub fn grow_player_frontier(&mut self, depth: u32) {
        self.grow_player_frontier_inner(depth, true);
    }

    /// Fast frontier flood for freshly redacted decision views.
    ///
    /// Every unknown tile starts with `assumed_traversable = false` and
    /// `assumed_navigable = false`, so we short-circuit when no unknown tiles
    /// remain, seed step 1 directly from the unknown tiles bordering known
    /// land/passable-sea (avoiding walking thousands of interior known tiles
    /// and avoiding no-op write-log entries on known tiles), and only touch
    /// `unknown` tiles that actually receive a frontier flag.
    fn grow_decision_view_frontier_on_map(
        map: &mut WorldMap,
        rules: &Arc<Rules>,
        depth: u32,
        known_indices: &[usize],
        unknown_indices: &[usize],
    ) {
        if depth == 0 || unknown_indices.is_empty() || known_indices.is_empty() {
            return;
        }
        let Some((neighbors, tiles)) = map.indexed_tiles_bulk_mut() else {
            Self::grow_frontier_by_position_on_map(map, rules, depth);
            return;
        };
        Self::grow_decision_view_frontier_on_slices(
            neighbors,
            tiles,
            rules,
            depth,
            known_indices,
            unknown_indices,
        );
    }

    fn grow_decision_view_frontier_on_slices(
        neighbors: &[crate::world::NeighborIndices],
        tiles: &mut [Tile],
        rules: &Arc<Rules>,
        depth: u32,
        known_indices: &[usize],
        unknown_indices: &[usize],
    ) {
        if depth == 0 || unknown_indices.is_empty() || known_indices.is_empty() {
            return;
        }
        let tile_count = tiles.len();
        const SEEN_UNKNOWN: u8 = 4;
        FRONTIER_SCRATCH.with(|cell| {
            let mut scratch = cell.borrow_mut();
            if scratch.seen.len() < tile_count {
                scratch.seen.resize(tile_count, 0);
            }
            scratch.land_edge.clear();
            scratch.sea_edge.clear();
            scratch.next.clear();
            let FrontierScratch {
                seen,
                land_edge,
                sea_edge,
                next,
                ..
            } = &mut *scratch;
            // Mark every unknown tile in the L1-resident byte array so
            // neighbor checks skip non-unknown / deep-fog tiles without
            // fetching 160-byte `Tile` entries from `tiles`.
            for &u in unknown_indices {
                seen[u] = SEEN_UNKNOWN;
            }
            with_rules_terrain_flags(rules, |terrain_flags, impassable_feature| {
                if unknown_indices.len() <= known_indices.len() {
                    for &u in unknown_indices {
                        let mut hit_land = false;
                        let mut hit_sea = false;
                        for &nb in neighbors[u].as_slice() {
                            let nb = nb as usize;
                            if (seen[nb] & SEEN_UNKNOWN) != 0 {
                                continue;
                            }
                            let tile = &tiles[nb];
                            let tf = terrain_flags
                                .get(tile.terrain.id() as usize)
                                .copied()
                                .unwrap_or(0);
                            if tf & VIEW_T_UNKNOWN != 0 {
                                continue;
                            }
                            if tf & VIEW_T_WATER == 0 {
                                hit_land = true;
                                if hit_sea {
                                    break;
                                }
                            } else if tf & VIEW_T_PASSABLE != 0
                                && !tile.feature.is_some_and(|f| {
                                    impassable_feature
                                        .get(f.id() as usize)
                                        .copied()
                                        .unwrap_or(false)
                                })
                            {
                                hit_sea = true;
                                if hit_land {
                                    break;
                                }
                            }
                        }
                        if hit_land || hit_sea {
                            let tile = &mut tiles[u];
                            if hit_land {
                                tile.assumed_traversable = true;
                                seen[u] |= 1;
                                land_edge.push(u);
                            }
                            if hit_sea {
                                tile.assumed_navigable = true;
                                seen[u] |= 2;
                                sea_edge.push(u);
                            }
                        }
                    }
                } else {
                    for &k in known_indices {
                        // Skip interior explored tiles whose 6 neighbors are
                        // all known using only the L1-resident `seen` byte
                        // array, avoiding ~90% of 160-byte `Tile` loads and
                        // terrain/feature table lookups.
                        let nbrs = neighbors[k].as_slice();
                        if !nbrs
                            .iter()
                            .any(|&nb| (seen[nb as usize] & SEEN_UNKNOWN) != 0)
                        {
                            continue;
                        }
                        let tile = &tiles[k];
                        let tf = terrain_flags
                            .get(tile.terrain.id() as usize)
                            .copied()
                            .unwrap_or(0);
                        if tf & VIEW_T_UNKNOWN != 0 {
                            continue;
                        }
                        let bit = if tf & VIEW_T_WATER == 0 {
                            1u8
                        } else if tf & VIEW_T_PASSABLE != 0
                            && !tile.feature.is_some_and(|f| {
                                impassable_feature
                                    .get(f.id() as usize)
                                    .copied()
                                    .unwrap_or(false)
                            })
                        {
                            2u8
                        } else {
                            continue;
                        };
                        let want_mask = SEEN_UNKNOWN | bit;
                        for &nb in nbrs {
                            let nb = nb as usize;
                            if (seen[nb] & want_mask) != SEEN_UNKNOWN {
                                continue;
                            }
                            let u_tile = &mut tiles[nb];
                            if bit == 1 {
                                u_tile.assumed_traversable = true;
                                land_edge.push(nb);
                            } else {
                                u_tile.assumed_navigable = true;
                                sea_edge.push(nb);
                            }
                            seen[nb] |= bit;
                        }
                    }
                }
            });
            if depth > 1 && (!land_edge.is_empty() || !sea_edge.is_empty()) {
                for (domain, edge) in [(0usize, land_edge), (1usize, sea_edge)] {
                    if edge.is_empty() {
                        continue;
                    }
                    let bit = 1u8 << domain;
                    let want_mask = SEEN_UNKNOWN | bit;
                    for step in 1..depth {
                        let expand = step + 1 < depth;
                        next.clear();
                        for &index in edge.iter() {
                            for &neighbor in neighbors[index].as_slice() {
                                let neighbor = neighbor as usize;
                                if (seen[neighbor] & want_mask) != SEEN_UNKNOWN {
                                    continue;
                                }
                                let tile = &mut tiles[neighbor];
                                if domain == 0 {
                                    tile.assumed_traversable = true;
                                } else {
                                    tile.assumed_navigable = true;
                                }
                                seen[neighbor] |= bit;
                                if expand {
                                    next.push(neighbor);
                                }
                            }
                        }
                        if !expand || next.is_empty() {
                            break;
                        }
                        std::mem::swap(edge, next);
                    }
                }
            }
            for &u in unknown_indices {
                seen[u] = 0;
            }
        });
    }

    /// Exact local delta update of `assumed_traversable` / `assumed_navigable`
    /// when a small set of tiles flipped from `unknown` to `known` or changed
    /// `terrain`/`feature`. Only unknown tiles within `depth` unknown steps of
    /// `changed_indices` can change value, and their exact distance-`<= depth`
    /// reach depends only on unknown tiles within `depth - 1` unknown steps of
    /// that affected set and their adjacent known tiles.
    #[allow(clippy::too_many_arguments)]
    fn update_decision_view_frontier_delta_in_place(
        neighbors: &[crate::world::NeighborIndices],
        tiles: &mut [Tile],
        rules: &Arc<Rules>,
        depth: u32,
        known_indices: &[usize],
        unknown_indices: &[usize],
        changed_indices: &[usize],
        unknown_terrain: Name,
    ) {
        if depth == 0
            || unknown_indices.is_empty()
            || known_indices.is_empty()
            || changed_indices.is_empty()
        {
            return;
        }
        let tile_count = tiles.len();
        const MARK_AFFECTED: u8 = 4;
        const MARK_SEARCH: u8 = 8;
        let need_full = FRONTIER_SCRATCH.with(|cell| {
            let mut scratch = cell.borrow_mut();
            if scratch.seen.len() < tile_count {
                scratch.seen.resize(tile_count, 0);
            }
            let FrontierScratch {
                seen,
                land_edge,
                sea_edge,
                next,
                affected_unknown,
                search_unknown,
                bfs_cur,
            } = &mut *scratch;
            affected_unknown.clear();
            bfs_cur.clear();
            bfs_cur.extend_from_slice(changed_indices);
            for step in 0..depth {
                let expand = step + 1 < depth;
                next.clear();
                for &cur in bfs_cur.iter() {
                    for &nb in neighbors[cur].as_slice() {
                        let nb = nb as usize;
                        if (seen[nb] & MARK_AFFECTED) == 0 && tiles[nb].terrain == unknown_terrain {
                            seen[nb] = MARK_AFFECTED;
                            affected_unknown.push(nb);
                            if expand {
                                next.push(nb);
                            }
                        }
                    }
                }
                if !expand || next.is_empty() {
                    break;
                }
                std::mem::swap(bfs_cur, next);
            }
            if affected_unknown.is_empty() {
                return false;
            }
            if affected_unknown.len().saturating_mul(3) >= unknown_indices.len() {
                for &u in affected_unknown.iter() {
                    seen[u] = 0;
                }
                return true;
            }
            search_unknown.clear();
            bfs_cur.clear();
            for &u in affected_unknown.iter() {
                let t = &mut tiles[u];
                t.assumed_traversable = false;
                t.assumed_navigable = false;
                seen[u] = MARK_AFFECTED | MARK_SEARCH;
                search_unknown.push(u);
                bfs_cur.push(u);
            }
            for step in 1..depth {
                let expand = step + 1 < depth;
                next.clear();
                for &cur in bfs_cur.iter() {
                    for &nb in neighbors[cur].as_slice() {
                        let nb = nb as usize;
                        if (seen[nb] & MARK_SEARCH) == 0 && tiles[nb].terrain == unknown_terrain {
                            seen[nb] |= MARK_SEARCH;
                            search_unknown.push(nb);
                            if expand {
                                next.push(nb);
                            }
                        }
                    }
                }
                if !expand || next.is_empty() {
                    break;
                }
                std::mem::swap(bfs_cur, next);
            }
            land_edge.clear();
            sea_edge.clear();
            with_rules_terrain_flags(rules, |terrain_flags, impassable_feature| {
                for &u in search_unknown.iter() {
                    let mut hit_land = false;
                    let mut hit_sea = false;
                    for &nb in neighbors[u].as_slice() {
                        let nb = nb as usize;
                        if (seen[nb] & MARK_SEARCH) != 0 {
                            continue;
                        }
                        let nt = &tiles[nb];
                        if nt.terrain == unknown_terrain {
                            continue;
                        }
                        let tf = terrain_flags
                            .get(nt.terrain.id() as usize)
                            .copied()
                            .unwrap_or(0);
                        if tf & VIEW_T_UNKNOWN != 0 {
                            continue;
                        }
                        if tf & VIEW_T_WATER == 0 {
                            hit_land = true;
                            if hit_sea {
                                break;
                            }
                        } else if tf & VIEW_T_PASSABLE != 0
                            && !nt.feature.is_some_and(|f| {
                                impassable_feature
                                    .get(f.id() as usize)
                                    .copied()
                                    .unwrap_or(false)
                            })
                        {
                            hit_sea = true;
                            if hit_land {
                                break;
                            }
                        }
                    }
                    if hit_land {
                        seen[u] |= 1;
                        land_edge.push(u);
                        if (seen[u] & MARK_AFFECTED) != 0 {
                            tiles[u].assumed_traversable = true;
                        }
                    }
                    if hit_sea {
                        seen[u] |= 2;
                        sea_edge.push(u);
                        if (seen[u] & MARK_AFFECTED) != 0 {
                            tiles[u].assumed_navigable = true;
                        }
                    }
                }
            });
            if depth > 1 && (!land_edge.is_empty() || !sea_edge.is_empty()) {
                for (domain, edge) in [(0usize, land_edge), (1usize, sea_edge)] {
                    if edge.is_empty() {
                        continue;
                    }
                    let bit = 1u8 << domain;
                    let want_mask = MARK_SEARCH | bit;
                    let last_mask = MARK_AFFECTED | bit;
                    for step in 1..depth {
                        let expand = step + 1 < depth;
                        if expand {
                            next.clear();
                            for &index in edge.iter() {
                                for &neighbor in neighbors[index].as_slice() {
                                    let neighbor = neighbor as usize;
                                    let s = seen[neighbor];
                                    if (s & want_mask) != MARK_SEARCH {
                                        continue;
                                    }
                                    seen[neighbor] = s | bit;
                                    if (s & MARK_AFFECTED) != 0 {
                                        if domain == 0 {
                                            tiles[neighbor].assumed_traversable = true;
                                        } else {
                                            tiles[neighbor].assumed_navigable = true;
                                        }
                                    }
                                    next.push(neighbor);
                                }
                            }
                            if next.is_empty() {
                                break;
                            }
                            std::mem::swap(edge, next);
                        } else {
                            for &index in edge.iter() {
                                for &neighbor in neighbors[index].as_slice() {
                                    let neighbor = neighbor as usize;
                                    if (seen[neighbor] & last_mask) != MARK_AFFECTED {
                                        continue;
                                    }
                                    seen[neighbor] |= bit;
                                    if domain == 0 {
                                        tiles[neighbor].assumed_traversable = true;
                                    } else {
                                        tiles[neighbor].assumed_navigable = true;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            for &u in search_unknown.iter() {
                seen[u] = 0;
            }
            false
        });
        if need_full {
            for &u in unknown_indices {
                tiles[u].assumed_traversable = false;
                tiles[u].assumed_navigable = false;
            }
            Self::grow_decision_view_frontier_on_slices(
                neighbors,
                tiles,
                rules,
                depth,
                known_indices,
                unknown_indices,
            );
        }
    }

    fn grow_player_frontier_inner(&mut self, depth: u32, reset_unknowns: bool) {
        let unknown = crate::name!("unknown");
        if reset_unknowns {
            for tile in self.map.tiles.values_mut().filter(|t| t.terrain == unknown) {
                tile.assumed_traversable = false;
                tile.assumed_navigable = false;
            }
        }
        if depth == 0 {
            return;
        }
        let rules = Arc::clone(&self.rules);
        let Some((neighbors, mut edits)) = self.map.indexed_edits() else {
            return self.grow_frontier_by_position(depth);
        };
        let tile_count = edits.tiles().len();
        let mut land = Vec::with_capacity(tile_count / 2);
        let mut sea = Vec::with_capacity(tile_count / 2);
        let mut seen = vec![0u8; tile_count];
        with_rules_terrain_flags(&rules, |terrain_flags, impassable_feature| {
            for (index, tile) in edits.tiles().iter().enumerate() {
                let tf = terrain_flags
                    .get(tile.terrain.id() as usize)
                    .copied()
                    .unwrap_or(0);
                if tf & VIEW_T_UNKNOWN != 0 {
                    continue;
                }
                if tf & VIEW_T_WATER == 0 {
                    seen[index] = 1;
                    land.push(index);
                } else if tf & VIEW_T_PASSABLE != 0
                    && !tile.feature.is_some_and(|f| {
                        impassable_feature
                            .get(f.id() as usize)
                            .copied()
                            .unwrap_or(false)
                    })
                {
                    seen[index] = 2;
                    sea.push(index);
                }
            }
        });
        let mut next = Vec::with_capacity(tile_count / 4);
        for (domain, mut edge) in [land, sea].into_iter().enumerate() {
            let bit = 1u8 << domain;
            for _ in 0..depth {
                next.clear();
                for &index in &edge {
                    for &neighbor in neighbors[index].as_slice() {
                        let neighbor = neighbor as usize;
                        if seen[neighbor] & bit != 0 {
                            continue;
                        }
                        // A known tile of the other domain was opened on
                        // every visit, but was never put on the next edge.
                        let tile = edits.open(neighbor);
                        if tile.terrain != unknown {
                            continue;
                        }
                        if domain == 0 {
                            tile.assumed_traversable = true;
                        } else {
                            tile.assumed_navigable = true;
                        }
                        seen[neighbor] |= bit;
                        next.push(neighbor);
                    }
                }
                if next.is_empty() {
                    break;
                }
                std::mem::swap(&mut edge, &mut next);
            }
        }
    }

    /// Replaced topology or grid, or a tile with no matching slot.
    fn grow_frontier_by_position(&mut self, depth: u32) {
        Self::grow_frontier_by_position_on_map(&mut self.map, &self.rules, depth);
    }

    fn grow_frontier_by_position_on_map(map: &mut WorldMap, rules: &Rules, depth: u32) {
        let mut seen = vec![false; map.tiles.len()];
        for water in [false, true] {
            seen.fill(false);
            // A tile the grid holds outside its own rectangle has no slot to
            // look a neighbour up by. No map the game builds has one; a
            // hand-built one that does keeps the ordered set for those tiles.
            let mut unslotted: BTreeSet<Pos> = BTreeSet::new();
            let mut edge: Vec<Pos> = Vec::new();
            for (index, tile) in map.tiles.values().enumerate() {
                if !rules.is_unknown(tile)
                    && rules.is_water(tile) == water
                    && (!water || rules.is_passable(tile))
                {
                    seen[index] = true;
                    edge.push(tile.pos);
                    if map.tiles.index_of(tile.pos) != Some(index) {
                        unslotted.insert(tile.pos);
                    }
                }
            }
            for _ in 0..depth {
                let mut next = Vec::new();
                for pos in edge {
                    for neighbour in map.neighbors(pos) {
                        let slot = map.tiles.index_of(neighbour);
                        let reached = match slot {
                            Some(index) => seen[index],
                            None => unslotted.contains(&neighbour),
                        };
                        if reached {
                            continue;
                        }
                        if let Some(tile) = map.tiles.get_mut(&neighbour) {
                            if tile.terrain != "unknown" {
                                continue;
                            }
                            if water {
                                tile.assumed_navigable = true;
                            } else {
                                tile.assumed_traversable = true;
                            }
                            // `get_mut` found the tile, so it has a slot.
                            if let Some(index) = slot {
                                seen[index] = true;
                            }
                            next.push(neighbour);
                        }
                    }
                }
                edge = next;
                if edge.is_empty() {
                    break;
                }
            }
        }
    }

    /// [`Self::grow_player_frontier`] as it was written first, with what has
    /// been reached held in an ordered set of positions. Test-only: it is
    /// what the table is compared against.
    #[cfg(test)]
    pub(crate) fn grow_player_frontier_by_ordered_set(&mut self, depth: u32) {
        for tile in self
            .map
            .tiles
            .values_mut()
            .filter(|t| t.terrain == "unknown")
        {
            tile.assumed_traversable = false;
            tile.assumed_navigable = false;
        }
        for water in [false, true] {
            let mut seen: BTreeSet<Pos> = self
                .map
                .tiles
                .values()
                .filter(|t| {
                    !self.rules.is_unknown(t)
                        && self.rules.is_water(t) == water
                        && (!water || self.rules.is_passable(t))
                })
                .map(|t| t.pos)
                .collect();
            let mut edge: Vec<Pos> = seen.iter().copied().collect();
            for _ in 0..depth {
                let mut next = Vec::new();
                for pos in edge {
                    for neighbour in self.map.neighbors(pos) {
                        if seen.contains(&neighbour) {
                            continue;
                        }
                        if let Some(tile) = self.map.tiles.get_mut(&neighbour) {
                            if tile.terrain != "unknown" {
                                continue;
                            }
                            if water {
                                tile.assumed_navigable = true;
                            } else {
                                tile.assumed_traversable = true;
                            }
                            seen.insert(neighbour);
                            next.push(neighbour);
                        }
                    }
                }
                edge = next;
                if edge.is_empty() {
                    break;
                }
            }
        }
    }
}

fn public_city(c: &RememberedCity) -> City {
    City {
        id: c.id,
        name: c.name.clone(),
        owner: c.owner,
        pos: c.pos,
        pop: c.pop,
        food: 0.0,
        production: 0.0,
        production_progress: Default::default(),
        leftover_production: 0.0,
        strategic_resource_commitments: Default::default(),
        border_culture: 0.0,
        border_tiles_grown: 0,
        hp: c.hp,
        buildings: Vec::new(),
        products: Vec::new(),
        building_eras: Default::default(),
        pillaged_buildings: Default::default(),
        ruined: Default::default(),
        districts: Default::default(),
        wonders: Default::default(),
        owned_tiles: vec![c.pos],
        queue: Vec::new(),
        original_owner: c.original_owner,
        is_capital: c.is_capital,
        struck: false,
        extra_strikes_used: 0,
        wall_hp: c.wall_hp,
        encampment_hp: c.encampment_hp,
        encampment_wall_hp: c.encampment_wall_hp,
        encampment_struck: false,
        encampment_extra_strikes_used: 0,
        encampment_last_attacked: 0,
        encampment_pillaged: c.encampment_pillaged,
        center_pillaged: false,
        defending_districts: c.defending_districts.clone(),
        last_attacked: 0,
        pressure: c.religion.iter().map(|r| (r.clone(), 100.0)).collect(),
        atheist_pressure: 0.0,
        loyalty: 100.0,
        free_city_pressure: Default::default(),
        captured_from: c.captured_from,
        religion_next_seen: None,
        occupied_from: c.occupied_from,
        occupation_grievance: None,
        won_in_war: false,
        reactor_age: 0,
        great_person_foreign_route_gold: 0.0,
        keepsakes: Default::default(),
    }
}

mod city_religion;
mod client_luxuries;
mod concert_halls;
mod deal_quotes;
mod treaty_terms;
pub(in crate::game) use treaty_terms::TreatyTerms;
mod route_quotes;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod colonial_war_tests;

#[cfg(test)]
mod envoy_readback_tests;

#[cfg(test)]
mod strategic_income_tests;

#[cfg(test)]
mod public_yield_tests;

#[cfg(test)]
mod public_city_rates_cache_tests {
    use super::*;

    fn assert_view_matches_direct(g: &Game, view: &Game, other: usize) {
        let direct = g.public_science_and_culture(other);
        let modeled = view.public_science_and_culture(other);
        let adj = view.observed_yield_adjustments[&other];
        assert_eq!(adj.science.to_bits(), (direct.0 - modeled.0).to_bits());
        assert_eq!(adj.culture.to_bits(), (direct.1 - modeled.1).to_bits());
    }

    #[test]
    fn public_city_rates_cache_tracks_rival_and_invalidates_cleanly() {
        let mut g = Game::new_full(2, 40, 26, 42, 250, 0, false);
        for pid in 0..2 {
            let settler = *g
                .units
                .keys()
                .find(|id| g.units[id].owner == pid && g.units[id].kind == "settler")
                .expect("starting settler");
            let pos = g.units[&settler].pos;
            g.found_city_for(pid, pos, None);
        }
        g.record_contact(0, 1);

        let v1 = g.player_decision_view(0);
        assert_view_matches_direct(&g, &v1, 1);
        let (stamp0, own_has_am, stamp1, rival_has_am) = {
            let cache = g.query_memo.public_city_rates.borrow();
            let e0 = cache
                .entries
                .first()
                .and_then(Option::as_ref)
                .expect("decision view should populate own seat 0 cache entry");
            let e1 = cache
                .entries
                .get(1)
                .and_then(Option::as_ref)
                .expect("decision view should populate rival 1 cache entry");
            (
                e0.stamps.stamp,
                e0.amenities.is_some(),
                e1.stamps.stamp,
                e1.amenities.is_some(),
            )
        };
        assert!(own_has_am, "own cache entry should capture amenities");
        assert!(
            rival_has_am,
            "rival cache entry should also capture amenities for reuse"
        );

        // Seat 1's own view immediately reuses the entry seat 0 populated, bit-identically.
        let v_seat1 = g.player_decision_view(1);
        assert_view_matches_direct(&g, &v_seat1, 0);
        assert_eq!(
            v_seat1.observed_city_loyalty_per_turn[&g.cities.ids_for_owner(1)[0]].to_bits(),
            g.city_loyalty_per_turn(&g.cities[&g.cities.ids_for_owner(1)[0]])
                .to_bits()
        );
        let stamp0_after = g
            .query_memo
            .public_city_rates
            .borrow()
            .entries
            .first()
            .and_then(Option::as_ref)
            .expect("seat 0 remains cached")
            .stamps
            .stamp;
        assert_eq!(stamp0, stamp0_after);

        // Clone starts with an empty cache.
        let cloned = g.clone();
        assert!(cloned
            .query_memo
            .public_city_rates
            .borrow()
            .entries
            .is_empty());

        // Non-yield per-turn churn on rival 1 (gold, faith, research_progress,
        // city food without Settler in queue, passive religious pressure without
        // flipping majority) + unrelated seat 0 edit keep rival 1's exact stamp!
        let c0 = g.cities.ids_for_owner(0)[0];
        let c1 = g.cities.ids_for_owner(1)[0];
        let prev_fast_key1 = g.query_memo.public_city_rates.borrow().entries[1]
            .as_ref()
            .unwrap()
            .stamps
            .player_fast_key;
        g.cities.get_mut(&c0).unwrap().pop += 1;
        g.players[1].gold += 50.0;
        g.players[1].faith += 20.0;
        g.players[1].research_progress += 10.0;
        g.cities.get_mut(&c1).unwrap().food += 5.0;
        g.cities
            .get_mut(&c1)
            .unwrap()
            .pressure
            .insert("RelA".to_string(), 10.0);
        let v2 = g.player_decision_view(0);
        assert_view_matches_direct(&g, &v2, 1);
        let (stamp2, next_fast_key1) = {
            let cache = g.query_memo.public_city_rates.borrow();
            let e = cache
                .entries
                .get(1)
                .and_then(Option::as_ref)
                .expect("non-yield mutations must keep rival 1 cached");
            (e.stamps.stamp, e.stamps.player_fast_key)
        };
        assert_eq!(stamp1, stamp2);
        assert_ne!(
            prev_fast_key1, next_fast_key1,
            "fast key should refresh on hit after non-yield seat_epoch bump"
        );

        // Non-yield techs keep the cached stamp unchanged, while yield-relevant
        // mutations on rival 1 (yield techs, policies, settler food, war state,
        // pop growth, tile edit) DO invalidate and match bit-identically.
        g.players[1].techs.insert(crate::name!("mining"));
        let v_non_yield_tech = g.player_decision_view(0);
        assert_view_matches_direct(&g, &v_non_yield_tech, 1);
        let stamp_non_yield_tech = g.query_memo.public_city_rates.borrow().entries[1]
            .as_ref()
            .unwrap()
            .stamps
            .stamp;
        assert_eq!(stamp2, stamp_non_yield_tech);

        g.players[1].techs.insert(crate::name!("apprenticeship"));
        let v_tech = g.player_decision_view(0);
        assert_view_matches_direct(&g, &v_tech, 1);
        let stamp_tech = g.query_memo.public_city_rates.borrow().entries[1]
            .as_ref()
            .unwrap()
            .stamps
            .stamp;
        assert_ne!(stamp2, stamp_tech);

        g.players[1].policies.insert(crate::name!("urban_planning"));
        let v_pol = g.player_decision_view(0);
        assert_view_matches_direct(&g, &v_pol, 1);
        let stamp_pol = g.query_memo.public_city_rates.borrow().entries[1]
            .as_ref()
            .unwrap()
            .stamps
            .stamp;
        assert_ne!(stamp_tech, stamp_pol);

        g.cities.get_mut(&c1).unwrap().queue.push(Item::Unit {
            unit: crate::name!("settler"),
        });
        let _ = g.player_decision_view(0);
        let stamp_set1 = g.query_memo.public_city_rates.borrow().entries[1]
            .as_ref()
            .unwrap()
            .stamps
            .stamp;
        g.cities.get_mut(&c1).unwrap().food += 3.0;
        let v_set2 = g.player_decision_view(0);
        assert_view_matches_direct(&g, &v_set2, 1);
        let stamp_set2 = g.query_memo.public_city_rates.borrow().entries[1]
            .as_ref()
            .unwrap()
            .stamps
            .stamp;
        assert_ne!(stamp_set1, stamp_set2);

        g.at_war.insert((0, 1));
        let v_war = g.player_decision_view(0);
        assert_view_matches_direct(&g, &v_war, 1);
        let stamp_war = g.query_memo.public_city_rates.borrow().entries[1]
            .as_ref()
            .unwrap()
            .stamps
            .stamp;
        assert_ne!(stamp_set2, stamp_war);

        // Crossing Monument's full-loyalty threshold (100.0 -> 99.5) invalidates
        // even though `loyalty_yield_mult` stays 1.0.
        g.cities
            .get_mut(&c1)
            .unwrap()
            .buildings
            .push(crate::name!("monument"));
        g.cities.get_mut(&c1).unwrap().loyalty = 100.0;
        let v_mon_full = g.player_decision_view(0);
        assert_view_matches_direct(&g, &v_mon_full, 1);
        let stamp_mon_full = g.query_memo.public_city_rates.borrow().entries[1]
            .as_ref()
            .unwrap()
            .stamps
            .stamp;
        g.cities.get_mut(&c1).unwrap().loyalty = 99.5;
        let v_mon_drop = g.player_decision_view(0);
        assert_view_matches_direct(&g, &v_mon_drop, 1);
        let stamp_mon_drop = g.query_memo.public_city_rates.borrow().entries[1]
            .as_ref()
            .unwrap()
            .stamps
            .stamp;
        assert_ne!(stamp_mon_full, stamp_mon_drop);

        // Rival 1 pop growth updates the cached reading bit-identically.
        let direct1 = g.public_science_and_culture(1);
        g.cities.get_mut(&c1).unwrap().pop += 2;
        let v3 = g.player_decision_view(0);
        assert_view_matches_direct(&g, &v3, 1);
        assert!(g.public_science_and_culture(1).0 > direct1.0);

        // Rival 1 tile edit invalidates rival 1 and recomputes bit-identically.
        let tile_pos = g.cities[&c1]
            .owned_tiles
            .iter()
            .copied()
            .find(|&p| p != g.cities[&c1].pos)
            .expect("rival owned tile");
        g.map.tiles.get_mut(&tile_pos).unwrap().improvement = Some(crate::name!("mine"));
        let v4 = g.player_decision_view(0);
        assert_view_matches_direct(&g, &v4, 1);
    }

    #[test]
    fn decision_view_reuses_and_delta_patches_tiles_and_caches_loyalty_and_modeled_yields() {
        let mut g = Game::new_full(2, 40, 26, 77, 250, 0, false);
        for pid in 0..2 {
            let settler = *g
                .units
                .keys()
                .find(|id| g.units[id].owner == pid && g.units[id].kind == "settler")
                .expect("starting settler");
            let pos = g.units[&settler].pos;
            g.found_city_for(pid, pos, None);
        }
        g.record_contact(0, 1);
        g.refresh_player_visibility(0);
        g.refresh_player_visibility(1);

        // 1. Two consecutive views with unchanged board share the exact redacted
        // `TileGrid` (`Arc::ptr_eq` + identical `write_chain`) and reuse loyalty
        // and modeled calibration caches bit-identically.
        let v1 = g.player_decision_view(0);
        let v2 = g.player_decision_view(0);
        assert!(
            v1.map.tiles.shares_tiles_with(&v2.map.tiles),
            "unchanged consecutive decision views must share TileGrid Arc"
        );
        assert_eq!(v1.map.tiles.write_chain(), v2.map.tiles.write_chain());
        assert_eq!(
            v1.observed_city_loyalty_per_turn,
            v2.observed_city_loyalty_per_turn
        );
        assert_view_matches_direct(&g, &v2, 1);
        assert_eq!(
            v1.query_memo.own_yields.borrow().yields,
            v2.query_memo.own_yields.borrow().yields
        );
        assert_eq!(
            v1.query_memo.own_yields.borrow().luxuries,
            v2.query_memo.own_yields.borrow().luxuries
        );
        assert_eq!(
            v1.query_memo.rival_yields.borrow().yields,
            v2.query_memo.rival_yields.borrow().yields
        );

        // 2. Improving an own visible tile delta-patches `view.map.tiles` in place
        // via `get_mut`, preserving `writes_since` lineage for downstream caches
        // (`attack_envelopes`, `settlement_value`) and recomputing own modeled
        // yields accurately.
        let c0 = g.cities.ids_for_owner(0)[0];
        let tile_pos = g.cities[&c0]
            .owned_tiles
            .iter()
            .copied()
            .find(|&p| p != g.cities[&c0].pos)
            .expect("own workable tile");
        g.map.tiles.get_mut(&tile_pos).unwrap().improvement = Some(crate::name!("mine"));
        g.refresh_player_visibility(0);
        let v3 = g.player_decision_view(0);
        let delta = v3
            .map
            .tiles
            .writes_since(v2.map.tiles.write_chain())
            .expect("own tile edit should preserve view TileGrid write_chain lineage");
        assert_eq!(delta, vec![tile_pos]);
        assert_eq!(
            v3.map.get(tile_pos).unwrap().improvement,
            Some(crate::name!("mine"))
        );
        assert_view_matches_direct(&g, &v3, 1);
        let fresh_v3 = g.clone().player_decision_view(0);
        assert_eq!(
            v3.observed_city_yield_adjustments,
            fresh_v3.observed_city_yield_adjustments
        );
        assert_eq!(
            v3.observed_city_loyalty_per_turn,
            fresh_v3.observed_city_loyalty_per_turn
        );

        // 3. Loyalty-relevant mutation (age shift) invalidates cached observed
        // loyalty bit-identically.
        let prev_loyalty = v3.observed_city_loyalty_per_turn[&c0];
        g.players[0].age = "dark".to_string();
        let v4 = g.player_decision_view(0);
        let fresh_v4 = g.clone().player_decision_view(0);
        assert_eq!(
            v4.observed_city_loyalty_per_turn[&c0].to_bits(),
            fresh_v4.observed_city_loyalty_per_turn[&c0].to_bits()
        );
        let _ = prev_loyalty;
    }
}
