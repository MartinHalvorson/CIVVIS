//! [`KeptZones`]: region labels kept past the routing stamp must be the
//! labels a fresh whole-map flood draws.

use super::*;

const LAND: TraversalClass = TraversalClass {
    sea: false,
    embark: false,
    ocean: false,
};

const SEA: TraversalClass = TraversalClass {
    sea: true,
    embark: false,
    ocean: false,
};

/// An all-plains map and an interior tile of it.
fn plains_game(seed: u64) -> (Game, Pos) {
    let mut game = Game::new_full(2, 20, 14, seed, 40, 0, false);
    game.map.clear_rivers();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.district = None;
        tile.wonder = None;
        tile.hills = false;
        tile.road = 0;
    }
    let center = *game
        .map
        .tiles
        .keys()
        .find(|position| game.wdisk(**position, 4).len() == 61)
        .expect("the map has an interior tile");
    (game, center)
}

fn at(game: &Game, position: Pos) -> usize {
    game.map.tiles.index_of(position).expect("an indexed tile")
}

#[test]
fn a_masked_grid_at_the_same_epoch_replaces_warm_routes_and_zones() {
    let (mut game, center) = plains_game(64_101);
    game.edit_rules().enable_unknown_terrain();
    let east = hex::canon((center.0 + 1, center.1), game.map.width);
    let west = hex::canon((center.0 - 2, center.1), game.map.width);
    let unit = game.spawn_unit("warrior", 0, west);
    let goals = std::collections::HashSet::from([center, east]);
    let mut masked = game.map.tiles.clone();
    for pos in [center, east] {
        game.map.tiles.get_mut(&pos).unwrap().road = 1;
        let fog = masked.get_mut(&pos).unwrap();
        fog.terrain = crate::name!("unknown");
        fog.assumed_traversable = false;
        fog.assumed_navigable = true;
    }
    assert_eq!(game.map.tiles.epoch(), masked.epoch());
    assert_eq!(game.map.tiles.write_chain(), masked.write_chain());
    assert!(game.route_step_to_any(unit, &goals).is_some());
    let open = game.routing_zones(LAND);
    assert_ne!(open[at(&game, center)], 0);
    assert!(!game.routing.borrow().reverse_fields.is_empty());

    // A player view starts with its source game's cached regions. Also
    // exercise replacing the board in place with a live distance field.
    let mut view = game.clone();
    view.map.tiles = masked.clone();
    game.map.tiles = masked;
    for board in [&view, &game] {
        assert_eq!(*board.routing_zones(LAND), board.build_routing_zones(LAND));
        assert_eq!(board.routing_zones(LAND)[at(board, center)], 0);
        assert_ne!(board.routing_zones(SEA)[at(board, center)], 0);
        assert!(board.routing.borrow().reverse_fields.is_empty());
        assert_eq!(board.route_step_to_any(unit, &goals), None);
    }
}

#[test]
fn probe_labels_stay_on_their_branch_even_after_matching_writes() {
    let (mut parent, center) = plains_game(64_102);
    let mut probe = parent.clone();
    probe.map.tiles.get_mut(&center).unwrap().terrain = crate::name!("mountain");
    parent.map.tiles.get_mut(&center).unwrap().road = 1;
    assert_eq!(
        parent.map.tiles.write_chain(),
        probe.map.tiles.write_chain()
    );
    assert_eq!(probe.routing_zones(LAND)[at(&probe, center)], 0);
    parent.adopt_routing_zones_of(&probe);
    assert!(parent.routing.borrow().kept.iter().all(|k| k.class != LAND));
    assert_eq!(
        *parent.routing_zones(LAND),
        parent.build_routing_zones(LAND)
    );
}

#[test]
fn kept_region_labels_answer_what_a_fresh_flood_does() {
    let (mut game, center) = plains_game(64_100);
    let first = game.routing_zones(LAND);
    assert_eq!(*first, game.build_routing_zones(LAND));

    game.map.tiles.get_mut(&center).unwrap().road = 1;
    let after_road = game.routing_zones(LAND);
    assert!(
        Arc::ptr_eq(&first, &after_road),
        "a road moves no region, so the kept labels answer"
    );

    game.map.tiles.get_mut(&center).unwrap().terrain = crate::name!("mountain");
    let blocked = game.routing_zones(LAND);
    assert_eq!(
        blocked[at(&game, center)],
        0,
        "no land mover stands on a mountain"
    );
    assert_eq!(*blocked, game.build_routing_zones(LAND));

    game.map.tiles.get_mut(&center).unwrap().terrain = crate::name!("plains");
    assert_eq!(*game.routing_zones(LAND), game.build_routing_zones(LAND));
}

#[test]
fn kept_sea_labels_follow_a_city_founded_between_two_waters() {
    let (mut game, center) = plains_game(64_200);
    let west = hex::canon((center.0 - 1, center.1), game.map.width);
    let east = hex::canon((center.0 + 1, center.1), game.map.width);
    for water in [west, east] {
        game.map.tiles.get_mut(&water).unwrap().terrain = crate::name!("coast");
    }
    let apart = game.routing_zones(SEA);
    assert_ne!(
        apart[at(&game, west)],
        apart[at(&game, east)],
        "two waters a land tile apart are two regions"
    );

    game.place_city(0, center, None);
    let joined = game.routing_zones(SEA);
    assert_eq!(
        joined[at(&game, west)],
        joined[at(&game, east)],
        "a city centre carries ships from one to the other"
    );
    assert_eq!(*joined, game.build_routing_zones(SEA));
}

/// ★ A planner that forks one probe per city from the same game, spawns a
/// unit in each and routes it (`tourism_opportunity`) drew the same region
/// labels in every probe. Handed back to the planner, the labels the first
/// probe drew answer in the next one without a flood and equal a fresh
/// whole-map flood; labels drawn after a probe wrote a tile are not taken.
#[test]
fn a_probe_hands_its_region_labels_back_to_the_game_it_forked_from() {
    let (planner, center) = plains_game(71_203);
    assert!(
        planner
            .routing
            .borrow()
            .kept
            .iter()
            .all(|kept| kept.class != LAND),
        "fixture: the planner has drawn no land labels"
    );

    let mut first = planner.clone();
    first.spawn_unit("warrior", 0, center);
    assert_eq!(
        first.map.tiles.write_chain(),
        planner.map.tiles.write_chain(),
        "spawning the probe's unit writes no tile"
    );
    let drawn = first.routing_zones(LAND);
    planner.adopt_routing_zones_of(&first);

    let mut second = planner.clone();
    second.spawn_unit("warrior", 0, center);
    let answered = second.routing_zones(LAND);
    assert!(
        Arc::ptr_eq(&drawn, &answered),
        "the next probe answers from the labels the first one drew"
    );
    assert_eq!(*answered, second.build_routing_zones(LAND));

    // A probe whose grid moved drew at a chain the planner never reached.
    let (fresh, _) = plains_game(71_203);
    let mut moved = fresh.clone();
    moved.map.tiles.get_mut(&center).expect("a tile").terrain = crate::name!("mountain");
    let walled = moved.routing_zones(LAND);
    assert_eq!(
        walled[at(&moved, center)],
        0,
        "the probe's own labels see the wall"
    );
    fresh.adopt_routing_zones_of(&moved);
    assert!(
        fresh
            .routing
            .borrow()
            .kept
            .iter()
            .all(|kept| kept.class != LAND),
        "labels drawn on a written grid are left with it"
    );
    assert_eq!(
        *fresh.clone().routing_zones(LAND),
        fresh.build_routing_zones(LAND)
    );
}

#[test]
fn forgotten_boards_are_labelled_again_with_the_same_answer() {
    let (mut game, center) = plains_game(64_140);
    let island = hex::canon((center.0 + 2, center.1), game.map.width);
    for shore in game.map.neighbors(island) {
        game.map.tiles.get_mut(&shore).unwrap().terrain = crate::name!("coast");
    }
    let unit = game.spawn_unit("warrior", 0, center);
    let near = hex::canon((center.0 - 2, center.1), game.map.width);
    let steps = |game: &Game| {
        [
            game.route_step(unit, near, 0),
            game.route_step(unit, island, 0),
        ]
    };
    let kept = || {
        (
            ZONE_CACHE.with_borrow(|sets| {
                let boards = sets.iter().flat_map(|set| set.ways.iter().flatten());
                boards.count()
            }),
            BOARD_ZONES_CACHE.with_borrow(Vec::len),
        )
    };

    let first = steps(&game);
    assert!(first[0].is_some() && first[1].is_none(), "{first:?}");
    assert_ne!(kept(), (0, 0));
    forget_boards();
    assert_eq!(kept(), (0, 0));
    assert_eq!(steps(&game), first);
}
