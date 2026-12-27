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

/// A seat of another lane founds too, and then plays Diplomacy, not the lane
/// it was dealt. The Religion seat founds by itself and keeps its lane.
#[cfg(any())]
fn a_seat_of_another_lane_founds_and_then_plays_diplomacy() {
    let mut g = board();
    for lane in [
        VictoryTarget::Science,
        VictoryTarget::Culture,
        VictoryTarget::Domination,
    ] {
        g.turn = 1;
        let mut ai = AdvancedAi::targeting(lane);
        ai.enable_diplomat_founds_for_the_mahabodhi();
        ai.diplomat_founds_first(&g, 0);
        assert_eq!(ai.victory_target, Some(VictoryTarget::Religion), "{lane:?}");

        g.turn = LOAN_LAST_TURN + 1;
        ai.diplomat_founds_first(&g, 0);
        assert_eq!(
            ai.victory_target,
            Some(VictoryTarget::Diplomacy),
            "{lane:?}"
        );

        // Rebuilt after the founding, the seat takes Diplomacy at once.
        let mut late = AdvancedAi::targeting(lane);
        late.enable_diplomat_founds_for_the_mahabodhi();
        late.diplomat_founds_first(&g, 0);
        assert_eq!(
            late.victory_target,
            Some(VictoryTarget::Diplomacy),
            "{lane:?}"
        );
    }

    g.turn = 1;
    let mut religion = AdvancedAi::targeting(VictoryTarget::Religion);
    religion.enable_diplomat_founds_for_the_mahabodhi();
    religion.diplomat_founds_first(&g, 0);
    assert_eq!(religion.victory_target, Some(VictoryTarget::Religion));
    assert!(!religion.diplomat_founding);
    g.turn = LOAN_LAST_TURN + 1;
    religion.diplomat_founds_first(&g, 0);
    assert_eq!(religion.victory_target, Some(VictoryTarget::Religion));
}

/// Once the seat has Diplomacy the rule is done: a rule that moves the seat
/// later is not undone.
#[cfg(any())]
fn a_later_move_of_the_seat_stands() {
    let mut g = board();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_diplomat_founds_for_the_mahabodhi();
    ai.diplomat_founds_first(&g, 0);
    g.turn = LOAN_LAST_TURN + 1;
    ai.diplomat_founds_first(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Diplomacy));

    ai.retarget(VictoryTarget::Culture);
    ai.diplomat_founds_first(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Culture));

    // The same for a move made during the loan.
    g.turn = 1;
    let mut moved = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    moved.enable_diplomat_founds_for_the_mahabodhi();
    moved.diplomat_founds_first(&g, 0);
    moved.retarget(VictoryTarget::Domination);
    moved.diplomat_founds_first(&g, 0);
    assert_eq!(moved.victory_target, Some(VictoryTarget::Domination));
    moved.diplomat_founds_first(&g, 0);
    assert_eq!(moved.victory_target, Some(VictoryTarget::Domination));
}

/// Lobbies without both victories, below Deity or of two players are left
/// alone, whatever the lane.
#[cfg(any())]
fn other_lobbies_keep_the_lane() {
    for lane in [VictoryTarget::Diplomacy, VictoryTarget::Science] {
        for victories in [
            "science,culture,religious,domination,score",
            "science,culture,diplomatic,domination,score",
        ] {
            let mut g = board();
            g.victory_conditions = crate::game::VictoryConditions::parse(victories).unwrap();
            let mut ai = AdvancedAi::targeting(lane);
            ai.enable_diplomat_founds_for_the_mahabodhi();
            ai.diplomat_founds_first(&g, 0);
            assert_eq!(ai.victory_target, Some(lane), "{victories}");
            g.turn = LOAN_LAST_TURN + 1;
            ai.diplomat_founds_first(&g, 0);
            assert_eq!(ai.victory_target, Some(lane), "{victories}");
        }

        // Below Deity nothing is measured.
        let mut immortal = board();
        immortal.difficulty = "immortal".into();
        let mut ai = AdvancedAi::targeting(lane);
        ai.enable_diplomat_founds_for_the_mahabodhi();
        ai.diplomat_founds_first(&immortal, 0);
        assert_eq!(ai.victory_target, Some(lane));

        // A duel is not settled by Diplomacy.
        let mut duel = Game::new_full(2, 60, 40, 936_811, 650, 0, false);
        duel.difficulty = "deity".into();
        duel.turn = 1;
        let mut ai = AdvancedAi::targeting(lane);
        ai.enable_diplomat_founds_for_the_mahabodhi();
        ai.diplomat_founds_first(&duel, 0);
        assert_eq!(ai.victory_target, Some(lane));
    }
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

/// The seat decides on its own view of the board. A Temple in a city it has
/// never seen is not on that map; the view carries it as a wonder nobody may
/// start, and the loan ends on that.
#[cfg(any())]
fn a_temple_in_a_city_never_seen_ends_the_loan() {
    let mut g = board();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    ai.enable_diplomat_founds_for_the_mahabodhi();
    ai.diplomat_founds_first(&g.player_decision_view(0), 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Religion));

    g.turn = 70;
    let far = g
        .units
        .values()
        .find(|unit| unit.owner == 3)
        .map(|unit| unit.pos)
        .unwrap();
    let cid = g.found_city_for(3, far, None);
    g.cities
        .get_mut(&cid)
        .unwrap()
        .wonders
        .insert(crate::name!("mahabodhi_temple"), far);
    assert!(g.wonder_built(MAHABODHI_TEMPLE));

    let view = g.player_decision_view(0);
    assert!(
        view.cities.get(&cid).is_none(),
        "the seat has not seen the city"
    );
    assert!(
        !view.wonder_built(MAHABODHI_TEMPLE),
        "nor the wonder on its map"
    );
    ai.diplomat_founds_first(&view, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Diplomacy));
}
