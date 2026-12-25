//! Nuclear accidents: how likely each of the three is, what one does, and the
//! turn's `process_reactors`.
//!
//! The numbers are the shipped `RandomEvents`, `RandomEvent_Frequencies` and
//! `RandomEvent_Damages` rows of `RANDOM_EVENT_NUCLEAR_ACCIDENT_MINOR`,
//! `_MAJOR` and `_CATASTROPHIC`. How far an accident reaches is not in them
//! (`Hexes` is 0 on all three, as on floods and eruptions, whose reach the
//! game's own code decides), so [`Accident::radius`] is ours.

use super::*;

/// One severity's shipped rows.
struct Accident {
    /// `MinTurnAtRisk`: the reactor age from which it can happen, at Standard
    /// speed. It scales with the speed as costs do.
    min_age: u32,
    /// `RADIATION_LEAKED.FalloutDuration`, in turns at every game speed.
    fallout: u32,
    /// Tiles around the plant's district it reaches. Not a shipped number.
    radius: i32,
    /// `BUILDING_DESTROYED`, on the plant's own district.
    building_destroyed: f64,
    /// `POPULATION_LOSS`: the plant's city loses a citizen.
    citizen_killed: f64,
    /// `CITY_GARRISON`: the chance, then the least and most HP.
    city_garrison: [f64; 3],
    tile: DisasterDamage,
}

/// `RandomEvent_Frequencies.OccurrencesPerGame`, the same for all three
/// severities: 2 at the lowest setting (`REALISM_SETTING_MINIMAL`), else 1.
const ACCIDENTS_PER_GAME: [f64; 5] = [2.0, 1.0, 1.0, 1.0, 1.0];

/// Radioactive Steam Venting, Major Radiation Leak and Nuclear Meltdown.
fn accidents() -> [Accident; 3] {
    [
        Accident {
            min_age: 10,
            fallout: 2,
            radius: 0,
            building_destroyed: 0.0,
            citizen_killed: 0.0,
            city_garrison: [0.0, 0.0, 0.0],
            tile: DisasterDamage {
                improvement_pillaged: 0.1,
                building_pillaged: 0.2,
                ..DisasterDamage::default()
            },
        },
        Accident {
            min_age: 20,
            fallout: 10,
            radius: 1,
            building_destroyed: 0.0,
            citizen_killed: 0.0,
            city_garrison: [0.5, 20.0, 50.0],
            tile: DisasterDamage {
                improvement_pillaged: 0.4,
                district_pillaged: 0.5,
                building_pillaged: 1.0,
                civilian_killed: 0.5,
                land_units: [0.5, 20.0, 50.0],
                naval_units: [0.5, 20.0, 50.0],
                ..DisasterDamage::default()
            },
        },
        Accident {
            min_age: 30,
            fallout: 20,
            radius: 2,
            building_destroyed: 1.0,
            citizen_killed: 0.8,
            city_garrison: [1.0, 20.0, 50.0],
            tile: DisasterDamage {
                improvement_pillaged: 1.0,
                district_pillaged: 1.0,
                // `BUILDING_DESTROYED` takes the plant's own district; what
                // stands on the other tiles it reaches is pillaged.
                building_pillaged: 1.0,
                civilian_killed: 1.0,
                land_units: [1.0, 20.0, 50.0],
                naval_units: [1.0, 20.0, 50.0],
                ..DisasterDamage::default()
            },
        },
    ]
}

impl Game {
    /// Each severity's chance this turn for a plant of this age: nothing before
    /// its `MinTurnAtRisk`, then its count per game over the game's turns, as
    /// every other disaster is rolled. So the risk goes up a step at 10, 20 and
    /// 30 turns (5, 10 and 15 at Online), as `GetReactorAccidentThreshold` counts them on the shipped
    /// tooltip of the Recommission project.
    fn reactor_accident_chances(&self, age: u32) -> [f64; 3] {
        if self.max_turns == 0 {
            return [0.0; 3];
        }
        let each =
            ACCIDENTS_PER_GAME[self.disaster_intensity() as usize] / f64::from(self.max_turns);
        accidents().map(|accident| {
            if age >= self.game_speed.scale(f64::from(accident.min_age)) as u32 {
                each
            } else {
                0.0
            }
        })
    }

    /// Per-turn accident probability for an active Nuclear Power Plant, of any
    /// severity. Recommissioning takes the age, and so the risk, back to 0.
    pub fn reactor_accident_risk(&self, city_id: u32) -> f64 {
        let Some(city) = self.cities.get(&city_id) else {
            return 0.0;
        };
        if self.city_building_effect(city, crate::name!("reactor_accident_risk")) <= 0.0 {
            return 0.0;
        }
        1.0 - self
            .reactor_accident_chances(city.reactor_age)
            .iter()
            .map(|chance| 1.0 - chance)
            .product::<f64>()
    }

    /// Resolve one of Gathering Storm's three reactor-accident severities: the
    /// fallout, the damage its rows roll on every tile it reaches, and what the
    /// plant's city loses.
    pub fn resolve_reactor_accident(&mut self, city_id: u32, severity: u8) {
        let Some(city) = self.cities.get(&city_id) else {
            return;
        };
        if !city
            .buildings
            .iter()
            .any(|building| building == "nuclear_power_plant")
        {
            return;
        }
        let severity = severity.clamp(1, 3);
        let [minor, major, meltdown] = accidents();
        let accident = match severity {
            1 => minor,
            2 => major,
            _ => meltdown,
        };
        let owner = city.owner;
        let center = self
            .city_district_family_position(city, crate::name!("industrial_zone"))
            .unwrap_or(city.pos);
        let mut rng = self.disaster_rng("reactor_accident", u64::from(city_id));
        let ground = self.wdisk(center, accident.radius);
        for position in ground.iter().copied() {
            if let Some(tile) = self.map.tiles.get_mut(&position) {
                tile.fallout_until = tile
                    .fallout_until
                    .max(self.turn.saturating_add(accident.fallout));
            }
            self.strike_tile_by_rows(position, accident.tile, &mut rng);
            if let Some(struck) = self.city_at(position) {
                let [chance, least, most] = accident.city_garrison;
                if chance > 0.0 && rng.chance(chance) {
                    let wound = rng.randint(least as i32, most as i32);
                    let city = self.cities.get_mut(&struck).unwrap();
                    city.hp = (city.hp - wound).max(0);
                }
            }
        }
        self.leave_contaminated_work(&ground);
        if rng.chance(accident.building_destroyed) {
            self.destroy_reactor_district_buildings(city_id);
        }
        if rng.chance(accident.citizen_killed) {
            let city = self.cities.get_mut(&city_id).unwrap();
            city.pop = (city.pop - 1).max(1);
        }
        *self.players[owner]
            .counters
            .entry(format!("reactor_accident:{severity}"))
            .or_insert(0) += 1;
    }

    /// A meltdown leaves nothing standing in the plant's district.
    fn destroy_reactor_district_buildings(&mut self, city_id: u32) {
        let zone = crate::name!("industrial_zone");
        let rules = self.rules.clone();
        let city = self.cities.get_mut(&city_id).unwrap();
        let stands = |building: &Name| {
            let spec = &rules.buildings[building];
            spec.district != Some(zone) || spec.wonder
        };
        city.buildings.retain(stands);
        city.pillaged_buildings.retain(stands);
        city.building_eras.retain(|building, _| stands(building));
        city.reactor_age = 0;
    }

    pub(in crate::game) fn process_reactors(&mut self, pid: usize) {
        let reactors: Vec<u32> = self
            .player_city_ids(pid)
            .into_iter()
            .filter(|city_id| {
                self.city_building_effect(
                    &self.cities[city_id],
                    crate::name!("reactor_accident_risk"),
                ) > 0.0
            })
            .collect();
        for city_id in reactors {
            let city = self.cities.get_mut(&city_id).unwrap();
            city.reactor_age += 1;
            let age = city.reactor_age;
            let chances = self.reactor_accident_chances(age);
            // The worst that comes up is the one that happens.
            let struck = (1..=3u8).rev().find(|severity| {
                let chance = chances[usize::from(*severity) - 1];
                chance > 0.0 && self.rng.chance(chance)
            });
            if let Some(severity) = struck {
                self.resolve_reactor_accident(city_id, severity);
            }
        }
    }
}

#[cfg(test)]
mod tests;
