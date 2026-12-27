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

    /// How many plots away the cities of `religion` press. Itinerant Preachers add
    /// 30%, in every city of the faith: the game asks its founder's belief
    /// (`0x9fe940` with the founder's religion), not the city's owner's.
    pub(super) fn pressure_range(&self, religion: &str) -> i32 {
        let farther = self.religion_belief_effect(religion, crate::name!("pressure_range_pct"));
        (RANGE * (1.0 + farther / 100.0)).floor() as i32
    }

    /// The religion `pid` founded presses for the turn that begins.
    ///
    /// The game does this once a round, on the founder's own turn (`0x9fcf24`):
    /// every city that follows the religion, whoever owns it, presses on the cities
    /// in its range and on those a Trade Route joins it to. A religion whose founder
    /// has left the game is therefore not spread this way any more.
    pub(super) fn process_pressure(&mut self, pid: usize) {
        if !self.cities.values().any(|city| !city.pressure.is_empty()) {
            return;
        }
        if let Some(religion) = self.players[pid].religion.clone() {
            let cities: Vec<u32> = self.cities.keys().copied().collect();
            // Exodus of the Evangelists pays for the first time each city takes
            // the founder's religion.
            let before = self.religions_of(&cities);
            for &source in &cities {
                self.press_from(source, &religion, &cities);
            }
            self.award_conversion_era_score(&before);
            self.answer_for_turned_holy_cities(&before);
        }
        self.check_religious_victory();
    }

    /// `source` presses `religion` on `cities`, if that is what it follows: its own
    /// pressure on those in range, and what a Trade Route carries on its far end, 1
    /// to the route's destination and 0.5 back to its origin.
    fn press_from(&mut self, source: u32, religion: &str, cities: &[u32]) {
        let city = &self.cities[&source];
        if self.city_religion(city) != Some(religion) {
            return;
        }
        let local =
            self.governor_effect(city.owner, source, crate::name!("religious_pressure_pct"))
                + self.city_active_project_effect(city, "religious_pressure_pct");
        let strength = self.passive_pressure_base(city, religion)
            * (1.0 + self.belief_pressure_pct(city, religion) / 100.0)
            * (1.0 + local / 100.0);
        let range = self.pressure_range(religion);
        let mut pressed: Vec<(u32, f64)> = cities
            .iter()
            .filter(|target| **target != source)
            .filter(|target| self.wdist(city.pos, self.cities[target].pos) <= range)
            .map(|target| (*target, strength))
            .collect();
        let parameters = &self.rules.parameters;
        for route in &self.routes {
            let (target, share) = if route.origin == source {
                let share = parameters.religion_spread_trade_route_pressure_for_destination;
                (route.dest, share)
            } else if route.dest == source {
                let share = parameters.religion_spread_trade_route_pressure_for_origin;
                (route.origin, share)
            } else {
                continue;
            };
            if self.cities.contains_key(&target) {
                pressed.push((target, share * self.leader_route_pressure(route.owner)));
            }
        }
        pressed.retain(|(target, _)| {
            let target = &self.cities[target];
            !self.city_ignores_foreign_religion(target, religion)
                && !self.religious_alliance_blocks_pressure(target, religion)
        });
        for (target, amount) in pressed {
            let rows = &mut self.cities.get_mut(&target).unwrap().pressure;
            if let Some(held) = rows.get_mut(religion) {
                *held += amount;
            } else {
                rows.insert(religion.to_string(), amount);
            }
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
