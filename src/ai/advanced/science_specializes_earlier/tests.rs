use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;

#[test]
fn science_specializes_earlier_is_opt_in() {
    opt_in_off_in_both_controllers("science-specializes-earlier", |ai| {
        ai.science_specializes_earlier
    });
}

/// Turn 90 of 250 is past a third and before half: the Science lane
/// specializes only with the gene on, and turn 80 is still the development
/// period either way.
#[test]
fn science_specializes_at_a_third_of_the_clock() {
    let mut game = Game::new_full(2, 24, 16, 91_013, 250, 0, false);
    game.turn = 90;
    let stock = AdvancedAi::targeting(VictoryTarget::Science);
    let mut science = AdvancedAi::targeting(VictoryTarget::Science);
    science.enable_science_specializes_earlier();
    assert!(
        !stock.phase_specialization_active(&game),
        "off: turn 90 is the development half"
    );
    assert!(
        science.phase_specialization_active(&game),
        "on: turn 90 of 250 is past a third"
    );
    game.turn = 80;
    assert!(
        !science.phase_specialization_active(&game),
        "turn 80 is before a third"
    );
    game.turn = 130;
    assert!(
        stock.phase_specialization_active(&game),
        "the halfway clock still stands"
    );
}

/// Only the Science lane's clock moves; a Religion seat handed to Science
/// moves with it.
#[test]
fn only_the_science_lane_moves() {
    let mut game = Game::new_full(2, 24, 16, 91_013, 250, 0, false);
    game.turn = 90;
    for target in [VictoryTarget::Domination, VictoryTarget::Religion] {
        let mut ai = AdvancedAi::targeting(target);
        let off = ai.phase_specialization_active(&game);
        ai.enable_science_specializes_earlier();
        assert_eq!(
            ai.phase_specialization_active(&game),
            off,
            "{target:?} unchanged"
        );
    }
    let mut handed = AdvancedAi::targeting(VictoryTarget::Religion);
    handed.enable_science_specializes_earlier();
    handed.retarget(VictoryTarget::Science);
    assert!(
        handed.phase_specialization_active(&game),
        "a handed-over seat follows Science"
    );
}

#[test]
fn large_multi_major_planning_science_expands_to_two_fifths_of_clock() {
    let mut barb_game = Game::new_full(6, 80, 50, 91_014, 250, 0, true);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_science_specializes_earlier();

    barb_game.turn = 90;
    assert!(
        !ai.phase_specialization_active(&barb_game),
        "planning Science seat on Large 6+ major Barbarian board stays in Expansion at t90/250"
    );
    barb_game.turn = 100;
    assert!(
        ai.phase_specialization_active(&barb_game),
        "planning Science seat on Large 6+ major Barbarian board specializes at 40% (t100/250)"
    );

    let mut nobarb_game = Game::new_full(6, 80, 50, 91_015, 250, 0, false);
    nobarb_game.turn = 100;
    assert!(
        !ai.phase_specialization_active(&nobarb_game),
        "large No-Barbarians planning Science seat stays in Expansion past t100/250 like adaptive civvis"
    );
    nobarb_game.turn = 125;
    assert!(
        ai.phase_specialization_active(&nobarb_game),
        "large No-Barbarians planning Science seat specializes at the halfway clock (t125/250)"
    );

    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    barb_game.turn = 90;
    nobarb_game.turn = 90;
    assert!(
        frozen.phase_specialization_active(&barb_game)
            && frozen.phase_specialization_active(&nobarb_game),
        "frozen rival chair preserves 1/3 specialization clock"
    );
}
