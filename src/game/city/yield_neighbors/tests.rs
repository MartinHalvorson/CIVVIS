use super::*;

fn game() -> Game {
    let mut game = Game::new_full(2, 24, 16, 73_120, 250, 0, false);
    game.map = WorldMap::new(8, 7);
    game
}

fn verify(game: &Game, pos: Pos) -> Yields {
    let mut expected = Yields {
        gold: -0.0,
        science: 0.125,
        ..Yields::default()
    };
    let mut actual = expected;
    let mut expected_lines = Vec::new();
    for n in game.nbrs(pos) {
        let tile = &game.map.tiles[&n];
        if let Some(f) = tile.feature {
            expected.add(game.rules.features[f].adjacent_yields);
        }
        if tile.improvement == Some(crate::name!("nazca_line")) {
            expected_lines.push(n);
        }
    }
    let mut lines = Vec::new();
    game.add_neighbor_yields(pos, &mut actual, |tile| lines.push(tile.pos));
    assert_eq!(lines, expected_lines);
    assert_eq!(actual, expected);
    assert_eq!(actual.gold.to_bits(), expected.gold.to_bits());
    actual
}

#[test]
fn a_zero_bonus_is_checked_again_on_a_rules_or_terrain_change() {
    let mut game = game();
    let pos = (2, 3);
    let n = game.nbrs(pos)[0];
    verify(&game, pos);
    let index = game.map.tiles.index_of(pos).unwrap();
    assert!(matches!(
        game.query_memo.yield_neighbors.borrow().plots[index],
        Neighbors::Bare
    ));
    game.map.tiles.get_mut(&n).unwrap().feature = Some(crate::name!("forest"));
    verify(&game, pos);
    assert!(matches!(
        game.query_memo.yield_neighbors.borrow().plots[index],
        Neighbors::Zero
    ));
    assert_eq!(verify(&game, pos).food, 0.0);
    Arc::make_mut(&mut game.rules)
        .features
        .get_mut("forest")
        .unwrap()
        .adjacent_yields
        .food = 1.25;
    assert_eq!(verify(&game, pos).food, 1.25);
    for tile in game.map.tiles.values_mut() {
        tile.feature = None;
        tile.improvement = Some(crate::name!("nazca_line"));
    }
    assert_eq!(verify(&game, pos).food, 0.0);
    verify(&game, pos);
}

#[test]
fn sibling_maps_can_write_the_same_tile_with_different_effects() {
    let mut game = game();
    let pos = (2, 3);
    let n = game.nbrs(pos)[1];
    let mut other = game.map.clone();
    other.tiles.get_mut(&n).unwrap().feature = Some(crate::name!("uluru"));
    game.map.tiles.get_mut(&n).unwrap().feature = None;
    assert_eq!(game.map.tiles.epoch(), other.tiles.epoch());
    assert_eq!(game.map.tiles.write_chain(), other.tiles.write_chain());
    assert_eq!(verify(&game, pos).faith, 0.0);
    game.map = other;
    assert_eq!(verify(&game, pos).faith, 2.0);
}

#[test]
fn fresh_reads_match_the_position_walk_across_seams_and_changed_topology() {
    let mut game = game();
    for map in [
        WorldMap::arena(8, 7),
        WorldMap::new(8, 7),
        WorldMap::mobius(8, 7),
        WorldMap::globe(2),
    ] {
        game.map = map;
        for (i, tile) in game.map.tiles.values_mut().enumerate() {
            match i % 11 {
                1 => tile.feature = Some(crate::name!("forest")),
                3 => tile.feature = Some(crate::name!("uluru")),
                8 => tile.improvement = Some(crate::name!("nazca_line")),
                _ => {}
            }
        }
        for _ in 0..2 {
            for &p in game.map.tiles.keys() {
                verify(&game, p);
            }
        }
    }
    game.map = WorldMap::arena(8, 7);
    game.map.tiles.get_mut(&(7, 0)).unwrap().feature = Some(crate::name!("uluru"));
    assert_eq!(verify(&game, (0, 0)).faith, 0.0);
    game.map.topology = crate::world::Topology::Cylinder;
    assert_eq!(verify(&game, (0, 0)).faith, 2.0);
}
