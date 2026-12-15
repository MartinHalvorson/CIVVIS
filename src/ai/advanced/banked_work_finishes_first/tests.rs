use super::*;

fn unit(name: &str) -> Item {
    Item::Unit {
        unit: Name::new(name),
    }
}

/// A founded capital and a second city four or more tiles away, every owned
/// plot a bare grassland hill (a Mine apiece with Mining), four citizens a
/// city, no unit on the board, and both queues training a Warrior with
/// nothing paid. Returns the board and the capital.
fn empire() -> (Game, u32) {
    let mut game = Game::new_full(1, 24, 16, 936_221, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .expect("the player opens with a settler");
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    for uid in game.player_unit_ids(0) {
        game.remove_unit(uid);
    }
    let capital = game.player_city_ids(0)[0];
    let home = game.cities[&capital].pos;
    let sites: Vec<Pos> = game.map.tiles.keys().copied().collect();
    let mut second = None;
    for site in sites {
        if game.wdist(site, home) < 4 {
            continue;
        }
        let settler = game.spawn_unit("settler", 0, site);
        if game.apply(0, &Action::FoundCity { unit: settler }).is_ok() {
            second = game
                .player_city_ids(0)
                .into_iter()
                .find(|cid| game.cities[cid].pos == site);
            break;
        }
        game.remove_unit(settler);
    }
    let second = second.expect("a legal second site");
    game.players[0].techs.insert(crate::name!("mining"));
    for cid in [capital, second] {
        let center = game.cities[&cid].pos;
        let owned: Vec<Pos> = game.cities[&cid].owned_tiles.to_vec();
        for position in owned {
            if position == center || game.map.tiles[&position].district.is_some() {
                continue;
            }
            let tile = game.map.tiles.get_mut(&position).unwrap();
            tile.terrain = crate::name!("grassland");
            tile.hills = true;
            tile.feature = None;
            tile.resource = None;
            tile.improvement = None;
        }
        let city = game.cities.get_mut(&cid).unwrap();
        city.pop = 4;
        city.queue = vec![unit("warrior")];
        city.production = 0.0;
        city.production_progress.clear();
    }
    game.turn = 20;
    (game, capital)
}

fn armed() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.gold_buys_the_opening_builder = true;
    ai
}

fn plan(turn: u32) -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: turn,
        rush: false,
    }
}

/// Put `head` at the head of `city`'s queue with nothing paid, and `paid`
/// Production in the bank for `item`.
fn bank(g: &mut Game, city: u32, head: Item, item: &Item, paid: f64) {
    let c = g.cities.get_mut(&city).unwrap();
    c.queue = vec![head];
    c.production = 0.0;
    c.production_progress.clear();
    c.production_progress
        .insert(Game::item_progress_key(item), paid);
}

/// The Builder's cost and the capital's Production, with the fixture facts
/// the cases below lean on.
fn builder_cost_and_rate(g: &Game, city: u32) -> (f64, f64) {
    let cost = g.item_cost_for_city(0, city, &unit("builder"));
    let rate = g.city_yields(city).production;
    assert!(
        rate >= 1.0 && rate < 0.4 * cost,
        "fixture: the capital makes {rate} a turn against a Builder of {cost}"
    );
    (cost, rate)
}

#[cfg(any())]
fn a_builder_a_turn_from_done_takes_the_head_only_with_the_gene() {
    let (mut g, city) = empire();
    let builder = unit("builder");
    let (cost, _) = builder_cost_and_rate(&g, city);
    let banked = cost - 1.0;
    bank(&mut g, city, unit("warrior"), &builder, banked);
    assert!(
        g.can_produce(0, city, &builder),
        "fixture: a Builder trains"
    );
    assert!(BasicAi::has_builder_work(&g, 0), "fixture: land to improve");
    let plan = plan(g.turn);

    let mut off = AdvancedAi::new();
    assert!(!off.gold_buys_the_opening_builder, "off by default");
    let mut untouched = g.speculative_clone();
    off.claim_banked_work_finishes_first(&mut untouched, 0, &plan);
    assert_eq!(
        untouched.cities[&city].queue.first(),
        Some(&unit("warrior"))
    );

    let mut ai = armed();
    ai.claim_banked_work_finishes_first(&mut g, 0, &plan);
    assert_eq!(g.cities[&city].queue.first(), Some(&builder));
    // The modeled bank is counted once.
    assert_eq!(g.item_invested_production(city, &builder), banked);
}

#[cfg(any())]
fn a_builder_more_than_a_turn_from_done_waits() {
    let (mut g, city) = empire();
    let builder = unit("builder");
    let (cost, rate) = builder_cost_and_rate(&g, city);
    // Paid past half, with more than one turn's Production to go.
    bank(&mut g, city, unit("warrior"), &builder, cost - rate - 1.0);
    let plan = plan(g.turn);
    armed().claim_banked_work_finishes_first(&mut g, 0, &plan);
    assert_eq!(g.cities[&city].queue.first(), Some(&unit("warrior")));

    // And one a turn from done that holds under half its cost is a cheap
    // item, not paused work: nothing is claimed for it.
    let (mut g, city) = empire();
    bank(&mut g, city, unit("warrior"), &builder, 0.25 * cost);
    armed().claim_banked_work_finishes_first(&mut g, 0, &plan);
    assert_eq!(g.cities[&city].queue.first(), Some(&unit("warrior")));
}

#[cfg(any())]
fn a_threatened_struck_or_damaged_city_and_a_recovery_keep_their_heads() {
    let builder = unit("builder");
    for case in ["threatened", "struck", "damaged", "recovery"] {
        let (mut g, city) = empire();
        let (cost, _) = builder_cost_and_rate(&g, city);
        bank(&mut g, city, unit("warrior"), &builder, cost - 1.0);
        let mut plan = plan(g.turn);
        match case {
            "threatened" => plan.threatened_city = Some(city),
            "struck" => g.cities.get_mut(&city).unwrap().last_attacked = g.turn - 2,
            "damaged" => g.cities.get_mut(&city).unwrap().hp -= 5,
            _ => plan.strategy = GrandStrategy::Recovery,
        }
        armed().claim_banked_work_finishes_first(&mut g, 0, &plan);
        assert_eq!(
            g.cities[&city].queue.first(),
            Some(&unit("warrior")),
            "{case}"
        );
    }
}

#[cfg(any())]
fn a_settler_two_turns_from_done_takes_an_ordinary_head() {
    let settler = unit("settler");
    let builder = unit("builder");
    // The Settler's bank: a turn and a half of Production short of its cost.
    let banked_settler = |g: &Game, city: u32| {
        let cost = g.item_cost_for_city(0, city, &settler);
        let rate = g.city_yields(city).production;
        let banked = cost - 1.5 * rate;
        assert!(
            banked >= 0.5 * cost,
            "fixture: {banked} of {cost} is past half"
        );
        banked
    };

    // An unpaid Builder at the head yields to it.
    let (mut g, city) = empire();
    let banked = banked_settler(&g, city);
    bank(&mut g, city, builder.clone(), &settler, banked);
    assert!(
        g.can_produce(0, city, &settler),
        "fixture: a Settler trains"
    );
    let plan_wanting = plan(g.turn);
    armed().claim_banked_work_finishes_first(&mut g, 0, &plan_wanting);
    assert_eq!(g.cities[&city].queue.first(), Some(&settler));
    assert_eq!(g.item_invested_production(city, &settler), banked);

    // A soldier at the head does not.
    let (mut g, city) = empire();
    bank(&mut g, city, unit("warrior"), &settler, banked);
    armed().claim_banked_work_finishes_first(&mut g, 0, &plan_wanting);
    assert_eq!(g.cities[&city].queue.first(), Some(&unit("warrior")));

    // Nor does anything while a Settler of ours is already walking.
    let (mut g, city) = empire();
    bank(&mut g, city, builder.clone(), &settler, banked);
    let home = g.cities[&city].pos;
    g.spawn_unit("settler", 0, home);
    armed().claim_banked_work_finishes_first(&mut g, 0, &plan_wanting);
    assert_eq!(g.cities[&city].queue.first(), Some(&builder));

    // Nor once the plan's cities stand.
    let (mut g, city) = empire();
    bank(&mut g, city, builder.clone(), &settler, banked);
    let mut plan_full = plan(g.turn);
    plan_full.desired_cities = 2;
    armed().claim_banked_work_finishes_first(&mut g, 0, &plan_full);
    assert_eq!(g.cities[&city].queue.first(), Some(&builder));

    // Three turns out it waits.
    let (mut g, city) = empire();
    let cost = g.item_cost_for_city(0, city, &settler);
    let rate = g.city_yields(city).production;
    bank(&mut g, city, builder.clone(), &settler, cost - 2.5 * rate);
    armed().claim_banked_work_finishes_first(&mut g, 0, &plan_wanting);
    assert_eq!(g.cities[&city].queue.first(), Some(&builder));
}

#[cfg(any())]
fn a_bank_the_host_did_not_take_is_tried_once() {
    let (mut g, city) = empire();
    let builder = unit("builder");
    let (cost, _) = builder_cost_and_rate(&g, city);
    let banked = cost - 1.0;
    bank(&mut g, city, unit("warrior"), &builder, banked);
    let mut ai = armed();
    let mut plan = plan(g.turn);
    ai.claim_banked_work_finishes_first(&mut g, 0, &plan);
    assert_eq!(g.cities[&city].queue.first(), Some(&builder));

    // A later frame of the same turn asks again.
    bank(&mut g, city, unit("warrior"), &builder, banked);
    ai.claim_banked_work_finishes_first(&mut g, 0, &plan);
    assert_eq!(g.cities[&city].queue.first(), Some(&builder));

    // The next turn's board shows the same bank and another head: the order
    // was not taken, and the city is left alone.
    g.turn += 1;
    plan.assessed_turn = g.turn;
    bank(&mut g, city, unit("warrior"), &builder, banked);
    ai.claim_banked_work_finishes_first(&mut g, 0, &plan);
    assert_eq!(g.cities[&city].queue.first(), Some(&unit("warrior")));

    // Once the paid amount moves it is asked again.
    bank(&mut g, city, unit("warrior"), &builder, banked + 0.5);
    ai.claim_banked_work_finishes_first(&mut g, 0, &plan);
    assert_eq!(g.cities[&city].queue.first(), Some(&builder));
}

/// The owner's board: a mirrored capital whose build menu shows the Builder's
/// saved work and a one-turn quote, behind a fresh Monument.
#[cfg(any())]
fn a_mirrored_board_reads_the_hosts_saved_work_and_quote() {
    let builder = unit("builder");
    let monument = Item::Building {
        building: crate::name!("monument"),
    };
    let mirrored = |turns: f64| {
        let (mut g, city) = empire();
        let cost = g.item_cost_for_city(0, city, &builder);
        let saved = cost - 2.0;
        let c = g.cities.get_mut(&city).unwrap();
        c.queue = vec![monument.clone()];
        c.production = 1.0;
        c.production_progress.clear();
        let position = c.pos;
        std::sync::Arc::make_mut(&mut g.host_observed).insert(position);
        std::sync::Arc::make_mut(&mut g.host_buildable)
            .entry(city)
            .or_default()
            .insert(
                Game::production_block_key(&builder),
                crate::game::HostMenuEntry {
                    cost: Some(cost),
                    turns: Some(turns),
                },
            );
        std::sync::Arc::make_mut(&mut g.host_saved_work)
            .entry(city)
            .or_default()
            .insert(Game::item_progress_key(&builder), saved);
        (g, city, saved)
    };

    let (mut g, city, saved) = mirrored(1.0);
    let plan = plan(g.turn);
    armed().claim_banked_work_finishes_first(&mut g, 0, &plan);
    assert_eq!(g.cities[&city].queue.first(), Some(&builder));
    assert!(
        g.item_invested_production(city, &builder) >= saved,
        "the forecast counts the host's saved work"
    );

    // The host's own quote is the clock: three turns out, the Monument stays.
    let (mut g, city, _) = mirrored(3.0);
    armed().claim_banked_work_finishes_first(&mut g, 0, &plan);
    assert_eq!(g.cities[&city].queue.first(), Some(&monument));
}

#[cfg(any())]
fn a_settler_in_training_keeps_its_head_from_a_banked_builder() {
    let (mut g, city) = empire();
    let builder = unit("builder");
    let (cost, _) = builder_cost_and_rate(&g, city);
    bank(&mut g, city, unit("settler"), &builder, cost - 1.0);
    let mut ai = armed();
    let plan = plan(g.turn);
    ai.claim_banked_work_finishes_first(&mut g, 0, &plan);
    assert_eq!(
        g.cities[&city].queue.first(),
        Some(&unit("settler")),
        "the Settler keeps the head"
    );
    assert!(
        ai.banked_work_tried.is_empty(),
        "nothing was tried, so a later head is still asked"
    );
}
