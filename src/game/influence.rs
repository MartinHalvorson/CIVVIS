//! What an Envoy costs in Influence.
//!
//! `Governments.InfluencePointsThreshold` is the Standard-speed price. Live
//! games at Online speed pay the Envoys twice as often as that price and the
//! shipped income allow (docs/FIDELITY.md, "How often Influence earns
//! Envoys"), so the price follows the game speed like every other one.

use super::*;

impl Game {
    /// Influence `government` needs for its next `envoys_per_threshold`
    /// Envoys, at this game's speed.
    pub fn influence_threshold(&self, government: &crate::rules::GovSpec) -> f64 {
        self.game_speed.scale(government.influence_threshold)
    }
}

#[cfg(test)]
mod tests;
