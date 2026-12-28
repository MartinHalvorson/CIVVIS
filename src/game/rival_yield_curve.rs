//! `GameOptions::ai_yield_curve` (`gene_screen --rival-live-yields`,
//! 2026-12-23): the handicapped rivals make, per citizen, what Civilization
//! VI's own AI makes at this level and turn.
//!
//! ## Why
//!
//! A `firaxis-faithful` chair plays our own deployment genome, so every gene
//! that becomes a default for us reaches the opposition the same day. A fixed
//! handicap fitted once drifts from there. On 2026-12-23 the field fitted at
//! the end of October held the live Deity rivals' citizens to within a few
//! percent and made 1.5 times their Production at turn 100, and it launched
//! at a median turn 160 where theirs did at 195. A Science seat with the
//! Diplomatic victory off won none of 216 games against it, so nothing could
//! be measured there.
//!
//! ## What it does
//!
//! Once a world turn the Production, Science and Culture of all such seats are
//! summed, set against the live value for that many citizens, and the
//! percentage they carry is moved half of the way. One factor covers the
//! whole field: a rival that plays better than its neighbours still makes more
//! than they do, and a rival that loses a city loses what its citizens made.
//!
//! The curves are read from the public statistics of every rival our seat had
//! met in the six-player Online games against the unmodded AI of
//! 2026-12-04 to 12-23: 24 at Deity, 8 at King and 21 at Prince, the median
//! game. Emperor and Immortal lie between King and Deity, a third of the way
//! each.
//!
//! ## Tourism (2026-12-24)
//!
//! Tourism follows the same rule, with a factor of its own ([`TOURISM`]). The
//! live rivals all draw visitors: at Deity on turn 150 the middle half of them
//! made 160 to 395 Tourism a turn. A chair here plays one lane, so a Science
//! chair made 110 and a Culture chair 640, and how often a rival won by
//! Culture followed how many chairs a published genome sent there.
//!
//! ## RHAI's Tourism (2026-12-26)
//!
//! A field of RHAI v5 kept what the chairs made until its Tourism was read
//! ([`RHAI_TOURISM`], Deity). The chairs made a third to a half of it: 26 a
//! rival at turn 100 where a live one makes 79, and 124 against 283 at turn
//! 150. Tourism decides one thing, a Culture victory, and live RHAI wins
//! those: 5 of 46 whole games, on turns 109 to 160. The chairs won none of
//! 200. At turn 125 the live rival nearest a Culture victory has 27% of the
//! visitors it needs, and the nearest chair had 10%. Below Deity RHAI's
//! Tourism is still unread, and such a field keeps its own.
//!
//! ## RHAI in a duel (2026-12-27)
//!
//! Every curve above was read among six players. In a two-player game RHAI v5
//! makes the same Production a citizen to turn 100 and then a quarter to two
//! fifths more, and from turn 60 on a quarter less Culture
//! ([`RHAI_IN_A_DUEL`]). At Emperor the simulated rival made 601 Production on
//! turn 150 with 135 citizens, a live one 1,018 with 142.
use super::Game;
use crate::rules::Yields;
use serde::{Deserialize, Serialize};

/// What the handicapped AI seats' yields are multiplied by, their rung's bonus
/// included. Starts at one and is moved by [`Game::follow_live_yields`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RivalYieldCurve {
    pub production: f64,
    pub science: f64,
    pub culture: f64,
    /// On the Tourism a turn, after everything else that raises it. One in a
    /// save older than 2026-12-24.
    #[serde(default = "unchanged")]
    pub tourism: f64,
    /// The rivals play RHAI v5: follow [`RHAI`] instead of the unmodded AI.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rhai: bool,
}

fn unchanged() -> f64 {
    1.0
}

impl Default for RivalYieldCurve {
    fn default() -> Self {
        Self {
            production: 1.0,
            science: 1.0,
            culture: 1.0,
            tourism: 1.0,
            rhai: false,
        }
    }
}

impl RivalYieldCurve {
    /// The curve of rivals that play RHAI v5.
    pub fn of_rhai() -> Self {
        Self {
            rhai: true,
            ..Self::default()
        }
    }
}

/// `(Online turn, Production, Science, Culture)` a citizen.
type Marks = [(f64, [f64; 3]); 10];

const DEITY: Marks = [
    (30.0, [4.07, 1.43, 1.37]),
    (40.0, [3.76, 2.32, 1.91]),
    (50.0, [3.56, 2.28, 1.97]),
    (60.0, [3.36, 2.30, 2.00]),
    (80.0, [3.54, 2.22, 2.22]),
    (100.0, [3.89, 2.46, 2.48]),
    (125.0, [4.91, 2.46, 2.96]),
    (150.0, [5.38, 2.73, 4.04]),
    (175.0, [5.82, 3.07, 4.84]),
    (225.0, [5.82, 3.07, 4.84]),
];
/// RHAI v5.222 at Deity: the median of 38 live six-player Online games of
/// 2026-12-20 to 12-24, read as [`DEITY`] was. Thirteen of them reached turn
/// 150 and three turn 175, so the curve is flat from 150.
const RHAI: Marks = [
    (30.0, [3.87, 1.56, 1.06]),
    (40.0, [3.66, 1.41, 1.17]),
    (50.0, [3.78, 1.41, 1.07]),
    (60.0, [3.90, 1.51, 1.10]),
    (80.0, [3.99, 1.64, 1.23]),
    (100.0, [5.12, 1.73, 1.58]),
    (125.0, [6.22, 2.02, 1.97]),
    (150.0, [6.66, 2.18, 2.18]),
    (175.0, [6.66, 2.18, 2.18]),
    (225.0, [6.66, 2.18, 2.18]),
];
/// RHAI v5.222 at Prince: the median of 39 filmed six-player Online Hot Seat
/// games of 2026-12-17 to 12-24 with three CIVVIS seats each, read as
/// [`DEITY`] was over the rivals those seats had met. 14 to 25 games a mark; 9
/// at turn 200.
const RHAI_PRINCE: Marks = [
    (30.0, [2.71, 0.86, 0.79]),
    (40.0, [2.32, 1.21, 0.77]),
    (50.0, [2.14, 1.23, 0.71]),
    (60.0, [2.24, 1.16, 0.65]),
    (80.0, [2.15, 1.25, 0.70]),
    (100.0, [2.28, 1.24, 0.73]),
    (125.0, [2.45, 1.20, 0.90]),
    (150.0, [2.76, 1.25, 0.97]),
    (175.0, [3.48, 1.27, 1.10]),
    (200.0, [3.67, 1.52, 1.28]),
];
const KING: Marks = [
    (30.0, [2.12, 1.02, 1.38]),
    (40.0, [2.65, 1.35, 1.40]),
    (50.0, [2.22, 1.59, 1.27]),
    (60.0, [2.19, 1.77, 1.59]),
    (80.0, [2.19, 1.84, 1.60]),
    (100.0, [2.23, 1.75, 1.60]),
    (125.0, [2.42, 1.80, 1.84]),
    (150.0, [2.72, 1.94, 1.98]),
    (175.0, [3.20, 2.08, 2.18]),
    (225.0, [3.40, 2.42, 2.91]),
];
const PRINCE: Marks = [
    (30.0, [2.30, 1.07, 0.86]),
    (40.0, [2.37, 1.04, 1.20]),
    (50.0, [2.20, 1.21, 1.12]),
    (60.0, [2.08, 1.52, 1.14]),
    (80.0, [2.16, 1.68, 1.52]),
    (100.0, [1.98, 1.64, 1.44]),
    (125.0, [2.03, 1.64, 1.58]),
    (150.0, [2.20, 1.80, 1.82]),
    (175.0, [2.47, 1.81, 2.02]),
    (225.0, [2.97, 2.02, 2.47]),
];

/// `(Online turn, [Prince, King, Deity])`: Tourism a turn a citizen, over every
/// rival our seat had met. The median of 373 six-player Online games against
/// the unmodded AI (2026-12-01 to 12-24), five or more a mark; King at 100, 150
/// and 175 and Prince at 100 are read between their neighbours.
const TOURISM: [(f64, [f64; 3]); 10] = [
    (30.0, [0.10, 0.12, 0.27]),
    (40.0, [0.33, 0.38, 0.42]),
    (50.0, [0.35, 0.47, 0.50]),
    (60.0, [0.40, 0.53, 0.57]),
    (80.0, [0.53, 0.53, 0.74]),
    (100.0, [0.62, 0.66, 0.97]),
    (125.0, [0.73, 0.82, 1.76]),
    (150.0, [1.00, 1.37, 2.89]),
    (175.0, [1.10, 1.91, 3.43]),
    (225.0, [2.25, 3.01, 3.63]),
];

/// `(Online turn, Tourism a turn a citizen)` of RHAI v5.222 at Deity, over
/// every rival our seat had met: the median of 46 live six-player Online games
/// of 2026-12-16 to 12-24, each read as the rivals' Tourism over the rivals'
/// citizens. 41 games at turn 40, 33 at turn 100, 19 at turn 150 and 3 at
/// turn 175. At turn 30 the median game has none, so the curve begins at 40.
const RHAI_TOURISM: [(f64, f64); 8] = [
    (40.0, 0.23),
    (50.0, 0.30),
    (60.0, 0.39),
    (80.0, 0.52),
    (100.0, 0.82),
    (125.0, 1.30),
    (150.0, 2.39),
    (175.0, 3.41),
];

/// What the yields a citizen of RHAI v5 in a two-player game are of the curve
/// for its level, King to Deity: the median over 57 duels of 2026-12-16 to
/// 12-22, 49 of them still played at turn 100, 34 at turn 150 and 24 at turn
/// 175. The levels agree with each other; Prince, 7 duels, lies on its own
/// curve.
const RHAI_IN_A_DUEL: Marks = [
    (30.0, [1.00, 1.00, 0.94]),
    (40.0, [1.00, 1.18, 0.88]),
    (50.0, [1.00, 1.15, 0.90]),
    (60.0, [1.00, 1.01, 0.78]),
    (80.0, [1.00, 0.94, 0.73]),
    (100.0, [1.00, 0.95, 0.70]),
    (125.0, [1.25, 0.89, 0.71]),
    (150.0, [1.40, 0.94, 0.74]),
    (175.0, [1.32, 0.92, 0.83]),
    (225.0, [1.32, 0.92, 0.83]),
];

/// How much of the gap one turn closes.
const STEP: f64 = 0.5;
/// The factor's bounds.
const BOUNDS: (f64, f64) = (0.2, 3.0);

/// `marks` at `turn`, straight between two marks. `None` before the first.
fn at(marks: &Marks, turn: f64) -> Option<[f64; 3]> {
    if turn < marks[0].0 {
        return None;
    }
    let next = marks.iter().position(|mark| mark.0 > turn);
    let Some(next) = next else {
        return Some(marks[marks.len() - 1].1);
    };
    let ((from, low), (to, high)) = (marks[next - 1], marks[next]);
    let share = (turn - from) / (to - from);
    Some(std::array::from_fn(|i| low[i] + (high[i] - low[i]) * share))
}

/// The live Tourism a citizen at `order` on the ladder (Prince 3, Deity 7).
fn live_tourism(order: usize, turn: f64) -> Option<f64> {
    let [prince, king, deity] = at(&TOURISM, turn)?;
    Some(match order {
        ..=3 => prince,
        4 => king,
        5 => king + (deity - king) / 3.0,
        6 => king + (deity - king) * 2.0 / 3.0,
        _ => deity,
    })
}

/// The live yields a citizen at `order` on the ladder (Prince 3, Deity 7), of
/// RHAI if `rhai`. RHAI was read at Prince and at Deity: between them, the
/// unmodded AI's yields there are moved by what RHAI changes at Deity.
fn live_yields(order: usize, turn: f64, rhai: bool) -> Option<[f64; 3]> {
    if rhai && order <= 3 {
        return at(&RHAI_PRINCE, turn);
    }
    let (low, high, share) = match order {
        ..=3 => (&PRINCE, &PRINCE, 0.0),
        4 => (&KING, &KING, 0.0),
        5 => (&KING, &DEITY, 1.0 / 3.0),
        6 => (&KING, &DEITY, 2.0 / 3.0),
        _ => (&DEITY, &DEITY, 0.0),
    };
    let (low, high) = (at(low, turn)?, at(high, turn)?);
    let (modded, deity) = (at(&RHAI, turn)?, at(&DEITY, turn)?);
    Some(std::array::from_fn(|i| {
        let unmodded = low[i] + (high[i] - low[i]) * share;
        if rhai {
            unmodded * modded[i] / deity[i]
        } else {
            unmodded
        }
    }))
}

/// The live yields a citizen of a game's rivals, [`live_yields`], and in a
/// `duel` against RHAI from King up what they are there.
fn live_yields_of(order: usize, turn: f64, rhai: bool, duel: bool) -> Option<[f64; 3]> {
    let six = live_yields(order, turn, rhai)?;
    if !(rhai && duel && order >= 4) {
        return Some(six);
    }
    let share = at(&RHAI_IN_A_DUEL, turn)?;
    Some(std::array::from_fn(|i| six[i] * share[i]))
}

/// The live Tourism a citizen of RHAI v5 at `order` on the ladder: read at
/// Deity alone, straight between two marks and flat past the last. `None`
/// below Deity and before the first mark.
fn rhai_tourism(order: usize, turn: f64) -> Option<f64> {
    if order < 7 || turn < RHAI_TOURISM[0].0 {
        return None;
    }
    let Some(next) = RHAI_TOURISM.iter().position(|mark| mark.0 > turn) else {
        return Some(RHAI_TOURISM[RHAI_TOURISM.len() - 1].1);
    };
    let ((from, low), (to, high)) = (RHAI_TOURISM[next - 1], RHAI_TOURISM[next]);
    Some(low + (high - low) * (turn - from) / (to - from))
}

impl Game {
    /// `pct`, the rung's bonus, with the field's factor on top.
    pub(super) fn on_the_live_curve(&self, mut pct: Yields) -> Yields {
        if let Some(curve) = self.ai_yield_curve {
            let scale = |bonus: f64, factor: f64| (100.0 + bonus) * factor - 100.0;
            pct.production = scale(pct.production, curve.production);
            pct.science = scale(pct.science, curve.science);
            pct.culture = scale(pct.culture, curve.culture);
        }
        pct
    }

    /// The factor on `pid`'s Tourism: the field's for a handicapped rival, one
    /// for every other seat and in every game without the curve.
    pub(super) fn live_tourism_factor(&self, pid: usize) -> f64 {
        match self.ai_yield_curve {
            Some(curve) if self.calibrated_rival_seat(pid) => curve.tourism,
            _ => 1.0,
        }
    }

    /// Move the field half of the way to the live yields a citizen. Called
    /// once a world turn; nothing without `GameOptions::ai_yield_curve`.
    pub(super) fn follow_live_yields(&mut self) {
        let Some(mut curve) = self.ai_yield_curve else {
            return;
        };
        let online_turn = f64::from(self.turn) * 100.0 / f64::from(self.standard_duration(150));
        let duel = self.players.iter().filter(|p| p.is_major()).count() == 2;
        let order = self.difficulty_spec().order;
        let Some(live) = live_yields_of(order, online_turn, curve.rhai, duel) else {
            return;
        };
        let (mut citizens, mut made) = (0.0, [0.0; 3]);
        {
            // One reading of the board for the whole pass: what a city reads of
            // its empire is worked out once a seat, not once a city.
            let _memo = self.query_memo();
            for city in self.cities.values() {
                if self.calibrated_rival_seat(city.owner) && self.players[city.owner].alive {
                    let yields = self.city_yields(city.id);
                    citizens += f64::from(city.pop);
                    made[0] += yields.production;
                    made[1] += yields.science;
                    made[2] += yields.culture;
                }
            }
        }
        let factors = [
            &mut curve.production,
            &mut curve.science,
            &mut curve.culture,
        ];
        for ((factor, made), live) in factors.into_iter().zip(made).zip(live) {
            if made > 0.0 {
                let gap = live * citizens / made;
                *factor = (*factor * crate::math::powf(gap, STEP)).clamp(BOUNDS.0, BOUNDS.1);
            }
        }
        // RHAI's own Tourism is read at Deity: below it, its field keeps what
        // the chairs make.
        let live = if curve.rhai {
            rhai_tourism(order, online_turn)
        } else {
            live_tourism(order, online_turn)
        };
        if let Some(live) = live {
            let tourism: f64 = (0..self.players.len())
                .filter(|&pid| self.calibrated_rival_seat(pid) && self.players[pid].alive)
                .map(|pid| self.tourism_per_turn(pid))
                .sum();
            if tourism > 0.0 {
                let gap = live * citizens / tourism;
                curve.tourism =
                    (curve.tourism * crate::math::powf(gap, STEP)).clamp(BOUNDS.0, BOUNDS.1);
            }
        }
        self.ai_yield_curve = Some(curve);
        self.board_written();
    }
}

#[cfg(test)]
mod tests;
