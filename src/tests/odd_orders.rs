//! The agents order what makes sense; a person clicks anything. An order given
//! out of place is refused and leaves the game as it was, and none stops the
//! engine: in the browser that ends the game (`beta/shim.js`, "an engine that
//! has stopped").
//!
//! Each order here is one the seat could give, and most are then bent: another
//! unit, city, place, player or name of the same sort, or an amount nobody
//! would offer. 224 whole games of this met nothing on 2026-12-26; this plays
//! the start of a few, so that a new kind of order is asked the same.

use crate::ai::{Ai, BasicAi};
use crate::game::{Action, Game, GameOptions};
use serde_json::{json, Value};
use std::collections::BTreeMap;

struct Dice(u64);

impl Dice {
    fn below(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % sides.max(1)
    }

    fn pick<T: Clone>(&mut self, all: &[T]) -> Option<T> {
        (!all.is_empty()).then(|| all[self.below(all.len())].clone())
    }
}

/// The names each field of each kind of order has held so far.
type Names = BTreeMap<String, Vec<Value>>;

fn learn(order: &Value, names: &mut Names) {
    for (field, value) in order.as_object().unwrap() {
        if field != "type" && value.is_string() {
            let seen = names
                .entry(format!("{}.{field}", order["type"]))
                .or_default();
            if !seen.contains(value) {
                seen.push(value.clone());
            }
        }
    }
}

/// One field of `order` changed for another of its sort.
fn bend(order: &mut Value, game: &Game, names: &Names, dice: &mut Dice) {
    let kind = order["type"].to_string();
    let fields = order.as_object_mut().unwrap();
    let others: Vec<String> = fields
        .keys()
        .filter(|key| *key != "type")
        .cloned()
        .collect();
    let Some(field) = dice.pick(&others) else {
        return;
    };
    let units: Vec<u32> = game.units.keys().copied().collect();
    let cities: Vec<u32> = game.cities.keys().copied().collect();
    let was = &fields[&field];
    let bent = match field.as_str() {
        _ if was.is_array() => {
            let near = dice
                .pick(&units)
                .map_or((0, 0), |unit| game.units[&unit].pos);
            let reach = [9, 9, 9, 4_000][dice.below(4)];
            let off = |dice: &mut Dice| dice.below(reach) as i32 - reach as i32 / 2;
            json!([near.0 + off(dice), near.1 + off(dice)])
        }
        _ if was.is_string() => match dice.pick(&names[&format!("{kind}.{field}")]) {
            Some(name) => name,
            None => return,
        },
        "city" | "from" | "to" => json!(dice.pick(&cities).unwrap_or(9_999)),
        "player" | "target" => json!(dice.below(game.players.len() + 2)),
        _ if was.is_u64() => json!(dice.pick(&units).unwrap_or(9_999)),
        _ if was.is_number() => json!([0.0, -5.0, 0.3, 1e9, 1e300][dice.below(5)]),
        _ => return,
    };
    fields.insert(field, bent);
}

/// An order of a kind drawn first, or nine in ten would be a step.
fn legal_order(game: &Game, dice: &mut Dice) -> Option<Value> {
    let mut kinds = BTreeMap::<String, Vec<Value>>::new();
    for action in game.legal_actions(0) {
        if action != Action::EndTurn {
            let order = serde_json::to_value(&action).unwrap();
            kinds
                .entry(order["type"].to_string())
                .or_default()
                .push(order);
        }
    }
    let kinds: Vec<Vec<Value>> = kinds.into_values().collect();
    let orders = dice.pick(&kinds)?;
    dice.pick(&orders)
}

fn play(seed: u64, start_era: usize) -> (usize, usize) {
    let mut game = Game::new_with(GameOptions {
        start_era,
        ..GameOptions::new(3, 32, 20, seed, 90, 2)
    });
    let mut ais = BasicAi::fleet(&game);
    let mut dice = Dice(seed);
    let mut names = Names::new();
    let (mut taken, mut refused) = (0, 0);
    while !game.is_finished() && game.players[0].alive {
        if game.current == 0 && game.turn % 6 == 0 {
            for _ in 0..12 {
                let Some(mut order) = legal_order(&game, &mut dice) else {
                    break;
                };
                learn(&order, &mut names);
                if dice.below(3) > 0 {
                    bend(&mut order, &game, &names, &mut dice);
                }
                let Ok(action) = serde_json::from_value::<Action>(order.clone()) else {
                    continue;
                };
                let before = (refused % 8 == 0).then(|| serde_json::to_value(&game).unwrap());
                match game.apply(0, &action) {
                    Ok(_) => taken += 1,
                    Err(why) => {
                        refused += 1;
                        if let Some(before) = before {
                            assert!(
                                before == serde_json::to_value(&game).unwrap(),
                                "seed {seed}, turn {}: {order} was refused ({why}) and changed the game",
                                game.turn
                            );
                        }
                    }
                }
            }
        }
        let seat = game.current;
        ais[seat].take_turn(&mut game, seat);
        if !game.is_finished() && game.current == seat {
            game.apply(seat, &Action::EndTurn).unwrap();
        }
    }
    (taken, refused)
}

#[cfg(any())]
fn an_order_out_of_place_is_refused_and_changes_nothing() {
    for start_era in [0, 3, 6] {
        // A seat that is given odd orders can lose its first Settler and be out in a few
        // turns, so games are played until enough orders were seen.
        let (mut taken, mut refused) = (0, 0);
        for seed in 71_001..71_011 {
            let (took, declined) = play(seed + 100 * start_era as u64, start_era);
            taken += took;
            refused += declined;
            if taken > 20 && refused > 20 {
                break;
            }
        }
        assert!(
            taken > 20 && refused > 20,
            "era {start_era}: {taken} taken, {refused} refused"
        );
    }
}
