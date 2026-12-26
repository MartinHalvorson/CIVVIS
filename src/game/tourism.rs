//! Tourism and Great Works: where a civilization's tourism comes from, the
//! tourists it earns, and the works that produce it.
//!
//! Tourism per turn, city by city, and its sources (`tourism_per_turn`,
//! `city_tourism`, religious tourism, `tourism_by_tile`), the multipliers and
//! pressure against a rival (`tourism_toward`: open borders, trade routes,
//! government intolerance), domestic, foreign and visiting tourists, and
//! `check_culture_victory`. Great Works:
//! slots, housed works and pieces, granting a work, local multipliers and
//! theming. `legacy_tourism_pressure` and `add_passive_tourism` stay in
//! `game.rs` for now because an open PR edits them.
//!
//! Moved verbatim out of the main `impl Game` block in `game.rs`
//! (2026-11-05). Methods the rest of `game` calls are `pub(super)`; public
//! methods stay public; the code is otherwise unchanged.

use super::key_mix::KeyMix;
use super::*;
use crate::shared_sort::SharedSort;
use std::cell::RefCell;
use std::sync::OnceLock;

#[derive(Clone, Copy)]
struct TourismNames {
    palace: Name,
    market: Name,
    campus: Name,
    industrial_zone: Name,
    great_work_tourism_pct: Name,
    relic_tourism_pct: Name,
    st_basils_cathedral: Name,
    improvement_culture_tourism: Name,
    wall_tourism: Name,
    flight: Name,
    coast: Name,
    ocean: Name,
    geothermal_fissure: Name,
    reef: Name,
    seaside_resort_tourism_pct: Name,
    golden_gate_bridge: Name,
    renewable_power_bonus: Name,
    renewable_power_pct: Name,
    renewable_power_tourism: Name,
    hydroelectric_dam: Name,
    modern_civ_tourism_pct: Name,
    tourism_pct: Name,
}

impl TourismNames {
    #[inline]
    fn get() -> &'static Self {
        static NAMES: OnceLock<TourismNames> = OnceLock::new();
        NAMES.get_or_init(|| Self {
            palace: crate::name!("palace"),
            market: crate::name!("market"),
            campus: crate::name!("campus"),
            industrial_zone: crate::name!("industrial_zone"),
            great_work_tourism_pct: crate::name!("great_work_tourism_pct"),
            relic_tourism_pct: crate::name!("relic_tourism_pct"),
            st_basils_cathedral: crate::name!("st_basils_cathedral"),
            improvement_culture_tourism: crate::name!("improvement_culture_tourism"),
            wall_tourism: crate::name!("wall_tourism"),
            flight: crate::name!("flight"),
            coast: crate::name!("coast"),
            ocean: crate::name!("ocean"),
            geothermal_fissure: crate::name!("geothermal_fissure"),
            reef: crate::name!("reef"),
            seaside_resort_tourism_pct: crate::name!("seaside_resort_tourism_pct"),
            golden_gate_bridge: crate::name!("golden_gate_bridge"),
            renewable_power_bonus: crate::name!("renewable_power_bonus"),
            renewable_power_pct: crate::name!("renewable_power_pct"),
            renewable_power_tourism: crate::name!("renewable_power_tourism"),
            hydroelectric_dam: crate::name!("hydroelectric_dam"),
            modern_civ_tourism_pct: crate::name!("modern_civ_tourism_pct"),
            tourism_pct: crate::name!("tourism_pct"),
        })
    }
}

const BT_HAS_GW_SLOTS: u8 = 1 << 0;
const BT_GW_NEEDS_DISTRICT: u8 = 1 << 1;
const BT_MODERN_TOURISM: u8 = 1 << 2;
const BT_ANY_DIRECT_TOURISM: u8 = 1 << 3;
const BT_RENEWABLE_POWER: u8 = 1 << 4;

#[derive(Clone, Copy, Default)]
struct BuildingTourismRow {
    tourism: f64,
    after_conservation: f64,
    feature_after_flight: f64,
    pop10_after_flight: f64,
    pop20_after_flight: f64,
    pop10: f64,
    pop20: f64,
    coastal_wonder: f64,
    geothermal: f64,
    golden_age_faith_pct: f64,
    renewable_power_generated: f64,
}

#[derive(Clone, Copy, Default)]
struct ImpTourismRow {
    appeal_tourism: f64,
    tourism: f64,
    after_flight: f64,
    faith_after_flight: f64,
    food_after_flight: f64,
    adjacent_reef: f64,
    power: f64,
    is_national_park: bool,
    is_seastead: bool,
    is_seaside_resort: bool,
    is_renewable_gen: bool,
    any_direct_tourism: bool,
    can_add_culture: bool,
    is_mine: bool,
}

pub(crate) struct TourismRuleTables {
    building_flags: Vec<u8>,
    building_slot: Vec<u16>,
    buildings: Vec<BuildingTourismRow>,
    imp_slot: Vec<u16>,
    improvements: Vec<ImpTourismRow>,
    district_after_flight: Vec<(Name, f64)>,
    wonder_tourism: Vec<(Name, f64)>,
    wonder_has_gw_slots: Vec<Name>,
    gw_host_district_families: Vec<Name>,
    modern_host_district_families: Vec<Name>,
    reliquaries_beliefs: Vec<Name>,
    golden_gate_pct: f64,
}

impl TourismRuleTables {
    #[cold]
    #[inline(never)]
    fn build(rules: &Rules) -> Self {
        let city_center = crate::name!("city_center");
        let district_family_of = |mut d: Name| {
            for _ in 0..rules.districts.len() {
                let Some(parent) = rules.districts.get_interned(d).and_then(|s| s.replaces) else {
                    break;
                };
                d = parent;
            }
            d
        };
        let mut max_b = 0usize;
        for &b in rules.buildings.keys() {
            max_b = max_b.max(b.id() as usize + 1);
        }
        let mut building_flags = vec![0u8; max_b];
        let mut building_slot = vec![u16::MAX; max_b];
        let mut buildings = Vec::new();
        let mut gw_host_district_families: Vec<Name> = Vec::new();
        let mut modern_host_district_families: Vec<Name> = Vec::new();
        for (&b, spec) in &rules.buildings {
            let eff = &spec.effects;
            let tourism = eff.get("tourism").copied().unwrap_or(0.0);
            let after_conservation = eff
                .get("tourism_after_conservation")
                .copied()
                .unwrap_or(0.0);
            let feature_after_flight = eff
                .get("feature_tourism_after_flight")
                .copied()
                .unwrap_or(0.0);
            let pop10_after_flight = eff
                .get("population_10_tourism_after_flight")
                .copied()
                .unwrap_or(0.0);
            let pop20_after_flight = eff
                .get("population_20_tourism_after_flight")
                .copied()
                .unwrap_or(0.0);
            let pop10 = eff.get("population_10_tourism").copied().unwrap_or(0.0);
            let pop20 = eff.get("population_20_tourism").copied().unwrap_or(0.0);
            let coastal_wonder = eff.get("coastal_wonder_tourism").copied().unwrap_or(0.0);
            let geothermal = eff
                .get("geothermal_fissure_tourism")
                .copied()
                .unwrap_or(0.0);
            let golden_age_faith_pct = eff
                .get("golden_age_faith_tourism_pct")
                .copied()
                .unwrap_or(0.0);
            let renewable_power_generated =
                eff.get("renewable_power_generated").copied().unwrap_or(0.0);
            let modern_civ_tourism_pct = eff.get("modern_civ_tourism_pct").copied().unwrap_or(0.0);
            let any_direct_tourism = tourism != 0.0
                || after_conservation != 0.0
                || feature_after_flight != 0.0
                || pop10_after_flight != 0.0
                || pop20_after_flight != 0.0
                || pop10 != 0.0
                || pop20 != 0.0
                || coastal_wonder != 0.0
                || geothermal != 0.0;
            let mut flags = 0u8;
            if !spec.great_work_slots.is_empty() {
                flags |= BT_HAS_GW_SLOTS;
                if let Some(d) = spec.district {
                    if d != city_center {
                        flags |= BT_GW_NEEDS_DISTRICT;
                        let fam = district_family_of(d);
                        if !gw_host_district_families.contains(&fam) {
                            gw_host_district_families.push(fam);
                        }
                    }
                }
            }
            if modern_civ_tourism_pct != 0.0 {
                flags |= BT_MODERN_TOURISM;
                if let Some(d) = spec.district {
                    if d != city_center {
                        let fam = district_family_of(d);
                        if !modern_host_district_families.contains(&fam) {
                            modern_host_district_families.push(fam);
                        }
                    }
                }
            }
            if any_direct_tourism {
                flags |= BT_ANY_DIRECT_TOURISM;
            }
            if renewable_power_generated != 0.0 {
                flags |= BT_RENEWABLE_POWER;
            }
            let id = b.id() as usize;
            building_flags[id] = flags;
            if any_direct_tourism || renewable_power_generated != 0.0 {
                if let Ok(slot) = u16::try_from(buildings.len()) {
                    if slot != u16::MAX {
                        building_slot[id] = slot;
                        buildings.push(BuildingTourismRow {
                            tourism,
                            after_conservation,
                            feature_after_flight,
                            pop10_after_flight,
                            pop20_after_flight,
                            pop10,
                            pop20,
                            coastal_wonder,
                            geothermal,
                            golden_age_faith_pct,
                            renewable_power_generated,
                        });
                    }
                }
            }
        }

        let mut max_i = 0usize;
        for &imp in rules.improvements.keys() {
            max_i = max_i.max(imp.id() as usize + 1);
        }
        let mut imp_slot = vec![u16::MAX; max_i];
        let mut improvements = Vec::new();
        for (&imp, spec) in &rules.improvements {
            let eff = &spec.effects;
            let s = imp.as_str();
            let appeal_tourism = eff.get("appeal_tourism").copied().unwrap_or(0.0);
            let tourism = eff.get("tourism").copied().unwrap_or(0.0);
            let after_flight = eff.get("tourism_after_flight").copied().unwrap_or(0.0);
            let faith_after_flight = eff
                .get("faith_tourism_after_flight")
                .copied()
                .unwrap_or(0.0);
            // `TOURISMSOURCE_FOOD`: the Kampung, and nothing else.
            let food_after_flight = eff.get("food_tourism_after_flight").copied().unwrap_or(0.0);
            let adjacent_reef = eff.get("adjacent_reef_tourism").copied().unwrap_or(0.0);
            let power = eff.get("power").copied().unwrap_or(0.0);
            let is_national_park = s == "national_park";
            let is_seastead = s == "seastead";
            let is_seaside_resort = s == "seaside_resort";
            let is_renewable_gen = matches!(
                s,
                "wind_farm" | "solar_farm" | "offshore_wind_farm" | "geothermal_plant"
            );
            let any_direct_tourism = appeal_tourism != 0.0
                || tourism != 0.0
                || after_flight != 0.0
                || faith_after_flight != 0.0
                || food_after_flight != 0.0
                || (is_seastead && adjacent_reef != 0.0)
                || is_national_park;
            let is_mine = s == "mine";
            let can_add_culture = spec.yields.culture != 0.0
                || eff.keys().any(|k| k.as_str().contains("culture"))
                || matches!(s, "sphinx" | "ziggurat" | "great_wall" | "city_park");
            if any_direct_tourism || power != 0.0 || is_renewable_gen || can_add_culture || is_mine
            {
                if let Ok(slot) = u16::try_from(improvements.len()) {
                    if slot != u16::MAX {
                        imp_slot[imp.id() as usize] = slot;
                        improvements.push(ImpTourismRow {
                            appeal_tourism,
                            tourism,
                            after_flight,
                            faith_after_flight,
                            food_after_flight,
                            adjacent_reef,
                            power,
                            is_national_park,
                            is_seastead,
                            is_seaside_resort,
                            is_renewable_gen,
                            any_direct_tourism,
                            can_add_culture,
                            is_mine,
                        });
                    }
                }
            }
        }

        let mut district_after_flight = Vec::new();
        for (&d, spec) in &rules.districts {
            let v = spec
                .effects
                .get("tourism_after_flight")
                .copied()
                .unwrap_or(0.0);
            if v != 0.0 {
                district_after_flight.push((d, v));
            }
        }

        let mut wonder_tourism = Vec::new();
        let mut wonder_has_gw_slots = Vec::new();
        for (&w, spec) in &rules.wonders {
            let wt = spec.effects.get("tourism").copied().unwrap_or(0.0);
            if wt != 0.0 {
                wonder_tourism.push((w, wt));
            }
            if !spec.great_work_slots.is_empty() {
                wonder_has_gw_slots.push(w);
            }
        }

        let mut reliquaries_beliefs = Vec::new();
        let relic_key = crate::name!("relic_tourism_pct");
        for map in [
            &rules.beliefs.founder,
            &rules.beliefs.follower,
            &rules.beliefs.enhancer,
            &rules.beliefs.worship,
        ] {
            for (&b, spec) in map {
                if spec.effects.get_name(relic_key).unwrap_or(0.0) != 0.0
                    && !reliquaries_beliefs.contains(&b)
                {
                    reliquaries_beliefs.push(b);
                }
            }
        }

        let golden_gate_pct = rules
            .wonders
            .get("golden_gate_bridge")
            .and_then(|w| w.effects.get("city_improvement_park_tourism_pct"))
            .copied()
            .unwrap_or(0.0);

        Self {
            building_flags,
            building_slot,
            buildings,
            imp_slot,
            improvements,
            district_after_flight,
            wonder_tourism,
            wonder_has_gw_slots,
            gw_host_district_families,
            modern_host_district_families,
            reliquaries_beliefs,
            golden_gate_pct,
        }
    }

    #[inline]
    fn building_flags(&self, name: Name) -> u8 {
        self.building_flags
            .get(name.id() as usize)
            .copied()
            .unwrap_or(0)
    }

    #[inline]
    fn building_row(&self, name: Name) -> Option<&BuildingTourismRow> {
        let slot = *self.building_slot.get(name.id() as usize)?;
        if slot == u16::MAX {
            None
        } else {
            self.buildings.get(slot as usize)
        }
    }

    #[inline]
    fn improvement_row(&self, name: Name) -> Option<&ImpTourismRow> {
        let slot = *self.imp_slot.get(name.id() as usize)?;
        if slot == u16::MAX {
            None
        } else {
            self.improvements.get(slot as usize)
        }
    }

    #[inline]
    fn district_flight(&self, name: Name) -> f64 {
        self.district_after_flight
            .iter()
            .find_map(|&(d, v)| (d == name).then_some(v))
            .unwrap_or(0.0)
    }

    #[inline]
    fn wonder_base(&self, name: Name) -> f64 {
        self.wonder_tourism
            .iter()
            .find_map(|&(w, v)| (w == name).then_some(v))
            .unwrap_or(0.0)
    }

    #[inline]
    fn wonder_slots(&self, name: Name) -> bool {
        self.wonder_has_gw_slots.contains(&name)
    }
}

#[inline]
fn with_tourism_tables<R>(rules: &Rules, f: impl FnOnce(&TourismRuleTables) -> R) -> R {
    let tables = rules
        .tourism_rule_tables
        .get_or_init(|| TourismRuleTables::build(rules));
    f(tables)
}

const GW_SLOT_ART: u8 = 0;
const GW_SLOT_ARTIFACT: u8 = 1;
const GW_SLOT_MUSIC: u8 = 2;
const GW_SLOT_RELIC: u8 = 3;
const GW_SLOT_RELIGIOUS_ART: u8 = 4;
const GW_SLOT_WRITING: u8 = 5;
const GW_SLOT_ANY: u8 = 6;
const GW_SLOT_OTHER: u8 = 7;

#[inline]
fn gw_slot_tag(slot: &str) -> u8 {
    match slot {
        "art" => GW_SLOT_ART,
        "artifact" => GW_SLOT_ARTIFACT,
        "music" => GW_SLOT_MUSIC,
        "relic" => GW_SLOT_RELIC,
        "religious_art" => GW_SLOT_RELIGIOUS_ART,
        "writing" => GW_SLOT_WRITING,
        "any" => GW_SLOT_ANY,
        _ => GW_SLOT_OTHER,
    }
}

#[inline]
fn bump_housed_work(housed: &mut BTreeMap<u32, BTreeMap<String, usize>>, city: u32, work: &str) {
    let works = housed.entry(city).or_default();
    if let Some(count) = works.get_mut(work) {
        *count += 1;
    } else {
        works.insert(work.to_owned(), 1);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct GwSlotsBoardKey {
    rules_ptr: usize,
    pid: usize,
    palace_cid: u32,
    sig: u64,
}

impl GwSlotsBoardKey {
    #[inline]
    fn tag(self) -> u64 {
        let h = (self.pid as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ self.sig
            ^ (u64::from(self.palace_cid) << 17)
            ^ (self.rules_ptr as u64);
        if h == 0 {
            1
        } else {
            h
        }
    }
}

struct GwSlotsBoardEntry {
    key: GwSlotsBoardKey,
    rules_weak: std::sync::Weak<Rules>,
    slots: Arc<Vec<(u32, String)>>,
    /// Precomputed `[relic, music, art, artifact, writing, any, religious_art]`
    /// slot counts for O(1) `can_house_great_works_fast`.
    slot_counts: [usize; 7],
    last_use: u32,
}

#[inline]
fn count_gw_slot_pools(slots: &[(u32, String)]) -> [usize; 7] {
    let mut c = [0usize; 7];
    for (_, slot) in slots {
        match slot.as_str() {
            "relic" => c[0] += 1,
            "music" => c[1] += 1,
            "art" => c[2] += 1,
            "artifact" => c[3] += 1,
            "writing" => c[4] += 1,
            "any" => c[5] += 1,
            "religious_art" => c[6] += 1,
            _ => {}
        }
    }
    c
}

struct GwSlotsBoardSet {
    tags: [u64; 8],
    ways: [Option<GwSlotsBoardEntry>; 8],
    clock: u32,
}

impl GwSlotsBoardSet {
    const fn empty() -> Self {
        Self {
            tags: [0; 8],
            ways: [const { None }; 8],
            clock: 0,
        }
    }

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

#[derive(Clone, Copy, PartialEq, Eq)]
struct HousedGwBoardKey {
    slots_key: GwSlotsBoardKey,
    owner_cities_gen: u64,
    counts: [usize; 6],
    legacy_artists: i64,
    tech_bits: u128,
    civic_bits: u128,
    world_era_modern: bool,
    extra_sig: u64,
}

impl HousedGwBoardKey {
    #[inline]
    fn tag(&self) -> u64 {
        let h = self.slots_key.tag()
            ^ self.extra_sig.wrapping_mul(0xBF58_476D_1CE4_E5B9)
            ^ self.owner_cities_gen.wrapping_mul(0x94D0_49BB_1331_11EB)
            ^ (self.counts[0] as u64)
            ^ ((self.counts[5] as u64) << 8);
        if h == 0 {
            1
        } else {
            h
        }
    }
}

struct HousedGwBoardEntry {
    key: HousedGwBoardKey,
    rules_weak: std::sync::Weak<Rules>,
    housed: Arc<GreatWorksByCity>,
    last_use: u32,
}

struct HousedGwBoardSet {
    tags: [u64; 8],
    ways: [Option<HousedGwBoardEntry>; 8],
    clock: u32,
}

impl HousedGwBoardSet {
    const fn empty() -> Self {
        Self {
            tags: [0; 8],
            ways: [const { None }; 8],
            clock: 0,
        }
    }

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

#[inline]
fn gw_cache_audit_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("CIVVIS_GW_CACHE_AUDIT").is_some())
}

#[inline]
fn empty_housed_works_arc() -> Arc<GreatWorksByCity> {
    static EMPTY: OnceLock<Arc<GreatWorksByCity>> = OnceLock::new();
    Arc::clone(EMPTY.get_or_init(|| Arc::new(BTreeMap::new())))
}

#[inline]
fn empty_housed_pieces_arc() -> Arc<GreatWorkPiecesByCity> {
    static EMPTY: OnceLock<Arc<GreatWorkPiecesByCity>> = OnceLock::new();
    Arc::clone(EMPTY.get_or_init(|| Arc::new(BTreeMap::new())))
}

#[derive(Default)]
struct GreatWorkScratch {
    tags: Vec<u8>,
    used: Vec<bool>,
    multiplier: Vec<f64>,
    candidates: Vec<usize>,
    any_slots: Vec<usize>,
}

thread_local! {
    static GW_SCRATCH: RefCell<GreatWorkScratch> = RefCell::new(GreatWorkScratch::default());
    static GW_SLOTS_BOARD_CACHE: RefCell<[GwSlotsBoardSet; 32]> =
        const { RefCell::new([const { GwSlotsBoardSet::empty() }; 32]) };
    static HOUSED_GW_BOARD_CACHE: RefCell<[HousedGwBoardSet; 32]> =
        const { RefCell::new([const { HousedGwBoardSet::empty() }; 32]) };
}

/// What one city's Tourism comes to: two whole numbers.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct CityTourism {
    /// Of all that is not a Relic or the Holy City.
    pub(crate) secular: f64,
    pub(crate) religious: f64,
    /// Percent more against a civilization in the Modern era or later.
    pub(crate) modern_pct: f64,
}

impl CityTourism {
    pub(crate) fn total(&self) -> f64 {
        self.secular + self.religious
    }
}

/// Shipped per-work Tourism: writings 2, works of art 2, artifacts 3, music 4,
/// relics 8.
pub(super) fn printed_work_tourism(kind: &str) -> f64 {
    match kind {
        "writing" | "art" | "religious_art" => 2.0,
        "artifact" => 3.0,
        "music" | "any" => 4.0,
        "relic" => 8.0,
        _ => 0.0,
    }
}

/// The name the Heritage Organization has for a kind of Great Work.
fn law_target(kind: &str) -> &str {
    if kind == "religious_art" {
        "art"
    } else {
        kind
    }
}

/// What an improvement adds to a yield. The game reads both in whole numbers.
fn whole_gain(improved: f64, bare: f64) -> f64 {
    (improved.trunc() - bare.trunc()).max(0.0)
}

/// What a building draws at 10 citizens and, on top of that, at 20: the
/// Stadium's rows and the Prasat's are two modifiers each, and both apply in a
/// city of 20.
fn at_population(citizens: i32, ten: f64, twenty: f64) -> f64 {
    let ten = if citizens >= 10 { ten } else { 0.0 };
    ten + if citizens >= 20 { twenty } else { 0.0 }
}

impl Game {
    pub(super) fn starting_major_count(&self) -> usize {
        self.players
            .iter()
            .filter(|player| player.is_major())
            .count()
    }

    /// Tourism that makes one visitor. Counts the seats, so a caller walking
    /// every pair reads it once rather than once per pair.
    fn tourism_per_visitor(&self) -> f64 {
        self.starting_major_count() as f64 * TOURISM_PER_VISITOR
    }

    fn visiting_tourists_from(&self, source: usize, target: usize, divisor: f64) -> i64 {
        if source == target
            || self.same_team(source, target)
            || !self.players[source].alive
            || !self.players[target].alive
            || !self.players[source].is_major()
            || !self.players[target].is_major()
        {
            return 0;
        }
        // The host's own per-pair count where the mirror recorded one
        // (`GetTouristsFrom`), exactly as `foreign_tourists` prefers the
        // observed aggregate; a native game has no entries.
        if let Some(observed) = self.observed_visiting_tourists.get(&(source, target)) {
            return (*observed).max(0);
        }
        if divisor <= 0.0 {
            return 0;
        }
        let drawn =
            |by: usize| (self.tourism_pressure_against(by, target) / divisor).floor() as i64;
        let ours = drawn(source);
        // A mirrored board has the host's totals and no lifetime Culture.
        if ours <= 0 || !self.observed_public_empire_stats.is_empty() {
            return ours;
        }
        // Nobody can send abroad more tourists than it has: past that, each
        // civilization's share is cut to fit (`docs/FIDELITY.md`, "A
        // civilization hands out only the tourists it has").
        let made = self.tourists_made(target);
        let all = self
            .players
            .iter()
            .filter(|by| {
                by.id != target && by.alive && by.is_major() && !self.same_team(by.id, target)
            })
            .map(|by| drawn(by.id).max(0))
            .sum::<i64>();
        if all <= made {
            ours
        } else {
            ours * made / all
        }
    }

    /// Every tourist `pid`'s Culture has made, at home or abroad.
    fn tourists_made(&self, pid: usize) -> i64 {
        (self.players[pid].culture_lifetime / 100.0).floor() as i64
    }

    pub fn domestic_tourists(&self, pid: usize) -> i64 {
        crate::game::remembered(&self.query_memo.domestic_tourists, pid, || {
            self.domestic_tourists_uncached(pid)
        })
    }

    fn domestic_tourists_uncached(&self, pid: usize) -> i64 {
        // See `foreign_tourists`: the host's own counter wins when observed.
        if let Some(observed) = self
            .observed_public_empire_stats
            .get(&pid)
            .and_then(|stats| stats.domestic_tourists)
        {
            return observed as i64;
        }
        let generated = self.tourists_made(pid);
        let divisor = self.tourism_per_visitor();
        let visiting_elsewhere = self
            .players
            .iter()
            .filter(|source| source.id != pid)
            .map(|source| self.visiting_tourists_from(source.id, pid, divisor))
            .sum::<i64>();
        // A civilization's tourists abroad come out of its own pool, which
        // cannot go below empty: the host's counter never reads negative (0
        // of 174 live readings, 2026-10-31), and a negative native pool let
        // any rival clear the Culture Victory bar against it.
        generated.saturating_sub(visiting_elsewhere).max(0)
    }

    /// Whether `by` is culturally dominant over `over`: more tourists visit it
    /// from everywhere than `over` keeps at home.
    pub(super) fn culturally_dominates(&self, by: usize, over: usize) -> bool {
        if by == over || !self.players[by].is_major() || !self.players[over].is_major() {
            return false;
        }
        // On a live board require both standings. A missing domestic count
        // must never turn into an apparent zero.
        let stats = &self.observed_public_empire_stats;
        if !stats.is_empty() {
            return stats
                .get(&by)
                .and_then(|theirs| theirs.foreign_tourists)
                .zip(stats.get(&over).and_then(|home| home.domestic_tourists))
                .is_some_and(|(visitors, domestic)| visitors > domestic);
        }
        let visitors = self.foreign_tourists(by);
        visitors > 0 && visitors > self.domestic_tourists(over)
    }

    fn government_tourism_intolerance(&self, pid: usize) -> f64 {
        match self.players[pid].government.as_deref() {
            Some(
                "communism"
                | "democracy"
                | "fascism"
                | "corporate_libertarianism"
                | "digital_democracy"
                | "synthetic_technocracy",
            ) => 20.0,
            _ => 0.0,
        }
    }

    pub(super) fn tourism_open_borders(&self, source: usize, target: usize) -> bool {
        self.are_allied(source, target)
            || self.players[target]
                .open_borders_until
                .get(&source)
                .is_some_and(|until| *until > self.turn)
            || self
                .active_trade_deals
                .iter()
                .filter(|deal| deal.ends > self.turn)
                .any(|deal| {
                    (deal.from == target && deal.to == source && deal.offer.open_borders)
                        || (deal.to == target && deal.from == source && deal.request.open_borders)
                })
    }

    /// Whether a Trade Route runs between the two, whoever sends it: the
    /// Tourism of both gains by it.
    pub(crate) fn has_tourism_trade_route(&self, source: usize, target: usize) -> bool {
        self.routes.iter().any(|route| {
            let other = if route.owner == source {
                target
            } else if route.owner == target {
                source
            } else {
                return false;
            };
            route.ends > self.turn
                && self
                    .cities
                    .get(&route.dest)
                    .is_some_and(|city| city.owner == other)
        })
    }

    /// Gathering Storm's international modifiers are summed and then applied
    /// independently to each civilization. Religious penalties affect only
    /// Holy City and Relic Tourism, and are taken of it before the sum is.
    pub(crate) fn international_tourism_multiplier(
        &self,
        source: usize,
        target: usize,
        religious: bool,
    ) -> f64 {
        let mut percent = self.policy_effect(target, crate::name!("incoming_tourism_pct"));
        if self.tourism_open_borders(source, target) {
            percent += 25.0;
        }
        if self.has_tourism_trade_route(source, target) {
            percent += 25.0
                + self.leader_route_tourism_pct(source)
                + self.policy_effect(source, crate::name!("trade_partner_tourism_pct"))
                + self.great_person_bonus(source, "great_person:trade_partner_tourism_pct");
        }
        let governments = [source, target].map(|pid| self.players[pid].government.as_deref());
        if !governments.contains(&None) && governments[0] != governments[1] {
            percent -= self.government_tourism_intolerance(source)
                + self.government_tourism_intolerance(target);
        }
        let rate = (1.0 + percent / 100.0).max(0.0);
        if religious {
            let [doubters, others] = self.religious_tourism_kept(source, target);
            rate * doubters * others
        } else {
            rate
        }
    }

    /// The two shares of a city's religious Tourism that `target` lets in: past
    /// its Enlightenment, which Cristo Redentor ignores, and past a religion of
    /// its own. The second asks for the religion `source` founded and the one
    /// most of `target`'s cities follow; without either there is no cut.
    fn religious_tourism_kept(&self, source: usize, target: usize) -> [f64; 2] {
        let cristo =
            self.empire_wonder_effect(source, crate::name!("religious_tourism_unreduced")) > 0.0;
        let doubters = if cristo {
            1.0
        } else {
            1.0 + self.tree_effect(target, "incoming_religious_tourism_pct") / 100.0
        };
        let founded = self.players[source].religion.as_deref();
        let others = match (founded, self.majority_religion_of(target)) {
            (Some(ours), Some(theirs)) if ours != theirs => 0.5,
            _ => 1.0,
        };
        [doubters, others]
    }

    /// What `cities` of `source` add to its Tourism against `target` in a turn
    /// (`GameCore_XP2.dll` 0x8e8694). The cuts to religious Tourism and the Film
    /// Studio are taken city by city, in whole numbers. Trade Routes, Open
    /// Borders and governments are added up and taken of the sum, which keeps
    /// its fraction.
    pub(super) fn tourism_toward(
        &self,
        source: usize,
        target: usize,
        cities: &[CityTourism],
    ) -> f64 {
        let [doubters, others] = self.religious_tourism_kept(source, target);
        let modern = self.player_era(target) >= 5;
        let sent: f64 = cities
            .iter()
            .map(|city| {
                let religious = ((city.religious * doubters).trunc() * others).trunc();
                let all = city.secular + religious;
                if modern && all > 0.0 {
                    (all * (1.0 + city.modern_pct / 100.0)).trunc()
                } else {
                    all
                }
            })
            .sum();
        sent.max(0.0) * self.international_tourism_multiplier(source, target, false)
    }

    pub fn tourism_pressure_against(&self, source: usize, target: usize) -> f64 {
        let player = &self.players[source];
        if !self.has_met(source, target) {
            // The old mixed ledger could include passive pressure from before
            // contact. Keep only explicit grants, such as Rock Band spillover.
            return player
                .pre_contact_tourism_pressure
                .get(&target)
                .copied()
                .or_else(|| {
                    player.targeted_tourism.get(&target).map(|raw| {
                        raw * self.international_tourism_multiplier(source, target, false)
                    })
                })
                .unwrap_or(0.0);
        }
        player
            .tourism_pressure
            .get(&target)
            .copied()
            .unwrap_or_else(|| self.legacy_tourism_pressure(source, target))
    }

    pub fn foreign_tourists(&self, pid: usize) -> i64 {
        // A live mirror cannot reconstruct tourism from culture history, but
        // the host's World Rankings screen publishes both tourist counters
        // for every major and the mirror records them. Prefer the observation
        // exactly as `score` prefers `observed_score`; a native game has no
        // observed entries and keeps its own arithmetic.
        if let Some(observed) = self
            .observed_public_empire_stats
            .get(&pid)
            .and_then(|stats| stats.foreign_tourists)
        {
            return observed as i64;
        }
        if self.starting_major_count() == 0 || !self.players[pid].alive {
            return 0;
        }
        // Each rival owns a separate integer tourist pool. Fractions do not
        // combine across civilizations, and eliminating a civilization
        // removes both its contributed visitors and future Tourism market.
        let divisor = self.tourism_per_visitor();
        self.players
            .iter()
            .filter(|rival| rival.id != pid && !self.same_team(pid, rival.id))
            .map(|rival| self.visiting_tourists_from(pid, rival.id, divisor))
            .sum()
    }

    /// Percent a city adds to the Tourism of its Relics: Reliquaries, which
    /// triples it as it triples their Faith, and St. Basil's Cathedral.
    fn relic_tourism_pct(&self, city: &City) -> f64 {
        self.city_religion_belief_effect(city, crate::name!("relic_tourism_pct"))
            + self.religious_tourism_pct(city)
    }

    /// Percent St. Basil's Cathedral adds to all religious Tourism of its city,
    /// the Holy City's own with it.
    fn religious_tourism_pct(&self, city: &City) -> f64 {
        let cathedral = crate::name!("st_basils_cathedral");
        if !city.wonder_works(&cathedral) {
            return 0.0;
        }
        let effects = &self.rules.wonders[cathedral].effects;
        effects
            .get("city_religious_tourism_pct")
            .copied()
            .unwrap_or(0.0)
    }

    fn great_work_local_multiplier(&self, city: &City, kind: &str) -> f64 {
        let mut multiplier = if self.world_era >= 5 {
            1.0 + self.city_building_effect(city, crate::name!("modern_civ_tourism_pct")) / 100.0
        } else {
            1.0
        };
        if kind == "relic" {
            // Its percentages are added to those of the empire.
            let others = 100.0 + self.great_work_tourism_pct(city.owner, kind);
            multiplier *= 1.0 + self.relic_tourism_pct(city) / others;
        }
        multiplier
    }

    #[inline]
    fn gw_slots_board_key(&self, pid: usize) -> Option<GwSlotsBoardKey> {
        if Arc::strong_count(&self.rules) <= 1
            || !self.observed_leader_types.is_empty()
            || !self.observed_city_palaces.is_empty()
        {
            return None;
        }
        let palace_cid = self.cities.palace_city_id(pid).unwrap_or(u32::MAX);
        let tiles = self.map.tiles.values().as_slice();
        let has_any_wonder = self.cities.player_has_any_wonder(pid);
        let by_table = super::BuildingYieldTable::get(&self.rules);
        let mut sig = (pid as u64).key_mix()
            ^ u64::from(palace_cid)
            ^ ((self.leader_palace_slots(pid) as u64) << 40);
        with_tourism_tables(&self.rules, |tables| {
            self.cities.with_ids_for_owner(pid, |cids| {
                sig = (sig ^ (cids.len() as u64)).key_mix();
                for &cid in cids {
                    let city = &self.cities[&cid];
                    let flags = u64::from(city.is_capital)
                        | (u64::from(city.encampment_pillaged) << 1)
                        | ((city.original_owner as u64) << 8);
                    sig = (sig ^ (u64::from(cid) << 32) ^ flags).key_mix();
                    if city.keepsakes.bank_works > 0 {
                        let works = city.keepsakes.bank_works as u64;
                        let open = u64::from(self.bank_holds_works(city));
                        sig = (sig ^ (3u64 << 48) ^ (works << 1) ^ open).key_mix();
                    }
                    if !city.buildings.is_empty() {
                        let mut has_gw_building = false;
                        let mut has_non_cc_gw_building = false;
                        for &b in city.buildings.iter() {
                            let bf = tables.building_flags(b);
                            if (bf & BT_HAS_GW_SLOTS) != 0 {
                                has_gw_building = true;
                                has_non_cc_gw_building |= (bf & BT_GW_NEEDS_DISTRICT) != 0;
                                sig = (sig ^ (1u64 << 48) ^ u64::from(b.id())).key_mix();
                            }
                        }
                        if has_gw_building {
                            if !city.pillaged_buildings.is_empty() {
                                for &b in city.pillaged_buildings.iter() {
                                    if (tables.building_flags(b) & BT_HAS_GW_SLOTS) != 0 {
                                        sig = (sig ^ (2u64 << 48) ^ u64::from(b.id())).key_mix();
                                    }
                                }
                            }
                            if has_non_cc_gw_building && !city.districts.is_empty() {
                                for (d, pos) in city.districts.iter() {
                                    let fam = by_table.district_family_of(*d);
                                    if !tables.gw_host_district_families.contains(&fam) {
                                        continue;
                                    }
                                    let tile_pillaged = u64::from(
                                        self.map
                                            .tiles
                                            .index_of(*pos)
                                            .is_some_and(|idx| tiles[idx].pillaged),
                                    );
                                    let pword =
                                        ((pos.0 as i64 as u64) << 32) | (pos.1 as u32 as u64);
                                    sig = (sig
                                        ^ (3u64 << 48)
                                        ^ (tile_pillaged << 56)
                                        ^ u64::from(d.id()))
                                    .key_mix();
                                    sig = (sig ^ pword).key_mix();
                                }
                            }
                        }
                    }
                    if has_any_wonder && !city.wonders.is_empty() {
                        for &w in city.wonders.keys() {
                            if tables.wonder_slots(w) {
                                sig = (sig ^ (4u64 << 48) ^ u64::from(w.id())).key_mix();
                            }
                        }
                    }
                }
            });
        });
        sig ^= sig >> 29;
        Some(GwSlotsBoardKey {
            rules_ptr: Arc::as_ptr(&self.rules) as usize,
            pid,
            palace_cid,
            sig,
        })
    }

    #[inline]
    fn housed_gw_board_key(
        &self,
        pid: usize,
        counts: [usize; 6],
        legacy_artists: i64,
    ) -> Option<HousedGwBoardKey> {
        if (pid == 0 && self.observed_great_work_housing.is_some())
            || self.query_memo.policy_reads_on.get()
            || Arc::strong_count(&self.rules) <= 1
            || !self.observed_leader_types.is_empty()
            || !self.observed_city_palaces.is_empty()
        {
            return None;
        }
        let player = self.players.get(pid)?;
        if !player.attached_modifiers.is_empty() {
            return None;
        }
        let (tech_bits, civic_bits) = self.player_tech_civic_bits(pid)?;
        let world_era_modern = self.world_era >= 5;
        let names = TourismNames::get();
        let mut extra_sig =
            ((player.policies.len() as u64) << 1) | u64::from(player.anarchy_turns == 0);
        extra_sig = extra_sig.key_mix();
        for &pol in &player.policies {
            extra_sig = (extra_sig ^ u64::from(pol.id())).key_mix();
        }
        if let Some(gov) = player.government.as_deref() {
            let mut gh = 0xcbf2_9ce4_8422_2325u64 ^ (gov.len() as u64);
            for &b in gov.as_bytes() {
                gh = (gh ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
            }
            extra_sig = (extra_sig ^ gh).key_mix();
        }
        if !self.active_congress_effects.is_empty() {
            for eff in &self.active_congress_effects {
                if eff.expires > self.turn && eff.resolution == "heritage_organization" {
                    let opt = if eff.outcome == "A" {
                        1u64
                    } else if eff.outcome == "B" {
                        2u64
                    } else {
                        3u64
                    };
                    let mut th = opt.key_mix();
                    for &b in eff.target.as_bytes() {
                        th = (th ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
                    }
                    extra_sig = (extra_sig ^ th).key_mix();
                }
            }
        }
        let palace_cid = self.cities.palace_city_id(pid).unwrap_or(u32::MAX);
        let tiles = self.map.tiles.values().as_slice();
        let has_any_wonder = self.cities.player_has_any_wonder(pid);
        let by_table = super::BuildingYieldTable::get(&self.rules);
        let check_relics = counts[3] > 0 || legacy_artists > 0;
        let mut slots_sig = (pid as u64).key_mix()
            ^ u64::from(palace_cid)
            ^ ((self.leader_palace_slots(pid) as u64) << 40);
        with_tourism_tables(&self.rules, |tables| {
            let any_reliquaries = check_relics
                && !tables.reliquaries_beliefs.is_empty()
                && self.players.iter().any(|p| {
                    !p.religion_beliefs.is_empty()
                        && p.religion_beliefs
                            .iter()
                            .any(|b| tables.reliquaries_beliefs.contains(b))
                });
            self.cities.with_ids_for_owner(pid, |cids| {
                slots_sig = (slots_sig ^ (cids.len() as u64)).key_mix();
                for &cid in cids {
                    let city = &self.cities[&cid];
                    let flags = u64::from(city.is_capital)
                        | (u64::from(city.encampment_pillaged) << 1)
                        | ((city.original_owner as u64) << 8);
                    slots_sig = (slots_sig ^ (u64::from(cid) << 32) ^ flags).key_mix();
                    let mut city_has_gw_slot =
                        cid == palace_cid || (palace_cid == u32::MAX && city.is_capital);
                    let mut has_modern = false;
                    if !city.buildings.is_empty() {
                        let mut has_gw_building = false;
                        let mut has_non_cc_gw_building = false;
                        for &b in city.buildings.iter() {
                            let bf = tables.building_flags(b);
                            if (bf & BT_HAS_GW_SLOTS) != 0 {
                                has_gw_building = true;
                                city_has_gw_slot = true;
                                has_non_cc_gw_building |= (bf & BT_GW_NEEDS_DISTRICT) != 0;
                                slots_sig =
                                    (slots_sig ^ (1u64 << 48) ^ u64::from(b.id())).key_mix();
                            }
                            if world_era_modern && (bf & BT_MODERN_TOURISM) != 0 {
                                has_modern = true;
                                let pill = u64::from(city.pillaged_buildings.contains(&b));
                                extra_sig = (extra_sig
                                    ^ (u64::from(cid) << 32)
                                    ^ (u64::from(b.id()) << 1)
                                    ^ pill)
                                    .key_mix();
                            }
                        }
                        if has_gw_building && !city.pillaged_buildings.is_empty() {
                            for &b in city.pillaged_buildings.iter() {
                                if (tables.building_flags(b) & BT_HAS_GW_SLOTS) != 0 {
                                    slots_sig =
                                        (slots_sig ^ (2u64 << 48) ^ u64::from(b.id())).key_mix();
                                }
                            }
                        }
                        if (has_non_cc_gw_building || has_modern) && !city.districts.is_empty() {
                            for (d, pos) in city.districts.iter() {
                                let fam = by_table.district_family_of(*d);
                                let want_gw = has_non_cc_gw_building
                                    && tables.gw_host_district_families.contains(&fam);
                                let want_modern = has_modern
                                    && tables.modern_host_district_families.contains(&fam);
                                if !want_gw && !want_modern {
                                    continue;
                                }
                                let tile_pillaged = u64::from(
                                    self.map
                                        .tiles
                                        .index_of(*pos)
                                        .is_some_and(|idx| tiles[idx].pillaged),
                                );
                                let pword = ((pos.0 as i64 as u64) << 32) | (pos.1 as u32 as u64);
                                if want_gw {
                                    slots_sig = (slots_sig
                                        ^ (3u64 << 48)
                                        ^ (tile_pillaged << 56)
                                        ^ u64::from(d.id()))
                                    .key_mix();
                                    slots_sig = (slots_sig ^ pword).key_mix();
                                }
                                if want_modern {
                                    extra_sig = (extra_sig
                                        ^ (5u64 << 48)
                                        ^ (tile_pillaged << 56)
                                        ^ u64::from(d.id()))
                                    .key_mix();
                                    extra_sig = (extra_sig ^ pword).key_mix();
                                }
                            }
                        }
                    }
                    if has_any_wonder && !city.wonders.is_empty() {
                        for &w in city.wonders.keys() {
                            if tables.wonder_slots(w) {
                                city_has_gw_slot = true;
                                slots_sig =
                                    (slots_sig ^ (4u64 << 48) ^ u64::from(w.id())).key_mix();
                            }
                        }
                    }
                    if check_relics && city_has_gw_slot {
                        let has_st_basil = has_any_wonder
                            && !city.wonders.is_empty()
                            && city.wonder_works(&names.st_basils_cathedral);
                        let relic_pct = if any_reliquaries {
                            self.city_religion_belief_effect(city, names.relic_tourism_pct)
                        } else {
                            0.0
                        };
                        extra_sig = (extra_sig
                            ^ (u64::from(cid) << 32)
                            ^ u64::from(has_st_basil)
                            ^ relic_pct.to_bits())
                        .key_mix();
                    }
                }
            });
        });
        slots_sig ^= slots_sig >> 29;
        extra_sig ^= extra_sig >> 29;
        let slots_key = GwSlotsBoardKey {
            rules_ptr: Arc::as_ptr(&self.rules) as usize,
            pid,
            palace_cid,
            sig: slots_sig,
        };
        Some(HousedGwBoardKey {
            slots_key,
            owner_cities_gen: self.cities.owner_generation(pid),
            counts,
            legacy_artists,
            tech_bits,
            civic_bits,
            world_era_modern,
            extra_sig,
        })
    }

    pub(super) fn great_work_slots(&self, pid: usize) -> Vec<(u32, String)> {
        crate::game::remembered(&self.query_memo.gw_slots, pid, || {
            self.great_work_slots_arc(pid).as_ref().clone()
        })
    }

    fn great_work_slots_cached(&self, pid: usize) -> (Arc<Vec<(u32, String)>>, [usize; 7]) {
        if let Some(key) = self.gw_slots_board_key(pid) {
            let tag = key.tag();
            let set_idx = (key.pid.wrapping_mul(0x9E37_79B9) ^ (key.sig as usize)) & 31;
            let hit = GW_SLOTS_BOARD_CACHE.with(|cell| {
                let mut sets = cell.borrow_mut();
                let set = &mut sets[set_idx];
                for w in 0..8 {
                    if set.tags[w] != tag {
                        continue;
                    }
                    if let Some(entry) = set.ways[w].as_ref() {
                        if entry.key == key && entry.rules_weak.strong_count() > 0 {
                            let res = (Arc::clone(&entry.slots), entry.slot_counts);
                            let stamp = set.tick();
                            if let Some(e) = set.ways[w].as_mut() {
                                e.last_use = stamp;
                            }
                            return Some(res);
                        }
                    }
                }
                None
            });
            if let Some((cached, counts)) = hit {
                if gw_cache_audit_enabled() {
                    let fresh = self.great_work_slots_uncached(pid);
                    assert_eq!(
                        *cached, fresh,
                        "CIVVIS_GW_CACHE_AUDIT: stale great_work_slots for seat {pid} on turn {}",
                        self.turn
                    );
                }
                return (cached, counts);
            }
            let raw = self.great_work_slots_uncached(pid);
            let slot_counts = count_gw_slot_pools(&raw);
            let built = Arc::new(raw);
            GW_SLOTS_BOARD_CACHE.with(|cell| {
                let mut sets = cell.borrow_mut();
                let set = &mut sets[set_idx];
                let mut victim = 0usize;
                let mut lru_use = u32::MAX;
                for (w, s) in set.ways.iter().enumerate() {
                    match s {
                        None => {
                            victim = w;
                            break;
                        }
                        Some(e) if e.rules_weak.strong_count() == 0 => {
                            victim = w;
                            break;
                        }
                        Some(e) if e.last_use < lru_use => {
                            lru_use = e.last_use;
                            victim = w;
                        }
                        _ => {}
                    }
                }
                let stamp = set.tick();
                set.tags[victim] = tag;
                set.ways[victim] = Some(GwSlotsBoardEntry {
                    key,
                    rules_weak: Arc::downgrade(&self.rules),
                    slots: Arc::clone(&built),
                    slot_counts,
                    last_use: stamp,
                });
            });
            return (built, slot_counts);
        }
        let raw = self.great_work_slots_uncached(pid);
        let slot_counts = count_gw_slot_pools(&raw);
        (Arc::new(raw), slot_counts)
    }

    fn great_work_slots_arc(&self, pid: usize) -> Arc<Vec<(u32, String)>> {
        self.great_work_slots_cached(pid).0
    }

    /// Borrow a player's memoized Great Work slots without cloning the `Vec` or
    /// its `String` slot kinds on every query.
    fn with_great_work_slots<R>(&self, pid: usize, f: impl FnOnce(&[(u32, String)]) -> R) -> R {
        if let Ok(guard) = self.query_memo.gw_slots.try_borrow() {
            if let Some(map) = guard.as_ref() {
                if let Some(slots) = map.get(&pid) {
                    return f(slots);
                }
            }
        }
        let slots = self.great_work_slots_arc(pid);
        f(&slots)
    }

    /// Read all six standard `great_work:*` counters in one B-tree range walk
    /// instead of six separate lookups.
    fn standard_great_work_counts(player: &Player) -> ([usize; 6], usize) {
        debug_assert_eq!(GREAT_WORK_COUNTERS.len(), 6);
        let mut counts = [0usize; 6];
        let mut total = 0usize;
        if !player.counters.has_great_work_rules() {
            return (counts, total);
        }
        player
            .counters
            .for_each_rule_in_range("great_work:", "great_work;", |key, raw| {
                if raw <= 0 {
                    return;
                }
                let idx = match key {
                    "great_work:art" => 0,
                    "great_work:artifact" => 1,
                    "great_work:music" => 2,
                    "great_work:relic" => 3,
                    "great_work:religious_art" => 4,
                    "great_work:writing" => 5,
                    _ => return,
                };
                let count = raw as usize;
                counts[idx] = count;
                total += count;
            });
        (counts, total)
    }

    pub(in crate::game) fn can_house_great_works_fast(
        &self,
        pid: usize,
        kind: &str,
        additional: usize,
    ) -> bool {
        if pid == 0 && self.observed_great_work_housing.is_some() {
            let count = |allocation: &BTreeMap<u32, BTreeMap<String, usize>>| {
                allocation
                    .values()
                    .flat_map(|works| works.values())
                    .sum::<usize>()
            };
            let before = count(&self.housed_great_works(pid));
            return count(&self.housed_great_works_with_extra(pid, Some((kind, additional))))
                == before + additional;
        }
        if additional == 0 {
            return true;
        }
        let player = &self.players[pid];
        let (counts, named_total) = Self::standard_great_work_counts(player);
        let legacy = if named_total == 0 {
            player.gp_claimed.get("artist").copied().unwrap_or(0).max(0) as usize * 3
        } else {
            0
        };
        if named_total == 0 && legacy > 0 {
            let count = |allocation: &BTreeMap<u32, BTreeMap<String, usize>>| {
                allocation
                    .values()
                    .flat_map(|works| works.values())
                    .sum::<usize>()
            };
            let before = count(&self.housed_great_works(pid));
            return count(&self.housed_great_works_with_counts(
                pid,
                counts,
                named_total,
                Some((kind, additional)),
            )) == before + additional;
        }
        // Standard placement fills compatible typed slots first (religious art
        // takes a Cathedral's slot and then any slot for art; other art never
        // enters a Cathedral), then places overflow into `"any"` slots, which
        // take every kind but artifacts (`GreatWork_ValidSubTypes`).
        // Multipliers choose which slot gets a work, never total capacity.
        let [s_relic, s_music, s_art, s_artifact, s_writing, s_any, s_religious] =
            if let Ok(guard) = self.query_memo.gw_slots.try_borrow() {
                if let Some(slots) = guard.as_ref().and_then(|map| map.get(&pid)) {
                    if slots.is_empty() {
                        return false;
                    }
                    count_gw_slot_pools(slots)
                } else {
                    drop(guard);
                    let (slots, slot_counts) = self.great_work_slots_cached(pid);
                    if slots.is_empty() {
                        return false;
                    }
                    slot_counts
                }
            } else {
                let (slots, slot_counts) = self.great_work_slots_cached(pid);
                if slots.is_empty() {
                    return false;
                }
                slot_counts
            };
        let total_housed = |w: [usize; 6], total: usize| {
            let in_cathedrals = w[4].min(s_religious);
            let typed = w[3].min(s_relic)
                + w[2].min(s_music)
                + in_cathedrals
                + (w[0] + w[4] - in_cathedrals).min(s_art)
                + w[5].min(s_writing);
            (total - w[1]).min(typed + s_any) + w[1].min(s_artifact)
        };
        let before = total_housed(counts, named_total);
        let mut after_counts = counts;
        match kind {
            "art" => after_counts[0] += additional,
            "artifact" => after_counts[1] += additional,
            "music" => after_counts[2] += additional,
            "relic" => after_counts[3] += additional,
            "religious_art" => after_counts[4] += additional,
            "writing" => after_counts[5] += additional,
            _ => {}
        }
        let after = total_housed(after_counts, named_total + additional);
        after == before + additional
    }

    /// Sundiata's native leader modifier adds two Writing slots to each
    /// Market. Stock Mali and hosts with no known leader keep the base slots.
    pub(crate) fn native_market_writing_slots(leader: &str) -> i32 {
        if leader == "LEADER_SUNDIATA_KEITA" {
            2
        } else {
            0
        }
    }

    /// Whether the Bank Giovanni de' Medici gave a city is open for his works.
    pub(in crate::game) fn bank_holds_works(&self, city: &City) -> bool {
        city.buildings.iter().any(|bank| {
            self.building_is_family(*bank, crate::name!("bank"))
                && !city.pillaged_buildings.contains(bank)
                && self.building_district_is_active(city, bank)
        })
    }

    fn great_work_slots_uncached(&self, pid: usize) -> Vec<(u32, String)> {
        let names = TourismNames::get();
        let mut slots = Vec::new();
        let market_writing = if self.observed_leader_types.is_empty() {
            0
        } else {
            self.observed_leader_types
                .get(&pid)
                .map_or(0, |leader| Self::native_market_writing_slots(leader))
        };
        let palace_slots = &self.rules.buildings[names.palace].great_work_slots;
        let has_observed_palaces = !self.observed_city_palaces.is_empty();
        with_tourism_tables(&self.rules, |tables| {
            self.cities.with_ids_for_owner(pid, |cids| {
                let mut palace_found = false;
                for &cid in cids {
                    let city = &self.cities[&cid];
                    if (has_observed_palaces || !palace_found) && self.city_has_palace(city) {
                        palace_found = true;
                        for (kind, count) in palace_slots {
                            slots.extend(std::iter::repeat_n(
                                (city.id, kind.clone()),
                                (*count).max(0) as usize,
                            ));
                        }
                        slots.extend(std::iter::repeat_n(
                            (city.id, "any".to_owned()),
                            self.leader_palace_slots(pid),
                        ));
                    }
                    // A building with no slots adds nothing however its district
                    // stands, so it is passed over before its district is asked about:
                    // most of a city's buildings hold no Great Work, and that question
                    // walks the city's districts.
                    if !city.buildings.is_empty() {
                        let has_pillaged = !city.pillaged_buildings.is_empty();
                        for building in city.buildings.iter() {
                            if (tables.building_flags(*building) & BT_HAS_GW_SLOTS) == 0 {
                                continue;
                            }
                            if (has_pillaged && city.pillaged_buildings.contains(building))
                                || !self.building_district_is_active(city, building)
                            {
                                continue;
                            }
                            for (kind, count) in &self.rules.buildings[building].great_work_slots {
                                slots.extend(std::iter::repeat_n(
                                    (city.id, kind.clone()),
                                    (*count).max(0) as usize,
                                ));
                            }
                        }
                        if market_writing > 0
                            && city.buildings.contains(&names.market)
                            && (!has_pillaged || !city.pillaged_buildings.contains(&names.market))
                            && self.building_district_is_active(city, names.market)
                        {
                            slots.extend(std::iter::repeat_n(
                                (city.id, "writing".to_owned()),
                                market_writing as usize,
                            ));
                        }
                    }
                    if city.keepsakes.bank_works > 0 && self.bank_holds_works(city) {
                        slots.extend(std::iter::repeat_n(
                            (city.id, "any".to_owned()),
                            city.keepsakes.bank_works as usize,
                        ));
                    }
                    if !city.wonders.is_empty() {
                        for wonder in city.wonders.keys() {
                            if !tables.wonder_slots(*wonder) {
                                continue;
                            }
                            for (kind, count) in &self.rules.wonders[wonder].great_work_slots {
                                slots.extend(std::iter::repeat_n(
                                    (city.id, kind.clone()),
                                    (*count).max(0) as usize,
                                ));
                            }
                        }
                    }
                }
            });
        });
        slots
    }

    pub(super) fn housed_great_works_with_extra(
        &self,
        pid: usize,
        extra: Option<(&str, usize)>,
    ) -> BTreeMap<u32, BTreeMap<String, usize>> {
        let (counts, named_total) = Self::standard_great_work_counts(&self.players[pid]);
        self.housed_great_works_with_counts(pid, counts, named_total, extra)
    }

    fn housed_great_works_with_counts(
        &self,
        pid: usize,
        counts: [usize; 6],
        named_total: usize,
        extra: Option<(&str, usize)>,
    ) -> BTreeMap<u32, BTreeMap<String, usize>> {
        let player = &self.players[pid];
        let legacy = if named_total == 0 {
            player.gp_claimed.get("artist").copied().unwrap_or(0).max(0) as usize * 3
        } else {
            0
        };
        if named_total == 0 && legacy == 0 && extra.is_none_or(|(_, count)| count == 0) {
            return BTreeMap::new();
        }
        // Keep counts in lexical key order matching the old `BTreeMap<String, usize>`
        // without allocating six `String` keys or walking B-tree nodes per lookup.
        let mut available: Vec<(&str, usize)> = Vec::with_capacity(GREAT_WORK_COUNTERS.len() + 1);
        for (kind, count) in [
            ("art", counts[0]),
            ("artifact", counts[1]),
            ("music", counts[2]),
            ("relic", counts[3]),
            ("religious_art", counts[4]),
            ("writing", counts[5]),
        ] {
            available.push((kind, count));
        }
        self.with_great_work_slots(pid, |slots| {
            let mut housed = BTreeMap::<u32, BTreeMap<String, usize>>::new();
            if named_total == 0 && legacy > 0 {
                // Pre-named-Great-Person saves represented each generic Artist as
                // three works that matched the slots available at the time.
                let mut ranked_slots: Vec<(usize, &(u32, String))> = slots
                    .iter()
                    .enumerate()
                    // Legacy generic Artists predate the universal Palace
                    // slot model and filled typed cultural-building slots.
                    .filter(|(_, (_, kind))| kind != "any")
                    .collect();
                ranked_slots.sort_by_shared(
                    |(left_index, (left_city, left_kind)),
                     (right_index, (right_city, right_kind))| {
                        let left_value = self.great_work_tourism(pid, left_kind)
                            * self.great_work_local_multiplier(&self.cities[left_city], left_kind);
                        let right_value = self.great_work_tourism(pid, right_kind)
                            * self
                                .great_work_local_multiplier(&self.cities[right_city], right_kind);
                        right_value
                            .partial_cmp(&left_value)
                            .unwrap_or(std::cmp::Ordering::Equal)
                            .then_with(|| left_city.cmp(right_city))
                            .then_with(|| left_index.cmp(right_index))
                    },
                );
                let mut occupied: BTreeSet<usize> = ranked_slots
                    .iter()
                    .take(legacy)
                    .map(|(index, _)| *index)
                    .collect();
                for (_, (city, slot_kind)) in ranked_slots.into_iter().take(legacy) {
                    *housed
                        .entry(*city)
                        .or_default()
                        .entry(slot_kind.clone())
                        .or_insert(0) += 1;
                }
                if let Some((work, count)) = extra {
                    let compatible =
                        |slot: &str| work == slot || (work == "religious_art" && slot == "art");
                    for _ in 0..count {
                        let destination = slots
                            .iter()
                            .enumerate()
                            .find(|(index, (_, slot))| {
                                !occupied.contains(index) && compatible(slot)
                            })
                            .or_else(|| {
                                slots.iter().enumerate().find(|(index, (_, slot))| {
                                    !occupied.contains(index) && slot == "any"
                                })
                            });
                        let Some((index, (city, _))) = destination else {
                            break;
                        };
                        occupied.insert(index);
                        *housed
                            .entry(*city)
                            .or_default()
                            .entry(work.to_string())
                            .or_insert(0) += 1;
                    }
                }
                return housed;
            }
            let mut remaining = named_total;
            if let Some((kind, count)) = extra {
                remaining += count;
                match available.binary_search_by_key(&kind, |(k, _)| *k) {
                    Ok(idx) => available[idx].1 += count,
                    Err(idx) => available.insert(idx, (kind, count)),
                }
            }
            if slots.is_empty() || remaining == 0 {
                return housed;
            }

            // ★★ EACH SLOT PRICED ONCE, NOT AT BOTH ENDS OF EVERY COMPARISON.
            // This runs once per seat in every fresh memo scope that asks for a
            // city's yields (2% of a site game and of a gene screen), and its
            // sorts asked `great_work_local_multiplier` — a building-effect and a
            // belief-effect read — twice per comparison, and the Tourism of a
            // kind, which is the seat's and the same in every city, twice per
            // comparison per open slot. Each is now asked once and the same
            // comparator reads the kept number, so every comparison answers as
            // before and every sort orders as before.
            //
            // Two passes are skipped outright, because neither can change what is
            // housed: a kind with no work to place (nothing is taken from its
            // candidates), and a sort whose candidates all receive a work anyway
            // (`housed` and `used` are keyed, so the order they are filled in is
            // not visible).
            GW_SCRATCH.with(|cell| {
                let mut scratch = cell.borrow_mut();
                let GreatWorkScratch {
                    tags,
                    used,
                    multiplier,
                    candidates,
                    any_slots,
                } = &mut *scratch;
                tags.clear();
                tags.extend(slots.iter().map(|(_, s)| gw_slot_tag(s.as_str())));
                used.clear();
                used.resize(slots.len(), false);
                let modern_or_later = self.world_era >= 5;
                let slots_sorted_by_city = slots.windows(2).all(|w| w[0].0 <= w[1].0);
                // `GreatWork_ValidSubTypes`: a Cathedral's slot takes religious
                // art alone, and a slot for art takes religious art as well. So
                // religious art goes to the Cathedrals first and leaves the
                // other slots to the other art.
                for (work, slot_tag) in [
                    ("relic", GW_SLOT_RELIC),
                    ("music", GW_SLOT_MUSIC),
                    ("religious_art", GW_SLOT_RELIGIOUS_ART),
                    ("religious_art", GW_SLOT_ART),
                    ("art", GW_SLOT_ART),
                    ("artifact", GW_SLOT_ARTIFACT),
                    ("writing", GW_SLOT_WRITING),
                ] {
                    let Ok(avail_idx) = available.binary_search_by_key(&work, |(k, _)| *k) else {
                        continue;
                    };
                    let count = available[avail_idx].1;
                    if count == 0 {
                        continue;
                    }
                    // Before the Modern era, non-relic local multipliers are
                    // identically 1.0 in every city, so ascending `(city.id, index)`
                    // order already matches the ranked slot order.
                    let uniform_multiplier = !modern_or_later && slot_tag != GW_SLOT_RELIC;
                    if uniform_multiplier && slots_sorted_by_city {
                        let mut taken = 0usize;
                        for (index, &tag) in tags.iter().enumerate() {
                            if !used[index] && slot_tag == tag {
                                used[index] = true;
                                bump_housed_work(&mut housed, slots[index].0, work);
                                taken += 1;
                                if taken == count {
                                    break;
                                }
                            }
                        }
                        available[avail_idx].1 -= taken;
                        remaining -= taken;
                        continue;
                    }
                    candidates.clear();
                    for (index, &tag) in tags.iter().enumerate() {
                        if !used[index] && slot_tag == tag {
                            candidates.push(index);
                        }
                    }
                    if candidates.len() > count && !uniform_multiplier {
                        if multiplier.len() < slots.len() {
                            multiplier.resize(slots.len(), 0.0);
                        }
                        for &index in candidates.iter() {
                            multiplier[index] = self
                                .great_work_local_multiplier(&self.cities[&slots[index].0], work);
                        }
                        candidates.sort_by_shared(|left, right| {
                            multiplier[*right]
                                .partial_cmp(&multiplier[*left])
                                .unwrap_or(std::cmp::Ordering::Equal)
                                .then_with(|| slots[*left].0.cmp(&slots[*right].0))
                                .then_with(|| left.cmp(right))
                        });
                    } else if candidates.len() > count && !slots_sorted_by_city {
                        candidates.sort_by_key_shared(|index| (slots[*index].0, *index));
                    }
                    let take = candidates.len().min(count);
                    for &index in &candidates[..take] {
                        used[index] = true;
                        bump_housed_work(&mut housed, slots[index].0, work);
                    }
                    available[avail_idx].1 -= take;
                    remaining -= take;
                }
                if remaining == 0 {
                    return housed;
                }

                // The other artifacts have nowhere to go: a slot for any work
                // takes every kind but theirs (`GreatWork_ValidSubTypes`).
                if let Ok(artifacts) = available.binary_search_by_key(&"artifact", |(k, _)| *k) {
                    remaining -= std::mem::take(&mut available[artifacts].1);
                    if remaining == 0 {
                        return housed;
                    }
                }

                any_slots.clear();
                for (index, &tag) in tags.iter().enumerate() {
                    if !used[index] && tag == GW_SLOT_ANY {
                        any_slots.push(index);
                    }
                }
                if any_slots.is_empty() {
                    return housed;
                }
                if !slots_sorted_by_city {
                    any_slots.sort_by_key_shared(|index| (slots[*index].0, *index));
                }
                let mut kind_tourism: Vec<(&str, f64)> = Vec::new();
                for &index in any_slots.iter() {
                    if remaining == 0 {
                        break;
                    }
                    let city = &self.cities[&slots[index].0];
                    let mut live_count = 0usize;
                    let mut only_idx = 0usize;
                    for (idx, (_, count)) in available.iter().enumerate() {
                        if *count > 0 {
                            live_count += 1;
                            only_idx = idx;
                        }
                    }
                    let best_idx = match live_count {
                        0 => None,
                        // One kind left: `max_by` hands it back without comparing.
                        1 => Some(only_idx),
                        _ => {
                            let mut best: Option<(usize, &str, f64)> = None;
                            for (idx, &(kind, count)) in available.iter().enumerate() {
                                if count == 0 {
                                    continue;
                                }
                                let tourism =
                                    match kind_tourism.iter().find(|(known, _)| *known == kind) {
                                        Some((_, tourism)) => *tourism,
                                        None => {
                                            let tourism = self.great_work_tourism(pid, kind);
                                            kind_tourism.push((kind, tourism));
                                            tourism
                                        }
                                    };
                                let value = tourism * self.great_work_local_multiplier(city, kind);
                                let better = match best {
                                    None => true,
                                    Some((_, best_kind, best_value)) => {
                                        match value
                                            .partial_cmp(&best_value)
                                            .unwrap_or(std::cmp::Ordering::Equal)
                                            .then_with(|| best_kind.cmp(kind))
                                        {
                                            std::cmp::Ordering::Greater
                                            | std::cmp::Ordering::Equal => true,
                                            std::cmp::Ordering::Less => false,
                                        }
                                    }
                                };
                                if better {
                                    best = Some((idx, kind, value));
                                }
                            }
                            best.map(|(idx, _, _)| idx)
                        }
                    };
                    let Some(best_idx) = best_idx else { break };
                    let kind = available[best_idx].0;
                    available[best_idx].1 -= 1;
                    remaining -= 1;
                    bump_housed_work(&mut housed, city.id, kind);
                }
                housed
            })
        })
    }

    /// Housing Great Works assigns them across every city the player owns, and
    /// `city_yields` runs the whole assignment to read one city's entry.
    /// Share the ordered allocation within a query instead of copying it for
    /// each city. An escaped snapshot stays immutable after the query ends.
    pub(crate) fn housed_great_works(&self, pid: usize) -> Arc<GreatWorksByCity> {
        crate::game::remembered(&self.query_memo.housed_works, pid, || {
            let player = &self.players[pid];
            if !(pid == 0 && self.observed_great_work_housing.is_some()) {
                let (counts, named_total) = Self::standard_great_work_counts(player);
                let legacy_artists = if named_total == 0 {
                    player.gp_claimed.get("artist").copied().unwrap_or(0).max(0)
                } else {
                    0
                };
                if named_total == 0 && legacy_artists <= 0 {
                    return empty_housed_works_arc();
                }
                if let Some(key) = self.housed_gw_board_key(pid, counts, legacy_artists) {
                    let tag = key.tag();
                    let set_idx = (key.slots_key.pid.wrapping_mul(0x9E37_79B9)
                        ^ (key.slots_key.sig as usize)
                        ^ (key.extra_sig as usize))
                        & 31;
                    let hit = HOUSED_GW_BOARD_CACHE.with(|cell| {
                        let mut sets = cell.borrow_mut();
                        let set = &mut sets[set_idx];
                        for w in 0..8 {
                            if set.tags[w] != tag {
                                continue;
                            }
                            if let Some(entry) = set.ways[w].as_ref() {
                                if entry.key == key && entry.rules_weak.strong_count() > 0 {
                                    let res = Arc::clone(&entry.housed);
                                    let stamp = set.tick();
                                    if let Some(e) = set.ways[w].as_mut() {
                                        e.last_use = stamp;
                                    }
                                    return Some(res);
                                }
                            }
                        }
                        None
                    });
                    if let Some(cached) = hit {
                        if gw_cache_audit_enabled() {
                            let fresh = self.housed_great_works_uncached(pid);
                            assert_eq!(
                                *cached, fresh,
                                "CIVVIS_GW_CACHE_AUDIT: stale housed_great_works for seat {pid} on turn {}",
                                self.turn
                            );
                        }
                        return cached;
                    }
                    let allocation =
                        self.housed_great_works_with_counts(pid, counts, named_total, None);
                    let built = if allocation.is_empty() {
                        empty_housed_works_arc()
                    } else {
                        Arc::new(allocation)
                    };
                    HOUSED_GW_BOARD_CACHE.with(|cell| {
                        let mut sets = cell.borrow_mut();
                        let set = &mut sets[set_idx];
                        let mut victim = 0usize;
                        let mut lru_use = u32::MAX;
                        for (w, s) in set.ways.iter().enumerate() {
                            match s {
                                None => {
                                    victim = w;
                                    break;
                                }
                                Some(e) if e.rules_weak.strong_count() == 0 => {
                                    victim = w;
                                    break;
                                }
                                Some(e) if e.last_use < lru_use => {
                                    lru_use = e.last_use;
                                    victim = w;
                                }
                                _ => {}
                            }
                        }
                        let stamp = set.tick();
                        set.tags[victim] = tag;
                        set.ways[victim] = Some(HousedGwBoardEntry {
                            key,
                            rules_weak: Arc::downgrade(&self.rules),
                            housed: Arc::clone(&built),
                            last_use: stamp,
                        });
                    });
                    return built;
                }
                let allocation =
                    self.housed_great_works_with_counts(pid, counts, named_total, None);
                return if allocation.is_empty() {
                    empty_housed_works_arc()
                } else {
                    Arc::new(allocation)
                };
            }
            let allocation = self.housed_great_works_uncached(pid);
            if allocation.is_empty() {
                empty_housed_works_arc()
            } else {
                Arc::new(allocation)
            }
        })
    }

    pub(super) fn housed_great_works_uncached(
        &self,
        pid: usize,
    ) -> BTreeMap<u32, BTreeMap<String, usize>> {
        // The host's placement, where the mirror has read it (seat 0 only:
        // the export names our own cities' works).
        if pid == 0 {
            if let Some(observed) = &self.observed_great_work_housing {
                return observed
                    .iter()
                    .filter(|(city, _)| self.cities.get(city).is_some_and(|c| c.owner == pid))
                    .map(|(city, kinds)| (*city, kinds.clone()))
                    .collect();
            }
        }
        let player = &self.players[pid];
        let (counts, named_total) = Self::standard_great_work_counts(player);
        if named_total == 0 && player.gp_claimed.get("artist").copied().unwrap_or(0) <= 0 {
            // With no named or legacy works, slots cannot change the answer.
            return BTreeMap::new();
        }
        self.housed_great_works_with_counts(pid, counts, named_total, None)
    }

    /// Tourism from Relics and the Holy City, which some civilizations let in
    /// only in part (`religious_tourism_kept`).
    pub fn religious_tourism_per_turn(&self, pid: usize) -> f64 {
        self.city_tourism(pid)
            .iter()
            .map(|city| city.religious)
            .sum()
    }

    /// Current tourism generated by this civilization each turn.
    ///
    /// Named Great Works occupy compatible active building/wonder slots;
    /// legacy generic-Artist saves retain their former three-work fallback.
    fn add_tourism_source(
        total: &mut f64,
        by_tile: &mut Option<&mut BTreeMap<Pos, f64>>,
        position: Pos,
        amount: f64,
    ) {
        *total += amount;
        Self::record_tourism_source(by_tile, position, amount);
    }

    /// Kenzo Tange, `EFFECT_ADJUST_DISTRICT_TOURISM_ADJACENCY_YIELD_MODIFIER`:
    /// Tourism equal to the Science, Culture and Production a district has
    /// from what it stands beside, and to half the Gold and Faith.
    fn district_adjacency_tourism(&self, city: &City, district: Name, pos: Pos) -> f64 {
        if !self.district_is_active(city, district, pos) {
            return 0.0;
        }
        // The cards that double an adjacency double this as well, and each
        // yield pays in whole numbers (0x4e50cc).
        let beside = self.district_yields_for_city(city, district, pos, None);
        [
            beside.science,
            beside.culture,
            beside.production,
            beside.gold / 2.0,
            beside.faith / 2.0,
        ]
        .into_iter()
        .map(f64::trunc)
        .sum()
    }

    pub(super) fn city_adjacency_tourism(&self, city: &City) -> f64 {
        city.districts
            .iter()
            .map(|(district, &pos)| self.district_adjacency_tourism(city, *district, pos))
            .sum()
    }

    fn record_tourism_source(
        by_tile: &mut Option<&mut BTreeMap<Pos, f64>>,
        position: Pos,
        amount: f64,
    ) {
        if amount != 0.0 {
            if let Some(sources) = by_tile.as_deref_mut() {
                *sources.entry(position).or_default() += amount;
            }
        }
    }

    /// Each city's Tourism, in the order of its owner's list. The library
    /// (0x2dc458) adds a city's sources, takes the empire's percentages of the
    /// sum and drops the fraction, once for the religious part and once for the
    /// rest. A civilization's Tourism is the sum of these.
    fn city_tourism_with_sources(
        &self,
        pid: usize,
        mut all_tiles: Option<&mut BTreeMap<Pos, f64>>,
    ) -> Arc<[CityTourism]> {
        // Ordinary city Culture goes towards domestic tourists. Only
        // specific effects turn Culture into Tourism, such as Flight on
        // improvements. Count those at the source, once.
        let names = TourismNames::get();
        let _memo = self.query_memo();
        let mut paid_by_city = Vec::new();
        let empire_pct = (self.tree_effect(pid, names.tourism_pct)
            + self.monopoly_bonuses(pid).1
            + self.gov_effects(pid).tourism_pct)
            .max(-100.0);
        // What matches a simulated rival to the live ones is no rule of the
        // game's: it scales the whole number.
        let field = self.live_tourism_factor(pid);
        let whole = |raw: f64| (raw * (100.0 + empire_pct) / 100.0).trunc() * field;
        let housed_works = self.housed_great_works(pid);
        let player = &self.players[pid];
        let housed_pieces = if !player.great_work_pieces.is_empty() {
            Some(self.housed_great_work_pieces(pid))
        } else {
            None
        };
        let is_gaul = self.owns_civ_unique(pid, "Gaul");
        let counters = &player.counters;
        let (campus, industrial, venue) = if counters.is_empty() {
            (0, 0, 0)
        } else {
            let (games_campus, venue) = self.world_games_tourism(pid);
            (
                counters
                    .get("great_person:campus_tourism")
                    .copied()
                    .unwrap_or(0)
                    + games_campus,
                counters
                    .get("great_person:industrial_zone_tourism")
                    .copied()
                    .unwrap_or(0),
                venue,
            )
        };
        let has_imp_culture_tourism =
            self.tree_effect(pid, names.improvement_culture_tourism) > 0.0;
        let has_wall_tourism = self.tree_effect(pid, names.wall_tourism) > 0.0;
        let has_flight = player.techs.contains(&names.flight);
        let is_golden_or_heroic = matches!(player.age.as_str(), "golden" | "heroic");
        let has_governors = !player.governor_roster.is_empty();
        // Wish You Were Here in a Golden or Heroic Age:
        // `COMMEMORATION_TOURISM_GA_NATIONAL_PARKS` 100, and
        // `COMMEMORATION_TOURISM_GA_WONDERS` ScalingFactor 150 in a city with
        // an established Governor (`REQUIRES_CITY_HAS_GOVERNOR`).
        let travel_age = is_golden_or_heroic && player.dedications.contains("wish_you_were_here");
        let renewable_power_tourism = self.empire_wonder_effect(pid, names.renewable_power_tourism);
        let renewable_power_pct_mult = if renewable_power_tourism != 0.0 {
            1.0 + self.empire_wonder_effect(pid, names.renewable_power_pct) / 100.0
        } else {
            0.0
        };
        let mut seaside_resort_mult: Option<f64> = None;
        let mut owner_era = None;
        let mut wonder_factor = None;
        let mut parks: Option<Vec<(u32, [Pos; 4])>> = None;
        let mut leader_sites = self.swan_king_tourism(pid);
        for (city, site) in self.bakuhan_tourism_sites(pid) {
            leader_sites.push((city, site, 1.0));
        }
        let tiles_slice = self.map.tiles.values().as_slice();
        with_tourism_tables(&self.rules, |tables| {
            self.cities.with_ids_for_owner(pid, |cids| {
                for &cid in cids {
                    let city = &self.cities[&cid];
                    let (mut tourism, mut religious) = (0.0, 0.0);
                    let mut sources = BTreeMap::new();
                    let mut by_tile = all_tiles.is_some().then_some(&mut sources);
                    for &(of, site, paid) in &leader_sites {
                        if of == cid {
                            Self::add_tourism_source(
                                &mut tourism,
                                &mut by_tile,
                                site,
                                paid.trunc(),
                            );
                        }
                    }
                    if !city.wonders.is_empty() {
                        let era = *owner_era.get_or_insert_with(|| self.player_era(pid));
                        // France's 200 and this 150 are factors of one effect.
                        // Their percentages are added; no logged game has both.
                        let mut factor =
                            *wonder_factor.get_or_insert_with(|| self.wonder_tourism_factor(pid));
                        if travel_age
                            && has_governors
                            && self.city_has_established_governor(pid, cid)
                        {
                            factor += 0.5;
                        }
                        // One in ruins pays nothing (0x2a28cc).
                        for (wonder, position) in city.working_wonders() {
                            // TOURISM_BASE_FROM_WONDER plus TOURISM_ADVANCED_ERA_WONDER
                            // for each personal era past the Wonder's unlock. A capture
                            // can give a player a Wonder ahead of their own progress.
                            let age = era.saturating_sub(self.wonder_era(wonder.as_str()));
                            Self::add_tourism_source(
                                &mut tourism,
                                &mut by_tile,
                                *position,
                                ((2.0 + age as f64) * factor).trunc(),
                            );
                        }
                    }
                    let products_len = self.housed_products(city).len();
                    if products_len > 0 {
                        Self::add_tourism_source(
                            &mut tourism,
                            &mut by_tile,
                            city.pos,
                            products_len as f64,
                        );
                    }
                    // Tata and Ibuka grant permanent player modifiers. Their district
                    // type tests track completed holdings, including later builds,
                    // replacements and pillaged districts. Use the actual source tile.
                    // World Games also checks the building in the district's city.
                    if (campus != 0 || industrial != 0 || venue != 0) && !city.districts.is_empty()
                    {
                        for (district, &pos) in city.districts.iter() {
                            let fam = self.district_family(*district);
                            let amount = if fam == names.campus {
                                campus
                            } else if fam == names.industrial_zone {
                                industrial
                            } else if venue != 0
                                && ((fam == crate::name!("entertainment_complex")
                                    && self.city_has_active_building_family(
                                        city,
                                        crate::name!("stadium"),
                                    ))
                                    || (fam == crate::name!("water_park")
                                        && self.city_has_active_building_family(
                                            city,
                                            crate::name!("aquatics_center"),
                                        )))
                            {
                                venue
                            } else {
                                continue;
                            };
                            Self::add_tourism_source(
                                &mut tourism,
                                &mut by_tile,
                                pos,
                                amount as f64,
                            );
                        }
                    }
                    if city.keepsakes.adjacency_tourism != 0 {
                        for (district, &pos) in city.districts.iter() {
                            Self::add_tourism_source(
                                &mut tourism,
                                &mut by_tile,
                                pos,
                                self.district_adjacency_tourism(city, *district, pos),
                            );
                        }
                    }
                    if let Some(housed_pieces) = housed_pieces.as_ref() {
                        if let Some(pieces) = housed_pieces.get(&city.id) {
                            let flat_pct =
                                self.governor_effect(pid, city.id, names.great_work_tourism_pct);
                            Self::add_tourism_source(
                                &mut tourism,
                                &mut by_tile,
                                city.pos,
                                self.great_work_extras_in(
                                    pid,
                                    city.id,
                                    pieces.as_slice(),
                                    flat_pct,
                                )
                                .tourism,
                            );
                            if !self.active_congress_effects.is_empty() {
                                Self::add_tourism_source(
                                    &mut tourism,
                                    &mut by_tile,
                                    city.pos,
                                    self.heritage_art_tourism(
                                        pid,
                                        city.id,
                                        pieces.as_slice(),
                                        flat_pct,
                                    ),
                                );
                            }
                        }
                    }
                    if !housed_works.is_empty() {
                        if let Some(city_works) = housed_works.get(&city.id) {
                            let gov_gw_pct = if has_governors {
                                self.governor_effect(pid, city.id, names.great_work_tourism_pct)
                            } else {
                                0.0
                            };
                            for (kind, count) in city_works {
                                let relic = kind == "relic";
                                let local = match kind.as_str() {
                                    "writing" | "art" | "religious_art" | "music" | "any" => {
                                        gov_gw_pct
                                    }
                                    "relic" => self.relic_tourism_pct(city),
                                    _ => 0.0,
                                };
                                Self::add_tourism_source(
                                    if relic { &mut religious } else { &mut tourism },
                                    &mut by_tile,
                                    city.pos,
                                    self.great_work_tourism_with(pid, kind, local) * *count as f64,
                                );
                            }
                        }
                    }
                    // `TOURISM_FROM_HOLY_CITY`, for the Holy City of one's own
                    // religion. Another founder's pays its captor nothing.
                    if self.players[pid].holy_city == Some(cid) {
                        Self::add_tourism_source(
                            &mut religious,
                            &mut by_tile,
                            city.pos,
                            (8.0 * (1.0 + self.religious_tourism_pct(city) / 100.0)).trunc(),
                        );
                    }
                    if has_imp_culture_tourism && !city.districts.is_empty() {
                        for (district, position) in &city.districts {
                            let multiplier = tables.district_flight(*district);
                            if multiplier > 0.0
                                && self.district_is_active(city, district, *position)
                            {
                                Self::add_tourism_source(
                                    &mut tourism,
                                    &mut by_tile,
                                    *position,
                                    (self.district_yields(district, *position).culture
                                        * multiplier)
                                        .trunc(),
                                );
                            }
                        }
                    }
                    if !city.wonders.is_empty() {
                        for (wonder, position) in city.working_wonders() {
                            let wt = tables.wonder_base(*wonder);
                            if wt != 0.0 {
                                Self::add_tourism_source(&mut tourism, &mut by_tile, *position, wt);
                            }
                        }
                    }
                    let has_pillaged = !city.pillaged_buildings.is_empty();
                    let mut maybe_film_studio = false;
                    if !city.buildings.is_empty() {
                        for building in &city.buildings {
                            let bf = tables.building_flags(*building);
                            if (bf & BT_MODERN_TOURISM) != 0 {
                                maybe_film_studio = true;
                            }
                            if (bf & BT_ANY_DIRECT_TOURISM) == 0 {
                                continue;
                            }
                            let Some(brow) = tables.building_row(*building) else {
                                continue;
                            };
                            if (has_pillaged && city.pillaged_buildings.contains(building))
                                || !self.building_district_is_active(city, building)
                            {
                                continue;
                            }
                            let mut building_tourism = brow.tourism;
                            if has_wall_tourism {
                                building_tourism += brow.after_conservation;
                            }
                            if has_flight {
                                let per_feature = brow.feature_after_flight;
                                if per_feature != 0.0 {
                                    for &position in &city.owned_tiles {
                                        let tile = match self.map.tiles.index_of(position) {
                                            Some(idx) => &tiles_slice[idx],
                                            None => &self.map.tiles[&position],
                                        };
                                        // 0x2dc9f0 asks for no passable ground.
                                        if tile.feature.is_some()
                                            && self.city_works_at(city, position)
                                        {
                                            Self::add_tourism_source(
                                                &mut tourism,
                                                &mut by_tile,
                                                position,
                                                per_feature,
                                            );
                                        }
                                    }
                                }
                                building_tourism += at_population(
                                    city.pop,
                                    brow.pop10_after_flight,
                                    brow.pop20_after_flight,
                                );
                            }
                            building_tourism += at_population(city.pop, brow.pop10, brow.pop20);
                            // The Aquatics Center pays through the Wonder's
                            // district, whose sum knows no ruins (0x2dc598).
                            let coastal_wonder_tourism = brow.coastal_wonder;
                            if coastal_wonder_tourism != 0.0 && !city.wonders.is_empty() {
                                building_tourism += coastal_wonder_tourism
                                    * city
                                        .wonders
                                        .values()
                                        .filter(|&&position| {
                                            let tile = &self.map.tiles[&position];
                                            tile.terrain == names.coast
                                                || tile.terrain == names.ocean
                                                || self.nbrs(position).iter().any(|neighbor| {
                                                    let nt = &self.map.tiles[neighbor];
                                                    nt.terrain == names.coast
                                                        || nt.terrain == names.ocean
                                                })
                                        })
                                        .count() as f64;
                            }
                            let geothermal = brow.geothermal;
                            // Once, however many fissures there are.
                            if geothermal != 0.0
                                && self.held_plots_about(city, |tile| {
                                    tile.feature == Some(names.geothermal_fissure)
                                }) > 0
                            {
                                building_tourism += geothermal;
                            }
                            if is_golden_or_heroic && brow.golden_age_faith_pct != 0.0 {
                                building_tourism *= 1.0 + brow.golden_age_faith_pct / 100.0;
                            }
                            Self::add_tourism_source(
                                &mut tourism,
                                &mut by_tile,
                                city.pos,
                                building_tourism,
                            );
                        }
                    }
                    let has_golden_gate =
                        !city.wonders.is_empty() && city.wonder_works(&names.golden_gate_bridge);
                    for &pos in &city.owned_tiles {
                        let tile = match self.map.tiles.index_of(pos) {
                            Some(idx) => &tiles_slice[idx],
                            None => &self.map.tiles[&pos],
                        };
                        let Some(improvement) = tile.improvement else {
                            continue;
                        };
                        let Some(irow) = tables.improvement_row(improvement) else {
                            continue;
                        };
                        // Pillaged, it has no yields left to pay from. Its Appeal
                        // it has still, and a Seaside Resort goes on paying it.
                        let appeal_alone = tile.pillaged;
                        if appeal_alone && irow.appeal_tourism == 0.0 {
                            continue;
                        }
                        // A park of no Appeal in all pays nothing (0x63cbb8).
                        if irow.is_national_park {
                            let parks =
                                parks.get_or_insert_with(|| self.established_national_parks(pid));
                            let sum = parks
                                .iter()
                                .find(|(_, park)| park.contains(&pos))
                                .map(|(_, park)| park.iter().map(|at| self.tile_appeal(*at)).sum());
                            if sum.is_some_and(|sum: i32| sum <= 0) {
                                continue;
                            }
                        }
                        // A park is counted by itself. The rest are looked for
                        // three tiles about the City Center (0x2dc7b8).
                        let near = irow.is_national_park || self.city_works_at(city, pos);
                        let check_renewable = renewable_power_tourism != 0.0
                            && !appeal_alone
                            && (irow.power != 0.0 || irow.is_renewable_gen);
                        let check_culture = has_imp_culture_tourism
                            && near
                            && !appeal_alone
                            && (irow.can_add_culture || (is_gaul && irow.is_mine));
                        let check_direct = irow.any_direct_tourism && near;
                        if !check_direct && !check_renewable && !check_culture {
                            continue;
                        }
                        let mut cached_imp_yields: Option<(Yields, Yields)> = None;
                        if check_direct {
                            // Appeal is a walk over the tile's neighbours; most improvements
                            // pay nothing for it, and a zero rate adds nothing whatever the
                            // Appeal is, so it is only read where it is paid for.
                            let appeal_tourism = if irow.appeal_tourism != 0.0 {
                                // The tile's Appeal of today, below zero as well if later
                                // surroundings have dragged it there.
                                irow.appeal_tourism * self.tile_appeal(pos) as f64
                            } else {
                                0.0
                            };
                            let mut improvement_tourism = appeal_tourism;
                            if !appeal_alone {
                                improvement_tourism += irow.tourism;
                            }
                            if has_flight && !appeal_alone {
                                improvement_tourism += irow.after_flight;
                                if irow.faith_after_flight != 0.0 || irow.food_after_flight != 0.0 {
                                    let improved = self.player_tile_yields(pid, pos, tile);
                                    let mut bare = *tile;
                                    bare.improvement = None;
                                    let unimproved = self.player_tile_yields(pid, pos, &bare);
                                    cached_imp_yields = Some((improved, unimproved));
                                    improvement_tourism +=
                                        whole_gain(improved.faith, unimproved.faith)
                                            * irow.faith_after_flight
                                            + whole_gain(improved.food, unimproved.food)
                                                * irow.food_after_flight;
                                }
                            }
                            if irow.is_seastead && irow.adjacent_reef != 0.0 {
                                improvement_tourism +=
                                    self.nbrs(pos)
                                        .iter()
                                        .filter(|neighbor| {
                                            self.map.tiles[neighbor].feature == Some(names.reef)
                                        })
                                        .count() as f64
                                        * irow.adjacent_reef;
                            }
                            if irow.is_seaside_resort {
                                let mult = *seaside_resort_mult.get_or_insert_with(|| {
                                    1.0 + self
                                        .empire_wonder_effect(pid, names.seaside_resort_tourism_pct)
                                        / 100.0
                                });
                                improvement_tourism = (improvement_tourism * mult).trunc();
                            }
                            // The Commemoration is a percentage of the player's and
                            // the bridge's one of the city's: one is taken of the other.
                            if travel_age && irow.is_national_park {
                                improvement_tourism *= 2.0;
                            }
                            if has_golden_gate {
                                improvement_tourism = (improvement_tourism
                                    * (1.0 + tables.golden_gate_pct / 100.0))
                                    .trunc();
                            }
                            Self::add_tourism_source(
                                &mut tourism,
                                &mut by_tile,
                                pos,
                                improvement_tourism,
                            );
                        }
                        if check_renewable {
                            let mut renewable_power = irow.power;
                            if irow.is_renewable_gen && has_governors {
                                renewable_power +=
                                    self.governor_effect(pid, city.id, names.renewable_power_bonus);
                            }
                            if renewable_power != 0.0 {
                                Self::add_tourism_source(
                                    &mut tourism,
                                    &mut by_tile,
                                    pos,
                                    renewable_power
                                        * renewable_power_pct_mult
                                        * renewable_power_tourism,
                                );
                            }
                        }
                        if check_culture {
                            let (improved, unimproved) = cached_imp_yields.unwrap_or_else(|| {
                                let improved = self.player_tile_yields(pid, pos, tile);
                                let mut bare = *tile;
                                bare.improvement = None;
                                let unimproved = self.player_tile_yields(pid, pos, &bare);
                                (improved, unimproved)
                            });
                            Self::add_tourism_source(
                                &mut tourism,
                                &mut by_tile,
                                pos,
                                whole_gain(improved.culture, unimproved.culture)
                                    * if has_golden_gate {
                                        1.0 + tables.golden_gate_pct / 100.0
                                    } else {
                                        1.0
                                    },
                            );
                        }
                    }
                    if renewable_power_tourism != 0.0 && !city.buildings.is_empty() {
                        let mut building_renewable_power = 0.0;
                        for building in &city.buildings {
                            if (tables.building_flags(*building) & BT_RENEWABLE_POWER) == 0 {
                                continue;
                            }
                            let rp = tables
                                .building_row(*building)
                                .map_or(0.0, |r| r.renewable_power_generated);
                            if rp != 0.0
                                && (!has_pillaged || !city.pillaged_buildings.contains(building))
                                && self.building_district_is_active(city, building)
                            {
                                building_renewable_power += rp;
                            }
                        }
                        if has_governors
                            && self.city_has_active_building_family(city, names.hydroelectric_dam)
                        {
                            building_renewable_power +=
                                self.governor_effect(pid, city.id, names.renewable_power_bonus);
                        }
                        if building_renewable_power != 0.0 {
                            Self::add_tourism_source(
                                &mut tourism,
                                &mut by_tile,
                                city.pos,
                                building_renewable_power
                                    * renewable_power_pct_mult
                                    * renewable_power_tourism,
                            );
                        }
                    }
                    let paid = CityTourism {
                        secular: whole(tourism),
                        religious: whole(religious),
                        modern_pct: if maybe_film_studio {
                            self.city_building_effect(city, names.modern_civ_tourism_pct)
                        } else {
                            0.0
                        },
                    };
                    if let Some(all) = all_tiles.as_deref_mut() {
                        // Each tile is shown its share of what the city pays.
                        let raw = tourism + religious;
                        let share = if raw == 0.0 { 0.0 } else { paid.total() / raw };
                        for (position, amount) in sources {
                            *all.entry(position).or_default() += amount * share;
                        }
                    }
                    paid_by_city.push(paid);
                }
            });
        });
        paid_by_city.into()
    }

    /// Whether `pos` is among the three rings a city of the game works.
    fn city_works_at(&self, city: &City, pos: Pos) -> bool {
        self.wdist_capped(city.pos, pos, 3) <= 3
    }

    /// Each of `pid`'s cities' Tourism a turn.
    pub(super) fn city_tourism(&self, pid: usize) -> Arc<[CityTourism]> {
        crate::game::remembered(&self.query_memo.tourism, pid, || {
            self.city_tourism_with_sources(pid, None)
        })
    }

    /// Current modeled Tourism at every map tile. Values sum to
    /// [`Game::tourism_per_turn_model`]. A live host can report a different
    /// total without identifying which tiles supplied it.
    pub fn tourism_by_tile(&self, pid: usize) -> BTreeMap<Pos, f64> {
        let mut sources = BTreeMap::new();
        let cities = self.city_tourism_with_sources(pid, Some(&mut sources));
        // The sweep that lists the sources is the sweep that totals them (the
        // list is only written beside the totals), so an open memo keeps the
        // totals: a frame document draws every major's Tourism lens and then
        // asks each major's `tourism_per_turn`, which swept the same empire
        // again.
        if let Some(memo) = self.query_memo.tourism.borrow_mut().as_mut() {
            crate::game::MemoMap::keep(memo, pid, cities);
        }
        sources
    }

    pub fn tourism_per_turn(&self, pid: usize) -> f64 {
        if let Some(&observed) = self.observed_tourism_per_turn.get(&pid) {
            return observed;
        }
        self.tourism_per_turn_model(pid)
    }

    /// The engine's own tourism per turn, ignoring any host reading — what
    /// `live_divergence` scores against the next export.
    pub fn tourism_per_turn_model(&self, pid: usize) -> f64 {
        self.city_tourism(pid).iter().map(CityTourism::total).sum()
    }

    pub(super) fn great_work_tourism(&self, pid: usize, kind: &str) -> f64 {
        self.great_work_tourism_with(pid, kind, 0.0)
    }

    /// Percent the empire adds to the Tourism of a kind of Great Work.
    fn great_work_tourism_pct(&self, pid: usize, kind: &str) -> f64 {
        let heritage = || self.policy_effect(pid, crate::name!("art_artifact_tourism_pct"));
        let own = match kind {
            "writing" => self.tree_effect(pid, "writing_tourism_pct"),
            "art" | "religious_art" => heritage(),
            // Mary Leakey and Heritage Tourism add up: 3, 9 or 12.
            "artifact" => {
                heritage() + self.great_person_bonus(pid, "great_person:artifact_tourism_pct")
            }
            "music" => self.policy_effect(pid, crate::name!("music_tourism_pct")),
            _ => 0.0,
        };
        let doubled = self.congress_effect_active("heritage_organization", "A", law_target(kind));
        own + if doubled { 100.0 } else { 0.0 }
    }

    /// A Great Work's Tourism where its city adds `local_pct` to it. Every
    /// percentage is of what the work has printed on it, and they are added:
    /// Curator with Heritage Tourism makes 300 of a painting, not 400
    /// (0x2a2448).
    pub(super) fn great_work_tourism_with(&self, pid: usize, kind: &str, local_pct: f64) -> f64 {
        if self.congress_effect_active("heritage_organization", "B", law_target(kind)) {
            return 0.0;
        }
        let pct = 100.0 + self.great_work_tourism_pct(pid, kind) + local_pct;
        (printed_work_tourism(kind) * pct / 100.0).trunc()
    }

    /// Culture victory: visiting tourists must exceed the largest rival
    /// domestic-tourist count.
    pub(super) fn check_culture_victory(&mut self) {
        if self.is_finished() {
            return;
        }
        let majors: Vec<usize> = self
            .players
            .iter()
            .filter(|p| self.victory_eligible(p.id))
            .map(|p| p.id)
            .collect();
        if majors.len() < 2 {
            return;
        }
        for pid in &majors {
            let foreign = self.foreign_tourists(*pid);
            let target = majors
                .iter()
                .filter(|oid| *oid != pid && !self.same_team(*pid, **oid))
                .map(|oid| self.domestic_tourists(*oid))
                .max();
            if target.is_some_and(|target| foreign > target) && self.set_winner(*pid, "culture") {
                return;
            }
        }
    }

    /// Create a great work: the counter the yield model reads and the piece
    /// object theming reads move together.
    pub(crate) fn grant_great_work(&mut self, pid: usize, kind: &str, era: usize, creator: &str) {
        *self.players[pid]
            .counters
            .entry(format!("great_work:{kind}"))
            .or_insert(0) += 1;
        let made = self.turn;
        let pieces = &mut self.players[pid].great_work_pieces;
        let earlier = pieces
            .iter()
            .filter(|piece| piece.kind == kind && piece.creator == creator)
            .count();
        pieces.push(GreatWorkPiece {
            made,
            ..GreatWorkPiece::new(kind, era, creator, earlier)
        });
    }

    /// The pieces each city houses: the counted distribution decides how
    /// many works of each kind a city holds, and the player's pieces fill
    /// those holdings in creation order, art and artifacts as
    /// [`Self::great_works_as_hung`] moves them. The host's own housing of our
    /// works on a live board stands as it is.
    pub(super) fn housed_great_work_pieces(&self, pid: usize) -> Arc<GreatWorkPiecesByCity> {
        crate::game::remembered(&self.query_memo.housed_pieces, pid, || {
            let player = &self.players[pid];
            if !(pid == 0 && self.observed_great_work_housing.is_some()) {
                let (_, named_total) = Self::standard_great_work_counts(player);
                let legacy_artists = if named_total == 0 {
                    player.gp_claimed.get("artist").copied().unwrap_or(0).max(0)
                } else {
                    0
                };
                if named_total == 0 && legacy_artists <= 0 {
                    return empty_housed_pieces_arc();
                }
            }
            let allocation = self.housed_great_work_pieces_uncached(pid);
            if allocation.is_empty() {
                empty_housed_pieces_arc()
            } else {
                Arc::new(allocation)
            }
        })
    }

    pub(super) fn housed_great_work_pieces_uncached(&self, pid: usize) -> GreatWorkPiecesByCity {
        let housed = self.housed_great_works(pid);
        if housed.is_empty() {
            return BTreeMap::new();
        }
        #[inline]
        fn work_kind_slot(kind: &str) -> Option<usize> {
            match kind {
                "writing" => Some(0),
                "art" => Some(1),
                "religious_art" => Some(2),
                "artifact" => Some(3),
                "music" => Some(4),
                "relic" => Some(5),
                _ => None,
            }
        }
        let mut by_slot: [Vec<&GreatWorkPiece>; 6] = [const { Vec::new() }; 6];
        let mut extra_pools: Vec<(&str, Vec<&GreatWorkPiece>)> = Vec::new();
        for piece in &self.players[pid].great_work_pieces {
            if let Some(slot) = work_kind_slot(piece.kind.as_str()) {
                by_slot[slot].push(piece);
            } else if let Some((_, pool)) = extra_pools
                .iter_mut()
                .find(|(k, _)| *k == piece.kind.as_str())
            {
                pool.push(piece);
            } else {
                extra_pools.push((piece.kind.as_str(), vec![piece]));
            }
        }
        if !(pid == 0 && self.observed_great_work_housing.is_some()) {
            for (slot, kind, museum) in [
                (1, "art", crate::name!("art_museum")),
                (3, "artifact", crate::name!("archaeological_museum")),
            ] {
                if by_slot[slot].len() < 2 {
                    continue;
                }
                let halls: Vec<_> = housed
                    .iter()
                    .map(|(city, kinds)| super::art_museum::Hall {
                        works: kinds.get(kind).copied().unwrap_or(0),
                        museum: self
                            .cities
                            .get(city)
                            .is_some_and(|city| city.buildings.contains(&museum)),
                    })
                    .collect();
                by_slot[slot] = self.great_works_as_hung(&by_slot[slot], &halls);
            }
        }
        let mut slot_cursors = [0usize; 6];
        let mut extra_cursors: Vec<(&str, usize)> = Vec::new();
        let mut out: BTreeMap<u32, Vec<GreatWorkPiece>> = BTreeMap::new();
        for (&city, kinds) in housed.iter() {
            let total_pieces: usize = kinds.values().copied().sum();
            let entry = out
                .entry(city)
                .or_insert_with(|| Vec::with_capacity(total_pieces));
            for (kind, &count) in kinds {
                let kind_str = kind.as_str();
                if let Some(slot) = work_kind_slot(kind_str) {
                    let cursor = &mut slot_cursors[slot];
                    let pool = &by_slot[slot];
                    let start = (*cursor).min(pool.len());
                    let end = (*cursor + count).min(pool.len());
                    for &piece in &pool[start..end] {
                        entry.push(piece.clone());
                    }
                    *cursor += count;
                } else {
                    let cursor = if let Some((_, c)) =
                        extra_cursors.iter_mut().find(|(k, _)| *k == kind_str)
                    {
                        c
                    } else {
                        extra_cursors.push((kind_str, 0));
                        &mut extra_cursors.last_mut().unwrap().1
                    };
                    if let Some((_, pool)) = extra_pools.iter().find(|(k, _)| *k == kind_str) {
                        let start = (*cursor).min(pool.len());
                        let end = (*cursor + count).min(pool.len());
                        for &piece in &pool[start..end] {
                            entry.push(piece.clone());
                        }
                    }
                    *cursor += count;
                }
            }
        }
        out
    }
}

mod leaders;

#[cfg(test)]
mod housed_works_tests;

#[cfg(test)]
mod only_what_it_has_tests;

#[cfg(test)]
mod sundiata_market_slots_tests;

#[cfg(test)]
mod tests;
