use super::super::tests::{at, conquest, flat_board, on, war};
use super::*;
use crate::game::VictoryConditions;
use crate::setup::{GameSpeed, MapScript};
use std::sync::Arc;

fn warned_capital() -> (Game, AdvancedAi, u32, u32, u32) {
    let home = at(12, 6);
    let mut g = flat_board(913302, &[home, at(29, 18)], false);
    g.turn = 205;
    g.map_script = MapScript::Pangaea;
    g.game_speed = GameSpeed::Online;
    g.difficulty = "deity".into();
    g.victory_conditions = VictoryConditions::parse("domination,score").unwrap();
    g.host_observed = Arc::new(g.map.tiles.keys().copied().collect());
    war(&mut g, 0, 1);
    let city = g.city_at(home).unwrap();
    let host = Arc::make_mut(&mut g.host);
    Arc::make_mut(&mut host.observed_city_strength).insert(city, 117.0);
    Arc::make_mut(&mut host.observed_city_max_wall_hp).insert(city, 400);
    g.cities.get_mut(&city).unwrap().wall_hp = 400;
    g.spawn_test_unit("mechanized_infantry", 0, at(15, 5));
    g.spawn_test_unit("modern_armor", 0, at(11, 7));
    let close = g.spawn_test_unit("giant_death_robot", 1, at(13, 6));
    let next = g.spawn_test_unit("giant_death_robot", 1, at(16, 6));
    (g, on(), city, close, next)
}

#[cfg(any())]
fn a_revealed_robot_pair_makes_the_undamaged_original_capital_the_first_defense() {
    let (mut g, mut ai, capital, _, _) = warned_capital();
    let other = g.found_city_for(0, at(9, 13), Some("Ürümqi".into()));
    g.cities.get_mut(&other).unwrap().hp = 100;
    g.spawn_test_unit("modern_armor", 1, at(10, 13));
    ai.enable_capital_defense_holds();
    let plan = conquest(&g, g.city_at(at(29, 18)));
    let visible = g.player_vision_frame(0);
    assert_eq!(
        ai.native_duel_robot_pressure(&g, 0, &visible),
        Some(capital)
    );
    let pool = ai.board_pool(&g, 0);
    let mut rows = ai.board_rows(&g, 0, &plan, &visible, &pool, Some(capital));
    let other_at = rows
        .iter()
        .position(|r| r.key == ObjectiveKey::Defend(other))
        .unwrap();
    let row = rows.remove(other_at);
    rows.insert(0, row); // Another defensive signal had already put Ürümqi first.
    ai.native_duel_robot_screen_first(Some(capital), &mut rows);
    assert_eq!(rows[0].key, ObjectiveKey::Defend(capital));
    assert!(rows[0].urgent && rows[0].deadline.is_some_and(|d| d <= 2));
    assert_eq!(rows[1].key, ObjectiveKey::Defend(other));
    assert_eq!(g.cities[&capital].wall_hp, 400);
}

#[cfg(any())]
fn alone_hidden_distant_embarked_nonhostile_or_frozen_rules_does_not_override_defense() {
    for control in [
        "alone",
        "hidden",
        "far",
        "water",
        "wounded",
        "peace",
        "frozen rules",
    ] {
        let (mut g, mut ai, _, close, next) = warned_capital();
        match control {
            "alone" => g.remove_unit(next),
            "hidden" => {
                let pos = g.units[&next].pos;
                Arc::make_mut(&mut g.host_observed).remove(&pos);
            }
            "far" => g.relocate(close, at(15, 7)),
            "water" => {
                let pos = g.units[&next].pos;
                g.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("coast");
            }
            "wounded" => g.units.get_mut(&next).unwrap().hp = 45,
            "peace" => g.at_war.clear(),
            "frozen rules" => {
                g.victory_conditions.science = true;
                ai.set_rival_rules_frozen();
            }
            _ => unreachable!(),
        }
        assert!(
            ai.native_duel_robot_pressure(&g, 0, &g.player_vision_frame(0))
                .is_none(),
            "{control}"
        );
    }
}

#[cfg(any())]
fn live_planning_seat_screens_capital_against_robot_column_on_general_maps_and_rules() {
    let (mut g, ai, capital, _, _) = warned_capital();
    g.difficulty = "emperor".into();
    g.map_script = MapScript::Continents;
    g.game_speed = GameSpeed::Quick;
    g.victory_conditions = VictoryConditions::default();
    assert_eq!(
        ai.native_duel_robot_pressure(&g, 0, &g.player_vision_frame(0)),
        Some(capital)
    );
}
