//! Game Elo of a live game of Civilization VI, as the mirror sees it.
//!
//! The in-game report and live standings share the board forecast from
//! `tools/game_elo/civ6.py` and the outcome calibration from
//! `tools/game_elo/player.py`. See `docs/PLAYER_ELO.md` for validation.

use super::{mean, sigmoid, Forecast, Reading, BEYOND, FIRST_UNRATED, PER_LOGIT};
use crate::game::VictoryConditions;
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

/// The same fit as the offline report. The two slopes price opening
/// and late progress. The third compares unbonused seats at Prince.
#[derive(Deserialize)]
struct Calibration {
    midpoint: f64,
    ratings: Ratings,
    turns: Vec<f64>,
    slopes: [[f64; BUILDS]; 3],
    duel: Vec<[f64; 3]>,
    six: Vec<[f64; 3]>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Ratings {
    duel: f64,
    six: f64,
    all: f64,
    no_diplo: f64,
    neither: f64,
}

impl Calibration {
    fn get() -> &'static Self {
        static FIT: OnceLock<Calibration> = OnceLock::new();
        FIT.get_or_init(|| {
            serde_json::from_str(include_str!("../../data/player_elo.json"))
                .expect("data/player_elo.json is the output of tools/game_elo/player.py")
        })
    }

    fn reference(&self, count: usize, rules: VictoryConditions) -> (f64, f64) {
        let r = &self.ratings;
        let six = if rules.domination && rules.culture && rules.science {
            match (rules.diplomatic, rules.religious) {
                (true, true) => r.all,
                (false, true) => r.no_diplo,
                (false, false) => r.neither,
                _ => r.six,
            }
        } else {
            r.six
        };
        let part = (libm::log((count - 1) as f64) / libm::log(5.0)).min(1.0);
        (r.duel + part * (six - r.duel), part)
    }

    fn performance(&self, figures: &Figures, turn: f64, reference: (f64, f64), field: f64) -> f64 {
        let (controller, part) = reference;
        let read = figures.read();
        let (at, fraction) = super::between(&self.turns, turn);
        let difference = |i: usize| {
            let interpolate =
                |rows: &[[f64; 3]]| rows[at][i] + fraction * (rows[at + 1][i] - rows[at][i]);
            let duel = interpolate(&self.duel);
            let mean = duel + part * (interpolate(&self.six) - duel);
            self.slopes[i]
                .iter()
                .zip(read)
                .map(|(a, x)| a * x)
                .sum::<f64>()
                - mean
        };
        let late = (turn / 160.0).min(1.0);
        let rating = controller + (1.0 - late) * difference(0) + late * difference(1);
        let pace = plays_like(figures, turn);
        let shortfall = (pace - 1000.0).min(0.0) / at_turn(turn, |i| model().unsure[i]);
        let weight = sigmoid(difference(2) - self.midpoint + shortfall);
        // Average win probabilities against this field before inverting Elo.
        let high = libm::exp(rating / PER_LOGIT);
        let low = libm::exp(pace.min(rating) / PER_LOGIT);
        let a = weight / (field + high);
        let b = (1.0 - weight) / (field + low);
        PER_LOGIT * libm::log((a * high + b * low) / (a + b))
    }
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
    table_with_victories(turn, seats, VictoryConditions::default())
}

/// Use the same victory settings as the live game.
pub fn table_with_victories(
    turn: f64,
    seats: &[Seat],
    rules: VictoryConditions,
) -> Option<Vec<Forecast>> {
    let mut people = (0..seats.len()).filter(|at| seats[*at].level.is_none());
    let (person, None) = (people.next()?, people.next()) else {
        return None;
    };
    if turn < FIRST_UNRATED || seats.len() < 2 {
        return None;
    }
    let model = model();
    let fit = Calibration::get();
    let reference = fit.reference(seats.len(), rules);
    let rivals = || (0..seats.len()).filter(|at| *at != person);
    // The board forecast already prices playing to win. Only the prior
    // and the victory floor need the controller's measured advantage.
    let mut handicap: Vec<f64> = seats
        .iter()
        .map(|seat| seat.level.map_or(0.0, |level| level_elo(level).0))
        .collect();
    let mut elo = handicap.clone();
    for at in rivals().filter(|at| seats[*at].ours) {
        elo[at] += reference.0 - 1000.0;
    }
    let own = seats[person]
        .figures
        .filter(|figures| figures.production.is_some());
    elo[person] = if let Some(figures) = own {
        handicap[person] = plays_like(&figures, turn);
        let field = rivals().map(|at| libm::exp(elo[at] / PER_LOGIT)).sum();
        fit.performance(&figures, turn, reference, field)
    } else {
        mean(rivals().map(|at| elo[at]))?
    };
    let field = Field::new(turn, seats, own.is_some());
    let mut view = field.outlook(&elo, &handicap);
    // Whoever loses gets what a loss was worth while the game went on: nobody knows more
    // of their place at the end. Without a board to compare it is the last.
    let over = seats.iter().any(|seat| seat.won);
    if over || !seats[person].alive {
        let mut before = seats.to_vec();
        before[person].alive = true;
        for seat in &mut before {
            seat.won = false;
        }
        let field = Field::new(turn, &before, own.is_some());
        let then = field.outlook(&elo, &handicap);
        let lost = |at: &usize| before[*at].alive && !seats[*at].won && (over || *at == person);
        for at in (0..seats.len()).filter(lost) {
            let [_, _, chance, stands] = then[at];
            let left = (stands - chance) / (1.0 - chance).max(1e-9);
            let compared = f64::from(field.ramp > 0.0);
            view[at][2..].copy_from_slice(&[0.0, compared * left.clamp(0.0, 1.0)]);
        }
    }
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
    due: Vec<f64>,
    phase: f64,
    ramp: f64,
}

impl<'a> Field<'a> {
    /// `read` says whether our own empire is known. The boards count by the share of the
    /// rivals met. A fallen one counts as met: a recording does not say whether it was.
    fn new(turn: f64, seats: &'a [Seat], read: bool) -> Self {
        let rivals = || seats.iter().filter(|seat| seat.level.is_some());
        let met = rivals().filter(|seat| seat.figures.is_some() || !seat.alive);
        let met = met.count() as f64 / rivals().count() as f64;
        let faced = read && seats.iter().all(|seat| seat.alive || seat.level.is_some());
        let ramp = ((turn - 1.0) / model().ramp).clamp(0.0, 1.0) * met;
        Self {
            seats,
            due: arriving(seats),
            phase: turn / (turn + model().half_way),
            ramp: if faced { ramp } else { 0.0 },
        }
    }

    /// What `weights` make of each living seat against the living field, with the
    /// ratings and what playing to win is worth, or by the board alone.
    fn price(&self, weights: &[f64], elo: Option<&[f64]>) -> Vec<f64> {
        let half = weights.len() / 2;
        let weight =
            |input: usize| weights[input] * (1.0 - self.phase) + weights[half + input] * self.phase;
        // How far each board is above an empire that has nothing.
        let nothing = Figures::default().read();
        let worth = |figures: Figures| {
            let read = figures.read();
            let shown = (0..FIGURES).filter(|figure| *figure != PRODUCTION);
            let above = |(input, figure)| weight(input) * (read[figure] - nothing[figure]);
            (1..INPUTS).zip(shown).map(above).sum::<f64>()
        };
        let seats = self.seats.iter();
        let boards: Vec<Option<f64>> = seats
            .map(|seat| {
                if seat.alive {
                    seat.figures.map(worth)
                } else {
                    Some(0.0)
                }
            })
            .collect();
        // A rival nobody has met yet is taken to be as strong as the met ones are on
        // average. The fallen count there with nothing left, so that no fall makes the
        // others look stronger.
        let rivals = self.seats.iter().zip(&boards);
        let met = rivals.filter_map(|(seat, board)| seat.level.and(*board));
        let usual = mean(met.map(libm::exp)).map_or(0.0, libm::log);
        let boards: Vec<f64> = boards.iter().map(|board| board.unwrap_or(usual)).collect();
        let living = self.seats.iter().zip(&boards);
        let living = living.filter_map(|(seat, board)| seat.alive.then_some(*board));
        let middle = mean(living).unwrap_or(0.0);
        let crowd = libm::log((self.seats.len() - 1) as f64);
        let price = |(at, seat): (usize, &Seat)| {
            if !seat.alive {
                return -BEYOND;
            }
            let rating = elo.map_or(0.0, |elo| weight(0) * elo[at] / PER_LOGIT);
            let plays = if seat.plays_to_win() && elo.is_some() {
                weight(INPUTS) + weight(INPUTS + 1) * crowd
            } else {
                0.0
            };
            boards[at] - middle + rating + plays
        };
        self.seats.iter().enumerate().map(price).collect()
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
    fn outlook(&self, elo: &[f64], handicap: &[f64]) -> Vec<[f64; 4]> {
        let (model, seats) = (model(), self.seats);
        let worth: Vec<f64> = elo.iter().map(|elo| elo / PER_LOGIT).collect();
        let start = shares(&worth);
        let alive: Vec<_> = seats
            .iter()
            .zip(&worth)
            .map(|(seat, &value)| if seat.alive { value } else { -BEYOND })
            .collect();
        // Seeing an expedition does not reveal anything about the seats nobody has met, so
        // it counts beside their ratings too.
        let seen = self.ramp > 0.0;
        let remaining = if seen {
            shares(&self.settle(alive.clone()))
        } else {
            shares(&alive)
        };
        let (chance, order, ramp) = if seats.iter().any(|seat| seat.won) {
            // The winner is ahead of everybody and the fallen are behind. The place of
            // the other losers is what the game said before it ended, see the table.
            let order = seats.iter().map(|seat| match (seat.won, seat.alive) {
                (true, _) => BEYOND,
                (false, true) => 0.0,
                (false, false) => -BEYOND,
            });
            let won = seats.iter().map(|seat| f64::from(seat.won)).collect();
            (won, order.collect(), 1.0)
        } else {
            let chance = shares(&self.settle(self.price(&model.win, Some(handicap))));
            let order: Vec<f64> = self.price(&model.order, Some(handicap));
            (chance, order, self.ramp)
        };
        let ahead = |at: usize, of: &dyn Fn(usize) -> f64| {
            mean((0..seats.len()).filter(|other| *other != at).map(of)).unwrap_or(0.0)
        };
        let read = |at: usize| {
            let stood = ahead(at, &|other| {
                sigmoid((worth[at] - worth[other]) * model.place_scale)
            });
            let stands = ahead(at, &|other| {
                let open = 1.0 - self.due[at] - self.due[other];
                self.due[at] + open * sigmoid(order[at] - order[other])
            });
            let current = ahead(at, &|other| {
                let level = sigmoid((alive[at] - alive[other]) * model.place_scale);
                if seen {
                    self.due[at] + (1.0 - self.due[at] - self.due[other]) * level
                } else {
                    level
                }
            });
            [
                start[at],
                stood,
                remaining[at] + ramp * (chance[at] - remaining[at]),
                current + ramp * (stands - current),
            ]
        };
        (0..seats.len()).map(read).collect()
    }
}

/// Each seat's share of the whole.
fn shares(worth: &[f64]) -> Vec<f64> {
    let top = worth.iter().copied().fold(f64::MIN, f64::max);
    // The leader contributes one. Allow an eliminated seat to contribute exactly zero.
    let share = |worth: &f64| libm::exp(worth - top);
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
