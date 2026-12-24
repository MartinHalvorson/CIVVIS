//! Disasters and climate: natural disasters, the damage they do, climate
//! change, and reactor accidents.
//!
//! Damage: `strike_disaster_tile`, `strike_storm`, `strike_tile_by_rows`,
//! `damage_disaster_tile` and `damage_tile_area`.
//!
//! Disasters as events: their intensity, rate and seeded rolls
//! (`disaster_rate`, `disaster_rng`, `roll_severity`), which tiles and
//! cities are immune or protected, eruptions, river floods, droughts and
//! storms (`trigger_*`, `resolve_*`, `advance_storms`), the population a
//! disaster takes, and the turn's `process_disasters`. Forest and jungle
//! fires roll here too and burn in `game/fires.rs`.
//!
//! Chaos Monkey: `disaster_frequency` multiplies every class's rate past the
//! lobby's five settings (`set_disaster_frequency`, `disaster_rate`), and
//! `chronicle.disasters` counts what struck and what each civilization lost
//! (`tally_disaster`, `tally_disaster_loss`).
//!
//! Climate: CO2 emissions and climate points, the climate phase
//! (`apply_climate_phase`, the live mirror's `mirror_set_climate_phase`),
//! coastal lowlands, barriers, flooding and submerging them, and the
//! turn's `process_climate`. Reactor accidents: the risk, an accident, and
//! the turn's `process_reactors`.
//!
//! The damage methods moved first; the rest moved verbatim out of the main
//! `impl Game` block in `game.rs` later the same day.
//!
//! Moved verbatim out of the main `impl Game` block in `game.rs`
//! (2026-11-05). Methods the rest of `game` calls are `pub(super)`; public
//! methods stay public; the code is otherwise unchanged.

use super::*;

/// The climate phase from which floods and storms leave no more fertility: the
/// fourth sea-level rise is the first whose `RandomEvents` row carries
/// `HaltsFloodFertility` and `HaltsStormFertility`.
const FERTILITY_ENDS_AT_PHASE: u8 = 4;

/// What keeps a flood from damaging a floodplain. See `Game::flood_shelter`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum FloodShelter {
    /// The wonder: the damage, half the fertility, and Faith for the tile.
    GreatBath,
    /// A Dam: the damage and half the fertility.
    Dam,
    /// Egypt's Iteru or Liang's Reinforced Materials: the damage alone.
    Unharmed,
}

impl Game {
    pub(super) fn damage_disaster_tile(&mut self, position: Pos, unit_damage: i32) {
        let stood = self.owners_of(&self.units_at(position));
        self.damage_tile_area(position, unit_damage, None);
        self.lost_among(stood);
    }

    /// One tile under one severity's `RandomEvent_Damages` rows, each rolled
    /// on its own: the improvement is destroyed or pillaged, the district
    /// pillaged, each building pillaged, each civilian drowned and each land
    /// unit or ship wounded, as the rows say.
    pub(super) fn strike_tile_by_rows(
        &mut self,
        position: Pos,
        rows: DisasterDamage,
        rng: &mut Rng,
    ) {
        let Some(tile) = self.map.get(position) else {
            return;
        };
        let (owner_city, district, improvement, was_pillaged) = (
            tile.owner_city,
            tile.district,
            tile.improvement.is_some(),
            tile.pillaged,
        );
        let lowland = if tile.coastal_lowland > 0 {
            rows.coastal_lowland_pillaged
        } else {
            0.0
        };
        // Asked before the improvement goes: a citizen leaves a pillaged Farm.
        let at_work = if rows.citizen_killed > 0.0 {
            self.citizen_at_work(position)
        } else {
            None
        };
        let mut struck = false;
        if improvement && rng.chance(rows.improvement_destroyed) {
            let tile = self.map.tiles.get_mut(&position).unwrap();
            tile.improvement = None;
            tile.pillaged = false;
            struck = true;
        } else if (improvement && rng.chance(rows.improvement_pillaged.max(lowland)))
            || (district.is_some() && rng.chance(rows.district_pillaged.max(lowland)))
        {
            self.map.tiles.get_mut(&position).unwrap().pillaged = true;
            struck = true;
        }
        if struck && !was_pillaged {
            self.tally_disaster_tile(position);
        }
        if let (Some(city_id), Some(district)) = (owner_city, district) {
            if rows.building_pillaged > 0.0 {
                let standing: Vec<Name> = self.cities[&city_id]
                    .buildings
                    .iter()
                    .filter(|building| {
                        let spec = &self.rules.buildings[building];
                        spec.district
                            .is_some_and(|family| self.district_is_family(district, family))
                            && spec
                                .effects
                                .get("immune_to_disasters")
                                .copied()
                                .unwrap_or(0.0)
                                <= 0.0
                    })
                    .cloned()
                    .collect();
                let pillaged: Vec<Name> = standing
                    .into_iter()
                    .filter(|_| rng.chance(rows.building_pillaged))
                    .collect();
                self.cities
                    .get_mut(&city_id)
                    .unwrap()
                    .pillaged_buildings
                    .extend(pillaged);
            }
        }
        let units = self.units_at(position);
        let stood = self.owners_of(&units);
        for unit_id in units {
            let Some(unit) = self.units.get(&unit_id) else {
                continue;
            };
            let spec = &self.rules.units[unit.kind];
            let [chance, least, most] = match spec.domain.as_deref() {
                Some("air") => continue,
                Some("sea") => rows.naval_units,
                _ if spec.strength <= 0.0 => {
                    if rng.chance(rows.civilian_killed) {
                        self.hurt_by_disaster(unit_id, i32::MAX);
                    }
                    continue;
                }
                _ => rows.land_units,
            };
            if chance > 0.0 && rng.chance(chance) {
                self.hurt_by_disaster(unit_id, rng.randint(least as i32, most as i32));
            }
        }
        if struck {
            self.scatter_aircraft_from(position);
        }
        self.lost_among(stood);
        if let Some(city_id) = self.city_at(position) {
            self.wound_city(city_id, rows, rng);
        }
        if let Some(city_id) = at_work {
            if rng.chance(rows.citizen_killed) {
                self.disaster_population_loss(city_id, 1);
            }
        }
    }

    /// The city whose citizen works this tile: on a City Center always, on
    /// other ground when the city's plan puts a citizen there, and on a
    /// district when a specialist sits in it.
    ///
    /// `RandomEvent_Damages.POPULATION_LOSS` kills that citizen. The live
    /// counts behind it are in `docs/FIDELITY.md`.
    pub(super) fn citizen_at_work(&self, position: Pos) -> Option<u32> {
        let tile = self.map.get(position)?;
        let city = self.cities.get(&tile.owner_city?)?;
        if city.pos == position {
            return Some(city.id);
        }
        let plan = self.city_citizen_plan(city.id);
        let seated = tile.district.is_some_and(|district| {
            plan.specialists
                .iter()
                .any(|family| self.district_is_family(district, Name::new(family)))
        });
        (seated || plan.worked_tiles.contains(&position)).then_some(city.id)
    }

    /// `CITY_GARRISON` and `CITY_WALLS`: what a disaster takes from the City
    /// Center it strikes, each rolled on its own.
    fn wound_city(&mut self, city_id: u32, rows: DisasterDamage, rng: &mut Rng) {
        let mut taken = |[chance, least, most]: [f64; 3]| {
            if chance > 0.0 && rng.chance(chance) {
                rng.randint(least as i32, most as i32)
            } else {
                0
            }
        };
        let (garrison, walls) = (taken(rows.city_garrison), taken(rows.city_walls));
        let city = self.cities.get_mut(&city_id).unwrap();
        city.hp = (city.hp - garrison).max(0);
        if city.wall_hp > 0 {
            city.wall_hp = (city.wall_hp - walls).max(0);
        }
    }

    /// Take `damage` HP from a unit a disaster caught, and remove it when
    /// nothing is left.
    fn hurt_by_disaster(&mut self, unit_id: u32, damage: i32) {
        let hp = self.units[&unit_id].hp.saturating_sub(damage);
        if hp <= 0 {
            let owner = self.units[&unit_id].owner;
            self.tally_disaster_loss(owner, |losses| losses.units += 1);
            self.remove_unit(unit_id);
        } else {
            self.units.get_mut(&unit_id).unwrap().hp = hp;
        }
    }

    /// Blast damage over one tile. `culprit` is the civilization that caused
    /// it where somebody did — a nuclear strike kills through the same path a
    /// volcano does, and those casualties belong in its war's ledger.
    pub(super) fn damage_tile_area(
        &mut self,
        position: Pos,
        unit_damage: i32,
        culprit: Option<usize>,
    ) {
        self.damage_tile_area_by(position, culprit, |_, _| unit_damage);
    }

    /// [`Self::damage_tile_area`], with the damage each unit takes its own.
    pub(super) fn damage_tile_area_by(
        &mut self,
        position: Pos,
        culprit: Option<usize>,
        unit_damage: impl Fn(&Game, &Unit) -> i32,
    ) {
        let Some(tile) = self.map.get(position) else {
            return;
        };
        let owner_city = tile.owner_city;
        let district = tile.district;
        let damageable = tile.improvement.is_some() || district.is_some();
        if damageable {
            // Nobody caused it: a disaster, not a detonation.
            if culprit.is_none() && !tile.pillaged {
                self.tally_disaster_tile(position);
            }
            self.map.tiles.get_mut(&position).unwrap().pillaged = true;
        }
        if let (Some(city_id), Some(district)) = (owner_city, district) {
            let buildings: Vec<Name> = self.cities[&city_id]
                .buildings
                .iter()
                .filter(|building| {
                    let spec = &self.rules.buildings[building];
                    spec.district
                        .is_some_and(|family| self.district_is_family(district, family))
                        && spec
                            .effects
                            .get("immune_to_disasters")
                            .copied()
                            .unwrap_or(0.0)
                            <= 0.0
                })
                .cloned()
                .collect();
            self.cities
                .get_mut(&city_id)
                .unwrap()
                .pillaged_buildings
                .extend(buildings);
        }
        let units = self.units_at(position);
        for unit_id in units {
            // Removing an Aircraft Carrier removes the aircraft it carries,
            // which stand on this tile and are later in `units`: one lethal
            // strike on a loaded carrier used to index a unit it had already
            // removed and panic ("unit N is not present").
            let Some(unit) = self.units.get(&unit_id) else {
                continue;
            };
            let hp = unit.hp - unit_damage(self, unit);
            if hp <= 0 {
                let (owner, kind, formation) = {
                    let unit = &self.units[&unit_id];
                    (unit.owner, unit.kind, unit.formation)
                };
                if let Some(killer) = culprit {
                    self.record_war_unit_loss(killer, owner, &kind, formation, position);
                    self.tally_combat_removal(killer, owner, kind);
                } else {
                    self.tally_disaster_loss(owner, |losses| losses.units += 1);
                }
                self.remove_unit(unit_id);
            } else {
                self.units.get_mut(&unit_id).unwrap().hp = hp;
            }
        }
        if damageable {
            self.scatter_aircraft_from(position);
        }
    }

    /// Apply one disaster class to one tile: damage whoever is standing there,
    /// maybe pillage what is built there, and maybe leave the ground better
    /// than it was.
    ///
    /// Returns whether the ground came out of it richer, which is what decides
    /// an eruption's Volcanic Soil: `RandomEvent_Yields` carries
    /// `ReplaceFeature="true"` on the volcano's own yield rows, so the ash
    /// settles exactly where the fertility did.
    pub(super) fn strike_disaster_tile(
        &mut self,
        position: Pos,
        spec: &DisasterSpec,
        severity: u8,
        protection: Option<&str>,
        rng: &mut Rng,
    ) -> bool {
        if self.disaster_immune(position, protection) {
            return false;
        }
        self.strike_tile_by_rows(position, spec.damage(severity), rng);
        // ⚠ TWO ROLLS, NOT ONE. `RandomEvent_Yields` rates each yield type
        // apart — a Catastrophic eruption leaves Food half the time and
        // Production a quarter of the time, independently — and this used to
        // roll once and grant Food only.
        let mut fertilized = rng.chance(spec.fertility_chance(severity));
        if fertilized {
            self.fertilize_tile(position, Fertility::Food);
        }
        if rng.chance(spec.fertility_production_chance(severity)) {
            self.fertilize_tile(position, Fertility::Production);
            fertilized = true;
        }
        fertilized
    }

    /// Permanent fertility left behind by a disaster. Land keeps what a storm's
    /// silt leaves; the sea keeps nothing.
    pub(super) fn fertilize_tile(&mut self, position: Pos, kind: Fertility) {
        if self
            .map
            .get(position)
            .is_none_or(|tile| self.rules.is_water(tile))
        {
            return;
        }
        let tile = self.map.tiles.get_mut(&position).unwrap();
        let held = match kind {
            Fertility::Food => &mut tile.disaster_food,
            Fertility::Production => &mut tile.disaster_production,
        };
        if *held >= DISASTER_FERTILITY_CAP {
            return;
        }
        *held += 1.0;
    }

    /// Whether the climate still lets floods and storms enrich the ground. The
    /// fourth sea-level rise and every later one carry
    /// `RandomEvents.HaltsFloodFertility` and `HaltsStormFertility`; a volcano
    /// has no such row and goes on.
    fn water_and_wind_leave_fertility(&self) -> bool {
        self.climate_phase < FERTILITY_ENDS_AT_PHASE
    }

    /// Damage everything under a storm's footprint and leave the marker the
    /// clients draw.
    pub(super) fn strike_storm(&mut self, storm: &Storm, spec: &DisasterSpec) {
        let mut rng =
            self.disaster_rng(&storm.kind, storm.pos.0 as u64 ^ (storm.pos.1 as u64) << 8);
        for position in self.wdisk(storm.pos, spec.radius(storm.severity)) {
            self.map.tiles.get_mut(&position).unwrap().storm = Some(Name::new(&storm.kind));
            if self.water_and_wind_leave_fertility() {
                self.strike_disaster_tile(position, spec, storm.severity, None, &mut rng);
            } else if !self.disaster_immune(position, None) {
                self.strike_tile_by_rows(position, spec.damage(storm.severity), &mut rng);
            }
        }
    }

    /// How one city stands against disasters, for evaluators: which of the
    /// four protections the rules give it are in place. Chaos Monkey reads it
    /// to ask whether the sheltered cities are the ones that kept their
    /// people.
    pub fn city_disaster_shelter(&self, city_id: u32) -> DisasterShelter {
        let Some(city) = self.cities.get(&city_id) else {
            return DisasterShelter::default();
        };
        DisasterShelter {
            immune: self.governor_effect(city.owner, city.id, crate::name!("disaster_immunity"))
                > 0.0,
            flood: self.city_wonder_effect(city, "flood_immunity") > 0.0
                || self.city_district_effect(city, "flood_protection") > 0.0,
            drought: self.city_district_effect(city, "drought_protection") > 0.0,
            coast: self.city_building_effect(city, crate::name!("protect_coastal_lowlands")) > 0.0,
        }
    }

    pub(super) fn city_disaster_protected(&self, city: &City, district_effect: &str) -> bool {
        self.governor_effect(city.owner, city.id, crate::name!("disaster_immunity")) > 0.0
            || self.city_district_effect(city, district_effect) > 0.0
    }

    /// What stands between a floodplain and the river. `None` on unclaimed
    /// ground and in a city with no protection.
    fn flood_shelter(&self, position: Pos) -> Option<FloodShelter> {
        let city = &self.cities[&self.map.get(position)?.owner_city?];
        if self.city_wonder_effect(city, "flood_immunity") > 0.0 {
            Some(FloodShelter::GreatBath)
        } else if self.city_district_effect(city, "flood_protection") > 0.0 {
            Some(FloodShelter::Dam)
        } else if self.has_ability(city.owner, "iteru")
            || self.governor_effect(city.owner, city.id, crate::name!("disaster_immunity")) > 0.0
        {
            Some(FloodShelter::Unharmed)
        } else {
            None
        }
    }

    /// Resolve a flood over the supplied river floodplain tiles. A Dam, the
    /// Great Bath, Egypt's Iteru and Liang's Reinforced Materials prevent the
    /// damage; every Great Bath-mitigated flood permanently adds its
    /// data-defined Faith to each affected floodplain tile.
    ///
    /// The water leaves its silt either way, at the odds `RandomEvent_Yields`
    /// gives each of the three Floodplains. A Dam and the Great Bath halve them
    /// ("yields from flooding drop by 50%"); the other two hold no water back.
    pub fn resolve_flood(&mut self, positions: &[Pos], severity: u8, rng: &mut Rng) {
        let spec = self
            .rules
            .disasters
            .get("river_flood")
            .cloned()
            .unwrap_or_default();
        let rows = spec.damage(severity);
        let silt = self.water_and_wind_leave_fertility();
        let mut protected_by_infrastructure = BTreeSet::new();
        for position in positions.iter().copied() {
            let Some(tile) = self.map.get(position) else {
                continue;
            };
            if !matches!(
                tile.feature.as_deref(),
                Some("floodplains" | "grassland_floodplains" | "plains_floodplains")
            ) {
                continue;
            }
            let (food, production) = spec.feature_fertility(tile.feature, severity);
            let shelter = self.flood_shelter(position);
            let mitigated = matches!(shelter, Some(FloodShelter::GreatBath | FloodShelter::Dam));
            if let (true, Some(city_id)) = (mitigated, tile.owner_city) {
                let city = &self.cities[&city_id];
                protected_by_infrastructure.insert(city.owner);
                if shelter == Some(FloodShelter::GreatBath) {
                    let faith = self.city_wonder_effect(city, "mitigated_flood_faith");
                    self.map.tiles.get_mut(&position).unwrap().disaster_faith += faith;
                }
            }
            if shelter.is_none() {
                self.strike_tile_by_rows(position, rows, rng);
            }
            if !silt {
                continue;
            }
            let kept = if mitigated {
                1.0 - spec.mitigated_fertility_loss
            } else {
                1.0
            };
            for (kind, chance) in [(Fertility::Food, food), (Fertility::Production, production)] {
                if rng.chance(chance * kept) {
                    self.fertilize_tile(position, kind);
                }
            }
        }
        for owner in protected_by_infrastructure {
            self.add_historic_moment(owner, "MOMENT_MITIGATED_RIVER_FLOOD");
        }
    }

    /// Start drought effects on the supplied tiles. Aqueducts, Baths, and Dams
    /// prevent the -1 Food loss, but Civ VI still allows drought to pillage
    /// vulnerable improvements; Liang's Reinforced Materials prevents that
    /// environmental pillaging as well.
    pub fn resolve_drought(&mut self, positions: &[Pos]) {
        for position in positions.iter().copied() {
            let immune = self
                .map
                .get(position)
                .and_then(|tile| tile.owner_city)
                .and_then(|city_id| self.cities.get(&city_id))
                .is_some_and(|city| {
                    self.governor_effect(city.owner, city.id, crate::name!("disaster_immunity"))
                        > 0.0
                });
            let Some(tile) = self.map.tiles.get_mut(&position) else {
                continue;
            };
            tile.drought = true;
            if !immune
                && matches!(
                    tile.improvement.as_deref(),
                    Some("farm" | "camp" | "plantation" | "pasture")
                )
            {
                let fresh = !tile.pillaged;
                tile.pillaged = true;
                if fresh {
                    self.tally_disaster_tile(position);
                }
            }
        }
    }

    /// End a drought and restore its temporary Food modifier. Pillaged
    /// improvements remain pillaged until repaired.
    pub fn clear_drought(&mut self, positions: &[Pos]) {
        for position in positions {
            if let Some(tile) = self.map.tiles.get_mut(position) {
                tile.drought = false;
            }
        }
    }

    /// The disaster-intensity setting, clamped to the five Gathering Storm
    /// values. Zero leaves the map's volcanoes dormant and stops every random
    /// disaster; sea-level rise still follows CO2, because that is climate
    /// change rather than a random event.
    pub fn disaster_intensity(&self) -> u8 {
        self.disaster_intensity.min(4)
    }

    /// Chaos Monkey's dial, as the rolls read it: never negative, never past
    /// [`MAX_DISASTER_FREQUENCY`], and one for anything that is not a number.
    pub fn disaster_frequency(&self) -> f64 {
        if self.disaster_frequency.is_finite() {
            self.disaster_frequency.clamp(0.0, MAX_DISASTER_FREQUENCY)
        } else {
            DEFAULT_DISASTER_FREQUENCY
        }
    }

    /// Turn Chaos Monkey's dial. It takes effect on the next turn's rolls;
    /// storms, droughts and fires already on the map run their course.
    pub fn set_disaster_frequency(&mut self, frequency: f64) {
        self.disaster_frequency = frequency;
        self.disaster_frequency = self.disaster_frequency();
    }

    /// Count a disaster that struck.
    pub(super) fn tally_disaster(&mut self, class: &str) {
        *self
            .chronicle
            .disasters
            .events
            .entry(class.to_string())
            .or_default() += 1;
    }

    /// Count something a major civilization lost to a disaster. City-states,
    /// barbarians and the Free Cities are hit too and are not counted: the
    /// census is read per civilization that can win or lose the game.
    pub(super) fn tally_disaster_loss(
        &mut self,
        owner: usize,
        count: impl FnOnce(&mut DisasterLosses),
    ) {
        if self.players.get(owner).is_none_or(|player| player.is_minor) {
            return;
        }
        count(self.chronicle.disasters.losses.entry(owner).or_default());
    }

    /// Count a tile a disaster has just left pillaged, for whoever owns it.
    pub(super) fn tally_disaster_tile(&mut self, position: Pos) {
        let owner = self
            .map
            .get(position)
            .and_then(|tile| tile.owner_city)
            .and_then(|city_id| self.cities.get(&city_id))
            .map(|city| city.owner);
        if let Some(owner) = owner {
            self.tally_disaster_loss(owner, |losses| losses.tiles += 1);
        }
    }

    /// Whether this class of random disaster may strike a world of this
    /// script. A battlefield is decided by the fighting, so the arena runs no
    /// random disasters at all — a tornado deciding a posed engagement is
    /// noise, not history — except the one class a named battle is actually
    /// remembered for: the thirst at Hattin, the storms that broke the
    /// Armada, the winter at Stalingrad. Each named battle's allowance, and
    /// the near-misses deliberately left out, are recorded on
    /// [`crate::historical_scenarios::HistoricalScenario::disasters`]. A
    /// generic arena — Battlefield, the Tactics globes — allows none.
    pub(crate) fn script_disaster_allowed(script: MapScript, class: &str) -> bool {
        if !script.is_battlefield() {
            return true;
        }
        crate::historical_scenarios::by_script(script)
            .is_some_and(|scenario| scenario.disasters.contains(&class))
    }

    /// Expected occurrences of one disaster class over a whole game, after the
    /// intensity setting and the warming already banked. Gathering Storm makes
    /// a hotter world a stormier one, so every phase adds to the rate.
    pub(super) fn disaster_rate(&self, class: &str) -> f64 {
        if !Self::script_disaster_allowed(self.map_script, class) {
            return 0.0;
        }
        let Some(spec) = self.rules.disasters.get(class) else {
            return 0.0;
        };
        let setting = self.disaster_intensity() as usize;
        let climate = 1.0 + CLIMATE_DISASTER_SCALE * f64::from(self.climate_phase);
        // Chaos Monkey's dial comes last and multiplies whatever the setting
        // and the warming came to. At one, the shipped game, the product is
        // the same number bit for bit.
        let frequency = self.disaster_frequency();
        if let Some(tiers) = spec.per_intensity_tiers.get(setting) {
            return tiers.iter().sum::<f64>() * climate * frequency;
        }
        // A class with the shipped per-setting rows reads them as written: the
        // fires' 4, 6, 10 and 15 are not the generic ladder's 3, 6, 10.5 and
        // 16.5.
        if let Some(per_game) = spec.per_intensity.get(setting) {
            return per_game * climate * frequency;
        }
        spec.per_game * DISASTER_INTENSITY_SCALE[setting] * climate * frequency
    }

    /// Disasters draw from a turn-keyed stream of their own so that adding or
    /// removing one never shifts the main RNG sequence — the same discipline
    /// the meteor shower uses.
    pub(super) fn disaster_rng(&self, class: &str, salt: u64) -> Rng {
        let mut key = 0xD15A_5732_0000_0000u64;
        for byte in class.as_bytes() {
            key = key.rotate_left(7) ^ u64::from(*byte);
        }
        Rng::new(self.seed ^ key ^ ((self.turn as u64) << 17) ^ salt)
    }

    /// Severity is weighted toward the mild end, and each climate phase moves
    /// weight toward the severe one.
    pub(super) fn roll_severity(&self, spec: &DisasterSpec, rng: &mut Rng) -> u8 {
        let tiers = spec.severities.max(1);
        if tiers == 1 {
            return 1;
        }
        let bias = CLIMATE_SEVERITY_BIAS * f64::from(self.climate_phase);
        // The shipped rows' shares where the class has them, else weighted
        // toward the mild end (3:2:1, 2:1).
        let shipped = spec
            .per_intensity_tiers
            .get(self.disaster_intensity() as usize)
            .filter(|row| row.len() == tiers as usize && row.iter().sum::<f64>() > 0.0);
        let weights: Vec<f64> = (0..tiers)
            .map(|tier| {
                let base = shipped.map_or(f64::from(tiers - tier), |row| row[tier as usize]);
                base * (1.0 + bias * f64::from(tier))
            })
            .collect();
        let total: f64 = weights.iter().sum();
        let mut roll = rng.f64() * total;
        for (tier, weight) in weights.iter().enumerate() {
            roll -= weight;
            if roll <= 0.0 {
                return tier as u8 + 1;
            }
        }
        tiers
    }

    /// Whether this volcano is one of the map's active cones. Gathering Storm
    /// activates between 45% and 95% of them depending on disaster intensity;
    /// the answer is derived from the seed and the tile so it survives a save
    /// without being stored.
    ///
    /// The test is the shipped `Features_XP2.Volcano` flag, so the three
    /// volcanic Natural Wonders stand in the lottery beside the generic cone.
    pub fn volcano_active(&self, position: Pos) -> bool {
        if !self
            .map
            .get(position)
            .is_some_and(|tile| self.rules.is_volcano(tile))
        {
            return false;
        }
        let share = ACTIVE_VOLCANO_SHARE[self.disaster_intensity() as usize];
        let key = (u64::from(position.0 as u32) << 32) | u64::from(position.1 as u32);
        Rng::new(self.seed ^ 0x564F_4C43_414E_4F00 ^ key).f64() < share
    }

    /// Whether a tile's city, if it has one, shrugs a disaster off. Governors'
    /// Reinforced Materials is the blanket immunity; the district families are
    /// each disaster's own protection.
    pub(super) fn disaster_immune(&self, position: Pos, district_effect: Option<&str>) -> bool {
        let Some(city) = self
            .map
            .get(position)
            .and_then(|tile| tile.owner_city)
            .and_then(|city_id| self.cities.get(&city_id))
        else {
            return false;
        };
        if self.governor_effect(city.owner, city.id, crate::name!("disaster_immunity")) > 0.0 {
            return true;
        }
        district_effect.is_some_and(|effect| self.city_district_effect(city, effect) > 0.0)
    }

    /// Kill citizens of a city a disaster reached, never below one.
    pub(super) fn disaster_population_loss(&mut self, city_id: u32, loss: i32) {
        let owner = self.cities[&city_id].owner;
        let city = self.cities.get_mut(&city_id).unwrap();
        let before = city.pop;
        city.pop = (city.pop - loss).max(1);
        let killed = (before - city.pop).max(0) as u32;
        if city.pop < before {
            self.tally_disaster_loss(owner, |losses| losses.citizens += killed);
            self.open_native_aid_request(
                owner,
                NativeCompetitionTrigger::RandomDisasterPopulationLoss,
            );
        }
    }

    /// Tell whoever has something at stake on the tile what just happened to
    /// it: the civilization that owns it, and anyone with a unit standing
    /// there when it hit.
    pub(super) fn note_disaster(&mut self, position: Pos, text: String) {
        let mut told: BTreeSet<usize> = BTreeSet::new();
        let owner = self
            .map
            .get(position)
            .and_then(|tile| tile.owner_city)
            .and_then(|city_id| self.cities.get(&city_id))
            .map(|city| city.owner);
        told.extend(owner);
        for unit_id in self.unit_ids_at(position) {
            told.insert(self.units[unit_id].owner);
        }
        for pid in told {
            self.note(pid, "World", text.clone(), Some(position));
        }
    }

    /// A volcano erupts. Everything inside the eruption radius is damaged, the
    /// features there are burned away, and the surviving land is fertilised
    /// into Volcanic Soil — which is why people keep farming next to volcanoes.
    pub fn resolve_eruption(&mut self, volcano: Pos, severity: u8) {
        let Some(spec) = self.rules.disasters.get("volcanic_eruption").cloned() else {
            return;
        };
        let severity = severity.max(1);
        // The shipped eruption reaches one ring, or two on the top two
        // disaster-intensity settings.
        let radius = if self.disaster_intensity() >= 3 {
            spec.radius(severity).max(2)
        } else {
            spec.radius(severity)
        };
        let mut rng = self.disaster_rng("volcanic_eruption", 0x0045_5255_5054);
        for position in self.wdisk(volcano, radius) {
            if position == volcano {
                continue;
            }
            let Some(tile) = self.map.get(position) else {
                continue;
            };
            if self.rules.is_water(tile) || self.rules.is_volcano(tile) {
                continue;
            }
            let natural_wonder = tile
                .feature
                .as_deref()
                .is_some_and(|feature| self.rules.features[feature].natural_wonder);
            if natural_wonder {
                continue;
            }
            // `Features_XP2.ValidForReplacement` is the exact list of ordinary
            // ground cover an eruption may bury. Fissures and other permanent
            // features still suffer the blast, but remain what they were.
            let replaceable_feature = tile.feature.as_deref().is_none_or(|feature| {
                matches!(
                    feature,
                    "forest"
                        | "jungle"
                        | "marsh"
                        | "floodplains"
                        | "grassland_floodplains"
                        | "plains_floodplains"
                        | "oasis"
                        | "volcanic_soil"
                        | "burning_forest"
                        | "burnt_forest"
                        | "burning_jungle"
                        | "burnt_jungle"
                )
            });
            let can_leave_soil = volcanic_soil_valid_terrain(tile) && replaceable_feature;
            let immune = self.disaster_immune(position, None);
            let fertilized = self.strike_disaster_tile(position, &spec, severity, None, &mut rng);
            if immune {
                continue;
            }
            // Ash buries whatever was growing and leaves Volcanic Soil — on the
            // plots the eruption actually enriched, because the shipped
            // `ReplaceFeature="true"` rides on those same yield rows. This used
            // to roll the fertility chance a SECOND time, so a tile could take
            // the Food and keep its Forest, or lose its Forest and take nothing.
            if can_leave_soil && fertilized {
                let tile = self.map.tiles.get_mut(&position).unwrap();
                let buried = tile.feature;
                // Volcanic Soil ships both ValidWonderPlacement and
                // ValidDistrictPlacement, so an eruption may deposit it under
                // either kind of built site.
                tile.feature = Some(crate::name!("volcanic_soil"));
                if let Some(buried) = buried {
                    self.drop_improvement_off_its_ground(position, buried);
                }
            }
        }
        self.tally_disaster("volcanic_eruption");
        self.note_disaster(volcano, "a volcano erupted".to_string());
    }

    /// Pick an active volcano and erupt it.
    pub(super) fn trigger_eruption(&mut self, severity: u8, rng: &mut Rng) {
        let volcanoes: Vec<Pos> = self
            .map
            .tiles
            .iter()
            .filter(|(_, tile)| self.rules.is_volcano(tile))
            .map(|(position, _)| *position)
            .filter(|position| self.volcano_active(*position))
            .collect();
        if volcanoes.is_empty() {
            return;
        }
        let volcano = volcanoes[rng.below(volcanoes.len())];
        self.resolve_eruption(volcano, severity);
    }

    /// A river bursts its banks. Gathering Storm floods the Floodplains along
    /// one stretch of river; Dams, the Great Bath and Egypt's Iteru hold.
    fn trigger_river_flood(&mut self, severity: u8, rng: &mut Rng) {
        let Some(spec) = self.rules.disasters.get("river_flood").cloned() else {
            return;
        };
        let sources: Vec<Pos> = self
            .map
            .tiles
            .iter()
            .filter(|(_, tile)| {
                matches!(
                    tile.feature.as_deref(),
                    Some("floodplains" | "grassland_floodplains" | "plains_floodplains")
                )
            })
            .map(|(position, _)| *position)
            .collect();
        if sources.is_empty() {
            return;
        }
        let source = sources[rng.below(sources.len())];
        let reach: Vec<Pos> = self
            .wdisk(source, spec.radius(severity))
            .into_iter()
            .filter(|position| {
                matches!(
                    self.map.tiles[position].feature.as_deref(),
                    Some("floodplains" | "grassland_floodplains" | "plains_floodplains")
                )
            })
            .collect();
        self.resolve_flood(&reach, severity, rng);
        self.tally_disaster("river_flood");
        self.note_disaster(source, "a river flooded".to_string());
    }

    /// A drought settles over featureless land and stays for several turns.
    fn trigger_drought(&mut self, severity: u8, rng: &mut Rng) {
        let Some(spec) = self.rules.disasters.get("drought").cloned() else {
            return;
        };
        // The shipped drought targets open ground: terrain without a feature.
        let sources: Vec<Pos> = self
            .map
            .tiles
            .iter()
            .filter(|(_, tile)| {
                !self.rules.is_water(tile) && tile.feature.is_none() && !tile.drought
            })
            .map(|(position, _)| *position)
            .collect();
        if sources.is_empty() {
            return;
        }
        let source = sources[rng.below(sources.len())];
        let tiles: Vec<Pos> = self
            .wdisk(source, spec.radius(severity))
            .into_iter()
            .filter(|position| {
                let tile = &self.map.tiles[position];
                !self.rules.is_water(tile) && tile.feature.is_none()
            })
            .collect();
        if tiles.is_empty() {
            return;
        }
        self.resolve_drought(&tiles);
        self.droughts.push(Drought {
            tiles,
            severity,
            ends: self.turn + spec.duration(severity).max(1),
        });
        self.tally_disaster("drought");
        self.note_disaster(source, "a drought set in".to_string());
    }

    /// Lift every drought whose turn has come and give the land its Food back.
    fn lift_expired_droughts(&mut self) {
        let expired: Vec<Drought> = self
            .droughts
            .iter()
            .filter(|drought| drought.ends <= self.turn)
            .cloned()
            .collect();
        self.droughts.retain(|drought| drought.ends > self.turn);
        for drought in expired {
            self.clear_drought(&drought.tiles);
            if let Some(position) = drought.tiles.first().copied() {
                self.note_disaster(position, "a drought broke".to_string());
            }
        }
    }

    /// Spawn one of the four terrain-bound storm systems.
    fn trigger_storm(&mut self, class: &str, severity: u8, rng: &mut Rng) {
        let Some(spec) = self.rules.disasters.get(class).cloned() else {
            return;
        };
        let sources: Vec<Pos> = self
            .map
            .tiles
            .iter()
            .filter(|(_, tile)| spec.terrains.contains(&tile.terrain))
            .map(|(position, _)| *position)
            .collect();
        if sources.is_empty() {
            return;
        }
        let storm = Storm {
            kind: class.to_string(),
            pos: sources[rng.below(sources.len())],
            heading: rng.below(6),
            severity,
            ends: self.turn + spec.duration(severity).max(1),
        };
        self.tally_disaster(class);
        self.note_disaster(storm.pos, format!("{} formed", pretty(class)));
        self.strike_storm(&storm, &spec);
        self.storms.push(storm);
    }

    /// Move every live storm one tile along its heading and dissipate the ones
    /// whose three turns are up.
    fn advance_storms(&mut self) {
        // Only last turn's footprints need clearing; sweeping the whole map to
        // erase a handful of markers is work proportional to the wrong thing.
        let footprints: Vec<(Pos, i32)> = self
            .storms
            .iter()
            .map(|storm| {
                let radius = self
                    .rules
                    .disasters
                    .get(&storm.kind)
                    .map_or(1, |spec| spec.radius(storm.severity));
                (storm.pos, radius)
            })
            .collect();
        for (center, radius) in footprints {
            for position in self.wdisk(center, radius) {
                self.map.tiles.get_mut(&position).unwrap().storm = None;
            }
        }
        let mut storms = std::mem::take(&mut self.storms);
        storms.retain(|storm| storm.ends > self.turn);
        for storm in &mut storms {
            let Some(spec) = self.rules.disasters.get(&storm.kind).cloned() else {
                continue;
            };
            if let Some(next) = self.map.step(storm.pos, storm.heading) {
                storm.pos = next;
            }
            let moved = storm.clone();
            self.strike_storm(&moved, &spec);
        }
        self.storms = storms;
    }

    /// One turn of Gathering Storm's random disasters: drift the storms
    /// already on the map, lift the droughts whose time is up, carry every
    /// fire one turn along (`game/fires.rs`), then roll each class for a new
    /// event.
    pub(super) fn process_disasters(&mut self) {
        self.advance_storms();
        self.lift_expired_droughts();
        self.advance_fires();
        if self.disaster_intensity() == 0 || self.max_turns == 0 {
            return;
        }
        let classes: Vec<Name> = self.rules.disasters.iter().map(|(name, _)| *name).collect();
        for class in classes {
            // What a class expects this turn. The shipped game rolls for it
            // once: twelve floods a game is one turn in twenty, and even a
            // game so short that its budget comes to more than one a turn
            // gets the one roll and no more. Chaos Monkey's dial, turned
            // past one, can ask for several: the whole part then strikes for
            // certain and the remainder is the roll, each strike on a stream
            // of its own. With the dial where it ships, this is the single
            // roll it always was, on the stream it always drew from.
            let expected = self.disaster_rate(&class) / f64::from(self.max_turns);
            let turned = self.disaster_frequency() > DEFAULT_DISASTER_FREQUENCY;
            let certain = if turned {
                expected.floor().max(0.0)
            } else {
                0.0
            };
            let strikes = certain as u64;
            for strike in 0..=strikes {
                let mut rng = self.disaster_rng(&class, strike);
                if strike == strikes && !rng.chance(expected - certain) {
                    continue;
                }
                let Some(spec) = self.rules.disasters.get(&class).cloned() else {
                    continue;
                };
                let severity = self.roll_severity(&spec, &mut rng);
                match class.as_str() {
                    "volcanic_eruption" => self.trigger_eruption(severity, &mut rng),
                    "river_flood" => self.trigger_river_flood(severity, &mut rng),
                    "drought" => self.trigger_drought(severity, &mut rng),
                    "forest_fire" | "jungle_fire" => self.trigger_fire(&class, &mut rng),
                    _ => self.trigger_storm(&class, severity, &mut rng),
                }
            }
        }
    }

    pub(super) fn coastal_lowland_tiles(&self, city: &City) -> Vec<Pos> {
        city.owned_tiles
            .iter()
            .copied()
            .filter(|position| {
                let tile = &self.map.tiles[position];
                tile.coastal_lowland > 0 && !tile.submerged
            })
            .collect()
    }

    /// One point of CO2 as the host's climate screen counts it, in our
    /// `co2_emissions`: a small map's first climate point is 750 there and
    /// 750,000 here.
    pub(crate) const CO2_PER_POINT: f64 = 1_000.0;

    pub fn global_co2_emissions(&self) -> f64 {
        // A mirrored board carries the host's world total; its rivals'
        // emissions never cross, so the sum below would be ours alone.
        if let Some(total) = self
            .observed_climate
            .as_ref()
            .and_then(|climate| climate.co2_total)
        {
            return total.max(0.0);
        }
        self.players
            .iter()
            .map(|player| player.co2_emissions)
            .sum::<f64>()
            .max(0.0)
    }

    pub(super) fn co2_per_climate_point(&self) -> f64 {
        match self.map_size().id {
            "duel" => 250_000.0,
            "tiny" => 500_000.0,
            "small" => 750_000.0,
            "standard" => 1_000_000.0,
            "large" => 1_250_000.0,
            "huge" => 1_500_000.0,
            _ => 1_000_000.0,
        }
    }

    pub fn climate_points(&self) -> u8 {
        (self.global_co2_emissions() / self.co2_per_climate_point())
            .floor()
            .clamp(0.0, 8.0) as u8
    }

    fn lowland_has_barrier(&self, position: Pos) -> bool {
        self.map
            .get(position)
            .and_then(|tile| tile.owner_city)
            .and_then(|city| self.cities.get(&city))
            .is_some_and(|city| {
                self.city_building_effect(city, crate::name!("protect_coastal_lowlands")) > 0.0
            })
    }

    fn flood_lowland_band(&mut self, band: u8) {
        let positions: Vec<Pos> = self
            .map
            .tiles
            .iter()
            .filter(|(_, tile)| tile.coastal_lowland == band && !tile.submerged)
            .map(|(position, _)| *position)
            .collect();
        let mut protected_by_barrier = BTreeSet::new();
        for position in positions {
            if self.lowland_has_barrier(position) {
                if let Some(owner) = self.map.tiles[&position]
                    .owner_city
                    .and_then(|city| self.cities.get(&city))
                    .map(|city| city.owner)
                {
                    protected_by_barrier.insert(owner);
                }
                continue;
            }
            self.map.tiles.get_mut(&position).unwrap().flooded = true;
            self.damage_disaster_tile(position, 20);
            if let Some(city) = self.city_at(position) {
                self.cities.get_mut(&city).unwrap().pop = (self.cities[&city].pop - 1).max(1);
            }
        }
        for owner in protected_by_barrier {
            self.add_historic_moment(owner, "MOMENT_MITIGATED_COASTAL_FLOOD");
        }
    }

    /// Take what the sea has made impossible out of a city's queue: work on
    /// the drowned tile itself, and a building whose District stood there and
    /// has no other of its kind left in the city. Called once the District is
    /// off the city's books.
    fn drop_drowned_work(&mut self, city_id: u32, position: Pos, foundation: Option<Name>) {
        let city = &self.cities[&city_id];
        let mut drowned: Vec<Item> = city
            .queue
            .iter()
            .filter(|item| match item {
                Item::District { pos, .. }
                | Item::Wonder { pos, .. }
                | Item::Repair { pos, .. } => *pos == position,
                Item::Building { building } => self
                    .rules
                    .buildings
                    .get(building)
                    .and_then(|spec| spec.district)
                    .is_some_and(|home| !self.city_has_district_family(city, home)),
                _ => false,
            })
            .cloned()
            .collect();
        // Once the land is gone, a parked foundation is not paid work that can
        // resume. A retained one would make district_sites offer the old land
        // district on Coast and reserve a slot.
        if let Some(district) = foundation {
            let parked = Item::District {
                district,
                pos: position,
            };
            if !drowned.contains(&parked) {
                drowned.push(parked);
            }
        }
        let city = self.cities.get_mut(&city_id).unwrap();
        let active = city
            .queue
            .first()
            .is_some_and(|item| drowned.contains(item));
        city.queue.retain(|item| !drowned.contains(item));
        for item in &drowned {
            city.production_progress
                .remove(&Self::item_progress_key(item));
        }
        if active {
            // No overflow from drowned work. The next item keeps only its own
            // banked production.
            city.production = match city.queue.first().cloned() {
                Some(next) => Self::take_saved_item_progress(city, &next),
                None => 0.0,
            };
        }
    }

    fn submerge_lowland_band(&mut self, band: u8) {
        let positions: Vec<Pos> = self
            .map
            .tiles
            .iter()
            .filter(|(position, tile)| {
                tile.coastal_lowland == band
                    && !tile.submerged
                    && self.city_at(**position).is_none()
            })
            .map(|(position, _)| *position)
            .collect();
        for position in positions {
            if self.lowland_has_barrier(position) {
                continue;
            }
            let units = self.units_at(position);
            let stood = self.owners_of(&units);
            for unit in units {
                self.remove_unit(unit);
            }
            self.lost_among(stood);
            let owner_city = self.map.tiles[&position].owner_city;
            let district = self.map.tiles[&position].district;
            let wonder = self.map.tiles[&position].wonder;
            let foundation = self.map.tiles[&position]
                .district_foundation
                .as_ref()
                .map(|foundation| foundation.district);
            if let Some(city_id) = owner_city {
                if let Some(district) = district.as_deref() {
                    let removed_buildings: Vec<Name> = self.cities[&city_id]
                        .buildings
                        .iter()
                        .filter(|building| {
                            self.rules.buildings[building]
                                .district
                                .is_some_and(|family| {
                                    self.district_is_family(Name::new(district), family)
                                })
                        })
                        .cloned()
                        .collect();
                    let city = self.cities.get_mut(&city_id).unwrap();
                    city.districts
                        .remove_position(Name::new(district), position);
                    city.buildings
                        .retain(|building| !removed_buildings.contains(building));
                    city.pillaged_buildings
                        .retain(|building| !removed_buildings.contains(building));
                }
                if let Some(wonder) = wonder {
                    self.cities
                        .get_mut(&city_id)
                        .unwrap()
                        .wonders
                        .remove(&Name::new(&wonder));
                }
                self.drop_drowned_work(city_id, position, foundation);
            }
            let tile = self.map.tiles.get_mut(&position).unwrap();
            tile.terrain = crate::name!("coast");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
            tile.pillaged = false;
            tile.district = None;
            tile.district_foundation = None;
            tile.wonder = None;
            tile.road = 0;
            tile.continent = None;
            tile.coastal_lowland = 0;
            tile.flooded = false;
            tile.submerged = true;
        }
    }

    /// Carry the host's climate-change level onto a mirrored board. The level
    /// is the phase; the bands it has flooded follow the shipped
    /// `CoastalLowlands` table (`COASTAL_LOWLAND_1M` floods at
    /// `RANDOM_EVENT_SEA_LEVEL_RISE2`, 2M at RISE3, 3M at RISE5 — the same
    /// rows [`Game::apply_climate_phase`] runs), marked without the damage,
    /// the population loss and the moments a native rise books, because the
    /// host booked those itself and the export already shows their result. A
    /// band the host has SUBMERGED crosses as coast on the plot record and
    /// keeps no lowland type, so only flooding is marked here. A city whose
    /// Flood Barrier stands keeps its ground, as the host's does.
    pub(crate) fn mirror_set_climate_phase(&mut self, phase: u8) {
        self.climate_phase = phase.min(7);
        let flooded_bands: Vec<u8> = [(2u8, 1u8), (3, 2), (5, 3)]
            .iter()
            .filter(|(at, _)| self.climate_phase >= *at)
            .map(|(_, band)| *band)
            .collect();
        let positions: Vec<Pos> = self
            .map
            .tiles
            .iter()
            .filter(|(_, tile)| {
                tile.coastal_lowland > 0
                    && !tile.submerged
                    && !tile.flooded
                    && flooded_bands.contains(&tile.coastal_lowland)
            })
            .map(|(position, _)| *position)
            .collect();
        for position in positions {
            if self.lowland_has_barrier(position) {
                continue;
            }
            if let Some(tile) = self.map.tiles.get_mut(&position) {
                tile.flooded = true;
            }
        }
    }

    pub(super) fn apply_climate_phase(&mut self, phase: u8) {
        match phase {
            2 => self.flood_lowland_band(1),
            3 => self.flood_lowland_band(2),
            4 => self.submerge_lowland_band(1),
            5 => self.flood_lowland_band(3),
            6 => self.submerge_lowland_band(2),
            7 => self.submerge_lowland_band(3),
            _ => {}
        }
    }

    pub(super) fn process_climate(&mut self) {
        let points = self.climate_points();
        let target_phase = if points >= 2 { points - 1 } else { 0 }.min(7);
        while self.climate_phase < target_phase {
            self.climate_phase += 1;
            self.apply_climate_phase(self.climate_phase);
        }
    }

    /// Per-turn accident probability for an active Nuclear Power Plant. The
    /// first ten turns are safe; risk then rises with reactor age until the
    /// city recommissions the plant.
    pub fn reactor_accident_risk(&self, city_id: u32) -> f64 {
        let Some(city) = self.cities.get(&city_id) else {
            return 0.0;
        };
        if self.city_building_effect(city, crate::name!("reactor_accident_risk")) <= 0.0
            || city.reactor_age <= 10
        {
            return 0.0;
        }
        ((city.reactor_age - 10) as f64 * 0.0005).min(0.05)
    }

    /// Resolve one of Gathering Storm's three reactor-accident severities.
    /// The plant is pillaged, nearby tiles receive fallout and disaster
    /// damage, and the owning city can lose population at higher severity.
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
        let owner = city.owner;
        let center = self
            .city_district_family_position(city, crate::name!("industrial_zone"))
            .unwrap_or(city.pos);
        for position in self.wdisk(center, severity as i32 - 1) {
            if let Some(tile) = self.map.tiles.get_mut(&position) {
                tile.fallout_until = tile
                    .fallout_until
                    .max(self.turn.saturating_add(10 * severity as u32));
            }
            self.damage_disaster_tile(position, 20 * severity as i32);
        }
        let city = self.cities.get_mut(&city_id).unwrap();
        city.pillaged_buildings
            .insert(crate::name!("nuclear_power_plant"));
        city.pop = (city.pop - severity.saturating_sub(1) as i32).max(1);
        *self.players[owner]
            .counters
            .entry(format!("reactor_accident:{severity}"))
            .or_insert(0) += 1;
    }

    pub(super) fn process_reactors(&mut self, pid: usize) {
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
            self.cities.get_mut(&city_id).unwrap().reactor_age += 1;
            let risk = self.reactor_accident_risk(city_id);
            if risk > 0.0 && self.rng.chance(risk) {
                let age = self.cities[&city_id].reactor_age;
                let severity = if age >= 50 {
                    3
                } else if age >= 30 {
                    2
                } else {
                    1
                };
                self.resolve_reactor_accident(city_id, severity);
            }
        }
    }
}

#[cfg(test)]
mod citizen_loss_tests;

#[cfg(test)]
mod drowned_work_tests;

#[cfg(test)]
mod flood_fertility_tests;
