//! Native Tenochtitlan breach and ordinary unstacking controls.

use super::*;

const HOME: Pos = (12, 10);
const TAKER: Pos = (13, 10);

fn breach() -> (Game, AdvancedAi, u32, u32, u32, u32) {
    let seed = crate::rng::fixture_seed("BREACHEDCAPITAL", 61);
    let mut g = Game::new_full(2, 40, 24, seed, 250, 0, false);
    g.units.clear();
    g.map.clear_rivers();
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    let city = g.place_city(0, HOME, None);
    g.place_city(1, (26, 10), None);
    g.players[0].met.insert(1);
    g.current = 0;
    g.turn = 59;
    g.game_speed = crate::setup::GameSpeed::Online;
    g.difficulty = "deity".into();
    g.map_script = crate::setup::MapScript::Pangaea;
    g.host_observed = Arc::new(g.wdisk(HOME, 8).into_iter().collect());
    g.victory_conditions = crate::game::VictoryConditions::parse("domination,score").unwrap();
    g.at_war.insert((0, 1));
    let capital = g.cities.get_mut(&city).unwrap();
    capital.hp = 20;
    capital.wall_hp = 0;
    capital.last_attacked = 58;
    Arc::make_mut(&mut g.observed_city_max_wall_hp).insert(city, 100);
    let eagle = g.spawn_test_unit("eagle_warrior", 0, HOME);
    let archer = g.spawn_test_unit("archer", 0, HOME);
    let taker = g.spawn_test_unit("courser", 1, TAKER);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_stacked_shooter_steps_out();
    (g, ai, city, eagle, archer, taker)
}

#[cfg(any())]
fn a_breached_capital_keeps_the_eagle_and_unstacks_the_archer() {
    let (mut g, mut ai, city, eagle, archer, _) = breach();
    let defense = g.city_strength(city);
    assert_eq!(ai.unstack_city_centres(&mut g, 0), (1, vec![eagle]));
    assert_eq!(g.units[&eagle].pos, HOME);
    assert_ne!(g.units[&archer].pos, HOME);
    assert_eq!(g.city_strength(city), defense);
}

#[cfg(any())]
fn the_prepass_holds_the_stronger_garrison_through_the_unit_turn() {
    let (mut g, mut ai, city, eagle, _, taker) = breach();
    g.units.get_mut(&taker).unwrap().hp = 45;
    let plan = StrategicPlan {
        strategy: GrandStrategy::Recovery,
        target_player: None,
        target_city: None,
        threatened_city: Some(city),
        desired_cities: 3,
        assessed_turn: g.turn,
    };
    ai.advanced_units(&mut g, 0, &plan);
    assert_eq!(g.units[&eagle].pos, HOME);
    assert!(!g.log.iter().any(|(_, action)| {
        matches!(action, Action::Attack { unit, .. } | Action::Move { unit, .. } if *unit == eagle)
    }));
}

#[cfg(any())]
fn the_shooter_keeps_ordinary_centres() {
    let (g, ai, city, eagle, archer, taker) = breach();
    for case in [
        "walls", "unwalled", "healthy", "distant", "immortal", "no gain",
    ] {
        let mut c = g.clone();
        match case {
            "walls" => c.cities.get_mut(&city).unwrap().wall_hp = 40,
            "unwalled" => {
                Arc::make_mut(&mut c.observed_city_max_wall_hp).remove(&city);
            }
            "healthy" => c.cities.get_mut(&city).unwrap().hp = 110,
            "distant" => c.units.get_mut(&taker).unwrap().pos = (15, 10),
            "immortal" => c.difficulty = "immortal".into(),
            "no gain" => c.units.get_mut(&eagle).unwrap().kind = crate::name!("warrior"),
            _ => unreachable!(),
        }
        let mut ai = ai.clone();
        assert_eq!(
            ai.unstack_city_centres(&mut c, 0),
            (1, Vec::new()),
            "{case}"
        );
        assert_eq!(c.units[&archer].pos, HOME, "{case}");
        assert_ne!(c.units[&eagle].pos, HOME, "{case}");
    }
}

/// `stalled-conquest-takes-science` moves a quiet duel to Score, and a seat
/// dealt a victory this lobby lacks holds no live target. The capital still
/// decides the game.
#[cfg(any())]
fn the_stronger_garrison_stays_whatever_the_seat_aims_at() {
    let (game, mut ai, _, eagle, _, _) = breach();
    for target in [
        Some(VictoryTarget::Score),
        Some(VictoryTarget::Science),
        None,
    ] {
        ai.victory_target = target;
        assert_eq!(
            ai.unstack_city_centres(&mut game.clone(), 0),
            (1, vec![eagle]),
            "{target:?}"
        );
    }
}

fn multiplayer_breach() -> (Game, AdvancedAi, u32, u32, u32) {
    let seed = crate::rng::fixture_seed("MULTIPLAYERBREACH", 100);
    let mut g = Game::new_full(6, 40, 24, seed, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.map.clear_rivers();
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    g.board_written();
    let city = g.place_city(0, HOME, None);
    g.place_city(3, (26, 10), None);
    g.players[0].met.insert(3);
    g.current = 0;
    g.turn = 100;
    g.game_speed = crate::setup::GameSpeed::Quick;
    g.difficulty = "emperor".into();
    g.map_script = crate::setup::MapScript::Continents;
    g.host_observed = Arc::new(g.wdisk(HOME, 8).into_iter().collect());
    g.at_war.insert((0, 3));
    let capital = g.cities.get_mut(&city).unwrap();
    capital.hp = 169;
    capital.wall_hp = 13;
    capital.last_attacked = 99;
    Arc::make_mut(&mut g.observed_city_max_wall_hp).insert(city, 100);
    let swordsman = g.spawn_test_unit("swordsman", 0, HOME);
    let archer = g.spawn_test_unit("archer", 0, HOME);
    let _taker = g.spawn_test_unit("swordsman", 3, TAKER);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_stacked_shooter_steps_out();
    (g, ai, city, swordsman, archer)
}

#[cfg(any())]
fn multiplayer_near_breach_keeps_stronger_garrison_and_preserves_parity() {
    let (g, ai, city, swordsman, archer) = multiplayer_breach();
    assert!(g.victory_conditions.science);

    // Live multiplayer near-breach (Series 3 Game 6 p2 t100 Angkor Thom):
    // keep the 36-CS Swordsman in the center and unstack the Archer so city
    // defense stays intact.
    let mut live = g.clone();
    let defense = live.city_strength(city);
    let mut live_ai = ai.clone();
    assert_eq!(
        live_ai.unstack_city_centres(&mut live, 0),
        (1, vec![swordsman])
    );
    assert_eq!(live.units[&swordsman].pos, HOME);
    assert_ne!(live.units[&archer].pos, HOME);
    assert_eq!(live.city_strength(city), defense);

    // Intact walls still keep the shooter on the center.
    let mut intact = g.clone();
    intact.cities.get_mut(&city).unwrap().wall_hp = 60;
    let mut intact_ai = ai.clone();
    assert_eq!(
        intact_ai.unstack_city_centres(&mut intact, 0),
        (1, Vec::new())
    );
    assert_eq!(intact.units[&archer].pos, HOME);
    assert_ne!(intact.units[&swordsman].pos, HOME);

    // Unwalled heavily damaged city keeps the stronger garrison; healthy unwalled keeps shooter.
    let mut unwalled_low = g.clone();
    Arc::make_mut(&mut unwalled_low.observed_city_max_wall_hp).remove(&city);
    unwalled_low.cities.get_mut(&city).unwrap().wall_hp = 0;
    unwalled_low.cities.get_mut(&city).unwrap().hp = 100;
    let mut unwalled_low_ai = ai.clone();
    assert_eq!(
        unwalled_low_ai.unstack_city_centres(&mut unwalled_low, 0),
        (1, vec![swordsman])
    );

    let mut unwalled_high = g.clone();
    Arc::make_mut(&mut unwalled_high.observed_city_max_wall_hp).remove(&city);
    unwalled_high.cities.get_mut(&city).unwrap().wall_hp = 0;
    unwalled_high.cities.get_mut(&city).unwrap().hp = 180;
    let mut unwalled_high_ai = ai.clone();
    assert_eq!(
        unwalled_high_ai.unstack_city_centres(&mut unwalled_high, 0),
        (1, Vec::new())
    );

    // Simulated boards (empty host_observed) stay bit-identical.
    let mut sim = g.clone();
    sim.host_observed = Arc::default();
    let mut sim_ai = ai.clone();
    assert_eq!(sim_ai.unstack_city_centres(&mut sim, 0), (1, Vec::new()));
    assert_eq!(sim.units[&archer].pos, HOME);

    // Frozen rival chair and legacy AI preserve pre-fix behavior.
    let mut frozen_g = g.clone();
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    assert_eq!(
        frozen.unstack_city_centres(&mut frozen_g, 0),
        (1, Vec::new())
    );
    assert_eq!(frozen_g.units[&archer].pos, HOME);

    let mut legacy_g = g;
    let mut legacy = AdvancedAi::legacy();
    legacy.enable_stacked_shooter_steps_out();
    assert!(!legacy.plays_planning_rules());
    assert_eq!(
        legacy.unstack_city_centres(&mut legacy_g, 0),
        (1, Vec::new())
    );
    assert_eq!(legacy_g.units[&archer].pos, HOME);
}

#[cfg(any())]
fn the_positions_plan_and_the_garrison_agree_before_the_defender_steps_out() {
    for (health, walls, max, hold) in [
        (115, 38, 100, true), // Lixus
        (96, 32, 100, true),  // Ziz
        (150, 50, 200, true),
        (151, 38, 100, false),
        (115, 41, 100, false),
    ] {
        let (mut g, mut ai, city, guard, archer) = multiplayer_breach();
        ai.enable_battle_planner_3();
        Arc::make_mut(&mut g.observed_city_max_wall_hp).insert(city, max);
        let centre = g.cities.get_mut(&city).unwrap();
        centre.hp = health;
        centre.wall_hp = walls;
        let before = g.city_strength(city);
        let (moved, held) = ai.unstack_city_centres(&mut g, 0);
        assert_eq!(moved, 1);
        assert_eq!(held.contains(&guard), hold, "{health} HP, {walls}/{max}");
        assert_eq!(g.units[&guard].pos == HOME, hold);
        assert_eq!(g.units[&archer].pos != HOME, hold);
        if hold {
            assert_eq!(g.city_strength(city), before);
        }
    }
}

#[cfg(any())]
fn the_extra_breach_check_needs_the_live_plan_and_a_visible_taker() {
    for case in ["plan off", "hidden", "ranged", "frozen", "simulation"] {
        let (mut g, mut ai, city, guard, archer) = multiplayer_breach();
        ai.enable_battle_planner_3();
        let centre = g.cities.get_mut(&city).unwrap();
        centre.hp = 115;
        centre.wall_hp = 38;
        match case {
            "plan off" => ai.disable_battle_planner_3(),
            "hidden" => {
                Arc::make_mut(&mut g.host_observed).remove(&TAKER);
            }
            "ranged" => {
                let uid = g.unit_ids_at(TAKER)[0];
                g.remove_unit(uid);
                g.spawn_test_unit("archer", 3, TAKER);
            }
            "frozen" => ai.set_rival_rules_frozen(),
            "simulation" => g.host_observed = Arc::default(),
            _ => unreachable!(),
        }
        let (_, held) = ai.unstack_city_centres(&mut g, 0);
        assert!(!held.contains(&guard), "{case}");
        assert_eq!(g.units[&archer].pos, HOME, "{case}");
    }
}
