//! Game Elo of a live game of Civilization VI, as the mirror sees it.
//!
//! The rule is [`super`]'s and so is the scale; the model is another one, fitted to
//! recorded games of Civilization VI (`tools/game_elo/civ6.py`,
//! `data/game_elo_civ6.json`). The Steam mod reads the same numbers in
//! `tools/civ6_control/rivals/PlayerElo.lua`, so the page and the game say the same of
//! the same board. `docs/CIV6_WORKSHOP.md` has how it was made and how it does on
//! games it never saw.
//!
//! The game's own AI has the rating of its level, bonuses and all. The seat that plays
//! against it, a person's or our agent's, is read from the empire it built: which level
//! builds one like it by this turn.

use super::{mean, sigmoid, Forecast, Reading, BEYOND, FIRST_UNRATED, PER_LOGIT};
use crate::strategies::CIV6_RUNGS;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

/// What the model reads of an empire, the first nine as logarithms.
const FIGURES: usize = 11;
/// How many of them tell who builds like whom. A victory's last steps do not.
const BUILDS: usize = 9;
/// Civilization VI shows nobody a rival's production.
const PRODUCTION: usize = 4;
/// The rating and the figures anybody can see.
const INPUTS: usize = FIGURES;
/// The first level the ladder has a rating for, in the game's own numbering.
const PRINCE: usize = 4;

/// The order of [`Figures::read`], and the names the fit gives its floors.
const NAMES: [&str; BUILDS] = [
    "score",
    "military",
    "cities",
    "techs",
    "production",
    "gold",
    "science",
    "culture",
    "diplomacy",
];

#[derive(Deserialize)]
struct Model {
    floors: std::collections::BTreeMap<String, f64>,
    half_way: f64,
    win_gain: f64,
    place_gain: f64,
    place_scale: f64,
    ramp: f64,
    newcomer: f64,
    /// What an expedition under way is worth: how sure one arriving this turn is of the
    /// win, by how many turns that wanes, and by how many the first is ahead of the next.
    arrival: [f64; 3],
    /// The rating of the game's AI at Prince, and at each level above it.
    levels: Vec<f64>,
    /// By the number of players, how far our agent is above one AI of each level before
    /// a turn is played, as the games it won say.
    start: Vec<(f64, Vec<f64>)>,
    /// Each input's weight in the opening, that of playing to win and what each rival
    /// adds to it, then all of them at the end.
    win: Vec<f64>,
    order: Vec<f64>,
    knots: Vec<f64>,
    unsure: Vec<f64>,
    play: Vec<Vec<f64>>,
}

fn model() -> &'static Model {
    static MODEL: OnceLock<Model> = OnceLock::new();
    MODEL.get_or_init(|| {
        serde_json::from_str(include_str!("../../data/game_elo_civ6.json"))
            .expect("data/game_elo_civ6.json is what tools/game_elo/civ6.py wrote")
    })
}

/// What the World Rankings show of one empire, and the production of our own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Figures {
    pub score: f64,
    pub military: f64,
    pub cities: f64,
    pub techs: f64,
    #[serde(default)]
    pub production: Option<f64>,
    pub gold: f64,
    pub science: f64,
    pub culture: f64,
    pub diplomacy: f64,
    /// How far its visitors are towards a Culture win: 1 is all of the way.
    pub tourists: f64,
    /// And its launches and light years towards a Science win.
    pub space: f64,
    /// Turns until its expedition arrives at the speed the rankings show. Only of one
    /// under way.
    #[serde(default)]
    pub arrives: Option<f64>,
}

impl Figures {
    fn read(&self) -> [f64; FIGURES] {
        let production = self.production.unwrap_or(0.0);
        let built = [
            self.score,
            self.military,
            self.cities,
            self.techs,
            production,
            self.gold,
            self.science,
            self.culture,
            self.diplomacy,
        ];
        let mut read = [0.0; FIGURES];
        for ((read, value), name) in read.iter_mut().zip(built).zip(NAMES) {
            *read = libm::log(value.max(0.0) + model().floors[name]);
        }
        read[BUILDS] = self.tourists.min(2.0);
        read[BUILDS + 1] = self.space.min(2.0);
        read
    }
}

/// One player at the table.
#[derive(Clone, Copy, Debug)]
pub struct Seat {
    /// `None` for a rival nobody has met yet, and for one out of the game.
    pub figures: Option<Figures>,
    pub alive: bool,
    /// The level of the game's AI, bonuses and all. `None` for the one seat that plays
    /// against it.
    pub level: Option<usize>,
    /// Whether our agent plays this rival, in place of the game's AI.
    pub ours: bool,
    pub won: bool,
}

impl Seat {
    /// A person, and our agent wherever it sits, wins far more often than the game's AI
    /// with the same board. In 1,060 games with five rivals of ours the one player that
    /// was not won twice.
    fn plays_to_win(&self) -> bool {
        self.level.is_none() || self.ours
    }
}

/// The rating of the game's AI at `level` and the name of the level it is the rating
/// of: those outside Prince to Deity have the nearest one's.
pub fn level_elo(level: usize) -> (f64, &'static str) {
    let levels = &model().levels;
    let at = level.clamp(PRINCE, PRINCE + levels.len() - 1);
    (levels[at - PRINCE], CIV6_RUNGS[at - 1].1)
}

/// Each seat's chance of winning before a turn is played, given the level of each of the
/// game's AI: how often our agent won the recorded games of that size at that level. The
/// seat without a level is the one it plays. `None` unless there is one such seat.
///
/// A rival comes with whether our agent plays it too. Then it is as good as that seat,
/// and better by what its level's bonuses are worth.
pub fn start(seats: &[(Option<usize>, bool)]) -> Option<Vec<f64>> {
    let people = seats.iter().filter(|(level, _)| level.is_none()).count();
    let [(few, low), (many, high)] = model().start.as_slice() else {
        return None;
    };
    if people != 1 || seats.len() < 2 {
        return None;
    }
    let part = libm::log(seats.len() as f64 / few) / libm::log(many / few);
    let part = part.clamp(0.0, 1.0);
    let above = |at: usize| (1.0 - part) * low[at] + part * high[at];
    let worth = seats.iter().map(|(level, ours)| {
        level.map_or(1.0, |level| {
            let at = level.clamp(PRINCE, PRINCE + low.len() - 1) - PRINCE;
            let plays = if *ours { above(0) } else { 0.0 };
            libm::exp((plays - above(at)) / PER_LOGIT)
        })
    });
    let worth: Vec<f64> = worth.collect();
    let all: f64 = worth.iter().sum();
    Some(worth.iter().map(|worth| worth / all).collect())
}

/// The forecast for every seat, in order, at this Online turn. `None` before the first
/// turn there is a reading on, and for a table that is not one seat of ours against the
/// game's AI.
pub fn table(turn: f64, seats: &[Seat]) -> Option<Vec<Forecast>> {
    let mut people = (0..seats.len()).filter(|at| seats[*at].level.is_none());
    let (person, None) = (people.next()?, people.next()) else {
        return None;
    };
    if turn < FIRST_UNRATED || seats.len() < 2 {
        return None;
    }
    let model = model();
    let mut elo: Vec<f64> = seats
        .iter()
        .map(|seat| seat.level.map_or(0.0, |level| level_elo(level).0))
        .collect();
    let rivals = || (0..seats.len()).filter(|at| *at != person);
    let level = mean(rivals().map(|at| elo[at]))?;
    let own = seats[person]
        .figures
        .filter(|figures| figures.production.is_some());
    let error = at_turn(turn, |at| model.unsure[at]);
    let trust = own.map_or(0.0, |_| {
        model.newcomer.powi(2) / (model.newcomer.powi(2) + error.powi(2))
    });
    elo[person] = own.map_or(level, |own| {
        trust * plays_like(&own, turn) + (1.0 - trust) * level
    });
    let met: Vec<[f64; FIGURES]> = rivals()
        .filter(|at| seats[*at].alive)
        .filter_map(|at| Some(seats[at].figures?.read()))
        .collect();
    // A rival nobody has met yet is taken for the mean of the met ones.
    let usual: [f64; FIGURES] =
        std::array::from_fn(|input| mean(met.iter().map(|row| row[input])).unwrap_or(0.0));
    let boards: Vec<Option<[f64; FIGURES]>> = seats
        .iter()
        .map(|seat| {
            let board = seat.figures.map_or(usual, |figures| figures.read());
            seat.alive.then_some(board)
        })
        .collect();
    let faced = seats[person].alive && own.is_some() && !met.is_empty();
    let field = Field {
        seats,
        boards,
        due: arriving(seats),
        phase: turn / (turn + model.half_way),
        ramp: if faced {
            ((turn - 1.0) / model.ramp).clamp(0.0, 1.0)
        } else {
            0.0
        },
    };
    // A rating read off the board could as well be some way above or below.
    let (own, spread) = (elo[person], libm::sqrt(3.0 * trust) * error);
    let mut view = vec![[0.0; 4]; seats.len()];
    for (off, part) in [(-spread, 1.0 / 6.0), (0.0, 2.0 / 3.0), (spread, 1.0 / 6.0)] {
        elo[person] = own + off;
        for (sum, row) in view.iter_mut().zip(field.outlook(&elo)) {
            for (sum, value) in sum.iter_mut().zip(row) {
                *sum += part * value;
            }
        }
    }
    elo[person] = own;
    let standing = field.settle(field.price(&model.win, None));
    let read = |at: usize| {
        let seat = &seats[at];
        // Whoever wins has played at least as well as the strongest player they beat.
        let others = (0..seats.len()).filter(|other| *other != at);
        let best = others.map(|other| elo[other]).fold(f64::MIN, f64::max);
        let gains = [model.win_gain, model.place_gain];
        let known = seat.figures.is_some() || !seat.alive || seat.won;
        Forecast {
            start: view[at][0],
            now: view[at][2],
            standing: PER_LOGIT * standing[at].max(-10.0),
            reading: known.then(|| {
                Reading::of(
                    elo[at],
                    seat.level.is_some(),
                    view[at],
                    gains,
                    best - elo[at],
                )
            }),
        }
    };
    Some((0..seats.len()).map(read).collect())
}

/// How sure each seat is to win by the expedition it has under way. The board says how
/// far a race has come but not how fast it goes, and nothing short of another victory
/// stops a ship. In 89 recorded games the first due won 99 times of 100 with a turn to
/// go, 94 with five and 87 with twelve.
fn arriving(seats: &[Seat]) -> Vec<f64> {
    let [sure, wanes, margin] = model().arrival;
    let turns = |seat: &Seat| {
        let turns = seat.figures.filter(|_| seat.alive)?.arrives?;
        Some(turns.max(0.0))
    };
    let first = seats.iter().filter_map(turns).fold(f64::INFINITY, f64::min);
    if first.is_infinite() || seats.iter().any(|seat| seat.won) {
        return vec![0.0; seats.len()];
    }
    let near = |seat: &Seat| turns(seat).map_or(0.0, |turns| libm::exp((first - turns) / margin));
    let all: f64 = seats.iter().map(near).sum();
    let due = sure * libm::exp(-first / wanes);
    seats.iter().map(|seat| due * near(seat) / all).collect()
}

/// The table's position with everything read that no rating changes.
struct Field<'a> {
    seats: &'a [Seat],
    boards: Vec<Option<[f64; FIGURES]>>,
    due: Vec<f64>,
    phase: f64,
    ramp: f64,
}

impl Field<'_> {
    /// What `weights` make of each living seat against the living field, with the
    /// ratings and what playing to win is worth, or by the board alone.
    fn price(&self, weights: &[f64], elo: Option<&[f64]>) -> Vec<f64> {
        let half = weights.len() / 2;
        let weight =
            |input: usize| weights[input] * (1.0 - self.phase) + weights[half + input] * self.phase;
        let rows: Vec<Option<[f64; INPUTS]>> = self
            .boards
            .iter()
            .enumerate()
            .map(|(at, board)| {
                let board = (*board)?;
                let shown = (0..FIGURES).filter(|figure| *figure != PRODUCTION);
                let mut row = [elo.map_or(0.0, |elo| elo[at] / PER_LOGIT); INPUTS];
                for (input, figure) in row[1..].iter_mut().zip(shown) {
                    *input = board[figure];
                }
                Some(row)
            })
            .collect();
        let middle: [f64; INPUTS] = std::array::from_fn(|input| {
            mean(rows.iter().flatten().map(|row| row[input])).unwrap_or(0.0)
        });
        let crowd = libm::log((self.seats.len() - 1) as f64);
        let price = |(at, row): (usize, &Option<[f64; INPUTS]>)| {
            let Some(row) = row else { return -BEYOND };
            let board = (0..INPUTS).map(|input| weight(input) * (row[input] - middle[input]));
            let plays = if self.seats[at].plays_to_win() && elo.is_some() {
                weight(INPUTS) + weight(INPUTS + 1) * crowd
            } else {
                0.0
            };
            board.sum::<f64>() + plays
        };
        rows.iter().enumerate().map(price).collect()
    }

    /// What each seat is worth once the expeditions under way are counted: the shares
    /// of the whole become what they leave open, and theirs.
    fn settle(&self, worth: Vec<f64>) -> Vec<f64> {
        let due: f64 = self.due.iter().sum();
        if due <= 0.0 {
            return worth;
        }
        let share = shares(&worth);
        // The best keeps what it is worth against a field nobody is about to win.
        let top = (0..worth.len()).max_by(|a, b| worth[*a].total_cmp(&worth[*b]));
        let whole = top.map_or(0.0, |top| worth[top] - libm::log(share[top]));
        let settled = share.iter().zip(&self.due);
        settled
            .map(|(share, sure)| (libm::log(sure + (1.0 - due) * share) + whole).max(-BEYOND))
            .collect()
    }

    /// Each seat's chance of winning and the share of the others it finishes ahead of,
    /// by the ratings alone and then from here.
    fn outlook(&self, elo: &[f64]) -> Vec<[f64; 4]> {
        let (model, seats) = (model(), self.seats);
        let worth: Vec<f64> = elo.iter().map(|elo| elo / PER_LOGIT).collect();
        let start = shares(&worth);
        let over = seats.iter().any(|seat| seat.won);
        let (chance, order, ramp) = if over {
            let mut order = self.price(&model.win, None);
            for at in (0..seats.len()).filter(|at| seats[*at].won) {
                order[at] = BEYOND;
            }
            let won = seats.iter().map(|seat| f64::from(seat.won)).collect();
            (won, order, 1.0)
        } else {
            let chance = shares(&self.settle(self.price(&model.win, Some(elo))));
            (chance, self.price(&model.order, Some(elo)), self.ramp)
        };
        let ahead = |at: usize, of: &dyn Fn(usize) -> f64| {
            mean((0..seats.len()).filter(|other| *other != at).map(of)).unwrap_or(0.0)
        };
        let read = |at: usize| {
            let stood = ahead(at, &|other| {
                sigmoid((worth[at] - worth[other]) * model.place_scale)
            });
            let stands = ahead(at, &|other| {
                let gap = order[at] - order[other];
                if over {
                    super::placed_ahead(gap)
                } else {
                    let open = 1.0 - self.due[at] - self.due[other];
                    self.due[at] + open * sigmoid(gap)
                }
            });
            [
                start[at],
                stood,
                start[at] + ramp * (chance[at] - start[at]),
                stood + ramp * (stands - stood),
            ]
        };
        (0..seats.len()).map(read).collect()
    }
}

/// Each seat's share of the whole.
fn shares(worth: &[f64]) -> Vec<f64> {
    let top = worth.iter().copied().fold(f64::MIN, f64::max);
    let share = |worth: &f64| libm::exp((worth - top).max(-700.0));
    let total: f64 = worth.iter().map(share).sum();
    worth.iter().map(|worth| share(worth) / total).collect()
}

/// The rating of those who hold such an empire by this turn.
fn plays_like(figures: &Figures, turn: f64) -> f64 {
    let read = figures.read();
    let rating = |at: usize| {
        let row = &model().play[at];
        let built = row[1..].iter().zip(read);
        row[0] + built.map(|(weight, value)| weight * value).sum::<f64>()
    };
    1000.0 + at_turn(turn, rating)
}

/// The value at `turn` of something fitted at each knot.
fn at_turn(turn: f64, value: impl Fn(usize) -> f64) -> f64 {
    let (at, part) = super::between(&model().knots, turn);
    value(at) + part * (value(at + 1) - value(at))
}

#[cfg(test)]
mod tests;
