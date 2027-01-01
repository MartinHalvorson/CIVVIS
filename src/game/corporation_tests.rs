use super::*;

fn luxury_game() -> (Game, u32, Vec<Pos>) {
    let mut game = Game::new_full(2, 24, 16, 91_700, 200, 0, false);
    for tile in game.map.tiles.values_mut() {
        tile.resource = None;
        tile.improvement = None;
        tile.pillaged = false;
    }
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    let center = game.units[&settler].pos;
    game.found_city_for(0, center, None);
    let city = game.city_at(center).unwrap();
    let positions: Vec<Pos> = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .filter(|position| *position != center)
        .take(3)
        .collect();
    assert_eq!(positions.len(), 3);
    for position in &positions {
        let tile = game.map.tiles.get_mut(position).unwrap();
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.hills = false;
        tile.resource = Some(crate::name!("silk"));
        tile.improvement = Some(crate::name!("plantation"));
    }
    game.players[0].techs.insert(crate::name!("currency"));
    (game, city, positions)
}

fn industry_game() -> (Game, u32, Vec<Pos>) {
    let (mut game, city, positions) = luxury_game();
    game.game_modes.insert("monopolies".to_owned());
    (game, city, positions)
}

#[test]
fn stock_luxuries_supply_amenities_without_a_monopoly_or_industry() {
    let (mut game, city, positions) = luxury_game();
    assert!(!game.game_mode("monopolies"));
    assert_eq!(game.controlled_resource_count(0, "silk"), 3);
    assert!(game.empire_luxury_names(0).contains(&crate::name!("silk")));
    let amenities = game.city_luxury_amenities(&game.cities[&city]);
    assert!(amenities > 0);
    let first = "historic_moment:first_luxury_monopoly";
    let era = game.players[0].era_score;
    game.note_first_monopoly_moments();
    assert_eq!(game.monopoly_bonuses(0), (0.0, 0.0));
    assert_eq!(game.players[0].era_score, era);
    assert!(!game.players[0].counters.contains_key(first));
    assert!(game.query_memo.monopoly_context.borrow().is_none());
    let builder = game.spawn_unit("builder", 0, positions[0]);
    let order = Action::Improve {
        unit: builder,
        improvement: crate::name!("industry"),
    };
    assert!(!game
        .valid_improvements(0, positions[0])
        .contains(&crate::name!("industry")));
    assert!(game.apply(0, &order).is_err());
    assert_eq!(
        game.map.tiles[&positions[0]].improvement.as_deref(),
        Some("plantation")
    );

    let (mut enabled, city, positions) = industry_game();
    assert_eq!(
        enabled.city_luxury_amenities(&enabled.cities[&city]),
        amenities
    );
    assert_eq!(enabled.monopoly_bonuses(0), (25.0, 3.0));
    enabled.note_first_monopoly_moments();
    assert_eq!(enabled.players[0].counters.get(first), Some(&1));
    assert!(enabled.can_establish_industry(0, positions[0]));
}

#[test]
fn an_earned_merchant_can_retire_at_an_industry_before_general_recruitment() {
    let (mut game, city, positions) = industry_game();
    install_test_district(&mut game, city, "commercial_hub");
    let site = positions[0];
    game.map.tiles.get_mut(&site).unwrap().improvement = Some(crate::name!("industry"));
    game.players[0].techs.insert(crate::name!("economics"));
    let price = game.gp_cost(0, "merchant");
    game.players[0].gpp.insert("merchant".to_owned(), price);
    assert!(game.can_found_corporation(0, site));
    let mut ordinary = game.clone();
    ordinary.map.tiles.get_mut(&site).unwrap().pillaged = true;
    assert!(!ordinary.can_found_corporation(0, site));

    let ai = crate::ai::BasicAi::new();
    for board in [&mut game, &mut ordinary] {
        ai.research_without_government_with_pool(board, 0, None);
        assert_eq!(board.players[0].gp_claimed.get("merchant"), Some(&1));
        assert_eq!(board.players[0].gpp["merchant"], 0.0);
    }
    assert_eq!(
        game.map.tiles[&site].improvement.as_deref(),
        Some("corporation")
    );
    assert_eq!(
        ordinary.map.tiles[&site].improvement.as_deref(),
        Some("industry")
    );
}

#[test]
fn industry_corporation_and_products_form_one_playable_save_stable_chain() {
    let (mut game, city, positions) = industry_game();
    install_test_district(&mut game, city, "commercial_hub");
    install_test_district(&mut game, city, "harbor");
    let builder = game.spawn_unit("builder", 0, positions[0]);
    assert_eq!(game.controlled_resource_count(0, "silk"), 3);
    game.map.tiles.get_mut(&positions[2]).unwrap().improvement = None;
    assert_eq!(game.controlled_resource_count(0, "silk"), 2);
    assert!(game
        .valid_improvements(0, positions[0])
        .contains(&crate::name!("industry")));
    assert!(
        !game
            .valid_improvements(0, positions[2])
            .contains(&crate::name!("industry")),
        "the Industry must replace an existing resource improvement"
    );
    game.players[0].era_score = 0;
    game.apply(
        0,
        &Action::Improve {
            unit: builder,
            improvement: crate::name!("industry"),
        },
    )
    .unwrap();
    assert_eq!(
        game.map.tiles[&positions[0]].improvement.as_deref(),
        Some("industry")
    );
    assert_eq!(
        game.players[0].era_score, 6,
        "the world's first Industry and first luxury Monopoly are +3 each"
    );
    for moment in [
        "MOMENT_FIRST_INDUSTRY_IN_WORLD",
        "MOMENT_FIRST_LUXURY_RESOURCE_MONOPOLY_IN_WORLD",
    ] {
        assert_eq!(
            game.players[0]
                .counters
                .get(&format!("historic_moment_awards:{moment}")),
            Some(&1)
        );
    }
    assert!(!game
        .valid_improvements(0, positions[1])
        .contains(&crate::name!("industry")));

    let merchant_before = game.players[0].gpp.get("merchant").copied().unwrap_or(0.0);
    game.process_great_people(0);
    assert_eq!(
        game.players[0].gpp["merchant"],
        merchant_before + 2.0,
        "the active Commercial Hub and the Industry each grant one Merchant point"
    );

    game.players[0].techs.insert(crate::name!("economics"));
    let merchant_cost = game.gp_cost(0, "merchant");
    game.players[0]
        .gpp
        .insert("merchant".to_string(), merchant_cost);
    assert!(
        !game.can_found_corporation(0, positions[0]),
        "a Corporation always requires three connected copies"
    );
    game.map.tiles.get_mut(&positions[2]).unwrap().improvement = Some(crate::name!("plantation"));
    assert!(game.can_found_corporation(0, positions[0]));
    // A legacy board can have an Industry on the map with no mode set.
    let mut stock = game.clone();
    stock.game_modes.remove("monopolies");
    assert!(!stock.can_found_corporation(0, positions[0]));
    assert!(stock
        .apply(0, &Action::FoundCorporation { pos: positions[0] })
        .is_err());
    assert_eq!(stock.players[0].gpp["merchant"], merchant_cost);
    let gold_before = game.players[0].gold;
    let score_before = game.players[0].era_score;
    game.apply(0, &Action::FoundCorporation { pos: positions[0] })
        .unwrap();
    assert_eq!(
        game.players[0].gold, gold_before,
        "the retired Merchant's named effect is forgone"
    );
    assert_eq!(
        game.players[0].era_score - score_before,
        4,
        "the world's first Corporation is +3 and recruiting its Merchant is +1"
    );
    assert_eq!(
        game.players[0]
            .counters
            .get("historic_moment_awards:MOMENT_FIRST_CORPORATION_IN_WORLD"),
        Some(&1)
    );
    assert_eq!(
        game.map.tiles[&positions[0]].improvement.as_deref(),
        Some("corporation")
    );

    game.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("stock_exchange"));
    assert_eq!(game.product_capacity(&game.cities[&city]), 3);
    let product = Item::Product {
        product: crate::name!("silk"),
    };
    assert!(game.can_produce(0, city, &product));
    let mut stock = game.clone();
    stock.game_modes.remove("monopolies");
    assert_eq!(stock.product_capacity(&stock.cities[&city]), 0);
    assert!(!stock.can_produce(0, city, &product));
    assert!(stock
        .city_active_economic_improvement(&stock.cities[&city])
        .is_none());
    game.apply(
        0,
        &Action::Produce {
            city,
            item: product.clone(),
        },
    )
    .unwrap();
    game.cities.get_mut(&city).unwrap().production = 500.0;
    let culture_before = game.city_yields(city).culture;
    game.process_city(0, city);
    assert_eq!(game.cities[&city].products, vec!["silk"]);
    assert!(game.city_yields(city).culture > culture_before);
    assert!(game.tourism_per_turn(0) >= 1.0);

    game.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("seaport"));
    for _ in 1..5 {
        assert!(game.can_produce(0, city, &product));
        assert!(game.complete_item(0, city, &product));
    }
    assert_eq!(game.cities[&city].products.len(), 5);
    assert!(!game.can_produce(0, city, &product));

    let encoded = serde_json::to_value(&game).unwrap();
    let restored: Game = serde_json::from_value(encoded).unwrap();
    assert!(restored.game_mode("monopolies"));
    assert_eq!(restored.cities[&city].products.len(), 5);
    assert_eq!(
        restored.map.tiles[&positions[0]].improvement.as_deref(),
        Some("corporation")
    );
    assert_eq!(restored.product_capacity(&restored.cities[&city]), 6);
}

#[test]
fn products_move_between_exact_slots_and_pillaged_hosts_stop_their_effects() {
    let (mut game, origin, positions) = industry_game();
    install_test_district(&mut game, origin, "commercial_hub");
    game.map.tiles.get_mut(&positions[0]).unwrap().improvement = Some(crate::name!("corporation"));
    game.cities
        .get_mut(&origin)
        .unwrap()
        .buildings
        .push(crate::name!("stock_exchange"));
    game.cities
        .get_mut(&origin)
        .unwrap()
        .products
        .push("silk".to_string());

    let second_position = game
        .map
        .tiles
        .keys()
        .copied()
        .filter(|position| game.map.tiles[position].owner_city.is_none())
        .filter(|position| {
            game.rules.is_passable(&game.map.tiles[position])
                && !game.rules.is_water(&game.map.tiles[position])
        })
        .max_by_key(|position| game.wdist(game.cities[&origin].pos, *position))
        .unwrap();
    game.found_city_for(0, second_position, Some("Product Host".to_string()));
    let target = game.city_at(second_position).unwrap();
    install_test_district(&mut game, target, "harbor");
    game.cities
        .get_mut(&target)
        .unwrap()
        .buildings
        .push(crate::name!("seaport"));
    let mut stock = game.clone();
    stock.game_modes.remove("monopolies");
    assert!(stock.do_move_product(0, origin, target, "silk").is_err());
    assert_eq!(stock.cities[&origin].products.len(), 1);
    assert_eq!(
        stock.city_product_yields(&stock.cities[&origin]),
        Yields::default()
    );
    game.apply(
        0,
        &Action::MoveProduct {
            from: origin,
            to: target,
            product: crate::name!("silk"),
        },
    )
    .unwrap();
    assert!(game.cities[&origin].products.is_empty());
    assert_eq!(game.cities[&target].products, vec!["silk"]);

    let active = game.city_yields(target).culture;
    game.cities
        .get_mut(&target)
        .unwrap()
        .pillaged_buildings
        .insert(crate::name!("seaport"));
    assert_eq!(game.product_capacity(&game.cities[&target]), 0);
    assert!(game.city_yields(target).culture < active);
    assert!(
        game.do_move_product(0, target, origin, "silk").is_ok(),
        "an inactive Product remains movable into a valid open slot"
    );
}

#[test]
fn an_empty_product_shelf_still_gets_the_local_industry_and_corporation() {
    let (mut game, origin, positions) = industry_game();
    let city = &game.cities[&origin];
    assert!(game.housed_products(city).is_empty());
    assert_eq!(game.city_product_yields(city), Yields::default());
    assert_eq!(
        game.city_resource_industry_effects(city),
        ResourceIndustryEffects::default()
    );
    for (improvement, scale) in [
        (crate::name!("industry"), 1.0),
        (crate::name!("corporation"), 2.0),
    ] {
        let tile = game.map.tiles.get_mut(&positions[0]).unwrap();
        tile.improvement = Some(improvement);
        tile.pillaged = false;
        let mut expected = ResourceIndustryEffects::default();
        expected.add_scaled(game.rules.resources["silk"].industry_effects, scale);
        assert_ne!(expected, ResourceIndustryEffects::default());
        assert_eq!(
            game.city_resource_industry_effects(&game.cities[&origin]),
            expected
        );
        game.map.tiles.get_mut(&positions[0]).unwrap().pillaged = true;
        assert_eq!(
            game.city_resource_industry_effects(&game.cities[&origin]),
            ResourceIndustryEffects::default()
        );
    }
}

#[test]
fn housed_products_keep_the_same_prefix_as_hosts_and_districts_are_pillaged() {
    let (mut game, origin, _) = industry_game();
    let hub = install_test_district(&mut game, origin, "commercial_hub");
    let harbor = install_test_district(&mut game, origin, "harbor");
    let exchange = crate::name!("stock_exchange");
    let port = crate::name!("seaport");
    let city = game.cities.get_mut(&origin).unwrap();
    city.buildings
        .extend([crate::name!("monument"), exchange, port]);
    let products = ["silk", "salt", "spices", "salt", "silk", "silk"].map(String::from);
    for damage in 0..16 {
        game.map.tiles.get_mut(&hub).unwrap().pillaged = damage & 1 != 0;
        game.map.tiles.get_mut(&harbor).unwrap().pillaged = damage & 2 != 0;
        let city = game.cities.get_mut(&origin).unwrap();
        city.pillaged_buildings.clear();
        if damage & 4 != 0 {
            city.pillaged_buildings.insert(exchange);
        }
        if damage & 8 != 0 {
            city.pillaged_buildings.insert(port);
        }
        // The district's own mark stops nothing in it.
        let capacity = 3 * (usize::from(damage & 4 == 0) + usize::from(damage & 8 == 0));
        for count in 0..=products.len() {
            game.cities.get_mut(&origin).unwrap().products = products[..count].to_vec();
            let city = &game.cities[&origin];
            assert_eq!(game.product_capacity(city), capacity);
            assert_eq!(game.housed_products(city), &products[..count.min(capacity)]);
            let mut yields = Yields::default();
            let mut effects = ResourceIndustryEffects::default();
            for name in products.iter().take(count).take(capacity) {
                let resource = &game.rules.resources[name.as_str()];
                yields.add(resource.product_yields);
                effects.add_scaled(resource.product_effects, 1.0);
            }
            assert_eq!(game.city_product_yields(city), yields);
            assert_eq!(game.city_resource_industry_effects(city), effects);
            assert_eq!(city.products, products[..count]);
        }
    }
}

#[test]
fn monopoly_thresholds_and_industry_multiplier_match_civilopedia_formula() {
    let mut game = Game::new_full(3, 24, 16, 91_701, 200, 0, false);
    game.game_modes.insert("monopolies".to_owned());
    for pid in 0..3 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.found_city_for(pid, game.units[&settler].pos, None);
    }
    for tile in game.map.tiles.values_mut() {
        tile.resource = None;
        tile.improvement = None;
    }
    let owned: Vec<Pos> = game
        .cities
        .values()
        .filter(|city| city.owner == 0)
        .flat_map(|city| city.owned_tiles.iter().copied())
        .filter(|position| game.city_at(*position).is_none())
        .take(3)
        .collect();
    assert_eq!(owned.len(), 3);
    for position in &owned {
        let tile = game.map.tiles.get_mut(position).unwrap();
        tile.resource = Some(crate::name!("wine"));
        tile.improvement = Some(crate::name!("plantation"));
    }
    let rival_copy = game
        .cities
        .values()
        .find(|city| city.owner == 1)
        .unwrap()
        .owned_tiles
        .iter()
        .copied()
        .find(|position| game.city_at(*position).is_none())
        .unwrap();
    {
        let tile = game.map.tiles.get_mut(&rival_copy).unwrap();
        tile.resource = Some(crate::name!("wine"));
        tile.improvement = Some(crate::name!("plantation"));
    }
    let uncontrolled = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|position| game.map.tiles[position].owner_city.is_none())
        .unwrap();
    game.map.tiles.get_mut(&uncontrolled).unwrap().resource = Some(crate::name!("wine"));
    assert_eq!(game.monopoly_bonuses(0), (5.0, 3.0));
    game.map.tiles.get_mut(&owned[0]).unwrap().improvement = Some(crate::name!("industry"));
    assert_eq!(game.monopoly_bonuses(0), (5.0, 9.0));
    game.map.tiles.get_mut(&uncontrolled).unwrap().resource = None;
    assert_eq!(game.monopoly_bonuses(0).0, 10.0, "three of four is 75%");
    game.map.tiles.get_mut(&rival_copy).unwrap().resource = None;
    assert_eq!(game.monopoly_bonuses(0).0, 25.0, "three of three is 100%");
    game.note_first_monopoly_moments();
    game.note_first_monopoly_moments();
    let first = "historic_moment:first_luxury_monopoly";
    assert_eq!(game.players[0].counters.get(first), Some(&1));
    assert!(!game.players[1].counters.contains_key(first));
    assert!(!game.players[2].counters.contains_key(first));
}

#[test]
fn an_industry_on_cocoa_houses_people_and_a_corporation_houses_twice_as_many() {
    let (mut game, city, positions) = industry_game();
    let cocoa = crate::name!("cocoa");
    let housed = game.rules.resources[&cocoa].industry_effects.housing;
    assert!(housed > 0.0);
    let mut housing = |improvement| {
        let tile = game.map.tiles.get_mut(&positions[0]).unwrap();
        tile.resource = Some(cocoa);
        tile.improvement = Some(improvement);
        game.city_housing_sources(&game.cities[&city]).other
    };
    let plantation = housing(crate::name!("plantation"));
    assert_eq!(housing(crate::name!("industry")) - plantation, housed);
    assert_eq!(
        housing(crate::name!("corporation")) - plantation,
        2.0 * housed
    );
}

#[test]
fn unimproved_suzerained_city_state_luxuries_qualify_corporations_and_takeovers() {
    let mut game = Game::new_full(2, 32, 20, 91_704, 200, 1, false);
    game.game_modes.insert("monopolies".to_owned());
    let minor = game.players.iter().find(|p| p.is_city_state()).unwrap().id;
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
        tile.pillaged = false;
    }
    for seat in [0, 1] {
        let settler = game
            .player_unit_ids(seat)
            .into_iter()
            .find(|uid| game.units[uid].kind == "settler")
            .unwrap();
        let pos = game.units[&settler].pos;
        game.found_city_for(seat, pos, None);
    }
    let own_city = game.player_city_ids(0)[0];
    install_test_district(&mut game, own_city, "commercial_hub");
    let own_plots: Vec<Pos> = game.cities[&own_city]
        .owned_tiles
        .iter()
        .copied()
        .filter(|&p| p != game.cities[&own_city].pos && game.map.tiles[&p].district.is_none())
        .take(2)
        .collect();
    assert_eq!(own_plots.len(), 2);
    game.map.tiles.get_mut(&own_plots[0]).unwrap().resource = Some(crate::name!("silk"));
    game.map.tiles.get_mut(&own_plots[0]).unwrap().improvement = Some(crate::name!("industry"));
    game.map.tiles.get_mut(&own_plots[1]).unwrap().resource = Some(crate::name!("silk"));
    game.map.tiles.get_mut(&own_plots[1]).unwrap().improvement = Some(crate::name!("plantation"));

    let minor_city = game.player_city_ids(minor)[0];
    let minor_plot = game.cities[&minor_city]
        .owned_tiles
        .iter()
        .copied()
        .find(|&p| p != game.cities[&minor_city].pos)
        .unwrap();
    game.map.tiles.get_mut(&minor_plot).unwrap().resource = Some(crate::name!("silk"));
    // Deliberately unimproved on the city-state's land (`1c5030`, `307e30`).
    game.map.tiles.get_mut(&minor_plot).unwrap().improvement = None;

    game.players[0].techs.insert(crate::name!("currency"));
    game.players[0].techs.insert(crate::name!("economics"));
    let price = game.gp_cost(0, "merchant");
    game.players[0].gpp.insert("merchant".to_owned(), price);
    game.board_written();

    assert_eq!(game.monopoly_controlled_resource_count(0, "silk"), 2);
    assert!(!game.can_found_corporation(0, own_plots[0]));

    game.players[0].envoys.retain(|(at, _)| *at != minor);
    game.players[0].envoys.push((minor, 3));
    game.board_written();

    assert_eq!(game.monopoly_controlled_resource_count(0, "silk"), 3);
    assert!(game.can_found_corporation(0, own_plots[0]));

    // Submerged city-state copies do not count.
    game.map.tiles.get_mut(&minor_plot).unwrap().submerged = true;
    game.board_written();
    assert_eq!(game.monopoly_controlled_resource_count(0, "silk"), 2);
    assert!(!game.can_found_corporation(0, own_plots[0]));
}
