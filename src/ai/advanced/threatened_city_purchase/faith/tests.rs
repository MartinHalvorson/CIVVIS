use super::*;
use crate::game::HostPurchaseEntry;
use std::sync::Arc;

fn frontier() -> (Game, AdvancedAi, u32) {
    let mut g = Game::new_full(2, 24, 16, 93_501, 250, 0, false);
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
    }
    let home = g.found_city_for(0, (4, 4), None);
    let cid = g.found_city_for(0, (12, 4), None);
    g.found_city_for(1, (18, 10), None);
    g.record_contact(0, 1);
    g.at_war.insert((0, 1));
    g.current = 0;
    g.turn = 68;
    g.players[0].techs.insert(crate::name!("archery"));
    g.players[0].government = Some("theocracy".into());
    g.raise_test_chapel(home);
    g.players[0].gold = 100.0;
    g.players[0].gold_per_turn = 12.0;
    g.players[0].faith = 325.0;
    g.host_observed = Arc::new(g.wdisk((12, 4), 4).into_iter().collect());
    Arc::make_mut(&mut g.host_purchasable).insert(
        cid,
        BTreeMap::from([(
            "unit:archer".into(),
            HostPurchaseEntry {
                gold: None,
                faith: Some(280.0),
            },
        )]),
    );
    let c = g.cities.get_mut(&cid).unwrap();
    c.hp = CITY_MAX_HP - 26;
    c.queue = vec![Item::Unit {
        unit: crate::name!("settler"),
    }];
    c.production = 27.0;
    g.spawn_test_unit("warrior", 1, (13, 4));
    g.spawn_test_unit("warrior", 1, (14, 4));
    (g, AdvancedAi::targeting(VictoryTarget::Religion), cid)
}

#[test]
fn faith_buys_one_quoted_defender_and_keeps_paid_production() {
    let (mut g, mut ai, cid) = frontier();
    let queue = g.cities[&cid].queue.clone();
    ai.native_frontier_faith_defender(&mut g, 0);
    assert_eq!(g.players[0].faith, 45.0);
    assert_eq!(g.players[0].gold, 100.0);
    assert_eq!(g.cities[&cid].queue, queue);
    assert_eq!(g.cities[&cid].production, 27.0);
    assert!(ai.defender_purchase_on_cooldown(&g, cid));
    let unit = g
        .units
        .values()
        .find(|u| u.owner == 0 && u.pos == g.cities[&cid].pos)
        .unwrap();
    assert_eq!(unit.kind, crate::name!("archer"));
    let id = unit.id;
    g.remove_unit(id);
    g.players[0].faith = 325.0;
    ai.native_frontier_faith_defender(&mut g, 0);
    assert_eq!(g.players[0].faith, 325.0);
}

#[test]
fn a_supported_capturer_that_just_hit_counts_below_the_attack_forecast() {
    for age in [None, Some(1), Some(0)] {
        let (mut g, mut ai, cid) = frontier();
        Arc::make_mut(&mut g.observed_city_strength).insert(cid, 24.0);
        g.cities.get_mut(&cid).unwrap().last_attacked = age.map_or(0, |n| g.turn - n);
        let visible = g.player_vision_frame(0);
        assert!(!AdvancedAi::imminent_city_attack(&g, 0, cid, &visible));
        ai.native_frontier_faith_defender(&mut g, 0);
        let expected = if age == Some(0) { 45.0 } else { 325.0 };
        assert_eq!(g.players[0].faith, expected, "age {age:?}");
    }
}

#[test]
fn only_an_exposed_native_home_city_spends_uncommitted_faith() {
    for case in [
        "frozen",
        "simulation",
        "gold_only",
        "short",
        "deficit",
        "reserved",
        "undamaged",
        "peace",
        "covered",
        "foreign",
        "no_support",
        "hidden",
        "remote",
    ] {
        let (mut g, mut ai, cid) = frontier();
        g.cities.get_mut(&cid).unwrap().last_attacked = g.turn;
        match case {
            "frozen" => ai.set_rival_rules_frozen(),
            "simulation" => g.host_observed = Arc::default(),
            "gold_only" => {
                let menu = Arc::make_mut(&mut g.host_purchasable)
                    .get_mut(&cid)
                    .unwrap();
                let quote = menu.get_mut("unit:archer").unwrap();
                quote.faith = None;
                quote.gold = Some(40.0);
            }
            "short" => g.players[0].faith = 279.0,
            "deficit" => g.players[0].gold_per_turn = -1.0,
            "reserved" => ai.base.bank_faith_for_apostle = true,
            "undamaged" => g.cities.get_mut(&cid).unwrap().hp = CITY_MAX_HP,
            "peace" => g.at_war.clear(),
            "covered" => {
                g.spawn_test_unit("warrior", 0, (11, 4));
            }
            "foreign" => g.cities.get_mut(&cid).unwrap().original_owner = 1,
            "hidden" => {
                Arc::make_mut(&mut g.host_observed).remove(&(13, 4));
            }
            "remote" | "no_support" => {
                let x = if case == "remote" { 13 } else { 14 };
                let id = g.units.values().find(|u| u.pos == (x, 4)).unwrap().id;
                g.remove_unit(id);
                if case == "remote" {
                    g.spawn_test_unit("warrior", 1, (13, 5));
                }
            }
            _ => unreachable!(),
        }
        let before = g.players[0].faith;
        ai.native_frontier_faith_defender(&mut g, 0);
        assert_eq!(g.players[0].faith, before, "{case}");
        assert!(!ai.defender_purchase_on_cooldown(&g, cid), "{case}");
    }
}
