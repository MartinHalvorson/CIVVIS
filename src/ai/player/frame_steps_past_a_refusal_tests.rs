use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;

#[test]
fn frame_steps_past_a_refusal_ships_off_and_is_registered() {
    opt_in_off_in_both_controllers("frame-steps-past-a-refusal", |ai| {
        ai.frame_steps_past_a_refusal_on()
    });
}

/// A frame whose first ordinary order the board refuses drops the orders
/// behind it: the executor stops at the refusal, as the gene's off path does.
#[test]
fn a_refusal_first_stops_the_frame_before_the_orders_behind_it() {
    let mut game = Game::new_full(2, 24, 16, 41, 20, 0, false);
    let research = game
        .legal_actions(0)
        .into_iter()
        .find(|a| matches!(a, Action::Research { .. }))
        .expect("a research choice");
    let prior = game.players[0].research.clone();
    let orders = [(0, Action::FoundCity { unit: u32::MAX }), (0, research)];
    assert!(execute_frame(
        &mut game,
        0,
        &Default::default(),
        orders.iter()
    ));
    assert_eq!(
        game.players[0].research, prior,
        "the order behind the refusal never ran"
    );
    assert_eq!(game.players[0].counters["player:refused"], 1);
}

/// With the gene on, the last frame runs each order alone, so the order
/// behind a refusal still lands, and only the refusal is counted.
#[test]
fn the_last_frame_runs_the_order_behind_a_refusal() {
    let mut game = Game::new_full(2, 24, 16, 41, 20, 0, false);
    let research = game
        .legal_actions(0)
        .into_iter()
        .find(|a| matches!(a, Action::Research { .. }))
        .expect("a research choice");
    let prior = game.players[0].research.clone();
    let orders = [(0, Action::FoundCity { unit: u32::MAX }), (0, research)];
    for order in &orders {
        execute_frame(&mut game, 0, &Default::default(), std::iter::once(order));
    }
    assert_ne!(
        game.players[0].research, prior,
        "the order behind the refusal ran"
    );
    assert_eq!(game.players[0].counters["player:refused"], 1);
}

/// The gene journals only refusals that stop a frame: the per-order step
/// answers `None` for a refused unit order and `Some(true)` for a refused
/// economic order such as a plot purchase, which never stopped one.
#[test]
fn only_a_refusal_that_stops_the_frame_is_stepped_past() {
    let mut game = Game::new_full(2, 24, 16, 41, 20, 0, false);
    let plot = Action::BuyPlot {
        city: u32::MAX,
        pos: (0, 0),
        cost: 0.0,
    };
    assert_eq!(execute_observed_action(&mut game, 0, &plot), Some(true));
    let founding = Action::FoundCity { unit: u32::MAX };
    assert_eq!(execute_observed_action(&mut game, 0, &founding), None);
    assert_eq!(game.players[0].counters["player:refused"], 2);
}
