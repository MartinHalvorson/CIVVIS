//! The shipped rows of the three nuclear accidents.

use super::*;

/// A one-city civilization with a Nuclear Power Plant beside its center.
fn plant(seed: u64) -> (Game, u32, Pos) {
    let mut game = Game::new_full(1, 24, 16, seed, 250, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    let city = game.found_city_for(0, game.units[&settler].pos, None);
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(uid);
    }
    let center = game.cities[&city].pos;
    let zone = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .find(|position| *position != center && !game.rules.is_water(&game.map.tiles[position]))
        .unwrap();
    let tile = game.map.tiles.get_mut(&zone).unwrap();
    tile.district = Some(crate::name!("industrial_zone"));
    tile.improvement = None;
    tile.pillaged = false;
    let held = game.cities.get_mut(&city).unwrap();
    held.districts.insert(crate::name!("industrial_zone"), zone);
    held.buildings = vec![
        crate::name!("monument"),
        crate::name!("workshop"),
        crate::name!("nuclear_power_plant"),
    ];
    held.pop = 6;
    (game, city, zone)
}

#[cfg(any())]
fn fallout_lasts_two_ten_and_twenty_turns() {
    for (severity, turns) in [(1, 2), (2, 10), (3, 20)] {
        let (mut game, city, zone) = plant(774_501);
        game.turn = 100;
        game.resolve_reactor_accident(city, severity);
        assert_eq!(game.map.tiles[&zone].fallout_until, 100 + turns);
        game.turn = 100 + turns - 1;
        assert!(game.fallout_at(zone));
        game.turn += 1;
        assert!(!game.fallout_at(zone), "severity {severity} is over");
    }
}

/// A plant's slices of the wheel, in occurrences a game: its age less the
/// severity's `MinTurnAtRisk`, in tenths.
#[cfg(any())]
fn each_severity_grows_with_the_reactors_age_past_its_own_threshold() {
    let (mut game, city, _) = plant(774_502);
    game.disaster_intensity = 2;
    for (speed, age, tenths) in [
        (GameSpeed::Standard, 10, [0.0, 0.0, 0.0]),
        (GameSpeed::Standard, 11, [1.0, 0.0, 0.0]),
        (GameSpeed::Standard, 45, [35.0, 25.0, 15.0]),
        (GameSpeed::Online, 5, [0.0, 0.0, 0.0]),
        (GameSpeed::Online, 45, [40.0, 35.0, 30.0]),
    ] {
        game.game_speed = speed;
        game.cities.get_mut(&city).unwrap().reactor_age = age;
        let slices = game.reactor_accidents_per_game(&game.cities[&city]);
        assert_eq!(slices.map(|per_game| (per_game * 10.0).round()), tenths);
        let rim = game.wheel_rim(&game.disaster_wheel());
        assert!(rim >= f64::from(game.max_turns));
        let expected = tenths.iter().sum::<f64>() / 10.0 / rim;
        assert!((game.reactor_accident_risk(city) - expected).abs() < 1e-12);
    }
    // The lowest setting counts twice as many, less the same threshold.
    game.disaster_intensity = 0;
    let slices = game.reactor_accidents_per_game(&game.cities[&city]);
    assert_eq!(
        slices.map(|per_game| (per_game * 10.0).round()),
        [85.0, 80.0, 75.0]
    );
}

#[cfg(any())]
fn a_pillaged_plant_ages_and_has_no_accidents() {
    let (mut game, city, _) = plant(774_505);
    let plant_name = crate::name!("nuclear_power_plant");
    let held = game.cities.get_mut(&city).unwrap();
    held.reactor_age = 60;
    held.pillaged_buildings.insert(plant_name);
    assert_eq!(game.reactor_accident_risk(city), 0.0);
    assert!(game.reactor_slices().is_empty());
    game.age_reactors();
    assert_eq!(game.cities[&city].reactor_age, 61);
    // Recommissioning makes it new, and mends it.
    game.recommission_reactor(city);
    let held = &game.cities[&city];
    assert_eq!(held.reactor_age, 0);
    assert!(!held.pillaged_buildings.contains(&plant_name));
}

/// The plant always goes, nothing is destroyed, and no other tile is touched.
#[cfg(any())]
fn an_accident_pillages_the_plant_and_stays_on_its_tile() {
    let plant_name = crate::name!("nuclear_power_plant");
    let workshop = crate::name!("workshop");
    let (mut lost, mut leaks) = (0, 0);
    for seed in 0..40 {
        for severity in 1..=3u8 {
            let (mut game, city, zone) = plant(774_503);
            game.turn = 100 + seed;
            game.resolve_reactor_accident(city, severity);
            let held = &game.cities[&city];
            assert_eq!(held.buildings.len(), 3, "nothing is destroyed");
            assert!(held.pillaged_buildings.contains(&plant_name));
            assert!(!held.pillaged_buildings.contains(&crate::name!("monument")));
            assert_eq!(held.hp, 200, "the City Center is another tile");
            for (position, tile) in game.map.tiles.iter() {
                assert_eq!(tile.fallout_until > 0, *position == zone);
            }
            let district = game.map.tiles[&zone].pillaged;
            match severity {
                1 => assert!(!district && held.pop == 6),
                2 => {
                    // One building beside the plant goes for certain.
                    assert!(held.pillaged_buildings.contains(&workshop));
                    assert_eq!(held.pop, 6);
                    leaks += i32::from(district);
                }
                _ => {
                    assert!(district && held.pillaged_buildings.contains(&workshop));
                    lost += 6 - held.pop;
                }
            }
        }
    }
    assert!((24..=39).contains(&lost), "80% of 40 meltdowns: {lost}");
    assert!((10..=30).contains(&leaks), "half of 40 leaks: {leaks}");
}

#[cfg(any())]
fn the_wheel_brings_the_accidents() {
    let (mut game, city, _) = plant(774_506);
    game.disaster_intensity = 0;
    let mut accidents = 0;
    let mut expected = 0.0;
    for turn in 100..400 {
        game.turn = turn;
        let held = game.cities.get_mut(&city).unwrap();
        held.reactor_age = 99;
        held.pillaged_buildings.clear();
        game.age_reactors();
        expected += game.reactor_accident_risk(city);
        game.cities.get_mut(&city).unwrap().reactor_age = 99;
        game.turn_the_wheel(false);
        let held = &game.cities[&city];
        assert_eq!(held.reactor_age, 100);
        let plant_name = crate::name!("nuclear_power_plant");
        accidents += i32::from(held.pillaged_buildings.contains(&plant_name));
    }
    let off = (f64::from(accidents) - expected).abs();
    assert!(
        accidents > 0 && off < 4.0 * expected.sqrt(),
        "{accidents} of {expected}"
    );
}

#[cfg(any())]
fn a_leak_wounds_and_does_not_kill_a_healthy_soldier() {
    let mut wounded = 0;
    for seed in 0..40 {
        let (mut game, city, zone) = plant(774_504);
        game.turn = 100 + seed;
        let soldier = game.spawn_test_unit("warrior", 0, zone);
        game.resolve_reactor_accident(city, 2);
        let hp = game.units[&soldier].hp;
        assert!(hp == 100 || (50..=80).contains(&hp), "{hp}");
        wounded += i32::from(hp < 100);
    }
    assert!((10..=30).contains(&wounded), "half of 40 leaks: {wounded}");
}
