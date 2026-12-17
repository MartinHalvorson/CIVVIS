use super::tests::walled_city;
use super::*;

/// `walled_city` on open grassland with a healthy Catapult of ours seven
/// tiles out: past the staging read, within the muster's.
fn gun_at_the_muster_line() -> (Game, u32, u32) {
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
    let at = (city.0 - 7, city.1);
    assert_eq!(g.wdist(at, city), 7, "fixture: the gun's tile");
    let gun = g.spawn_unit("catapult", 0, at);
    (g, cid, gun)
}
