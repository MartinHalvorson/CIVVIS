use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use std::collections::BTreeSet;
use std::sync::Arc;

const FAITH: &str = "Orthodoxy";

fn setup_last_holdout(
    players: usize,
    target: Option<VictoryTarget>,
    with_leaning: bool,
) -> (Game, AdvancedAi, u32) {
    let mut g = Game::new_full(players, 40, 24, 581145, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
    }
    let home = g.found_city_for(0, (4, 8), None);
    g.found_city_for(0, (9, 8), None);
    g.found_city_for(0, (14, 8), None);
    for rival in 1..players {
        let pos = (22 + (rival as i32) * 3, 8 + ((rival % 2) as i32) * 6);
        g.found_city_for(rival, pos, None);
        g.record_contact(0, rival);
    }
    g.players[1].religion = Some(FAITH.into());
    let observed = Arc::make_mut(&mut g.observed_majority_religion);
    for rival in 1..players {
        observed.insert(rival, FAITH.into());
    }
    if with_leaning {
        let city = g.cities.get_mut(&home).unwrap();
        city.atheist_pressure = 0.0;
        city.pressure.insert(FAITH.into(), 100.0);
    }
    g.at_war.clear();
    g.current = 0;
    g.turn = 60;
    g.players[0].gold = 500.0;
    g.players[0].gold_per_turn = 10.0;
    let apostle = g.spawn_test_unit("apostle", 1, (6, 8));
    g.units.get_mut(&apostle).unwrap().religion = Some(FAITH.into());
    Arc::make_mut(&mut g.observed_military_power).extend([(0, 100.0), (1, 300.0)]);
    let ai = match target {
        Some(t) => AdvancedAi::targeting(t),
        None => AdvancedAi::new(),
    };
    (g, ai, apostle)
}

#[cfg(any())]
fn off_by_default_and_exact_noop() {
    opt_in_off_in_both_controllers("faith-war-at-match-point-2", |ai| {
        ai.faith_war_at_match_point_2
    });
    let (mut g, mut ai, _) = setup_last_holdout(4, Some(VictoryTarget::Science), false);
    ai.enable_faith_war_at_match_point(); // v1 without faith-war-before-the-flip-2
    assert!(!ai.faith_war_before_the_flip_opening(&mut g, 0));
    assert!(!g.is_at_war(0, 1));
    assert!(!ai.faith_war_v2_bars_pact(&g, 0, 1));
}

#[cfg(any())]
fn v2_opens_standalone_pre_flip_on_science_and_keeps_off_front() {
    let (mut g, mut ai, _) = setup_last_holdout(4, Some(VictoryTarget::Science), false);
    ai.enable_faith_war_at_match_point_2();
    assert!(
        ai.faith_war_before_the_flip_opening(&mut g, 0),
        "v2 declares without faith-war-before-the-flip-2 and before a city flips on last holdout"
    );
    assert!(g.is_at_war(0, 1));
    assert!(
        ai.no_front_rivals(&g, 0).contains(&1),
        "defensive faith war stays off campaign fronts"
    );
    assert!(ai.faith_war_keeps_the_war(&g, 0, 1));
}

#[cfg(any())]
fn v2_bars_pacts_with_imminent_religious_victor() {
    let (g, mut ai, _) = setup_last_holdout(2, Some(VictoryTarget::Culture), false);
    assert!(!ai.faith_war_v2_bars_pact(&g, 0, 1));
    ai.enable_faith_war_at_match_point_2();
    assert!(ai.faith_war_v2_bars_pact(&g, 0, 1));
    let plan = StrategicPlan {
        strategy: GrandStrategy::Culture,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: g.turn,
    };
    let deal = crate::game::DiplomaticDeal {
        id: 1,
        from: 1,
        to: 0,
        give_gold: 0.0,
        give_gpt: 0.0,
        request_gold: 0.0,
        request_gpt: 0.0,
        open_borders: false,
        friendship: true,
        peace: false,
        alliance: None,
        joint_war_target: None,
        promise: None,
        demand: false,
        trade: None,
        expires: g.turn + 5,
    };
    assert!(ai.incoming_deal_value(&g, 0, &deal, &plan) <= -1_000.0);
}

#[cfg(any())]
fn v2_hunts_and_pursues_heretics_on_non_domination_lanes() {
    let (mut g, mut ai, apostle) = setup_last_holdout(4, Some(VictoryTarget::Culture), false);
    ai.enable_faith_war_at_match_point_2();
    assert!(ai.faith_war_before_the_flip_opening(&mut g, 0));
    // Place a Horseman 4 tiles away — out of single-step condemn range if terrain
    // slows or inside pursue range; test Pass-2 pursuit first at distance 5.
    let hunter = g.spawn_test_unit("warrior", 0, (11, 8));
    let start = g.units[&hunter].pos;
    let hunters = ai.plan_heretic_hunt(&mut g, 0, &BTreeSet::new());
    assert!(hunters.contains(&hunter), "warrior should pursue apostle");
    let after = g.units[&hunter].pos;
    assert!(
        g.wdist(after, g.units[&apostle].pos) < g.wdist(start, g.units[&apostle].pos),
        "pursuer closed distance toward threatening apostle"
    );
}

#[cfg(any())]
fn v2_recruits_emergency_condemner_when_undefended_at_match_point() {
    let (mut g, mut ai, _) = setup_last_holdout(2, Some(VictoryTarget::Science), false);
    ai.enable_faith_war_at_match_point_2();
    let before_units = g.player_unit_ids(0).len();
    assert!(
        ai.buy_emergency_heretic_condemner(&mut g, 0),
        "undefended match-point seat buys a fast/cheap home condemner"
    );
    assert_eq!(g.player_unit_ids(0).len(), before_units + 1);
}

#[cfg(any())]
fn v2_holds_peace_when_veto_margin_is_safe_on_large_empire() {
    let (mut g, mut ai, _) = setup_last_holdout(4, Some(VictoryTarget::Culture), false);
    // Add 4 more cities so 7 cities total -> needed_to_flip = 4; 1 apostle (threat 2) + 0 leaning < 4.
    g.found_city_for(0, (4, 14), None);
    g.found_city_for(0, (9, 14), None);
    g.found_city_for(0, (14, 14), None);
    g.found_city_for(0, (14, 19), None);
    ai.enable_faith_war_at_match_point_2();
    assert!(
        !ai.faith_war_before_the_flip_opening(&mut g, 0),
        "large empire with safe veto margin does not break peace over a single stray apostle"
    );
}

fn local_wave(target: Option<VictoryTarget>) -> (Game, AdvancedAi, u32, u32) {
    let (mut g, mut ai, apostle) = setup_last_holdout(4, target, true);
    Arc::make_mut(&mut g.observed_majority_religion).retain(|pid, _| *pid == 1);
    let guard = g.spawn_test_unit("warrior", 0, (5, 8));
    g.units.get_mut(&apostle).unwrap().charges = 2;
    ai.enable_faith_war_at_match_point_2();
    assert_eq!(ai.religious_conversion_tally(&g, 1), (1, 4));
    assert!(ai.faith_war_v2_reading(&g, 0, 1).is_none());
    Arc::make_mut(&mut g.observed_majority_religion).insert(2, FAITH.into());
    let second = g.spawn_test_unit("missionary", 1, (7, 8));
    let unit = g.units.get_mut(&second).unwrap();
    unit.religion = Some(FAITH.into());
    unit.charges = 1;
    assert!(ai.faith_war_v2_reading(&g, 0, 1).is_none());
    (g, ai, apostle, guard)
}

#[cfg(any())]
fn every_lane_defends_a_majority_one_city_from_conversion() {
    for target in VictoryTarget::ALL.into_iter().map(Some).chain([None]) {
        let (mut g, mut ai, apostle, _) = local_wave(target);
        assert!(ai.faith_war_v2_bars_pact(&g, 0, 1), "{target:?}");
        assert!(
            ai.faith_war_before_the_flip_opening(&mut g, 0),
            "{target:?}"
        );
        assert!(g.is_at_war(0, 1));
        assert!(ai.no_front_rivals(&g, 0).contains(&1));
        ai.plan_heretic_hunt(&mut g, 0, &BTreeSet::new());
        assert!(!g.units.contains_key(&apostle), "{target:?}");
        assert!(!ai.faith_war_v2_keeps(&g, 0, 1));
    }
}

#[cfg(any())]
fn local_wave_needs_a_response_and_spares_an_existing_front() {
    let (mut g, mut ai, _, guard) = local_wave(Some(VictoryTarget::Culture));
    g.units.get_mut(&guard).unwrap().hp = 10;
    assert!(!ai.faith_war_before_the_flip_opening(&mut g, 0));
    g.units.get_mut(&guard).unwrap().hp = 100;
    g.units.get_mut(&guard).unwrap().moves_left = 0.0;
    assert!(!ai.faith_war_before_the_flip_opening(&mut g, 0));
    assert!(!g.is_at_war(0, 1));
    g.units.get_mut(&guard).unwrap().moves_left = 2.0;
    g.at_war.extend([(0, 2), (2, 0)]);
    assert!(!ai.faith_war_before_the_flip_opening(&mut g, 0));
    g.at_war.clear();
    let city = g.player_city_ids(0)[0];
    let c = g.cities.get_mut(&city).unwrap();
    c.hp = 50;
    c.last_attacked = g.turn;
    assert!(!ai.faith_war_before_the_flip_opening(&mut g, 0));
}

#[cfg(any())]
fn wave_requires_visible_charges_and_a_war_that_changes_what_we_can_do() {
    let (mut g, mut ai, apostle, _) = local_wave(None);
    g.units.get_mut(&apostle).unwrap().charges = 0;
    assert!(!ai.faith_war_v2_bars_pact(&g, 0, 1));
    assert!(!ai.faith_war_before_the_flip_opening(&mut g, 0));
    g.units.get_mut(&apostle).unwrap().charges = 1;
    g.victory_conditions.religious = false;
    assert!(!ai.faith_war_v2_bars_pact(&g, 0, 1));
    assert!(!ai.faith_war_before_the_flip_opening(&mut g, 0));
    g.victory_conditions.religious = true;
    ai.enable_world_religion_condemns_the_faith_2();
    g.active_congress_effects.push(crate::game::CongressEffect {
        resolution: "world_religion".into(),
        outcome: "B".into(),
        target: FAITH.into(),
        expires: g.turn + 5,
    });
    assert!(!ai.faith_war_v2_bars_pact(&g, 0, 1));
    assert!(!ai.faith_war_before_the_flip_opening(&mut g, 0));
    ai.plan_heretic_hunt(&mut g, 0, &BTreeSet::new());
    assert!(!g.units.contains_key(&apostle));
}

#[cfg(any())]
fn early_intervention_requires_sustained_conversions() {
    let (mut g, mut ai, _, _) = local_wave(Some(VictoryTarget::Science));
    g.found_city_for(0, (4, 14), None);
    let other = g.found_city_for(0, (9, 14), None);
    Arc::make_mut(&mut g.observed_majority_religion).remove(&2);
    assert!(!ai.faith_war_v2_bars_pact(&g, 0, 1));
    assert!(!ai.faith_war_before_the_flip_opening(&mut g, 0));
    let c = g.cities.get_mut(&other).unwrap();
    c.atheist_pressure = 0.0;
    c.pressure.insert(FAITH.into(), 100.0);
    assert!(ai.faith_war_before_the_flip_opening(&mut g, 0));
}

#[cfg(any())]
fn three_spreaders_can_take_two_more_cities_before_the_world_alarm() {
    let (mut g, mut ai, apostle, guard) = local_wave(Some(VictoryTarget::Culture));
    Arc::make_mut(&mut g.observed_majority_religion).remove(&2);
    let other = g.found_city_for(0, (4, 14), None);
    for pos in [(9, 14), (14, 14), (19, 14)] {
        g.found_city_for(0, pos, None);
    }
    let city = g.cities.get_mut(&other).unwrap();
    city.atheist_pressure = 0.0;
    city.pressure.insert(FAITH.into(), 100.0);
    assert_eq!(g.player_city_ids(0).len(), 7);
    assert!(!ai.faith_war_before_the_flip_opening(&mut g, 0));
    let third = g.spawn_test_unit("apostle", 1, (6, 9));
    let unit = g.units.get_mut(&third).unwrap();
    unit.religion = Some(FAITH.into());
    unit.charges = 3;
    assert!(ai.faith_war_before_the_flip_opening(&mut g, 0));
    // The preview verified a real condemnation without spending the move.
    assert_eq!(g.units[&guard].pos, (5, 8));
    assert!(g.units.contains_key(&apostle));
    ai.plan_heretic_hunt(&mut g, 0, &BTreeSet::new());
    assert!(!g.units.contains_key(&apostle) || !g.units.contains_key(&third));
}

#[cfg(any())]
fn an_independent_founder_defends_the_veto_until_it_is_converted() {
    let (mut g, mut ai, _, _) = local_wave(Some(VictoryTarget::Science));
    g.players[3].religion = Some("Buddhism".into());
    assert!(!ai.faith_war_v2_bars_pact(&g, 0, 1));
    assert!(!ai.faith_war_before_the_flip_opening(&mut g, 0));
    Arc::make_mut(&mut g.observed_majority_religion).insert(3, "Buddhism".into());
    assert!(!ai.faith_war_v2_bars_pact(&g, 0, 1));
    assert!(!ai.faith_war_before_the_flip_opening(&mut g, 0));
    Arc::make_mut(&mut g.observed_majority_religion).insert(3, FAITH.into());
    assert!(ai.faith_war_before_the_flip_opening(&mut g, 0));
}

#[cfg(any())]
fn a_missionary_pair_alone_does_not_trigger_a_local_war() {
    let (mut g, mut ai, apostle, _) = local_wave(Some(VictoryTarget::Culture));
    g.remove_unit(apostle);
    let another = g.spawn_test_unit("missionary", 1, (6, 8));
    let unit = g.units.get_mut(&another).unwrap();
    unit.religion = Some(FAITH.into());
    unit.charges = 3;
    assert!(!ai.faith_war_v2_bars_pact(&g, 0, 1));
    assert!(!ai.faith_war_before_the_flip_opening(&mut g, 0));
}

/// Seat 0 sits with three more of ours, one of whom plays for Religion. The
/// person has `person`'s seat; seat 1 founded the religion.
fn seat_at_our_table(g: &mut Game, ai: &mut AdvancedAi, person: usize) {
    g.human_seats = [person].into_iter().collect();
    ai.table_has_one_faith = true;
    crate::strategies::sit_at(ai, "siege:me,holy,jack").unwrap();
    assert_eq!(ai.is_our_tables_faith(g, 1), person != 1);
}

/// The local reading had no such check: in 160 simulated games of the mod it
/// opened 16 wars on the table's own crusader.
#[cfg(any())]
fn a_local_wave_of_our_own_tables_crusade_opens_no_war() {
    for (person, war) in [(3, false), (1, true)] {
        let (mut g, mut ai, _, _) = local_wave(Some(VictoryTarget::Science));
        seat_at_our_table(&mut g, &mut ai, person);
        assert_eq!(ai.faith_war_at_match_point_2_opening(&mut g, 0), war);
        assert_eq!(g.is_at_war(0, 1), war, "the person has seat {person}");
    }
}
