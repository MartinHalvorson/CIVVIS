//! Buildings that a raid, a Spy, a disaster or a bomb leaves pillaged, and which of a city's
//! Neighborhoods or Dams they stand in.
//!
//! `ELECTRONICSFACTORY_CULTURE` is a `Permanent` row. What it added stays with
//! the city when the factory is pillaged, and the repair adds it once more: 4,
//! 8, 12 and 16 Culture in Fukuoka (`docs/FIDELITY.md`, "An Electronics Factory
//! repaired pays more"). `HANGAR_BONUS_AIR_SLOTS` and `AIRPORT_BONUS_AIR_SLOTS` are
//! `Permanent` too.

use super::{City, Game};
use crate::name::Name;
use crate::Pos;

impl Game {
    /// Is `building` in another district of its kind than the one on `ground`? A city may
    /// have several Neighborhoods and Dams, and an order puts a building in the first that
    /// is complete (`docs/FIDELITY.md`, "A Shopping Mall stands in one Neighborhood").
    pub(in crate::game) fn stands_elsewhere(
        &self,
        city: &City,
        building: Name,
        ground: Pos,
    ) -> bool {
        let Some(family) = self.rules.buildings[building].district else {
            return false;
        };
        let mut homes = city.districts.iter();
        homes
            .find(|(kind, _)| self.district_is_family(**kind, family))
            .is_some_and(|(_, home)| *home != ground)
    }

    /// The building one pillage of the `district` on `ground` takes: the dearest of those
    /// that stand there unpillaged. The district itself falls once none is left.
    pub(crate) fn next_building_to_fall(
        &self,
        city: &City,
        district: Name,
        ground: Pos,
    ) -> Option<Name> {
        let cost = |building: &Name| self.rules.buildings[building].cost;
        (city.buildings.iter().copied())
            .filter(|building| !city.pillaged_buildings.contains(building))
            .filter(|building| {
                (self.rules.buildings[building].district)
                    .is_some_and(|family| self.district_is_family(district, family))
            })
            .filter(|building| !self.stands_elsewhere(city, *building, ground))
            .max_by(|a, b| cost(a).partial_cmp(&cost(b)).unwrap().then(a.cmp(b)))
    }

    /// `fallen` are pillaged in `city` from now on.
    pub(in crate::game) fn pillage_buildings(
        &mut self,
        city: u32,
        fallen: impl IntoIterator<Item = Name>,
    ) {
        let owner = self.cities[&city].owner;
        let electricity = self.players[owner]
            .techs
            .contains(&crate::name!("electricity"));
        let rules = self.rules.clone();
        for building in fallen {
            let held = self.cities.get_mut(&city).unwrap();
            if !held.pillaged_buildings.insert(building) {
                continue;
            }
            if electricity && building == crate::name!("electronics_factory") {
                held.keepsakes.electronics_left += 1;
            }
            let slots = rules.buildings[building].effects.get("air_slots");
            held.keepsakes.air_slots += slots.map_or(0, |slots| *slots as i16);
            self.tell_the_rinks_beside(city, building);
        }
    }
}

#[cfg(test)]
mod tests;
