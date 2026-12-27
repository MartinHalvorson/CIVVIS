use super::super::test_support::opt_in_off_in_both_controllers;
use super::*;
use crate::name;

#[test]
fn besieged_frontier_garrison_buy_is_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("besieged-frontier-buys-emergency-garrison-defender", |ai| {
        ai.besieged_frontier_buys_emergency_garrison_defender
    });
}

fn besieged_frontier_board() -> (Game, u32) {
    let mut g = Game::new_full(2, 24, 16, 80_101, 250, 0, false);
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
    let _cap = g.found_city_for(0, (4, 6), None);
    let frontier = g.found_city_for(0, (10, 6), None);
    g.cities.get_mut(&frontier).unwrap().hp = 130;
    g.players[0].techs.insert(name!("archery"));
    g.players[0].gold = 500.0;
    g.players[0].gold_per_turn = 10.0;
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    (g, frontier)
}

#[test]
fn besieged_non_capital_buys_ranged_garrison_and_frozen_stays_unchanged() {
    let (mut g, frontier) = besieged_frontier_board();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_besieged_frontier_buys_emergency_garrison_defender();

    // Frozen rival chair makes no purchase.
    let mut frozen_g = g.clone();
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    assert!(!frozen.buy_emergency_frontier_garrison(&mut frozen_g, 0));
    assert!(frozen_g
        .unit_ids_at(frozen_g.cities[&frontier].pos)
        .is_empty());

    // Enabled planning seat buys an Archer directly into the besieged non-capital city.
    assert!(ai.buy_emergency_frontier_garrison(&mut g, 0));
    let at_city = g.unit_ids_at(g.cities[&frontier].pos);
    assert!(
        at_city.iter().any(|uid| g.units[uid].kind == "archer"),
        "expected ranged garrison bought in besieged frontier city"
    );
}
