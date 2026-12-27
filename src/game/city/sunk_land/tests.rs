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

#[test]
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

#[test]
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
#[test]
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
