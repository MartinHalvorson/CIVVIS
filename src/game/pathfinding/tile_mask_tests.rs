//! The packed masks and prices give the same roads as the individual checks.
use super::*;

#[test]
fn warm_neighbor_prices_stay_in_order_past_the_edge_we_arrived_on() {
    let mut g = Game::new_full(2, 24, 16, 14_233, 80, 0, false);
    g.clear_mirror_cities();
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    g.map.clear_rivers();
    for (i, tile) in g.map.tiles.values_mut().enumerate() {
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.improvement = None;
        tile.owner_city = None;
        tile.hills = i % 3 == 1;
        tile.road = if i % 5 < 2 { 3 } else { 0 };
        tile.cliff_edges = [false; 6];
    }
    let start = (6, 8);
    let uid = g.spawn_test_unit("warrior", 0, start);
    let unit = &g.units[&uid];
    let zones = vec![1; g.map.tiles.len()];
    let access = vec![true; g.players.len()];
    let ground = RoadGround::new(&g, unit, &zones, &access);
    let at = g.map.tiles.index_of(start).unwrap();
    let mut warm = Roads::default();
    let goals = [(0, 8), (6, 2), (12, 2), (12, 8), (6, 14), (0, 14)];
    for goal in goals.into_iter().chain(goals.into_iter().rev()) {
        let route = |roads: &mut Roads| g.quickest_road(unit, at, goal, 0, &ground, roads);
        let expected = route(&mut Roads::default()).unwrap();
        assert_eq!(route(&mut warm).as_ref(), Some(&expected));
    }
}

#[test]
fn a_blocked_tile_stays_in_its_word() {
    for len in [0, 1, 31, 32, 33, 63, 64, 65, 65535, 65536, 65537] {
        let mut mask = BlockedTiles::new(len);
        assert!(mask.covers(len));
        assert!(!mask.covers(len + 32));
        assert!((0..len).all(|i| mask.allows(i)));
        let blocked = |i: usize| matches!(i % 97, 0 | 31 | 32 | 33 | 63 | 64) || i + 1 == len;
        for i in (0..len).filter(|&i| blocked(i)) {
            mask.block(i);
            mask.block(i);
        }
        for i in 0..len {
            assert_eq!(mask.allows(i), !blocked(i), "tile {i} of {len}");
        }
    }
}

#[test]
fn cached_route_bits_follow_borders_and_foreign_city_centres() {
    let mut g = Game::new_full(2, 24, 16, 14_233, 80, 0, false);
    g.clear_mirror_cities();
    let centre = (18, 3);
    let city = g.found_city_for(1, centre, None);
    for (i, tile) in g.map.tiles.values_mut().enumerate() {
        tile.owner_city =
            (tile.pos == centre || matches!(i % 97, 1 | 31 | 32 | 63 | 64)).then_some(city);
    }
    let slots = g.city_by_pos.slots();
    for open in [false, true, false] {
        let access: Vec<_> = (0..g.players.len()).map(|pid| pid != 1 || open).collect();
        let (_, _, _, bits) = g.build_route_city_masks(0, &access, !open);
        let bits = bits.unwrap();
        for (i, tile) in g.map.tiles.values().enumerate() {
            let allowed = tile.pos != centre && (open || tile.owner_city.is_none());
            assert_eq!(g.can_path_through_index(0, i, &access, slots), allowed);
            assert_eq!(bits.allows(i), allowed, "tile {i}, open borders {open}");
        }
    }
}

/// The flood asks `tile_mask`, everything else asks `can_traverse_indexed`.
/// Sunk land that is still walked was in one and not in the other (#10085), so
/// every kind of ground is put to both.
#[test]
fn the_mask_agrees_with_the_rule_on_every_ground() {
    let game = Game::new_full(1, 24, 16, 6_108, 250, 0, false);
    let tables = movement::movement_tables(&game.rules);
    let masks = TravRuleFlags::get(&game.rules);
    let plain = {
        let mut tile = *game.map.tiles.values().next().unwrap();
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
                    let mut tile = plain;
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
