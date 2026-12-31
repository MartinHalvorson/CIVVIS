use super::*;
use crate::ai::advanced::VictoryTarget;

fn fixture() -> (Game, AdvancedAi, StrategicPlan, u32, Vec<u32>) {
    let seed = crate::rng::fixture_seed("AIRCITYASSAULT", 377301);
    let mut g = Game::new_full(2, 40, 24, seed, 500, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
    }
    g.found_city_for(0, (10, 10), None);
    let target = g.found_city_for(1, (20, 10), None);
    g.current = 0;
    g.at_war.insert((0, 1));
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    g.players[0]
        .strategic_resources
        .insert(crate::name!("aluminum"), 40.0);
    let cavalry = g.spawn_test_unit("cavalry", 0, (16, 10));
    let bombers = (0..2)
        .map(|_| g.spawn_test_unit("bomber", 0, (10, 10)))
        .collect();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(target),
        threatened_city: None,
        desired_cities: 2,
        assessed_turn: 1,
    };
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.air_surge_2 = true;
    (g, ai, plan, cavalry, bombers)
}

fn native_stalled_foothold() -> (Game, AdvancedAi, StrategicPlan, u32) {
    let (mut g, mut ai, plan, cavalry, wing) = fixture();
    let cid = plan.target_city.unwrap();
    let target = g.cities[&cid].pos;
    let city = g.cities.get_mut(&cid).unwrap();
    city.hp = 1;
    city.wall_hp = 0;
    g.remove_unit(cavalry);
    let cavalry = g.spawn_test_unit("cavalry", 0, (14, 10));
    g.units.get_mut(&cavalry).unwrap().moves_left = 1.0;
    // A longer route exists around the crest but no next step this frame
    // reduces the distance. A civilian spots the city, and cannot take it.
    g.map.tiles.get_mut(&(15, 10)).unwrap().terrain = crate::name!("mountain");
    g.spawn_test_unit("builder", 0, (21, 10));
    // Use a stationary battery: a mobile Archer can follow the cavalry's
    // remaining moves, so it may price both the origin and the exit alike.
    let battery = g.found_city_for(1, (12, 10), None);
    g.cities.get_mut(&battery).unwrap().wall_hp = 50;
    for bomber in wing {
        let unit = g.units.get_mut(&bomber).unwrap();
        unit.moves_left = 0.0;
        unit.attacks_left = 0;
        unit.acted = true;
    }
    ai.air_surge_2 = true;
    ai.observe_air_assault_frame(BTreeSet::from([target]), 0);
    (g, ai, plan, cavalry)
}

#[test]
fn a_spent_native_wing_keeps_a_safe_route_to_the_observed_breach() {
    let (mut g, mut ai, plan, cavalry) = native_stalled_foothold();
    let cid = plan.target_city.unwrap();
    let target = g.cities[&cid].pos;
    let origin = g.units[&cavalry].pos;
    assert!(g.player_can_see(0, target));
    assert!(g.route_distance(cavalry, target, 1).is_some());
    assert!(ai
        .air_assault_advance(&mut g.clone(), 0, cavalry, target, false)
        .is_none());
    assert!(
        ai.air_assault_withdraw(&mut g.clone(), 0, cavalry)
            .is_some(),
        "the old fallback can spend the last move retreating from a nonzero but safe threat"
    );

    let before = g.log.len();
    assert_eq!(
        ai.plan_air_city_assault(&mut g, 0, &plan),
        BTreeSet::from([cavalry])
    );
    assert_eq!(g.units[&cavalry].pos, origin);
    assert_eq!(g.log.len(), before);
    assert!(
        ai.planned_air_city_assault().is_none(),
        "a hold is not a spotting or strike frame"
    );
}

#[test]
fn a_native_breach_foothold_is_not_held_when_stale_unbreached_or_unsafe() {
    let (g, ai, plan, cavalry) = native_stalled_foothold();
    let cid = plan.target_city.unwrap();
    let target = g.cities[&cid].pos;
    assert!(ai.native_breach_foothold(&g, 0, cavalry, cid).is_some());
    let mut blind = ai.clone();
    blind.observe_air_assault_frame(BTreeSet::new(), 0);
    assert!(blind.native_breach_foothold(&g, 0, cavalry, cid).is_none());
    let mut walled = g.clone();
    walled.cities.get_mut(&cid).unwrap().wall_hp = 10;
    assert!(ai
        .native_breach_foothold(&walled, 0, cavalry, cid)
        .is_none());
    let mut recovered = g.clone();
    recovered.cities.get_mut(&cid).unwrap().hp = 21;
    assert!(ai
        .native_breach_foothold(&recovered, 0, cavalry, cid)
        .is_none());
    let mut dangerous = g.clone();
    dangerous.spawn_test_unit("giant_death_robot", 1, (13, 10));
    assert!(ai.air_assault_danger(&dangerous, 0, g.units[&cavalry].pos, cavalry) >= 50.0);
    assert!(ai
        .native_breach_foothold(&dangerous, 0, cavalry, cid)
        .is_none());
    let mut simulator_only = ai.clone();
    simulator_only.air_assault_observation = None;
    assert!(simulator_only
        .native_breach_foothold(&g, 0, cavalry, cid)
        .is_none());
    assert_eq!(g.cities[&cid].pos, target);
}

fn opening_delivery_fixture() -> (Game, AdvancedAi, StrategicPlan, u32, u32, Vec<u32>) {
    use crate::ai::advanced::air_surge::{AirSurge, AirSurgePhase};

    let (mut g, mut ai, mut plan, escort, mut wing) = fixture();
    let objective = plan.target_city.unwrap();
    let target = g.cities[&objective].pos;
    let city = g.cities.get_mut(&objective).unwrap();
    city.wall_hp = 400;
    city.hp = 200;
    std::sync::Arc::make_mut(&mut std::sync::Arc::make_mut(&mut g.host).observed_city_max_wall_hp)
        .insert(objective, 400);
    g.turn = 151;
    let rear = g.found_city_for(1, (26, 10), None);
    plan.strategy = GrandStrategy::Recovery;
    plan.target_city = Some(rear);
    plan.threatened_city = Some(g.player_city_ids(0)[0]);
    for _ in 0..2 {
        wing.push(g.spawn_test_unit("bomber", 0, (10, 10)));
    }
    ai.air_surge_2 = true;
    ai.air_surge_plan = Some(AirSurge {
        target_player: 1,
        objective_city: objective,
        objective_pos: target,
        body_unit: crate::name!("cavalry"),
        body_is_cavalry: true,
        opened_at_war: false,
        phase: AirSurgePhase::Exploit,
        appointed_turn: 90,
        tech_turn: Some(135),
        declared_turn: Some(150),
        last_reviewed_turn: 150,
        recovery_assessments: 0,
    });
    (g, ai, plan, objective, escort, wing)
}

#[test]
fn declared_wing_waits_for_sight_then_hits_its_own_walls_during_recovery() {
    let (mut g, mut ai, plan, objective, escort, wing) = opening_delivery_fixture();
    let target = g.cities[&objective].pos;
    assert!(!g.player_can_see(0, target));
    let mut stock = ai.clone();
    stock.air_surge_plan = None;
    ai.observe_air_assault_frame(BTreeSet::new(), 2);
    // The native mirror adds exact blocked pairs for every fogged air target.
    // A hold must survive these entries without ever issuing a blind strike.
    std::sync::Arc::make_mut(&mut g.blocked_strikes).extend(wing.iter().map(|uid| (*uid, target)));
    let at = g.log.len();
    let waiting = ai.plan_air_city_assault(&mut g, 0, &plan);
    assert_eq!(waiting, BTreeSet::from([wing[0], wing[1]]));
    assert_eq!(g.log.len(), at, "waiting does not issue an order");
    assert!(wing.iter().all(|uid| g.units[uid].attacks_left > 0));
    assert!(
        !waiting.contains(&escort),
        "the ground escort still acts normally"
    );

    g.apply(
        0,
        &Action::MoveTo {
            unit: escort,
            to: (18, 10),
        },
    )
    .unwrap();
    assert!(g.player_can_see(0, target));
    // Sight clears fog-derived blocks, but a separate host refusal remains.
    let actual_refusal = (wing[1], target);
    std::sync::Arc::make_mut(&mut g.blocked_strikes).retain(|pair| *pair == actual_refusal);
    let mut unchanged = g.clone();
    stock.observe_air_assault_frame(BTreeSet::from([target]), 1);
    assert!(stock
        .plan_air_city_assault(&mut unchanged, 0, &plan)
        .is_empty());
    ai.observe_air_assault_frame(BTreeSet::from([target]), 1);
    let flying = ai.plan_air_city_assault(&mut g, 0, &plan);
    assert_eq!(flying, BTreeSet::from([wing[0]]));
    assert!(g.cities[&objective].wall_hp < unchanged.cities[&objective].wall_hp);
    assert!(wing[1..].iter().all(|uid| g.units[uid].attacks_left > 0));
    assert_eq!(g.units[&escort].pos, (18, 10));
    assert!(ai.plan_air_city_assault(&mut g, 0, &plan).is_empty());
}

#[test]
fn opening_delivery_stands_down_at_peace_without_followup_or_on_the_last_blind_frame() {
    for case in ["peace", "no_followup", "expired", "last_blind_frame"] {
        let (mut g, mut ai, plan, _, escort, _) = opening_delivery_fixture();
        let left = match case {
            "peace" => {
                g.at_war.clear();
                2
            }
            "no_followup" => {
                g.remove_unit(escort);
                2
            }
            "expired" => {
                g.turn = 153;
                2
            }
            "last_blind_frame" => 0,
            _ => unreachable!(),
        };
        ai.observe_air_assault_frame(BTreeSet::new(), left);
        assert!(
            ai.plan_air_city_assault(&mut g, 0, &plan).is_empty(),
            "{case}"
        );
    }
}

#[test]
fn opening_delivery_leaves_a_legal_defensive_strike_to_the_ordinary_wing() {
    let (mut g, mut ai, plan, _, _, wing) = opening_delivery_fixture();
    let enemy = g.spawn_test_unit("artillery", 1, (12, 10));
    g.units.get_mut(&enemy).unwrap().hp = 20;
    let target = g.units[&enemy].pos;
    ai.observe_air_assault_frame(BTreeSet::new(), 2);
    assert!(
        matches!(ai.advanced_air_action(&g, 0, wing[0], &plan), Some(Action::AirStrike { target: pos, .. }) if pos == target),
        "fixture presents the bombing mission that can relieve the home approach"
    );
    assert!(ai.plan_air_city_assault(&mut g, 0, &plan).is_empty());
    let action = ai.advanced_air_action(&g, 0, wing[0], &plan).unwrap();
    assert!(
        g.apply(0, &action).is_ok(),
        "the actual defensive sortie remains legal"
    );
}

#[test]
fn cavalry_reveals_a_city_before_the_bombers_and_keeps_an_exit() {
    let (mut g, mut ai, plan, cavalry, _) = fixture();
    let target = g.cities[&plan.target_city.unwrap()].pos;
    assert!(
        !g.player_can_see(0, target),
        "remembered city starts outside sight"
    );
    let city = g.cities.get_mut(&plan.target_city.unwrap()).unwrap();
    city.wall_hp = 400;
    city.hp = 200;
    std::sync::Arc::make_mut(&mut std::sync::Arc::make_mut(&mut g.host).observed_city_max_wall_hp)
        .insert(city.id, 400);
    // Give the city enough observed strength that two sorties cannot capture it.
    std::sync::Arc::make_mut(&mut std::sync::Arc::make_mut(&mut g.host).observed_city_strength)
        .insert(city.id, 100.0);
    let before = g.log.len();
    let reserved = ai.plan_air_city_assault(&mut g, 0, &plan);
    assert!(reserved.contains(&cavalry));
    let report = ai.planned_air_city_assault().unwrap();
    assert!(report.moved_to_spot);
    assert_eq!(report.aircraft.len(), 2);
    assert_eq!(
        g.units[&cavalry].pos,
        (16, 10),
        "return before the enemy turn"
    );
    let actions: Vec<_> = g
        .log
        .iter()
        .skip(before)
        .map(|(_, action)| action)
        .collect();
    let first_bomb = actions
        .iter()
        .position(|a| matches!(a, Action::AirStrike { .. }))
        .unwrap();
    let last_bomb = actions
        .iter()
        .rposition(|a| matches!(a, Action::AirStrike { .. }))
        .unwrap();
    assert!(first_bomb > 0);
    assert!(last_bomb + 1 < actions.len(), "retreat follows the volley");
    assert!(g.cities[&plan.target_city.unwrap()].wall_hp < 400);
}

#[test]
fn a_weakened_city_is_captured_after_the_sorties() {
    let (mut g, mut ai, plan, cavalry, _) = fixture();
    let cid = plan.target_city.unwrap();
    g.cities.get_mut(&cid).unwrap().hp = 30;
    let reserved = ai.plan_air_city_assault(&mut g, 0, &plan);
    assert!(reserved.contains(&cavalry));
    assert_eq!(g.cities[&cid].owner, 0);
    assert_eq!(g.units[&cavalry].pos, (20, 10));
    assert!(
        g.legal_city_disposition_actions(0).is_empty(),
        "the prepass must not block the remaining army behind a capture prompt"
    );
    assert!(!ai.planned_air_city_assault().unwrap().aircraft.is_empty());
}

#[test]
fn observed_frame_budget_must_cover_both_spotting_and_bombardment() {
    for left in [0, 1, 2] {
        let (mut g, mut ai, plan, _, _) = fixture();
        ai.observe_air_assault_frame(BTreeSet::new(), left);
        let reserved = ai.plan_air_city_assault(&mut g, 0, &plan);
        assert_eq!(!reserved.is_empty(), left == 2, "frames left: {left}");
    }
}

#[test]
fn spent_bombers_allow_capture_from_the_next_observed_board() {
    let (mut g, mut ai, plan, cavalry, bombers) = fixture();
    g.relocate(cavalry, (18, 10));
    let cid = plan.target_city.unwrap();
    g.cities.get_mut(&cid).unwrap().hp = 1;
    for uid in bombers {
        g.units.get_mut(&uid).unwrap().moves_left = 0.0;
    }
    ai.observe_air_assault_frame(BTreeSet::from([(20, 10)]), 0);
    assert!(ai
        .plan_air_city_assault(&mut g, 0, &plan)
        .contains(&cavalry));
    assert_eq!(g.cities[&cid].owner, 0);
    assert!(ai.planned_air_city_assault().unwrap().aircraft.is_empty());
}

#[test]
fn observed_breach_is_claimed_even_after_the_plan_switches_to_another_city() {
    let (mut g, mut ai, plan, cavalry, bombers) = fixture();
    let next = plan.target_city.unwrap();
    let breached = g.found_city_for(1, (26, 10), None);
    g.relocate(cavalry, (24, 10));
    g.cities.get_mut(&breached).unwrap().hp = 0;
    for uid in bombers {
        g.units.get_mut(&uid).unwrap().moves_left = 0.0;
    }
    ai.observe_air_assault_frame(BTreeSet::from([(26, 10)]), 0);

    let before = g.log.len();
    let reserved = ai.plan_air_city_assault(&mut g, 0, &plan);
    assert!(reserved.contains(&cavalry));
    assert_eq!(g.cities[&breached].owner, 0);
    assert_eq!(g.cities[&next].owner, 1);
    assert!(g.log.iter().skip(before).any(|(_, action)| {
        matches!(action, Action::Attack { unit, target } if *unit == cavalry && *target == (26, 10))
    }));
    assert!(ai.planned_air_city_assault().unwrap().aircraft.is_empty());
}

#[test]
fn an_unused_bomber_does_not_delay_capture_of_an_already_breached_city() {
    let (mut g, mut ai, plan, cavalry, _) = fixture();
    g.relocate(cavalry, (18, 10));
    let cid = plan.target_city.unwrap();
    g.cities.get_mut(&cid).unwrap().hp = 1;
    ai.observe_air_assault_frame(BTreeSet::from([(20, 10)]), 0);
    assert!(ai
        .plan_air_city_assault(&mut g, 0, &plan)
        .contains(&cavalry));
    assert_eq!(g.cities[&cid].owner, 0);
    assert!(ai.planned_air_city_assault().unwrap().aircraft.is_empty());
}

#[test]
fn an_observed_failed_breach_makes_the_cavalry_withdraw() {
    let (mut g, mut ai, plan, cavalry, bombers) = fixture();
    g.relocate(cavalry, (18, 10));
    let cid = plan.target_city.unwrap();
    g.cities.get_mut(&cid).unwrap().wall_hp = 400;
    std::sync::Arc::make_mut(&mut std::sync::Arc::make_mut(&mut g.host).observed_city_max_wall_hp)
        .insert(cid, 400);
    std::sync::Arc::make_mut(&mut std::sync::Arc::make_mut(&mut g.host).observed_city_strength)
        .insert(cid, 100.0);
    std::sync::Arc::make_mut(&mut g.observed_city_ranged_strength).insert(cid, 100.0);
    for uid in bombers {
        g.units.get_mut(&uid).unwrap().moves_left = 0.0;
    }
    ai.observe_air_assault_frame(BTreeSet::from([(20, 10)]), 0);
    assert!(ai
        .plan_air_city_assault(&mut g, 0, &plan)
        .contains(&cavalry));
    assert_eq!(g.cities[&cid].owner, 1);
    assert!(g.wdist(g.units[&cavalry].pos, (20, 10)) > 2);
    assert!(ai.planned_air_city_assault().unwrap().aircraft.is_empty());
}

#[test]
fn refused_sorties_do_not_prevent_the_observed_cavalry_retreat() {
    let (mut g, mut ai, plan, cavalry, bombers) = fixture();
    g.relocate(cavalry, (18, 10));
    let cid = plan.target_city.unwrap();
    g.cities.get_mut(&cid).unwrap().wall_hp = 400;
    std::sync::Arc::make_mut(&mut std::sync::Arc::make_mut(&mut g.host).observed_city_max_wall_hp)
        .insert(cid, 400);
    std::sync::Arc::make_mut(&mut std::sync::Arc::make_mut(&mut g.host).observed_city_strength)
        .insert(cid, 100.0);
    std::sync::Arc::make_mut(&mut g.observed_city_ranged_strength).insert(cid, 100.0);
    for uid in bombers {
        std::sync::Arc::make_mut(&mut g.blocked_strikes).insert((uid, (20, 10)));
    }
    ai.observe_air_assault_frame(BTreeSet::from([(20, 10)]), 0);
    assert!(ai
        .plan_air_city_assault(&mut g, 0, &plan)
        .contains(&cavalry));
    assert_eq!(g.cities[&cid].owner, 1);
    assert!(g.wdist(g.units[&cavalry].pos, (20, 10)) > 2);
    assert!(ai.planned_air_city_assault().unwrap().aircraft.is_empty());
}

#[test]
fn the_ordinary_unit_loop_does_not_spend_the_reserved_spotter_again() {
    let (mut g, mut ai, plan, cavalry, _) = fixture();
    let cid = plan.target_city.unwrap();
    g.cities.get_mut(&cid).unwrap().wall_hp = 400;
    std::sync::Arc::make_mut(&mut std::sync::Arc::make_mut(&mut g.host).observed_city_max_wall_hp)
        .insert(cid, 400);
    std::sync::Arc::make_mut(&mut std::sync::Arc::make_mut(&mut g.host).observed_city_strength)
        .insert(cid, 100.0);
    ai.advanced_units(&mut g, 0, &plan);
    assert!(ai.planned_air_city_assault().is_some());
    assert_eq!(g.units[&cavalry].pos, (16, 10));
}

/// Every ranged City Center strike floors health at one, so a bombed city
/// is never at zero. Live King 20260930T211803Z: Edirne sat at
/// `walls 0/400, city 1/200` for four turns with a Tank six tiles out.
#[test]
fn a_bombed_breach_at_one_health_is_finished_by_any_melee_body() {
    let (mut g, mut ai, plan, cavalry, bombers) = fixture();
    g.remove_unit(cavalry);
    let breached = g.found_city_for(1, (26, 10), None);
    {
        let city = g.cities.get_mut(&breached).unwrap();
        city.hp = 1;
        city.wall_hp = 0;
    }
    let infantry = g.spawn_test_unit("infantry", 0, (25, 10));
    for uid in bombers {
        g.units.get_mut(&uid).unwrap().moves_left = 0.0;
    }
    ai.observe_air_assault_frame(BTreeSet::from([(26, 10)]), 0);
    let reserved = ai.plan_air_city_assault(&mut g, 0, &plan);
    assert!(reserved.contains(&infantry));
    assert_eq!(g.cities[&breached].owner, 0);
    assert_eq!(
        ai.planned_air_city_assault().unwrap().cavalry,
        Some(infantry)
    );
}

/// A city's melee defence follows its owner's best unit, so the nearest
/// body is not necessarily one that survives the blow.
#[test]
fn the_strongest_body_in_reach_finishes_the_breach() {
    let (mut g, mut ai, plan, cavalry, bombers) = fixture();
    g.remove_unit(cavalry);
    let breached = g.found_city_for(1, (26, 10), None);
    {
        let city = g.cities.get_mut(&breached).unwrap();
        city.hp = 1;
        city.wall_hp = 0;
    }
    std::sync::Arc::make_mut(&mut std::sync::Arc::make_mut(&mut g.host).observed_city_strength)
        .insert(breached, 90.0);
    let weak = g.spawn_test_unit("horseman", 0, (25, 10));
    g.units.get_mut(&weak).unwrap().hp = 35;
    let tank = g.spawn_test_unit("tank", 0, (23, 10));
    for uid in bombers {
        g.units.get_mut(&uid).unwrap().moves_left = 0.0;
    }
    ai.observe_air_assault_frame(BTreeSet::from([(26, 10)]), 0);
    let reserved = ai.plan_air_city_assault(&mut g, 0, &plan);
    assert_eq!(g.cities[&breached].owner, 0);
    assert!(reserved.contains(&tank));
    assert!(!reserved.contains(&weak), "the unused body keeps its turn");
    assert_eq!(g.units[&tank].pos, (26, 10));
}

#[test]
fn a_breach_nobody_can_finish_draws_the_nearest_body_in() {
    let (mut g, mut ai, plan, cavalry, bombers) = fixture();
    g.remove_unit(cavalry);
    let breached = g.found_city_for(1, (30, 10), None);
    {
        let city = g.cities.get_mut(&breached).unwrap();
        city.hp = 1;
        city.wall_hp = 0;
    }
    let infantry = g.spawn_test_unit("infantry", 0, (25, 10));
    for uid in bombers {
        g.units.get_mut(&uid).unwrap().moves_left = 0.0;
    }
    ai.observe_air_assault_frame(BTreeSet::from([(30, 10)]), 0);
    let reserved = ai.plan_air_city_assault(&mut g, 0, &plan);
    assert_eq!(
        g.cities[&breached].owner, 1,
        "two moves cannot reach it this turn"
    );
    assert!(reserved.contains(&infantry));
    assert!(
        g.wdist(g.units[&infantry].pos, (30, 10)) < 5,
        "it closes in"
    );
}

/// Live King 20260930T211803Z turn 184, frame 0: no cavalry in reach, so the
/// maneuver flew nothing and the unit loop spent the wing on field units. A
/// visible city's walls fall to the wing alone.
#[test]
fn the_wing_bombs_a_visible_city_with_no_cavalry_in_reach() {
    let (mut g, mut ai, plan, cavalry, bombers) = fixture();
    ai.disable_air_surge_2();
    g.remove_unit(cavalry);
    // A picket that sees the city but is no cavalry the maneuver could use.
    let picket = g.spawn_test_unit("infantry", 0, (18, 10));
    assert!(g.player_can_see(0, (20, 10)));
    ai.enable_air_surge_2();
    let cid = plan.target_city.unwrap();
    g.cities.get_mut(&cid).unwrap().wall_hp = 400;
    std::sync::Arc::make_mut(&mut std::sync::Arc::make_mut(&mut g.host).observed_city_max_wall_hp)
        .insert(cid, 400);
    // A garrisoned city: a blow on an empty one runs to 200 as the host's
    // does (#8222), and two Bombers would bring its walls down for the
    // picket to walk in. Here the wing leaves the walls standing.
    g.spawn_test_unit("infantry", 1, (20, 10));
    ai.observe_air_assault_frame(BTreeSet::from([(20, 10)]), 2);
    let reserved = ai.plan_air_city_assault(&mut g, 0, &plan);
    for uid in &bombers {
        assert!(
            reserved.contains(uid),
            "the wing is spent on the city: reserved {reserved:?}, report {:?}, bombers {:?}",
            ai.planned_air_city_assault(),
            bombers
                .iter()
                .map(|b| (
                    g.units[b].pos,
                    g.units[b].moves_left,
                    g.units[b].acted,
                    g.units[b].hp
                ))
                .collect::<Vec<_>>()
        );
    }
    assert!(g.cities[&cid].wall_hp < 400);
    let report = ai.planned_air_city_assault().unwrap();
    assert_eq!(report.cavalry, None, "walls still stand; nobody walks in");
    assert_eq!(report.aircraft.len(), bombers.len());
    assert!(!reserved.contains(&picket));

    // Version one keeps its cavalry-led maneuver only.
    let (mut g, mut ai, plan, cavalry, _) = fixture();
    ai.disable_air_surge_2();
    g.remove_unit(cavalry);
    g.spawn_test_unit("infantry", 0, (18, 10));
    ai.observe_air_assault_frame(BTreeSet::from([(20, 10)]), 2);
    assert!(ai.plan_air_city_assault(&mut g, 0, &plan).is_empty());

    // An unseen city still waits for a spotter.
    let (mut g, mut ai, plan, cavalry, _) = fixture();
    ai.disable_air_surge_2();
    g.remove_unit(cavalry);
    ai.enable_air_surge_2();
    ai.observe_air_assault_frame(BTreeSet::new(), 2);
    assert!(ai.plan_air_city_assault(&mut g, 0, &plan).is_empty());
}

/// Live King 2026-10-03T131343Z bombed Sheffield to one health with no taker
/// within a march, and it healed. With no land melee body within two turns
/// of the city, the cavalry-free volley is not flown.
#[test]
fn the_wing_holds_its_volley_when_nobody_can_walk_in() {
    let (mut g, mut ai, plan, cavalry, bombers) = fixture();
    g.remove_unit(cavalry);
    ai.enable_air_surge_2();
    let cid = plan.target_city.unwrap();
    g.cities.get_mut(&cid).unwrap().wall_hp = 400;
    std::sync::Arc::make_mut(&mut std::sync::Arc::make_mut(&mut g.host).observed_city_max_wall_hp)
        .insert(cid, 400);
    // A melee body far from the city: it cannot follow the breach in.
    let far = g.spawn_test_unit("infantry", 0, (6, 10));
    assert!(g.wdist(g.units[&far].pos, (20, 10)) > AIR_ASSAULT_FOLLOWUP_REACH);
    ai.observe_air_assault_frame(BTreeSet::from([(20, 10)]), 2);
    let reserved = ai.plan_air_city_assault(&mut g, 0, &plan);
    for uid in &bombers {
        assert!(
            !reserved.contains(uid),
            "the wing stays free for other work"
        );
    }
    assert_eq!(g.cities[&cid].wall_hp, 400, "no sortie on the city");
}

/// Live King 20260930T211803Z, Edirne at one health turns 188-191: the
/// approach was held by the Ottoman army, not merely far. The wing strikes
/// the defenders on the ring before the capture is tried again.
#[test]
fn the_wing_clears_a_guarded_breach_before_the_capture() {
    let (mut g, mut ai, plan, cavalry, bombers) = fixture();
    g.remove_unit(cavalry);
    ai.enable_air_surge_2();
    let cid = plan.target_city.unwrap();
    {
        let city = g.cities.get_mut(&cid).unwrap();
        city.hp = 1;
        city.wall_hp = 0;
    }
    let ring: Vec<Pos> = g.nbrs((20, 10)).into_iter().collect();
    let defenders: Vec<u32> = ring
        .iter()
        .map(|pos| g.spawn_test_unit("infantry", 1, *pos))
        .collect();
    g.spawn_test_unit("tank", 0, (16, 10));
    assert!(
        g.player_can_see(0, (20, 10)) || {
            g.spawn_test_unit("infantry", 0, (18, 9));
            true
        }
    );
    ai.observe_air_assault_frame(BTreeSet::from([(20, 10)]), 2);
    let before: i32 = defenders.iter().map(|uid| g.units[uid].hp).sum();
    let reserved = ai.plan_air_city_assault(&mut g, 0, &plan);
    for uid in &bombers {
        assert!(reserved.contains(uid), "the wing flew at the approach");
    }
    let after: i32 = defenders
        .iter()
        .map(|uid| g.units.get(uid).map_or(0, |unit| unit.hp))
        .sum();
    assert!(after < before, "the defenders on the ring took the volley");
}

/// Live King 20261001T050754Z: Uppsala stood behind fallen walls from turn
/// 103 to 113 while every Swedish blow was charged to our one approaching
/// body against half its health. Toward a breach the step only has to leave
/// the body a taker, and with `air-surge-2` each hostile's single blow is
/// shared among our units in its reach.
#[test]
fn a_breach_body_closes_in_under_shared_blows() {
    let run = |v2: bool| {
        let (mut g, mut ai, plan, cavalry, bombers) = fixture();
        ai.disable_air_surge_2();
        g.remove_unit(cavalry);
        let breached = g.found_city_for(1, (30, 10), None);
        {
            let city = g.cities.get_mut(&breached).unwrap();
            city.hp = 1;
            city.wall_hp = 0;
        }
        let body = g.spawn_test_unit("infantry", 0, (25, 10));
        // A spent partner on the far side of the ring sees the defenders
        // and shares their blows.
        let partner = g.spawn_test_unit("infantry", 0, (27, 11));
        g.units.get_mut(&partner).unwrap().moves_left = 0.0;
        let hostiles: Vec<u32> = [(28, 9), (28, 10), (28, 11)]
            .into_iter()
            .map(|at| g.spawn_test_unit("infantry", 1, at))
            .collect();
        assert!(hostiles.iter().all(|uid| g.unit_visible_to(*uid, 0)));
        for uid in bombers {
            g.units.get_mut(&uid).unwrap().moves_left = 0.0;
        }
        if v2 {
            ai.enable_air_surge_2();
        }
        ai.observe_air_assault_frame(BTreeSet::from([(30, 10)]), 0);
        // Every step closer stands in two full blows: 60 of the body's 100
        // on the full field, over the old half-health bar.
        for to in g.reachable(body) {
            let mut after = g.speculative_clone();
            if g.wdist(to, (30, 10)) < 5
                && after.apply(0, &Action::MoveTo { unit: body, to }).is_ok()
                && after.units[&body].pos == to
            {
                assert!(
                    battle_planner::strike_danger(&after, 0, to, body) >= 50.0,
                    "{to:?}"
                );
            }
        }
        let reserved = ai.plan_air_city_assault(&mut g, 0, &plan);
        (
            reserved.contains(&body),
            g.wdist(g.units[&body].pos, (30, 10)),
        )
    };
    let before = run(false);
    let after = run(true);
    assert!(!before.0, "the full field charged every blow to the body");
    assert!(after.0 && after.1 < 5, "the body closes in: {after:?}");
}

/// Domination pair seed 37140004: the wing never saw Hastings. The land
/// siege mustered beyond sight for eighteen turns and, with no cavalry in
/// reach, not one sortie flew. Any healthy soldier steps into sight and
/// stays, and the wing flies at the city it now sees.
#[test]
fn a_soldier_spots_an_unseen_city_for_the_wing() {
    let run = |v2: bool| {
        let (mut g, mut ai, plan, cavalry, _) = fixture();
        ai.disable_air_surge_2();
        g.remove_unit(cavalry);
        let infantry = g.spawn_test_unit("infantry", 0, (16, 10));
        let target = (20, 10);
        assert!(!g.player_can_see(0, target), "the city starts unseen");
        if v2 {
            ai.enable_air_surge_2();
        }
        let walls = g.cities[&g.city_at(target).unwrap()].wall_hp;
        let reserved = ai.plan_air_city_assault(&mut g, 0, &plan);
        let city = &g.cities[&g.city_at(target).unwrap()];
        (
            reserved.contains(&infantry),
            g.player_can_see(0, target),
            city.wall_hp < walls || city.hp < 200,
        )
    };
    assert_eq!(run(false), (false, false, false), "no cavalry, no volley");
    assert_eq!(run(true), (true, true, true), "spotted and bombed");
}

/// Live King civvis-20261005T084952Z (game 114) turn 196: Curitiba at walls 0,
/// city 1 after "2 sorties with no cavalry in reach"; the bodies within eight
/// tiles could not advance, and the city stood at 20 the next turn. Under
/// `air-volley-needs-a-road` a breached city is bombed only when a melee body
/// can walk to it; standing walls are still worth the volley alone.
#[test]
fn a_breached_city_waits_for_a_body_with_a_road_in() {
    let breached = |gene: bool, walled: bool, boxed: bool| {
        let (mut g, mut ai, plan, cavalry, _) = fixture();
        g.remove_unit(cavalry);
        ai.enable_air_surge_2();
        if gene {
            ai.enable_air_volley_needs_a_road();
        }
        let cid = plan.target_city.unwrap();
        let walls = if walled { 400 } else { 0 };
        g.cities.get_mut(&cid).unwrap().wall_hp = walls;
        std::sync::Arc::make_mut(
            &mut std::sync::Arc::make_mut(&mut g.host).observed_city_max_wall_hp,
        )
        .insert(cid, 400);
        let body = g.spawn_test_unit("infantry", 0, (16, 10));
        assert!(g.wdist(g.units[&body].pos, (20, 10)) <= AIR_ASSAULT_FOLLOWUP_REACH);
        // An archer gives the host's sight of the city and is no melee body.
        g.spawn_test_unit("archer", 0, (18, 10));
        assert!(g.player_can_see(0, (20, 10)));
        if boxed {
            let ring: Vec<_> = g.nbrs((16, 10)).into_iter().collect();
            for p in ring {
                g.map.tiles.get_mut(&p).unwrap().terrain = crate::name!("mountain");
            }
            assert_eq!(g.route_distance(body, (20, 10), 1), None);
        }
        let gate = ai.air_assault_followup_routed(&g, 0, cid, (20, 10));
        ai.observe_air_assault_frame(BTreeSet::from([(20, 10)]), 2);
        let start = g.cities[&cid].hp;
        ai.plan_air_city_assault(&mut g, 0, &plan);
        (
            gate,
            g.cities[&cid].wall_hp < walls || g.cities[&cid].hp < start,
        )
    };
    assert_eq!(
        breached(true, false, true),
        (false, false),
        "no road in: the breach is not re-bombed"
    );
    assert!(
        breached(true, false, false).0,
        "a body that can walk in keeps the volley"
    );
    assert_eq!(
        breached(true, true, true),
        (true, true),
        "standing walls are bombed regardless"
    );
    assert_eq!(
        breached(false, false, true),
        (true, true),
        "the gene off, eight tiles suffice"
    );
}

/// `wounded-taker-finishes-the-breach`: a taker under 30 health but over
/// `BREACH_TAKER_MIN_HP` after its blow takes a one-health city under the
/// gene; off, the 30-health bar refuses it. Live Emperor game 242 held
/// Tüngliyou at walls 0 and one health for four turns with its reserved Pike
/// and Shot beside it at 29 health.
#[test]
fn a_wounded_taker_finishes_a_falling_city_under_the_gene() {
    let (mut g, _, plan, cavalry, bombers) = fixture();
    for uid in bombers {
        g.remove_unit(uid);
    }
    let cid = plan.target_city.unwrap();
    {
        let city = g.cities.get_mut(&cid).unwrap();
        city.hp = 1;
        city.wall_hp = 0;
    }
    g.units.get_mut(&cavalry).unwrap().pos = (19, 10);
    g.units.get_mut(&cavalry).unwrap().hp = 29;
    let target = (20, 10);
    let mut after = g.speculative_clone();
    after
        .apply(
            0,
            &Action::Attack {
                unit: cavalry,
                target,
            },
        )
        .expect("fixture: the blow is legal");
    assert_eq!(
        after.cities[&cid].owner, 0,
        "fixture: the blow takes the city"
    );
    let hp = after.units[&cavalry].hp;
    assert!(
        (BREACH_TAKER_MIN_HP..30).contains(&hp),
        "fixture: the taker keeps {hp} health, under 30 but over the gene's bar"
    );
    let mut off = AdvancedAi::targeting(VictoryTarget::Domination);
    off.enable_air_surge_2();
    assert!(
        off.air_assault_capture(&g, 0, cavalry, cid).is_none(),
        "off: refused"
    );
    let mut on = off.clone();
    on.enable_wounded_taker_finishes_the_breach();
    assert!(
        on.air_assault_capture(&g, 0, cavalry, cid).is_some(),
        "on: taken"
    );
}

#[test]
fn no_maneuver_without_aircraft_a_war_or_the_opt_in() {
    for case in ["aircraft", "opt_in", "peace", "home"] {
        let (mut g, mut ai, mut plan, _, bombers) = fixture();
        match case {
            "aircraft" => {
                for uid in bombers {
                    g.remove_unit(uid);
                }
            }
            "opt_in" => ai.air_surge_2 = false,
            "peace" => g.at_war.clear(),
            "home" => plan.strategy = GrandStrategy::Recovery,
            _ => unreachable!(),
        }
        let before = g.log.len();
        assert!(
            ai.plan_air_city_assault(&mut g, 0, &plan).is_empty(),
            "{case}"
        );
        assert_eq!(g.log.len(), before, "{case}");
    }
}

// single-20261225T015830Z-p1 T94 f0. One of the four in-range bombers,
// the Mandekalu corps and the only clear dry post one step ashore.
fn fogged_shore(refused: bool) -> (Game, AdvancedAi, StrategicPlan, u32, u32) {
    use crate::hex::offset_to_axial;
    use crate::mirror::{LiveMirror, Snapshot, StateSnapshot, TilesChunk};
    use serde_json::json;
    let plots = (9..21)
        .flat_map(|x| {
            (23..33).map(move |y| {
                let shore = (x, y) == (14, 27);
                json!({
                    "x":x,"y":y,"t":if shore {"TERRAIN_COAST"} else {"TERRAIN_PLAINS"},
                    "w":shore,"o":-1,"vis":matches!((x,y),(11,29)|(14,27)|(15,27)|(16,27))
                })
            })
        })
        .collect::<Vec<_>>();
    let chunk: TilesChunk = serde_json::from_value(json!({
        "width":40,"height":36,"turn":94,"chunk":1,"plots":plots
    }))
    .unwrap();
    let snapshot = Snapshot::from_chunks(&[chunk]);
    let mut state: StateSnapshot = serde_json::from_value(json!({
        "turn":94,"techs":["TECH_SHIPBUILDING","TECH_CARTOGRAPHY"],
        "cities":[{"id":1,"name":"Base","x":11,"y":29,"capital":true,"pop":10}],
        "units":[
            {"id":8323090,"kind":"UNIT_BOMBER","x":11,"y":29,"hp":100,"moves":11,"max_moves":11,"attacks_remaining":1},
            {"id":7798818,"kind":"UNIT_MALI_MANDEKALU_CAVALRY","base":"UNIT_KNIGHT","formation":1,
             "x":14,"y":27,"hp":100,"moves":7,"max_moves":7,"attacks_remaining":1,"embarked":true}
        ],
        "rivals":[{"player":1,"civ":"CIVILIZATION_CREE","met":true,"at_war":true,
            "cities":[{"id":2,"name":"Wihkasko-Kiseyin","x":17,"y":28,"pop":8,
                       "defense":69,"damage":0,"max_damage":200,"wall_damage":0,"max_wall_damage":100}]}]
    })).unwrap();
    if refused {
        state.refused_strikes.insert((8323090, 17, 28));
    }
    let mirror = LiveMirror::new(&snapshot, &state, 2, 94, 500, 0);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_air_surge_2();
    ai.observe_air_assault_frame(mirror.game.host_observed.as_ref().clone(), 2);
    let target = offset_to_axial(17, 28);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(mirror.game.city_at(target).unwrap()),
        threatened_city: None,
        desired_cities: 12,
        assessed_turn: 94,
    };
    (
        mirror.game,
        ai,
        plan,
        mirror.uid_of[&7798818],
        mirror.uid_of[&8323090],
    )
}

#[test]
fn the_wing_can_scout_a_native_fog_block_without_flying_into_it() {
    let (mut g, mut ai, plan, scout, bomber) = fogged_shore(false);
    assert_eq!(g.cities[&plan.target_city.unwrap()].wall_hp, 100);
    let target = g.cities[&plan.target_city.unwrap()].pos;
    let spot = crate::hex::offset_to_axial(15, 27);
    assert!(g.is_embarked(&g.units[&scout]));
    assert!(!g.host_observed.contains(&target));
    assert!(g.strike_blocked(bomber, target));
    let mut probe = g.speculative_clone();
    probe
        .apply(
            0,
            &Action::Move {
                unit: scout,
                to: spot,
            },
        )
        .unwrap();
    assert!(probe.unit_would_see_from(scout, spot, target));
    assert!(!probe.is_embarked(&probe.units[&scout]));
    let before = g.log.len();
    let reserved = ai.plan_air_city_assault(&mut g, 0, &plan);
    assert_eq!(reserved, BTreeSet::from([scout, bomber]));
    assert_eq!(g.units[&scout].pos, spot);
    assert_eq!(g.log.len(), before + 1);
    assert!(ai.planned_air_city_assault().unwrap().moved_to_spot);
    assert!(g.strike_blocked(bomber, target));
    assert!(g
        .apply(
            0,
            &Action::AirStrike {
                unit: bomber,
                target
            }
        )
        .is_err());
    assert_eq!(g.units[&bomber].attacks_left, 1);
}

#[test]
fn native_spotting_needs_time_sight_a_safe_landing_and_an_available_sortie() {
    let spot = crate::hex::offset_to_axial(15, 27);
    for case in [
        "spent",
        "no attack",
        "cooldown",
        "one frame",
        "unseen post",
        "cliff",
        "wet",
        "frail",
        "danger",
        "off",
        "refusal",
    ] {
        let (mut g, mut ai, plan, scout, bomber) = fogged_shore(case == "refusal");
        let target = g.cities[&plan.target_city.unwrap()].pos;
        let origin = g.units[&scout].pos;
        match case {
            "spent" => g.units.get_mut(&bomber).unwrap().moves_left = 0.,
            "no attack" => g.units.get_mut(&bomber).unwrap().attacks_left = 0,
            "cooldown" => {
                std::sync::Arc::make_mut(&mut g.air_city_fog_only).remove(&(bomber, target));
            }
            "one frame" => ai.observe_air_assault_frame([spot].into(), 1),
            "unseen post" => ai.observe_air_assault_frame([origin].into(), 2),
            "cliff" => {
                g.map.set_cliff_edge(origin, spot, true);
            }
            "wet" => g.map.tiles.get_mut(&spot).unwrap().terrain = crate::name!("coast"),
            "frail" => g.units.get_mut(&scout).unwrap().hp = 59,
            "danger" => {
                std::sync::Arc::make_mut(&mut g.observed_city_ranged_strength)
                    .insert(plan.target_city.unwrap(), 130.);
            }
            "off" => ai.disable_air_surge_2(),
            "refusal" => assert!(!g.air_city_fog_only.contains(&(bomber, target))),
            _ => unreachable!(),
        }
        let before = g.log.len();
        assert!(
            ai.plan_air_city_assault(&mut g, 0, &plan).is_empty(),
            "{case}"
        );
        assert!(ai.planned_air_city_assault().is_none(), "{case}");
        assert_eq!(g.log.len(), before, "{case}");
        assert_eq!(g.units[&scout].pos, origin, "{case}");
        assert!(g.strike_blocked(bomber, target), "{case}");
    }
}

#[test]
fn cavalry_free_volley_advances_infantry_followup_onto_fresh_breach() {
    let (mut g, mut ai, plan, cavalry, _) = fixture();
    g.remove_unit(cavalry);
    let cid = plan.target_city.unwrap();
    let target_pos = g.cities[&cid].pos;
    g.cities.get_mut(&cid).unwrap().hp = 40;
    g.cities.get_mut(&cid).unwrap().wall_hp = 100;
    std::sync::Arc::make_mut(&mut std::sync::Arc::make_mut(&mut g.host).observed_city_max_wall_hp)
        .insert(cid, 400);
    // An archer provides live sight of the city without acting as a melee taker.
    g.spawn_test_unit("archer", 0, (18, 10));
    assert!(g.player_can_see(0, target_pos));
    // 2-move Infantry 4 tiles from (20, 10): within AIR_ASSAULT_TAKER_REACH (6)
    // and AIR_ASSAULT_FOLLOWUP_TURNS (2 turns), too far to capture this turn.
    let inf = g.spawn_test_unit("infantry", 0, (16, 10));
    ai.enable_air_surge_2();
    ai.observe_air_assault_frame(BTreeSet::from([target_pos]), 2);

    let mut frozen_g = g.clone();
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    let frozen_res = frozen.plan_air_city_assault(&mut frozen_g, 0, &plan);
    assert!(
        !frozen_res.contains(&inf),
        "frozen rival leaves non-cavalry unadvanced"
    );
    assert_eq!(frozen_g.units[&inf].pos, (16, 10));

    let reserved = ai.plan_air_city_assault(&mut g, 0, &plan);
    assert_eq!(g.cities[&cid].wall_hp, 0, "volley breached the walls");
    assert!(
        reserved.contains(&inf),
        "followup infantry advanced and reserved"
    );
    assert!(
        g.wdist(g.units[&inf].pos, target_pos) < 4,
        "followup infantry closed distance toward the 1-HP breach"
    );
}
