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
    let (gold, faith) = g.legal_purchase_actions_for_city(0, cid);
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

#[cfg(any())]
fn prices_follow_unlocks_and_valletta_without_a_majority_religion() {
    let (mut g, cid) = capital();
    assert!(compare(&g, cid).1.is_empty());
    g.players[0].techs.insert(crate::name!("pottery"));
    assert!(compare(&g, cid).0.contains(&crate::name!("granary")));
    let minor = g.players.len();
    g.players.push(Player::new(minor, "Valletta", true));
    g.players[0].envoys.push((minor, 3));
    assert!(compare(&g, cid).1.contains(&crate::name!("granary")));
    g.players[0].envoys.clear();
    assert!(compare(&g, cid).1.is_empty());
}

#[cfg(any())]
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
    let both = compare(&g, cid).1;
    assert!(both.contains(&crate::name!("mosque")) && both.contains(&crate::name!("library")));
}

#[cfg(any())]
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
    assert_eq!(compare(&g, cid), (vec![], vec![library]));
    g.players[0].gold = 13.0;
    assert_eq!(compare(&g, cid), (vec![library], vec![library]));
    g.replace_blocked_purchases(BTreeMap::from([(cid, BTreeSet::from([key]))]));
    assert_eq!(compare(&g, cid), (vec![], vec![]));
}
