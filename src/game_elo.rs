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
//! A player nothing has rated (a person, mostly) is first given the rating the
//! agents who build such an empire by this turn have, and the same rule then
//! applies to that. The estimate is rough, so the chances are averaged over the
//! ratings it could as well be.
//!
//! The chances come from a model fitted to complete games between rated agents
//! (`tools/game_elo/fit.py`, `data/game_elo.json`). It reads what
//! [`crate::odds`] reads and the published victory clocks as well.
//! `docs/ELO.md`, "Game Elo", has how it was made and how it scores on games it
//! never saw.
//!
//! Nothing here is an outcome of the game. The Mercy Rule keeps to
//! [`crate::odds::mercy_leader`].

use crate::game::Game;
use crate::odds;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// Elo points in one unit of log odds.
const PER_LOGIT: f64 = 173.717_792_761_797_6;
/// What the model reads of a living seat before its clocks.
const POSITION: usize = 11;
/// With the soonest clock, read twice, and the player's strength before them.
const INPUTS: usize = POSITION + 3;
/// A seat no road ends for is this many Online turns from winning.
const FAR: f64 = 400.0;
/// The first Online turn an unrated player is read on.
const FIRST_UNRATED: f64 = 10.0;
/// Further from anybody than the board can put a seat: out of the game, or its
/// winner.
const BEYOND: f64 = 1e6;

#[derive(Deserialize)]
struct Model {
    floors: BTreeMap<String, f64>,
    win_gain: f64,
    place_gain: f64,
    ramp: f64,
    /// By the size of the table: what a point of rating is worth, what a point of
    /// bonus is, and how much of either shows in who finishes ahead of whom.
    strength: BTreeMap<usize, [f64; 3]>,
    win: Vec<f64>,
    order: Vec<f64>,
    knots: Vec<f64>,
    play: Vec<Vec<f64>>,
    /// The standard error of `play` at each knot.
    unsure: Vec<f64>,
    unrated: BTreeMap<String, f64>,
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
    model().unrated.get("house").copied()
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

/// A living seat as the model reads it.
#[derive(Clone, Copy)]
struct Position {
    values: [f64; POSITION],
    /// Online turns to its soonest win.
    clock: f64,
}

impl Position {
    fn inputs(&self) -> [f64; INPUTS - 1] {
        let model = model();
        let mut inputs = [0.0; INPUTS - 1];
        for ((input, value), name) in inputs.iter_mut().zip(self.values).zip(NAMES) {
            *input = libm::log(value.max(0.0) + model.floors[name]);
        }
        inputs[POSITION] = -libm::log(self.clock + 3.0);
        inputs[POSITION + 1] = -self.clock / 25.0;
        inputs
    }
}

/// How many of this game's turns make one at Online speed.
fn stretch(game: &Game) -> f64 {
    game.speed_spec().cost_pct as f64 / 50.0
}

fn position(game: &Game, pid: usize, finish: Option<f64>) -> Position {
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
        clock: finish.map_or(FAR, |turn| {
            ((turn - f64::from(game.turn)).max(0.0) / stretch(game)).min(FAR)
        }),
    }
}

/// Whether the games the model was fitted to are games like this one: an empire
/// built from the Ancient era on, all of it on the board.
pub fn covers(game: &Game) -> bool {
    !game.is_arena() && game.start_era == 0 && !odds::partial_board(game)
}

/// The forecast for every major at the table, keyed by seat. `rating` is the
/// player's own, `None` where nothing has rated them; `finish` is the turn the
/// soonest published clock of a living seat gives. `None` where the model does not
/// apply or no victory is on.
pub fn table(
    game: &Game,
    rating: impl Fn(usize) -> Option<f64>,
    finish: impl Fn(usize) -> Option<f64>,
) -> Option<BTreeMap<usize, Forecast>> {
    if !covers(game) || !odds::any_victory_enabled(game) {
        return None;
    }
    let model = model();
    let turn = f64::from(game.turn) / stretch(game);
    let seats: Vec<Seat> = game
        .players
        .iter()
        .filter(|player| player.is_major())
        .map(|player| {
            let pid = player.id;
            let position =
                odds::still_playing(game, pid, true).then(|| position(game, pid, finish(pid)));
            let bonus = odds::handicap_elo(game, pid);
            let own = rating(pid).or_else(|| Some(plays_like(position.as_ref()?, turn) - bonus));
            Seat {
                pid,
                side: player.team.map_or(Side::Alone(pid), Side::Team),
                position,
                own,
                rated: rating(pid).is_some(),
                bonus,
            }
        })
        .collect();
    let of = strength(seats.len());
    // Somebody out of the game whom nothing rated has no reading, and the others
    // are read against an ordinary player there.
    let known: Vec<f64> = seats.iter().filter_map(|seat| seat.own).collect();
    let usual = known.iter().sum::<f64>() / known.len().max(1) as f64;
    let elo: Vec<f64> = seats.iter().map(|seat| seat.own.unwrap_or(usual)).collect();
    let field = Field::new(&seats, turn);
    let won = game.winner.is_some().then(|| game.winning_players());
    let outlook = |elo: &[f64]| field.outlook(elo, of, won.as_deref());
    let mut view = outlook(&elo);
    // A rating read off the board could as well be some way above or below: the
    // mean over three points of a normal spread, one unrated player at a time.
    let (sure, spread) = (view.clone(), 3f64.sqrt() * at_turn(&model.unsure, turn));
    for at in (0..seats.len()).filter(|at| !seats[*at].rated) {
        for off in [-spread, spread] {
            let mut elo = elo.clone();
            elo[at] += off;
            view.add(&outlook(&elo), &sure, 1.0 / 6.0);
        }
    }

    let standing = field.price(&model.win, None);
    let read = |at: usize| {
        let seat = &seats[at];
        let [start, stood, chance, stands] = view.0[at].map(|share| share.clamp(0.0, 1.0));
        let has_rival = seats.iter().any(|other| other.side != seat.side);
        let reads = has_rival && (seat.rated || turn >= FIRST_UNRATED);
        let reading = seat.own.filter(|_| reads).map(|own| {
            let left = ((stands - chance) / (1.0 - chance).max(1e-9)).clamp(0.0, 1.0);
            let win = model.win_gain * (1.0 - start) + model.place_gain * (1.0 - stood);
            let loss = (model.win_gain * start + model.place_gain * (stood - left)).max(0.0);
            Reading {
                elo: own + chance * win - (1.0 - chance) * loss,
                own,
                rated: seat.rated,
                if_won: own + win,
                if_lost: own - loss,
            }
        });
        let forecast = Forecast {
            start,
            now: chance,
            standing: PER_LOGIT * standing[at].max(-10.0),
            reading,
        };
        (seat.pid, forecast)
    };
    Some((0..seats.len()).map(read).collect())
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
    /// Each living seat's inputs against the living field's middle.
    against: Vec<[f64; INPUTS - 1]>,
    turn: f64,
    phase: f64,
}

impl Field<'_> {
    fn new(seats: &[Seat], turn: f64) -> Field<'_> {
        let (living, positions): (Vec<usize>, Vec<Position>) = seats
            .iter()
            .enumerate()
            .filter_map(|(at, seat)| Some((at, seat.position?)))
            .unzip();
        let first = positions.iter().map(|seat| seat.clock).fold(FAR, f64::min);
        let mut against: Vec<_> = positions.iter().map(Position::inputs).collect();
        for input in 0..INPUTS - 1 {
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
    fn price(&self, weights: &[f64], worth: Option<&[f64]>) -> Vec<f64> {
        let weight = |input: usize| {
            weights[input] * (1.0 - self.phase) + weights[INPUTS + input] * self.phase
        };
        let middle = worth.map_or(0.0, |worth| {
            self.living.iter().map(|at| worth[*at]).sum::<f64>() / self.living.len() as f64
        });
        let mut out = vec![-BEYOND; self.seats.len()];
        for (at, row) in self.living.iter().zip(&self.against) {
            out[*at] = worth.map_or(0.0, |worth| weight(0) * (worth[*at] - middle))
                + row
                    .iter()
                    .enumerate()
                    .map(|(input, value)| weight(input + 1) * value)
                    .sum::<f64>();
        }
        out
    }

    fn outlook(&self, elo: &[f64], of: [f64; 3], won: Option<&[usize]>) -> Outlook {
        let (model, seats) = (model(), self.seats);
        let worth: Vec<f64> = seats
            .iter()
            .zip(elo)
            .map(|(seat, elo)| (elo * of[0] + seat.bonus * of[1]) / PER_LOGIT)
            .collect();
        let everybody: Vec<usize> = (0..seats.len()).collect();
        let start = side_shares(seats, &everybody, &worth);
        let ramp = ((self.turn - 1.0) / model.ramp).clamp(0.0, 1.0);
        let (order, chance, ramp) = if let Some(winners) = won {
            // Those who did not win stand by how close the last board had them.
            let mut order = self.price(&model.win, None);
            let mut chance = vec![0.0; seats.len()];
            for (at, seat) in seats.iter().enumerate() {
                if winners.contains(&seat.pid) {
                    (order[at], chance[at]) = (BEYOND, 1.0);
                }
            }
            (order, chance, 1.0)
        } else {
            let fitted = side_shares(seats, &self.living, &self.price(&model.win, Some(&worth)));
            (self.price(&model.order, Some(&worth)), fitted, ramp)
        };
        // The chance of finishing ahead of `other`, before the game and from here.
        let ahead = |at: usize, other: usize| {
            let gap = order[at] - order[other];
            if won.is_some() {
                f64::from(gap > 0.0) + 0.5 * f64::from(gap == 0.0)
            } else {
                sigmoid(gap)
            }
        };
        let expected = |at: usize, other: usize| sigmoid((worth[at] - worth[other]) * of[2]);
        let rows = (0..seats.len()).map(|at| {
            let rivals: Vec<usize> = (0..seats.len())
                .filter(|other| seats[*other].side != seats[at].side)
                .collect();
            let mean = |of: &dyn Fn(usize, usize) -> f64| {
                rivals.iter().map(|other| of(at, *other)).sum::<f64>() / rivals.len().max(1) as f64
            };
            let stood = mean(&expected);
            [
                start[at],
                stood,
                start[at] + ramp * (chance[at] - start[at]),
                stood + ramp * (mean(&ahead) - stood),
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

/// The strength terms for a table of `count`, from the nearest size measured.
fn strength(count: usize) -> [f64; 3] {
    let sizes = &model().strength;
    let nearest = sizes.keys().min_by_key(|size| size.abs_diff(count));
    sizes[nearest.expect("the fit measured a table")]
}

/// Where `turn` falls between the knots: the one before it and how far on.
fn knot(turn: f64) -> (usize, f64) {
    let knots = &model().knots;
    let last = knots.len() - 1;
    let turn = turn.clamp(knots[0], knots[last]);
    let at = knots.partition_point(|knot| *knot <= turn).clamp(1, last) - 1;
    (at, (turn - knots[at]) / (knots[at + 1] - knots[at]))
}

fn at_turn(values: &[f64], turn: f64) -> f64 {
    let (at, part) = knot(turn);
    values[at] + part * (values[at + 1] - values[at])
}

/// The strength of the agents whose empires look like this one by this turn.
fn plays_like(position: &Position, turn: f64) -> f64 {
    let inputs = position.inputs();
    let read: Vec<f64> = model()
        .play
        .iter()
        .map(|row| {
            let slopes = inputs.iter().zip(&row[1..]);
            row[0] + slopes.map(|(input, weight)| input * weight).sum::<f64>()
        })
        .collect();
    1000.0 + at_turn(&read, turn)
}

#[cfg(test)]
mod tests;
