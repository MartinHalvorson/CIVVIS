//! What a city was building when the sea took the ground.
use super::*;

#[cfg(any())]
fn a_drowned_campus_takes_the_research_lab_in_progress_with_it() {
    for second_campus in [false, true] {
        let mut game = Game::new_full(2, 24, 16, 6_106, 250, 0, false);
        let settler = game
            .player_unit_ids(0)
            .into_iter()
            .find(|id| game.units[id].kind == "settler")
            .unwrap();
        let center = game.units[&settler].pos;
        game.found_city_for(0, center, None);
        let city = game.player_city_ids(0)[0];
        let ground: Vec<Pos> = game.cities[&city]
            .owned_tiles
            .iter()
            .copied()
            .filter(|pos| *pos != center)
            .take(2)
            .collect();
        for (index, pos) in ground.iter().enumerate() {
            let built = index == 0 || second_campus;
            let tile = game.map.tiles.get_mut(pos).unwrap();
            tile.terrain = crate::name!("grassland");
            tile.district = built.then(|| crate::name!("campus"));
            tile.coastal_lowland = u8::from(index == 0);
            if built {
                let held = game.cities.get_mut(&city).unwrap();
                held.districts.insert(crate::name!("campus"), *pos);
            }
        }
        let lab = Item::Building {
            building: crate::name!("research_lab"),
        };
        let monument = Item::Building {
            building: crate::name!("monument"),
        };
        let held = game.cities.get_mut(&city).unwrap();
        held.buildings
            .extend([crate::name!("library"), crate::name!("university")]);
        held.queue = vec![lab.clone(), monument.clone()];
        held.production = 90.0;
        held.production_progress
            .insert(Game::item_progress_key(&monument), 7.0);
        // A University once begun and set aside.
        let shelved = Game::item_progress_key(&Item::Building {
            building: crate::name!("alchemical_society"),
        });
        held.production_progress.insert(shelved.clone(), 40.0);

        game.apply_climate_phase(4);

        assert!(game.map.tiles[&ground[0]].submerged);
        let held = &game.cities[&city];
        assert_eq!(held.queue.contains(&lab), second_campus);
        assert_eq!(
            held.production_progress.contains_key(&shelved),
            second_campus
        );
        assert!(held.queue.contains(&monument));
        // The Monument picks up only what it had banked itself.
        assert_eq!(held.production, if second_campus { 90.0 } else { 7.0 });
    }
}

#[cfg(any())]
fn the_sea_pillages_a_road_and_then_takes_it() {
    let mut game = Game::new_full(1, 24, 16, 6_107, 250, 0, false);
    let land: Vec<Pos> = game.map.tiles.keys().copied().take(2).collect();
    for (pos, band) in land.iter().zip([1, 0]) {
        let tile = game.map.tiles.get_mut(pos).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.coastal_lowland = band;
        tile.road = 3;
    }
    let roads = |game: &Game| {
        let level = |pos: &Pos| (game.map.tiles[pos].road, game.map.tiles[pos].pillaged_road);
        [level(&land[0]), level(&land[1])]
    };
    game.apply_climate_phase(2);
    assert!(game.map.tiles[&land[0]].flooded);
    assert_eq!(roads(&game), [(0, 3), (3, 0)]);
    let saved = serde_json::to_string(&game).unwrap();
    let game_again: Game = serde_json::from_str(&saved).unwrap();
    assert_eq!(roads(&game_again), roads(&game));
    game.apply_climate_phase(4);
    assert!(game.map.tiles[&land[0]].submerged);
    assert_eq!(roads(&game), [(0, 0), (3, 0)]);
}

/// The sea takes a tile of seat 0's, with a unit of `kind` on it, and leaves the
/// tile beside it dry. Nobody knows how to embark.
fn sunk_beside_dry(kind: &str) -> (Game, u32, Pos, Pos, u32) {
    let mut game = Game::new_full(2, 24, 16, 6_108, 250, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|id| game.units[id].kind == "settler")
        .unwrap();
    let center = game.units[&settler].pos;
    game.found_city_for(0, center, None);
    let city = game.player_city_ids(0)[0];
    for id in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(id);
    }
    game.map.clear_rivers();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        (tile.feature, tile.hills) = (None, false);
        tile.coastal_lowland = 0;
    }
    let sunk = game.nbrs(center)[0];
    let dry = game
        .nbrs(sunk)
        .into_iter()
        .find(|pos| *pos != center && game.wdist(*pos, center) == 1)
        .unwrap();
    game.map.tiles.get_mut(&sunk).unwrap().coastal_lowland = 1;
    let unit = game.spawn_test_unit(kind, 0, sunk);
    game.apply_climate_phase(4);
    assert_eq!(game.map.tiles[&sunk].terrain, "coast");
    (game, unit, sunk, dry, city)
}

fn walks(game: &mut Game, unit: u32, to: Pos) -> bool {
    let from = game.units[&unit].pos;
    game.units.get_mut(&unit).unwrap().moves_left = 2.0;
    let _ = game.apply(0, &Action::Move { unit, to });
    game.units[&unit].pos != from
}

#[cfg(any())]
fn sunk_land_is_walked_until_it_changes_hands() {
    for kind in ["warrior", "builder"] {
        let (mut game, unit, sunk, dry, city) = sunk_beside_dry(kind);
        // It stands where it stood, unhurt and not embarked, and comes and goes
        // for a step's price.
        assert_eq!(game.units[&unit].hp, 100);
        assert!(!game.is_embarked(&game.units[&unit]));
        for to in [dry, sunk] {
            assert!(walks(&mut game, unit, to), "{kind}");
            assert_eq!(game.units[&unit].moves_left, 1.0, "{kind}");
            assert!(!game.is_embarked(&game.units[&unit]));
        }
        assert!(walks(&mut game, unit, dry));

        // Another player takes the city, and from then on it is sea. A second
        // city keeps the first player in the game.
        let mut taken = game.clone();
        let far = taken
            .map
            .tiles
            .keys()
            .copied()
            .find(|pos| taken.wdist(*pos, dry) > 6)
            .unwrap();
        taken.found_city_for(0, far, None);
        taken.at_war.insert(pair(0, 1));
        taken.transfer_city(city, 1, true);
        assert!(taken.map.tiles[&sunk].submerged);
        assert!(!taken.map.tiles[&sunk].still_walked);
        assert!(!walks(&mut taken, unit, sunk), "{kind}");

        // So it is once a tile nobody owned is claimed.
        let mut nobodys = game.clone();
        let tile = nobodys.map.tiles.get_mut(&sunk).unwrap();
        (tile.owner_city, tile.still_walked) = (None, true);
        assert!(walks(&mut nobodys.clone(), unit, sunk));
        let tile = nobodys.map.tiles.get_mut(&sunk).unwrap();
        tile.change_hands(Some(city));
        assert!(!walks(&mut nobodys, unit, sunk), "{kind}");
    }
}

#[cfg(any())]
fn a_warrior_can_threaten_from_sunken_ground_until_it_changes_hands() {
    let (mut game, unit, sunk, dry, _) = sunk_beside_dry("warrior");
    assert!(walks(&mut game, unit, dry));
    // The only two-step route to this target goes straight through
    // the sunken tile. One step to cross, one to strike.
    let heading = game.map.direction_to(dry, sunk).unwrap();
    let target = game.map.step(sunk, heading).unwrap();
    let threatens = |g: &Game| {
        let key = crate::ai::BasicAi::attack_envelope_fingerprint(g, None);
        let reach = g.cached_attack_reach_from_flood((g.turn, key), unit);
        reach.shared_targets().contains(&target)
    };
    assert!(threatens(&game));
    game.map.tiles.get_mut(&sunk).unwrap().change_hands(None);
    assert!(game.map.tiles[&sunk].submerged);
    assert!(!threatens(&game));
}

#[cfg(any())]
fn a_ship_enters_sunk_land_at_once() {
    let (mut game, unit, sunk, dry, _) = sunk_beside_dry("warrior");
    game.remove_unit(unit);
    game.map.tiles.get_mut(&dry).unwrap().terrain = crate::name!("coast");
    let galley = game.spawn_test_unit("galley", 0, dry);
    assert!(walks(&mut game, galley, sunk));
}
