//! A seat dealt a disabled victory can plan for the remaining routes.

use super::*;
use crate::game::{PlayOnMode, VictoryConditions};

#[test]
fn the_lobby_releases_only_disabled_assignments() {
    let mut game = Game::new_full(2, 30, 18, 772, 300, 0, false);
    for target in VictoryTarget::ALL {
        let mut ai = AdvancedAi::targeting(target);
        game.victory_conditions = VictoryConditions::parse(target.as_str()).unwrap();
        ai.release_disabled_target(&game);
        assert_eq!(ai.victory_target(), Some(target));
        game.victory_conditions = VictoryConditions::parse(if target == VictoryTarget::Score {
            "science"
        } else {
            "score"
        })
        .unwrap();
        ai.release_disabled_target(&game);
        assert_eq!(ai.victory_target(), None, "{target:?}");
    }
}

#[test]
fn an_unavailable_assignment_plays_the_adaptive_opening() {
    let mut opening = Game::new_full(2, 30, 18, 774, 300, 0, false);
    opening.victory_conditions =
        VictoryConditions::parse("science,culture,domination,score").unwrap();
    let mut adaptive = AdvancedAi::new();
    let mut reference = opening.clone();
    adaptive.take_turn(&mut reference, 0);
    assert!(reference.log.len() > opening.log.len());
    for target in [VictoryTarget::Diplomacy, VictoryTarget::Religion] {
        let mut ai = AdvancedAi::new();
        ai.retarget(target);
        let mut game = opening.clone();
        assert_eq!(
            ai.diplomatic_lane_refuses_fossil_power("coal_power_plant"),
            target == VictoryTarget::Diplomacy
        );
        ai.take_turn(&mut game, 0);
        assert_eq!(ai.victory_target(), None);
        assert!(!ai.diplomatic_lane_refuses_fossil_power("coal_power_plant"));
        assert_eq!(game.victory_conditions, opening.victory_conditions);
        assert!(reference.log.since(0).eq(game.log.since(0)), "{target:?}");
    }
}

#[test]
fn a_counter_campaign_the_frozen_control_and_last_civ_keep_their_orders() {
    let mut game = Game::new_full(2, 30, 18, 775, 300, 0, false);
    game.victory_conditions = VictoryConditions::parse("score").unwrap();
    let mut counter = AdvancedAi::new();
    counter.retarget_against(VictoryTarget::Domination, 1);
    counter.release_disabled_target(&game);
    assert_eq!(counter.forced_target_player(), Some(1));
    assert_eq!(counter.victory_target(), Some(VictoryTarget::Domination));

    let mut legacy = AdvancedAi::legacy();
    legacy.retarget(VictoryTarget::Diplomacy);
    legacy.release_disabled_target(&game);
    assert_eq!(legacy.victory_target(), Some(VictoryTarget::Diplomacy));

    game.winner = Some(1);
    game.victory_type = Some("score".to_string());
    assert!(game.play_on(PlayOnMode::LastCivStanding));
    let mut survivor = AdvancedAi::targeting(VictoryTarget::Domination);
    survivor.release_disabled_target(&game);
    assert_eq!(survivor.victory_target(), Some(VictoryTarget::Domination));
}
