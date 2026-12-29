use super::*;

fn bombard_seat() -> (Game, u32, Item) {
    let mut game = Game::new_full(2, 26, 16, 74_110, 250, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|id| game.units[id].kind == "settler")
        .unwrap();
    game.found_city_for(0, game.units[&settler].pos, None);
    game.players[0].civ = "Egypt".to_string();
    game.players[0].techs.insert(crate::name!("metal_casting"));
    let city = game.player_city_ids(0)[0];
    let item = Item::Unit {
        unit: crate::name!("bombard"),
    };
    (game, city, item)
}

#[cfg(any())]
fn native_unit_price_controls_eligibility_and_the_material_committed() {
    let (mut game, city, item) = bombard_seat();
    game.players[0]
        .strategic_resources
        .insert(crate::name!("niter"), 10.0);
    assert!(!game.can_produce(0, city, &item));
    game.replace_host_unit_resource_prices(
        [(city, [(Game::production_block_key(&item), 10.0)].into())].into(),
    );
    assert!(game.can_produce(0, city, &item));
    assert!(game.commit_unit_resource(0, city, &item));
    assert_eq!(game.strategic_stockpile(0, crate::name!("niter")), 0.0);
    assert!(game.unit_resource_is_committed(city, &item));
    assert!(
        game.commit_unit_resource(0, city, &item),
        "resuming the same order must not charge twice"
    );
    assert_eq!(game.strategic_stockpile(0, crate::name!("niter")), 0.0);
}

#[cfg(any())]
fn native_formation_price_is_a_complete_bill_and_stays_city_specific() {
    let (mut game, city, item) = bombard_seat();
    let corps = Item::Formation {
        unit: crate::name!("bombard"),
        formation: 1,
    };
    let army = Item::Formation {
        unit: crate::name!("bombard"),
        formation: 2,
    };
    game.replace_host_unit_resource_prices(
        [(
            city,
            [
                (Game::production_block_key(&item), 10.0),
                (Game::production_block_key(&corps), 18.0),
                (Game::production_block_key(&army), 25.0),
            ]
            .into(),
        )]
        .into(),
    );
    assert_eq!(game.unit_resource_cost(city, &corps), 18.0);
    assert_eq!(game.unit_resource_cost(city, &army), 25.0);
    game.players[0]
        .strategic_resources
        .insert(crate::name!("niter"), 18.0);
    assert!(game.commit_unit_resource(0, city, &corps));
    assert_eq!(game.strategic_stockpile(0, crate::name!("niter")), 0.0);
    game.replace_host_unit_resource_prices(
        [(
            city + 100,
            [(Game::production_block_key(&item), 1.0)].into(),
        )]
        .into(),
    );
    assert_eq!(game.unit_resource_cost(city, &item), 20.0);
}

#[cfg(any())]
fn online_scales_each_base_bill_and_keeps_the_hosts_exact_offer() {
    let (mut game, city, item) = bombard_seat();
    game.game_speed = GameSpeed::Online;
    for (kind, expected) in [
        ("warrior", 0.0),
        ("destroyer", 1.0),
        ("hypaspist", 2.0),
        ("legion", 5.0),
        ("bombard", 10.0),
    ] {
        let unit = Item::Unit {
            unit: Name::new(kind),
        };
        assert_eq!(game.unit_resource_cost(city, &unit), expected, "{kind}");
    }
    let stock = crate::name!("niter");
    game.players[0].strategic_resources.insert(stock, 9.0);
    assert!(!game.can_produce(0, city, &item));
    game.players[0].strategic_resources.insert(stock, 10.0);
    assert!(game.can_produce(0, city, &item));

    game.replace_host_unit_resource_prices(
        [(city, [(Game::production_block_key(&item), 9.0)].into())].into(),
    );
    assert!(game.commit_unit_resource(0, city, &item));
    assert_eq!(game.strategic_stockpile(0, stock), 1.0);
}

#[cfg(any())]
fn the_seaport_discounts_only_naval_formations_and_rounds_up() {
    let (mut game, city, _) = bombard_seat();
    game.game_speed = GameSpeed::Online;
    let naval = |formation| Item::Formation {
        unit: crate::name!("frigate"),
        formation,
    };
    assert_eq!(game.unit_resource_cost(city, &naval(1)), 20.0);
    assert_eq!(game.unit_resource_cost(city, &naval(2)), 30.0);
    assert_eq!(game.item_cost_for_city(0, city, &naval(1)), 280.0);
    assert_eq!(game.item_cost_for_city(0, city, &naval(2)), 420.0);
    let harbor = install_test_district(&mut game, city, "harbor");
    game.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("seaport"));
    assert_eq!(game.unit_resource_cost(city, &naval(1)), 15.0);
    assert_eq!(game.unit_resource_cost(city, &naval(2)), 23.0);
    assert_eq!(game.item_cost_for_city(0, city, &naval(1)), 210.0);
    assert_eq!(game.item_cost_for_city(0, city, &naval(2)), 315.0);
    let armada = Item::Formation {
        unit: crate::name!("destroyer"),
        formation: 2,
    };
    assert_eq!(game.unit_resource_cost(city, &armada), 3.0);
    let army = Item::Formation {
        unit: crate::name!("bombard"),
        formation: 2,
    };
    assert_eq!(game.unit_resource_cost(city, &army), 30.0);
    assert_eq!(
        game.item_cost_for_city(0, city, &army),
        3.0 * game.game_speed.scale(game.rules.units["bombard"].cost)
    );
    game.map.tiles.get_mut(&harbor).unwrap().pillaged = true;
    game.pillage_buildings(city, [crate::name!("seaport")]);
    assert_eq!(game.unit_resource_cost(city, &naval(2)), 30.0);
    assert_eq!(game.item_cost_for_city(0, city, &naval(2)), 420.0);
}

#[cfg(any())]
fn the_academy_changes_the_queue_price_once_and_respects_an_explicit_quote() {
    let (mut g, cid, _) = bombard_seat();
    g.game_speed = GameSpeed::Online;
    install_test_district(&mut g, cid, "encampment");
    let unit = crate::name!("skirmisher");
    let single = Item::Unit { unit };
    let corps = Item::Formation { unit, formation: 1 };
    let army = Item::Formation { unit, formation: 2 };
    assert_eq!(g.item_cost_for_city(0, cid, &army), 225.0);
    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(crate::name!("military_academy"));
    assert_eq!(g.item_cost_for_city(0, cid, &single), 75.0);
    assert_eq!(g.item_cost_for_city(0, cid, &corps), 113.0);
    assert_eq!(g.item_cost_for_city(0, cid, &army), 169.0);
    let ordinary = g.item_prod_mult(0, cid, Some(&single));
    assert_eq!(g.item_prod_mult(0, cid, Some(&army)), ordinary);

    let quote = HostMenuEntry {
        cost: Some(225.0),
        turns: Some(11.0),
    };
    g.replace_host_menus(
        [(cid, [(Game::production_block_key(&army), quote)].into())].into(),
        Default::default(),
        Default::default(),
    );
    assert_eq!(g.item_cost_for_city(0, cid, &army), 225.0);
    assert_eq!(g.item_cost_for_city(0, cid, &corps), 113.0);
    assert_eq!(g.item_prod_mult(0, cid, Some(&army)), ordinary);
}

#[cfg(any())]
fn zero_is_a_price_but_invalid_and_absent_readings_use_the_rules() {
    let (mut game, city, item) = bombard_seat();
    game.replace_host_unit_resource_prices(
        [(city, [(Game::production_block_key(&item), 0.0)].into())].into(),
    );
    assert!(game.can_produce(0, city, &item));
    assert!(game.commit_unit_resource(0, city, &item));
    assert_eq!(game.strategic_stockpile(0, crate::name!("niter")), 0.0);
    for invalid in [-1.0, f64::NAN, f64::INFINITY] {
        game.replace_host_unit_resource_prices(
            [(city, [(Game::production_block_key(&item), invalid)].into())].into(),
        );
        assert_eq!(game.unit_resource_cost(city, &item), 20.0);
        assert!(!game.can_produce(0, city, &item));
    }
    game.replace_host_unit_resource_prices(BTreeMap::new());
    assert_eq!(game.unit_resource_cost(city, &item), 20.0);
}
