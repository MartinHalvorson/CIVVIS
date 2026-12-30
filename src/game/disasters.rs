//! Disasters and climate: natural disasters, the damage they do, climate
//! change, and reactor accidents.
//!
//! Damage: `strike_disaster_tile`, `strike_storm`, `strike_tile_by_rows`,
//! `damage_disaster_tile` and `damage_tile_area`.
//!
//! Disasters as events: their intensity, rate and seeded rolls
//! (`disaster_wheel`, `disaster_rng`), which volcanoes are awake
//! (`stir_volcanoes`), which tiles and cities are immune or protected,
//! eruptions, river floods, droughts and storms (`trigger_*`, `resolve_*`,
//! `advance_storms`, `winds`), the population a disaster takes, and the
//! turn's `process_disasters`. Forest and jungle
//! fires roll here too and burn in `game/fires.rs`.
//!
//! Chaos Monkey: `disaster_frequency` spins the wheel more than once a turn,
//! past the lobby's five settings (`set_disaster_frequency`), and
//! `chronicle.disasters` counts what struck and what each civilization lost
//! (`tally_disaster`, `tally_disaster_loss`).
//!
//! Climate: CO2 emissions and climate points, the climate phase
//! (`apply_climate_phase`, the live mirror's `mirror_set_climate_phase`),
//! coastal lowlands, barriers, flooding and submerging them, and the
//! turn's `process_climate`. Reactor accidents are in `disasters/reactors.rs`.
//!
//! The damage methods moved first; the rest moved verbatim out of the main
//! `impl Game` block in `game.rs` later the same day.
//!
//! Moved verbatim out of the main `impl Game` block in `game.rs`
//! (2026-11-05). Methods the rest of `game` calls are `pub(super)`; public
//! methods stay public; the code is otherwise unchanged.

use super::*;
use crate::game::city::parks::is_unimproved;
use std::sync::OnceLock;

/// The climate phase from which floods and storms leave no more fertility: the
/// fourth sea-level rise is the first whose `RandomEvents` row carries
/// `HaltsFloodFertility` and `HaltsStormFertility`.
const FERTILITY_ENDS_AT_PHASE: u8 = 4;

/// The tiles of the map the game's storm, drought and fire counts are for,
/// 84 by 54. A Small map's 74 by 46 has three quarters of them, and its
/// slices of the wheel are three quarters as wide.
const STANDARD_MAP_TILES: f64 = 4536.0;

/// `RANDOM_EVENT_FIRST_TIME_OCCURRENCE_BOOST`, 30%: how much likelier a flood
/// or eruption is where that severity has never struck.
const FIRST_STRIKE_BOOST: f64 = 1.3;

/// One place a flood or eruption can strike: a river's floodplain, a volcano,
/// or a volcanic Natural Wonder with all its tiles.
#[derive(Clone)]
struct DisasterPlace {
    /// The first of its tiles, which is what `DisasterSites` knows it by.
    site: Pos,
    tiles: Vec<Pos>,
    wonder: Option<Name>,
}

/// One slice of `Game::disaster_wheel`.
struct DisasterSlice {
    class: Name,
    severity: u8,
    /// `None` for a class that strikes anywhere on the map.
    place: Option<DisasterPlace>,
    /// The city whose Nuclear Power Plant this accident would strike.
    plant: Option<u32>,
    /// Its width: occurrences a game.
    per_game: f64,
}

/// Where a storm may strike on its next move. It is worked out the first time
/// a turn asks and kept until the storm moves; the storm itself decides it, so
/// it is no part of a save and two storms are the same without it.
#[derive(Clone, Debug, Default)]
pub struct StormForecast(OnceLock<Arc<StormTracks>>);

impl PartialEq for StormForecast {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

#[derive(Debug)]
struct StormTracks {
    /// Where the storm stood, and its severity.
    from: (Pos, u8),
    chances: BTreeMap<Pos, f64>,
}

/// What the world remembers of its rivers and volcanoes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisasterSites {
    /// The cones awake now. A volcanic Natural Wonder is never listed.
    pub awake: BTreeSet<Pos>,
    /// The places that have been struck, with the severity.
    pub struck: BTreeSet<(Pos, u8)>,
}

impl DisasterSites {
    fn has_struck(&self, site: Pos, severity: u8) -> bool {
        self.struck.contains(&(site, severity))
    }

    fn strike(&mut self, site: Pos, severity: u8) {
        self.struck.insert((site, severity));
    }

    fn is_untouched(&self) -> bool {
        *self == Self::default()
    }
}

/// What a disaster can take from one kind of unit ([`Game::disaster_takes`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DisasterTakes {
    Life,
    LandHealth,
    ShipHealth,
    Nothing,
}

/// HP between a row's `MinHP` and `MaxHP`. The library adds a roll of their
/// difference to the lower one, so the top itself never comes up.
fn damage_roll(least: f64, most: f64, rng: &mut Rng) -> i32 {
    let (least, most) = (least as i32, most as i32);
    rng.randint(least, (most - 1).max(least))
}

/// `CITY_GARRISON` and `CITY_WALLS`, each rolled on its own.
fn garrison_and_walls_taken(rows: DisasterDamage, rng: &mut Rng) -> (i32, i32) {
    let mut taken = |[chance, least, most]: [f64; 3]| {
        if chance > 0.0 && rng.chance(chance) {
            damage_roll(least, most, rng)
        } else {
            0
        }
    };
    (taken(rows.city_garrison), taken(rows.city_walls))
}

/// `WORLD_CONGRESS_REQUEST_FOR_AID_DAMAGE_MIN`. The live turns that show what
/// counts as damage are in `docs/FIDELITY.md`, "Aid Requests are voted on".
const AID_DAMAGE_MIN: u32 = 4;

/// For saves: a world whose volcanoes sleep and whose rivers never rose.
pub(super) fn no_disaster_yet(sites: &DisasterSites) -> bool {
    sites.is_untouched()
}

impl Game {
    pub(super) fn damage_disaster_tile(&mut self, position: Pos, unit_damage: i32) {
        let stood = self.owners_of(&self.units_at(position));
        self.damage_tile_area(position, unit_damage, None);
        self.lost_among(stood);
    }

    /// One tile under one severity's `RandomEvent_Damages` rows, each rolled
    /// on its own: the improvement is destroyed or pillaged, the district
    /// pillaged with its buildings, one building pillaged, the civilians
    /// drowned and the land units or ships wounded, as the rows say.
    pub(super) fn strike_tile_by_rows(
        &mut self,
        position: Pos,
        rows: DisasterDamage,
        rng: &mut Rng,
    ) {
        self.strike_tile_in("", position, rows, rng);
    }

    /// [`Self::strike_tile_by_rows`] in a disaster of the class `kind`, which
    /// some leaders' units weather ([`Self::storm_harm`]).
    fn strike_tile_in(&mut self, kind: &str, position: Pos, rows: DisasterDamage, rng: &mut Rng) {
        let Some(tile) = self.map.get(position) else {
            return;
        };
        let (owner_city, district, was_pillaged) = (tile.owner_city, tile.district, tile.pillaged);
        // A Great Wall is pillaged and never destroyed; a Ski Resort is neither.
        // There is nothing on a National Park to hit.
        let improvement = tile.improvement.filter(|_| !is_unimproved(tile));
        let (improvement, can_go) = match improvement.map(|name| &self.rules.improvements[name]) {
            None => (false, false),
            Some(spec) if spec.disaster_resistant => (spec.unit_pillageable, false),
            Some(_) => (true, true),
        };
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
        let mut district_falls = false;
        if can_go && rng.chance(rows.improvement_destroyed) {
            let tile = self.map.tiles.get_mut(&position).unwrap();
            tile.improvement = None;
            tile.pillaged = false;
            struck = true;
        } else {
            district_falls = district.is_some() && rng.chance(rows.district_pillaged.max(lowland));
            if district_falls || (improvement && rng.chance(rows.improvement_pillaged.max(lowland)))
            {
                self.map.tiles.get_mut(&position).unwrap().pillaged = true;
                struck = true;
            }
        }
        if struck && !was_pillaged {
            self.tally_disaster_tile(position);
        }
        if let (Some(city_id), Some(district)) = (owner_city, district) {
            // One roll takes one building.
            let building_falls = rng.chance(rows.building_pillaged);
            if district_falls {
                if let Some(mut state) = self.defending_district_state(city_id, position) {
                    state.pillaged = true;
                    self.set_defending_district_state(city_id, state);
                }
                self.pillage_every_building(city_id, district, position);
            } else if building_falls {
                self.pillage_dearest_building(city_id, district, position);
            }
        }
        let units = self.units_at(position);
        let stood = self.owners_of(&units);
        // One roll of a row strikes every unit on the tile it is about.
        let mut strikes = |chance: f64| !stood.is_empty() && chance > 0.0 && rng.chance(chance);
        let civilians_die = strikes(rows.civilian_killed);
        let land_is_hit = strikes(rows.land_units[0]);
        let ships_are_hit = strikes(rows.naval_units[0]);
        for unit_id in units {
            let Some(unit) = self.units.get(&unit_id) else {
                continue;
            };
            let harm = self.storm_harm(kind, unit.owner, position);
            if harm == 0 {
                continue;
            }
            let [_, least, most] = match self.disaster_takes(unit.kind) {
                DisasterTakes::Life if civilians_die => {
                    self.hurt_by_disaster(unit_id, i32::MAX);
                    continue;
                }
                DisasterTakes::LandHealth if land_is_hit => rows.land_units,
                DisasterTakes::ShipHealth if ships_are_hit => rows.naval_units,
                _ => continue,
            };
            let damage = damage_roll(least, most, rng);
            self.hurt_by_disaster(unit_id, damage * harm);
        }
        if struck {
            self.scatter_aircraft_from(position);
        }
        self.lost_among(stood);
        if let Some(city_id) = self.city_at(position) {
            self.wound_city(city_id, rows, rng);
        } else if let Some(city_id) = owner_city.filter(|_| district.is_some()) {
            self.wound_defending_district(city_id, position, rows, rng);
        }
        if let Some(city_id) = at_work {
            if rng.chance(rows.citizen_killed) {
                self.disaster_population_loss(city_id, 1);
            }
        }
    }

    /// The buildings of this district that still stand, the dearest last. A
    /// building nothing pillages is among them.
    fn standing_buildings(&self, city_id: u32, district: Name, ground: Pos) -> Vec<Name> {
        let city = &self.cities[&city_id];
        let mut standing: Vec<Name> = city
            .buildings
            .iter()
            .filter(|building| !city.pillaged_buildings.contains(*building))
            .filter(|building| {
                self.rules.buildings[building]
                    .district
                    .is_some_and(|family| self.district_is_family(district, family))
            })
            .copied()
            .filter(|building| !self.stands_elsewhere(city, *building, ground))
            .collect();
        standing.sort_by_key_shared(|building| {
            (self.rules.buildings[building].cost.to_bits(), *building)
        });
        standing
    }

    /// A district that falls at one blow, to a disaster or to the unit that
    /// storms an Encampment, takes every building in it.
    pub(in crate::game) fn pillage_every_building(
        &mut self,
        city_id: u32,
        district: Name,
        ground: Pos,
    ) {
        let mut fallen = self.standing_buildings(city_id, district, ground);
        fallen.retain(|building| !self.rules.buildings[building].not_pillaged());
        self.pillage_buildings(city_id, fallen);
    }

    /// `BUILDING_PILLAGED` takes one building, the dearest that stands. Where
    /// that is one nothing pillages, the blow is spent, and so it is on a
    /// district with hit points of its own.
    fn pillage_dearest_building(&mut self, city_id: u32, district: Name, ground: Pos) {
        if self.district_has_defenses(district) {
            return;
        }
        let dearest = self.standing_buildings(city_id, district, ground).pop();
        if let Some(building) = dearest.filter(|b| !self.rules.buildings[b].not_pillaged()) {
            self.pillage_buildings(city_id, [building]);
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
        let (garrison, walls) = garrison_and_walls_taken(rows, rng);
        let city = self.cities.get_mut(&city_id).unwrap();
        city.hp = (city.hp - garrison).max(0);
        if city.wall_hp > 0 {
            city.wall_hp = (city.wall_hp - walls).max(0);
        }
    }

    /// The same from an Encampment, or another district with a garrison of its
    /// own: the library asks only whether the district struck has one
    /// (`648884`, `648690`).
    fn wound_defending_district(
        &mut self,
        city_id: u32,
        position: Pos,
        rows: DisasterDamage,
        rng: &mut Rng,
    ) {
        let Some(mut state) = self.defending_district_state(city_id, position) else {
            return;
        };
        let (garrison, walls) = garrison_and_walls_taken(rows, rng);
        state.hp = (state.hp - garrison).max(0);
        state.wall_hp = (state.wall_hp - walls).max(0);
        self.set_defending_district_state(city_id, state);
    }

    /// What a disaster's rows can take from a unit of this kind.
    ///
    /// `UNIT_KILLED_CIVILIAN` kills the units of the civilian class, religious
    /// ones among them, and passes over whoever retreats when captured
    /// (`647f40`). `UNIT_DAMAGE_LAND` and `UNIT_DAMAGE_NAVAL` wound the rest of
    /// their domain, support units too (`6482d4`). Neither reaches aircraft.
    pub(super) fn disaster_takes(&self, kind: Name) -> DisasterTakes {
        let spec = &self.rules.units[kind];
        match (spec.class.as_str(), spec.domain.as_deref()) {
            ("civilian" | "religious" | "espionage", _) => {
                if Self::unit_retreats_when_captured(kind.as_str()) {
                    DisasterTakes::Nothing
                } else {
                    DisasterTakes::Life
                }
            }
            (_, Some("air")) => DisasterTakes::Nothing,
            (_, Some("sea")) => DisasterTakes::ShipHealth,
            _ => DisasterTakes::LandHealth,
        }
    }

    /// How many times over a storm of the class `kind` hurts a unit of `owner`
    /// at `position`. `TRAIT_BLIZZARD_PREVENTION_*` keeps Russia's units whole in
    /// a blizzard and `TRAIT_HURRICANE_PREVENTION_*` Hojo's in a hurricane. The
    /// `_DOUBLE_DAMAGE_*` rows of the two double it for whoever is at war with
    /// them in their territory.
    pub(crate) fn storm_harm(&self, kind: &str, owner: usize, position: Pos) -> i32 {
        let weathers = |pid: usize| match kind {
            "blizzard" => self.owns_civ_unique(pid, "Russia"),
            "hurricane" => self.led_by_default(pid, "Japan", "LEADER_HOJO"),
            _ => false,
        };
        if weathers(owner) {
            return 0;
        }
        let land = self.map.get(position).and_then(|tile| tile.owner_city);
        let landlord = land.and_then(|city| self.cities.get(&city));
        match landlord.map(|city| city.owner) {
            Some(pid) if weathers(pid) && self.is_at_war(owner, pid) => 2,
            _ => 1,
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
        let spares = culprit.is_none();
        self.damage_tile_area_by(position, culprit, spares, |_, _| unit_damage);
    }

    /// [`Self::damage_tile_area`], with the damage each unit takes its own.
    /// `spares` leaves standing what no disaster may pillage; a nuclear strike
    /// does not, and the one in the logs took a Flood Barrier with its city.
    pub(super) fn damage_tile_area_by(
        &mut self,
        position: Pos,
        culprit: Option<usize>,
        spares: bool,
        unit_damage: impl Fn(&Game, &Unit) -> i32,
    ) {
        let Some(tile) = self.map.get(position) else {
            return;
        };
        let owner_city = tile.owner_city;
        let district = tile.district;
        let damageable = !is_unimproved(tile) || district.is_some();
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
                        && !(spares && spec.not_pillaged())
                })
                .filter(|building| {
                    !self.stands_elsewhere(&self.cities[&city_id], **building, position)
                })
                .cloned()
                .collect();
            self.pillage_buildings(city_id, buildings);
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
        kind: &str,
        position: Pos,
        spec: &DisasterSpec,
        severity: u8,
        protection: Option<&str>,
        rng: &mut Rng,
    ) -> bool {
        // Liang's Reinforced Materials keep the damage out and nothing else: the
        // library asks for them inside each kind of damage.
        if !self.disaster_immune(position, protection) {
            self.strike_tile_in(kind, position, spec.damage(severity), rng);
        }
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
        for (kind, chance) in [
            (Fertility::Science, spec.fertility_science_chance(severity)),
            (Fertility::Culture, spec.fertility_culture_chance(severity)),
        ] {
            if chance > 0.0 && rng.chance(chance) {
                self.fertilize_tile(position, kind);
                fertilized = true;
            }
        }
        fertilized
    }

    /// Permanent fertility left behind by a disaster. Land keeps what a storm's
    /// silt leaves; the sea and a mountain keep nothing.
    pub(super) fn fertilize_tile(&mut self, position: Pos, kind: Fertility) {
        if self
            .map
            .get(position)
            .is_none_or(|tile| self.rules.is_water(tile) || !self.rules.is_passable(tile))
        {
            return;
        }
        let tile = self.map.tiles.get_mut(&position).unwrap();
        let held = match kind {
            Fertility::Food => &mut tile.disaster_food,
            Fertility::Production => &mut tile.disaster_production,
            Fertility::Science | Fertility::Culture => {
                let held = if kind == Fertility::Science {
                    &mut tile.disaster_science
                } else {
                    &mut tile.disaster_culture
                };
                if f64::from(*held) < DISASTER_FERTILITY_CAP {
                    *held += 1;
                }
                return;
            }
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

    /// `RandomEvents.FertilityRemovalChance` of the last sea-level rise: how much
    /// of the fertility it finds a storm or a drought takes away, in percent.
    fn fertility_lost_percent(&self) -> i32 {
        match self.climate_phase {
            0..=4 => 0,
            5 => 15,
            6 => 30,
            _ => 45,
        }
    }

    /// A storm or a drought in a hot world takes fertility back (library
    /// `0xf8f5f0`, "Remove Fertility Chance"). Of each yield it takes that share:
    /// the whole points for certain, and what is left over by one roll.
    fn wither_tile(&mut self, position: Pos, rng: &mut Rng) {
        let percent = self.fertility_lost_percent();
        let Some(tile) = self.map.get(position).filter(|_| percent > 0) else {
            return;
        };
        let held = [
            tile.disaster_food as i32,
            tile.disaster_production as i32,
            i32::from(tile.disaster_science),
            i32::from(tile.disaster_culture),
        ];
        let lost = held.map(|points| {
            let share = points.max(0) * percent;
            let one_more = share % 100 > 0 && share % 100 > rng.below(100) as i32;
            share / 100 + i32::from(one_more)
        });
        if lost == [0; 4] {
            return;
        }
        let tile = self.map.tiles.get_mut(&position).unwrap();
        tile.disaster_food -= f64::from(lost[0]);
        tile.disaster_production -= f64::from(lost[1]);
        tile.disaster_science -= lost[2] as u8;
        tile.disaster_culture -= lost[3] as u8;
    }

    /// Damage everything under a storm's footprint that it has not struck yet.
    pub(super) fn strike_storm(&mut self, storm: &Storm, spec: &DisasterSpec) {
        let mut rng =
            self.disaster_rng(&storm.kind, storm.pos.0 as u64 ^ (storm.pos.1 as u64) << 8);
        for position in self.storm_footprint(storm.pos, spec.hexes(storm.severity)) {
            if storm.struck.contains(&position) {
                continue;
            }
            if self.water_and_wind_leave_fertility() {
                self.strike_disaster_tile(
                    &storm.kind,
                    position,
                    spec,
                    storm.severity,
                    None,
                    &mut rng,
                );
            } else {
                if !self.disaster_immune(position, None) {
                    let rows = spec.damage(storm.severity);
                    self.strike_tile_in(&storm.kind, position, rows, &mut rng);
                }
                self.wither_tile(position, &mut rng);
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
            flood: city.owned_tiles.iter().any(|position| {
                let rivers = self.map.floodplains_at(*position);
                rivers
                    .iter()
                    .any(|river| !self.cities_holding_back(river).is_empty())
            }),
            drought: self.keeps_its_food_in_a_drought(city),
            coast: self.city_building_effect(city, crate::name!("protect_coastal_lowlands")) > 0.0,
        }
    }

    /// Whether a drought takes no Food from `city`'s tiles (`2e87e4` in the
    /// game's library): a finished Aqueduct, Bath or Dam, pillaged or not, or a
    /// Stepwell the city can work that is not pillaged. No Governor's title
    /// does it: Reinforced Materials keeps things from being damaged.
    pub(super) fn keeps_its_food_in_a_drought(&self, city: &City) -> bool {
        let prevents = |effects: &BTreeMap<String, f64>| {
            effects.get("drought_protection").copied().unwrap_or(0.0) > 0.0
        };
        let mut districts = city.districts.0.iter();
        districts
            .any(|(name, plots)| !plots.is_empty() && prevents(&self.rules.districts[name].effects))
            || self.count_tiles_in_reach(city, |tile| {
                let improvement = tile.improvement.filter(|_| !tile.pillaged);
                improvement.is_some_and(|name| prevents(&self.rules.improvements[name].effects))
            }) > 0.0
    }

    /// The cities whose Dam or Great Bath holds back the river that floods
    /// `floodplain`: "Prevents damage from flooding of this river", all along
    /// it, whoever owns the ground. A pillaged Dam holds nothing back.
    fn cities_holding_back(&self, floodplain: &[Pos]) -> BTreeSet<u32> {
        let holds = |amount: Option<&f64>| amount.is_some_and(|amount| *amount > 0.0);
        floodplain
            .iter()
            .filter_map(|position| {
                let tile = self.map.get(*position)?;
                let dam = tile.district.is_some_and(|district| {
                    let spec = &self.rules.districts[district];
                    !tile.pillaged && holds(spec.effects.get("flood_protection"))
                });
                let bath = tile.wonder.is_some_and(|wonder| {
                    let spec = &self.rules.wonders[wonder];
                    holds(spec.effects.get("flood_immunity"))
                });
                (dam || bath).then_some(tile.owner_city).flatten()
            })
            .collect()
    }

    /// Whether the city that owns `position` takes no damage from floods while
    /// the water still comes: Egypt's Iteru and Liang's Reinforced Materials.
    fn unharmed_by_floods(&self, position: Pos) -> bool {
        let owner = self.map.get(position).and_then(|tile| tile.owner_city);
        owner.is_some_and(|city_id| {
            let city = &self.cities[&city_id];
            self.has_ability(city.owner, "iteru")
                || self.governor_effect(city.owner, city.id, crate::name!("disaster_immunity"))
                    > 0.0
        })
    }

    /// Resolve a flood over one river's whole floodplain. A Dam or the Great
    /// Bath anywhere on it prevents the damage all along it. Egypt's Iteru and
    /// Liang's Reinforced Materials do so on their own city's tiles. Every
    /// flood held back permanently adds the Great Bath's Faith to its own
    /// city's floodplains.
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
        let holding = self.cities_holding_back(positions);
        let kept = if holding.is_empty() {
            1.0
        } else {
            1.0 - spec.mitigated_fertility_loss
        };
        for position in positions.iter().copied() {
            let Some(tile) = self.map.get(position).filter(|tile| tile.is_floodplain()) else {
                continue;
            };
            let (food, production) = spec.feature_fertility(tile.feature, severity);
            if let Some(city_id) = tile.owner_city.filter(|city| holding.contains(city)) {
                let faith =
                    self.city_wonder_effect(&self.cities[&city_id], "mitigated_flood_faith");
                if faith > 0.0 {
                    self.map.tiles.get_mut(&position).unwrap().disaster_faith += faith;
                }
            }
            if holding.is_empty() && !self.unharmed_by_floods(position) {
                self.strike_tile_by_rows(position, rows, rng);
            }
            if !silt {
                continue;
            }
            for (kind, chance) in [(Fertility::Food, food), (Fertility::Production, production)] {
                if rng.chance(chance * kept) {
                    self.fertilize_tile(position, kind);
                }
            }
        }
        let owners: BTreeSet<usize> = holding.iter().map(|city| self.cities[city].owner).collect();
        for owner in owners {
            let first = "MOMENT_MITIGATED_RIVER_FLOOD";
            self.first_historic_moment(owner, "mitigated_river_flood", Some(first), None);
        }
    }

    /// Start drought effects on the supplied tiles. Aqueducts, Baths, and Dams
    /// prevent the -1 Food loss, but Civ VI still allows drought to pillage
    /// vulnerable improvements; Liang's Reinforced Materials prevents that
    /// environmental pillaging as well.
    pub fn resolve_drought(&mut self, positions: &[Pos], severity: u8, rng: &mut Rng) {
        let Some(spec) = self.rules.disasters.get("drought").cloned() else {
            return;
        };
        let rows = spec.damage(severity);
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
            let named = tile
                .improvement
                .is_some_and(|improvement| spec.improvements.contains(&improvement));
            if !immune && named {
                let fresh = !tile.pillaged;
                // Three in ten are gone for good in an extreme one.
                if rng.chance(rows.improvement_destroyed) {
                    tile.improvement = None;
                    tile.pillaged = false;
                } else {
                    tile.pillaged |= rng.chance(rows.improvement_pillaged);
                }
                if fresh {
                    self.tally_disaster_tile(position);
                }
            }
            self.wither_tile(position, rng);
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

    /// The occurrences a game of each severity, mildest first, that the
    /// intensity setting asks of a class before places and warming count.
    pub(super) fn shipped_occurrences(&self, spec: &DisasterSpec) -> Vec<f64> {
        let setting = self.disaster_intensity() as usize;
        let tiers = spec.severities.max(1);
        if let Some(row) = spec
            .per_intensity_tiers
            .get(setting)
            .filter(|row| row.len() == tiers as usize)
        {
            return row.clone();
        }
        // A class with the shipped per-setting rows reads them as written: the
        // fires' 4, 6, 10 and 15 are not the generic ladder's 3, 6, 10.5 and
        // 16.5. A ruleset without either weighs its severities 3:2:1 or 2:1.
        let total = spec
            .per_intensity
            .get(setting)
            .copied()
            .unwrap_or_else(|| spec.per_game * DISASTER_INTENSITY_SCALE[setting]);
        let weights = f64::from(tiers) * f64::from(tiers + 1) / 2.0;
        (0..tiers)
            .map(|tier| total * f64::from(tiers - tier) / weights)
            .collect()
    }

    /// Degrees the world has warmed. The game counts two to a climate point:
    /// the wheel of two recorded games widens by just that much.
    fn degrees_of_warming(&self) -> f64 {
        0.5 * self.global_co2_emissions() / self.co2_per_climate_point()
    }

    /// Where floods and eruptions can strike: every floodplain a civilization
    /// has laid eyes on, every volcano awake, and each volcano that is a
    /// Natural Wonder. The game names a river when it is first seen and counts
    /// it from then on.
    fn disaster_places(&self, class: &str) -> Vec<DisasterPlace> {
        let place = |tiles: Vec<Pos>, wonder| {
            tiles.iter().min().copied().map(|site| DisasterPlace {
                site,
                tiles,
                wonder,
            })
        };
        if class == "river_flood" {
            return self
                .map
                .floodplains()
                .iter()
                .filter(|river| river.iter().any(|position| self.seen_by_a_major(*position)))
                .filter_map(|river| {
                    let tiles = river
                        .iter()
                        .copied()
                        .filter(|position| self.map.tiles[position].is_floodplain())
                        .collect();
                    place(tiles, None)
                })
                .collect();
        }
        let mut wonders: BTreeMap<Name, Vec<Pos>> = BTreeMap::new();
        let mut places = Vec::new();
        for (position, tile) in self.map.tiles.iter() {
            let Some(feature) = tile.feature.filter(|_| self.volcano_active(*position)) else {
                continue;
            };
            if self.rules.features[&feature].natural_wonder {
                wonders.entry(feature).or_default().push(*position);
            } else {
                places.extend(place(vec![*position], None));
            }
        }
        places.extend(
            wonders
                .into_iter()
                .filter_map(|(feature, tiles)| place(tiles, Some(feature))),
        );
        places
    }

    fn seen_by_a_major(&self, position: Pos) -> bool {
        self.players
            .iter()
            .any(|player| player.is_major() && player.explored.contains(&position))
    }

    /// The disaster wheel: every disaster that could strike this turn, with
    /// the occurrences a game the world would see of it.
    ///
    /// Gathering Storm rolls ONCE a turn. Its log gives the roll, and each
    /// slice is `OccurrencesPerGame` of the chosen intensity:
    ///
    /// * **for every known river and every active volcano**, not for the map,
    ///   and three tenths wider there until that severity first strikes
    ///   (`RANDOM_EVENT_FIRST_TIME_OCCURRENCE_BOOST`);
    /// * for the whole map otherwise, in proportion to its tiles;
    /// * wider with each degree of warming, by [`DisasterSpec::warming`];
    /// * a whole number of the wheel's marks, ten to an occurrence, and what
    ///   the warming adds or takes is a whole number too.
    ///
    /// With no number fitted, those slices name 114 of the 120 disasters in
    /// three recorded games from the roll alone, and none on 145 turns that
    /// had none (2026-12-24; the runs are all on Small maps).
    fn disaster_wheel(&self) -> Vec<DisasterSlice> {
        let mut wheel = self.reactor_slices();
        let setting = self.disaster_intensity() as usize;
        let degrees = self.degrees_of_warming();
        let map_size = self.map.tiles.len() as f64 / STANDARD_MAP_TILES;
        // Whole tenths, cut before the warming and after it. 1e-9 keeps
        // 25.999… from losing one.
        let cut = |tenths: f64| (tenths + 1e-9).floor();
        for (class, spec) in self.rules.disasters.iter() {
            if !Self::script_disaster_allowed(self.map_script, class) {
                continue;
            }
            let shipped = self.shipped_occurrences(spec);
            let mut slice = |place: Option<&DisasterPlace>, row: &[f64]| {
                for (tier, occurrences) in row.iter().enumerate() {
                    let severity = tier as u8 + 1;
                    let count = place.map_or(map_size, |place| {
                        if self.disaster_sites.has_struck(place.site, severity) {
                            1.0
                        } else {
                            FIRST_STRIKE_BOOST
                        }
                    });
                    let cool = cut(10.0 * occurrences * count);
                    let warming = cool * spec.warming(severity) * degrees;
                    let per_game = (cool + cut(warming.abs()).copysign(warming)) / 10.0;
                    // In a world cooled far enough a slice is less than
                    // nothing. The host keeps it, so it gives room back.
                    if per_game != 0.0 {
                        wheel.push(DisasterSlice {
                            class: *class,
                            severity,
                            place: place.cloned(),
                            plant: None,
                            per_game,
                        });
                    }
                }
            };
            if !matches!(class.as_str(), "river_flood" | "volcanic_eruption") {
                slice(None, &shipped);
                continue;
            }
            for place in self.disaster_places(class) {
                let row = place
                    .wonder
                    .and_then(|feature| spec.natural_wonders.get(&feature)?.get(setting));
                slice(Some(&place), row.unwrap_or(&shipped));
            }
        }
        // Meteors fall no oftener in a warm world.
        let meteors = cut(10.0 * f64::from(self.meteor_showers_per_game()) * map_size);
        if meteors > 0.0 {
            wheel.push(DisasterSlice {
                class: Name::new("meteor_shower"),
                severity: 1,
                place: None,
                plant: None,
                per_game: meteors / 10.0,
            });
        }
        wheel
    }

    /// How wide the wheel is. One turn of it is a game's worth of turns. What
    /// the slices leave over is a turn without a disaster; a wheel they fill,
    /// late in a warm world, is as wide as they are.
    fn wheel_rim(&self, wheel: &[DisasterSlice]) -> f64 {
        let filled = wheel.iter().map(|slice| slice.per_game).sum::<f64>();
        filled.max(f64::from(self.max_turns))
    }

    /// Expected occurrences of one disaster class over a whole game played in
    /// the world as it stands, at the dial's frequency.
    #[cfg(test)]
    pub(super) fn disaster_rate(&self, class: &str) -> f64 {
        self.disaster_wheel()
            .iter()
            .filter(|slice| slice.class == class)
            .map(|slice| slice.per_game)
            .sum::<f64>()
            * self.disaster_frequency()
    }

    /// Disasters draw from a turn-keyed stream of their own so that adding or
    /// removing one never shifts the main RNG sequence.
    pub(super) fn disaster_rng(&self, class: &str, salt: u64) -> Rng {
        let mut key = 0xD15A_5732_0000_0000u64;
        for byte in class.as_bytes() {
            key = key.rotate_left(7) ^ u64::from(*byte);
        }
        Rng::new(self.seed ^ key ^ ((self.turn as u64) << 17) ^ salt)
    }

    /// Whether this volcano can erupt. Every cone starts the game asleep and
    /// wakes in its turn ([`Self::stir_volcanoes`]); a volcano that is a
    /// Natural Wonder is never asleep.
    ///
    /// The test is the shipped `Features_XP2.Volcano` flag.
    pub fn volcano_active(&self, position: Pos) -> bool {
        self.map.get(position).is_some_and(|tile| {
            self.rules.is_volcano(tile)
                && (self.disaster_sites.awake.contains(&position)
                    || tile
                        .feature
                        .is_some_and(|feature| self.rules.features[&feature].natural_wonder))
        })
    }

    /// Whether the volcanoes of this game, the Natural Wonders apart, ever
    /// erupt. The league's rules stop them at the lowest setting.
    pub fn volcanoes_erupt(&self) -> bool {
        self.disaster_frequency() > 0.0
            && self
                .rules
                .disasters
                .get("volcanic_eruption")
                .is_some_and(|spec| self.shipped_occurrences(spec).iter().any(|row| *row > 0.0))
    }

    /// One cone wakes, or one falls asleep. The game rolls once a turn (its
    /// library, `6454d0`), and each cone of the map stirs about twice a game:
    /// below `RealismSettings.PercentVolcanoesActive` the next one a
    /// civilization has seen wakes, and from there on one goes back to sleep.
    ///
    /// The percentage counts the volcanic Natural Wonders, which never sleep.
    /// A world far behind it catches up: the odds of a waking are doubled once
    /// the missing percent, times the cones seen, come to 200, and so on.
    fn stir_volcanoes(&mut self) {
        let mut wonders = BTreeSet::new();
        let mut cones = Vec::new();
        for (position, tile) in self.map.tiles.iter() {
            if !self.rules.is_volcano(tile) {
                continue;
            }
            match tile.feature {
                Some(feature) if self.rules.features[&feature].natural_wonder => {
                    wonders.insert(feature);
                }
                _ => cones.push(*position),
            }
        }
        if cones.is_empty() {
            return;
        }
        let awake = &self.disaster_sites.awake;
        let percent = 100 * (awake.len() + wonders.len()) / (cones.len() + wonders.len());
        let wanted = ACTIVE_VOLCANO_PERCENT[self.disaster_intensity() as usize];
        let falls_asleep = percent >= wanted;
        let mut odds = self.max_turns as usize / 2 / cones.len();
        let candidates: Vec<Pos> = if falls_asleep {
            awake.iter().copied().collect()
        } else {
            cones.retain(|position| self.seen_by_a_major(*position));
            let behind = (wanted - percent) * cones.len();
            if behind >= 200 {
                odds /= behind / 100;
            }
            cones.retain(|position| !awake.contains(position));
            cones
        };
        let mut rng = self.disaster_rng("volcanoes", 0);
        if candidates.is_empty() || rng.below(odds.max(1)) != 0 {
            return;
        }
        let chosen = candidates[rng.below(candidates.len())];
        if falls_asleep {
            self.disaster_sites.awake.remove(&chosen);
        } else {
            self.disaster_sites.awake.insert(chosen);
        }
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

    /// For each player, the citizens disasters have killed so far, and those
    /// and its pillaged buildings together.
    pub(super) fn disaster_harm(&self) -> Vec<(u32, u32)> {
        let mut harm = vec![(0, 0); self.players.len()];
        for (owner, losses) in &self.chronicle.disasters.losses {
            harm[*owner] = (losses.citizens, losses.citizens);
        }
        for city in self.cities.values() {
            harm[city.owner].1 += city.pillaged_buildings.len() as u32;
        }
        harm
    }

    /// `EMERGENCY_TRIGGER_PLAYER_LOSES_POP_TO_RANDOM_EVENT`: whoever this turn's
    /// disaster cost a citizen, and [`AID_DAMAGE_MIN`] citizens and buildings in
    /// all, may ask for aid.
    pub(super) fn let_the_stricken_ask(&mut self, before: &[(u32, u32)]) {
        let after = self.disaster_harm();
        for (pid, (then, now)) in before.iter().zip(after).enumerate() {
            if now.0 > then.0 && now.1 >= then.1 + AID_DAMAGE_MIN {
                self.ask_for_aid(pid, NativeCompetitionTrigger::RandomDisasterPopulationLoss);
            }
        }
    }

    /// One disaster that kills `citizens` of `city_id` and does nothing else.
    #[cfg(test)]
    pub(super) fn one_disaster_kills(&mut self, city_id: u32, citizens: i32) {
        let before = self.disaster_harm();
        self.disaster_population_loss(city_id, citizens);
        self.let_the_stricken_ask(&before);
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
            // Weather is not the civilization's doing: "Arabia: a drought ended".
            let text = format!("{}: {text}", self.civ_name(pid));
            self.note(pid, "World", text, Some(position));
        }
    }

    /// A volcano erupts. Everything inside the eruption radius is damaged, the
    /// features there are burned away, and the surviving land is fertilised
    /// into Volcanic Soil — which is why people keep farming next to volcanoes.
    pub fn resolve_eruption(&mut self, volcano: Pos, severity: u8) {
        self.erupt(volcano, severity);
        self.tally_disaster("volcanic_eruption");
        self.note_disaster(volcano, "a volcano erupted".to_string());
    }

    /// One tile of a volcano erupts. A two-tile wonder does it on both, and it
    /// is still one eruption.
    fn erupt(&mut self, volcano: Pos, severity: u8) {
        let feature = self.map.get(volcano).and_then(|tile| tile.feature);
        let Some(spec) = self.rules.disasters.get("volcanic_eruption") else {
            return;
        };
        let spec = spec.erupting_from(feature);
        let severity = severity.max(1);
        // An eruption reaches one ring. On the top two disaster-intensity
        // settings the worst ones may also harm the next, and enrich nothing there.
        let radius = spec.radius(severity);
        let further = if self.disaster_intensity() >= 3 {
            spec.outer_ring(severity)
        } else {
            0.0
        };
        let mut rng = self.disaster_rng(
            "volcanic_eruption",
            volcano.0 as u64 ^ ((volcano.1 as u64) << 8),
        );
        for position in self.wdisk(volcano, radius + i32::from(further > 0.0)) {
            if position == volcano {
                continue;
            }
            let Some(tile) = self.map.get(position) else {
                continue;
            };
            if !self.rules.is_passable(tile) {
                continue;
            }
            if self.wdist(volcano, position) > radius {
                if !self.disaster_immune(position, None) {
                    let rows = spec.damage(severity).on_the_outer_ring(further);
                    self.strike_tile_by_rows(position, rows, &mut rng);
                }
                continue;
            }
            // Beside it an eruption reaches bare ground or water, what a Builder
            // could clear (`Features.Removable`) and the soil of an earlier one.
            // Everything else it leaves alone: Floodplains, an Oasis, a Fissure,
            // a Natural Wonder.
            let reached = tile.feature.is_none_or(|feature| {
                feature == crate::name!("volcanic_soil")
                    || !self.rules.features[feature].chop.is_empty()
            });
            if !reached {
                continue;
            }
            let can_leave_soil = volcanic_soil_valid_terrain(tile);
            // The ash takes a Bonus resource with it, whoever holds the ground.
            if tile
                .resource
                .is_some_and(|resource| self.is_bonus(resource))
            {
                self.map.tiles.get_mut(&position).unwrap().resource = None;
            }
            let fertilized = self.strike_disaster_tile(
                "volcanic_eruption",
                position,
                &spec,
                severity,
                None,
                &mut rng,
            );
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
    }

    /// A river bursts its banks, over the whole of its floodplain. Dams, the
    /// Great Bath and Egypt's Iteru hold.
    fn flood_river(&mut self, floodplain: &[Pos], severity: u8, rng: &mut Rng) {
        self.resolve_flood(floodplain, severity, rng);
        self.tally_disaster("river_flood");
        if let Some(source) = floodplain.first() {
            self.note_disaster(*source, "a river flooded".to_string());
        }
    }

    /// A drought settles over featureless land and stays for several turns.
    fn trigger_drought(&mut self, severity: u8, rng: &mut Rng) {
        let Some(spec) = self.rules.disasters.get("drought").cloned() else {
            return;
        };
        // "Pick Drought Start Plot" (`5791e4` in the game's library) keeps the plots that
        // could dry up with every plot around them, and draws one of those.
        let radius = spec.radius(severity);
        let whole = 1 + 3 * radius as usize * (radius as usize + 1);
        let dries = |position: &Pos| self.a_drought_may_hold(&spec.terrains, *position);
        let sources: Vec<Pos> = (self.map.tiles.keys().copied())
            .filter(|source| dries(source))
            .filter(|source| {
                let ground = self.wdisk(*source, radius);
                ground.len() == whole && ground.iter().all(dries)
            })
            .collect();
        if sources.is_empty() {
            return;
        }
        let source = sources[rng.below(sources.len())];
        let tiles = self.wdisk(source, radius);
        self.resolve_drought(&tiles, severity, rng);
        self.droughts.push(Drought {
            tiles,
            severity,
            ends: self.turn + self.drought_turns(spec.duration(severity)),
        });
        self.tally_disaster("drought");
        self.note_disaster(source, "a drought set in".to_string());
    }

    /// Whether a drought may lie on `position` (`579108`): its own terrain, flat or Hills,
    /// with no feature, no river along it, no sea beside it and no storm on it.
    fn a_drought_may_hold(&self, terrains: &[Name], position: Pos) -> bool {
        self.map.get(position).is_some_and(|tile| {
            terrains.contains(&tile.terrain)
                && tile.feature.is_none()
                && tile.storm.is_none()
                && !tile.has_river()
                && !self.plot_borders(position, |beside| self.makes_a_coast(beside))
        })
    }

    /// The improvements a drought plunders, which nobody can build or repair while it lasts
    /// (`573934`, asked by both orders).
    pub(super) fn what_a_drought_plunders(&self) -> Option<&[Name]> {
        Some(&self.rules.disasters.get("drought")?.improvements)
    }

    /// `RandomEvents.Duration`, which only a drought runs by the cost scale:
    /// 5 and 10 turns are 2 and 5 at Online, 15 and 30 at Marathon.
    pub(super) fn drought_turns(&self, standard: u32) -> u32 {
        (self.game_speed.scale(f64::from(standard)).floor() as u32).max(1)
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
            // Another may still hold some of the same ground.
            let lasting = self.droughts.iter().flat_map(|drought| &drought.tiles);
            for position in lasting.filter(|position| drought.tiles.contains(position)) {
                if let Some(tile) = self.map.tiles.get_mut(position) {
                    tile.drought = true;
                }
            }
            if let Some(position) = drought.tiles.first().copied() {
                self.note_disaster(position, "a drought ended".to_string());
            }
        }
    }

    /// Spawn one of the four terrain-bound storm systems.
    fn trigger_storm(&mut self, class: &str, severity: u8, rng: &mut Rng) {
        // The game rolls its mild tornado and then makes none: a storm of one
        // plot asks for a start of no plots at all, which no plot is (library,
        // `577cf8`). Not one in eleven recorded games, where its row asks for
        // forty.
        if class == "tornado" && severity == 1 {
            return;
        }
        let Some(spec) = self.rules.disasters.get(class).cloned() else {
            return;
        };
        let sources: Vec<Pos> = self
            .map
            .tiles
            .iter()
            .filter(|(position, tile)| {
                spec.terrains.contains(&tile.terrain)
                    && (spec.hexes(severity) < 19 || self.a_great_storm_may_form(&spec, **position))
            })
            .map(|(position, _)| *position)
            .collect();
        if sources.is_empty() {
            return;
        }
        let storm = Storm {
            kind: class.to_string(),
            pos: sources[rng.below(sources.len())],
            heading: 0,
            severity,
            ends: self.turn + spec.duration(severity).max(1),
            struck: Vec::new(),
            forecast: StormForecast::default(),
        };
        self.tally_disaster(class);
        self.note_disaster(storm.pos, format!("{} formed", pretty(class)));
        self.strike_storm(&storm, &spec);
        self.mark_storm(&storm, &spec);
        self.storms.push(storm);
    }

    /// Whether a storm of nineteen plots may start at `position`, ground of its
    /// own: it asks for two such plots together, away from the map's edge. The
    /// others ask for the one (library, `577cf8` and `57c4f4`).
    fn a_great_storm_may_form(&self, spec: &DisasterSpec, position: Pos) -> bool {
        let beside = self.map.neighbors(position);
        beside.len() == 6
            && beside
                .iter()
                .any(|at| spec.terrains.contains(&self.map.tiles[at].terrain))
    }

    /// The tiles a storm covers where it stands. The three of the small ones
    /// are its own and the two on its north side, as the logged plots lie.
    fn storm_footprint(&self, center: Pos, hexes: u32) -> Vec<Pos> {
        match hexes {
            3 => std::iter::once(center)
                .chain(
                    [1, 2]
                        .into_iter()
                        .filter_map(|heading| self.map.compass_step(center, heading)),
                )
                .collect(),
            hexes => {
                let radius = (0..).find(|ring| 1 + 3 * ring * (ring + 1) >= hexes);
                self.wdisk(center, radius.unwrap_or(0) as i32)
            }
        }
    }

    /// Show the storm on the tiles it covers.
    fn mark_storm(&mut self, storm: &Storm, spec: &DisasterSpec) {
        for position in self.storm_footprint(storm.pos, spec.hexes(storm.severity)) {
            self.map.tiles.get_mut(&position).unwrap().storm = Some(Name::new(&storm.kind));
        }
    }

    /// The ways the wind can blow a storm on from here, each as likely as the
    /// next: two in five for each of the belt's own two winds and one in five
    /// for the third.
    ///
    /// Storms follow the Earth's wind belts, thirty degrees each: westward in
    /// the tropics and past the sixtieth parallels, eastward between. The wind
    /// leans towards the pole, and towards the equator beyond the sixtieth.
    /// Within five degrees of the equator the third never blows and the other
    /// two are even (`PrevailingWinds`).
    /// On the logged Small maps all 930 steps away from the rows where two
    /// belts meet go the belt's way, 2:2:1 (2026-12-24).
    fn winds(&self, position: Pos) -> Vec<Pos> {
        // `hex::DIRS`: east, then on round by north, west and south.
        const EAST: usize = 0;
        const WEST: usize = 3;
        let (_, latitude) = self.map.lon_lat(position);
        let belt = latitude.abs();
        let (straight, northern, southern) = if (30.0..60.0).contains(&belt) {
            (EAST, 1, 5)
        } else {
            (WEST, 2, 4)
        };
        let (leaning, other) = if (latitude >= 0.0) == (belt < 60.0) {
            (northern, southern)
        } else {
            (southern, northern)
        };
        let to = |heading| self.map.compass_step(position, heading);
        let own = [to(straight), to(leaning)];
        // A storm at the edge of the map takes one of the ways still open.
        if belt < 5.0 {
            own.into_iter().flatten().collect()
        } else {
            let all = [own[0], own[1], own[0], own[1], to(other)];
            all.into_iter().flatten().collect()
        }
    }

    /// What a step onto this tile takes from a storm's Movement.
    fn storm_step_cost(&self, position: Pos) -> i64 {
        if self.rules.is_water(&self.map.tiles[&position]) {
            1
        } else {
            2
        }
    }

    /// The chance that a storm now on the map strikes this tile next turn, over
    /// every way the wind may take it.
    pub(crate) fn storm_strike_chance(&self, storm: &Storm, position: Pos) -> f64 {
        if storm.ends <= self.turn.saturating_add(1) || storm.struck.contains(&position) {
            return 0.0;
        }
        let chance = |forecast: &StormTracks| forecast.chances.get(&position).copied();
        let forecast = storm
            .forecast
            .0
            .get_or_init(|| Arc::new(self.storm_tracks(storm)));
        if forecast.from == (storm.pos, storm.severity) {
            chance(forecast)
        } else {
            chance(&self.storm_tracks(storm))
        }
        .unwrap_or(0.0)
    }

    /// The tiles a storm may strike on its next move, each with its chance.
    ///
    /// Every tile one unit thinks of asks for its chance, so the ways the storm
    /// may go are laid out once, and each tile follows them until it is struck.
    fn storm_tracks(&self, storm: &Storm) -> StormTracks {
        /// One step of the wind: from a point of the way to the next one, if
        /// the storm has Movement left there, over one more place.
        struct Leg {
            from: usize,
            to: Option<usize>,
            place: usize,
            share: f64,
        }
        let from = (storm.pos, storm.severity);
        let Some(spec) = self.rules.disasters.get(&storm.kind) else {
            return StormTracks {
                from,
                chances: BTreeMap::new(),
            };
        };
        let movement = i64::from(spec.movement.max(1));
        let hexes = spec.hexes(storm.severity);
        let mut places: BTreeMap<Pos, usize> = BTreeMap::new();
        let mut points = 1;
        // By Movement spent, which every step adds to: a point is left only
        // when every leg into it is known.
        let mut ahead = BTreeMap::from([((0, storm.pos), 0)]);
        let mut legs: Vec<Leg> = Vec::new();
        // The storm can come to one place with more or less Movement left.
        let mut blows: BTreeMap<Pos, Vec<Pos>> = BTreeMap::new();
        while let Some(((spent, at), from)) = ahead.pop_first() {
            let winds = blows.entry(at).or_insert_with(|| {
                let mut winds = self.winds(at);
                winds.sort_unstable();
                winds
            });
            let share = 1.0 / winds.len() as f64;
            for ways in winds.chunk_by(|a, b| a == b) {
                let next = ways[0];
                let fresh = places.len();
                let place = *places.entry(next).or_insert(fresh);
                let spent = spent + self.storm_step_cost(next);
                let to = (spent < movement).then(|| {
                    *ahead.entry((spent, next)).or_insert_with(|| {
                        points += 1;
                        points - 1
                    })
                });
                legs.push(Leg {
                    from,
                    to,
                    place,
                    share: share * ways.len() as f64,
                });
            }
        }
        let mut under: BTreeMap<Pos, Vec<usize>> = BTreeMap::new();
        for (place, index) in &places {
            for position in self.storm_footprint(*place, hexes) {
                under.entry(position).or_default().push(*index);
            }
        }
        let mut covered = vec![false; places.len()];
        let mut arrives = vec![0.0; points];
        let chances = under
            .into_iter()
            .map(|(position, over)| {
                over.iter().for_each(|place| covered[*place] = true);
                arrives.fill(0.0);
                arrives[0] = 1.0;
                let mut struck = 0.0;
                for leg in &legs {
                    let chance = arrives[leg.from] * leg.share;
                    if covered[leg.place] {
                        struck += chance;
                    } else if let Some(to) = leg.to {
                        arrives[to] += chance;
                    }
                }
                over.iter().for_each(|place| covered[*place] = false);
                (position, struck)
            })
            .collect();
        StormTracks { from, chances }
    }

    /// Carry a storm through one turn: it spends its Movement, one at sea and
    /// two on land, and strikes everything it passes over.
    ///
    /// It strikes a tile once, however often it passes, over the two turns it
    /// moves; the ground it formed on it can strike again. The game rolls each
    /// of the event's damage rows once a tile struck: in 102 of the 104 logged
    /// turns whose only disaster was one storm, the rolls come to exactly that
    /// (2026-12-24).
    fn drive_storm(&mut self, storm: &mut Storm, spec: &DisasterSpec) {
        let mut rng = self.disaster_rng(
            &storm.kind,
            0x57_494E_4400 ^ storm.pos.0 as u64 ^ ((storm.pos.1 as u64) << 8),
        );
        storm.forecast = StormForecast::default();
        let mut movement = i64::from(spec.movement.max(1));
        while movement > 0 {
            let winds = self.winds(storm.pos);
            if winds.is_empty() {
                return;
            }
            let next = winds[rng.below(winds.len())];
            storm.heading = self
                .map
                .direction_to(storm.pos, next)
                .unwrap_or(storm.heading);
            storm.pos = next;
            movement -= self.storm_step_cost(next);
            self.strike_storm(storm, spec);
            for position in self.storm_footprint(next, spec.hexes(storm.severity)) {
                if !storm.struck.contains(&position) {
                    storm.struck.push(position);
                }
            }
        }
    }

    /// The rows a storm strikes by on `turn`. On its last one every chance is
    /// half what it was, of harm and of fertility alike (library, `57ba70`).
    fn storm_rows(&self, storm: &Storm, turn: u32) -> Option<DisasterSpec> {
        let spec = self.rules.disasters.get(&storm.kind)?;
        Some(if storm.ends <= turn + 1 {
            spec.on_a_storms_last_turn()
        } else {
            spec.clone()
        })
    }

    /// The HP a land unit expects to lose if this storm strikes it next turn.
    pub(crate) fn storm_damage_next_turn(&self, storm: &Storm) -> f64 {
        self.storm_rows(storm, self.turn + 1).map_or(0.0, |spec| {
            spec.damage(storm.severity).expected_land_damage()
        })
    }

    /// Drive every live storm on and dissipate the ones whose three turns are
    /// up.
    fn advance_storms(&mut self) {
        // Only last turn's footprints need clearing; sweeping the whole map to
        // erase a handful of markers is work proportional to the wrong thing.
        for storm in &self.storms.clone() {
            let Some(spec) = self.rules.disasters.get(&storm.kind).cloned() else {
                continue;
            };
            for position in self.storm_footprint(storm.pos, spec.hexes(storm.severity)) {
                self.map.tiles.get_mut(&position).unwrap().storm = None;
            }
        }
        let mut storms = std::mem::take(&mut self.storms);
        storms.retain(|storm| storm.ends > self.turn);
        for storm in &mut storms {
            let Some(spec) = self.storm_rows(storm, self.turn) else {
                continue;
            };
            self.drive_storm(storm, &spec);
            self.mark_storm(storm, &spec);
        }
        self.storms = storms;
    }

    /// One turn of Gathering Storm's random disasters: drive the storms
    /// already on the map, lift the droughts whose time is up, carry every
    /// fire one turn along (`game/fires.rs`), then spin the wheel
    /// ([`Self::disaster_wheel`]) for a new one. The turn the climate changes
    /// is the exception: the game rolls on a wheel of one that turn, and
    /// nothing new strikes.
    pub(super) fn process_disasters(&mut self, climate_changed: bool) {
        let before = self.disaster_harm();
        self.turn_the_wheel(climate_changed);
        self.let_the_stricken_ask(&before);
    }

    fn turn_the_wheel(&mut self, climate_changed: bool) {
        self.advance_storms();
        self.lift_expired_droughts();
        self.advance_fires();
        self.age_reactors();
        if self.max_turns == 0 || climate_changed {
            return;
        }
        self.stir_volcanoes();
        let wheel = self.disaster_wheel();
        if wheel.is_empty() {
            return;
        }
        let rim = self.wheel_rim(&wheel);
        // Chaos Monkey's dial spins it more often, or not every turn. At one,
        // the shipped game, it is one spin.
        let frequency = self.disaster_frequency();
        let spins = frequency.floor() as u64
            + u64::from(
                frequency.fract() > 0.0 && self.disaster_rng("dial", 0).chance(frequency.fract()),
            );
        for spin in 0..spins {
            let mut rng = self.disaster_rng("wheel", spin);
            let mut at = rng.f64() * rim;
            let struck = wheel.iter().find(|slice| {
                at -= slice.per_game;
                at < 0.0
            });
            if let Some(slice) = struck {
                self.strike(slice, &mut rng);
            }
        }
    }

    /// The disaster the wheel stopped on happens.
    fn strike(&mut self, slice: &DisasterSlice, rng: &mut Rng) {
        let severity = slice.severity;
        if let Some(city) = slice.plant {
            self.resolve_reactor_accident(city, severity);
            return;
        }
        if let Some(place) = &slice.place {
            self.disaster_sites.strike(place.site, severity);
            if slice.class == "river_flood" {
                self.flood_river(&place.tiles, severity, rng);
            } else {
                self.resolve_eruption(place.tiles[0], severity);
                for other in &place.tiles[1..] {
                    self.erupt(*other, severity);
                }
            }
            return;
        }
        match slice.class.as_str() {
            "drought" => self.trigger_drought(severity, rng),
            "forest_fire" | "jungle_fire" => self.trigger_fire(&slice.class, rng),
            "meteor_shower" => self.meteor_falls(rng),
            class => self.trigger_storm(class, severity, rng),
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

    /// What a Flood Barrier in `city` is charged for, to build and to keep:
    /// each lowland tile times the sea level. The host counts the tiles the sea
    /// has already taken and the City Center: 40 a tile a level on Online at
    /// levels 1, 7 and 8 and no more above 8, on 97 of 101 logged offers (the
    /// other four are one tile less than the board shows).
    pub(super) fn flood_barrier_units(&self, city: &City) -> f64 {
        let tiles = city
            .owned_tiles
            .iter()
            .filter(|position| {
                let tile = &self.map.tiles[position];
                tile.coastal_lowland > 0 || tile.submerged
            })
            .count();
        tiles as f64 * f64::from(1 + self.climate_phase)
    }

    /// One point of CO2 as the host's climate screen counts it, in our
    /// `co2_emissions`: a small map's first climate point is 750 there and
    /// 750,000 here.
    pub(crate) const CO2_PER_POINT: f64 = 1_000.0;

    /// The world's CO2. Carbon Recapture may take it below zero, and a world
    /// cooler than it began has fewer disasters: the host's total read -9,677
    /// in a logged game and its chance of a storm -3%.
    pub fn global_co2_emissions(&self) -> f64 {
        // A mirrored board carries the host's world total; its rivals'
        // emissions never cross, so the sum below would be ours alone.
        if let Some(total) = self
            .observed_climate
            .as_ref()
            .and_then(|climate| climate.co2_total)
        {
            return total;
        }
        let emitted = self
            .players
            .iter()
            .map(|player| player.co2_emissions)
            .sum::<f64>();
        emitted * (1.0 + self.co2_surcharge_pct() / 100.0)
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
            .filter(|(position, tile)| {
                // The sea leaves a City Center alone: 35 of 35 on lowland stayed
                // dry past their flood level, 29 of them without a barrier.
                tile.coastal_lowland == band
                    && !tile.submerged
                    && self.city_at(**position).is_none()
            })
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
            let tile = self.map.tiles.get_mut(&position).unwrap();
            tile.flooded = true;
            tile.pillage_road();
            self.damage_disaster_tile(position, 20);
        }
        for owner in protected_by_barrier {
            let first = "MOMENT_MITIGATED_COASTAL_FLOOD";
            self.first_historic_moment(owner, "mitigated_coastal_flood", Some(first), None);
        }
    }

    /// Take what the sea has made impossible out of a city's queue: work on
    /// the drowned tile itself, and a building whose District stood there and
    /// has no other of its kind left in the city. Called once the District is
    /// off the city's books.
    pub(super) fn drop_drowned_work(
        &mut self,
        city_id: u32,
        position: Pos,
        foundation: Option<Name>,
    ) {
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
        let district = foundation.map(|district| Item::District {
            district,
            pos: position,
        });
        let wonder = self.map.tiles[&position]
            .wonder_foundation
            .map(|wonder| Item::Wonder {
                wonder,
                pos: position,
            });
        // So is the work set aside on a building of a district that is gone: six
        // orders a flood had stopped came back at nothing in the logs.
        let shelved = self.rules.buildings.iter().filter_map(|(name, spec)| {
            let building = Item::Building { building: *name };
            let key = Self::item_progress_key(&building);
            (city.production_progress.contains_key(&key)
                && (spec.district).is_some_and(|home| !self.city_has_district_family(city, home)))
            .then_some(building)
        });
        let shelved: Vec<Item> = if city.production_progress.is_empty() {
            Vec::new()
        } else {
            shelved.collect()
        };
        for parked in district.into_iter().chain(wonder).chain(shelved) {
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

    /// The sea is about to take `position`. A City Center beside it that was
    /// inland stays so for the bonuses it already has.
    fn note_the_late_coast(&mut self, position: Pos) {
        for beside in self.nbrs(position) {
            let Some(id) = self.city_at(beside) else {
                continue;
            };
            let city = &self.cities[&id];
            let no_sea = !self.city_water(city).1;
            let no_water = !self.city_is_coastal(city);
            let no_port = !self.city_center_is_a_port(city);
            let lighthouse = no_water
                && city.buildings.iter().any(|name| {
                    let effects = &self.rules.buildings[name].effects;
                    effects.contains_key("coastal_city_housing")
                });
            let kept = &mut self.cities.get_mut(&id).unwrap().keepsakes;
            kept.sea_came_late |= i16::from(no_sea);
            kept.water_came_late |= i16::from(no_water);
            kept.port_came_late |= i16::from(no_port);
            kept.lighthouse_came_first |= i16::from(lighthouse);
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
                    // An Oppidum's strength goes under with it.
                    self.restore_other_defending_districts(city_id);
                }
                if let Some(wonder) = wonder {
                    self.lose_wonder(wonder);
                    self.cities
                        .get_mut(&city_id)
                        .unwrap()
                        .wonders
                        .remove(&Name::new(&wonder));
                    // The card in the place the Wonder gave goes with it.
                    self.trim_policies_to_slots(self.cities[&city_id].owner);
                }
                self.drop_drowned_work(city_id, position, foundation);
            }
            self.free_wonder_ground(position);
            self.note_the_late_coast(position);
            self.note_sunk_land(position);
            // Oil and Amber are at home in the sea too and stay. So does the
            // continent the land was part of.
            let stays = self.map.tiles[&position].resource.filter(|kind| {
                self.rules.resources[kind]
                    .terrain
                    .contains(&crate::name!("coast"))
            });
            let tile = self.map.tiles.get_mut(&position).unwrap();
            tile.terrain = crate::name!("coast");
            tile.feature = None;
            tile.hills = false;
            tile.resource = stays;
            tile.improvement = None;
            tile.pillaged = false;
            tile.district = None;
            tile.district_foundation = None;
            tile.wonder = None;
            tile.build_road(0);
            tile.coastal_lowland = 0;
            tile.flooded = false;
            tile.submerged = true;
            // Who may enter was settled while it was still land.
            tile.still_walked = true;
            // A river ends where the sea begins, for the land beside it too.
            tile.riverside = false;
            for beside in self.nbrs(position) {
                self.map.set_river_edge(position, beside, false);
            }
            // Whoever stood there stands there still, unhurt. Aircraft lost
            // their base.
            self.scatter_aircraft_from(position);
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
            .filter(|(position, tile)| {
                tile.coastal_lowland > 0
                    && !tile.submerged
                    && !tile.flooded
                    && flooded_bands.contains(&tile.coastal_lowland)
                    && self.city_at(**position).is_none()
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

    /// Only the native climate advances these layers. In a mirrored game the
    /// host already supplies the current terrain and ice on each plot.
    fn thaw_poles(&mut self, phase: u8) {
        let Some(index) = phase.checked_sub(1) else {
            return;
        };
        let thaw = self.map.polar_thaw.clone();
        let Some(layer) = thaw.get(usize::from(index)) else {
            return;
        };
        for &pos in layer {
            let Some(tile) = self.map.tiles.get(&pos) else {
                continue;
            };
            if tile.feature == Some(crate::name!("ice"))
                && self.map.polar_land.binary_search(&pos).is_ok()
            {
                self.uncover_polar_land(pos);
            } else if tile.feature == Some(crate::name!("ice")) {
                // Keep Coast and Ocean distinct, and apply the same city
                // housing rules as a shore opened by rising seas.
                if self.rules.is_water(tile) {
                    self.note_the_late_coast(pos);
                }
                self.map.tiles.get_mut(&pos).unwrap().feature = None;
            } else if tile.terrain == "snow" && tile.feature.is_none() {
                self.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("tundra");
            }
        }
    }

    /// The ice has melted off land nobody knew of. It is bare tundra, of no
    /// continent, and the sea round it is a shore's. No other land is beside
    /// it, so no city's water changes.
    fn uncover_polar_land(&mut self, pos: Pos) {
        let tile = self.map.tiles.get_mut(&pos).unwrap();
        tile.feature = None;
        tile.terrain = crate::name!("tundra");
        tile.resource = None;
        for beside in self.nbrs(pos) {
            let tile = self.map.tiles.get_mut(&beside).unwrap();
            if tile.terrain == "ocean" {
                tile.terrain = crate::name!("coast");
            }
        }
    }

    pub(super) fn apply_climate_phase(&mut self, phase: u8) {
        self.thaw_poles(phase);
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
        // The host strikes with one event a turn and a rise of the sea is one:
        // a world two points warmer in a turn has two rises on two turns. In
        // `civvis-t12-20261214T210129Z` the level went from 4 to 6 on turn 163
        // and the 3 m land flooded on turn 164.
        if self.climate_phase < target_phase {
            self.climate_phase += 1;
            self.apply_climate_phase(self.climate_phase);
        }
    }
}

mod reactors;

#[cfg(test)]
mod citizen_loss_tests;

#[cfg(test)]
mod drowned_work_tests;

#[cfg(test)]
mod eruption_tests;

#[cfg(test)]
mod flood_fertility_tests;

#[cfg(test)]
mod ice_tests;
#[cfg(test)]
mod late_coast_tests;
#[cfg(test)]
mod pillage_rolls_tests;
#[cfg(test)]
mod resistant_tests;

#[cfg(test)]
mod storm_harm_tests;

#[cfg(test)]
mod unit_harm_tests;

#[cfg(test)]
mod wheel_tests;
