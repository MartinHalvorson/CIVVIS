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
/// `RELIGION_SPREAD_ADJACENT_CITY_DISTANCE`.
const RANGE: f64 = 10.0;
/// `ALLIANCE_ADD_RELIGIOUS_PRESSURE`, in percent, and the Level it takes.
const ALLIED_PCT: f64 = 20.0;
const ALLIED_LEVEL: i32 = 3;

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

    /// What the religion's beliefs add to that, in percent. Scripture
    /// (`SCRIPTURE_SPEAD_STRENGTH`) adds 25, and 25 more with Printing.
    ///
    /// The belief is the founder's own (`COLLECTION_OWNER`), so only the founder's
    /// cities press harder for it, not every city of the faith.
    pub(super) fn belief_pressure_pct(&self, city: &City, religion: &str) -> f64 {
        if self.religion_founder(religion) != Some(city.owner) {
            return 0.0;
        }
        let printing = crate::name!("printing");
        let later =
            self.religion_belief_effect(religion, crate::name!("pressure_strength_printing_pct"));
        let prints = later > 0.0 && self.players[city.owner].techs.contains(&printing);
        self.religion_belief_effect(religion, crate::name!("pressure_strength_pct"))
            + if prints { later } else { 0.0 }
    }

    /// How many plots away `city` presses. Itinerant Preachers add 30%, in the
    /// founder's own cities like Scripture.
    pub(super) fn pressure_range(&self, city: &City, religion: &str) -> i32 {
        let farther = if self.religion_founder(religion) == Some(city.owner) {
            self.religion_belief_effect(religion, crate::name!("pressure_range_pct"))
        } else {
            0.0
        };
        (RANGE * (1.0 + farther / 100.0)).floor() as i32
    }

    /// What a Level 3 Religious Alliance multiplies the pressure of `presser`'s
    /// cities on `target` by, whatever faith they carry: "Bonus Religious Pressure
    /// in cities with no followers of your ally's Religion".
    pub(super) fn allied_pressure(&self, presser: usize, target: &City) -> f64 {
        let ally = self.alliance_partner(presser, "religious", ALLIED_LEVEL);
        let faith = ally.and_then(|ally| self.players[ally].religion.as_deref());
        if faith.is_some_and(|faith| self.religious_followers_in_city(target, faith) <= 0.0) {
            1.0 + ALLIED_PCT / 100.0
        } else {
            1.0
        }
    }

    /// Whether Moksha's Citadel of God keeps `religion` out of `city`: "City
    /// ignores religious pressure from Religions not founded by the Governor's
    /// player". A player that founded none is not kept from any.
    ///
    /// The pressure of cities and Trade Routes asks this, and what a
    /// theological kill or a Great Person under Vatican City adds, which goes
    /// through one function (`0x9fc9c0`). A Missionary's spread and an
    /// Emergency's burst do not.
    pub(super) fn city_ignores_foreign_religion(&self, city: &City, religion: &str) -> bool {
        self.players[city.owner]
            .religion
            .as_deref()
            .is_some_and(|founded| founded != religion)
            && self.citadel_of_god(city)
    }

    /// Whether `city` has an established Moksha with Citadel of God.
    pub(super) fn citadel_of_god(&self, city: &City) -> bool {
        self.governor_effect(
            city.owner,
            city.id,
            crate::name!("ignore_foreign_religious_pressure"),
        ) > 0.0
    }
}
