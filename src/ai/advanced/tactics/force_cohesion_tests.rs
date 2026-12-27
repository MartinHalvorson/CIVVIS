//! Unit tests for theater-aware force cohesion and relief-column reinforcement.

use super::*;

fn flat_war_board() -> (Game, u32, Pos) {
    let mut g = Game::new_full(2, 32, 20, 81_234, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.at_war.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.owner_city = None;
    }
    g.found_city_for(0, (3, 10), None);
    g.found_city_for(1, (16, 10), None);
    g.at_war.insert((0, 1));
    let target_city = g.player_city_ids(1)[0];
    let target_pos = g.cities[&target_city].pos;
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    (g, target_city, target_pos)
}

#[test]
fn encircling_cliques_share_theater_strength_and_advance_instead_of_holding() {
    let (mut g, target_city, target_pos) = flat_war_board();
    // Give the target city meaningful defense so a single 2-unit clique reads
    // below LOCAL_SUPERIORITY_FLOOR, while two cliques on opposite sides of the
    // city (distance 8 > command_radius 6) together clearly outmatch it.
    g.players[1]
        .counters
        .insert("strongest_unit_built".to_string(), 65);
    g.cities.get_mut(&target_city).unwrap().wall_hp = 100;
    g.cities
        .get_mut(&target_city)
        .unwrap()
        .buildings
        .push(crate::name!("walls"));
    g.spawn_test_unit("knight", 1, target_pos);
    g.spawn_test_unit("knight", 1, (target_pos.0 - 1, target_pos.1));
    g.spawn_test_unit("knight", 1, (target_pos.0, target_pos.1 - 1));
    // Civilian spotter reveals the enemy city and garrison (sight=2) without
    // joining any military force group or contributing combat strength.
    g.spawn_test_unit("builder", 0, (target_pos.0, target_pos.1 - 2));

    let west_a = g.spawn_test_unit("knight", 0, (12, 10));
    let west_b = g.spawn_test_unit("knight", 0, (12, 9));
    let east_a = g.spawn_test_unit("knight", 0, (20, 10));
    let east_b = g.spawn_test_unit("knight", 0, (20, 11));
    assert!(g.wdist((12, 10), (20, 10)) > 6);
    assert!(g.sees(&g.player_vision_frame(0), target_pos));

    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(target_city),
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
    };

    // Frozen/legacy chair preserves single-clique ratio behavior.
    let mut legacy = AdvancedAi::targeting(VictoryTarget::Domination);
    legacy.rival_rules_frozen = true;
    legacy.rebuild_force_groups(&g, 0, &plan);
    assert_eq!(legacy.force_groups.len(), 2);
    assert!(
        legacy
            .force_groups
            .iter()
            .all(|fg| fg.posture == ForcePosture::Hold),
        "each isolated 2-knight clique holds on its own: {:?}",
        legacy
            .force_groups
            .iter()
            .map(|fg| (fg.posture, fg.local_strength_ratio))
            .collect::<Vec<_>>()
    );

    // Planning chair sees all four knights operating in the same theater.
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.rebuild_force_groups(&g, 0, &plan);
    assert_eq!(ai.force_groups.len(), 2);
    for uid in [west_a, west_b, east_a, east_b] {
        let fg = ai
            .force_groups
            .iter()
            .find(|group| group.units.contains(&uid))
            .unwrap();
        assert!(
            fg.local_strength_ratio >= LOCAL_SUPERIORITY_FLOOR,
            "encircling clique should read combined theater strength, got {:.2}",
            fg.local_strength_ratio
        );
        assert_ne!(
            fg.posture,
            ForcePosture::Hold,
            "encircling clique should not freeze in Hold when theater outmatches enemy"
        );
    }
}

#[test]
fn backline_relief_reinforcement_advances_to_save_threatened_city() {
    let (mut g, _, _) = flat_war_board();
    let home = g.player_city_ids(0)[0];
    let home_pos = g.cities[&home].pos;
    // Strong enemy siege right outside our home city.
    g.spawn_test_unit("knight", 1, (home_pos.0 + 1, home_pos.1));
    g.spawn_test_unit("knight", 1, (home_pos.0 + 2, home_pos.1));
    g.spawn_test_unit("crossbowman", 1, (home_pos.0 + 2, home_pos.1 + 1));

    // A freshly trained backline knight stands 9 tiles away (> THREAT_RELIEF_RADIUS).
    let relief = g.spawn_test_unit("knight", 0, (home_pos.0 + 9, home_pos.1));
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: Some(home),
        desired_cities: 4,
        assessed_turn: g.turn,
    };

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_relief_column_marches();
    ai.rebuild_force_groups(&g, 0, &plan);
    let fg = ai
        .force_groups
        .iter()
        .find(|group| group.units.contains(&relief))
        .unwrap();
    assert_eq!(
        fg.posture,
        ForcePosture::Advance,
        "healthy backline reinforcement must march to relieve a standing threatened city"
    );
}

#[test]
fn non_conquest_lane_at_war_reinforces_active_target_city() {
    let (mut g, target_city, target_pos) = flat_war_board();
    let soldier = g.spawn_test_unit("knight", 0, (4, 10));
    let plan = StrategicPlan {
        strategy: GrandStrategy::Culture,
        target_player: Some(1),
        target_city: Some(target_city),
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
    };
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.enable_war_reinforcement();
    let before = g.wdist(g.units[&soldier].pos, target_pos);
    assert_eq!(
        ai.wartime_reinforcement_step(&mut g, 0, soldier, &plan, None, &[1]),
        Some(true)
    );
    assert!(g.wdist(g.units[&soldier].pos, target_pos) < before);
}
