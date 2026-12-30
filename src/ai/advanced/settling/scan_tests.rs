use super::*;
use crate::world::WorldMap;

const START: Pos = (2, 6);
const SITE: Pos = (3, 6);

fn capital_board(majors: usize) -> (Game, u32) {
    let mut game = Game::new_full(majors, 24, 18, 9143273, 250, 0, false);
    game.current = 0;
    game.turn = 1;
    game.clear_mirror_cities();
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(uid);
    }
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.owner_city = None;
        tile.river_edges = [false; 6];
    }
    let uid = game.spawn_test_unit("settler", 0, START);
    game.units.get_mut(&uid).unwrap().moves_left = 2.0;
    (game, uid)
}

fn turns(game: &Game, uid: u32, target: Pos) -> Option<u32> {
    let flood = AdvancedAi::settle_sooner_walk_flood(game, uid, 3);
    AdvancedAi::opening_walk_turns(game, uid, START, target, &flood)
}

#[test]
fn a_step_and_a_founding_on_turn_one_cost_no_capital_output() {
    let (mut game, uid) = capital_board(4);
    assert!(game.can_found_city(uid));
    assert_eq!(turns(&game, uid, SITE), Some(0));
    assert_eq!(turns(&game, uid, (4, 6)), Some(2));
    game.apply(
        0,
        &Action::Move {
            unit: uid,
            to: SITE,
        },
    )
    .unwrap();
    assert_eq!(game.units[&uid].moves_left, 1.0);
    game.apply(0, &Action::FoundCity { unit: uid }).unwrap();
    assert_eq!(game.turn, 1);
    assert_eq!(game.cities[&game.player_city_ids(0)[0]].pos, SITE);
}

#[test]
fn the_opening_price_stays_on_a_full_or_blocked_step_and_on_later_turns() {
    let (duel, uid) = capital_board(2);
    assert_eq!(turns(&duel, uid, SITE), Some(1));
    let (mut game, uid) = capital_board(4);
    game.turn = 2;
    assert_eq!(turns(&game, uid, SITE), Some(1));
    game.turn = 1;
    game.units.get_mut(&uid).unwrap().moves_left = 1.0;
    assert_eq!(turns(&game, uid, SITE), Some(1));
    game.units.get_mut(&uid).unwrap().moves_left = 2.0;
    game.map.tiles.get_mut(&SITE).unwrap().hills = true;
    assert_eq!(turns(&game, uid, SITE), Some(1));
    game.map.tiles.get_mut(&SITE).unwrap().hills = false;
    game.map.tiles.get_mut(&START).unwrap().river_edges = [true; 6];
    // The walking flood charges one for the terrain and two for crossing.
    assert_eq!(turns(&game, uid, SITE), Some(2));
    game.map.tiles.get_mut(&START).unwrap().river_edges = [false; 6];
    game.map.tiles.get_mut(&SITE).unwrap().terrain = crate::name!("tundra");
    assert_eq!(turns(&game, uid, SITE), Some(1));
    game.map.tiles.get_mut(&SITE).unwrap().terrain = crate::name!("grassland");
    assert_eq!(turns(&game, uid, SITE), Some(0));
    let blocker = game.spawn_test_unit("settler", 0, SITE);
    assert!(!game.can_move(uid, SITE));
    assert!(!AdvancedAi::capital_can_settle_this_turn(
        &game, uid, START, SITE
    ));
    game.remove_unit(blocker);
    game.at_war.insert((0, 1));
    game.spawn_test_unit("warrior", 1, (4, 6));
    assert!(game.in_enemy_zoc(0, SITE));
    assert_eq!(turns(&game, uid, SITE), Some(1));
}

#[test]
fn the_opening_scan_obeys_the_founding_feature_restrictions() {
    let (mut game, uid) = capital_board(4);
    let mut ai = AdvancedAi::new();
    ai.enable_settle_sooner();
    let preferred = |g: &Game| {
        let mut scores: SettlementScores =
            g.wdisk(START, 2).into_iter().map(|p| (p, 100.0)).collect();
        scores.insert(SITE, 500.0);
        ai.best_reachable_settle_site_except_cached(
            g,
            0,
            uid,
            2,
            None,
            &mut scores,
            &mut SettlerWalkCosts::new(),
        )
        .map(|(pos, _)| pos)
    };
    assert_eq!(preferred(&game), Some(SITE));
    for feature in [
        "oasis",
        "burning_forest",
        "burnt_forest",
        "burning_jungle",
        "burnt_jungle",
    ] {
        game.map.tiles.get_mut(&SITE).unwrap().feature = Some(crate::name::Name::new(feature));
        assert!(!game.terrain_allows_founding(&game.map.tiles[&SITE]));
        assert_ne!(preferred(&game), Some(SITE));
    }
}

#[test]
fn founding_exclusions_match_owned_disks_at_seams_and_borders() {
    let mut game = Game::new_full(2, 24, 18, 9143271, 120, 0, false);
    for map in [
        WorldMap::new(5, 7),
        WorldMap::arena(9, 7),
        WorldMap::mobius(7, 9),
        WorldMap::globe(3),
    ] {
        game.map = map;
        for tile in game.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
        }
        let map = &game.map;
        for &center in map.tiles.keys() {
            let cities = [center, *map.tiles.keys().next().unwrap(), center];
            let bits = founding_exclusions(&game, cities.into_iter());
            let expected: BTreeSet<_> = cities.into_iter().flat_map(|p| map.disk(p, 3)).collect();
            assert_eq!(
                map.tiles.positions(&bits).collect::<BTreeSet<_>>(),
                expected
            );
        }
        for (i, tile) in game.map.tiles.values_mut().enumerate() {
            if i % 3 != 0 {
                tile.terrain = crate::name!("coast");
            }
        }
        for &center in game.map.tiles.keys().step_by(3) {
            let cities = [center, *game.map.tiles.keys().next().unwrap(), center];
            let bits = founding_exclusions(&game, cities.into_iter());
            for (i, &p) in game.map.tiles.keys().enumerate() {
                let expected = cities.iter().any(|&city| game.founding_conflict(city, p));
                assert_eq!(bits.contains(i), expected, "{center:?} -> {p:?}");
            }
        }
    }
}

#[test]
fn the_site_scan_and_individual_check_allow_the_same_third_ring_island() {
    let mut game = Game::new_full(2, 24, 18, 9143271, 120, 0, false);
    game.clear_mirror_cities();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("coast");
        tile.feature = None;
        tile.resource = None;
        tile.owner_city = None;
    }
    let home = (2, 6);
    let island = (5, 6);
    let close = (4, 6);
    for pos in [home, island, close] {
        game.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("grassland");
    }
    game.place_city(0, home, None);
    let ai = AdvancedAi::legacy();
    assert!(ai.base.valid_settle_site(&game, 0, island));
    assert!(!ai.base.valid_settle_site(&game, 0, close));
    let mut scores = SettlementScores::from_iter([(island, 100.0), (close, 110.0)]);
    let sites = ai.settle_sites_scanning(&game, 0, home, 5, None, Some(&mut scores), false, false);
    assert!(sites.iter().any(|(p, _)| *p == island), "{sites:?}");
    assert!(!sites.iter().any(|(p, _)| *p == close));
}

#[test]
fn shortlist_and_first_fallback_follow_the_full_order_even_at_ties() {
    let scores: [f64; 7] = [-0.0, 0.0, 9.0, 9.0, 15.0, -4.0, 1.0];
    let plots: Vec<_> = (0..1901)
        .rev()
        .map(|n| ((n as i32, 6), scores[n % scores.len()]))
        .collect();
    for size in [0, 1, 23, 512, 513, plots.len()] {
        let mut reference = plots[..size].to_vec();
        reference.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        for limit in [0, 1, 16, SETTLEMENT_GLOBAL_PREFILTER_LIMIT, plots.len()] {
            let mut ranked = plots[..size].to_vec();
            let first = settlement_shortlist(&mut ranked, Some(limit));
            assert_eq!(first, size.min(limit));
            assert_eq!(ranked[..first], reference[..first]);
            ranked[first..].sort_by_shared(prefilter_order);
            assert_eq!(ranked, reference);
        }
        let mut unsorted = plots[..size].to_vec();
        assert_eq!(settlement_shortlist(&mut unsorted, None), size);
        assert_eq!(unsorted, plots[..size]);
    }
}

#[test]
fn existence_stops_on_the_first_eligible_plot_and_an_empty_shortlist_recovers_all() {
    let mut game = Game::new_full(2, 24, 18, 9143271, 120, 0, false);
    game.clear_mirror_cities();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.owner_city = None;
    }
    let ai = AdvancedAi::legacy();
    let origin = (2, 6);
    let plots = game.wdisk(origin, 5);
    std::sync::Arc::make_mut(&mut game.blocked_city_sites).insert(plots[0]);
    game.map.tiles.get_mut(&plots[1]).unwrap().owner_city = Some(u32::MAX);
    game.map.tiles.get_mut(&plots[2]).unwrap().terrain = crate::name!("coast");
    let mut scores = plots
        .iter()
        .map(|&p| (p, 100.0))
        .collect::<SettlementScores>();
    scores.insert(plots[3], 0.0);
    let mut scan = |limit, stop| {
        ai.settle_sites_scanning(&game, 0, origin, 5, limit, Some(&mut scores), stop, false)
    };
    let first = scan(None, true);
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].0, plots[4]);
    let all = scan(None, false);
    assert_eq!(all.len(), plots.len() - 4);
    assert_eq!(scan(Some(0), false), all);
}

#[test]
fn plot_scores_preserve_disk_order_and_distance_ties_across_origins() {
    let mut game = Game::new_full(1, 24, 18, 9143272, 120, 0, false);
    game.clear_mirror_cities();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.owner_city = None;
        tile.resource = None;
    }
    let mut ai = AdvancedAi::legacy();
    ai.settlement_safety = false;
    ai.campus_adjacency_threshold_2 = false;
    let mut scores = SettlementScores::default();
    for &plot in game.map.tiles.keys().rev() {
        scores.insert(plot, 100.0);
    }
    for origin in [(1, 5), (7, 10), (15, 13)] {
        let plots = game.wdisk(origin, 6);
        let mut expected: Vec<_> = plots
            .iter()
            .map(|&p| {
                (
                    p,
                    100.0 - game.wdist(origin, p) as f64 * SETTLE_DISTANCE_PENALTY,
                )
            })
            .collect();
        expected.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        for stop in [true, false] {
            let actual =
                ai.settle_sites_scanning(&game, 0, origin, 6, None, Some(&mut scores), stop, false);
            if stop {
                assert_eq!(actual.len(), 1);
                assert_eq!(actual[0].0, plots[0]);
            } else {
                assert_eq!(actual, expected);
            }
        }
        scores.reserve(1024);
    }
}

#[test]
fn wide_site_searches_find_the_same_plots_in_the_same_order_as_the_disk() {
    let mut game = Game::new_full(2, 24, 18, 9143274, 120, 0, false);
    game.clear_mirror_cities();
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(uid);
    }
    let mut ai = AdvancedAi::legacy();
    ai.settlement_safety = false;
    ai.campus_adjacency_threshold_2 = false;
    for map in [
        WorldMap::globe(7),
        WorldMap::solid(crate::sphere::Solid::Tetrahedron, 16),
        WorldMap::new(24, 18),
    ] {
        game.map = map;
        let mut scores = SettlementScores::default();
        let blocked: Vec<_> = game.map.tiles.keys().step_by(17).copied().collect();
        let refused = std::sync::Arc::make_mut(&mut game.blocked_city_sites);
        refused.clear();
        refused.extend(blocked);
        for (i, tile) in game.map.tiles.values_mut().enumerate() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.resource = None;
            tile.owner_city = None;
            match i % 17 {
                1 => tile.terrain = crate::name!("coast"),
                2 => tile.owner_city = Some(u32::MAX),
                _ => {}
            }
            scores.insert(tile.pos, if i % 17 == 3 { 0.0 } else { 100.0 });
        }
        for &origin in game.map.tiles.keys().step_by(117) {
            for radius in [7, 8, 12, 13, game.map.width + game.map.height] {
                let disk = game.wdisk(origin, radius);
                let penalty = if radius > 12 {
                    0.45
                } else {
                    SETTLE_DISTANCE_PENALTY
                };
                // The old walk collected a bit per matching plot, then
                // visited the set bits in grid order, even across a seam.
                let mut expected: Vec<_> = game
                    .map
                    .tiles
                    .keys()
                    .enumerate()
                    .filter(|(i, pos)| i % 17 >= 4 && disk.contains(pos))
                    .map(|(_, &p)| (p, 100.0 - game.wdist(origin, p) as f64 * penalty))
                    .collect();
                let mut scan = |limit, stop| {
                    ai.settle_sites_scanning(
                        &game,
                        0,
                        origin,
                        radius,
                        limit,
                        Some(&mut scores),
                        stop,
                        false,
                    )
                };
                assert_eq!(scan(None, true).first(), expected.first());
                expected.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
                assert_eq!(scan(None, false), expected);
                assert_eq!(scan(Some(0), false), expected);
            }
        }
    }
}

#[test]
fn a_world_wide_walk_costs_the_same_as_one_bounded_by_the_farthest_plot() {
    for map in [
        WorldMap::globe(7),
        WorldMap::solid(crate::sphere::Solid::Tetrahedron, 16),
    ] {
        let (mut game, settler) = capital_board(2);
        game.remove_unit(settler);
        game.map = map;
        for (i, tile) in game.map.tiles.values_mut().enumerate() {
            tile.terrain = crate::name!("grassland");
            tile.hills = i % 4 == 0;
        }
        let start = *game.map.tiles.keys().next().unwrap();
        let uid = game.spawn_test_unit("settler", 0, start);
        let farthest = game
            .map
            .tiles
            .keys()
            .map(|&p| game.wdist(start, p))
            .max()
            .unwrap();
        let whole = game.map.width + game.map.height;
        assert!(farthest < whole);
        let bounded = AdvancedAi::settle_sooner_walk_costs(&game, uid, farthest);
        assert_eq!(bounded.len(), game.map.tiles.len());
        assert_eq!(
            AdvancedAi::settle_sooner_walk_costs(&game, uid, whole),
            bounded
        );
    }
}

#[test]
fn blank_tiles_and_all_combinations_of_their_flags_keep_both_settling_keys() {
    let (mut g, _) = capital_board(2);
    g.edit_rules().enable_unknown_terrain();
    let tables = SettlingRuleTables::build(&g.rules);
    let mut tile = g.map.tiles[&START];
    for terrain in ["unknown", "grassland", "ocean", "mountain"] {
        tile.terrain = Name::new(terrain);
        // One bit per field that distinguishes a blank tile, including
        // one for each of the six river edges.
        for mask in 0u32..1 << 14 {
            let set = |bit: usize| mask & (1 << bit) != 0;
            tile.hills = set(0);
            tile.assumed_navigable = set(1);
            tile.assumed_traversable = set(2);
            tile.pillaged = set(3);
            tile.feature = set(4).then_some(crate::name!("forest"));
            tile.district = set(5).then_some(crate::name!("campus"));
            tile.wonder = set(6).then_some(crate::name!("pyramids"));
            tile.improvement = set(7).then_some(crate::name!("mine"));
            tile.river_edges = std::array::from_fn(|i| set(8 + i));
            assert_eq!(
                tables.tile_sigs(&tile),
                tile_settling_sigs(&tile, &g.rules),
                "{terrain}, mask {mask:#x}"
            );
        }
    }
}
