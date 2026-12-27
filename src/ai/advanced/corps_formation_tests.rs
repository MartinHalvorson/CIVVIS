//! Unit tests for wide-empire Corps/Armies formation, strategic-upkeep
//! compression, survivor placement, and nearby twin rendezvous
//! (`corps_formation.rs`).

use super::*;

fn wide_empire_board(cities: usize) -> Game {
    let mut g = Game::new_full(2, 48, 24, 96_201, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
    }
    let all: Vec<Pos> = g.map.tiles.values().map(|tile| tile.pos).collect();
    g.players[0].explored.extend(all);
    for i in 0..cities {
        let x = 2 + (i as i32 % 6) * 6;
        let y = 2 + (i as i32 / 6) * 6;
        g.found_city_for(0, (x, y), None);
    }
    g.found_city_for(1, (42, 20), None);
    g.current = 0;
    g.players[0].civics.insert(crate::name!("nationalism"));
    g.players[0].civics.insert(crate::name!("mobilization"));
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    g.board_written();
    g
}

#[test]
fn wide_empire_planning_seat_forms_corps_where_legacy_reserve_blocked_it() {
    let mut g = wide_empire_board(12);
    // 10 total military units across 12 cities: legacy reserve = 12 + 3 = 15,
    // so legacy forms 0 Corps; planning caps reserve at 6 and forms Corps.
    for pos in [
        (3, 18),
        (6, 18),
        (9, 18),
        (12, 18),
        (15, 18),
        (18, 18),
        (21, 18),
        (24, 18),
    ] {
        g.spawn_test_unit("infantry", 0, pos);
    }
    let tank_a = g.spawn_test_unit("tank", 0, (30, 18));
    let tank_b = g.spawn_test_unit("tank", 0, (31, 18));
    g.board_written();

    let mut legacy_board = g.clone();
    AdvancedAi::legacy().advanced_formations(&mut legacy_board, 0);
    assert_eq!(
        legacy_board.units[&tank_a].formation, 0,
        "legacy reserve = cities + 3 blocks all Corps on a 12-city empire with 10 units"
    );

    let planning = AdvancedAi::targeting(VictoryTarget::Domination);
    planning.advanced_formations(&mut g, 0);
    assert!(
        g.units
            .values()
            .any(|u| u.owner == 0 && u.kind == "tank" && u.formation == 1),
        "planning seat must combine adjacent Tanks into a Tank Corps on a 12-city empire"
    );
    assert!(
        !g.units.contains_key(&tank_a) || !g.units.contains_key(&tank_b),
        "one constituent Tank should be consumed into the Corps"
    );
}

#[test]
fn nearby_tanks_two_tiles_apart_step_together_and_merge_same_turn() {
    let mut g = wide_empire_board(4);
    for pos in [(3, 16), (6, 16), (9, 16), (12, 16), (15, 16)] {
        g.spawn_test_unit("infantry", 0, pos);
    }
    let rear_tank = g.spawn_test_unit("tank", 0, (24, 18));
    let front_tank = g.spawn_test_unit("tank", 0, (26, 18));
    g.board_written();

    let planning = AdvancedAi::targeting(VictoryTarget::Domination);
    planning.advanced_formations(&mut g, 0);

    assert!(
        g.units
            .get(&front_tank)
            .is_some_and(|u| u.formation == 1 && u.pos == (26, 18)),
        "rear Tank at distance 2 should step adjacent and merge into a Corps at the forward Tank's tile"
    );
    assert!(!g.units.contains_key(&rear_tank));
}

#[test]
fn strategic_resource_shortage_compresses_oil_units_down_to_relief_reserve() {
    let mut g = wide_empire_board(6);
    // Only 5 military units (below ordinary reserve 6), with 0 Oil stockpile:
    // combining two Tanks halves Oil upkeep so planning merges them down to 4 bodies.
    for pos in [(3, 16), (6, 16), (9, 16)] {
        g.spawn_test_unit("infantry", 0, pos);
    }
    let tank_a = g.spawn_test_unit("tank", 0, (20, 18));
    let tank_b = g.spawn_test_unit("tank", 0, (21, 18));
    g.players[0]
        .strategic_resources
        .insert(crate::name!("oil"), 0.0);
    g.board_written();

    let planning = AdvancedAi::targeting(VictoryTarget::Culture);
    planning.advanced_formations(&mut g, 0);

    assert!(
        g.units
            .values()
            .any(|u| u.owner == 0 && u.kind == "tank" && u.formation == 1),
        "oil-starved Tanks must combine into a Corps to halve strategic upkeep"
    );
    assert!(!g.units.contains_key(&tank_a) || !g.units.contains_key(&tank_b));
}
