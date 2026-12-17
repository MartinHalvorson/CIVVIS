use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::ai::advanced::VictoryTarget;

/// Our city and a rival on one grassland island, a second rival's city on
/// another; ocean everywhere else, so the map's wrap cannot join them.
fn two_shores() -> Game {
    let mut g = Game::new_full(3, 40, 24, 936_611, 650, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.feature = None;
        tile.hills = false;
        let (x, y) = tile.pos;
        let land = (8..=16).contains(&y) && ((3..=18).contains(&x) || (26..=35).contains(&x));
        tile.terrain = if land {
            crate::name!("grassland")
        } else {
            crate::name!("ocean")
        };
    }
    g.found_city_for(0, (10, 12), None);
    g.found_city_for(1, (16, 12), None);
    g.found_city_for(2, (30, 12), None);
    for pid in 0..3 {
        for other in 0..3 {
            if pid != other {
                g.players[pid].met.insert(other);
            }
        }
        g.players[pid].explored.extend(g.map.tiles.keys().copied());
    }
    g.current = 0;
    g.turn = 60;
    g
}
