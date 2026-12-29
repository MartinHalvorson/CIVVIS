//! A pillaged Spaceport's repair, as the host's queue shows it.

use super::*;

#[cfg(any())]
fn the_cap_leaves_a_spaceports_own_repair_alone() {
    let mut game = Game::new_full(1, 20, 14, 71_001, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let city = game.player_city_ids(0)[0];
    let pos = *game.cities[&city]
        .owned_tiles
        .iter()
        .find(|pos| **pos != game.cities[&city].pos)
        .unwrap();
    let pad = crate::name!("spaceport");
    game.players[0].techs.insert(crate::name!("rocketry"));
    // The host repairs a district by producing it at its plot.
    let head = Item::District { district: pad, pos };
    game.cities.get_mut(&city).unwrap().queue = vec![head.clone()];

    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: game.turn,
    };
    let ai = AdvancedAi::targeting(VictoryTarget::Science);

    game.cities
        .get_mut(&city)
        .unwrap()
        .districts
        .insert(pad, pos);
    let tile = game.map.tiles.get_mut(&pos).unwrap();
    tile.district = Some(pad);
    tile.pillaged = true;
    assert!(!ai
        .science_spaceport_retained_cities(&game, 0)
        .contains(&city));
    ai.rebalance_science_spaceport_queues(&mut game, 0, &plan);
    assert_eq!(game.cities[&city].queue.first(), Some(&head));
}

#[cfg(any())]
fn space_race_production_schedules_launch_before_rebalance_and_preserves_frozen_parity() {
    let mut game = Game::new_full(1, 28, 18, 71_009, 250, 0, false);
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(uid);
    }
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
    }
    game.current = 0;
    game.players[0].techs.extend([
        crate::name!("rocketry"),
        crate::name!("satellites"),
        crate::name!("nanotechnology"),
    ]);
    game.players[0]
        .science_projects
        .insert("launch_earth_satellite".into());
    game.players[0]
        .science_projects
        .insert("launch_moon_landing".into());

    let pillaged_pad_city = game.found_city_for(0, (4, 6), None);
    let healthy_pad_city = game.found_city_for(0, (12, 6), None);
    let third_pad_city = game.found_city_for(0, (20, 6), None);

    let pillaged_pos =
        crate::game::install_test_district(&mut game, pillaged_pad_city, "spaceport");
    game.map.tiles.get_mut(&pillaged_pos).unwrap().pillaged = true;
    crate::game::install_test_district(&mut game, healthy_pad_city, "spaceport");

    let third_site = game.cities[&third_pad_city]
        .owned_tiles
        .iter()
        .copied()
        .find(|p| *p != game.cities[&third_pad_city].pos && game.map.tiles[p].district.is_none())
        .unwrap();
    let third_pad = Item::District {
        district: crate::name!("spaceport"),
        pos: third_site,
    };
    game.cities.get_mut(&third_pad_city).unwrap().queue = vec![third_pad.clone()];
    game.board_written();

    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: game.turn,
    };
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    assert_eq!(
        ai.science_spaceport_target(&game, 0),
        2,
        "fixture: target is 2 before launch_mars_colony is queued"
    );

    // Both standing pads count, including the one awaiting repair.
    assert!(ai.science_spaceport_retained_cities(&game, 0).is_empty());

    // Planning seat schedules `launch_mars_colony` first (raising target to 3),
    // so `third_pad_city` keeps its third Spaceport without excess-pad thrash.
    let mut live = game.clone();
    ai.space_race_production(&mut live, 0, &plan);
    assert_eq!(
        ai.science_spaceport_retained_cities(&live, 0),
        BTreeSet::from([third_pad_city])
    );
    assert_eq!(
        live.cities[&healthy_pad_city].queue.first(),
        Some(&Item::Project {
            project: crate::name!("launch_mars_colony")
        })
    );
    assert_eq!(
        live.cities[&third_pad_city].queue.first(),
        Some(&third_pad),
        "planning seat retains third Spaceport once Mars Colony is scheduled"
    );

    // Frozen rival chair preserves historical rebalance-before-schedule order.
    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    let mut frozen_g = game;
    frozen.space_race_production(&mut frozen_g, 0, &plan);
    assert_ne!(
        frozen_g.cities[&third_pad_city].queue.first(),
        Some(&third_pad),
        "frozen rival chair preserves pre-fix rebalance-first replacement"
    );
}

#[cfg(any())]
fn admitted_spaceport_keeps_value_in_recovery_while_threatened_and_frozen_yield() {
    let mut game = Game::new_full(2, 28, 18, 71_017, 250, 0, false);
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(uid);
    }
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
    }
    game.current = 0;
    game.max_turns = 100_000;
    game.turn = 200;
    game.players[0].techs.extend([
        crate::name!("rocketry"),
        crate::name!("satellites"),
        crate::name!("writing"),
    ]);
    game.players[0]
        .science_projects
        .insert("launch_earth_satellite".into());

    let first_city = game.found_city_for(0, (4, 6), None);
    let second_city = game.found_city_for(0, (12, 6), None);
    crate::game::install_test_district(&mut game, first_city, "spaceport");
    crate::game::install_test_district(&mut game, second_city, "campus");
    crate::game::install_test_district(&mut game, second_city, "industrial_zone");
    game.cities
        .get_mut(&second_city)
        .unwrap()
        .buildings
        .extend([
            crate::name!("library"),
            crate::name!("university"),
            crate::name!("workshop"),
            crate::name!("factory"),
        ]);
    game.cities.get_mut(&second_city).unwrap().pop = 12;
    std::sync::Arc::make_mut(&mut game.observed_city_yield_adjustments).insert(
        second_city,
        crate::rules::Yields {
            production: 80.0,
            ..Default::default()
        },
    );
    // Field enough land defenders that `strategic_land_force_gap` is closed so
    // `campus_research_grants` scores positively and genuinely competes with
    // the admitted Spaceport (mirroring live Ålesund in Recovery).
    for offset in 0..6 {
        game.spawn_test_unit("infantry", 0, (4 + offset, 8));
    }

    let pad_site = game.cities[&second_city]
        .owned_tiles
        .iter()
        .copied()
        .find(|p| *p != game.cities[&second_city].pos && game.map.tiles[p].district.is_none())
        .expect("open tile for second Spaceport");
    let second_pad = Item::District {
        district: crate::name!("spaceport"),
        pos: pad_site,
    };
    let grants = Item::Project {
        project: crate::name!("campus_research_grants"),
    };
    game.cities.get_mut(&second_city).unwrap().queue = vec![second_pad.clone()];
    game.board_written();

    let recovery = StrategicPlan {
        strategy: GrandStrategy::Recovery,
        target_player: Some(1),
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: game.turn,
    };
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    let counts = ai.counts(&game, 0);
    assert!(
        ai.science_spaceport_city_is_admitted(&game, 0, second_city),
        "fixture requires second_city to be an admitted Spaceport city"
    );

    let pad_score = ai.production_value(&game, 0, second_city, &second_pad, &recovery, &counts);
    let grants_score = ai.production_value(&game, 0, second_city, &grants, &recovery, &counts);
    assert!(
        grants_score > 0.0 && pad_score > grants_score && pad_score > 50.0,
        "safe admitted Spaceport in Recovery must outscore positive Campus Research Grants ({pad_score:.1} vs {grants_score:.1})"
    );

    // A directly threatened city drops the Spaceport boost so defenses win.
    let threatened_recovery = StrategicPlan {
        threatened_city: Some(second_city),
        ..recovery.clone()
    };
    let threatened_score = ai.production_value(
        &game,
        0,
        second_city,
        &second_pad,
        &threatened_recovery,
        &counts,
    );
    assert!(
        threatened_score <= 0.0,
        "threatened city must not force Spaceport priority over defenses: {threatened_score:.1}"
    );

    // Frozen rivals keep the historical 0.0 Spaceport value in Recovery.
    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    let frozen_score =
        frozen.production_value(&game, 0, second_city, &second_pad, &recovery, &counts);
    assert!(
        frozen_score <= 0.0,
        "frozen rival chair retains historical Recovery Spaceport score: {frozen_score:.1}"
    );
}

#[cfg(any())]
fn large_science_empire_stages_third_pad_at_moon_and_fourth_at_exoplanet() {
    let mut g = Game::new_full(2, 48, 30, 71_031, 250, 0, false);
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.hills = false;
    }
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for i in 0..8 {
        let q = 4 + (i % 4) * 8;
        let r = 4 + (i / 4) * 10;
        g.found_city_for(0, (q, r), None);
    }
    g.found_city_for(1, (34, 22), None);
    g.players[0].techs.extend([
        crate::name!("rocketry"),
        crate::name!("satellites"),
        crate::name!("nanotechnology"),
        crate::name!("smart_materials"),
    ]);
    g.players[0]
        .science_projects
        .insert("launch_earth_satellite".into());
    g.players[0]
        .science_projects
        .insert("launch_moon_landing".into());
    g.board_written();

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_science_victory_drive_2();
    assert_eq!(
        ai.science_spaceport_target(&g, 0),
        3,
        "8-city Science empire stages 3rd pad as soon as Moon Landing is underway/done"
    );

    g.players[0]
        .science_projects
        .insert("launch_mars_colony".into());
    g.players[0]
        .science_projects
        .insert("exoplanet_expedition".into());
    assert_eq!(
        ai.science_spaceport_target(&g, 0),
        4,
        "8-city Science empire opens a 4th pad for parallel Laser Stations once Exoplanet launches"
    );

    // Adaptive `civvis` seat driving Science keeps post-Rocketry endgame research active.
    let mut adaptive = AdvancedAi::new();
    adaptive.enable_science_victory_drive_2();
    adaptive.enable_lane_space_race();
    g.players[0].science_projects.clear();
    g.players[0]
        .techs
        .retain(|t| *t == crate::name!("rocketry"));
    adaptive.maintain_science_drive(&g, 0);
    // Once committed via space_race_lane or science_drive, endgame research aims at Satellites.
    g.players[0]
        .science_projects
        .insert("launch_earth_satellite".into());
    adaptive.maintain_science_drive(&g, 0);
    assert_eq!(
        adaptive.science_endgame_research_goal(&g, 0),
        Some("satellites"),
        "adaptive Science driver continues straight to Satellites right after Rocketry"
    );
}
