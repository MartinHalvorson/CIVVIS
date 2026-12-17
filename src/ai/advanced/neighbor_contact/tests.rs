use super::*;
use crate::name;

fn opening() -> (Game, u32, u32) {
    let mut g = Game::new_full(2, 28, 18, 91_090_001, 250, 0, false);
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| g.units[uid].kind == "settler")
        .unwrap();
    let pos = g.units[&settler].pos;
    g.found_city_for(0, pos, None);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.map.clear_rivers();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    let a = g.spawn_test_unit("scout", 0, pos);
    let b = g.spawn_test_unit("scout", 0, pos);
    g.players[0].explored.clear();
    let visible = g.wdisk(pos, 2);
    g.players[0].explored.extend(visible);
    (g, a, b)
}
