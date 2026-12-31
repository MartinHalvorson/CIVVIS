//! A Terrestrial Laser Station draws `TERRESTRIAL_LASER_POWER` from its own
//! city and pushes the Exoplanet Expedition only while that city is fully
//! powered. A Lagrange station pushes it wherever it stands. See
//! `Game::modeled_exoplanet_speed`.

use super::*;

/// One city with a Spaceport, every technology, and an Exoplanet Expedition
/// already in flight.
fn launched() -> (Game, u32) {
    let mut game = Game::new_full(1, 30, 20, 880_144, 120, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.found_city_for(0, game.units[&settler].pos, None);
    game.players[0].techs = game.rules.techs.keys().cloned().collect();
    let city = game.player_city_ids(0)[0];
    for position in game.cities[&city].owned_tiles.clone() {
        let tile = game.map.tiles.get_mut(&position).unwrap();
        tile.resource = None;
        tile.improvement = None;
        tile.pillaged = false;
    }
    install_test_district(&mut game, city, "spaceport");
    game.players[0]
        .science_projects
        .insert("exoplanet_expedition".to_string());
    (game, city)
}

fn station(project: &str) -> Item {
    Item::Project {
        project: Name::new(project),
    }
}

/// A Nuclear Power Plant with Uranium for it: 16 Power, enough for three
/// stations.
fn power_the_city(game: &mut Game, city: u32) {
    install_test_district(game, city, "industrial_zone");
    game.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("nuclear_power_plant"));
    game.players[0]
        .strategic_resources
        .insert(crate::name!("uranium"), 20.0);
    game.process_power(0);
}

#[test]
fn a_station_draws_five_power_from_its_own_city() {
    let (mut game, city) = launched();
    let before = game.city_power_demand(&game.cities[&city]);
    assert!(game.complete_item(0, city, &station("terrestrial_laser_station")));
    assert_eq!(
        game.city_power_demand(&game.cities[&city]),
        before + TERRESTRIAL_LASER_POWER
    );
    assert!(game.complete_item(0, city, &station("terrestrial_laser_station")));
    assert_eq!(
        game.city_power_demand(&game.cities[&city]),
        before + 2.0 * TERRESTRIAL_LASER_POWER
    );
    assert_eq!(game.terrestrial_laser_stations_in(&game.cities[&city]), 2);
}

#[test]
fn a_station_in_a_dark_city_does_not_push_the_ship() {
    let (mut game, city) = launched();
    assert_eq!(game.exoplanet_speed(0), 1.0);
    assert!(game.complete_item(0, city, &station("terrestrial_laser_station")));
    game.process_power(0);
    assert!(!game.city_is_powered_uncached(&game.cities[&city]));
    assert_eq!(
        game.exoplanet_speed(0),
        1.0,
        "live Deity: seven unpowered stations, one light year a turn"
    );
}

#[test]
fn a_station_in_a_powered_city_adds_a_light_year() {
    let (mut game, city) = launched();
    power_the_city(&mut game, city);
    assert!(game.complete_item(0, city, &station("terrestrial_laser_station")));
    game.process_power(0);
    assert!(game.city_is_powered_uncached(&game.cities[&city]));
    assert_eq!(game.exoplanet_speed(0), 2.0);
    assert!(game.complete_item(0, city, &station("terrestrial_laser_station")));
    game.process_power(0);
    assert_eq!(game.exoplanet_speed(0), 3.0);
}

#[test]
fn a_lagrange_station_pushes_the_ship_without_power() {
    let (mut game, city) = launched();
    let before = game.city_power_demand(&game.cities[&city]);
    assert!(game.complete_item(0, city, &station("lagrange_laser_station")));
    game.process_power(0);
    assert_eq!(game.exoplanet_speed(0), 2.0);
    assert_eq!(game.city_power_demand(&game.cities[&city]), before);
}

/// Live rhai5-ffa-20261227T061532Z: Chengdu launched at turn 243 and fell at
/// 248. The ship stood still from 249, and a station elsewhere then read 1 light
/// year a turn, not 2.
#[test]
fn the_ship_stops_when_the_city_it_left_from_falls() {
    let mut game = Game::new_full(2, 40, 24, 880_145, 120, 0, false);
    for player in 0..2 {
        let settler = game
            .player_unit_ids(player)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.found_city_for(player, game.units[&settler].pos, None);
    }
    game.players[0].techs = game.rules.techs.keys().cloned().collect();
    let pad = game.player_city_ids(0)[0];
    install_test_district(&mut game, pad, "spaceport");
    for done in [
        "launch_earth_satellite",
        "launch_moon_landing",
        "launch_mars_colony",
    ] {
        game.players[0].science_projects.insert(done.to_string());
    }
    assert!(game.complete_item(0, pad, &station("exoplanet_expedition")));
    assert_eq!(game.exoplanet_speed(0), 1.0);
    assert!(game.complete_item(0, pad, &station("lagrange_laser_station")));
    assert_eq!(game.exoplanet_speed(0), 2.0);

    game.transfer_city(pad, 1, true);
    assert_eq!(
        game.exoplanet_speed(0),
        0.0,
        "the light years of the launch and of the station went with their city"
    );
    assert_eq!(
        game.exoplanet_speed(1),
        0.0,
        "and its captor never launched"
    );
    // A city that changes hands is a new one to the game, so nothing comes back with it.
    game.transfer_city(pad, 0, true);
    assert_eq!(game.exoplanet_speed(0), 0.0);
    assert!(game.complete_item(0, pad, &station("lagrange_laser_station")));
    assert_eq!(game.exoplanet_speed(0), 1.0);
}

/// Pillage the Spaceport of `city`, or repair it.
fn pillage_the_pad(game: &mut Game, city: u32, pillaged: bool) {
    let pad = game.cities[&city]
        .districts
        .0
        .iter()
        .find(|(district, _)| **district == crate::name!("spaceport"))
        .map(|(_, positions)| positions[0])
        .unwrap();
    game.map.tiles.get_mut(&pad).unwrap().pillaged = pillaged;
}

/// Live rhai5-ffa-20261231T135110Z, under BBG: Scotland's Spaceport was pillaged on turn
/// 157 and Rome's on 163, in cities they still held, and both ships stood still from there.
#[test]
fn a_pillaged_spaceport_stops_the_ship_under_bbg_and_a_repair_starts_it_again() {
    for (base, stopped) in [
        (crate::setup::BaseRuleset::Bbg, 0.0),
        (crate::setup::BaseRuleset::Civ6, 3.0),
    ] {
        let (mut game, city) = launched();
        game.base_ruleset = base;
        game.players[0].science_projects.clear();
        for done in [
            "launch_earth_satellite",
            "launch_moon_landing",
            "launch_mars_colony",
        ] {
            game.players[0].science_projects.insert(done.to_string());
        }
        power_the_city(&mut game, city);
        for project in [
            "exoplanet_expedition",
            "lagrange_laser_station",
            "terrestrial_laser_station",
        ] {
            assert!(game.complete_item(0, city, &station(project)));
        }
        game.process_power(0);
        assert_eq!(game.exoplanet_speed(0), 3.0, "{base:?}");
        pillage_the_pad(&mut game, city, true);
        assert_eq!(game.exoplanet_speed(0), stopped, "{base:?}");
        pillage_the_pad(&mut game, city, false);
        assert_eq!(game.exoplanet_speed(0), 3.0, "{base:?}");
    }
}

/// The signal the Science endgame reads to run Industrial Zone Logistics in a
/// dark pad. Native boards compute it as the host reports it on a live board.
#[test]
fn a_dark_pad_reports_its_shortfall_and_a_powered_one_does_not() {
    let (mut game, city) = launched();
    assert!(
        !game.laser_power_shortfall(city),
        "no station, nothing to power"
    );
    assert!(game.complete_item(0, city, &station("terrestrial_laser_station")));
    game.process_power(0);
    assert!(game.laser_power_shortfall(city));
    power_the_city(&mut game, city);
    assert!(!game.laser_power_shortfall(city));
}

/// Industrial Zone Logistics powers the city while it runs, so the station
/// pushes the ship, and the shortfall still stands, as the host reports it
/// "outside an active project". Otherwise the project would be dropped the
/// turn after it started.
#[test]
fn logistics_powers_the_station_without_hiding_the_shortfall() {
    let (mut game, city) = launched();
    install_test_district(&mut game, city, "industrial_zone");
    assert!(game.complete_item(0, city, &station("terrestrial_laser_station")));
    game.cities
        .get_mut(&city)
        .unwrap()
        .queue
        .insert(0, station("industrial_zone_logistics"));
    game.process_power(0);
    assert_eq!(game.exoplanet_speed(0), 2.0);
    assert!(game.laser_power_shortfall(city));
}
