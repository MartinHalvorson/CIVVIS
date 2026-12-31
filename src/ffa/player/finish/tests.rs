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
    // A faster researcher behind on techs and a slower one ahead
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

fn ridges() -> Game {
    let mut g = situation();
    g.turn = 30;
    g.players[0].civ = "Rome".into();
    // Two distinct cities can each place a Holy Site next to a ridge.
    for (center, plot) in [((2, 10), (3, 10)), ((2, 16), (3, 16))] {
        for pos in g.nbrs(plot) {
            if pos != center {
                g.map.tiles.get_mut(&pos).unwrap().terrain = civvis::name!("mountain");
            }
        }
    }
    g
}

#[test]
fn early_orders_wait_for_open_slots_and_stop_after_the_first_foundation() {
    use super::super::Action;
    let mut g = ridges();
    let choice = Choice {
        faith_opening: true,
        ..Default::default()
    };
    let mut v = g.player_decision_view(0);
    assert!(Choice::default().prophet_order(&v, 0, &[]).is_none());
    v.at_war.insert((0, 1));
    assert!(choice.prophet_order(&v, 0, &[]).is_none());
    v.at_war.remove(&(0, 1));
    v.turn = 56;
    assert!(choice.prophet_order(&v, 0, &[]).is_none());
    v.turn = 35;
    let tech = civvis::name!("astrology");
    let order = choice.prophet_order(&v, 0, &[]).unwrap();
    assert_eq!(order.action, Action::Research { tech });
    assert!(choice
        .prophet_order(&v, 0, std::slice::from_ref(&order))
        .is_none());
    v.apply(0, &order.action).unwrap();
    assert!(choice.prophet_order(&v, 0, &[]).is_none());
    g.players[0].techs.insert(tech);
    for city in g.player_city_ids(0) {
        g.cities.get_mut(&city).unwrap().production = 50.;
    }
    let mut v = g.player_decision_view(0);
    let order = choice.prophet_order(&v, 0, &[]).unwrap();
    assert!(matches!(order.action, Action::Produce {
        item: Item::District { district, .. }, ..
    } if district == civvis::name!("holy_site")));
    assert!(choice
        .prophet_order(&v, 0, std::slice::from_ref(&order))
        .is_none());
    v.apply(0, &order.action).unwrap();
    assert!(choice.prophet_order(&v, 0, &[]).is_none());
}

#[test]
fn an_open_prophet_race_needs_good_ground_and_a_reason_to_leave_science() {
    let mut v = ridges().player_decision_view(0);
    let mut us = EmpireReading {
        production: 38.,
        science: 10.,
        ..Default::default()
    };
    let choose = |v: &Game, us: &EmpireReading| {
        open_faith(
            v,
            0,
            &Trends::default().read(v, 0),
            &v.victory_races(0, 0),
            us,
        )
    };
    assert!(!choose(&v, &us));
    Arc::make_mut(&mut v.observed_public_empire_stats)
        .entry(1)
        .or_default()
        .techs = Some(15);
    Arc::make_mut(&mut v.observed_yield_adjustments)
        .entry(1)
        .or_default()
        .science = 30.;
    assert!(choose(&v, &us));
    us.production = 20.;
    assert!(!choose(&v, &us));
    us.production = 38.;
    v.players[2].religion = Some("buddhism".into());
    v.players[0].met.remove(&2);
    assert!(!choose(&v, &us));
    v.players[2].religion = None;
    v.players[0].met.insert(2);
    v.victory_conditions.religious = false;
    assert!(!choose(&v, &us));
    v.victory_conditions.religious = true;
    v.players[0].civ = "Kongo".into();
    for (leader, may_found) in [("LEADER_MVEMBA", false), ("LEADER_NZINGA_MBANDE", true)] {
        Arc::make_mut(&mut Arc::make_mut(&mut v.host).observed_leader_types)
            .insert(0, leader.into());
        assert_eq!(choose(&v, &us), may_found);
    }
}

#[test]
fn two_contacts_cannot_justify_specializing_even_on_good_ground() {
    let mut v = ridges().player_decision_view(0);
    Arc::make_mut(&mut v.observed_public_empire_stats)
        .entry(1)
        .or_default()
        .techs = Some(15);
    Arc::make_mut(&mut v.observed_yield_adjustments)
        .entry(1)
        .or_default()
        .science = 60.;
    for pos in [(2, 10), (2, 16), (7, 13)] {
        Arc::make_mut(&mut v.observed_tile_yield_adjustments)
            .entry(pos)
            .or_default()
            .production = 20.;
    }
    let mut ai = AdvancedAi::targeting(Science);
    let mut choice = Choice::default();
    for turn in [30, 35] {
        v.turn = turn;
        let table = Trends::default().read(&v, 0);
        assert_eq!(table.len(), 3);
        assert!(open_faith(
            &v,
            0,
            &table,
            &v.victory_races(0, 0),
            &v.empire_reading(0)
        ));
        choice.review(&v, 0, &table, &mut ai);
        assert_eq!(ai.victory_target(), Some(Science));
        assert!(choice.pending.is_none());
    }
}

#[test]
fn marginal_sites_need_faith_income_and_a_tile_to_spare() {
    let mut g = ridges();
    for plot in [(3, 10), (3, 16)] {
        let mut left = 3;
        for pos in g.nbrs(plot) {
            let tile = g.map.tiles.get_mut(&pos).unwrap();
            if tile.terrain == civvis::name!("mountain") {
                if left > 0 {
                    left -= 1;
                } else {
                    tile.terrain = civvis::name!("grassland");
                }
            }
        }
    }
    let mut v = g.player_decision_view(0);
    Arc::make_mut(&mut v.observed_public_empire_stats)
        .entry(1)
        .or_default()
        .techs = Some(15);
    Arc::make_mut(&mut v.observed_yield_adjustments)
        .entry(1)
        .or_default()
        .science = 30.;
    let table = Trends::default().read(&v, 0);
    let races = v.victory_races(0, 0);
    let choose = |v: &Game, faith| {
        open_faith(
            v,
            0,
            &table,
            &races,
            &EmpireReading {
                production: 40.,
                science: 10.,
                faith,
                ..Default::default()
            },
        )
    };
    assert!(!choose(&v, 4.));
    assert!(choose(&v, 5.));
    v.map.tiles.get_mut(&(3, 10)).unwrap().improvement = Some(civvis::name!("farm"));
    assert!(choose(&v, 5.));
    v.map.tiles.get_mut(&(3, 16)).unwrap().resource = Some(civvis::name!("wheat"));
    assert!(!choose(&v, 5.));
}

#[test]
fn a_failed_opening_can_recover_without_abandoning_a_prophet_or_a_founder() {
    for (pending, founded, enabled, opening, expected) in [
        (false, false, true, true, Science),
        (true, false, true, true, Religion),
        (false, true, true, true, Religion),
        (false, false, false, true, Religion),
        (false, false, true, false, Religion),
    ] {
        let mut v = observed();
        v.victory_conditions.science = enabled;
        v.players[0].religion = founded.then(|| "buddhism".to_string());
        v.players[0].prophet_pending = pending;
        let mut ai = AdvancedAi::targeting(Religion);
        let mut choice = Choice {
            faith_opening: opening,
            ..Default::default()
        };
        for turn in [50, 55, 60] {
            v.turn = turn;
            let table = Trends::default().read(&v, 0);
            choice.review(&v, 0, &table, &mut ai);
            assert_eq!(
                ai.victory_target(),
                Some(if turn == 60 { expected } else { Religion })
            );
        }
    }
}

#[test]
fn a_stalled_founder_can_use_faith_for_a_competitive_cultural_finish() {
    use civvis::game::GameOptions;
    let mut g = Game::new_with(GameOptions::new(4, 42, 28, 33021, 250, 0));
    g.players[0].met.extend([1, 2, 3]);
    g.players[0].religion = Some("buddhism".into());
    let mut v = g.player_decision_view(0);
    let table = Trends::default().read(&v, 0);
    let mut r = v.victory_races(0, 0);
    r.domestic_tourists = 28;
    r.rival_domestic = 25;
    let choose = |v: &Game, r: &VictoryRaces, culture| {
        fallback(
            v,
            0,
            &table,
            r,
            &EmpireReading {
                production: 160.,
                science: 55.,
                culture,
                ..Default::default()
            },
        )
    };
    v.turn = 65;
    assert_eq!(choose(&v, &r, 80.), None);
    v.turn = 70;
    assert_eq!(choose(&v, &r, 30.), None);
    assert_eq!(choose(&v, &r, 80.), Some(Culture));
    // The empire itself does not yet follow its founder.
    r.converted_civs = 1;
    assert_eq!(choose(&v, &r, 80.), None);
}

#[test]
fn invest_before_tourists_only_when_the_field_leaves_room() {
    let mut v = observed();
    v.turn = 50;
    let mut r = v.victory_races(0, 0);
    r.domestic_tourists = 7;
    r.rival_domestic = 8;
    let mut us = EmpireReading {
        production: 110.,
        science: 25.,
        culture: 22.,
        ..Default::default()
    };
    let mut field = Field {
        known: 5,
        researchers: 1,
        cultural_rivals: 1,
        top_culture: 26.,
    };
    // A deficit before the first Campuses cannot serve as the first
    // of two readings. A research recovery at 55 cancels the offer.
    let mut choice = Choice::default();
    for turn in [45, 50, 55] {
        let opening = Field {
            researchers: usize::from(turn < 55),
            ..field
        };
        let proposal = opening
            .favors_culture(turn, &r, &us)
            .then_some((Culture, false));
        assert_eq!(choice.confirm(turn, proposal), None);
    }
    assert!(field.favors_culture(v.turn, &r, &us));
    field.known = 4;
    assert!(!field.favors_culture(v.turn, &r, &us));
    field.known = 5;
    field.researchers = 0;
    assert!(!field.favors_culture(v.turn, &r, &us));
    field.researchers = 1;
    field.cultural_rivals = 2;
    assert!(!field.favors_culture(v.turn, &r, &us));
    field.cultural_rivals = 1;
    field.top_culture = 40.;
    assert!(!field.favors_culture(v.turn, &r, &us));
    field.top_culture = 26.;
    r.rival_domestic = 9;
    assert!(!field.favors_culture(v.turn, &r, &us));
    r.rival_domestic = 8;
    us.production = 80.;
    assert!(!field.favors_culture(v.turn, &r, &us));
}

#[test]
fn a_rising_domestic_bar_can_cancel_an_early_switch_and_allow_one_later() {
    let mut choice = Choice::default();
    let mut r = observed().victory_races(0, 0);
    // No contact looks like a Culture specialist. The public target
    // still moves out of reach on the second review.
    let field = Field {
        known: 6,
        researchers: 3,
        cultural_rivals: 0,
        top_culture: 68.,
    };
    for (turn, domestic, bar, science, culture) in [
        (65, 12, 11, 45., 47.),
        (70, 16, 22, 56., 55.),
        (75, 26, 29, 75., 84.),
        (80, 32, 35, 94., 102.),
    ] {
        r.domestic_tourists = domestic;
        r.rival_domestic = bar;
        let us = EmpireReading {
            production: 190.,
            science,
            culture,
            ..Default::default()
        };
        let proposal = field
            .favors_culture(turn, &r, &us)
            .then_some((Culture, false));
        assert_eq!(
            choice.confirm(turn, proposal),
            (turn == 80).then_some(Culture)
        );
    }
}

#[test]
fn a_crowded_cultural_race_needs_a_real_edge() {
    let mut r = observed().victory_races(0, 0);
    r.domestic_tourists = 16;
    r.rival_domestic = 17;
    let mut us = EmpireReading {
        production: 170.,
        science: 50.,
        culture: 54.,
        ..Default::default()
    };
    let mut field = Field {
        known: 7,
        researchers: 2,
        cultural_rivals: 3,
        top_culture: 75.,
    };
    assert!(!field.favors_culture(75, &r, &us));
    us.culture = 78.;
    assert!(field.favors_culture(75, &r, &us));
    // We can also build on a close second if several rivals are
    // outpacing our research and we have the production to invest.
    us.science = 70.;
    us.culture = 61.;
    assert!(field.favors_culture(75, &r, &us));
    field.researchers = 1;
    assert!(!field.favors_culture(75, &r, &us));
}

#[test]
fn compare_the_ribbon_only_for_contacts_with_reports() {
    let mut v = observed();
    v.turn = 50;
    let mut r = v.victory_races(0, 0);
    r.techs = 12;
    let us = EmpireReading {
        science: 25.,
        ..Default::default()
    };
    let read = |v: &Game| Field::read(v, 0, &Trends::default().read(v, 0), &r, &us);
    // Add a visible research leader and a cultural rival whose city we cannot see.
    Arc::make_mut(&mut v.observed_public_empire_stats)
        .entry(1)
        .or_default()
        .techs = Some(12);
    let reports = Arc::make_mut(&mut v.observed_yield_adjustments);
    reports.entry(1).or_default().science = 55.;
    reports.entry(2).or_default().culture = 73.;
    let field = read(&v);
    assert_eq!(field.known, 2);
    assert_eq!(field.researchers, 1);
    assert_eq!(field.cultural_rivals, 1);
    assert!(field.top_culture >= 73.);
    v.players[0].met.remove(&2);
    let field = read(&v);
    assert_eq!(field.known, 1);
    assert_eq!(field.cultural_rivals, 0);
    assert!(field.top_culture < 73.);
    Arc::make_mut(&mut v.observed_yield_adjustments).remove(&1);
    assert_eq!(read(&v).known, 0);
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
