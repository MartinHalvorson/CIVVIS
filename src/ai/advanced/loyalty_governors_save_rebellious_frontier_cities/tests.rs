use super::super::test_support::opt_in_off_in_both_controllers;
use super::*;
use crate::name;

#[test]
fn loyalty_governors_is_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("loyalty-governors-save-rebellious-frontier-cities", |ai| {
        ai.loyalty_governors_save_rebellious_frontier_cities
    });
}

fn loyalty_rescue_board() -> (Game, u32) {
    let mut g = Game::new_full(2, 24, 16, 80_303, 250, 0, false);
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
    let frontier = g.found_city_for(0, (14, 6), None);
    g.cities.get_mut(&frontier).unwrap().loyalty = 52.0;
    std::sync::Arc::make_mut(&mut g.observed_city_loyalty_per_turn).insert(frontier, -6.0);
    g.players[0].civics.insert(name!("early_empire"));
    g.players[0].civics.insert(name!("state_workforce"));
    (g, frontier)
}

#[test]
fn rebellious_frontier_appoints_victor_and_frozen_stays_unchanged() {
    let (mut g, frontier) = loyalty_rescue_board();
    assert!(g.governor_titles_available(0) > 0);

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_loyalty_governors_save_rebellious_frontier_cities();

    // Frozen rival chair does nothing.
    let mut frozen_g = g.clone();
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    let plan = frozen.assess(&frozen_g, 0);
    assert!(!frozen.stabilize_rebellious_cities_with_governors(&mut frozen_g, 0, &plan));
    assert!(!frozen_g.players[0].governor_roster.contains_key("victor"));

    // Enabled planning seat appoints Victor directly to the rebellious frontier city.
    let plan = ai.assess(&g, 0);
    assert!(ai.stabilize_rebellious_cities_with_governors(&mut g, 0, &plan));
    assert_eq!(
        g.players[0]
            .governor_roster
            .get("victor")
            .and_then(|st| st.city),
        Some(frontier)
    );
}
