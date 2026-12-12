//! `capture-scar-deepens-on-the-ground`: ground that has taken a Settler
//! before stays retired longer each time it takes another.
//!
//! The capture lessons (`live-settler-capture-lessons`, `civilian_safety.rs`)
//! scar every site within `SETTLER_CAPTURE_SCAR_RADIUS` of a lost Settler for
//! `SETTLER_DEAD_SITE_AVOID_TURNS` standard turns: fifteen game turns at
//! Online speed. A barbarian camp outlives that. Live Emperor Inca
//! `civvis-t12-20261212T004156Z` lost a Settler at axial (45, 15) on t31 and
//! the ground was retired to t46; Settlers marched back to (46, 13) and
//! (46, 14) at t69-72 and t94-95, and the same tile took one at t74 and
//! another at t101. The empire held three cities all game.
//!
//! With the gene on, each capture remembers its ground for the game, and the
//! scar it writes lasts `SETTLER_DEAD_SITE_AVOID_TURNS` doubled once for
//! every earlier capture within `SETTLER_CAPTURE_SCAR_RADIUS` of it, up to
//! `CAPTURE_SCAR_MAX_DOUBLINGS` doublings (30, 60, 120, then 240 standard
//! turns). The first capture on any ground scars exactly as before. Off,
//! nothing is remembered and every scar is unchanged.

use super::*;

/// The most doublings a scar takes: the fourth capture on the same ground
/// retires it for eight times the first scar, and later ones no longer.
pub(crate) const CAPTURE_SCAR_MAX_DOUBLINGS: u32 = 3;

impl AdvancedAi {
    /// How many times longer than `SETTLER_DEAD_SITE_AVOID_TURNS` the scar
    /// of a capture at `pos` lasts: one off the gene or on new ground, else
    /// two to the power of the earlier captures within
    /// `SETTLER_CAPTURE_SCAR_RADIUS` of it.
    pub(super) fn capture_scar_multiplier(&self, g: &Game, pos: Pos) -> u32 {
        if !self.capture_scar_deepens_on_the_ground {
            return 1;
        }
        let earlier = self
            .settler_capture_ground
            .iter()
            .filter(|at| g.wdist(**at, pos) <= SETTLER_CAPTURE_SCAR_RADIUS)
            .count() as u32;
        1 << earlier.min(CAPTURE_SCAR_MAX_DOUBLINGS)
    }

    /// Remember the ground of a capture for the rest of the game. Off the
    /// gene nothing is kept.
    pub(super) fn remember_capture_ground(&mut self, pos: Pos) {
        if self.capture_scar_deepens_on_the_ground {
            self.settler_capture_ground.push(pos);
        }
    }
}

#[cfg(test)]
#[path = "capture_scar_deepens_on_the_ground/tests.rs"]
mod tests;
