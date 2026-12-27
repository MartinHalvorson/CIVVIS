//! A rival's Production a turn, estimated from what our player can see.
//!
//! The game shows a rival's Score, Science and number of cities, and never its
//! Production. Up to #10702 our mod sent the Production all the same, and
//! `declaration-needs-production-parity` read it. Without a reading that rule
//! lets every war open.
//!
//! A seat seldom gets as far as asking it. Of four recorded six-player games
//! replayed with the rule off, one gave other orders: in
//! civvis-t12-20261222T152134Z (King, Domination) the seat turned four cities
//! to siege units for a war from turn 124. With the hidden figures taken out of
//! the log and this estimate in their place, all 478 replies of that game are
//! the ones it gave on the real figures.
//!
//! The estimate is a fit to 2,310 readings of rivals in 94 of our own games
//! (Prince to Deity, every tenth turn, two and six players), all from before
//! that change. Judged on games left out of the fit it explains 92% of the
//! variation in the logarithm of Production, with a median error of 21%, and
//! the rule's comparison comes out the same on it as on the real figure in
//! - 98% of the 1,305 six-player readings at Deity, and
//! - 93% of the 71 of those at peace with an army of .85 of the rival's or more.
//!
//! No estimate in a game of two civilizations: the rule stays without a
//! reading there. In 8,400 simulated King duels seats with it won 3.5 points
//! less than seats without it (z 3.2).

use super::super::AdvancedAi;
use crate::game::Game;
use crate::math::powf;

/// Production of one city at one Science and one Score, before the bonus of
/// the rival's difficulty, and the power of each figure.
const SCALE: f64 = 0.2344;
#[allow(non_snake_case)]
#[inline(always)]
fn BY_CITIES() -> f64 { crate::ai::knobs::f(177, 0.574) }
#[allow(non_snake_case)]
#[inline(always)]
fn BY_SCIENCE() -> f64 { crate::ai::knobs::f(178, 0.262) }
#[allow(non_snake_case)]
#[inline(always)]
fn BY_SCORE() -> f64 { crate::ai::knobs::f(179, 0.628) }

/// The Production a turn of a civilization with these public figures, paid
/// `bonus_pct` percent on top by its difficulty.
fn from_figures(bonus_pct: f64, cities: usize, science: f64, score: i64) -> f64 {
    (1.0 + bonus_pct / 100.0)
        * SCALE
        * powf(cities as f64, BY_CITIES())
        * powf(science, BY_SCIENCE())
        * powf(score as f64, BY_SCORE())
}

/// `rival`'s Production a turn from its public figures. `None` in a game of two
/// civilizations and where one of the figures is missing.
pub(super) fn estimate(g: &Game, rival: usize) -> Option<f64> {
    if g.players.iter().filter(|player| player.is_major()).count() <= 2 {
        return None;
    }
    let cities = g.observed_public_empire_stats.get(&rival)?.city_count?;
    let score = *g.observed_score.get(&rival)?;
    // The mirror leaves the correction at zero when the Science did not cross.
    let sent = g.observed_yield_adjustments.get(&rival)?.science != 0.0;
    let science = AdvancedAi::seat_science_per_turn(g, rival);
    (sent && cities > 0 && score > 0 && science > 0.0).then(|| {
        from_figures(
            g.handicap_yield_pct(rival).production,
            cities,
            science,
            score,
        )
    })
}

#[cfg(test)]
mod tests;
