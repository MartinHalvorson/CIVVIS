//! What a seat was dealt before the game began, and how much of who won that
//! alone predicts.
//!
//! A seat is assigned a victory to play for, some victories are closed, a few
//! rivals are assigned the same one, and it is dealt a civilization and a
//! place to start. None of that depends on its genes, which are drawn
//! separately, and together it predicts about 9% of who wins a standard game.
//! Left in, it is noise in every gene's column. Taken out, the same games price
//! every gene as well as 10% more games would.
//!
//! A seat's prediction comes from the other half of the games, so a gene's own
//! luck is never taken out of its own column, and it is centred inside each
//! game, so a game still holds one win.
use super::{solve, starting_land::FACTS, Row};
use std::collections::BTreeMap;

/// Below this many games the prediction is not worth its own noise, and the
/// outcome is read as it was played.
pub(super) const LEAST_GAMES: usize = 1_000;
const HANDS: usize = 3;
/// Seats' worth of "no effect" mixed into each hand's average: the assigned
/// victory among those open, the same with its rivals in that race counted,
/// and the civilization.
const PULL: [f64; HANDS] = [20.0, 60.0, 150.0];
const ROUNDS: usize = 6;
/// The same for the starting land, whose facts are fitted together.
const LAND_PULL: f64 = 300.0;

/// An outcome with the deal's share of it taken out.
pub(super) struct Fair {
    pub(super) values: Vec<f64>,
    /// The share of the difference between a game's seats that the deal
    /// predicted, on games it was not fitted to. `None` where nothing was
    /// taken out.
    pub(super) explained: Option<f64>,
}

/// `outcome` less what the deal predicts, or `outcome` itself on a file too
/// small or too old to say, or where the prediction does not hold up on the
/// games it was not fitted to.
pub(super) fn allow_for_the_deal(
    rows: &[&Row],
    groups: &(usize, Vec<usize>),
    outcome: &[f64],
) -> Fair {
    let as_played = || Fair {
        values: outcome.to_vec(),
        explained: None,
    };
    let (games, game_of) = (groups.0, &groups.1);
    if games < LEAST_GAMES
        || rows
            .iter()
            .any(|row| row.player_target.is_empty() || row.civ.is_empty())
    {
        return as_played();
    }
    let hands = hands(rows, games, game_of);
    let land = land(rows, games, game_of);
    let played = centred(outcome, games, game_of);
    let mut predicted = vec![0.0; rows.len()];
    for half in 0..2 {
        let taught = |row: usize| game_of[row] % 2 != half;
        let learned = learn(&hands, outcome, taught);
        let dealt: Vec<f64> = hands
            .iter()
            .map(|held| (0..HANDS).map(|hand| learned[hand][held[hand]]).sum())
            .collect();
        let dealt = centred(&dealt, games, game_of);
        let worth = learn_land(&land, |row| taught(row).then(|| played[row] - dealt[row]));
        for (row, guess) in predicted.iter_mut().enumerate() {
            if !taught(row) {
                let land: f64 = land[row].iter().zip(worth).map(|(fact, w)| fact * w).sum();
                *guess = dealt[row] + land;
            }
        }
    }
    let tables = above_the_batch(rows, outcome);
    let before: f64 = played.iter().map(|value| value * value).sum();
    let after: f64 = played
        .iter()
        .zip(&predicted)
        .map(|(value, guess)| (value - guess).powi(2))
        .sum();
    if before.is_nan() || after.is_nan() || after >= before {
        return as_played();
    }
    Fair {
        values: outcome
            .iter()
            .zip(&predicted)
            .zip(tables)
            .map(|((value, guess), table)| value - guess - table)
            .collect(),
        explained: Some(1.0 - after / before),
    }
}

/// How far each seat's table stands above the whole batch: a seat of ten wins
/// less often than a seat of six, whatever its genes. All zero at one table.
fn above_the_batch(rows: &[&Row], outcome: &[f64]) -> Vec<f64> {
    let mut sums: BTreeMap<&str, (f64, f64)> = BTreeMap::new();
    for (row, value) in rows.iter().zip(outcome) {
        let sum = sums.entry(row.table_name()).or_default();
        sum.0 += value;
        sum.1 += 1.0;
    }
    if sums.len() < 2 {
        return vec![0.0; rows.len()];
    }
    let mean = outcome.iter().sum::<f64>() / outcome.len() as f64;
    rows.iter()
        .map(|row| {
            let (sum, seats) = sums[row.table_name()];
            sum / seats - mean
        })
        .collect()
}

/// Each seat's hands as dense numbers, numbered in the order they first appear.
fn hands(rows: &[&Row], games: usize, game_of: &[usize]) -> Vec<[usize; HANDS]> {
    let mut racing: Vec<BTreeMap<&str, usize>> = vec![BTreeMap::new(); games];
    for (row, &game) in rows.iter().zip(game_of) {
        *racing[game].entry(row.player_target.as_str()).or_default() += 1;
    }
    // Each table of a mixed batch learns its own: a victory or a civilization
    // is worth something else under the league's rules.
    let mut lanes: BTreeMap<(&str, &str, &[String]), usize> = BTreeMap::new();
    let mut races: BTreeMap<(&str, &str, &[String], usize), usize> = BTreeMap::new();
    let mut civs: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    rows.iter()
        .zip(game_of)
        .map(|(row, &game)| {
            let (target, closed) = (row.player_target.as_str(), row.victories_off.as_slice());
            let table = row.table_name();
            let next = (lanes.len(), races.len(), civs.len());
            [
                *lanes.entry((table, target, closed)).or_insert(next.0),
                *races
                    .entry((table, target, closed, racing[game][target]))
                    .or_insert(next.1),
                *civs.entry((table, row.civ.as_str())).or_insert(next.2),
            ]
        })
        .collect()
}

/// What each hand adds to the outcome over the seats `taught` keeps, every
/// kind of hand fitted to what the other two leave.
fn learn(
    hands: &[[usize; HANDS]],
    outcome: &[f64],
    taught: impl Fn(usize) -> bool,
) -> [Vec<f64>; HANDS] {
    let seats: Vec<usize> = (0..hands.len()).filter(|&row| taught(row)).collect();
    let mean = seats.iter().map(|&row| outcome[row]).sum::<f64>() / seats.len().max(1) as f64;
    let mut learned: [Vec<f64>; HANDS] = std::array::from_fn(|hand| {
        vec![0.0; hands.iter().map(|held| held[hand] + 1).max().unwrap_or(0)]
    });
    for _ in 0..ROUNDS {
        for hand in 0..HANDS {
            let mut sums = vec![(0.0, 0.0); learned[hand].len()];
            for &row in &seats {
                let held = &hands[row];
                let others: f64 = (0..HANDS)
                    .filter(|&other| other != hand)
                    .map(|other| learned[other][held[other]])
                    .sum();
                let cell = &mut sums[held[hand]];
                cell.0 += outcome[row] - mean - others;
                cell.1 += 1.0;
            }
            learned[hand] = sums
                .into_iter()
                .map(|(sum, count)| sum / (count + PULL[hand]))
                .collect();
        }
    }
    learned
}

/// Each seat's starting land against its own game's average, in units of the
/// spread over the file. All zero for a file that did not write it down, and
/// for a fact that never varies.
fn land(rows: &[&Row], games: usize, game_of: &[usize]) -> Vec<[f64; FACTS]> {
    let mut land = vec![[0.0; FACTS]; rows.len()];
    if rows.iter().any(|row| row.starting_land.len() != FACTS) {
        return land;
    }
    for fact in 0..FACTS {
        let values: Vec<f64> = rows.iter().map(|row| row.starting_land[fact]).collect();
        let values = centred(&values, games, game_of);
        let square = values.iter().map(|value| value * value).sum::<f64>();
        let spread = (square / rows.len().max(1) as f64).sqrt();
        if spread > 1e-9 {
            for (seat, value) in land.iter_mut().zip(values) {
                seat[fact] = value / spread;
            }
        }
    }
    land
}

/// What each fact about the starting land adds, fitted together over the seats
/// `left` answers for, which are what the hands leave of their outcome.
fn learn_land(land: &[[f64; FACTS]], left: impl Fn(usize) -> Option<f64>) -> [f64; FACTS] {
    let mut square = vec![vec![0.0; FACTS]; FACTS];
    let mut by = vec![0.0; FACTS];
    for (fact, line) in square.iter_mut().enumerate() {
        line[fact] = LAND_PULL;
    }
    for (row, facts) in land.iter().enumerate() {
        let Some(left) = left(row) else { continue };
        for (a, &mine) in facts.iter().enumerate() {
            by[a] += mine * left;
            for (b, &other) in facts.iter().enumerate() {
                square[a][b] += mine * other;
            }
        }
    }
    solve(square, by)
        .and_then(|worth| worth.try_into().ok())
        .unwrap_or([0.0; FACTS])
}

fn centred(values: &[f64], games: usize, game_of: &[usize]) -> Vec<f64> {
    let mut sums = vec![(0.0, 0.0); games];
    for (value, &game) in values.iter().zip(game_of) {
        sums[game].0 += value;
        sums[game].1 += 1.0;
    }
    values
        .iter()
        .zip(game_of)
        .map(|(value, &game)| value - sums[game].0 / sums[game].1)
        .collect()
}
