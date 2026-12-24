//! City power: demand, supply, renewables, and what being powered unlocks.
//!
//! `city_power_demand`, `city_power_supply`, `city_renewable_power`,
//! `city_is_powered`, whether a project fully powers a city, the turn's
//! `process_power`, and the yields of powered buildings.
//!
//! Moved verbatim out of the main `impl Game` block in `game.rs`
//! (2026-11-05). Methods the rest of `game` calls are `pub(super)`; public
//! methods stay public; the code is otherwise unchanged.

use super::*;
use crate::shared_sort::SharedSort;

/// The Power one Terrestrial Laser Station draws from its city, for as long
/// as the city stands. Read off live Deity boards: every completion raised its
/// city's `power.required` by exactly 5 and the figure never came down
/// (civvis-t11-20261208T163606Z-cont1: Addis Ababa 24, 29, 34, 39, 44 over
/// four stations; Harar 8, 13, 18; civvis-20261119T105154Z: Lisbon 3, 8, 13,
/// 18 and Viseu 5, 10, 15, 20).
pub const TERRESTRIAL_LASER_POWER: f64 = 5.0;

/// The counter a city's Terrestrial Laser Stations are kept under, on its
/// builder's `counters`.
pub(crate) fn terrestrial_laser_key(city: u32) -> String {
    format!("terrestrial_laser:{city}")
}

/// One plant that burns fuel, on the turn its owner's cities are powered.
struct FuelPlant {
    /// Its row of the fuels.
    fuel: usize,
    at: Pos,
    /// Power from one unit of fuel here, its Governor's share included.
    power: f64,
    /// Cities within its reach that lack Power.
    reaches: usize,
    /// Power made here this turn that no city has taken.
    spare: f64,
}

impl Game {
    /// Every plant of `pid`'s that can burn one of `fuels`, city by city.
    fn fuel_plants(
        &self,
        pid: usize,
        cities: &[u32],
        fuels: &[(&str, &str, f64, f64, i32)],
    ) -> Vec<FuelPlant> {
        let mut plants = Vec::new();
        for id in cities {
            let source = &self.cities[id];
            for (fuel, (_, plant, power, _, _)) in fuels.iter().enumerate() {
                if !self.city_has_active_building_family(source, Name::new(plant)) {
                    continue;
                }
                let Some(at) = self
                    .city_active_district_family_position(source, crate::name!("industrial_zone"))
                else {
                    continue;
                };
                let bonus =
                    self.governor_effect(pid, *id, crate::name!("power_per_resource_bonus"));
                plants.push(FuelPlant {
                    fuel,
                    at,
                    power: power + bonus,
                    reaches: 0,
                    spare: 0.0,
                });
            }
        }
        plants
    }

    /// What a unit of fuel emits beside Standard speed. Online, where a build
    /// costs half, counts double: one coal reads 6.56 points on the host's
    /// climate screen, twice 4 Power at 820.
    pub(super) fn emissions_factor(&self) -> f64 {
        100.0 / f64::from(self.game_speed.cost_percent())
    }

    pub fn city_power_demand(&self, city: &City) -> f64 {
        city.buildings
            .iter()
            .filter(|building| {
                !city.pillaged_buildings.contains(*building)
                    && self.building_district_is_active(city, building)
            })
            .map(|building| self.rules.buildings[building].power)
            .sum::<f64>()
            + TERRESTRIAL_LASER_POWER * self.terrestrial_laser_stations_in(city) as f64
    }

    /// Whether this city's Terrestrial Laser Stations need more Power than it
    /// has outside an active project. On a mirrored board this is the host's
    /// own verdict (`host_laser_power_shortfalls`). On a native board the model
    /// decides. A native city running Industrial Zone Logistics is judged by
    /// the Power it would have without the project: its renewables plus the
    /// fuel its reachable plants could burn. The host judges it the same way,
    /// so the project is not dropped the turn after it starts.
    pub fn laser_power_shortfall(&self, city: u32) -> bool {
        if self.host_laser_power_shortfalls.contains(&city) {
            return true;
        }
        if !self.host_buildable.is_empty() {
            return false;
        }
        let Some(city) = self.cities.get(&city) else {
            return false;
        };
        if self.terrestrial_laser_stations_in(city) <= 0 {
            return false;
        }
        let supply = if self.city_project_fully_powers(city) {
            self.city_renewable_power(city) + self.reachable_fuel_power(city)
        } else {
            self.players[city.owner]
                .city_power
                .get(&city.id)
                .copied()
                .unwrap_or_else(|| self.city_renewable_power(city))
        };
        supply + 1e-9 < self.city_power_demand(city)
    }

    /// The Power this city's owner could burn for it from its stockpiles, at
    /// plants whose Industrial Zone lies within six tiles of it.
    fn reachable_fuel_power(&self, city: &City) -> f64 {
        ["uranium", "oil", "coal"]
            .into_iter()
            .filter_map(|resource| {
                let (plant, power, _, _) = self.fuel_resource_profile(resource)?;
                let reachable = self.cities.values().any(|source| {
                    source.owner == city.owner
                        && self.city_has_active_building_family(source, Name::new(plant))
                        && self
                            .city_active_district_family_position(
                                source,
                                crate::name!("industrial_zone"),
                            )
                            .is_some_and(|position| self.wdist(position, city.pos) <= 6)
                });
                reachable.then(|| {
                    self.strategic_stockpile(city.owner, Name::new(resource))
                        .floor()
                        .max(0.0)
                        * power
                })
            })
            .sum()
    }

    /// Terrestrial Laser Stations this city has completed for its owner.
    /// Zero without a map lookup for an empire that has built none.
    pub fn terrestrial_laser_stations_in(&self, city: &City) -> i64 {
        let counters = &self.players[city.owner].counters;
        if counters
            .get("project:terrestrial_laser_station")
            .is_none_or(|built| *built <= 0)
        {
            return 0;
        }
        counters
            .get(&terrestrial_laser_key(city.id))
            .copied()
            .unwrap_or(0)
            .max(0)
    }

    pub(super) fn city_renewable_power(&self, city: &City) -> f64 {
        let mut renewable = city
            .buildings
            .iter()
            .filter(|building| {
                !city.pillaged_buildings.contains(*building)
                    && self.building_district_is_active(city, building)
            })
            .map(|building| {
                self.rules.buildings[building]
                    .effects
                    .get("renewable_power_generated")
                    .copied()
                    .unwrap_or(0.0)
            })
            .sum::<f64>();
        // Cardiff: `ADJUST_FREE_POWER` 2 for its Suzerain, one row each for the
        // Lighthouse, the Shipyard and the Seaport. The buildings are counted
        // first: they read this city alone, where
        // `grants_city_state_unique_bonus` scans every player.
        let harbor_buildings = [
            crate::name!("lighthouse"),
            crate::name!("shipyard"),
            crate::name!("seaport"),
        ]
        .into_iter()
        .filter(|building| self.city_has_active_building_family(city, *building))
        .count();
        if harbor_buildings > 0 && self.grants_city_state_unique_bonus(city.owner, "Cardiff") {
            renewable += 2.0 * harbor_buildings as f64;
        }
        for position in &city.owned_tiles {
            let tile = &self.map.tiles[position];
            if tile.pillaged {
                continue;
            }
            if let Some(improvement) = &tile.improvement {
                renewable += self.rules.improvements[improvement]
                    .effects
                    .get("power")
                    .copied()
                    .unwrap_or(0.0);
                if matches!(
                    improvement.as_str(),
                    "wind_farm" | "solar_farm" | "offshore_wind_farm" | "geothermal_plant"
                ) {
                    renewable += self.governor_effect(
                        city.owner,
                        city.id,
                        crate::name!("renewable_power_bonus"),
                    );
                }
            }
        }
        if self.city_has_district_family(city, crate::name!("spaceport")) {
            renewable += self.policy_effect(city.owner, crate::name!("spaceport_power"));
        }
        if self.city_has_active_building_family(city, crate::name!("hydroelectric_dam")) {
            renewable +=
                self.governor_effect(city.owner, city.id, crate::name!("renewable_power_bonus"));
        }
        renewable *= 1.0
            + self.empire_wonder_effect(city.owner, crate::name!("renewable_power_pct")) / 100.0;
        renewable + self.gov_effects(city.owner).power_per_city
    }

    pub fn city_power_supply(&self, city: &City) -> f64 {
        // Industrial Zone Logistics (and any future project with the same
        // ruleset flag) fully powers its city while it is running.  The turn
        // processor records that in `city_power`, but mirror and planning
        // queries can run before `process_power` has populated that cache.
        // Keep the direct query on the same truth as turn processing.
        if self.city_project_fully_powers(city) {
            return self.city_power_demand(city);
        }
        self.players[city.owner]
            .city_power
            .get(&city.id)
            .copied()
            .unwrap_or_else(|| self.city_renewable_power(city))
    }

    pub fn city_is_powered(&self, city: &City) -> bool {
        crate::game::remembered(&self.query_memo.powered, city.id, || {
            self.city_is_powered_uncached(city)
        })
    }

    pub(super) fn city_is_powered_uncached(&self, city: &City) -> bool {
        let demand = self.city_power_demand(city);
        demand <= 0.0 || self.city_power_supply(city) + 1e-9 >= demand
    }

    /// Whether an active project provides full Power independently of the
    /// empire's fuel and renewable allocation.  This is shared by the turn
    /// processor and read-only yield queries so a project cannot be powered in
    /// one path and unpowered in the other.
    fn city_project_fully_powers(&self, city: &City) -> bool {
        let Some(Item::Project { project }) = city.queue.first() else {
            return false;
        };
        let Some(spec) = self.rules.projects.get(project) else {
            return false;
        };
        spec.full_power_while_active && self.project_has_active_district(city, spec)
    }

    /// Allocate renewable Power first, then burn the most efficient reachable
    /// fuel. Equal-efficiency fuels follow the Civilopedia tie breakers:
    /// largest stockpile, highest income, then most advanced resource.
    ///
    /// Fuel burns in whole units at one plant, and the Power a unit makes over
    /// what its city lacks goes to any other city that plant reaches. Two
    /// cities lacking 2 Power each burn 1 coal beside one plant and 2 beside
    /// two plants six tiles from everything else (civvis-t12-20261222T180605Z
    /// t145). Over 313 logged pairs of turns that gave the host's burn on 261,
    /// rounding once for the whole empire on 253, and city by city on 60.
    /// `docs/FIDELITY.md`, "What burning fuel emits", has the rest.
    pub(super) fn process_power(&mut self, pid: usize) {
        self.players[pid].city_power.clear();
        self.players[pid].power_fuel_consumed.clear();
        if self.players[pid].is_barbarian {
            return;
        }

        let fuel_specs: Vec<(&str, &str, f64, f64, i32)> = ["uranium", "oil", "coal"]
            .into_iter()
            .filter_map(|resource| {
                self.fuel_resource_profile(resource)
                    .map(|(plant, power, co2, priority)| (resource, plant, power, co2, priority))
            })
            .collect();
        let city_ids = self.player_city_ids(pid);
        let mut plants = self.fuel_plants(pid, &city_ids, &fuel_specs);

        // What every city still lacks, and the plants that reach it.
        let mut short: Vec<(u32, f64, Vec<usize>)> = Vec::new();
        for city_id in city_ids {
            let city = &self.cities[&city_id];
            let demand = self.city_power_demand(city);
            let supply = self.city_renewable_power(city);
            if self.city_project_fully_powers(city) {
                self.players[pid]
                    .city_power
                    .insert(city_id, supply.max(demand));
                continue;
            }
            let lacking = (demand - supply).max(0.0);
            if lacking > f64::EPSILON {
                let reach: Vec<usize> = (0..plants.len())
                    .filter(|&plant| self.wdist_capped(plants[plant].at, city.pos, 6) <= 6)
                    .collect();
                if !reach.is_empty() {
                    for &plant in &reach {
                        plants[plant].reaches += 1;
                    }
                    short.push((city_id, lacking, reach));
                }
            }
            self.players[pid].city_power.insert(city_id, supply);
        }
        // A city with one plant in reach has no choice, so it goes first and
        // the others find what it leaves over.
        short.sort_by_key_shared(|(_, _, reach)| reach.len());

        // Units of each fuel burnt this turn, beside `fuel_specs`.
        let mut burnt = vec![0.0; fuel_specs.len()];
        for (city_id, lacking, reach) in short {
            let mut remaining = lacking;
            let mut by_spare = reach.clone();
            by_spare.sort_by_shared(|&a, &b| plants[a].spare.total_cmp(&plants[b].spare));
            for plant in by_spare {
                let taken = plants[plant].spare.min(remaining);
                plants[plant].spare -= taken;
                remaining -= taken;
            }
            // The plant each fuel would burn in: the most Power from a unit,
            // then the one that reaches the most cities.
            let mut candidates: Vec<usize> = (0..fuel_specs.len())
                .filter_map(|fuel| {
                    reach
                        .iter()
                        .copied()
                        .filter(|&plant| plants[plant].fuel == fuel)
                        .reduce(|best, plant| {
                            let (one, other) = (&plants[best], &plants[plant]);
                            let better = other
                                .power
                                .total_cmp(&one.power)
                                .then(other.reaches.cmp(&one.reaches));
                            if better.is_gt() {
                                plant
                            } else {
                                best
                            }
                        })
                })
                .collect();
            candidates.sort_by_shared(|&a, &b| {
                let (one, other) = (&fuel_specs[plants[a].fuel], &fuel_specs[plants[b].fuel]);
                plants[b]
                    .power
                    .total_cmp(&plants[a].power)
                    .then_with(|| {
                        self.strategic_stockpile(pid, Name::new(other.0))
                            .total_cmp(&self.strategic_stockpile(pid, Name::new(one.0)))
                    })
                    .then_with(|| {
                        self.strategic_resource_rate(pid, other.0)
                            .total_cmp(&self.strategic_resource_rate(pid, one.0))
                    })
                    .then_with(|| other.4.cmp(&one.4))
            });
            for plant in candidates {
                if remaining <= f64::EPSILON {
                    break;
                }
                let FuelPlant { fuel, power, .. } = plants[plant];
                let stock = self.strategic_stockpile(pid, Name::new(fuel_specs[fuel].0));
                // 1e-9 keeps a float sum from asking for one unit more.
                let units = (remaining / power - 1e-9)
                    .ceil()
                    .min(stock.floor() - burnt[fuel])
                    .max(0.0);
                burnt[fuel] += units;
                let generated = units * power;
                let taken = generated.min(remaining);
                plants[plant].spare += generated - taken;
                remaining -= taken;
            }
            *self.players[pid].city_power.entry(city_id).or_insert(0.0) += lacking - remaining;
        }

        let emissions = self.emissions_factor();
        let mut emitted = 0.0;
        let mut total_consumed = 0.0;
        for (&consumed, (resource, _, power, co2_per_power, _)) in burnt.iter().zip(&fuel_specs) {
            if consumed <= 0.0 {
                continue;
            }
            let stock = self.strategic_stockpile(pid, Name::new(resource));
            self.players[pid]
                .strategic_resources
                .insert(Name::new(resource), stock - consumed);
            *self.players[pid]
                .power_fuel_consumed
                .entry(resource.to_string())
                .or_insert(0.0) += consumed;
            total_consumed += consumed;
            emitted += consumed * power * co2_per_power * emissions;
        }

        self.players[pid].co2_emissions += emitted;
        let first_for_civ = self.players[pid]
            .counters
            .get("first_resource_power")
            .copied()
            .unwrap_or(0)
            == 0;
        if total_consumed > 0.0 && first_for_civ {
            let first_in_world = !self.players.iter().any(|player| {
                player
                    .counters
                    .get("first_resource_power")
                    .copied()
                    .unwrap_or(0)
                    > 0
            });
            self.players[pid]
                .counters
                .insert("first_resource_power".to_string(), 1);
            self.add_historic_moment(
                pid,
                if first_in_world {
                    "MOMENT_CITY_POWER_GENERATED_FROM_RESOURCE_FIRST_IN_WORLD"
                } else {
                    "MOMENT_CITY_POWER_GENERATED_FROM_RESOURCE_FIRST"
                },
            );
        }
    }

    pub(super) fn add_powered_building_yields(
        spec: &crate::rules::BuildingSpec,
        yields: &mut Yields,
    ) {
        yields.food += spec.effects.get("powered_food").copied().unwrap_or(0.0);
        yields.production += spec
            .effects
            .get("powered_production")
            .copied()
            .unwrap_or(0.0);
        yields.gold += spec.effects.get("powered_gold").copied().unwrap_or(0.0);
        yields.science += spec.effects.get("powered_science").copied().unwrap_or(0.0);
        yields.culture += spec.effects.get("powered_culture").copied().unwrap_or(0.0);
        yields.faith += spec.effects.get("powered_faith").copied().unwrap_or(0.0);
    }
}
