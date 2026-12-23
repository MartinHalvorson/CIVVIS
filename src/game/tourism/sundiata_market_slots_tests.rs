use super::*;

#[cfg(any())]
fn native_sundiata_adds_two_usable_writing_slots_to_an_active_market() {
    let mut game = Game::new_full(2, 24, 16, 119, 40, 0, false);
    let center = *game.map.tiles.keys().next().unwrap();
    let city = game.found_city_for(0, center, None);
    game.players[0].civ = "Mali".to_owned();
    let suguba = install_test_district(&mut game, city, "suguba");
    let market = crate::name!("market");
    game.cities.get_mut(&city).unwrap().buildings.push(market);

    let baseline = game.great_work_slots(0);
    assert!(baseline.iter().all(|(_, slot)| slot != "writing"));
    Arc::make_mut(&mut game.observed_leader_types).insert(0, "LEADER_MANSA_MUSA".to_owned());
    assert_eq!(game.great_work_slots(0), baseline);
    Arc::make_mut(&mut game.observed_leader_types).insert(0, "LEADER_SUNDIATA_KEITA".to_owned());
    let mut expected = baseline.clone();
    expected.extend(std::iter::repeat_n((city, "writing".to_owned()), 2));
    assert_eq!(game.great_work_slots(0), expected);
    assert!(game.can_house_great_works(0, "writing", 2));

    game.cities
        .get_mut(&city)
        .unwrap()
        .pillaged_buildings
        .insert(market);
    assert_eq!(game.great_work_slots(0), baseline);
    game.cities
        .get_mut(&city)
        .unwrap()
        .pillaged_buildings
        .remove(&market);
    game.map.tiles.get_mut(&suguba).unwrap().pillaged = true;
    assert_eq!(game.great_work_slots(0), baseline);
}
