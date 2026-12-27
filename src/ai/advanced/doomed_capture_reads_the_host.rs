//! `doomed-capture-reads-the-host`: a captured city that the host already reads
//! losing [`DOOMED_RATE`] Loyalty a turn or more is razed, under any victory
//! plan and at any size.
//!
//! `raze-a-doomed-capture` (v1, `DOOMED_CAPTURE_TURNS`) and the shipped
//! hopeless-occupation rule in `city_disposition_value` read a forecast made
//! from population pressure alone, clamped at -20, and they act only while
//! the plan is Conquest, Recovery, or a Domination seat's Expansion. Captures
//! made under a Science, Culture, Religion or Diplomacy plan were always
//! kept, and a developed city (v1 stops at a development of 50) was kept
//! under any plan.
//!
//! **Why (live, this host, T11/T12 runs of 12-11 and 12-12).** The host
//! exports the captured city's own Loyalty rate in the state frame the
//! keep-or-raze choice is made on. It ran a median 8 a turn below the
//! pressure forecast: the forecast leaves out the occupation grievances,
//! the city's Amenities and the clamp. Sixteen non-capital captures were
//! kept at a host reading of -15 a turn or worse. Eleven were lost within
//! two to eight turns, eight to a Free City revolt and three retaken by
//! their founder; three held; two games ended first. Of six kept between
//! -10 and -15, four held. Four cities were taken twice and lost twice
//! (Sidon, Cincinnati, Kostromskaya, Rouen). Examples:
//! - Prince `civvis-t11-20261212T093252Z`, Sidon t205, Diplomacy plan: the
//!   host read -27.9 a turn, the forecast -20. Kept at keep 20,821 against
//!   raze 20,600; a Free City at t209. Recaptured at t211, lost again at 213.
//! - `civvis-t11-20261212T023923Z`, Kingston t220, population 12: the host
//!   read -23.5 a turn. Kept; lost three turns later.
//! - `civvis-t11-20261212T071536Z`, Cincinnati t181, Science plan: the host
//!   read -20.4 a turn. Kept; lost six turns later. Recaptured, lost again.
//!
//! **The gene.** When the city we are disposing of reads [`DOOMED_RATE`] or
//! worse (`Game::city_loyalty_per_turn`: the host's own reading in a live
//! game, the full Loyalty model in a simulated one), the raze is worth
//! [`DOOMED_RAZE_VALUE`] more. At that rate even a full 100 Loyalty is gone
//! within seven turns, inside v1's `DOOMED_CAPTURE_TURNS`. That is enough to outweigh any
//! development, under any plan. The city must be one we may dispose of:
//! not a capital, not founded by a city-state, not one of ours, not
//! founded by an ally. A raze the host does not offer (original capitals,
//! former city-states) is never a candidate, so those cities are kept as
//! shipped.
//!
//! Off, nothing changes.

use super::*;

/// The host's Loyalty rate, a turn, at or below which a capture is doomed.
/// Of the non-capital captures kept at -15 or worse whose fate is known, 11
/// of 14 were lost within eight turns; of six kept between -10 and -15, four
/// held.
#[allow(non_snake_case)]
#[inline(always)]
pub(super) fn DOOMED_RATE() -> f64 { crate::ai::knobs::f(478, -15.0) }
/// What a raze of a doomed capture is worth over its keep. The keep's board
/// value includes the city's score and yields: a population 12 city reads
/// about 1,400 above its raze. This must outweigh any of it.
#[allow(non_snake_case)]
#[inline(always)]
pub(super) fn DOOMED_RAZE_VALUE() -> f64 { crate::ai::knobs::f(479, 5_000.0) }

impl AdvancedAi {
    /// The Loyalty rate that dooms `city_id`, a capture of ours waiting on
    /// its keep-or-raze choice, or `None` when the gene is off or the city
    /// holds. See the module documentation.
    pub(super) fn doomed_capture_rate(&self, g: &Game, pid: usize, city_id: u32) -> Option<f64> {
        if !self.doomed_capture_reads_the_host {
            return None;
        }
        let city = g.cities.get(&city_id)?;
        if city.owner != pid
            || city.captured_from.is_none()
            || city.is_capital
            || city.original_owner == pid
        {
            return None;
        }
        let founder = g.players.get(city.original_owner)?;
        if founder.is_minor || g.are_allied(pid, city.original_owner) {
            return None;
        }
        let rate = g.city_loyalty_per_turn(city);
        (rate.is_finite() && rate <= DOOMED_RATE()).then_some(rate)
    }

    /// The value a doomed capture adds to its raze: [`DOOMED_RAZE_VALUE`]
    /// when [`Self::doomed_capture_rate`] dooms the city, otherwise 0.
    pub(super) fn doomed_capture_raze_value(&self, g: &Game, pid: usize, city_id: u32) -> f64 {
        let Some(rate) = self.doomed_capture_rate(g, pid, city_id) else {
            return 0.0;
        };
        let city = &g.cities[&city_id];
        think!(self.journal(), Military, Detail,
               "{} is razed: it loses {:.1} Loyalty a turn", city.name, -rate;
               "doomed-capture-reads-the-host: the city reads {:.1} Loyalty a turn at {:.0} \
                (population pressure alone forecasts {:.1}); it revolts in {:.1} turns, \
                before any Governor or garrison can hold it",
               rate, city.loyalty,
               Self::population_loyalty_delta(g, pid, city_id),
               city.loyalty.max(0.0) / -rate);
        DOOMED_RAZE_VALUE()
    }
}

#[cfg(test)]
mod tests;
