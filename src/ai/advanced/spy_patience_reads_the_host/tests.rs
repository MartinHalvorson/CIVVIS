use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use super::*;
use crate::game::HostUnitFacts;

fn facts(operation: Option<&str>, menu: bool) -> HostUnitFacts {
    HostUnitFacts {
        spy_operation: operation.map(str::to_string),
        spy_missions: menu.then(|| BTreeSet::from(["gain_sources".to_string()])),
        ..HostUnitFacts::default()
    }
}

#[test]
fn a_spy_the_host_reports_idle_spends_its_patience_on_a_later_turn() {
    let mut g = Game::new(2, 16, 12, 7, 250, 0);
    g.turn = 40;
    let mut ai = AdvancedAi::new();
    // Spy 7: ordered on turn 39, idle now. Spy 8: ordered on turn 39, its
    // operation still running. Spy 9: ordered this very turn, idle (the host
    // has not applied it yet). Spy 10: no host facts at all.
    for spy in [7, 8, 9, 10] {
        ai.spy_orders_until.insert(spy, 44);
    }
    ai.spy_order_turns = BTreeMap::from([(7, 39), (8, 39), (9, 40), (10, 39)]);
    let host = Arc::make_mut(&mut g.host_unit_facts);
    host.insert(7, facts(None, true));
    host.insert(8, facts(Some("steal_tech_boost"), false));
    host.insert(9, facts(None, true));

    ai.release_spent_spy_patience(&g, 0);
    assert!(
        !ai.spy_orders_until.contains_key(&7),
        "idle on a later turn: spent"
    );
    assert!(ai.spy_orders_until.contains_key(&8), "still running: kept");
    assert!(
        ai.spy_orders_until.contains_key(&9),
        "ordered this turn: kept"
    );
    assert!(ai.spy_orders_until.contains_key(&10), "no host facts: kept");
}

#[test]
fn on_a_board_of_our_own_the_spys_record_ends_its_patience() {
    let mut g = Game::new(2, 16, 12, 7, 250, 0);
    g.turn = 40;
    let agent = |id: u32, owner: usize, ready_turn: u32, busy: bool| crate::game::Spy {
        id,
        owner,
        level: 0,
        promotions: BTreeSet::new(),
        city: None,
        ready_turn,
        mission: busy.then(|| crate::game::SpyMission {
            kind: "gain_sources".to_string(),
            city: 1,
            target: (3, 3),
            started: 39,
            ends: 43,
        }),
        sources_city: None,
        sources_until: 0,
        captured_by: None,
    };
    // 7 is free, 8 is on a mission, 9 is still on its way, 10 is a rival's and
    // 11 was only ordered this turn.
    for spy in [
        agent(7, 0, 38, false),
        agent(8, 0, 38, true),
        agent(9, 0, 41, false),
        agent(10, 1, 38, false),
        agent(11, 0, 38, false),
    ] {
        g.spies.insert(spy.id, spy);
    }
    let mut ai = AdvancedAi::new();
    ai.spy_orders_until = (7..=11).map(|spy| (spy, 44)).collect();
    ai.spy_order_turns = BTreeMap::from([(7, 39), (8, 39), (9, 39), (10, 39), (11, 40)]);

    ai.release_spent_spy_patience(&g, 0);
    let waiting: Vec<u32> = ai.spy_orders_until.keys().copied().collect();
    assert_eq!(waiting, [8, 9, 10, 11]);
}

#[test]
fn the_turn_of_each_new_or_changed_order_is_remembered() {
    let mut g = Game::new(2, 16, 12, 7, 250, 0);
    g.turn = 50;
    let mut ai = AdvancedAi::new();
    ai.spy_orders_until = BTreeMap::from([(7, 52), (8, 55)]);
    ai.spy_order_turns = BTreeMap::from([(7, 47), (8, 48), (9, 48)]);
    let before = ai.spy_orders_until.clone();
    // This pass re-orders spy 8 and gives spy 11 its first order.
    ai.spy_orders_until.insert(8, 57);
    ai.spy_orders_until.insert(11, 55);
    ai.note_spy_order_turns(&g, &before);
    assert_eq!(
        ai.spy_order_turns.get(&7),
        Some(&47),
        "unchanged order keeps its turn"
    );
    assert_eq!(ai.spy_order_turns.get(&8), Some(&50));
    assert_eq!(ai.spy_order_turns.get(&11), Some(&50));
    assert!(
        !ai.spy_order_turns.contains_key(&9),
        "no patience left: forgotten"
    );
}

#[test]
fn without_spies_old_orders_and_refused_launch_sites_still_expire() {
    let mut g = Game::new(2, 16, 12, 7, 250, 0);
    g.turn = 60;
    assert!(g.spies.is_empty());
    let mut ai = AdvancedAi::new();
    ai.spy_orders_until = BTreeMap::from([(7, 60), (8, 62), (9, 62)]);
    ai.spy_order_turns = BTreeMap::from([(7, 56), (8, 59), (9, 58)]);
    Arc::make_mut(&mut g.host_unit_facts).insert(8, facts(None, true));
    ai.science_denial_refused_pads = BTreeMap::from([(11, 1), (12, 59)]);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 2,
        assessed_turn: g.turn,
    };

    ai.advanced_spies(&mut g, 0, &plan);
    assert_eq!(ai.spy_orders_until, BTreeMap::from([(9, 62)]));
    assert_eq!(ai.spy_order_turns, BTreeMap::from([(9, 58)]));
    assert_eq!(ai.science_denial_refused_pads, BTreeMap::from([(12, 59)]));
}
