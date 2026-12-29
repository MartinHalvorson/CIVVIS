//! The generic governor and the empire-wide launch plan must agree.

use super::*;

#[cfg(any())]
fn admission_follows_the_full_selection_as_slots_fill() {
    let mut game = Game::new_full(1, 36, 18, 71_009, 250, 0, false);
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
    }
    game.current = 0;
    let cities = [4, 12, 20, 28].map(|x| game.found_city_for(0, (x, 6), None));
    for (index, &city) in cities.iter().enumerate() {
        std::sync::Arc::make_mut(&mut game.observed_city_yield_adjustments).insert(
            city,
            crate::rules::Yields {
                production: index as f64 * 100.0,
                ..Default::default()
            },
        );
    }
    let [slow, middle, quick, fastest] = cities;
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    let check = |g: &Game, expected: &[u32]| {
        let all = ai.science_spaceport_retained_cities(g, 0);
        assert_eq!(all, expected.iter().copied().collect());
        for city in cities {
            assert_eq!(
                ai.science_spaceport_city_is_admitted(g, 0, city),
                all.contains(&city)
            );
        }
        assert!(!ai.science_spaceport_city_is_admitted(g, 0, u32::MAX));
    };
    check(&game, &[]);
    game.players[0].techs.insert(crate::name!("rocketry"));
    check(&game, &[fastest]);
    game.players[0]
        .science_projects
        .insert("launch_earth_satellite".into());
    game.players[0]
        .science_projects
        .insert("launch_moon_landing".into());
    check(&game, &[quick, fastest]);
    // Even the slowest city has priority once its pad has been queued.
    for (city, expected) in [
        (slow, [slow, fastest]),
        (middle, [slow, middle]),
        (quick, [middle, quick]),
    ] {
        let district = crate::name!("spaceport");
        let pos = game.district_sites(city, district)[0];
        game.cities.get_mut(&city).unwrap().queue = vec![Item::District { district, pos }];
        game.board_written();
        check(&game, &expected);
    }
    // A completed pad uses a slot but is never offered another one.
    crate::game::install_test_district(&mut game, fastest, "spaceport");
    check(&game, &[quick]);
    crate::game::install_test_district(&mut game, quick, "spaceport");
    check(&game, &[]);
}

#[cfg(any())]
fn tied_production_prefers_the_smaller_city_id_within_a_group() {
    let site = |city, committed| LaunchSite {
        city,
        committed,
        production: 12.0,
    };
    assert!(site(3, false).rank(&site(4, false)).is_lt());
    assert!(site(4, true).rank(&site(3, false)).is_lt());
    assert!(site(4, true).rank(&site(3, true)).is_gt());
}
