use super::*;

/// Two empires on grassland, with a city each, and one city-state. Seat 0 has
/// seen none of it, and a volcanic wonder nobody has found stands in the open.
fn unseen_world() -> (Game, usize, Pos) {
    let mut game = Game::new_full(2, 60, 26, 7_120, 300, 1, false);
    for tile in game.map.tiles.values_mut() {
        *tile = crate::world::Tile::new(tile.pos);
        tile.terrain = crate::name!("grassland");
        tile.continent = Some(0);
    }
    game.map.clear_rivers();
    let minor = game
        .players
        .iter()
        .find(|player| player.is_city_state())
        .unwrap()
        .id;
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        if game.units[&uid].owner != minor {
            game.remove_unit(uid);
        }
    }
    game.current = 1;
    let settler = game.spawn_unit("settler", 1, at(50, 5));
    game.apply(1, &Action::FoundCity { unit: settler }).unwrap();
    game.current = 0;
    let wonder = at(20, 20);
    game.map.tiles.get_mut(&wonder).unwrap().feature = Some(crate::name!("mount_everest"));
    for player in 0..2 {
        let player = &mut game.players[player];
        player.explored.clear();
        player.discovered_natural_wonders.clear();
        player.met.clear();
        player.lap_bands.clear();
        player.went_around = false;
        player.counters = Default::default();
        player.era_score = 0;
    }
    (game, minor, wonder)
}

fn at(col: i32, row: i32) -> Pos {
    crate::hex::offset_to_axial(col, row)
}

fn awards(game: &Game, moment: &str) -> i64 {
    let key = format!("historic_moment_awards:{moment}");
    game.players[0].counters.get(&key).copied().unwrap_or(0)
}

const FOUND: &str = "MOMENT_FIND_NATURAL_WONDER_FIRST_IN_WORLD";

#[cfg(any())]
fn a_new_suzerain_gets_the_city_states_whole_map() {
    let (mut game, minor, wonder) = unseen_world();
    let abroad = at(50, 6);
    game.players[minor].explored.extend([wonder, abroad]);
    game.land_envoys(0, minor, 2);
    assert!(
        !game.players[0].explored.contains(&wonder),
        "no Suzerain yet"
    );

    game.land_envoys(0, minor, 1);
    assert_eq!(game.suzerain_of_uncached(minor), Some(0));
    let known = game.players[minor].explored.clone();
    assert!(known
        .iter()
        .all(|pos| game.players[0].explored.contains(pos)));
    assert_eq!(awards(&game, FOUND), 1);
    assert!(game.players[0].met.contains(&1), "their land is on the map");
    assert!(
        !game.player_visibility(0).contains(&wonder),
        "a map, no sight"
    );
    assert_eq!(
        game.players[0].remembered_tiles[&wonder].tile.feature,
        Some(crate::name!("mount_everest"))
    );
}

#[cfg(any())]
fn a_governors_suzerain_gets_the_map_as_the_turn_begins() {
    let (mut game, minor, wonder) = unseen_world();
    game.players[minor].explored.insert(wonder);
    game.players[0].envoys.push((minor, 3));
    game.show_city_state_maps(0);
    assert!(game.players[0].explored.contains(&wonder));
}

#[cfg(any())]
fn a_city_state_met_at_war_keeps_its_map() {
    let (mut game, minor, wonder) = unseen_world();
    game.players[minor].explored.insert(wonder);
    game.players[0].met_at_war.push(minor);
    game.land_envoys(0, minor, 3);
    assert_eq!(game.suzerain_of_uncached(minor), Some(0));
    assert!(!game.players[0].explored.contains(&wonder));
    assert_eq!(awards(&game, FOUND), 0);
}

#[cfg(any())]
fn a_satellite_shows_the_world_and_is_no_voyage_around_it() {
    let (mut game, minor, wonder) = unseen_world();
    game.show_the_world(0);
    let seat = &game.players[0];
    assert!(game.map.tiles.keys().all(|pos| seat.explored.contains(pos)));
    assert!(seat.met.contains(&1) && seat.met.contains(&minor));
    assert!(seat
        .discovered_natural_wonders
        .iter()
        .any(|w| *w == "mount_everest"));
    assert_eq!(awards(&game, FOUND), 1);

    game.spawn_unit("warrior", 0, wonder_side(wonder));
    game.refresh_player_visibility(0);
    game.update_world_lap(0, &[wonder]);
    for moment in [
        "MOMENT_WORLD_CIRCUMNAVIGATED",
        "MOMENT_WORLD_CIRCUMNAVIGATED_FIRST_IN_WORLD",
    ] {
        assert_eq!(awards(&game, moment), 0, "{moment}");
    }
}

fn wonder_side(wonder: Pos) -> Pos {
    crate::hex::neighbors(wonder)[0]
}
