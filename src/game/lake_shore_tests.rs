//! What a lake and an icebound shore count for. The shipped game knows three
//! tests: a plot beside coast water (`REQUIREMENT_PLOT_ADJACENT_TO_COAST`), which
//! a lake tile and a tile under Sea Ice are; coastal land, which asks for sea a
//! ship can enter; and a port, which asks for any water a ship can enter.
use super::*;

/// A capital whose surroundings are dry grassland, and one tile beside it.
fn dry_capital() -> (Game, u32, Pos) {
    let mut game = Game::new_full(1, 24, 16, 4_131, 300, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    let city = game.found_city_for(0, game.units[&settler].pos, None);
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.river_edges = [false; 6];
        tile.riverside = false;
    }
    let shore = game.nbrs(game.cities[&city].pos)[0];
    (game, city, shore)
}

/// Put `water` on `at`: a terrain, or "ice" for coast under Sea Ice, or "dead_sea".
fn flood(game: &mut Game, at: Pos, water: &str) {
    let (terrain, feature) = match water {
        "ice" => ("coast", Some(crate::name!("ice"))),
        "dead_sea" => ("lake", Some(crate::name!("dead_sea"))),
        terrain => (terrain, None),
    };
    let tile = game.map.tiles.get_mut(&at).unwrap();
    tile.terrain = Name::new(terrain);
    tile.feature = feature;
}

#[cfg(any())]
fn a_city_drinks_from_the_sea_only_where_a_ship_could_lie() {
    // `housing_from_water` of the logged games: 2 beside nothing but Ice, 3 by the
    // open sea, 5 by a lake, and 3 by the Dead Sea.
    for (water, housing) in [
        ("grassland", 2.0),
        ("ice", 2.0),
        ("coast", 3.0),
        ("ocean", 3.0),
        ("lake", 5.0),
        ("dead_sea", 3.0),
    ] {
        let (mut game, city, shore) = dry_capital();
        flood(&mut game, shore, water);
        let (fresh, coastal) = game.city_water(&game.cities[&city]);
        let floor = Game::city_housing_floor(fresh, coastal, false);
        assert_eq!(floor, housing, "{water}");
    }
}

#[cfg(any())]
fn a_city_locked_in_ice_launches_no_ship_without_a_harbor() {
    for (water, launches) in [
        ("grassland", false),
        ("ice", false),
        ("lake", true),
        ("coast", true),
    ] {
        let (mut game, city, shore) = dry_capital();
        game.players[0].techs.insert(crate::name!("sailing"));
        flood(&mut game, shore, water);
        let galley = crate::name!("galley");
        let there = &game.cities[&city];
        assert_eq!(game.city_launches_ships(there), launches, "{water}");
        assert_eq!(game.has_training_place(there, galley), launches, "{water}");
        assert_eq!(
            game.cities_to_muster_in(0, "admiral").contains(&city),
            launches,
            "{water}"
        );
        install_test_district(&mut game, city, "harbor");
        assert!(game.city_launches_ships(&game.cities[&city]), "{water}");
    }
}

#[cfg(any())]
fn a_seaside_resort_wants_the_sea_or_a_wonder_that_is_a_lake() {
    for (water, fits) in [
        ("grassland", false),
        ("lake", false),
        ("ice", false),
        ("coast", true),
        ("dead_sea", true),
    ] {
        let (mut game, city, resort) = dry_capital();
        game.players[0].techs.insert(crate::name!("radio"));
        let center = game.cities[&city].pos;
        let around: Vec<Pos> = (game.nbrs(resort).into_iter())
            .filter(|&at| at != center)
            .collect();
        // Breathtaking ground: Mountains on every side but one.
        for &at in &around {
            flood(&mut game, at, "mountain");
        }
        flood(&mut game, around[0], water);
        assert!(game.tile_appeal(resort) >= 4, "{water}");
        let offered = game
            .valid_improvements(0, resort)
            .contains(&crate::name!("seaside_resort"));
        assert_eq!(offered, fits, "{water}");
    }
}

#[cfg(any())]
fn kilwa_kisiwani_wants_the_sea_or_a_wonder_that_is_a_lake() {
    for (water, fits) in [
        ("lake", false),
        ("ice", false),
        ("coast", true),
        ("dead_sea", true),
    ] {
        let (mut game, city, site) = dry_capital();
        let center = game.cities[&city].pos;
        let beside = (game.nbrs(site).into_iter()).find(|&at| at != center);
        flood(&mut game, beside.unwrap(), water);
        game.players[0].techs.insert(crate::name!("machinery"));
        let sites = game.wonder_sites(city, "kilwa_kisiwani");
        assert_eq!(sites.contains(&site), fits, "{water}");
        // The production menu finds its sites by a scan of its own.
        let kilwa = crate::name!("kilwa_kisiwani");
        let offered = (game.producible_items(0, city).iter())
            .any(|item| matches!(item, Item::Wonder { wonder, .. } if *wonder == kilwa));
        assert_eq!(offered, fits, "{water}");
    }
}

#[cfg(any())]
fn a_shore_under_ice_is_no_coast_to_fight_on() {
    for (water, coast) in [("lake", false), ("ice", false), ("coast", true)] {
        let (mut game, _, land) = dry_capital();
        let beside = game.nbrs(land)[0];
        flood(&mut game, beside, water);
        let on_it = game.on_the_coast(land, &game.map.tiles[&land]);
        assert_eq!(on_it, coast, "{water}");
    }
}

#[cfg(any())]
fn a_lighthouse_houses_three_by_any_water() {
    for (water, more) in [
        ("grassland", 1.0),
        ("coast", 3.0),
        ("lake", 3.0),
        ("ice", 3.0),
    ] {
        let (mut game, city, shore) = dry_capital();
        install_test_district(&mut game, city, "harbor");
        flood(&mut game, shore, water);
        let before = game.city_housing(&game.cities[&city]);
        let there = game.cities.get_mut(&city).unwrap();
        there.buildings.push(crate::name!("lighthouse"));
        let after = game.city_housing(&game.cities[&city]);
        assert_eq!(after - before, more, "{water}");
    }
}

#[cfg(any())]
fn sailing_wants_a_city_on_the_sea() {
    let eureka = Rules::embedded().techs["sailing"].boost.clone().unwrap();
    for (water, met) in [
        ("grassland", false),
        ("lake", false),
        ("ice", false),
        ("coast", true),
        ("dead_sea", true),
    ] {
        let (mut game, _, shore) = dry_capital();
        flood(&mut game, shore, water);
        assert_eq!(game.boost_met(0, &eureka), met, "{water}");
    }
}

#[cfg(any())]
fn an_aquatics_center_counts_a_wonder_by_a_lake() {
    let made = |water: &str| {
        let (mut game, city, _) = dry_capital();
        install_test_district(&mut game, city, "water_park");
        let site = game.map.tiles.keys().copied().last().unwrap();
        let beside = game.nbrs(site)[0];
        flood(&mut game, beside, water);
        let there = game.cities.get_mut(&city).unwrap();
        there.wonders.insert(crate::name!("oracle"), site);
        there.buildings.push(crate::name!("aquatics_center"));
        game.tourism_per_turn(0)
    };
    assert_eq!(made("lake"), made("coast"));
    assert_eq!(made("lake") - made("grassland"), 2.0);
}

/// The game counts a city as it is founded and leaves out one that comes from
/// another player (`58440` in the installed library).
#[cfg(any())]
fn a_captured_harbor_town_teaches_no_sailing() {
    let eureka = Rules::embedded().techs["sailing"].boost.clone().unwrap();
    let (mut game, city, shore) = dry_capital();
    flood(&mut game, shore, "coast");
    assert!(game.boost_met(0, &eureka));
    game.cities.get_mut(&city).unwrap().original_owner = 1;
    assert!(!game.boost_met(0, &eureka));
}
