use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;

#[cfg(any())]
fn diplomacy_lane_outlasts_the_denial_is_opt_in() {
    opt_in_off_in_both_controllers("diplomacy-lane-outlasts-the-denial", |ai| {
        ai.diplomacy_lane_outlasts_the_denial
    });
}

/// The 232904Z t169 shape: a Diplomacy seat at 17 points against 9, at 1124
/// power, asked to counter a rival at 1938. Science and the futile Conquest
/// counter are passed over; at the edge, without the lead, on another lane or
/// for another counter it reads as before.
#[cfg(any())]
fn a_leading_diplomacy_lane_passes_over_a_futile_counter() {
    let mut game = Game::new_full(2, 40, 28, 7_931, 250, 0, false);
    game.victory_conditions.diplomatic = true;
    game.players[0].dvp = 17;
    game.players[1].dvp = 9;
    std::sync::Arc::make_mut(&mut game.observed_military_power).insert(0, 1124.0);
    std::sync::Arc::make_mut(&mut game.observed_military_power).insert(1, 1938.0);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    let diplomacy = Some(VictoryTarget::Diplomacy);
    let asks = |ai: &AdvancedAi, game: &Game, target, counter| {
        ai.diplomacy_lane_outlasts_the_denial_for(game, 0, target, 1, counter)
    };
    assert!(
        !asks(&ai, &game, diplomacy, GrandStrategy::Conquest),
        "off, nothing moves"
    );
    assert!(!asks(&ai, &game, diplomacy, GrandStrategy::Science));
    ai.enable_diplomacy_lane_outlasts_the_denial();
    assert!(asks(&ai, &game, diplomacy, GrandStrategy::Conquest));
    assert!(asks(&ai, &game, diplomacy, GrandStrategy::Science));
    assert!(!asks(&ai, &game, diplomacy, GrandStrategy::Culture));
    assert!(!asks(&ai, &game, diplomacy, GrandStrategy::Diplomacy));
    assert!(!asks(
        &ai,
        &game,
        Some(VictoryTarget::Science),
        GrandStrategy::Conquest
    ));
    assert!(!asks(&ai, &game, None, GrandStrategy::Science));

    // Without the lead (tied, or under the floor) the counter stands.
    game.players[1].dvp = 17;
    assert!(!asks(&ai, &game, diplomacy, GrandStrategy::Science));
    game.players[0].dvp = 9;
    game.players[1].dvp = 5;
    assert!(!asks(&ai, &game, diplomacy, GrandStrategy::Conquest));
    game.players[0].dvp = 17;
    game.players[1].dvp = 9;
    // With Diplomatic Victory off there are no points to lead.
    game.victory_conditions.diplomatic = false;
    assert!(!asks(&ai, &game, diplomacy, GrandStrategy::Science));
    game.victory_conditions.diplomatic = true;

    // At the declaration edge the war can open: the Conquest counter stands,
    // a Science counter is still passed over.
    std::sync::Arc::make_mut(&mut game.observed_military_power)
        .insert(0, one_war::DECLARATION_EDGE_RATIO * 1938.0);
    assert!(!asks(&ai, &game, diplomacy, GrandStrategy::Conquest));
    assert!(asks(&ai, &game, diplomacy, GrandStrategy::Science));
}
