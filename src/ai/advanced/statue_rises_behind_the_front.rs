//! `statue-rises-behind-the-front`: while a war holds the economy's claims,
//! a city behind the front starts the Statue of Liberty whatever our points,
//! not only when its four points win.
//!
//! **Why (calibrated Deity proxy, 2026-12-15).** Under
//! `threatened-war-holds-the-claims` the Diplomatic wonder claim runs only for
//! the rear cities (`rear-cities-grow-through-the-war-hold`), and there it
//! takes the Statue only when its four points make twenty with the points in
//! hand (`statue-claim-outlasts-the-army-hold` with
//! `statue-claim-counts-to-twenty`, #7868). A Deity rival declares on the seat
//! about t120-125, and the plan reads Recovery ("at war and losing ground")
//! for the next 50 turns. In seed 2026121599003 the seat built its Harbor at
//! t96 and learned Civil Engineering at t124, never started the Statue, and
//! lost to Science at t175 on 17 points. 620 Production at the 15-20 a turn
//! the Statue city makes is 30-40 turns: started at sixteen points it lands
//! after the game is decided. #7868 says the same of its own live game (a
//! 31-turn quote at nineteen points "would still have been late").
//!
//! **What it does.** With the gene on, in a game with Diplomatic Victory on,
//! the wonder claim under the war hold takes the Statue in a rear city at any
//! count of points. Everything else in that rule stands: only the Statue (no
//! other wonder, no Harbor), only a rear city (not the threatened city, not
//! hit within the claims' memory, under no hostile pressure), a head that may
//! wait, and a landing before the turn limit. The 30-turn bar and the
//! finisher stay as they are at peace (`diplo_wonder_item`). Off by default;
//! with the gene off nothing changes.

use super::*;

impl AdvancedAi {
    /// Whether a rear city under the war hold starts the Statue at any count
    /// of points. False with the gene off or Diplomatic Victory off.
    pub(super) fn statue_rises_behind_the_front_on(&self, g: &Game) -> bool {
        self.statue_rises_behind_the_front && g.victory_conditions.diplomatic
    }
}
