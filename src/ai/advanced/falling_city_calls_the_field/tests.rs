use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;

const CITY: Pos = (10, 10);

/// Our capital at (2,10) and our second city at (10,10) with an Archer in
/// it, two Swordsmen of a power at war beside it, and three Warriors of ours
/// in the field six tiles away.
fn siege() -> (Game, u32, Vec<u32>) {
    let mut g = Game::new_full(2, 40, 24, 742_169, 250, 0, false);
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    g.barb_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.resource = None;
        tile.feature = None;
        tile.hills = false;
        tile.river_edges = [false; 6];
    }
    g.found_city_for(0, (2, 10), None);
    let city = g.found_city_for(0, CITY, None);
    g.found_city_for(1, (24, 10), None);
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    g.host_observed = std::sync::Arc::new(g.wdisk(CITY, 12).into_iter().collect());
    g.current = 0;
    g.turn = 70;
    g.at_war.insert((0, 1));
    g.spawn_test_unit("archer", 0, CITY);
    g.spawn_test_unit("swordsman", 1, (11, 10));
    g.spawn_test_unit("swordsman", 1, (11, 9));
    let field = [(4, 12), (5, 11), (4, 11)]
        .map(|pos| g.spawn_test_unit("warrior", 0, pos))
        .to_vec();
    for uid in &field {
        let distance = g.wdist(g.units[uid].pos, CITY);
        assert!((HOLD_RADIUS + 1..=FIELD_CALL_TILES).contains(&distance));
    }
    (g, city, field)
}

fn seat(on: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_defend_force_holds_the_city_2();
    if on {
        ai.enable_falling_city_calls_the_field();
    }
    ai
}

fn called(ai: &AdvancedAi, g: &Game, city: u32) -> BTreeSet<u32> {
    ai.field_called_to(g, 0, city, CITY, &[(city, CITY)])
}

#[test]
fn the_gene_ships_off_and_is_registered() {
    opt_in_off_in_both_controllers("falling-city-calls-the-field", |ai| {
        ai.falling_city_calls_the_field
    });
}

#[test]
fn a_falling_city_draws_the_field_and_the_hold_marches_it() {
    let (g, city, field) = siege();
    assert!(called(&seat(false), &g, city).is_empty());
    for on in [false, true] {
        let mut board = g.clone();
        let mut ai = seat(on);
        ai.hold_the_cities(&mut board, 0, &BTreeSet::new());
        for uid in &field {
            let before = g.wdist(g.units[uid].pos, CITY);
            let after = board.wdist(board.units[uid].pos, CITY);
            assert_eq!(after < before, on, "{uid}: {before} -> {after}, on {on}");
        }
    }
}

#[test]
fn a_safe_city_calls_nobody() {
    let (mut g, city, _) = siege();
    let far: Vec<u32> = g
        .units
        .values()
        .filter(|unit| unit.owner == 1)
        .map(|unit| unit.id)
        .collect();
    for uid in far {
        g.remove_unit(uid);
    }
    assert!(called(&seat(true), &g, city).is_empty());
}

#[test]
fn a_garrison_a_wounded_soldier_and_another_held_citys_men_stay() {
    let (mut g, city, field) = siege();
    let ai = seat(true);
    assert!(field.iter().all(|uid| called(&ai, &g, city).contains(uid)));

    g.units.get_mut(&field[0]).unwrap().hp = FIELD_CALL_HP - 1;
    assert!(!called(&ai, &g, city).contains(&field[0]));

    let capital = (2, 10);
    let guard = g.spawn_test_unit("warrior", 0, capital);
    assert_eq!(g.wdist(capital, CITY), FIELD_CALL_TILES);
    assert!(!called(&ai, &g, city).contains(&guard));

    // The capital is held this turn too: whoever is within its own hold's
    // radius is its own.
    let home = g.city_at(capital).unwrap();
    let both = ai.field_called_to(&g, 0, city, CITY, &[(city, CITY), (home, capital)]);
    for uid in &field {
        if g.wdist(g.units[uid].pos, capital) <= HOLD_RADIUS {
            assert!(!both.contains(uid));
        }
    }
}
