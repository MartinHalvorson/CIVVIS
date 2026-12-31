//! City power: demand, supply, renewables, and what being powered unlocks.
//!
//! `city_power_demand`, `city_power_supply`, `city_renewable_power`,
//! `city_is_powered`, whether a project fully powers a city, the turn's
//! `process_power`, and the yields of powered buildings.
//!
//! Moved verbatim out of the main `impl Game` block in `game.rs`
//! (2026-11-05). Methods the rest of `game` calls are `pub(super)`; public
//! methods stay public; the code is otherwise unchanged.

use super::emissions::Burner;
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

/// The same for its Lagrange Laser Stations.
pub(crate) fn lagrange_laser_key(city: u32) -> String {
    format!("lagrange_laser:{city}")
}

/// Lagrange Laser Stations a player has built in cities that are no longer theirs, or not
/// without a break, on that player's `counters`.
const LAGRANGE_LASERS_LOST: &str = "lagrange_lasers_lost";

/// The counter that names the city a player's Exoplanet Expedition left from,
/// on that player's `counters`. See `Game::expedition_light_year`.
pub(crate) const EXPEDITION_CITY: &str = "expedition_city";

/// One plant that burns fuel, on the turn its owner's cities are powered.
struct FuelPlant {
    city: u32,
    /// Its row of the fuels.
    fuel: usize,
    at: Pos,
    /// How far it sends Power, in tiles from its district to a city's centre.
    reach: i32,
}

/// One city short of Power, on the turn its owner's plants burn fuel.
struct ShortCity {
    id: u32,
    at: Pos,
    /// Power it still needs.
    lacking: f64,
    /// What Magnus adds to each unit of fuel burnt for it.
    bonus: f64,
}

/// A fuel, its plant, the Power of a unit, its CO2 per Power, its priority.
type FuelSpec = (&'static str, &'static str, f64, f64, i32);

impl Game {
    fn fuel_specs(&self) -> Vec<FuelSpec> {
        ["uranium", "oil", "coal"]
            .into_iter()
            .filter_map(|resource| {
                self.fuel_resource_profile(resource)
                    .map(|(plant, power, co2, priority)| (resource, plant, power, co2, priority))
            })
            .collect()
    }

    /// Every plant of `pid`'s that can burn one of `fuels`, city by city. A
    /// plant is one of its district's regional buildings, so Mexico City and
    /// Tesla each carry its Power three tiles farther.
    fn fuel_plants(&self, pid: usize, fuels: &[FuelSpec]) -> Vec<FuelPlant> {
        self.regional_slots(pid)
            .iter()
            .filter_map(|slot| {
                let family = self.rules.buildings[&slot.building]
                    .replaces
                    .unwrap_or(slot.building);
                let fuel = fuels.iter().position(|spec| family == spec.1)?;
                Some(FuelPlant {
                    city: slot.source,
                    fuel,
                    at: slot.origin,
                    reach: slot.range,
                })
            })
            .collect()
    }

    /// The Power a city's buildings ask for. Only a major civilization's city
    /// asks for any (`329a3c`): a city-state's and a Free City's have none, so
    /// they burn no fuel and their buildings pay as powered ones.
    pub fn city_power_demand(&self, city: &City) -> f64 {
        if !self.players[city.owner].is_major() {
            return 0.0;
        }
        // Most buildings ask for none, so what they ask is read before their state.
        let asked = |building: &Name| {
            let power = self
                .rules
                .buildings
                .get(building)
                .map_or(0.0, |it| it.power);
            let stands = power != 0.0
                && !city.pillaged_buildings.contains(building)
                && self.building_district_is_active(city, building);
            if stands {
                power
            } else {
                0.0
            }
        };
        city.buildings.iter().map(asked).sum::<f64>()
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
    /// the plants that reach it.
    pub(super) fn reachable_fuel_power(&self, city: &City) -> f64 {
        let fuels = self.fuel_specs();
        let plants = self.fuel_plants(city.owner, &fuels);
        let bonus = self.governor_effect(
            city.owner,
            city.id,
            crate::name!("power_per_resource_bonus"),
        );
        fuels
            .iter()
            .enumerate()
            .filter(|(fuel, _)| {
                plants.iter().any(|plant| {
                    plant.fuel == *fuel && self.wdist(plant.at, city.pos) <= plant.reach
                })
            })
            .map(|(_, (resource, _, power, _, _))| {
                self.strategic_stockpile(city.owner, Name::new(resource))
                    .floor()
                    .max(0.0)
                    * (power + bonus)
            })
            .sum()
    }

    /// Units of `resource` a turn that `pid`'s plants would burn to light every
    /// city they reach.
    pub(super) fn plant_fuel_wanted(&self, pid: usize, resource: Name) -> f64 {
        let fuels = self.fuel_specs();
        let Some(fuel) = fuels.iter().position(|spec| spec.0 == resource.as_str()) else {
            return 0.0;
        };
        let plants = self.fuel_plants(pid, &fuels);
        let burns = |city: &City| {
            plants
                .iter()
                .any(|plant| plant.fuel == fuel && self.wdist(plant.at, city.pos) <= plant.reach)
        };
        if plants.iter().all(|plant| plant.fuel != fuel) {
            return 0.0;
        }
        self.player_city_ids(pid)
            .into_iter()
            .map(|city| &self.cities[&city])
            .filter(|city| burns(city))
            .map(|city| (self.city_plant_power_need(city) / fuels[fuel].2).ceil())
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

    /// The Lagrange Laser Stations that push `pid`'s ship.
    pub(super) fn lagrange_laser_stations(&self, pid: usize) -> i64 {
        let count = |key: &str| self.players[pid].counters.get(key).copied().unwrap_or(0);
        let standing = count("project:lagrange_laser_station") - count(LAGRANGE_LASERS_LOST);
        if standing <= 0 {
            return 0;
        }
        let grounded: i64 = self
            .cities
            .values()
            .filter(|city| city.owner == pid && !self.pad_counts(city))
            .map(|city| count(&lagrange_laser_key(city.id)))
            .sum();
        (standing - grounded).max(0)
    }

    /// Whether what `city` finished for the expedition counts this turn. BBG asks for a
    /// Spaceport in the city, for the launch and for both kinds of laser station
    /// (`BBG_CITY_HAS_DISTRICT_SPACEPORT`, `xp2__gathering_storm.sql`, since 2025-07-07),
    /// and a pillaged one does not count: in rhai5-ffa-20261231T135110Z the Spaceport of
    /// Stirling was pillaged on turn 157 and that of Rome on turn 163, both cities still
    /// ours, and the ships launched there stood still from those turns on.
    pub(super) fn pad_counts(&self, city: &City) -> bool {
        !self.base_ruleset.uses_bbg()
            || city.districts.0.iter().any(|(district, positions)| {
                self.district_family(*district) == crate::name!("spaceport")
                    && positions
                        .iter()
                        .any(|pos| self.map.tiles.get(pos).is_some_and(|tile| !tile.pillaged))
            })
    }

    /// `cid` has a new owner, and so is a new city to the game. Every project's effects are
    /// fixed to the city that finished it (`d9ae20`), so what its laser stations and the
    /// launch of the Expedition gave is gone, for good.
    pub(super) fn ground_the_ship_of(&mut self, cid: u32) {
        let (terrestrial, lagrange) = (terrestrial_laser_key(cid), lagrange_laser_key(cid));
        for player in self.players.iter_mut() {
            player.counters.remove(&terrestrial);
            if let Some(built) = player.counters.remove(&lagrange) {
                *player
                    .counters
                    .entry(LAGRANGE_LASERS_LOST.to_string())
                    .or_insert(0) += built;
            }
            if let Some(launched_from) = player.counters.get_mut(EXPEDITION_CITY) {
                if *launched_from == i64::from(cid) {
                    *launched_from = -1;
                }
            }
        }
    }

    /// Power from the improvement itself, before the Governor or Biosphère.
    /// Both the grid and the Tourism lens need the same research upgrades.
    pub(super) fn improvement_power(&self, pid: usize, improvement: Name) -> f64 {
        let effects = &self.rules.improvements[improvement].effects;
        let mut power = effects.get("power").copied().unwrap_or(0.0);
        if improvement == crate::name!("geothermal_plant")
            && self.players[pid]
                .techs
                .contains(&crate::name!("synthetic_materials"))
        {
            power += effects
                .get("power_after_synthetic_materials")
                .copied()
                .unwrap_or(0.);
        }
        power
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
                renewable += self.improvement_power(city.owner, *improvement);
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
        if self.city_has_active_district_family(city, crate::name!("spaceport")) {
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

    /// The Power `city` needs from plants, whether it gets it now or not: all
    /// that its renewables leave short, and none while a project powers it.
    pub(crate) fn city_plant_power_need(&self, city: &City) -> f64 {
        if self.city_project_fully_powers(city) {
            return 0.0;
        }
        (self.city_power_demand(city) - self.city_renewable_power(city)).max(0.0)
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
        self.memo
            .powered
            .remembered(city.id, || self.city_is_powered_uncached(city))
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
    /// Fuel burns in whole units. Plants burn in the order of their cities.
    /// Each serves its own city first and then the others it reaches, in city
    /// order, and what its last unit makes over goes to the next of them. A
    /// unit burnt for Magnus's own city makes one Power more, whichever plant
    /// burns it. On the 174 logged turns of 2026-12-22 that ran short of coal
    /// this gives every city what the host gave it on 173.
    /// `docs/FIDELITY.md`, "Who gets the Power when fuel is short", has the rest.
    pub(super) fn process_power(&mut self, pid: usize) {
        self.players[pid].city_power.clear();
        self.players[pid].power_fuel_consumed.clear();
        if self.players[pid].is_barbarian {
            return;
        }

        let mut short: Vec<ShortCity> = Vec::new();
        for id in self.player_city_ids(pid) {
            let city = &self.cities[&id];
            let demand = self.city_power_demand(city);
            let supply = self.city_renewable_power(city);
            if self.city_project_fully_powers(city) {
                self.players[pid].city_power.insert(id, supply.max(demand));
                continue;
            }
            let lacking = (demand - supply).max(0.0);
            if lacking > f64::EPSILON {
                short.push(ShortCity {
                    id,
                    at: city.pos,
                    lacking,
                    bonus: self.governor_effect(pid, id, crate::name!("power_per_resource_bonus")),
                });
            }
            self.players[pid].city_power.insert(id, supply);
        }
        if short.is_empty() {
            return;
        }

        let fuel_specs = self.fuel_specs();
        // The fuel to burn first: the most Power from a unit, then the largest
        // stockpile, the largest income and the later technology.
        let mut preferred: Vec<usize> = (0..fuel_specs.len()).collect();
        preferred.sort_by_shared(|&a, &b| {
            let (one, other) = (&fuel_specs[a], &fuel_specs[b]);
            other
                .2
                .total_cmp(&one.2)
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
        let plants = self.fuel_plants(pid, &fuel_specs);

        // Units of each fuel burnt this turn, beside `fuel_specs`.
        let mut burnt = vec![0.0; fuel_specs.len()];
        for fuel in preferred {
            let (resource, _, power, _, _) = fuel_specs[fuel];
            let stock = self.strategic_stockpile(pid, Name::new(resource)).floor();
            for plant in plants.iter().filter(|plant| plant.fuel == fuel) {
                let own = short.iter().position(|city| city.id == plant.city);
                let others = (0..short.len()).filter(|&city| Some(city) != own);
                let mut spare = 0.0;
                for index in own.into_iter().chain(others) {
                    let city = &mut short[index];
                    if city.lacking <= f64::EPSILON
                        || self.wdist_capped(plant.at, city.at, plant.reach) > plant.reach
                    {
                        continue;
                    }
                    let shared = city.lacking.min(spare);
                    spare -= shared;
                    // 1e-9 keeps a float sum from asking for one unit more.
                    let units = ((city.lacking - shared) / (power + city.bonus) - 1e-9)
                        .ceil()
                        .min(stock - burnt[fuel])
                        .max(0.0);
                    burnt[fuel] += units;
                    let made = units * (power + city.bonus);
                    let taken = made.min(city.lacking - shared);
                    spare += made - taken;
                    city.lacking -= shared + taken;
                    *self.players[pid].city_power.entry(city.id).or_insert(0.0) += shared + taken;
                }
            }
        }

        let mut total_consumed = 0.0;
        for (&consumed, (resource, ..)) in burnt.iter().zip(&fuel_specs) {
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
            self.give_off_carbon(pid, Name::new(resource), consumed, Burner::Plant);
        }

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
