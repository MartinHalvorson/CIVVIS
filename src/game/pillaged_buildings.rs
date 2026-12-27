//! Buildings that a raid, a Spy, a disaster or a bomb leaves pillaged.
//!
//! `ELECTRONICSFACTORY_CULTURE` is a `Permanent` row. What it added stays with
//! the city when the factory is pillaged, and the repair adds it once more: 4,
//! 8, 12 and 16 Culture in Fukuoka (`docs/FIDELITY.md`, "An Electronics Factory
//! repaired pays more").

use super::Game;
use crate::name::Name;

impl Game {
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
