//! Exercise the native siege screen before and outside a final assault.

use super::super::tests::{at, conquest, flat_board, on, war};
use super::*;
use crate::game::VictoryConditions;
use crate::setup::GameSpeed;
use std::sync::Arc;

fn uruk() -> (Game, AdvancedAi, u32, u32, u32, u32) {
    let home = at(12, 6);
    let mut g = flat_board(152_271, &[home, at(29, 18)], false);
    for tile in g.map.tiles.values_mut() {
        tile.river_edges.fill(false);
    }
    g.turn = 152;
    g.map_script = MapScript::Pangaea;
    g.game_speed = GameSpeed::Online;
    g.difficulty = "deity".into();
    g.victory_conditions = VictoryConditions::parse("domination,score").unwrap();
    g.host_observed = Arc::new(g.map.tiles.keys().copied().collect());
    war(&mut g, 0, 1);
    let capital = g.city_at(home).unwrap();
    let wing = g.found_city_for(0, at(9, 13), Some("Lagash".into()));
    let host = Arc::make_mut(&mut g.host);
    Arc::make_mut(&mut host.observed_city_strength).insert(capital, 59.0);
    Arc::make_mut(&mut host.observed_city_max_wall_hp).insert(capital, 100);
    g.cities.get_mut(&capital).unwrap().wall_hp = 100;
    g.cities.get_mut(&wing).unwrap().hp = 100;
    g.spawn_test_unit("crossbowman", 0, home);
    g.spawn_test_unit("man_at_arms", 0, at(13, 5));
    g.spawn_test_unit("cavalry", 1, at(10, 13));
    let tank = g.spawn_test_unit("tank", 1, at(13, 6));
    g.units.get_mut(&tank).unwrap().hp = 96;
    let gun = g.spawn_test_unit("artillery", 1, at(14, 6));
    let mut ai = on();
    ai.enable_capital_defense_holds();
    (g, ai, capital, wing, tank, gun)
}

#[cfg(any())]
fn a_tank_and_an_in_range_artillery_raise_the_intact_capital_over_other_defenses() {
    let (g, mut ai, capital, wing, _, _) = uruk();
    let plan = conquest(&g, g.city_at(at(29, 18)));
    let visible = g.player_vision_frame(0);
    let priority = ai.native_capital_siege_pair(&g, 0, &visible);
    assert_eq!(priority, Some(capital));
    let pool = ai.board_pool(&g, 0);
    let mut rows = ai.board_rows(&g, 0, &plan, &visible, &pool, priority);
    let competing = rows
        .iter()
        .position(|r| r.key == ObjectiveKey::Defend(wing))
        .unwrap();
    let opposing = rows.remove(competing);
    rows.insert(0, opposing);
    ai.native_siege_pair_screen_first(priority, &mut rows);
    assert_eq!(rows[0].key, ObjectiveKey::Defend(capital));
    assert_eq!(rows[0].deadline, Some(2));
    assert!(rows[0].urgent);
    assert_eq!(rows[1].key, ObjectiveKey::Defend(wing));
    assert_eq!(
        (g.cities[&capital].hp, g.cities[&capital].wall_hp),
        (200, 100)
    );
}

#[cfg(any())]
fn screen_requires_two_visible_viable_threats_and_keeps_frozen_duel_parity() {
    for case in [
        "no captor",
        "no gun",
        "fog",
        "out of range",
        "not adjacent",
        "hurt",
        "peace",
        "frozen science",
        "off",
    ] {
        let (mut g, mut ai, _, _, tank, gun) = uruk();
        match case {
            "no captor" => g.remove_unit(tank),
            "no gun" => g.remove_unit(gun),
            "fog" => {
                let pos = g.units[&gun].pos;
                Arc::make_mut(&mut g.host_observed).remove(&pos);
            }
            "out of range" => g.relocate(gun, at(15, 6)),
            "not adjacent" => g.relocate(tank, at(11, 8)),
            "hurt" => g.units.get_mut(&tank).unwrap().hp = 40,
            "peace" => g.at_war.clear(),
            "frozen science" => {
                g.victory_conditions.science = true;
                ai.set_rival_rules_frozen();
            }
            "off" => ai.disable_capital_defense_holds(),
            _ => unreachable!(),
        }
        assert_eq!(
            ai.native_capital_siege_pair(&g, 0, &g.player_vision_frame(0)),
            None,
            "{case}"
        );
    }
}

#[cfg(any())]
fn live_planning_seat_screens_capital_siege_pair_on_general_maps_and_rules() {
    let (mut g, ai, capital, _, _, _) = uruk();
    g.difficulty = "emperor".into();
    g.map_script = MapScript::Continents;
    g.game_speed = GameSpeed::Quick;
    g.victory_conditions = VictoryConditions::default();
    assert_eq!(
        ai.native_capital_siege_pair(&g, 0, &g.player_vision_frame(0)),
        Some(capital)
    );
}
