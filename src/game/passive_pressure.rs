//! What a city's religion presses on the cities around it each turn.
//!
//! `docs/FIDELITY.md`, "What a city's religion exerts each turn", has the logged
//! games these numbers were read from.

use super::*;

#[cfg(test)]
mod tests;

/// `RELIGION_SPREAD_ADJACENT_PER_TURN_PRESSURE`, at Standard speed.
const PER_TURN: f64 = 1.0;
/// `RELIGION_SPREAD_HOLY_SITE_PRESSURE_MULTIPLIER`.
const HOLY_SITE: f64 = 2.0;
/// `RELIGION_SPREAD_HOLY_CITY_PRESSURE_MULTIPLIER`.
const HOLY_CITY: f64 = 4.0;

impl Game {
    /// Pressure `city` exerts a turn for the religion it follows, before that
    /// religion's beliefs, the city's Governor and its project.
    ///
    /// A Holy City's multiplier takes the place of its Holy Site's. A faster
    /// game presses harder, as each of its turns stands for more Standard ones;
    /// what a Trade Route carries does not follow the speed.
    pub(super) fn passive_pressure_base(&self, city: &City, religion: &str) -> f64 {
        let is_holy_city = self
            .religion_founder(religion)
            .and_then(|founder| self.players[founder].holy_city)
            == Some(city.id);
        let multiplier = if is_holy_city {
            HOLY_CITY
        } else if !self.city_has_active_district_family(city, crate::name!("holy_site")) {
            1.0
        } else if self.grants_city_state_unique_bonus(city.owner, "Jerusalem") {
            // Jerusalem's Suzerain has every city with a Holy Site count as a
            // Holy City (`TREAT_HOLY_SITES_AS_HOLY_CITIES`).
            HOLY_CITY
        } else {
            HOLY_SITE
        };
        PER_TURN * multiplier * 100.0 / f64::from(self.game_speed.cost_percent())
    }

    /// What a religion's beliefs add to that, in percent. Scripture
    /// (`SCRIPTURE_SPEAD_STRENGTH`) adds 25, and 25 more once the religion's
    /// founder has Printing.
    pub(super) fn belief_pressure_pct(&self, religion: &str) -> f64 {
        let printing = crate::name!("printing");
        let later =
            self.religion_belief_effect(religion, crate::name!("pressure_strength_printing_pct"));
        let founder_prints = later > 0.0
            && self
                .religion_founder(religion)
                .is_some_and(|founder| self.players[founder].techs.contains(&printing));
        self.religion_belief_effect(religion, crate::name!("pressure_strength_pct"))
            + if founder_prints { later } else { 0.0 }
    }
}
