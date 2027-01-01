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
            let bits = game.ruled_out_by(&game.founding_spacing(4.0), cities.into_iter());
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
            let bits = game.ruled_out_by(&game.founding_spacing(4.0), cities.into_iter());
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
fn a_settling_board_without_tile_signatures_follows_only_its_own_writes() {
    let (mut game, unit) = capital_board(2);
    let mut entry = BoardSettlingCache::new(&game, false);
    assert!(entry.tile_sigs.is_empty());
    assert!(entry.matches(&game));
    let n = game.map.tiles.len();
    let site = game.map.tiles.index_of(SITE).unwrap();
    entry.river_neighbor_mask = Some(Arc::new(vec![0u8; n]));
    entry.settleable_base = Some(settleable_base_bits_for(&game, game.movement_tables()));
    entry.wonder_proximity = Some(board_wonder_proximity(&game));
    let class = game.unit_traversal(unit).unwrap();
    entry
        .walk_step_tables
        .push((class, game.cities.location_stamp(), Arc::new(vec![1; n])));

    let mut sibling = game.clone();
    sibling.map.tiles.get_mut(&SITE).unwrap().terrain = crate::name!("coast");
    let fork = entry.clone_and_reconcile_delta(&sibling).unwrap();
    assert!(fork.matches(&sibling));
    assert!(!fork.settleable_base.as_ref().unwrap().contains(site));
    assert!(entry.settleable_base.as_ref().unwrap().contains(site));
    assert!(fork.wonder_proximity.is_none());
    assert!(entry.wonder_proximity.is_some());

    let tile = game.map.tiles.get_mut(&SITE).unwrap();
    tile.river_edges = [true; 6];
    tile.hills = true;
    assert!(!entry.matches(&game));
    assert!(entry.try_reconcile_delta(&game));
    assert!(entry.matches(&game));
    assert!(entry.clone_and_reconcile_delta(&sibling).is_none());
    assert!(entry.tile_sigs.is_empty());
    assert!(entry.river_neighbor_mask.as_ref().unwrap()[site] != 0);
    assert_eq!(entry.walk_step_tables[0].2[site], 2);
    assert!(entry.settleable_base.as_ref().unwrap().contains(site));

    // Turn a neighbour to water. Its side of the river is blank but
    // the adjacent tile's mask must also lose the crossing.
    let old = entry.river_neighbor_mask.as_ref().unwrap()[site];
    game.map.tiles.get_mut(&START).unwrap().terrain = crate::name!("coast");
    assert!(entry.try_reconcile_delta(&game));
    let new = entry.river_neighbor_mask.as_ref().unwrap()[site];
    assert_eq!(old.count_ones(), new.count_ones() + 1);

    // A bulk edit has no list of positions. Reusing the whole slot
    // drops the old answers and builds a full index.
    game.map.tiles.values_mut().next().unwrap().hills = true;
    assert!(!entry.try_reconcile_delta(&game));
    assert!(entry.clone_and_reconcile_delta(&game).is_none());
    entry.reset(&game);
    assert!(entry.matches(&game));
    assert!(entry.river_neighbor_mask.is_none());
    assert!(entry.settleable_base.is_none());
    assert!(entry.walk_step_tables.is_empty());
    assert_eq!(entry.tile_sigs, BoardSettlingCache::build_tile_sigs(&game));
    game.map.tiles.get_mut(&SITE).unwrap().hills = false;
    assert!(entry.try_reconcile_delta(&game));
    assert_eq!(entry.tile_sigs, BoardSettlingCache::build_tile_sigs(&game));
}

#[test]
fn more_changed_plots_than_fit_discard_the_small_settling_tables() {
    let (mut game, _) = capital_board(2);
    let mut entry = BoardSettlingCache::new(&game, false);
    entry.river_neighbor_mask = Some(Arc::new(vec![0u8; game.map.tiles.len()]));
    entry.settleable_base = Some(settleable_base_bits_for(&game, game.movement_tables()));
    let plots: Vec<_> = game.map.tiles.keys().copied().take(65).collect();
    for p in plots {
        game.map.tiles.get_mut(&p).unwrap().terrain = crate::name!("coast");
    }
    assert!(entry.try_reconcile_delta(&game));
    assert!(entry.matches(&game));
    assert!(entry.settleable_base.is_none());
    assert!(entry.river_neighbor_mask.is_none());
}

/// A Settler with someone beside it or a guard along: one search of all the ground answers
/// for every site what a search of its own answers, and leaves the same road kept.
#[test]
fn a_guarded_settler_finds_the_sites_that_a_search_for_each_would() {
    let mut roll = 0x9e37_79b9_7f4a_7c15_u64;
    let mut next = move |below: u64| {
        roll ^= roll << 13;
        roll ^= roll >> 7;
        roll ^= roll << 17;
        roll % below
    };
    let (mut found, mut out_of_reach) = (0, 0);
    for _ in 0..40 {
        let (mut game, uid) = capital_board(4);
        for tile in game.map.tiles.values_mut() {
            match next(10) {
                _ if tile.pos == START => {}
                0 | 1 => tile.terrain = crate::name!("mountain"),
                2 => tile.terrain = crate::name!("coast"),
                _ => {}
            }
        }
        let land: Vec<Pos> = (game.map.tiles.values())
            .filter(|tile| tile.terrain == "grassland" && game.wdist(tile.pos, START) > 2)
            .map(|tile| tile.pos)
            .collect();
        // Closed borders, a wall across the continent in places.
        for owner in [1, 2, 3, 1, 2, 3, 1, 2] {
            let site = land[next(land.len() as u64) as usize];
            if game.city_at(site).is_none() {
                game.place_city(owner, site, None);
            }
        }
        let guard = game.spawn_test_unit("warrior", 0, START);
        game.units.get_mut(&uid).unwrap().linked_to = Some(guard);
        game.units.get_mut(&guard).unwrap().linked_to = Some(uid);
        let beside: Vec<Pos> = (game.nbrs(START).into_iter())
            .filter(|&pos| game.map.tiles[&pos].terrain == "grassland")
            .collect();
        for &pos in &beside {
            if next(3) == 0 {
                game.spawn_test_unit("warrior", next(3) as usize, pos);
            }
        }
        let near = (game.map.tiles.values()).filter(|tile| game.wdist(tile.pos, START) <= 2);
        let mut sites: Vec<(Pos, f64)> = (land.iter().copied())
            .chain(near.map(|tile| tile.pos))
            .map(|pos| (pos, next(1_000) as f64))
            .collect();
        sites.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap().then(a.0.cmp(&b.0)));

        let mut cache = SettlerDecisionCache::default();
        assert!(cache.route_reachable_for(&game, uid).is_none());
        let mut left = sites.as_slice();
        loop {
            let one_by_one = BasicAi::first_reachable_settle_site(&game, uid, left);
            assert_eq!(
                cache.first_reachable_settle_site(&game, uid, left),
                one_by_one
            );
            let Some(site) = one_by_one else { break };
            // The next step is the same with the road kept and without one.
            let step = game.route_step(uid, site.0, 0);
            game.forget_road(uid);
            assert_eq!(game.route_step(uid, site.0, 0), step);
            let at = left.iter().position(|row| *row == site).unwrap();
            (found, out_of_reach) = (found + 1, out_of_reach + at);
            left = &left[at + 1..];
        }
    }
    assert!(
        found > 1_000 && out_of_reach > 300,
        "{found} {out_of_reach}"
    );
}
