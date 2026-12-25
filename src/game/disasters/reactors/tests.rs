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

#[cfg(any())]
fn each_severity_waits_for_its_reactor_age() {
    let (mut game, city, _) = plant(774_502);
    let each = 1.0 / f64::from(game.max_turns);
    for (speed, ages) in [
        (GameSpeed::Standard, [10, 20, 30]),
        (GameSpeed::Online, [5, 10, 15]),
    ] {
        game.game_speed = speed;
        for (open, age) in ages.into_iter().enumerate() {
            for (age, open) in [(age - 1, open), (age, open + 1)] {
                game.cities.get_mut(&city).unwrap().reactor_age = age;
                let chances = game.reactor_accident_chances(age);
                assert_eq!(chances.iter().filter(|chance| **chance > 0.0).count(), open);
                let expected = 1.0 - (1.0 - each).powi(open as i32);
                assert!((game.reactor_accident_risk(city) - expected).abs() < 1e-12);
            }
        }
    }
}

#[cfg(any())]
fn only_a_meltdown_destroys_the_plant_and_can_kill_a_citizen() {
    let plant_name = crate::name!("nuclear_power_plant");
    let mut lost = 0;
    for seed in 0..40 {
        for severity in 1..=3u8 {
            let (mut game, city, _) = plant(774_503);
            game.turn = 100 + seed;
            game.resolve_reactor_accident(city, severity);
            let held = &game.cities[&city];
            assert_eq!(held.buildings.contains(&plant_name), severity < 3);
            assert!(held.buildings.contains(&crate::name!("monument")));
            match severity {
                1 => assert_eq!(held.pop, 6),
                2 => {
                    assert_eq!(held.pop, 6);
                    assert!(held.pillaged_buildings.contains(&plant_name));
                }
                _ => {
                    assert!(!held.buildings.contains(&crate::name!("workshop")));
                    assert!(!held.pillaged_buildings.contains(&plant_name));
                    lost += 6 - held.pop;
                }
            }
        }
    }
    assert!((24..=39).contains(&lost), "80% of 40 meltdowns: {lost}");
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
