use super::*;

/// One major, our capital founded at turn 20 at population 3 with every unit
/// removed, a bank of `gold` and a zero income. Returns the game and the
/// capital.
fn young_empire(gold: f64) -> Option<(Game, u32)> {
    let mut game = Game::new_full(1, 32, 20, 936_222, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")?;
    game.apply(0, &Action::FoundCity { unit: settler }).ok()?;
    for uid in game.player_unit_ids(0) {
        game.remove_unit(uid);
    }
    let capital = game.player_city_ids(0)[0];
    game.turn = 20;
    game.cities.get_mut(&capital).unwrap().pop = 3;
    game.players[0].gold = gold;
    game.players[0].gold_per_turn = 0.0;
    Some((game, capital))
}

fn armed() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_gold_buys_the_opening_builder();
    ai
}

fn builders(game: &Game) -> usize {
    game.player_unit_ids(0)
        .into_iter()
        .filter(|uid| game.units[uid].kind == "builder")
        .count()
}

/// A bank that covers the Builder above the floor buys it with the gene on
/// and is untouched with it off.
#[cfg(any())]
fn a_builderless_opening_buys_its_builder() {
    let Some((game, capital)) = young_empire(2_000.0) else {
        panic!("fixture: a young empire");
    };
    assert!(
        game.unit_purchase_cost(0, capital, "builder", "gold")
            .is_some(),
        "fixture: the capital can buy a Builder"
    );

    let stock = AdvancedAi::new();
    let mut off = game.clone();
    let plan = stock.assess(&off, 0);
    assert!(!stock.opening_builder_purchase(&mut off, 0, &plan));
    assert_eq!(builders(&off), 0);
    assert_eq!(off.players[0].gold, game.players[0].gold);

    let ai = armed();
    let mut on = game.clone();
    let plan = ai.assess(&on, 0);
    assert!(ai.opening_builder_purchase(&mut on, 0, &plan));
    assert_eq!(builders(&on), 1, "on: one Builder bought");
    assert!(on.players[0].gold < game.players[0].gold, "on: Gold spent");

    // One Builder afield closes the window: no second purchase.
    let plan = ai.assess(&on, 0);
    assert!(!ai.opening_builder_purchase(&mut on, 0, &plan));
    assert_eq!(builders(&on), 1);
}

/// An empty bank buys nothing, and the window shuts at the standard turn
/// limit.
#[cfg(any())]
fn the_purchase_needs_the_gold_and_the_opening() {
    let ai = armed();
    let Some((mut poor, _)) = young_empire(0.0) else {
        panic!("fixture: a young empire");
    };
    let plan = ai.assess(&poor, 0);
    assert!(!ai.opening_builder_purchase(&mut poor, 0, &plan));
    assert_eq!(builders(&poor), 0);

    let Some((mut late, _)) = young_empire(2_000.0) else {
        panic!("fixture: a young empire");
    };
    late.turn = late.standard_duration(OPENING_BUILDER_END_STANDARD);
    let plan = ai.assess(&late, 0);
    assert!(!ai.opening_builder_purchase_open(&late, 0, &plan));
    assert!(!ai.opening_builder_purchase(&mut late, 0, &plan));
    assert_eq!(builders(&late), 0);
}

#[cfg(any())]
fn gold_buys_the_opening_builder_is_a_native_opt_in_off_in_both_controllers() {
    super::super::test_support::opt_in_off_in_both_controllers(
        "gold-buys-the-opening-builder",
        |ai| ai.gold_buys_the_opening_builder,
    );
}

/// A Builder its city finishes next turn is not bought; one with several
/// turns left still is.
#[cfg(any())]
fn a_builder_landing_next_turn_is_not_bought() {
    let Some((game, capital)) = young_empire(2_000.0) else {
        panic!("fixture: a young empire");
    };
    let builder = Item::Unit {
        unit: crate::name!("builder"),
    };
    let cost = game.item_cost_for_city(0, capital, &builder);
    let rate = game.city_yields(capital).production;
    assert!(
        rate > 0.0 && cost > 2.0 * rate,
        "fixture: a Builder takes several turns"
    );
    let ai = armed();

    let mut almost = game.clone();
    {
        let city = almost.cities.get_mut(&capital).unwrap();
        city.queue = vec![builder.clone()];
        city.production = cost - rate * 0.5;
    }
    let plan = ai.assess(&almost, 0);
    assert!(
        !ai.opening_builder_purchase(&mut almost, 0, &plan),
        "it lands next turn"
    );
    assert_eq!(almost.players[0].gold, game.players[0].gold);

    let mut early = game.clone();
    {
        let city = early.cities.get_mut(&capital).unwrap();
        city.queue = vec![builder];
        city.production = 0.0;
    }
    let plan = ai.assess(&early, 0);
    assert!(
        ai.opening_builder_purchase(&mut early, 0, &plan),
        "several turns left: buy"
    );
}

#[cfg(any())]
fn fogged_barbarian_raider_does_not_block_opening_builder_purchase() {
    let mut game = Game::new_full(1, 32, 20, 936_222, 200, 0, true);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .expect("fixture: settler");
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    for uid in game.player_unit_ids(0) {
        game.remove_unit(uid);
    }
    let barb = game.barb_pid.expect("fixture: barbarians");
    for uid in game.player_unit_ids(barb) {
        game.remove_unit(uid);
    }
    game.barb_camps.clear();
    let capital = game.player_city_ids(0)[0];
    let home = game.cities[&capital].pos;
    game.turn = 20;
    game.cities.get_mut(&capital).unwrap().pop = 3;
    game.players[0].gold = 2_000.0;
    game.players[0].gold_per_turn = 0.0;

    let visible = game.player_vision_frame(0);
    let fogged = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|pos| {
            game.wdist(*pos, home) <= crate::ai::HOME_THREAT_RADIUS
                && !game.sees(&visible, *pos)
                && !game.rules.is_water(&game.map.tiles[pos])
                && game.rules.is_passable(&game.map.tiles[pos])
        })
        .expect("fixture: fogged land tile inside HOME_THREAT_RADIUS");
    let near = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|pos| {
            game.wdist(*pos, home) == 2
                && game.sees(&visible, *pos)
                && !game.rules.is_water(&game.map.tiles[pos])
                && game.rules.is_passable(&game.map.tiles[pos])
        })
        .expect("fixture: visible land tile two from the capital");

    let ai = armed();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: game.turn,
    };

    let mut seen_game = game.clone();
    seen_game.spawn_unit("warrior", barb, near);
    assert!(
        !ai.opening_builder_purchase(&mut seen_game, 0, &plan),
        "a visible barbarian raider in the home ring blocks opening Builder purchase"
    );

    game.spawn_unit("warrior", barb, fogged);
    assert!(
        ai.opening_builder_purchase(&mut game, 0, &plan),
        "an unseen barbarian raider in fog must not block opening Builder purchase"
    );
}
