use super::super::test_support::opt_in_off_in_both_controllers;
use super::*;
use crate::name;

#[test]
fn settlers_keep_escort_is_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("settlers-keep-escort-near-hostiles-and-camps", |ai| {
        ai.settlers_keep_escort_near_hostiles_and_camps
    });
}

#[test]
fn settler_holds_for_catching_up_guard_near_explored_camp_and_bounds_wait() {
    let mut g = Game::new_full(2, 24, 16, 78_404, 250, 0, false);
    g.units.clear();
    g.barb_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
    }
    let _cap = g.found_city_for(0, (5, 5), None);
    let camp = (11, 5);
    g.barb_camps.insert(camp, 1);
    g.players[0].explored.insert(camp);

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_settlers_keep_escort_near_hostiles_and_camps();

    // Guard 2 tiles behind, camp 3 tiles ahead, waited 0 -> holds!
    assert!(ai.settler_holds_for_nearby_guard(&g, 0, (8, 5), (6, 5), 0));
    // Guard 2 tiles behind, waited 2 -> bounded, releases!
    assert!(!ai.settler_holds_for_nearby_guard(&g, 0, (8, 5), (6, 5), 2));
    // Guard too far (5 tiles behind) -> does not hold!
    assert!(!ai.settler_holds_for_nearby_guard(&g, 0, (10, 5), (5, 5), 0));

    // Frozen rival stays false.
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    assert!(!frozen.settler_holds_for_nearby_guard(&g, 0, (8, 5), (6, 5), 0));
}
