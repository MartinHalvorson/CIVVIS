//! Native breach, wall availability, and exchange controls for the finishing pass.

use super::super::{finish_live_war_units, live_finishing_candidates};
use super::*;
use crate::game::VictoryConditions;
use crate::setup::{GameSpeed, MapScript};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

const TARGET: (i32, i32) = (15, 10);

fn qaraqorum() -> (Game, u32, u32, u32, u32, u32) {
    let mut g = Game::new_full(2, 40, 24, 153_201, 250, 0, false);
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
        tile.river_edges.fill(false);
    }
    g.found_city_for(0, (12, 10), None);
    g.found_city_for(0, (16, 10), None);
    g.found_city_for(1, (22, 10), None);
    g.current = 0;
    g.turn = 153;
    g.game_speed = GameSpeed::Online;
    g.map_script = MapScript::Pangaea;
    g.difficulty = "deity".into();
    g.victory_conditions = VictoryConditions::parse("domination,score").unwrap();
    g.host_observed = Arc::new(g.map.tiles.keys().copied().collect());
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    g.at_war.insert((0, 1));

    let cid = g.city_at((12, 10)).unwrap();
    let battery = g.city_at((16, 10)).unwrap();
    let capital = g.cities.get_mut(&cid).unwrap();
    capital.hp = 20;
    capital.wall_hp = 0;
    g.cities.get_mut(&battery).unwrap().wall_hp = 100;
    let host = Arc::make_mut(&mut g.host);
    Arc::make_mut(&mut host.observed_city_strength).insert(cid, 63.0);
    Arc::make_mut(&mut host.observed_city_ranged_strength).insert(battery, 45.0);

    let pike = g.spawn_test_unit("pike_and_shot", 0, (15, 9));
    let target = g.spawn_test_unit("line_infantry", 1, TARGET);
    g.units.get_mut(&target).unwrap().hp = 9;
    let taker = g.spawn_test_unit("line_infantry", 1, (13, 10));
    g.units.get_mut(&taker).unwrap().hp = 44;
    (g, cid, battery, pike, target, taker)
}

fn primary(g: &Game, pike: u32, target: u32) -> FinishingCandidate {
    let mapped = BTreeMap::from([(pike, 1)]);
    let chosen = live_finishing_candidates(g, 0, target, &mapped, &BTreeSet::new())
        .into_iter()
        .next()
        .unwrap();
    assert!(chosen.kills && !chosen.ranged && chosen.attacker_loss >= 25);
    chosen
}

#[cfg(any())]
fn walls_take_the_same_kill_before_the_pike_spends_health_or_movement() {
    let (mut g, cid, battery, pike, target, taker) = qaraqorum();
    assert!(AdvancedAi::native_breached_capital_has_taker(&g, 0, cid));
    primary(&g, pike, target);
    let before = (g.units[&pike].hp, g.units[&pike].moves_left);
    let finish = finish_live_war_units(&mut g, 0, &BTreeMap::from([(pike, 1)]));
    assert!(matches!(
        finish.actions.first(),
        Some(Action::CityStrike { city, target: TARGET }) if *city == battery
    ));
    assert_eq!(finish.targets, 1);
    assert_eq!(finish.execution[0].0, target);
    assert!(!g.units.contains_key(&target));
    assert!(g.units.contains_key(&taker));
    assert!(g.cities[&battery].struck);
    assert_eq!((g.units[&pike].hp, g.units[&pike].moves_left), before);
}

#[cfg(any())]
fn the_original_finish_remains_when_the_city_cannot_guarantee_the_kill() {
    let (fixture, _, battery, pike, target, _) = qaraqorum();
    for control in [
        "low roll",
        "no walls",
        "already fired",
        "unobserved strength",
    ] {
        let mut g = fixture.clone();
        match control {
            "low roll" => {
                let host = Arc::make_mut(&mut g.host);
                Arc::make_mut(&mut host.observed_city_ranged_strength).insert(battery, 17.0);
                let strengths = g.city_unit_strike_strengths(battery, target).unwrap();
                assert!(
                    finishing_damage_at_strengths(&g, strengths, crate::game::BLOW_LOW_SHARE)
                        < g.units[&target].hp
                );
            }
            "no walls" => g.cities.get_mut(&battery).unwrap().wall_hp = 0,
            "already fired" => g.cities.get_mut(&battery).unwrap().struck = true,
            "unobserved strength" => {
                let host = Arc::make_mut(&mut g.host);
                Arc::make_mut(&mut host.observed_city_ranged_strength).remove(&battery);
                g.players[0]
                    .counters
                    .insert("strongest_ranged_built".into(), 80);
            }
            _ => unreachable!(),
        }
        let chosen = primary(&g, pike, target);
        assert!(
            native_capital_wall_finish(&g, 0, target, &chosen).is_none(),
            "{control}"
        );
        let finish = finish_live_war_units(&mut g, 0, &BTreeMap::from([(pike, 1)]));
        assert!(
            matches!(
                finish.actions.first(),
                Some(Action::Attack { unit, target: TARGET }) if *unit == pike
            ),
            "{control}"
        );
    }
}

#[cfg(any())]
fn the_city_does_not_preempt_a_unit_outside_a_real_duel_capital_breach() {
    let (fixture, cid, _, pike, target, taker) = qaraqorum();
    let chosen = primary(&fixture, pike, target);
    for control in [
        "no taker",
        "capital has walls",
        "extra victory",
        "cheap exchange",
        "stack",
    ] {
        let mut g = fixture.clone();
        let mut candidate = chosen.clone();
        match control {
            "no taker" => g.remove_unit(taker),
            "capital has walls" => g.cities.get_mut(&cid).unwrap().wall_hp = 1,
            "extra victory" => g.victory_conditions.science = true,
            "cheap exchange" => candidate.attacker_loss = 24,
            "stack" => {
                g.spawn_test_unit("warrior", 1, TARGET);
            }
            _ => unreachable!(),
        }
        assert!(
            native_capital_wall_finish(&g, 0, target, &candidate).is_none(),
            "{control}"
        );
    }
}
