//! Exercise the decision separately from the estimated times, then drive
//! the planner from successive observations of a practice board.
use super::super::{races::Trends, tests::situation};
use super::*;
use std::sync::Arc;

fn route(target: VictoryTarget, turns: u32) -> Route {
    Route { target, turns }
}

#[test]
fn compare_turns_and_respect_the_visible_deadline() {
    let close = [route(Culture, 9), route(Science, 12)];
    assert_eq!(earlier(Some(Science), &close, None), None);
    assert_eq!(
        earlier(Some(Science), &close, Some(11)),
        Some((Culture, true))
    );
    assert_eq!(earlier(Some(Science), &close, Some(9)), None);
    let choices = [
        route(Religion, 18),
        route(Domination, 24),
        route(Science, 38),
    ];
    assert_eq!(
        earlier(Some(Science), &choices, None),
        Some((Religion, false))
    );
    assert_eq!(earlier(Some(Religion), &choices, None), None);
    assert_eq!(earlier(Some(Domination), &choices[1..], None), None);
}

#[test]
fn confirmation_needs_five_distinct_turns_of_consistent_evidence() {
    let mut choice = Choice::default();
    let a = Some((Religion, false));
    let b = Some((Culture, false));
    for (turn, proposal) in [
        (60, a),
        (60, a),
        (65, b),
        (70, None),
        (75, a),
        (85, a),
        (88, a),
    ] {
        assert_eq!(choice.confirm(turn, proposal), None);
    }
    assert_eq!(choice.confirm(90, a), Some(Religion));
    assert_eq!(choice.confirm(91, Some((Science, true))), Some(Science));
}

fn observed() -> Game {
    let mut v = situation().player_decision_view(0);
    v.turn = 125;
    v
}

#[test]
fn early_specialization_needs_an_advantage_long_before_the_first_tourist() {
    let mut v = observed();
    v.turn = 60;
    let table = Trends::default().read(&v, 0);
    let mut r = v.victory_races(0, 0);
    r.domestic_tourists = 9;
    r.rival_domestic = 10;
    r.techs = 14;
    let mut us = EmpireReading {
        production: 130.,
        science: 40.,
        culture: 44.,
        ..Default::default()
    };
    let pick = |v: &Game, r: &VictoryRaces, us: &EmpireReading| invest(v, 0, &table, r, us);
    assert_eq!(pick(&v, &r, &us), None);
    // A faster researcher behind us on techs and a slower one ahead
    // must not be combined into a single opponent.
    let stats = Arc::make_mut(&mut v.observed_public_empire_stats);
    stats.entry(1).or_default().techs = Some(13);
    stats.entry(2).or_default().techs = Some(17);
    Arc::make_mut(&mut v.observed_yield_adjustments)
        .entry(1)
        .or_default()
        .science = 90.;
    assert_eq!(pick(&v, &r, &us), None);
    us.culture = 55.;
    r.domestic_tourists = 13;
    assert_eq!(pick(&v, &r, &us), Some(Culture));
    r.domestic_tourists = 9;
    Arc::make_mut(&mut v.observed_public_empire_stats)
        .entry(1)
        .or_default()
        .techs = Some(15);
    assert_eq!(pick(&v, &r, &us), Some(Culture));
    us.culture = 16.;
    assert_eq!(pick(&v, &r, &us), None);
    us.faith = 50.;
    v.turn = 70;
    assert_eq!(pick(&v, &r, &us), None);
    v.players[0].prophet_pending = true;
    assert_eq!(pick(&v, &r, &us), Some(Religion));
    v.victory_conditions.religious = false;
    assert_eq!(pick(&v, &r, &us), None);
}

#[test]
fn a_large_army_without_a_captured_capital_is_not_a_finish() {
    let mut g = situation();
    for pos in [(3, 10), (4, 11), (8, 12)] {
        g.spawn_unit("warrior", 0, pos);
    }
    assert!(!options(&g).contains(&Domination));
    let id = g.city_at((14, 11)).unwrap();
    g.cities.get_mut(&id).unwrap().owner = 0;
    assert!(options(&g).contains(&Domination));
    // The last capital is unknown on this observation.
    let last = g.city_at((32, 18)).unwrap();
    g.cities.remove(&last);
    assert!(!options(&g).contains(&Domination));
}

fn options(v: &Game) -> Vec<VictoryTarget> {
    let table = Trends::default().read(v, 0);
    routes(
        v,
        0,
        &table[&0],
        v.turn_limit().map(|t| t - v.turn),
        &v.victory_races(0, 0),
    )
    .iter()
    .map(|r| r.target)
    .collect()
}

#[test]
fn congress_needs_points_and_time_and_cannot_displace_a_counterattack() {
    let mut v = observed();
    v.players[0].dvp = 6;
    assert!(!options(&v).contains(&Diplomacy));
    v.players[0].dvp = 18;
    assert!(options(&v).contains(&Diplomacy));
    let mut ai = AdvancedAi::targeting(Science);
    let mut choice = Choice::default();
    for turn in [125, 130] {
        v.turn = turn;
        choice.review(&v, 0, &Trends::default().read(&v, 0), &mut ai);
    }
    assert_eq!(ai.victory_target(), Some(Diplomacy));
    ai.retarget_against(Domination, 2);
    for turn in [135, 140] {
        v.turn = turn;
        choice.review(&v, 0, &Trends::default().read(&v, 0), &mut ai);
    }
    assert_eq!(ai.forced_target_player(), Some(2));
    assert_eq!(ai.victory_target(), Some(Domination));
    v.victory_conditions.diplomatic = false;
    assert!(!options(&v).contains(&Diplomacy));
    v.victory_conditions.diplomatic = true;
    v.turn = v.max_turns - 3;
    assert!(!options(&v).contains(&Diplomacy));
}

#[test]
fn hold_a_score_lead_only_at_the_end_against_a_known_field() {
    let mut v = observed();
    Arc::make_mut(&mut v.observed_score).extend([(0, 501), (1, 430), (2, 500)]);
    assert!(!options(&v).contains(&Score));
    v.turn = v.max_turns - 6;
    assert!(options(&v).contains(&Score));
    Arc::make_mut(&mut v.observed_score).insert(1, 530);
    assert!(!options(&v).contains(&Score));
    v.players[0].met.remove(&1);
    assert!(!options(&v).contains(&Score));
}

#[test]
fn growing_visitors_need_to_gain_on_the_defender_and_can_lose_the_race_to_a_flight() {
    let mut v = observed();
    let mut trends = Trends::default();
    let mut choice = Choice::default();
    let mut ai = AdvancedAi::targeting(Science);
    Arc::make_mut(&mut v.observed_tourism_per_turn).insert(0, 3000.);
    // The strongest domestic pool grows even when its owner is unmet.
    v.players[0].met.remove(&2);
    for (turn, visitors, bar) in [(125, 30, 50), (130, 40, 61), (135, 60, 64)] {
        v.turn = turn;
        let stats = Arc::make_mut(&mut v.observed_public_empire_stats)
            .entry(0)
            .or_default();
        stats.foreign_tourists = Some(visitors);
        stats.culture_tourists_required = Some(bar);
        let table = trends.read(&v, 0);
        choice.review(&v, 0, &table, &mut ai);
        assert_eq!(
            ai.victory_target(),
            Some(if turn == 135 { Culture } else { Science })
        );
    }
    v.turn += 1;
    let mut table = trends.read(&v, 0);
    let ours = table.get_mut(&0).unwrap();
    ours.flight_turns = Some(3);
    ours.visitor_turns = None;
    ours.soon = true;
    choice.review(&v, 0, &table, &mut ai);
    assert_eq!(ai.victory_target(), Some(Science));
}

#[test]
fn a_religious_finish_needs_real_majorities_and_a_way_to_reach_the_rest() {
    let mut g = situation();
    g.turn = 100;
    g.players[0].religion = Some("buddhism".into());
    for city in g.cities.values_mut().filter(|c| c.owner != 2) {
        city.pressure.insert("buddhism".into(), 10_000.);
    }
    assert!(!options(&g).contains(&Religion));
    let u = g.spawn_unit("missionary", 0, (3, 10));
    let unit = g.units.get_mut(&u).unwrap();
    unit.charges = 3;
    unit.religion = Some("buddhism".into());
    assert!(options(&g).contains(&Religion));
    g.players[0].met.remove(&2);
    assert!(!options(&g).contains(&Religion));
}
