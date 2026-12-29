//! Tests of `advanced/war_plans.rs`: each calls methods of that module and no
//! other domain module's.
//!
//! Moved verbatim out of `advanced/tests.rs` (2026-11-04); a `super::` path
//! there is `super::super::` here. Shared fixtures stay in `tests.rs` and
//! arrive through `use super::*`.

use super::*;

/// The one-pass catalog names, for every civilization, exactly the units the
/// per-unit `Game::player_unit_replacement` walk named.
#[cfg(any())]
fn the_unit_catalog_matches_the_per_unit_replacement_walk_for_every_civilization() {
    let (mut game, _, _) = timed_war_fixture(940_004);
    let civs: Vec<String> = game.rules.civs.keys().map(|civ| civ.to_string()).collect();
    assert!(civs.len() > 10, "the rules carry the civilization roster");
    let mut replaced = 0;
    for civ in civs {
        game.players[0].civ = civ.clone();
        let walked: Vec<Name> = game
            .rules
            .units
            .iter()
            .filter(|(_, spec)| {
                spec.buildable && spec.unique_to.as_deref().is_none_or(|owner| owner == civ)
            })
            .map(|(name, _)| game.player_unit_replacement(0, *name))
            .filter(|actual| {
                let spec = &game.rules.units[*actual];
                spec.buildable && spec.unique_to.as_deref().is_none_or(|owner| owner == civ)
            })
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let catalog = AdvancedAi::player_unit_catalog(&game, 0);
        replaced += usize::from(
            catalog
                .iter()
                .any(|unit| game.rules.units[*unit].replaces.is_some()),
        );
        assert_eq!(catalog, walked, "{civ}");
    }
    assert!(
        replaced > 10,
        "most civilizations field a unique replacement"
    );
}

/// A city without an Industrial Zone can build the projects. A worthwhile
/// target must still be within reach of a delivery platform.
#[cfg(any())]
fn live_nuclear_planning_needs_range_but_no_industrial_zone() {
    let (mut game, launch_city, _, _, _) = nuclear_war_fixture();
    assert!(!game.cities[&launch_city]
        .districts
        .contains_key(crate::name!("industrial_zone")));
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_live_bridge();
    assert!(ai
        .nuclear_war_goal(&game, 0, GrandStrategy::Conquest, Some(1))
        .is_some());
    let silo = game.cities[&launch_city].pos;
    game.map.tiles.get_mut(&silo).unwrap().improvement = None;
    assert!(
        ai.nuclear_war_goal(&game, 0, GrandStrategy::Conquest, Some(1))
            .is_none(),
        "a device nothing can deliver is not worth planning"
    );
}

#[cfg(any())]
fn every_deployed_strategy_can_consider_nuclear_projects() {
    use crate::strategies::{planner_named, Chassis, ROSTER};

    let (game, _, _, spaceport_city, _) = nuclear_war_fixture();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(spaceport_city),
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: game.turn,
    };
    for row in ROSTER
        .iter()
        .filter(|row| row.chassis == Chassis::Deployment)
    {
        let (ai, _) = planner_named(row.id).unwrap();
        assert!(
            ai.nuclear_project_value(&game, 0, "manhattan_project", &plan) > 0.0,
            "{} should value a reachable Spaceport during conquest",
            row.id
        );
        for project in [
            "manhattan_project",
            "operation_ivy",
            "build_nuclear_device",
            "build_thermonuclear_device",
        ] {
            assert!(
                !ai.base.nuclear_project_barred(project),
                "{}: {project}",
                row.id
            );
        }
    }
}

#[cfg(any())]
fn the_nuclear_goal_needs_a_launcher_under_the_gene() {
    let (game, _, _, spaceport_city, _) = nuclear_war_fixture();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(spaceport_city),
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: game.turn,
    };
    assert!(
        ai.nuclear_war_goal(&game, 0, GrandStrategy::Conquest, Some(1))
            .is_some(),
        "off: the revealed launch site is a goal"
    );
    assert!(ai.nuclear_project_value(&game, 0, "manhattan_project", &plan) > 0.0);
    ai.enable_nuclear_goal_needs_a_launcher();
    assert!(ai
        .nuclear_war_goal(&game, 0, GrandStrategy::Conquest, Some(1))
        .is_none());
    for project in [
        "manhattan_project",
        "operation_ivy",
        "build_nuclear_device",
        "build_thermonuclear_device",
    ] {
        assert!(
            ai.nuclear_project_value(&game, 0, project, &plan) <= -10_000.0,
            "{project}"
        );
    }
}

/// What the shipped scorer pays for fifteen turns of siege, and what the
/// treatment pays.
///
/// `defenses` credits a broken city `0.12` per point of health, so the
/// whole health bar is worth 21 — and `core_distance * 7.0` plus
/// `military_distance * 5.0` swing about 60 over five tiles. That is the
/// arithmetic behind live run `civvis-20260808T142724Z` leaving Biruta at
/// 25 hp with its walls down on t90 and re-aiming at Ziz on t91.
#[cfg(any())]
fn siege_commitment_prices_the_health_already_stripped_from_a_breach() {
    let mut game = Game::new_full(2, 30, 18, 7_111, 300, 0, false);
    for pid in 0..2 {
        game.current = pid;
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    let enemy = game.player_city_ids(1)[0];
    let enemy_position = game.cities[&enemy].pos;
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    // A besieger of ours stands on the ring, so the city is both observed
    // and inside `SIEGE_COMMITMENT_REACH`.
    let besieger = game
        .nbrs(enemy_position)
        .into_iter()
        .find(|position| {
            game.map
                .get(*position)
                .is_some_and(|tile| game.rules.is_passable(tile) && !game.rules.is_water(tile))
        })
        .expect("the enemy capital has a land approach");
    game.spawn_test_unit("warrior", 0, besieger);

    let value = |ai: &AdvancedAi, game: &Game| {
        ai.campaign_city_value(game, 0, &game.cities[&enemy], GrandStrategy::Conquest)
    };
    let breach_to = |game: &mut Game, hp: i32| {
        let city = game.cities.get_mut(&enemy).unwrap();
        city.hp = hp;
        city.wall_hp = 0;
        city.buildings.retain(|building| {
            !matches!(
                building.as_str(),
                "walls" | "medieval_walls" | "renaissance_walls"
            )
        });
    };

    let mut shipped = AdvancedAi::targeting(VictoryTarget::Domination);
    let mut live = AdvancedAi::targeting(VictoryTarget::Domination);
    live.enable_siege_commitment();

    breach_to(&mut game, CITY_MAX_HP);
    shipped.belief.observe(&game, 0);
    live.belief.observe(&game, 0);
    let shipped_whole = value(&shipped, &game);
    let live_whole = value(&live, &game);
    assert_eq!(
        shipped_whole, live_whole,
        "a city at full health has had nothing stripped, so the treatment is inert"
    );

    breach_to(&mut game, 25);
    shipped.belief.observe(&game, 0);
    live.belief.observe(&game, 0);
    let stripped = (CITY_MAX_HP - 25) as f64;
    let shipped_broken = value(&shipped, &game);
    let live_broken = value(&live, &game);
    // The shipped credit for breaking a city almost open. `core_distance`
    // alone swings 7.0 a tile, so this loses to a fresh objective three
    // tiles nearer — which is exactly what the live run did.
    assert!(
        shipped_whole - shipped_broken < 40.0,
        "the shipped scorer prices the whole health bar at under 40 points \
             (measured {}), less than the distance terms swing",
        shipped_whole - shipped_broken
    );
    // Differencing the two controllers over the identical board isolates
    // the new term from everything else that moves with a city's health.
    assert!(
        ((shipped_broken - live_broken) - stripped * SIEGE_COMMITMENT_PER_HP).abs() < 1e-6,
        "the treatment is worth exactly {SIEGE_COMMITMENT_PER_HP} per stripped point — {} \
             here — and nothing else changes",
        stripped * SIEGE_COMMITMENT_PER_HP
    );
}

/// Walls standing means capture is not close, and damage nobody of ours is
/// near is not our investment. Both keep the term at zero, so it stays
/// inert outside the case it was measured on.
#[cfg(any())]
fn siege_commitment_ignores_an_unbreached_city_and_a_siege_out_of_reach() {
    let mut game = Game::new_full(2, 30, 18, 7_111, 300, 0, false);
    for pid in 0..2 {
        game.current = pid;
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    let enemy = game.player_city_ids(1)[0];
    let enemy_position = game.cities[&enemy].pos;
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    let mut shipped = AdvancedAi::targeting(VictoryTarget::Domination);
    let mut live = AdvancedAi::targeting(VictoryTarget::Domination);
    live.enable_siege_commitment();

    // Differencing the two controllers over one board isolates the term.
    let gap = |shipped: &AdvancedAi, live: &AdvancedAi, game: &Game| {
        shipped.campaign_city_value(game, 0, &game.cities[&enemy], GrandStrategy::Conquest)
            - live.campaign_city_value(game, 0, &game.cities[&enemy], GrandStrategy::Conquest)
    };
    let set = |game: &mut Game, hp: i32, wall_hp: i32| {
        let city = game.cities.get_mut(&enemy).unwrap();
        city.hp = hp;
        city.wall_hp = wall_hp;
    };

    // Beaten down to 25 hp but the walls still stand: capture is not close,
    // so the term stays out of it.
    let ring = game
        .nbrs(enemy_position)
        .into_iter()
        .find(|position| {
            game.map
                .get(*position)
                .is_some_and(|tile| game.rules.is_passable(tile) && !game.rules.is_water(tile))
        })
        .expect("the enemy capital has a land approach");
    let besieger = game.spawn_test_unit("warrior", 0, ring);
    set(&mut game, 25, 100);
    shipped.belief.observe(&game, 0);
    live.belief.observe(&game, 0);
    assert_eq!(
        gap(&shipped, &live, &game),
        0.0,
        "with the walls up there is no breach to finish"
    );

    // Breached and beaten down, with a besieger on the ring: full credit.
    set(&mut game, 25, 0);
    shipped.belief.observe(&game, 0);
    live.belief.observe(&game, 0);
    assert!(
        (gap(&shipped, &live, &game) - 175.0 * SIEGE_COMMITMENT_PER_HP).abs() < 1e-6,
        "a breach our army is standing on is worth the health already stripped"
    );

    // Same breach, but our nearest soldier is beyond the reach horizon.
    game.remove_unit(besieger);
    let far = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|position| {
            game.map
                .get(*position)
                .is_some_and(|tile| game.rules.is_passable(tile) && !game.rules.is_water(tile))
                && game.wdist(enemy_position, *position) > SIEGE_COMMITMENT_REACH
        })
        .expect("the test map has ground beyond the reach horizon");
    game.spawn_test_unit("warrior", 0, far);
    shipped.belief.observe(&game, 0);
    live.belief.observe(&game, 0);
    assert_eq!(
        gap(&shipped, &live, &game),
        0.0,
        "damage dealt where no soldier of ours can finish it is not our siege"
    );
}
