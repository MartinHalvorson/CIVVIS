//! What each rival pays for each space project, dealt by the game's seed.
//!
//! `GameOptions::ai_space_project_cost_pct` (`gene_screen --rival-victory-pace`)
//! prices the space race for every handicapped rival alike. At one price the
//! chairs win at the live mean turn and never early: by turn 150 a rival's
//! exoplanet ship had left in 1% of 150 simulated games and in 32% of 39 live
//! Deity games against RHAI v5 (six players; 15 to 51% at 95%).
//!
//! Live, the time from one launch to the next is far from even. Satellite to
//! Moon took 3, 6 and 16 turns (the tenth, the middle and the ninetieth of 62
//! rivals) where the chairs took 8, 12 and 18, and a rival quick at one step is
//! not the quicker at another (correlation .16 over 26 rivals). So each rival is
//! dealt a price for each project by itself.
//!
//! The laser stations cost [`STATION_PRICE`] times as much: half of the live
//! ships fly at one light-year a turn to the end, and cheaper stations would put
//! every chair's ship on lasers.
//!
//! The deal rides on the yield curve ([`super::RivalYieldCurve::space_deal`]),
//! because a seat plans on a view with a seed of its own: read from
//! `Game::seed`, the price a rival plans with would not be the one it pays.
use super::rival_yield_curve::LEVELS;
use super::Game;
use crate::rules::space_race::LAUNCHES;

/// The log spread of the prices: what the live time from satellite to Moon
/// varies over what the chairs' did at one price.
const SPREAD: f64 = 0.57;

/// A laser station's price over a launch's.
const STATION_PRICE: f64 = 2.0;

impl Game {
    /// What `pid` pays for the space project `project` over the price the field
    /// is set; one in a game whose rivals are not dealt unlike.
    pub(super) fn dealt_space_price(&self, pid: usize, project: &str) -> f64 {
        let Some(deal) = self.ai_yield_curve.and_then(|curve| curve.space_deal) else {
            return 1.0;
        };
        let launch = LAUNCHES.iter().position(|&launch| launch == project);
        let place = launch.unwrap_or(LAUNCHES.len() + usize::from(project.starts_with("lagrange")));
        let mut draw = u64::from(deal) << 16 | (pid as u64) << 8 | place as u64;
        draw = (draw ^ (draw >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        draw = (draw ^ (draw >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        let level = LEVELS[((draw ^ (draw >> 31)) % LEVELS.len() as u64) as usize];
        let kind = if launch.is_some() { 1.0 } else { STATION_PRICE };
        kind * crate::math::exp(level * SPREAD)
    }
}
