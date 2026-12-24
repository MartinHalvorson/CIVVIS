//! What a seat was dealt before the game began, and how much of who won that
//! alone predicts.
//!
//! A seat is assigned a victory to play for, some victories are closed, a few
//! rivals are assigned the same one, and it is dealt a civilization. None of
//! that depends on its genes, which are drawn separately, and together it
//! predicts about 6% of who wins a standard game. Left in, it is noise in
//! every gene's column. Taken out, the same games price every gene as well as
//! 6% more games would.
//!
//! A seat's prediction comes from the other half of the games, so a gene's own
//! luck is never taken out of its own column, and it is centred inside each
//! game, so a game still holds one win.
use super::Row;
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
    let mut predicted = vec![0.0; rows.len()];
    for half in 0..2 {
        let learned = learn(&hands, outcome, |row| game_of[row] % 2 != half);
        for (row, guess) in predicted.iter_mut().enumerate() {
            if game_of[row] % 2 == half {
                *guess = (0..HANDS).map(|hand| learned[hand][hands[row][hand]]).sum();
            }
        }
    }
    let predicted = centred(&predicted, games, game_of);
    let played = centred(outcome, games, game_of);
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
            .map(|(value, guess)| value - guess)
            .collect(),
        explained: Some(1.0 - after / before),
    }
}

/// Each seat's hands as dense numbers, numbered in the order they first appear.
fn hands(rows: &[&Row], games: usize, game_of: &[usize]) -> Vec<[usize; HANDS]> {
    let mut racing: Vec<BTreeMap<&str, usize>> = vec![BTreeMap::new(); games];
    for (row, &game) in rows.iter().zip(game_of) {
        *racing[game].entry(row.player_target.as_str()).or_default() += 1;
    }
    let mut lanes: BTreeMap<(&str, &[String]), usize> = BTreeMap::new();
    let mut races: BTreeMap<(&str, &[String], usize), usize> = BTreeMap::new();
    let mut civs: BTreeMap<&str, usize> = BTreeMap::new();
    rows.iter()
        .zip(game_of)
        .map(|(row, &game)| {
            let (target, closed) = (row.player_target.as_str(), row.victories_off.as_slice());
            let next = (lanes.len(), races.len(), civs.len());
            [
                *lanes.entry((target, closed)).or_insert(next.0),
                *races
                    .entry((target, closed, racing[game][target]))
                    .or_insert(next.1),
                *civs.entry(row.civ.as_str()).or_insert(next.2),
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
