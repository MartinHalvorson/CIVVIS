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

use super::*;

impl Game {
    /// The best concert building of `city` in its `district`: the Tourism a
    /// concert there plays for, or zero with none standing.
    pub(in crate::game) fn concert_building_tourism(&self, city: &City, district: Name) -> f64 {
        city.buildings
            .iter()
            .filter(|building| !city.pillaged_buildings.contains(*building))
            .filter(|building| {
                self.rules.buildings[building]
                    .district
                    .is_some_and(|family| self.district_is_family(district, family))
            })
            .filter_map(|building| {
                self.rules.buildings[building]
                    .effects
                    .get("rock_concert_tourism")
                    .copied()
            })
            .fold(0.0_f64, f64::max)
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
                let tourism = self.concert_building_tourism(city, *district);
                if tourism > 0.0 {
                    halls.insert(*position, tourism);
                }
            }
        }
        halls
    }
}

#[cfg(test)]
mod tests;
