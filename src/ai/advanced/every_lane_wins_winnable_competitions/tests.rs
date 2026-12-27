use super::*;
use crate::game::Competition;
use std::collections::BTreeMap;

fn aid_fixture(target_lane: Option<VictoryTarget>, on: bool) -> (Game, AdvancedAi) {
    let mut g = Game::new_full(3, 24, 16, 366_901, 250, 0, false);
    g.units.clear();
    g.barb_camps.clear();
    g.at_war.clear();
    g.victory_conditions.diplomatic = true;
    g.found_city_for(0, (4, 4), None);
    g.found_city_for(1, (12, 6), None);
    g.found_city_for(2, (18, 10), None);
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.players[0].met.insert(2);
    g.players[2].met.insert(0);
    g.current = 0;
    g.turn = 80;
    g.players[0].gold = 60.0;
    g.players[0].gold_per_turn = 20.0;

    let mut ai = match target_lane {
        Some(lane) => AdvancedAi::targeting(lane),
        None => AdvancedAi::new(),
    };
    if on {
        ai.enable_every_lane_wins_winnable_competitions();
    }
    (g, ai)
}

fn open_aid(target: usize, ends: u32, scores: BTreeMap<usize, f64>) -> Competition {
    Competition {
        kind: "EMERGENCY_SEND_AID".into(),
        ends,
        target: Some(target),
        members: [0, 1, 2].into_iter().filter(|id| *id != target).collect(),
        scores,
    }
}

#[test]
fn off_by_default_and_legacy_and_frozen_rival_do_not_hold_or_claim() {
    let (mut g, off) = aid_fixture(Some(VictoryTarget::Diplomacy), false);
    g.aid_requests.push(open_aid(1, 84, BTreeMap::new()));
    assert_eq!(off.aid_request_gold_held(&g, 0), 0.0);
    assert!(!off.every_lane_claims_racer_competition(&g));
    assert!(!off.uses_multi_aid_request_planning());

    let legacy = AdvancedAi::legacy();
    assert_eq!(legacy.aid_request_gold_held(&g, 0), 0.0);
    assert!(!legacy.every_lane_claims_racer_competition(&g));

    let mut frozen = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    frozen.enable_every_lane_wins_winnable_competitions();
    frozen.set_rival_rules_frozen();
    assert_eq!(frozen.aid_request_gold_held(&g, 0), 0.0);
    assert!(!frozen.every_lane_claims_racer_competition(&g));
}

#[test]
fn holds_gold_for_imminent_aid_request_and_covers_negative_co2_score() {
    let (mut g, ai) = aid_fixture(Some(VictoryTarget::Score), true);

    // Outside the 6-turn reserve window: hold nothing.
    g.aid_requests.push(open_aid(1, 90, BTreeMap::new()));
    assert_eq!(ai.aid_request_gold_held(&g, 0), 0.0);

    // Within 6 turns with 0-0 scores: hold 1 + 10 = 11 Gold.
    g.aid_requests.clear();
    g.aid_requests.push(open_aid(1, 85, BTreeMap::new()));
    assert_eq!(ai.aid_request_gold_held(&g, 0), 11.0);
    assert!(ai.purchase_upkeep_floor(&g, 0, 0.0) >= 11.0);

    // Negative CO2 score (-80) against 0 rival: needs 81 + 80 = 161 gift + 10
    // reserve = 171 Gold; reachable with 100 Gold + 4*20 income.
    g.players[0].gold = 100.0;
    let mut scores = BTreeMap::new();
    scores.insert(0, -80.0);
    g.aid_requests.clear();
    g.aid_requests.push(open_aid(1, 85, scores));
    assert_eq!(ai.aid_request_gold_held(&g, 0), 171.0);

    // Once leading, release the reserve immediately.
    let mut led = BTreeMap::new();
    led.insert(0, 50.0);
    g.aid_requests.clear();
    g.aid_requests.push(open_aid(1, 85, led));
    assert_eq!(ai.aid_request_gold_held(&g, 0), 0.0);

    // At war with target: cannot gift, so hold nothing.
    g.aid_requests.clear();
    g.aid_requests.push(open_aid(1, 85, BTreeMap::new()));
    g.at_war.insert((0, 1));
    assert_eq!(ai.aid_request_gold_held(&g, 0), 0.0);
}

#[test]
fn multi_aid_request_planning_wins_second_request_when_first_is_at_war() {
    let (mut g, ai) = aid_fixture(Some(VictoryTarget::Domination), true);
    assert!(ai.uses_multi_aid_request_planning());
    // Earliest request (ends 82) is for player 1, who is at war with us.
    // Second request (ends 83) is for peaceful player 2, uncontested 0-0.
    g.at_war.insert((0, 1));
    g.aid_requests.push(open_aid(1, 82, BTreeMap::new()));
    g.aid_requests.push(open_aid(2, 83, BTreeMap::new()));

    // Legacy single-request planner stalls on the earliest at-war request.
    let mut legacy_g = g.clone();
    crate::ai::player::aid::plan_native(&mut legacy_g, 0);
    assert_eq!(
        legacy_g.aid_requests[1]
            .scores
            .get(&0)
            .copied()
            .unwrap_or(0.0),
        0.0
    );

    // Multi-request planner scores the second peaceful request cleanly.
    crate::ai::player::aid::plan_native_all(&mut g, 0);
    assert!(
        g.aid_requests[1].scores.get(&0).copied().unwrap_or(0.0) >= 1.0,
        "second peaceful Aid Request must be scored even when earliest is at war"
    );
}

#[test]
fn all_lanes_claim_racer_competitions() {
    for lane in [
        Some(VictoryTarget::Diplomacy),
        Some(VictoryTarget::Domination),
        Some(VictoryTarget::Score),
        Some(VictoryTarget::Science),
        Some(VictoryTarget::Culture),
        Some(VictoryTarget::Religion),
        None,
    ] {
        let (g, on) = aid_fixture(lane, true);
        let (_, off) = aid_fixture(lane, false);
        assert!(on.every_lane_claims_racer_competition(&g));
        assert!(!off.every_lane_claims_racer_competition(&g));
    }
}
