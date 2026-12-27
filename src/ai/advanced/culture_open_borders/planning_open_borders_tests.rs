//! Tests for planning Culture Open Borders sweep across all willing rivals.

use super::*;
use crate::ai::advanced::{GrandStrategy, VictoryTarget};
use std::sync::Arc;

fn trade_turn_board(tourism: f64) -> Game {
    let mut game = Game::new_full(4, 30, 16, 79_204, 200, 0, false);
    for rival in 1..4 {
        game.record_contact(0, rival);
    }
    // Turn 6 is seat 0's regular bilateral trade turn (`turn % 6 == 0`).
    game.turn = 6;
    for pid in 0..4 {
        game.players[pid].gold = 1_000.0;
        game.players[pid]
            .civics
            .insert(crate::name!("early_empire"));
    }
    Arc::make_mut(&mut game.observed_tourism_per_turn).insert(0, tourism);
    game
}

#[test]
fn planning_culture_seat_buys_open_borders_from_every_willing_rival_on_trade_turn() {
    let mut game = trade_turn_board(60.0);
    // Simulate a player view where rival civics are hidden but borders_enforced is public.
    for rival in 1..4 {
        game.players[rival].borders_enforced = Some(true);
        game.players[rival]
            .civics
            .remove(&crate::name!("early_empire"));
    }
    game.board_written();

    let ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.strategic_bilateral_trade(&mut game, 0, None, GrandStrategy::Culture);

    for rival in 1..4 {
        assert!(
            game.has_open_borders(0, rival),
            "planning Culture seat should buy Open Borders from rival {rival}"
        );
        assert!(
            !game.players[rival]
                .civics
                .contains(&crate::name!("early_empire")),
            "revealed Early Empire civic must be restored after quoting"
        );
    }
}

#[test]
fn frozen_chair_does_not_run_planning_open_borders_sweep() {
    let mut game = trade_turn_board(60.0);
    for rival in 1..4 {
        game.players[rival].borders_enforced = Some(true);
        game.players[rival]
            .civics
            .remove(&crate::name!("early_empire"));
    }
    game.board_written();

    let mut frozen = AdvancedAi::targeting(VictoryTarget::Culture);
    frozen.rival_rules_frozen = true;
    assert_eq!(
        frozen.planning_keep_every_border_open(
            &mut game,
            0,
            None,
            &BTreeSet::new(),
            &BTreeSet::new()
        ),
        0
    );
}
