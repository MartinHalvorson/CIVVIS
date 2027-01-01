use super::*;

const SILK: &str = "silk";

/// Two majors and a city-state, each with one city and nothing connected.
fn board() -> (Game, usize) {
    let mut game = Game::new_full(2, 40, 24, 774_262, 250, 1, false);
    let minor = game.players.iter().find(|p| p.is_city_state()).unwrap().id;
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    for seat in [0, 1] {
        let mut free: Vec<Pos> = game.map.tiles.keys().copied().collect();
        free.sort_by_key(|at| {
            let near = game.cities.values().map(|city| game.wdist(city.pos, *at));
            (std::cmp::Reverse(near.min()), *at)
        });
        game.found_city_for(seat, free[0], None);
    }
    game.board_written();
    (game, minor)
}

/// Improve one more plot of `resource` beside the seat's first city.
fn connect(game: &mut Game, seat: usize, resource: &str) -> Pos {
    let city = game.player_city_ids(seat)[0];
    let around = game.nbrs(game.cities[&city].pos);
    let bare = around
        .into_iter()
        .find(|at| game.map.tiles[at].resource.is_none());
    let at = bare.unwrap();
    let improvement = Name::new(&game.rules.resources[resource].improvement);
    let tile = game.map.tiles.get_mut(&at).unwrap();
    tile.owner_city = Some(city);
    tile.resource = Some(Name::new(resource));
    tile.improvement = Some(improvement);
    let owned = &mut game.cities.get_mut(&city).unwrap().owned_tiles;
    if !owned.contains(&at) {
        owned.push(at);
    }
    game.board_written();
    at
}

fn sell(game: &mut Game, from: usize, to: usize, resource: &str, copies: i32) {
    let mut offer = DealItems::default();
    offer.resources.insert(resource.to_string(), copies);
    let id = game.active_trade_deals.len() as u32 + 1;
    game.active_trade_deals.push(ActiveTradeDeal {
        id,
        from,
        to,
        offer,
        request: DealItems::default(),
        started: game.turn,
        ends: game.turn + 5,
    });
    game.board_written();
}

fn send_home(game: &mut Game, seat: usize, luxury: &str) {
    let city = game.player_city_ids(seat)[0];
    let keepsakes = &mut game.cities.get_mut(&city).unwrap().keepsakes;
    keepsakes.send_home(Name::new(luxury));
    game.board_written();
}

fn enjoys(game: &Game, seat: usize, luxury: &str) -> bool {
    game.empire_luxury_names(seat).contains(&Name::new(luxury))
}

#[test]
fn every_source_adds_its_copies() {
    let (mut game, minor) = board();
    let counts = |game: &Game| {
        [
            game.connected_resource_count(0, SILK),
            game.controlled_resource_count(0, SILK),
            game.resource_access_count(0, SILK),
        ]
    };
    assert_eq!(counts(&game), [0, 0, 0]);
    connect(&mut game, 0, SILK);
    let second = connect(&mut game, 0, SILK);
    assert_eq!(counts(&game), [2, 2, 2]);
    connect(&mut game, minor, SILK);
    assert_eq!(counts(&game), [2, 2, 2], "leads no city-state");
    game.players[0].envoys.retain(|(at, _)| *at != minor);
    game.players[0].envoys.push((minor, 3));
    game.board_written();
    assert_eq!(counts(&game), [2, 3, 3], "a client's");
    send_home(&mut game, 0, SILK);
    assert_eq!(counts(&game), [2, 3, 4], "a Great Merchant's");
    sell(&mut game, 1, 0, SILK, 2);
    assert_eq!(counts(&game), [2, 3, 6], "bought");
    sell(&mut game, 0, 1, SILK, 1);
    assert_eq!(counts(&game), [2, 3, 5], "and sold");
    game.map.tiles.get_mut(&second).unwrap().pillaged = true;
    assert_eq!(counts(&game), [1, 2, 4], "pillaged");
    game.turn += 5;
    assert_eq!(counts(&game), [1, 2, 3], "the deals ran out");
    assert_eq!(game.luxuries_of_their_own(0), [Name::new(SILK)]);
}

/// The kinds an empire enjoys were counted apart from its copies, and one from
/// a Great Merchant was looked at only where the land and the deals left none.
#[test]
fn the_last_copy_is_enjoyed_wherever_it_comes_from() {
    let (mut game, _) = board();
    connect(&mut game, 0, SILK);
    send_home(&mut game, 0, SILK);
    assert_eq!(game.resource_access_count(0, SILK), 2);
    sell(&mut game, 0, 1, SILK, 1);
    assert_eq!(game.resource_access_count(0, SILK), 1);
    assert!(enjoys(&game, 0, SILK) && enjoys(&game, 1, SILK));
    sell(&mut game, 0, 1, SILK, 1);
    assert_eq!(game.resource_access_count(0, SILK), 0);
    assert!(!enjoys(&game, 0, SILK));
}

#[test]
fn amani_shares_one_copy_with_a_seat_that_has_none() {
    let (mut game, minor) = board();
    game.players[0].envoys.clear();
    connect(&mut game, minor, SILK);
    connect(&mut game, minor, SILK);
    let amani = GovernorState {
        city: Some(game.player_city_ids(minor)[0]),
        assigned_turn: 0,
        disabled_until: 0,
        promotions: BTreeSet::from(["affluence".to_string()]),
    };
    game.turn = 10;
    game.players[0]
        .governor_roster
        .insert("amani".to_string(), amani);
    game.sync_governor_cities(0);
    game.board_written();
    assert_eq!(game.suzerain_of(minor), None);
    let copies = |game: &Game| {
        let holdings = game.holdings(0);
        assert_eq!(
            holdings.available(Name::new(SILK)),
            holdings.copies(Name::new(SILK))
        );
        (holdings.copies(Name::new(SILK)), enjoys(game, 0, SILK))
    };
    assert_eq!(copies(&game), (1, true));
    connect(&mut game, 0, SILK);
    assert_eq!(copies(&game), (1, true), "no second one");
    sell(&mut game, 0, 1, SILK, 1);
    assert_eq!(copies(&game), (1, true), "their own is gone");
}

/// The host's count is the whole of it, also for a seat that has sold a copy
/// it no longer has.
#[test]
fn the_host_counts_a_copy_owed_as_none() {
    let (mut game, _) = board();
    let silk = Name::new(SILK);
    sell(&mut game, 0, 1, SILK, 1);
    assert_eq!(game.resource_access_count(0, SILK), 0);
    game.observe_luxuries(0, &BTreeMap::from([(silk, 2)]));
    game.board_written();
    assert_eq!(game.resource_access_count(0, SILK), 2);
    assert!(enjoys(&game, 0, SILK));
    game.observe_luxuries(0, &BTreeMap::new());
    game.board_written();
    assert_eq!(game.resource_access_count(0, SILK), 0);
}

/// What a seat has connected is kept by its tiles and cities, so a board that
/// differs in either is counted anew, and the first one still reads the same.
#[test]
fn a_kept_count_belongs_to_one_board() {
    let (mut game, minor) = board();
    let plot = connect(&mut game, 0, SILK);
    let silk = Name::new(SILK);
    let first = game.connected_resources(0);
    assert_eq!(first.of(silk), 1);
    assert!(Arc::ptr_eq(&first, &game.connected_resources(0)), "kept");
    let mut other = game.clone();
    other.map.tiles.get_mut(&plot).unwrap().improvement = None;
    assert_eq!(other.connected_resources(0).of(silk), 0);
    let mut other = game.clone();
    let city = other.player_city_ids(0)[0];
    let owned = &mut other.cities.get_mut(&city).unwrap().owned_tiles;
    owned.retain(|at| *at != plot);
    assert_eq!(other.connected_resources(0).of(silk), 0);
    for seat in [1, minor] {
        assert_eq!(game.connected_resources(seat).of(silk), 0);
    }
    assert_eq!(game.connected_resources(0).of(silk), 1);
}

/// The count stands while others work their land, on the board and on a view of
/// it in turn, and falls with the first write to a tile of the seat's own.
#[test]
fn a_kept_count_outlives_writes_to_other_land() {
    let (mut game, _) = board();
    let plot = connect(&mut game, 0, SILK);
    let theirs = connect(&mut game, 1, SILK);
    let silk = Name::new(SILK);
    let first = game.connected_resources(0);
    let mut view = game.clone();
    let mut count = |board: &mut Game| {
        let tile = board.map.tiles.get_mut(&theirs).unwrap();
        tile.pillaged = !tile.pillaged;
        board.connected_resources(0)
    };
    let counted = [&mut game, &mut view].map(&mut count);
    for _ in 0..3 {
        for (board, before) in [&mut game, &mut view].into_iter().zip(&counted) {
            assert_eq!(**before, *first);
            assert!(Arc::ptr_eq(before, &count(board)), "kept");
        }
    }
    game.map.tiles.get_mut(&plot).unwrap().pillaged = true;
    assert_eq!(game.connected_resources(0).of(silk), 0);
    assert_eq!(view.connected_resources(0).of(silk), 1);
    for tile in view.map.tiles.values_mut() {
        tile.resource = None;
    }
    assert_eq!(view.connected_resources(0).of(silk), 0, "the whole map");
}

/// A strategic resource is counted by what is in store.
#[test]
fn a_strategic_resource_is_available_from_the_stockpile() {
    let (mut game, _) = board();
    let iron = crate::name!("iron");
    connect(&mut game, 0, "iron");
    game.players[0].strategic_resources.insert(iron, 12.75);
    assert_eq!(game.holdings(0).available(iron), 12);
    assert_eq!(game.resource_access_count(0, "iron"), 12);
    assert_eq!(game.resource_access_count(0, "nothing"), 0);
}

/// What an empire enjoys is asked for every time its cities are fed anew, and is made again
/// only when one of its sources is no longer what it was.
#[test]
fn the_kinds_enjoyed_are_kept_until_a_source_changes() {
    let (mut game, minor) = board();
    connect(&mut game, 0, SILK);
    connect(&mut game, minor, "tea");
    connect(&mut game, 1, "wine");
    let silk = game.amenity_kinds(0);
    assert_eq!(silk.len(), 1);
    let city = game.player_city_ids(0)[0];
    game.cities.get_mut(&city).unwrap().pop += 3;
    game.players[0].gold += 100.0;
    let center = game.cities[&city].pos;
    game.map.tiles.get_mut(&center).unwrap().disaster_science += 1;
    game.board_written();
    assert!(Arc::ptr_eq(&silk, &game.amenity_kinds(0)));

    let mut sizes = Vec::new();
    let mut look = |game: &Game| {
        let kinds = game.amenity_kinds(0);
        assert_eq!(*kinds, game.amenity_kinds_uncached(0));
        sizes.push(kinds.len());
    };
    game.players[0].envoys.retain(|(at, _)| *at != minor);
    game.players[0].envoys.push((minor, 3));
    game.board_written();
    look(&game);
    game.players[minor].civ = "Zanzibar".to_string();
    game.board_written();
    look(&game);
    send_home(&mut game, 0, "jade");
    look(&game);
    sell(&mut game, 1, 0, "wine", 1);
    look(&game);
    sell(&mut game, 0, 1, SILK, 1);
    look(&game);
    game.turn += 5;
    game.board_written();
    look(&game);
    game.players[0].envoys.clear();
    game.board_written();
    look(&game);
    assert_eq!(sizes, [2, 4, 5, 6, 5, 5, 2]);
}
