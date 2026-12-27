//! What a seat's Rock Bands can read off a rival's districts.
//!
//! A decision view keeps rival cities without their buildings
//! (`public_city`), so a Theater Square, a University or a Shipyard never
//! offered a concert there and a band toured Wonders alone. Civilization VI
//! hides neither: `PlotToolTip.lua:502-511` lists the buildings of any
//! revealed district (`IsRevealed`, line 721), a rival's included, and
//! `SelectedUnit_Expansion2.lua:65-70` highlights every plot a selected band
//! can play. The live bridge reads those highlights
//! (`HostUnitFacts::concert_plots`); this gives a simulated seat the same.
//!
//! The highlights also show whose land is closed. A rival with Music
//! Censorship keeps every foreign Rock Band out, and its stages are not
//! highlighted. The live mirror reads that off the same list
//! (`mirror/band_closed_hosts.rs`), because a rival's policies are never
//! shown. A simulated seat was told nothing, so its bands walked to the
//! border and stood there: 31 refused steps a game over nine full games.

use super::*;

impl Game {
    /// The Tourism of every concert building of `city` in its `district`, and
    /// whether one of them stands unpillaged. A pillaged one opens no stage of
    /// its own and still counts in the sum, as in the shipped library (`af1bac`
    /// asks whether a band may play, `af22c0` what for).
    pub(in crate::game) fn concert_building_tourism(
        &self,
        city: &City,
        district: Name,
    ) -> (f64, bool) {
        let mut stage = (0.0, false);
        for building in &city.buildings {
            let spec = &self.rules.buildings[building];
            let Some(tourism) = spec.effects.get("rock_concert_tourism") else {
                continue;
            };
            if spec
                .district
                .is_some_and(|family| self.district_is_family(district, family))
            {
                stage.0 += tourism;
                stage.1 |= !city.pillaged_buildings.contains(building);
            }
        }
        stage
    }

    /// The concert value of each rival district on `view`, `pid`'s board, for
    /// a seat that can recruit a Rock Band or holds one. A district the seat
    /// has not revealed, or does not remember as one, is left out.
    pub(super) fn revealed_concert_halls(&self, pid: usize, view: &Game) -> BTreeMap<Pos, f64> {
        let tours = self.players[pid].civics.contains(&crate::name!("cold_war"))
            || view
                .units
                .values()
                .any(|unit| unit.owner == pid && unit.kind == "rock_band");
        if !tours {
            return BTreeMap::new();
        }
        let mut halls = BTreeMap::new();
        for city in self.cities.values() {
            if city.owner == pid || self.players[city.owner].is_minor {
                continue;
            }
            for (district, position) in &city.districts {
                let remembered = view
                    .map
                    .get(*position)
                    .is_some_and(|tile| tile.district == Some(*district));
                if !remembered || !self.players[pid].explored.contains(position) {
                    continue;
                }
                let (tourism, open) = self.concert_building_tourism(city, *district);
                if open {
                    halls.insert(*position, tourism);
                }
            }
        }
        halls
    }

    /// The rivals whose land is closed to `pid`'s Rock Bands, as pairs for
    /// [`Game::rock_band_barred_hosts`]. Read once the seat holds a band, and
    /// only of a rival with a stage the seat has revealed: a concert hall or
    /// a finished World Wonder. With no known stage there is no missing
    /// highlight to read.
    pub(super) fn hosts_closed_to_bands(
        &self,
        pid: usize,
        view: &Game,
    ) -> BTreeSet<(usize, usize)> {
        if !view
            .units
            .values()
            .any(|unit| unit.owner == pid && unit.kind == "rock_band")
        {
            return BTreeSet::new();
        }
        self.cities
            .values()
            .filter(|city| city.owner != pid && !self.players[city.owner].is_minor)
            .filter(|city| self.bars_foreign_rock_bands(city.owner, pid))
            .filter(|city| {
                city.owned_tiles
                    .iter()
                    .any(|position| view.concert_halls.contains_key(position))
                    || city.wonders.values().any(|position| {
                        self.players[pid].explored.contains(position)
                            && view
                                .map
                                .get(*position)
                                .is_some_and(|tile| tile.wonder.is_some())
                    })
            })
            .map(|city| (pid, city.owner))
            .collect()
    }
}

#[cfg(test)]
mod tests;
