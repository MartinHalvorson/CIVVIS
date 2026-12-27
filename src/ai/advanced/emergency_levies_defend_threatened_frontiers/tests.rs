use super::super::test_support::opt_in_off_in_both_controllers;
use super::*;
use crate::name;

#[test]
fn emergency_levies_is_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("emergency-levies-defend-threatened-frontiers", |ai| {
        ai.emergency_levies_defend_threatened_frontiers
    });
}

fn emergency_levy_board() -> (Game, usize) {
    let mut g = Game::new_full(2, 28, 16, 80_202, 250, 4, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
    }
    g.board_written();
    let _cap = g.found_city_for(0, (6, 6), None);
    let _rival = g.found_city_for(1, (16, 6), None);
    let cs = g
        .players
        .iter()
        .find(|p| p.is_city_state() && p.alive)
        .map(|p| p.id)
        .expect("city-state seat");
    for cid in g.player_city_ids(cs) {
        g.cities.remove(&cid);
    }
    let _cs_city = g.found_city_for(cs, (10, 6), None);
    g.record_contact(0, 1);
    g.record_contact(0, cs);
    g.players[0].envoys = vec![(cs, 3)];
    g.players[0].gold = 900.0;
    g.players[0].gold_per_turn = 20.0;
    g.spawn_test_unit("warrior", 0, (6, 7));
    for pos in [(15, 6), (15, 7), (14, 6), (14, 7)] {
        g.spawn_test_unit("knight", 1, pos);
    }
    for pos in [(10, 7), (11, 6), (11, 7)] {
        g.spawn_test_unit("swordsman", cs, pos);
    }
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    g.board_written();
    (g, cs)
}

#[test]
fn outgunned_science_seat_levies_nearby_city_state_and_frozen_stays_unchanged() {
    let (mut g, cs) = emergency_levy_board();
    assert!(g.levy_cost(0, cs).is_some());

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_emergency_levies_defend_threatened_frontiers();

    // Frozen rival chair does not levy.
    let mut frozen_g = g.clone();
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    let plan = frozen.assess(&frozen_g, 0);
    assert!(!frozen.levy_emergency_frontier_defense(&mut frozen_g, 0, &plan));

    // Enabled Science planning seat levies nearby Suzerain immediately.
    let plan = ai.assess(&g, 0);
    assert!(ai.levy_emergency_frontier_defense(&mut g, 0, &plan));
    assert!(
        g.units
            .values()
            .any(|u| u.owner == 0 && u.levied_from == Some(cs)),
        "expected levied City-State units under our command"
    );
}
