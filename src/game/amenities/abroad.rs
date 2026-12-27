//! What a player's Builders improved on somebody else's land.
//!
//! A Suzerain's Builders may work its city-state's plots. A Mound's and a Ski
//! Resort's Amenity is handed to the improvement's `COLLECTION_OWNER_CITY`,
//! and an improvement on land that is not its builder's has no city of theirs:
//! the host gives the Amenity to the builder's Capital. In the logs a Capital
//! counts such Mounds together with its own, up to the usual one or two, goes
//! on counting them when another player becomes the Suzerain, and stops when
//! one is pillaged (docs/FIDELITY.md, "A Mound on a city-state's land").
//!
//! The Housing an improvement gains later, a Kampung's at Mass Production, goes
//! the same way ("Every leader replayed" there).

use super::*;

impl Game {
    /// `pid` has just improved `at`. Notes it if the plot is not its own, and
    /// that whatever the Temple of Artemis left there is gone.
    pub(in crate::game) fn note_improved_abroad(&mut self, pid: usize, at: Pos) {
        let own = self
            .map
            .get(at)
            .and_then(|tile| tile.owner_city)
            .and_then(|city| self.cities.get(&city))
            .is_some_and(|city| city.owner == pid);
        self.forget_the_temple_of_artemis(at);
        let abroad = &mut self.players[pid].improved_abroad;
        if !own && !abroad.contains(&at) {
            abroad.push(at);
        }
    }

    /// The plots of others' land on which something `pid` built stands unpillaged.
    pub(in crate::game) fn works_abroad(&self, pid: usize) -> impl Iterator<Item = &Tile> + '_ {
        let abroad = self.players[pid].improved_abroad.iter();
        abroad.filter_map(move |&at| {
            let tile = self.map.get(at)?;
            let own = tile
                .owner_city
                .and_then(|city| self.cities.get(&city))
                .is_some_and(|city| city.owner == pid);
            let stands = !own && !tile.pillaged && tile.improvement_owner == Some(pid);
            stands.then_some(tile)
        })
    }

    /// The Mounds and the Ski Resorts `pid` has standing on others' land, whose
    /// Amenities its Capital has.
    pub(in crate::game) fn amenity_works_abroad(&self, pid: usize) -> (usize, usize) {
        let names = AmenityNames::get();
        let mut works = (0, 0);
        for tile in self.works_abroad(pid) {
            if tile.improvement == Some(names.mound) {
                works.0 += 1;
            } else if tile.improvement == Some(names.ski_resort) {
                works.1 += 1;
            }
        }
        works
    }

    /// Whether the Amenity of `tile`'s improvement, or the Housing it gained later,
    /// goes to its builder's Capital and not to the city that has the plot.
    pub(in crate::game) fn pays_its_builder_abroad(&self, tile: &Tile) -> bool {
        let owner = tile
            .owner_city
            .and_then(|city| self.cities.get(&city))
            .map(|city| city.owner);
        tile.improvement_owner.is_some_and(|builder| {
            Some(builder) != owner
                && self
                    .players
                    .get(builder)
                    .is_some_and(|builder| builder.improved_abroad.contains(&tile.pos))
        })
    }

    /// The improvement at `at` is new, or has just been repaired, and asks anew
    /// whether the Temple of Artemis is near.
    pub(in crate::game) fn forget_the_temple_of_artemis(&mut self, at: Pos) {
        for player in self.players.iter_mut() {
            player.artemis_outlived.retain(|kept| *kept != at);
        }
    }

    /// The Temple of Artemis is about to go, razed or drowned. The host asks a
    /// Camp, Pasture or Plantation whether the Temple is near when one of the
    /// two is built and not when the Temple goes, so each that has its Amenity
    /// keeps it (docs/FIDELITY.md, "A Wonder razed or drowned").
    pub(in crate::game) fn outlive_the_temple_of_artemis(&mut self) {
        let Some(temple) = self.cities.temple_of_artemis() else {
            return;
        };
        let tables = amenity_rule_tables(&self.rules);
        let kept: Vec<(usize, Pos)> = self
            .wdisk(temple, tables.artemis_range)
            .into_iter()
            .filter_map(|at| {
                let tile = self.map.get(at)?;
                let row = tables.improvements.get_interned(tile.improvement?)?;
                let city = self.cities.get(&tile.owner_city?)?;
                (row.near_artemis && !tile.pillaged).then_some((city.owner, at))
            })
            .collect();
        for (owner, at) in kept {
            let outlived = &mut self.players[owner].artemis_outlived;
            if !outlived.contains(&at) {
                outlived.push(at);
            }
        }
    }
}

#[cfg(test)]
mod tests;
