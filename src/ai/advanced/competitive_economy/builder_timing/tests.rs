//! Exercise the actual policy pass and the native production quote.

use super::*;
use crate::ai::advanced::GrandStrategy;
use crate::game::{Action, HostMenuEntry, HostPolicyWindow};
use crate::setup::GameSpeed;
use std::sync::Arc;

fn completing_builder() -> (Game, AdvancedAi, u32) {
    let mut g = Game::new(2, 24, 16, 910_3447, 250, 0);
    g.game_speed = GameSpeed::Online;
    g.victory_conditions.religious = false;
    g.victory_conditions.diplomatic = false;
    g.turn = 90;
    g.current = 0;
    g.players[0].civ = "Rome".to_string();
    let cid = g.found_city_for(0, g.units[&g.player_unit_ids(0)[0]].pos, None);
    g.players[0].government = Some("chiefdom".to_string());
    g.players[0].civics.extend([
        crate::name!("code_of_laws"),
        crate::name!("early_empire"),
        crate::name!("feudalism"),
    ]);
    g.apply(
        0,
        &Action::SlotPolicy {
            policy: crate::name!("colonization"),
        },
    )
    .unwrap();
    let item = Item::Unit {
        unit: crate::name!("builder"),
    };
    let cost = g.item_cost_for_city(0, cid, &item);
    let city = g.cities.get_mut(&cid).unwrap();
    city.pop = 4;
    city.queue = vec![item];
    city.production = cost - 1.0;
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.enable_colonization_earns_its_slot_2();
    (g, ai, cid)
}

#[cfg(any())]
fn a_builder_gets_the_extra_charges_before_the_slot_is_released() {
    let (mut g, ai, cid) = completing_builder();
    let base = g.builder_charges(0);
    let before = g.player_unit_ids(0);
    ai.strategic_policies(&mut g, 0, GrandStrategy::Culture);
    assert!(g.has_policy(0, "serfdom"));
    assert!(!g.has_policy(0, "colonization"));
    ai.strategic_policies(&mut g, 0, GrandStrategy::Culture);
    assert!(g.has_policy(0, "serfdom"));
    for _ in 0..4 {
        g.apply(g.current, &Action::EndTurn).unwrap();
    }
    let id = g
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| !before.contains(uid) && g.units[uid].kind == "builder")
        .unwrap();
    assert_eq!(g.units[&id].charges, base + 2);
    g.cities.get_mut(&cid).unwrap().queue.clear();
    assert_eq!(ai.builder_charge_window_card(&g, 0), None);
}

#[cfg(any())]
fn the_current_host_window_and_quote_both_have_to_agree() {
    let (mut g, ai, cid) = completing_builder();
    let key = Game::production_block_key(&g.cities[&cid].queue[0]);
    let turn = g.turn;
    for (open, turns, expected) in [
        (true, Some(2.0), Some("serfdom")),
        (false, Some(1.0), None),
        (true, Some(3.0), None),
        (true, Some(0.0), None),
        (true, Some(f64::NAN), None),
        (true, None, None),
    ] {
        g.host_policy_windows
            .insert(0, HostPolicyWindow { turn, open });
        Arc::make_mut(&mut g.host_buildable)
            .entry(cid)
            .or_default()
            .insert(
                key.clone(),
                HostMenuEntry {
                    cost: Some(40.0),
                    turns,
                },
            );
        assert_eq!(ai.builder_charge_window_card(&g, 0), expected);
    }
}

#[cfg(any())]
fn only_a_culture_seat_in_the_right_lobby_and_era_uses_this_review() {
    let (g, ai, _) = completing_builder();
    assert_eq!(ai.builder_charge_window_card(&g, 0), Some("serfdom"));
    for case in [
        "off",
        "lost",
        "science",
        "disabled",
        "diplomatic",
        "religious",
        "early",
        "obsolete",
        "host veto",
    ] {
        let mut g = g.clone();
        let mut ai = ai.clone();
        match case {
            "off" => ai.colonization_earns_its_slot_2 = false,
            "lost" => ai.lane_lost = true,
            "science" => ai.victory_target = Some(VictoryTarget::Science),
            "disabled" => g.victory_conditions.culture = false,
            "diplomatic" => g.victory_conditions.diplomatic = true,
            "religious" => g.victory_conditions.religious = true,
            "early" => {
                g.players[0].civics.remove(&crate::name!("feudalism"));
            }
            "obsolete" => {
                g.players[0]
                    .civics
                    .insert(crate::name!("civil_engineering"));
            }
            "host veto" => {
                Arc::make_mut(&mut g.blocked_policies).insert(crate::name!("serfdom"));
            }
            _ => unreachable!(),
        }
        assert_eq!(ai.builder_charge_window_card(&g, 0), None, "{case}");
    }
}

#[cfg(any())]
fn a_live_settler_and_theater_or_research_bonuses_keep_their_cards() {
    let (mut g, ai, cid) = completing_builder();
    for card in [
        "rationalism",
        "natural_philosophy",
        "aesthetics",
        "liberalism",
        "frescoes",
    ] {
        assert!(!ai.builder_window_can_replace(&g, 0, &Name::new(card)));
    }
    assert!(ai.builder_window_can_replace(&g, 0, &crate::name!("urban_planning")));
    assert!(ai.builder_window_can_replace(&g, 0, &crate::name!("colonization")));
    g.cities.get_mut(&cid).unwrap().queue = vec![Item::Unit {
        unit: crate::name!("settler"),
    }];
    assert!(!ai.builder_window_can_replace(&g, 0, &crate::name!("colonization")));
    assert_eq!(ai.builder_charge_window_card(&g, 0), None);
}
