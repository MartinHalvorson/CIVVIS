use super::*;
use crate::name;
use std::sync::Arc;

fn board() -> (Game, StrategicPlan, u32, u32, usize, Pos, Pos) {
    let mut g = Game::new_full(2, 38, 24, 617_400, 250, 0, true);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    g.current = 0;
    g.turn = 23;
    let city = (17, 12);
    g.found_city_for(0, (25, 12), None);
    g.found_city_for(0, city, None);
    g.found_city_for(1, (30, 12), None);
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    for at in [(18, 11), (19, 11), (19, 12)] {
        g.spawn_test_unit("warrior", 1, at);
    }
    g.host_observed = Arc::new(g.map.tiles.keys().copied().collect());
    let fighter = g.spawn_test_unit("warrior", 0, (16, 12));
    let barb = g.barb_pid.unwrap();
    let raid = (12, 12);
    let raider = g.spawn_test_unit("warrior", barb, raid);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: g.turn,
        rush: false,
    };
    (g, plan, fighter, raider, barb, city, raid)
}

fn controller(armed: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.battlefront_observation = false;
    if armed {
        ai.enable_garrison_before_the_surprise();
    }
    ai
}

#[cfg(any())]
fn a_stronger_peaceful_neighbour_calls_the_last_local_guard_home_before_a_camp_march() {
    let (g, plan, fighter, _, barb, city, raid) = board();
    assert!(!g.is_at_war(0, 1));
    assert!(g.military_power(1) > 2.0 * g.military_power(0));
    assert!(!g.units.values().any(|u| u.owner == 0 && u.pos == city));

    let mut normal = g.clone();
    let mut off = controller(false);
    assert_eq!(
        off.base
            .barbarian_response_objective(&normal, 0, fighter, &[barb]),
        Some(raid)
    );
    assert!(off.advanced_military_step(&mut normal, 0, fighter, &plan));
    assert!(normal.wdist(normal.units[&fighter].pos, raid) < g.wdist(g.units[&fighter].pos, raid));

    let mut watched = g;
    let mut on = controller(true);
    assert!(on.advanced_military_step(&mut watched, 0, fighter, &plan));
    assert_eq!(watched.units[&fighter].pos, city);
}

#[cfg(any())]
fn the_peacetime_campaign_does_not_take_the_guard_before_the_call() {
    let (mut g, mut plan, fighter, raider, _, home, _) = board();
    g.remove_unit(raider);
    let target = g.found_city_for(1, (5, 12), None);
    plan.strategy = GrandStrategy::Conquest;
    plan.target_player = Some(1);
    plan.target_city = Some(target);
    let mut baseline = g.clone();
    let mut off = controller(false);
    assert!(off.advanced_military_step(&mut baseline, 0, fighter, &plan));
    assert_ne!(baseline.units[&fighter].pos, home);

    let mut on = controller(true);
    assert!(on.advanced_military_step(&mut g, 0, fighter, &plan));
    assert_eq!(g.units[&fighter].pos, home);
}

#[cfg(any())]
fn a_ready_kill_is_not_dropped_for_the_garrison_call() {
    let (mut g, plan, fighter, raider, _, city, _) = board();
    g.relocate(raider, (15, 12));
    g.units.get_mut(&raider).unwrap().hp = 1;
    let mut ai = controller(true);
    assert!(ai.advanced_military_step(&mut g, 0, fighter, &plan));
    assert!(!g.units.contains_key(&raider));
    assert_ne!(g.units[&fighter].pos, city);
}

#[cfg(any())]
fn the_camp_formation_reserves_the_guard_for_the_call() {
    let (mut g, plan, fighter, raider, _, home, camp) = board();
    g.remove_unit(raider);
    g.barb_camps.insert(camp, g.turn + 8);
    g.map.tiles.get_mut(&camp).unwrap().improvement = Some(name!("barbarian_camp"));
    let far = g.spawn_test_unit("slinger", 0, (13, 12));
    let formation = ForceGroup {
        id: 1,
        domain: ForceDomain::Land,
        units: vec![fighter, far],
        anchor: (16, 12),
        objective: camp,
        focus_target: None,
        posture: ForcePosture::Advance,
        readiness: 1.0,
        local_strength_ratio: 3.0,
    };
    let mut off = controller(false);
    off.enable_battle_planner_2();
    off.force_groups.push(formation.clone());
    let mut baseline = g.clone();
    off.plan_battle(&mut baseline, 0, &plan);
    assert_ne!(baseline.units[&fighter].pos, home);

    let mut on = controller(true);
    on.enable_battle_planner_2();
    on.force_groups.push(formation);
    on.plan_battle(&mut g, 0, &plan);
    assert_eq!(g.units[&fighter].pos, home);
    assert!(
        on.battle_planner_claims(fighter),
        "later passes leave the guard at home"
    );
}
