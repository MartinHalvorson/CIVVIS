//! What the sea does not change about the land it takes.
//!
//! A bonus that asks what terrain a plot is (`REQUIREMENT_PLOT_TERRAIN_TYPE_MATCHES`) is
//! answered when it reaches the plot, and not again when the plot becomes Coast. In 330
//! logged games Petra's desert and Russia's tundra went on paying after they had sunk, 411
//! readings of 411. A Lighthouse older than the flood brought no Food to the new Coast in
//! 847 readings, and one built or repaired since always did. Auckland paid on none of the
//! tiles sunk under its Suzerain and on all 1,206 readings of the others
//! (`docs/FIDELITY.md`, "Sunk land and what was handed out before").

use super::tile_yields::CityTileBonuses;
use super::*;

/// What stands for Auckland among [`SunkLand::older`].
const AUCKLAND: &str = "Auckland";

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

impl City {
    /// What the city remembers of the tile at `pos`, if the sea took it from this city.
    #[inline]
    pub(super) fn sunk_land_at(&self, pos: Pos, tile: &crate::world::Tile) -> Option<&SunkLand> {
        if !tile.still_walked {
            return None;
        }
        self.sunk_land.iter().find(|land| land.pos == pos)
    }
}

impl Game {
    /// The sea is about to take the tile at `pos`.
    pub(in crate::game) fn note_sunk_land(&mut self, pos: Pos) {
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
        self.cities.get_mut(&id).unwrap().sunk_land.push(land);
    }

    /// Does the building, the Wonder or Auckland still pay `city` what it did?
    fn still_hands_out(&self, city: &City, name: Name) -> bool {
        if name == AUCKLAND {
            return self.player_can_have_cs_bonus(city.owner)
                && self.grants_city_state_unique_bonus(city.owner, AUCKLAND);
        }
        city.wonder_works(&name)
            || city.buildings.contains(&name)
                && !city.pillaged_buildings.contains(&name)
                && self.building_district_is_active(city, &name)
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
            kept.retain(|land| {
                let tile = &self.map.tiles[&land.pos];
                tile.still_walked && tile.owner_city == Some(id)
            });
            for land in &mut kept {
                land.older.retain(|name| self.still_hands_out(city, *name));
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
        if bonuses.mother_russia {
            Self::add_mother_russia_plot(land.was, yields);
        }
        asked
    }
}

#[cfg(test)]
mod tests;
