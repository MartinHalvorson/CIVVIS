//! The production catalogue: what a city may produce, what it costs, and
//! what blocks it.
//!
//! Whether a city can produce an item or a unit (`can_produce`,
//! `can_produce_unit`) and the full list it may (`producible_items`); an
//! item's cost, base and in a given city (`item_cost`, `base_item_cost`,
//! `item_cost_for`, `item_cost_for_city`), what is already invested and
//! what remains, a unit's strategic-resource cost, and a building's
//! purchase price; the keys a queued item is tracked by; pausing a city's
//! production and dropping obsolete items; and what the live host says:
//! its production menu gates, production turns and purchase prices, the
//! production and purchases it blocks, and the resource prices it charges.
//!
//! Moved verbatim out of the `impl Game` block in `game/city.rs`
//! (2026-11-05). Methods the rest of `city` calls are `pub(super)`;
//! methods that were `pub(super)` (all of `game`) are
//! `pub(in crate::game)`, the same reach; the code is otherwise unchanged.

use super::*;
use crate::shared_sort::SharedSort;
use std::cell::RefCell;
use std::sync::{Arc, OnceLock, Weak};

const B_REQ_HERMETIC: u8 = 1 << 0;
const B_REQ_OWLS: u8 = 1 << 1;
const B_REQ_VOIDSINGERS: u8 = 1 << 2;
const B_REQ_SOCIETY_MASK: u8 = B_REQ_HERMETIC | B_REQ_OWLS | B_REQ_VOIDSINGERS;
const B_PROTECT_COASTAL_LOWLANDS: u8 = 1 << 3;
const B_REQUIRES_RIVER_CITY: u8 = 1 << 4;
const B_REQUIRES_FRESH_WATER_CITY: u8 = 1 << 5;

struct ProductionRuleTables {
    rules: Weak<crate::rules::Rules>,
    /// Pre-filtered buildable units in exact `rules.units` order.
    buildable_units: Box<[Name]>,
    /// Pre-filtered non-purchase-only buildings in exact `rules.buildings` order.
    producible_buildings: Box<[Name]>,
    /// Pre-filtered buildable districts in exact `rules.districts` order.
    buildable_districts: Box<[Name]>,
    /// For each base building `id`, the unique/society buildings with `replaces == Some(id)`.
    building_replaced_by: Vec<Box<[Name]>>,
    /// Compact list of `(candidate_name, base_name)` for buildings with `replaces.is_some()`.
    replacing_buildings: Box<[(Name, Name)]>,
    /// Precomputed `spec.replaces` indexed by building `Name::id()`.
    building_replaces: Vec<Option<Name>>,
    /// Precomputed `B_*` effect flags indexed by building `Name::id()`.
    building_flags: Vec<u8>,
    /// Precomputed district family (or `city_center`) indexed by building `Name::id()`.
    building_district_family: Vec<Name>,
    /// For each base district `id`, the unique districts with `replaces == Some(id)`.
    district_replaced_by: Vec<Box<[Name]>>,
    /// Compact list of `(candidate_name, base_name)` for districts with `replaces.is_some()`.
    replacing_districts: Box<[(Name, Name)]>,
    /// Precomputed district family indexed by district `Name::id()`.
    district_family: Vec<Option<Name>>,
    /// Precomputed `spec.specialty` indexed by district `Name::id()`.
    district_specialty: Vec<bool>,
}

#[derive(Default)]
struct ProducibleScratch {
    built_families: Vec<Name>,
    all_city_district_families: Vec<Name>,
    active_district_families: Vec<Name>,
    project_active_districts: Vec<Name>,
    replaced_buildings: Vec<Name>,
    replaced_districts: Vec<Name>,
    unit_repl_pairs: Vec<(Name, Name)>,
}

impl ProductionRuleTables {
    fn build(rules: &Arc<crate::rules::Rules>) -> Self {
        let names = ProductionNames::get();
        let district_family_of = |dname: Name| -> Name {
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

        let mut buildable_units: Vec<Name> = Vec::with_capacity(rules.units.len());
        for (&uname, spec) in &rules.units {
            if spec.buildable {
                buildable_units.push(uname);
            }
        }

        let mut producible_buildings: Vec<Name> = Vec::with_capacity(rules.buildings.len());
        let mut building_replaced_lists: Vec<Vec<Name>> = Vec::new();
        let mut replacing_buildings: Vec<(Name, Name)> = Vec::new();
        let mut building_replaces: Vec<Option<Name>> = Vec::new();
        let mut building_flags: Vec<u8> = Vec::new();
        let mut building_district_family: Vec<Name> = Vec::new();

        for (&bname, spec) in &rules.buildings {
            if !spec.purchase_only {
                producible_buildings.push(bname);
            }
            let id = bname.id() as usize;
            if id >= building_flags.len() {
                building_replaces.resize(id + 1, None);
                building_flags.resize(id + 1, 0);
                building_district_family.resize(id + 1, names.city_center);
            }
            building_replaces[id] = spec.replaces;
            let mut flags = 0u8;
            if !spec.effects.is_empty() {
                if spec
                    .effects
                    .get_name(names.requires_hermetic_order)
                    .unwrap_or(0.0)
                    > 0.0
                {
                    flags |= B_REQ_HERMETIC;
                }
                if spec
                    .effects
                    .get_name(names.requires_owls_of_minerva)
                    .unwrap_or(0.0)
                    > 0.0
                {
                    flags |= B_REQ_OWLS;
                }
                if spec
                    .effects
                    .get_name(names.requires_voidsingers)
                    .unwrap_or(0.0)
                    > 0.0
                {
                    flags |= B_REQ_VOIDSINGERS;
                }
                if spec
                    .effects
                    .get_name(names.protect_coastal_lowlands)
                    .unwrap_or(0.0)
                    > 0.0
                {
                    flags |= B_PROTECT_COASTAL_LOWLANDS;
                }
                if spec
                    .effects
                    .get_name(names.requires_river_city)
                    .unwrap_or(0.0)
                    > 0.0
                {
                    flags |= B_REQUIRES_RIVER_CITY;
                }
                if spec
                    .effects
                    .get_name(names.requires_fresh_water_city)
                    .unwrap_or(0.0)
                    > 0.0
                {
                    flags |= B_REQUIRES_FRESH_WATER_CITY;
                }
            }
            building_flags[id] = flags;
            building_district_family[id] = spec
                .district
                .map(district_family_of)
                .unwrap_or(names.city_center);
            if let Some(base) = spec.replaces {
                replacing_buildings.push((bname, base));
                let bid = base.id() as usize;
                if bid >= building_replaced_lists.len() {
                    building_replaced_lists.resize_with(bid + 1, Vec::new);
                }
                building_replaced_lists[bid].push(bname);
            }
        }

        let mut buildable_districts: Vec<Name> = Vec::with_capacity(rules.districts.len());
        let mut district_replaced_lists: Vec<Vec<Name>> = Vec::new();
        let mut replacing_districts: Vec<(Name, Name)> = Vec::new();
        let mut district_family: Vec<Option<Name>> = Vec::new();
        let mut district_specialty: Vec<bool> = Vec::new();
        for (&dname, spec) in &rules.districts {
            if spec.buildable {
                buildable_districts.push(dname);
            }
            let id = dname.id() as usize;
            if id >= district_family.len() {
                district_family.resize(id + 1, None);
                district_specialty.resize(id + 1, false);
            }
            district_family[id] = Some(district_family_of(dname));
            district_specialty[id] = spec.specialty;
            if let Some(base) = spec.replaces {
                replacing_districts.push((dname, base));
                let did = base.id() as usize;
                if did >= district_replaced_lists.len() {
                    district_replaced_lists.resize_with(did + 1, Vec::new);
                }
                district_replaced_lists[did].push(dname);
            }
        }

        Self {
            rules: Arc::downgrade(rules),
            buildable_units: buildable_units.into_boxed_slice(),
            producible_buildings: producible_buildings.into_boxed_slice(),
            buildable_districts: buildable_districts.into_boxed_slice(),
            building_replaced_by: building_replaced_lists
                .into_iter()
                .map(Vec::into_boxed_slice)
                .collect(),
            replacing_buildings: replacing_buildings.into_boxed_slice(),
            building_replaces,
            building_flags,
            building_district_family,
            district_replaced_by: district_replaced_lists
                .into_iter()
                .map(Vec::into_boxed_slice)
                .collect(),
            replacing_districts: replacing_districts.into_boxed_slice(),
            district_family,
            district_specialty,
        }
    }

    #[inline]
    fn matches(&self, rules: &Arc<crate::rules::Rules>) -> bool {
        self.rules.strong_count() > 0 && std::ptr::eq(self.rules.as_ptr(), Arc::as_ptr(rules))
    }

    #[inline]
    fn district_family_of(&self, d: Name) -> Option<Name> {
        self.district_family.get(d.id() as usize).copied().flatten()
    }
}

thread_local! {
    static PROD_RULE_TABLES: RefCell<Option<Arc<ProductionRuleTables>>> = const { RefCell::new(None) };
    static PROD_SCRATCH: RefCell<ProducibleScratch> = RefCell::new(ProducibleScratch::default());
}

#[inline]
fn production_rule_tables(rules: &Arc<crate::rules::Rules>) -> Option<Arc<ProductionRuleTables>> {
    // Only cache shared `Arc<Rules>` instances so tests mutating a unique
    // `Arc<Rules>` via `Arc::make_mut` never see stale entries.
    if Arc::strong_count(rules) <= 1 {
        return None;
    }
    PROD_RULE_TABLES.with(|cell| {
        if let Some(cached) = cell.borrow().as_ref() {
            if cached.matches(rules) {
                return Some(Arc::clone(cached));
            }
        }
        let built = Arc::new(ProductionRuleTables::build(rules));
        *cell.borrow_mut() = Some(Arc::clone(&built));
        Some(built)
    })
}

#[derive(Clone, Copy)]
struct ProductionNames {
    rock_band: Name,
    naturalist: Name,
    settler: Name,
    spy: Name,
    no_settling: Name,
    city_center: Name,
    urban_defenses: Name,
    protect_coastal_lowlands: Name,
    requires_river_city: Name,
    requires_fresh_water_city: Name,
    requires_hermetic_order: Name,
    requires_owls_of_minerva: Name,
    requires_voidsingers: Name,
    repair_outer_defenses: Name,
    repair_encampment: Name,
    spaceport: Name,
    flood_barrier: Name,
    corps_fleets: Name,
    armies_armadas: Name,
    naval_formation_civic_mercantilism: Name,
    mercantilism: Name,
    land_corps_civic_mercenaries: Name,
    mercenaries: Name,
    land_army_civic_nationalism: Name,
    nationalism: Name,
    lagrange_laser_station: Name,
    terrestrial_laser_station: Name,
    laser_station_projects: Name,
    coal_power_plant: Name,
    oil_power_plant: Name,
    nuclear_power_plant: Name,
    knight: Name,
    tagma: Name,
}

impl ProductionNames {
    #[inline]
    fn get() -> &'static Self {
        static NAMES: OnceLock<ProductionNames> = OnceLock::new();
        NAMES.get_or_init(|| Self {
            rock_band: crate::name!("rock_band"),
            naturalist: crate::name!("naturalist"),
            settler: crate::name!("settler"),
            spy: crate::name!("spy"),
            no_settling: crate::name!("no_settling"),
            city_center: crate::name!("city_center"),
            urban_defenses: crate::name!("urban_defenses"),
            protect_coastal_lowlands: crate::name!("protect_coastal_lowlands"),
            requires_river_city: crate::name!("requires_river_city"),
            requires_fresh_water_city: crate::name!("requires_fresh_water_city"),
            requires_hermetic_order: crate::name!("requires_hermetic_order"),
            requires_owls_of_minerva: crate::name!("requires_owls_of_minerva"),
            requires_voidsingers: crate::name!("requires_voidsingers"),
            repair_outer_defenses: crate::name!("repair_outer_defenses"),
            repair_encampment: crate::name!("repair_encampment"),
            spaceport: crate::name!("spaceport"),
            flood_barrier: crate::name!("flood_barrier"),
            corps_fleets: crate::name!("corps_fleets"),
            armies_armadas: crate::name!("armies_armadas"),
            naval_formation_civic_mercantilism: crate::name!("naval_formation_civic_mercantilism"),
            mercantilism: crate::name!("mercantilism"),
            land_corps_civic_mercenaries: crate::name!("land_corps_civic_mercenaries"),
            mercenaries: crate::name!("mercenaries"),
            land_army_civic_nationalism: crate::name!("land_army_civic_nationalism"),
            nationalism: crate::name!("nationalism"),
            lagrange_laser_station: crate::name!("lagrange_laser_station"),
            terrestrial_laser_station: crate::name!("terrestrial_laser_station"),
            laser_station_projects: crate::name!("laser_station_projects"),
            coal_power_plant: crate::name!("coal_power_plant"),
            oil_power_plant: crate::name!("oil_power_plant"),
            nuclear_power_plant: crate::name!("nuclear_power_plant"),
            knight: crate::name!("knight"),
            tagma: crate::name!("tagma"),
        })
    }
}

#[cfg(test)]
mod progress_cost_tests;
#[cfg(test)]
mod urban_defense_tests;

impl Game {
    pub fn item_cost(&self, item: &Item) -> f64 {
        self.game_speed.scale(self.base_item_cost(item))
    }

    pub(in crate::game) fn base_item_cost(&self, item: &Item) -> f64 {
        match item {
            Item::Formation { unit, formation } => {
                // UNIT_CORPS_COST_MODIFIER 1.5 and UNIT_ARMY_COST_MODIFIER 2.0.
                // These are nominal values without a city. The actual queue
                // charges by member and training site in item_cost_for_city.
                self.rules.units[unit].cost * if *formation >= 2 { 2.0 } else { 1.5 }
            }
            Item::Unit { unit } => self.rules.units[unit].cost,
            Item::Building { building } => self.rules.buildings[building].cost,
            Item::District { district, .. } => self.rules.districts[district].cost,
            Item::Wonder { wonder, .. } => self.rules.wonders[wonder].cost,
            Item::Repair { repair, pos } => {
                if repair == "district" {
                    self.map
                        .get(*pos)
                        .and_then(|tile| tile.district.as_ref())
                        .and_then(|district| self.rules.districts.get(district))
                        .map(|spec| spec.cost * 0.25)
                        .unwrap_or(1.0)
                } else {
                    self.rules
                        .buildings
                        .get(repair)
                        .map(|spec| spec.cost * 0.25)
                        .unwrap_or(1.0)
                }
            }
            Item::Project { project } => self.rules.projects[project].cost,
            Item::Product { .. } => 500.0,
        }
    }

    /// Number of prior copies counted by `COST_PROGRESSION_PREVIOUS_COPIES`
    /// for `unit`. Spies use `previous_spies` (covering the Intelligence
    /// Agency grant and older saves); Naturalists and Rock Bands also check
    /// their legacy `purchased:*` counters for save/test compatibility.
    pub(in crate::game) fn previous_unit_copies(&self, pid: usize, unit: &str) -> i64 {
        if unit == "spy" {
            return self.previous_spies(pid);
        }
        let counters = &self.players[pid].counters;
        let copies = match unit {
            "settler" => counters.get("trained:settler").copied().unwrap_or(0),
            "builder" => counters.get("trained:builder").copied().unwrap_or(0),
            "missionary" => counters.get("trained:missionary").copied().unwrap_or(0),
            "apostle" => counters.get("trained:apostle").copied().unwrap_or(0),
            "inquisitor" => counters.get("trained:inquisitor").copied().unwrap_or(0),
            "guru" => counters.get("trained:guru").copied().unwrap_or(0),
            "naturalist" => counters
                .get("trained:naturalist")
                .copied()
                .unwrap_or(0)
                .max(counters.get("purchased:naturalist").copied().unwrap_or(0)),
            "rock_band" => counters
                .get("trained:rock_band")
                .copied()
                .unwrap_or(0)
                .max(counters.get("purchased:rock_band").copied().unwrap_or(0)),
            other => counters
                .get(&format!("trained:{other}"))
                .copied()
                .unwrap_or(0),
        };
        copies.max(0)
    }

    pub fn item_cost_for(&self, pid: usize, item: &Item) -> f64 {
        let standard = self.base_item_cost(item);
        match item {
            Item::Unit { unit } => {
                let spec = &self.rules.units[unit];
                if spec.cost_progression_max_pct > 0.0 {
                    // Units.CostProgressionModel = COST_PROGRESSION_GAME_PROGRESS,
                    // Param1 = 400 for UNIT_TRADER and UNIT_LAHORE_NIHANG. Their
                    // price runs from 1x to 4x as the leading tree advances.
                    let percent = (100.0 * self.game_progress_ratio(pid)).round();
                    let progressed = (standard
                        * (100.0 + (spec.cost_progression_max_pct / 100.0 - 1.0) * percent)
                        / 100.0)
                        .floor();
                    self.game_speed.scale(progressed).floor()
                } else if spec.cost_per_copy > 0.0 {
                    // Units.CostProgressionModel = COST_PROGRESSION_PREVIOUS_COPIES:
                    // Settler (+30), Builder (+4), Spy (+75), Missionary (+6),
                    // Apostle (+15), Inquisitor (+6), Guru (+12), Naturalist (+50),
                    // Rock Band (+50).
                    let copies = self.previous_unit_copies(pid, unit.as_str());
                    self.game_speed
                        .scale(standard + spec.cost_per_copy * copies as f64)
                        .floor()
                } else {
                    self.game_speed.scale(standard).floor()
                }
            }
            Item::Project { project } => {
                // `GameOptions::ai_space_project_cost_pct`: 1 unless set.
                let standard = standard * self.space_project_cost_scale(pid, project.as_str());
                let maximum = self.rules.projects[project].cost_progression_max_pct;
                if maximum <= 0.0 {
                    self.game_speed.scale(standard)
                } else {
                    // GAME_PROGRESS linearly interpolates from the base to
                    // Param1 percent of base; 1500 therefore caps at 15x.
                    self.game_speed
                        .scale(
                            standard
                                * (1.0 + (maximum / 100.0 - 1.0) * self.game_progress_ratio(pid)),
                        )
                        .floor()
                }
            }
            _ => self.item_cost(item),
        }
    }

    /// Return the treasury cost of purchasing an ordinary city building.
    /// Gold follows Civ VI's four-times-Production rate; the narrower Faith
    /// purchase paths use the existing two-times rate. District purchase
    /// discounts apply to either currency.
    pub fn building_purchase_cost(
        &self,
        pid: usize,
        cid: u32,
        building: &str,
        currency: &str,
    ) -> Option<f64> {
        let city = self.cities.get(&cid).filter(|city| city.owner == pid)?;
        if city
            .queue
            .iter()
            .any(|item| matches!(item, Item::Building { building: queued } if queued == building))
        {
            return None;
        }
        if currency == "gold" {
            return self.building_gold_purchase_cost(pid, cid, building);
        }
        let spec = self.rules.buildings.get(building)?;
        if currency != "faith" {
            return None;
        }
        // ★ The host's own answer first — see `building_gold_purchase_cost`.
        let asked = Item::Building {
            building: Name::new(building),
        };
        if let Some(host) = self.host_purchase_price(cid, &asked, "faith") {
            return host.filter(|_| !self.purchase_is_blocked(cid, &asked));
        }
        let discount = self.city_district_effect(city, "gold_faith_purchase_discount_pct");
        Some(spec.cost * 2.0 * (1.0 - discount / 100.0).max(0.0))
    }

    /// City-sensitive production cost. Flood Barriers scale with the number
    /// of Coastal Lowland tiles they must protect; all other items retain the
    /// civilization-wide cost rules above.
    pub fn item_cost_for_city(&self, pid: usize, cid: u32, item: &Item) -> f64 {
        // A foundation keeps its own quote through research, menu changes
        // and pauses. A menu entry identifies a type, not a particular site.
        if let Item::District { district, pos } = item {
            if let Some(foundation) = self
                .map
                .get(*pos)
                .and_then(|tile| tile.district_foundation.as_ref())
            {
                if foundation.district == *district {
                    return foundation.cost;
                }
            }
        }
        // For a new build take the city's GetXCost, already adjusted by
        // the host for game speed and any applicable modifiers.
        if !self.host_buildable.is_empty() {
            if let Some(cost) = self
                .host_buildable
                .get(&cid)
                .and_then(|menu| menu.get(&Self::production_block_key(item)))
                .and_then(|entry| entry.cost)
                .filter(|cost| cost.is_finite() && *cost > 0.0)
            {
                return cost;
            }
        }
        if let Item::District { district, .. } = item {
            return self
                .game_speed
                .scale(self.district_cost_for_placement(pid, district, false))
                .floor();
        }
        if let Item::Building { building } = item {
            let spec = &self.rules.buildings[building];
            if !self.active_congress_effects.is_empty() {
                let district = spec
                    .district
                    .map(|district| self.district_family(district))
                    .unwrap_or(crate::name!("city_center"));
                if self.congress_effect_active("urban_development_treaty", "B", district.as_str())
                    || self.congress_effect_active("global_energy_treaty", "B", building)
                {
                    return f64::INFINITY;
                }
            }
            let per_lowland = if spec.effects.is_empty() {
                0.0
            } else {
                spec.effects
                    .get_name(crate::name!("cost_per_coastal_lowland"))
                    .unwrap_or(0.0)
            };
            if per_lowland > 0.0 {
                let count = self.coastal_lowland_tiles(&self.cities[&cid]).len().max(1);
                let flood_level = (self.climate_phase / 2) as f64;
                return self
                    .game_speed
                    .scale(per_lowland * count as f64 * (1.0 + flood_level));
            }
        }
        let mut cost = match item {
            Item::Formation { unit, formation } => {
                // GetUnitCorpsCost and GetUnitArmyCost in
                // civvis-t11-20261207T003440Z turn 169 put an Online
                // Skirmisher at 75, a Corps at 113 and an Army at 169.
                // Take the site discount once across the full formation.
                let naval = self.rules.units[unit].domain.as_deref() == Some("sea");
                let discount = self.formation_discount_pct(&self.cities[&cid], naval);
                let single = self.item_cost_for(pid, &Item::Unit { unit: *unit }).floor();
                let members = if *formation >= 2 { 3.0 } else { 2.0 };
                (single * members * (100.0 - discount) / 100.0).ceil()
            }
            _ => self.item_cost_for(pid, item),
        };
        let military = match item {
            Item::Unit { unit } | Item::Formation { unit, .. } => {
                self.rules.units[unit].class == "military"
            }
            _ => false,
        };
        if military {
            if self.congress_effect_active("mercenary_companies", "A", "production") {
                cost *= 2.0;
            } else if self.congress_effect_active("mercenary_companies", "B", "production") {
                cost *= 0.5;
            }
        }
        if let Item::Building { building } = item {
            if self.congress_effect_active("global_energy_treaty", "A", building) {
                cost *= 0.5;
            }
        }
        cost
    }

    /// Work already assigned to this exact item, including a paused build.
    /// An idle city's unassigned overflow is not an investment in every menu item.
    pub(crate) fn item_invested_production(&self, cid: u32, item: &Item) -> f64 {
        let city = &self.cities[&cid];
        let saved = city
            .production_progress
            .get(&Self::item_progress_key(item))
            .copied()
            .unwrap_or(0.0);
        saved
            + if city.queue.first() == Some(item) {
                city.production
            } else {
                0.0
            }
    }

    /// Pause a city's queue while keeping its paid work on the current item.
    /// A replacement may resume its own saved work, but cannot spend this
    /// item's progress as overflow. An already empty queue keeps its overflow.
    pub fn pause_city_production(&mut self, cid: u32) -> bool {
        let Some(item) = self
            .cities
            .get(&cid)
            .and_then(|city| city.queue.first())
            .cloned()
        else {
            return false;
        };
        let paid = self.item_invested_production(cid, &item);
        let key = Self::item_progress_key(&item);
        let city = self.cities.get_mut(&cid).unwrap();
        if paid > 0.0 {
            city.production_progress.insert(key, paid);
        }
        city.production = 0.0;
        city.queue.clear();
        true
    }

    /// Production still required after active progress, item-specific paused
    /// progress, and unassigned overflow are applied. Search agents use this
    /// instead of treating a nearly complete build like a fresh one.
    pub(crate) fn item_remaining_cost_for_city(&self, pid: usize, cid: u32, item: &Item) -> f64 {
        let city = &self.cities[&cid];
        let mut invested = self.item_invested_production(cid, item);
        if city.queue.is_empty() {
            invested += city.production;
        }
        (self.item_cost_for_city(pid, cid, item) - invested).max(0.0)
    }

    /// Units_XP2.ResourceCost is the Standard bill for one unit. Online
    /// halves 20 to 10 and 5 to 2, but even a one-resource bill stays one.
    /// ResourceMaintenanceAmount is a separate per-turn expense.
    pub fn unit_resource_base_cost(&self, spec: &crate::rules::UnitSpec) -> f64 {
        if spec.resource_cost <= 0.0 {
            return 0.0;
        }
        self.game_speed.scale(spec.resource_cost).floor().max(1.0)
    }

    pub(in crate::game) fn formation_discount_pct(&self, city: &City, naval: bool) -> f64 {
        // MODIFIER_CITY_CORPS_ARMY_ADJUST_DISCOUNT applies by domain.
        if naval {
            self.city_building_effect(city, crate::name!("fleet_armada_production_pct"))
        } else {
            self.city_building_effect(city, crate::name!("corps_army_production_pct"))
                + self.city_district_effect(city, "corps_army_discount_pct")
        }
        .clamp(0.0, 100.0)
    }

    pub(crate) fn unit_resource_cost(&self, cid: u32, item: &Item) -> f64 {
        // The host prices the exact city/tier after all modifiers. Preserve
        // explicit zero prices and do not discount or multiply them again.
        // Empty on ordinary boards, avoiding a key allocation there.
        if !self.host_unit_resource_prices.is_empty() {
            if let Some(cost) = self
                .host_unit_resource_prices
                .get(&cid)
                .and_then(|prices| prices.get(&Self::production_block_key(item)))
                .filter(|cost| cost.is_finite() && **cost >= 0.0)
            {
                return *cost;
            }
        }
        let (unit, multiplier) = match item {
            Item::Unit { unit } => (unit, 1.0),
            Item::Formation {
                unit, formation, ..
            } => (unit, if *formation >= 2 { 3.0 } else { 2.0 }),
            _ => return 0.0,
        };
        let Some(spec) = self.rules.units.get(unit) else {
            return 0.0;
        };
        let base = self.unit_resource_base_cost(spec);
        if base == 0.0 {
            return 0.0;
        }
        let city = &self.cities[&cid];
        // GetUnitResourceCost in civvis-t11-20261213T124203Z, turn 181:
        // the new Seaport took 20/30 to 15/23. Round up once at the end.
        let formation_discount = if multiplier > 1.0 {
            self.formation_discount_pct(city, spec.domain.as_deref() == Some("sea"))
        } else {
            0.0
        };
        let discount = self
            .governor_effect(
                city.owner,
                cid,
                crate::name!("strategic_resource_discount_pct"),
            )
            .clamp(0.0, 100.0);
        (base * multiplier * (100.0 - formation_discount) * (100.0 - discount) / 10_000.0).ceil()
    }

    /// Drop queued units the owner has just retired. Without this a city that
    /// started a Slinger keeps finishing it long after Machinery, so the very
    /// technology that should have modernized the army delivers one more copy
    /// of the unit it replaced.
    pub(in crate::game) fn drop_obsolete_production(&mut self, pid: usize) {
        for cid in self.player_city_ids(pid) {
            let doomed: Vec<Item> = self.cities[&cid]
                .queue
                .iter()
                .filter(|item| match item {
                    Item::Unit { unit } | Item::Formation { unit, .. } => {
                        self.unit_is_obsolete(pid, unit)
                    }
                    _ => false,
                })
                .cloned()
                .collect();
            if doomed.is_empty() {
                continue;
            }
            // Strategic material already committed to the abandoned order goes
            // back to the stockpile rather than evaporating with the item.
            for item in &doomed {
                let key = Self::item_progress_key(item);
                let Some(unit) = (match item {
                    Item::Unit { unit } | Item::Formation { unit, .. } => Some(*unit),
                    _ => None,
                }) else {
                    continue;
                };
                let refund = self.cities[&cid]
                    .strategic_resource_commitments
                    .get(&key)
                    .copied()
                    .unwrap_or(0.0);
                let city = self.cities.get_mut(&cid).unwrap();
                city.strategic_resource_commitments.remove(&key);
                city.production_progress.remove(&key);
                if refund > 0.0 {
                    if let Some(resource) = self.rules.units[unit].requires_resource {
                        let held = self.strategic_stockpile(pid, resource);
                        let capacity = self.strategic_stockpile_capacity(pid);
                        self.players[pid]
                            .strategic_resources
                            .insert(Name::new(&resource), (held + refund).min(capacity));
                    }
                }
            }
            let city = self.cities.get_mut(&cid).unwrap();
            let head_dropped = city.queue.first().is_some_and(|item| doomed.contains(item));
            city.queue.retain(|item| !doomed.contains(item));
            if head_dropped {
                city.production = 0.0;
            }
        }
    }

    /// Unit production rules without the recursive obsolescence check. The
    /// resource credit is used only while automatically migrating an existing
    /// queue whose already-committed material can be refunded atomically.
    pub(in crate::game) fn can_produce_unit(
        &self,
        pid: usize,
        cid: u32,
        unit: impl AsName,
        check_obsolete: bool,
        resource_credit: f64,
    ) -> bool {
        let unit = unit.as_name();
        let Some(city) = self.cities.get(&cid).filter(|city| city.owner == pid) else {
            return false;
        };
        let Some(spec) = self.rules.units.get_interned(unit) else {
            return false;
        };
        self.can_produce_unit_spec(
            pid,
            cid,
            city,
            unit,
            spec,
            check_obsolete,
            resource_credit,
            None,
        )
    }

    #[inline]
    pub(in crate::game) fn city_is_coastal(&self, city: &City) -> bool {
        self.nbrs(city.pos).iter().any(|position| {
            self.map
                .get(*position)
                .is_some_and(|tile| self.rules.is_water(tile))
        })
    }

    #[inline]
    fn building_required_society(spec: &crate::rules::BuildingSpec) -> Option<&'static str> {
        if spec.effects.is_empty() {
            return None;
        }
        let names = ProductionNames::get();
        for (effect, society) in [
            (names.requires_hermetic_order, "hermetic_order"),
            (names.requires_owls_of_minerva, "owls_of_minerva"),
            (names.requires_voidsingers, "voidsingers"),
        ] {
            if spec.effects.get_name(effect).unwrap_or(0.0) > 0.0 {
                return Some(society);
            }
        }
        None
    }

    #[allow(clippy::too_many_arguments)]
    fn can_produce_unit_spec(
        &self,
        pid: usize,
        cid: u32,
        city: &City,
        unit: Name,
        spec: &crate::rules::UnitSpec,
        check_obsolete: bool,
        resource_credit: f64,
        coastal_hint: Option<bool>,
    ) -> bool {
        let bits = self.player_tech_civic_bits(pid);
        self.can_produce_unit_spec_with_bits(
            pid,
            cid,
            city,
            unit,
            spec,
            check_obsolete,
            resource_credit,
            coastal_hint,
            bits,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::game) fn can_produce_unit_spec_with_bits(
        &self,
        pid: usize,
        cid: u32,
        city: &City,
        unit: Name,
        spec: &crate::rules::UnitSpec,
        check_obsolete: bool,
        resource_credit: f64,
        coastal_hint: Option<bool>,
        tech_civic_bits: Option<(u128, u128)>,
    ) -> bool {
        let names = ProductionNames::get();
        let player = &self.players[pid];
        if !spec.buildable
            || spec.class == "religious"
            || unit == names.rock_band
            || unit == names.naturalist
        {
            return false;
        }
        if !self.unlocked_with_bits(pid, tech_civic_bits, &spec.tech, &spec.civic) {
            return false;
        }
        if spec
            .unique_to
            .as_deref()
            .is_some_and(|civilization| !self.owns_civ_unique(pid, civilization))
        {
            return false;
        }
        // A city-state is permanently one city. This is an engine rule rather
        // than an AI preference so captured, granted, and externally commanded
        // minor Settlers cannot turn it into an ordinary empire.
        if unit == names.settler
            && (player.is_minor || city.pop < 2 || self.policy_effect(pid, names.no_settling) > 0.0)
        {
            return false;
        }
        if spec.domain.as_deref() == Some("sea") {
            let coastal = coastal_hint.unwrap_or_else(|| self.city_is_coastal(city));
            if !coastal {
                return false;
            }
        }
        if spec
            .requires_building
            .is_some_and(|building| !self.city_has_building_family(city, building))
            || spec
                .requires_district
                .is_some_and(|district| !self.city_has_district_family(city, district))
        {
            return false;
        }
        let minor_or_barb = player.is_minor || player.is_barbarian;
        // A civilization with a unique replacement cannot train the base.
        if !minor_or_barb
            && (unit == names.tagma || self.rules.unit_replacements.get_interned(unit).is_some())
            && self.player_unit_replacement(pid, unit) != unit
        {
            return false;
        }
        if check_obsolete {
            if spec
                .obsolete_tech
                .is_some_and(|tech| self.has_tech_with_bits(pid, tech_civic_bits, tech))
            {
                return false;
            }
            if let Some(base) = spec.upgrade_to {
                let target = if minor_or_barb
                    || (base != names.tagma
                        && self.rules.unit_replacements.get_interned(base).is_none())
                {
                    base
                } else {
                    self.player_unit_replacement(pid, base)
                };
                if let Some(target_spec) = self.rules.units.get_interned(target) {
                    if target_spec.buildable
                        && self.unlocked_with_bits(
                            pid,
                            tech_civic_bits,
                            &target_spec.tech,
                            &target_spec.civic,
                        )
                        && target_spec
                            .requires_resource
                            .is_none_or(|resource| self.strategic_stockpile(pid, resource) > 0.0)
                    {
                        return false;
                    }
                }
            }
        }
        if unit == names.spy {
            let capacity = self.spy_capacity(pid).max(0) as usize;
            if capacity == 0 {
                return false;
            }
            // Counts mirrored `UNIT_SPY` units too — see `spy_agents`.
            let existing = self.spy_agents(pid);
            if existing >= capacity {
                return false;
            }
            // Spies queued in the empire's OTHER cities. A `Produce` order
            // replaces the asking city's whole queue, so a Spy already at the
            // head of this city's queue is the claim being asked about, not a
            // second one: counting it made a queued Spy illegal the moment the
            // empire had exactly one free slot, and the AI then replaced it and
            // queued it again every turn without ever finishing it.
            let queued =
                self.cities
                    .values()
                    .filter(|candidate| candidate.owner == pid && candidate.id != cid)
                    .filter(|candidate| {
                        candidate.queue.iter().any(
                            |queued| matches!(queued, Item::Unit { unit } if *unit == names.spy),
                        )
                    })
                    .count();
            if existing + queued >= capacity {
                return false;
            }
        }
        if let Some(resource) = spec.requires_resource {
            let item = Item::Unit { unit };
            let resource_cost = self.unit_resource_cost(cid, &item);
            if resource_cost > 0.0
                && !(!city.strategic_resource_commitments.is_empty()
                    && self.unit_resource_is_committed(cid, &item))
                && self.strategic_stockpile(pid, resource) + resource_credit + f64::EPSILON
                    < resource_cost
            {
                return false;
            }
        }
        true
    }

    /// Non-allocating twin of [`Game::production_block_key`], for callers
    /// that only ever compare or hash the key — never look it up in a
    /// `String`-keyed map fed by the live mirror (`blocked_production`,
    /// `blocked_purchases`, `host_buildable`, `host_purchasable`; those stay
    /// `String`-keyed because they cross the bridge's serde boundary).
    /// `Name` is already an interned, `Copy` id, so building this key touches
    /// no allocator.
    pub(crate) fn production_key(item: &Item) -> ProductionKey {
        match item {
            Item::Formation { unit, formation } => ProductionKey::Formation(*unit, *formation),
            Item::Unit { unit } => ProductionKey::Unit(*unit),
            Item::Building { building } => ProductionKey::Building(*building),
            Item::District { district, .. } => ProductionKey::District(*district),
            Item::Wonder { wonder, .. } => ProductionKey::Wonder(*wonder),
            Item::Repair { repair, .. } => ProductionKey::Repair(*repair),
            Item::Project { project } => ProductionKey::Project(*project),
            Item::Product { product } => ProductionKey::Product(*product),
        }
    }

    pub(crate) fn production_block_key(item: &Item) -> String {
        Self::production_key(item).to_block_string()
    }

    pub(crate) fn replace_blocked_production(&mut self, blocked: BTreeMap<u32, BTreeSet<String>>) {
        self.blocked_production = Arc::new(blocked);
        // This field is mirror input rather than an Action, so it does not cross the
        // ordinary successful-apply invalidation below. A menu derived before sync
        // must not survive after the host has rejected one of its entries.
        self.query_memo.producible.borrow_mut().clear();
    }

    pub(crate) fn replace_blocked_purchases(&mut self, blocked: BTreeMap<u32, BTreeSet<String>>) {
        self.blocked_purchases = Arc::new(blocked);
    }

    pub(crate) fn replace_host_unit_resource_prices(
        &mut self,
        prices: BTreeMap<u32, BTreeMap<String, f64>>,
    ) {
        self.host_unit_resource_prices = Arc::new(prices);
        self.query_memo.producible.borrow_mut().clear();
    }

    /// The host's own turns-to-complete for an item in this city
    /// (`BuildQueue:GetTurnsLeft`), when the export carried it.
    pub fn host_production_turns(&self, cid: u32, item: &Item) -> Option<f64> {
        if self.host_buildable.is_empty() {
            return None;
        }
        self.host_buildable
            .get(&cid)?
            .get(&Self::production_block_key(item))?
            .turns
    }

    /// Whether the host menu is asked about this kind of item at all. Repairs
    /// and Corporation products are not among the exported families.
    pub(in crate::game) fn host_menu_gates(item: &Item) -> bool {
        !matches!(item, Item::Repair { .. } | Item::Product { .. })
    }

    /// The host's purchase price for an item in this city in a currency, when
    /// the export carried this city's purchase menu: `Some(None)` is the host
    /// declining to sell, `None` is no menu — ask the model.
    pub(in crate::game) fn host_purchase_price(
        &self,
        cid: u32,
        item: &Item,
        currency: &str,
    ) -> Option<Option<f64>> {
        if self.host_purchasable.is_empty() {
            return None;
        }
        let menu = self.host_purchasable.get(&cid)?;
        let entry = menu.get(&Self::production_block_key(item));
        Some(match currency {
            "gold" => entry.and_then(|entry| entry.gold),
            "faith" => entry.and_then(|entry| entry.faith),
            _ => None,
        })
    }

    /// Whether the host recently refused to let this city BUY this item.
    ///
    /// ⚠ `pub(crate)` because the legal-action enumeration is not the only way a
    /// purchase happens. `buy_gold_infrastructure`, `buy_gold_unit`,
    /// `buy_gold_military` and the missionary buyer all build an `Action::Buy*`
    /// themselves and call `apply` directly, so a gate that lives only in the
    /// enumeration never runs for them — which is exactly how the same Granary
    /// was re-bought in the same city on turns 114, 117, 121, 122, 123 and 128 of
    /// live run `civvis-20260804T091315Z`, 8 of that game's 9 purchases refused.
    pub(crate) fn purchase_is_blocked(&self, cid: u32, item: &Item) -> bool {
        if self.blocked_purchases.is_empty() {
            return false;
        }
        let Some(blocked) = self.blocked_purchases.get(&cid) else {
            return false;
        };
        let key = Self::production_block_key(item);
        if blocked.contains(&key) {
            return true;
        }
        // The host purchase event names the unit type, not the Corps/Army wrapper.
        // One refusal therefore cools down every formation of that unit in this city.
        matches!(item, Item::Formation { unit, .. } if blocked.contains(&format!("unit:{unit}")))
    }

    pub(in crate::game) fn purchase_action_is_blocked(&self, action: &Action) -> bool {
        match action {
            Action::Buy {
                city,
                unit,
                formation,
                ..
            } => {
                let item = if *formation == 0 {
                    Item::Unit { unit: *unit }
                } else {
                    Item::Formation {
                        unit: *unit,
                        formation: *formation,
                    }
                };
                self.purchase_is_blocked(*city, &item)
            }
            Action::BuyBuilding { city, building, .. } => self.purchase_is_blocked(
                *city,
                &Item::Building {
                    building: *building,
                },
            ),
            Action::BuyDistrict {
                city,
                district,
                pos,
                ..
            } => self.purchase_is_blocked(
                *city,
                &Item::District {
                    district: *district,
                    pos: *pos,
                },
            ),
            _ => false,
        }
    }

    fn has_formation_infrastructure(&self, city: &City, naval: bool) -> bool {
        if naval {
            self.city_has_building_family(city, crate::name!("seaport"))
        } else {
            self.city_has_building_family(city, crate::name!("military_academy"))
                || city.districts.iter().any(|(district, position)| {
                    district == "ikanda" && self.district_is_active(city, district, *position)
                })
        }
    }

    pub fn can_produce(&self, pid: usize, cid: u32, item: &Item) -> bool {
        // An arena builds things that fight and nothing else. Stated once
        // here, at the gate every queue, every AI production choice and every
        // client menu already asks, rather than as a rule each of them has to
        // remember separately.
        if self.is_arena() && !self.arena_allows_production(item) {
            return false;
        }
        // And nothing at all while the arena grants no Production to build
        // it with — the stock arena since the grants went to zero. A city
        // that will never finish anything has no business asking its player
        // to choose what it builds every turn; raise the grant and the
        // fighting-units menu is back. `arena_allows_production` stays the
        // roster rule, so a unique-units match still reads its roster
        // whatever the grant.
        if self.is_arena() && self.tactics.production == 0 {
            return false;
        }
        // Both maps a block key is looked up in are keyed by the live
        // mirror, and empty otherwise — so build the (allocating) `String`
        // form only when a map actually holds an entry for this city, not
        // unconditionally on every candidate item of every ordinary board.
        if !self.blocked_production.is_empty()
            && self.blocked_production.get(&cid).is_some_and(|items| {
                !items.is_empty() && items.contains(Self::production_block_key(item).as_str())
            })
        {
            return false;
        }
        let city = &self.cities[&cid];
        // ★ THE POSITIVE GATE. The set above says what the host REFUSED; this
        // one says what the host OFFERS — `BuildQueue:CanProduce(hash, false,
        // true)` for every family, exported per city (`StateCity::buildable`)
        // and translated onto the same keys. Empty on an ordinary board and on
        // an older export, so nothing changes there. The queue is exempt: the
        // head is the host's own `producing`, listed or not at its discretion.
        if Self::host_menu_gates(item) {
            if !self.host_buildable.is_empty() {
                if let Some(menu) = self.host_buildable.get(&cid) {
                    // The queue scan below only ever compares keys, never looks
                    // one up in a `String`-keyed map, so it stays on the
                    // non-allocating `ProductionKey` throughout.
                    let key = Self::production_key(item);
                    if !menu.contains_key(key.to_block_string().as_str())
                        && !city
                            .queue
                            .iter()
                            .any(|queued| Self::production_key(queued) == key)
                    {
                        return false;
                    }
                }
            }
            if let Item::District { district, pos } = item {
                if !self.host_district_plots.is_empty()
                    && self
                        .host_district_plots
                        .get(&cid)
                        .and_then(|plots| plots.get(district))
                        .is_some_and(|plots| !plots.contains(pos))
                    && !city.queue.contains(item)
                {
                    return false;
                }
            }
        }
        match item {
            Item::Formation { unit, formation } => {
                let Some(spec) = self.rules.units.get_interned(*unit) else {
                    return false;
                };
                if self.players[pid].is_minor
                    || !matches!(formation, 1 | 2)
                    || spec.class != "military"
                    || spec.domain.as_deref() == Some("air")
                    || !spec.can_formations
                    || !self.formation_unlocked(pid, unit, *formation)
                {
                    return false;
                }
                if !self.has_formation_infrastructure(city, spec.domain.as_deref() == Some("sea")) {
                    return false;
                }
                let committed = !city.strategic_resource_commitments.is_empty()
                    && self.unit_resource_is_committed(cid, item);
                if !self.can_produce(pid, cid, &Item::Unit { unit: *unit })
                    && !(committed && spec.buildable && self.unlocked(pid, &spec.tech, &spec.civic))
                {
                    return false;
                }
                if let Some(resource) = spec.requires_resource {
                    let resource_cost = self.unit_resource_cost(cid, item);
                    if resource_cost > 0.0
                        && !committed
                        && self.strategic_stockpile(pid, resource) + f64::EPSILON < resource_cost
                    {
                        return false;
                    }
                }
                true
            }
            Item::Unit { unit } => self.can_produce_unit(pid, cid, unit, true, 0.0),
            Item::Building { building } => {
                let spec = match self.rules.buildings.get(building) {
                    Some(s) => s,
                    None => return false,
                };
                let player_society = self.players[pid].secret_society.as_deref();
                // The menu asks about the entire catalogue. Reject locked
                // buildings and missing districts before searching all the
                // buildings again for a replacement.
                if spec.purchase_only
                    || (!spec.buildable && player_society.is_none())
                    || city.buildings.contains(building)
                    || spec
                        .unique_to
                        .as_deref()
                        .is_some_and(|civ| !self.owns_civ_unique(pid, civ))
                    || !self.unlocked(pid, &spec.tech, &spec.civic)
                {
                    return false;
                }
                let tables = production_rule_tables(&self.rules);
                let city_center = ProductionNames::get().city_center;
                let congress_district = tables
                    .as_deref()
                    .and_then(|t| {
                        t.building_district_family
                            .get(building.id() as usize)
                            .copied()
                    })
                    .unwrap_or_else(|| {
                        spec.district
                            .map(|district| self.district_family(district))
                            .unwrap_or(city_center)
                    });
                if let Some(d) = &spec.district {
                    if congress_district != city_center
                        && !city.districts.iter().any(|(built, position)| {
                            let same_fam = match tables.as_deref() {
                                Some(t) => t.district_family_of(*built).map_or_else(
                                    || self.district_is_family(built, d),
                                    |f| f == congress_district,
                                ),
                                None => self.district_is_family(built, d),
                            };
                            same_fam
                                && self.district_is_active(city, built, *position)
                                && !self.unit_ids_at(*position).iter().any(|unit| {
                                    self.units[unit].owner != pid
                                        && self.is_at_war(pid, self.units[unit].owner)
                                })
                        })
                    {
                        return false;
                    }
                }
                if !self.active_congress_effects.is_empty()
                    && (self.congress_effect_active(
                        "urban_development_treaty",
                        "B",
                        congress_district.as_str(),
                    ) || self.congress_effect_active("global_energy_treaty", "B", building))
                {
                    return false;
                }
                if !spec.buildable && Self::building_required_society(spec) != player_society {
                    return false;
                }
                let has_b_family = |family: Name| -> bool {
                    if let Some(t) = tables.as_deref() {
                        city.buildings.iter().any(|&built| {
                            built == family
                                || t.building_replaces
                                    .get(built.id() as usize)
                                    .copied()
                                    .flatten()
                                    == Some(family)
                        })
                    } else {
                        self.city_has_building_family(city, family)
                    }
                };
                if !spec.requires.iter().all(|required| has_b_family(*required))
                    || (!spec.requires_any.is_empty()
                        && !spec
                            .requires_any
                            .iter()
                            .any(|required| has_b_family(*required)))
                    || spec.excludes.iter().any(|excluded| has_b_family(*excluded))
                {
                    return false;
                }
                let bflags = tables
                    .as_deref()
                    .and_then(|t| t.building_flags.get(building.id() as usize).copied());
                if let Some(flags) = bflags {
                    if (flags & B_REQ_SOCIETY_MASK) != 0
                        && (((flags & B_REQ_HERMETIC) != 0
                            && player_society != Some("hermetic_order"))
                            || ((flags & B_REQ_OWLS) != 0
                                && player_society != Some("owls_of_minerva"))
                            || ((flags & B_REQ_VOIDSINGERS) != 0
                                && player_society != Some("voidsingers")))
                    {
                        return false;
                    }
                } else if !spec.effects.is_empty() {
                    for (effect, society) in [
                        (crate::name!("requires_hermetic_order"), "hermetic_order"),
                        (crate::name!("requires_owls_of_minerva"), "owls_of_minerva"),
                        (crate::name!("requires_voidsingers"), "voidsingers"),
                    ] {
                        if spec.effects.get_name(effect).unwrap_or(0.0) > 0.0
                            && player_society != Some(society)
                        {
                            return false;
                        }
                    }
                }
                // All required building families were checked above.
                if spec.outer_defense > 0 {
                    if city.wall_hp < self.city_max_wall_hp(city) {
                        return false;
                    }
                    // STEEL_UNLOCK_URBAN_DEFENSES closes new starts. The
                    // native menu keeps work already paid for, even paused
                    // walls whose exported progress rounds down to zero.
                    if (self.host_buildable.is_empty() || !self.host_buildable.contains_key(&cid))
                        && self.tree_effect(pid, crate::name!("urban_defenses")) > 0.0
                        && self.item_invested_production(cid, item) <= 0.0
                    {
                        return false;
                    }
                }
                let needs_lowlands = match bflags {
                    Some(flags) => (flags & B_PROTECT_COASTAL_LOWLANDS) != 0,
                    None => {
                        !spec.effects.is_empty()
                            && spec
                                .effects
                                .get_name(crate::name!("protect_coastal_lowlands"))
                                .unwrap_or(0.0)
                                > 0.0
                    }
                };
                if needs_lowlands && self.coastal_lowland_tiles(city).is_empty() {
                    return false;
                }
                if spec.wonder && self.wonder_built(building) {
                    return false; // one per world
                }
                if spec.coastal && !self.city_is_coastal(city) {
                    return false;
                }
                let (needs_river, needs_fresh) = match bflags {
                    Some(flags) => (
                        (flags & B_REQUIRES_RIVER_CITY) != 0,
                        (flags & B_REQUIRES_FRESH_WATER_CITY) != 0,
                    ),
                    None => (
                        !spec.effects.is_empty()
                            && spec
                                .effects
                                .get_name(crate::name!("requires_river_city"))
                                .unwrap_or(0.0)
                                > 0.0,
                        !spec.effects.is_empty()
                            && spec
                                .effects
                                .get_name(crate::name!("requires_fresh_water_city"))
                                .unwrap_or(0.0)
                                > 0.0,
                    ),
                };
                if needs_river && !self.map.tiles[&city.pos].has_river() {
                    return false;
                }
                if needs_fresh {
                    let fresh = self.map.tiles[&city.pos].has_river()
                        || self.nbrs(city.pos).iter().any(|neighbor| {
                            self.map.get(*neighbor).is_some_and(|tile| {
                                tile.terrain == "lake" || tile.feature.as_deref() == Some("oasis")
                            })
                        });
                    if !fresh {
                        return false;
                    }
                }
                let minor_or_barb = self.players[pid].is_minor || self.players[pid].is_barbarian;
                if minor_or_barb && player_society.is_none() {
                    return true;
                }
                if let Some(t) = tables.as_deref() {
                    let Some(replacers) = t.building_replaced_by.get(building.id() as usize) else {
                        return true;
                    };
                    if replacers.is_empty() {
                        return true;
                    }
                    !replacers.iter().any(|&cand_name| {
                        let candidate = &self.rules.buildings[cand_name];
                        (!minor_or_barb
                            && candidate
                                .unique_to
                                .as_deref()
                                .is_some_and(|owner| self.owns_civ_unique(pid, owner)))
                            || player_society.is_some_and(|ps| {
                                Self::building_required_society(candidate) == Some(ps)
                            })
                    })
                } else {
                    !self.rules.buildings.values().any(|candidate| {
                        candidate.replaces == Some(*building)
                            && ((!minor_or_barb
                                && candidate
                                    .unique_to
                                    .as_deref()
                                    .is_some_and(|owner| self.owns_civ_unique(pid, owner)))
                                || player_society.is_some_and(|ps| {
                                    Self::building_required_society(candidate) == Some(ps)
                                }))
                    })
                }
            }
            Item::District { district, pos } => {
                let spec = match self.rules.districts.get(district) {
                    Some(s) => s,
                    None => return false,
                };
                let minor_or_barb = self.players[pid].is_minor || self.players[pid].is_barbarian;
                if !self.unlocked(pid, &spec.tech, &spec.civic)
                    || !spec.buildable
                    || spec
                        .unique_to
                        .as_deref()
                        .is_some_and(|civ| minor_or_barb || !self.owns_civ_unique(pid, civ))
                {
                    return false;
                }
                if !minor_or_barb {
                    let replaced = if let Some(t) = production_rule_tables(&self.rules) {
                        t.district_replaced_by
                            .get(district.id() as usize)
                            .is_some_and(|replacers| {
                                replacers.iter().any(|&cand_name| {
                                    self.rules.districts[cand_name]
                                        .unique_to
                                        .as_deref()
                                        .is_some_and(|owner| self.owns_civ_unique(pid, owner))
                                })
                            })
                    } else {
                        self.rules.districts.values().any(|candidate| {
                            candidate.replaces == Some(*district)
                                && candidate
                                    .unique_to
                                    .as_deref()
                                    .is_some_and(|owner| self.owns_civ_unique(pid, owner))
                        })
                    };
                    if replaced {
                        return false;
                    }
                }
                self.district_sites(cid, district).contains(pos)
            }
            Item::Wonder { wonder, pos } => {
                if self.players[pid].is_minor {
                    return false;
                }
                let Some(spec) = self.rules.wonders.get(wonder) else {
                    return false;
                };
                self.unlocked(pid, &spec.tech, &spec.civic)
                    && !self.wonder_built(wonder)
                    && self.wonder_sites(cid, wonder).contains(pos)
            }
            Item::Repair { repair, pos } => {
                let Some(tile) = self.map.get(*pos) else {
                    return false;
                };
                let is_district = *repair == crate::name!("district");
                if (is_district && !tile.pillaged)
                    || (!is_district && !city.pillaged_buildings.contains(repair))
                    || tile.owner_city != Some(cid)
                    || tile.district.is_none()
                    // Expansion2_InGameText: LOC_DISTRICT_REPAIR_LOCATION_FLOODED.
                    // A Flood Barrier must clear flooding before repairs can start.
                    || tile.flooded
                    || tile.submerged
                    || self.unit_ids_at(*pos).iter().any(|unit| {
                        self.units[unit].owner != pid && self.is_at_war(pid, self.units[unit].owner)
                    })
                {
                    return false;
                }
                if is_district {
                    true
                } else {
                    // ★★★ A PILLAGED PREREQUISITE IS REPAIRED FIRST. The host
                    // refuses a Coal Power Plant repair while the Factory it
                    // requires is still pillaged ("This building requires a
                    // Factory building."). Live King 20261004T083931Z: Caracas
                    // lost its Workshop, Factory and Coal Power Plant at turn
                    // 144; the plant was the cheapest repair, so the city chose
                    // it and the host refused it every turn from 147 to 205,
                    // 59 turns with an empty queue.
                    self.rules.buildings.get(repair).is_some_and(|building| {
                        building.district.as_ref().is_some_and(|family| {
                            tile.district
                                .is_some_and(|district| self.district_is_family(district, family))
                        }) && !building
                            .requires
                            .iter()
                            .any(|required| city.pillaged_buildings.contains(required))
                    })
                }
            }
            Item::Project { project } => {
                // `GameOptions::ai_space_tech_floor`: true unless set.
                if !self.space_project_tech_floor_met(pid, project.as_str()) {
                    return false;
                }
                if project == "repair_outer_defenses" {
                    let max = self.city_max_wall_hp(city);
                    return max > 0
                        && city.wall_hp < max
                        && self.turn.saturating_sub(city.last_attacked) >= 3;
                }
                if project == "repair_encampment" {
                    let max_wall = self.city_max_wall_hp(city);
                    return self.city_has_district_family(city, crate::name!("encampment"))
                        && (city.encampment_pillaged
                            || city.encampment_hp < 100
                            || city.encampment_wall_hp < max_wall)
                        && self.turn.saturating_sub(city.encampment_last_attacked) >= 3;
                }
                // Repairs keep the one city functional; ordinary district,
                // Great Person, loyalty, victory, and conversion projects are
                // major-civilization activity and are never a minor fallback.
                if self.players[pid].is_minor {
                    return false;
                }
                let spec = match self.rules.projects.get(project) {
                    Some(s) => s,
                    None => return false,
                };
                if self.players[pid].is_barbarian {
                    return false;
                }
                if spec.requires_host_competition()
                    && !spec
                        .host_competition_kinds()
                        .any(|kind| self.host_competition(pid, kind).is_some())
                {
                    return false;
                }
                if spec
                    .tech
                    .as_ref()
                    .is_some_and(|t| !self.players[pid].techs.contains(t))
                {
                    return false;
                }
                if spec
                    .civic
                    .as_ref()
                    .is_some_and(|c| !self.players[pid].civics.contains(c))
                {
                    return false;
                }
                if matches!(
                    project.as_str(),
                    "lagrange_laser_station" | "terrestrial_laser_station"
                ) && self.tree_effect(pid, crate::name!("laser_station_projects")) <= 0.0
                {
                    return false;
                }
                if !self.project_has_active_district(city, spec) {
                    return false;
                }
                if !spec.requires.iter().all(|required| {
                    self.players[pid]
                        .science_projects
                        .contains(required.as_str())
                }) {
                    return false;
                }
                if !spec
                    .requires_buildings
                    .iter()
                    .chain(&spec.consumes_buildings)
                    .all(|building| self.city_has_building_family(city, Name::new(building)))
                {
                    return false;
                }
                if let Some(target) = Self::converted_power_plant(project) {
                    let current = city.buildings.iter().find(|building| {
                        matches!(
                            building.as_str(),
                            "coal_power_plant" | "oil_power_plant" | "nuclear_power_plant"
                        )
                    });
                    if current.is_none_or(|plant| plant == target) {
                        return false;
                    }
                }
                spec.repeatable
                    || !self.players[pid]
                        .science_projects
                        .contains(project.as_str())
            }
            Item::Product { product } => {
                if self.players[pid].is_minor
                    || self.players[pid].is_barbarian
                    || self
                        .rules
                        .resources
                        .get(product)
                        .is_none_or(|resource| resource.class != "luxury")
                    || self.world_product_count(product) >= 5
                    || self.product_slot_city(pid, cid).is_none()
                {
                    return false;
                }
                self.city_active_economic_improvement(city)
                    .is_some_and(|(resource, corporation)| corporation && resource == *product)
            }
        }
    }

    /// The `Item::Repair`s of [`Game::producible_items`], in its order,
    /// without deciding the rest of the menu.
    ///
    /// ★ Every production pick (`pick_item_unprotected`) opened by building
    /// the whole menu (every unit and formation, every wonder's sites, every
    /// district's ranked sites) only to look for a repair in it. The repairs
    /// are the menu's one part read from the city's own districts, and this
    /// is the very loop the menu adds them with.
    pub fn producible_repairs(&self, pid: usize, cid: u32) -> Vec<Item> {
        let mut repairs = Vec::new();
        self.push_producible_repairs(pid, cid, &mut repairs);
        repairs
    }

    fn push_producible_repairs(&self, pid: usize, cid: u32, items: &mut Vec<Item>) {
        if self.is_arena() {
            return;
        }
        let city = &self.cities[&cid];
        let has_pillaged_buildings = !city.pillaged_buildings.is_empty();
        for (_, pos) in &city.districts {
            let tile = &self.map.tiles[pos];
            if !tile.pillaged && !has_pillaged_buildings {
                continue;
            }
            if tile.pillaged {
                let district_repair = Item::Repair {
                    repair: crate::name!("district"),
                    pos: *pos,
                };
                if self.can_produce(pid, cid, &district_repair) {
                    items.push(district_repair);
                }
            }
            if has_pillaged_buildings {
                let district = tile.district.unwrap_or(crate::name!(""));
                for building in &city.pillaged_buildings {
                    let matches_district = self.rules.buildings.get(building).is_some_and(|spec| {
                        spec.district
                            .as_ref()
                            .is_some_and(|family| self.district_is_family(district, family))
                    });
                    if matches_district {
                        let repair = Item::Repair {
                            repair: *building,
                            pos: *pos,
                        };
                        if self.can_produce(pid, cid, &repair) {
                            items.push(repair);
                        }
                    }
                }
            }
        }
    }

    pub fn producible_items(&self, pid: usize, cid: u32) -> Vec<Item> {
        if let Some(items) = self
            .query_memo
            .producible
            .borrow()
            .get(&(pid, cid))
            .cloned()
        {
            return items;
        }
        let is_arena = self.is_arena();
        if is_arena && self.tactics.production == 0 {
            self.query_memo
                .producible
                .borrow_mut()
                .insert((pid, cid), Vec::new());
            return Vec::new();
        }
        // Every unit, building, district and wonder in the ruleset is offered
        // to the same city in turn, and each offer re-asks that city the same
        // things.
        let _memo = self.query_memo();
        let mut items = Vec::new();
        let city = &self.cities[&cid];
        let player = &self.players[pid];
        let blocked = (!self.blocked_production.is_empty())
            .then(|| self.blocked_production.get(&cid).filter(|s| !s.is_empty()))
            .flatten();
        let host_menu = (!self.host_buildable.is_empty())
            .then(|| self.host_buildable.get(&cid))
            .flatten();
        let host_allows = |item: &Item| -> bool {
            if let Some(blocked_items) = blocked {
                if blocked_items.contains(Self::production_block_key(item).as_str()) {
                    return false;
                }
            }
            if Self::host_menu_gates(item) {
                if let Some(menu) = host_menu {
                    let key = Self::production_key(item);
                    if !menu.contains_key(key.to_block_string().as_str())
                        && !city
                            .queue
                            .iter()
                            .any(|queued| Self::production_key(queued) == key)
                    {
                        return false;
                    }
                }
            }
            true
        };
        let names = ProductionNames::get();
        let tech_civic_bits = self.player_tech_civic_bits(pid);
        let player_civ = player.civ.as_str();
        let mut uses_civ6_cache: Option<bool> = None;
        let mut owns_civ_unique = |civ: &str| -> bool {
            civ == player_civ && *uses_civ6_cache.get_or_insert_with(|| self.uses_civ6_content(pid))
        };
        let mut coastal_cache: Option<bool> = None;
        let mut is_coastal =
            || -> bool { *coastal_cache.get_or_insert_with(|| self.city_is_coastal(city)) };

        let tables = production_rule_tables(&self.rules);
        let district_family_fast = |d: Name| -> Name {
            tables
                .as_deref()
                .and_then(|t| t.district_family_of(d))
                .unwrap_or_else(|| self.district_family(d))
        };
        let mut scratch = PROD_SCRATCH.with(|cell| std::mem::take(&mut *cell.borrow_mut()));
        scratch.built_families.clear();
        scratch.all_city_district_families.clear();
        scratch.active_district_families.clear();
        scratch.project_active_districts.clear();
        scratch.replaced_buildings.clear();
        scratch.replaced_districts.clear();
        scratch.unit_repl_pairs.clear();

        // Precompute city buildings, district families, and city/player
        // invariants once so both the unit catalogue and the building/district
        // catalogues avoid repeating per-item `city.buildings`/`city.districts`
        // scans and `uses_civ6_content` checks.
        for &built in &city.buildings {
            scratch.built_families.push(built);
            let replaces = match tables.as_deref() {
                Some(t) => t
                    .building_replaces
                    .get(built.id() as usize)
                    .copied()
                    .flatten(),
                None => self
                    .rules
                    .buildings
                    .get_interned(built)
                    .and_then(|s| s.replaces),
            };
            if let Some(replaces) = replaces {
                scratch.built_families.push(replaces);
            }
        }
        let mut built_specialty_count = 0usize;
        for &built in city.districts.keys() {
            scratch
                .all_city_district_families
                .push(district_family_fast(built));
            let is_spec = match tables.as_deref() {
                Some(t) => t
                    .district_specialty
                    .get(built.id() as usize)
                    .copied()
                    .unwrap_or_else(|| self.rules.districts[built].specialty),
                None => self.rules.districts[built].specialty,
            };
            if is_spec {
                built_specialty_count += 1;
            }
        }
        let minor_or_barb = player.is_minor || player.is_barbarian;
        let has_no_settling =
            city.pop >= 2 && !player.is_minor && self.policy_effect(pid, names.no_settling) > 0.0;

        // Every formation needs one of these, even a paused order with
        // resources already committed. Such an order can still qualify
        // when a fresh single unit would fail its own check.
        let formations_land_infra =
            !player.is_minor && self.has_formation_infrastructure(city, false);
        let formations_sea_infra =
            !player.is_minor && self.has_formation_infrastructure(city, true);
        let (land_corps_ok, land_army_ok, sea_fleet_ok, sea_armada_ok) =
            if formations_land_infra || formations_sea_infra {
                let has_corps_std = self.tree_effect(pid, names.corps_fleets) > 0.0;
                let has_armies_std = self.tree_effect(pid, names.armies_armadas) > 0.0;
                let land_corps = formations_land_infra
                    && (has_corps_std
                        || (self.civ_effect(pid, names.land_corps_civic_mercenaries) > 0.0
                            && self.has_civic_with_bits(pid, tech_civic_bits, names.mercenaries)));
                let land_army = formations_land_infra
                    && (has_armies_std
                        || (self.civ_effect(pid, names.land_army_civic_nationalism) > 0.0
                            && self.has_civic_with_bits(pid, tech_civic_bits, names.nationalism)));
                let sea_mercantilism = formations_sea_infra
                    && self.civ_effect(pid, names.naval_formation_civic_mercantilism) > 0.0
                    && self.has_civic_with_bits(pid, tech_civic_bits, names.mercantilism);
                let sea_fleet = formations_sea_infra && (has_corps_std || sea_mercantilism);
                let sea_armada = formations_sea_infra && (has_armies_std || sea_mercantilism);
                (land_corps, land_army, sea_fleet, sea_armada)
            } else {
                (false, false, false, false)
            };
        let formations_land = land_corps_ok || land_army_ok;
        let formations_sea = sea_fleet_ok || sea_armada_ok;
        let has_commitments = !city.strategic_resource_commitments.is_empty();
        let city_owned = city.owner == pid;
        // Precompute this player's 0..2 unique unit replacements once for the
        // entire unit catalogue instead of invoking `player_unit_replacement`
        // twice per unlocked unit.
        if !minor_or_barb && (!is_arena || self.tactics.unique_units) {
            let non_basil_byz = owns_civ_unique("Byzantium") && !self.byzantium_uses_basil_kit(pid);
            if non_basil_byz {
                scratch.unit_repl_pairs.push((names.tagma, names.knight));
            }
            for (&base, candidates) in &self.rules.unit_replacements {
                if non_basil_byz && base == names.knight {
                    continue;
                }
                if let Some(&cand) = candidates.iter().find(|&&cand| {
                    self.rules.units[cand]
                        .unique_to
                        .as_deref()
                        .is_some_and(&mut owns_civ_unique)
                }) {
                    if cand != base {
                        scratch.unit_repl_pairs.push((base, cand));
                    }
                }
            }
        }
        let built_families = scratch.built_families.as_slice();
        let all_city_district_families = scratch.all_city_district_families.as_slice();
        let unit_repl_pairs = scratch.unit_repl_pairs.as_slice();
        let resolve_unit_replacement = |u: Name| -> Name {
            for &(from, to) in unit_repl_pairs {
                if from == u {
                    return to;
                }
            }
            u
        };
        if city_owned || has_commitments {
            let mut eval_unit = |name: Name, spec: &crate::rules::UnitSpec| {
                // Both plain units and committed formations require `spec.buildable`
                // and being unlocked by `pid`; skip locked/non-buildable entries
                // before `host_allows` or formation checks.
                if !spec.buildable
                    || !self.unlocked_with_bits(pid, tech_civic_bits, &spec.tech, &spec.civic)
                {
                    return;
                }
                let unit_item = Item::Unit { unit: name };
                let unit_ok = city_owned
                    && spec.class != "religious"
                    && name != names.rock_band
                    && name != names.naturalist
                    && !spec
                        .unique_to
                        .as_deref()
                        .is_some_and(|civ| !owns_civ_unique(civ))
                    && !(name == names.settler
                        && (player.is_minor || city.pop < 2 || has_no_settling))
                    && (!is_arena || self.arena_allows_production(&unit_item))
                    && host_allows(&unit_item)
                    && !(spec.domain.as_deref() == Some("sea") && !is_coastal())
                    && !spec
                        .requires_building
                        .is_some_and(|b| !built_families.contains(&b))
                    && !spec.requires_district.is_some_and(|d| {
                        let fam = district_family_fast(d);
                        fam != names.city_center && !all_city_district_families.contains(&fam)
                    })
                    && (minor_or_barb || resolve_unit_replacement(name) == name)
                    && !spec
                        .obsolete_tech
                        .is_some_and(|tech| self.has_tech_with_bits(pid, tech_civic_bits, tech))
                    && !spec.upgrade_to.is_some_and(|base| {
                        let target = if minor_or_barb {
                            base
                        } else {
                            resolve_unit_replacement(base)
                        };
                        self.rules
                            .units
                            .get_interned(target)
                            .is_some_and(|target_spec| {
                                target_spec.buildable
                                    && self.unlocked_with_bits(
                                        pid,
                                        tech_civic_bits,
                                        &target_spec.tech,
                                        &target_spec.civic,
                                    )
                                    && target_spec.requires_resource.is_none_or(|resource| {
                                        self.strategic_stockpile(pid, resource) > 0.0
                                    })
                            })
                    })
                    && (name != names.spy
                        || {
                            let capacity = self.spy_capacity(pid).max(0) as usize;
                            if capacity == 0 {
                                false
                            } else {
                                let existing = self.spy_agents(pid);
                                if existing >= capacity {
                                    false
                                } else {
                                    let mut queued = 0usize;
                                    self.cities.with_ids_for_owner(pid, |cids| {
                                    for &other_cid in cids {
                                        if other_cid != cid
                                            && self.cities[&other_cid].queue.iter().any(|q| {
                                                matches!(q, Item::Unit { unit } if *unit == names.spy)
                                            })
                                        {
                                            queued += 1;
                                        }
                                    }
                                });
                                    existing + queued < capacity
                                }
                            }
                        })
                    && spec.requires_resource.is_none_or(|resource| {
                        let resource_cost = self.unit_resource_cost(cid, &unit_item);
                        resource_cost <= 0.0
                            || (has_commitments && self.unit_resource_is_committed(cid, &unit_item))
                            || self.strategic_stockpile(pid, resource) + f64::EPSILON
                                >= resource_cost
                    });
                if unit_ok {
                    items.push(unit_item);
                }
                if !spec.can_formations
                    || spec.class != "military"
                    || spec.domain.as_deref() == Some("air")
                {
                    return;
                }
                let naval = spec.domain.as_deref() == Some("sea");
                if !(if naval {
                    formations_sea
                } else {
                    formations_land
                }) {
                    return;
                }
                for formation in 1..=2 {
                    let tier_ok = match (naval, formation) {
                        (false, 1) => land_corps_ok,
                        (false, 2) => land_army_ok,
                        (true, 1) => sea_fleet_ok,
                        (true, 2) => sea_armada_ok,
                        _ => false,
                    };
                    if !tier_ok {
                        continue;
                    }
                    let formation_item = Item::Formation {
                        unit: name,
                        formation,
                    };
                    if (is_arena && !self.arena_allows_production(&formation_item))
                        || !host_allows(&formation_item)
                    {
                        continue;
                    }
                    let committed =
                        has_commitments && self.unit_resource_is_committed(cid, &formation_item);
                    if !unit_ok && !committed {
                        continue;
                    }
                    if let Some(resource) = spec.requires_resource {
                        if !committed {
                            let resource_cost = self.unit_resource_cost(cid, &formation_item);
                            if resource_cost > 0.0
                                && self.strategic_stockpile(pid, resource) + f64::EPSILON
                                    < resource_cost
                            {
                                continue;
                            }
                        }
                    }
                    items.push(formation_item);
                }
            };
            if let Some(t) = tables.as_deref() {
                for &name in t.buildable_units.iter() {
                    if let Some(spec) = self.rules.units.get_interned(name) {
                        eval_unit(name, spec);
                    }
                }
            } else {
                for (&name, spec) in &self.rules.units {
                    eval_unit(name, spec);
                }
            }
        }
        if is_arena {
            PROD_SCRATCH.with(|cell| *cell.borrow_mut() = scratch);
            self.query_memo
                .producible
                .borrow_mut()
                .insert((pid, cid), items.clone());
            return items;
        }

        // Precompute city/player invariants once for the building catalogue.
        let player_society = player.secret_society.as_deref();
        for (&built, &position) in &city.districts {
            if self.district_is_active(city, built, position) {
                let family = district_family_fast(built);
                scratch.project_active_districts.push(family);
                if !self.unit_ids_at(position).iter().any(|unit| {
                    self.units[unit].owner != pid && self.is_at_war(pid, self.units[unit].owner)
                }) {
                    scratch.active_district_families.push(family);
                }
            }
        }
        if !minor_or_barb || player_society.is_some() {
            if let Some(t) = tables.as_deref() {
                for &(cand_name, base) in &t.replacing_buildings {
                    let candidate = &self.rules.buildings[cand_name];
                    let owned = (!minor_or_barb
                        && candidate
                            .unique_to
                            .as_deref()
                            .is_some_and(&mut owns_civ_unique))
                        || player_society.is_some_and(|ps| {
                            Self::building_required_society(candidate) == Some(ps)
                        });
                    if owned {
                        scratch.replaced_buildings.push(base);
                    }
                }
            } else {
                for candidate in self.rules.buildings.values() {
                    let Some(base) = candidate.replaces else {
                        continue;
                    };
                    let owned = (!minor_or_barb
                        && candidate
                            .unique_to
                            .as_deref()
                            .is_some_and(&mut owns_civ_unique))
                        || player_society.is_some_and(|ps| {
                            Self::building_required_society(candidate) == Some(ps)
                        });
                    if owned {
                        scratch.replaced_buildings.push(base);
                    }
                }
            }
        }
        let active_district_families = scratch.active_district_families.as_slice();
        let project_active_districts = scratch.project_active_districts.as_slice();
        let replaced_buildings = scratch.replaced_buildings.as_slice();
        let has_congress = !self.active_congress_effects.is_empty();
        let has_host_menu = host_menu.is_some();
        let city_center = names.city_center;
        let city_has_river = self.map.tiles[&city.pos].has_river();
        let mut max_wall_hp: Option<i32> = None;
        let mut has_urban_defenses: Option<bool> = None;
        let mut has_coastal_lowlands: Option<bool> = None;
        let mut has_fresh_water: Option<bool> = None;
        {
            let mut eval_building = |name: Name, spec: &crate::rules::BuildingSpec| {
                if spec.purchase_only || (!spec.buildable && player_society.is_none()) {
                    return;
                }
                let congress_district = tables
                    .as_deref()
                    .and_then(|t| t.building_district_family.get(name.id() as usize).copied())
                    .unwrap_or_else(|| {
                        spec.district
                            .map(|district| self.district_family(district))
                            .unwrap_or(city_center)
                    });
                if congress_district != city_center
                    && !active_district_families.contains(&congress_district)
                {
                    return;
                }
                if !self.unlocked_with_bits(pid, tech_civic_bits, &spec.tech, &spec.civic)
                    || spec
                        .unique_to
                        .as_deref()
                        .is_some_and(|civ| !owns_civ_unique(civ))
                {
                    return;
                }
                if city.buildings.contains(&name)
                    || (!replaced_buildings.is_empty() && replaced_buildings.contains(&name))
                {
                    return;
                }
                if !spec.requires.iter().all(|req| built_families.contains(req))
                    || (!spec.requires_any.is_empty()
                        && !spec
                            .requires_any
                            .iter()
                            .any(|req| built_families.contains(req)))
                    || spec.excludes.iter().any(|ex| built_families.contains(ex))
                {
                    return;
                }
                if !spec.buildable && Self::building_required_society(spec) != player_society {
                    return;
                }
                let bflags = tables
                    .as_deref()
                    .and_then(|t| t.building_flags.get(name.id() as usize).copied());
                if let Some(flags) = bflags {
                    if (flags & B_REQ_SOCIETY_MASK) != 0
                        && (((flags & B_REQ_HERMETIC) != 0
                            && player_society != Some("hermetic_order"))
                            || ((flags & B_REQ_OWLS) != 0
                                && player_society != Some("owls_of_minerva"))
                            || ((flags & B_REQ_VOIDSINGERS) != 0
                                && player_society != Some("voidsingers")))
                    {
                        return;
                    }
                } else if !spec.effects.is_empty() {
                    let mut society_blocked = false;
                    for (effect, society) in [
                        (names.requires_hermetic_order, "hermetic_order"),
                        (names.requires_owls_of_minerva, "owls_of_minerva"),
                        (names.requires_voidsingers, "voidsingers"),
                    ] {
                        if spec.effects.get_name(effect).unwrap_or(0.0) > 0.0
                            && player_society != Some(society)
                        {
                            society_blocked = true;
                            break;
                        }
                    }
                    if society_blocked {
                        return;
                    }
                }
                if has_congress
                    && (self.congress_effect_active(
                        "urban_development_treaty",
                        "B",
                        congress_district.as_str(),
                    ) || self.congress_effect_active(
                        "global_energy_treaty",
                        "B",
                        name.as_str(),
                    ))
                {
                    return;
                }
                let it = Item::Building { building: name };
                if spec.outer_defense > 0 {
                    let max = *max_wall_hp.get_or_insert_with(|| self.city_max_wall_hp(city));
                    if city.wall_hp < max {
                        return;
                    }
                    if !has_host_menu {
                        let urban = *has_urban_defenses.get_or_insert_with(|| {
                            self.tree_effect(pid, names.urban_defenses) > 0.0
                        });
                        if urban && self.item_invested_production(cid, &it) <= 0.0 {
                            return;
                        }
                    }
                }
                let needs_lowlands = match bflags {
                    Some(flags) => (flags & B_PROTECT_COASTAL_LOWLANDS) != 0,
                    None => {
                        !spec.effects.is_empty()
                            && spec
                                .effects
                                .get_name(names.protect_coastal_lowlands)
                                .unwrap_or(0.0)
                                > 0.0
                    }
                };
                if needs_lowlands
                    && !*has_coastal_lowlands
                        .get_or_insert_with(|| !self.coastal_lowland_tiles(city).is_empty())
                {
                    return;
                }
                if spec.wonder && self.wonder_built(&name) {
                    return;
                }
                if spec.coastal && !is_coastal() {
                    return;
                }
                let (needs_river, needs_fresh) = match bflags {
                    Some(flags) => (
                        (flags & B_REQUIRES_RIVER_CITY) != 0,
                        (flags & B_REQUIRES_FRESH_WATER_CITY) != 0,
                    ),
                    None => (
                        !spec.effects.is_empty()
                            && spec
                                .effects
                                .get_name(names.requires_river_city)
                                .unwrap_or(0.0)
                                > 0.0,
                        !spec.effects.is_empty()
                            && spec
                                .effects
                                .get_name(names.requires_fresh_water_city)
                                .unwrap_or(0.0)
                                > 0.0,
                    ),
                };
                if needs_river && !city_has_river {
                    return;
                }
                if needs_fresh {
                    let fresh = *has_fresh_water.get_or_insert_with(|| {
                        city_has_river
                            || self.map.tiles.index_of(city.pos).is_some_and(|index| {
                                let tiles = self.map.tiles.values().as_slice();
                                let lake = crate::name!("lake");
                                let oasis = crate::name!("oasis");
                                self.map
                                    .neighbor_indices(index)
                                    .as_slice()
                                    .iter()
                                    .any(|&nb| {
                                        let tile = &tiles[nb as usize];
                                        tile.terrain == lake || tile.feature == Some(oasis)
                                    })
                            })
                    });
                    if !fresh {
                        return;
                    }
                }
                if !host_allows(&it) {
                    return;
                }
                items.push(it);
            };
            if let Some(t) = tables.as_deref() {
                for &name in t.producible_buildings.iter() {
                    if let Some(spec) = self.rules.buildings.get_interned(name) {
                        eval_building(name, spec);
                    }
                }
            } else {
                for (&name, spec) in &self.rules.buildings {
                    eval_building(name, spec);
                }
            }
        }

        // Build the shared single-pass city tile & neighborhood scan lazily when
        // either wonders or districts need placement evaluation on a full grid.
        let mut city_site_scan: Option<super::district_sites::CitySiteScan> = None;
        let has_host_wonder_sites = !self.host_wonder_sites.is_empty();
        let no_host_district_sites = self.host_district_sites.is_empty();
        let no_host_district_plots = self.host_district_plots.is_empty();
        let city_bits = if city.owner == pid {
            tech_civic_bits
        } else {
            self.player_tech_civic_bits(city.owner)
        };

        if !player.is_minor && city_owned {
            let mut wonder_candidates: Vec<(Name, &crate::rules::WonderSpec)> = Vec::new();
            for (&name, spec) in &self.rules.wonders {
                if !self.unlocked_with_bits(pid, tech_civic_bits, &spec.tech, &spec.civic) {
                    continue;
                }
                if !has_host_wonder_sites
                    && ((spec.founded_religion && player.religion.is_none())
                        || !spec
                            .requires_buildings
                            .iter()
                            .all(|req| built_families.contains(req))
                        || (!spec.requires_any_buildings.is_empty()
                            && !spec
                                .requires_any_buildings
                                .iter()
                                .any(|req| built_families.contains(req))))
                {
                    continue;
                }
                // `production_key` / `production_block_key` for `Item::Wonder`
                // depends only on the wonder name, not on `pos`.
                if !host_allows(&Item::Wonder {
                    wonder: name,
                    pos: city.pos,
                }) {
                    continue;
                }
                wonder_candidates.push((name, spec));
            }
            if !wonder_candidates.is_empty() {
                // Filter already-built wonders under a single `world_stamp()`
                // and `vision` cache borrow instead of repeating both per wonder.
                let stamp = self.world_stamp();
                {
                    let mut cache = self.vision.borrow_mut();
                    let built = cache.wonders(stamp, || {
                        let mut built: BTreeSet<Name> = BTreeSet::new();
                        for city in self.cities.values() {
                            built.extend(city.wonders.keys().cloned());
                        }
                        for tile in self.map.tiles.values() {
                            if let Some(wonder) = &tile.wonder {
                                built.insert(*wonder);
                            }
                        }
                        built
                    });
                    wonder_candidates.retain(|(name, _)| !built.contains(name));
                }
                if !wonder_candidates.is_empty() {
                    if !has_host_wonder_sites {
                        let scan = city_site_scan
                            .get_or_insert_with(|| self.build_city_site_scan(city, city_bits));
                        if !scan.has_offgrid {
                            for (name, spec) in wonder_candidates {
                                self.push_producible_wonders_from_scan(
                                    city, scan, name, spec, &mut items,
                                );
                            }
                        } else {
                            for (name, spec) in wonder_candidates {
                                let sites = self.wonder_sites_for(cid, name, spec, true);
                                for pos in sites.into_iter().take(2) {
                                    items.push(Item::Wonder { wonder: name, pos });
                                }
                            }
                        }
                    } else {
                        for (name, spec) in wonder_candidates {
                            // `wonder_sites_for` returns sites already sorted by `Pos`.
                            let sites = self.wonder_sites_for(cid, name, spec, false);
                            if sites.is_empty() {
                                continue;
                            }
                            for pos in sites.into_iter().take(2) {
                                // `wonder_sites` plus the unlock/world-unique/host gates
                                // above are the complete `Item::Wonder` validation from
                                // `can_produce`.
                                items.push(Item::Wonder { wonder: name, pos });
                            }
                        }
                    }
                }
            }
        }
        self.push_producible_repairs(pid, cid, &mut items);
        if city_owned {
            let mut has_laser_projects: Option<bool> = None;
            let mut power_plant: Option<Option<Name>> = None;
            for (&name, spec) in &self.rules.projects {
                let is_repair =
                    name == names.repair_outer_defenses || name == names.repair_encampment;
                if minor_or_barb && !is_repair {
                    continue;
                }
                let it = Item::Project { project: name };
                if is_repair {
                    if self.can_produce(pid, cid, &it) {
                        items.push(it);
                    }
                    continue;
                }
                if !self.unlocked_with_bits(pid, tech_civic_bits, &spec.tech, &spec.civic)
                    || (!spec.repeatable && player.science_projects.contains(name.as_str()))
                {
                    continue;
                }
                if let Some(district) = spec.district {
                    let main_ok = district == city_center
                        || (!project_active_districts.is_empty()
                            && project_active_districts.contains(&self.district_family(district)));
                    let alt_ok = !main_ok
                        && !spec.alternate_districts.is_empty()
                        && spec.alternate_districts.iter().any(|alt| {
                            alt == "city_center"
                                || (!project_active_districts.is_empty()
                                    && project_active_districts
                                        .contains(&self.district_family(Name::new(alt.as_str()))))
                        });
                    if !main_ok && !alt_ok {
                        continue;
                    }
                }
                if !self.space_project_tech_floor_met(pid, name.as_str()) {
                    continue;
                }
                if spec.requires_host_competition()
                    && !spec
                        .host_competition_kinds()
                        .any(|kind| self.host_competition(pid, kind).is_some())
                {
                    continue;
                }
                if (name == names.lagrange_laser_station || name == names.terrestrial_laser_station)
                    && !*has_laser_projects.get_or_insert_with(|| {
                        self.tree_effect(pid, names.laser_station_projects) > 0.0
                    })
                {
                    continue;
                }
                if !spec
                    .requires
                    .iter()
                    .all(|required| player.science_projects.contains(required.as_str()))
                {
                    continue;
                }
                if !spec
                    .requires_buildings
                    .iter()
                    .chain(&spec.consumes_buildings)
                    .all(|building| {
                        built_families
                            .iter()
                            .any(|built| built.as_str() == building.as_str())
                    })
                {
                    continue;
                }
                if let Some(target) = Self::converted_power_plant(&name) {
                    let current = *power_plant.get_or_insert_with(|| {
                        let coal = names.coal_power_plant;
                        let oil = names.oil_power_plant;
                        let nuclear = names.nuclear_power_plant;
                        city.buildings
                            .iter()
                            .find(|&&building| {
                                building == coal || building == oil || building == nuclear
                            })
                            .copied()
                    });
                    if current.is_none_or(|plant| plant == target) {
                        continue;
                    }
                }
                if !host_allows(&it) {
                    continue;
                }
                items.push(it);
            }
        }
        if !minor_or_barb && !self.game_modes.is_empty() {
            if let Some((resource, true)) = self.city_active_economic_improvement(city) {
                let product = Item::Product { product: resource };
                if self.can_produce(pid, cid, &product) {
                    items.push(product);
                }
            }
        }
        if !minor_or_barb {
            if let Some(t) = tables.as_deref() {
                for &(cand_name, base) in &t.replacing_districts {
                    if self.rules.districts[cand_name]
                        .unique_to
                        .as_deref()
                        .is_some_and(&mut owns_civ_unique)
                    {
                        scratch.replaced_districts.push(base);
                    }
                }
            } else {
                for candidate in self.rules.districts.values() {
                    if let Some(base) = candidate.replaces {
                        if candidate
                            .unique_to
                            .as_deref()
                            .is_some_and(&mut owns_civ_unique)
                        {
                            scratch.replaced_districts.push(base);
                        }
                    }
                }
            }
        }
        let replaced_districts = scratch.replaced_districts.as_slice();
        // Reuse the precomputed city district families and single-pass site
        // scan so districts blocked by specialty cap, per-city limit, or
        // exclusions skip site evaluation and eligible districts avoid
        // per-district `owned_tiles` scans, `Vec<Pos>` allocations, and
        // full-site sorts.
        let scan_for_districts = if no_host_district_sites {
            Some(city_site_scan.get_or_insert_with(|| self.build_city_site_scan(city, city_bits)))
        } else {
            None
        };
        let foundation_specialty_count = scan_for_districts
            .as_ref()
            .map_or(0, |scan| scan.foundation_specialty_count);
        let specialty_used = built_specialty_count + foundation_specialty_count;
        let specialty_cap = if no_host_district_sites {
            self.city_specialty_district_capacity(city)
        } else {
            usize::MAX
        };
        let spaceport_wants_dry = self.host_observed.is_empty()
            && self.victory_conditions.science
            && !(city.buildings.contains(&names.flood_barrier)
                && !city.pillaged_buildings.contains(&names.flood_barrier));
        {
            let mut eval_district = |name: Name, spec: &crate::rules::DistrictSpec| {
                if !spec.buildable
                    || !self.unlocked_with_bits(pid, tech_civic_bits, &spec.tech, &spec.civic)
                    || spec
                        .unique_to
                        .as_deref()
                        .is_some_and(|civ| !owns_civ_unique(civ))
                    || (!replaced_districts.is_empty() && replaced_districts.contains(&name))
                {
                    return;
                }
                if let Some(scan) = scan_for_districts.as_deref() {
                    let has_foundation = scan.foundations.iter().any(|&(_, fd, _)| fd == name);
                    let mut accepts_new_city_gates = true;
                    if spec.specialty && specialty_used >= specialty_cap {
                        accepts_new_city_gates = false;
                    } else {
                        let family = district_family_fast(name);
                        if let Some(limit) = spec.max_per_city {
                            let count = all_city_district_families
                                .iter()
                                .filter(|&&fam| fam == family)
                                .count()
                                + scan
                                    .foundations
                                    .iter()
                                    .filter(|&&(_, _, fam)| fam == family)
                                    .count();
                            if count >= limit {
                                accepts_new_city_gates = false;
                            }
                        }
                        if accepts_new_city_gates
                            && !spec.excludes.is_empty()
                            && spec.excludes.iter().any(|excluded| {
                                let ex_fam = district_family_fast(*excluded);
                                all_city_district_families.contains(&ex_fam)
                                    || scan.foundations.iter().any(|&(_, _, fam)| fam == ex_fam)
                            })
                        {
                            accepts_new_city_gates = false;
                        }
                    }
                    if !accepts_new_city_gates && !has_foundation {
                        return;
                    }
                    if no_host_district_plots && !scan.has_offgrid {
                        self.push_producible_district_from_scan(
                            city,
                            scan,
                            name,
                            spec,
                            accepts_new_city_gates,
                            name == names.spaceport && spaceport_wants_dry,
                            &mut items,
                        );
                        return;
                    }
                }
                let sites = self.district_sites(cid, name);
                if sites.is_empty() {
                    return;
                }
                if sites.len() == 1 {
                    items.push(Item::District {
                        district: name,
                        pos: sites[0],
                    });
                    return;
                }
                // Rank the sites on values taken once each. Deriving a site's
                // yields means walking its neighbours for adjacency, and a
                // comparator that re-derives both sides pays that for every
                // comparison in the sort rather than for every site.
                let mut ranked: Vec<(bool, f64, Pos)> = sites
                    .into_iter()
                    .map(|site| {
                        (
                            self.map.tiles[&site].district_foundation.is_some(),
                            // `nusantara-reads-the-coast`: the menu keeps the two
                            // best fresh sites, so the planner's Coast term must
                            // rank here too. Equal to `district_yields` otherwise.
                            self.district_site_yields(name, site).total(),
                            site,
                        )
                    })
                    .collect();
                ranked.sort_by_shared(|a, b| {
                    b.0.cmp(&a.0)
                        .then_with(|| b.1.partial_cmp(&a.1).unwrap())
                        .then(a.2.cmp(&b.2))
                });
                // Leave the usual two fresh options in place. In the model,
                // also expose one legal dry Spaceport option to the selectors
                // when the city's unprotected top sites might later flood.
                let extra_dry_pad = if name == names.spaceport && spaceport_wants_dry {
                    ranked.iter().find_map(|&(foundation, _, pos)| {
                        let tile = &self.map.tiles[&pos];
                        (!foundation
                            && tile.coastal_lowland == 0
                            && !tile.flooded
                            && !tile.submerged)
                            .then_some(pos)
                    })
                } else {
                    None
                };
                let mut fresh_sites = 0usize;
                for (foundation, _, s) in ranked {
                    if !foundation && fresh_sites >= 2 && Some(s) != extra_dry_pad {
                        continue;
                    }
                    // The filters above and `district_sites` together are the
                    // complete `Item::District` validation from `can_produce`.
                    items.push(Item::District {
                        district: name,
                        pos: s,
                    });
                    fresh_sites += usize::from(!foundation);
                }
            };
            if let Some(t) = tables.as_deref() {
                for &name in t.buildable_districts.iter() {
                    if let Some(spec) = self.rules.districts.get_interned(name) {
                        eval_district(name, spec);
                    }
                }
            } else {
                for (&name, spec) in &self.rules.districts {
                    eval_district(name, spec);
                }
            }
        }
        PROD_SCRATCH.with(|cell| *cell.borrow_mut() = scratch);
        self.query_memo
            .producible
            .borrow_mut()
            .insert((pid, cid), items.clone());
        items
    }
}

#[cfg(test)]
#[path = "production_menu_tests.rs"]
mod production_menu_tests;

#[cfg(test)]
#[path = "producible_repairs_tests.rs"]
mod producible_repairs_tests;

#[cfg(test)]
mod fast_menu_parity_tests {
    use super::*;
    use crate::game::install_test_district;

    /// Every non-district item offered by `producible_items` must match calling
    /// `can_produce` exhaustively across the entire catalogue, in catalogue order.
    fn assert_full_menu_parity(game: &Game, pid: usize, cid: u32, label: &str) {
        let g = game.clone();
        let mut expected = Vec::new();
        for &unit in g.rules.units.keys() {
            for item in [
                Item::Unit { unit },
                Item::Formation { unit, formation: 1 },
                Item::Formation { unit, formation: 2 },
            ] {
                if g.can_produce(pid, cid, &item) {
                    expected.push(item);
                }
            }
        }
        for &building in g.rules.buildings.keys() {
            let item = Item::Building { building };
            if g.can_produce(pid, cid, &item) {
                expected.push(item);
            }
        }
        for &wonder in g.rules.wonders.keys() {
            let mut sites = g.wonder_sites(cid, wonder.as_str());
            sites.sort();
            for pos in sites.into_iter().take(2) {
                let item = Item::Wonder { wonder, pos };
                if g.can_produce(pid, cid, &item) {
                    expected.push(item);
                }
            }
        }
        expected.extend(g.producible_repairs(pid, cid));
        for &project in g.rules.projects.keys() {
            let item = Item::Project { project };
            if g.can_produce(pid, cid, &item) {
                expected.push(item);
            }
        }
        let city = &g.cities[&cid];
        if let Some((resource, true)) = g.city_active_economic_improvement(city) {
            let item = Item::Product { product: resource };
            if g.can_produce(pid, cid, &item) {
                expected.push(item);
            }
        }
        let actual: Vec<Item> = g
            .producible_items(pid, cid)
            .into_iter()
            .filter(|item| !matches!(item, Item::District { .. }))
            .collect();
        assert_eq!(actual, expected, "{label}: seat {pid} city {cid}");

        // Also assert exact district menu parity (including ranking order,
        // foundations first, top-2 fresh sites, and dry Spaceport extra option).
        let city = &g.cities[&cid];
        let mut expected_districts = Vec::new();
        let barrier = crate::name!("flood_barrier");
        let spaceport = crate::name!("spaceport");
        let spaceport_wants_dry = g.host_observed.is_empty()
            && g.victory_conditions.science
            && !(city.buildings.contains(&barrier) && !city.pillaged_buildings.contains(&barrier));
        let mut replaced_districts = Vec::new();
        if !g.players[pid].is_minor && !g.players[pid].is_barbarian {
            for candidate in g.rules.districts.values() {
                if let Some(base) = candidate.replaces {
                    if candidate
                        .unique_to
                        .as_deref()
                        .is_some_and(|civ| g.owns_civ_unique(pid, civ))
                    {
                        replaced_districts.push(base);
                    }
                }
            }
        }
        for (name, spec) in &g.rules.districts {
            if !spec.buildable
                || !g.unlocked(pid, &spec.tech, &spec.civic)
                || spec
                    .unique_to
                    .as_deref()
                    .is_some_and(|civ| !g.owns_civ_unique(pid, civ))
                || replaced_districts.contains(name)
            {
                continue;
            }
            let sites = g.district_sites(cid, *name);
            if sites.is_empty() {
                continue;
            }
            if sites.len() == 1 {
                expected_districts.push(Item::District {
                    district: *name,
                    pos: sites[0],
                });
                continue;
            }
            let mut ranked: Vec<(bool, f64, Pos)> = sites
                .into_iter()
                .map(|site| {
                    (
                        g.map.tiles[&site].district_foundation.is_some(),
                        g.district_site_yields(name, site).total(),
                        site,
                    )
                })
                .collect();
            ranked.sort_by_shared(|a, b| {
                b.0.cmp(&a.0)
                    .then_with(|| b.1.partial_cmp(&a.1).unwrap())
                    .then(a.2.cmp(&b.2))
            });
            let extra_dry_pad = if *name == spaceport && spaceport_wants_dry {
                ranked.iter().find_map(|&(foundation, _, pos)| {
                    let tile = &g.map.tiles[&pos];
                    (!foundation && tile.coastal_lowland == 0 && !tile.flooded && !tile.submerged)
                        .then_some(pos)
                })
            } else {
                None
            };
            let mut fresh = 0usize;
            for (foundation, _, pos) in ranked {
                if !foundation && fresh >= 2 && Some(pos) != extra_dry_pad {
                    continue;
                }
                expected_districts.push(Item::District {
                    district: *name,
                    pos,
                });
                fresh += usize::from(!foundation);
            }
        }
        let actual_districts: Vec<Item> = g
            .producible_items(pid, cid)
            .into_iter()
            .filter(|item| matches!(item, Item::District { .. }))
            .collect();
        assert_eq!(
            actual_districts, expected_districts,
            "{label} districts: seat {pid} city {cid}"
        );
    }

    #[cfg(any())]
    fn fast_producible_items_matches_can_produce_across_modes() {
        let mut g = Game::new_full(2, 28, 18, 71_329, 300, 0, false);
        for pid in 0..2 {
            let settler = g
                .player_unit_ids(pid)
                .into_iter()
                .find(|id| g.units[id].kind == "settler")
                .unwrap();
            g.found_city_for(pid, g.units[&settler].pos, None);
            g.remove_unit(settler);
        }
        let c0 = g.player_city_ids(0)[0];
        let c1 = g.player_city_ids(1)[0];
        g.players[0].civ = "Zulu".to_string();
        g.players[1].is_minor = true;
        assert_full_menu_parity(&g, 0, c0, "turn 0 major");
        assert_full_menu_parity(&g, 1, c1, "turn 0 minor");

        let techs: Vec<Name> = g.rules.techs.keys().copied().collect();
        let civics: Vec<Name> = g.rules.civics.keys().copied().collect();
        for pid in 0..2 {
            g.players[pid].techs.extend(techs.iter().copied());
            g.players[pid].civics.extend(civics.iter().copied());
        }
        g.cities.get_mut(&c0).unwrap().pop = 15;
        g.cities.get_mut(&c1).unwrap().pop = 10;
        install_test_district(&mut g, c0, "campus");
        install_test_district(&mut g, c0, "ikanda");
        install_test_district(&mut g, c0, "industrial_zone");
        g.cities
            .get_mut(&c0)
            .unwrap()
            .buildings
            .extend([crate::name!("library"), crate::name!("workshop")]);
        g.game_modes.insert("secret_societies".to_string());
        g.players[0].secret_society = Some("hermetic_order".to_string());
        assert_full_menu_parity(&g, 0, c0, "late major with society");
        assert_full_menu_parity(&g, 1, c1, "late minor");

        // Verify host blocked_production gate still filters wonders & buildings.
        let mut blocked = BTreeMap::new();
        let mut set = BTreeSet::new();
        set.insert("wonder:pyramids".to_string());
        set.insert("building:monument".to_string());
        blocked.insert(c0, set);
        g.replace_blocked_production(blocked);
        assert_full_menu_parity(&g, 0, c0, "host blocked");

        // Verify civ-specific district placement rules (Vietnam & Gaul) and
        // coastal-lowland Spaceport extra_dry_pad parity.
        g.players[0].civ = "Vietnam".to_string();
        g.query_memo.producible.borrow_mut().clear();
        assert_full_menu_parity(&g, 0, c0, "vietnam districts and wonders");

        g.players[0].civ = "Gaul".to_string();
        g.cities.get_mut(&c0).unwrap().owned_tiles.reverse();
        g.query_memo.producible.borrow_mut().clear();
        assert_full_menu_parity(
            &g,
            0,
            c0,
            "gaul districts and wonders (unsorted owned_tiles)",
        );
    }
}
