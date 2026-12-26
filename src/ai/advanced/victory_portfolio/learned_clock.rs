//! The published victory clocks, fitted to how recorded games really ended.
//!
//! A clock built from parts alone (research still to pay for, visitors still
//! to draw, cities still to convert) holds today's pace and misses what the
//! seat does next. This module reads the same parts off the board as a short
//! list of numbers (a road's *readings*) and hands them to a small fitted
//! model (`clock_model`), which answers with the turns the seats that went on
//! to win by that road really took from a board like this one.
//!
//! The readings are taken here, by this code, both when a game is exported
//! for fitting (`clock_export`, and `odds_export --replay` for a recorded
//! game of Civilization VI) and when a clock is published, so a fit never
//! sees a number the live clock would compute differently.
//!
//! There are three fits ([`Fit`]): one of the games the engine plays itself,
//! one of games of Civilization VI seen through the mirror, and one of the
//! engine's own games with a setup of the player's own among them, which
//! reads the setup too. Two more read the Domination road alone, in games
//! only conquest can win at a table of two and of three. Display only: the
//! planner keeps `AdvancedAi::victory_forecasts`. And only for games like
//! the recorded ones, at a table whose size, speed and difficulty the game's
//! own fit was shown to carry to: any other game keeps the forecaster's own
//! clocks (`fitted_for`).

use super::clock_model::{
    CONQUEST_MODELS, CONQUEST_OF_THREE_MODELS, CONQUEST_OF_THREE_REACH, CONQUEST_OF_THREE_TABLES,
    CONQUEST_REACH, CONQUEST_TABLES, MERCY_RULE, MIRROR_BORROWED_LINES, MIRROR_BORROWED_TABLES,
    MIRROR_MODELS, MIRROR_OWN_LIMITS, MIRROR_TABLES, MODELS, OWN_SETUPS_AT_EVERY_TABLE,
    PLAYED_READS, SET_UP_APART, SET_UP_MODELS, SET_UP_READS, SET_UP_TOGETHER,
    SET_UP_TOGETHER_ELSEWHERE, SET_UP_TOGETHER_ELSEWHERE_WHERE_PRICED,
    SET_UP_TOGETHER_WHERE_PRICED, TABLES, WAIT_BEHIND,
};
use super::{
    empire_yields, grown_turns, growth_origin, ResearchOwed, VictoryEstimate, VictoryTarget,
    MAX_CLOCK_TURNS,
};
use crate::ai::AdvancedAi;
#[allow(unused_imports)]
use crate::chipcheck::{ChipCmp as _, PlatMath as _};
use crate::game::{Game, Item, MIRRORED_SEAT};
use crate::name::Name;
use crate::rules::Yields;
use crate::shared_sort::SharedSort;

/// Added to a clock before its logarithm is taken, so a road one turn from
/// done and one three turns from done are not a world apart.
pub(super) const LOG_OFFSET: f64 = 3.0;

/// The speed the clocks are fitted in the turns of: a game of another speed
/// is read in them (`stretch`), and told apart by its pace (`Seat::read`).
const FITTED_TURN_LIMIT: f64 = 250.0;

/// The readings every regime ends with: the shape of the table the game is
/// played at. The majors dealt, the logarithm of the game's turn limit
/// against the fitted speed's, and the difficulty's rung from Settler.
#[cfg(test)]
pub(super) const TABLE_READINGS: [&str; 3] = ["seats", "pace", "level"];

/// And after those, how the game was set up where a player can set it
/// otherwise, and how far the seat is in what that asks of it: the era the
/// game began in (the Ancient Era 0), how many sizes larger its map is than
/// its majors are dealt (fewer than none for a smaller one), the victory
/// types a winner needs past one, the allies on the seat's team, and the
/// victory types the seat has finished short of winning. Every one is
/// nought in a game set up as dealt, which is all the fits of
/// [`Fit::Played`] and [`Fit::Mirrored`] were shown; [`Fit::SetUp`] reads
/// them.
#[cfg(test)]
pub(super) const SETUP_READINGS: [&str; 5] = [
    "start_era",
    "map_size_step",
    "victories_past_one",
    "allies",
    "banked",
];

/// The table most games are played at, and the one the games of a setup of
/// the player's own were first recorded at: six majors, Online speed,
/// Prince.
const STOCK_TABLE: (usize, u32, usize) = (6, 250, 3);

/// The four launches of the Science victory, in the order they are built.
pub(super) const LAUNCHES: [&str; 4] = [
    "launch_earth_satellite",
    "launch_moon_landing",
    "launch_mars_colony",
    "exoplanet_expedition",
];

/// Where a seat stands on a road, as far as its clock is concerned. Each has
/// its own readings and its own fitted model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Regime {
    /// The Exoplanet Expedition is in flight.
    ScienceFlight,
    /// Launches are still to be researched and built.
    ScienceBuild,
    /// Visitors against every living rival's domestic tourists.
    Culture,
    /// A religion founded, rivals still to convert.
    Religion,
    /// No religion yet, and one can still be founded.
    ReligionOpen,
    /// Diplomatic Victory Points on the board.
    Diplomacy,
    /// No Diplomatic Victory Points yet.
    DiplomacyOpen,
    /// Capitals still to take.
    Domination,
    /// Launches still to come, and no city on the board to build them in: a
    /// rival a mirror has met and whose cities it has not found.
    ScienceUnseen,
    /// A rival a mirror has not met: nothing of it is known but that it is
    /// in the game.
    ScienceUnmet,
}

impl Regime {
    pub(super) const ALL: [Self; 10] = [
        Self::ScienceFlight,
        Self::ScienceBuild,
        Self::Culture,
        Self::Religion,
        Self::ReligionOpen,
        Self::Diplomacy,
        Self::DiplomacyOpen,
        Self::Domination,
        Self::ScienceUnseen,
        Self::ScienceUnmet,
    ];

    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::ScienceFlight => "science_flight",
            Self::ScienceBuild => "science_build",
            Self::Culture => "culture",
            Self::Religion => "religion",
            Self::ReligionOpen => "religion_open",
            Self::Diplomacy => "diplomacy",
            Self::DiplomacyOpen => "diplomacy_open",
            Self::Domination => "domination",
            Self::ScienceUnseen => "science_unseen",
            Self::ScienceUnmet => "science_unmet",
        }
    }

    #[cfg(test)]
    pub(super) const fn target(self) -> VictoryTarget {
        match self {
            Self::ScienceFlight | Self::ScienceBuild | Self::ScienceUnseen | Self::ScienceUnmet => {
                VictoryTarget::Science
            }
            Self::Culture => VictoryTarget::Culture,
            Self::Religion | Self::ReligionOpen => VictoryTarget::Religion,
            Self::Diplomacy | Self::DiplomacyOpen => VictoryTarget::Diplomacy,
            Self::Domination => VictoryTarget::Domination,
        }
    }

    /// The readings of this regime, in the order `Readings::values` holds
    /// them.
    pub(super) const fn readings(self) -> &'static [&'static str] {
        match self {
            Self::ScienceFlight => &[
                "frac",
                "left",
                "flight",
                "seats",
                "pace",
                "level",
                "start_era",
                "map_size_step",
                "victories_past_one",
                "allies",
                "banked",
            ],
            Self::ScienceBuild => &[
                "frac",
                "left",
                "cities",
                "score_share",
                "science",
                "known",
                "science_growth",
                "clock_flat",
                "clock_grown",
                "clock_steep",
                "launch_production",
                "research_share",
                "stages",
                "pad",
                "citizens",
                "seats",
                "pace",
                "level",
                "start_era",
                "map_size_step",
                "victories_past_one",
                "allies",
                "banked",
            ],
            Self::Culture => &[
                "frac",
                "left",
                "cities",
                "score_share",
                "visitors",
                "bar",
                "progress",
                "gap",
                "rate",
                "rise",
                "clock_flat",
                "closing",
                "tourism_growth",
                "tourism",
                "culture",
                "domestic",
                "unmet",
                "seats",
                "pace",
                "level",
                "start_era",
                "map_size_step",
                "victories_past_one",
                "allies",
                "banked",
            ],
            Self::Religion => &[
                "frac",
                "left",
                "cities",
                "score_share",
                "holdouts",
                "holdout_share",
                "missing",
                "largest",
                "nearest",
                "farthest",
                "following_share",
                "following",
                "units",
                "charges",
                "has_price",
                "price",
                "income",
                "bank",
                "afford",
                "home",
                "rival_converted",
                "religions",
                "clock_flat",
                "unmet",
                "seats",
                "pace",
                "level",
                "start_era",
                "map_size_step",
                "victories_past_one",
                "allies",
                "banked",
            ],
            Self::ReligionOpen => &[
                "frac",
                "left",
                "cities",
                "score_share",
                "income",
                "bank",
                "holy_sites",
                "slots",
                "seats",
                "pace",
                "level",
                "start_era",
                "map_size_step",
                "victories_past_one",
                "allies",
                "banked",
            ],
            Self::Diplomacy => &[
                "frac",
                "left",
                "cities",
                "score_share",
                "points",
                "points_left",
                "lead",
                "favor",
                "clock_slow",
                "clock_fast",
                "congress",
                "rival_points",
                "seats",
                "pace",
                "level",
                "start_era",
                "map_size_step",
                "victories_past_one",
                "allies",
                "banked",
            ],
            Self::DiplomacyOpen => &[
                "frac",
                "left",
                "cities",
                "score_share",
                "favor",
                "congress",
                "rival_points",
                "seats",
                "pace",
                "level",
                "start_era",
                "map_size_step",
                "victories_past_one",
                "allies",
                "banked",
            ],
            Self::Domination => &[
                "frac",
                "left",
                "cities",
                "score_share",
                "held",
                "remaining",
                "travel",
                "power",
                "edge",
                "power_share",
                "capture",
                "breach",
                "walls",
                "wars",
                "taken",
                "clock_flat",
                "alive",
                "seats",
                "pace",
                "level",
                "start_era",
                "map_size_step",
                "victories_past_one",
                "allies",
                "banked",
            ],
            Self::ScienceUnseen => &[
                "frac",
                "left",
                "cities_reported",
                "score_share",
                "science",
                "known",
                "science_growth",
                "done",
                "research_flat",
                "research_grown",
                "tree_flat",
                "tree_grown",
                "seats",
                "pace",
                "level",
                "start_era",
                "map_size_step",
                "victories_past_one",
                "allies",
                "banked",
            ],
            Self::ScienceUnmet => &[
                "frac",
                "left",
                "seats",
                "pace",
                "level",
                "start_era",
                "map_size_step",
                "victories_past_one",
                "allies",
                "banked",
            ],
        }
    }

    /// A fit's table holds one model for each regime, in the order of `ALL`.
    fn model(self, fit: Fit) -> &'static Model {
        debug_assert_eq!(Self::ALL[self as usize], self);
        &fit.models()[self as usize]
    }
}

/// Whose games a fit was made on. A seat is read the same way in all of
/// them, and the same readings finish differently: Firaxis's rivals do not
/// play as the engine's own agents do, and a mirror sees them only through
/// the figures the game publishes; a game begun in a later era, on another
/// size of map, in teams or asking more than one victory of its winner does
/// not run as one set up as dealt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fit {
    /// Games the engine played itself, every seat one of its own agents,
    /// set up as dealt.
    Played,
    /// Games of Civilization VI mirrored turn by turn.
    Mirrored,
    /// The engine's own games again, those set up as dealt and those with a
    /// setup of the player's own together, the setup among the readings
    /// ([`SETUP_READINGS`]).
    SetUp,
    /// The engine's own games at a table of two that only conquest can win,
    /// Score on the turn limit aside: the one kind of game its agents take
    /// a table by arms in. With [`Fit::ConquestOfThree`] the only fits with
    /// a clock for the Domination road. It reads that road beside whichever
    /// fit reads the game ([`conquest_fit`]), and is never the fit a game
    /// is read by ([`Fit::of`]).
    Conquest,
    /// The same at a table of three, fitted apart: a seat that did not
    /// conquer has to count for more there before the table's soonest clock
    /// reads closer than the forecaster's.
    ConquestOfThree,
}

impl Fit {
    #[cfg(test)]
    pub(super) const ALL: [Self; 5] = [
        Self::Played,
        Self::Mirrored,
        Self::SetUp,
        Self::Conquest,
        Self::ConquestOfThree,
    ];

    /// The fits of the Domination road, each of the games only conquest
    /// can win at one size of table.
    const OF_CONQUESTS: [Self; 2] = [Self::Conquest, Self::ConquestOfThree];

    /// The fit a game is read by ([`reader`]); for a game no fit speaks
    /// for, the one whose games it is nearest. A board carrying anything a
    /// host showed its seat is a mirror, and a mirror is read by the fit of
    /// mirrored games, but for the tables that fit has too few games of and
    /// the fit of the engine's own games was shown the closer at
    /// ([`MIRROR_BORROWED_TABLES`]): rivals with no bonus of the difficulty
    /// finish as the engine's own agents do.
    pub(super) fn of(g: &Game) -> Self {
        reader(g).unwrap_or(if is_mirror(g) && !borrowed(g) {
            Self::Mirrored
        } else {
            Self::Played
        })
    }

    /// The key the record files this fit under.
    #[cfg(test)]
    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::Played => "played",
            Self::Mirrored => "mirrored",
            Self::SetUp => "set_up",
            Self::Conquest => "conquest",
            Self::ConquestOfThree => "conquest_of_three",
        }
    }

    fn models(self) -> &'static [Model; 10] {
        match self {
            Self::Played => &MODELS,
            Self::Mirrored => &MIRROR_MODELS,
            Self::SetUp => &SET_UP_MODELS,
            Self::Conquest => &CONQUEST_MODELS,
            Self::ConquestOfThree => &CONQUEST_OF_THREE_MODELS,
        }
    }

    /// The shapes of table this fit is published at, sorted. A setup of the
    /// player's own is read at the tables of the engine's own games.
    fn tables(self) -> &'static [(usize, u32, usize)] {
        match self {
            Self::Played | Self::SetUp => &TABLES,
            Self::Mirrored => &MIRROR_TABLES,
            Self::Conquest => &CONQUEST_TABLES,
            Self::ConquestOfThree => &CONQUEST_OF_THREE_TABLES,
        }
    }

    /// How far a fit of conquests is carried to a setup of the player's
    /// own; `None` for a fit of another kind, which is carried by
    /// [`reader`].
    pub(super) fn conquest_reach(self) -> Option<&'static ConquestReach> {
        match self {
            Self::Conquest => Some(&CONQUEST_REACH),
            Self::ConquestOfThree => Some(&CONQUEST_OF_THREE_REACH),
            Self::Played | Self::Mirrored | Self::SetUp => None,
        }
    }
}

/// How far a fit of conquests is carried to a setup of the player's own, by
/// the games of its size played with one: each read by a fit made without
/// it, and closer by that clock than by the forecaster's.
#[derive(Debug)]
pub(super) struct ConquestReach {
    /// Each thing of the player's own, and how far it is set, the fit reads
    /// a game by when nothing else is set: every value on the way read
    /// closer.
    pub reads: &'static [(Setting, usize)],
    /// Whether it speaks for a game under the Mercy Rule.
    pub under_mercy: bool,
    /// How many things at once it speaks for, the Mercy Rule counted as
    /// one: every combination of that many, and of fewer, read closer.
    pub together: usize,
    /// Each thing it reads a game by with something else set beside it.
    pub reads_beside: &'static [(Setting, usize)],
    /// Whether it speaks for a game under the Mercy Rule with something
    /// else set beside it.
    pub under_mercy_beside: bool,
}

/// A thing of the player's own in a game's setup: what a game can be set up
/// with that none of the games [`Fit::Played`] was made on had.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Setting {
    /// The era the game begins in, counted from the Ancient Era.
    StartEra,
    /// A map so many sizes smaller than the game's majors are dealt.
    MapSmaller,
    /// A map so many sizes larger.
    MapLarger,
    /// A turn limit past the speed's own.
    LongerTurnLimit,
    /// A turn limit short of it by so many tenths of it, rounded up.
    ShorterTurnLimit,
    /// So many victory types asked of the winner, when more than one.
    VictoriesNeeded,
    /// The majors dealt into teams.
    Teams,
}

impl Setting {
    #[cfg(test)]
    pub(super) const ALL: [Self; 7] = [
        Self::StartEra,
        Self::MapSmaller,
        Self::MapLarger,
        Self::LongerTurnLimit,
        Self::ShorterTurnLimit,
        Self::VictoriesNeeded,
        Self::Teams,
    ];

    /// The name the record files this setting under.
    #[cfg(test)]
    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::StartEra => "start_era",
            Self::MapSmaller => "map_size_smaller",
            Self::MapLarger => "map_size_larger",
            Self::LongerTurnLimit => "longer_turn_limit",
            Self::ShorterTurnLimit => "shorter_turn_limit",
            Self::VictoriesNeeded => "required_victories",
            Self::Teams => "teams",
        }
    }
}

/// One road's readings for one seat on one turn.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Readings {
    pub regime: Regime,
    pub values: Vec<f64>,
}

impl Readings {
    /// With what every regime reads last: the table's shape and the game's
    /// setup, as the seat reads them.
    pub(super) fn seated(mut self, seat: &Seat) -> Self {
        self.values.extend(seat.table);
        self.values.extend(seat.setup);
        debug_assert_eq!(
            self.values.len(),
            self.regime.readings().len(),
            "{}: one value for each of the regime's readings",
            self.regime.name()
        );
        self
    }
}

/// A fitted clock: the readings it uses, the range each was seen in, and a
/// small network from them to the logarithm of the turns left.
///
/// A reading outside the range the fit saw is held at the range's edge, so a
/// board unlike any recorded one moves the clock no further than the most
/// extreme recorded board did.
pub(super) struct Model {
    /// Which of the regime's readings the model reads, by position.
    pub index: &'static [usize],
    pub low: &'static [f64],
    pub high: &'static [f64],
    pub mean: &'static [f64],
    pub scale: &'static [f64],
    /// The straight-line part: one weight for each reading used.
    pub linear: &'static [f64],
    /// The hidden layer: `hidden.len()` rows of one weight for each reading
    /// used and then the row's bias; `out` holds each row's weight in the
    /// answer.
    pub hidden: &'static [&'static [f64]],
    pub out: &'static [f64],
    pub bias: f64,
}

impl Model {
    /// Whether a fit has been checked in for this regime.
    fn fitted(&self) -> bool {
        !self.index.is_empty()
    }

    /// The logarithm of the turns left plus [`LOG_OFFSET`], at the fitted
    /// speed.
    pub(super) fn log_turns(&self, values: &[f64]) -> f64 {
        let inputs: Vec<f64> = self
            .index
            .iter()
            .enumerate()
            .map(|(slot, reading)| {
                let value = values.get(*reading).copied().unwrap_or(0.0);
                let value = if value.is_finite() { value } else { 0.0 };
                (value.clamp(self.low[slot], self.high[slot]) - self.mean[slot]) / self.scale[slot]
            })
            .collect();
        let mut answer = self.bias;
        for (weight, input) in self.linear.iter().zip(&inputs) {
            answer += weight * input;
        }
        for (row, weight) in self.hidden.iter().zip(self.out) {
            let mut sum = row[inputs.len()];
            for (cell, input) in row.iter().zip(&inputs) {
                sum += cell * input;
            }
            answer += weight * libm::tanh(sum);
        }
        answer
    }

    /// Turns left at the fitted speed.
    pub(super) fn turns(&self, values: &[f64]) -> f64 {
        (libm::exp(self.log_turns(values).clamp(-8.0, 12.0)) - LOG_OFFSET).max(0.0)
    }
}

/// How many of this game's turns pass for one turn of the fitted speed.
fn stretch(g: &Game) -> f64 {
    f64::from(g.game_speed.turn_limit()) / FITTED_TURN_LIMIT
}

/// A count of turns as a reading: at the fitted speed, on the scale the
/// clocks are fitted on.
fn turns_reading(g: &Game, turns: f64) -> f64 {
    let turns = if turns.is_finite() {
        turns.clamp(0.0, MAX_CLOCK_TURNS)
    } else {
        MAX_CLOCK_TURNS
    };
    libm::log(turns / stretch(g) + LOG_OFFSET)
}

/// A count or a yield as a reading.
fn size(value: f64) -> f64 {
    libm::log1p(value.max(0.0))
}

/// Every living major `pid` has to beat, met or not.
pub(super) fn rivals(g: &Game, pid: usize) -> Vec<usize> {
    g.players
        .iter()
        .filter(|p| p.id != pid && p.alive && p.is_major() && !g.same_team(pid, p.id))
        .map(|p| p.id)
        .collect()
}

/// The visitors a Culture victory has to pass: the most domestic tourists
/// any living rival has.
pub(super) fn culture_bar(g: &Game, pid: usize) -> i64 {
    rivals(g, pid)
        .iter()
        .map(|other| g.domestic_tourists(*other))
        .max()
        .unwrap_or(0)
}

/// A team's score, as the World Rankings add it up.
fn team_score(g: &Game, pid: usize) -> i64 {
    g.team_members(pid)
        .into_iter()
        .map(|member| g.score(member))
        .sum()
}

/// The readings every road shares: how far through its stock clock the game
/// is, the turns left on it, the seat's cities and its share of the score
/// against its best rival.
fn shared(g: &Game, pid: usize, rivals: &[usize]) -> [f64; 4] {
    let limit = f64::from(g.game_speed.turn_limit());
    let turn = f64::from(g.turn);
    let own = team_score(g, pid).max(0) as f64;
    let best = rivals
        .iter()
        .map(|other| team_score(g, *other))
        .max()
        .unwrap_or(0)
        .max(0) as f64;
    [
        turn / limit,
        turns_reading(g, limit - turn),
        size(g.player_city_ids(pid).len() as f64),
        own / (own + best).max(1.0),
    ]
}

/// Whether a board is a mirror: one carrying anything a host showed its seat.
fn is_mirror(g: &Game) -> bool {
    !g.observed_public_empire_stats.is_empty()
        || !g.observed_score.is_empty()
        || !g.host_observed.is_empty()
}

/// Whether a table is one a mirrored game is read at by the fit of the
/// engine's own games.
fn borrowed(g: &Game) -> bool {
    level(g).is_some_and(|level| {
        MIRROR_BORROWED_TABLES
            .binary_search(&(seats(g), g.game_speed.turn_limit(), level))
            .is_ok()
    })
}

/// The majors a game dealt in, alive or not.
fn seats(g: &Game) -> usize {
    g.players.iter().filter(|p| p.is_major()).count()
}

/// The difficulty's rung, Settler the lowest; `None` for one the game does
/// not name.
fn level(g: &Game) -> Option<usize> {
    crate::civ6::DIFFICULTIES
        .iter()
        .position(|rung| rung.civvis == g.difficulty)
}

/// The table's shape as every regime reads it ([`TABLE_READINGS`]). A
/// difficulty the game does not name reads as Prince; no fit is published
/// there (`fitted_for`).
fn table(g: &Game) -> [f64; 3] {
    [
        seats(g) as f64,
        libm::log(stretch(g)),
        level(g).unwrap_or(3) as f64,
    ]
}

/// How many sizes larger than its majors are dealt the game's map is, fewer
/// than none for a smaller one; `None` for a map of no size the game lists.
fn map_step(g: &Game) -> Option<isize> {
    let sizes = &crate::setup::CIV6_MAP_SIZES;
    let place = |size: &crate::setup::MapSize| sizes.iter().position(|other| other.id == size.id);
    let due = place(crate::setup::MapSize::for_players(seats(g)))?;
    let dealt =
        crate::setup::MapSize::from_dimensions(g.map.width, g.map.height).and_then(place)?;
    Some(dealt as isize - due as isize)
}

/// The game's setup as every regime reads it for one seat
/// ([`SETUP_READINGS`]).
fn setup(g: &Game, pid: usize) -> [f64; 5] {
    [
        g.start_era as f64,
        map_step(g).unwrap_or(0) as f64,
        g.effective_required_victories().saturating_sub(1) as f64,
        g.team_members(pid).len().saturating_sub(1) as f64,
        g.victories_won.get(&pid).map_or(0, |types| types.len()) as f64,
    ]
}

/// What every road's readings start from for one seat, read once: the
/// rivals it has to beat, the readings all its roads share, the table's
/// shape and the game's setup.
pub(super) struct Seat {
    rivals: Vec<usize>,
    shared: [f64; 4],
    table: [f64; 3],
    setup: [f64; 5],
}

impl Seat {
    pub(super) fn read(g: &Game, pid: usize) -> Self {
        let rivals = rivals(g, pid);
        let shared = shared(g, pid, &rivals);
        Self {
            rivals,
            shared,
            table: table(g),
            setup: setup(g, pid),
        }
    }
}

/// Living rivals the seat has not met.
fn unmet(g: &Game, pid: usize, rivals: &[usize]) -> f64 {
    rivals
        .iter()
        .filter(|other| !g.has_met(pid, **other))
        .count() as f64
}

/// The Science road's parts: for every stage still to build, the science its
/// technologies still cost and the turns its production takes at today's
/// pace. A clock for any growth can be rebuilt from these.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct ScienceParts {
    pub science: f64,
    /// Light-years the expedition has to cover.
    pub needed: f64,
    /// Science the whole tree costs, and the science of what is known.
    pub tree: f64,
    pub known: f64,
    /// Launches finished.
    pub done: usize,
    /// Distance left and speed, once the expedition is in flight.
    pub flying: Option<(f64, f64)>,
    pub launch_production: Option<f64>,
    /// Whether the launch city has its Spaceport.
    pub pad: bool,
    /// No tile for a Spaceport.
    pub no_site: bool,
    /// Each stage as (science its technologies still cost, build turns);
    /// empty when the road has no clock.
    pub stages: Vec<(f64, f64)>,
}

impl ScienceParts {
    pub(super) fn read(g: &Game, pid: usize, science: f64) -> Self {
        let player = &g.players[pid];
        let needed = g.science_victory_points_needed(pid);
        let mut parts = Self {
            science,
            needed,
            tree: g.rules.techs.keys().map(|tech| g.tech_cost(tech)).sum(),
            known: player
                .techs
                .iter()
                .map(|tech| g.tech_cost(tech))
                .sum::<f64>()
                + player.research_progress,
            done: LAUNCHES
                .iter()
                .filter(|name| player.science_projects.contains(**name))
                .count(),
            ..Self::default()
        };
        if player.science_projects.contains("exoplanet_expedition") {
            parts.flying = Some((
                (needed - g.science_victory_points(pid)).max(0.0),
                g.exoplanet_speed(pid),
            ));
            return parts;
        }
        let Some(cid) = AdvancedAi::science_drive_pick_launch_city_v2(g, pid) else {
            return parts;
        };
        let city = &g.cities[&cid];
        let production = g.city_yields(cid).production;
        parts.launch_production = Some(production);
        if production <= 0.0 || science <= 0.0 {
            return parts;
        }
        let build = |item: &Item| {
            let bank = if city.queue.first() == Some(item) {
                city.production
            } else {
                0.0
            };
            (g.item_cost_for_city(pid, cid, item) - bank).max(0.0)
                / (production * g.item_prod_mult(pid, cid, Some(item))).max(0.1)
        };
        let mut stages = Vec::new();
        let mut research = ResearchOwed::read(g, pid);
        research.toward(crate::name!("rocketry"));
        let pad = crate::name!("spaceport");
        parts.pad = AdvancedAi::city_has_spaceport(g, cid);
        if !parts.pad {
            let Some(pos) = city
                .queue
                .iter()
                .find_map(|item| match item {
                    Item::District { district, pos } if *district == pad => Some(*pos),
                    _ => None,
                })
                .or_else(|| g.district_sites(cid, pad).into_iter().next())
            else {
                parts.no_site = true;
                return parts;
            };
            let item = Item::District { district: pad, pos };
            stages.push((research.total(), build(&item)));
        }
        for name in LAUNCHES {
            if player.science_projects.contains(name) {
                continue;
            }
            let Some(project) = g.rules.projects.get(name) else {
                return parts;
            };
            if let Some(tech) = project.tech {
                research.toward(tech);
            }
            let item = Item::Project {
                project: Name::new(name),
            };
            stages.push((research.total(), build(&item)));
        }
        parts.stages = stages;
        parts
    }

    /// Turns until the last launch is built, with science and production
    /// both rising by the power `k` from the turn `origin`.
    pub(super) fn ready(&self, k: f64, origin: f64) -> f64 {
        let mut ready: f64 = 0.0;
        for (work, build) in &self.stages {
            let research = grown_turns(work / self.science, 0.0, k, origin);
            let start = ready.max(research);
            ready = start + grown_turns(*build, start, k, origin);
        }
        ready
    }
}

/// Where a faith stands against every living rival.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct FaithTally {
    /// Rivals a majority of whose cities do not follow the faith.
    pub holdouts: i64,
    /// Cities short of a majority, summed over the holdouts.
    pub missing: i64,
    /// The most cities any one holdout is short of.
    pub largest: i64,
    /// Hexes from our nearest city to the nearest and to the farthest city
    /// of a holdout; -1 with no such city.
    pub nearest: i64,
    pub farthest: i64,
    /// Cities anywhere following the faith.
    pub following: i64,
    /// Cities the rivals hold between them.
    pub rival_cities: i64,
}

impl FaithTally {
    /// `None` with no religion founded.
    pub(super) fn read(g: &Game, pid: usize, rivals: &[usize]) -> Option<Self> {
        let faith = g.players[pid].religion.as_deref()?;
        let own = g.player_city_ids(pid);
        let mut tally = Self {
            nearest: -1,
            farthest: -1,
            following: g.cities_following_religion(pid) as i64,
            ..Self::default()
        };
        for &other in rivals {
            let cities = g.player_city_ids(other);
            tally.rival_cities += cities.len() as i64;
            if g.civ_follows_religion(other, faith) {
                continue;
            }
            tally.holdouts += 1;
            let majority = cities.len() / 2 + 1;
            let held = cities
                .iter()
                .filter(|cid| g.city_religion(&g.cities[cid]) == Some(faith))
                .count();
            let short = majority.saturating_sub(held) as i64;
            tally.missing += short;
            tally.largest = tally.largest.max(short);
            for cid in cities {
                if let Some(distance) = own
                    .iter()
                    .map(|home| g.wdist(g.cities[home].pos, g.cities[&cid].pos))
                    .min()
                {
                    let distance = i64::from(distance);
                    tally.farthest = tally.farthest.max(distance);
                    if tally.nearest < 0 || distance < tally.nearest {
                        tally.nearest = distance;
                    }
                }
            }
        }
        Some(tally)
    }
}

/// What a faith has to spend on conversions: the units already out, and the
/// faith to buy more.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct FaithPurse {
    pub units: usize,
    pub charges: i32,
    /// The cheapest missionary, or apostle where no missionary is on sale.
    pub price: Option<f64>,
    pub bank: f64,
    pub income: f64,
}

impl FaithPurse {
    pub(super) fn read(g: &Game, pid: usize, faith: &str, income: f64) -> Self {
        let mut units = 0usize;
        let mut charges = 0i32;
        for uid in g.player_unit_ids(pid) {
            let unit = &g.units[&uid];
            if unit.religion.as_deref() == Some(faith)
                && g.rules.units[&unit.kind].religious_spread > 0.0
            {
                units += 1;
                charges += unit.charges;
            }
        }
        let price = g
            .player_city_ids(pid)
            .iter()
            .filter_map(|cid| {
                g.unit_purchase_cost(pid, *cid, "missionary", "faith")
                    .or_else(|| g.unit_purchase_cost(pid, *cid, "apostle", "faith"))
            })
            .min_by(|a: &f64, b: &f64| a.chip_cmp(b));
        Self {
            units,
            charges,
            price,
            bank: g.players[pid].faith,
            income,
        }
    }
}

/// The most of its own rivals a faith founded by one of `rivals` has
/// converted.
pub(super) fn rival_converted(g: &Game, rivals: &[usize]) -> i64 {
    rivals
        .iter()
        .filter_map(|other| {
            let faith = g.players[*other].religion.as_deref()?;
            let converted = self::rivals(g, *other)
                .into_iter()
                .filter(|third| g.civ_follows_religion(*third, faith))
                .count();
            Some(converted as i64)
        })
        .max()
        .unwrap_or(0)
}

/// Cities of `pid` with a Holy Site.
pub(super) fn holy_sites(g: &Game, pid: usize) -> usize {
    g.player_city_ids(pid)
        .iter()
        .filter(|cid| {
            g.cities[cid]
                .districts
                .iter()
                .any(|(district, _)| g.district_family(*district) == "holy_site")
        })
        .count()
}

/// Visitors a turn our tourism draws from `from`, as the Culture forecast
/// counts them.
pub(super) fn visitor_rate(g: &Game, pid: usize, from: &[usize]) -> f64 {
    let tourism = g.tourism_per_turn(pid).max(0.0);
    let religious = g.religious_tourism_per_turn(pid).clamp(0.0, tourism);
    let starting = g.players.iter().filter(|p| p.is_major()).count().max(1);
    from.iter()
        .map(|other| {
            (tourism - religious) * g.international_tourism_multiplier(pid, *other, false)
                + religious * g.international_tourism_multiplier(pid, *other, true)
        })
        .sum::<f64>()
        / (starting as f64 * crate::game::TOURISM_PER_VISITOR)
}

/// How fast the Culture bar rises: the most culture a turn any rival makes,
/// in domestic tourists.
pub(super) fn bar_rise(g: &Game, rivals: &[usize]) -> f64 {
    rivals
        .iter()
        .map(|other| empire_yields(g, *other).culture.max(0.0) / 100.0)
        .fold(0.0, f64::max)
}

/// The Domination road's parts: the capitals still standing against a seat,
/// how far off they are, and its army against theirs.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct DominationParts {
    /// The majors' original capitals on the map, and those the seat's side
    /// holds.
    pub capitals: usize,
    pub held: usize,
    /// Majors dealt in, and majors still alive.
    pub majors: usize,
    pub alive: usize,
    /// Capitals still to take.
    pub remaining: usize,
    /// Half the hexes from the seat's nearest city to each of them, summed.
    pub travel: f64,
    pub power: f64,
    /// The strongest holder of a capital still to take, and every living
    /// rival's army together.
    pub strongest: f64,
    pub rival_power: f64,
    /// A unit that can take a city, one that breaches walls, and whether
    /// any capital still to take can strike back.
    pub capture: bool,
    pub breach: bool,
    pub walls: bool,
    /// Living majors the seat is at war with.
    pub wars: usize,
    /// Cities the seat has captured so far.
    pub taken: i64,
}

impl DominationParts {
    /// `None` for a seat with no city to march from.
    pub(super) fn read(g: &Game, pid: usize) -> Option<Self> {
        let own = g.player_city_ids(pid);
        if own.is_empty() {
            return None;
        }
        let capitals: Vec<_> = g
            .cities
            .values()
            .filter(|city| city.is_capital && g.players[city.original_owner].is_major())
            .collect();
        let major = |p: &&crate::game::Player| p.is_major();
        let mut parts = Self {
            capitals: capitals.len(),
            held: capitals
                .iter()
                .filter(|city| city.owner == pid || g.same_team(pid, city.owner))
                .count(),
            majors: g.players.iter().filter(major).count(),
            alive: g.players.iter().filter(major).filter(|p| p.alive).count(),
            power: g.military_power(pid),
            taken: g.players[pid]
                .counters
                .get("captures")
                .copied()
                .unwrap_or(0),
            ..Self::default()
        };
        for city in capitals
            .iter()
            .filter(|city| city.owner != pid && !g.same_team(pid, city.owner))
        {
            let Some(distance) = own
                .iter()
                .map(|home| g.wdist(g.cities[home].pos, city.pos))
                .min()
            else {
                continue;
            };
            parts.travel += f64::from(distance) / 2.0;
            parts.strongest = parts.strongest.max(g.military_power(city.owner));
            parts.remaining += 1;
        }
        for other in g
            .players
            .iter()
            .filter(major)
            .filter(|p| p.id != pid && p.alive)
        {
            parts.rival_power += g.military_power(other.id);
            parts.wars += usize::from(g.is_at_war(pid, other.id));
        }
        let units = g.player_unit_ids(pid);
        parts.capture = units
            .iter()
            .any(|uid| g.rules.units[&g.units[uid].kind].is_melee_capable());
        parts.breach = units
            .iter()
            .any(|uid| g.rules.units[&g.units[uid].kind].siege);
        parts.walls = capitals
            .iter()
            .any(|city| city.owner != pid && g.city_can_strike(city));
        Some(parts)
    }
}

fn domination_readings(g: &Game, pid: usize, seat: &Seat) -> Option<Readings> {
    let shared = seat.shared;
    let parts = DominationParts::read(g, pid)?;
    if parts.remaining == 0 {
        return None;
    }
    let flag = |held: bool| f64::from(u8::from(held));
    // The planner's own count: the march, and twenty turns a capital.
    let flat = parts.travel + parts.remaining as f64 * f64::from(g.standard_duration(20).max(5));
    Some(Readings {
        regime: Regime::Domination,
        values: vec![
            shared[0],
            shared[1],
            shared[2],
            shared[3],
            parts.held as f64 / parts.capitals.max(1) as f64,
            parts.remaining as f64,
            size(parts.travel),
            size(parts.power),
            libm::log((parts.power.max(0.0) + 1.0) / (parts.strongest.max(0.0) + 1.0)),
            parts.power.max(0.0) / (parts.power.max(0.0) + parts.rival_power.max(0.0)).max(1.0),
            flag(parts.capture),
            flag(parts.breach),
            flag(parts.walls),
            parts.wars as f64,
            size(parts.taken as f64),
            turns_reading(g, flat),
            parts.alive as f64 / parts.majors.max(1) as f64,
        ],
    })
}

fn science_readings(g: &Game, pid: usize, yields: Yields, seat: &Seat) -> Option<Readings> {
    let shared = seat.shared;
    let parts = ScienceParts::read(g, pid, yields.science);
    if let Some((distance, speed)) = parts.flying {
        if speed <= 0.0 {
            return None;
        }
        return Some(Readings {
            regime: Regime::ScienceFlight,
            values: vec![shared[0], shared[1], turns_reading(g, distance / speed)],
        });
    }
    if parts.stages.is_empty() {
        // No city picked to launch from is a seat with none on the board
        // that could; a city picked and no stage is a road with no clock.
        // With nothing reported of the seat either, it is a rival a mirror
        // has not met.
        return parts
            .launch_production
            .is_none()
            .then(|| unseen_science(g, pid, &parts, seat).or_else(|| unmet_science(g, pid, seat)))
            .flatten();
    }
    let origin = growth_origin(g);
    let flight = parts.needed * 0.5;
    let work = parts.stages.last().map_or(0.0, |stage| stage.0) / parts.science;
    let build: f64 = parts.stages.iter().map(|stage| stage.1).sum();
    let citizens: i32 = g
        .player_city_ids(pid)
        .iter()
        .map(|cid| g.cities[cid].pop)
        .sum();
    Some(Readings {
        regime: Regime::ScienceBuild,
        values: vec![
            shared[0],
            shared[1],
            shared[2],
            shared[3],
            size(parts.science),
            parts.known / parts.tree.max(1.0),
            science_growth(g, &parts),
            turns_reading(g, parts.ready(0.0, origin) + flight),
            turns_reading(g, parts.ready(1.5, origin) + flight),
            turns_reading(g, parts.ready(2.5, origin) + flight),
            size(parts.launch_production.unwrap_or(0.0)),
            work / (work + build).max(1e-9),
            parts.stages.len() as f64,
            f64::from(u8::from(parts.pad)),
            size(f64::from(citizens)),
        ],
    })
}

/// The power science has risen by: science that has risen as a power of the
/// turn has banked `science * turn / (power + 1)`, so the power is read from
/// what is known.
fn science_growth(g: &Game, parts: &ScienceParts) -> f64 {
    (parts.science * f64::from(g.turn) / parts.known.max(1.0) - 1.0).clamp(-1.0, 8.0)
}

/// The Science road of a rival a mirror has not met
/// ([`Regime::ScienceUnmet`]). The game reports nothing of such a seat: no
/// science, no technology, no city. It is in the game all the same, and at a
/// table of Firaxis's rivals it is often the one that wins: the readings are
/// the turn and the table, and the fit says when a rival nothing was known
/// of went on to launch from here. Without it the seat has no Science clock
/// at all, and the table's soonest clock is some other seat's.
///
/// `None` on a board that is no mirror, where every seat is in full view,
/// and for the mirror's own seat and every rival it has met.
pub(super) fn unmet_science(g: &Game, pid: usize, seat: &Seat) -> Option<Readings> {
    (is_mirror(g) && pid != MIRRORED_SEAT && !g.has_met(MIRRORED_SEAT, pid)).then(|| Readings {
        regime: Regime::ScienceUnmet,
        values: vec![seat.shared[0], seat.shared[1]],
    })
}

/// The Science road read from what a seat is reported to have and from none
/// of its cities ([`Regime::ScienceUnseen`]): the science it makes, the
/// technologies it knows, the launches it has finished, the research the
/// rest still ask and the cities it is said to hold. A mirror is told all of
/// that of a rival it has met; where the rival's cities are it has to find
/// out, and until it has found one that could launch, the road has no stage
/// to read ([`ScienceParts::stages`]). The production that will build the
/// launches is not on the board: the fit says what seats with these figures
/// went on to take.
///
/// `None` for a seat in flight, which is read by its flight, and for one
/// with no science to read: a rival not met ([`unmet_science`]).
pub(super) fn unseen_science(
    g: &Game,
    pid: usize,
    parts: &ScienceParts,
    seat: &Seat,
) -> Option<Readings> {
    if parts.flying.is_some() || parts.science <= 0.0 {
        return None;
    }
    let player = &g.players[pid];
    let mut research = ResearchOwed::read(g, pid);
    research.toward(crate::name!("rocketry"));
    for name in LAUNCHES {
        if player.science_projects.contains(name) {
            continue;
        }
        if let Some(tech) = g.rules.projects.get(name).and_then(|project| project.tech) {
            research.toward(tech);
        }
    }
    let research = research.total() / parts.science;
    let tree = (parts.tree - parts.known).max(0.0) / parts.science;
    let origin = growth_origin(g);
    let reported = g
        .observed_public_empire_stats
        .get(&pid)
        .and_then(|stats| stats.city_count)
        .unwrap_or(0)
        .max(g.player_city_ids(pid).len());
    let shared = seat.shared;
    Some(Readings {
        regime: Regime::ScienceUnseen,
        values: vec![
            shared[0],
            shared[1],
            size(reported as f64),
            shared[3],
            size(parts.science),
            parts.known / parts.tree.max(1.0),
            science_growth(g, parts),
            parts.done as f64,
            turns_reading(g, research),
            turns_reading(g, grown_turns(research, 0.0, 1.5, origin)),
            turns_reading(g, tree),
            turns_reading(g, grown_turns(tree, 0.0, 1.5, origin)),
        ],
    })
}

fn culture_readings(g: &Game, pid: usize, yields: Yields, seat: &Seat) -> Option<Readings> {
    let (rivals, shared) = (seat.rivals.as_slice(), seat.shared);
    if rivals.is_empty() {
        return None;
    }
    let visitors = g.foreign_tourists(pid).max(0) as f64;
    let bar = culture_bar(g, pid) as f64 + 1.0;
    let gap = (bar - visitors).max(0.5);
    let rate = visitor_rate(g, pid, rivals);
    let rise = bar_rise(g, rivals);
    let closing = rate > rise;
    let flat = if closing {
        gap / (rate - rise)
    } else {
        MAX_CLOCK_TURNS
    };
    Some(Readings {
        regime: Regime::Culture,
        values: vec![
            shared[0],
            shared[1],
            shared[2],
            shared[3],
            size(visitors),
            size(bar),
            (visitors / bar).min(1.5),
            libm::log(gap),
            libm::log(rate.max(1e-3)),
            libm::log(rise.max(1e-3)),
            turns_reading(g, flat),
            f64::from(u8::from(closing)),
            // Visitors drawn at a rate that has risen as a power of the turn
            // number `rate * turn / (power + 1)`: the power, from the count.
            (rate * f64::from(g.turn) / visitors.max(1.0) - 1.0).clamp(-1.0, 12.0),
            size(g.tourism_per_turn(pid)),
            size(yields.culture),
            size(g.domestic_tourists(pid) as f64),
            unmet(g, pid, rivals),
        ],
    })
}

fn religion_readings(g: &Game, pid: usize, yields: Yields, seat: &Seat) -> Option<Readings> {
    let (rivals, shared) = (seat.rivals.as_slice(), seat.shared);
    if rivals.is_empty() {
        return None;
    }
    let player = &g.players[pid];
    let Some(faith) = player.religion.as_deref() else {
        let founded = g.religions_founded();
        if founded >= g.max_religions() {
            return None;
        }
        return Some(Readings {
            regime: Regime::ReligionOpen,
            values: vec![
                shared[0],
                shared[1],
                shared[2],
                shared[3],
                size(yields.faith),
                size(player.faith),
                holy_sites(g, pid) as f64,
                (g.max_religions() - founded) as f64,
            ],
        });
    };
    let tally = FaithTally::read(g, pid, rivals)?;
    let purse = FaithPurse::read(g, pid, faith, yields.faith);
    let income = purse.income.max(0.0);
    let afford = purse
        .price
        .map_or(0.0, |price| 3.0 * income / price.max(1.0));
    // The planner's own count: two charges for every city short, the faith
    // to buy what the units out do not cover, half a turn a hex to the
    // farthest holdout and three turns a city.
    let charges_needed = (tally.missing as f64 * 2.0 - f64::from(purse.charges.max(0))).max(0.0);
    let funding =
        (charges_needed / 3.0 * purse.price.unwrap_or(0.0) - purse.bank.max(0.0)).max(0.0);
    let flat =
        funding / income.max(1.0) + tally.farthest.max(0) as f64 / 2.0 + tally.missing as f64 * 3.0;
    let cities = g.cities.len().max(1) as f64;
    Some(Readings {
        regime: Regime::Religion,
        values: vec![
            shared[0],
            shared[1],
            shared[2],
            shared[3],
            tally.holdouts as f64,
            tally.holdouts as f64 / rivals.len() as f64,
            size(tally.missing as f64),
            size(tally.largest as f64),
            size(tally.nearest as f64),
            size(tally.farthest as f64),
            tally.following as f64 / cities,
            size(tally.following as f64),
            size(purse.units as f64),
            size(f64::from(purse.charges)),
            f64::from(u8::from(purse.price.is_some())),
            size(purse.price.unwrap_or(0.0)),
            size(income),
            size(purse.bank),
            libm::log(afford.max(1e-2)),
            f64::from(u8::from(g.civ_follows_religion(pid, faith))),
            rival_converted(g, rivals) as f64,
            g.religions_founded() as f64,
            turns_reading(g, flat),
            unmet(g, pid, rivals),
        ],
    })
}

fn diplomacy_readings(g: &Game, pid: usize, seat: &Seat) -> Option<Readings> {
    let (rivals, shared) = (seat.rivals.as_slice(), seat.shared);
    let player = &g.players[pid];
    let required = crate::game::DIPLOMATIC_VICTORY_POINTS as f64;
    let points = player.dvp.max(0) as f64;
    let rival_points = rivals
        .iter()
        .map(|other| g.players[*other].dvp)
        .max()
        .unwrap_or(0)
        .max(0) as f64;
    let favor = size(player.diplomatic_favor);
    let congress = f64::from(u8::from(g.world_era >= 2));
    if points <= 0.0 {
        return Some(Readings {
            regime: Regime::DiplomacyOpen,
            values: vec![
                shared[0],
                shared[1],
                shared[2],
                shared[3],
                favor,
                congress,
                rival_points,
            ],
        });
    }
    // The points so far read as a power of the turn: the turns until that
    // curve reaches the points a victory takes.
    let turn = f64::from(g.turn.max(1));
    let curve = |power: f64| turn * (libm::pow(required / points, 1.0 / power) - 1.0).max(0.0);
    Some(Readings {
        regime: Regime::Diplomacy,
        values: vec![
            shared[0],
            shared[1],
            shared[2],
            shared[3],
            points,
            libm::log((required - points).max(0.5)),
            points - rival_points,
            favor,
            turns_reading(g, curve(1.5)),
            turns_reading(g, curve(2.5)),
            congress,
            rival_points,
        ],
    })
}

/// The readings of one road for one seat; `None` when the road has no clock
/// from here (no launch site, every religion founded by somebody else, no
/// capital left to take) or is the Score road, which ends on the turn limit
/// and needs no fit.
pub(super) fn readings(
    g: &Game,
    pid: usize,
    target: VictoryTarget,
    yields: Yields,
    seat: &Seat,
) -> Option<Readings> {
    let read = match target {
        VictoryTarget::Science => science_readings(g, pid, yields, seat),
        VictoryTarget::Culture => culture_readings(g, pid, yields, seat),
        VictoryTarget::Religion => religion_readings(g, pid, yields, seat),
        VictoryTarget::Diplomacy => diplomacy_readings(g, pid, seat),
        VictoryTarget::Domination => domination_readings(g, pid, seat),
        VictoryTarget::Score => None,
    };
    read.map(|read| read.seated(seat))
}

/// Whether any regime of this road has a clock in a fit's table.
#[cfg(test)]
pub(super) fn fitted(fit: Fit, target: VictoryTarget) -> bool {
    Regime::ALL
        .iter()
        .any(|regime| regime.target() == target && regime.model(fit).fitted())
}

/// A road, as [`VictoryTarget::as_str`] names it, and the bias and slope of
/// the line a lent table's clock on it is read through.
pub(super) type RoadLine = (&'static str, f64, f64);

/// A table, as [`MIRROR_BORROWED_TABLES`] lists it, and its lines.
pub(super) type TableLines = ((usize, u32, usize), &'static [RoadLine]);

/// A lent table's clock, at the fitted speed, read through the line the
/// table's own mirrored games put on the road ([`MIRROR_BORROWED_LINES`]).
/// The game's rivals do not finish a road at the pace the engine's own
/// agents do from the same board, and the line is those games saying by how
/// much. Any other clock is left as it is.
pub(super) fn through_line(g: &Game, target: VictoryTarget, turns: f64) -> f64 {
    if !(is_mirror(g) && borrowed(g)) {
        return turns;
    }
    let table = level(g).map(|level| (seats(g), g.game_speed.turn_limit(), level));
    MIRROR_BORROWED_LINES
        .iter()
        .find(|(at, _)| Some(*at) == table)
        .and_then(|(_, lines)| lines.iter().find(|(road, _, _)| *road == target.as_str()))
        .map_or(turns, |&(_, bias, slope)| {
            let log_turns = bias + slope * libm::log(turns + LOG_OFFSET);
            (libm::exp(log_turns.clamp(-8.0, 12.0)) - LOG_OFFSET).max(0.0)
        })
}

/// Turns left on one road by its fitted clock, in this game's own turns;
/// `None` where the road has no readings from here or its regime no fit.
pub(super) fn turns_left(
    g: &Game,
    pid: usize,
    target: VictoryTarget,
    yields: Yields,
    seat: &Seat,
) -> Option<f64> {
    let readings = readings(g, pid, target, yields, seat)?;
    let regime = readings.regime;
    let model = Some(regime.model(Fit::of(g)))
        .filter(|model| model.fitted())
        .or_else(|| {
            conquest_fit(g)
                .map(|fit| regime.model(fit))
                .filter(|model| model.fitted())
        })?;
    Some(through_line(g, target, model.turns(&readings.values)) * stretch(g))
}

/// Whether Domination is the one road the game can be won by, Score on the
/// turn limit aside.
fn only_conquest(g: &Game) -> bool {
    let open = &g.victory_conditions;
    open.domination && !(open.science || open.culture || open.religious || open.diplomatic)
}

/// The fit of conquests that speaks for this game, if one does: one of the
/// engine's own that only conquest can win, at a table a fit of such games
/// is carried to ([`CONQUEST_TABLES`], [`CONQUEST_OF_THREE_TABLES`]), set up
/// as that fit can read it ([`conquest_setup`]).
///
/// The roster's agents do not take a table by arms while anything else can
/// be won there, and the fit of the engine's own games has no game to read
/// the Domination road from. They do where nothing else wins, at a table of
/// two or three: games played so were fitted apart, each size by itself,
/// and read closer by that fit's clock than by the forecaster's on the
/// readings the forecaster has one for. A seat the forecaster reads no
/// conquest for is given none ([`publish`]): the fitted clocks it would get
/// read further out than none. With another road open, at a larger table or
/// in a mirrored game the road keeps the forecaster
/// (`docs/eval/2026-12-23-victory-clock-live-games.md`).
fn conquest_fit(g: &Game) -> Option<Fit> {
    let at = (seats(g), g.game_speed.turn_limit(), level(g)?);
    let fit = Fit::OF_CONQUESTS
        .into_iter()
        .find(|fit| fit.tables().binary_search(&at).is_ok())?;
    (only_conquest(g) && !is_mirror(g) && g.seat_cheat_levels.is_empty() && conquest_setup(g, fit))
        .then_some(fit)
}

/// Whether a fit of conquests speaks for this game ([`conquest_fit`]).
fn conquest_fitted(g: &Game) -> bool {
    conquest_fit(g).is_some()
}

/// Whether a game is set up as a fit of conquests can read it: as dealt,
/// or with things of the player's own set as far as the fit is carried to
/// them ([`ConquestReach`]). One thing alone is read as far as games played
/// so read closer by that fit; several at once are, each no further than
/// games with something else set beside it read closer, and no more of them
/// than every combination played did (the Mercy Rule counted as one). The
/// fit has the setup among its readings and was made on those games too,
/// each judged by a fit made without it.
fn conquest_setup(g: &Game, fit: Fit) -> bool {
    let (Some(own), Some(reach)) = (own_settings(g), fit.conquest_reach()) else {
        return false;
    };
    let mercy = g.mercy_rule.is_some();
    let set = own.len() + usize::from(mercy);
    let (reads, under_mercy) = if set > 1 {
        (reach.reads_beside, reach.under_mercy_beside)
    } else {
        (reach.reads, reach.under_mercy)
    };
    set == 0
        || (set <= reach.together
            && own.iter().all(|thing| reads.contains(thing))
            && (!mercy || under_mercy))
}

/// Every thing of its own a game is set up with, and how far each is from
/// the setup the games of [`Fit::Played`] had: the era it begins in, the
/// sizes its map is off the one its majors are dealt, a turn limit that is
/// not its speed's own (the readings count on the speed's clock; one short
/// of it by the tenths it is short, [`tenths_short`]), the victory types its
/// winner needs when more than one, and teams. Empty for a game set up as
/// dealt; `None` for a map of no size the game lists.
fn own_settings(g: &Game) -> Option<Vec<(Setting, usize)>> {
    let mut own = Vec::new();
    if g.start_era != 0 {
        own.push((Setting::StartEra, g.start_era));
    }
    let step = map_step(g)?;
    if step < 0 {
        own.push((Setting::MapSmaller, step.unsigned_abs()));
    } else if step > 0 {
        own.push((Setting::MapLarger, step.unsigned_abs()));
    }
    let limit = g.game_speed.turn_limit();
    if g.max_turns > limit {
        own.push((Setting::LongerTurnLimit, 1));
    } else if g.max_turns < limit {
        own.push((Setting::ShorterTurnLimit, tenths_short(g.max_turns, limit)));
    }
    let needed = g.effective_required_victories();
    if needed > 1 {
        own.push((Setting::VictoriesNeeded, needed));
    }
    if g.players.iter().any(|p| p.team.is_some()) {
        own.push((Setting::Teams, 1));
    }
    Some(own)
}

/// How many tenths of its speed's own turn limit a game's limit is short by,
/// rounded up: a game cut a little short still mostly ends before its limit
/// and is read as the fits read any game; one cut far short ends on the
/// limit, which the forecaster's clock for it already is.
fn tenths_short(limit: u32, own: u32) -> usize {
    (own.saturating_sub(limit) * 10).div_ceil(own.max(1)) as usize
}

/// The fit that speaks for a game set up as this one is, its table apart
/// (`fitted_for`); `None` for a setup no fit was shown to read closer than
/// the forecaster.
///
/// A game set up as dealt is read by the fit of the engine's own games, or
/// as a mirror is ([`Fit::of`]). A setup of the player's own is read as far
/// as games the engine played with it read closer by a fit's clocks than by
/// the forecaster's (`docs/eval/2026-12-23-victory-clock-live-games.md`):
///
/// - One thing set, as far as it is set, that the fit of the engine's own
///   games reads closest although it never saw such a game
///   ([`PLAYED_READS`]): by that fit.
/// - Otherwise by the fit that has the setup among its readings
///   ([`Fit::SetUp`]), when everything set is something it reads closer,
///   that far ([`SET_UP_READS`]), no more things are set at once than
///   games played with several read closer by it ([`SET_UP_TOGETHER`]), and
///   no two of them are ones it read no closer together
///   ([`SET_UP_APART`]).
///
/// At the stock table, and at the others its fit is published at once games
/// with setups of their own were read closer there
/// ([`OWN_SETUPS_AT_EVERY_TABLE`]). More at once than read closer on every
/// road are read too, as many as games played so read closer on the roads
/// the forecaster has a clock for ([`SET_UP_TOGETHER_WHERE_PRICED`]), and
/// shown on those roads only (`only_where_priced`). At another table both
/// counts are the ones games played there bore out
/// ([`SET_UP_TOGETHER_ELSEWHERE`], [`SET_UP_TOGETHER_ELSEWHERE_WHERE_PRICED`]). A game under the Mercy Rule is its twin
/// without the rule cut short, whatever else it is, and is read as the twin
/// is ([`MERCY_RULE`]). All of it in the engine's own games only. A mirrored
/// game was recorded with one thing of its own, a turn limit: it is read by
/// the mirror's fit, at the tables that fit is published at, where the limit
/// is one the fit of the engine's own games reads alone and the mirrored
/// games recorded with such limits read closer so ([`MIRROR_OWN_LIMITS`]).
/// A seat dealt a difficulty of its own is in no fit's readings, and keeps
/// the forecaster.
fn reader(g: &Game) -> Option<Fit> {
    if !g.seat_cheat_levels.is_empty() {
        return None;
    }
    let own = own_settings(g)?;
    let mirror = is_mirror(g);
    if g.mercy_rule.is_some() && (mirror || !MERCY_RULE) {
        return None;
    }
    if own.is_empty() {
        return Some(if mirror && !borrowed(g) {
            Fit::Mirrored
        } else {
            Fit::Played
        });
    }
    if mirror {
        // Nothing of the player's own but a turn limit the mirror's fit reads.
        return (!borrowed(g) && own.iter().all(|limit| MIRROR_OWN_LIMITS.contains(limit)))
            .then_some(Fit::Mirrored);
    }
    let stock = at_stock_table(g);
    if !(stock || OWN_SETUPS_AT_EVERY_TABLE) {
        return None;
    }
    if let [only] = own[..] {
        if PLAYED_READS.contains(&only) {
            return Some(Fit::Played);
        }
    }
    let at_once = if stock {
        SET_UP_TOGETHER_WHERE_PRICED
    } else {
        SET_UP_TOGETHER_ELSEWHERE_WHERE_PRICED
    };
    let set = |kind: Setting| own.iter().any(|&(setting, _)| setting == kind);
    (own.len() <= at_once
        && own.iter().all(|setting| SET_UP_READS.contains(setting))
        && !SET_UP_APART
            .iter()
            .any(|&(one, other)| set(one) && set(other)))
    .then_some(Fit::SetUp)
}

/// Whether the game is at the table the stock games are played at.
fn at_stock_table(g: &Game) -> bool {
    level(g).is_some_and(|level| (seats(g), g.game_speed.turn_limit(), level) == STOCK_TABLE)
}

/// Whether the fit speaks for this game only on the roads the forecaster
/// has a clock of its own for: one with more things of the player's own at
/// once than read closer on every road at its table ([`SET_UP_TOGETHER`],
/// [`SET_UP_TOGETHER_ELSEWHERE`]). Games played so read closer by the fit
/// there, and no closer where it would put a clock and the forecaster none.
fn only_where_priced(g: &Game) -> bool {
    let on_every_road = if at_stock_table(g) {
        SET_UP_TOGETHER
    } else {
        SET_UP_TOGETHER_ELSEWHERE
    };
    own_settings(g).is_some_and(|own| own.len() > on_every_road)
}

/// Whether the fitted clocks speak for this game: one set up as the recorded
/// games were, at a table its fit carried to.
///
/// A fit made at one table does not carry to another by itself
/// (`docs/eval/2026-12-22-victory-clock-self-play-fit.md`), so the table's
/// shape is one of the readings, games were recorded at every size, speed
/// and difficulty, and [`TABLES`] lists the shapes at which the fitted
/// clocks were then the closer on games held out of the fit. Another map,
/// or fewer victories switched on, is the same table: there the fit held.
///
/// A board mirrored from a game of Civilization VI is read by a fit of its
/// own ([`Fit::Mirrored`]), made on recorded games of Civilization VI and
/// published at the shapes of [`MIRROR_TABLES`]: by the same rule
/// (`docs/eval/2026-12-23-victory-clock-every-table.md`), and at a table
/// with too few games for it where the table's own games read closer by
/// the fit beyond chance. At the shapes of [`MIRROR_BORROWED_TABLES`] it is
/// read by the fit of the engine's own games, which was the closer on the
/// mirrored games recorded there
/// (`docs/eval/2026-12-23-victory-clock-live-games.md`).
pub(super) fn fitted_for(g: &Game) -> bool {
    read_by_a_fit(g) || conquest_fitted(g)
}

/// Whether a fit reads the game ([`reader`]) at a table it is published at:
/// every road it has a model for then shows its clock. The fit of conquests
/// reads one road beside it, or alone where no fit reads the game
/// ([`conquest_fitted`]).
fn read_by_a_fit(g: &Game) -> bool {
    let Some(level) = level(g) else {
        return false;
    };
    reader(g).is_some_and(|fit| {
        fit.tables()
            .binary_search(&(seats(g), g.game_speed.turn_limit(), level))
            .is_ok()
    })
}

/// The fitted clocks of one seat's roads, each with its place in `forecasts`:
/// a road with readings and a fit for their regime, the roads the seat has
/// finished apart (a game that asks more than one victory of its winner
/// plays on past them, and they have no clock left to fit). A seat more than
/// one road short of winning finishes one and then the next, which the fit,
/// reading each road on its own, calls early: each road behind the seat's
/// soonest waits [`WAIT_BEHIND`] turns for every road ahead of it that the
/// seat has to finish first.
pub(super) fn fitted_clocks(
    g: &Game,
    pid: usize,
    yields: Yields,
    forecasts: &[VictoryEstimate],
) -> Vec<(usize, f64)> {
    let seat = Seat::read(g, pid);
    let banked = g.victories_won.get(&pid);
    let mut fitted: Vec<(usize, f64)> = forecasts
        .iter()
        .enumerate()
        .filter(|(_, forecast)| {
            !banked.is_some_and(|types| types.contains(forecast.target.as_str()))
        })
        .filter_map(|(slot, forecast)| {
            Some((slot, turns_left(g, pid, forecast.target, yields, &seat)?))
        })
        .collect();
    let short = g
        .effective_required_victories()
        .saturating_sub(banked.map_or(0, |types| types.len()));
    if short > 1 {
        let mut soonest_first: Vec<usize> = (0..fitted.len()).collect();
        soonest_first.sort_by_shared(|&a, &b| fitted[a].1.chip_cmp(&fitted[b].1));
        for (ahead, at) in soonest_first.into_iter().enumerate() {
            fitted[at].1 += WAIT_BEHIND * stretch(g) * ahead.min(short - 1) as f64;
        }
    }
    fitted
}

/// Replace the forecaster's clock with the fitted one wherever a road has
/// one ([`fitted_clocks`]). Any other road keeps the forecaster's own clock,
/// or its lack of one; and so does a road the forecaster has no clock for
/// where the fit speaks only for the ones it has ([`only_where_priced`], and
/// the Domination road wherever it is fitted: [`conquest_fitted`]). In a
/// game the fit of conquests alone speaks for, that road is the one replaced.
pub(super) fn publish(g: &Game, pid: usize, yields: Yields, forecasts: &mut [VictoryEstimate]) {
    if !fitted_for(g) {
        return;
    }
    let every_road = read_by_a_fit(g);
    let only_priced = only_where_priced(g);
    for (slot, turns) in fitted_clocks(g, pid, yields, forecasts) {
        let forecast = &mut forecasts[slot];
        let conquest = forecast.target == VictoryTarget::Domination;
        if !(every_road || conquest) {
            continue;
        }
        if (only_priced || conquest) && forecast.finish_turn.is_none() {
            continue;
        }
        if forecast.bottleneck == "unmet_rivals" {
            forecast.bottleneck = "fitted_clock".into();
        }
        let confidence = forecast.confidence.max(0.5);
        forecast.finish_turn = None;
        forecast.optimistic_finish_turn = None;
        forecast.finish(g.turn, turns, confidence);
    }
}

#[cfg(test)]
mod tests;
