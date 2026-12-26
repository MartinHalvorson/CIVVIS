//! The two longest sources of a city's yields: its buildings and the trade
//! routes it sends.
//!
//! `city_yields_inner` adds up everything a city makes, one source after the
//! next. Its buildings are read here, its routes in `route_sender.rs`.

use super::*;
use std::sync::OnceLock;

mod route_sender;
use route_sender::RouteCard;

const BY_ENCAMPMENT: u16 = 1 << 0;
const BY_CITY_CENTER: u16 = 1 << 1;
const BY_HAS_POWERED: u16 = 1 << 2;
const BY_GP_LIBRARY: u16 = 1 << 3;
const BY_GP_UNIVERSITY: u16 = 1 << 4;
const BY_GP_RESEARCH_LAB: u16 = 1 << 5;
const BY_GP_WORKSHOP: u16 = 1 << 6;
const BY_LATE_MIL_SCI: u16 = 1 << 7;
const BY_LATE_CULT_GOLD: u16 = 1 << 8;
const BY_MODIFIED_BY_RULES: u16 = 1 << 9;
const BY_HAS_ADJ_BONUS: u16 = 1 << 10;
const BY_DISTRICT_SPECIALTY: u16 = 1 << 11;
const BY_HAS_EXTRA_EFFECTS: u16 = 1 << 12;

#[derive(Clone, Copy, Default)]
struct BuildingYieldEntry {
    flags: u16,
    policy_yield_slot: u8,
    base_yields: Yields,
    powered_yields: Yields,
    district: Option<Name>,
    district_family: Option<Name>,
    faith_per_era_since_built: f64,
    full_loyalty_culture: f64,
    golden_age_faith_tourism_pct: f64,
    coastal_or_lake_tile_science: f64,
    culture_per_population: f64,
    electricity_culture: f64,
    adj_bonuses: [f64; 5],
}

pub(crate) struct BuildingYieldTable {
    building_slot: Vec<u16>,
    buildings: Vec<BuildingYieldEntry>,
    policy_effect_bloom: u64,
    policy_effect_slot: Vec<u8>,
    policy_effects: Vec<[f64; 7]>,
    policy_trade_bloom: u64,
    policy_trade_slot: Vec<u8>,
    policy_trade_effects: Vec<[f64; RouteCard::COUNT]>,
    wildcard_modifies: bool,
    district_family: Vec<Option<Name>>,
    district_building_yields: Vec<(Name, Yields)>,
}

impl BuildingYieldTable {
    #[cold]
    #[inline(never)]
    fn build(rules: &crate::rules::Rules) -> Self {
        let names = yield_source_names();
        let district_family_of = |mut d: Name| {
            for _ in 0..rules.districts.len() {
                let Some(parent) = rules.districts.get_interned(d).and_then(|s| s.replaces) else {
                    break;
                };
                d = parent;
            }
            d
        };
        let building_family_of = |mut b: Name| {
            for _ in 0..rules.buildings.len() {
                let Some(parent) = rules.buildings.get_interned(b).and_then(|s| s.replaces) else {
                    break;
                };
                b = parent;
            }
            b
        };
        let mut max_b = 0usize;
        for (&bname, _) in &rules.buildings {
            max_b = max_b.max(bname.id() as usize + 1);
        }
        let mut building_slot = vec![u16::MAX; max_b];
        let mut buildings = Vec::with_capacity(rules.buildings.len());
        for (&bname, spec) in &rules.buildings {
            let mut flags = 0u16;
            let district = spec.district;
            let district_family = district.map(&district_family_of);
            if district == Some(names.encampment) {
                flags |= BY_ENCAMPMENT;
            }
            if district == Some(names.city_center) {
                flags |= BY_CITY_CENTER;
            }
            if district_family
                .and_then(|f| rules.districts.get_interned(f))
                .is_some_and(|d| d.specialty)
            {
                flags |= BY_DISTRICT_SPECIALTY;
            }
            let bfam = building_family_of(bname);
            if bfam == names.library {
                flags |= BY_GP_LIBRARY;
            }
            if bfam == names.university {
                flags |= BY_GP_UNIVERSITY;
            }
            if bfam == names.research_lab {
                flags |= BY_GP_RESEARCH_LAB;
            }
            if bfam == names.workshop {
                flags |= BY_GP_WORKSHOP;
            }
            if bname == names.military_academy
                || bname == names.seaport
                || bname == names.renaissance_walls
            {
                flags |= BY_LATE_MIL_SCI;
            }
            if bname == names.military_academy
                || bname == names.research_lab
                || bname == names.coal_power_plant
                || bname == names.oil_power_plant
                || bname == names.nuclear_power_plant
            {
                flags |= BY_LATE_CULT_GOLD;
            }
            if rules.effect_index.modifies_building_yields(bname.as_str())
                || spec
                    .replaces
                    .is_some_and(|r| rules.effect_index.modifies_building_yields(r.as_str()))
            {
                flags |= BY_MODIFIED_BY_RULES;
            }
            let policy_yield_slot = match district {
                Some(d) if d == names.campus => 0,
                Some(d) if d == names.commercial_hub => 1,
                Some(d) if d == names.theater_square => 2,
                Some(d) if d == names.holy_site => 3,
                _ => u8::MAX,
            };
            let base_yields = if spec.regional_range > 0 {
                Yields::default()
            } else {
                spec.yields
            };
            let mut faith_per_era_since_built = 0.0;
            let mut full_loyalty_culture = 0.0;
            let mut golden_age_faith_tourism_pct = 0.0;
            let mut coastal_or_lake_tile_science = 0.0;
            let mut culture_per_population = 0.0;
            let mut electricity_culture = 0.0;
            let mut powered_yields = Yields::default();
            let mut adj_bonuses = [0.0; 5];
            if !spec.effects.is_empty() {
                faith_per_era_since_built = spec
                    .effects
                    .get_name(names.faith_per_era_since_built)
                    .unwrap_or(0.0);
                full_loyalty_culture = spec
                    .effects
                    .get_name(names.full_loyalty_culture)
                    .unwrap_or(0.0);
                golden_age_faith_tourism_pct = spec
                    .effects
                    .get_name(names.golden_age_faith_tourism_pct)
                    .unwrap_or(0.0);
                coastal_or_lake_tile_science = spec
                    .effects
                    .get_name(names.coastal_or_lake_tile_science)
                    .unwrap_or(0.0);
                culture_per_population = spec
                    .effects
                    .get_name(names.culture_per_population)
                    .unwrap_or(0.0);
                electricity_culture = spec
                    .effects
                    .get_name(names.electricity_culture)
                    .unwrap_or(0.0);
                if faith_per_era_since_built != 0.0
                    || full_loyalty_culture != 0.0
                    || golden_age_faith_tourism_pct != 0.0
                    || coastal_or_lake_tile_science != 0.0
                    || culture_per_population != 0.0
                    || electricity_culture != 0.0
                {
                    flags |= BY_HAS_EXTRA_EFFECTS;
                }
                if spec.regional_range <= 0
                    && spec.effects.keys().any(|k| k.starts_with("powered_"))
                {
                    flags |= BY_HAS_POWERED;
                    powered_yields = Yields {
                        food: spec.effects.get("powered_food").copied().unwrap_or(0.0),
                        production: spec
                            .effects
                            .get("powered_production")
                            .copied()
                            .unwrap_or(0.0),
                        gold: spec.effects.get("powered_gold").copied().unwrap_or(0.0),
                        science: spec.effects.get("powered_science").copied().unwrap_or(0.0),
                        culture: spec.effects.get("powered_culture").copied().unwrap_or(0.0),
                        faith: spec.effects.get("powered_faith").copied().unwrap_or(0.0),
                    };
                }
                if district.is_some() {
                    adj_bonuses = [
                        spec.effects
                            .get_name(names.production_equal_harbor_adjacency)
                            .unwrap_or(0.0),
                        spec.effects
                            .get_name(names.production_equal_industrial_adjacency)
                            .unwrap_or(0.0),
                        spec.effects
                            .get_name(names.faith_equal_campus_adjacency)
                            .unwrap_or(0.0),
                        spec.effects
                            .get_name(names.gold_equal_campus_adjacency)
                            .unwrap_or(0.0),
                        spec.effects
                            .get_name(names.culture_equal_commercial_adjacency)
                            .unwrap_or(0.0),
                    ];
                    if adj_bonuses.iter().any(|&v| v != 0.0) {
                        flags |= BY_HAS_ADJ_BONUS;
                    }
                }
            }
            if let Ok(slot) = u16::try_from(buildings.len()) {
                if slot != u16::MAX {
                    building_slot[bname.id() as usize] = slot;
                    buildings.push(BuildingYieldEntry {
                        flags,
                        policy_yield_slot,
                        base_yields,
                        powered_yields,
                        district,
                        district_family,
                        faith_per_era_since_built,
                        full_loyalty_culture,
                        golden_age_faith_tourism_pct,
                        coastal_or_lake_tile_science,
                        culture_per_population,
                        electricity_culture,
                        adj_bonuses,
                    });
                }
            }
        }
        let pol_keys = [
            names.campus_building_science_pct,
            names.commercial_building_gold_pct,
            names.theater_building_culture_pct,
            names.holy_site_building_faith_pct,
            names.late_military_building_science,
            names.late_building_culture,
            names.late_building_gold,
        ];
        let trade_pol_keys = RouteCard::ALL.map(RouteCard::effect);
        let mut policy_effect_bloom = 0u64;
        let mut policy_effect_slot: Vec<u8> = Vec::new();
        let mut policy_effects: Vec<[f64; 7]> = Vec::new();
        let mut policy_trade_bloom = 0u64;
        let mut policy_trade_slot: Vec<u8> = Vec::new();
        let mut policy_trade_effects: Vec<[f64; RouteCard::COUNT]> = Vec::new();
        for (&pname, spec) in &rules.policies {
            if spec.effects.is_empty() {
                continue;
            }
            let id = pname.id() as usize;
            let mut row = [0.0; 7];
            let mut any = false;
            for (slot, &key) in pol_keys.iter().enumerate() {
                if let Some(v) = spec.effects.get_name(key) {
                    if v != 0.0 {
                        row[slot] = v;
                        any = true;
                    }
                }
            }
            if any {
                if let Ok(slot) = u8::try_from(policy_effects.len()) {
                    if slot != u8::MAX {
                        if id >= policy_effect_slot.len() {
                            policy_effect_slot.resize(id + 1, u8::MAX);
                        }
                        policy_effect_slot[id] = slot;
                        policy_effects.push(row);
                        policy_effect_bloom |= 1u64 << (id & 63);
                    }
                }
            }
            let mut trow = [0.0; RouteCard::COUNT];
            let mut any_trade = false;
            for (slot, &key) in trade_pol_keys.iter().enumerate() {
                if let Some(v) = spec.effects.get_name(key) {
                    if v != 0.0 {
                        trow[slot] = v;
                        any_trade = true;
                    }
                }
            }
            if any_trade {
                if let Ok(slot) = u8::try_from(policy_trade_effects.len()) {
                    if slot != u8::MAX {
                        if id >= policy_trade_slot.len() {
                            policy_trade_slot.resize(id + 1, u8::MAX);
                        }
                        policy_trade_slot[id] = slot;
                        policy_trade_effects.push(trow);
                        policy_trade_bloom |= 1u64 << (id & 63);
                    }
                }
            }
        }
        let mut district_family: Vec<Option<Name>> = Vec::new();
        let mut district_building_yields: Vec<(Name, Yields)> = Vec::new();
        for (&dname, dspec) in &rules.districts {
            let id = dname.id() as usize;
            if id >= district_family.len() {
                district_family.resize(id + 1, None);
            }
            district_family[id] = Some(district_family_of(dname));
            if !dspec.effects.is_empty() {
                let by = Yields {
                    food: dspec.effects.get("building_food").copied().unwrap_or(0.0),
                    production: dspec
                        .effects
                        .get("building_production")
                        .copied()
                        .unwrap_or(0.0),
                    gold: dspec.effects.get("building_gold").copied().unwrap_or(0.0),
                    science: dspec
                        .effects
                        .get("building_science")
                        .copied()
                        .unwrap_or(0.0),
                    culture: dspec
                        .effects
                        .get("building_culture")
                        .copied()
                        .unwrap_or(0.0),
                    faith: dspec.effects.get("building_faith").copied().unwrap_or(0.0),
                };
                if by != Yields::default() {
                    district_building_yields.push((dname, by));
                }
            }
        }
        Self {
            building_slot,
            buildings,
            policy_effect_bloom,
            policy_effect_slot,
            policy_effects,
            policy_trade_bloom,
            policy_trade_slot,
            policy_trade_effects,
            wildcard_modifies: rules.effect_index.modifies_building_yields("*"),
            district_family,
            district_building_yields,
        }
    }

    #[inline]
    pub(crate) fn get(rules: &crate::rules::Rules) -> &Self {
        rules
            .building_yield_table
            .get_or_init(|| BuildingYieldTable::build(rules))
    }

    #[inline]
    fn entry(&self, b: Name) -> Option<&BuildingYieldEntry> {
        let slot = *self.building_slot.get(b.id() as usize)?;
        if slot == u16::MAX {
            None
        } else {
            self.buildings.get(slot as usize)
        }
    }

    #[inline]
    fn policy_effect_row(&self, card: Name) -> Option<&[f64; 7]> {
        let id = card.id() as usize;
        if (self.policy_effect_bloom & (1u64 << (id & 63))) == 0 {
            return None;
        }
        let slot = *self.policy_effect_slot.get(id)?;
        if slot == u8::MAX {
            None
        } else {
            self.policy_effects.get(slot as usize)
        }
    }

    #[inline]
    fn policy_trade_row(&self, card: Name) -> Option<&[f64; RouteCard::COUNT]> {
        let id = card.id() as usize;
        if (self.policy_trade_bloom & (1u64 << (id & 63))) == 0 {
            return None;
        }
        let slot = *self.policy_trade_slot.get(id)?;
        if slot == u8::MAX {
            None
        } else {
            self.policy_trade_effects.get(slot as usize)
        }
    }

    #[inline]
    pub(crate) fn district_family_of(&self, d: Name) -> Name {
        self.district_family
            .get(d.id() as usize)
            .copied()
            .flatten()
            .unwrap_or(d)
    }

    #[inline]
    fn district_building_yield(&self, d: Name) -> Option<Yields> {
        self.district_building_yields
            .iter()
            .find_map(|&(name, yields)| (name == d).then_some(yields))
    }
}

struct YieldSourceNames {
    campus: Name,
    commercial_hub: Name,
    theater_square: Name,
    holy_site: Name,
    encampment: Name,
    city_center: Name,
    library: Name,
    university: Name,
    research_lab: Name,
    workshop: Name,
    military_academy: Name,
    seaport: Name,
    renaissance_walls: Name,
    coal_power_plant: Name,
    oil_power_plant: Name,
    nuclear_power_plant: Name,
    forest: Name,
    jungle: Name,
    marsh: Name,
    coast: Name,
    lake: Name,
    electricity: Name,
    faith_per_era_since_built: Name,
    full_loyalty_culture: Name,
    golden_age_faith_tourism_pct: Name,
    campus_building_science_pct: Name,
    commercial_building_gold_pct: Name,
    theater_building_culture_pct: Name,
    holy_site_building_faith_pct: Name,
    late_military_building_science: Name,
    late_building_culture: Name,
    late_building_gold: Name,
    coastal_or_lake_tile_science: Name,
    culture_per_population: Name,
    electricity_culture: Name,
    production_equal_harbor_adjacency: Name,
    production_equal_industrial_adjacency: Name,
    faith_equal_campus_adjacency: Name,
    gold_equal_campus_adjacency: Name,
    culture_equal_commercial_adjacency: Name,
}

#[inline]
fn yield_source_names() -> &'static YieldSourceNames {
    static NAMES: OnceLock<YieldSourceNames> = OnceLock::new();
    NAMES.get_or_init(|| YieldSourceNames {
        campus: Name::new("campus"),
        commercial_hub: Name::new("commercial_hub"),
        theater_square: Name::new("theater_square"),
        holy_site: Name::new("holy_site"),
        encampment: Name::new("encampment"),
        city_center: Name::new("city_center"),
        library: Name::new("library"),
        university: Name::new("university"),
        research_lab: Name::new("research_lab"),
        workshop: Name::new("workshop"),
        military_academy: Name::new("military_academy"),
        seaport: Name::new("seaport"),
        renaissance_walls: Name::new("renaissance_walls"),
        coal_power_plant: Name::new("coal_power_plant"),
        oil_power_plant: Name::new("oil_power_plant"),
        nuclear_power_plant: Name::new("nuclear_power_plant"),
        forest: Name::new("forest"),
        jungle: Name::new("jungle"),
        marsh: Name::new("marsh"),
        coast: Name::new("coast"),
        lake: Name::new("lake"),
        electricity: Name::new("electricity"),
        faith_per_era_since_built: Name::new("faith_per_era_since_built"),
        full_loyalty_culture: Name::new("full_loyalty_culture"),
        golden_age_faith_tourism_pct: Name::new("golden_age_faith_tourism_pct"),
        campus_building_science_pct: Name::new("campus_building_science_pct"),
        commercial_building_gold_pct: Name::new("commercial_building_gold_pct"),
        theater_building_culture_pct: Name::new("theater_building_culture_pct"),
        holy_site_building_faith_pct: Name::new("holy_site_building_faith_pct"),
        late_military_building_science: Name::new("late_military_building_science"),
        late_building_culture: Name::new("late_building_culture"),
        late_building_gold: Name::new("late_building_gold"),
        coastal_or_lake_tile_science: Name::new("coastal_or_lake_tile_science"),
        culture_per_population: Name::new("culture_per_population"),
        electricity_culture: Name::new("electricity_culture"),
        production_equal_harbor_adjacency: Name::new("production_equal_harbor_adjacency"),
        production_equal_industrial_adjacency: Name::new("production_equal_industrial_adjacency"),
        faith_equal_campus_adjacency: Name::new("faith_equal_campus_adjacency"),
        gold_equal_campus_adjacency: Name::new("gold_equal_campus_adjacency"),
        culture_equal_commercial_adjacency: Name::new("culture_equal_commercial_adjacency"),
    })
}

impl Game {
    /// Gathering Storm pays a building multiplier once for population and
    /// once for the district's own adjacency. Use the placed district (e.g.
    /// Seowon) and exclude the doubling granted by Natural Philosophy.
    pub(crate) fn building_policy_halves(&self, city: &City, family: Name) -> u8 {
        let names = yield_source_names();
        if family != names.campus
            && family != names.commercial_hub
            && family != names.theater_square
            && family != names.holy_site
        {
            return 0;
        }
        let least = &self.rules.abilities;
        let population = u8::from(f64::from(city.pop) >= least.requires_city_has_high_population);
        let Some(position) = self.city_district_family_position(city, family) else {
            return population;
        };
        let placed = self.map.tiles[&position].district.unwrap_or(family);
        let adjacency = self.district_base_adjacency(placed, position);
        let high = if family == names.campus {
            adjacency.science >= least.requires_campus_has_high_adjacency
        } else if family == names.commercial_hub {
            adjacency.gold >= least.requires_commercial_hub_has_high_adjacency
        } else if family == names.theater_square {
            adjacency.culture >= least.requires_theater_square_has_high_adjacency
        } else {
            adjacency.faith >= least.requires_holy_site_has_high_adjacency
        };
        population + u8::from(high)
    }

    /// A Campus by itself has no building yield for Rationalism to multiply.
    pub(crate) fn city_qualifies_for_rationalism(&self, city: &City) -> bool {
        let campus = yield_source_names().campus;
        city.buildings.iter().any(|building| {
            self.rules.buildings[building].district == Some(campus)
                && !city.pillaged_buildings.contains(building)
                && self.building_district_is_active(city, building)
        }) && self.building_policy_halves(city, campus) > 0
    }

    /// What `city`'s buildings pay it, skipping any that are pillaged or whose
    /// district is not active.
    pub(super) fn add_building_yields(&self, city: &City, ys: &mut Yields) {
        if city.buildings.is_empty() {
            return;
        }
        let table = BuildingYieldTable::get(&self.rules);
        let names = yield_source_names();
        let player = &self.players[city.owner];
        let has_pillaged = !city.pillaged_buildings.is_empty();
        let full_loyalty = city.loyalty >= 100.0 - f64::EPSILON;
        let is_golden_or_heroic = matches!(player.age.as_str(), "golden" | "heroic");
        let is_vietnam = player.civ == "Vietnam";
        let no_attachments = player.attached_modifiers.is_empty();
        let tracing = self.query_memo.policy_reads_on.get();
        let fast_policies = no_attachments && !tracing;
        let skip_policies = player.policies.is_empty() && fast_policies;
        let hoisted_pol: Option<[f64; 7]> = if skip_policies {
            Some([0.0; 7])
        } else if fast_policies {
            let mut sums = [0.0; 7];
            if player.anarchy_turns == 0 && table.policy_effect_bloom != 0 {
                for &p in &player.policies {
                    if let Some(row) = table.policy_effect_row(p) {
                        for (s, &r) in sums.iter_mut().zip(row) {
                            *s += r;
                        }
                    }
                }
            }
            Some(sums)
        } else {
            None
        };
        let wildcard_modifies = table.wildcard_modifies;
        let has_rule_counters = player.counters.has_gp_building_yield_rules();
        let mut gp_library: Option<f64> = None;
        let mut gp_university: Option<f64> = None;
        let mut gp_research_lab: Option<f64> = None;
        let mut gp_workshop: Option<f64> = None;
        let mut policy_halves: [Option<u8>; 4] = [None; 4];
        let mut powered: Option<bool> = None;
        let mut has_electricity: Option<bool> = None;

        // Hoist active-district lookup once per city so multi-building districts
        // (Campus, Commercial Hub, Theater Square, Industrial Zone, etc.) avoid
        // repeated `city.districts` scans and `map.tiles` lookups per building.
        let mut dist_stack = [(names.city_center, names.city_center, (0i32, 0i32), false); 16];
        let mut dist_len = 0usize;
        let mut dist_overflow = false;
        if !city.districts.is_empty() {
            let map_tiles = self.map.tiles.values().as_slice();
            for (&dname, &dpos) in &city.districts {
                if dist_len >= dist_stack.len() {
                    dist_overflow = true;
                    break;
                }
                let fam = table.district_family_of(dname);
                let tile_pillaged = match self.map.tiles.index_of(dpos) {
                    Some(idx) => map_tiles[idx].pillaged,
                    None => self.map.tiles[&dpos].pillaged,
                };
                let active =
                    !tile_pillaged && !(city.encampment_pillaged && fam == names.encampment);
                dist_stack[dist_len] = (dname, fam, dpos, active);
                dist_len += 1;
            }
        }
        let dist_slice = &dist_stack[..dist_len];

        let saved_ys = *ys;
        for b in &city.buildings {
            if has_pillaged && city.pillaged_buildings.contains(b) {
                continue;
            }
            let Some(entry) = table.entry(*b) else {
                *ys = saved_ys;
                self.add_building_yields_uncached(city, ys);
                return;
            };
            let flags = entry.flags;
            if city.encampment_pillaged && (flags & BY_ENCAMPMENT) != 0 {
                continue;
            }
            if let Some(family) = entry.district {
                if (flags & BY_CITY_CENTER) == 0 {
                    let wanted = entry.district_family.unwrap_or(family);
                    let active = if !dist_overflow {
                        dist_slice
                            .iter()
                            .any(|&(_, fam, _, act)| fam == wanted && act)
                    } else {
                        city.districts
                            .positions(family)
                            .iter()
                            .any(|&pos| self.district_is_active(city, family, pos))
                            || city.districts.iter().any(|(district, position)| {
                                table.district_family_of(*district) == wanted
                                    && self.district_is_active(city, district, *position)
                            })
                    };
                    if !active {
                        continue;
                    }
                }
            }
            let mut yields = entry.base_yields;
            if (flags & BY_HAS_EXTRA_EFFECTS) != 0 {
                if entry.faith_per_era_since_built != 0.0 {
                    let built_era = city.building_eras.get(b).copied().unwrap_or(self.world_era);
                    yields.faith += entry.faith_per_era_since_built
                        * self.world_era.saturating_sub(built_era) as f64;
                }
                if full_loyalty && entry.full_loyalty_culture != 0.0 {
                    yields.culture += entry.full_loyalty_culture;
                }
                if is_golden_or_heroic && entry.golden_age_faith_tourism_pct != 0.0 {
                    yields.faith *= 1.0 + entry.golden_age_faith_tourism_pct / 100.0;
                }
            }
            if !table.district_building_yields.is_empty() {
                if let Some(family) = entry.district {
                    if (flags & BY_CITY_CENTER) == 0 && !city.districts.is_empty() {
                        if !dist_overflow {
                            let wanted = entry.district_family.unwrap_or(family);
                            if let Some(&(placed, _, _, active)) =
                                dist_slice.iter().find(|&&(_, fam, _, _)| fam == wanted)
                            {
                                if active {
                                    if let Some(by) = table.district_building_yield(placed) {
                                        yields.add(by);
                                    }
                                }
                            }
                        } else {
                            yields.add(self.district_building_yields_for_family(city, family));
                        }
                    }
                }
            }
            if (flags & BY_HAS_POWERED) != 0
                && *powered.get_or_insert_with(|| self.city_is_powered(city))
            {
                yields.add(self.with_england_power(
                    city.owner,
                    Yields::default(),
                    entry.powered_yields,
                ));
            }
            if has_rule_counters
                && (flags
                    & (BY_GP_LIBRARY | BY_GP_UNIVERSITY | BY_GP_RESEARCH_LAB | BY_GP_WORKSHOP))
                    != 0
            {
                if (flags & BY_GP_LIBRARY) != 0 {
                    let v = *gp_library.get_or_insert_with(|| {
                        player
                            .counters
                            .rules()
                            .get("great_person:library_science")
                            .copied()
                            .unwrap_or(0) as f64
                            - f64::from(city.keepsakes.missed.library_science)
                    });
                    if v != 0.0 {
                        yields.science += v;
                    }
                }
                if (flags & BY_GP_UNIVERSITY) != 0 {
                    let v = *gp_university.get_or_insert_with(|| {
                        player
                            .counters
                            .rules()
                            .get("great_person:university_science")
                            .copied()
                            .unwrap_or(0) as f64
                            - f64::from(city.keepsakes.missed.university_science)
                    });
                    if v != 0.0 {
                        yields.science += v;
                    }
                }
                if (flags & BY_GP_RESEARCH_LAB) != 0 {
                    let v = *gp_research_lab.get_or_insert_with(|| {
                        player
                            .counters
                            .rules()
                            .get("great_person:research_lab_science")
                            .copied()
                            .unwrap_or(0) as f64
                            - f64::from(city.keepsakes.missed.research_lab_science)
                    });
                    if v != 0.0 {
                        yields.science += v;
                    }
                }
                if (flags & BY_GP_WORKSHOP) != 0 {
                    let v = *gp_workshop.get_or_insert_with(|| {
                        player
                            .counters
                            .rules()
                            .get("great_person:workshop_culture")
                            .copied()
                            .unwrap_or(0) as f64
                            - f64::from(city.keepsakes.missed.workshop_culture)
                    });
                    if v != 0.0 {
                        yields.culture += v;
                    }
                }
            }
            if !skip_policies && entry.policy_yield_slot != u8::MAX {
                let yield_of = entry.policy_yield_slot as usize;
                let raw = match hoisted_pol {
                    Some(pol) => pol[yield_of],
                    None => {
                        let key = match yield_of {
                            0 => names.campus_building_science_pct,
                            1 => names.commercial_building_gold_pct,
                            2 => names.theater_building_culture_pct,
                            _ => names.holy_site_building_faith_pct,
                        };
                        self.policy_effect(city.owner, key)
                    }
                };
                let half = raw / 2.0;
                if half != 0.0 {
                    let family = entry.district.unwrap();
                    let halves = *policy_halves[yield_of]
                        .get_or_insert_with(|| self.building_policy_halves(city, family));
                    let pct = half * f64::from(halves);
                    let multiplier = 1.0 + pct / 100.0;
                    match yield_of {
                        0 => yields.science *= multiplier,
                        1 => yields.gold *= multiplier,
                        2 => yields.culture *= multiplier,
                        _ => yields.faith *= multiplier,
                    }
                }
            }
            if (flags & BY_HAS_ADJ_BONUS) != 0 {
                if let Some(family) = entry.district {
                    let wanted = entry.district_family.unwrap_or(family);
                    let pos_opt = if !dist_overflow {
                        dist_slice
                            .iter()
                            .find(|&&(_, fam, _, _)| fam == wanted)
                            .map(|&(_, _, pos, _)| pos)
                    } else {
                        self.city_district_family_position(city, family)
                    };
                    if let Some(position) = pos_opt {
                        let placed = self.map.tiles[&position].district.unwrap_or(family);
                        let paid = self.district_yields(placed, position);
                        let base = self.rules.districts[placed].yields;
                        let gold = paid.gold - base.gold;
                        let science = paid.science - base.science;
                        yields.production += entry.adj_bonuses[0] * gold;
                        yields.production +=
                            entry.adj_bonuses[1] * (paid.production - base.production);
                        yields.faith += entry.adj_bonuses[2] * science;
                        yields.gold += entry.adj_bonuses[3] * science;
                        yields.culture += entry.adj_bonuses[4] * gold;
                    }
                }
            }
            if is_vietnam && (flags & BY_DISTRICT_SPECIALTY) != 0 {
                if let Some(family) = entry.district_family {
                    let pos_opt = if !dist_overflow {
                        dist_slice
                            .iter()
                            .find(|&&(_, fam, _, _)| fam == family)
                            .map(|&(_, _, pos, _)| pos)
                    } else {
                        self.city_district_family_position(city, family)
                    };
                    if let Some(position) = pos_opt {
                        if let Some(feat) = self.map.tiles[&position].feature {
                            if feat == names.forest {
                                yields.culture += 1.0;
                            } else if feat == names.jungle {
                                yields.science += 1.0;
                            } else if feat == names.marsh {
                                yields.production += 1.0;
                            }
                        }
                    }
                }
            }
            if !skip_policies {
                if (flags & BY_LATE_MIL_SCI) != 0 {
                    yields.science += match hoisted_pol {
                        Some(pol) => pol[4],
                        None => {
                            self.policy_effect(city.owner, names.late_military_building_science)
                        }
                    };
                }
                if (flags & BY_LATE_CULT_GOLD) != 0 {
                    yields.culture += match hoisted_pol {
                        Some(pol) => pol[5],
                        None => self.policy_effect(city.owner, names.late_building_culture),
                    };
                    yields.gold += match hoisted_pol {
                        Some(pol) => pol[6],
                        None => self.policy_effect(city.owner, names.late_building_gold),
                    };
                }
            }
            if (flags & BY_HAS_EXTRA_EFFECTS) != 0 {
                if entry.coastal_or_lake_tile_science != 0.0 {
                    let map_tiles = self.map.tiles.values().as_slice();
                    yields.science += entry.coastal_or_lake_tile_science
                        * city
                            .owned_tiles
                            .iter()
                            .filter(|&&position| {
                                let t = match self.map.tiles.index_of(position) {
                                    Some(idx) => map_tiles[idx].terrain,
                                    None => self.map.tiles[&position].terrain,
                                };
                                t == names.coast || t == names.lake
                            })
                            .count() as f64;
                }
                if entry.culture_per_population != 0.0 {
                    yields.culture += entry.culture_per_population * city.pop as f64;
                }
                if entry.electricity_culture != 0.0
                    && *has_electricity
                        .get_or_insert_with(|| self.has_tech(city.owner, names.electricity))
                {
                    yields.culture += entry.electricity_culture;
                }
            }
            if !no_attachments || wildcard_modifies || (flags & BY_MODIFIED_BY_RULES) != 0 {
                yields.add(self.building_modifier_yields(city, b));
            }
            ys.add(yields);
        }
    }

    fn add_building_yields_uncached(&self, city: &City, ys: &mut Yields) {
        let names = yield_source_names();
        let player = &self.players[city.owner];
        let has_pillaged = !city.pillaged_buildings.is_empty();
        let full_loyalty = city.loyalty >= 100.0 - f64::EPSILON;
        let is_golden_or_heroic = matches!(player.age.as_str(), "golden" | "heroic");
        let is_vietnam = player.civ == "Vietnam";
        let no_attachments = player.attached_modifiers.is_empty();
        let skip_policies =
            player.policies.is_empty() && no_attachments && !self.query_memo.policy_reads_on.get();
        let wildcard_modifies = self.rules.effect_index.modifies_building_yields("*");
        let (gp_library, gp_university, gp_research_lab, gp_workshop) =
            if player.counters.is_empty() {
                (0.0, 0.0, 0.0, 0.0)
            } else {
                (
                    player
                        .counters
                        .get("great_person:library_science")
                        .copied()
                        .unwrap_or(0) as f64
                        - f64::from(city.keepsakes.missed.library_science),
                    player
                        .counters
                        .get("great_person:university_science")
                        .copied()
                        .unwrap_or(0) as f64
                        - f64::from(city.keepsakes.missed.university_science),
                    player
                        .counters
                        .get("great_person:research_lab_science")
                        .copied()
                        .unwrap_or(0) as f64
                        - f64::from(city.keepsakes.missed.research_lab_science),
                    player
                        .counters
                        .get("great_person:workshop_culture")
                        .copied()
                        .unwrap_or(0) as f64
                        - f64::from(city.keepsakes.missed.workshop_culture),
                )
            };
        let any_gp_building = gp_library != 0.0
            || gp_university != 0.0
            || gp_research_lab != 0.0
            || gp_workshop != 0.0;
        let mut policy_halves: [Option<u8>; 4] = [None; 4];

        for b in &city.buildings {
            if has_pillaged && city.pillaged_buildings.contains(b) {
                continue;
            }
            let building = &self.rules.buildings[b];
            if city.encampment_pillaged && building.district == Some(names.encampment) {
                continue;
            }
            if let Some(family) = building.district {
                if family != names.city_center {
                    let active = city
                        .districts
                        .positions(family)
                        .iter()
                        .any(|&pos| self.district_is_active(city, family, pos))
                        || {
                            let wanted = self.district_family(family);
                            city.districts.iter().any(|(district, position)| {
                                self.district_family(*district) == wanted
                                    && self.district_is_active(city, district, *position)
                            })
                        };
                    if !active {
                        continue;
                    }
                }
            }
            let mut yields = if building.regional_range > 0 {
                Yields::default()
            } else {
                building.yields
            };
            let has_effects = !building.effects.is_empty();
            if has_effects {
                if let Some(per_era) = building.effects.get_name(names.faith_per_era_since_built) {
                    let built_era = city.building_eras.get(b).copied().unwrap_or(self.world_era);
                    yields.faith += per_era * self.world_era.saturating_sub(built_era) as f64;
                }
                if full_loyalty {
                    if let Some(culture) = building.effects.get_name(names.full_loyalty_culture) {
                        yields.culture += culture;
                    }
                }
                if is_golden_or_heroic {
                    if let Some(pct) = building
                        .effects
                        .get_name(names.golden_age_faith_tourism_pct)
                    {
                        yields.faith *= 1.0 + pct / 100.0;
                    }
                }
            }
            yields.add(self.district_building_yields_for_spec(city, building));
            // Only powered_* effects enter add_powered_building_yields.
            // Most buildings can skip the city's supply and demand query.
            if has_effects
                && building.regional_range <= 0
                && building
                    .effects
                    .keys()
                    .any(|key| key.starts_with("powered_"))
                && self.city_is_powered(city)
            {
                let mut powered = Yields::default();
                Self::add_powered_building_yields(building, &mut powered);
                yields.add(self.with_england_power(city.owner, Yields::default(), powered));
            }
            if any_gp_building {
                if gp_library != 0.0 && self.building_is_family(b, names.library) {
                    yields.science += gp_library;
                }
                if gp_university != 0.0 && self.building_is_family(b, names.university) {
                    yields.science += gp_university;
                }
                if gp_research_lab != 0.0 && self.building_is_family(b, names.research_lab) {
                    yields.science += gp_research_lab;
                }
                if gp_workshop != 0.0 && self.building_is_family(b, names.workshop) {
                    yields.culture += gp_workshop;
                }
            }
            // Rationalism, Free Market, Grand Opera and Simultaneum each pay
            // in two halves in Gathering Storm rather than one flat double:
            // half where the city has 15 Population, half where the district
            // already earns 4 of that yield from adjacency (`Abilities` has both
            // figures) —
            // REQUIREMENT_CITY_HAS_HIGH_ADJACENCY_DISTRICT Amount=4, read on
            // the district's OWN adjacency, before Natural Philosophy and its
            // kin double it: live Ostia's Campus showed "+6" (3 doubled) and
            // Antium's "+4" (2 doubled) with Rationalism slotted, and neither
            // city's Library or University earned a point from it (run
            // civvis-20260816T233226Z t153-169).
            if !skip_policies {
                if let Some(family) = building.district {
                    let (key, yield_of) = if family == names.campus {
                        (names.campus_building_science_pct, 0)
                    } else if family == names.commercial_hub {
                        (names.commercial_building_gold_pct, 1)
                    } else if family == names.theater_square {
                        (names.theater_building_culture_pct, 2)
                    } else if family == names.holy_site {
                        (names.holy_site_building_faith_pct, 3)
                    } else {
                        (names.city_center, usize::MAX)
                    };
                    if yield_of != usize::MAX {
                        let half = self.policy_effect(city.owner, key) / 2.0;
                        // Skip assembling the district's sources without the card.
                        if half != 0.0 {
                            let halves = *policy_halves[yield_of]
                                .get_or_insert_with(|| self.building_policy_halves(city, family));
                            let pct = half * f64::from(halves);
                            let multiplier = 1.0 + pct / 100.0;
                            match yield_of {
                                0 => yields.science *= multiplier,
                                1 => yields.gold *= multiplier,
                                2 => yields.culture *= multiplier,
                                _ => yields.faith *= multiplier,
                            }
                        }
                    }
                }
            }
            if has_effects {
                self.add_building_adjacency(city, building, &mut yields);
            }
            if is_vietnam {
                if let Some(family) = building.district {
                    let family = self.district_family(family);
                    if self
                        .rules
                        .districts
                        .get_interned(family)
                        .is_some_and(|district| district.specialty)
                    {
                        if let Some(position) = self.city_district_family_position(city, family) {
                            if let Some(feat) = self.map.tiles[&position].feature {
                                if feat == names.forest {
                                    yields.culture += 1.0;
                                } else if feat == names.jungle {
                                    yields.science += 1.0;
                                } else if feat == names.marsh {
                                    yields.production += 1.0;
                                }
                            }
                        }
                    }
                }
            }
            if !skip_policies {
                let bn = *b;
                if bn == names.military_academy
                    || bn == names.seaport
                    || bn == names.renaissance_walls
                {
                    yields.science +=
                        self.policy_effect(city.owner, names.late_military_building_science);
                }
                if bn == names.military_academy
                    || bn == names.research_lab
                    || bn == names.coal_power_plant
                    || bn == names.oil_power_plant
                    || bn == names.nuclear_power_plant
                {
                    yields.culture += self.policy_effect(city.owner, names.late_building_culture);
                    yields.gold += self.policy_effect(city.owner, names.late_building_gold);
                }
            }
            // Only a building with this effect needs the city's tile count.
            if has_effects {
                if let Some(per_tile) = building
                    .effects
                    .get_name(names.coastal_or_lake_tile_science)
                {
                    yields.science += per_tile
                        * city
                            .owned_tiles
                            .iter()
                            .filter(|position| {
                                let t = self.map.tiles[position].terrain;
                                t == names.coast || t == names.lake
                            })
                            .count() as f64;
                }
                if let Some(per_pop) = building.effects.get_name(names.culture_per_population) {
                    yields.culture += per_pop * city.pop as f64;
                }
                if let Some(culture) = building.effects.get_name(names.electricity_culture) {
                    if self.has_tech(city.owner, names.electricity) {
                        yields.culture += culture;
                    }
                }
            }
            if !no_attachments
                || wildcard_modifies
                || self.rules.effect_index.modifies_building_yields(b.as_str())
                || building
                    .replaces
                    .is_some_and(|r| self.rules.effect_index.modifies_building_yields(r.as_str()))
            {
                yields.add(self.building_modifier_yields(city, b));
            }
            ys.add(yields);
        }
    }

    /// Check the building's own effects before locating the district or
    /// deriving its yields. Take the placed district's base out exactly as
    /// for the original payout, including when it replaces the usual one.
    pub(in crate::game) fn add_building_adjacency(
        &self,
        city: &City,
        building: &crate::rules::BuildingSpec,
        yields: &mut Yields,
    ) {
        let Some(family) = building.district else {
            return;
        };
        let names = yield_source_names();
        let amount = |key| building.effects.get_name(key).unwrap_or(0.0);
        let harbor_production = amount(names.production_equal_harbor_adjacency);
        let industrial_production = amount(names.production_equal_industrial_adjacency);
        let campus_faith = amount(names.faith_equal_campus_adjacency);
        let campus_gold = amount(names.gold_equal_campus_adjacency);
        let commercial_culture = amount(names.culture_equal_commercial_adjacency);
        if harbor_production == 0.0
            && industrial_production == 0.0
            && campus_faith == 0.0
            && campus_gold == 0.0
            && commercial_culture == 0.0
        {
            return;
        }
        let Some(position) = self.city_district_family_position(city, family) else {
            return;
        };
        let placed = self.map.tiles[&position].district.unwrap_or(family);
        let paid = self.district_yields(placed, position);
        let base = self.rules.districts[placed].yields;
        let gold = paid.gold - base.gold;
        let science = paid.science - base.science;
        yields.production += harbor_production * gold;
        yields.production += industrial_production * (paid.production - base.production);
        yields.faith += campus_faith * science;
        yields.gold += campus_gold * science;
        yields.culture += commercial_culture * gold;
    }
}

#[cfg(test)]
mod tests;
