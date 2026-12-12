//! Keep the order of luxury grants and the two district thresholds exact.

use super::*;

#[test]
fn each_luxury_ranks_updated_need_then_city_id() {
    // A separate reference keeps the original surplus fixed, adding each
    // city's running allocation only when it ranks the next copy.
    for n in 1..=12 {
        let cities: Vec<_> = (1..=n)
            .rev()
            .map(|id| (id * 7, i64::from(id % 3) - 1))
            .collect();
        for reaches in [vec![], vec![4], vec![6, 4, 4, 6], vec![4; 12]] {
            let mut expected: BTreeMap<_, _> = cities.iter().map(|&(id, _)| (id, 0)).collect();
            for &reach in &reaches {
                let mut ranked = cities.clone();
                ranked.sort_by_key(|&(id, initial)| (initial + expected[&id], id));
                for &(id, _) in ranked.iter().take(reach) {
                    *expected.get_mut(&id).unwrap() += 1;
                }
            }
            assert_eq!(split_luxuries(cities.iter().copied(), reaches), expected);
        }
    }
}

#[test]
fn a_pillaged_mound_drops_out_of_the_city_cap() {
    let mut game = Game::new_full(1, 24, 16, 91_332_501, 250, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    let center = game.units[&settler].pos;
    let cid = game.found_city_for(0, center, None);
    let sites = game.nbrs(center);
    let mounds = [sites[0], sites[3]];
    for pos in mounds {
        assert!(game.cities[&cid].owned_tiles.contains(&pos));
        let tile = game.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.improvement = None;
        tile.pillaged = false;
    }
    let amenities = |g: &Game| g.city_local_amenities(&g.cities[&cid]);
    let before = amenities(&game);
    for pos in mounds {
        game.map.tiles.get_mut(&pos).unwrap().improvement = Some(crate::name!("mound"));
    }
    assert_eq!(amenities(&game), before + 1);
    game.players[0]
        .civics
        .insert(crate::name!("natural_history"));
    assert_eq!(amenities(&game), before + 2);
    for (remaining, pos) in [(1, mounds[0]), (0, mounds[1])] {
        game.map.tiles.get_mut(&pos).unwrap().pillaged = true;
        assert_eq!(amenities(&game), before + remaining);
    }
}

#[test]
fn a_pillaged_district_still_counts_for_liberalism_but_not_zen_meditation() {
    let mut game = Game::new_full(1, 24, 16, 91_332_500, 250, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    let center = game.units[&settler].pos;
    let cid = game.found_city_for(0, center, None);
    let sites = game.nbrs(center);
    for (pos, district) in [
        (sites[0], crate::name!("holy_site")),
        (sites[1], crate::name!("campus")),
    ] {
        let tile = game.map.tiles.get_mut(&pos).unwrap();
        tile.district = Some(district);
        tile.improvement = None;
        tile.pillaged = false;
        game.cities
            .get_mut(&cid)
            .unwrap()
            .districts
            .insert(district, pos);
    }
    game.players[0].religion = Some("Test Faith".into());
    game.cities
        .get_mut(&cid)
        .unwrap()
        .pressure
        .insert("Test Faith".into(), 1_000.0);
    let amenities = |g: &Game| g.city_local_amenities(&g.cities[&cid]);
    let before = amenities(&game);
    game.players[0].policies.insert(crate::name!("liberalism"));
    assert_eq!(amenities(&game), before + 1);
    game.players[0]
        .religion_beliefs
        .push(crate::name!("zen_meditation"));
    assert_eq!(amenities(&game), before + 2);
    game.map.tiles.get_mut(&sites[1]).unwrap().pillaged = true;
    assert_eq!(amenities(&game), before + 1);
    game.map.tiles.get_mut(&sites[1]).unwrap().pillaged = false;
    assert_eq!(amenities(&game), before + 2);
}
