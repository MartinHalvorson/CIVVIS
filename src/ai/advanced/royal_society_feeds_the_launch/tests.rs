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

#[cfg(any())]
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

#[cfg(any())]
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

#[cfg(any())]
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

#[cfg(any())]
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

#[cfg(any())]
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

#[cfg(any())]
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

#[cfg(any())]
fn planning_royal_society_preempts_routine_workshop_and_buys_two_builders_during_launch() {
    let (mut g, pad_city, plaza_city) = science_launch_board();
    for tech in ["mining", "apprenticeship", "industrialization"] {
        g.players[0].techs.insert(Name::new(tech));
    }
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
    g.cities.get_mut(&plaza_city).unwrap().queue = vec![Item::Building {
        building: crate::name!("workshop"),
    }];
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

    ai.claim_royal_society_launch(&mut g, 0, &plan);
    assert_eq!(
        g.cities[&plaza_city].queue.first(),
        Some(&Item::Building {
            building: crate::name!("royal_society")
        }),
        "planning seat claims fast Royal Society ahead of routine Workshop in Plaza city"
    );

    // Once Royal Society stands and Exoplanet is running, surplus Gold buys
    // up to two Builders across distinct nearby cities in one turn.
    g.cities
        .get_mut(&plaza_city)
        .unwrap()
        .buildings
        .push(crate::name!("royal_society"));
    g.cities.get_mut(&pad_city).unwrap().queue = vec![Item::Project {
        project: crate::name!("exoplanet_expedition"),
    }];
    g.players[0].gold = 3_000.0;
    g.players[0].gold_per_turn = 120.0;
    assert!(ai.buy_royal_society_builder(&mut g, 0, &plan));
    assert_eq!(
        builders_near_pad(&g, 0, g.cities[&pad_city].pos),
        2,
        "planning seat buys two Builders across distinct nearby cities during active launch"
    );
}

#[cfg(any())]
fn large_no_barbarians_planning_game_auto_arms_royal_society_launch() {
    let mut g = Game::new_full(6, 74, 46, 717_179, 250, 0, false);
    g.victory_conditions.science = true;
    g.players[0].techs.insert(crate::name!("chemistry"));
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    assert!(
        ai.royal_society_launch_active(&g, 0),
        "large No-Barbarians planning game should auto-arm Royal Society launch acceleration"
    );

    g.barb_pid = Some(6);
    assert!(
        !ai.royal_society_launch_active(&g, 0),
        "games with barbarians remain opt-in only"
    );
}

#[cfg(any())]
fn neediest_pad_feeds_second_active_spaceport_when_first_is_stocked() {
    let mut g = Game::new_full(2, 36, 20, 717_181, 250, 0, false);
    g.victory_conditions.science = true;
    g.players[0].techs = g.rules.techs.keys().copied().collect();
    g.players[0]
        .science_projects
        .insert("exoplanet_expedition".to_string());

    let pad1 = g.found_city_for(0, (4, 6), None);
    let pad2 = g.found_city_for(0, (24, 6), None);
    let pad1_pos = g.cities[&pad1].pos;
    let pad2_pos = g.cities[&pad2].pos;
    g.cities
        .get_mut(&pad1)
        .unwrap()
        .districts
        .insert(crate::name!("spaceport"), pad1_pos);
    g.cities
        .get_mut(&pad1)
        .unwrap()
        .buildings
        .push(crate::name!("royal_society"));
    g.cities
        .get_mut(&pad2)
        .unwrap()
        .districts
        .insert(crate::name!("spaceport"), pad2_pos);

    let laser = Item::Project {
        project: crate::name!("lagrange_laser_station"),
    };
    g.cities.get_mut(&pad1).unwrap().queue = vec![laser.clone()];
    g.cities.get_mut(&pad2).unwrap().queue = vec![laser];

    // Stock Pad #1 with 18 Builder charges nearby so Pad #1 is already full.
    for _ in 0..6 {
        let uid = g.spawn_test_unit("builder", 0, pad1_pos);
        g.units.get_mut(&uid).unwrap().charges = 3;
    }
    assert_eq!(builder_charges_near_pad(&g, 0, pad1_pos), 18);
    assert_eq!(builder_charges_near_pad(&g, 0, pad2_pos), 0);

    g.players[0].gold = 3_000.0;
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
    assert!(
        builders_near_pad(&g, 0, pad2_pos) >= 1,
        "planning seat must feed Pad #2 when Pad #1 is already at target charges"
    );
}

#[cfg(any())]
fn bbg_answering_domination_keeps_warlords_throne_as_royal_society_tier_one_step() {
    let mut opts = crate::game::GameOptions::new(2, 24, 16, 420_005, 250, 0);
    opts.base_ruleset = crate::setup::BaseRuleset::Bbg;
    let mut g = Game::new_with(opts);
    g.turn = 120;
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|u| g.units[u].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let cid = g.player_city_ids(0)[0];
    crate::game::install_test_district(&mut g, cid, "government_plaza");
    g.players[0].techs.insert(crate::name!("rocketry"));
    g.players[0]
        .civics
        .insert(crate::name!("political_philosophy"));
    let throne = Item::Building {
        building: crate::name!("warlords_throne"),
    };
    g.cities.get_mut(&cid).unwrap().queue = vec![throne.clone()];

    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_royal_society_feeds_the_launch();
    ai.enable_domination_joins_the_race();
    ai.science_drive = Some(crate::ai::advanced::science_victory_drive::ScienceDrive {
        since: 115,
        reviewed: 120,
        standing: crate::ai::advanced::science_victory_drive::ScienceStanding {
            own_science: 350.0,
            best_rival_science: 300.0,
            own_techs: 45,
            best_rival_techs: 44,
        },
        launch_city: Some(cid),
        assigned: false,
        answering: true,
    });
    assert!(
        ai.keep_royal_society_launch_item(&g, 0, cid, &throne),
        "BBG answering Domination seat must preserve Warlord's Throne as Tier-1 Plaza step toward Royal Society"
    );
}
