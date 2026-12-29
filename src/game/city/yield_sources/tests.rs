use super::*;

fn city_with_building(district: &str, building: &str) -> (Game, u32, Pos) {
    let mut game = Game::new_full(1, 24, 16, 91_989, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|id| game.units[id].kind == "settler")
        .unwrap();
    let center = game.units[&settler].pos;
    let id = game.found_city_for(0, center, None);
    game.remove_unit(settler);
    let city = game.cities.get_mut(&id).unwrap();
    let site = *city.owned_tiles.iter().find(|&&pos| pos != center).unwrap();
    city.buildings = vec![Name::new(building)];
    city.districts.insert(Name::new(district), site);
    let tile = game.map.tiles.get_mut(&site).unwrap();
    tile.district = Some(Name::new(district));
    tile.pillaged = false;
    (game, id, site)
}

fn income(game: &Game, id: u32) -> Yields {
    let mut yields = Yields::default();
    game.add_building_yields(&game.cities[&id], &mut yields);
    yields
}

#[cfg(any())]
fn an_ordinary_library_needs_no_power_or_district_yield_calculation() {
    let (game, id, _) = city_with_building("campus", "library");
    let _scope = game.query_memo();
    assert!(income(&game, id).science > 0.0);
    assert!(game.memo.powered.entries().unwrap().is_empty());
    assert!(game.memo.district_yields.entries().unwrap().is_empty());
}

#[cfg(any())]
fn an_ikanda_adds_to_each_building_in_it_while_it_works() {
    let (mut game, id, site) = city_with_building("ikanda", "barracks");
    let mut expected = game.rules.buildings["barracks"].yields;
    expected.gold += 2.0;
    expected.science += 1.0;
    assert_eq!(income(&game, id), expected);

    // The Ikanda's own bonus stops with it, and the building with its own mark.
    game.map.tiles.get_mut(&site).unwrap().pillaged = true;
    assert_eq!(income(&game, id), game.rules.buildings["barracks"].yields);
    game.pillage_buildings(id, [crate::name!("barracks")]);
    assert_eq!(income(&game, id), Yields::default());
}

#[cfg(any())]
fn powered_income_depends_on_the_effect_even_for_a_custom_building() {
    let (mut game, id, _) = city_with_building("campus", "library");
    let mut expected = income(&game, id);
    game.edit_rules()
        .buildings
        .get_mut("library")
        .unwrap()
        .effects
        .insert("powered_faith".into(), 2.5);
    assert!(game.city_is_powered(&game.cities[&id]));
    expected.faith += 2.5;
    assert_eq!(income(&game, id), expected);
}

#[cfg(any())]
fn building_adjacency_pays_each_effect_on_the_placed_district_above_its_base() {
    for (district, building) in [
        ("royal_navy_dockyard", "shipyard"),
        ("industrial_zone", "coal_power_plant"),
        ("campus", "madrasa"),
        ("campus", "alchemical_society"),
        ("commercial_hub", "gilded_vault"),
    ] {
        let (mut game, id, site) = city_with_building(district, building);
        let adjacent = game
            .nbrs(site)
            .into_iter()
            .find(|&pos| pos != game.cities[&id].pos && game.map.get(pos).is_some())
            .unwrap();
        game.map.tiles.get_mut(&adjacent).unwrap().district =
            Some(crate::name!("government_plaza"));
        let base = Yields {
            gold: 3.0,
            production: 5.0,
            science: 7.0,
            ..Yields::default()
        };
        game.edit_rules()
            .districts
            .get_mut(district)
            .unwrap()
            .yields = base;
        let paid = game.district_yields(Name::new(district), site);
        let gold = paid.gold - base.gold;
        let science = paid.science - base.science;
        let mut expected = Yields::default();
        match building {
            "shipyard" => expected.production = gold,
            "coal_power_plant" => expected.production = paid.production - base.production,
            "madrasa" => expected.faith = science,
            "alchemical_society" => expected.gold = science,
            "gilded_vault" => expected.culture = gold,
            _ => unreachable!(),
        }
        assert_ne!(expected, Yields::default(), "{building}");
        let mut actual = Yields::default();
        let spec = &game.rules.buildings[building];
        game.add_building_adjacency(&game.cities[&id], spec, &mut actual);
        assert_eq!(actual, expected, "{building}");
        if building == "shipyard" {
            // Custom effects can pay a second yield from the same adjacency.
            let mut custom = spec.clone();
            custom
                .effects
                .insert("culture_equal_commercial_adjacency".into(), 0.5);
            expected.culture = 0.5 * gold;
            let mut both = Yields::default();
            game.add_building_adjacency(&game.cities[&id], &custom, &mut both);
            assert_eq!(both, expected);
        }
    }
}

#[cfg(any())]
fn navigation_school_counts_owned_coast_and_lake_but_excludes_ocean_and_pillage() {
    let (mut game, id, _) = city_with_building("campus", "navigation_school");
    let city = &game.cities[&id];
    let plots: Vec<_> = city
        .owned_tiles
        .iter()
        .copied()
        .filter(|&pos| pos != city.pos)
        .collect();
    assert!(plots.len() >= 3);
    for (i, pos) in plots.iter().enumerate() {
        game.map.tiles.get_mut(pos).unwrap().terrain = match i {
            0 => crate::name!("coast"),
            1 => crate::name!("lake"),
            2 => crate::name!("ocean"),
            _ => crate::name!("plains"),
        };
    }
    let mut without = game.clone();
    without
        .edit_rules()
        .buildings
        .get_mut("navigation_school")
        .unwrap()
        .effects
        .insert("coastal_or_lake_tile_science".into(), 0.0);
    assert_eq!(
        income(&game, id).science - income(&without, id).science,
        1.0
    );
    // Coast the city owns and cannot work adds nothing, and nor does an odd tile.
    let center = game.cities[&id].pos;
    for (tiles_away, science) in [(4, 1.0), (4, 1.0), (3, 1.0), (3, 2.0)] {
        let owned = &game.cities[&id].owned_tiles;
        let ring = game.map.tiles.keys().copied();
        let far = ring.filter(|at| game.wdist(center, *at) == tiles_away && !owned.contains(at));
        let far = far.min().unwrap();
        for board in [&mut game, &mut without] {
            board.map.tiles.get_mut(&far).unwrap().terrain = crate::name!("coast");
            board.cities.get_mut(&id).unwrap().owned_tiles.push(far);
        }
        let paid = income(&game, id).science - income(&without, id).science;
        assert_eq!(paid, science, "{tiles_away} tiles away");
    }
    game.cities
        .get_mut(&id)
        .unwrap()
        .pillaged_buildings
        .insert(crate::name!("navigation_school"));
    assert_eq!(income(&game, id), Yields::default());
}

#[cfg(any())]
fn building_era_and_electricity_bonuses_still_follow_their_conditions() {
    let (mut game, id, _) = city_with_building("holy_site", "dar_e_mehr");
    game.world_era = 4;
    let plain = income(&game, id).faith;
    game.cities
        .get_mut(&id)
        .unwrap()
        .building_eras
        .insert(crate::name!("dar_e_mehr"), 2);
    assert_eq!(income(&game, id).faith, plain + 2.0);

    let (mut game, id, _) = city_with_building("industrial_zone", "electronics_factory");
    let plain = income(&game, id).culture;
    game.players[0].techs.insert(crate::name!("electricity"));
    assert_eq!(income(&game, id).culture, plain + 4.0);
}

/// Seat 1's city with a Holy Site beside `mountains`, a Shrine and `people`, as seat 0 takes it with
/// `cards` in place.
fn taken_with(cards: &[&str], people: i32, mountains: usize) -> (Game, u32) {
    let mut game = Game::new_full(2, 26, 16, 914_358_102, 300, 0, false);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    for tile in game.map.tiles.values_mut() {
        (tile.terrain, tile.feature) = (crate::name!("grassland"), None);
        (tile.hills, tile.resource) = (false, None);
    }
    game.place_city(0, (4, 8), None);
    game.place_city(1, (20, 8), None);
    let city = game.place_city(1, (12, 8), None);
    let site = install_test_district(&mut game, city, "holy_site");
    let center = game.cities[&city].pos;
    let around = game.nbrs(site).into_iter().filter(|pos| *pos != center);
    for pos in around.take(mountains).collect::<Vec<_>>() {
        game.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("mountain");
    }
    let held = game.cities.get_mut(&city).unwrap();
    held.buildings.push(crate::name!("shrine"));
    held.pop = people;
    set_cards(&mut game, cards);
    game.transfer_city(city, 0, false);
    game.board_written();
    (game, city)
}

fn set_cards(game: &mut Game, cards: &[&str]) {
    game.players[0].policies = cards.iter().map(|card| Name::new(card)).collect();
    game.board_written();
}

/// Live, Dundee fell while Simultaneum was in place: its Shrine paid 2 Faith with the card
/// and 1 without it. Geneva grew to 15 people, and those counted as anywhere.
#[cfg(any())]
fn a_card_in_place_when_a_city_is_taken_is_short_there_for_good() {
    let (mut game, city) = taken_with(&["simultaneum"], 6, 4);
    assert_eq!(income(&game, city).faith, 2.0);
    set_cards(&mut game, &[]);
    assert_eq!(income(&game, city).faith, 1.0);
    set_cards(&mut game, &["simultaneum"]);
    assert_eq!(income(&game, city).faith, 2.0);
    game.cities.get_mut(&city).unwrap().pop = 15;
    game.board_written();
    assert_eq!(income(&game, city).faith, 3.0);

    // Another owner starts afresh.
    game.transfer_city(city, 1, false);
    game.board_written();
    assert_eq!(income(&game, city).faith, 2.0);
}

#[cfg(any())]
fn a_card_that_comes_later_or_paid_nothing_then_is_whole() {
    let (mut game, city) = taken_with(&[], 6, 4);
    set_cards(&mut game, &["simultaneum"]);
    assert_eq!(income(&game, city).faith, 3.0);

    // One mountain is too little for the card, on the day and until there are more.
    let (mut game, city) = taken_with(&["simultaneum"], 6, 1);
    assert_eq!(income(&game, city).faith, 2.0);
    set_cards(&mut game, &[]);
    assert_eq!(income(&game, city).faith, 2.0);
}
