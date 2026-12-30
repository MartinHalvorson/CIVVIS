//! `plant-reads-the-grid`: a fuel-burning power plant is worth the powered
//! yields of every city it can fuel in reach.
//!
//! **The finding (live Deity, 2026-11-04/05).** From t150 the median science
//! seat met about half its Power demand. At t170, 24 of the 32 games that
//! needed Power were short; 9 held no plant at all, and in 7 of those a plant
//! stood in the host's buildable list. Five of the seven were banking Oil with
//! nothing to burn it: 034948Z and 105753Z sat at the 25 Oil cap and 165539Z
//! held 15, each with six Research Labs dark. 034948Z's first plant started at
//! t171.
//!
//! **The cause.** `power_switched_on` reads a plant as 4 Power for its own city
//! and pays nothing if that leaves the city short. A plant requires a Factory
//! (2 Power) and a Research Lab draws 3, so the city most worth powering has a
//! demand of 5 and the credit is exactly zero. The host has no such cap
//! (`Game::process_power`): every city within six tiles of a plant burns as
//! many units of its fuel as it needs, at 4 Power a unit. Live 173830Z matches
//! to the point: 3 Coal a turn gave 9 Power, a city of 5 and a city of 4.
//!
//! **The gene.** A plant is credited the `powered_*` yields of each city of
//! ours in its reach that no burning plant already serves, for as many of them
//! as its fuel can feed: income plus [`PLANT_FUEL_HORIZON_TURNS`]'s share of the
//! stockpile, after the cities that fuel already feeds. A city it could only
//! part power earns nothing, because `city_is_powered` needs the whole demand.
//! With no fuel the credit is zero, so the gene never buys a plant it cannot
//! run, and a Diplomacy seat's refusal of fossil power stands.
//!
//! "Already served" reads plants and fuel, not `city_is_powered`: the live
//! mirror does not import the host's powered flag, so that test reads every
//! fuel-powered city as dark.
//!
//! **Why the claim too.** Replays of the live turns changed no orders with the
//! credit alone: the scorer already hinted the plant (034948Z six turns from
//! t156, 105753Z five from t156), and none of those hints landed. A hint is
//! used only if the host's production blocker fires first; a finished city is
//! idle at the next export, the direct order answers it, and the Lua clears the
//! hint. Only 16% of 1,900 hints landed in the last 14 games. The direct pick
//! on an idle queue is the delegated governor (Shipyards, a Market, an Art
//! Museum), and the one claim that names a plant, `factory_claim_item`, names
//! Coal alone. So under the gene that claim takes the plant our fuel can run
//! ([`AdvancedAi::grid_plant_claim`]), and keeps it at the queue's head. With
//! the gene off, nothing changes.

use super::*;
use crate::game::City;
use crate::rules::BuildingSpec;
use crate::shared_sort::SharedSort;

/// The turns a fuel stockpile is spread over when sizing what a plant can
/// feed: long enough that a banked 25 feeds one city, not five for a moment.
pub(crate) const PLANT_FUEL_HORIZON_TURNS: f64 = 20.0;

/// Each fuel, the effect naming it on its plant, and that plant.
const FUELLED_PLANTS: [(&str, &str, &str); 3] = [
    ("coal", "coal_per_power", "coal_power_plant"),
    ("oil", "oil_per_power", "oil_power_plant"),
    ("uranium", "uranium_per_power", "nuclear_power_plant"),
];

/// The tile `city`'s standing, unpillaged Industrial Zone holds.
fn zone_site(g: &Game, city: &City) -> Option<Pos> {
    city.districts.iter().find_map(|(district, pos)| {
        (g.district_family(*district) == crate::name!("industrial_zone")
            && g.map.get(*pos).is_some_and(|tile| !tile.pillaged))
        .then_some(*pos)
    })
}

/// Fuel a plant can count on each turn.
fn fuel_each_turn(g: &Game, pid: usize, fuel: &str) -> f64 {
    g.strategic_resource_rate(pid, fuel).max(0.0)
        + g.strategic_stockpile(pid, Name::new(fuel)) / PLANT_FUEL_HORIZON_TURNS
}

/// The Power `city` lacks now, after its renewables and what the plants gave
/// it last turn.
pub(super) fn power_short(g: &Game, city: &City) -> f64 {
    (g.city_power_demand(city) - g.city_power_supply(city)).max(0.0)
}

/// The `powered_*` yields declared by `building`.
fn building_powered_yields(g: &Game, owner: usize, building: &BuildingSpec) -> Yields {
    let of = |key: &str| building.effects.get(key).copied().unwrap_or(0.0);
    let powered = Yields {
        food: of("powered_food"),
        production: of("powered_production"),
        gold: of("powered_gold"),
        science: of("powered_science"),
        culture: of("powered_culture"),
        faith: of("powered_faith"),
    };
    g.with_england_power(owner, Yields::default(), powered)
}

/// The `powered_*` yields of the non-regional buildings `city` already holds.
fn powered_yields_held(g: &Game, city: &City) -> Yields {
    let mut held = Yields::default();
    for name in &city.buildings {
        let Some(building) = g.rules.buildings.get_interned(*name) else {
            continue;
        };
        if building.regional_range > 0 || city.pillaged_buildings.contains(name) {
            continue;
        }
        held.add(building_powered_yields(g, city.owner, building));
    }
    held
}

/// Unpillaged regional buildings in `city` that unlock `powered_*` yields when
/// `city` becomes powered (e.g. a Factory's +3 regional Production).
fn regional_powered_sources(g: &Game, city: &City) -> Vec<(Name, Pos, i32, Yields)> {
    let mut sources = Vec::new();
    for name in &city.buildings {
        if city.pillaged_buildings.contains(name) {
            continue;
        }
        let Some(building) = g.rules.buildings.get_interned(*name) else {
            continue;
        };
        if building.regional_range <= 0 {
            continue;
        }
        let powered = building_powered_yields(g, city.owner, building);
        if powered.total() <= 0.0 {
            continue;
        }
        let family = building.replaces.unwrap_or(*name);
        let origin = building
            .district
            .and_then(|district| g.city_district_family_position(city, district))
            .unwrap_or(city.pos);
        sources.push((family, origin, building.regional_range, powered));
    }
    sources
}

impl AdvancedAi {
    /// Whether the grid-aware Power Plant scorer and claim are active: via
    /// the opt-in gene or automatically on large No-Barbarians planning boards
    /// so every lane (including Adaptive and pivoting seats) lights its
    /// Factory + Research Lab cities.
    pub(super) fn plant_reads_the_grid_active(&self, g: &Game) -> bool {
        self.plant_reads_the_grid || self.large_no_barbarians_planning_game(g)
    }

    /// What the fuel-burning plant `spec` would switch on across the grid in
    /// reach of `city`'s Industrial Zone. Zero for anything else, or with no
    /// fuel to burn. See the module note.
    pub(super) fn plant_grid_yields(&self, g: &Game, city: &City, spec: &BuildingSpec) -> Yields {
        self.plant_grid_reach(g, city, spec).0
    }

    /// The plant `cid` would claim under `plant-reads-the-grid` and the cities
    /// it would switch on: of the plants legal here, the one worth the most
    /// on the fuel we hold. `None` with the gene off, with no fuel, or with
    /// nothing to switch on, which leaves `factory_claim_item`'s Coal path.
    pub(super) fn grid_plant_claim(&self, g: &Game, pid: usize, cid: u32) -> Option<(Item, usize)> {
        if !self.plant_reads_the_grid_active(g) {
            return None;
        }
        let city = g.cities.get(&cid)?;
        // The launch pad outranks a plant: replayed 034948Z t160 put the plant
        // ahead of a Spaceport with no progress banked.
        if let Some(Item::District { district, .. }) = city.queue.first() {
            if g.district_family(*district) == crate::name!("spaceport") {
                return None;
            }
        }
        // One plant at a time: only a standing plant counts as serving a city,
        // so a second city would claim the same grid while the first builds.
        let queued = g.cities.values().any(|other| {
            other.owner == pid
                && other.queue.iter().any(|item| {
                    matches!(item, Item::Building { building }
                        if FUELLED_PLANTS.iter().any(|(_, _, plant)| building.as_str() == *plant))
                })
        });
        if queued {
            return None;
        }
        FUELLED_PLANTS
            .iter()
            .filter_map(|(_, _, plant)| {
                let item = BasicAi::civ_building(g, pid, cid, plant)?;
                let spec = match &item {
                    Item::Building { building } => g.rules.buildings.get(building)?,
                    _ => return None,
                };
                let (yields, reach) = self.plant_grid_reach(g, city, spec);
                (reach > 0).then_some((item, reach, yields.total()))
            })
            .max_by(|a, b| a.2.total_cmp(&b.2))
            .map(|(item, reach, _)| (item, reach))
    }

    /// What `spec` would switch on, and in how many cities.
    fn plant_grid_reach(&self, g: &Game, city: &City, spec: &BuildingSpec) -> (Yields, usize) {
        let nothing = (Yields::default(), 0);
        let per_unit = spec.effects.get("power_generated").copied().unwrap_or(0.0);
        if per_unit <= 0.0 {
            return nothing;
        }
        let Some(&(fuel, _, plant)) = FUELLED_PLANTS
            .iter()
            .find(|(_, key, _)| spec.effects.get(key).copied().unwrap_or(0.0) > 0.0)
        else {
            return nothing;
        };
        if self.diplomatic_lane_refuses_fossil_power(plant) {
            return nothing;
        }
        let Some(origin) = zone_site(g, city) else {
            return nothing;
        };
        let pid = city.owner;
        let mut ours: Vec<&City> = g.cities.values().filter(|c| c.owner == pid).collect();
        ours.sort_by_key_shared(|c| c.id);
        let serves = |site: Pos, other: &City| g.wdist(site, other.pos) <= spec.regional_range;
        let units = |other: &City| (power_short(g, other) / per_unit).ceil();
        let (standing_powered, mut budget): (BTreeSet<u32>, f64) = if self.plays_planning_rules() {
            // Track each standing fuel type's actual finite budget so an
            // oversubscribed Coal plant does not claim cities it leaves dark
            // and block Oil or Nuclear plants from lighting them. A city it
            // lights already goes on burning its fuel.
            let mut powered = BTreeSet::new();
            let mut candidate_budget = fuel_each_turn(g, pid, fuel);
            for (burnt, _, built) in FUELLED_PLANTS {
                let built_name = Name::new(built);
                let Some(burnt_spec) = g.rules.buildings.get_interned(built_name) else {
                    continue;
                };
                let burnt_per_unit = burnt_spec
                    .effects
                    .get("power_generated")
                    .copied()
                    .unwrap_or(0.0);
                let mut burnt_budget = fuel_each_turn(g, pid, burnt);
                let sites: Vec<Pos> = ours
                    .iter()
                    .filter(|c| {
                        c.buildings.contains(&built_name)
                            && !c.pillaged_buildings.contains(&built_name)
                    })
                    .filter_map(|c| zone_site(g, c))
                    .collect();
                if !sites.is_empty() && burnt_per_unit > 0.0 && burnt_budget > 0.0 {
                    for other in ours.iter().copied() {
                        let short = g.city_plant_power_need(other);
                        if short <= 0.0
                            || powered.contains(&other.id)
                            || !sites
                                .iter()
                                .any(|site| g.wdist(*site, other.pos) <= burnt_spec.regional_range)
                        {
                            continue;
                        }
                        let need = (short / burnt_per_unit).ceil();
                        if burnt_budget >= need {
                            burnt_budget -= need;
                            powered.insert(other.id);
                        }
                    }
                }
                if burnt == fuel {
                    candidate_budget = burnt_budget;
                }
            }
            (powered, candidate_budget)
        } else {
            // Frozen rival chairs keep the pre-fix unlimited-standing-fuel read.
            let burning: Vec<(Pos, &str)> = FUELLED_PLANTS
                .iter()
                .filter(|(burnt, _, _)| fuel_each_turn(g, pid, burnt) > 0.0)
                .flat_map(|(burnt, _, built)| {
                    let built = Name::new(built);
                    ours.iter()
                        .filter(move |c| {
                            c.buildings.contains(&built) && !c.pillaged_buildings.contains(&built)
                        })
                        .filter_map(|c| zone_site(g, c))
                        .map(|site| (site, *burnt))
                        .collect::<Vec<_>>()
                })
                .collect();
            let mut budget = fuel_each_turn(g, pid, fuel);
            let mut powered = BTreeSet::new();
            for other in ours.iter().copied() {
                if burning
                    .iter()
                    .any(|(site, burnt)| *burnt == fuel && serves(*site, other))
                {
                    budget -= units(other);
                }
                if burning.iter().any(|(site, _)| serves(*site, other)) {
                    powered.insert(other.id);
                }
            }
            (powered, budget)
        };
        let mut covered_regional: BTreeSet<(u32, Name)> = BTreeSet::new();
        for other in ours.iter().copied() {
            let already_powered =
                power_short(g, other) <= 0.0 || standing_powered.contains(&other.id);
            if !already_powered {
                continue;
            }
            for (family, reg_origin, range, _) in regional_powered_sources(g, other) {
                for target in ours.iter().copied() {
                    if g.wdist(reg_origin, target.pos) <= range {
                        covered_regional.insert((target.id, family));
                    }
                }
            }
        }
        let mut switched = Yields::default();
        let mut reach = 0;
        for other in ours.iter().copied() {
            if !serves(origin, other) || standing_powered.contains(&other.id) {
                continue;
            }
            let need = units(other);
            let mut yields = powered_yields_held(g, other);
            let mut newly_covered: Vec<(u32, Name)> = Vec::new();
            for (family, reg_origin, range, reg_yields) in regional_powered_sources(g, other) {
                for target in ours.iter().copied() {
                    if g.wdist(reg_origin, target.pos) <= range
                        && !covered_regional.contains(&(target.id, family))
                        && !newly_covered.contains(&(target.id, family))
                    {
                        yields.add(reg_yields);
                        newly_covered.push((target.id, family));
                    }
                }
            }
            if need <= 0.0 || yields.total() <= 0.0 || budget < need {
                continue;
            }
            budget -= need;
            for entry in newly_covered {
                covered_regional.insert(entry);
            }
            switched.add(yields);
            reach += 1;
        }
        (switched, reach)
    }
}

#[cfg(test)]
#[path = "plant_reads_the_grid/tests.rs"]
mod tests;
