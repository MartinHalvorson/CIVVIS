use super::*;
use crate::game::{HostPurchaseEntry, Player};
use crate::setup::GameSpeed;

fn capital(techs: usize) -> (Game, u32) {
    let mut g = Game::new_full(1, 28, 18, 73_751, 300, 0, false);
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|id| g.units[id].kind == "settler")
        .unwrap();
    let cid = g.found_city_for(0, g.units[&settler].pos, None);
    g.remove_unit(settler);
    g.players[0].civ = "Rome".into();
    g.players[0].techs = g.rules.techs.keys().take(techs).copied().collect();
    g.players[0].civics.clear();
    g.players[0].civics.insert(crate::name!("foreign_trade"));
    g.game_speed = GameSpeed::Online;
    (g, cid)
}

#[test]
fn a_trader_scales_then_rounds_the_discounted_purchase_down_to_five() {
    // Khmer t128 of civvis-t11-20261212T012206Z, 45% through the tree.
    let (mut g, cid) = capital(35);
    let trader = Item::Unit {
        unit: crate::name!("trader"),
    };
    assert_eq!(g.item_cost_for_city(0, cid, &trader), 47.0);
    assert_eq!(g.unit_purchase_cost(0, cid, "trader", "gold"), Some(185.0));
    g.players[0].government = Some("democracy".into());
    assert_eq!(g.unit_purchase_cost(0, cid, "trader", "gold"), Some(155.0));
    g.players[0].gold = 154.0;
    assert!(g.do_buy(0, cid, "trader", "gold").is_err());
    assert_eq!(g.players[0].gold, 154.0);
    g.players[0].gold = 160.0;
    g.do_buy(0, cid, "trader", "gold").unwrap();
    assert_eq!(g.players[0].gold, 5.0);
}

#[test]
fn monumentality_sells_a_trader_without_the_builder_discount() {
    // China t41 of civvis-t11-20261208T080107Z, 10% through the tree.
    let (mut g, cid) = capital(8);
    g.players[0].dedications.insert("monumentality".into());
    g.players[0].age = "normal".into();
    assert_eq!(g.unit_purchase_cost(0, cid, "trader", "faith"), None);
    g.players[0].age = "golden".into();
    assert_eq!(g.unit_purchase_cost(0, cid, "trader", "faith"), Some(50.0));
    assert_eq!(g.unit_purchase_cost(0, cid, "warrior", "faith"), None);
    assert_eq!(g.unit_purchase_cost(0, cid, "archaeologist", "faith"), None);
    g.players[0].civics.insert(crate::name!("natural_history"));
    crate::game::install_test_district(&mut g, cid, "theater_square");
    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(crate::name!("archaeological_museum"));
    assert_eq!(
        g.unit_purchase_cost(0, cid, "archaeologist", "faith"),
        Some(400.0)
    );
    g.players[0].faith = 55.0;
    g.do_buy(0, cid, "trader", "faith").unwrap();
    assert_eq!(g.players[0].faith, 5.0);
}

#[test]
fn lahore_purchase_uses_the_leading_civic_tree_and_needs_suzerainty() {
    let (mut g, cid) = capital(18);
    g.players[0].civics = g.rules.civics.keys().take(15).copied().collect();
    let minor = g.players.len();
    g.players.push(Player::new(minor, "Lahore", true));
    assert_eq!(g.unit_purchase_cost(0, cid, "nihang", "faith"), None);
    g.players[0].envoys.push((minor, 3));
    // Arabia t77 of civvis-t11-20261211T011330Z, 24% from civics.
    assert_eq!(g.unit_purchase_cost(0, cid, "nihang", "faith"), Some(170.0));
    assert_eq!(g.unit_purchase_cost(0, cid, "nihang", "gold"), None);
    g.game_speed = GameSpeed::Standard;
    assert_eq!(g.unit_purchase_cost(0, cid, "nihang", "faith"), Some(340.0));
}

#[test]
fn an_exported_trader_quote_or_currency_denial_has_priority() {
    let (mut g, cid) = capital(35);
    let trader = Item::Unit {
        unit: crate::name!("trader"),
    };
    let key = Game::production_block_key(&trader);
    let price = HostPurchaseEntry {
        gold: Some(123.0),
        faith: None,
    };
    g.players[0].age = "heroic".into();
    g.players[0].dedications.insert("monumentality".into());
    g.replace_host_menus(
        Default::default(),
        [(cid, [(key, price)].into())].into(),
        Default::default(),
    );
    assert_eq!(g.unit_purchase_cost(0, cid, "trader", "faith"), None);
    assert_eq!(g.unit_purchase_cost(0, cid, "trader", "gold"), Some(123.0));
    g.players[0].gold = 125.0;
    g.do_buy(0, cid, "trader", "gold").unwrap();
    assert_eq!(g.players[0].gold, 2.0);
}
