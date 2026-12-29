//! Who stays in a city that changes hands, against 1,500 logged games.

use super::*;

const CENTER: Pos = (12, 8);

/// Bare land with a city of player 0's at [`CENTER`], another to the west, and
/// one of player 1's to the east. The two are at war.
fn world() -> (Game, u32) {
    let mut game = Game::new_full(2, 26, 16, 914_358_101, 300, 0, false);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    game.place_city(0, (4, 8), None);
    game.place_city(1, (20, 8), None);
    let city = game.place_city(0, CENTER, None);
    game.at_war.insert(pair(0, 1));
    (game, city)
}

#[cfg(any())]
fn a_revolt_turns_soldiers_out_and_leaves_the_rest_inside() {
    let (mut game, city) = world();
    // West is water and a rival stands to the north-west: the south-west is next.
    let sea = game.map.tiles.get_mut(&(11, 8)).unwrap();
    sea.terrain = crate::name!("coast");
    game.players[0].techs.insert(crate::name!("shipbuilding"));
    game.spawn_unit("warrior", 1, (11, 9));
    let soldier = game.spawn_unit("warrior", 0, CENTER);
    game.units.get_mut(&soldier).unwrap().hp = 40;
    let ram = game.spawn_unit("battering_ram", 0, CENTER);
    let builder = game.spawn_unit("builder", 0, CENTER);
    let missionary = game.spawn_unit("missionary", 0, CENTER);
    let plane = game.spawn_unit("biplane", 0, CENTER);

    game.revolt_to_free_cities(city, 0);

    assert_eq!(game.units[&soldier].pos, (12, 7));
    assert_eq!(game.units[&soldier].hp, 40);
    assert_eq!(game.units[&ram].pos, (12, 7));
    assert_eq!(game.units[&plane].pos, (4, 8), "to the other city");
    for unit in [builder, missionary] {
        assert_eq!(game.units[&unit].pos, CENTER);
        assert_eq!(game.units[&unit].owner, 0);
    }
}

/// Of the buildings in a pillaged district, all 75 that kept their name at a conquest were
/// pillaged, and all 3 that took the new owner's name for it stood whole.
#[cfg(any())]
fn a_building_that_takes_a_new_name_comes_out_whole() {
    let (mut game, city) = world();
    game.players[0].civ = "Rome".into();
    game.players[1].civ = "Arabia".into();
    let campus = install_test_district(&mut game, city, "campus");
    let held = game.cities.get_mut(&city).unwrap();
    held.buildings = ["library", "monument", "university"]
        .map(Name::new)
        .to_vec();
    game.map.tiles.get_mut(&campus).unwrap().pillaged = true;
    game.pillage_every_building(city, crate::name!("campus"), campus);

    game.transfer_city(city, 1, true);

    let held = &game.cities[&city];
    assert!(game.map.tiles[&campus].pillaged);
    assert!(held.buildings.contains(&crate::name!("madrasa")));
    let broken: Vec<&str> = held
        .pillaged_buildings
        .iter()
        .map(|name| name.as_str())
        .collect();
    assert_eq!(broken, ["library", "monument"]);
}

/// The log says "captured" of a conquest alone: a city that rebels is lost to
/// the Free Cities, and a city-state is not taken "from" itself.
#[cfg(any())]
fn the_log_says_how_a_city_changed_hands() {
    let (mut game, city) = world();
    let name = game.cities[&city].name.clone();
    let (home, rival) = (game.players[0].civ.clone(), game.players[1].civ.clone());
    let last = |game: &Game, seat: usize| game.events_for(seat).last().unwrap().text.clone();

    game.revolt_to_free_cities(city, 0);
    assert_eq!(
        last(&game, 0),
        format!("{home} lost {name} to the Free Cities")
    );

    game.transfer_city(city, 1, true);
    assert_eq!(
        last(&game, 1),
        format!("{rival} captured {name} from the Free Cities")
    );

    game.transfer_city(city, 0, false);
    assert_eq!(
        last(&game, 1),
        format!("{home} took over {name} from {rival}")
    );

    // A city-state goes by its city's name. So does Rome, which is none.
    game.players[1].civ = name.clone();
    game.transfer_city(city, 1, false);
    game.transfer_city(city, 0, true);
    assert_eq!(
        last(&game, 0),
        format!("{home} captured {name} from {name}")
    );
    game.players[1].is_minor = true;
    game.transfer_city(city, 1, false);
    game.transfer_city(city, 0, true);
    assert_eq!(
        last(&game, 0),
        format!("{home} captured the city-state {name}")
    );
}

#[cfg(any())]
fn a_linked_civilian_stays_when_its_escort_is_turned_out() {
    let (mut game, city) = world();
    let soldier = game.spawn_unit("warrior", 0, CENTER);
    let settler = game.spawn_unit("settler", 0, CENTER);
    game.units.get_mut(&soldier).unwrap().linked_to = Some(settler);
    game.units.get_mut(&settler).unwrap().linked_to = Some(soldier);

    game.revolt_to_free_cities(city, 0);

    assert_eq!(game.units[&soldier].pos, (11, 8));
    assert_eq!(game.units[&settler].pos, CENTER);
    assert_eq!(game.units[&soldier].linked_to, None);
    assert_eq!(game.units[&settler].linked_to, None);
}

#[cfg(any())]
fn the_liberator_leaves_the_city_it_gives_back() {
    let (mut game, city) = world();
    let third = game.players.len();
    game.players.push(Player::new(third, "Rome", false));
    game.capture_city(city, 1);
    game.do_keep_city(1, city).unwrap();
    game.capture_city(city, third);
    let soldier = game.spawn_unit("warrior", third, CENTER);
    game.do_liberate_city(third, city).unwrap();
    assert_eq!(game.cities[&city].owner, 0);
    assert_eq!(game.units[&soldier].pos, (11, 8));
}

#[cfg(any())]
fn a_conquest_takes_the_garrison_and_sends_the_archaeologist_home() {
    let (mut game, city) = world();
    let soldier = game.spawn_unit("warrior", 0, CENTER);
    let digger = game.spawn_unit("archaeologist", 0, CENTER);
    let builder = game.spawn_unit("builder", 0, CENTER);
    game.capture_city(city, 1);
    assert!(!game.units.contains_key(&soldier));
    assert_eq!(game.units[&digger].pos, (4, 8));
    assert_eq!(game.units[&builder].owner, 1);
}

/// "Will not be pillaged if the city is captured": the Flood Barrier alone.
#[cfg(any())]
fn a_captured_city_keeps_its_flood_barrier_whole() {
    let (mut game, city) = world();
    let [granary, barrier] = ["granary", "flood_barrier"].map(Name::new);
    let held = game.cities.get_mut(&city).unwrap();
    held.pop = 6;
    held.buildings.extend([granary, barrier]);
    game.capture_city(city, 1);
    let taken = &game.cities[&city];
    assert!(taken.buildings.contains(&granary) && taken.buildings.contains(&barrier));
    assert!(taken.pillaged_buildings.contains(&granary));
    assert!(!taken.pillaged_buildings.contains(&barrier));
}

/// 90 live cities came with an empty Food box, 66 with nothing begun, 508 without anything
/// from a Great Person, and 92 paid for their next tiles as if their Culture had never taken
/// one.
#[cfg(any())]
fn a_city_starts_afresh_with_each_owner() {
    let full = || {
        let (mut game, city) = world();
        let granary = Item::Building {
            building: crate::name!("granary"),
        };
        let held = game.cities.get_mut(&city).unwrap();
        held.food = 9.0;
        held.queue = vec![granary.clone()];
        held.production = 30.0;
        held.leftover_production = 4.0;
        held.production_progress = [("unit:warrior".to_string(), 12.0)].into();
        held.strategic_resource_commitments = [("unit:swordsman".to_string(), 20.0)].into();
        held.border_culture = 8.0;
        held.border_tiles_grown = 7;
        held.great_person_foreign_route_gold = 2.0;
        held.keepsakes.housing = 4;
        held.keepsakes.jeans = 2;
        assert_eq!(game.item_invested_production(city, &granary), 30.0);
        (game, city, granary)
    };
    let change: [fn(&mut Game, u32); 3] = [
        |game, city| game.capture_city(city, 1),
        |game, city| game.revolt_to_free_cities(city, 0),
        |game, city| game.transfer_city(city, 1, false),
    ];
    for hand_over in change {
        let (mut game, city, granary) = full();
        let before = game.cities[&city].owned_tiles.len();
        hand_over(&mut game, city);
        assert_eq!(game.item_invested_production(city, &granary), 0.0);
        let new = &game.cities[&city];
        assert_ne!(new.owner, 0);
        assert_eq!((new.food, new.production), (0.0, 0.0));
        assert_eq!(new.leftover_production, 0.0);
        assert!(new.queue.is_empty() && new.production_progress.is_empty());
        assert!(new.strategic_resource_commitments.is_empty());
        assert_eq!((new.border_culture, new.border_tiles_grown), (0.0, 0));
        assert_eq!(new.great_person_foreign_route_gold, 0.0);
        assert_eq!((new.keepsakes.housing, new.keepsakes.jeans), (0, 0));
        assert_eq!(new.owned_tiles.len(), before, "it keeps its land");
    }
}

/// 24 of 24 logged cities whose owner had Steel stood at 400 as Free Cities, and 66 of
/// 67 whose owner had not kept the Walls they had. Who takes one in goes by their own
/// Steel.
#[cfg(any())]
fn a_city_turned_free_keeps_the_urban_defenses_of_its_owner() {
    for (steel, walls, free) in [
        (true, false, 400),
        (true, true, 400),
        (false, true, 100),
        (false, false, 0),
    ] {
        let (mut game, city) = world();
        if walls {
            let held = game.cities.get_mut(&city).unwrap();
            held.buildings.push(crate::name!("walls"));
        }
        if steel {
            game.players[0].techs.insert(crate::name!("steel"));
        }
        let full = game.city_max_wall_hp(&game.cities[&city]);
        assert_eq!(full, free, "steel {steel}, walls {walls}");
        game.cities.get_mut(&city).unwrap().wall_hp = (full - 30).max(0);

        game.revolt_to_free_cities(city, 0);
        let held = &game.cities[&city];
        assert_eq!(
            game.city_max_wall_hp(held),
            free,
            "steel {steel}, walls {walls}"
        );
        // Urban Defenses hand the damage on; bare Walls are as new.
        assert_eq!(held.wall_hp, if steel { free - 30 } else { free });
        assert_eq!(
            game.city_allows_siege_support(city, "battering_ram"),
            !steel
        );

        game.transfer_city(city, 1, false);
        let built = if walls { 100 } else { 0 };
        let held = &game.cities[&city];
        assert_eq!(game.city_max_wall_hp(held), built, "player 1 has no Steel");
        assert_eq!(held.wall_hp, built);
    }
}
