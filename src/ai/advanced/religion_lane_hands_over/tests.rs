use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::ai::advanced::VictoryTarget;

/// Six majors, none founded, our seat on the Religion target.
fn open_race() -> (Game, AdvancedAi) {
    let g = Game::new_full(6, 60, 40, 936_411, 650, 0, false);
    let ai = AdvancedAi::targeting(VictoryTarget::Religion);
    (g, ai)
}

/// Rivals found until every slot is claimed.
fn close_the_race(g: &mut Game) {
    let slots = g.max_religions();
    for (index, rival) in (1..g.players.len()).take(slots).enumerate() {
        g.players[rival].religion = Some(format!("faith_{index}"));
    }
    assert!(
        g.religions_founded() >= slots,
        "fixture: the race is closed"
    );
}

#[test]
fn religion_lane_hands_over_is_opt_in() {
    opt_in_off_in_both_controllers("religion-lane-hands-over", |ai| ai.religion_lane_hands_over);
}

/// Every slot claimed by rivals: under the gene the seat retargets to
/// Science; off, it keeps the Religion target.
#[test]
fn a_religion_seat_that_lost_the_race_plays_science() {
    let (mut g, mut ai) = open_race();
    close_the_race(&mut g);
    assert!(AdvancedAi::religion_race_lost(&g, 0));
    ai.hand_over_a_lost_religion_lane(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Religion), "off");
    ai.enable_religion_lane_hands_over();
    ai.hand_over_a_lost_religion_lane(&g, 0);
    assert_eq!(
        ai.victory_target,
        Some(VictoryTarget::Religion),
        "the first turn's reading only starts the wait"
    );
    g.turn += 1;
    ai.hand_over_a_lost_religion_lane(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Science));
}

#[test]
fn score_is_a_last_resort_when_the_prophet_was_the_only_other_way_to_win() {
    use crate::game::VictoryConditions;

    let (mut g, mut ai) = open_race();
    ai.enable_religion_lane_hands_over();
    for (enabled, expected) in [
        ("religious", None),
        ("score", None),
        ("religious,diplomatic,score", None),
        ("religious,culture,score", Some(VictoryTarget::Culture)),
        (
            "religious,domination,score",
            Some(VictoryTarget::Domination),
        ),
        ("religious,score", Some(VictoryTarget::Score)),
    ] {
        g.victory_conditions = VictoryConditions::parse(enabled).unwrap();
        assert_eq!(
            AdvancedAi::religion_handover_lane(&g),
            expected,
            "{enabled}"
        );
    }

    close_the_race(&mut g);
    ai.hand_over_a_lost_religion_lane(&g, 0);
    ai.hand_over_a_lost_religion_lane(&g, 0);
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Religion));
    g.turn += 1;
    ai.hand_over_a_lost_religion_lane(&g, 0);
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Score));
    g.turn = g.max_turns;
    assert_eq!(AdvancedAi::religion_handover_lane(&g), None);
}

/// An open slot, our own Prophet pending, or our own religion keeps the lane.
/// So does any other target.
#[test]
fn an_open_race_keeps_the_religion_lane() {
    let (g, mut ai) = open_race();
    ai.enable_religion_lane_hands_over();
    assert!(!AdvancedAi::religion_race_lost(&g, 0), "slots open");
    ai.hand_over_a_lost_religion_lane(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Religion));

    let (mut g, mut ai) = open_race();
    ai.enable_religion_lane_hands_over();
    close_the_race(&mut g);
    g.players[0].prophet_pending = true;
    assert!(
        !AdvancedAi::religion_race_lost(&g, 0),
        "our Prophet pending"
    );

    let (mut g, _) = open_race();
    close_the_race(&mut g);
    let mut culture = AdvancedAi::targeting(VictoryTarget::Culture);
    culture.enable_religion_lane_hands_over();
    culture.hand_over_a_lost_religion_lane(&g, 0);
    assert_eq!(culture.victory_target, Some(VictoryTarget::Culture));
}

#[test]
fn native_exhaustion_hands_over_before_the_last_rival_founds() {
    let (mut g, mut ai) = open_race();
    g.players[0].live_great_person_exhausted = Some(["prophet".to_string()].into_iter().collect());
    assert!(g.religions_founded() < g.max_religions());
    assert!(AdvancedAi::religion_race_lost(&g, 0));
    ai.hand_over_a_lost_religion_lane(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Religion), "flag off");
    ai.enable_religion_lane_hands_over();
    ai.hand_over_a_lost_religion_lane(&g, 0);
    assert_eq!(
        ai.victory_target,
        Some(VictoryTarget::Religion),
        "the first turn's reading only starts the wait"
    );
    g.turn += 1;
    ai.hand_over_a_lost_religion_lane(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Science));
}

#[test]
fn missing_or_other_exhaustion_does_not_close_the_prophet_race() {
    for exhausted in [
        None,
        Some(BTreeSet::new()),
        Some(["scientist".to_string()].into_iter().collect()),
    ] {
        let (mut g, mut ai) = open_race();
        g.players[0].live_great_person_exhausted = exhausted;
        ai.enable_religion_lane_hands_over();
        assert!(!AdvancedAi::religion_race_lost(&g, 0));
        ai.hand_over_a_lost_religion_lane(&g, 0);
        assert_eq!(ai.victory_target, Some(VictoryTarget::Religion));
    }
}

#[test]
fn native_exhaustion_keeps_our_pending_prophet_or_founded_religion() {
    for founded in [false, true] {
        let (mut g, mut ai) = open_race();
        g.players[0].live_great_person_exhausted =
            Some(["prophet".to_string()].into_iter().collect());
        if founded {
            g.players[0].religion = Some("our_faith".to_string());
        } else {
            g.players[0].prophet_pending = true;
        }
        ai.enable_religion_lane_hands_over();
        assert!(!AdvancedAi::religion_race_lost(&g, 0));
        ai.hand_over_a_lost_religion_lane(&g, 0);
        assert_eq!(ai.victory_target, Some(VictoryTarget::Religion));
    }
}

/// Live t19: the race read lost for one frame as our own Prophet arrived, and
/// the Prophet was pending the next turn.
#[test]
fn a_reading_gone_by_the_next_turn_keeps_the_lane() {
    let (mut g, mut ai) = open_race();
    ai.enable_religion_lane_hands_over();
    close_the_race(&mut g);
    ai.hand_over_a_lost_religion_lane(&g, 0);
    ai.hand_over_a_lost_religion_lane(&g, 0);
    assert_eq!(
        ai.victory_target,
        Some(VictoryTarget::Religion),
        "a second frame of the same turn is not a later turn"
    );
    g.turn += 1;
    g.players[0].prophet_pending = true;
    ai.hand_over_a_lost_religion_lane(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Religion));
    assert_eq!(ai.religion_race_lost_since, None, "the wait starts over");

    // The next lost reading must wait a turn of its own.
    g.turn += 1;
    g.players[0].prophet_pending = false;
    ai.hand_over_a_lost_religion_lane(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Religion));
    g.turn += 1;
    ai.hand_over_a_lost_religion_lane(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Science));
}

#[test]
fn extinct_founded_religion_hands_over_after_two_consecutive_turns() {
    let (mut g, mut ai) = open_race();
    let cid = g.found_city_for(0, (8, 8), None);
    g.players[0].religion = Some("Hinduism".to_string());
    g.cities
        .get_mut(&cid)
        .unwrap()
        .pressure
        .insert("Buddhism".to_string(), 600.0);
    g.board_written();
    ai.enable_religion_lane_hands_over();

    ai.hand_over_a_lost_religion_lane(&g, 0);
    assert_eq!(
        ai.victory_target,
        Some(VictoryTarget::Religion),
        "first turn waits before permanent retarget"
    );
    g.turn += 1;
    ai.hand_over_a_lost_religion_lane(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Science));
}

#[test]
fn large_no_barbarians_planning_game_auto_arms_religion_handover() {
    let mut g = Game::new_full(6, 74, 46, 902_119, 250, 0, false);
    g.barb_pid = None;
    close_the_race(&mut g);

    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    ai.hand_over_a_lost_religion_lane(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Religion));
    g.turn += 1;
    ai.hand_over_a_lost_religion_lane(&g, 0);
    assert_eq!(
        ai.victory_target,
        Some(VictoryTarget::Science),
        "large No-Barbarians planning game auto-arms handover after lost Prophet race"
    );

    g.barb_pid = Some(6);
    let mut barb_ai = AdvancedAi::targeting(VictoryTarget::Religion);
    barb_ai.hand_over_a_lost_religion_lane(&g, 0);
    g.turn += 1;
    barb_ai.hand_over_a_lost_religion_lane(&g, 0);
    assert_eq!(
        barb_ai.victory_target,
        Some(VictoryTarget::Religion),
        "Barbarian boards keep opt-in gating"
    );
}

/// No Prophet comes to a game that opens in the Industrial era, so the seat has a lane it
/// can win by its second turn.
#[test]
fn a_religion_seat_of_a_late_start_plays_science() {
    let (mut g, mut ai) = open_race();
    ai.enable_religion_lane_hands_over();
    g.start_era = 3;
    assert!(!AdvancedAi::religion_race_lost(&g, 0));
    g.start_era = 4;
    ai.hand_over_a_lost_religion_lane(&g, 0);
    g.turn += 1;
    ai.hand_over_a_lost_religion_lane(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Science));
}

/// Mvemba of Kongo may never have a Great Prophet, so his seat has no race to
/// wait for. Nzinga Mbande's Kongo and everyone else have one.
#[test]
fn a_leader_who_may_have_no_prophet_hands_over_on_the_first_turn() {
    for (civ, leader, expected) in [
        ("Kongo", None, VictoryTarget::Science),
        ("Kongo", Some("LEADER_MVEMBA"), VictoryTarget::Science),
        (
            "Kongo",
            Some("LEADER_NZINGA_MBANDE"),
            VictoryTarget::Religion,
        ),
        ("Rome", None, VictoryTarget::Religion),
    ] {
        let (mut g, mut ai) = open_race();
        g.players[0].civ = civ.to_string();
        if let Some(leader) = leader {
            std::sync::Arc::make_mut(&mut g.observed_leader_types).insert(0, leader.to_string());
        }
        ai.enable_religion_lane_hands_over();
        ai.hand_over_a_lost_religion_lane(&g, 0);
        assert_eq!(ai.victory_target, Some(expected), "{civ} {leader:?}");
    }
}
