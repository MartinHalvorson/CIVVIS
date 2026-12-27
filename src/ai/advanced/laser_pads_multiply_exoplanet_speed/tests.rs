use super::*;
use crate::ai::Controller;

fn setup_two_city_space_race() -> (Game, u32, u32, StrategicPlan) {
    let mut g = Game::new_with_seed(910_303, 2, 24, 16);
    g.players[0].techs.insert(crate::name!("rocketry"));
    g.players[0]
        .science_projects
        .insert("launch_earth_satellite".to_string());
    let cap = g.player_city_ids(0)[0];
    let cap_pos = g.cities[&cap].pos;
    // Place a standing Spaceport in the capital.
    let pad_pos = g
        .nbrs(cap_pos)
        .into_iter()
        .find(|p| g.map.get(*p).is_some_and(|t| !t.is_water() && !t.mountain))
        .unwrap();
    g.cities
        .get_mut(&cap)
        .unwrap()
        .districts
        .insert(crate::name!("spaceport"), pad_pos);
    // Found a second strong city with clear tiles and high production.
    let second_pos = (0..g.map.width)
        .flat_map(|x| (0..g.map.height).map(move |y| (x, y)))
        .find(|&p| {
            g.wdist(p, cap_pos) >= 5
                && g.map.get(p).is_some_and(|t| !t.is_water() && !t.mountain)
                && g.city_at(p).is_none()
        })
        .unwrap();
    let second = g.found_city_for(0, second_pos, Some("Forge".to_string()));
    g.cities.get_mut(&second).unwrap().pop = 12;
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
    off.victory_target = Some(VictoryTarget::Science);
    assert_eq!(off.laser_pad_spaceport_bonus(&g, 0, second, 1, false), 0.0);

    let mut frozen = AdvancedAi::legacy();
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
