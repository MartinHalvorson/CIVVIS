use super::*;

/// Russia with two cities and an open route slot, and a Roman city it knows,
/// with a Campus and a Commercial Hub, whose owner is six technologies and
/// three civics ahead.
fn a_rich_neighbour() -> (Game, u32, u32, u32) {
    let mut game = Game::new_full(2, 40, 24, 86_941, 200, 0, false);
    for pid in [0, 1] {
        for unit in game.player_unit_ids(pid) {
            game.remove_unit(unit);
        }
    }
    let everywhere: Vec<Pos> = game.map.tiles.keys().copied().collect();
    for pos in everywhere {
        let mut tile = crate::world::Tile::new(pos);
        tile.terrain = crate::name!("grassland");
        *game.map.tiles.get_mut(&pos).unwrap() = tile;
        game.players[0].explored.insert(pos);
    }
    let home = game.place_city(0, (8, 12), None);
    let second = game.place_city(0, (14, 12), None);
    let abroad = game.place_city(1, (20, 12), None);
    game.players[0].civ = "Russia".to_string();
    game.players[1].civ = "Rome".to_string();
    game.record_contact(0, 1);
    let city = game.cities.get_mut(&abroad).unwrap();
    city.districts.insert(crate::name!("campus"), (21, 12));
    city.districts
        .insert(crate::name!("commercial_hub"), (20, 13));
    let known = game.players[0].techs.clone();
    let ahead: Vec<_> = game
        .rules
        .techs
        .keys()
        .copied()
        .filter(|tech| !known.contains(tech))
        .take(6)
        .collect();
    game.players[1].techs = known;
    game.players[1].techs.extend(ahead);
    let known = game.players[0].civics.clone();
    let ahead: Vec<_> = game
        .rules
        .civics
        .keys()
        .copied()
        .filter(|civic| !known.contains(civic))
        .take(3)
        .collect();
    game.players[1].civics = known;
    game.players[1].civics.extend(ahead);
    game.observed_trade_capacity = Arc::new([(0, 1)].into_iter().collect());
    game.refresh_player_visibility(0);
    (game, home, second, abroad)
}

#[test]
fn a_seat_reads_what_a_route_abroad_pays_without_reading_the_rival() {
    let (game, home, second, abroad) = a_rich_neighbour();
    let view = game.player_decision_view(0);
    // Three Gold for the city and three for its Hub, a Science for the Campus
    // and two for six technologies, a Culture for three civics.
    let quote = view.route_offer(home, abroad).unwrap();
    assert_eq!((quote.gold, quote.science, quote.culture), (6.0, 3.0, 1.0));
    assert_eq!(quote, game.trade_route_yields_from(0, home, abroad));
    assert_eq!(
        view.route_offer(home, second),
        Some(game.trade_route_yields_from(0, home, second))
    );
    // The board under the quote is as blind as before.
    assert!(view.cities[&abroad].districts.is_empty());
    let modelled = view.trade_route_yields_from(0, home, abroad);
    assert_eq!((modelled.gold, modelled.science), (3.0, 0.0));
    assert!(game.observed_route_options.is_empty());
}

#[test]
fn an_alliance_is_in_the_quote() {
    let (mut game, home, _, abroad) = a_rich_neighbour();
    let plain = game.player_decision_view(0).route_offer(home, abroad);
    let alliance = AllianceState {
        kind: "research".to_string(),
        points: 0.0,
        level: 1,
        ends: game.turn + 30,
    };
    game.players[0].alliances.insert(1, alliance.clone());
    game.players[1].alliances.insert(0, alliance);
    let allied = game.player_decision_view(0).route_offer(home, abroad);
    assert_eq!(allied.unwrap().science, plain.unwrap().science + 2.0);
}

/// EXPERIMENT: by coin the cards and the government are in the quote, and a seat whose
/// Traders are all on the road still reads what they are paid.
#[test]
fn by_coin_the_quote_is_what_the_city_is_paid() {
    let (mut game, home, _, abroad) = a_rich_neighbour();
    let alliance = crate::game::AllianceState {
        kind: "research".to_string(),
        points: 0.0,
        level: 1,
        ends: game.turn + 60,
    };
    game.players[0].alliances.insert(1, alliance.clone());
    game.players[1].alliances.insert(0, alliance);
    game.players[0].policies = [crate::name!("wisselbanken")].into_iter().collect();
    let without = game
        .player_decision_view(0)
        .route_offer(home, abroad)
        .unwrap();
    (game.players[0].counters).insert("exp_allied".to_string(), 1);
    let quote = game
        .player_decision_view(0)
        .route_offer(home, abroad)
        .unwrap();
    assert_eq!(quote.food - without.food, 2.0);
    assert_eq!(quote.production - without.production, 2.0);
    assert_eq!(quote.science, without.science);
    let before = game.city_yields(home);
    game.routes.push(TradeRoute {
        origin: home,
        dest: abroad,
        owner: 0,
        ends: game.turn + 30,
    });
    let after = game.city_yields(home);
    assert_eq!(after.production - before.production, quote.production);
    let view = game.player_decision_view(0);
    assert_eq!(view.route_offer(home, abroad), None, "it runs already");
    assert_eq!(
        view.exp_route_pay(0, home, abroad).production,
        quote.production
    );
}

#[test]
fn only_routes_the_seat_could_start_are_quoted() {
    let (game, home, second, abroad) = a_rich_neighbour();
    // An enemy's city.
    let mut war = game.clone();
    war.at_war.insert((0, 1));
    let view = war.player_decision_view(0);
    assert!(view.route_offer(home, second).is_some());
    assert!(view.route_offer(home, abroad).is_none());
    // A city the seat has never seen.
    let mut unseen = game.clone();
    unseen.players[0].explored.clear();
    unseen.players[0].remembered_cities.clear();
    unseen.refresh_player_visibility(0);
    let view = unseen.player_decision_view(0);
    assert!(!view.cities.contains_key(&abroad));
    assert!(view.route_offer(home, abroad).is_none());
    // No slot open.
    let mut full = game.clone();
    full.observed_trade_capacity = Arc::new([(0, 0)].into_iter().collect());
    let view = full.player_decision_view(0);
    assert!(view.route_offers_from(home).is_empty());
}

#[test]
fn a_mirrored_board_keeps_the_hosts_quotes() {
    let (mut game, home, _, abroad) = a_rich_neighbour();
    let host = Yields {
        gold: 9.0,
        ..Yields::default()
    };
    game.observed_route_options = Arc::new([((home, abroad), host)].into_iter().collect());
    let view = game.player_decision_view(0);
    assert_eq!(view.route_offers_from(home), [(abroad, host)]);
    // Seen by the host, no quotes sent: the model stays in charge.
    game.observed_route_options = Default::default();
    game.host_observed = Arc::new([(8, 12)].into_iter().collect());
    let view = game.player_decision_view(0);
    assert!(view.route_offers_from(home).is_empty());
}

#[test]
fn hidden_impassable_fog_between_known_cities_blocks_the_route_on_the_view() {
    let (mut game, home, second, abroad) = a_rich_neighbour();
    // Put an unexplored mountain wall across every path to `abroad` (`x == 17`),
    // while keeping `abroad` itself in seat 0's remembered cities.
    let wall: Vec<Pos> = game
        .map
        .tiles
        .keys()
        .copied()
        .filter(|&(q, _)| q == 17)
        .collect();
    assert!(!wall.is_empty());
    for pos in wall {
        game.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("mountain");
        game.players[0].explored.remove(&pos);
    }
    game.set_fog_memory(true);
    let abroad_pos = game.cities[&abroad].pos;
    // Let seat 0 remember `abroad` before its sight of the wall and city is cleared.
    game.players[0].explored.insert(abroad_pos);
    let scout = game.spawn_unit("scout", 0, abroad_pos);
    game.refresh_player_visibility(0);
    game.remove_unit(scout);
    game.refresh_player_visibility(0);

    assert!(
        !game.can_establish_trade_route(0, home, abroad),
        "authoritative mountain wall blocks the route"
    );
    let trader = game.spawn_unit("trader", 0, game.cities[&home].pos);
    let view = game.player_decision_view(0);
    assert!(
        view.cities.contains_key(&abroad),
        "remembered destination remains on the decision view"
    );
    assert!(
        view.route_offer(home, abroad).is_none(),
        "chooser offers no quote across the hidden barrier"
    );
    assert!(
        !view.can_establish_trade_route(0, home, abroad),
        "decision view must not route a Trader through passable unknown fog when the chooser refuses it"
    );
    assert!(
        view.can_establish_trade_route(0, home, second),
        "reachable domestic route remains open"
    );
    let legal = view.legal_actions(0);
    assert!(
        !legal.iter().any(|a| matches!(
            a,
            Action::TradeRoute { unit, city } if *unit == trader && *city == abroad
        )),
        "legal_actions on view must not propose a fog-blocked TradeRoute that Game::apply will refuse"
    );
    assert!(
        legal.iter().any(|a| matches!(
            a,
            Action::TradeRoute { unit, city } if *unit == trader && *city == second
        )),
        "legal_actions on view still offers the reachable route"
    );
    assert!(
        game.blocked_trade_routes.is_empty(),
        "authoritative board is untouched"
    );
}

#[test]
fn a_late_question_is_answered_from_the_board_the_view_was_made_of() {
    let (mut game, home, second, abroad) = a_rich_neighbour();
    let started = TradeRoute {
        owner: 0,
        origin: second,
        dest: home,
        ends: game.turn + 20,
    };
    game.routes.push(started);
    game.observed_trade_capacity = Arc::new([(0, 2)].into_iter().collect());
    let quotes = |board: &Game, from: u32| -> Vec<(u32, Yields)> {
        board
            .trade_route_destinations(0, from)
            .map(|to| (to, board.quoted_route_yields(0, from, to)))
            .collect()
    };
    let expected = [home, second].map(|from| quotes(&game, from));
    assert_eq!(expected[0].len(), 2);
    assert_eq!(expected[1].len(), 1, "one of its two is on the road");

    let view = game.player_decision_view(0);
    // Asked for at once, and later from a copy of the view.
    assert_eq!(view.route_offers_from(home), expected[0]);
    let copy = view.clone();
    game.at_war.insert((0, 1));
    game.routes.clear();
    let rich = game.cities.get_mut(&abroad).unwrap();
    rich.districts.remove(crate::name!("campus"));
    for x in 9..14 {
        for y in 0..24 {
            let wall = game.map.tiles.get_mut(&(x, y));
            wall.into_iter()
                .for_each(|tile| tile.terrain = crate::name!("mountain"));
        }
    }
    for board in [&view, &copy] {
        for (from, expected) in [home, second].into_iter().zip(&expected) {
            assert_eq!(&board.route_offers_from(from), expected);
            for to in [home, second, abroad] {
                let quoted = expected.iter().any(|(dest, _)| *dest == to);
                assert_eq!(board.can_establish_trade_route(0, from, to), quoted);
            }
        }
        // Nobody may start a route from another seat's city.
        assert!(board.route_offers_from(abroad).is_empty());
    }
}

#[test]
fn a_search_made_for_the_view_serves_the_game_until_the_ground_differs() {
    let (mut game, home, second, _) = a_rich_neighbour();
    let (from, to) = (game.cities[&home].pos, game.cities[&second].pos);
    let view = game.player_decision_view(0);
    assert!(view.route_offer(home, second).is_some());
    let kept = |game: &Game| game.query_memo.trade_reaches.borrow().searches_kept();
    assert_eq!(kept(&game), 1);
    let before = game.trade_route_way(0, from, to).unwrap();
    assert_eq!(kept(&game), 1);
    // A road is another ground: the game searches again, the view does not.
    game.map.tiles.get_mut(&(11, 12)).unwrap().road = 1;
    let after = game.trade_route_way(0, from, to).unwrap();
    assert!(!Arc::ptr_eq(&before.tiles, &after.tiles));
    assert_eq!(view.route_offers_from(home).len(), 2);
}

#[test]
fn a_copy_with_other_ground_keeps_its_searches_to_itself() {
    let (mut game, home, second, _) = a_rich_neighbour();
    let (from, to) = (game.cities[&home].pos, game.cities[&second].pos);
    let copy = game.clone_for_route_searches();
    let kept = |game: &Game| game.query_memo.trade_reaches.borrow().searches_kept();
    // Nothing has been looked for yet, and the ground already differs.
    assert_eq!((kept(&game), kept(&copy)), (0, 0));
    game.map.tiles.get_mut(&(11, 12)).unwrap().road = 1;
    let on_the_road = game.trade_route_way(0, from, to).unwrap();
    assert_eq!((kept(&game), kept(&copy)), (1, 0));
    let without = copy.trade_route_way(0, from, to).unwrap();
    assert!(!Arc::ptr_eq(&on_the_road.tiles, &without.tiles));
}
