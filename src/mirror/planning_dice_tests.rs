//! The board a live decision plans on lands every blow at its mean.

use super::*;
use crate::game::{damage, damage_to_city, Game, BLOW_MEAN};
use crate::rng::Rng;

fn planning_board(seed: u64) -> Game {
    let plots = (0..12)
        .flat_map(|x| (0..12).map(move |y| (x, y)))
        .map(|(x, y)| {
            serde_json::from_value(serde_json::json!({
                "x": x, "y": y, "t": "TERRAIN_GRASS", "o": -1, "vis": true
            }))
            .expect("a plot")
        })
        .collect();
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 9,
        width: 12,
        height: 12,
        chunk: 1,
        plots,
    }]);
    rebuild_game(&snapshot, 2, seed)
}

/// Before this every decision of every live game rolled 25 for our blow and 34
/// for the answer, and after a change to the map scripts 34 and 26.
#[test]
fn a_planned_blow_is_the_mean_one_every_time() {
    let mut game = planning_board(1);
    let even = BLOW_MEAN.round() as i32;
    let blows: Vec<i32> = (0..24).map(|_| damage(40.0, 40.0, &mut game.rng)).collect();
    assert_eq!(blows, vec![even; 24]);
    assert_eq!(damage_to_city(40.0, 40.0, &mut game.rng), even);
}

/// Neither the seed nor what map making drew decides a planned blow, and a
/// change to map making leaves the board's stream where it was.
#[test]
fn map_making_does_not_reach_the_planning_stream() {
    for seed in [1, 7] {
        assert_eq!(
            planning_board(seed).rng,
            Rng::new(seed).with_mean_blows(),
            "seed {seed}"
        );
    }
}

/// A game that is played keeps its dice, and so does a recorded board that a
/// replay gives a stream of its own.
#[test]
fn a_played_game_still_rolls() {
    let mut played = Game::new_full(2, 20, 14, 5, 250, 0, false);
    let mut replayed = planning_board(1);
    replayed.rng = Rng::new(5);
    for game in [&mut played, &mut replayed] {
        let faces: std::collections::BTreeSet<i32> = (0..200)
            .map(|_| damage(40.0, 40.0, &mut game.rng))
            .collect();
        assert_eq!(faces, (24..=35).collect());
    }
}

/// A save made before the mark existed loads, and one without it reads as before.
#[test]
fn the_mark_survives_a_save_and_an_old_save_still_loads() {
    let plain = serde_json::to_string(&Rng::new(3)).expect("json");
    assert!(!plain.contains("mean_blows"), "{plain}");
    assert_eq!(
        serde_json::from_str::<Rng>(&plain).expect("old save"),
        Rng::new(3)
    );
    let marked = Rng::new(3).with_mean_blows();
    let text = serde_json::to_string(&marked).expect("json");
    assert_eq!(
        serde_json::from_str::<Rng>(&text).expect("new save"),
        marked
    );
}
