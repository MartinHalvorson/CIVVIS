use super::*;

fn setup_two_city_space_race() -> (Game, u32, u32, StrategicPlan) {
    let mut g = Game::new_full(2, 24, 16, 910_303, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.cities.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
        tile.owner_city = None;
        tile.district = None;
        tile.improvement = None;
        tile.wonder = None;
    }
    g.players[0].techs.insert(crate::name!("mining"));
    g.players[0].techs.insert(crate::name!("apprenticeship"));
    g.players[0].techs.insert(crate::name!("industrialization"));
    g.players[0].techs.insert(crate::name!("rocketry"));
    g.players[0]
        .science_projects
        .insert("launch_earth_satellite".to_string());
    let cap = g.found_city_for(0, (5, 6), Some("Capital".to_string()));
    let pad_pos = (6, 6);
    g.map.tiles.get_mut(&pad_pos).unwrap().district = Some(crate::name!("spaceport"));
    g.cities
        .get_mut(&cap)
        .unwrap()
        .districts
        .insert(crate::name!("spaceport"), pad_pos);
    g.cities.get_mut(&cap).unwrap().pop = 12;
    g.cities.get_mut(&cap).unwrap().loyalty = 100.0;
    let second = g.found_city_for(0, (12, 6), Some("Forge".to_string()));
    g.cities.get_mut(&second).unwrap().pop = 12;
    g.cities.get_mut(&second).unwrap().loyalty = 100.0;
    let iz_pos = (11, 6);
    g.map.tiles.get_mut(&iz_pos).unwrap().district = Some(crate::name!("industrial_zone"));
    g.cities
        .get_mut(&second)
        .unwrap()
        .districts
        .insert(crate::name!("industrial_zone"), iz_pos);
    g.cities
        .get_mut(&second)
        .unwrap()
        .buildings
        .push(crate::name!("factory"));
    g.cities
        .get_mut(&second)
        .unwrap()
        .buildings
        .push(crate::name!("workshop"));
    // Leave (13, 6) flat grassland for the Spaceport while making the other
    // ring-1 tiles productive Hills + Mines.
    for pos in g.nbrs((12, 6)) {
        if pos == iz_pos || pos == (13, 6) {
            continue;
        }
        if let Some(tile) = g.map.tiles.get_mut(&pos) {
            tile.hills = true;
            tile.improvement = Some(crate::name!("mine"));
        }
    }
    std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        second,
        crate::rules::Yields {
            production: 35.0,
            ..Default::default()
        },
    );
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: g.turn,
    };
    (g, cap, second, plan)
}

#[test]
fn off_by_default_and_frozen_parity() {
    let (g, _, second, _) = setup_two_city_space_race();
    let mut off = AdvancedAi::new();
    off.victory_planning = true;
    off.victory_target = Some(VictoryTarget::Science);
    assert_eq!(off.laser_pad_spaceport_bonus(&g, 0, second, 1, false), 0.0);

    let mut frozen = AdvancedAi::legacy();
    frozen.victory_planning = true;
    frozen.rival_rules_frozen = true;
    frozen.victory_target = Some(VictoryTarget::Science);
    frozen.enable_laser_pads_multiply_exoplanet_speed();
    assert_eq!(
        frozen.laser_pad_spaceport_bonus(&g, 0, second, 1, false),
        0.0
    );
}

#[test]
fn lifts_second_and_third_pad_targets_and_bonus() {
    let (mut g, _, second, _) = setup_two_city_space_race();
    let mut ai = AdvancedAi::new();
    ai.victory_planning = true;
    ai.victory_target = Some(VictoryTarget::Science);
    ai.enable_laser_pads_multiply_exoplanet_speed();
    assert_eq!(ai.laser_pad_desired_count(&g, 0), 2);
    let bonus = ai.laser_pad_spaceport_bonus(&g, 0, second, 1, false);
    assert!(
        bonus >= 1_800.0,
        "expected strong 2nd Spaceport bonus, got {bonus}"
    );
    assert_eq!(ai.laser_pad_spaceport_bonus(&g, 0, second, 1, true), 0.0);

    // Moon Landing opens a 3rd pad when 3 cities exist.
    g.players[0]
        .science_projects
        .insert("launch_moon_landing".to_string());
    assert_eq!(ai.laser_pad_desired_count(&g, 0), 2);
}
