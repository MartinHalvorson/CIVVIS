//! What a nuclear detonation does to the ground under it, launched or not:
//! the fallout, the units and citizens it kills, the health and walls it takes
//! from a City Center (`detonate`), the Giant Death Robot's resistance to the
//! blast and to standing in what it leaves (`blast_damage`, `fallout_damage`),
//! and the work a city cannot do on contaminated ground
//! (`contamination_stops`).
//!
//! The shipped Civilopedia (`LOC_PEDIA_CONCEPTS_PAGE_NUKES_2`): "units
//! occupying the affected tiles are destroyed ... districts and buildings in
//! the affected tiles are also pillaged", over the whole blast radius. The one
//! exception is `GDR_WMD_RESISTANCE` (`Expansion2_UnitAbilities.xml`: `Blast`
//! 50, `Fallout` 100). What a City Center keeps is read off 80 of ours that
//! were ruined in live games: no health, no walls, and a center that has to be
//! repaired before anything heals (`docs/FIDELITY.md`, "A ruined City
//! Center"). Whom a blast kills and what fallout stops are read off live games
//! too ("Who a nuclear strike kills").

use super::*;

/// Damage a unit in the blast radius takes, before any resistance.
const BLAST_UNIT_DAMAGE: i32 = 100;

impl Game {
    /// Damage a detonation deals `unit`.
    pub(crate) fn blast_damage(&self, unit: &Unit) -> i32 {
        (BLAST_UNIT_DAMAGE - self.unit_resistance(unit, crate::name!("wmd_blast_resistance")))
            .max(0)
    }

    /// Damage `unit` takes for beginning its turn in fallout.
    pub(crate) fn fallout_damage(&self, unit: &Unit) -> i32 {
        let resisted = self.unit_resistance(unit, crate::name!("fallout_resistance"));
        Self::FALLOUT_UNIT_DAMAGE * (100 - resisted.clamp(0, 100)) / 100
    }

    fn unit_resistance(&self, unit: &Unit, effect: Name) -> i32 {
        self.rules.units[unit.kind]
            .effects
            .get_name(effect)
            .unwrap_or(0.0) as i32
    }

    /// A device goes off over `blast`. `culprit` is whose war it is counted in,
    /// if anybody's.
    pub(super) fn detonate(&mut self, blast: &[Pos], fallout_until: u32, culprit: Option<usize>) {
        // Counted first: nobody changes jobs between two tiles of one blast.
        let killed = self.citizens_at_work_on(blast);
        for &position in blast {
            self.detonate_tile(position, fallout_until, culprit);
        }
        for (cid, citizens) in killed {
            // The game refuses a loss that would leave nobody, and takes none of it
            // (`2f6498` in the shipped library).
            if let Some(city) = self.cities.get_mut(&cid).filter(|c| c.pop > citizens) {
                city.pop -= citizens;
            }
        }
        self.leave_contaminated_work(blast);
    }

    /// The citizens of each city who work `ground`, on the land or as
    /// specialists.
    fn citizens_at_work_on(&self, ground: &[Pos]) -> Vec<(u32, i32)> {
        self.cities_owning(ground)
            .into_iter()
            .map(|cid| {
                let city = &self.cities[&cid];
                let plan = self.city_citizen_plan(cid);
                let on_the_land = plan.worked_tiles.iter().filter(|pos| ground.contains(pos));
                let specialists = plan.specialists.iter().filter(|family| {
                    self.city_district_family_position(city, Name::new(family))
                        .is_some_and(|pos| ground.contains(&pos))
                });
                (cid, (on_the_land.count() + specialists.count()) as i32)
            })
            .collect()
    }

    fn cities_owning(&self, ground: &[Pos]) -> BTreeSet<u32> {
        let owner = |pos: &Pos| self.map.get(*pos).and_then(|tile| tile.owner_city);
        let mut cities: BTreeSet<u32> = ground.iter().filter_map(owner).collect();
        cities.retain(|cid| self.cities.contains_key(cid));
        cities
    }

    /// Whether any ground of `city` is contaminated.
    pub(super) fn city_has_fallout(&self, city: &City) -> bool {
        self.map_max_fallout_until() > self.turn
            && (self.fallout_at(city.pos)
                || city.owned_tiles.iter().any(|pos| self.fallout_at(*pos)))
    }

    /// Whether contamination keeps `city` from working on `item`: "Production
    /// cannot be applied to anything in tiles containing contamination"
    /// (`NUKES_3`). A contaminated City Center trains Builders alone, while a clean
    /// Harbor or Encampment goes on with its ships and soldiers.
    pub(super) fn contamination_stops(&self, city: &City, item: &Item) -> bool {
        let contaminated = |family: Name| {
            let pos = if family == "city_center" {
                Some(city.pos)
            } else {
                self.city_district_family_position(city, family)
            };
            pos.map(|pos| self.fallout_at(pos))
        };
        match item {
            Item::Unit { unit } | Item::Formation { unit, .. } => {
                let from = self.rules.units[*unit].requires_district;
                from.and_then(contaminated) == Some(true) || !self.has_training_place(city, *unit)
            }
            Item::Building { building } => {
                let home = self.rules.buildings[*building].district;
                home.map_or(Some(self.fallout_at(city.pos)), contaminated) == Some(true)
            }
            Item::Repair { repair, pos } if Self::is_ruined_wonder(city, *repair, *pos) => false,
            Item::District { pos, .. } | Item::Wonder { pos, .. } | Item::Repair { pos, .. } => {
                self.fallout_at(*pos)
            }
            Item::Project { project } => {
                let spec = &self.rules.projects[*project];
                let others = spec.alternate_districts.iter();
                let mut places = spec
                    .district
                    .into_iter()
                    .chain(others.map(|name| Name::new(name.as_str())))
                    .filter_map(contaminated)
                    .peekable();
                places.peek().is_some() && places.all(|hot| hot)
            }
            Item::Product { .. } => false,
        }
    }

    /// Cities drop the work that contamination of `ground` stops, and a city whose
    /// center was struck drops its whole list. What was paid into it is kept for when
    /// they take it up again.
    pub(super) fn leave_contaminated_work(&mut self, ground: &[Pos]) {
        for cid in self.cities_owning(ground) {
            let city = &self.cities[&cid];
            let Some(head) = city.queue.first().cloned() else {
                continue;
            };
            let center = ground.contains(&city.pos);
            let stopped: Vec<bool> = city
                .queue
                .iter()
                .map(|item| center || self.contamination_stops(city, item))
                .collect();
            let city = self.cities.get_mut(&cid).unwrap();
            let mut stops = stopped.iter();
            city.queue.retain(|_| !stops.next().unwrap());
            if stopped[0] {
                let leftover = Self::leftover_production(city);
                let paid = city.production - leftover;
                city.production_progress
                    .insert(Self::item_progress_key(&head), paid);
                city.production = leftover;
                if let Some(next) = city.queue.first().cloned() {
                    city.production += Self::take_saved_item_progress(city, &next);
                }
            }
        }
    }

    fn detonate_tile(&mut self, position: Pos, fallout_until: u32, culprit: Option<usize>) {
        if let Some(tile) = self.map.tiles.get_mut(&position) {
            tile.fallout_until = tile.fallout_until.max(fallout_until);
            // `WMDs.AffectRoutes`, a City Center's and Railroads included.
            tile.pillage_road();
        }
        self.damage_tile_area_by(position, culprit, false, |game, unit| {
            game.blast_damage(unit)
        });
        self.lose_the_work_on_buildings_at(position);
        self.ruin_wonder_at(position);
        if let Some(struck) = self.city_at(position) {
            let turn = self.turn;
            let palace = self.city_has_palace(&self.cities[&struck]);
            // Every building of the City Center, the Flood Barrier and the Walls
            // included. Pillaged Walls keep their room for Outer Defenses.
            let broken: Vec<Name> = (self.cities[&struck].buildings.iter().copied())
                .filter(|building| *building != "palace")
                .filter(|building| {
                    let home = self.rules.buildings[*building].district;
                    home.is_none_or(|district| district == "city_center")
                })
                .collect();
            let city = self.cities.get_mut(&struck).unwrap();
            city.repaid_buildings.extend(broken.iter().copied());
            city.pillaged_buildings.extend(broken);
            if palace {
                city.ruined.insert(crate::name!("palace"));
            }
            // The city's health and its Outer Defenses go: until its center is
            // repaired, whoever walks in takes it.
            city.wall_hp = 0;
            city.hp = 0;
            city.center_pillaged = true;
            city.last_attacked = turn;
            self.scatter_aircraft_from(position);
        }
    }

    /// A strike pillages each building of a district and then cancels the city's work
    /// on it, so nothing of the repair is done (`2b9b54` in the shipped library).
    fn lose_the_work_on_buildings_at(&mut self, position: Pos) {
        let Some((owner, district)) = self
            .map
            .get(position)
            .and_then(|tile| Some((tile.owner_city?, tile.district?)))
        else {
            return;
        };
        let Some(city) = self.cities.get(&owner) else {
            return;
        };
        let struck: Vec<Name> = (city.pillaged_buildings.iter().copied())
            .filter(|building| {
                let home = self.rules.buildings[*building].district;
                home.is_some_and(|family| self.district_is_family(district, family))
            })
            .collect();
        let city = self.cities.get_mut(&owner).unwrap();
        city.repaid_buildings.extend(struck);
    }

    fn ruin_wonder_at(&mut self, position: Pos) {
        let Some((owner, wonder)) = self
            .map
            .get(position)
            .and_then(|tile| Some((tile.owner_city?, tile.wonder?)))
        else {
            return;
        };
        let Some(city) = self.cities.get_mut(&owner) else {
            return;
        };
        if city.wonders.get(&wonder) == Some(&position) && city.ruined.insert(wonder) {
            // The card in the place the Wonder gave goes with it.
            let pid = city.owner;
            self.trim_policies_to_slots(pid);
        }
    }

    /// Whether `repair` at `pos` is one of `city`'s Wonders in ruins.
    pub(crate) fn is_ruined_wonder(city: &City, repair: Name, pos: Pos) -> bool {
        !city.ruined.is_empty()
            && city.ruined.contains(&repair)
            && city.wonders.get(&repair) == Some(&pos)
    }

    /// Whether `city` may repair its ruined `wonder`: the district it had to be
    /// built beside has to stand there whole, and so does the building it
    /// needed. The host offered the repair on every one of 3,430 city-turns that
    /// met this and on none of the 1,207 others. Contamination does not stop it.
    pub(super) fn wonder_repair_is_open(&self, city: &City, wonder: Name) -> bool {
        let spec = &self.rules.wonders[wonder];
        let beside = |family: Name| {
            self.nbrs(city.wonders[&wonder]).into_iter().any(|pos| {
                if family == "city_center" {
                    return pos == city.pos && !city.center_pillaged;
                }
                self.map.get(pos).is_some_and(|tile| {
                    tile.owner_city == Some(city.id)
                        && !tile.pillaged
                        && tile
                            .district
                            .is_some_and(|district| self.district_is_family(district, family))
                })
            })
        };
        let whole = |building: &Name| self.city_has_active_building_family(city, *building);
        spec.adjacent_district.is_none_or(beside)
            && spec.requires_buildings.iter().all(whole)
            && (spec.requires_any_buildings.is_empty()
                || spec.requires_any_buildings.iter().any(whole))
    }
}

#[cfg(test)]
mod tests;
