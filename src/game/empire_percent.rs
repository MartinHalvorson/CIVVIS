//! The percentages Civilization VI puts on an empire's whole Science and
//! Culture, not on any city's.
//!
//! Gathering Storm ships four. International Space Agency, Collective Activism
//! and Surrounded by Glory pay 5% for each city-state the player is Suzerain of
//! (`EFFECT_ADJUST_PLAYER_YIELD_MODIFIER_PER_TRIBUTARY`), and Antananarivo pays
//! its Suzerain 2% Culture for each Great Person earned, up to 30%
//! (`EFFECT_ADJUST_PLAYER_YIELD_MODIFIER_PER_EARNED_GREAT_PERSON`).
//!
//! None of them is a line of a city's ledger. They multiply the top bar's
//! figure: the cities' sum with the income paid to the player, Raj's among it.
//! In 110 live games every turn with one of the four agreed with that to the
//! rounding of the export, but for the turn a Raj was slotted: 387 with
//! Antananarivo, 173 as Pericles, 30 under International Space Agency and 19
//! under Collective Activism. With Raj, Peter's 130.1 Culture from cities and
//! 10 from Raj made 182.137 at 30%, and Pericles's 80.41 and 10 made 113.012
//! at 25%.
//!
//! A Research Alliance of the third level adds 10% to the member's Science the
//! same way (`research_alliance.rs`).

use super::*;

/// `TRAIT_CULTURE_PER_CITY_STATE_TRIBUTARY`, in percent.
const SURROUNDED_BY_GLORY: f64 = 5.0;
/// `MINOR_CIV_ANTANANARIVO_CULTURE_FROM_EARNED_GREAT_PEOPLE_BONUS`, in percent.
const ANTANANARIVO_PER_GREAT_PERSON: f64 = 2.0;
/// `YIELD_MODIFIER_PER_EARNED_GREAT_PERSON_MAXIMUM`, in percent.
const ANTANANARIVO_MOST: f64 = 30.0;

impl Game {
    /// Percent added to the Science and the Culture of all of `pid`'s empire,
    /// or `None` when it has no such percentage.
    fn empire_percent(&self, pid: usize) -> Option<(f64, f64)> {
        let player = self.players.get(pid).filter(|player| player.is_major())?;
        let science_each = self.policy_effect(pid, crate::name!("science_pct_per_suzerain"));
        let mut culture_each = self.policy_effect(pid, crate::name!("culture_pct_per_suzerain"));
        if self.has_ability(pid, "platos_republic") && self.surrounded_by_glory(pid) {
            culture_each += SURROUNDED_BY_GLORY;
        }
        let (mut science, mut culture) = (0.0, 0.0);
        if science_each != 0.0 || culture_each != 0.0 {
            let suzerain_of = self
                .players
                .iter()
                .filter(|minor| {
                    minor.alive && minor.is_city_state() && self.suzerain_of(minor.id) == Some(pid)
                })
                .count() as f64;
            science = science_each * suzerain_of;
            culture = culture_each * suzerain_of;
        }
        if !player.great_people.is_empty()
            && self.grants_city_state_unique_bonus(pid, "Antananarivo")
        {
            culture += (ANTANANARIVO_PER_GREAT_PERSON * player.great_people.len() as f64)
                .min(ANTANANARIVO_MOST);
        }
        science += self.research_alliance_percent(pid);
        (science != 0.0 || culture != 0.0).then_some((science, culture))
    }

    pub(crate) fn has_empire_percent(&self, pid: usize) -> bool {
        self.empire_percent(pid).is_some()
    }

    /// `pid`'s Science and Culture a turn, from the sum of its cities' and of
    /// what is paid to the player.
    pub(crate) fn with_empire_percent(&self, pid: usize, science: f64, culture: f64) -> (f64, f64) {
        match self.empire_percent(pid) {
            Some((more_science, more_culture)) => (
                science * (1.0 + more_science / 100.0),
                culture * (1.0 + more_culture / 100.0),
            ),
            None => (science, culture),
        }
    }

    /// What `shared` Culture from an ally adds to `pid`'s income. The library
    /// (`8ddeb4`) makes it a percentage of the finished total and adds that to
    /// the other percentages, so it is worth less the larger they are.
    pub(crate) fn culture_shared_by_an_ally(&self, pid: usize, shared: f64) -> f64 {
        match self.empire_percent(pid) {
            Some((_, more_culture)) => shared / (1.0 + more_culture / 100.0),
            None => shared,
        }
    }

    /// `pid`'s whole income a turn when its cities make `cities` between them.
    pub(crate) fn empire_yields(&self, pid: usize, cities: Yields) -> Yields {
        let mut total = self.player_income_yields(pid, true);
        total.add(cities);
        (total.science, total.culture) =
            self.with_empire_percent(pid, total.science, total.culture);
        total
    }

    /// What the percentages add to the cities and to the player's own income.
    /// Reads every city's yields, but only for an empire that has one.
    pub(crate) fn empire_percent_yields(&self, pid: usize) -> Yields {
        self.empire_percent_of(pid, || {
            let cities = self.player_city_ids(pid).into_iter();
            cities.map(|city| self.city_yields(city))
        })
    }

    /// [`Game::empire_percent_yields`] for a caller that has read the cities:
    /// `cities` are their yields in the order of `player_city_ids`, asked for
    /// only when the empire has a percentage.
    pub(crate) fn empire_percent_of<I: IntoIterator<Item = Yields>>(
        &self,
        pid: usize,
        cities: impl FnOnce() -> I,
    ) -> Yields {
        let Some((more_science, more_culture)) = self.empire_percent(pid) else {
            return Yields::default();
        };
        let mut paid = self.player_income_yields(pid, false);
        for city in cities() {
            paid.add(city);
        }
        Yields {
            science: paid.science * more_science / 100.0,
            culture: paid.culture * more_culture / 100.0,
            ..Yields::default()
        }
    }

    /// The Science of [`Game::player_yield_extras`] without what it takes to tell
    /// the Faith there, a census of every Great Person point.
    pub(crate) fn player_science_extras(&self, pid: usize) -> f64 {
        let science =
            self.player_income_yields(pid, false).science + self.empire_percent_yields(pid).science;
        debug_assert_eq!(science, self.player_yield_extras(pid).science);
        science
    }
}

#[cfg(test)]
mod tests;
