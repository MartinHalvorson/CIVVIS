//! What the sea does not change about the land it takes.
//!
//! A bonus that asks what terrain a plot is (`REQUIREMENT_PLOT_TERRAIN_TYPE_MATCHES`) is
//! answered when it reaches the plot, and not again when the plot becomes Coast. In 330
//! logged games Petra's desert and Russia's tundra went on paying after they had sunk, 411
//! readings of 411. A Lighthouse older than the flood brought no Food to the new Coast in
//! 847 readings, and one built or repaired since always did. Auckland paid on none of the
//! tiles sunk under its Suzerain and on all 1,206 readings of the others
//! (`docs/FIDELITY.md`, "Sunk land and what was handed out before").
//!
//! Whether a district lies by the sea is asked once as well, when the district is finished
//! or the bonus arrives. Nan Madol's Culture stayed away from each of the 45 districts that
//! came to the shore after both, and reached each of the 44 where one of the two was newer.

use super::tile_yields::CityTileBonuses;
use super::*;

/// What stands for Auckland among [`SunkLand::older`].
const AUCKLAND: &str = "Auckland";
const NAN_MADOL: &str = "Nan Madol";

/// A tile the sea took while a city held it. It says nothing once the tile has changed
/// hands ([`crate::world::Tile::still_walked`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SunkLand {
    pub pos: Pos,
    /// The terrain it was.
    pub was: Name,
    /// The buildings and Wonders that worked in the city at that moment, and Auckland's
    /// favor: these still take the tile for what it was.
    pub older: BTreeSet<Name>,
}

/// A finished district, City Center or Wonder that had no Coast in or beside its plot when
/// the sea took a tile next to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InlandDistrict {
    pub pos: Pos,
    /// Nan Madol's favor was there before the sea as well.
    pub nan_madol: bool,
}

/// What a city remembers of the floods.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LostLand {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tiles: Vec<SunkLand>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inland: Vec<InlandDistrict>,
}

impl LostLand {
    pub fn is_empty(&self) -> bool {
        self.tiles.is_empty() && self.inland.is_empty()
    }

    /// Was the district at `pos` finished before the sea came to it?
    pub(in crate::game) fn is_inland(&self, pos: Pos) -> bool {
        self.inland.iter().any(|district| district.pos == pos)
    }

    /// Does Nan Madol still take the district at `pos` for one off the coast?
    pub(in crate::game) fn is_inland_to_nan_madol(&self, pos: Pos) -> bool {
        (self.inland.iter()).any(|district| district.nan_madol && district.pos == pos)
    }

    /// Whatever can change in a kept record, for the stamps of kept yields.
    pub(in crate::game) fn stamp(&self, mut count: impl FnMut(usize)) {
        for land in &self.tiles {
            count(land.older.len());
        }
        if !self.inland.is_empty() {
            count(self.inland.len());
            count(self.inland.iter().filter(|at| at.nan_madol).count());
        }
    }
}

impl City {
    /// What the city remembers of the tile at `pos`, if the sea took it from this city.
    #[inline]
    pub(super) fn sunk_land_at(&self, pos: Pos, tile: &crate::world::Tile) -> Option<&SunkLand> {
        if !tile.still_walked {
            return None;
        }
        self.sunk_land.tiles.iter().find(|land| land.pos == pos)
    }
}

impl Game {
    /// The sea is about to take the tile at `pos`.
    pub(in crate::game) fn note_sunk_land(&mut self, pos: Pos) {
        self.note_inland_districts(pos);
        let tile = &self.map.tiles[&pos];
        let was = tile.terrain;
        let Some(id) = tile.owner_city.filter(|id| self.cities.contains_key(id)) else {
            return;
        };
        let city = &self.cities[&id];
        let works = |name: &&Name| self.still_hands_out(city, **name);
        let mut older: BTreeSet<Name> = (city.buildings.iter())
            .chain(city.wonders.keys())
            .filter(works)
            .copied()
            .collect();
        let auckland = Name::new(AUCKLAND);
        if self.still_hands_out(city, auckland) {
            older.insert(auckland);
        }
        let land = SunkLand { pos, was, older };
        self.cities.get_mut(&id).unwrap().sunk_land.tiles.push(land);
    }

    /// The districts beside `pos` that no Coast touches yet.
    fn note_inland_districts(&mut self, pos: Pos) {
        for beside in self.nbrs(pos) {
            let Some(id) = self.map.get(beside).and_then(|tile| tile.owner_city) else {
                continue;
            };
            let Some(city) = self.cities.get(&id) else {
                continue;
            };
            if !self.district_stands(city, beside)
                || self.on_or_by_the_coast(beside)
                || city.sunk_land.is_inland(beside)
            {
                continue;
            }
            let nan_madol = self.still_hands_out(city, Name::new(NAN_MADOL));
            let district = InlandDistrict {
                pos: beside,
                nan_madol,
            };
            let city = self.cities.get_mut(&id).unwrap();
            city.sunk_land.inland.push(district);
        }
    }

    /// Is there a finished district of `city` at `pos`, its center and Wonders included? A
    /// Wonder's plot counts from the day it is begun ([`Game::wonder_plots`]).
    fn district_stands(&self, city: &City, pos: Pos) -> bool {
        let tile = &self.map.tiles[&pos];
        tile.owner_city == Some(city.id)
            && (city.pos == pos
                || tile.district.is_some()
                || self.wonder_plots(city).any(|at| at == pos))
    }

    fn on_or_by_the_coast(&self, pos: Pos) -> bool {
        let coast = |at: Pos| {
            (self.map.get(at)).is_some_and(|tile| {
                tile.terrain == crate::name!("coast") || tile.terrain == crate::name!("lake")
            })
        };
        coast(pos) || self.nbrs(pos).into_iter().any(coast)
    }

    /// Does the building, the Wonder or the city-state still pay `city` what it did?
    fn still_hands_out(&self, city: &City, name: Name) -> bool {
        for minor in [AUCKLAND, NAN_MADOL] {
            if name == minor {
                return self.player_can_have_cs_bonus(city.owner)
                    && self.grants_city_state_unique_bonus(city.owner, minor);
            }
        }
        city.wonder_works(&name)
            || city.buildings.contains(&name)
                && !city.pillaged_buildings.contains(&name)
                && self.building_district_is_active(city, name)
    }

    /// Whatever stopped working is asked again when it works again, and so is a tile that
    /// has changed hands. A repair takes a turn at least, so once a turn is enough.
    pub(in crate::game) fn ask_sunk_land_again(&mut self, pid: usize) {
        for id in self.player_city_ids(pid) {
            let city = &self.cities[&id];
            if city.sunk_land.is_empty() {
                continue;
            }
            let mut kept = city.sunk_land.clone();
            kept.tiles.retain(|land| {
                let tile = &self.map.tiles[&land.pos];
                tile.still_walked && tile.owner_city == Some(id)
            });
            for land in &mut kept.tiles {
                land.older.retain(|name| self.still_hands_out(city, *name));
            }
            (kept.inland).retain(|district| self.district_stands(city, district.pos));
            if !self.still_hands_out(city, Name::new(NAN_MADOL)) {
                for district in &mut kept.inland {
                    district.nan_madol = false;
                }
            }
            if kept != city.sunk_land {
                self.cities.get_mut(&id).unwrap().sunk_land = kept;
            }
        }
    }

    /// The bonuses of `city` for a tile it lost to the sea: those that are older see the
    /// land it was, and what they pay for that is added to `yields` here.
    #[cold]
    #[inline(never)]
    pub(super) fn bonuses_for_sunk_land(
        &self,
        tables: &WorkedYieldTables,
        city: &City,
        bonuses: &CityTileBonuses,
        land: &SunkLand,
        yields: &mut Yields,
    ) -> CityTileBonuses {
        let mut asked = bonuses.clone();
        if land.older.contains(&Name::new(AUCKLAND)) {
            asked.auckland_production = 0.0;
        }
        asked.buildings = self.building_tile_yields(tables, city, Some(&land.older));
        asked.wonders = Self::wonder_tile_yields_of(tables, city, Some(&land.older));
        let older = (city.working_wonders()).filter(|(wonder, _)| land.older.contains(*wonder));
        for (wonder, _) in older {
            if let Some(row) = tables.wonder_tile_yields(*wonder) {
                yields.add(row.for_land(land.was));
            }
        }
        if bonuses.empire.mother_russia {
            self.add_mother_russia_plot(city, land.pos, land.was, yields);
        }
        asked
    }
}

#[cfg(test)]
mod tests;
