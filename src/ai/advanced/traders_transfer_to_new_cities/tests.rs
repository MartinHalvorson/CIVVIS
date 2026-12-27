use super::*;
use crate::ai::Controller;

fn setup_young_city_transfer_game() -> (Game, u32, u32, u32) {
    let mut g = Game::new_with_seed(910_404, 2, 24, 16);
    g.turn = 35;
    g.players[0].gold = 120.0;
    g.players[0].gold_per_turn = 12.0;
    g.players[0].civics.insert(crate::name!("foreign_trade"));
    let cap = g.player_city_ids(0)[0];
    let cap_pos = g.cities[&cap].pos;
    g.cities.get_mut(&cap).unwrap().pop = 7;
    // Add districts in the capital so domestic routes into it pay strong Food+Prod.
    let mut nbrs = g
        .nbrs(cap_pos)
        .into_iter()
        .filter(|p| g.map.get(*p).is_some_and(|t| !t.is_water() && !t.mountain));
    if let Some(p1) = nbrs.next() {
        g.cities
            .get_mut(&cap)
            .unwrap()
            .districts
            .insert(crate::name!("industrial_zone"), p1);
    }
    if let Some(p2) = nbrs.next() {
        g.cities
            .get_mut(&cap)
            .unwrap()
            .districts
            .insert(crate::name!("government_plaza"), p2);
    }
    let young_pos = (0..g.map.width)
        .flat_map(|x| (0..g.map.height).map(move |y| (x, y)))
        .find(|&p| {
            let d = g.wdist(p, cap_pos);
            (4..=8).contains(&d)
                && g.map.get(p).is_some_and(|t| !t.is_water() && !t.mountain)
                && g.city_at(p).is_none()
        })
        .unwrap();
    let young = g.found_city_for(0, young_pos, Some("Outpost".to_string()));
    g.cities.get_mut(&young).unwrap().pop = 1;
    let uid = g.spawn_unit("trader", 0, cap_pos);
    (g, cap, young, uid)
}

#[test]
fn off_by_default_and_frozen_parity() {
    let (g, cap, _, uid) = setup_young_city_transfer_game();
    let off = AdvancedAi::new();
    assert_eq!(
        off.trader_transfers_to_new_city(&g, 0, uid, cap, GrandStrategy::Expansion),
        None
    );

    let mut frozen = AdvancedAi::legacy();
    frozen.enable_traders_transfer_to_new_cities();
    assert_eq!(
        frozen.trader_transfers_to_new_city(&g, 0, uid, cap, GrandStrategy::Expansion),
        None
    );
}

#[test]
fn transfers_idle_trader_to_young_frontier_and_respects_turn_cap() {
    let (mut g, cap, young, uid) = setup_young_city_transfer_game();
    let mut ai = AdvancedAi::new();
    ai.enable_traders_transfer_to_new_cities();
    assert!(ai.young_city_needs_bootstrap_trader(&g, 0, young, Some(uid)));
    assert_eq!(
        ai.trader_transfers_to_new_city(&g, 0, uid, cap, GrandStrategy::Expansion),
        Some(young)
    );

    // Late-game turn cap turns off young-city transfers.
    g.turn = 160;
    assert_eq!(
        ai.trader_transfers_to_new_city(&g, 0, uid, cap, GrandStrategy::Expansion),
        None
    );
}
