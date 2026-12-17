use super::{AdvancedAi, EDGE_RAID_SCORE_SHARE};
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::game::Game;
use std::sync::Arc;

const TAG: &str = "edge-raid-spares-a-richer-neighbour";

/// Two majors with the host's scores `ours` and `theirs`.
fn scored(ours: i64, theirs: i64) -> Game {
    let mut game = Game::new_full(2, 24, 16, 8_131, 250, 0, false);
    Arc::make_mut(&mut game.observed_score).insert(0, ours);
    Arc::make_mut(&mut game.observed_score).insert(1, theirs);
    game
}

fn spare() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai
}

/// The line the module text states.
#[test]
fn the_score_share_is_three_quarters() {
    assert_eq!(EDGE_RAID_SCORE_SHARE, 0.75);
}
