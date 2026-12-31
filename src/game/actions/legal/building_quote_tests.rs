use super::*;
use std::collections::{BTreeMap, BTreeSet};

fn capital() -> (Game, u32) {
    let mut g = Game::new_full(2, 28, 18, 89_006, 300, 0, false);
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|u| g.units[u].kind == "settler")
        .unwrap();
    let cid = g.found_city_for(0, g.units[&settler].pos, None);
    g.remove_unit(settler);
    g.players[0].gold = 5_000.0;
    g.players[0].faith = 5_000.0;
    (g, cid)
}

// Reconstruct the two building blocks in their original catalogue order.
// Ask for every price independently, even if the city has no religion.
fn compare(g: &Game, cid: u32) -> (Vec<Name>, Vec<Name>) {
    let buyer = Buyer::of(g, 0);
    let shop = Shop::of(&buyer, cid).unwrap();
    for &building in g.rules.buildings.keys() {
        assert_eq!(
            shop.gold_price_unless_ordered(building),
            g.building_purchase_cost(0, cid, &building, "gold"),
            "{building}"
        );
    }
    let (gold, faith) = g.legal_purchase_actions_for_city(0, cid);
    let buildings = faith
        .iter()
        .filter(|a| matches!(a, Action::BuyBuilding { .. }));
    assert_eq!(
        g.legal_faith_building_purchases(0),
        buildings.cloned().collect::<Vec<_>>(),
        "Faith's buildings alone"
    );
    let check = |actions: Vec<Action>, currency: &str, balance: f64| {
        let mut expected = Vec::new();
        for &building in g.rules.buildings.keys() {
            let cost = if currency == "gold" {
                g.building_gold_purchase_cost(0, cid, &building)
            } else {
                g.building_faith_purchase_cost(0, cid, &building)
            };
            if cost.is_some_and(|c| balance + f64::EPSILON >= c)
                && !g.purchase_is_blocked(cid, &Item::Building { building })
            {
                expected.push(building);
            }
        }
        let actual: Vec<_> = actions
            .into_iter()
            .filter_map(|a| {
                if let Action::BuyBuilding {
                    city,
                    building,
                    currency: used,
                } = a
                {
                    assert_eq!((city, used.as_str()), (cid, currency));
                    Some(building)
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(actual, expected, "{currency}");
        actual
    };
    (
        check(gold, "gold", g.players[0].gold),
        check(faith, "faith", g.players[0].faith),
    )
}

#[test]
fn prices_follow_unlocks_and_valletta_without_a_majority_religion() {
    let (mut g, cid) = capital();
    assert!(compare(&g, cid).1.is_empty());
    g.players[0].techs.insert(crate::name!("pottery"));
    assert!(compare(&g, cid).0.contains(&crate::name!("granary")));
    assert_eq!(g.building_purchase_cost(0, cid, "granary", "faith"), None);
    let minor = g.players.len();
    g.players.push(Player::new(minor, "Valletta", true));
    g.players[0].envoys.push((minor, 3));
    assert!(compare(&g, cid).1.contains(&crate::name!("granary")));
    g.players[0].envoys.clear();
    assert!(compare(&g, cid).1.is_empty());
}

/// `TRAIT_PURCHASE_COMMERCIAL_HUB_BUILDINGS_FAITH`, at the Suguba's price.
#[test]
fn mali_buys_the_sugubas_buildings_with_faith_and_no_others() {
    let (mut g, cid) = capital();
    g.players[0].civ = "Mali".to_string();
    crate::game::install_test_district(&mut g, cid, "suguba");
    crate::game::install_test_district(&mut g, cid, "campus");
    let market = crate::name!("market");
    assert!(
        compare(&g, cid).1.is_empty(),
        "nothing before its technology"
    );
    for tech in ["currency", "writing", "pottery"] {
        g.players[0].techs.insert(Name::new(tech));
    }
    assert_eq!(compare(&g, cid).1, [market]);
    // The city follows no religion, and pays 20% less in either currency,
    // down to a multiple of 5.
    let cost = g.item_cost_for_city(0, cid, &Item::Building { building: market });
    let faith = g.building_purchase_cost(0, cid, "market", "faith").unwrap();
    assert_eq!(faith, Game::round_purchase_cost(cost * 2.0 * 0.8));
    check_faith_sale(&mut g.clone(), cid, market, true);
    check_faith_sale(&mut g.clone(), cid, crate::name!("library"), false);
    g.players[0].civ = "Gaul".to_string();
    assert!(compare(&g, cid).1.is_empty());
}

#[test]
fn league_gitarja_buys_harbor_buildings_with_faith_when_the_menu_unlocks_them() {
    use crate::setup::BaseRuleset;
    for base in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        let (mut g, cid) = capital();
        g.base_ruleset = base;
        g.rules = crate::rules::Rules::base(base);
        g.players[0].civ = "Indonesia".to_string();
        crate::game::install_test_district(&mut g, cid, "harbor");
        crate::game::install_test_district(&mut g, cid, "campus");
        let light = crate::name!("lighthouse");
        check_faith_sale(&mut g.clone(), cid, light, false);
        for tech in ["celestial_navigation", "writing", "mass_production"] {
            g.players[0].techs.insert(Name::new(tech));
        }
        check_faith_sale(&mut g.clone(), cid, crate::name!("library"), false);
        check_faith_sale(&mut g.clone(), cid, crate::name!("shipyard"), false);
        let mut other = g.clone();
        other.players[0].civ = "Rome".into();
        check_faith_sale(&mut other, cid, light, false);
        check_faith_sale(&mut g, cid, light, base.uses_bbg());
        check_faith_sale(&mut g, cid, crate::name!("shipyard"), base.uses_bbg());
    }
}

#[test]
fn worship_and_jesuit_use_the_adopted_religion() {
    let (mut g, cid) = capital();
    let center = g.cities[&cid].pos;
    for district in [crate::name!("holy_site"), crate::name!("campus")] {
        let pos = g
            .wdisk(center, 2)
            .into_iter()
            .find(|p| {
                g.wdist(*p, center) == 2 && g.map.get(*p).is_some_and(|t| t.district.is_none())
            })
            .unwrap();
        let tile = g.map.tiles.get_mut(&pos).unwrap();
        tile.district = Some(district);
        tile.owner_city = Some(cid);
        g.cities
            .get_mut(&cid)
            .unwrap()
            .districts
            .insert(district, pos);
    }
    let city = g.cities.get_mut(&cid).unwrap();
    city.buildings
        .extend([crate::name!("shrine"), crate::name!("temple")]);
    city.pressure.insert("Adopted".to_string(), 10_000.0);
    g.players[1].religion = Some("Adopted".to_string());
    assert!(compare(&g, cid).1.is_empty());
    g.players[1].religion_beliefs.push(crate::name!("mosque"));
    let worship = compare(&g, cid).1;
    assert!(worship.contains(&crate::name!("mosque")));
    assert!(!worship.contains(&crate::name!("library")));
    g.players[1]
        .religion_beliefs
        .push(crate::name!("jesuit_education"));
    assert_eq!(
        compare(&g, cid).1,
        worship,
        "Writing still gates the Library"
    );
    g.players[0].techs.insert(crate::name!("writing"));
    let both = compare(&g, cid).1;
    assert!(both.contains(&crate::name!("mosque")) && both.contains(&crate::name!("library")));
}

fn jesuit_capital(district: &str) -> (Game, u32) {
    let (mut g, cid) = capital();
    crate::game::install_test_district(&mut g, cid, district);
    g.players[0].civ = "Georgia".to_string();
    g.players[1].religion = Some("Adopted".to_string());
    g.players[1]
        .religion_beliefs
        .push(crate::name!("jesuit_education"));
    g.cities
        .get_mut(&cid)
        .unwrap()
        .pressure
        .insert("Adopted".to_string(), 10_000.0);
    (g, cid)
}

fn check_faith_sale(g: &mut Game, cid: u32, building: Name, allowed: bool) {
    let action = Action::BuyBuilding {
        city: cid,
        building,
        currency: "faith".to_string(),
    };
    let price = g.purchase_quote(0, &action);
    assert_eq!(price.is_some(), allowed, "quote for {building}");
    assert_eq!(g.building_purchase_cost(0, cid, &building, "faith"), price);
    assert_eq!(
        compare(g, cid).1.contains(&building),
        allowed,
        "menu for {building}"
    );
    let balance = g.players[0].faith;
    assert_eq!(
        g.apply(0, &action).is_ok(),
        allowed,
        "purchase of {building}"
    );
    assert_eq!(g.players[0].faith, balance - price.unwrap_or(0.0));
    assert_eq!(g.cities[&cid].buildings.contains(&building), allowed);
}

#[test]
fn jesuit_faith_does_not_unlock_foreign_or_society_replacements() {
    let (mut g, cid) = jesuit_capital("campus");
    check_faith_sale(&mut g, cid, crate::name!("library"), false);
    g.players[0].techs.insert(crate::name!("writing"));
    check_faith_sale(&mut g, cid, crate::name!("library"), true);
    check_faith_sale(&mut g, cid, crate::name!("university"), false);
    g.players[0].techs.insert(crate::name!("education"));
    g.players[0].civics.insert(crate::name!("theology"));
    check_faith_sale(&mut g, cid, crate::name!("madrasa"), false);
    check_faith_sale(&mut g, cid, crate::name!("alchemical_society"), false);
    check_faith_sale(&mut g, cid, crate::name!("university"), true);
}

#[test]
fn arabia_can_buy_its_madrasa_with_faith_instead_of_the_university() {
    let (mut g, cid) = jesuit_capital("campus");
    g.players[0].civ = "Arabia".to_string();
    g.players[0].techs.insert(crate::name!("education"));
    g.players[0].civics.insert(crate::name!("theology"));
    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(crate::name!("library"));
    check_faith_sale(&mut g, cid, crate::name!("university"), false);
    check_faith_sale(&mut g, cid, crate::name!("madrasa"), true);
}

#[test]
fn jesuit_faith_respects_museum_choices_and_the_broadcast_prerequisite() {
    let (mut g, cid) = jesuit_capital("theater_square");
    g.players[0].civics.insert(crate::name!("humanism"));
    g.players[0].techs.insert(crate::name!("radio"));
    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(crate::name!("amphitheater"));
    check_faith_sale(&mut g, cid, crate::name!("broadcast_center"), false);
    check_faith_sale(&mut g, cid, crate::name!("art_museum"), true);
    check_faith_sale(&mut g, cid, crate::name!("archaeological_museum"), false);
    check_faith_sale(&mut g, cid, crate::name!("broadcast_center"), true);
}

#[test]
fn the_host_can_quote_a_locked_building_in_either_currency_then_refuse_it() {
    let (mut g, cid) = capital();
    let library = crate::name!("library");
    let key = Game::production_block_key(&Item::Building { building: library });
    let item = HostPurchaseEntry {
        gold: Some(13.0),
        faith: Some(17.0),
    };
    g.replace_host_menus(
        BTreeMap::new(),
        BTreeMap::from([(cid, BTreeMap::from([(key.clone(), item)]))]),
        BTreeMap::new(),
    );
    g.players[0].gold = 12.0;
    g.players[0].faith = 17.0;
    assert_eq!(
        g.building_purchase_cost(0, cid, "library", "faith"),
        Some(17.0)
    );
    assert_eq!(compare(&g, cid), (vec![], vec![library]));
    g.players[0].gold = 13.0;
    assert_eq!(compare(&g, cid), (vec![library], vec![library]));
    g.replace_blocked_purchases(BTreeMap::from([(cid, BTreeSet::from([key]))]));
    assert_eq!(compare(&g, cid), (vec![], vec![]));
    assert_eq!(g.building_purchase_cost(0, cid, "library", "faith"), None);
}

#[test]
fn a_building_on_order_has_no_gold_price_for_who_asks_about_many() {
    let (mut g, cid) = capital();
    let granary = crate::name!("granary");
    if let Some(tech) = g.rules.buildings[granary].tech {
        g.players[0].techs.insert(tech);
    }
    let price = |g: &Game| {
        let buyer = Buyer::of(g, 0);
        Shop::of(&buyer, cid)
            .unwrap()
            .gold_price_unless_ordered(granary)
    };
    assert!(price(&g).is_some());
    let ordered = Item::Building { building: granary };
    g.cities.get_mut(&cid).unwrap().queue.push(ordered);
    assert_eq!(price(&g), None);
    compare(&g, cid);
    assert!(Shop::of(&Buyer::of(&g, 1), cid).is_none());
}
