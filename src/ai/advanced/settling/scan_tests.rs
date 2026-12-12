use super::*;
use crate::world::WorldMap;

#[test]
fn founding_exclusions_match_owned_disks_at_seams_and_borders() {
    for map in [
        WorldMap::new(5, 7),
        WorldMap::arena(9, 7),
        WorldMap::mobius(7, 9),
        WorldMap::globe(3),
    ] {
        for &center in map.tiles.keys() {
            let cities = [center, *map.tiles.keys().next().unwrap(), center];
            let bits = founding_exclusions(&map, cities.into_iter());
            let expected: BTreeSet<_> = cities.into_iter().flat_map(|p| map.disk(p, 3)).collect();
            assert_eq!(
                map.tiles.positions(&bits).collect::<BTreeSet<_>>(),
                expected
            );
        }
    }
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
        .collect::<BTreeMap<_, _>>();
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
