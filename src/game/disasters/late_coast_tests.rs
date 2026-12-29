//! The sea that rises to a city, and what a coastal city has: `docs/FIDELITY.md`,
//! "A coast that comes late".
use crate::game::combat_scenarios::controlled_game;
use crate::game::*;

/// A city of `civ` on open land, and the plot beside it the sea will take.
fn inland(civ: &str) -> (Game, u32, Pos) {
    let (mut game, center, ring) = controlled_game(727_821);
    game.players[0].civ = civ.into();
    let city = game.found_city_for(0, center, None);
    game.map.tiles.get_mut(&ring[0]).unwrap().coastal_lowland = 1;
    (game, city, ring[0])
}

fn the_sea_comes(game: &mut Game, plot: Pos) {
    game.apply_climate_phase(2);
    game.apply_climate_phase(4);
    assert!(game.map.tiles[&plot].submerged);
}

fn housing(game: &mut Game, city: u32) -> f64 {
    game.board_written();
    game.city_housing(&game.cities[&city])
}

/// `civvis-t12-20261217T010130Z`: Perth went from 2 Housing for its water to 3
/// on turn 208 and had 3 to the end, 42 turns later.
#[cfg(any())]
fn a_late_coast_waters_an_australian_city_and_brings_no_housing_of_its_own() {
    let (mut game, city, plot) = inland("Australia");
    let before = housing(&mut game, city);
    the_sea_comes(&mut game, plot);
    assert_eq!(housing(&mut game, city), before + 1.0);

    // Whoever founds or takes a city on that coast has all of it.
    let mut taken = game.clone();
    taken.players[1].civ = "Australia".into();
    taken.transfer_city(city, 1, true);
    assert_eq!(taken.cities[&city].keepsakes.sea_came_late, 0);
    let (mut founded, _, plot) = inland("Rome");
    the_sea_comes(&mut founded, plot);
    let site = (founded.nbrs(plot).into_iter())
        .find(|at| {
            founded
                .cities
                .values()
                .all(|city| founded.wdist(city.pos, *at) > 1)
        })
        .unwrap();
    let mut romes = founded.clone();
    let rome = romes.found_city_for(0, site, None);
    founded.players[0].civ = "Australia".into();
    let ours = founded.found_city_for(0, site, None);
    let more = housing(&mut founded, ours) - housing(&mut romes, rome);
    assert_eq!(more, 3.0);
}

/// No logged city listed a ship once the sea or a thaw had brought it its first open
/// water, until its Harbor was finished.
#[cfg(any())]
fn a_coast_that_comes_late_launches_no_ships() {
    let galley = Item::Unit {
        unit: crate::name!("galley"),
    };
    let launches = |game: &mut Game, city: u32| {
        game.board_written();
        let owner = game.cities[&city].owner;
        game.players[owner].techs.insert(crate::name!("sailing"));
        game.can_produce(owner, city, &galley)
    };
    for ice in [false, true] {
        let (mut game, city, plot) = inland("Rome");
        assert!(!launches(&mut game, city));
        let mut early = game.clone();
        if ice {
            let tile = game.map.tiles.get_mut(&plot).unwrap();
            tile.coastal_lowland = 0;
            tile.terrain = crate::name!("coast");
            tile.feature = Some(crate::name!("ice"));
            game.map.polar_thaw = vec![vec![plot]].into();
            assert!(!launches(&mut game, city));
            game.apply_climate_phase(1);
            assert_eq!(game.map.tiles[&plot].feature, None);
        } else {
            the_sea_comes(&mut game, plot);
        }
        assert!(!launches(&mut game, city), "ice: {ice}");
        let center = game.cities[&city].pos;
        assert!(!game.may_start_at(crate::name!("galley"), 0, center));
        // The next owner finds the water there.
        let mut taken = game.clone();
        taken.transfer_city(city, 1, true);
        assert!(launches(&mut taken, city));
        crate::game::install_test_district(&mut game, city, "harbor");
        assert!(launches(&mut game, city));
        // A city that had open water keeps its port when the sea takes the next tile.
        let shore = early.map.tiles.get_mut(&plot).unwrap();
        (shore.terrain, shore.coastal_lowland) = (crate::name!("coast"), 0);
        let next = (early.nbrs(center).into_iter())
            .find(|at| *at != plot && !early.rules.is_water(&early.map.tiles[at]))
            .unwrap();
        early.map.tiles.get_mut(&next).unwrap().coastal_lowland = 1;
        the_sea_comes(&mut early, next);
        assert!(launches(&mut early, city));
    }
}

/// The Lighthouses of Pella, Muscat and Nagara Jayasri stood when the sea came
/// and paid 1 Housing afterwards as before. Those built on such a coast pay 3.
#[cfg(any())]
fn a_lighthouse_older_than_the_coast_pays_as_it_did() {
    let lighthouse = crate::name!("lighthouse");
    let paid = |first: bool| {
        let (mut game, city, plot) = inland("Rome");
        let shore = game.nbrs(game.cities[&city].pos)[3];
        let harbor = crate::name!("harbor");
        game.map.tiles.get_mut(&shore).unwrap().district = Some(harbor);
        game.cities
            .get_mut(&city)
            .unwrap()
            .districts
            .insert(harbor, shore);
        let item = Item::Building {
            building: lighthouse,
        };
        if first {
            assert!(game.complete_item(0, city, &item));
        }
        the_sea_comes(&mut game, plot);
        if !first {
            assert!(game.complete_item(0, city, &item));
        }
        let with = housing(&mut game, city);
        let kept = game.cities[&city].keepsakes;
        assert_eq!(kept.lighthouse_came_first, i16::from(first));
        let saved: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
        assert_eq!(saved.cities[&city].keepsakes, kept);
        let city_now = game.cities.get_mut(&city).unwrap();
        city_now.buildings.retain(|name| *name != lighthouse);
        with - housing(&mut game, city)
    };
    assert_eq!(paid(true), 1.0);
    assert_eq!(paid(false), 3.0);
}

/// 400 logged games: Oil and Amber were still there on all 738 readings in view of
/// a plot the sea had taken, and every other resource was gone.
#[cfg(any())]
fn oil_and_amber_outlast_the_land_they_lay_under() {
    for (resource, left, work) in [
        ("oil", Some("oil"), Some("offshore_oil_rig")),
        ("amber", Some("amber"), Some("fishing_boats")),
        ("iron", None, None),
        ("antiquity_site", None, None),
    ] {
        let (mut game, _, plot) = inland("Rome");
        let tile = game.map.tiles.get_mut(&plot).unwrap();
        tile.resource = Some(Name::new(resource));
        tile.continent = Some(0);
        the_sea_comes(&mut game, plot);
        let tile = &game.map.tiles[&plot];
        assert_eq!(tile.resource.as_deref(), left, "{resource}");
        assert_eq!(tile.continent, Some(0));
        for tech in game.rules.techs.keys().copied().collect::<Vec<_>>() {
            game.players[0].techs.insert(tech);
        }
        game.board_written();
        let offered = game.valid_improvements(0, plot);
        for boat in ["offshore_oil_rig", "fishing_boats"] {
            let offers = offered.iter().any(|name| *name == boat);
            assert_eq!(offers, work == Some(boat), "{resource}: {boat}");
        }
    }
}

/// `civvis-t12-20261212T150935Z`: the river by the city at (72, 35) ran past land
/// that drowned on turn 175. Its Housing from water went from 5 to 3 that turn.
#[cfg(any())]
fn the_river_goes_under_with_the_land_it_ran_past() {
    let (mut game, city, plot) = inland("Rome");
    let center = game.cities[&city].pos;
    let further = (game.nbrs(center).into_iter())
        .find(|at| game.wdist(*at, plot) > 1)
        .unwrap();
    let before = housing(&mut game, city);
    assert!(game.map.set_river_edge(center, plot, true));
    assert_eq!(housing(&mut game, city), before + 3.0);
    let mut two = game.clone();
    assert!(two.map.set_river_edge(center, further, true));
    // A Commercial Hub on the other bank had 2 Gold of the river.
    let bank = (game.nbrs(plot).into_iter())
        .find(|at| *at != center && game.wdist(*at, center) == 1)
        .unwrap();
    assert!(game.map.set_river_edge(bank, plot, true));
    let hub = |game: &Game| {
        game.district_base_adjacency(crate::name!("commercial_hub"), bank)
            .gold
    };
    let with_river = hub(&game);

    the_sea_comes(&mut game, plot);
    assert_eq!(hub(&game), with_river - 2.0);
    assert!(!game.map.tiles[&plot].has_river() && !game.map.tiles[&center].has_river());
    assert_eq!(housing(&mut game, city), before + 1.0);
    // Another stretch of river by the city is still there.
    the_sea_comes(&mut two, plot);
    assert!(two.map.has_river_edge(center, further));
    assert_eq!(housing(&mut two, city), before + 3.0);
}
