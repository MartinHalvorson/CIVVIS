//! The packed mask of a tile and the rule it packs say the same.
use super::*;

/// The flood asks `tile_mask`, everything else asks `can_traverse_indexed`.
/// Sunk land that is still walked was in one and not in the other (#10085), so
/// every kind of ground is put to both.
#[test]
fn the_mask_agrees_with_the_rule_on_every_ground() {
    let game = Game::new_full(1, 24, 16, 6_108, 250, 0, false);
    let tables = movement::movement_tables(&game.rules);
    let masks = TravRuleFlags::get(&game.rules);
    let plain = {
        let mut tile = game.map.tiles.values().next().unwrap().clone();
        (tile.feature, tile.wonder, tile.district) = (None, None, None);
        tile
    };
    let features = || std::iter::once(None).chain(game.rules.features.keys().copied().map(Some));
    let wonders = [
        None,
        Some(crate::name!("golden_gate_bridge")),
        Some(crate::name!("panama_canal")),
    ];
    let districts = [
        None,
        Some(crate::name!("canal")),
        Some(crate::name!("campus")),
    ];
    let mut walked_water = 0;
    for &terrain in game.rules.terrains.keys() {
        for feature in features() {
            for (wonder, district) in wonders.into_iter().flat_map(|w| districts.map(|d| (w, d))) {
                for flags in 0..16u8 {
                    let mut tile = plain.clone();
                    (tile.terrain, tile.feature) = (terrain, feature);
                    (tile.wonder, tile.district) = (wonder, district);
                    tile.still_walked = flags & 1 != 0;
                    tile.pillaged = flags & 2 != 0;
                    tile.assumed_traversable = flags & 4 != 0;
                    tile.assumed_navigable = flags & 8 != 0;
                    let mask = masks.tile_mask(&tile);
                    for bits in 0..8u8 {
                        let class = TraversalClass {
                            sea: bits & 4 != 0,
                            embark: bits & 2 != 0,
                            ocean: bits & 1 != 0,
                        };
                        let bit = if class.sea { 4 | (bits & 1) } else { bits & 3 };
                        let packed = mask & (1 << bit) != 0;
                        // No city stands here, so the mask's city bit is out of play.
                        assert_eq!(
                            packed,
                            tables.can_traverse_indexed(class, 0, &tile, &[]),
                            "{terrain:?} {feature:?} {wonder:?} {district:?} flags {flags:04b} class {bits:03b}",
                        );
                        walked_water += u32::from(
                            packed && tile.still_walked && bits < 2 && tables.is_water(&tile),
                        );
                    }
                }
            }
        }
    }
    assert!(walked_water > 0);
}
