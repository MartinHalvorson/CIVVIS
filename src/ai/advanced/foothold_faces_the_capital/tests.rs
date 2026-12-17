use super::super::{AdvancedAi, GrandStrategy, VictoryTarget};
use super::FOOTHOLD_VALUE;
use crate::game::Game;

/// Our capital far west; the rival's capital far east, with one town 9
/// tiles from it and another, nearer us, 13 tiles from it.
fn board() -> (Game, u32, u32) {
    let mut g = Game::new_full(2, 40, 24, 373_207, 300, 0, false);
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
    }
    g.found_city_for(0, (6, 10), None);
    let capital = g.found_city_for(1, (32, 10), None);
    assert!(g.cities[&capital].is_capital);
    let foothold = g.found_city_for(1, (23, 10), None);
    let nearer = g.found_city_for(1, (19, 10), None);
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    (g, foothold, nearer)
}
