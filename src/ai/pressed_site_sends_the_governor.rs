//! `pressed-site-sends-the-governor`: a settle site whose Loyalty forecast
//! fails only by what a Governor gives back is held by the Governor the
//! empire can send it, and that Governor goes as soon as the city stands.
//!
//! **Why.** The settle-site forecast (`settle_site_forecast_revolt`) founds
//! the city on a clone of the board and refuses the site when the new city
//! would revolt within forty turns. It prices the city with no Governor,
//! but every live seat appoints one by about turn 30, and
//! `loyalty-rate-alarm` (live) already moves a Governor to the city that
//! flips soonest each turn. An established Governor adds 8 Loyalty a turn
//! (`Expansion1_Governors.xml` IdentityPressure 8, the same 8
//! `Game::city_loyalty_per_turn` adds), so a colony losing 3 a turn at
//! founding gains 5 once one sits there.
//!
//! Live Standard games of 2026-12-10..13: 97 distinct sites were refused
//! before turn 100 for a forecast loss of 8 or less a turn (31 of them 4 or
//! less), in 38 of 63 games. Immortal civvis-20261212T171044Z refused
//! sites at -3.0 a turn ("revolting in about 34 turns") while its first
//! Settler stood beside the capital from turn 18 to turn 57 and its second
//! city came at turn 58; it lost to a Science victory at 210 with two
//! cities at turn 60 against the rivals' seven. Deity civvis-20261213T162503Z
//! refused ten sites at 4-8 a turn and held two Settlers in the field for
//! ninety turns with three cities.
//!
//! **What the gene does.**
//!
//! - **The forecast counts the Governor.** A site whose forecast loss leaves
//!   at least [`PRESSED_SITE_MARGIN`] once [`PRESSED_SITE_GOVERNOR_LOYALTY`]
//!   is added (a loss of 6 or less) is not refused for Loyalty while a
//!   Governor is free to go to it: unassigned, or seated in a city with 90
//!   Loyalty that keeps a non-negative rate without it, and more such
//!   Governors than ungoverned cities already losing Loyalty. Every other
//!   test of the site (fog, a hidden border, a rival's sphere, a raider)
//!   still applies, and a loss over 6 is refused as before. The margin is
//!   for the rival cities that grow beside the colony: the Firaxis seat of
//!   `duel_settlement_age.rs` founded Caracas at -5 and lost it with a
//!   Governor sent late.
//! - **The Governor goes at once.** `reassign_governor_for_loyalty` sends an
//!   established Governor only from a city 20 Loyalty above the target, so a
//!   colony at 100 losing 3 a turn waited seven turns for it. With the gene,
//!   a city of at most [`PRESSED_CITY_MAX_POP`] Population losing a Loyalty
//!   or more a turn may take a Governor from a city with
//!   [`PRESSED_SITE_SOURCE_LOYALTY`] Loyalty whose rate stays non-negative
//!   when it leaves, whatever the gap.
//!
//! Exactly the forecast and the reassignment as before with the gene off.

use super::*;

/// What an established Governor adds to its city's Loyalty a turn. See the
/// module.
pub(crate) const PRESSED_SITE_GOVERNOR_LOYALTY: f64 = 8.0;
/// The Loyalty a turn a site must keep once the Governor's is added, for the
/// rival cities that grow beside it: a forecast loss of 6 a turn or less is
/// held.
pub(crate) const PRESSED_SITE_MARGIN: f64 = 2.0;
/// A city this small that is losing Loyalty is a colony under press.
pub(crate) const PRESSED_CITY_MAX_POP: i32 = 4;
/// The Loyalty a city must hold to give its Governor up to a pressed colony;
/// the same 90 the ordinary reassignment asks.
pub(crate) const PRESSED_SITE_SOURCE_LOYALTY: f64 = 90.0;
/// A pressed colony is one losing at least this much Loyalty a turn.
pub(crate) const PRESSED_CITY_MIN_LOSS: f64 = 1.0;

impl BasicAi {
    /// Whether a site forecast at `rate` Loyalty a turn (negative: losing) is
    /// one a Governor of ours holds. False with the gene off.
    pub(crate) fn pressed_site_held_by_a_governor(&self, g: &Game, pid: usize, rate: f64) -> bool {
        self.pressed_site_sends_the_governor
            && rate < 0.0
            && rate + PRESSED_SITE_GOVERNOR_LOYALTY >= PRESSED_SITE_MARGIN
            && self.pressed_site_free_governors(g, pid) > self.pressed_cities_waiting(g, pid)
    }

    /// Governors of ours that could go to a new colony: unassigned, or seated
    /// in a city that gives them up (see
    /// [`Self::pressed_site_source_gives_up`]).
    pub(crate) fn pressed_site_free_governors(&self, g: &Game, pid: usize) -> usize {
        g.players[pid]
            .governor_roster
            .iter()
            .filter(|(governor, state)| {
                if g.turn < state.disabled_until {
                    return false;
                }
                // The Governors the reassignment itself keeps home.
                if self.curator_keeps_his_seat
                    && **governor == "pingala"
                    && state.promotions.contains("curator")
                {
                    return false;
                }
                if self.pingala_loyalty_runway.is_some() && **governor == "pingala" {
                    return false;
                }
                match state.city {
                    None => true,
                    Some(source) => {
                        self.capital_governor_may_depart(g, pid, governor)
                            && self.pressed_site_source_gives_up(g, pid, source)
                    }
                }
            })
            .count()
    }

    /// Cities of ours with no Governor that already lose Loyalty: each takes
    /// a free Governor before a new colony does.
    fn pressed_cities_waiting(&self, g: &Game, pid: usize) -> usize {
        g.player_city_ids(pid)
            .into_iter()
            .filter(|cid| {
                !g.players[pid].governors.contains(cid)
                    && g.cities
                        .get(cid)
                        .is_some_and(|city| g.city_loyalty_per_turn(city) < -f64::EPSILON)
            })
            .count()
    }

    /// Whether the city `source`, where one of our Governors sits, can give it
    /// up: ours, at [`PRESSED_SITE_SOURCE_LOYALTY`] or more, and still not
    /// losing Loyalty without the Governor's 8.
    fn pressed_site_source_gives_up(&self, g: &Game, pid: usize, source: u32) -> bool {
        g.cities.get(&source).is_some_and(|city| {
            city.owner == pid
                && city.loyalty >= PRESSED_SITE_SOURCE_LOYALTY
                && g.city_loyalty_per_turn(city) >= PRESSED_SITE_GOVERNOR_LOYALTY
        })
    }

    /// Whether the established Governor seated in `source` may leave for
    /// `target` although the ordinary 20-Loyalty cushion refuses: `target` is
    /// a pressed colony and `source` gives its Governor up. False with the
    /// gene off.
    pub(crate) fn pressed_city_calls_the_governor(
        &self,
        g: &Game,
        pid: usize,
        target: u32,
        source: Option<u32>,
    ) -> bool {
        if !self.pressed_site_sends_the_governor {
            return false;
        }
        let Some(source) = source else {
            return false;
        };
        g.cities.get(&target).is_some_and(|city| {
            city.owner == pid
                && city.pop <= PRESSED_CITY_MAX_POP
                && g.city_loyalty_per_turn(city) <= -PRESSED_CITY_MIN_LOSS
        }) && self.pressed_site_source_gives_up(g, pid, source)
    }
}

#[cfg(test)]
#[path = "pressed_site_sends_the_governor_tests.rs"]
mod tests;
