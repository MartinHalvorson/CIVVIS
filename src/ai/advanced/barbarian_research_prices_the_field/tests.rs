use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::game::HostResearchQuote;

fn board() -> (Game, AdvancedAi, u32, u32, u32) {
    field(1)
}

fn field(majors: usize) -> (Game, AdvancedAi, u32, u32, u32) {
    let mut g = Game::new_full(majors, 24, 16, 96_170, 250, 0, true);
    let units: Vec<_> = g.units.keys().copied().collect();
    for unit in units {
        g.remove_unit(unit);
    }
    g.barb_camps.clear();
    g.barb_camp_guards.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
    }
    let city = g.found_city_for(0, (5, 5), None);
    g.turn = 70;
    g.world_era = 2;
    g.players[0].civ = "Indonesia".to_string();
    g.players[0].techs = g
        .rules
        .techs
        .iter()
        .filter(|(_, spec)| spec.era < 2)
        .map(|(name, _)| *name)
        .collect();
    g.players[0].research = None;
    for _ in 0..3 {
        g.spawn_test_unit("archer", 0, (5, 5));
    }
    let horse = g.spawn_test_unit("horseman", 0, (5, 5));
    g.units.get_mut(&horse).unwrap().hp = 11;
    g.spawn_test_unit("catapult", 0, (5, 5));
    let barb = g.barb_pid.unwrap();
    let raider = g.spawn_test_unit("man_at_arms", barb, (6, 5));
    g.units.get_mut(&raider).unwrap().hp = 70;
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_barbarian_research_prices_the_field();
    assert!(g.player_can_see(0, (6, 5)));
    (g, ai, city, horse, raider)
}

#[cfg(any())]
fn ships_off() {
    opt_in_off_in_both_controllers("barbarian-research-prices-the-field", |ai| {
        ai.barbarian_research_prices_the_field
    });
}

#[cfg(any())]
fn wounded_horse_and_catapult_do_not_cancel_archer_modernization() {
    let (g, ai, _, _, _) = board();
    assert!(!BasicAi::barbarian_military_gap(&g, 0));
    assert!(BasicAi::barbarian_military_research_goal(&g, 0).is_none());
    assert_eq!(
        ai.barbarian_research_upgrade_goal(&g, 0).as_deref(),
        Some("machinery")
    );
    let mut off = ai.clone();
    off.disable_barbarian_research_prices_the_field();
    assert_eq!(
        off.barbarian_research_upgrade_goal(&g, 0),
        BasicAi::barbarian_military_research_goal(&g, 0)
    );
}

#[cfg(any())]
fn a_healthy_horse_retains_the_existing_quality_threshold() {
    let (mut g, ai, _, horse, _) = board();
    g.units.get_mut(&horse).unwrap().hp = 100;
    assert!(ai.barbarian_research_upgrade_goal(&g, 0).is_none());
}

#[cfg(any())]
fn a_badly_wounded_raider_does_not_force_a_research_detour() {
    let (mut g, ai, _, horse, raider) = board();
    g.remove_unit(horse);
    let catapults: Vec<_> = g
        .units
        .values()
        .filter(|u| u.kind == "catapult")
        .map(|u| u.id)
        .collect();
    for unit in catapults {
        g.remove_unit(unit);
    }
    g.units.get_mut(&raider).unwrap().hp = 1;
    assert!(BasicAi::barbarian_military_research_goal(&g, 0).is_some());
    assert!(ai.barbarian_research_upgrade_goal(&g, 0).is_none());
}

#[cfg(any())]
fn bombard_field_power_agrees_with_engine_land_target_penalty() {
    let (g, _, _, _, raider) = board();
    let catapult = g
        .units
        .values()
        .find(|u| u.owner == 0 && u.kind == "catapult")
        .unwrap();
    let defender = &g.units[&raider];
    let (shot, _) = g
        .ranged_strike_strengths(catapult.id, raider, defender.pos)
        .unwrap();
    assert_eq!(shot, 18.0);
    assert_eq!(
        AdvancedAi::barbarian_field_power(&g, catapult),
        effective_strength(g.rules.units[catapult.kind].strength, catapult.hp).max(shot)
    );
    assert_eq!(AdvancedAi::barbarian_field_power(&g, catapult), 25.0);
}

#[cfg(any())]
fn a_camp_guard_and_a_distant_raider_do_not_raise_the_alarm() {
    let (mut g, ai, _, _, raider) = board();
    g.barb_camp_guards.insert((6, 5), raider);
    assert!(ai.barbarian_research_upgrade_goal(&g, 0).is_none());
    g.barb_camp_guards.clear();
    g.relocate(raider, (17, 12));
    assert!(ai.barbarian_research_upgrade_goal(&g, 0).is_none());
}

#[cfg(any())]
fn the_research_chooser_takes_the_legal_machinery_step() {
    let (mut g, ai, city, _, raider) = board();
    // The city's hill keeps it above the raider; its wounded garrison would not.
    g.map.tiles.get_mut(&(5, 5)).unwrap().hills = true;
    g.units.get_mut(&raider).unwrap().hp = 60;
    assert!(ai.base.barbarian_tactics_enabled());
    assert!(
        !AdvancedAi::imminent_city_attack(&g, 0, city, &g.player_vision_frame(0)),
        "raider reach {:?}, center {:?}, city strength {}, war {}",
        g.attack_reach(raider),
        g.cities[&city].pos,
        g.city_strength(city),
        g.is_at_war(0, g.barb_pid.unwrap())
    );
    assert!(AdvancedAi::barbarian_field_attack_is_imminent(&g, 0));
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: g.turn,
    };
    let mut off_game = g.clone();
    let mut off = ai.clone();
    off.disable_barbarian_research_prices_the_field();
    off.advanced_research(&mut off_game, 0, &plan);
    ai.advanced_research(&mut g, 0, &plan);
    assert_ne!(off_game.players[0].research.as_deref(), Some("machinery"));
    assert_eq!(g.players[0].research.as_deref(), Some("machinery"));
}

#[cfg(any())]
fn a_visible_raider_that_cannot_reach_a_city_does_not_preempt_science() {
    let (mut g, ai, _, _, raider) = board();
    g.relocate(raider, (10, 5));
    g.spawn_test_unit("scout", 0, (10, 6));
    assert!(g.player_can_see(0, (10, 5)));
    assert!(AdvancedAi::barbarian_field_quality_gap(&g, 0));
    assert!(!AdvancedAi::barbarian_field_attack_is_imminent(&g, 0));
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: g.turn,
    };
    ai.advanced_research(&mut g, 0, &plan);
    assert_ne!(g.players[0].research.as_deref(), Some("machinery"));
}

fn native_quote(g: &mut Game, tech: &str, cost: f64, progress: f64) {
    g.game_speed = crate::setup::GameSpeed::Online;
    Arc::make_mut(&mut g.host_observed).insert((5, 5));
    Arc::make_mut(&mut g.host_research_quotes)
        .entry(0)
        .or_default()
        .insert(
            Name::new(tech),
            HostResearchQuote {
                cost: Some(cost),
                progress: Some(progress),
            },
        );
}

#[cfg(any())]
fn a_longer_upgrade_path_cannot_hide_a_timely_native_reply() {
    let (mut g, ai, _, _, raider) = board();
    g.remove_unit(raider);
    g.spawn_test_unit("line_infantry", g.barb_pid.unwrap(), (6, 5));
    for _ in 0..4 {
        g.spawn_test_unit("crossbowman", 0, (5, 5));
    }
    assert_eq!(
        ai.barbarian_research_upgrade_goal(&g, 0).as_deref(),
        Some("ballistics")
    );

    let rate = AdvancedAi::empire_science(&g, 0);
    assert!(rate > 0.0);
    native_quote(&mut g, "ballistics", 2.0 * rate, 0.0);
    native_quote(&mut g, "metal_casting", 24.0 * rate, 0.0);
    native_quote(&mut g, "machinery", 9.0 * rate, 4.0 * rate);
    assert_eq!(
        ai.barbarian_research_upgrade_goal(&g, 0).as_deref(),
        Some("machinery")
    );

    // Incomplete observations cannot charge the cost of a missing node.
    Arc::make_mut(&mut g.host_research_quotes)
        .get_mut(&0)
        .unwrap()
        .remove(&crate::name!("metal_casting"));
    assert_eq!(
        ai.barbarian_research_upgrade_goal(&g, 0).as_deref(),
        Some("ballistics")
    );
}

#[cfg(any())]
fn a_damaged_city_still_under_fire_can_use_a_medium_native_reply() {
    let (mut g, ai, city, _, raider) = board();
    let rate = AdvancedAi::empire_science(&g, 0);
    assert!(rate > 0.0);
    native_quote(&mut g, "machinery", 19.0 * rate, 5.0 * rate);
    // The catapult's Trebuchet is the board's other upgrade. Unquoted, its
    // cost is a lower bound of zero and it would step in once Machinery is
    // priced out, so the host quotes it out of reach here.
    native_quote(&mut g, "military_engineering", 40.0 * rate, 0.0);
    assert!(ai.barbarian_research_upgrade_goal(&g, 0).is_none());
    g.cities.get_mut(&city).unwrap().hp = 120;
    assert!(AdvancedAi::barbarian_field_attack_is_imminent(&g, 0));
    assert_eq!(
        ai.barbarian_research_upgrade_goal(&g, 0).as_deref(),
        Some("machinery")
    );

    g.relocate(raider, (10, 5));
    g.spawn_test_unit("scout", 0, (10, 6));
    assert!(AdvancedAi::barbarian_field_quality_gap(&g, 0));
    assert!(ai.barbarian_research_upgrade_goal(&g, 0).is_none());
    g.relocate(raider, (6, 5));
    native_quote(&mut g, "machinery", 21.0 * rate, 0.0);
    assert!(ai.barbarian_research_upgrade_goal(&g, 0).is_none());
}

#[cfg(any())]
fn a_ready_religious_crossing_waits_only_for_a_direct_raider_threat() {
    let (mut g, _, _, _, raider) = field(2);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    ai.enable_barbarian_research_prices_the_field();
    ai.enable_religion_seat_charts_the_rivals();
    g.players[0].met.remove(&1);
    g.players[1].met.remove(&0);
    g.players[0].religion = Some("Buddhism".into());
    let ocean = (4, 5);
    g.map.tiles.get_mut(&ocean).unwrap().terrain = crate::name!("ocean");
    g.players[0].explored.insert(ocean);
    for site in [(5, 6), (6, 6)] {
        let uid = g.spawn_test_unit("missionary", 0, site);
        let spreader = g.units.get_mut(&uid).unwrap();
        spreader.religion = Some("Buddhism".into());
        spreader.charges = 3;
    }
    native_quote(&mut g, "machinery", 1.0, 0.0);
    g.board_written();
    let choose = |game: &Game| {
        let mut turn = game.clone();
        let plan = StrategicPlan {
            strategy: GrandStrategy::Religion,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 1,
            assessed_turn: game.turn,
        };
        ai.advanced_research(&mut turn, 0, &plan);
        turn.players[0].research.clone()
    };
    assert!(ai.religion_corps_needs_ocean(&g, 0));
    g.relocate(raider, (10, 5));
    g.spawn_test_unit("scout", 0, (10, 6));
    assert_eq!(choose(&g).as_deref(), Some("machinery"));
    g.players[0].techs.insert(crate::name!("buttress"));
    g.board_written();
    assert!(g.available_techs(0).contains(&crate::name!("cartography")));
    assert!(AdvancedAi::barbarian_field_quality_gap(&g, 0));
    assert!(!AdvancedAi::barbarian_field_attack_is_imminent(&g, 0));
    assert_eq!(choose(&g).as_deref(), Some("cartography"));
    let mut known = g.clone();
    known.players[0].met.insert(1);
    assert_eq!(choose(&known).as_deref(), Some("machinery"));
    g.relocate(raider, (6, 5));
    assert!(AdvancedAi::barbarian_field_attack_is_imminent(&g, 0));
    assert_eq!(choose(&g).as_deref(), Some("machinery"));
}
