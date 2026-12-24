//! The Pressure of every faith in a rival city, as its banner shows it.
//!
//! A seat remembers a rival city's majority faith and nothing else, and its
//! decision view turned that into a flat 100 Pressure for the one faith. So
//! `planned_spreads` and every rule that prices a conversion saw a city one
//! Spread from turning where thousands of Pressure stood, and a city with our
//! followers in it looked like one without.
//!
//! Civilization VI hides none of this once a city is revealed: a click on the
//! banner's religion opens each faith's followers and Pressure
//! (`CityBannerManager.lua`, `GetReligionsInCity` and
//! `GetTotalPressureOnCity`), and they stay current in the fog. The live
//! bridge exports the same rows for every revealed city
//! (`CivvisReligionState.visibleCity`), so live games already had them.

use super::*;

impl Game {
    /// Give `shown`, a rival city on a seat's view, the Pressure it has now.
    /// A city that no longer stands keeps what the seat remembers. So does one
    /// on a board that mirrors a host, whose own rows are its evidence.
    pub(super) fn show_city_religion(&self, shown: &mut City) {
        if !self.host_observed.is_empty() {
            return;
        }
        let Some(city) = self.cities.get(&shown.id) else {
            return;
        };
        shown.pressure.clone_from(&city.pressure);
        shown.atheist_pressure = city.atheist_pressure;
    }
}

#[cfg(test)]
mod tests;
