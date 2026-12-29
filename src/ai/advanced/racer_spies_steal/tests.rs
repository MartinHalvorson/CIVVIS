use std::collections::BTreeMap;
use std::sync::Arc;

use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::game::{HostSpyTarget, HostUnitFacts, Spy};

/// Our Spy, on turn 150, in a rival's only city.
fn waiting() -> (Game, u32, u32) {
    let mut g = Game::new_full(2, 30, 20, 79_208, 250, 0, false);
    for pid in 0..2 {
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .expect("each major begins with a Settler");
        g.found_city_for(pid, g.units[&settler].pos, None);
    }
    g.current = 0;
    g.turn = 150;
    g.at_war.clear();
    g.record_contact(0, 1);
    let city = g.player_city_ids(1)[0];
    let spy = g.next_id;
    g.next_id += 1;
    g.spies.insert(
        spy,
        Spy {
            id: spy,
            owner: 0,
            level: 0,
            promotions: Default::default(),
            city: Some(city),
            ready_turn: g.turn,
            mission: None,
            sources_city: None,
            sources_until: 0,
            captured_by: None,
        },
    );
    (g, spy, city)
}

/// The host offers these operations in the Spy's city, at these odds.
fn offers(g: &mut Game, spy: u32, city: u32, menu: &[(&str, f64)]) {
    let pos = g.cities[&city].pos;
    let targets: BTreeMap<String, HostSpyTarget> = menu
        .iter()
        .map(|(kind, odds)| {
            let target = HostSpyTarget {
                pos,
                success: Some(*odds),
                observed_turn: Some(g.turn),
                ..HostSpyTarget::default()
            };
            (kind.to_string(), target)
        })
        .collect();
    let facts = HostUnitFacts {
        spy_missions: Some(targets.keys().cloned().collect()),
        spy_targets: Some(targets),
        ..HostUnitFacts::default()
    };
    Arc::make_mut(&mut g.host_unit_facts).insert(spy, facts);
}

fn chosen(ai: &AdvancedAi, g: &Game, spy: u32, city: u32) -> Option<String> {
    let legal = g.legal_spy_actions(0, spy);
    match ai.racer_spy_steal(g, spy, Some(city), &legal)? {
        Action::SpyMission { mission, .. } => Some(mission.clone()),
        other => panic!("not an operation: {other:?}"),
    }
}

fn thief() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_racer_spies_steal_while_they_wait();
    ai
}

#[cfg(any())]
fn racer_spies_steal_while_they_wait_is_opt_in() {
    opt_in_off_in_both_controllers("racer-spies-steal-while-they-wait", |ai| {
        ai.racer_spies_steal_while_they_wait
    });
}

/// A live board sees neither the rival's technologies nor its works, so only
/// the host's menu says that there is something to take.
#[cfg(any())]
fn a_waiting_spy_takes_the_dearest_thing_it_is_likely_to_get() {
    let (mut g, spy, city) = waiting();
    let post = ("listening_post", 1.0);
    let gold = ("siphon_funds", 0.84);
    let work = ("great_work_heist", 0.62);
    let boost = ("steal_tech_boost", 0.74);
    for (menu, want) in [
        (vec![post, gold, work, boost], Some("steal_tech_boost")),
        (vec![post, gold, work], Some("great_work_heist")),
        (vec![post, gold], Some("siphon_funds")),
        (vec![post], None),
        (
            vec![post, ("steal_tech_boost", 0.5), gold],
            Some("siphon_funds"),
        ),
        (vec![post, ("steal_tech_boost", 0.5)], None),
        (vec![post, boost, ("disrupt_rocketry", 0.4)], None),
    ] {
        offers(&mut g, spy, city, &menu);
        assert_eq!(chosen(&thief(), &g, spy, city).as_deref(), want, "{menu:?}");
        assert_eq!(chosen(&AdvancedAi::new(), &g, spy, city), None, "off");
    }
}
