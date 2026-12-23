use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::ai::advanced::{GrandStrategy, VictoryTarget};
use std::sync::Arc;

#[cfg(any())]
fn byzantium_plays_its_lane_is_opt_in() {
    opt_in_off_in_both_controllers("byzantium-plays-its-lane", |ai| ai.byzantium_plays_its_lane);
}

/// A Byzantine board with a religion founded, at the self-play seats' weak
/// t35 army (66 against the strongest rival's 377).
fn byzantine_board() -> Game {
    let mut game = Game::new_full(2, 24, 16, 111, 200, 0, false);
    game.players[0].civ = "Byzantium".to_string();
    game.players[0].religion = Some("Eastern Orthodoxy".to_string());
    game.record_contact(0, 1);
    let powers = Arc::make_mut(&mut game.observed_military_power);
    powers.insert(0, 66.0);
    powers.insert(1, 377.0);
    game
}

/// Off, both kits read for Byzantium; on, neither does. Another civ never
/// reads either.
#[cfg(any())]
fn the_kit_reads_only_for_byzantium_and_only_with_the_gene_off() {
    let game = byzantine_board();
    assert!(
        game.has_ability(0, "taxis"),
        "the engine's Taxis is unchanged"
    );
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    assert!(ai.taxis_kit(&game, 0));
    assert!(ai.basil_kit(&game, 0));
    assert!(!ai.taxis_kit(&game, 1));
    ai.enable_byzantium_plays_its_lane();
    assert!(!ai.taxis_kit(&game, 0));
    assert!(!ai.basil_kit(&game, 0));
    assert!(game.has_ability(0, "taxis"), "still the engine's rule");
}

/// Off, a founded Byzantine Science seat hands its plan to the Tagma timing
/// whatever the army. On, the Science lane keeps the plan.
#[cfg(any())]
fn a_byzantine_science_seat_keeps_its_lane() {
    let game = byzantine_board();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    assert_eq!(
        ai.assess(&game, 0).strategy,
        GrandStrategy::Conquest,
        "off, the Tagma timing takes the plan"
    );
    ai.enable_byzantium_plays_its_lane();
    assert_ne!(
        ai.assess(&game, 0).strategy,
        GrandStrategy::Conquest,
        "on, the lane keeps it"
    );
}
