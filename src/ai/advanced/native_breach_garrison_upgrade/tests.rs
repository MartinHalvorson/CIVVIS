use super::*;
use crate::game::{HostMaintenance, HostUnitFacts, HostUnitUpgrade, HostUnitUpgradeResource};
use std::sync::Arc;

fn fixture() -> (Game, AdvancedAi, u32, u32, u32, u32) {
    let mut g = Game::new_full(6, 56, 36, 808_452, 250, 0, false);
    g.units.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
    }
    let center = (16, 10);
    let city = g.found_city_for(0, center, None);
    let capital = g.cities.get_mut(&city).unwrap();
    capital.hp = 173;
    capital.wall_hp = 0;
    g.turn = 94;
    g.difficulty = "deity".into();
    g.current = 0;
    g.at_war.insert((0, 1));
    g.players[0].gold = 143.0;
    g.players[0].gold_per_turn = 26.0;
    g.players[0].techs.insert(crate::name!("machinery"));
    g.host_observed = Arc::new(g.wdisk(center, 4).into_iter().collect());
    Arc::make_mut(&mut g.observed_city_max_wall_hp).insert(city, 100);
    Arc::make_mut(&mut g.host_maintenance).insert(
        0,
        HostMaintenance {
            units: Some(17.0),
            ..Default::default()
        },
    );
    let archer = g.spawn_test_unit("archer", 0, center);
    Arc::make_mut(&mut g.host_unit_facts).insert(
        archer,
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
    let adjacent = g.spawn_test_unit("knight", 1, (17, 10));
    let outside = g.spawn_test_unit("crossbowman", 1, (19, 10));
    let mut ai = AdvancedAi::new();
    ai.enable_modernize_before_spending();
    (g, ai, city, archer, adjacent, outside)
}

#[cfg(any())]
fn native_breach_reserve_spends_the_exact_capital_quote_once() {
    let (mut g, mut ai, city, archer, _, _) = fixture();
    assert_eq!(g.unit_gold_upgrade_offer(0, archer).unwrap().1, 125.0);
    assert_eq!(ai.modernize_before_the_purchase_pass(&mut g, 0), 1);
    assert_eq!(g.units[&archer].kind, crate::name!("crossbowman"));
    assert_eq!(g.units[&archer].pos, g.cities[&city].pos);
    assert_eq!(g.players[0].gold, 18.0);
    assert_eq!(ai.modernize_before_the_purchase_pass(&mut g, 0), 0);
}

#[cfg(any())]
fn native_breach_reserve_keeps_ordinary_guards_and_a_lethal_shot() {
    let (g, base_ai, city, archer, adjacent, outside) = fixture();
    for case in 0..9 {
        let mut test = g.clone();
        let mut ai = base_ai.clone();
        match case {
            0 => test.at_war.clear(),
            1 => test.cities.get_mut(&city).unwrap().wall_hp = 1,
            2 => test.cities.get_mut(&city).unwrap().hp = 200,
            3 => test.players[0].gold = 141.0,
            4 => test.players[0].gold = 155.0,
            5 => test.units.get_mut(&adjacent).unwrap().hp = 30,
            6 => {
                let pos = test.units[&outside].pos;
                Arc::make_mut(&mut test.host_observed).remove(&pos);
            }
            7 => {
                Arc::make_mut(&mut test.host_unit_facts)
                    .get_mut(&archer)
                    .unwrap()
                    .upgrade
                    .as_mut()
                    .unwrap()
                    .blocked = Some("not available on this tile".into());
            }
            8 => {
                test.difficulty = "emperor".into();
                ai.set_rival_rules_frozen();
            }
            _ => unreachable!(),
        }
        assert!(
            !ai.upgrade_native_breach_garrison(&mut test, 0, 30.0),
            "case {case}"
        );
        assert_eq!(test.units[&archer].kind, crate::name!("archer"));
    }
}

#[cfg(any())]
fn planning_rules_breach_upgrade_works_on_any_difficulty_and_large_lobbies() {
    let (mut g, ai, _, archer, adjacent, outside) = fixture();
    g.difficulty = "emperor".into();
    // Grow the lobby to 8 majors and assign the assaulting column to seat 7.
    for seat in 6..8 {
        let mut p = g.players[1].clone();
        p.id = seat;
        g.players.push(p);
    }
    g.at_war.clear();
    g.at_war.insert((0, 7));
    g.units.get_mut(&adjacent).unwrap().owner = 7;
    g.units.get_mut(&outside).unwrap().owner = 7;
    // Frozen rivals keep the Deity 6-player gate.
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    assert!(!frozen.upgrade_native_breach_garrison(&mut g.clone(), 0, 30.0));
    assert!(ai.upgrade_native_breach_garrison(&mut g, 0, 30.0));
    assert_eq!(g.units[&archer].kind, crate::name!("crossbowman"));
}
