use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;

#[test]
fn trade_routes_price_policies_bonuses_and_jumpstarts_is_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("trade-routes-price-policies-bonuses-and-jumpstarts", |ai| {
        ai.trade_routes_price_policies_bonuses_and_jumpstarts
    });
}

#[test]
fn democracy_allied_suzerain_and_kumasi_bonuses_lift_route_value() {
    let mut g = Game::new_full(2, 24, 16, 7401, 200, 0, false);
    let p0_pos = g
        .units
        .values()
        .find(|u| u.owner == 0 && u.kind == "settler")
        .map(|u| u.pos)
        .expect("p0 settler");
    let origin = g.found_city_for(0, p0_pos, None);

    // Add a City-State we are Suzerain of (Kumasi) with a city.
    let cs_id = g.players.len();
    let mut cs = g.players[1].clone();
    cs.id = cs_id;
    cs.is_minor = true;
    cs.is_barbarian = false;
    cs.alive = true;
    cs.civ = "Kumasi".to_string();
    g.players.push(cs);
    g.players[0].envoys.push((cs_id, 3));

    let cs_pos = g
        .units
        .values()
        .find(|u| u.owner == 1 && u.kind == "settler")
        .map(|u| u.pos)
        .expect("p1 settler");
    let dest = g.found_city_for(cs_id, cs_pos, None);

    // Give player 0 Democracy (allied/suzerain +4 Food, +4 Production) and
    // a Campus in origin so Kumasi (+2 Cul/+1 Gold per origin specialty district) fires too.
    g.players[0].government = Some("democracy".to_string());
    if let Some(tile_pos) = g.cities[&origin].owned_tiles.first().copied() {
        g.cities
            .get_mut(&origin)
            .unwrap()
            .districts
            .insert(crate::name!("campus"), tile_pos);
    }

    let base_yields = g.trade_route_yields(0, dest);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    assert_eq!(
        ai.trade_route_policy_and_jumpstart_bonus(
            &g,
            0,
            Some(origin),
            &g.cities[&dest],
            GrandStrategy::Science,
            false,
            base_yields,
        ),
        0.0
    );

    ai.enable_trade_routes_price_policies_bonuses_and_jumpstarts();
    let bonus = ai.trade_route_policy_and_jumpstart_bonus(
        &g,
        0,
        Some(origin),
        &g.cities[&dest],
        GrandStrategy::Science,
        false,
        base_yields,
    );
    assert!(
        bonus > 15.0,
        "Democracy suzerain (+4F/+4P) + Kumasi bonus must lift route valuation, got {bonus}"
    );

    // Frozen/legacy parity: must read 0.0.
    ai.rival_rules_frozen = true;
    assert_eq!(
        ai.trade_route_policy_and_jumpstart_bonus(
            &g,
            0,
            Some(origin),
            &g.cities[&dest],
            GrandStrategy::Science,
            false,
            base_yields,
        ),
        0.0
    );
}

#[test]
fn young_frontier_city_gets_domestic_jumpstart_even_when_observed_present() {
    let mut g = Game::new_full(2, 24, 16, 7402, 200, 0, false);
    let p0_pos = g
        .units
        .values()
        .find(|u| u.owner == 0 && u.kind == "settler")
        .map(|u| u.pos)
        .expect("p0 settler");
    let hub = g.found_city_for(0, p0_pos, None);
    let frontier_pos = g
        .map
        .tiles
        .keys()
        .copied()
        .find(|&pos| g.wdist(pos, p0_pos) == 5 && g.rules.is_passable(&g.map.tiles[&pos]))
        .expect("frontier tile");
    let frontier = g.found_city_for(0, frontier_pos, None);
    g.cities.get_mut(&frontier).unwrap().pop = 2;

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_trade_routes_price_policies_bonuses_and_jumpstarts();
    let domestic_yields = Yields {
        food: 3.0,
        production: 3.0,
        ..Yields::default()
    };
    let bonus = ai.trade_route_policy_and_jumpstart_bonus(
        &g,
        0,
        Some(frontier),
        &g.cities[&hub],
        GrandStrategy::Science,
        true,
        domestic_yields,
    );
    assert!(
        bonus > 14.0,
        "pop-2 frontier city must get domestic Food+Prod jumpstart even with observed host yields, got {bonus}"
    );
}
