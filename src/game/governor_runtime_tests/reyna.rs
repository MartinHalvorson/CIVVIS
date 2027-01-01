//! Exercise the league's Merchant titles independently from stock Reyna.

use super::*;

fn capital(base_ruleset: BaseRuleset) -> (Game, u32, Vec<Pos>) {
    let mut game = Game::new_with(GameOptions {
        base_ruleset,
        barbarians: false,
        ..GameOptions::new(2, 40, 24, 91782, 200, 0)
    });
    game.players[0].civ = "Rome".into();
    game.players[0]
        .counters
        .insert("district_governor_titles".into(), 10);
    let id = found_capital(&mut game, 0);
    let city = &game.cities[&id];
    let sites = city
        .owned_tiles
        .iter()
        .copied()
        .filter(|p| *p != city.pos)
        .collect();
    game.turn = 10;
    game.do_appoint_governor(0, "reyna", id).unwrap();
    game.turn += 4;
    assert!(game.governor_established(0, "reyna"));
    (game, id, sites)
}

fn promote(g: &mut Game, title: &str) {
    g.do_promote_governor(0, "reyna", title).unwrap();
}

#[test]
fn harbormaster_counts_the_pair_in_one_post_and_while_both_work() {
    let (mut g, id, sites) = capital(BaseRuleset::Bbg);
    g.players[0].civics.insert(crate::name!("foreign_trade"));
    let base = g.trade_capacity(0);
    promote(&mut g, "harbormaster");
    set_district(&mut g, id, sites[0], "commercial_hub");
    set_district(&mut g, id, sites[1], "harbor");
    g.cities
        .get_mut(&id)
        .unwrap()
        .buildings
        .push(crate::name!("market"));
    assert_eq!(g.trade_capacity(0), base + 1);
    let lighthouse = crate::name!("lighthouse");
    g.cities.get_mut(&id).unwrap().buildings.push(lighthouse);
    assert_eq!(g.trade_capacity(0), base + 2);
    promote(&mut g, "tax_collector");
    assert_eq!(g.trade_capacity(0), base + 3);
    g.cities
        .get_mut(&id)
        .unwrap()
        .pillaged_buildings
        .insert(lighthouse);
    assert_eq!(g.trade_capacity(0), base + 2);
    g.players[0]
        .governor_roster
        .get_mut("reyna")
        .unwrap()
        .disabled_until = g.turn + 1;
    assert_eq!(g.trade_capacity(0), base + 1);
    Arc::make_mut(&mut g.observed_trade_capacity).insert(0, 7);
    assert_eq!(g.trade_capacity(0), 7);
}

#[test]
fn forestry_pays_breathtaking_or_unimproved_feature_once() {
    let (mut g, id, sites) = capital(BaseRuleset::CplPractice);
    let pos = sites[0];
    promote(&mut g, "forestry_management");
    assert!(g.governor_effect(0, id, "appeal") > 0.0);
    for (appeal, woods, farm, amount) in [
        (3, false, false, 0.0),
        (3, true, false, 2.0),
        (4, true, false, 2.0),
        (4, false, true, 2.0),
        (3, false, true, 0.0),
    ] {
        let t = g.map.tiles.get_mut(&pos).unwrap();
        t.terrain = crate::name!("grassland");
        t.feature = woods.then_some(crate::name!("forest"));
        t.improvement = farm.then_some(crate::name!("farm"));
        t.resource = None;
        Arc::make_mut(&mut g.observed_appeal).insert(pos, appeal);
        let mut bare = g.clone();
        bare.players[0].governor_roster.clear();
        let gold = |game: &Game| game.player_tile_yields(0, pos, &game.map.tiles[&pos]).gold;
        assert_eq!(gold(&g) - gold(&bare), amount);
    }
}

#[test]
fn foreign_exchange_counts_each_foreign_arrival_and_crossing_once() {
    let (mut g, home, _) = capital(BaseRuleset::CplPractice);
    let abroad = found_capital(&mut g, 1);
    promote(&mut g, "harbormaster");
    promote(&mut g, "tax_collector");
    assert!(g
        .do_promote_governor(0, "reyna", "renewable_subsidizer")
        .is_err());
    let center = g.cities[&home].pos;
    // One route crosses Reyna's city. A second one ends there. A domestic
    // arrival observed by the host must not raise either bonus.
    g.routes.push(TradeRoute {
        owner: 1,
        origin: abroad,
        dest: home,
        ends: g.turn + 10,
    });
    g.route_ways.push(RouteWay {
        trader: None,
        origin: abroad,
        dest: home,
        tiles: vec![center],
        share: 0,
    });
    Arc::make_mut(&mut g.observed_incoming_route_deltas).insert(home, (0, 1));
    let check = |game: &Game, count: f64| {
        let before = game.city_yields(home);
        let mut better = game.clone();
        promote(&mut better, "foreign_exchange");
        let after = better.city_yields(home);
        let want = count * game.amenity_yield_mult(&game.cities[&home]);
        assert!((after.science - before.science - want).abs() < 1e-8);
        assert!((after.culture - before.culture - want).abs() < 1e-8);
    };
    check(&g, 1.0);
    let beyond = g.found_city_for(1, (26, 20), None);
    g.routes.push(TradeRoute {
        owner: 1,
        origin: abroad,
        dest: beyond,
        ends: g.turn + 10,
    });
    g.route_ways.push(RouteWay {
        trader: None,
        origin: abroad,
        dest: beyond,
        tiles: vec![center, g.cities[&beyond].pos],
        share: 0,
    });
    check(&g, 2.0);
    g.players[0].techs.insert(crate::name!("economics"));
    check(&g, 4.0);
}

#[test]
fn contractor_combines_with_the_suguba_only_on_eligible_faith_purchases() {
    let (mut g, id, sites) = capital(BaseRuleset::Bbg);
    g.players[0].civ = "Mali".into();
    g.players[0].techs.insert(crate::name!("currency"));
    g.players[0].techs.insert(crate::name!("pottery"));
    g.players[0].faith = 1000.0;
    set_district(&mut g, id, sites[0], "suguba");
    promote(&mut g, "harbormaster");
    promote(&mut g, "tax_collector");
    let item = Item::Building {
        building: crate::name!("market"),
    };
    let basis = g.building_price_basis(0, id, &item) * 2.0;
    let market = |game: &Game| game.building_faith_purchase_cost(0, id, "market");
    assert_eq!(market(&g), Some(Game::round_purchase_cost(basis * 0.9)));
    promote(&mut g, "contractor");
    let reduced = Game::round_purchase_cost(basis * 0.4);
    assert_eq!(market(&g), Some(reduced));
    assert_eq!(g.building_faith_purchase_cost(0, id, "granary"), None);
    g.do_buy_building(0, id, "market", "faith").unwrap();
    assert_eq!(g.players[0].faith, 1000.0 - reduced);
}

#[test]
fn contractor_halves_modeled_support_and_building_costs_and_keeps_host_quotes() {
    let (mut g, id, _) = capital(BaseRuleset::Bbg);
    g.players[0].techs.insert(crate::name!("pottery"));
    g.players[0].techs.insert(crate::name!("masonry"));
    g.players[0].gold = 2000.0;
    promote(&mut g, "forestry_management");
    promote(&mut g, "tax_collector");
    let ram = |game: &Game| {
        game.unit_purchase_cost(0, id, "battering_ram", "gold")
            .unwrap()
    };
    let granary = |game: &Game| game.building_gold_purchase_cost(0, id, "granary").unwrap();
    let builder = |game: &Game| game.unit_purchase_cost(0, id, "builder", "gold").unwrap();
    let full = (ram(&g), granary(&g), builder(&g));
    promote(&mut g, "contractor");
    assert_eq!(ram(&g), Game::round_purchase_cost(full.0 / 2.0));
    assert_eq!(granary(&g), Game::round_purchase_cost(full.1 / 2.0));
    assert_eq!(builder(&g), full.2);
    let mut sale = g.clone();
    sale.do_buy_building(0, id, "granary", "gold").unwrap();
    assert_eq!(sale.players[0].gold, 2000.0 - granary(&g));
    let quote = HostPurchaseEntry {
        gold: Some(115.0),
        faith: None,
    };
    Arc::make_mut(&mut g.host_purchasable).insert(
        id,
        BTreeMap::from([
            ("unit:battering_ram".into(), quote),
            ("building:granary".into(), quote),
        ]),
    );
    assert_eq!((ram(&g), granary(&g)), (115.0, 115.0));
    assert_eq!(g.unit_purchase_cost(0, id, "builder", "gold"), None);
}
