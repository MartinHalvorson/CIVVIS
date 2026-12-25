//! The straight walk of a trade route, kept (`Game::route_walk`).

use super::*;

#[cfg(any())]
fn a_kept_route_walk_is_the_walk_on_the_map_as_it_now_stands() {
    let mut game = Game::new_full(2, 24, 16, 91_171, 100, 0, false);
    let land: Vec<Pos> = game
        .map
        .tiles
        .iter()
        .filter(|(_, tile)| game.rules.is_passable(tile) && !game.rules.is_water(tile))
        .map(|(pos, _)| *pos)
        .collect();
    let from = land[0];
    let to = *land
        .iter()
        .find(|pos| game.wdist(from, **pos) >= 4)
        .expect("land four tiles away");
    let walk = game.route_walk(from, to);
    assert_eq!(&walk[..], &game.route_walk_uncached(from, to)[..]);
    assert!(walk.len() >= 2, "the walk takes a few steps: {walk:?}");
    // Asked again on the same map, the kept walk is handed back.
    assert!(std::sync::Arc::ptr_eq(&walk, &game.route_walk(from, to)));

    // A mountain on the first step turns the walk; the kept one is dropped.
    game.map.tiles.get_mut(&walk[0]).unwrap().terrain = crate::name!("mountain");
    let turned = game.route_walk(from, to);
    assert_eq!(&turned[..], &game.route_walk_uncached(from, to)[..]);
    assert_ne!(
        turned.first(),
        walk.first(),
        "the walk steps around the mountain"
    );

    // A copy walks its own map.
    let copy = game.clone();
    assert_eq!(&copy.route_walk(from, to)[..], &turned[..]);
}
