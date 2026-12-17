use super::tests::walled_city;
use super::*;

/// `walled_city` with its walls down, on open grassland, at war, and our
/// Swordsman three tiles west of it.
fn unwalled_city_and_a_swordsman() -> (Game, u32, u32) {
    let (mut g, cid) = walled_city();
    let city = g.cities[&cid].pos;
    for tile in g.map.tiles.values_mut() {
        if tile.pos != city {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
        }
    }
    g.map_script = crate::setup::MapScript::Pangaea;
    g.turn = 30;
    g.at_war.insert((0, 1));
    g.cities.get_mut(&cid).unwrap().wall_hp = 0;
    let start = (city.0 - 3, city.1);
    assert_eq!(g.wdist(start, city), 3, "fixture: three tiles out");
    let sword = g.spawn_unit("swordsman", 0, start);
    (g, cid, sword)
}
