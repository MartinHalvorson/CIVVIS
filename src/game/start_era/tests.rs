use super::*;

/// Two civilizations and two city-states, the first civilization a person's.
fn world(era: usize, difficulty: &str) -> Game {
    let mut options = GameOptions::new(2, 60, 38, 88_201, 300, 2);
    options.civs = ["Rome", "Greece"].map(str::to_string).to_vec();
    options.start_era = era;
    options.difficulty = difficulty.to_string();
    options.barbarians = false;
    options.human_seats.insert(0);
    Game::new_with(options)
}

fn units(game: &Game, pid: usize) -> BTreeMap<String, usize> {
    let mut count = BTreeMap::new();
    for unit in game.units.values().filter(|unit| unit.owner == pid) {
        *count.entry(unit.kind.to_string()).or_insert(0) += 1;
    }
    count
}

fn listed(units: &[(&str, usize)]) -> BTreeMap<String, usize> {
    units.iter().map(|(k, n)| (k.to_string(), *n)).collect()
}

/// Found a city with one of `pid`'s Settlers, clear of every other.
fn found(game: &mut Game, pid: usize) -> u32 {
    let is_settler = |unit: &&Unit| unit.owner == pid && unit.kind == "settler";
    let settler = game.units.values().find(is_settler).expect("a Settler").id;
    let tiles: Vec<Pos> = game.map.tiles.keys().copied().collect();
    let room = tiles.into_iter().any(|pos| {
        let clear = game
            .cities
            .values()
            .all(|city| game.wdist(city.pos, pos) > 7);
        clear && {
            game.relocate(settler, pos);
            game.can_found_city(settler)
        }
    });
    assert!(room, "room for a city");
    game.units.get_mut(&settler).unwrap().moves_left = 2.0;
    let pos = game.units[&settler].pos;
    game.do_found_city(pid, settler).unwrap();
    game.city_at(pos).unwrap()
}

#[test]
fn every_unit_building_and_boost_of_the_table_exists() {
    let rules = Rules::embedded();
    for era in &ERAS {
        let units = era.units.iter().map(|(kind, _, _)| kind);
        let more = [&era.soldier, &era.city_state_soldier];
        for kind in units.chain(era.city_state_units).chain(more) {
            assert!(rules.units.contains_key(Name::new(kind)), "{kind}");
        }
        for building in era.buildings {
            let spec = rules.buildings.get(Name::new(building));
            assert!(spec.is_some_and(|it| it.district.is_some()), "{building}");
        }
        for boost in era.boosts.iter().map(|boost| Name::new(boost)) {
            let known = rules.techs.contains_key(boost) || rules.civics.contains_key(boost);
            assert!(known, "{boost}");
        }
    }
}

/// The unit rows: what everybody has, a computer player's extra soldiers of the
/// era's own kind, and the rest one of a kind with each city.
#[test]
fn a_medieval_game_opens_with_its_own_units() {
    let mut game = world(2, "deity");
    assert_eq!(
        units(&game, 0),
        listed(&[("settler", 2), ("scout", 1), ("archer", 1)])
    );
    assert_eq!(
        units(&game, 1),
        listed(&[("settler", 2), ("scout", 1), ("archer", 1), ("hoplite", 4)])
    );
    found(&mut game, 0);
    assert_eq!(
        units(&game, 0),
        listed(&[
            ("settler", 1),
            ("scout", 1),
            ("archer", 1),
            ("builder", 1),
            ("trader", 1),
            ("spearman", 1)
        ])
    );
    found(&mut game, 0);
    let second = units(&game, 0);
    assert_eq!((second["builder"], second["trader"]), (2, 1));
    // Two of everybody's and two of its difficulty's: Builders with four cities.
    assert_eq!(game.players[1].counters["start_builders_owed"], 4);
    let state = game.players.iter().find(|p| p.is_city_state()).unwrap().id;
    assert_eq!(
        units(&game, state),
        listed(&[
            ("builder", 1),
            ("spearman", 1),
            ("archer", 1),
            ("swordsman", 3)
        ])
    );
}

/// The Capital's column for the first city, the other for the next, and the
/// buildings of the start era and those before it.
#[test]
fn cities_of_an_information_game_open_grown_and_built_up() {
    let mut game = world(7, "prince");
    let first = found(&mut game, 0);
    let next = found(&mut game, 0);
    for (city, people, housing, amenities) in [(first, 13, 11.0, 6), (next, 6, 4.0, 2)] {
        let city = &game.cities[&city];
        assert_eq!(city.pop, people);
        assert_eq!(game.start_housing(city), housing);
        assert_eq!(game.start_amenities(city), amenities);
        for building in ["monument", "granary", "sewer"] {
            assert!(city.buildings.contains(&Name::new(building)), "{building}");
        }
        assert!(!city.buildings.contains(&crate::name!("library")));
        // The center, the ring and seven more.
        assert_eq!(city.owned_tiles.len(), 14);
    }
    let state = game
        .cities
        .values()
        .find(|city| game.players[city.owner].is_city_state());
    assert_eq!(state.unwrap().pop, 13);
}

/// A district finished later in the game has the start era's buildings at once.
#[test]
fn a_campus_of_a_modern_game_opens_with_its_library_and_university() {
    let mut game = world(5, "prince");
    let city = found(&mut game, 0);
    let campus = Name::new("campus");
    let site = game.district_sites(city, campus)[0];
    let item = Item::District {
        district: campus,
        pos: site,
    };
    assert!(game.complete_item(0, city, &item));
    let built = &game.cities[&city].buildings;
    assert!(built.contains(&crate::name!("library")));
    assert!(built.contains(&crate::name!("university")));
    assert!(!built.contains(&crate::name!("research_lab")));
}

/// 256ths, on the price at the game's speed: a Factory of 330 is 262 after a
/// fifth off (204 of 256). Units cost what they always do, and from the Modern
/// era on a district costs 1.
#[test]
fn a_late_start_makes_buildings_and_districts_cheaper() {
    let mut game = world(0, "prince");
    let factory = Item::Building {
        building: Name::new("factory"),
    };
    let campus = Item::District {
        district: Name::new("campus"),
        pos: (0, 0),
    };
    let settler = Item::Unit {
        unit: Name::new("settler"),
    };
    let after = |game: &Game, item: &Item, price: f64| game.price_after_a_late_start(item, price);
    assert_eq!(after(&game, &factory, 330.0), 330.0);
    game.start_era = 4;
    assert_eq!(after(&game, &factory, 330.0), 262.0);
    assert_eq!(after(&game, &campus, 100.0), 19.0);
    assert_eq!(after(&game, &settler, 80.0), 80.0);
    game.start_era = 7;
    assert_eq!(after(&game, &campus, 100.0), 1.0);
}

/// `StartingBoostedTechnologies` and `StartingBoostedCivics`, city-states too.
#[test]
fn a_classical_game_opens_with_its_boosts() {
    let game = world(1, "prince");
    for player in game.players.iter().filter(|player| !player.is_barbarian) {
        for tech in ["celestial_navigation", "horseback_riding", "iron_working"] {
            assert!(player.boosted_techs.contains(&Name::new(tech)), "{tech}");
        }
        for civic in ["drama_poetry", "political_philosophy"] {
            assert!(player.boosted_civics.contains(&Name::new(civic)), "{civic}");
        }
    }
    assert!(world(0, "prince").players[0].boosted_techs.is_empty());
}

/// 25 from the start, less ten, and three for the Palace; then one for each
/// Envoy of the largest delegation, Suzerain or not.
#[test]
fn a_bare_city_state_defends_with_eighteen_and_its_largest_delegation() {
    let mut game = world(0, "prince");
    let state = game.players.iter().find(|p| p.is_city_state()).unwrap().id;
    let city = game.player_city_ids(state)[0];
    for unit in game.player_unit_ids(state) {
        game.remove_unit(unit);
    }
    assert_eq!(game.city_banner_strength(city), 18.0);
    for (ours, theirs, reads) in [(1, 0, 19.0), (1, 2, 20.0), (2, 2, 20.0), (3, 2, 21.0)] {
        game.players[0].envoys = vec![(state, ours)];
        game.players[1].envoys = vec![(state, theirs)];
        assert_eq!(game.city_banner_strength(city), reads);
    }
}

#[test]
fn no_religion_is_founded_in_a_game_that_opens_industrial_or_later() {
    for era in 0..=crate::setup::last_start_era() {
        let game = world(era, "prince");
        let open = era < 4;
        let slots = if open {
            game.map_size().max_religions
        } else {
            0
        };
        assert_eq!(game.max_religions(), slots, "start era {era}");
        // Points of a class with nobody left are paid as Faith.
        assert_eq!(game.great_person_class_earnable(0, "prophet"), open);
    }
}
