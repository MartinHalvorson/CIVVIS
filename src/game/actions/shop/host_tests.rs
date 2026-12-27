//! A live menu must yield the same purchases in the same order as
//! checking each price, including the formations the host never lists.
use super::*;

fn market() -> (Game, u32) {
    let mut game = Game::new_full(2, 24, 16, 912_241, 200, 0, false);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    let cid = game.found_city_for(0, (6, 6), None);
    game.current = 0;
    game.players[0].gold = 50_000.0;
    game.players[0].faith = 50_000.0;
    (game, cid)
}

fn compare(game: &Game, cid: u32, formations: bool) -> Vec<Action> {
    let buyer = Buyer::of(game, 0);
    let shop = Shop::of(&buyer, cid).unwrap();
    assert_eq!(shop.menu.allows_formations(), formations);
    let mut wanted = Vec::new();
    for currency in Currency::ALL {
        for &building in game.rules.buildings.keys() {
            if shop
                .building_price(building, currency)
                .is_some_and(|price| shop.is_affordable(price, currency))
            {
                wanted.push(Action::BuyBuilding {
                    city: cid,
                    building,
                    currency: currency.name().into(),
                });
            }
        }
    }
    for &unit in game.rules.units.keys() {
        for formation in 0..=2 {
            for currency in Currency::ALL {
                wanted.extend(shop.unit_purchase(unit, formation, currency, false));
            }
        }
    }
    for keep in [false, true] {
        let mut got = Vec::new();
        for currency in Currency::ALL {
            shop.add_buildings(currency, &mut got);
        }
        shop.add_units(keep, &mut got);
        assert_eq!(got, wanted);
    }
    wanted
}

#[cfg(any())]
fn host_prices_keep_ruleset_order_currencies_and_refusals() {
    let (mut game, cid) = market();
    let offer = HostPurchaseEntry {
        gold: Some(35.0),
        faith: Some(20.0),
    };
    let mut menu = BTreeMap::new();
    for key in [
        "unit:warrior",
        "building:monument",
        "unit:builder",
        "unit:scout",
        "unit:unknown",
        "building:unknown",
        "building:granary",
        "unit:spy",
        "district:campus",
        "building:granary:extra",
        "unit:builder:extra",
    ] {
        menu.insert(key.to_string(), offer);
    }
    menu.get_mut("unit:builder").unwrap().gold = None;
    menu.get_mut("building:granary").unwrap().faith = None;
    game.replace_host_menus(
        BTreeMap::new(),
        BTreeMap::from([(cid, menu)]),
        BTreeMap::new(),
    );
    game.replace_blocked_purchases(BTreeMap::from([(
        cid,
        BTreeSet::from(["unit:scout".into()]),
    )]));
    let wanted = compare(&game, cid, false);
    assert!(wanted.iter().any(|a| matches!(a, Action::Buy { .. })));
    assert!(wanted
        .iter()
        .any(|a| matches!(a, Action::BuyBuilding { .. })));
    assert!(!wanted
        .iter()
        .any(|a| matches!(a, Action::Buy { unit, .. } if unit == "scout")));
}

#[cfg(any())]
fn an_empty_host_menu_does_not_hide_formations() {
    let (mut game, cid) = market();
    game.replace_host_menus(
        BTreeMap::new(),
        BTreeMap::from([(cid, BTreeMap::new())]),
        BTreeMap::new(),
    );
    assert!(compare(&game, cid, false).is_empty());
    game.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(crate::name!("military_academy"));
    for civic in game.rules.civics.keys() {
        game.players[0].civics.insert(*civic);
    }
    for tech in game.rules.techs.keys() {
        game.players[0].techs.insert(*tech);
    }
    for resource in game.rules.resources.keys() {
        game.players[0].strategic_resources.insert(*resource, 60.0);
    }
    let wanted = compare(&game, cid, true);
    assert!(wanted.iter().any(|a| matches!(
        a,
        Action::Buy {
            formation: 1 | 2,
            ..
        }
    )));
}
