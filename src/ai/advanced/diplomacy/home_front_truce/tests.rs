use super::*;

fn two_fronts(target: VictoryTarget) -> (Game, AdvancedAi, StrategicPlan, u32, u32) {
    let mut g = Game::new_full(3, 28, 18, 7_923, 300, 0, false);
    for pid in 0..3 {
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| g.units[unit].kind == "settler")
            .unwrap();
        g.found_city_for(pid, g.units[&settler].pos, None);
        g.remove_unit(settler);
    }
    let city = g.player_city_ids(0)[0];
    let home = g.cities[&city].pos;
    let approach = g
        .nbrs(home)
        .into_iter()
        .find(|p| g.map.get(*p).is_some_and(|t| !g.rules.is_water(t)))
        .unwrap();
    for _ in 0..5 {
        g.spawn_test_unit("modern_armor", 0, home);
    }
    let attacker = g.spawn_test_unit("giant_death_robot", 1, approach);
    g.units.get_mut(&attacker).unwrap().hp = 58;
    g.spawn_test_unit("warrior", 2, g.cities[&g.player_city_ids(2)[0]].pos);
    g.cities.get_mut(&city).unwrap().hp = 20;
    for other in [1, 2] {
        g.record_contact(0, other);
        g.at_war.insert((0, other));
    }
    g.turn = 219;
    g.max_turns = 250;
    g.victory_conditions = crate::game::VictoryConditions::parse("domination,score").unwrap();
    g.observed_score = Arc::new(BTreeMap::from([(0, 1036), (1, 2012), (2, 897)]));
    let plan = StrategicPlan {
        strategy: GrandStrategy::Recovery,
        target_player: Some(1),
        target_city: Some(g.player_city_ids(1)[0]),
        threatened_city: Some(city),
        desired_cities: g.player_city_ids(0).len(),
        assessed_turn: g.turn,
        rush: false,
    };
    let ai = AdvancedAi::targeting(target);
    assert!(g.military_power(0) >= g.military_power(1) * 0.62);
    (g, ai, plan, city, attacker)
}

#[cfg(any())]
fn a_host_ask_survives_apparent_global_recovery_without_ending_either_war() {
    let (mut g, mut ai, plan, city, attacker) = two_fronts(VictoryTarget::Domination);
    g.host_observed = Arc::new(BTreeSet::from([
        g.cities[&city].pos,
        g.units[&attacker].pos,
    ]));
    assert!(ai.denial_is_urgent(&g, 1));
    assert_eq!(ai.rival_pressure(&g, 1).0, GrandStrategy::Expansion);
    ai.plan = Some(plan.clone());
    ai.advanced_diplomacy(&mut g, 0, &plan);
    let report = ai.plan_report().unwrap();
    assert_eq!(report.peace_offers, vec![1]);
    assert_eq!(report.peace_routed, vec![1]);
    assert!(report.peace_asks_city.is_empty());
    assert!(g.is_at_war(0, 1) && g.is_at_war(0, 2));
    g.turn += 1;
    ai.advanced_diplomacy(&mut g, 0, &plan);
    assert!(ai.peace_offers.contains(&1), "the host still reports war");
    g.at_war.remove(&(0, 1));
    ai.advanced_diplomacy(&mut g, 0, &plan);
    assert!(!ai.peace_offers.contains(&1));
    assert!(g.is_at_war(0, 2), "do not stand down the other front");
}

#[cfg(any())]
fn modeled_peace_is_a_real_bilateral_proposal_not_an_end_to_the_war() {
    let (mut g, mut ai, plan, _, _) = two_fronts(VictoryTarget::Score);
    ai.advanced_diplomacy(&mut g, 0, &plan);
    assert!(g
        .pending_deals
        .iter()
        .any(|deal| deal.peace && deal.from == 0 && deal.to == 1));
    assert!(g.is_at_war(0, 1) && g.is_at_war(0, 2));
}

#[cfg(any())]
fn a_single_front_a_repaired_city_or_an_orphaned_capture_does_not_offer() {
    let (mut game, ai, plan, city, _) = two_fronts(VictoryTarget::Domination);
    assert_eq!(ai.home_front_truce_city(&game, 0, 1, &plan), Some(city));
    assert_eq!(ai.home_front_truce_city(&game, 0, 2, &plan), None);
    game.at_war.remove(&(0, 2));
    assert_eq!(ai.home_front_truce_city(&game, 0, 1, &plan), None);
    game.at_war.insert((0, 2));
    game.cities.get_mut(&city).unwrap().hp = CITY_MAX_HP;
    assert_eq!(ai.home_front_truce_city(&game, 0, 1, &plan), None);
    let home = game.cities.get_mut(&city).unwrap();
    home.hp = 20;
    home.original_owner = 2;
    assert_eq!(ai.home_front_truce_city(&game, 0, 1, &plan), None);
}

#[cfg(any())]
fn an_intact_wall_or_a_shooter_without_a_capturer_keeps_the_attack_open() {
    let (mut g, ai, plan, city, attacker) = two_fronts(VictoryTarget::Domination);
    let home = g.cities.get_mut(&city).unwrap();
    home.wall_hp = 100;
    home.buildings.push(Name::new("walls"));
    assert_eq!(ai.home_front_truce_city(&g, 0, 1, &plan), None);
    g.cities.get_mut(&city).unwrap().wall_hp = 0;
    let from = g.units[&attacker].pos;
    g.remove_unit(attacker);
    g.spawn_test_unit("archer", 1, from);
    assert_eq!(ai.home_front_truce_city(&g, 0, 1, &plan), None);
}

#[cfg(any())]
fn an_urgent_alternate_victory_still_blocks_the_truce() {
    let (mut g, ai, plan, _city, _) = two_fronts(VictoryTarget::Domination);
    g.victory_conditions.diplomatic = true;
    g.players[1].dvp = 20;
    assert!(ai.denial_is_urgent(&g, 1));
    assert_eq!(ai.rival_pressure(&g, 1).0, GrandStrategy::Diplomacy);
    assert_eq!(ai.home_front_truce_city(&g, 0, 1, &plan), None);
}
