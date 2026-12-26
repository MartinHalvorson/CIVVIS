use super::*;

/// Mirrors `civvis-t12-20261213T125402Z` (Deity Shaka vs Spain t244): our home
/// city at `(12, 10)` faces a 142-strength rival capital at `(24, 10)` behind
/// 400 walls, plus an unwalled secondary town at `(18, 10)`. Rocket Artillery
/// (100 bombard) hits only 5.6 against 142, so land `spec.siege` guns alone
/// cannot breach the capital.
fn late_war_board() -> (Game, u32, u32) {
    let mut g = Game::new_full(2, 48, 24, 952_301, 250, 0, false);
    for unit in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(unit);
    }
    g.clear_mirror_cities();
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
    }
    g.found_city_for(0, (12, 10), None);
    let capital = g.found_city_for(1, (24, 10), None);
    let town = g.found_city_for(1, (18, 10), None);
    for tech in [
        "pottery",
        "mining",
        "writing",
        "steel",
        "flight",
        "advanced_flight",
        "guidance_systems",
        "stealth_technology",
        "robotics",
    ] {
        g.players[0].techs.insert(Name::new(tech));
    }
    g.players[1].techs.insert(crate::name!("steel"));
    let cap_city = g.cities.get_mut(&capital).unwrap();
    for walls in ["walls", "medieval_walls", "renaissance_walls"] {
        cap_city.buildings.push(Name::new(walls));
    }
    let max_wall = g.city_max_wall_hp(&g.cities[&capital]);
    assert_eq!(max_wall, 400);
    g.cities.get_mut(&capital).unwrap().wall_hp = max_wall;
    std::sync::Arc::make_mut(&mut g.observed_city_strength).insert(capital, 142.0);
    g.cities.get_mut(&town).unwrap().wall_hp = 0;

    g.current = 0;
    g.turn = 244;
    g.record_contact(0, 1);
    g.at_war.insert((0, 1));
    g.spawn_test_unit("rocket_artillery", 0, (12, 10));
    g.spawn_test_unit("modern_armor", 0, (13, 10));
    (g, capital, town)
}

#[cfg(any())]
fn off_is_exact_noop_for_particle_beam_gdr_and_bombers() {
    let (mut g, capital, town) = late_war_board();
    g.players[0]
        .techs
        .insert(crate::name!("advanced_power_cells"));
    let robot = g.spawn_test_unit("giant_death_robot", 0, (12, 10));
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_breakers_match_the_walls();
    ai.enable_unbreachable_capital_yields_the_front();

    // Gene off: GDR is ignored; Rocket Artillery (5.6 hit vs 142) reads
    // unbreachable and yields the finishing capital to the unwalled town.
    assert_eq!(
        ai.breaker_city_attack_strength(&g, 0, crate::name!("giant_death_robot")),
        None
    );
    assert!(!ai.wing_can_breach_capital(&g, 0, capital, 12.0));
    let off_match = ai
        .breakers_matched_to_walls(&g, 0, capital)
        .expect("rocket artillery produces a match");
    assert!(off_match.ask.is_none());
    assert_eq!(
        ai.unbreachable_capital_alternative(&g, 0, capital, None, GrandStrategy::Conquest)
            .map(|(cid, _)| cid),
        Some(town)
    );

    // Gene on: Particle-Beam GDR reports 120 + 30 - 17 = 133 strength (20.9
    // hit vs 142), breaches Madrid in time, and keeps the capital.
    ai.enable_capital_breach_reads_wing_and_robot();
    assert_eq!(
        ai.breaker_city_attack_strength(&g, 0, crate::name!("giant_death_robot")),
        Some(133.0)
    );
    let on_match = ai
        .breakers_matched_to_walls(&g, 0, capital)
        .expect("particle-beam GDR produces a breaker match");
    assert!(on_match.hit > off_match.hit * 3.0);
    assert!(on_match.ask.is_some());
    assert!(ai
        .unbreachable_capital_alternative(&g, 0, capital, None, GrandStrategy::Conquest)
        .is_none());
    assert!(AdvancedAi::is_particle_beam_gdr(&g, &g.units[&robot]));
}

#[cfg(any())]
fn fielded_jet_bomber_wing_keeps_capital_from_yielding() {
    let (mut g, capital, town) = late_war_board();
    // Without Advanced Power Cells, only Rocket Artillery (100 bombard) is a
    // land gun; four Jet Bombers at (12, 10) reach Madrid at (24, 10) (dist 12
    // <= range 15) and can flatten its 400 walls and 200 HP within 12 turns.
    for _ in 0..4 {
        g.spawn_test_unit("jet_bomber", 0, (12, 10));
    }

    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_breakers_match_the_walls();
    ai.enable_unbreachable_capital_yields_the_front();

    // Off: yields Madrid to the town despite 4 Jet Bombers in range.
    assert_eq!(
        ai.unbreachable_capital_alternative(&g, 0, capital, None, GrandStrategy::Conquest)
            .map(|(cid, _)| cid),
        Some(town)
    );

    // On: wing DPS (>45/turn) strips 400 walls in ~8.1 <= 12.0 turns and
    // out-damages city healing, so the finishing capital stays.
    ai.enable_capital_breach_reads_wing_and_robot();
    let wing_dps = ai.capital_wing_wall_dps(&g, 0, capital);
    assert!(wing_dps > 45.0, "expected strong wing DPS, got {wing_dps}");
    assert!(ai.wing_can_breach_capital(&g, 0, capital, 12.0));
    assert!(
        ai.unbreachable_capital_alternative(&g, 0, capital, None, GrandStrategy::Conquest)
            .is_none(),
        "finishing capital reachable by a breaching Bomber wing must not yield"
    );
}

#[cfg(any())]
fn particle_beam_gdr_counts_full_wall_damage_in_siege_budget_and_breach_reading() {
    let (mut g, capital, _) = late_war_board();
    g.players[0]
        .techs
        .insert(crate::name!("advanced_power_cells"));
    let robot = g.spawn_test_unit("giant_death_robot", 0, (22, 10));
    let robot2 = g.spawn_test_unit("giant_death_robot", 0, (22, 9));
    let armor = g.spawn_test_unit("modern_armor", 0, (22, 11));

    let mut off = AdvancedAi::targeting(VictoryTarget::Domination);
    off.enable_siege_needs_a_breaker();
    off.enable_siege_budget_counts_what_fires();
    let mut on = off.clone();
    on.enable_capital_breach_reads_wing_and_robot();

    // Two Particle-Beam GDRs alone have a fast, finite capture budget when on
    // (133 ranged x2 = 41.8/turn, full wall damage, melee-capable takers),
    // whereas off treats GDRs as non-takers (infinite turns).
    let (lone_off, _) = off
        .conversion_siege_budget_within(&g, 0, capital, &[robot, robot2], 6)
        .expect("pair budget off");
    let (lone_on, _) = on
        .conversion_siege_budget_within(&g, 0, capital, &[robot, robot2], 6)
        .expect("pair budget on");
    assert!(lone_off.is_infinite());
    assert!(lone_on.is_finite() && lone_on < 25.0, "lone_on={lone_on}");

    // With a melee companion, both budgets are finite and the Particle-Beam
    // bonus slashes wall+city turns dramatically (off uses 103 ranged at 0.5x
    // walls, so off_turns is infinite or >3x slower than on_turns).
    let (off_turns, _) = off
        .conversion_siege_budget_within(&g, 0, capital, &[robot, robot2, armor], 6)
        .expect("budget off");
    let (on_turns, _) = on
        .conversion_siege_budget_within(&g, 0, capital, &[robot, robot2, armor], 6)
        .expect("budget on");
    assert!(
        on_turns.is_finite() && (off_turns.is_infinite() || on_turns * 3.0 < off_turns),
        "particle-beam GDR should slash wall+city budget turns (off={off_turns:.1}, on={on_turns:.1})"
    );
}
