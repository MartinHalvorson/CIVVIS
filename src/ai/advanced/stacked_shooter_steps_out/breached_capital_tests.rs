//! Native Tenochtitlan breach and ordinary unstacking controls.

use super::*;

const HOME: Pos = (12, 10);
const TAKER: Pos = (13, 10);

fn breach() -> (Game, AdvancedAi, u32, u32, u32, u32) {
    let seed = crate::rng::fixture_seed("BREACHEDCAPITAL", 60);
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
