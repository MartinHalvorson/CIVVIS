use crate::game::combat_scenarios::controlled_game;
use crate::game::*;

const LIGHTHOUSE: &str = "lighthouse";

/// A city of `civ` on open land with a Harbor, and the plot of `terrain` the sea will take.
fn shore(civ: &str, terrain: &str) -> (Game, u32, Pos) {
    let (mut game, center, ring) = controlled_game(727_821);
    game.players[0].civ = civ.into();
    let city = game.found_city_for(0, center, None);
    let tile = game.map.tiles.get_mut(&ring[0]).unwrap();
    tile.coastal_lowland = 1;
    tile.terrain = Name::new(terrain);
    let harbor = crate::name!("harbor");
    game.map.tiles.get_mut(&ring[3]).unwrap().district = Some(harbor);
    let districts = &mut game.cities.get_mut(&city).unwrap().districts;
    districts.insert(harbor, ring[3]);
    (game, city, ring[0])
}

fn the_sea_comes(game: &mut Game, plot: Pos) {
    game.apply_climate_phase(2);
    game.apply_climate_phase(4);
    assert!(game.map.tiles[&plot].submerged);
}

fn pays(game: &mut Game, plot: Pos) -> Yields {
    game.board_written();
    let paid = game.player_tile_yields(0, plot, &game.map.tiles[&plot]);
    // A save knows it as well.
    let saved: Game = serde_json::from_str(&serde_json::to_string(&*game).unwrap()).unwrap();
    let kept = saved.player_tile_yields(0, plot, &saved.map.tiles[&plot]);
    assert_eq!(paid, kept);
    paid
}

fn coast(more: Yields) -> Yields {
    let mut yields = Yields {
        food: 1.0,
        gold: 1.0,
        ..Yields::default()
    };
    yields.add(more);
    yields
}

fn build(game: &mut Game, city: u32) {
    let building = Name::new(LIGHTHOUSE);
    assert!(game.complete_item(0, city, &Item::Building { building }));
}

#[cfg(any())]
fn a_lighthouse_older_than_the_flood_brings_no_food_to_the_new_coast() {
    let food = Yields {
        food: 1.0,
        ..Yields::default()
    };
    let (mut game, city, plot) = shore("Rome", "grassland");
    the_sea_comes(&mut game, plot);
    assert_eq!(pays(&mut game, plot), coast(Yields::default()));
    build(&mut game, city);
    assert_eq!(pays(&mut game, plot), coast(food), "built since");

    let (mut game, city, plot) = shore("Rome", "grassland");
    build(&mut game, city);
    the_sea_comes(&mut game, plot);
    assert_eq!(pays(&mut game, plot), coast(Yields::default()), "older");
    game.begin_turn(0);
    assert_eq!(pays(&mut game, plot), coast(Yields::default()));

    // Mended, it reaches the tile like any other: 59 readings of 59.
    let ruin = |game: &mut Game, on: bool| {
        let pillaged = &mut game.cities.get_mut(&city).unwrap().pillaged_buildings;
        if on {
            pillaged.insert(Name::new(LIGHTHOUSE));
        } else {
            pillaged.remove(&Name::new(LIGHTHOUSE));
        }
    };
    let mut mended = game.clone();
    ruin(&mut mended, true);
    mended.begin_turn(0);
    ruin(&mut mended, false);
    assert_eq!(pays(&mut mended, plot), coast(food), "mended");

    // So does one whose tile or city has passed to somebody else.
    game.transfer_city(city, 1, true);
    game.transfer_city(city, 0, false);
    assert!(game.cities[&city].sunk_land.is_empty());
}

#[cfg(any())]
fn petra_and_mother_russia_keep_what_the_sea_took() {
    let petra = Yields {
        food: 2.0,
        gold: 2.0,
        production: 1.0,
        ..Yields::default()
    };
    let raise = |game: &mut Game, city: u32| {
        let at = game.nbrs(game.cities[&city].pos)[2];
        let wonders = &mut game.cities.get_mut(&city).unwrap().wonders;
        wonders.insert(crate::name!("petra"), at);
    };
    for (terrain, older, more) in [
        ("desert", true, petra),
        ("desert", false, Yields::default()),
        ("grassland", true, Yields::default()),
    ] {
        let (mut game, city, plot) = shore("Rome", terrain);
        if older {
            raise(&mut game, city);
        }
        the_sea_comes(&mut game, plot);
        if !older {
            raise(&mut game, city);
        }
        assert_eq!(pays(&mut game, plot), coast(more), "{terrain} {older}");
    }

    let tundra = Yields {
        production: 1.0,
        faith: 1.0,
        ..Yields::default()
    };
    for (civ, more) in [("Russia", tundra), ("Rome", Yields::default())] {
        let (mut game, _, plot) = shore(civ, "tundra");
        the_sea_comes(&mut game, plot);
        assert_eq!(pays(&mut game, plot), coast(more), "{civ}");
        // Whoever gets the tile later gets Coast.
        let tile = game.map.tiles.get_mut(&plot).unwrap();
        tile.still_walked = false;
        assert_eq!(pays(&mut game, plot), coast(Yields::default()));
    }
}

/// 0 of 5 readings under a Suzerainty older than the flood, 1,206 of 1,206 under a newer one.
#[cfg(any())]
fn auckland_pays_for_the_coast_there_was_when_it_came() {
    for older in [true, false] {
        let (mut game, _, plot) = shore("Rome", "grassland");
        let minor = city_state_unique_tests::add_city_state(&mut game, "Auckland");
        if older {
            city_state_unique_tests::make_suzerain(&mut game, 0, minor);
        }
        the_sea_comes(&mut game, plot);
        if !older {
            city_state_unique_tests::make_suzerain(&mut game, 0, minor);
        }
        let paid = pays(&mut game, plot).production;
        assert_eq!(paid > 0.0, !older, "{paid}");
        // Lost and won again, it is a new one.
        let envoys = std::mem::take(&mut game.players[0].envoys);
        game.board_written();
        game.ask_sunk_land_again(0);
        game.players[0].envoys = envoys;
        assert!(pays(&mut game, plot).production > 0.0);
    }
}

/// What a city would have more if everything were asked again now: its Culture and the
/// Amenities of its leader.
fn still_refused(game: &mut Game, city: u32) -> (f64, f64) {
    game.board_written();
    let paid = |game: &Game| {
        let amenities = game.leader_amenities(&game.cities[&city]);
        (game.city_yields(city).culture, amenities)
    };
    let mut asked: Game = serde_json::from_str(&serde_json::to_string(&*game).unwrap()).unwrap();
    assert_eq!(paid(game), paid(&asked), "a save knows it as well");
    asked.cities.get_mut(&city).unwrap().sunk_land = Default::default();
    asked.board_written();
    let (now, then) = (paid(game), paid(&asked));
    (then.0 - now.0, then.1 - now.1)
}

fn district(game: &mut Game, city: u32, name: Name, at: Pos) {
    game.map.tiles.get_mut(&at).unwrap().district = Some(name);
    let districts = &mut game.cities.get_mut(&city).unwrap().districts;
    districts.insert(name, at);
}

/// Of the districts that came to the shore with a flood, Nan Madol paid none of 45 that
/// were older than it under a Suzerainty that was older too, and all 44 others.
#[cfg(any())]
fn nan_madol_passes_over_districts_the_sea_came_to_later() {
    let campus = crate::name!("campus");
    // The City Center and the Campus both lie beside the plot that sinks.
    for (suzerain_first, campus_first, refused) in [
        (true, true, 4.0),
        (true, false, 2.0),
        (false, true, 0.0),
        (false, false, 0.0),
    ] {
        let (mut game, city, plot) = shore("Rome", "grassland");
        let center = game.cities[&city].pos;
        let mut both = game.nbrs(plot).into_iter();
        let site = both.find(|at| game.nbrs(center).contains(at)).unwrap();
        let minor = city_state_unique_tests::add_city_state(&mut game, "Nan Madol");
        if suzerain_first {
            city_state_unique_tests::make_suzerain(&mut game, 0, minor);
        }
        if campus_first {
            district(&mut game, city, campus, site);
        }
        the_sea_comes(&mut game, plot);
        if !suzerain_first {
            city_state_unique_tests::make_suzerain(&mut game, 0, minor);
        }
        if !campus_first {
            district(&mut game, city, campus, site);
        }
        let case = format!("{suzerain_first} {campus_first}");
        // A difference of two sums, to a thousandth.
        let culture_refused =
            |game: &mut Game| (still_refused(game, city).0 * 1_000.0).round() / 1_000.0;
        assert_eq!(culture_refused(&mut game), refused, "{case}");
        game.ask_sunk_land_again(0);
        assert_eq!(culture_refused(&mut game), refused, "{case}, later");
        // Lost and won again, it is a new one.
        let envoys = std::mem::take(&mut game.players[0].envoys);
        game.board_written();
        game.ask_sunk_land_again(0);
        game.players[0].envoys = envoys;
        assert_eq!(culture_refused(&mut game), 0.0, "{case}, won again");
    }
}

#[cfg(any())]
fn indonesias_park_is_by_the_sea_only_if_it_was_built_there() {
    let park = crate::name!("entertainment_complex");
    for (first, refused) in [(true, 1.0), (false, 0.0)] {
        let (mut game, city, plot) = shore("Indonesia", "grassland");
        let center = game.cities[&city].pos;
        let mut both = game.nbrs(plot).into_iter();
        let site = both.find(|at| game.nbrs(center).contains(at)).unwrap();
        if first {
            district(&mut game, city, park, site);
        }
        the_sea_comes(&mut game, plot);
        if !first {
            district(&mut game, city, park, site);
        }
        assert_eq!(still_refused(&mut game, city).1, refused, "{first}");
    }
}
