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

#[cfg(any())]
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

#[cfg(any())]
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

#[cfg(any())]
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
    // It needs room, as every soldier does.
    let center = g.cities[&cid].pos;
    let guard = g.spawn_test_unit("warrior", 0, center);
    g.board_written();
    assert_eq!(g.unit_purchase_cost(0, cid, "nihang", "faith"), None);
    g.remove_unit(guard);
    g.board_written();
    assert!(g.unit_purchase_cost(0, cid, "nihang", "faith").is_some());
}

#[cfg(any())]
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

#[cfg(any())]
fn online_builders_settlers_and_odd_cost_units_round_down_to_five() {
    let (mut g, cid) = capital(8);
    // Online Builders: 25->100, 27->105, 29->115, 31->120, 33->130 Gold.
    for (copies, expected_gold) in [(0, 100.0), (1, 105.0), (2, 115.0), (3, 120.0), (4, 130.0)] {
        g.players[0]
            .counters
            .insert("trained:builder".into(), copies);
        assert_eq!(
            g.unit_purchase_cost(0, cid, "builder", "gold"),
            Some(expected_gold),
            "online builder copy #{copies}"
        );
    }

    // Monumentality discounts both Gold and Faith by 30% for Builders and Settlers:
    // civvis-t11-20261211T010236Z observed 43-prod Builder = 120 Gold / 60 Faith,
    // and 145-prod Settler = 200 Faith.
    g.players[0].age = "golden".into();
    g.players[0].dedications.insert("monumentality".into());
    g.players[0].counters.insert("trained:builder".into(), 9); // 50 + 36 = 86 -> 43 Online
    assert_eq!(g.unit_purchase_cost(0, cid, "builder", "gold"), Some(120.0));
    assert_eq!(g.unit_purchase_cost(0, cid, "builder", "faith"), Some(60.0));

    g.cities.get_mut(&cid).unwrap().pop = 2;
    g.players[0].counters.insert("trained:settler".into(), 7); // 80 + 210 = 290 -> 145 Online
    assert_eq!(
        g.unit_purchase_cost(0, cid, "settler", "faith"),
        Some(200.0)
    );
    assert_eq!(g.unit_purchase_cost(0, cid, "settler", "gold"), Some(405.0));

    // Odd-cost military units on Online floor Production before x4 Gold -> multiple of 5:
    // Slinger (35 -> 17 Prod -> 68 -> 65 Gold), Spearman (65 -> 32 Prod -> 128 -> 125 Gold).
    for uid in g
        .player_unit_ids(0)
        .into_iter()
        .filter(|uid| g.units[uid].pos == g.cities[&cid].pos)
        .collect::<Vec<_>>()
    {
        g.remove_unit(uid);
    }
    g.players[0].techs.clear();
    g.players[0].techs.insert(crate::name!("bronze_working"));
    assert_eq!(
        g.item_cost_for_city(
            0,
            cid,
            &Item::Unit {
                unit: crate::name!("slinger")
            }
        ),
        17.0
    );
    assert_eq!(g.unit_purchase_cost(0, cid, "slinger", "gold"), Some(65.0));
    assert_eq!(
        g.unit_purchase_cost(0, cid, "spearman", "gold"),
        Some(125.0)
    );

    // Standard Builders: 50->200, 54->215, 58->230, 62->245, 66->260 Gold.
    g.game_speed = GameSpeed::Standard;
    g.players[0].dedications.clear();
    for (copies, expected_gold) in [(0, 200.0), (1, 215.0), (2, 230.0), (3, 245.0), (4, 260.0)] {
        g.players[0]
            .counters
            .insert("trained:builder".into(), copies);
        assert_eq!(
            g.unit_purchase_cost(0, cid, "builder", "gold"),
            Some(expected_gold),
            "standard builder copy #{copies}"
        );
    }
}

#[cfg(any())]
fn naturalist_and_rock_band_scale_and_round_across_speeds_and_discounts() {
    let (mut g, cid) = capital(8);
    g.players[0].civics.insert(crate::name!("conservation"));
    g.players[0].civics.insert(crate::name!("cold_war"));

    // Standard: 600, 700.
    g.game_speed = GameSpeed::Standard;
    assert_eq!(
        g.unit_purchase_cost(0, cid, "naturalist", "faith"),
        Some(600.0)
    );
    assert_eq!(
        g.unit_purchase_cost(0, cid, "rock_band", "faith"),
        Some(600.0)
    );
    g.players[0]
        .counters
        .insert("purchased:naturalist".into(), 1);
    g.players[0]
        .counters
        .insert("purchased:rock_band".into(), 1);
    assert_eq!(
        g.unit_purchase_cost(0, cid, "naturalist", "faith"),
        Some(700.0)
    );
    assert_eq!(
        g.unit_purchase_cost(0, cid, "rock_band", "faith"),
        Some(700.0)
    );

    // Online: 300, 350; under Theocracy (-15%): 255, 297.5 -> 295.
    g.game_speed = GameSpeed::Online;
    g.players[0].government = Some("theocracy".into());
    assert_eq!(
        g.unit_purchase_cost(0, cid, "rock_band", "faith"),
        Some(295.0)
    );
    g.players[0].counters.remove("purchased:rock_band");
    assert_eq!(
        g.unit_purchase_cost(0, cid, "rock_band", "faith"),
        Some(255.0)
    );

    // Quick (0.67x) without discount: floor(300*0.67)=201 -> 402 -> 400;
    // copy #1: floor(350*0.67)=234 -> 468 -> 465.
    g.game_speed = GameSpeed::Quick;
    g.players[0].government = None;
    assert_eq!(
        g.unit_purchase_cost(0, cid, "rock_band", "faith"),
        Some(400.0)
    );
    g.players[0]
        .counters
        .insert("purchased:rock_band".into(), 1);
    assert_eq!(
        g.unit_purchase_cost(0, cid, "rock_band", "faith"),
        Some(465.0)
    );
}
