use super::*;
use crate::ai::{AdvancedAi, Ai};

type Census = (
    Vec<(Name, i32)>,
    Vec<Vec<usize>>,
    Vec<Vec<(Name, i32)>>,
    Vec<Vec<(Name, i32, i32)>>,
);

/// Everything a census answers with, in an order that can be compared: the
/// hashed counts are sorted, the lists are already in a fixed order.
fn census(context: &MonopolyContext) -> Census {
    let sorted = |counts: &crate::fast_map::FastMap<Name, i32>| {
        let mut counts: Vec<(Name, i32)> = counts.iter().map(|(k, v)| (*k, *v)).collect();
        counts.sort();
        counts
    };
    (
        sorted(&context.world_counts),
        context.minors.clone(),
        context.connected.iter().map(sorted).collect(),
        context.held.clone(),
    )
}

/// The census as a successful action leaves it to be asked for next: the
/// current one cleared, the last one kept for its walks.
fn after_an_action(game: &Game) -> Arc<MonopolyContext> {
    game.query_memo.monopoly_context.borrow_mut().take();
    game.monopoly_context()
}

fn fresh(game: &Game) -> Census {
    census(&game.build_monopoly_context())
}

#[cfg(any())]
fn a_kept_monopoly_census_is_walked_again_exactly_where_its_inputs_moved() {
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
    let home = game
        .cities
        .values()
        .find(|city| city.owner == 0)
        .unwrap()
        .id;
    let owned: Vec<Pos> = game.cities[&home]
        .owned_tiles
        .iter()
        .copied()
        .filter(|position| game.city_at(*position).is_none())
        .take(3)
        .collect();
    assert_eq!(owned.len(), 3);
    for position in &owned {
        let tile = game.map.tiles.get_mut(position).unwrap();
        tile.resource = Some(crate::name!("wine"));
        tile.improvement = Some(crate::name!("plantation"));
    }
    let rival = game
        .cities
        .values()
        .find(|city| city.owner == 1)
        .unwrap()
        .id;
    let rival_copy = game.cities[&rival]
        .owned_tiles
        .iter()
        .copied()
        .find(|position| game.city_at(*position).is_none())
        .unwrap();
    let tile = game.map.tiles.get_mut(&rival_copy).unwrap();
    tile.resource = Some(crate::name!("wine"));
    tile.improvement = Some(crate::name!("plantation"));

    let first = game.monopoly_context();
    assert_eq!(census(&first), fresh(&game));
    assert_eq!(
        first.held[0],
        vec![(crate::name!("wine"), 4, 3)],
        "three of the world's four copies is a Monopoly"
    );
    assert!(first.held[1].is_empty() && first.held[2].is_empty());

    // A choice that writes a player and neither a tile nor a city — a tech,
    // say — is answered by the census already made, not a copy of it.
    game.players[1].techs.insert(crate::name!("currency"));
    let kept = after_an_action(&game);
    assert!(Arc::ptr_eq(&first, &kept));

    // A tile write: the world count moves, and with it every share of it.
    game.map.tiles.get_mut(&rival_copy).unwrap().resource = None;
    let tiles_moved = after_an_action(&game);
    assert_eq!(census(&tiles_moved), fresh(&game));
    assert_eq!(tiles_moved.held[0], vec![(crate::name!("wine"), 3, 3)]);

    // A city write that leaves every holding where it was is walked again
    // and comes out the same.
    game.cities.get_mut(&rival).unwrap().pop += 1;
    let city_written = after_an_action(&game);
    assert!(!Arc::ptr_eq(&tiles_moved, &city_written));
    assert_eq!(census(&city_written), census(&tiles_moved));

    // A city that loses a tile loses the copy on it, while the world still
    // counts the copy: the map walk is kept, the holdings walk is not.
    game.cities
        .get_mut(&home)
        .unwrap()
        .owned_tiles
        .retain(|position| *position != owned[0]);
    let border_moved = after_an_action(&game);
    assert_eq!(census(&border_moved), fresh(&game));
    assert_eq!(border_moved.world_counts, city_written.world_counts);
    assert_eq!(border_moved.held[0], vec![(crate::name!("wine"), 3, 2)]);

    // The answers read from the census follow it.
    assert_eq!(
        game.monopoly_bonuses(0).0,
        5.0,
        "two of three is a Monopoly"
    );
}

/// Every seat's turn of a played game, with city-states, ends on a census
/// built from the one before it; each must be the census a fresh walk makes.
/// The game is long enough that both of the census's lists fill: seats hold
/// Monopolies and city-states find Suzerains.
#[cfg(any())]
fn a_kept_monopoly_census_answers_as_a_fresh_one_through_a_played_game() {
    let seed = crate::rng::fixture_seed("MONOPOLYCENSUS", 90_003);
    let mut game = Game::new_with(GameOptions::new(4, 32, 22, seed, 400, 4));
    game.game_modes.insert("monopolies".to_owned());
    let mut ais = AdvancedAi::fleet(&game);
    let (mut held, mut patrons) = (0, 0);
    while game.turn < 160 && game.winner.is_none() {
        let pid = game.current;
        ais[pid].take_turn(&mut game, pid);
        if game.winner.is_none() && game.current == pid {
            let _ = game.apply(pid, &Action::EndTurn);
        }
        let context = after_an_action(&game);
        assert_eq!(census(&context), fresh(&game), "turn {}", game.turn);
        held += context.held.iter().filter(|list| !list.is_empty()).count();
        patrons += context
            .minors
            .iter()
            .filter(|list| !list.is_empty())
            .count();
    }
    assert!(patrons > 0, "some city-state found a Suzerain");
    assert!(held > 0, "some seat held a Monopoly");
}

/// A city-state's copies count for its Suzerain as they lie, with no improvement on them
/// (`1c5030`); a major's own copy, and its rivals', count only once they are worked.
#[cfg(any())]
fn a_city_states_copies_count_for_its_suzerain_unimproved() {
    let mut game = Game::new_full(2, 28, 18, 91_704, 300, 0, false);
    game.game_modes.insert("monopolies".to_owned());
    let minor = city_state_unique_tests::add_city_state(&mut game, "Zanzibar");
    let mut homes = Vec::new();
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        homes.push(game.found_city_for(pid, game.units[&settler].pos, None));
    }
    let free = (game.map.tiles.keys().copied())
        .find(|&at| {
            let land = |at: &Pos| game.map.tiles[at].owner_city.is_none();
            !game.rules.is_water(&game.map.tiles[&at]) && game.wdisk(at, 3).iter().all(land)
        })
        .expect("open land for a city-state");
    homes.push(game.found_city_for(minor, free, None));
    for tile in game.map.tiles.values_mut() {
        tile.resource = None;
        tile.improvement = None;
    }
    let wine = crate::name!("wine");
    let beside = |game: &Game, city: u32| {
        let tiles = game.cities[&city].owned_tiles.iter().copied();
        let bare = |at: &Pos| game.city_at(*at).is_none() && !game.map.tiles[at].submerged;
        tiles.filter(bare).collect::<Vec<Pos>>()
    };
    let theirs = beside(&game, homes[2])[..3].to_vec();
    let ours = beside(&game, homes[0])[0];
    let rivals = beside(&game, homes[1])[0];
    for at in theirs.iter().chain([&ours, &rivals]) {
        game.map.tiles.get_mut(at).unwrap().resource = Some(wine);
    }
    assert!(
        after_an_action(&game).held[0].is_empty(),
        "not their Suzerain"
    );

    city_state_unique_tests::make_suzerain(&mut game, 0, minor);
    game.board_written();
    assert_eq!(game.suzerain_of(minor), Some(0));
    let unworked = after_an_action(&game);
    assert_eq!(census(&unworked), fresh(&game));
    assert_eq!(
        unworked.held[0],
        vec![(wine, 5, 3)],
        "without a copy of its own"
    );
    assert!(unworked.held[1].is_empty() && unworked.held[minor].len() == 1);

    // Its own fourth copy is one of the five only when it is worked.
    game.map.tiles.get_mut(&ours).unwrap().improvement = Some(crate::name!("plantation"));
    assert_eq!(after_an_action(&game).held[0], vec![(wine, 5, 4)]);
    // Land the sea has taken is not in the world's count, so it is in nobody's.
    game.map.tiles.get_mut(&theirs[0]).unwrap().submerged = true;
    assert_eq!(after_an_action(&game).held[0], vec![(wine, 4, 3)]);
}

/// A Builder stopped by a zone of control is refused before anything is forgotten.
#[cfg(any())]
fn a_refused_action_keeps_the_census() {
    let mut game = Game::new_full(2, 24, 16, 91_702, 200, 0, false);
    let home = game.units[&game.player_unit_ids(0)[0]].pos;
    let builder = game.spawn_unit("builder", 0, home);
    game.units.get_mut(&builder).unwrap().zoc_stopped = true;
    game.monopoly_context();
    let farm = Action::Improve {
        unit: builder,
        improvement: crate::name!("farm"),
    };
    let refusal = game.apply(0, &farm).unwrap_err();
    assert!(refusal.contains("zone of control"), "{refusal}");
    assert!(game.query_memo.monopoly_context.borrow().is_some());
}
