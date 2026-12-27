use super::*;

/// Russia with two cities and an open route slot, and a Roman city it knows,
/// with a Campus and a Commercial Hub, whose owner is six technologies and
/// three civics ahead.
fn a_rich_neighbour() -> (Game, u32, u32, u32) {
    let mut game = Game::new_full(3, 40, 24, 86_941, 200, 0, false);
    for pid in [0, 1, 2] {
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
    let quote = view.observed_route_options[&(home, abroad)];
    assert_eq!((quote.gold, quote.science, quote.culture), (6.0, 3.0, 1.0));
    assert_eq!(quote, game.trade_route_yields_from(0, home, abroad));
    assert_eq!(
        view.observed_route_options[&(home, second)],
        game.trade_route_yields_from(0, home, second)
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
    let plain = game.player_decision_view(0).observed_route_options[&(home, abroad)];
    let alliance = AllianceState {
        kind: "research".to_string(),
        points: 0.0,
        level: 1,
        ends: game.turn + 30,
    };
    game.players[0].alliances.insert(1, alliance.clone());
    game.players[1].alliances.insert(0, alliance);
    let allied = game.player_decision_view(0).observed_route_options[&(home, abroad)];
    assert_eq!(allied.science, plain.science + 2.0);
}

#[test]
fn only_routes_the_seat_could_start_are_quoted() {
    let (game, home, second, abroad) = a_rich_neighbour();
    // An enemy's city.
    let mut war = game.clone();
    war.at_war.insert((0, 1));
    let view = war.player_decision_view(0);
    assert!(view.observed_route_options.contains_key(&(home, second)));
    assert!(!view.observed_route_options.contains_key(&(home, abroad)));
    // A city the seat has never seen.
    let mut unseen = game.clone();
    unseen.players[0].explored.clear();
    unseen.players[0].remembered_cities.clear();
    unseen.refresh_player_visibility(0);
    let view = unseen.player_decision_view(0);
    assert!(!view.cities.contains_key(&abroad));
    assert!(!view.observed_route_options.contains_key(&(home, abroad)));
    // No slot open.
    let mut full = game.clone();
    full.observed_trade_capacity = Arc::new([(0, 0)].into_iter().collect());
    assert!(full
        .player_decision_view(0)
        .observed_route_options
        .is_empty());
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
    assert_eq!(view.observed_route_options, game.observed_route_options);
    // Seen by the host, no quotes sent: the model stays in charge.
    game.observed_route_options = Default::default();
    game.host_observed = Arc::new([(8, 12)].into_iter().collect());
    assert!(game
        .player_decision_view(0)
        .observed_route_options
        .is_empty());
}

/// The neighbour's city falls to a third empire, at war with the seat, on land
/// the seat no longer sees.
fn the_neighbour_falls_out_of_sight() -> (Game, u32, u32, u32) {
    let (mut game, home, second, abroad) = a_rich_neighbour();
    assert!(!game
        .player_visibility(0)
        .contains(&game.cities[&abroad].pos));
    game.record_contact(0, 2);
    game.at_war.insert((0, 2));
    game.cities.get_mut(&abroad).unwrap().owner = 2;
    (game, home, second, abroad)
}

#[test]
fn no_trader_asks_for_a_city_that_changed_hands_out_of_sight() {
    let (game, home, second, abroad) = a_rich_neighbour();
    let view = game.player_decision_view(0);
    assert!(view.trade_route_destinations(0, home).any(|c| c == abroad));

    let (game, _, _, _) = the_neighbour_falls_out_of_sight();
    let view = game.player_decision_view(0);
    assert_eq!(view.cities[&abroad].owner, 1, "the seat remembers Rome");
    assert!(!game.trade_route_destinations(0, home).any(|c| c == abroad));
    let offered: Vec<u32> = view.trade_route_destinations(0, home).collect();
    assert_eq!(offered, [second], "and trades at home");
}

#[test]
fn a_hosts_list_is_not_taken_for_the_whole_of_it() {
    let (mut game, home, second, abroad) = a_rich_neighbour();
    let quote = Yields::default();
    game.observed_route_options = Arc::new([((home, second), quote)].into_iter().collect());
    game.host_observed = Arc::new([(8, 12)].into_iter().collect());
    let view = game.player_decision_view(0);
    assert_eq!(view.observed_route_options, game.observed_route_options);
    assert!(!view.chooser_leaves_out(0, home, abroad));
}

#[test]
fn a_city_founded_since_the_list_was_read_can_be_traded_with() {
    let (game, home, _, _) = a_rich_neighbour();
    let mut view = game.player_decision_view(0);
    let new = view.place_city(0, (8, 18), None);
    assert!(view.trade_route_destinations(0, home).any(|c| c == new));
}
