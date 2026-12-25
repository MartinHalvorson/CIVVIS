//! Nuclear accidents: how likely each of the three is and what one does.
//!
//! The numbers are the shipped `RandomEvents`, `RandomEvent_Frequencies` and
//! `RandomEvent_Damages` rows of `RANDOM_EVENT_NUCLEAR_ACCIDENT_MINOR`,
//! `_MAJOR` and `_CATASTROPHIC`. How the game uses them was read from its own
//! library: see `docs/FIDELITY.md`, "Nuclear accidents".

use super::*;

/// One severity's shipped rows.
struct Accident {
    /// `MinTurnAtRisk`: the reactor age from which it can happen, at Standard
    /// speed. It scales with the speed as costs do.
    min_age: u32,
    /// `RADIATION_LEAKED.FalloutDuration`, in turns at every game speed.
    fallout: u32,
    /// `POPULATION_LOSS`: the plant's city loses a citizen.
    citizen_killed: f64,
    /// What the plant's own tile suffers. `Hexes` is 0, so no other does.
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
            citizen_killed: 0.0,
            tile: DisasterDamage {
                improvement_pillaged: 0.1,
                building_pillaged: 0.2,
                ..DisasterDamage::default()
            },
        },
        Accident {
            min_age: 20,
            fallout: 10,
            citizen_killed: 0.0,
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
            citizen_killed: 0.8,
            tile: DisasterDamage {
                improvement_pillaged: 1.0,
                district_pillaged: 1.0,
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
    /// Whether this city has a Nuclear Power Plant, pillaged or not.
    fn has_reactor(city: &City) -> bool {
        let plant = crate::name!("nuclear_power_plant");
        city.buildings.contains(&plant)
    }

    /// How often a game each severity would strike this city's plant at its
    /// present age: a slice of the disaster wheel. In the wheel's tenths it is
    /// the plant's age, times `OccurrencesPerGame`, less the severity's
    /// `MinTurnAtRisk`. A pillaged plant has no accidents.
    fn reactor_accidents_per_game(&self, city: &City) -> [f64; 3] {
        let plant = crate::name!("nuclear_power_plant");
        if !Self::has_reactor(city) || city.pillaged_buildings.contains(&plant) {
            return [0.0; 3];
        }
        let age = f64::from(city.reactor_age);
        let often = ACCIDENTS_PER_GAME[self.disaster_intensity() as usize];
        accidents().map(|accident| {
            let safe = self.game_speed.scale(f64::from(accident.min_age)).floor();
            if age < safe {
                return 0.0;
            }
            (age * often - safe).floor() / 10.0
        })
    }

    /// The slices of the disaster wheel that belong to nuclear plants.
    pub(super) fn reactor_slices(&self) -> Vec<DisasterSlice> {
        let mut slices = Vec::new();
        for (id, city) in self.cities.iter() {
            for (tier, per_game) in self.reactor_accidents_per_game(city).iter().enumerate() {
                if *per_game > 0.0 {
                    slices.push(DisasterSlice {
                        class: crate::name!("nuclear_accident"),
                        severity: tier as u8 + 1,
                        place: None,
                        plant: Some(*id),
                        per_game: *per_game,
                    });
                }
            }
        }
        slices
    }

    /// The chance that this city's Nuclear Power Plant has an accident of any
    /// severity this turn. Recommissioning takes the age, and so the risk,
    /// back to 0.
    pub fn reactor_accident_risk(&self, city_id: u32) -> f64 {
        let Some(city) = self.cities.get(&city_id) else {
            return 0.0;
        };
        let risk = self.reactor_accidents_per_game(city).iter().sum::<f64>();
        if risk <= 0.0 || self.max_turns == 0 {
            return 0.0;
        }
        risk / self.wheel_rim(&self.disaster_wheel())
    }

    /// Every reactor is a turn older, a pillaged one too.
    pub(super) fn age_reactors(&mut self) {
        let reactors: Vec<u32> = self
            .cities
            .iter()
            .filter(|(_, city)| Self::has_reactor(city))
            .map(|(id, _)| *id)
            .collect();
        for city_id in reactors {
            self.cities.get_mut(&city_id).unwrap().reactor_age += 1;
        }
    }

    /// The Recommission Reactor project: the reactor is new again, and
    /// repaired if it was pillaged.
    pub(in crate::game) fn recommission_reactor(&mut self, city_id: u32) {
        let city = self.cities.get_mut(&city_id).unwrap();
        city.reactor_age = 0;
        city.pillaged_buildings
            .remove(&crate::name!("nuclear_power_plant"));
    }

    /// One of Gathering Storm's three nuclear accidents at this city's plant:
    /// the plant is pillaged, its tile is contaminated and suffers what the
    /// severity's rows roll, and a meltdown may cost the city a citizen.
    pub fn resolve_reactor_accident(&mut self, city_id: u32, severity: u8) {
        let Some(city) = self
            .cities
            .get(&city_id)
            .filter(|city| Self::has_reactor(city))
        else {
            return;
        };
        let severity = severity.clamp(1, 3);
        let [minor, major, meltdown] = accidents();
        let accident = match severity {
            1 => minor,
            2 => major,
            _ => meltdown,
        };
        let owner = city.owner;
        let position = self
            .city_district_family_position(city, crate::name!("industrial_zone"))
            .unwrap_or(city.pos);
        let city = self.cities.get_mut(&city_id).unwrap();
        city.pillaged_buildings
            .insert(crate::name!("nuclear_power_plant"));
        let mut rng = self.disaster_rng("reactor_accident", u64::from(city_id));
        if let Some(tile) = self.map.tiles.get_mut(&position) {
            let clears = self.turn.saturating_add(accident.fallout);
            tile.fallout_until = tile.fallout_until.max(clears);
        }
        let mut rows = accident.tile;
        if self.disaster_immune(position, None) {
            // Reinforced Materials: units and citizens are not spared.
            rows.improvement_pillaged = 0.0;
            rows.district_pillaged = 0.0;
            rows.building_pillaged = 0.0;
        }
        self.strike_tile_by_rows(position, rows, &mut rng);
        self.leave_contaminated_work(&[position]);
        if rng.chance(accident.citizen_killed) {
            let city = self.cities.get_mut(&city_id).unwrap();
            city.pop = (city.pop - 1).max(1);
        }
        *self.players[owner]
            .counters
            .entry(format!("reactor_accident:{severity}"))
            .or_insert(0) += 1;
    }
}

#[cfg(test)]
mod tests;
