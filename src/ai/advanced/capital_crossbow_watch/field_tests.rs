//! Replay-shaped checks for a close, unfriendly native army before war.

use super::*;
use std::collections::BTreeMap;
use std::sync::Arc;

const HOME: Pos = (14, 10);
const SCREENER: Pos = (16, 10);

fn field_army() -> (Game, AdvancedAi, StrategicPlan, u32, [u32; 2]) {
    let (mut g, ai, plan, first, second, archers) = tests::board();
    g.remove_unit(first);
    g.remove_unit(second);
    let cid = AdvancedAi::capital_watch_city(&g, 0).unwrap();
    assert_eq!(g.cities[&cid].pos, HOME);
    g.cities.get_mut(&cid).unwrap().wall_hp = 100;
    g.difficulty = "deity".into();
    g.map_script = crate::setup::MapScript::Pangaea;
    g.players[1]
        .observed_diplomatic_state
        .insert(0, "UNFRIENDLY".into());
    Arc::make_mut(&mut g.observed_military_power).extend([(0, 563.0), (1, 754.0)]);
    g.spawn_test_unit("knight", 1, (17, 10));
    let screener = g.spawn_test_unit("crossbowman", 1, SCREENER);
    (g, ai, plan, screener, archers)
}

#[cfg(any())]
fn the_bill_starts_on_the_same_four_turn_quote_as_research() {
    let (mut g, ai, _, _, _) = field_army();
    let machinery = crate::name!("machinery");
    let quote = Arc::make_mut(&mut g.host_research_quotes)
        .get_mut(&0)
        .unwrap()
        .get_mut(&machinery)
        .unwrap();
    quote.cost = Some(120.0);
    let science = AdvancedAi::war_science_per_turn(&g, 0);
    let set_remaining = |g: &mut Game, turns: f64| {
        Arc::make_mut(&mut g.host_research_quotes)
            .get_mut(&0)
            .unwrap()
            .get_mut(&machinery)
            .unwrap()
            .progress = Some(120.0 - turns * science);
    };
    set_remaining(&mut g, 3.5);
    assert_eq!(ai.native_capital_crossbow_reserve(&g, 0), 125.0);
    set_remaining(&mut g, 4.5);
    assert_eq!(ai.native_capital_crossbow_reserve(&g, 0), 0.0);
}

#[cfg(any())]
fn four_turn_machinery_keeps_its_bill_out_of_the_parity_warrior_purchase() {
    let (mut g, mut ai, _, screener, _) = field_army();
    ai.enable_border_parity();
    let contact = g.place_city(0, (15, 14), None);
    g.place_city(1, (20, 13), None);
    g.players[0].met.insert(1);
    g.players[0].gold = 200.0;
    let warrior = crate::name!("warrior");
    let key = Game::production_block_key(&Item::Unit { unit: warrior });
    g.replace_host_menus(
        BTreeMap::from([(contact, BTreeMap::from([(key.clone(), Default::default())]))]),
        BTreeMap::from([(
            contact,
            BTreeMap::from([(
                key,
                crate::game::HostPurchaseEntry {
                    gold: Some(80.0),
                    faith: None,
                },
            )]),
        )]),
        BTreeMap::new(),
    );
    let remaining = 3.5 * AdvancedAi::war_science_per_turn(&g, 0);
    Arc::make_mut(&mut g.host_research_quotes)
        .get_mut(&0)
        .unwrap()
        .get_mut(&crate::name!("machinery"))
        .unwrap()
        .cost = Some(71.0 + remaining);
    assert_eq!(ai.border_parity_target(&g, 0).unwrap().3, contact);
    assert_eq!(
        g.unit_purchase_cost(0, contact, &warrior, "gold"),
        Some(80.0)
    );
    assert_eq!(ai.native_capital_crossbow_reserve(&g, 0), 125.0);
    assert!(!ai.border_parity_purchase(&mut g, 0));
    assert_eq!(g.players[0].gold, 200.0);

    g.remove_unit(screener);
    assert_eq!(ai.native_capital_crossbow_reserve(&g, 0), 0.0);
    assert!(ai.border_parity_purchase(&mut g, 0));
    assert_eq!(g.players[0].gold, 120.0);
}

#[cfg(any())]
fn an_unfriendly_field_army_triggers_one_funded_upgrade_before_war() {
    let (mut g, ai, plan, screener, own) = field_army();
    g.turn = 81;
    g.players[0].research = None;
    g.players[0].techs.insert(crate::name!("machinery"));
    g.players[0].gold = 255.0;
    for uid in own {
        Arc::make_mut(&mut g.host_unit_facts)
            .entry(uid)
            .or_default()
            .upgrade = Some(crate::game::HostUnitUpgrade {
            to: Some(crate::name!("crossbowman")),
            cost: Some(125.0),
            blocked: None,
            resources: Some(crate::game::HostUnitUpgradeResource {
                resource: None,
                cost: 0.0,
            }),
        });
    }
    for case in [
        "absent", "hidden", "neutral", "weaker", "immortal", "poor", "blocked",
    ] {
        let mut test = g.clone();
        match case {
            "absent" => test.remove_unit(screener),
            "hidden" => {
                Arc::make_mut(&mut test.host_observed).remove(&SCREENER);
            }
            "neutral" => test.players[1].observed_diplomatic_state.clear(),
            "weaker" => {
                Arc::make_mut(&mut test.observed_military_power).insert(1, 562.0);
            }
            "immortal" => test.difficulty = "immortal".into(),
            "poor" => test.players[0].gold = 124.0,
            "blocked" => {
                for fact in Arc::make_mut(&mut test.host_unit_facts).values_mut() {
                    fact.upgrade.as_mut().unwrap().blocked = Some("Outside borders".into());
                }
            }
            _ => unreachable!(),
        }
        assert!(
            !ai.clone()
                .fund_native_duel_emergency_ranged_upgrade(&mut test, 0, &plan),
            "{case}"
        );
    }
    let mut ai = ai;
    assert!(!g.is_at_war(0, 1));
    assert!(ai.fund_native_duel_emergency_ranged_upgrade(&mut g, 0, &plan));
    assert_eq!(g.units[&own[0]].kind, "crossbowman");
    assert_eq!(g.units[&own[1]].kind, "archer");
    assert_eq!(g.players[0].gold, 130.0);
    g.turn += 1;
    assert!(!ai.fund_native_duel_emergency_ranged_upgrade(&mut g, 0, &plan));
    assert_eq!(g.players[0].gold, 130.0);
}
