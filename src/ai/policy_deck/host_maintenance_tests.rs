//! A live bill is a measurement of the current policy deck only.
use super::*;
use crate::game::{HostMaintenance, HostPolicyWindow, HostUnitFacts};
use std::sync::Arc;

fn observed() -> (Game, Weights) {
    let mut g = Game::new_full(2, 20, 14, 95_488, 120, 0, false);
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    g.players[0].government = Some("chiefdom".to_owned());
    g.players[0].civics.insert(crate::name!("code_of_laws"));
    g.players[0].civics.insert(crate::name!("state_workforce"));
    g.players[0].policies.clear();
    for (i, cost) in [0.0, 1.0, 5.0, 9.0].into_iter().enumerate() {
        let id = g.spawn_test_unit("warrior", usize::from(i == 3), (4 + i as i32, 6));
        if i == 2 {
            g.units.get_mut(&id).unwrap().formation = 2;
        }
        Arc::make_mut(&mut g.host_unit_facts).insert(
            id,
            HostUnitFacts {
                maintenance: Some(cost),
                ..Default::default()
            },
        );
    }
    // Include costs outside the roster. This is still the real bill the
    // reserve and treasury should use, even as the scorer tries swaps.
    Arc::make_mut(&mut g.host_maintenance).insert(
        0,
        HostMaintenance {
            units: Some(10.0),
            ..Default::default()
        },
    );
    let w = Weights {
        policy_deck: PolicyDeck::Live,
        pol_gold: 2.0,
        // Isolate upkeep so the empire score differences are exact.
        pol_military: 0.0,
        pol_swap_margin: 0.0,
        ..Weights::default()
    };
    (g, w)
}

fn score(g: &mut Game, w: &Weights, card: Name, enabled: bool) -> f64 {
    let deck = g.players[0].policies.clone();
    let candidate = (0usize, g.rules.policies[card].slot.clone(), card);
    let (current, reads) = reading_with_policy_trace(g, 0, w, enabled, false);
    let parts = ReadingParts::new(g, 0, w, enabled, false);
    assert_eq!(current, parts.reading(w));
    assert_eq!(reads.card_is_inert(&g.rules, card), !enabled);
    let full = policy_card_score(g, 0, w, &candidate, current, &reads, enabled, false);
    let cached = policy_card_score_by_parts(g, 0, w, &candidate, &parts, current, enabled, false);
    assert_eq!(full, cached);
    assert_eq!(g.players[0].policies, deck);
    assert_eq!(g.unit_gold_maintenance(0), 10.0);
    full.0
}

#[cfg(any())]
fn the_discount_is_capped_per_paying_formation_on_both_sides_of_a_swap() {
    let (mut g, w) = observed();
    let first = crate::name!("conscription");
    let second = crate::name!("levee_en_masse");
    assert_eq!(g.modeled_unit_maintenance(0), 6.0);
    assert_eq!(score(&mut g, &w, first, false), 0.0);
    for (card, saved) in [(first, 2.0), (second, 3.0)] {
        assert_eq!(score(&mut g, &w, card, true), saved * w.pol_gold);
        g.players[0].policies.insert(card);
        g.board_written();
        assert_eq!(g.modeled_unit_maintenance(0), 6.0 - saved);
        assert_eq!(score(&mut g, &w, card, true), saved * w.pol_gold);
        g.players[0].policies.remove(&card);
        g.board_written();
    }
}

#[cfg(any())]
fn a_levied_formation_quotes_a_price_but_saves_no_gold() {
    let (mut g, w) = observed();
    let id = g.units.values().find(|u| u.formation == 2).unwrap().id;
    assert_eq!(g.host_unit_facts[&id].maintenance, Some(5.0));
    g.units.get_mut(&id).unwrap().levied_from = Some(1);
    g.board_written();
    assert_eq!(g.modeled_unit_maintenance(0), 1.0);
    for card in [crate::name!("conscription"), crate::name!("levee_en_masse")] {
        assert_eq!(score(&mut g, &w, card, true), w.pol_gold);
    }
}

#[cfg(any())]
fn the_map_and_mission_record_describe_one_spy_with_one_discount() {
    let (mut g, w) = observed();
    let id = g.spawn_test_unit("spy", 0, (8, 6));
    g.spies.insert(
        id,
        crate::game::Spy {
            id,
            owner: 0,
            level: 0,
            promotions: Default::default(),
            city: None,
            ready_turn: 0,
            mission: None,
            sources_city: None,
            sources_until: 0,
            captured_by: None,
        },
    );
    for on_map in [true, false] {
        if !on_map {
            g.remove_unit(id);
            assert!(g.spies.contains_key(&id));
        }
        assert_eq!(g.modeled_unit_maintenance(0), 10.0);
        assert_eq!(
            score(&mut g, &w, crate::name!("conscription"), true),
            3.0 * w.pol_gold
        );
        assert_eq!(
            score(&mut g, &w, crate::name!("levee_en_masse"), true),
            5.0 * w.pol_gold
        );
    }
}

#[cfg(any())]
fn a_host_policy_lock_still_blocks_relief_and_a_free_window_can_take_it() {
    let (mut g, w) = observed();
    let card = crate::name!("conscription");
    let turn = g.turn;
    for open in [false, true] {
        g.host_policy_windows
            .insert(0, HostPolicyWindow { turn, open });
        revise_policy_deck(&mut g, 0, &w, None, true, false, true);
        assert_eq!(g.players[0].policies.contains(&card), open);
        assert_eq!(g.unit_gold_maintenance(0), 10.0);
    }
}

#[cfg(any())]
fn a_board_without_a_host_total_bills_the_same_unit_prices() {
    let (mut g, _) = observed();
    g.host_maintenance = Arc::default();
    for card in [
        None,
        Some(crate::name!("conscription")),
        Some(crate::name!("levee_en_masse")),
    ] {
        g.players[0].policies = card.into_iter().collect();
        g.board_written();
        assert_eq!(g.unit_gold_maintenance(0), g.modeled_unit_maintenance(0));
    }
}
