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
//! show.
//!
//! **What it does.** On a chair with the flag, `prophet_race_open_for`
//! ignores `immortal-skips-the-prophet-race`, `prophet_race_enabled_for`
//! admits every lane, and `skip-the-prophet-race-2` never withdraws it. A
//! religion already founded, a Prophet pending, the slots taken, the host's
//! exhausted class and the second half of the game still close the race.
//!
//! **Each chair at its own time (2026-12-24).** Racing from the first turn,
//! all five chairs finished a Holy Site at t19 (quartiles t17-21) and the
//! slots were gone by t34, so a measured Deity Religion seat founded in 58%
//! of 141 games. The live seat, whose own race runs on the same turns (Holy
//! Site t19, religion t30), founded in 95% of 40: the live field is not in
//! step with itself, and leaves the last slot open to t48. So each chair now
//! draws the turn its Prophet would come from the live field's own spread
//! ([`LIVE_DEITY_PROPHETS`], [`LIVE_PROPHETS`]) and enters the race
//! [`RACE_LEAD`] turns before it.

#[allow(unused_imports)]
use crate::ai::knobs::KClamp as _;
use super::*;

/// When the live rivals found their religions: the share of rivals done by an
/// Online turn. Read from the ordered founding turns of the live 6-player
/// games with the Religious victory on, 2026-12-01 to 12-24. With five rivals
/// the first of them is at share 0.129 of the spread in the median game, the
/// second at 0.314, the third at 0.5 and the fourth at 0.686. Deity: 97 games,
/// rivals' first four at t22, t32, t42 and t57.
const LIVE_DEITY_PROPHETS: [(f64, f64); 6] = [
    (0.0, 16.0),
    (0.129, 22.0),
    (0.314, 32.0),
    (0.5, 42.0),
    (0.686, 57.0),
    (1.0, 110.0),
];

/// [`LIVE_DEITY_PROPHETS`] below Deity: 270 games, Prince to Immortal, whose
/// medians differ by less than their quartiles: t28, t42, t56 and t72.
const LIVE_PROPHETS: [(f64, f64); 6] = [
    (0.0, 20.0),
    (0.129, 28.0),
    (0.314, 42.0),
    (0.5, 56.0),
    (0.686, 72.0),
    (1.0, 125.0),
];

/// Turns a chair enters the race before its Prophet is due. Measured on 119
/// maps a level: 14, 20 and 26 put the fourth religion at t73, t42 and t39 at
/// Deity (live t48) and at t56, t52 and t50 at King (live t65).
#[allow(non_snake_case)]
#[inline(always)]
fn RACE_LEAD() -> f64 { crate::ai::knobs::f(1300, 17.0) }

/// Salt for [`race_draw`]'s hash, so it shares no stream with the lanes.
const RACE_DRAW_SALT: u64 = 0x5EED_9A0F_4E71_0C33;

/// Where in the live field's spread chair `offset` of the game on `seed`
/// falls, 0 to 1.
fn race_draw(seed: u64, offset: usize) -> f64 {
    let mut rng = crate::rng::Rng::new(
        seed.wrapping_mul(0x9E37_79B9_7F4A_7C15)
            .wrapping_add(offset as u64)
            .wrapping_add(RACE_DRAW_SALT),
    );
    (rng.next_u64() >> 11) as f64 / (1u64 << 53) as f64
}

/// The turn a chair at `draw` has its Prophet in a live game at `difficulty`.
fn prophet_turn(difficulty: &str, draw: f64) -> f64 {
    let table = if difficulty == "deity" {
        &LIVE_DEITY_PROPHETS
    } else {
        &LIVE_PROPHETS
    };
    let draw = draw.kclamp(0.0, 1.0);
    let upper = table
        .iter()
        .position(|(share, _)| draw <= *share)
        .unwrap_or(table.len() - 1)
        .max(1);
    let ((from, early), (to, late)) = (table[upper - 1], table[upper]);
    early + (late - early) * (draw - from) / (to - from)
}

impl AdvancedAi {
    /// `gene_screen --rivals firaxis-faithful`: race for the Great Prophet on
    /// every lane, as the live Deity field does, from this chair's own turn in
    /// the live field's spread. See the module.
    pub fn set_rival_races_for_the_prophet(&mut self, seed: u64, offset: usize) {
        self.rival_races_for_the_prophet = true;
        self.rival_race_draw = race_draw(seed, offset);
    }

    /// Whether this chair's own race has begun.
    pub(super) fn rival_race_has_opened(&self, g: &Game) -> bool {
        f64::from(g.turn) + RACE_LEAD() >= prophet_turn(&g.difficulty, self.rival_race_draw)
    }
}

#[cfg(test)]
mod tests;
