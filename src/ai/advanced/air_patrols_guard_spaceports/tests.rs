use super::*;

fn spaceport_air_board() -> (Game, u32, u32) {
    let mut g = Game::new_full(2, 24, 16, 9011, 200, 0, false);
    g.players[0].civ = "Rome".into();
    g.players[1].civ = "Greece".into();
    let cap = g.found_city_for(0, (3, 3), Some("Rome".into()));
    let pad_city = g.found_city_for(0, (9, 3), Some("Ostia".into()));
    g.cities
        .get_mut(&pad_city)
        .unwrap()
        .districts
        .insert(crate::name!("spaceport"), (10, 3));
    g.map.tiles.get_mut(&(10, 3)).unwrap().district = Some(crate::name!("spaceport"));
    g.cities.get_mut(&pad_city).unwrap().queue = vec![Item::Project {
        project: crate::name!("launch_earth_satellite"),
    }];
    (g, cap, pad_city)
}

#[test]
fn off_by_default_returns_zero() {
    let (g, _cap, pad_city) = spaceport_air_board();
    let ai = AdvancedAi::new();
    assert_eq!(
        ai.air_patrol_spaceport_city_bonus(&g, 0, &g.cities[&pad_city]),
        0.0
    );
}

#[test]
fn spaceport_launching_city_outranks_ordinary_capital_for_air_patrol() {
    let (g, cap, pad_city) = spaceport_air_board();
    let mut ai = AdvancedAi::new();
    ai.enable_air_patrols_guard_spaceports();
    let pad_score = ai.air_patrol_spaceport_city_bonus(&g, 0, &g.cities[&pad_city]);
    let cap_score = ai.air_patrol_spaceport_city_bonus(&g, 0, &g.cities[&cap]);
    assert!(
        pad_score > cap_score + 150.0,
        "Launching Spaceport ({pad_score:.1}) should strongly outrank non-Spaceport capital ({cap_score:.1})"
    );
}

#[test]
fn enemy_bomber_at_war_raises_spaceport_patrol_urgency() {
    let (mut g, _cap, pad_city) = spaceport_air_board();
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    let fighter = g.spawn_test_unit("fighter", 0, (9, 3));
    let _bomber = g.spawn_test_unit("bomber", 1, (14, 3));
    let legal = vec![Action::AirPatrol {
        unit: fighter,
        to: g.cities[&pad_city].pos,
    }];
    let mut ai = AdvancedAi::new();
    ai.enable_air_patrols_guard_spaceports();
    let threat = ai.air_patrol_spaceport_threat_bonus(&g, 0, fighter, &legal);
    assert!(
        threat >= 140.0,
        "Expected >= 140.0 patrol threat bonus against wartime Bomber, got {threat:.1}"
    );
}
