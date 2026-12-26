use super::*;
use crate::game::{Action, GovernorState, Item};
use crate::setup::GameSpeed;
use std::sync::Arc;

fn producing(pop: i32, food: f64, stored: f64) -> (Game, u32) {
    let mut g = Game::new_full(1, 24, 16, 914_371_001, 250, 0, false);
    g.game_speed = GameSpeed::Online;
    let unit = g
        .player_unit_ids(0)
        .into_iter()
        .find(|u| g.units[u].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit }).unwrap();
    let cid = g.player_city_ids(0)[0];
    let job = Item::Unit {
        unit: crate::name!("settler"),
    };
    let cost = g.item_cost_for_city(0, cid, &job);
    let city = g.cities.get_mut(&cid).unwrap();
    city.pop = pop;
    city.food = stored;
    city.production = cost;
    city.queue.push(job);
    // Only the centre pays Food, so removing a worker changes consumption
    // without changing the harvest. Set its total as on a mirrored board.
    city.owned_tiles = vec![city.pos];
    let adjustment = food - g.city_yields(cid).food;
    Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        cid,
        Yields {
            food: adjustment,
            ..Yields::default()
        },
    );
    (g, cid)
}

#[cfg(any())]
fn a_settler_can_regrow_its_citizen_the_turn_it_leaves() {
    // civvis-t11-20261212T012206Z, turn 11 to 12. Seven stored, one
    // earned after training and seven paid. The city still has two people.
    let (mut g, cid) = producing(2, 3.0, 7.0);
    let before = g.city_yields(cid);
    let pressure = g.cities[&cid].atheist_pressure;
    assert_eq!(g.process_city(0, cid), before);
    let c = &g.cities[&cid];
    assert!(c.queue.is_empty());
    assert_eq!(c.production, before.production);
    assert_eq!((c.pop, c.food), (2, 1.0));
    assert_eq!(c.atheist_pressure, pressure + 50.0);
    assert!(g
        .player_unit_ids(0)
        .into_iter()
        .any(|u| g.units[&u].kind == "settler"));
}

#[cfg(any())]
fn growth_uses_the_smaller_city_even_when_it_does_not_regrow() {
    for (food, stored, pop, left) in [
        (4.0, 3.75, 2, 3.75),
        (3.5, 9.5, 2, 9.0),
        // Half a Food short, it goes on to starve: the 7 a lone citizen
        // needs to grow, less that half.
        (3.5, 0.25, 1, 6.5),
    ] {
        let (mut g, cid) = producing(3, food, stored);
        g.process_city(0, cid);
        let c = &g.cities[&cid];
        assert!(c.queue.is_empty());
        assert_eq!((c.pop, c.food), (pop, left));
    }
}

#[cfg(any())]
fn an_unplaced_or_unfinished_settler_cannot_spend_a_citizen() {
    for blocked in [true, false] {
        let (mut g, cid) = producing(2, 3.0, 7.0);
        if blocked {
            let center = g.cities[&cid].pos;
            for pos in std::iter::once(center).chain(g.nbrs(center)) {
                let tile = &g.map.tiles[&pos];
                if g.rules.is_passable(tile) && !g.rules.is_water(tile) {
                    g.spawn_test_unit("builder", 0, pos);
                }
            }
        } else {
            g.cities.get_mut(&cid).unwrap().production = 0.0;
        }
        g.process_city(0, cid);
        let c = &g.cities[&cid];
        assert_eq!(c.queue.len(), 1);
        assert_eq!((c.pop, c.food), (2, 6.0));
    }
}

#[cfg(any())]
fn provision_keeps_the_full_population_food_bill() {
    let (mut g, cid) = producing(2, 3.0, 7.0);
    g.turn = 10;
    g.players[0].governor_roster.insert(
        "magnus".into(),
        GovernorState {
            city: Some(cid),
            assigned_turn: 0,
            disabled_until: 0,
            promotions: ["provision".into()].into_iter().collect(),
        },
    );
    g.sync_governor_cities(0);
    g.process_city(0, cid);
    let c = &g.cities[&cid];
    assert!(c.queue.is_empty());
    assert_eq!((c.pop, c.food), (2, 6.0));
}

#[cfg(any())]
fn a_one_citizen_city_still_waits_for_population() {
    let (mut g, cid) = producing(1, 2.0, 3.0);
    g.process_city(0, cid);
    let c = &g.cities[&cid];
    assert_eq!(c.queue.len(), 1);
    assert_eq!((c.pop, c.food), (1, 3.0));
}
