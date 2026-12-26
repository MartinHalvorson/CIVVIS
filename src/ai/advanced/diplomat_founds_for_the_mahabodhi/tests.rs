use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::ai::advanced::VictoryTarget;

#[cfg(any())]
fn diplomat_founds_for_the_mahabodhi_is_opt_in() {
    opt_in_off_in_both_controllers("diplomat-founds-for-the-mahabodhi", |ai| {
        ai.diplomat_founds_for_the_mahabodhi
    });
}

fn board() -> Game {
    let mut g = Game::new_full(6, 60, 40, 936_811, 650, 0, false);
    g.difficulty = "deity".into();
    g.turn = 1;
    g
}

/// The seat takes the Religion target on its first turn and gives it back
/// once the turn limit of the loan has passed.
#[cfg(any())]
fn a_diplomatic_seat_plays_the_religion_opening_then_returns() {
    let mut g = board();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);

    ai.diplomat_founds_first(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Diplomacy), "off");

    ai.enable_diplomat_founds_for_the_mahabodhi();
    ai.diplomat_founds_first(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Religion));

    g.turn = LOAN_LAST_TURN;
    ai.diplomat_founds_first(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Religion), "held");

    g.turn = LOAN_LAST_TURN + 1;
    ai.diplomat_founds_first(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Diplomacy));

    // For good: the loan is not taken twice.
    ai.diplomat_founds_first(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Diplomacy));
}

/// A seat rebuilt on a later turn (the live game's) reads the same board and
/// decides the same way.
#[cfg(any())]
fn a_rebuilt_seat_decides_from_the_board() {
    let mut g = board();
    g.turn = 40;
    let mut ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    ai.enable_diplomat_founds_for_the_mahabodhi();
    ai.diplomat_founds_first(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Religion));

    g.turn = LOAN_LAST_TURN + 5;
    let mut late = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    late.enable_diplomat_founds_for_the_mahabodhi();
    late.diplomat_founds_first(&g, 0);
    assert_eq!(late.victory_target, Some(VictoryTarget::Diplomacy));
}

/// Other lanes, and lobbies without both victories, are left alone.
#[cfg(any())]
fn other_seats_and_lobbies_keep_their_lane() {
    let g = board();
    for lane in [
        VictoryTarget::Science,
        VictoryTarget::Culture,
        VictoryTarget::Religion,
        VictoryTarget::Domination,
    ] {
        let mut ai = AdvancedAi::targeting(lane);
        ai.enable_diplomat_founds_for_the_mahabodhi();
        ai.diplomat_founds_first(&g, 0);
        assert_eq!(ai.victory_target, Some(lane));
        assert!(!ai.diplomat_founding);
    }

    for victories in [
        "science,culture,religious,domination,score",
        "science,culture,diplomatic,domination,score",
    ] {
        let mut g = board();
        g.victory_conditions = crate::game::VictoryConditions::parse(victories).unwrap();
        let mut ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
        ai.enable_diplomat_founds_for_the_mahabodhi();
        ai.diplomat_founds_first(&g, 0);
        assert_eq!(
            ai.victory_target,
            Some(VictoryTarget::Diplomacy),
            "{victories}"
        );
    }

    // Below Deity nothing is measured.
    let mut immortal = board();
    immortal.difficulty = "immortal".into();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    ai.enable_diplomat_founds_for_the_mahabodhi();
    ai.diplomat_founds_first(&immortal, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Diplomacy));

    // A duel is not settled by Diplomacy.
    let mut duel = Game::new_full(2, 60, 40, 936_811, 650, 0, false);
    duel.difficulty = "deity".into();
    duel.turn = 1;
    let mut ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    ai.enable_diplomat_founds_for_the_mahabodhi();
    ai.diplomat_founds_first(&duel, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Diplomacy));
}

/// Once a rival holds the Mahabodhi Temple the seat goes back at once.
#[cfg(any())]
fn a_built_temple_ends_the_loan() {
    let mut g = board();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    ai.enable_diplomat_founds_for_the_mahabodhi();
    ai.diplomat_founds_first(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Religion));

    g.turn = 70;
    g.lost_wonders.insert(crate::name!("mahabodhi_temple"));
    ai.diplomat_founds_first(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Diplomacy));
}
