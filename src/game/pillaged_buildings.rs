//! Buildings that a raid, a Spy, a disaster or a bomb leaves pillaged, and which of a city's
//! Neighborhoods or Dams they stand in.
//!
//! `ELECTRONICSFACTORY_CULTURE` is a `Permanent` row. What it added stays with
//! the city when the factory is pillaged, and the repair adds it once more: 4,
//! 8, 12 and 16 Culture in Fukuoka (`docs/FIDELITY.md`, "An Electronics Factory
//! repaired pays more").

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
        let city = self.cities.get_mut(&city).unwrap();
        for building in fallen {
            let paid_culture = electricity && building == crate::name!("electronics_factory");
            if city.pillaged_buildings.insert(building) && paid_culture {
                city.keepsakes.electronics_left += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests;
