use super::*;
use crate::hex::offset_to_axial as at;

fn field() -> (Game, AdvancedAi, StrategicPlan, u32) {
    let mut g = Game::new_full(2, 36, 22, 430_969, 500, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.map.clear_rivers();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        tile.road = 0;
    }
    g.current = 0;
    g.turn = 65;
    g.record_contact(0, 1);
    g.at_war.insert((0, 1));
    g.found_city_for(0, at(5, 10), None);
    let capital = g.found_city_for(1, at(24, 10), None);
    let town = g.found_city_for(1, at(15, 10), None);
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_battle_planner_3();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(capital),
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
    };
    (g, ai, plan, town)
}

#[test]
fn two_routes_and_a_volley_can_take_a_town_off_the_main_road() {
    let (mut g, mut ai, plan, town) = field();
    let one = g.spawn_test_unit("cavalry", 0, at(13, 10));
    let two = g.spawn_test_unit("cavalry", 0, at(17, 10));
    let gun = g.spawn_test_unit("crossbowman", 0, at(14, 12));
    let before = g.log.len();
    let orders = ai
        .assault_orders(&g, 0, town, &[one, two, gun], false)
        .unwrap();
    assert_eq!(g.log.len(), before);
    assert_eq!(g.cities[&town].hp, CITY_MAX_HP);
    assert!(matches!(orders.first(), Some(Action::Ranged {unit, ..}) if *unit == gun));
    let posts: BTreeSet<_> = orders
        .iter()
        .filter_map(|o| match o {
            Action::MoveTo { to, .. } => Some(*to),
            _ => None,
        })
        .collect();
    assert_eq!(posts.len(), 2);
    assert!(posts.iter().all(|p| g.wdist(*p, g.cities[&town].pos) == 1));
    assert!(ai.unwalled_assault(&mut g, 0, &plan));
    assert_eq!(g.cities[&town].owner, 0);
    assert_eq!(g.cities[&plan.target_city.unwrap()].owner, 1);
    assert!(!ai.unwalled_assault(&mut g, 0, &plan));
}

#[test]
fn the_attack_does_not_borrow_unavailable_units_or_spend_the_last_defender() {
    let (mut g, ai, _, _) = field();
    let centre = g.spawn_test_unit("cavalry", 0, at(5, 10));
    assert!(!ai.free_for_assault(&g, 0, centre));
    let escort = g.spawn_test_unit("horseman", 0, at(13, 10));
    assert!(ai.free_for_assault(&g, 0, escort));
    g.spawn_test_unit("settler", 0, at(13, 10));
    assert!(!ai.free_for_assault(&g, 0, escort));
    let linked = g.spawn_test_unit("swordsman", 0, at(14, 10));
    let ram = g.spawn_test_unit("battering_ram", 0, at(14, 10));
    g.units.get_mut(&linked).unwrap().linked_to = Some(ram);
    assert!(!ai.free_for_assault(&g, 0, linked));
    let hurt = g.spawn_test_unit("musketman", 0, at(16, 10));
    g.units.get_mut(&hurt).unwrap().hp = 39;
    assert!(!ai.free_for_assault(&g, 0, hurt));
    let gone = g.spawn_test_unit("knight", 0, at(17, 10));
    g.units.get_mut(&gone).unwrap().attacks_left = 0;
    assert!(!ai.free_for_assault(&g, 0, gone));
}

#[test]
fn a_city_that_had_walls_is_left_to_the_breach_planner_even_at_zero_wall_hp() {
    let (mut g, mut ai, plan, town) = field();
    g.spawn_test_unit("infantry", 0, at(14, 10));
    let city = g.cities.get_mut(&town).unwrap();
    city.hp = 10;
    city.wall_hp = 0;
    city.buildings.push(crate::name!("walls"));
    assert!(g.city_max_wall_hp(&g.cities[&town]) > 0);
    assert!(!ai.unwalled_assault(&mut g, 0, &plan));
    g.cities
        .get_mut(&town)
        .unwrap()
        .buildings
        .retain(|&b| b != crate::name!("walls"));
    assert!(ai.unwalled_assault(&mut g, 0, &plan));
    assert_eq!(g.cities[&town].owner, 0);
}

#[test]
fn an_explored_tile_needs_current_sight_and_a_war() {
    let (mut g, mut ai, plan, town) = field();
    g.cities.get_mut(&town).unwrap().hp = 20;
    g.spawn_test_unit("infantry", 0, at(14, 10));
    let before = g.log.len();
    ai.observe_air_assault_frame(BTreeSet::new(), 0);
    assert!(!ai.unwalled_assault(&mut g, 0, &plan));
    ai.observe_air_assault_frame(BTreeSet::from([g.cities[&town].pos]), 0);
    g.at_war.clear();
    assert!(!ai.unwalled_assault(&mut g, 0, &plan));
    assert_eq!(g.log.len(), before);
    g.at_war.insert((0, 1));
    assert!(ai.unwalled_assault(&mut g, 0, &plan));
}

#[test]
fn leave_a_home_emergency_or_a_nearly_finished_siege_alone() {
    let (mut g, mut ai, mut plan, town) = field();
    g.cities.get_mut(&town).unwrap().hp = 20;
    g.spawn_test_unit("infantry", 0, at(14, 10));
    let before = g.log.len();
    let capital = plan.target_city.unwrap();
    plan.threatened_city = Some(g.player_city_ids(0)[0]);
    assert!(!ai.unwalled_assault(&mut g, 0, &plan));
    plan.threatened_city = None;
    plan.strategy = GrandStrategy::Recovery;
    assert!(!ai.unwalled_assault(&mut g, 0, &plan));
    plan.strategy = GrandStrategy::Conquest;
    g.cities.get_mut(&capital).unwrap().hp = 40;
    ai.observe_air_assault_frame(
        BTreeSet::from([g.cities[&town].pos, g.cities[&capital].pos]),
        0,
    );
    assert!(!ai.unwalled_assault(&mut g, 0, &plan));
    g.cities.get_mut(&capital).unwrap().hp = 200;
    ai.forced_target_player = Some(1);
    assert!(!ai.unwalled_assault(&mut g, 0, &plan));
    ai.forced_target_player = None;
    let mut other = AdvancedAi::targeting(VictoryTarget::Science);
    assert!(!other.unwalled_assault(&mut g, 0, &plan));
    assert_eq!(g.log.len(), before);
    assert!(ai.unwalled_assault(&mut g, 0, &plan));
}

#[test]
fn an_archer_cannot_capture_and_a_bad_exchange_is_rejected() {
    let (mut g, mut ai, plan, town) = field();
    g.cities.get_mut(&town).unwrap().hp = 1;
    g.spawn_test_unit("archer", 0, at(13, 10));
    assert!(!ai.unwalled_assault(&mut g, 0, &plan));
    let soldier = g.spawn_test_unit("warrior", 0, at(14, 10));
    let mut defended = g.speculative_clone();
    let tank = defended.spawn_test_unit("tank", 1, at(15, 10));
    assert!(!ai.unwalled_assault(&mut defended, 0, &plan));
    assert_eq!(defended.units[&soldier].hp, 100);
    // Even if the Tank leaves, its owner retains the stronger militia.
    defended.remove_unit(tank);
    assert!(defended.city_strength(town) > g.city_strength(town));
    assert!(!ai.unwalled_assault(&mut defended, 0, &plan));
    assert!(ai.unwalled_assault(&mut g, 0, &plan));
    assert_eq!(g.cities[&town].owner, 0);
}

#[test]
fn a_coastal_town_needs_a_melee_ship_and_an_open_attack_order() {
    let (mut g, mut ai, plan, town) = field();
    for tile in [at(13, 10), at(14, 10)] {
        g.map.tiles.get_mut(&tile).unwrap().terrain = crate::name!("coast");
    }
    g.cities.get_mut(&town).unwrap().hp = 10;
    let target = g.cities[&town].pos;
    g.spawn_test_unit("quadrireme", 0, at(13, 10));
    assert!(!ai.unwalled_assault(&mut g, 0, &plan));
    let ship = g.spawn_test_unit("caravel", 0, at(14, 10));
    g.blocked_strikes = BTreeSet::from([(ship, target)]).into();
    assert!(!ai.unwalled_assault(&mut g, 0, &plan));
    g.blocked_strikes = Default::default();
    assert!(ai.unwalled_assault(&mut g, 0, &plan));
    assert_eq!(g.cities[&town].owner, 0);
    assert_eq!(g.units[&ship].pos, target);
}

#[test]
fn soldiers_that_cannot_outpace_the_heal_hold_fire() {
    let (mut g, mut ai, plan, town) = field();
    let one = g.spawn_test_unit("warrior", 0, at(14, 10));
    let two = g.spawn_test_unit("warrior", 0, at(16, 10));
    g.spawn_test_unit("swordsman", 1, at(15, 10));
    let before = g.log.len();
    assert!(!ai.unwalled_assault(&mut g, 0, &plan));
    assert_eq!(g.log.len(), before);
    assert_eq!(g.cities[&town].hp, CITY_MAX_HP);
    assert_eq!(g.units[&one].hp + g.units[&two].hp, 200);
}

#[test]
fn exhausted_arrivals_wait_for_the_turn_and_check_again_for_new_walls() {
    let (mut g, mut ai, plan, town) = field();
    g.cities.get_mut(&town).unwrap().hp = 110;
    let soldiers = [at(13, 10), at(17, 10)].map(|from| {
        let uid = g.spawn_test_unit("cavalry", 0, from);
        g.units.get_mut(&uid).unwrap().moves_left = 1.0;
        uid
    });
    assert!(ai.unwalled_assault(&mut g, 0, &plan));
    assert_eq!(g.cities[&town].hp, 110);
    for uid in soldiers {
        assert_eq!(g.wdist(g.units[&uid].pos, g.cities[&town].pos), 1);
        assert_eq!(g.units[&uid].moves_left, 0.0);
    }
    g.apply(0, &Action::EndTurn).unwrap();
    g.apply(1, &Action::EndTurn).unwrap();
    let mut fortified = g.speculative_clone();
    let city = fortified.cities.get_mut(&town).unwrap();
    city.buildings.push(crate::name!("walls"));
    city.wall_hp = 100;
    assert!(!ai.unwalled_assault(&mut fortified, 0, &plan));
    assert_eq!(fortified.cities[&town].owner, 1);
    assert!(ai.unwalled_assault(&mut g, 0, &plan));
    assert_eq!(g.cities[&town].owner, 0);
}

#[test]
fn exposed_soldier_cannot_budget_two_attacks_under_concentrated_fire() {
    let (mut g, mut ai, plan, town) = field();
    let soldier = g.spawn_test_unit("swordsman", 0, at(14, 10));
    g.cities.get_mut(&town).unwrap().hp = 30;
    let shots = [at(15, 9), at(15, 11)].map(|from| g.spawn_test_unit("field_cannon", 1, from));
    assert!(!ai.unwalled_assault(&mut g, 0, &plan));
    assert_eq!(g.units[&soldier].hp, 100);
    for uid in shots {
        g.remove_unit(uid);
    }
    assert!(ai.unwalled_assault(&mut g, 0, &plan));
    assert_eq!(g.cities[&town].owner, 0);
}

#[test]
fn an_unseen_front_cannot_signal_when_to_cancel_the_visible_attack() {
    let (g, ai, plan, town) = field();
    let capital = plan.target_city.unwrap();
    let mut orders = Vec::new();
    for hp in [40, 200] {
        let (mut g, mut ai) = (g.clone(), ai.clone());
        g.cities.get_mut(&town).unwrap().hp = 20;
        g.cities.get_mut(&capital).unwrap().hp = hp;
        g.spawn_test_unit("infantry", 0, at(14, 10));
        ai.observe_air_assault_frame(BTreeSet::from([g.cities[&town].pos]), 0);
        let before = g.log.len();
        assert!(ai.unwalled_assault(&mut g, 0, &plan));
        assert_eq!(g.cities[&town].owner, 0);
        orders.push(g.log.since(before).cloned().collect::<Vec<_>>());
    }
    assert_eq!(orders[0], orders[1]);
}
