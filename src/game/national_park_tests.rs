use super::*;

pub(super) fn controlled_park_game() -> (Game, u32, [Pos; 4]) {
    let mut game = Game::new_full(1, 24, 16, 91_741, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    let city = game.found_city_for(0, game.units[&settler].pos, None);
    let center = game.cities[&city].pos;
    let positions = game
        .map
        .tiles
        .keys()
        .copied()
        .filter(|top| game.wdist(center, *top) > 4)
        .find_map(|top| game.national_park_diamond(top))
        .expect("map has room for a four-tile park away from the capital");

    let nearby: BTreeSet<Pos> = positions
        .iter()
        .flat_map(|position| game.nbrs(*position))
        .chain(positions)
        .collect();
    for position in nearby {
        let tile = game.map.tiles.get_mut(&position).unwrap();
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
        tile.pillaged = false;
        tile.district = None;
        tile.wonder = None;
        tile.flooded = false;
        tile.submerged = false;
    }
    for position in positions {
        let tile = game.map.tiles.get_mut(&position).unwrap();
        tile.terrain = crate::name!("mountain");
        tile.owner_city = Some(city);
        if !game.cities[&city].owned_tiles.contains(&position) {
            game.cities
                .get_mut(&city)
                .unwrap()
                .owned_tiles
                .push(position);
        }
    }
    // The top tile is the one traversable tile. Its two park neighbors are
    // Mountains, so it is Charming and the complete diamond is legal.
    game.map.tiles.get_mut(&positions[0]).unwrap().terrain = crate::name!("grassland");
    game.players[0].civics.insert(crate::name!("conservation"));
    assert!(game.valid_national_park_site(0, &positions));
    (game, city, positions)
}

#[cfg(any())]
fn naturalists_are_progressive_faith_only_purchases() {
    let (mut game, city, _) = controlled_park_game();
    let item = Item::Unit {
        unit: crate::name!("naturalist"),
    };
    assert!(!game.can_produce(0, city, &item));
    assert_eq!(game.naturalist_purchase_cost(0), 600.0);

    game.players[0].gold = 10_000.0;
    game.players[0].faith = 599.0;
    assert!(game
        .apply(
            0,
            &Action::Buy {
                city,
                unit: crate::name!("naturalist"),
                formation: 0,
                currency: "gold".to_string(),
            },
        )
        .is_err());
    assert!(game
        .apply(
            0,
            &Action::Buy {
                city,
                unit: crate::name!("naturalist"),
                formation: 0,
                currency: "faith".to_string(),
            },
        )
        .is_err());

    game.players[0].faith = 600.0;
    // A Naturalist needs the City Center clear of civilians.
    empty_the_center(&mut game, city);
    game.apply(
        0,
        &Action::Buy {
            city,
            unit: crate::name!("naturalist"),
            formation: 0,
            currency: "faith".to_string(),
        },
    )
    .unwrap();
    assert_eq!(game.players[0].faith, 0.0);
    assert_eq!(game.players[0].counters["purchased:naturalist"], 1);
    assert_eq!(game.naturalist_purchase_cost(0), 700.0);

    let restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    assert_eq!(restored.naturalist_purchase_cost(0), 700.0);
}

/// `Units.ParkCharges` 2: "Can create 2 National Parks", and it stays a soldier.
#[cfg(any())]
fn a_mountie_founds_national_parks_and_stays_a_mountie() {
    let (mut game, _, positions) = controlled_park_game();
    let mountie = game.spawn_unit("mountie", 0, positions[0]);
    assert_eq!(game.units[&mountie].charges, 2);
    let found = Action::Improve {
        unit: mountie,
        improvement: crate::name!("national_park"),
    };
    assert!(game.legal_actions(0).contains(&found));
    game.apply(0, &found).unwrap();
    assert!(positions.iter().all(|position| {
        game.map.tiles[position].improvement.as_deref() == Some("national_park")
    }));
    assert_eq!(game.units[&mountie].charges, 1);
    assert!(
        !game.legal_actions(0).contains(&found),
        "no second one here"
    );
}

#[cfg(any())]
fn national_parks_use_four_tiles_live_appeal_and_exact_city_amenities() {
    let (mut game, city, positions) = controlled_park_game();

    let mut other_cities = Vec::new();
    for position in game.map.tiles.keys().copied().collect::<Vec<_>>() {
        if other_cities.len() == 5 {
            break;
        }
        // A new city takes its ring from its sister, the park's tiles too.
        let by_the_park = positions.iter().any(|&at| game.wdist(at, position) <= 1);
        if by_the_park
            || game.map.tiles[&position].owner_city.is_some()
            || game
                .cities
                .values()
                .any(|candidate| game.wdist(candidate.pos, position) < 3)
        {
            continue;
        }
        game.map.tiles.get_mut(&position).unwrap().terrain = crate::name!("plains");
        other_cities.push(game.found_city_for(0, position, None));
    }
    assert_eq!(other_cities.len(), 5);

    let city_ids: Vec<u32> = std::iter::once(city)
        .chain(other_cities.iter().copied())
        .collect();
    let amenity_before: BTreeMap<u32, i64> = city_ids
        .iter()
        .map(|city_id| (*city_id, game.city_local_amenities(&game.cities[city_id])))
        .collect();
    let tourism_before = game.tourism_per_turn(0);
    let global_multiplier =
        1.0 + (game.tree_effect(0, "tourism_pct") + game.monopoly_bonuses(0).1) / 100.0;
    let initial_appeal: i32 = positions
        .iter()
        .map(|position| game.tile_appeal(*position))
        .sum();
    let naturalist = game.spawn_unit("naturalist", 0, positions[0]);
    assert!(game
        .valid_improvements(0, positions[0])
        .contains(&crate::name!("national_park")));
    game.apply(
        0,
        &Action::Improve {
            unit: naturalist,
            improvement: crate::name!("national_park"),
        },
    )
    .unwrap();
    assert!(!game.units.contains_key(&naturalist));
    assert!(positions.iter().all(|position| {
        game.map.tiles[position].improvement.as_deref() == Some("national_park")
    }));
    let tourism_with_park = game.tourism_per_turn(0);
    let expected_gain = initial_appeal as f64 * global_multiplier;
    assert!((tourism_with_park - tourism_before - expected_gain).abs() < 1e-9);

    let mut nearest = other_cities.clone();
    nearest.sort_by_key(|city_id| {
        let distance = game.wdist(game.cities[city_id].pos, positions[0]);
        (distance, *city_id)
    });
    let nearest: BTreeSet<u32> = nearest.into_iter().take(4).collect();
    for city_id in city_ids {
        let expected = if city_id == city {
            2
        } else if nearest.contains(&city_id) {
            1
        } else {
            0
        };
        assert_eq!(
            game.city_local_amenities(&game.cities[&city_id]) - amenity_before[&city_id],
            expected
        );
    }

    // Degrading the surroundings changes the already-established park's
    // Tourism immediately, including negative Appeal rather than a clamp.
    let outside: BTreeSet<Pos> = positions
        .iter()
        .flat_map(|position| game.nbrs(*position))
        .filter(|position| !positions.contains(position))
        .collect();
    for position in outside {
        let tile = game.map.tiles.get_mut(&position).unwrap();
        tile.improvement = Some(crate::name!("mine"));
        tile.pillaged = false;
    }
    let degraded_appeal: i32 = positions
        .iter()
        .map(|position| game.tile_appeal(*position))
        .sum();
    assert!(degraded_appeal < initial_appeal);
    let expected_change = (degraded_appeal - initial_appeal) as f64 * global_multiplier;
    assert!((game.tourism_per_turn(0) - tourism_with_park - expected_change).abs() < 1e-9);

    let restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    assert_eq!(
        restored.established_national_parks(0),
        vec![(city, positions)]
    );
    assert!((restored.tourism_per_turn(0) - game.tourism_per_turn(0)).abs() < 1e-9);
}

/// Ludwig's cities in `civvis-t12-20261214T233129Z` on turn 170, when his park
/// in Magdeburg was new. Munich is 4 from its northern tile and 6 from the
/// southern one, and was paid nothing.
#[cfg(any())]
fn a_park_pays_the_cities_nearest_to_its_southern_tile() {
    let mut game = Game::new_full(1, 84, 54, 91_742, 250, 0, false);
    let at = crate::hex::offset_to_axial;
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
    }
    let sites = [
        ("Magdeburg", (51, 15), 2),
        ("Munich", (51, 19), 0),
        ("Mainz", (48, 17), 0),
        ("Heidelberg", (48, 13), 1),
        ("Trier", (53, 8), 1),
        ("Frankfurt", (44, 13), 0),
        ("Ulm", (54, 17), 1),
        ("Münster", (46, 8), 0),
        ("Aachen", (43, 18), 0),
        ("Hamburg", (55, 12), 1),
    ];
    let cities = sites.map(|(_, (x, y), _)| game.found_city_for(0, at(x, y), None));
    game.board_written();
    let amenities = |game: &Game| cities.map(|city| game.city_local_amenities(&game.cities[&city]));
    let before = amenities(&game);
    for (x, y) in [(53, 13), (53, 14), (54, 14), (53, 15)] {
        let tile = game.map.tiles.get_mut(&at(x, y)).unwrap();
        tile.improvement = Some(crate::name!("national_park"));
        let held = tile.owner_city.replace(cities[0]);
        if let Some(city) = held {
            let home = game.cities.get_mut(&city).unwrap();
            home.owned_tiles.retain(|plot| *plot != at(x, y));
        }
        let home = game.cities.get_mut(&cities[0]).unwrap();
        home.owned_tiles.push(at(x, y));
    }
    game.board_written();
    assert_eq!(game.established_national_parks(0).len(), 1);
    let after = amenities(&game);
    for (n, (name, _, paid)) in sites.into_iter().enumerate() {
        assert_eq!(after[n] - before[n], paid, "{name}");
    }
}

/// The logs hold 3,404 readings of the plots of National Parks, among them nine that
/// burnt and three that were flooded: none had an improvement, and none was pillaged.
#[cfg(any())]
fn a_disaster_finds_nothing_on_a_national_park() {
    let (mut game, city, positions) = controlled_park_game();
    for position in positions {
        game.map.tiles.get_mut(&position).unwrap().improvement =
            Some(crate::name!("national_park"));
    }
    let top = positions[0];
    game.map.tiles.get_mut(&top).unwrap().feature = Some(crate::name!("forest"));
    game.ignite(top, crate::game::fires::FireKind::Forest);
    assert_ne!(
        game.map.tiles[&top].feature,
        Some(crate::name!("forest")),
        "the forest itself burns"
    );
    let sure = crate::rules::DisasterDamage {
        improvement_destroyed: 1.0,
        improvement_pillaged: 1.0,
        ..Default::default()
    };
    let mut rng = crate::rng::Rng::new(7);
    game.strike_tile_by_rows(top, sure, &mut rng);
    game.damage_tile_area(top, 0, None);
    assert!(positions.iter().all(|position| {
        let tile = &game.map.tiles[position];
        tile.improvement == Some(crate::name!("national_park")) && !tile.pillaged
    }));
    game.board_written();
    let parks = game.established_national_parks(0);
    assert_eq!(parks.len(), 1);
    assert_eq!(parks[0].0, city);
}

/// Portsmouth, `civvis-t12-20261222T181724Z`: England was Suzerain of Johannesburg,
/// which pays for each kind of resource a city has improved. A National Park founded
/// over its Copper on turn 137 added nothing.
#[cfg(any())]
fn a_national_park_does_not_improve_the_resource_under_it() {
    let (mut game, city, positions) = controlled_park_game();
    let center = game.cities[&city].pos;
    let near = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .find(|at| *at != center && !positions.contains(at) && game.wdist(*at, center) == 1)
        .unwrap();
    for tech in game.rules.techs.keys().copied().collect::<Vec<_>>() {
        game.players[0].techs.insert(tech);
    }
    let tile = game.map.tiles.get_mut(&near).unwrap();
    (tile.district, tile.pillaged) = (None, false);
    tile.resource = Some(crate::name!("copper"));
    tile.improvement = Some(crate::name!("mine"));
    let improved = |game: &Game| game.resources_improved_in(&game.cities[&city]).len();
    let with_mine = improved(&game);
    game.map.tiles.get_mut(&near).unwrap().improvement = Some(crate::name!("national_park"));
    assert_eq!(improved(&game), with_mine - 1);
}
