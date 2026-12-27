use super::super::test_support::opt_in_off_in_both_controllers;
use super::*;
use crate::name;

#[test]
fn safe_trade_routes_is_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("route-safety-dodges-hostile-plunder", |ai| {
        ai.route_safety_dodges_hostile_plunder
    });
}

#[test]
fn visible_barbarian_along_corridor_penalizes_route_while_frozen_stays_unchanged() {
    let mut g = Game::new_full(2, 24, 16, 81_404, 250, 0, false);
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
    let home = g.found_city_for(0, (6, 8), None);
    let safe_dest = g.found_city_for(0, (6, 4), None);
    let risky_dest = g.found_city_for(0, (12, 8), None);

    // Place a visible barbarian warrior directly along the corridor (9, 8) and
    // reveal it with a nearby friendly scout.
    let barb_pid = g
        .players
        .iter()
        .find(|p| p.is_barbarian)
        .map(|p| p.id)
        .expect("barbarian player");
    let _scout = g.spawn_unit(0, "scout", (8, 8));
    let _raider = g.spawn_unit(barb_pid, "warrior", (9, 8));
    g.board_written();

    let stock = AdvancedAi::targeting(VictoryTarget::Science);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_route_safety_dodges_hostile_plunder();
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();

    let base_risky = stock.trade_route_destination_value_from(
        &g,
        0,
        Some(home),
        &g.cities[&risky_dest],
        GrandStrategy::Science,
    );
    let frozen_risky = frozen.trade_route_destination_value_from(
        &g,
        0,
        Some(home),
        &g.cities[&risky_dest],
        GrandStrategy::Science,
    );
    assert!((base_risky - frozen_risky).abs() < 1e-9);

    let safe_val = ai.trade_route_destination_value_from(
        &g,
        0,
        Some(home),
        &g.cities[&safe_dest],
        GrandStrategy::Science,
    );
    let risky_val = ai.trade_route_destination_value_from(
        &g,
        0,
        Some(home),
        &g.cities[&risky_dest],
        GrandStrategy::Science,
    );
    assert!(
        risky_val <= base_risky - 25.0,
        "corridor barbarian should penalize risky route ({risky_val} vs {base_risky})"
    );
    assert!(
        safe_val > risky_val,
        "safe domestic route ({safe_val}) should outrank barbarian-infested corridor ({risky_val})"
    );
}
