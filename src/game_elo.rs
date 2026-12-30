//! Game Elo: how strongly each empire is playing *this* game, on the scale of
//! the published ratings.
//!
//! A rated player's reading starts at their own rating and moves by what the
//! game says so far. With `p` the chance of winning from here, it is the rating
//! a win would leave weighted by `p`, and the rating a loss from here would
//! leave weighted by `1 - p`:
//!
//! ```text
//! reading = own + p * win - (1 - p) * loss
//! win     = WIN  * (1 - p0) + PLACE * (1 - e0)
//! loss    = WIN  * p0       + PLACE * (e0 - e),   never below nought
//! ```
//!
//! `p0` is the chance the seat sat down with and `e0` the share of its rivals it
//! was expected to finish ahead of; `e` is the share it would finish ahead of if
//! it lost from here. So beating a strong table is worth more than beating a weak
//! one, a win always ends above the player's own rating and a loss never does, and
//! the reading before the end is what the readings at the end average out to. The
//! two gains bound how far one game can move anybody: a 1500 player does not play
//! a game at 2100.
//!
//! A player nothing has rated (a person, mostly) is taken to be as strong as its rivals
//! until the board says otherwise, and the board is trusted with more of the say as the
//! game goes on: it gives the rating of the agents who hold such an empire against such
//! rivals by this turn. The same rule then applies to that. The estimate is rough, so
//! the chances are averaged over the ratings it could as well be.
//!
//! The chances come from a model fitted to complete games between rated agents
//! (`tools/game_elo/fit.py`, `data/game_elo.json`). It reads what
//! [`crate::odds`] reads and the published victory clocks as well.
//! `docs/ELO.md`, "Game Elo", has how it was made and how it scores on games it
//! never saw.
//!
//! Nothing here is an outcome of the game. The Mercy Rule keeps to
//! [`crate::odds::mercy_leader`].

pub mod civ6;

use crate::ai::AdvancedAi;
use crate::game::Game;
use crate::odds;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// Elo points in one unit of log odds.
const PER_LOGIT: f64 = 173.717_792_761_797_6;
/// What the model reads of a living seat before its clocks.
const POSITION: usize = 11;
/// With the soonest clock, read twice.
const BOARD: usize = POSITION + 2;
/// With the Score where the turn limit decides, and before them all the player's
/// rating and its difficulty's bonus.
const INPUTS: usize = BOARD + 3;
/// Where the rating, the bonus and the Score stand among the inputs.
const RATING: usize = 0;
const BONUS: usize = 1;
const LIMIT: usize = INPUTS - 1;
/// A game with no turn limit is read as one with this many Online turns left.
const FAR: f64 = 400.0;
/// The sizes of table `fit.py` fits.
const SIZES: [usize; 4] = [2, 4, 6, 8];
/// The first Online turn an unrated player is read on.
const FIRST_UNRATED: f64 = 10.0;
/// What the fit calls the agent that plays when nobody was chosen.
pub const HOUSE: &str = "house";
/// Further from anybody than the board can put a seat: out of the game, or its
/// winner.
const BEYOND: f64 = 1e6;

#[derive(Deserialize)]
struct Model {
    floors: BTreeMap<String, f64>,
    win_gain: f64,
    place_gain: f64,
    ramp: f64,
    /// How late a victory comes against its published clock: so many times the
    /// turns it names, and so many more for each Online turn after `late_from`,
    /// up to as many as it names.
    late: BTreeMap<String, [f64; 2]>,
    late_from: f64,
    /// By kind of table ([`kind`]).
    tables: BTreeMap<String, Table>,
    knots: Vec<f64>,
    /// At each knot: a level for each of [`SIZES`], then what each figure of the
    /// board counts, what each counts against the rivals', the bonus the rivals
    /// have over the player and the bonus it has itself.
    play: Vec<Vec<f64>>,
    /// The standard error of `play` at each knot.
    unsure: Vec<f64>,
    /// And of taking an unrated player for as strong as its rivals.
    newcomer: f64,
    unrated: BTreeMap<String, f64>,
    /// How strong they are at an even table of each size, on the scale of [`Setup::elo`].
    unrated_form: BTreeMap<String, BTreeMap<String, f64>>,
}

/// How strong each agent is now at one kind of table the ratings are measured at.
/// `tools/game_elo/form.py` reads it off their newest games.
#[derive(Deserialize)]
struct Setup {
    players: usize,
    /// The victories that end a game there beside the Score.
    victories: Vec<String>,
    elo: BTreeMap<String, f64>,
}

fn setups() -> &'static BTreeMap<String, Setup> {
    static SETUPS: OnceLock<BTreeMap<String, Setup>> = OnceLock::new();
    SETUPS.get_or_init(|| {
        serde_json::from_str(include_str!("../data/strategy_elo_form.json"))
            .expect("data/strategy_elo_form.json is what tools/game_elo/form.py wrote")
    })
}

/// How strong each agent is now at the measured kind of table nearest to this one: by
/// its players, and then by the victories that can end it.
fn form(game: &Game) -> &'static BTreeMap<String, f64> {
    let on = game.effective_victory_conditions();
    let on = [
        ("science", on.science),
        ("culture", on.culture),
        ("religious", on.religious),
        ("diplomatic", on.diplomatic),
        ("domination", on.domination),
    ];
    let players = game.players.iter().filter(|seat| seat.is_major()).count();
    let apart = |setup: &Setup| {
        let named = |name: &str| setup.victories.iter().any(|other| other == name);
        let other = on.iter().filter(|(name, on)| named(name) != *on).count();
        (setup.players.abs_diff(players), other)
    };
    let nearest = setups()
        .iter()
        .min_by_key(|(name, setup)| (apart(setup), *name));
    &nearest.expect("form.py writes every setup").1.elo
}

/// What a kind of table makes of ratings and boards.
#[derive(Deserialize)]
struct Table {
    /// What a point of rating is worth, what a point of bonus is, and how much of
    /// either shows in who finishes ahead of whom.
    strength: [f64; 3],
    /// Each input's weight in the opening, then each one's at the end.
    win: Vec<f64>,
    order: Vec<f64>,
}

/// The order of [`Position::values`], and the names `fit.py` gives its floors.
const NAMES: [&str; POSITION] = [
    "score",
    "military",
    "cities",
    "techs",
    "civics",
    "production",
    "gold",
    "science",
    "culture",
    "faith",
    "diplomacy",
];

fn model() -> &'static Model {
    static MODEL: OnceLock<Model> = OnceLock::new();
    MODEL.get_or_init(|| {
        serde_json::from_str(include_str!("../data/game_elo.json"))
            .expect("data/game_elo.json is what tools/game_elo/fit.py wrote")
    })
}

/// The rating of the house rivals: the agent that plays when nobody was chosen.
/// The fit measured it at tables of rated agents.
pub fn house_elo() -> Option<f64> {
    model().unrated.get(HOUSE).copied()
}

/// Somebody with a rating: the published one, and the agent it is the rating of, by its
/// roster name or [`HOUSE`]. A bare number is a rating of nobody known.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rated {
    pub elo: f64,
    pub agent: Option<&'static str>,
}

impl From<f64> for Rated {
    fn from(elo: f64) -> Self {
        Rated { elo, agent: None }
    }
}

/// The house rivals, or `None` if the fit met none.
pub fn house() -> Option<Rated> {
    house_elo().map(|elo| Rated {
        elo,
        agent: Some(HOUSE),
    })
}

/// What the model says of one seat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Forecast {
    /// Its chance of being among the winners as it sat down, and now.
    pub start: f64,
    pub now: f64,
    /// What its position alone is worth against the living field, in Elo.
    pub standing: f64,
    /// `None` for an unrated player in the opening or out of the game.
    pub reading: Option<Reading>,
}

/// One player's Game Elo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    /// How strongly it is playing this game.
    pub elo: f64,
    /// Its own rating, or for an unrated player the rating such play has.
    pub own: f64,
    pub rated: bool,
    /// What a win would make it, and what a loss from here would leave.
    pub if_won: f64,
    pub if_lost: f64,
}

impl Reading {
    /// What a game says of a rating of `own`. `view` is the chance the seat sat down with
    /// and the share of its rivals it was expected to finish ahead of, then both as they
    /// are now; `gains` is what the whole of each is worth. A win is worth no less than
    /// `least`.
    fn of(own: f64, rated: bool, view: [f64; 4], gains: [f64; 2], least: f64) -> Reading {
        let [start, stood, chance, stands] = view;
        // Whoever wins has beaten everybody, so nobody beats fewer than it wins.
        let (stood, stands) = (stood.max(start), stands.max(chance));
        let left = ((stands - chance) / (1.0 - chance).max(1e-9)).clamp(0.0, 1.0);
        let win = (gains[0] * (1.0 - start) + gains[1] * (1.0 - stood)).max(least);
        let loss = (gains[0] * start + gains[1] * (stood - left)).max(0.0);
        Reading {
            elo: own + chance * win - (1.0 - chance) * loss,
            own,
            rated,
            if_won: own + win,
            if_lost: own - loss,
        }
    }
}

/// A living seat as the model reads it.
#[derive(Clone, Copy)]
struct Position {
    values: [f64; POSITION],
    /// Online turns to its soonest win.
    clock: f64,
}

impl Position {
    fn board(&self) -> [f64; BOARD] {
        let model = model();
        let mut board = [0.0; BOARD];
        for ((input, value), name) in board.iter_mut().zip(self.values).zip(NAMES) {
            *input = libm::log(value.max(0.0) + model.floors[name]);
        }
        board[POSITION] = -libm::log(self.clock + 3.0);
        board[POSITION + 1] = -self.clock / 25.0;
        board
    }
}

/// How many of this game's turns make one at Online speed.
pub(crate) fn stretch(game: &Game) -> f64 {
    game.speed_spec().cost_pct / 50.0
}

/// Online turns to the turn limit.
fn turns_left(game: &Game) -> f64 {
    if game.played_on() || !(1..100_000).contains(&game.max_turns) {
        return FAR;
    }
    let left = f64::from(game.max_turns.saturating_sub(game.turn));
    (left / stretch(game)).min(FAR)
}

/// A road to a win by its name, and the turn its published clock gives.
pub type Clock = (&'static str, f64);

/// Online turns to the seat's soonest win, each road as late as it usually is.
/// Nobody wins after the limit, so a seat with no road to a win is as far from
/// one as the limit is.
fn soonest(game: &Game, clocks: &[Clock]) -> f64 {
    let (model, pace) = (model(), stretch(game));
    let turn = f64::from(game.turn);
    let over = (turn / pace - model.late_from).max(0.0);
    let roads = clocks.iter().map(|(road, finish)| {
        let [times, more] = model.late.get(*road).copied().unwrap_or([1.0, 0.0]);
        let left = (finish - turn).max(0.0) / pace;
        times * left + (more * over).min(left)
    });
    roads.fold(turns_left(game), f64::min)
}

fn position(game: &Game, pid: usize, clocks: &[Clock]) -> Position {
    let mut sum = [0.0; 5];
    let cities = game.player_city_ids(pid);
    for city in &cities {
        let y = game.city_yields(*city);
        for (sum, value) in
            sum.iter_mut()
                .zip([y.production, y.gold, y.science, y.culture, y.faith])
        {
            *sum += value;
        }
    }
    let player = &game.players[pid];
    let [production, gold, science, culture, faith] = sum;
    Position {
        values: [
            game.score(pid) as f64,
            game.military_power(pid),
            cities.len() as f64,
            player.techs.len() as f64,
            player.civics.len() as f64,
            production,
            gold,
            science,
            culture,
            faith,
            player.dvp as f64,
        ],
        clock: soonest(game, clocks),
    }
}

/// Whether the games the model was fitted to are games like this one: an empire
/// built from the Ancient era on, all of it on the board.
pub fn covers(game: &Game) -> bool {
    !game.is_arena() && game.start_era == 0 && !odds::partial_board(game)
}

/// The forecast for every major at the table, keyed by seat. `rating` is the
/// player's own, `None` where nothing has rated them; `clocks` are the published
/// ones of a living seat's roads to a win. `None` where the model does not
/// apply or no victory is on.
///
/// Where nobody has a bonus and somebody chose the agents, the chances go by how strong
/// each is now at such a table ([`form`]). A rating is the mean of days of games at other
/// tables, and the agents change daily. The reading still starts from the rating.
pub fn table<R: Into<Rated>>(
    game: &Game,
    rating: impl Fn(usize) -> Option<R>,
    clocks: impl Fn(usize) -> Vec<Clock>,
) -> Option<BTreeMap<usize, Forecast>> {
    if !covers(game) || !odds::any_victory_enabled(game) {
        return None;
    }
    let model = model();
    let turn = f64::from(game.turn) / stretch(game);
    let mut seats = seated(game, rating, clocks);
    let of = &model.tables[&kind(game, &seats)];
    let error = at_turn(&model.unsure, turn);
    let trust = model.newcomer.powi(2) / (model.newcomer.powi(2) + error.powi(2));
    let guesses: Vec<Option<f64>> = (0..seats.len())
        .map(|at| {
            let plays = plays_like(&seats, at, turn)?;
            let rivals = seats.iter().filter(|other| other.side != seats[at].side);
            let level = mean(rivals.filter_map(|other| other.own));
            Some(level.map_or(plays, |level| trust * plays + (1.0 - trust) * level))
        })
        .collect();
    for (seat, guess) in seats.iter_mut().zip(guesses) {
        seat.own = seat.own.or(guess);
    }
    // Somebody out of the game whom nothing rated has no reading, and the others
    // are read against an ordinary player there.
    let usual = mean(seats.iter().filter_map(|seat| seat.own)).unwrap_or(0.0);
    let elo: Vec<f64> = seats.iter().map(|seat| seat.own.unwrap_or(usual)).collect();
    let field = Field::new(game, &seats, turn);
    let won = game.winner.is_some().then(|| game.winning_players());
    let outlook = |elo: &[f64]| field.outlook(elo, of, won.as_deref());
    let mut view = outlook(&elo);
    // A rating read off the board could as well be some way above or below: the
    // mean over three points of a normal spread, one unrated player at a time.
    let (sure, spread) = (view.clone(), (3.0 * trust).sqrt() * error);
    for at in (0..seats.len()).filter(|at| !seats[*at].rated) {
        for off in [-spread, spread] {
            let mut elo = elo.clone();
            elo[at] += off;
            view.add(&outlook(&elo), &sure, 1.0 / 6.0);
        }
    }

    let standing = field.price(&of.win, None);
    let read = |at: usize| {
        let seat = &seats[at];
        let view = view.0[at].map(|share| share.clamp(0.0, 1.0));
        let has_rival = seats.iter().any(|other| other.side != seat.side);
        let reads = has_rival && (seat.rated || turn >= FIRST_UNRATED);
        let gains = [model.win_gain, model.place_gain];
        let reading = seat.own.filter(|_| reads);
        let reading = reading.map(|own| Reading::of(own, seat.rated, view, gains, 0.0));
        let forecast = Forecast {
            start: view[0],
            now: view[2],
            standing: PER_LOGIT * standing[at].max(-10.0),
            reading,
        };
        (seat.pid, forecast)
    };
    Some((0..seats.len()).map(read).collect())
}

/// The share of its rivals each major finished ahead of, keyed by seat: all of them
/// for whoever won, then by how close to winning the last board had each. A tie counts
/// half and whoever was out of the game is behind everybody left in it. No rating
/// comes into it. A game stopped with no winner is told by its last board alone.
/// `None` where [`table`] has nothing to say.
///
/// A finished game says more this way than by its winner alone: a table of six has
/// one winner and five players who may have been a turn or an age away from it.
pub fn finish(game: &Game, clocks: impl Fn(usize) -> Vec<Clock>) -> Option<BTreeMap<usize, f64>> {
    if !covers(game) || !odds::any_victory_enabled(game) {
        return None;
    }
    let seats = seated(game, |_| None::<Rated>, clocks);
    let field = Field::new(game, &seats, f64::from(game.turn) / stretch(game));
    let order = field.places(
        &model().tables[&kind(game, &seats)],
        &game.winning_players(),
    );
    let ahead = |at: usize| ahead_of(&seats, at, |other| placed_ahead(order[at] - order[other]));
    let pids = seats.iter().map(|seat| seat.pid);
    Some(pids.zip((0..seats.len()).map(ahead)).collect())
}

/// [`finish`] by the published victory clocks, to three decimals: what a log of self-play
/// keeps of a game beside its winner. Empty where [`finish`] has nothing to say.
pub fn finishes(game: &Game) -> BTreeMap<usize, f64> {
    let clocks = |pid: usize| {
        let roads = AdvancedAi::victory_clocks(game, pid);
        let named = roads
            .iter()
            .filter_map(|road| Some((road.target.as_str(), road.finish_turn?)));
        named.collect()
    };
    let short = |(pid, share): (usize, f64)| (pid, (share * 1000.0).round() / 1000.0);
    let shares = finish(game, clocks).unwrap_or_default();
    shares.into_iter().map(short).collect()
}

/// The majors at the table with what they are rated and what they hold.
fn seated<R: Into<Rated>>(
    game: &Game,
    rating: impl Fn(usize) -> Option<R>,
    clocks: impl Fn(usize) -> Vec<Clock>,
) -> Vec<Seat> {
    let majors = game.players.iter().filter(|player| player.is_major());
    let mut seats: Vec<Seat> = majors
        .map(|player| {
            let pid = player.id;
            let position =
                odds::still_playing(game, pid, true).then(|| position(game, pid, &clocks(pid)));
            let rated: Option<Rated> = rating(pid).map(Into::into);
            Seat {
                pid,
                side: player.team.map_or(Side::Alone(pid), Side::Team),
                position,
                own: rated.map(|rated| rated.elo),
                rated: rated.is_some(),
                agent: rated.and_then(|rated| rated.agent),
                form: None,
                bonus: odds::handicap_elo(game, pid),
            }
        })
        .collect();
    if !among_house(&seats) && !any_bonus(&seats) {
        let (known, size) = (form(game), size(seats.len()).1.to_string());
        let others = |agent: &str| model().unrated_form.get(agent)?.get(&size).copied();
        for seat in &mut seats {
            let form = |agent| known.get(agent).copied().or_else(|| others(agent));
            seat.form = seat.agent.and_then(form);
        }
    }
    seats
}

/// One seat against the site's own rivals: what a person sits down to.
fn among_house(seats: &[Seat]) -> bool {
    let house = seats.iter().filter(|seat| seat.agent == Some(HOUSE));
    house.count() + 1 >= seats.len()
}

/// Whether anybody plays with a bonus the others lack.
fn any_bonus(seats: &[Seat]) -> bool {
    seats.iter().any(|seat| seat.bonus != seats[0].bonus)
}

/// What the forecast takes each seat's strength to be, in Elo points: its form where that
/// is known. A seat without stands as far from the others as its rating does from theirs.
fn strengths(seats: &[Seat], elo: &[f64]) -> Vec<f64> {
    let known = seats.iter().filter_map(|seat| Some(seat.form? - seat.own?));
    let lift = mean(known).unwrap_or(0.0);
    let each = seats.iter().zip(elo);
    each.map(|(seat, elo)| seat.form.unwrap_or(elo + lift))
        .collect()
}

/// The mean of `of` over the rivals of the seat at `at`.
fn ahead_of(seats: &[Seat], at: usize, of: impl Fn(usize) -> f64) -> f64 {
    let rivals = (0..seats.len()).filter(|other| seats[*other].side != seats[at].side);
    mean(rivals.map(of)).unwrap_or(0.0)
}

/// Whether so much between two finishers puts the first ahead.
fn placed_ahead(gap: f64) -> f64 {
    f64::from(gap > 0.0) + 0.5 * f64::from(gap == 0.0)
}

#[derive(Clone, Copy, PartialEq)]
enum Side {
    Alone(usize),
    Team(usize),
}

struct Seat {
    pid: usize,
    side: Side,
    position: Option<Position>,
    own: Option<f64>,
    rated: bool,
    agent: Option<&'static str>,
    /// How strong that agent is now at such a table, where the forecast goes by it.
    form: Option<f64>,
    bonus: f64,
}

/// What the ratings and the board say of each seat: the chance it sat down with,
/// the share of its rivals it was expected to finish ahead of, and both as they are
/// now.
#[derive(Clone)]
struct Outlook(Vec<[f64; 4]>);

impl Outlook {
    fn add(&mut self, other: &Outlook, from: &Outlook, part: f64) {
        for ((sum, other), from) in self.0.iter_mut().zip(&other.0).zip(&from.0) {
            for ((sum, other), from) in sum.iter_mut().zip(other).zip(from) {
                *sum += part * (other - from);
            }
        }
    }
}

/// The table's position with everything read that no rating changes.
struct Field<'a> {
    seats: &'a [Seat],
    living: Vec<usize>,
    /// Each living seat's inputs against the living field's middle, but for its
    /// strength.
    against: Vec<[f64; INPUTS]>,
    turn: f64,
    phase: f64,
}

impl Field<'_> {
    fn new<'a>(game: &Game, seats: &'a [Seat], turn: f64) -> Field<'a> {
        let (living, positions): (Vec<usize>, Vec<Position>) = seats
            .iter()
            .enumerate()
            .filter_map(|(at, seat)| Some((at, seat.position?)))
            .unzip();
        let first = positions.iter().map(|seat| seat.clock).fold(FAR, f64::min);
        // How much the Score decides: more as the limit nears, if nobody wins before it.
        let on = game.effective_victory_conditions();
        let left = turns_left(game);
        let limit = if on.score && left < FAR {
            libm::sqrt(10.0 / (10.0 + left)) * libm::exp((first - left) / 15.0)
        } else {
            0.0
        };
        let mut against: Vec<[f64; INPUTS]> = positions
            .iter()
            .map(|position| {
                let board = position.board();
                let mut row = [0.0; INPUTS];
                row[BONUS + 1..LIMIT].copy_from_slice(&board);
                row[LIMIT] = board[0] * limit;
                // A yield only one victory is made of counts where that one is on.
                for (name, on) in [("faith", on.religious), ("diplomacy", on.diplomatic)] {
                    let input = NAMES.iter().position(|other| *other == name);
                    if let (Some(input), false) = (input, on) {
                        row[BONUS + 1 + input] = 0.0;
                    }
                }
                row
            })
            .collect();
        for input in 0..INPUTS {
            let middle = against.iter().map(|row| row[input]).sum::<f64>() / living.len() as f64;
            against.iter_mut().for_each(|row| row[input] -= middle);
        }
        Field {
            seats,
            living,
            against,
            turn,
            phase: turn / (turn + first.max(1.0)),
        }
    }

    /// What `weights` make of each living seat, with its strength or without.
    /// A coefficient goes in a straight line from the opening's to the ending's.
    fn price(&self, weights: &[f64], worth: Option<&[[f64; 2]]>) -> Vec<f64> {
        let weight = |input: usize| {
            weights[input] * (1.0 - self.phase) + weights[INPUTS + input] * self.phase
        };
        let strength = |at: usize| {
            worth.map_or(0.0, |worth| {
                let [rating, bonus] = worth[at];
                weight(RATING) * rating + weight(BONUS) * bonus
            })
        };
        let middle = mean(self.living.iter().map(|at| strength(*at))).unwrap_or(0.0);
        let mut out = vec![-BEYOND; self.seats.len()];
        for (at, row) in self.living.iter().zip(&self.against) {
            let board = row.iter().enumerate();
            out[*at] = strength(*at) - middle
                + board
                    .map(|(input, value)| weight(input) * value)
                    .sum::<f64>();
        }
        out
    }

    /// Where a finished game leaves each seat against the others: whoever won ahead of
    /// everybody, the rest by how close the last board had them.
    fn places(&self, of: &Table, winners: &[usize]) -> Vec<f64> {
        let order = self.price(&of.win, None);
        let seats = self.seats.iter().zip(order);
        seats
            .map(|(seat, place)| {
                if winners.contains(&seat.pid) {
                    BEYOND
                } else {
                    place
                }
            })
            .collect()
    }

    fn outlook(&self, elo: &[f64], of: &Table, won: Option<&[usize]>) -> Outlook {
        let seats = self.seats;
        let [rating, bonus, scale] = of.strength;
        let parts: Vec<[f64; 2]> = seats
            .iter()
            .zip(strengths(seats, elo))
            .map(|(seat, elo)| [elo * rating / PER_LOGIT, seat.bonus * bonus / PER_LOGIT])
            .collect();
        let worth: Vec<f64> = parts.iter().map(|[rating, bonus]| rating + bonus).collect();
        let everybody: Vec<usize> = (0..seats.len()).collect();
        let start = side_shares(seats, &everybody, &worth);
        let ramp = ((self.turn - 1.0) / model().ramp).clamp(0.0, 1.0);
        let (order, chance, ramp) = if let Some(winners) = won {
            let chance = seats
                .iter()
                .map(|seat| f64::from(winners.contains(&seat.pid)));
            (self.places(of, winners), chance.collect(), 1.0)
        } else {
            let fitted = side_shares(seats, &self.living, &self.price(&of.win, Some(&parts)));
            (self.price(&of.order, Some(&parts)), fitted, ramp)
        };
        // The chance of finishing ahead of `other`, before the game and from here.
        let ahead = |at: usize, other: usize| {
            let gap = order[at] - order[other];
            if won.is_some() {
                placed_ahead(gap)
            } else {
                sigmoid(gap)
            }
        };
        let expected = |at: usize, other: usize| sigmoid((worth[at] - worth[other]) * scale);
        let rows = (0..seats.len()).map(|at| {
            let stood = ahead_of(seats, at, |other| expected(at, other));
            let stands = ahead_of(seats, at, |other| ahead(at, other));
            [
                start[at],
                stood,
                start[at] + ramp * (chance[at] - start[at]),
                stood + ramp * (stands - stood),
            ]
        });
        Outlook(rows.collect())
    }
}

fn sigmoid(x: f64) -> f64 {
    1.0 / (1.0 + libm::exp(-x.clamp(-60.0, 60.0)))
}

/// Each seat's chance of being among the winners: its side's share of `among`.
fn side_shares(seats: &[Seat], among: &[usize], worth: &[f64]) -> Vec<f64> {
    let top = among.iter().map(|at| worth[*at]).fold(f64::MIN, f64::max);
    let share = |at: &usize| libm::exp(worth[*at] - top);
    let total: f64 = among.iter().map(share).sum();
    seats
        .iter()
        .map(|seat| {
            let side = among.iter().filter(|at| seats[**at].side == seat.side);
            side.map(share).sum::<f64>() / total.max(f64::MIN_POSITIVE)
        })
        .collect()
}

fn mean(values: impl Iterator<Item = f64>) -> Option<f64> {
    let (sum, count) = values.fold((0.0, 0), |(sum, count), value| (sum + value, count + 1));
    (count > 0).then(|| sum / f64::from(count))
}

/// The nearest size of table `fit.py` fitted, and its place among them.
fn size(count: usize) -> (usize, usize) {
    let sizes = SIZES.into_iter().enumerate();
    sizes
        .min_by_key(|(_, size)| size.abs_diff(count))
        .unwrap_or_default()
}

/// The kind of table this is, by the name `fit.py` gives it: its size, whether it is a
/// person's (one seat against the site's own rivals) or one where anybody plays with a
/// bonus the others lack, and whether faith can win.
fn kind(game: &Game, seats: &[Seat]) -> String {
    let faithless = !game.effective_victory_conditions().religious;
    size(seats.len()).1.to_string()
        + match (among_house(seats), any_bonus(seats)) {
            (true, _) => " house",
            (_, true) => " bonus",
            _ => "",
        }
        + if faithless { " faithless" } else { "" }
}

/// Where `turn` falls between the knots: the one before it and how far on.
fn between(knots: &[f64], turn: f64) -> (usize, f64) {
    let last = knots.len() - 1;
    let turn = turn.clamp(knots[0], knots[last]);
    let at = knots.partition_point(|knot| *knot <= turn).clamp(1, last) - 1;
    (at, (turn - knots[at]) / (knots[at + 1] - knots[at]))
}

fn at_turn(values: &[f64], turn: f64) -> f64 {
    let (at, part) = between(&model().knots, turn);
    values[at] + part * (values[at + 1] - values[at])
}

/// The rating of the agents who hold such an empire against such rivals by this turn.
fn plays_like(seats: &[Seat], at: usize, turn: f64) -> Option<f64> {
    let own = seats[at].position.as_ref()?.board();
    let rivals = || seats.iter().filter(|seat| seat.side != seats[at].side);
    let boards: Vec<[f64; BOARD]> = rivals()
        .filter_map(|seat| Some(seat.position.as_ref()?.board()))
        .collect();
    let mut inputs = vec![0.0; SIZES.len() + 2 * BOARD + 2];
    inputs[size(seats.len()).0] = 1.0;
    for (input, own) in own.iter().enumerate() {
        inputs[SIZES.len() + input] = *own;
        let theirs = mean(boards.iter().map(|board| board[input])).unwrap_or(0.0);
        inputs[SIZES.len() + BOARD + input] = own - theirs;
    }
    let bonus = seats[at].bonus;
    let theirs = mean(rivals().map(|seat| seat.bonus)).unwrap_or(bonus);
    inputs[SIZES.len() + 2 * BOARD] = (theirs - bonus) / 100.0;
    inputs[SIZES.len() + 2 * BOARD + 1] = -bonus / 100.0;
    let read = |row: &Vec<f64>| row.iter().zip(&inputs).map(|(a, b)| a * b).sum::<f64>();
    let read: Vec<f64> = model().play.iter().map(read).collect();
    Some(1000.0 + at_turn(&read, turn))
}

#[cfg(test)]
mod tests;
