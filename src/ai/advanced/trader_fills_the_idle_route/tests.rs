use super::*;

/// One major with two cities 4-15 tiles apart (a domestic route), Foreign
/// Trade known (one route slot), every unit removed, the capital's queue
/// cleared and the turn past the opening. Returns the game and the capital.
pub(super) fn two_city_trade_empire() -> Option<(Game, u32)> {
    trade_empire_with_players(1)
}

fn trade_empire_with_players(players: usize) -> Option<(Game, u32)> {
    let mut game = Game::new_full(players, 32, 20, 936_223, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")?;
    game.apply(0, &Action::FoundCity { unit: settler }).ok()?;
    let capital = game.player_city_ids(0)[0];
    let home = game.cities[&capital].pos;
    let mut sites: Vec<Pos> = game
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| {
            (5..=10).contains(&game.wdist(**pos, home))
                && tile.owner_city.is_none()
                && game.rules.is_passable(tile)
                && !game.rules.is_water(tile)
        })
        .map(|(pos, _)| *pos)
        .collect();
    sites.sort();
    let second = game.spawn_test_unit("settler", 0, *sites.first()?);
    game.current = 0;
    game.apply(0, &Action::FoundCity { unit: second }).ok()?;
    for uid in game.player_unit_ids(0) {
        game.remove_unit(uid);
    }
    game.players[0].civics.insert(crate::name!("foreign_trade"));
    game.turn = 60;
    for cid in game.player_city_ids(0) {
        game.cities.get_mut(&cid).unwrap().queue.clear();
    }
    let trader = trader();
    (game.trade_capacity(0) > 0 && game.can_produce(0, capital, &trader)).then_some((game, capital))
}

fn armed() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_trader_fills_the_idle_route();
    ai
}

fn trader() -> Item {
    Item::Unit {
        unit: crate::name!("trader"),
    }
}

fn unit(name: &str) -> Item {
    Item::Unit {
        unit: Name::new(name),
    }
}

fn heads(game: &Game) -> Vec<Option<Item>> {
    game.player_city_ids(0)
        .into_iter()
        .map(|cid| game.cities[&cid].queue.first().cloned())
        .collect()
}

fn set_all(game: &mut Game, item: Item) {
    for cid in game.player_city_ids(0) {
        game.cities.get_mut(&cid).unwrap().queue = vec![item.clone()];
    }
}

/// The blocked case: every city training a routine Warrior at peace with a
/// route slot empty. On, exactly one city puts a Trader first; off, nothing
/// moves; with the slot filled by a Trader in training, nothing moves either.
#[cfg(any())]
fn an_empty_slot_claims_one_trader_over_a_routine_unit() {
    let Some((mut game, _capital)) = two_city_trade_empire() else {
        panic!("fixture: two cities and a trade slot");
    };
    set_all(&mut game, unit("warrior"));
    assert!(
        AdvancedAi::empty_trade_slots(&game, 0, None) > 0,
        "fixture: a slot stands empty"
    );

    let stock = AdvancedAi::new();
    let mut off = game.clone();
    let plan = stock.assess(&off, 0);
    stock.claim_trader_for_idle_route(&mut off, 0, &plan);
    assert!(
        heads(&off)
            .iter()
            .all(|head| *head == Some(unit("warrior"))),
        "off: no claim"
    );

    let ai = armed();
    let mut on = game.clone();
    let plan = ai.assess(&on, 0);
    ai.claim_trader_for_idle_route(&mut on, 0, &plan);
    let traders = heads(&on)
        .iter()
        .filter(|head| **head == Some(trader()))
        .count();
    assert_eq!(traders, 1, "one Trader for one empty slot");
    assert_eq!(
        AdvancedAi::empty_trade_slots(&on, 0, None),
        0,
        "the slot is answered"
    );

    // A second pass claims nothing more: the queued Trader answers the slot.
    let plan = ai.assess(&on, 0);
    ai.claim_trader_for_idle_route(&mut on, 0, &plan);
    let again = heads(&on)
        .iter()
        .filter(|head| **head == Some(trader()))
        .count();
    assert_eq!(again, 1, "no second Trader for the same slot");

    // The claimed Trader holds against the governor's rescoring while its
    // slot is empty, and a Trader afield closes the slot.
    let claimed = on
        .player_city_ids(0)
        .into_iter()
        .find(|cid| on.cities[cid].queue.first() == Some(&trader()))
        .unwrap();
    let plan = ai.assess(&on, 0);
    assert!(ai.idle_route_trader_holds(&on, 0, claimed, &plan, &trader()));
    let mut afield = game.clone();
    let home = afield.cities[&claimed].pos;
    afield.spawn_test_unit("trader", 0, home);
    assert_eq!(
        AdvancedAi::empty_trade_slots(&afield, 0, None),
        0,
        "a Trader afield fills it"
    );
    let plan = ai.assess(&afield, 0);
    ai.claim_trader_for_idle_route(&mut afield, 0, &plan);
    assert!(
        heads(&afield)
            .iter()
            .all(|head| *head == Some(unit("warrior"))),
        "no claim"
    );
}

/// A Settler, a Builder, Walls and a freshly attacked city keep their queues.
#[cfg(any())]
fn settlers_builders_walls_and_attacked_cities_keep_their_queues() {
    let Some((game, _capital)) = two_city_trade_empire() else {
        panic!("fixture: two cities and a trade slot");
    };
    let ai = armed();
    for keep in [unit("settler"), unit("builder")] {
        let mut busy = game.clone();
        set_all(&mut busy, keep.clone());
        let plan = ai.assess(&busy, 0);
        ai.claim_trader_for_idle_route(&mut busy, 0, &plan);
        assert!(
            heads(&busy).iter().all(|head| *head == Some(keep.clone())),
            "{keep:?} stays"
        );
    }
    let walls = Item::Building {
        building: crate::name!("walls"),
    };
    let mut walled = game.clone();
    set_all(&mut walled, walls.clone());
    if walled
        .player_city_ids(0)
        .into_iter()
        .all(|cid| walled.can_produce(0, cid, &walls))
    {
        let plan = ai.assess(&walled, 0);
        ai.claim_trader_for_idle_route(&mut walled, 0, &plan);
        assert!(
            heads(&walled)
                .iter()
                .all(|head| *head == Some(walls.clone())),
            "Walls stay"
        );
    }
    let mut attacked = game.clone();
    set_all(&mut attacked, unit("warrior"));
    let turn = attacked.turn;
    for cid in attacked.player_city_ids(0) {
        attacked.cities.get_mut(&cid).unwrap().last_attacked = turn;
    }
    let plan = ai.assess(&attacked, 0);
    ai.claim_trader_for_idle_route(&mut attacked, 0, &plan);
    assert!(
        heads(&attacked)
            .iter()
            .all(|head| *head == Some(unit("warrior"))),
        "attacked: no claim"
    );
}

/// The gene is registered and off by default.
#[cfg(any())]
fn the_gene_is_registered_and_off_by_default() {
    let gene = crate::ai::advanced::gene("trader-fills-the-idle-route").expect("registered");
    assert_eq!(gene.field, "trader_fills_the_idle_route");
    assert!(!AdvancedAi::new().trader_fills_the_idle_route);
    assert!(armed().trader_fills_the_idle_route);
}

#[cfg(any())]
fn a_paid_first_workshop_keeps_its_queue_without_blocking_other_trade_origins() {
    let (mut g, capital) = trade_empire_with_players(3).expect("three-player fixture");
    let city_ids = g.player_city_ids(0);
    let other = *city_ids.iter().find(|&&cid| cid != capital).unwrap();
    g.game_speed = crate::setup::GameSpeed::Online;
    g.difficulty = "deity".into();
    g.victory_conditions = crate::game::VictoryConditions::parse("domination,score").unwrap();
    g.map_script = crate::setup::MapScript::Pangaea;
    g.host_observed = std::sync::Arc::new(g.map.tiles.keys().copied().collect());
    g.players[0].techs.insert(crate::name!("apprenticeship"));
    g.players[0].gold_per_turn = 10.0;
    std::sync::Arc::make_mut(&mut g.observed_trade_capacity).insert(0, 2);
    g.routes.push(crate::game::TradeRoute {
        origin: capital,
        dest: other,
        owner: 0,
        ends: 150,
    });
    crate::game::install_test_district(&mut g, capital, "industrial_zone");
    let workshop = Item::Building {
        building: crate::name!("workshop"),
    };
    g.cities.get_mut(&capital).unwrap().queue = vec![workshop.clone()];
    g.cities.get_mut(&capital).unwrap().production = 16.0;
    g.cities.get_mut(&other).unwrap().queue = vec![unit("warrior")];
    let workshop_key = Game::production_block_key(&workshop);
    let trader_key = Game::production_block_key(&trader());
    let menu = std::sync::Arc::make_mut(&mut g.host_buildable);
    menu.entry(capital).or_default().insert(
        workshop_key.clone(),
        crate::game::HostMenuEntry {
            cost: Some(97.0),
            turns: Some(6.0),
        },
    );
    for (cid, turns) in [(capital, 3.0), (other, 4.0)] {
        menu.entry(cid).or_default().insert(
            trader_key.clone(),
            crate::game::HostMenuEntry {
                cost: Some(40.0),
                turns: Some(turns),
            },
        );
    }

    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_trader_fills_the_idle_route();
    ai.enable_industrial_zone_claims_the_producer_queue();
    let mut plan = ai.assess(&g, 0);
    plan.strategy = GrandStrategy::Conquest;
    plan.threatened_city = None;
    let read =
        |g: &Game, at_war| ai.first_workshop_keeps_trade_queue(g, 0, &plan, &city_ids, at_war);
    assert_eq!(read(&g, false), Some(capital));

    let mut fresh = g.clone();
    fresh.cities.get_mut(&capital).unwrap().production = 0.0;
    assert_eq!(read(&fresh, false), None);

    let mut slow = g.clone();
    std::sync::Arc::make_mut(&mut slow.host_buildable)
        .get_mut(&capital)
        .unwrap()
        .get_mut(&workshop_key)
        .unwrap()
        .turns = Some(7.0);
    assert_eq!(read(&slow, false), None);
    assert_eq!(read(&g, true), None);
    let mut no_route = g.clone();
    no_route.routes.clear();
    assert_eq!(read(&no_route, false), None);
    let mut deficit = g.clone();
    deficit.players[0].gold_per_turn = -1.0;
    assert_eq!(read(&deficit, false), None);
    let mut already = g.clone();
    already
        .cities
        .get_mut(&other)
        .unwrap()
        .buildings
        .push(crate::name!("workshop"));
    assert_eq!(read(&already, false), None);

    ai.claim_trader_for_idle_route(&mut g, 0, &plan);
    assert_eq!(g.cities[&capital].queue.first(), Some(&workshop));
    assert_eq!(g.cities[&other].queue.first(), Some(&trader()));
}

#[cfg(any())]
fn idle_route_trader_skips_near_done_head_and_keeps_frozen_parity() {
    let Some((mut game, capital)) = two_city_trade_empire() else {
        panic!("fixture: two cities and a trade slot");
    };
    let other = game
        .player_city_ids(0)
        .into_iter()
        .find(|cid| *cid != capital)
        .expect("fixture: second city");
    let warrior = unit("warrior");
    set_all(&mut game, warrior.clone());
    let cost = game.item_cost_for_city(0, capital, &warrior);
    let target_prod = (cost / 2.5).max(12.0);
    let capital_base = game.city_yields(capital).production;
    let other_base = game.city_yields(other).production;
    {
        let adjustments = std::sync::Arc::make_mut(&mut game.observed_city_yield_adjustments);
        adjustments.insert(
            capital,
            crate::rules::Yields {
                production: target_prod - capital_base,
                ..Default::default()
            },
        );
        // Keep `other` fast enough to build the Trader within the cap, yet
        // strictly slower than `capital` so frozen parity picks `capital`.
        adjustments.insert(
            other,
            crate::rules::Yields {
                production: (target_prod * 0.6).max(8.0) - other_base,
                ..Default::default()
            },
        );
    }
    game.board_written();
    let prod = game.city_yields(capital).production;
    // 1.5 turns left: > 1 turn (deferrable by idle_route_trader_may_defer),
    // <= 2 turns (protected by near-done-work-finishes).
    game.cities.get_mut(&capital).unwrap().production = (cost - 1.5 * prod).max(1.0);

    let mut ai = armed();
    ai.enable_near_done_work_finishes();
    let plan = ai.assess(&game, 0);
    assert!(
        ai.near_done_head_holds(&game, 0, capital, &plan, &warrior),
        "fixture: capital's near-done Warrior is held by near-done-work-finishes"
    );

    let mut live_g = game.clone();
    ai.claim_trader_for_idle_route(&mut live_g, 0, &plan);
    assert_eq!(
        live_g.cities[&capital].queue.first(),
        Some(&warrior),
        "capital keeps its near-done Warrior instead of wasting the 1/turn Trader claim"
    );
    assert_eq!(
        live_g.cities[&other].queue.first(),
        Some(&trader()),
        "second city receives the idle-route Trader instead"
    );

    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    let mut frozen_g = game;
    frozen.claim_trader_for_idle_route(&mut frozen_g, 0, &plan);
    assert_eq!(
        frozen_g.cities[&capital].queue.first(),
        Some(&trader()),
        "frozen rival chair preserves pre-fix selection"
    );
}

#[cfg(any())]
fn trader_skips_royal_society_and_keeps_frozen_parity() {
    let Some((mut game, capital)) = two_city_trade_empire() else {
        return;
    };
    let other = game
        .player_city_ids(0)
        .into_iter()
        .find(|&cid| cid != capital)
        .expect("fixture: second city");
    game.victory_conditions.science = true;
    game.players[0].techs.insert(crate::name!("chemistry"));
    game.players[0].techs.insert(crate::name!("rocketry"));
    let center = game.cities[&capital].pos;
    let plaza_plot = game.cities[&capital]
        .owned_tiles
        .iter()
        .copied()
        .find(|&pos| pos != center && game.map.tiles[&pos].district.is_none())
        .expect("fixture: owned non-center plot for Government Plaza");
    game.cities
        .get_mut(&capital)
        .unwrap()
        .districts
        .insert(crate::name!("government_plaza"), plaza_plot);
    game.map.tiles.get_mut(&plaza_plot).unwrap().district = Some(crate::name!("government_plaza"));
    let royal_society = Item::Building {
        building: crate::name!("royal_society"),
    };
    game.cities.get_mut(&capital).unwrap().queue = vec![royal_society.clone()];
    game.cities.get_mut(&capital).unwrap().production = 0.0;
    game.cities.get_mut(&other).unwrap().queue = vec![unit("warrior")];
    game.cities.get_mut(&other).unwrap().production = 0.0;
    {
        let capital_base = game.city_yields(capital).production;
        let other_base = game.city_yields(other).production;
        let adjustments = std::sync::Arc::make_mut(&mut game.observed_city_yield_adjustments);
        adjustments.insert(
            capital,
            crate::rules::Yields {
                production: 20.0 - capital_base,
                ..Default::default()
            },
        );
        adjustments.insert(
            other,
            crate::rules::Yields {
                production: 12.0 - other_base,
                ..Default::default()
            },
        );
    }
    game.board_written();

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_trader_fills_the_idle_route();
    ai.enable_royal_society_feeds_the_launch();
    let plan = ai.assess(&game, 0);
    assert!(
        ai.keep_royal_society_launch_item(&game, 0, capital, &royal_society),
        "fixture: capital holds Royal Society for royal-society-feeds-the-launch"
    );

    let mut live_g = game.clone();
    ai.claim_trader_for_idle_route(&mut live_g, 0, &plan);
    assert_eq!(
        live_g.cities[&capital].queue.first(),
        Some(&royal_society),
        "planning seat spares Royal Society instead of bouncing same-frame"
    );
    assert_eq!(
        live_g.cities[&other].queue.first(),
        Some(&trader()),
        "second city receives the 1/turn idle-route Trader instead"
    );

    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    let mut frozen_g = game;
    frozen.claim_trader_for_idle_route(&mut frozen_g, 0, &plan);
    assert_eq!(
        frozen_g.cities[&capital].queue.first(),
        Some(&trader()),
        "frozen rival chair preserves pre-fix selection"
    );
}
