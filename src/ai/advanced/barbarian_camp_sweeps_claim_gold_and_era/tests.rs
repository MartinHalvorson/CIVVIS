use super::super::test_support::opt_in_off_in_both_controllers;
use super::*;
use crate::name;

#[test]
fn barbarian_camp_sweeps_is_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("barbarian-camp-sweeps-claim-gold-and-era", |ai| {
        ai.barbarian_camp_sweeps_claim_gold_and_era
    });
}

fn sweep_board() -> (Game, u32, Pos) {
    let mut g = Game::new_full(2, 24, 16, 77_101, 250, 0, false);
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
    let camp = (9, 6);
    g.barb_camps.insert(camp, 1);
    for pos in g.wdisk((7, 6), 5) {
        g.players[0].explored.insert(pos);
    }
    let soldier = g.spawn_test_unit("warrior", 0, (7, 6));
    g.turn = 20;
    (g, soldier, camp)
}

#[test]
fn peacetime_sweep_advances_idle_soldier_onto_nearby_camp_and_frozen_stays_unchanged() {
    let (mut g, soldier, camp) = sweep_board();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_barbarian_camp_sweeps_claim_gold_and_era();

    // Off / frozen stays a strict no-op.
    let mut frozen_g = g.clone();
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    let mut field = frozen.danger_field(&frozen_g, 0, false);
    assert_eq!(
        frozen.sweep_nearby_barbarian_camps(&mut frozen_g, 0, &mut field),
        0
    );
    assert_eq!(frozen_g.units[&soldier].pos, (7, 6));

    // Enabled planning seat advances onto/toward the camp.
    let mut field = ai.danger_field(&g, 0, false);
    let sweeps = ai.sweep_nearby_barbarian_camps(&mut g, 0, &mut field);
    assert_eq!(sweeps, 1);
    assert!(
        g.wdist(g.units[&soldier].pos, camp) < g.wdist((7, 6), camp),
        "soldier should step strictly closer to the camp"
    );
}

#[test]
fn peacetime_sweep_stands_down_during_major_war() {
    let (mut g, soldier, _) = sweep_board();
    g.at_war.insert((0, 1));
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_barbarian_camp_sweeps_claim_gold_and_era();
    let mut field = ai.danger_field(&g, 0, false);
    assert_eq!(ai.sweep_nearby_barbarian_camps(&mut g, 0, &mut field), 0);
    assert_eq!(g.units[&soldier].pos, (7, 6));
}
