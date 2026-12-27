use super::super::test_support::opt_in_off_in_both_controllers;
use super::*;
use crate::name;

#[test]
fn runaway_embargo_is_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("runaway-denial-embargoes-leading-rivals", |ai| {
        ai.runaway_denial_embargoes_leading_rivals
    });
}

fn runaway_board() -> (Game, u32, u32) {
    let mut g = Game::new_full(2, 24, 16, 79_303, 250, 0, false);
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
    let home = g.found_city_for(0, (6, 6), None);
    let rival_city = g.found_city_for(1, (12, 6), None);
    g.record_contact(0, 1);
    g.players[1]
        .science_projects
        .insert("launch_earth_satellite".to_string());
    (g, home, rival_city)
}

#[test]
fn embargo_penalizes_runaway_trade_route_and_rejects_open_borders_and_frozen_stays_unchanged() {
    let (g, home, rival_city) = runaway_board();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_runaway_denial_embargoes_leading_rivals();

    let stock = AdvancedAi::targeting(VictoryTarget::Science);
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();

    // Off and frozen leave trade-route valuation untouched.
    let base_val = stock.trade_route_destination_value_from(
        &g,
        0,
        Some(home),
        &g.cities[&rival_city],
        GrandStrategy::Science,
    );
    let frozen_val = frozen.trade_route_destination_value_from(
        &g,
        0,
        Some(home),
        &g.cities[&rival_city],
        GrandStrategy::Science,
    );
    assert!((base_val - frozen_val).abs() < 1e-9);

    // Enabled planning seat penalizes routing to the space-launched runaway.
    let embargo_val = ai.trade_route_destination_value_from(
        &g,
        0,
        Some(home),
        &g.cities[&rival_city],
        GrandStrategy::Science,
    );
    assert!(
        embargo_val <= base_val - 50.0,
        "runaway embargo should penalize trade route to leading rival ({embargo_val} vs {base_val})"
    );

    // Incoming Open Borders deal from the runaway is rejected.
    let deal = DiplomaticDeal {
        id: 1,
        from: 1,
        to: 0,
        give_gold: 20.0,
        give_gpt: 0.0,
        request_gold: 0.0,
        request_gpt: 0.0,
        open_borders: true,
        friendship: false,
        peace: false,
        alliance: None,
        joint_war_target: None,
        promise: None,
        demand: false,
        trade: None,
        expires: g.turn + 5,
    };
    let plan = ai.assess(&g, 0);
    assert!(ai.incoming_deal_value(&g, 0, &deal, &plan) < 0.0);
    assert!(frozen.incoming_deal_value(&g, 0, &deal, &plan) > 0.0);
}
