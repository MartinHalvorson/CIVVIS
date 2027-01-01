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
//!
//! ## The rivals of one game are not alike (2026-12-27)
//!
//! One factor for the field left the chairs too even in Culture. In 39 live
//! Deity games against RHAI v5 a rival's Culture on turn 100 over the game's mean
//! ran from 0.36 to 1.80 (the middle eight of ten) and its Tourism from 0.16 to
//! 1.93; the chairs' ran from 0.56 to 1.55 and from 0.46 to 1.63, and none won by
//! Culture where live rivals do in a tenth of the games. It is not size: the
//! Culture a city makes varies half as much again live, and goes with a rival's
//! Science hardly at all (correlation .26, the chairs' .71). A live rival keeps
//! its place (turn 80 against turn 125: .84). So each chair of such a game takes
//! one of [`CULTURE_SHARES`], and its Tourism the square of it, by a place of its
//! own that has nothing to do with the size `rival_war_pace` asks of it. The
//! field still makes the live mean.
//!
//! **Nor are two games alike.** Drawn to the median game every turn, the fields
//! of 150 simulated games stood within 3% of each other a citizen. Live, a field
//! stands off the median by 17 to 21% in Science, 24 to 34% in Culture and 35 to
//! 44% in Tourism (log spread, turns 80 to 150), keeps its level (turn 80 against
//! turn 125: .73 and .74), and one that is strong in Science is not the stronger
//! in Culture (.02). So a strong field, which wins early, was never met: a rival
//! had won the race by turn 160 in 39% of live games and in 3% of simulated ones.
//! Each game is dealt a level in Science and one in Culture ([`LEVELS`]), and the
//! field follows the curve times that.
//!
//! **And in some games one rival runs away (2026-12-28).** With all of the above
//! the nearest rival's share of the visitors it needs matched the median live game
//! and never its upper tenth, so a rival had won by Culture by turn 150 in 1% of
//! simulated Deity games where live RHAI had in 11% (6 wins in 55 games). The live
//! winners held 14 to 24 cities, and their Tourism took off at about turns 70, 75,
//! 80, 122 and 133. Widening every game's level instead gave the share its tail
//! but no win before turn 130, where live has three. So a game is dealt one of
//! [`RUNAWAY_STARTS`]: from that turn the rival that makes the most Culture goes up
//! to [`RUNAWAY`] times its Tourism, on top of the field and not at its neighbours'
//! cost, and the field of a game without one goes down to [`NO_RUNAWAY`] of its
//! Tourism, which keeps the median game where it was read.
//!
//! **A table of ten makes its whole Science, and no rival runs away with it
//! (2027-01-01).** Eleven filmed games against 720 simulated ones. The chairs
//! held a quarter fewer citizens than the filmed rivals (77 against 102 at turn
//! 100), so at the filmed yields a citizen the field made 14 to 26% less Science
//! to turn 100. The marks of a table of ten ([`RHAI_AMONG_TEN`]) are therefore
//! what a chair's citizen has to make for the field to make the filmed total. And
//! the five filmed rivals stay about as far apart in Science from turn 60 to 110
//! (log spread .32 to .35), where the chairs went from .32 to .64: at turn 140 the
//! leader made 2.4 times the mean, on film 1.6. So from turn 60 on each rival's
//! Science is drawn towards the field's mean ([`SCIENCE_APART`]): who leads still
//! leads, and the field makes the same. Their Culture and Tourism follow the
//! films in the same way ([`CULTURE_APART`], [`TOURISM_APART`]): the chairs' best
//! made 2.7 times the mean Tourism on turn 80 and the filmed best 1.6 times, so
//! at the series' own 150 Tourism a visitor a chair won by Culture ten turns and
//! more before any filmed rival had. The marks are read on the lobby the series
//! plays (`gene_screen --lobby`), on the ground its map script lays.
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
    /// The first rival's place in [`CULTURE_SHARES`]; the others follow from it.
    /// `None`: the rivals make Culture alike.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub culture_place: Option<u8>,
    /// This game's field in Science and in Culture, as standard deviations off
    /// the median live game. Nought in a game whose rivals are not dealt unlike.
    #[serde(default, skip_serializing_if = "is_the_median")]
    pub levels: [f64; 2],
    /// How far the rivals have parted toward their shares, none to all of it.
    #[serde(default, skip_serializing_if = "is_none_of_it")]
    pub parted: f64,
    /// What each rival pays for each space project is dealt by this number; see
    /// `rival_space_prices`. `None`: every rival pays the same.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub space_deal: Option<u32>,
    /// The Online turn on which a rival starts to run away with the Culture race.
    /// `None`: none does in this game.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runaway_from: Option<u8>,
    /// That rival, once it runs: the one that made the most Culture that turn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runaway: Option<u8>,
    /// How far it has run, none to all of it; in a game without one, how far the
    /// field has gone down to [`NO_RUNAWAY`].
    #[serde(default, skip_serializing_if = "is_none_of_it")]
    pub run: f64,
    /// What each of the first seats' Science, Culture and Tourism are of the
    /// field's, at a table of ten whose rivals have begun to part; see
    /// [`SCIENCE_APART`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shares: Option<[[f64; SEATS]; 3]>,
}

/// The seats [`RivalYieldCurve::shares`] has room for.
const SEATS: usize = 16;

fn is_none_of_it(parted: &f64) -> bool {
    *parted == 0.0
}

fn is_the_median(levels: &[f64; 2]) -> bool {
    *levels == [0.0; 2]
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
            culture_place: None,
            levels: [0.0; 2],
            parted: 0.0,
            space_deal: None,
            runaway_from: None,
            runaway: None,
            run: 0.0,
            shares: None,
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

    /// This curve for rivals that differ, from each other in Culture and in the
    /// price of a space project, and from the next game's in Science and Culture
    /// and in whether one runs away, dealt by the game's `seed`.
    pub fn with_unlike_rivals(self, seed: u64) -> Self {
        Self {
            // `rival_cities` deals the sizes by `seed % 5`.
            culture_place: Some((seed / 5 % 5) as u8),
            levels: [0x5c1e_4ce5_0000_0001, 0xc017_04e5_0000_0002].map(|salt| level(seed ^ salt)),
            space_deal: Some(mixed(seed ^ 0x59ac_e000_0003) as u32),
            runaway_from: RUNAWAY_STARTS
                [(mixed(seed ^ 0x4a3a_3a40_0000_0004) % RUNAWAY_STARTS.len() as u64) as usize],
            ..self
        }
    }

    /// What seat `pid`'s Science, Culture and Tourism are of the field's.
    fn shares_of(&self, pid: usize) -> [f64; 3] {
        self.shares.map_or([1.0; 3], |shares| {
            shares.map(|of| of.get(pid).copied().unwrap_or(1.0))
        })
    }

    /// What this game's field makes of the live median in Science, Culture and
    /// Tourism, at a table of `ten` or another.
    fn field_levels(&self, ten: bool) -> [f64; 3] {
        let [science, culture] = self.levels;
        let spread = if ten {
            FIELD_SPREAD_AMONG_TEN
        } else {
            FIELD_SPREAD
        };
        [
            science * spread[0],
            culture * spread[1],
            culture * spread[2],
        ]
        .map(crate::math::exp)
    }
}

/// The middles of the ten tenths of a normal spread, in standard deviations.
const LEVELS: [f64; 10] = [
    -1.645, -1.036, -0.674, -0.385, -0.126, 0.126, 0.385, 0.674, 1.036, 1.645,
];

/// `draw` with its bits mixed, so that draws which differ little share nothing.
fn mixed(mut draw: u64) -> u64 {
    draw = (draw ^ (draw >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    draw = (draw ^ (draw >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    draw ^ (draw >> 31)
}

/// One of [`LEVELS`], dealt by `draw`.
pub(super) fn level(draw: u64) -> f64 {
    LEVELS[(mixed(draw) % LEVELS.len() as u64) as usize]
}

/// The log spread of a live Deity field's Science, Culture and Tourism a citizen
/// from game to game (39 games on turn 100, 33 on turns 80 and 125).
const FIELD_SPREAD: [f64; 3] = [0.19, 0.26, 0.35];
/// The same of the filmed field at a table of ten (10 games, turns 80 to 125).
const FIELD_SPREAD_AMONG_TEN: [f64; 3] = [0.11, 0.31, 0.35];

/// How far apart the filmed rivals of a table of ten lie in Science, over how
/// far the chairs do left alone (10 films and 960 simulated games): the power a
/// chair's Science over the field's mean is raised to, by Online turn. At it the
/// best of the five makes as many times their mean as on film.
const SCIENCE_APART: [(f64, f64); 5] = [
    (60.0, 0.95),
    (80.0, 0.78),
    (100.0, 0.62),
    (125.0, 0.59),
    (150.0, 0.42),
];

/// The same for their Culture, on top of [`CULTURE_SHARES`]: the filmed rivals
/// part later and then go further.
const CULTURE_APART: [(f64, f64); 5] = [
    (60.0, 1.0),
    (80.0, 0.78),
    (100.0, 0.88),
    (125.0, 1.12),
    (150.0, 0.95),
];

/// The same for their Tourism. The best filmed rival makes 1.6 times the mean to
/// turn 90 and 2.8 times on turn 125. The chairs' best made 2.6 times from turn
/// 50 on, and won by Culture from turn 117.
const TOURISM_APART: [(f64, f64); 6] = [
    (40.0, 1.0),
    (60.0, 0.30),
    (80.0, 0.30),
    (100.0, 0.43),
    (125.0, 0.87),
    (150.0, 0.75),
];

/// The Culture a citizen of the five rivals of a live Deity game makes, over what
/// they make alike: the middle of each fifth of the spread the chairs lack.
const CULTURE_SHARES: [f64; 5] = [0.59, 0.81, 1.0, 1.24, 1.69];

/// The Online turns the rivals part in Culture over.
const PARTING: (f64, f64) = (40.0, 110.0);

/// The Online turn a rival starts to run away with Culture on, a tenth of the
/// Deity games against RHAI v5 each.
const RUNAWAY_STARTS: [Option<u8>; 10] = [
    Some(70),
    Some(100),
    Some(130),
    None,
    None,
    None,
    None,
    None,
    None,
    None,
];
/// The Online turns it takes, and the field of a game without one from turn 70.
const RUNNING: f64 = 30.0;
/// What a runaway's Tourism is of what the field and its share give it.
const RUNAWAY: f64 = 3.5;
/// What the field's Tourism is of the curve in a game without a runaway.
const NO_RUNAWAY: f64 = 0.75;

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

/// What a chair's citizen makes at a table of ten (Large Pangaea, Emperor,
/// Online speed, no Barbarians, five CIVVIS seats) where the field makes what
/// RHAI v5 does on film: eleven "Series 5" games of 2026-12-29 to 2027-01-01,
/// ten of them played to turn 125, six to turn 140 and three to turn 150, where
/// it stays flat. A filmed citizen makes less, and there are more of them: 1.3
/// times the chairs' to turn 110 and 1.2 times at turn 150. Production was last
/// public in the films of 12-28 and 12-29.
const RHAI_AMONG_TEN: Marks = [
    (30.0, [5.10, 1.80, 0.89]),
    (40.0, [5.80, 1.62, 1.00]),
    (50.0, [6.00, 1.71, 1.01]),
    (60.0, [6.00, 1.62, 1.05]),
    (80.0, [7.00, 1.63, 1.01]),
    (100.0, [8.60, 1.51, 1.16]),
    (125.0, [10.30, 2.02, 1.68]),
    (150.0, [11.30, 2.42, 2.16]),
    (175.0, [11.30, 2.42, 2.16]),
    (225.0, [11.30, 2.42, 2.16]),
];

/// Their Tourism, the same games, read the same way.
const RHAI_TOURISM_AMONG_TEN: [(f64, f64); 10] = [
    (40.0, 0.45),
    (50.0, 0.37),
    (60.0, 0.47),
    (80.0, 0.49),
    (100.0, 0.70),
    (110.0, 0.94),
    (120.0, 1.16),
    (130.0, 2.02),
    (140.0, 3.37),
    (150.0, 4.50),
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
fn live_yields_of(order: usize, turn: f64, rhai: bool, majors: usize) -> Option<[f64; 3]> {
    if rhai && a_table_of_ten(order, majors) {
        return at(&RHAI_AMONG_TEN, turn);
    }
    let six = live_yields(order, turn, rhai)?;
    if !(rhai && majors == 2 && order >= 4) {
        return Some(six);
    }
    let share = at(&RHAI_IN_A_DUEL, turn)?;
    Some(std::array::from_fn(|i| six[i] * share[i]))
}

/// The live Tourism a citizen of RHAI v5 at `order` on the ladder: read at
/// Deity alone, straight between two marks and flat past the last. `None`
/// below Deity and before the first mark.
fn rhai_tourism(order: usize, turn: f64) -> Option<f64> {
    (order >= 7)
        .then(|| on_marks(&RHAI_TOURISM, turn))
        .flatten()
}

/// Whether a table is the filmed one of ten: Emperor, eight majors or more.
fn a_table_of_ten(order: usize, majors: usize) -> bool {
    order == 5 && majors >= 8
}

/// `marks` on `turn`, straight between two and flat past the last; `None`
/// before the first.
fn on_marks(marks: &[(f64, f64)], turn: f64) -> Option<f64> {
    if turn < marks[0].0 {
        return None;
    }
    let Some(next) = marks.iter().position(|mark| mark.0 > turn) else {
        return Some(marks[marks.len() - 1].1);
    };
    let ((from, low), (to, high)) = (marks[next - 1], marks[next]);
    Some(low + (high - low) * (turn - from) / (to - from))
}

/// What each seat's Science is to be of the field's, so that the rivals who make
/// `made` at the shares `now` lie `apart` of their distance from each other
/// and make the same together. One for a seat that makes none.
fn evened(made: &[f64], now: [f64; SEATS], apart: f64) -> [f64; SEATS] {
    let mut own = [0.0; SEATS];
    for (own, (made, share)) in own.iter_mut().zip(made.iter().zip(now)) {
        *own = made / share;
    }
    let drawn = own.map(|own| {
        if own > 0.0 {
            crate::math::powf(own, apart)
        } else {
            0.0
        }
    });
    let (all, all_drawn) = (own.iter().sum::<f64>(), drawn.iter().sum::<f64>());
    std::array::from_fn(|seat| {
        if own[seat] > 0.0 {
            (drawn[seat] / own[seat] * all / all_drawn).clamp(BOUNDS.0, BOUNDS.1)
        } else {
            1.0
        }
    })
}

impl Game {
    /// `pct`, the rung's bonus, with the field's factor on top.
    pub(super) fn on_the_live_curve(&self, pid: usize, mut pct: Yields) -> Yields {
        if let Some(curve) = self.ai_yield_curve {
            let scale = |bonus: f64, factor: f64| (100.0 + bonus) * factor - 100.0;
            pct.production = scale(pct.production, curve.production);
            let [science, culture, _] = curve.shares_of(pid);
            pct.science = scale(pct.science, curve.science * science);
            pct.culture = scale(
                pct.culture,
                curve.culture * culture * self.culture_share(pid),
            );
        }
        pct
    }

    /// What rival `pid` makes of the field's Culture a citizen: its own of
    /// [`CULTURE_SHARES`] as far as the rivals have parted, else one. One for
    /// every seat that is no such rival.
    fn culture_share(&self, pid: usize) -> f64 {
        let Some(curve) = self.ai_yield_curve.filter(|curve| curve.parted > 0.0) else {
            return 1.0;
        };
        let Some(first) = curve.culture_place else {
            return 1.0;
        };
        if !self.calibrated_rival_seat(pid) {
            return 1.0;
        }
        let ahead = (0..pid).filter(|&p| self.calibrated_rival_seat(p)).count();
        // Two places on a rival: the sizes go one on.
        let share = CULTURE_SHARES[(usize::from(first) + 2 * ahead) % CULTURE_SHARES.len()];
        1.0 + (share - 1.0) * curve.parted
    }

    /// What rival `pid`'s Tourism is of what the field and its share give it: up
    /// to [`RUNAWAY`] for the runaway of a game dealt one, else one.
    fn runaway_factor(&self, pid: usize) -> f64 {
        match self.ai_yield_curve {
            Some(curve) if curve.runaway.is_some_and(|run| usize::from(run) == pid) => {
                1.0 + (RUNAWAY - 1.0) * curve.run
            }
            _ => 1.0,
        }
    }

    /// The factor on `pid`'s Tourism: the field's for a handicapped rival, one
    /// for every other seat and in every game without the curve.
    pub(super) fn live_tourism_factor(&self, pid: usize) -> f64 {
        match self.ai_yield_curve {
            Some(curve) if self.calibrated_rival_seat(pid) => {
                let share = self.culture_share(pid);
                curve.tourism * curve.shares_of(pid)[2] * share * share * self.runaway_factor(pid)
            }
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
        let majors = self.players.iter().filter(|p| p.is_major()).count();
        let order = self.difficulty_spec().order;
        let Some(mut live) = live_yields_of(order, online_turn, curve.rhai, majors) else {
            return;
        };
        let ten = curve.rhai && a_table_of_ten(order, majors);
        let mut tourism_level = 1.0;
        // Read at Deity among six; at Emperor among ten the five filmed rivals
        // lie as far apart.
        if curve.rhai && majors >= 4 && (order >= 7 || ten) {
            let along = (online_turn - PARTING.0) / (PARTING.1 - PARTING.0);
            curve.parted = along.clamp(0.0, 1.0);
            let [science, culture, tourism] = curve.field_levels(ten);
            live[1] *= science;
            live[2] *= culture;
            tourism_level = tourism;
            if curve.culture_place.is_some() {
                let from = curve.runaway_from.unwrap_or(70);
                curve.run = ((online_turn - f64::from(from)) / RUNNING).clamp(0.0, 1.0);
                if curve.runaway_from.is_none() {
                    tourism_level *= 1.0 - (1.0 - NO_RUNAWAY) * curve.run;
                }
            }
        }
        let mut culture_of = vec![0.0; self.players.len()];
        let mut science_of = vec![0.0; self.players.len()];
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
                    culture_of[city.owner] += yields.culture;
                    science_of[city.owner] += yields.science;
                }
            }
        }
        if curve.runaway_from.is_some() && curve.runaway.is_none() && curve.run > 0.0 {
            curve.runaway = (0..culture_of.len())
                .filter(|&pid| culture_of[pid] > 0.0)
                .max_by(|&a, &b| culture_of[a].total_cmp(&culture_of[b]))
                .map(|pid| pid as u8);
        }
        if ten {
            let tourism_of: Vec<f64> = (0..self.players.len())
                .map(|pid| {
                    if self.calibrated_rival_seat(pid) && self.players[pid].alive {
                        self.tourism_per_turn(pid)
                    } else {
                        0.0
                    }
                })
                .collect();
            let apart = [
                on_marks(&SCIENCE_APART, online_turn),
                on_marks(&CULTURE_APART, online_turn),
                on_marks(&TOURISM_APART, online_turn),
            ];
            let made = [&science_of, &culture_of, &tourism_of];
            if apart.iter().any(Option::is_some) {
                let now = curve.shares.unwrap_or([[1.0; SEATS]; 3]);
                curve.shares = Some(std::array::from_fn(|i| {
                    apart[i].map_or(now[i], |apart| evened(made[i], now[i], apart))
                }));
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
        // RHAI's own Tourism is read at Deity and at Emperor among ten: at any
        // other table its field keeps what the chairs make.
        let live = if ten {
            on_marks(&RHAI_TOURISM_AMONG_TEN, online_turn)
        } else if curve.rhai {
            rhai_tourism(order, online_turn)
        } else {
            live_tourism(order, online_turn)
        };
        if let Some(live) = live {
            // A runaway runs on top of the field, not at its neighbours' cost.
            let tourism: f64 = (0..self.players.len())
                .filter(|&pid| self.calibrated_rival_seat(pid) && self.players[pid].alive)
                .map(|pid| self.tourism_per_turn(pid) / self.runaway_factor(pid))
                .sum();
            if tourism > 0.0 {
                let gap = live * tourism_level * citizens / tourism;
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
