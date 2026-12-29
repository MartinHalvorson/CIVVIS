use super::*;

#[cfg(any())]
fn league_preserve_and_aerodrome_pay_the_city_sending_the_route() {
    use crate::setup::BaseRuleset;
    for base_ruleset in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        let mut game = Game::new_with(GameOptions {
            base_ruleset,
            barbarians: false,
            ..GameOptions::new(2, 30, 20, 412, 120, 0)
        });
        let founder = game
            .player_unit_ids(0)
            .into_iter()
            .find(|u| game.units[u].kind == "settler")
            .unwrap();
        let city = game.found_city_for(0, game.units[&founder].pos, None);
        let mut domestic = game.trade_route_yields(0, city);
        let mut foreign = game.trade_route_yields(1, city);
        let extra = f64::from(u8::from(base_ruleset.uses_bbg()));
        let preserve = install_test_district(&mut game, city, "preserve");
        domestic.food += extra;
        foreign.faith += extra;
        assert_eq!(game.trade_route_yields(0, city), domestic);
        assert_eq!(game.trade_route_yields(1, city), foreign);
        let aerodrome = install_test_district(&mut game, city, "aerodrome");
        domestic.production += extra;
        foreign.production += extra;
        assert_eq!(game.trade_route_yields(0, city), domestic);
        assert_eq!(game.trade_route_yields(1, city), foreign);
        game.map.tiles.get_mut(&preserve).unwrap().pillaged = true;
        game.map.tiles.get_mut(&aerodrome).unwrap().pillaged = true;
        assert_eq!(game.trade_route_yields(0, city), domestic);
        assert_eq!(game.trade_route_yields(1, city), foreign);
    }
}

#[cfg(any())]
fn portugals_first_contact_grants_capacity_before_the_trader_unlock() {
    let (mut game, origin, _) = distant_route();
    game.players[0].civ = "Portugal".into();
    let foreign_trade = crate::name!("foreign_trade");
    game.players[0].civics.remove(&foreign_trade);
    let trader = Item::Unit {
        unit: crate::name!("trader"),
    };
    assert_eq!(game.trade_capacity(0), 1);
    assert!(!game.can_produce(0, origin, &trader));
    game.players[0].civics.insert(foreign_trade);
    assert_eq!(game.trade_capacity(0), 2);
    assert!(game.can_produce(0, origin, &trader));
    game.record_contact(1, 0);
    assert_eq!(game.trade_capacity(0), 2);
    game.players[1].alive = false;
    assert_eq!(game.trade_capacity(0), 2);
    std::sync::Arc::make_mut(&mut game.observed_leader_types).insert(0, "LEADER_JOAO_III".into());
    assert_eq!(game.trade_capacity(0), 2);
    std::sync::Arc::make_mut(&mut game.observed_leader_types).insert(0, "LEADER_OTHER".into());
    assert_eq!(game.trade_capacity(0), 1);

    // The host already counted its contacts in GetOutgoingRouteCapacity.
    std::sync::Arc::make_mut(&mut game.observed_trade_capacity).insert(0, 7);
    assert_eq!(game.trade_capacity(0), 7);
}

#[cfg(any())]
fn only_distinct_major_contacts_count_and_only_for_portugal() {
    let mut game = Game::new_full(3, 44, 28, 7431, 250, 1, true);
    game.players[0].civ = "Portugal".into();
    game.players[1].civ = "Rome".into();
    for pid in [0, 1, 2] {
        game.players[pid].met.clear();
    }
    let minor = game.players.iter().find(|p| p.is_city_state()).unwrap().id;
    game.record_contact(minor, 0);
    assert!(game.has_met(0, minor));
    assert_eq!(game.trade_capacity(0), 0);
    game.record_contact(0, 1);
    game.record_contact(0, 2);
    assert_eq!(game.trade_capacity(0), 2);
    assert_eq!(game.trade_capacity(1), 0);
    let saved = serde_json::to_string(&game).unwrap();
    let restored: Game = serde_json::from_str(&saved).unwrap();
    assert_eq!(restored.trade_capacity(0), 2);
}

fn distant_route() -> (Game, u32, u32) {
    let mut game = Game::new_full(2, 64, 16, 3, 250, 0, false);
    let sites = game
        .map
        .tiles
        .iter()
        .filter(|(_, tile)| !game.rules.is_water(tile) && game.rules.is_passable(tile))
        .map(|(pos, _)| *pos)
        .collect::<Vec<_>>();
    let origin = sites[0];
    let destination = sites
        .into_iter()
        .find(|pos| game.wdist(origin, *pos) > 15)
        .unwrap();
    let origin = game.place_city(0, origin, None);
    let destination = game.place_city(1, destination, None);
    game.record_contact(0, 1);
    game.players[0].civics.insert(crate::name!("foreign_trade"));
    (game, origin, destination)
}

#[cfg(any())]
fn routes_to_one_city_use_distinct_origins_and_a_slot_each() {
    let mut game = Game::new_full(2, 42, 26, 742_101, 250, 0, false);
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
    }
    let capital = game.place_city(0, (12, 10), None);
    let first = game.place_city(0, (16, 10), None);
    let second = game.place_city(0, (12, 6), None);
    Arc::make_mut(&mut game.observed_trade_capacity).insert(0, 2);
    let a = game.spawn_unit("trader", 0, game.cities[&first].pos);
    game.do_trade_route(0, a, capital).unwrap();

    let duplicate = game.spawn_unit("trader", 0, game.cities[&first].pos);
    let b = game.spawn_unit("trader", 0, game.cities[&second].pos);
    let options = game.legal_actions_within(0, ActionFamilies::EMPIRE);
    let serves = |uid| {
        options.iter().any(|action| {
            matches!(action, Action::TradeRoute { unit, city } if *unit == uid && *city == capital)
        })
    };
    assert!(!serves(duplicate));
    assert!(serves(b));
    assert!(game.do_trade_route(0, duplicate, capital).is_err());
    game.do_trade_route(0, b, capital).unwrap();
    assert_eq!(game.active_routes(0), 2);
    assert!(game.do_trade_route(0, duplicate, second).is_err());
    assert!(game.units.contains_key(&duplicate));
    assert!(game.can_establish_trade_route(0, capital, first));
}

#[cfg(any())]
fn a_current_native_offer_allows_a_distant_trader_to_start() {
    let (mut game, origin, destination) = distant_route();
    let trader = game.spawn_unit("trader", 0, game.cities[&origin].pos);
    assert!(game.do_trade_route(0, trader, destination).is_err());
    Arc::make_mut(&mut game.observed_route_options)
        .insert((origin, destination), crate::rules::Yields::default());
    game.do_trade_route(0, trader, destination).unwrap();
    assert_eq!(game.routes.len(), 1);
    assert_eq!(game.routes[0].dest, destination);
    assert!(!game.units.contains_key(&trader));
    assert!(!game.can_establish_trade_route(0, origin, destination));
}

#[cfg(any())]
fn native_range_evidence_is_pair_specific_and_expires() {
    let (mut game, origin, destination) = distant_route();
    Arc::make_mut(&mut game.observed_route_options)
        .insert((destination, origin), crate::rules::Yields::default());
    assert!(!game.can_establish_trade_route(0, origin, destination));
    Arc::make_mut(&mut game.observed_route_options)
        .insert((origin, destination), crate::rules::Yields::default());
    assert!(game.can_establish_trade_route(0, origin, destination));
    Arc::make_mut(&mut game.observed_route_options).clear();
    assert!(!game.can_establish_trade_route(0, origin, destination));
}

#[cfg(any())]
fn native_range_evidence_preserves_refusal_war_and_capacity_checks() {
    let (mut game, origin, destination) = distant_route();
    Arc::make_mut(&mut game.observed_route_options)
        .insert((origin, destination), crate::rules::Yields::default());
    let pair = (game.cities[&origin].pos, game.cities[&destination].pos);
    Arc::make_mut(&mut game.blocked_trade_routes).insert(pair);
    assert!(!game.can_establish_trade_route(0, origin, destination));
    Arc::make_mut(&mut game.blocked_trade_routes).clear();
    let trader = game.spawn_unit("trader", 0, pair.0);
    Arc::make_mut(&mut game.observed_trade_capacity).insert(0, 0);
    assert!(game.do_trade_route(0, trader, destination).is_err());
    Arc::make_mut(&mut game.observed_trade_capacity).insert(0, 1);
    assert!(game.can_establish_trade_route(0, origin, destination));
    game.do_declare_war(0, 1).unwrap();
    assert!(!game.can_establish_trade_route(0, origin, destination));
}

#[cfg(any())]
fn a_new_native_trader_cannot_promise_roads_for_later_orders_in_the_same_response() {
    let (mut modeled, origin, destination) = distant_route();
    let city = modeled.cities[&origin].pos;
    let market = modeled.cities[&destination].pos;
    for tile in modeled.map.tiles.values_mut() {
        tile.road = 0;
    }
    modeled.map.tiles.get_mut(&market).unwrap().road = 2;
    Arc::make_mut(&mut modeled.observed_route_options)
        .insert((origin, destination), crate::rules::Yields::default());
    let mut native = modeled.clone();
    native.host_observed = Arc::new(native.map.tiles.keys().copied().collect());
    let native_trader = native.spawn_unit("trader", 0, city);
    let modeled_trader = modeled.spawn_unit("trader", 0, city);
    assert!(native.do_trade_route(0, native_trader, destination).is_ok());
    assert!(modeled
        .do_trade_route(0, modeled_trader, destination)
        .is_ok());
    assert_eq!(native.routes.len(), 1);
    assert_eq!(native.routes[0].dest, destination);
    assert!(!native.units.contains_key(&native_trader));
    assert_eq!(native.map.tiles[&city].road, 0);
    assert_eq!(native.map.tiles[&market].road, 2);
    assert_eq!(
        native
            .map
            .tiles
            .values()
            .filter(|tile| tile.road > 0)
            .count(),
        1
    );
    assert!(modeled.map.tiles[&city].road > 0);
    assert_eq!(modeled.routes[0].dest, destination);
}

#[cfg(any())]
fn online_prices_the_minimum_before_counting_complete_return_trips() {
    let (mut g, _, _) = distant_route();
    g.game_speed = GameSpeed::Online;
    for (era, one_way, turns) in [
        (0, 4, 16),
        (1, 5, 20), // First return exactly on the minimum.
        (1, 6, 12),
        (2, 4, 16),
        (3, 20, 40), // One round trip already clears the minimum.
        (4, 10, 40),
        (6, 11, 22),
        (7, 4, 32),
        (8, 13, 26),
    ] {
        assert_eq!(g.trade_route_duration(one_way, era), turns);
    }
}

#[cfg(any())]
fn a_new_era_extends_a_route_unless_its_trader_is_due_home_today() {
    // civvis-t11-20261207T025600Z t81. Four steps each way. Still
    // trading after 16 turns, then home for reassignment after 24.
    let mut g = Game::new_full(2, 32, 20, 742_401, 250, 0, false);
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    g.game_speed = GameSpeed::Online;
    g.turn = 81;
    g.world_era = 3;
    let origin = g.place_city(0, (10, 10), None);
    let destination = g.place_city(0, (14, 10), None);
    g.players[0].civics.insert(crate::name!("foreign_trade"));
    let trader = g.spawn_unit("trader", 0, g.cities[&origin].pos);
    g.do_trade_route(0, trader, destination).unwrap();
    assert_eq!(g.routes[0].ends, 97);

    let mut due = g.clone();
    due.turn = 97;
    due.world_era_countdown_end = Some(97);
    due.process_eras();
    assert_eq!(due.world_era, 4);
    assert_eq!(due.routes[0].ends, 97);
    due.process_routes(0);
    assert!(due.routes.is_empty());

    g.turn = 91;
    g.world_era_countdown_end = Some(g.turn);
    g.process_eras();
    assert_eq!(g.routes[0].ends, 105);
    let mut g: Game = serde_json::from_str(&serde_json::to_string(&g).unwrap()).unwrap();
    g.turn = 97;
    g.process_routes(0);
    assert_eq!(g.active_routes(0), 1);
    g.turn = 105;
    g.process_routes(0);
    assert_eq!(g.active_routes(0), 0);
}

#[cfg(any())]
fn a_new_era_betters_the_roads_on_our_own_land_at_once() {
    let mut g = Game::new_full(2, 40, 24, 742_402, 250, 0, false);
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.road = 0;
    }
    let home = g.place_city(0, (10, 12), None);
    g.place_city(1, (24, 12), None);
    let (bare, ours, joining) = ((9, 12), (11, 12), (13, 12));
    let (nobodys, theirs) = ((15, 12), (23, 12));
    for pos in [ours, joining, nobodys, theirs] {
        g.map.tiles.get_mut(&pos).unwrap().road = 1;
    }
    let roads = |g: &Game| [bare, ours, joining, nobodys, theirs].map(|pos| g.map.tiles[&pos].road);
    assert_eq!(roads(&g), [0, 1, 1, 1, 1]);
    g.grant_free_technology(0, crate::name!("writing"));
    assert_eq!(roads(&g), [0, 1, 1, 1, 1], "no new era");
    g.grant_free_technology(0, crate::name!("horseback_riding"));
    assert_eq!(g.player_era(0), 1);
    assert_eq!(roads(&g), [0, 2, 1, 1, 1]);
    // Land that joins later keeps its road until an era with a better one.
    g.map.tiles.get_mut(&joining).unwrap().owner_city = Some(home);
    g.cities.get_mut(&home).unwrap().owned_tiles.push(joining);
    g.grant_free_technology(0, crate::name!("currency"));
    g.grant_free_technology(0, crate::name!("machinery"));
    assert_eq!(g.player_era(0), 2);
    assert_eq!(roads(&g), [0, 2, 1, 1, 1]);
    g.grant_free_technology(0, crate::name!("industrialization"));
    assert_eq!(roads(&g), [0, 3, 3, 1, 1]);

    // A pillaged one is bettered too and stays pillaged. A Trader mends it only
    // with a better road than it was.
    g.map.tiles.get_mut(&joining).unwrap().pillage_road();
    let pillaged = |g: &Game| {
        let tile = &g.map.tiles[&joining];
        (tile.road, tile.pillaged_road)
    };
    let mut later = g.clone();
    later.grant_free_technology(0, crate::name!("flight"));
    assert_eq!(roads(&later), [0, 4, 0, 1, 1]);
    assert_eq!(pillaged(&later), (0, 4));
    let mut walked = g.clone();
    walked.lay_road(joining, 3);
    assert_eq!(pillaged(&walked), (0, 3));
    walked.lay_road(joining, 4);
    assert_eq!(pillaged(&walked), (4, 0));
    g.map.tiles.get_mut(&joining).unwrap().build_road(3);

    // The host betters its own.
    g.map.tiles.get_mut(&ours).unwrap().road = 1;
    Arc::make_mut(&mut g.host_observed).insert(ours);
    g.grant_free_technology(0, crate::name!("flight"));
    assert_eq!(roads(&g), [0, 1, 3, 1, 1]);
}

#[cfg(any())]
fn an_era_transition_leaves_the_host_route_placeholder_alone() {
    let (mut g, origin, dest) = distant_route();
    g.game_speed = GameSpeed::Online;
    g.world_era = 7;
    let ends = g.turn + g.max_turns;
    g.routes.push(TradeRoute {
        origin,
        dest,
        owner: 0,
        ends,
    });
    g.extend_trade_routes_for_era(6);
    assert_eq!(g.routes[0].ends, ends);
}

fn transfers(game: &Game) -> Vec<(u32, u32)> {
    game.legal_actions(0)
        .into_iter()
        .filter_map(|action| match action {
            Action::TransferTrader { unit, city } => Some((unit, city)),
            _ => None,
        })
        .collect()
}

#[cfg(any())]
fn an_idle_trader_transfers_to_another_of_our_cities_for_the_rest_of_its_turn() {
    let (mut game, origin, far) = distant_route();
    game.cities.get_mut(&far).unwrap().owner = 0;
    game.current = 0;
    let home = game.cities[&origin].pos;
    let trader = game.spawn_unit("trader", 0, home);
    let order = Action::TransferTrader {
        unit: trader,
        city: far,
    };
    // No free route slot is needed, however far the other city is.
    let ends = game.turn + 10;
    game.routes.push(TradeRoute {
        origin,
        dest: far,
        owner: 0,
        ends,
    });
    assert_eq!(game.active_routes(0), game.trade_capacity(0));
    assert_eq!(transfers(&game), vec![(trader, far)]);
    game.apply(0, &order).unwrap();
    assert_eq!(game.units[&trader].pos, game.cities[&far].pos);
    assert_eq!(game.city_at(game.units[&trader].pos), Some(far));
    assert_eq!(game.units[&trader].moves_left, 0.0);
    assert!(!game.units_at(home).contains(&trader));
    // It cannot go back the same turn.
    assert_eq!(transfers(&game), Vec::new());
    let back = Action::TransferTrader {
        unit: trader,
        city: origin,
    };
    assert!(game.apply(0, &back).is_err());
}

#[cfg(any())]
fn only_a_trader_in_our_city_transfers_and_only_to_our_city() {
    let (mut game, origin, foreign) = distant_route();
    game.current = 0;
    let home = game.cities[&origin].pos;
    let trader = game.spawn_unit("trader", 0, home);
    let to = |unit, city| Action::TransferTrader { unit, city };
    assert!(game.apply(0, &to(trader, foreign)).is_err(), "not ours");
    assert!(game.apply(0, &to(trader, origin)).is_err(), "already there");
    assert_eq!(transfers(&game), Vec::new());
    game.cities.get_mut(&foreign).unwrap().owner = 0;
    let builder = game.spawn_unit("builder", 0, home);
    assert!(game.apply(0, &to(builder, foreign)).is_err(), "a Builder");
    let field = game
        .nbrs(home)
        .into_iter()
        .find(|pos| game.city_at(*pos).is_none())
        .unwrap();
    game.relocate(trader, field);
    assert!(
        game.apply(0, &to(trader, foreign)).is_err(),
        "outside a city"
    );
    game.relocate(trader, home);
    assert!(game.apply(0, &to(trader, foreign)).is_ok());
}

#[cfg(any())]
fn a_linked_trader_transfers_only_once_its_escort_lets_it_go() {
    let (mut game, origin, far) = distant_route();
    game.cities.get_mut(&far).unwrap().owner = 0;
    game.current = 0;
    let home = game.cities[&origin].pos;
    let trader = game.spawn_unit("trader", 0, home);
    let escort = game.spawn_unit("warrior", 0, home);
    let order = Action::TransferTrader {
        unit: trader,
        city: far,
    };
    let link = Action::LinkUnits {
        unit: escort,
        with: trader,
    };
    assert!(game.apply(0, &link).is_err(), "nobody escorts a Trader");
    // A game saved when one could be escorted still holds such a pair.
    game.units.get_mut(&escort).unwrap().linked_to = Some(trader);
    game.units.get_mut(&trader).unwrap().linked_to = Some(escort);
    assert!(game.apply(0, &order).is_err());
    assert_eq!(transfers(&game), Vec::new());
    assert_eq!(game.units[&trader].pos, home);
    game.apply(0, &Action::UnlinkUnits { unit: escort })
        .unwrap();
    assert_eq!(transfers(&game), vec![(trader, far)]);
    game.apply(0, &order).unwrap();
    assert_eq!(game.units[&trader].pos, game.cities[&far].pos);
}

/// `INTERNATIONAL_MAJOR_TRADE_ROUTES_DISABLED`: `InternationalMajors` 1,
/// `InternationalMinors` and `Domestic` 0. In 658 logged turns under a ban of our
/// own we had no route to a rival, and our routes to city-states ran on.
#[cfg(any())]
fn a_trade_ban_leaves_city_states_alone() {
    let mut game = Game::new_full(3, 44, 28, 7431, 250, 1, false);
    let minor = game.players.iter().find(|p| p.is_city_state()).unwrap().id;
    let mut homes: Vec<u32> = (0..3)
        .map(|pid| {
            let settler = game
                .player_unit_ids(pid)
                .into_iter()
                .find(|unit| game.units[unit].kind == "settler")
                .unwrap();
            game.found_city_for(pid, game.units[&settler].pos, None)
        })
        .collect();
    homes.push(game.player_city_ids(minor)[0]);
    let ways = [(0, 1), (1, 0), (0, 3), (1, 2)];
    for (from, to) in ways {
        game.routes.push(TradeRoute {
            origin: homes[from],
            dest: homes[to],
            owner: from,
            ends: game.turn + 90,
        });
    }
    let trade = CongressResolution {
        id: "trade_policy".to_string(),
        title: "Trade Policy".to_string(),
        choices: vec!["B:0".to_string()],
        ballots: [(1, ("B:0".to_string(), 1))].into(),
    };
    game.congress = Some(CongressSession {
        convened: game.turn,
        closes: game.turn + 1,
        resolutions: vec![trade],
    });
    game.turn += 1;
    game.process_congress();
    assert!(game.congress_effect_active("trade_policy", "B", "0"));

    let running: Vec<(u32, u32)> = game.routes.iter().map(|r| (r.origin, r.dest)).collect();
    assert_eq!(running, [(homes[0], homes[3]), (homes[1], homes[2])]);
    let banned = |from: usize, to: usize| {
        game.validate_trade_route(from, homes[from], homes[to], |_, _| true)
            .is_err_and(|refusal| refusal.contains("embargoes"))
    };
    assert_eq!(
        ways.map(|(from, to)| banned(from, to)),
        [true, true, false, false]
    );
}

/// Every one of 97 logged routes was over, and its Trader home, once the other
/// side was an enemy: six of them to city-states that followed their Suzerain.
#[cfg(any())]
fn a_route_ends_when_its_city_state_follows_its_suzerain_into_war() {
    let (peace, minor) = {
        let mut game = Game::new_full(2, 42, 26, 742_101, 250, 0, false);
        for tile in game.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
        }
        let minor = game.players.len();
        game.players.push(Player::new(minor, "Valletta", true));
        game.place_city(0, (12, 10), None);
        game.place_city(1, (12, 20), None);
        let abroad = game.place_city(minor, (16, 10), None);
        game.players[0].civics.insert(crate::name!("foreign_trade"));
        game.record_contact(0, 1);
        game.record_contact(0, minor);
        let trader = game.spawn_unit("trader", 0, (12, 10));
        game.do_trade_route(0, trader, abroad).unwrap();
        (game, minor)
    };
    let traders = |game: &Game| {
        let units = game.units.values();
        units
            .filter(|unit| unit.owner == 0 && unit.kind == "trader")
            .count()
    };
    // Whether the war comes first, or the Suzerain.
    for war_first in [true, false] {
        let mut game = peace.clone();
        if war_first {
            game.do_declare_war(0, 1).unwrap();
            game.land_envoys(1, minor, 6);
        } else {
            game.land_envoys(1, minor, 6);
            game.do_declare_war(0, 1).unwrap();
        }
        assert_eq!(game.suzerain_of(minor), Some(1));
        assert!(game.is_at_war(0, minor));
        game.do_end_turn();
        assert!(game.routes.is_empty(), "war first: {war_first}");
        assert_eq!(traders(&game), 1);
    }
    // At war with a stranger to the city-state, the route goes on.
    let mut game = peace;
    game.do_declare_war(0, 1).unwrap();
    game.do_end_turn();
    assert_eq!((game.routes.len(), traders(&game)), (1, 0));
}

/// `TRADE_ROUTE_GOLD_CULTURAL_DOMINANCE`.
#[cfg(any())]
fn a_route_to_a_dominated_civilization_pays_four_more_gold() {
    let mut game = Game::new_full(2, 44, 24, 86_945, 200, 0, false);
    let settler = game.player_unit_ids(1)[0];
    let there = game.found_city_for(1, game.units[&settler].pos, None);
    let plain = game.trade_route_yields(0, there);
    for (visitors, more) in [(10, 0.0), (11, 4.0)] {
        let stats = Arc::make_mut(&mut game.observed_public_empire_stats);
        for (pid, foreign) in [(0, visitors), (1, 0)] {
            let seen = stats.entry(pid).or_default();
            seen.foreign_tourists = Some(foreign);
            seen.domestic_tourists = Some(10);
        }
        let paid = game.trade_route_yields(0, there);
        assert_eq!(paid.gold, plain.gold + more, "{visitors} visitors");
        assert_eq!(paid.culture, plain.culture);
    }
    assert!(!game.culturally_dominates(1, 0));
}
