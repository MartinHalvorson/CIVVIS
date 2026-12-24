use super::fair_deal::{allow_for_the_deal, LEAST_GAMES};
use super::starting_land::FACTS;
use super::*;

const SEATS: usize = 6;

/// A repeatable draw in 0..1 for one seat of one game.
fn draw(game: usize, seat: usize, salt: u64) -> f64 {
    let mut z =
        (game as u64 * 64 + seat as u64).wrapping_add(salt.wrapping_mul(0x9e37_79b9_7f4a_7c15));
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    (z ^ (z >> 31)) as f64 / u64::MAX as f64
}

/// Six seats a game. `lane` is how much a seat assigned Diplomacy outweighs
/// the others, `gene` how much a seat with the gene does.
fn games(count: usize, lane: f64, gene: f64) -> Vec<Row> {
    games_on(count, lane, gene, 0.0)
}

/// [`games`] where the best start outweighs the worst by 1 + `soil`.
fn games_on(count: usize, lane: f64, gene: f64, soil: f64) -> Vec<Row> {
    let mut rows = Vec::new();
    for game in 0..count {
        let weights: Vec<(bool, bool, f64)> = (0..SEATS)
            .map(|seat| {
                let (racer, on) = (draw(game, seat, 1) < 0.25, draw(game, seat, 2) < 0.5);
                let weight = if racer { lane } else { 1.0 }
                    * if on { gene } else { 1.0 }
                    * (1.0 + soil * draw(game, seat, 5));
                (racer, on, weight)
            })
            .collect();
        let mut left = draw(game, 0, 3) * weights.iter().map(|seat| seat.2).sum::<f64>();
        let winner = weights
            .iter()
            .position(|seat| {
                left -= seat.2;
                left < 0.0
            })
            .unwrap_or(SEATS - 1);
        for (seat, &(racer, on, _)) in weights.iter().enumerate() {
            let text = serde_json::json!({
                "kind": "game", "game": game, "seed": 1 + game, "seat": seat,
                "genome": if on { "1" } else { "0" }, "win": seat == winner, "winner": winner,
                "victory": "culture", "turn": 200, "score": 900, "score_share": 0.2, "rank": 2,
                "cities": 8, "alive": true, "secs": 50.0,
                "player_target": if racer { "diplomatic" } else { "culture" },
                "civ": if draw(game, seat, 4) < 0.5 { "Cree" } else { "Mali" },
                "starting_land": (5..5 + FACTS as u64)
                    .map(|fact| draw(game, seat, fact))
                    .collect::<Vec<_>>(),
            });
            rows.push(serde_json::from_value(text).expect("a row the screen can read"));
        }
    }
    rows
}

fn outcome(rows: &[&Row]) -> (Vec<f64>, (usize, Vec<usize>)) {
    let wins = rows.iter().map(|row| f64::from(u8::from(row.win)));
    let games = rows.iter().map(|row| row.game).collect::<Vec<_>>();
    let count = games.iter().max().map_or(0, |last| last + 1);
    (wins.collect(), (count, games))
}

/// The gene's on-off difference and its error, one game at a time.
fn contrast(rows: &[&Row], values: &[f64]) -> (f64, f64) {
    let design = rows
        .iter()
        .map(|row| [1.0, if row.genome == "1" { 1.0 } else { -1.0 }])
        .collect();
    let games: Vec<GameKey> = rows.iter().map(|row| row.game_key()).collect();
    GeneColumn::new(design, cluster_groups(&games)).contrast(values)
}

#[test]
fn a_gene_is_priced_more_closely_once_the_deal_is_allowed_for() {
    let rows = games(3_000, 5.0, 1.5);
    let rows: Vec<&Row> = rows.iter().collect();
    let (wins, groups) = outcome(&rows);
    let fair = allow_for_the_deal(&rows, &groups, &wins);
    let explained = fair
        .explained
        .expect("the assigned victory decides much of this");
    assert!((0.05..0.5).contains(&explained), "explained {explained}");
    let (as_played, fairly) = (contrast(&rows, &wins), contrast(&rows, &fair.values));
    assert!(
        fairly.1 < as_played.1 * (1.0 - explained / 4.0),
        "error {} against {} as played",
        fairly.1,
        as_played.1
    );
    assert!(
        (fairly.0 - as_played.0).abs() < 2.0 * as_played.1 && fairly.0 / fairly.1 > 5.0,
        "the planted gene still reads: {fairly:?} against {as_played:?}"
    );
    for (game, seats) in fair.values.as_chunks::<SEATS>().0.iter().enumerate() {
        let sum: f64 = seats.iter().sum();
        assert!(
            (sum - 1.0).abs() < 1e-9,
            "game {game} holds one win, not {sum}"
        );
    }
}

#[test]
fn an_inert_gene_stays_inert() {
    let rows = games(3_000, 5.0, 1.0);
    let rows: Vec<&Row> = rows.iter().collect();
    let (wins, groups) = outcome(&rows);
    let (delta, se) = contrast(&rows, &allow_for_the_deal(&rows, &groups, &wins).values);
    assert!((delta / se).abs() < 3.0, "{delta} ± {se}");
}

#[test]
fn a_file_that_cannot_support_it_is_read_as_played() {
    let untouched = |rows: &[Row]| {
        let rows: Vec<&Row> = rows.iter().collect();
        let (wins, groups) = outcome(&rows);
        let fair = allow_for_the_deal(&rows, &groups, &wins);
        fair.explained.is_none() && fair.values == wins
    };
    let mut rows = games(LEAST_GAMES, 5.0, 1.0);
    assert!(!untouched(&rows), "this many games are enough");
    assert!(untouched(&rows[..rows.len() - SEATS]), "one game too few");
    rows[7].player_target.clear();
    assert!(
        untouched(&rows),
        "a seat whose assigned victory nobody wrote down"
    );
    let level = games(LEAST_GAMES, 1.0, 1.0);
    let level: Vec<&Row> = level.iter().collect();
    let (wins, groups) = outcome(&level);
    let fair = allow_for_the_deal(&level, &groups, &wins);
    assert!(fair.explained.unwrap_or(0.0) < 0.01, "nothing to find here");
}

#[test]
fn the_land_a_seat_started_on_is_allowed_for() {
    let mut rows = games_on(3_000, 1.0, 1.5, 8.0);
    let read = |rows: &[Row]| {
        let rows: Vec<&Row> = rows.iter().collect();
        let (wins, groups) = outcome(&rows);
        let fair = allow_for_the_deal(&rows, &groups, &wins);
        let (as_played, fairly) = (contrast(&rows, &wins), contrast(&rows, &fair.values));
        (fair.explained.unwrap_or(0.0), as_played, fairly)
    };
    let (explained, as_played, fairly) = read(&rows);
    // Knowing the weights exactly would explain about 3.4% of this file.
    assert!((0.025..0.045).contains(&explained), "explained {explained}");
    assert!(
        fairly.1 < as_played.1 * (1.0 - explained / 4.0) && fairly.0 / fairly.1 > 5.0,
        "the planted gene reads more closely: {fairly:?} against {as_played:?}"
    );
    rows[7].starting_land.clear();
    assert!(read(&rows).0 < 0.01, "one seat's land was not written down");
}
