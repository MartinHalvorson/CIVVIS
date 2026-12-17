//! `siege-keeps-a-shooter`: see `siege_wall_keepers`.

use super::tests::{at_distance, walled_city};
use super::*;
use crate::ai::advanced::battle_planner::DangerField;

/// `walled_city` on open grassland, at war, healing on, its walls at `walls`
/// and a siege of it in Reduce.
fn breached(walls: i32) -> (Game, u32, AdvancedAi) {
    let (mut g, cid) = walled_city();
    let city = g.cities[&cid].pos;
    for tile in g.map.tiles.values_mut() {
        if tile.pos != city {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
        }
    }
    g.at_war.insert((0, 1));
    g.tactics.heal = true;
    g.cities.get_mut(&cid).unwrap().wall_hp = walls;
    let mut ai = AdvancedAi::new();
    ai.enable_siege_train();
    ai.sieges.insert(
        cid,
        Siege {
            stage: SiegeStage::Reduce,
            taker: None,
            entered: 25,
            assessed: 29,
            posts: BTreeMap::new(),
            short_since: None,
        },
    );
    (g, cid, ai)
}

/// Two shooters of `kind` two tiles out, at `hps`.
fn shooters(g: &mut Game, cid: u32, kind: &str, hps: [i32; 2]) -> [u32; 2] {
    let tiles = at_distance(g, cid, 2);
    let first = g.spawn_unit(kind, 0, tiles[0]);
    let second = g.spawn_unit(
        kind,
        0,
        *tiles
            .iter()
            .find(|pos| g.wdist(**pos, tiles[0]) >= 2)
            .unwrap(),
    );
    g.units.get_mut(&first).unwrap().hp = hps[0];
    g.units.get_mut(&second).unwrap().hp = hps[1];
    [first, second]
}
