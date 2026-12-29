use super::*;
use crate::game::border_growth_tests::controlled_game;
use crate::game::Item;

/// The Culture of a city whose Industrial Zone has an Electronics Factory, over
/// what it has without the building.
fn factory_culture(game: &Game, city: u32) -> f64 {
    let mut without = game.clone();
    let bare = without.cities.get_mut(&city).unwrap();
    bare.buildings
        .retain(|building| *building != "electronics_factory");
    without.board_written();
    game.city_yields(city).culture - without.city_yields(city).culture
}

fn factory() -> (Game, u32) {
    let (mut game, city, _) = controlled_game(41);
    crate::game::install_test_district(&mut game, city, "industrial_zone");
    let home = game.cities.get_mut(&city).unwrap();
    home.buildings.push(crate::name!("workshop"));
    home.buildings.push(crate::name!("electronics_factory"));
    game.board_written();
    (game, city)
}

fn repair(game: &mut Game, city: u32) {
    let pos = game.cities[&city].pos;
    let repaired = Item::Repair {
        repair: crate::name!("electronics_factory"),
        pos,
    };
    assert!(game.complete_item(0, city, &repaired));
    game.board_written();
}

#[cfg(any())]
fn every_repair_of_an_electronics_factory_adds_its_culture_again() {
    let (mut game, city) = factory();
    // Before Electricity there is nothing to leave behind.
    game.pillage_buildings(city, [crate::name!("electronics_factory")]);
    repair(&mut game, city);
    assert_eq!(factory_culture(&game, city), 0.0);
    game.players[0].techs.insert(crate::name!("electricity"));
    game.board_written();
    let first = factory_culture(&game, city);
    assert!(first >= 4.0);
    for times in 2..=4 {
        game.pillage_buildings(city, [crate::name!("electronics_factory")]);
        // What is pillaged already is not pillaged again.
        game.pillage_buildings(city, [crate::name!("electronics_factory")]);
        game.board_written();
        assert_eq!(factory_culture(&game, city), 0.0);
        repair(&mut game, city);
        let paid = factory_culture(&game, city);
        assert!(
            (paid - first * f64::from(times)).abs() < 1e-9,
            "{paid} after {times} beginnings of {first}"
        );
    }
}

#[cfg(any())]
fn a_new_owner_starts_over() {
    let mut game = Game::new_full(2, 26, 16, 7_405, 300, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    let city = game.found_city_for(0, game.units[&settler].pos, None);
    let home = game.cities.get_mut(&city).unwrap();
    home.buildings.push(crate::name!("electronics_factory"));
    game.players[0].techs.insert(crate::name!("electricity"));
    game.pillage_buildings(city, [crate::name!("electronics_factory")]);
    assert_eq!(game.cities[&city].keepsakes.electronics_left, 1);
    game.transfer_city(city, 1, true);
    assert_eq!(game.cities[&city].keepsakes.electronics_left, 0);
}

/// A district and each building in it have their own mark, and only its own stops a
/// building: 4 of 4 whole ones in a pillaged district were paid in the logged games.
#[cfg(any())]
fn a_whole_building_pays_in_a_pillaged_district() {
    let library = crate::name!("library");
    let (mut game, city, _) = controlled_game(41);
    let campus = crate::game::install_test_district(&mut game, city, "campus");
    game.map.tiles.get_mut(&campus).unwrap().pillaged = true;
    let science = |game: &mut Game| {
        game.board_written();
        game.city_yields(city).science
    };
    let bare = science(&mut game);
    game.cities.get_mut(&city).unwrap().buildings.push(library);
    let paid = science(&mut game) - bare;
    assert!(paid > 2.0 - 1e-9, "{paid} over {bare}");
    let scientists = |game: &Game| {
        let points = game.great_person_points_per_turn(0);
        points.get("scientist").copied().unwrap_or(0.0)
    };
    assert_eq!(scientists(&game), 1.0, "the Library's and not the Campus's");
    game.pillage_buildings(city, [library]);
    assert_eq!(scientists(&game), 0.0);
    assert!((science(&mut game) - bare).abs() < 1e-9);
}

/// 18 of 18 logged Shopping Malls and Food Markets stood in the city's first Neighborhood.
#[cfg(any())]
fn a_shopping_mall_falls_with_its_own_neighborhood_alone() {
    let (mut game, city, _) = controlled_game(41);
    let kind = crate::name!("neighborhood");
    let mall = crate::name!("shopping_mall");
    let first = crate::game::install_test_district(&mut game, city, "neighborhood");
    let second = crate::game::install_test_district(&mut game, city, "neighborhood");
    assert_ne!(first, second);
    let home = game.cities.get_mut(&city).unwrap();
    home.buildings.push(mall);
    for civic in ["urbanization", "capitalism"] {
        game.players[0].civics.insert(Name::new(civic));
    }
    let repair_at = |game: &mut Game, pos: Pos| {
        game.board_written();
        game.can_produce(0, city, &Item::Repair { repair: mall, pos })
    };

    game.pillage_every_building(city, kind, second);
    assert!(game.cities[&city].pillaged_buildings.is_empty());

    game.pillage_every_building(city, kind, first);
    assert!(game.cities[&city].pillaged_buildings.contains(&mall));
    assert!(repair_at(&mut game, first));
    assert!(!repair_at(&mut game, second), "it does not stand there");
}

/// 19 logged menus of two cities offered another aircraft with two planes at an Aerodrome
/// whose Hangar was pillaged, and four planes stayed at one with both buildings pillaged.
/// Never repaired, four fill both (31 of 31 menus); after four repairs a fifth was offered.
#[cfg(any())]
fn a_hangar_keeps_its_slot_when_pillaged_and_adds_one_when_repaired() {
    let (mut game, city, _) = controlled_game(41);
    let field = crate::game::install_test_district(&mut game, city, "aerodrome");
    let hangar = crate::name!("hangar");
    game.cities.get_mut(&city).unwrap().buildings.push(hangar);
    assert_eq!(game.air_capacity_at(0, field), 3);
    for repairs in 1..=3 {
        game.pillage_buildings(city, [hangar]);
        game.pillage_buildings(city, [hangar]);
        assert_eq!(game.air_capacity_at(0, field), 2 + repairs);
        let repaired = Item::Repair {
            repair: hangar,
            pos: field,
        };
        assert!(game.complete_item(0, city, &repaired));
        assert_eq!(game.air_capacity_at(0, field), 3 + repairs);
    }
    game.map.tiles.get_mut(&field).unwrap().pillaged = true;
    assert_eq!(game.air_capacity_at(0, field), 0);
}
