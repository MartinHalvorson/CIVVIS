use super::*;
use crate::game::{HostMaintenance, HostUnitFacts, HostUnitUpgrade, HostUnitUpgradeResource};
use std::sync::Arc;

fn relief() -> (Game, AdvancedAi, u32) {
    let mut g = Game::new_full(3, 40, 24, 808_547, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    let center = (16, 10);
    g.found_city_for(0, center, None);
    g.turn = 90;
    g.current = 0;
    g.at_war.insert((0, 1));
    g.players[0].gold = 144.0;
    g.players[0].gold_per_turn = 20.0;
    g.host_observed = Arc::new(g.wdisk(center, 4).into_iter().collect());
    Arc::make_mut(&mut g.host_maintenance).insert(
        0,
        HostMaintenance {
            units: Some(14.0),
            ..Default::default()
        },
    );
    let uid = g.spawn_test_unit("archer", 0, (15, 10));
    Arc::make_mut(&mut g.host_unit_facts).insert(
        uid,
        HostUnitFacts {
            upgrade: Some(HostUnitUpgrade {
                to: Some(crate::name!("crossbowman")),
                cost: Some(125.0),
                resources: Some(HostUnitUpgradeResource {
                    resource: None,
                    cost: 0.0,
                }),
                blocked: None,
            }),
            ..Default::default()
        },
    );
    g.spawn_test_unit("knight", 1, (20, 10));
    g.spawn_test_unit("crossbowman", 1, (19, 10));
    let mut ai = AdvancedAi::new();
    ai.enable_upkeep_reserve();
    ai.disable_one_upgrade_lifts_every_city();
    (g, ai, uid)
}

#[cfg(any())]
fn the_relief_force_can_spend_into_a_reserve_it_replaces_next_turn() {
    let (mut g, ai, uid) = relief();
    assert!(g.legal_unit_combat_actions(0, uid).is_empty());
    assert_eq!(g.unit_gold_upgrade_offer(0, uid).unwrap().1, 125.0);
    ai.upgrade_units_preserving_air_wing(&mut g, 0);
    assert_eq!(g.units[&uid].kind, crate::name!("crossbowman"));
    assert_eq!(g.players[0].gold, 19.0);
}

#[cfg(any())]
fn the_relief_force_keeps_a_shot_it_can_take() {
    let (mut g, ai, uid) = relief();
    g.spawn_test_unit("warrior", 1, (17, 10));
    assert!(g
        .legal_unit_combat_actions(0, uid)
        .iter()
        .any(|a| matches!(a, Action::Ranged { .. })));
    ai.upgrade_units_preserving_air_wing(&mut g, 0);
    assert_eq!(g.units[&uid].kind, crate::name!("archer"));
}

#[cfg(any())]
fn keep_a_shot_two_road_steps_away() {
    let (mut g, ai, uid) = relief();
    for x in 15..=17 {
        g.map.tiles.get_mut(&(x, 10)).unwrap().road = 4;
    }
    let stand = (17, 10);
    assert!(g.legal_unit_combat_actions(0, uid).is_empty());
    assert!(g
        .approach_arrivals(uid)
        .iter()
        .any(|&(at, left)| at == stand && left > 0.0));
    assert!(g.unit_has_line_of_sight_from(uid, stand, (19, 10)));
    ai.upgrade_units_preserving_air_wing(&mut g, 0);
    assert_eq!(g.units[&uid].kind, crate::name!("archer"));
    assert_eq!(g.players[0].gold, 144.0);

    // Removing the shot, with the very same army on the doorstep, frees the upgrade.
    Arc::make_mut(&mut g.blocked_strikes).insert((uid, (19, 10)));
    ai.upgrade_units_preserving_air_wing(&mut g, 0);
    assert_eq!(g.units[&uid].kind, crate::name!("crossbowman"));
}

#[cfg(any())]
fn the_last_reserve_waits_for_a_payable_levy() {
    let (mut g, ai, uid) = relief();
    let minor = 2;
    g.players[minor].is_minor = true;
    g.players[minor].civ = "Geneva".into();
    g.players[minor].alive = true;
    g.players[0].envoys.push((minor, 5));
    g.spawn_test_unit("swordsman", minor, (10, 10));
    let turn = g.turn;
    for (price, expected) in [(Some(80.0), "archer"), (None, "crossbowman")] {
        Arc::make_mut(&mut g.host_levy_quotes).insert((0, minor), (turn, price));
        assert_eq!(g.levy_cost(0, minor), price);
        ai.upgrade_units_preserving_air_wing(&mut g, 0);
        assert_eq!(g.units[&uid].kind.as_str(), expected);
    }
}

#[cfg(any())]
fn use_one_reserve_and_account_for_the_formation() {
    let (mut g, ai, uid) = relief();
    g.players[0].gold_per_turn = 13.0;
    g.units.get_mut(&uid).unwrap().formation = 2;
    assert!(AdvancedAi::upgrade_upkeep_delta(&g, uid, crate::name!("crossbowman")) > 2.0);
    ai.upgrade_units_preserving_air_wing(&mut g, 0);
    assert_eq!(g.units[&uid].kind, crate::name!("archer"));

    // Both bills can be paid from the initial treasury. The first one
    // uses the reserve and a second pass in this frame must stop there.
    let (mut g, ai, uid) = relief();
    let second = g.spawn_test_unit("archer", 0, (15, 11));
    let facts = Arc::make_mut(&mut g.host_unit_facts);
    facts.get_mut(&uid).unwrap().upgrade.as_mut().unwrap().cost = Some(20.0);
    facts.insert(second, facts[&uid].clone());
    g.players[0].gold = 43.0;
    g.players[0].gold_per_turn = 80.0;
    for _ in 0..2 {
        ai.upgrade_units_preserving_air_wing(&mut g, 0);
        assert_eq!(g.players[0].gold, 23.0);
        assert_eq!(g.units[&uid].kind, crate::name!("crossbowman"));
        assert_eq!(g.units[&second].kind, crate::name!("archer"));
    }
}

#[cfg(any())]
fn a_confirmed_free_iron_carryover_is_not_a_new_resource_bill() {
    let (mut g, ai, uid) = relief();
    g.units.get_mut(&uid).unwrap().kind = crate::name!("swordsman");
    let target = crate::name!("man_at_arms");
    let iron = g.rules.units[target].requires_resource;
    assert!(iron.is_some());
    assert_eq!(iron, g.rules.units["swordsman"].requires_resource);
    for (cost, expected) in [(1.0, "swordsman"), (0.0, "man_at_arms")] {
        let mut board = g.clone();
        let offer = Arc::make_mut(&mut board.host_unit_facts)
            .get_mut(&uid)
            .unwrap()
            .upgrade
            .as_mut()
            .unwrap();
        offer.to = Some(target);
        offer.resources = Some(HostUnitUpgradeResource {
            resource: iron,
            cost,
        });
        ai.upgrade_units_preserving_air_wing(&mut board, 0);
        assert_eq!(board.units[&uid].kind.as_str(), expected);
    }
}

#[cfg(any())]
fn the_reserve_needs_real_contacts_a_quote_and_income_after_upkeep() {
    let (g, ai, uid) = relief();
    for case in 0..10 {
        let mut b = g.clone();
        match case {
            0 => b.at_war.clear(),
            1 => {
                Arc::make_mut(&mut b.host_observed).remove(&(19, 10));
            }
            2 => b.players[0].gold_per_turn = 11.0, // Would suffice without the increased upkeep.
            3 => b.players[0].gold = 124.0,
            4 => b.players[0].gold_per_turn = f64::NAN,
            5 => {
                Arc::make_mut(&mut b.host_maintenance)
                    .get_mut(&0)
                    .unwrap()
                    .units = Some(30.0)
            }
            6 => Arc::make_mut(&mut b.host_maintenance).clear(),
            _ => {
                let facts = Arc::make_mut(&mut b.host_unit_facts).get_mut(&uid).unwrap();
                let offer = facts.upgrade.as_mut().unwrap();
                match case {
                    7 => offer.blocked = Some("host refused".into()),
                    8 => offer.resources = None,
                    _ => offer.cost = None,
                }
            }
        }
        ai.upgrade_units_preserving_air_wing(&mut b, 0);
        assert_eq!(b.units[&uid].kind, crate::name!("archer"), "case {case}");
    }
}
