use super::*;

/// A bomber of seat 0 within range of an enemy city ringed with every kind of
/// pillage target: improvements of each price, a district with buildings, and
/// an enemy aircraft standing on one of them.
fn front() -> (Game, u32) {
    let mut game = Game::new_full(2, 24, 16, 71_016, 120, 0, false);
    game.at_war.insert((0, 1));
    game.at_war.insert((1, 0));
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    let land = |game: &Game, position: Pos| {
        game.map
            .get(position)
            .is_some_and(|tile| game.rules.is_passable(tile) && !game.rules.is_water(tile))
    };
    let enemy_center = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|position| {
            land(&game, *position) && game.nbrs(*position).into_iter().all(|n| land(&game, n))
        })
        .expect("a land city site");
    let enemy_city = game.found_city_for(1, enemy_center, None);
    let ring: Vec<Pos> = game.nbrs(enemy_center).into_iter().collect();
    for (position, improvement) in ring.iter().zip(["airstrip", "mine", "farm", "pasture"]) {
        let tile = game.map.tiles.get_mut(position).unwrap();
        tile.owner_city = Some(enemy_city);
        tile.improvement = Some(crate::name::Name::new(improvement));
        tile.district = None;
        tile.pillaged = false;
    }
    if let Some(position) = ring.get(4) {
        let tile = game.map.tiles.get_mut(position).unwrap();
        tile.owner_city = Some(enemy_city);
        tile.improvement = None;
        tile.district = Some(crate::name!("campus"));
        tile.pillaged = false;
        let city = game.cities.get_mut(&enemy_city).unwrap();
        city.districts.insert(crate::name!("campus"), *position);
        city.buildings.push(crate::name!("library"));
    }
    if let Some(position) = ring.get(1) {
        game.spawn_test_unit("bomber", 1, *position);
    }
    let base = game
        .wdisk(enemy_center, game.rules.units["bomber"].range)
        .into_iter()
        .find(|position| game.wdist(*position, enemy_center) >= 4 && land(&game, *position))
        .expect("a base in range");
    game.found_city_for(0, base, None);
    let bomber = game.spawn_test_unit("bomber", 0, base);
    (game, bomber)
}

#[cfg(any())]
fn no_pillage_is_worth_more_than_its_bound_and_the_same_target_wins() {
    let (game, bomber) = front();
    let ai = AdvancedAi::targeting(VictoryTarget::Domination);
    let legal = game.legal_doctrine_actions(0, bomber);
    let targets: Vec<Pos> = legal
        .iter()
        .filter_map(|action| match action {
            Action::AirPillage { unit, target } if *unit == bomber => Some(*target),
            _ => None,
        })
        .collect();
    assert!(
        targets.len() >= 3,
        "the fixture offers several targets: {targets:?}"
    );
    let mut brute: Option<(f64, Pos)> = None;
    for target in &targets {
        let value = ai.air_pillage_value(&game, 0, bomber, *target);
        let bound = ai.air_pillage_bound(&game, 0, *target);
        assert!(
            bound >= value,
            "{target:?}: value {value} above its bound {bound}"
        );
        let wins = brute.is_none_or(|(best, at)| {
            value.total_cmp(&best).then_with(|| at.cmp(target)) != std::cmp::Ordering::Less
        });
        if wins {
            brute = Some((value, *target));
        }
    }
    let chosen = ai
        .best_air_pillage(&game, 0, bomber, &legal)
        .map(|(value, target, _)| (value, target));
    assert_eq!(chosen, brute);
}

/// One raid takes one thing, and the bound says which: the dearest building of the district,
/// then the next, then the district. What stands elsewhere in the city adds nothing.
#[cfg(any())]
fn a_district_is_bounded_by_the_one_thing_the_raid_takes() {
    let (mut game, bomber) = front();
    let ai = AdvancedAi::targeting(VictoryTarget::Domination);
    // The Campus moves to a tile the bomber can reach, with no aircraft on it.
    let campus = crate::name!("campus");
    let target = (game.legal_doctrine_actions(0, bomber).into_iter())
        .find_map(|action| match action {
            Action::AirPillage { unit, target } if unit == bomber => {
                (game.unit_ids_at(target).is_empty()).then_some(target)
            }
            _ => None,
        })
        .unwrap();
    for tile in game.map.tiles.values_mut() {
        if tile.district == Some(campus) {
            tile.district = None;
        }
    }
    let tile = game.map.tiles.get_mut(&target).unwrap();
    (tile.improvement, tile.district, tile.pillaged) = (None, Some(campus), false);
    let id = tile.owner_city.unwrap();
    let city = game.cities.get_mut(&id).unwrap();
    city.districts.remove(campus);
    city.districts.insert(campus, target);
    for building in ["university", "monument", "granary", "water_mill"] {
        city.buildings.push(crate::name::Name::new(building));
    }
    game.board_written();
    let price = |game: &Game, building: &str| 80.0 + game.rules.buildings[building].cost * 0.32;
    let worth = [price(&game, "university"), price(&game, "library"), 175.0];
    for (taken, worth) in worth.into_iter().enumerate() {
        let value = ai.air_pillage_value(&game, 0, bomber, target);
        let bound = ai.air_pillage_bound(&game, 0, target);
        assert!(
            (value - worth).abs() < 1e-9,
            "raid {taken}: {value}, not {worth}"
        );
        assert!(
            (bound - worth - 1.0).abs() < 1e-9,
            "raid {taken}: {bound} for {worth}"
        );
        let unit = bomber;
        game.apply(0, &Action::AirPillage { unit, target }).unwrap();
        let sortie = game.units.get_mut(&bomber).unwrap();
        (sortie.moves_left, sortie.attacks_left) = (1.0, 1);
        game.board_written();
    }
    assert_eq!(ai.air_pillage_bound(&game, 0, target), 1.0);
}
