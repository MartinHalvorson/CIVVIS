//! A whole city turned to another faith at one stroke: by a Rock Band's
//! Religious Rock, and by Jadwiga's `TRAIT_CULTURE_BOMB_CONVERTS_CITY`, "Poland's
//! majority religion becomes the dominant religion in cities that loses a tile to
//! a Polish Culture Bomb".
//!
//! The game does not clear the other faiths. It adds to the new one, on top of what
//! it had, all the Pressure the others have, one Citizen's share more in a city
//! whose Citizens cannot be halved, and 1. A Polish Culture Bomb does so twice
//! over. `docs/FIDELITY.md`, "What Poundmaker, Qin, Jadwiga and Gilgamesh were
//! never given", has the logged cities.

use super::*;

/// How often a Polish Culture Bomb adds the Pressure of one conversion.
const POLISH_BOMB: u32 = 2;

impl Game {
    /// `times` over, the Pressure that turns the city to `religion`. A city that
    /// follows it already is left as it is.
    pub(super) fn convert_city_outright(&mut self, cid: u32, religion: &str, times: u32) {
        let city = &self.cities[&cid];
        if self.city_religion(city) == Some(religion) {
            return;
        }
        let rest = city.atheist_pressure.max(0.0)
            + city
                .pressure
                .iter()
                .filter(|(faith, _)| faith.as_str() != religion)
                .map(|(_, pressure)| pressure.max(0.0))
                .sum::<f64>();
        let own = city
            .pressure
            .get(religion)
            .map_or(0.0, |pressure| pressure.max(0.0));
        // Half the Citizens, or the first whole one past half: that one stands
        // for a share of all the Pressure in the city.
        let citizens = city.pop.max(1);
        let past_half = f64::from(citizens % 2) * (rest + own) / f64::from(citizens);
        let added = (rest + past_half + 1.0) * f64::from(times);
        *self
            .cities
            .get_mut(&cid)
            .unwrap()
            .pressure
            .entry(religion.to_string())
            .or_insert(0.0) += added;
    }

    /// `owner`'s Culture Bomb took land from the cities of `losers`.
    pub(super) fn culture_bomb_converts(&mut self, owner: usize, losers: &BTreeSet<u32>) {
        if losers.is_empty() || !self.led_by_default(owner, "Poland", "LEADER_JADWIGA") {
            return;
        }
        let Some(religion) = self.majority_religion_of(owner).map(str::to_string) else {
            return;
        };
        for &loser in losers {
            self.convert_city_outright(loser, &religion, POLISH_BOMB);
        }
        self.check_religious_victory();
    }
}

#[cfg(test)]
mod tests;
