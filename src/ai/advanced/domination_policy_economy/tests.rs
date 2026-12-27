use super::*;

fn policy_board() -> (Game, AdvancedAi, u32) {
    let mut g = Game::new_full(2, 24, 16, 364900, 500, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
    }
    let city = g.found_city_for(0, (6, 8), None);
    g.players[0].government = Some("chiefdom".into());
    g.players[0].civics.extend([
        crate::name!("code_of_laws"),
        crate::name!("state_workforce"),
        crate::name!("medieval_faires"),
        crate::name!("the_enlightenment"),
    ]);
    g.players[0].policies.clear();
    g.players[0].gold = 100.0;
    g.current = 0;
    g.turn = 100;
    g.at_war.clear();
    for _ in 0..2 {
        g.spawn_test_unit("warrior", 0, (6, 8));
    }
    (g, AdvancedAi::targeting(VictoryTarget::Domination), city)
}

fn board_with_fallback() -> (Game, AdvancedAi, u32) {
    let (mut game, ai, city) = policy_board();
    // Rationalism retires Urban Planning even when no Library benefits.
    // A river Commercial Hub gives Town Charters a real yield instead.
    game.players[0].civics.insert(crate::name!("guilds"));
    let hub = crate::game::install_test_district(&mut game, city, "commercial_hub");
    game.map.tiles.get_mut(&hub).unwrap().river_edges[0] = true;
    let available = game.available_policies(0);
    assert!(available.contains(&crate::name!("town_charters")));
    assert!(!available.contains(&crate::name!("urban_planning")));
    (game, ai, city)
}

#[test]
fn empty_multipliers_yield_to_a_productive_fallback_without_mutating_the_board() {
    let (g, ai, _) = board_with_fallback();
    let before = g.players[0].policies.clone();
    let mut desired = vec!["aesthetics", "rationalism", "logistics"];
    let zero = ai.domination_productive_policy_fallbacks(&g, 0, &mut desired);
    assert!(zero.contains("aesthetics"));
    assert!(zero.contains("rationalism"));
    assert_eq!(desired, vec!["logistics", "town_charters"]);
    assert_eq!(g.players[0].policies, before);
}

#[test]
fn strategic_policy_pass_replaces_empty_aesthetics_and_keeps_the_military_slot() {
    let (mut g, ai, _) = board_with_fallback();
    g.players[0]
        .policies
        .extend([crate::name!("aesthetics"), crate::name!("conscription")]);
    ai.strategic_policies(&mut g, 0, GrandStrategy::Conquest);
    assert!(g.players[0]
        .policies
        .contains(&crate::name!("town_charters")));
    assert!(!g.players[0].policies.contains(&crate::name!("aesthetics")));
    assert!(g.players[0]
        .policies
        .contains(&crate::name!("conscription")));
}

#[test]
fn rationalism_eligibility_tracks_its_actual_population_threshold() {
    let (mut g, ai, cid) = policy_board();
    crate::game::install_test_district(&mut g, cid, "campus");
    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(crate::name!("library"));
    g.cities.get_mut(&cid).unwrap().pop = 4;
    let mut low = vec!["rationalism"];
    assert!(ai
        .domination_productive_policy_fallbacks(&g, 0, &mut low)
        .contains("rationalism"));
    g.cities.get_mut(&cid).unwrap().pop = 15;
    let mut high = vec!["rationalism"];
    assert!(ai
        .domination_productive_policy_fallbacks(&g, 0, &mut high)
        .is_empty());
    assert_eq!(high, vec!["rationalism"]);
}

#[test]
fn another_victory_lane_retains_its_existing_policy_preferences() {
    let (g, _, _) = policy_board();
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    let mut desired = vec!["aesthetics", "rationalism"];
    assert!(ai
        .domination_productive_policy_fallbacks(&g, 0, &mut desired)
        .is_empty());
    assert_eq!(desired, vec!["aesthetics", "rationalism"]);
}

#[test]
fn productive_rationalism_reclaims_a_fallback_after_city_growth() {
    let (mut g, ai, cid) = board_with_fallback();
    crate::game::install_test_district(&mut g, cid, "campus");
    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(crate::name!("library"));
    g.cities.get_mut(&cid).unwrap().pop = 4;
    g.players[0]
        .policies
        .extend([crate::name!("aesthetics"), crate::name!("conscription")]);
    ai.strategic_policies(&mut g, 0, GrandStrategy::Conquest);
    assert!(g.players[0]
        .policies
        .contains(&crate::name!("town_charters")));
    g.cities.get_mut(&cid).unwrap().pop = 15;
    ai.strategic_policies(&mut g, 0, GrandStrategy::Conquest);
    assert!(g.players[0].policies.contains(&crate::name!("rationalism")));
    assert!(!g.players[0]
        .policies
        .contains(&crate::name!("town_charters")));
    assert!(g.players[0]
        .policies
        .contains(&crate::name!("conscription")));
}

#[test]
fn military_relief_uses_a_military_donor_before_an_empty_economic_card() {
    let (mut g, ai, _) = policy_board();
    g.players[0].government = Some("monarchy".into());
    g.players[0].gold = 0.0;
    g.players[0].gold_per_turn = -7.0;
    g.at_war.insert((0, 1));
    g.players[0].policies.extend([
        crate::name!("feudal_contract"),
        crate::name!("logistics"),
        crate::name!("aesthetics"),
        crate::name!("charismatic_leader"),
        crate::name!("natural_philosophy"),
        crate::name!("rationalism"),
    ]);
    let before = g.log.len();
    ai.strategic_policies(&mut g, 0, GrandStrategy::Conquest);
    let actions: Vec<_> = g.log.since(before).collect();
    let conscription = actions
        .iter()
        .position(|(_, action)| {
            matches!(action,
                Action::SlotPolicy { policy } if policy.as_str() == "conscription"
            )
        })
        .expect("maintenance relief is still selected");
    assert!(conscription > 0);
    assert!(matches!(&actions[conscription - 1].1,
        Action::UnslotPolicy { policy } if policy.as_str() == "feudal_contract"
    ));
}

#[test]
fn wartime_cash_runway_keeps_a_productive_income_card_in_the_armys_slot() {
    let (mut game, ai, capital) = policy_board();
    let second = game.found_city_for(0, (15, 8), None);
    let third = game.found_city_for(0, (15, 13), None);
    for city in [capital, second, third] {
        let hub = crate::game::install_test_district(&mut game, city, "commercial_hub");
        game.map.tiles.get_mut(&hub).unwrap().river_edges[0] = true;
    }
    let campus = crate::game::install_test_district(&mut game, capital, "campus");
    assert_ne!(campus, game.cities[&capital].pos);
    game.cities
        .get_mut(&capital)
        .unwrap()
        .buildings
        .push(crate::name!("library"));
    game.cities.get_mut(&capital).unwrap().pop = 15;
    game.players[0].civics.insert(crate::name!("ideology"));
    game.players[0]
        .policies
        .insert(crate::name!("economic_union"));
    game.at_war.insert((0, 1));
    game.players[0].gold = 50.0;
    game.players[0].gold_per_turn = 10.0;

    let marginal = ai
        .domination_wartime_gold_card_pays(&game, 0, true, false, 175.0)
        .expect("three river Commercial Hubs make the card pay at least 5 Gold");
    assert!(marginal >= 5.0);
    let mut healthy = game.clone();
    healthy.players[0].gold = 500.0;
    healthy.players[0].gold_per_turn = 60.0;
    assert_eq!(
        ai.domination_wartime_gold_card_pays(&healthy, 0, true, false, 175.0),
        None,
    );

    ai.strategic_policies(&mut game, 0, GrandStrategy::Conquest);
    assert!(game.players[0]
        .policies
        .contains(&crate::name!("economic_union")));
    ai.strategic_policies(&mut healthy, 0, GrandStrategy::Conquest);
    assert!(healthy.players[0]
        .policies
        .contains(&crate::name!("rationalism")));
    assert!(!healthy.players[0]
        .policies
        .contains(&crate::name!("economic_union")));
}

fn craftsmen_board() -> (Game, AdvancedAi, u32, Pos) {
    let (mut game, ai, city) = policy_board();
    game.players[0].government = Some("monarchy".into());
    game.players[0].civics.extend([
        crate::name!("divine_right"),
        crate::name!("guilds"),
        crate::name!("mercantilism"),
    ]);
    game.players[0]
        .policies
        .extend([crate::name!("craftsmen"), crate::name!("conscription")]);
    let zone = crate::game::install_test_district(&mut game, city, "industrial_zone");
    let neighbors: Vec<_> = game
        .nbrs(zone)
        .into_iter()
        .filter(|pos| game.city_at(*pos).is_none())
        .take(2)
        .collect();
    for (position, district) in neighbors.into_iter().zip(["aqueduct", "dam"]) {
        let name = Name::new(district);
        let tile = game.map.tiles.get_mut(&position).unwrap();
        tile.owner_city = Some(city);
        tile.district = Some(name);
        game.cities
            .get_mut(&city)
            .unwrap()
            .districts
            .insert(name, position);
    }
    (game, ai, city, zone)
}

#[test]
fn paying_craftsmen_stays_ahead_of_routine_peacetime_logistics() {
    let (mut game, ai, city, _) = craftsmen_board();
    assert!(ai
        .domination_craftsmen_production(&game, 0, &[city], false)
        .is_some_and(|production| production >= 3.0));
    ai.strategic_policies(&mut game, 0, GrandStrategy::Conquest);
    assert!(game.players[0]
        .policies
        .contains(&crate::name!("craftsmen")));
}

#[test]
fn removed_craftsmen_can_reclaim_logistics_but_only_for_a_paying_industry_at_peace() {
    let (mut game, mut ai, city, zone) = craftsmen_board();
    ai.turn_start_policies = game.players[0].policies.clone();
    game.players[0].policies.remove(&crate::name!("craftsmen"));
    game.players[0].policies.insert(crate::name!("logistics"));
    assert!(ai
        .domination_craftsmen_production(&game, 0, &[city], false)
        .is_some());
    assert_eq!(
        ai.domination_craftsmen_production(&game, 0, &[city], true),
        None
    );
    game.map.tiles.get_mut(&zone).unwrap().pillaged = true;
    assert_eq!(
        ai.domination_craftsmen_production(&game, 0, &[city], false),
        None
    );
    game.map.tiles.get_mut(&zone).unwrap().pillaged = false;
    ai.strategic_policies(&mut game, 0, GrandStrategy::Conquest);
    assert!(game.players[0]
        .policies
        .contains(&crate::name!("craftsmen")));
}

#[test]
fn crafts_is_not_protected_at_the_cost_of_another_military_policy() {
    let (mut game, ai, _, _) = craftsmen_board();
    game.players[0]
        .policies
        .remove(&crate::name!("conscription"));
    // The six occupied slots include two real military cards, just like the
    // native t106 deck. The other four are usable ordinary cards, so there
    // is no free wildcard for Logistics.
    game.players[0].policies.extend([
        crate::name!("retainers"),
        crate::name!("town_charters"),
        crate::name!("civil_prestige"),
        crate::name!("merchant_confederation"),
        crate::name!("natural_philosophy"),
    ]);
    ai.strategic_policies(&mut game, 0, GrandStrategy::Conquest);
    assert!(game.players[0]
        .policies
        .contains(&crate::name!("craftsmen")));
    assert!(game.players[0]
        .policies
        .contains(&crate::name!("retainers")));
    assert!(!game.players[0]
        .policies
        .contains(&crate::name!("logistics")));
}

#[test]
fn all_lanes_keep_productive_policy_cards_is_opt_in_off_in_both_controllers() {
    crate::ai::advanced::test_support::opt_in_off_in_both_controllers(
        "all-lanes-keep-productive-policy-cards",
        |ai| ai.all_lanes_keep_productive_policy_cards,
    );
}

#[test]
fn all_lanes_keep_productive_policy_cards_opens_craftsmen_and_fallbacks_to_science() {
    let (game, _, city, _) = craftsmen_board();
    let sci_off = AdvancedAi::targeting(VictoryTarget::Science);
    assert_eq!(
        sci_off.domination_craftsmen_production(&game, 0, &[city], false),
        None
    );

    let mut sci_on = AdvancedAi::targeting(VictoryTarget::Science);
    sci_on.enable_all_lanes_keep_productive_policy_cards();
    assert!(sci_on
        .domination_craftsmen_production(&game, 0, &[city], false)
        .is_some_and(|production| production >= 3.0));

    let (fallback_game, _, _) = board_with_fallback();
    let mut desired_off = vec!["aesthetics", "rationalism", "logistics"];
    assert!(sci_off
        .domination_productive_policy_fallbacks(&fallback_game, 0, &mut desired_off)
        .is_empty());

    let mut desired_on = vec!["aesthetics", "rationalism", "logistics"];
    let zero = sci_on.domination_productive_policy_fallbacks(&fallback_game, 0, &mut desired_on);
    assert!(zero.contains("aesthetics"));
    assert!(zero.contains("rationalism"));
    assert_eq!(desired_on, vec!["logistics", "town_charters"]);
    assert!(sci_on.domination_multiplier_reclaims_fallback(
        &fallback_game,
        "natural_philosophy",
        "town_charters",
        &zero
    ));
    assert!(!sci_off.domination_multiplier_reclaims_fallback(
        &fallback_game,
        "natural_philosophy",
        "town_charters",
        &zero
    ));

    // Wartime Economic Union protection also opens to non-Domination lanes.
    let (mut war_game, _, capital) = policy_board();
    let second = war_game.found_city_for(0, (15, 8), None);
    let third = war_game.found_city_for(0, (15, 13), None);
    for c in [capital, second, third] {
        let hub = crate::game::install_test_district(&mut war_game, c, "commercial_hub");
        war_game.map.tiles.get_mut(&hub).unwrap().river_edges[0] = true;
    }
    war_game.players[0].civics.insert(crate::name!("ideology"));
    war_game.players[0]
        .policies
        .insert(crate::name!("economic_union"));
    war_game.at_war.insert((0, 1));
    war_game.players[0].gold = 50.0;
    war_game.players[0].gold_per_turn = 10.0;
    war_game.board_written();
    assert_eq!(
        sci_off.domination_wartime_gold_card_pays(&war_game, 0, true, false, 175.0),
        None
    );
    assert!(sci_on
        .domination_wartime_gold_card_pays(&war_game, 0, true, false, 175.0)
        .is_some_and(|gold| gold >= 5.0));
}
