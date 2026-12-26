//! What a city's next tile costs in Culture.
//!
//! The shipped database gives three numbers, `CULTURE_COST_FIRST_PLOT` 10,
//! `CULTURE_COST_LATER_PLOT_MULTIPLIER` 6 and `CULTURE_COST_LATER_PLOT_EXPONENT`
//! 1.3, and not how they combine. Measured on 604 tiles of live games
//! (docs/FIDELITY.md, "What a city's next tile costs in Culture"):
//!
//! - the exponent is over the multiplier too, `10 + (6 × grown)^1.3`;
//! - the price follows the game speed, so it is half of that at Online;
//! - `grown` is the tiles this city's own Culture has taken. A tile bought
//!   with Gold does not raise the price of the next one, nor does one that came
//!   free: Russia's opening five, a finished Wonder's two, a Lavra's.

use super::*;
#[allow(unused_imports)]
use crate::chipcheck::{ChipCmp as _, PlatMath as _};

/// `CULTURE_COST_FIRST_PLOT`.
const FIRST_PLOT: f64 = 10.0;
/// `CULTURE_COST_LATER_PLOT_MULTIPLIER`.
const LATER_PLOT_MULTIPLIER: f64 = 6.0;
/// `CULTURE_COST_LATER_PLOT_EXPONENT`.
const LATER_PLOT_EXPONENT: f64 = 1.3;

impl Game {
    /// Culture a city pays for its next tile once its Culture has already
    /// taken `grown` of them.
    pub(super) fn border_tile_price(&self, grown: u32) -> f64 {
        let later = (LATER_PLOT_MULTIPLIER * f64::from(grown)).pm_powf(LATER_PLOT_EXPONENT);
        self.game_speed.scale(FIRST_PLOT + later).floor()
    }
}

#[cfg(test)]
mod tests;
