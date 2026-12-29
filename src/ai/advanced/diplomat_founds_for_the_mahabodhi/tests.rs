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

/// A Workshop rival at `turn` of an Online game at Deity, told its table.
fn at_the_table(g: &Game, table: &str) -> AdvancedAi {
    let me = table.split(',').find(|seat| seat.contains(":me")).unwrap();
    let (mut ai, _) = crate::strategies::planner_named(me.trim_end_matches(":me")).unwrap();
    crate::strategies::sit_at(&mut ai, table).unwrap();
    ai.choose_early_victory(g, 0);
    ai.diplomat_founds_first(g, 0);
    ai
}

/// Beside HolyRoller, SwingVote plays for Diplomacy from the first turn on and
/// leaves it the Great Prophets.
#[cfg(any())]
fn a_rival_of_ours_that_plays_for_religion_is_the_only_founder() {
    const SWING: &str = "swing+diplomat-founds-for-the-mahabodhi:me";
    let mut g = board();
    g.host_observed = std::sync::Arc::new([(0, 0)].into());
    for turn in [1, 40, LOAN_LAST_TURN + 1] {
        g.turn = turn;
        for table in ["tourist,holy,jack", "holy", "tourist,jack"] {
            // The last table deals Religion to JackOfAllTrades.
            let ai = at_the_table(&g, &format!("{table},{SWING}"));
            assert_eq!(
                ai.victory_target,
                Some(VictoryTarget::Diplomacy),
                "{table}, turn {turn}"
            );
            assert!(ai.leaves_the_prophets(&g, 0), "{table}, turn {turn}");
            assert!(!ai.diplomat_founding, "{table}, turn {turn}");
        }
        // Where none of them plays for Religion the rule is as it was.
        for table in ["tourist,siege", "moonshot", "tourist,jack:no-prophet"] {
            let ai = at_the_table(&g, &format!("{table},{SWING}"));
            let founds = turn <= LOAN_LAST_TURN;
            assert_eq!(ai.diplomat_founding, founds, "{table}, turn {turn}");
            assert!(!ai.leaves_the_prophets(&g, 0), "{table}, turn {turn}");
        }
    }
}

/// A seat that founds already gives the Religion target back once it hears of
/// one that plays for it.
#[cfg(any())]
fn a_loan_ends_when_the_table_has_a_crusader() {
    let mut g = board();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    ai.enable_diplomat_founds_for_the_mahabodhi();
    ai.diplomat_founds_first(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Religion));

    g.turn = 30;
    ai.table_has_one_faith = true;
    ai.diplomat_founds_first(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Diplomacy));
    ai.diplomat_founds_first(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Diplomacy));

    // A seat of another lane keeps it.
    let mut other = AdvancedAi::targeting(VictoryTarget::Science);
    other.enable_diplomat_founds_for_the_mahabodhi();
    other.table_has_one_faith = true;
    other.diplomat_founds_first(&g, 0);
    assert_eq!(other.victory_target, Some(VictoryTarget::Science));
}
