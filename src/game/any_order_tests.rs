//! Any order at all is taken or refused. None may stop the engine, and one
//! that is refused leaves the world as it was: a page, a script or an agent
//! may send what it likes.

use super::*;
use crate::ai::{AdvancedAi, Ai};
use crate::protocol::save_value;
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// Adds what `seat` may do now to the orders seen so far, a few of each kind.
fn collect(game: &Game, seat: usize, seen: &mut BTreeMap<String, Vec<Value>>) {
    let mut fresh: BTreeMap<String, usize> = BTreeMap::new();
    for action in game.legal_actions(seat) {
        let order = serde_json::to_value(&action).unwrap();
        let kind = order["type"].as_str().unwrap().to_string();
        let count = fresh.entry(kind.clone()).or_default();
        *count += 1;
        if kind != "end_turn" && *count <= 8 {
            seen.entry(kind).or_default().push(order);
        }
    }
}

/// `order` with one field made something else of its sort: what another legal
/// order has there, or what no order should.
fn spoiled(order: &Value, others: &[Value], draw: &mut dyn FnMut(usize) -> usize) -> Value {
    let mut order = order.clone();
    let fields: Vec<String> = order
        .as_object()
        .unwrap()
        .keys()
        .filter(|field| *field != "type")
        .cloned()
        .collect();
    if fields.is_empty() {
        return order;
    }
    let field = &fields[draw(fields.len())];
    let borrowed = others[draw(others.len())]
        .as_object()
        .unwrap()
        .iter()
        .find(|(name, value)| {
            *name != "type"
                && std::mem::discriminant(*value) == std::mem::discriminant(&order[field])
        })
        .map(|(_, value)| value.clone());
    let wrong = match &order[field] {
        Value::String(_) => vec![json!("nonsense"), json!("")],
        Value::Number(_) => vec![json!(0), json!(u32::MAX), json!(999_999)],
        Value::Array(_) => vec![
            json!([-1, -1]),
            json!([9_999, -9_999]),
            json!([i32::MAX, i32::MIN]),
        ],
        Value::Bool(on) => vec![json!(!on)],
        Value::Object(_) => vec![
            json!({"unit": "nonsense"}),
            json!({"building": "nonsense"}),
            json!({"project": "nonsense"}),
            json!({"district": "nonsense", "pos": [0, 0]}),
            json!({"district": "campus", "pos": [-1, 9_999]}),
            json!({"wonder": "nonsense", "pos": [0, 0]}),
        ],
        Value::Null => vec![json!("nonsense")],
    };
    order[field] = match borrowed {
        Some(value) if draw(2) == 0 => value,
        _ => wrong[draw(wrong.len())].clone(),
    };
    order
}

#[cfg(any())]
fn any_order_is_taken_or_refused_and_a_refused_one_changes_nothing() {
    let mut options = GameOptions::new(4, 44, 28, 20_261_228, 120, 4);
    options.difficulty = "deity".into();
    options.game_modes = GAME_MODES.iter().map(|mode| mode.to_string()).collect();
    let mut game = Game::new_with(options);
    let mut ais = AdvancedAi::fleet(&game);
    let mut dice = Rng::new(7);
    let mut draw = |sides: usize| dice.below(sides);
    let (mut taken, mut turned_down) = (0, 0);
    let mut kinds = BTreeMap::new();
    for stop in [2, 30, 70, 100] {
        while game.winner.is_none() && (game.turn < stop || game.current != 0) {
            let seat = game.current;
            if game.turn % 6 == 0 {
                collect(&game, seat, &mut kinds);
            }
            ais[seat].take_turn(&mut game, seat);
            if game.winner.is_none() && game.current == seat {
                game.apply(seat, &Action::EndTurn).unwrap();
            }
        }
        collect(&game, 0, &mut kinds);
        let all: Vec<Value> = kinds.values().flatten().cloned().collect();
        let mut refused = Vec::new();
        let mut world = game.clone();
        for orders in kinds.values() {
            for _ in 0..60 {
                let order = spoiled(&orders[draw(orders.len())], &all, &mut draw);
                let Ok(action) = serde_json::from_value::<Action>(order) else {
                    continue;
                };
                if world.apply(0, &action).is_ok() {
                    taken += 1;
                    world = game.clone();
                } else {
                    refused.push(action);
                }
            }
        }
        turned_down += refused.len();
        let before = save_value(&game).unwrap();
        let mut world = game.clone();
        for action in &refused {
            assert!(world.apply(0, action).is_err(), "{action:?}");
        }
        if save_value(&world).unwrap() != before {
            let guilty = refused.iter().find(|action| {
                let mut world = game.clone();
                let _ = world.apply(0, action);
                save_value(&world).unwrap() != before
            });
            panic!(
                "turn {}: refused, and it changed the world: {guilty:?}",
                game.turn
            );
        }
    }
    assert!(
        kinds.len() > 40 && taken > 100 && turned_down > 1_000,
        "{taken} taken, {turned_down} refused, of {:?}",
        kinds.keys()
    );
}

#[cfg(any())]
fn an_improvement_nobody_knows_is_refused() {
    let mut game = Game::new_full(2, 24, 16, 90_732, 120, 0, false);
    let settler = game.player_unit_ids(0)[0];
    for unit in [settler, u32::MAX] {
        let order = Action::Improve {
            unit,
            improvement: "nonsense".into(),
        };
        assert!(game.apply(0, &order).is_err());
    }
}

/// Fallout is asked about before the item is, and what it stops depends on the
/// item: a project was looked up there before anybody knew there was one.
#[cfg(any())]
fn an_item_nobody_knows_is_refused_in_a_contaminated_city() {
    let mut game = Game::new_full(2, 24, 16, 90_732, 120, 0, false);
    let settler = *(game.player_unit_ids(0).iter())
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let city = game.player_city_ids(0)[0];
    let pos = game.cities[&city].pos;
    for contaminated in [false, true] {
        if contaminated {
            game.detonate(&[pos], game.turn + 10, None);
        }
        assert_eq!(game.city_has_fallout(&game.cities[&city]), contaminated);
        for item in [
            json!({"unit": "nonsense"}),
            json!({"unit": "nonsense", "formation": 1}),
            json!({"building": "nonsense"}),
            json!({"district": "nonsense", "pos": pos}),
            json!({"wonder": "nonsense", "pos": pos}),
            json!({"repair": "nonsense", "pos": pos}),
            json!({"project": "nonsense"}),
            json!({"product": "nonsense"}),
        ] {
            let order = json!({"type": "produce", "city": city, "item": item});
            let order: Action = serde_json::from_value(order).unwrap();
            assert!(game.apply(0, &order).is_err(), "{order:?}");
        }
    }
}

/// Civ denounces leaders: a city-state has no such talk, and the list of
/// legal orders never offered it.
#[cfg(any())]
fn a_city_state_is_not_denounced() {
    let mut game = Game::new_full(2, 24, 16, 90_731, 120, 1, false);
    let city_state = (game.players.iter())
        .find(|player| player.is_city_state())
        .unwrap()
        .id;
    game.record_contact(0, city_state);
    game.record_contact(0, 1);
    for (player, may) in [(city_state, false), (1, true)] {
        let order = Action::Denounce { player };
        assert_eq!(game.legal_actions(0).contains(&order), may);
        assert_eq!(game.apply(0, &order).is_ok(), may);
    }
}
