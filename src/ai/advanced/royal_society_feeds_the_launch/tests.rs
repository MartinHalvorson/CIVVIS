use super::*;

fn science_launch_board() -> (Game, u32, u32) {
    let mut g = Game::new_full(2, 38, 24, 717_171, 250, 0, false);
    g.game_speed = crate::setup::GameSpeed::Online;
    g.victory_conditions.science = true;
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.cities.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.owner_city = None;
        tile.district = None;
        tile.improvement = None;
        tile.wonder = None;
    }
    for tech in [
        "chemistry",
        "rocketry",
        "satellites",
        "nanotechnology",
        "smart_materials",
    ] {
        g.players[0].techs.insert(Name::new(tech));
    }
    g.players[0].civics.insert(crate::name!("class_struggle"));
    g.players[0].government = Some("communism".to_string());
    let pad_city = g.found_city_for(0, (8, 6), None);
    let plaza_city = g.found_city_for(0, (13, 6), None);
    for cid in [pad_city, plaza_city] {
        g.cities.get_mut(&cid).unwrap().pop = 10;
    }
    g.cities
        .get_mut(&pad_city)
        .unwrap()
        .districts
        .insert(crate::name!("spaceport"), (9, 6));
    g.map.tiles.get_mut(&(9, 6)).unwrap().district = Some(crate::name!("spaceport"));
    g.map.tiles.get_mut(&(9, 6)).unwrap().owner_city = Some(pad_city);

    g.cities
        .get_mut(&plaza_city)
        .unwrap()
        .districts
        .insert(crate::name!("government_plaza"), (14, 6));
    g.map.tiles.get_mut(&(14, 6)).unwrap().district = Some(crate::name!("government_plaza"));
    g.map.tiles.get_mut(&(14, 6)).unwrap().owner_city = Some(plaza_city);
    g.cities
        .get_mut(&plaza_city)
        .unwrap()
        .buildings
        .push(crate::name!("audience_chamber"));
    g.cities
        .get_mut(&plaza_city)
        .unwrap()
        .buildings
        .push(crate::name!("intelligence_agency"));
    (g, pad_city, plaza_city)
}

#[test]
fn gene_ships_off_registers_and_toggles() {
    let ai = AdvancedAi::new();
    assert!(!ai.royal_society_feeds_the_launch);
    assert!(super::super::GENES.iter().any(|gene| gene.opt_in()
        && gene.tag == "royal-society-feeds-the-launch"
        && gene.field == "royal_society_feeds_the_launch"));
    let mut on = AdvancedAi::new();
    on.enable_royal_society_feeds_the_launch();
    assert!(on.royal_society_feeds_the_launch);
    on.disable_royal_society_feeds_the_launch();
    assert!(!on.royal_society_feeds_the_launch);
}

#[test]
fn claims_royal_society_for_science_seat_and_is_noop_when_off() {
    let (mut g, _pad_city, plaza_city) = science_launch_board();
    // Give plaza_city plenty of production so Royal Society finishes promptly.
    for dx in -1..=1 {
        for dy in -1..=1 {
            if let Some(tile) = g.map.tiles.get_mut(&(13 + dx, 6 + dy)) {
                tile.hills = true;
                tile.improvement = Some(crate::name!("mine"));
            }
        }
    }
    g.cities
        .get_mut(&plaza_city)
        .unwrap()
        .districts
        .insert(crate::name!("industrial_zone"), (12, 6));
    g.map.tiles.get_mut(&(12, 6)).unwrap().district = Some(crate::name!("industrial_zone"));
    g.map.tiles.get_mut(&(12, 6)).unwrap().owner_city = Some(plaza_city);
    for b in ["workshop", "factory", "coal_power_plant"] {
        g.cities
            .get_mut(&plaza_city)
            .unwrap()
            .buildings
            .push(Name::new(b));
    }
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 2,
        assessed_turn: g.turn,
    };

    let off = AdvancedAi::targeting(VictoryTarget::Science);
    off.claim_royal_society_launch(&mut g, 0, &plan);
    assert!(
        g.cities[&plaza_city].queue.is_empty(),
        "exact no-op when off"
    );

    let mut on = AdvancedAi::targeting(VictoryTarget::Science);
    on.enable_royal_society_feeds_the_launch();
    on.claim_royal_society_launch(&mut g, 0, &plan);
    assert_eq!(
        g.cities[&plaza_city].queue.first(),
        Some(&Item::Building {
            building: crate::name!("royal_society")
        })
    );
    assert!(on.royal_society_reserves_space_crew(&g, 0));
}

#[test]
fn buys_builder_near_spaceport_once_royal_society_stands() {
    let (mut g, pad_city, plaza_city) = science_launch_board();
    g.cities
        .get_mut(&plaza_city)
        .unwrap()
        .buildings
        .push(crate::name!("royal_society"));
    g.players[0].gold = 1_500.0;
    g.players[0].gold_per_turn = 100.0;
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 2,
        assessed_turn: g.turn,
    };

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_royal_society_feeds_the_launch();
    assert!(ai.buy_royal_society_builder(&mut g, 0, &plan));
    assert_eq!(
        builders_near_pad(&g, 0, g.cities[&pad_city].pos),
        1,
        "Builder bought near the Spaceport to feed Royal Society"
    );
}

#[test]
fn buys_with_monumentality_faith_first_and_prefers_liang_city_and_counts_charges() {
    let (mut g, _pad_city, plaza_city) = science_launch_board();
    g.cities
        .get_mut(&plaza_city)
        .unwrap()
        .buildings
        .push(crate::name!("royal_society"));
    g.turn = 40;
    // Establish Liang in plaza_city (distance 5 from pad at (9,6) vs pad_city distance 1).
    // Place a third city slightly closer (3 tiles from pad) with Liang established so
    // Liang's -4 effective distance beats pad_city (dist 1 vs 3 - 4 = -1).
    let liang_city = g.found_city_for(0, (11, 6), None);
    g.cities.get_mut(&liang_city).unwrap().pop = 8;
    g.players[0].governor_roster.insert(
        "liang".to_string(),
        crate::game::GovernorState {
            city: Some(liang_city),
            assigned_turn: 10,
            disabled_until: 0,
            promotions: BTreeSet::new(),
        },
    );
    // Enable Monumentality Golden Age so Builders are purchasable with Faith.
    g.players[0].age = "golden".to_string();
    g.players[0].dedications.insert("monumentality".to_string());
    g.players[0].faith = 1_000.0;
    g.players[0].gold = 1_500.0;
    g.players[0].gold_per_turn = 100.0;

    // Stage three 1-charge Builders near the pad (only 3 charges < 12 target):
    // charge-based sizing must still buy a fresh launch Builder.
    for pos in [(8, 7), (9, 7), (10, 7)] {
        let uid = g.spawn_unit("builder", 0, pos);
        g.units.get_mut(&uid).unwrap().charges = 1;
    }

    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: g.turn,
    };
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_royal_society_feeds_the_launch();

    assert!(ai.buy_royal_society_builder(&mut g, 0, &plan));
    assert!(
        g.players[0].faith < 1_000.0,
        "Monumentality Faith should be spent before Gold"
    );
    assert_eq!(
        g.players[0].gold, 1_500.0,
        "Gold should remain untouched when Monumentality Faith pays"
    );
    let bought = g
        .units
        .values()
        .find(|u| u.owner == 0 && u.kind == "builder" && u.pos == g.cities[&liang_city].pos)
        .expect("Builder should spawn in Liang's established city");
    assert!(
        bought.charges >= 4,
        "Liang's established city grants an extra Builder charge"
    );

    // Once >= 12 Builder charges stand near the pad, stop buying.
    for pos in [(8, 5), (9, 5), (10, 5)] {
        let uid = g.spawn_unit("builder", 0, pos);
        g.units.get_mut(&uid).unwrap().charges = 4;
    }
    assert!(
        !ai.buy_royal_society_builder(&mut g, 0, &plan),
        "must stop buying once staged charges reach target"
    );
}

#[test]
fn city_safe_for_royal_society_ignores_fogged_enemies() {
    let mut g = Game::new_full(2, 24, 16, 619_202, 250, 0, false);
    g.units.clear();
    g.barb_camps.clear();
    let cid = g.found_city_for(0, (4, 4), None);
    g.found_city_for(1, (18, 10), None);
    g.at_war.insert((0, 1));
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: g.turn,
    };
    let enemy_pos = (8, 4);
    g.spawn_unit("warrior", 1, enemy_pos);
    let visible = g.player_vision_frame(0);
    assert!(
        !g.sees(&visible, enemy_pos),
        "fixture: enemy within ROYAL_SOCIETY_THREAT_RADIUS must be in fog"
    );
    assert!(
        city_safe_for_royal_society(&g, 0, cid, &plan),
        "fogged enemy must not block Royal Society Builder safety check"
    );
    // Once a friendly scout reveals the enemy, the city is no longer safe.
    g.spawn_unit("scout", 0, (7, 4));
    assert!(
        !city_safe_for_royal_society(&g, 0, cid, &plan),
        "visible enemy within threat radius must mark the city unsafe"
    );
}

#[test]
fn support_builder_defers_to_near_done_head_with_frozen_parity() {
    let (mut g, pad_city, plaza_city) = science_launch_board();
    g.players[0].techs.insert(crate::name!("sanitation"));
    g.cities
        .get_mut(&plaza_city)
        .unwrap()
        .buildings
        .push(crate::name!("royal_society"));
    g.cities.get_mut(&pad_city).unwrap().queue = vec![Item::Project {
        project: crate::name!("launch_earth_satellite"),
    }];
    for pos in [(12, 6), (13, 5), (13, 7)] {
        if let Some(tile) = g.map.tiles.get_mut(&pos) {
            tile.hills = true;
            tile.improvement = Some(crate::name!("mine"));
        }
    }
    let sewer = Item::Building {
        building: crate::name!("sewer"),
    };
    let builder = Item::Unit {
        unit: crate::name!("builder"),
    };
    assert!(g.can_produce(0, plaza_city, &sewer));
    assert!(g.can_produce(0, plaza_city, &builder));
    let prod = g.city_yields(plaza_city).production.max(1.0);
    let cost = g.item_cost_for_city(0, plaza_city, &sewer);
    assert!(
        cost > prod * 1.5 + 1.0,
        "fixture: sewer must take more than 1.5 turns from zero"
    );
    {
        let city = g.cities.get_mut(&plaza_city).unwrap();
        city.queue = vec![sewer.clone()];
        city.production = cost - prod * 1.5;
    }

    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 2,
        assessed_turn: g.turn,
    };
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_royal_society_feeds_the_launch();
    ai.enable_near_done_work_finishes();
    assert!(ai.near_done_head_holds(&g, 0, plaza_city, &plan, &sewer));
    assert!(!is_protected_head(&g, 0, plaza_city, &sewer));

    let mut live = g.clone();
    ai.claim_royal_society_launch(&mut live, 0, &plan);
    assert_eq!(
        live.cities[&plaza_city].queue.first(),
        Some(&sewer),
        "planning Science seat must let a near-done head finish before claiming a launch Builder"
    );

    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    let mut frozen_g = g;
    frozen.claim_royal_society_launch(&mut frozen_g, 0, &plan);
    assert_eq!(
        frozen_g.cities[&plaza_city].queue.first(),
        Some(&builder),
        "frozen rival chair preserves pre-fix launch Builder displacement"
    );
}

#[test]
fn royal_society_scales_multi_pad_crew_prebuilds_and_scales_for_two_pads() {
    // 1. Spaceport under construction (finishing <= 8 turns) with Royal Society standing.
    let (mut g, pad_city, plaza_city) = science_launch_board();
    g.cities
        .get_mut(&pad_city)
        .unwrap()
        .districts
        .remove(&crate::name!("spaceport"));
    g.map.tiles.get_mut(&(9, 6)).unwrap().district = None;
    g.cities
        .get_mut(&plaza_city)
        .unwrap()
        .buildings
        .push(crate::name!("royal_society"));
    let spaceport = Item::District {
        district: crate::name!("spaceport"),
        pos: (9, 6),
    };
    let builder = Item::Unit {
        unit: crate::name!("builder"),
    };
    let sp_cost = g.item_cost_for_city(0, pad_city, &spaceport);
    std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        pad_city,
        crate::rules::Yields {
            production: 100.0,
            ..Default::default()
        },
    );
    std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        plaza_city,
        crate::rules::Yields {
            production: 60.0,
            ..Default::default()
        },
    );
    {
        let c = g.cities.get_mut(&pad_city).unwrap();
        c.queue = vec![spaceport];
        c.production = (sp_cost - 400.0).max(0.0);
    }
    g.board_written();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: g.turn,
    };

    let mut off = AdvancedAi::targeting(VictoryTarget::Science);
    off.enable_royal_society_feeds_the_launch();
    let mut off_g = g.clone();
    off.claim_royal_society_launch(&mut off_g, 0, &plan);
    assert!(
        off_g.cities[&plaza_city].queue.is_empty(),
        "gene off waits until the Spaceport finishes before pre-training launch Builders"
    );

    let mut on = AdvancedAi::targeting(VictoryTarget::Science);
    on.enable_royal_society_scales_multi_pad_crew();
    let mut on_g = g.clone();
    on.claim_royal_society_launch(&mut on_g, 0, &plan);
    assert_eq!(
        on_g.cities[&plaza_city].queue.first(),
        Some(&builder),
        "gene on pre-trains a launch Builder while the Spaceport finishes within 8 turns"
    );

    // 2. Two standing Spaceports with 12 charges already staged -> target scales to 24.
    let (mut g2, pad1, plaza2) = science_launch_board();
    g2.cities
        .get_mut(&plaza2)
        .unwrap()
        .buildings
        .push(crate::name!("royal_society"));
    let pad2 = g2.found_city_for(0, (8, 12), None);
    g2.cities.get_mut(&pad2).unwrap().pop = 10;
    g2.cities
        .get_mut(&pad2)
        .unwrap()
        .districts
        .insert(crate::name!("spaceport"), (9, 12));
    g2.map.tiles.get_mut(&(9, 12)).unwrap().district = Some(crate::name!("spaceport"));
    g2.map.tiles.get_mut(&(9, 12)).unwrap().owner_city = Some(pad2);
    let support2 = g2.found_city_for(0, (6, 10), None);
    g2.cities.get_mut(&support2).unwrap().pop = 10;
    for cid in [plaza2, support2] {
        std::sync::Arc::make_mut(&mut g2.observed_city_yield_adjustments).insert(
            cid,
            crate::rules::Yields {
                production: 60.0,
                ..Default::default()
            },
        );
    }
    g2.cities.get_mut(&pad1).unwrap().queue = vec![Item::Project {
        project: crate::name!("launch_earth_satellite"),
    }];
    // Stage 12 charges near pad1 (enough for single-pad stock target 12, short of 24).
    for pos in [(8, 5), (9, 5), (10, 5)] {
        let uid = g2.spawn_unit("builder", 0, pos);
        g2.units.get_mut(&uid).unwrap().charges = 4;
    }
    g2.board_written();

    let mut off2 = g2.clone();
    off.claim_royal_society_launch(&mut off2, 0, &plan);
    assert!(
        off2.cities[&plaza2].queue.is_empty() && off2.cities[&support2].queue.is_empty(),
        "gene off stops at 12 staged charges even with 2 Spaceports"
    );

    let mut on2 = g2;
    on.claim_royal_society_launch(&mut on2, 0, &plan);
    assert_eq!(on2.cities[&plaza2].queue.first(), Some(&builder));
    assert_eq!(
        on2.cities[&support2].queue.first(),
        Some(&builder),
        "gene on scales to 24 target charges for 2 Spaceports and trains 2 support cities in parallel"
    );
}
