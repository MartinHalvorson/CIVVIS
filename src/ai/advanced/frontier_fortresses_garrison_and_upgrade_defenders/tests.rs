use super::super::test_support::opt_in_off_in_both_controllers;
use super::*;
use crate::name;

#[test]
fn frontier_fortresses_is_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("frontier-fortresses-garrison-and-upgrade-defenders", |ai| {
        ai.frontier_fortresses_garrison_and_upgrade_defenders
    });
}

fn fortress_board() -> (Game, u32, u32) {
    let mut g = Game::new_full(2, 24, 16, 78_202, 250, 0, false);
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
    let cid = g.found_city_for(0, (6, 6), None);
    let _rival_cid = g.found_city_for(1, (14, 6), None);
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.players[0].techs.insert(name!("archery"));
    g.players[0].techs.insert(name!("machinery"));
    g.players[0].gold = 600.0;
    g.players[0].gold_per_turn = 25.0;
    let archer = g.spawn_test_unit("archer", 0, (7, 6));
    for pos in [(14, 7), (13, 6), (13, 7), (15, 6)] {
        g.spawn_test_unit("knight", 1, pos);
    }
    (g, cid, archer)
}

#[test]
fn frontier_fortresses_upgrades_archer_and_garrisons_frontier_city() {
    let (mut g, cid, archer) = fortress_board();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_frontier_fortresses_garrison_and_upgrade_defenders();

    // Frozen chair stays a strict no-op.
    let mut frozen_g = g.clone();
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    let plan = frozen.assess(&frozen_g, 0);
    assert_eq!(
        frozen.frontier_fortress_upgrade_defenders(&mut frozen_g, 0, &plan),
        0
    );
    let mut field = frozen.danger_field(&frozen_g, 0, false);
    assert!(!frozen.garrison_frontier_fortresses(&mut frozen_g, 0, &plan, &mut field));
    assert_eq!(frozen_g.units[&archer].kind, "archer");

    // Enabled planning seat upgrades the Archer to a Crossbowman above the 120g floor.
    let plan = ai.assess(&g, 0);
    assert_eq!(ai.frontier_fortress_upgrade_defenders(&mut g, 0, &plan), 1);
    assert_eq!(g.units[&archer].kind, "crossbowman");

    // Restore full fresh-turn action state after upgrading and verify garrisoning.
    {
        let u = g.units.get_mut(&archer).unwrap();
        u.moves_left = 2.0;
        u.attacks_left = 1;
        u.acted = false;
        u.moved = false;
    }
    g.board_written();
    let mut field = ai.danger_field(&g, 0, false);
    assert!(ai.garrison_frontier_fortresses(&mut g, 0, &plan, &mut field));
    assert_eq!(g.units[&archer].pos, g.cities[&cid].pos);
}
