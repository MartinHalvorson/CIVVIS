//! Unit tests for planning-rules Culture tourism Trade Route coverage,
//! native Trader transfers to uncovered rival markets, and expanded coastal
//! Seaside Resort reservations.

use super::*;
use crate::ai::advanced::VictoryTarget;
use std::sync::Arc;

fn trade_board() -> (Game, u32, u32, u32) {
    let mut g = Game::new_full(2, 48, 16, 94_601, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.at_war.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
        tile.owner_city = None;
    }
    let far_inland = crate::hex::offset_to_axial(4, 8);
    let border_city = crate::hex::offset_to_axial(20, 8);
    let rival_city = crate::hex::offset_to_axial(28, 8);
    g.found_city_for(0, far_inland, None);
    g.found_city_for(0, border_city, None);
    g.found_city_for(1, rival_city, None);
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    g.players[0].techs.insert(crate::name!("foreign_trade"));
    g.players[0].civics.insert(crate::name!("foreign_trade"));
    Arc::make_mut(&mut g.observed_tourism_per_turn).insert(0, 60.0);
    let cids = g.player_city_ids(0);
    let rival_cid = g.player_city_ids(1)[0];
    (g, cids[0], cids[1], rival_cid)
}

#[test]
fn planning_culture_seat_transfers_idle_trader_to_reach_uncovered_rival() {
    let (mut g, far_inland, border_city, rival_cid) = trade_board();
    // Confirm far_inland is beyond land trade range (15 tiles) while border_city
    // reaches rival_cid cleanly.
    assert!(!g.can_establish_trade_route(0, far_inland, rival_cid));
    assert!(g.can_establish_trade_route(0, border_city, rival_cid));

    let trader = g.spawn_test_unit("trader", 0, g.cities[&far_inland].pos);
    let ai = AdvancedAi::targeting(VictoryTarget::Culture);
    assert_eq!(
        ai.trader_transfers_to_culture_market(&g, 0, trader, far_inland, GrandStrategy::Culture),
        Some(border_city),
        "idle Culture Trader out of range should transfer to the border city that reaches the rival"
    );
    assert_eq!(
        ai.planning_culture_route_claim(&g, 0, border_city, GrandStrategy::Culture)
            .map(|(_, dest)| dest),
        Some(rival_cid),
        "from border city, Culture Trader should claim the uncovered rival tourism route"
    );

    let mut frozen = ai.clone();
    frozen.rival_rules_frozen = true;
    assert_eq!(
        frozen.trader_transfers_to_culture_market(
            &g,
            0,
            trader,
            far_inland,
            GrandStrategy::Culture
        ),
        None,
        "frozen rival chair keeps legacy behavior"
    );
    assert_eq!(
        frozen.planning_culture_route_claim(&g, 0, border_city, GrandStrategy::Culture),
        None
    );
}
