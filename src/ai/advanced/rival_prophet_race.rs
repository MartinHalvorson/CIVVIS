//! A calibrated rival chair races for the Great Prophet on every lane, as the
//! live Deity field does. Not a gene: only `gene_screen --rivals
//! firaxis-faithful` sets it, on its rival chairs (`faithful_rival_seat`), and
//! no measured seat ever plays it.
//!
//! **Why (the proxy's religion race, 2026-12-16).** A faithful chair plays
//! our deployment genome on its drawn lane, and that genome keeps most of
//! the field out of the race. `prophet_race_enabled_for` closes it to a
//! Science seat (78% of the chairs), and at Immortal and Deity
//! `immortal-skips-the-prophet-race` closes it to every seat that is not
//! aiming at Religion. The live field is Firaxis's AI, which races on every
//! lane. The live 6-player Deity games (165 that reached turn 80, from
//! 2026-12-08) founded their religions at:
//!
//! | Religion | Live 6P Deity | Proxy before | Proxy with this |
//! |---|---|---|---|
//! | 1st | t21 (q t19-26) | t26 | t25 |
//! | 2nd | t30 (q t25-37) | t33 | t30 |
//! | 3rd | t37 (q t30-52) | t54 | t33.5 |
//! | 4th | t50 (q t36-72) | t79 | t38.5 (q t36-43) |
//!
//! Proxy: the Deity recipe on the Religion lane with Diplomatic off (the live
//! Religion lane's shape), seeds `2026121599000..029`, read from each game's
//! first founding per player. With the field out of the race, the measured
//! Religion seat founded in 30 of 30 games, often at t59-86; the live
//! Religion seat founded in 15 of 22 6-player games, by t41 in all but one.
//! So nothing the proxy measured about a Religion seat that loses the race
//! (`religion-lane-hands-over`: 30 of 30 games identical on and off) could
//! show. With the field racing, the fourth religion comes a little early; the
//! live field leaves it open past t50 in half its games.
//!
//! **What it does.** On a chair with the flag, `prophet_race_open_for`
//! ignores `immortal-skips-the-prophet-race`, `prophet_race_enabled_for`
//! admits every lane, and `skip-the-prophet-race-2` never withdraws it. A
//! religion already founded, a Prophet pending, the slots taken, the host's
//! exhausted class and the second half of the game still close the race.

use super::*;

impl AdvancedAi {
    /// `gene_screen --rivals firaxis-faithful`: race for the Great Prophet on
    /// every lane, as the live Deity field does. See the module.
    pub fn set_rival_races_for_the_prophet(&mut self) {
        self.rival_races_for_the_prophet = true;
    }
}

#[cfg(test)]
mod tests;
