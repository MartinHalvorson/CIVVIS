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
        rush: false,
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
        rush: false,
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
