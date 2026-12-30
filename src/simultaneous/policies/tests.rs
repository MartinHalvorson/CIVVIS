//! The host accepts one complete set of policies per major per cycle. A
//! submitted edit is still accounted for when the request cannot stand.
use super::*;
use crate::game::GameOptions;
use crate::name::Name;
use crate::setup::{BaseRuleset, GameSpeed, TurnStructure};
use crate::simultaneous::{receipts, step_observed_cycle_with_receipts, Ai, Bindings};
use std::num::NonZeroUsize;

fn put(policy: &str) -> Action {
    Action::SlotPolicy {
        policy: Name::new(policy),
    }
}
fn remove(policy: &str) -> Action {
    Action::UnslotPolicy {
        policy: Name::new(policy),
    }
}

fn opening() -> Game {
    let mut g = Game::new_full(1, 20, 14, 7717, 300, 0, false);
    g.game_speed = GameSpeed::Online;
    g.duel_trades = Some(DuelTrades::CplFfa);
    g.turn = 10;
    g.players[0].civics.insert(crate::name!("code_of_laws"));
    g.players[0].gold = 500.;
    g
}

fn with_cards() -> Game {
    let mut g = opening();
    g.players[0].government = Some("chiefdom".to_owned());
    for action in [put("discipline"), put("god_king")] {
        g.apply(0, &action).unwrap();
    }
    g.turn += 1;
    g
}

fn commit(g: &mut Game, mut actions: Vec<Action>, expect: &[bool]) {
    assert_eq!(actions.len(), expect.len());
    let mut rows = Vec::new();
    receipts::submit(&mut rows, g.turn, 0, &actions);
    let mut census = SimultaneousCensus::default();
    census.commit_orders(
        g,
        0,
        &mut actions,
        Bindings::default(),
        g.next_id,
        &mut rows,
    );
    let kept = expect.iter().filter(|&&ok| ok).count();
    assert_eq!(census.applied, kept as u64);
    assert_eq!(census.dropped, (actions.len() - kept) as u64);
    for (i, row) in rows.iter().enumerate() {
        assert_eq!(row.index, i);
        assert_eq!(row.bound.as_ref(), Some(&actions[i]));
        assert_eq!(
            row.outcome,
            if expect[i] {
                OrderOutcome::Committed
            } else {
                OrderOutcome::Dropped
            }
        );
    }
}

#[test]
fn fill_a_new_government_then_act_but_never_use_two_sets_of_bonuses() {
    let mut g = opening();
    let orders = vec![
        Action::Government {
            government: crate::name!("chiefdom"),
        },
        put("discipline"),
        put("god_king"),
        Action::Research {
            tech: crate::name!("mining"),
        },
        remove("god_king"),
        put("urban_planning"),
    ];
    let mut earlier = g.clone();
    commit(
        &mut g,
        orders.clone(),
        &[true, true, true, true, false, false],
    );
    for action in &orders[..4] {
        earlier.apply(0, action).unwrap();
    }
    assert_eq!(g.log.len(), 4);
    assert_eq!(g.players[0].policies, earlier.players[0].policies);
    assert_eq!(g.players[0].policy_clock, earlier.players[0].policy_clock);
    assert_eq!(g.players[0].gold, earlier.players[0].gold);
    assert_eq!(g.players[0].research, earlier.players[0].research);
    assert_eq!(g.next_id, earlier.next_id);
    assert_eq!(
        g.log.iter().collect::<Vec<_>>(),
        earlier.log.iter().collect::<Vec<_>>()
    );
}

#[test]
fn an_interrupted_or_no_change_request_spends_nothing_and_cannot_open_the_deck() {
    for edits in [
        vec![remove("god_king")],
        vec![remove("god_king"), put("discipline")],
        vec![remove("god_king"), put("god_king")],
        vec![remove("god_king"), put("serfdom")],
        vec![
            remove("god_king"),
            put("urban_planning"),
            remove("discipline"),
        ],
    ] {
        let mut g = with_cards();
        let before = g.clone();
        let size = edits.len();
        commit(&mut g, edits, &vec![false; size]);
        assert_eq!(g.log.len(), before.log.len());
        assert_eq!(g.players[0].policies, before.players[0].policies);
        assert_eq!(g.players[0].gold, before.players[0].gold);
        assert_eq!(g.players[0].policy_clock, before.players[0].policy_clock);
        assert_eq!(g.policy_change_cost(0), 50.);
    }
}

#[test]
fn returning_to_a_former_government_keeps_its_cards_out_of_reach_during_anarchy() {
    let mut g = opening();
    let chiefdom = Action::Government {
        government: crate::name!("chiefdom"),
    };
    for action in [chiefdom.clone(), put("discipline"), put("god_king")] {
        g.apply(0, &action).unwrap();
    }
    g.turn += 1;
    g.players[0]
        .civics
        .insert(crate::name!("political_philosophy"));
    g.open_government(0);
    g.apply(
        0,
        &Action::Government {
            government: crate::name!("oligarchy"),
        },
    )
    .unwrap();
    g.turn += 1;
    g.open_government(0);
    let mut expected = g.clone();
    expected.apply(0, &chiefdom).unwrap();
    assert!(expected.in_anarchy(0));
    assert!(expected.players[0].government.is_none());
    assert_eq!(expected.players[0].policies.len(), 2);
    commit(
        &mut g,
        vec![chiefdom, remove("discipline"), remove("god_king")],
        &[true, false, false],
    );
    assert!(g.in_anarchy(0));
    assert_eq!(g.log.len(), expected.log.len());
    assert_eq!(g.players[0].policies, expected.players[0].policies);
    assert_eq!(g.players[0].policy_clock, expected.players[0].policy_clock);
    assert_eq!(g.players[0].gold, expected.players[0].gold);
}

#[test]
fn no_existing_cards_can_open_the_policy_tab_without_a_government() {
    let mut g = with_cards();
    g.players[0].government = None;
    assert!(!g.in_anarchy(0));
    let before = g.clone();
    commit(
        &mut g,
        vec![remove("discipline"), remove("god_king")],
        &[false, false],
    );
    assert_eq!(g.players[0].policies, before.players[0].policies);
    assert_eq!(g.players[0].gold, before.players[0].gold);
    assert_eq!(g.players[0].policy_clock, before.players[0].policy_clock);
}

#[test]
fn a_lost_wildcard_slot_requires_the_remaining_cards_to_fit_the_right_rows() {
    let mut g = with_cards();
    // A third card had a wildcard. Keeping both military cards would
    // now leave Chiefdom's economic slot vacant despite the right count.
    g.players[0].policies.insert(crate::name!("survey"));
    let before = g.clone();
    commit(&mut g, vec![remove("god_king")], &[false]);
    assert_eq!(g.players[0].policies, before.players[0].policies);
    assert_eq!(g.players[0].gold, before.players[0].gold);
    assert_eq!(g.players[0].policy_clock, before.players[0].policy_clock);
    commit(&mut g, vec![remove("survey")], &[true]);
    assert_eq!(g.players[0].policies, with_cards().players[0].policies);
}

#[test]
fn pay_once_or_wait_for_an_affordable_turn() {
    let mut g = with_cards();
    g.players[0].gold = 49.;
    let orders = vec![remove("god_king"), put("urban_planning")];
    commit(&mut g, orders.clone(), &[false, false]);
    assert_eq!(g.players[0].gold, 49.);
    g.turn += 1;
    commit(&mut g, orders, &[true, true]);
    assert_eq!(g.players[0].gold, 4.);
    assert!(g.players[0]
        .policies
        .contains(&crate::name!("urban_planning")));
}

#[test]
fn rejection_does_not_use_the_confirmation_or_interrupt_following_orders() {
    let mut g = with_cards();
    commit(
        &mut g,
        vec![
            remove("god_king"),
            Action::Research {
                tech: crate::name!("mining"),
            },
            remove("god_king"),
            put("urban_planning"),
        ],
        &[false, true, true, true],
    );
    assert_eq!(g.players[0].gold, 450.);
}

#[test]
fn keep_the_ordinary_and_mirrored_order_paths() {
    let mut g = with_cards();
    g.duel_trades = None;
    assert!(!one_confirmation(&g, 0));
    commit(&mut g, vec![remove("god_king")], &[true]);
    g.duel_trades = Some(DuelTrades::CplFfa);
    std::sync::Arc::make_mut(&mut g.host_observed).insert((0, 0));
    assert!(!one_confirmation(&g, 0));
}

#[derive(Clone)]
struct EditThenChange;
impl Ai for EditThenChange {
    fn take_turn(&mut self, g: &mut Game, seat: usize) {
        for action in [
            put("discipline"),
            put("god_king"),
            Action::Research {
                tech: crate::name!("mining"),
            },
            remove("god_king"),
            put("urban_planning"),
        ] {
            g.apply(seat, &action).unwrap();
        }
    }
}

#[test]
fn the_real_submission_limit_cannot_leave_an_empty_slot_even_without_a_journal() {
    let mut table = Game::new_with(GameOptions {
        base_ruleset: BaseRuleset::CplPractice,
        turn_structure: TurnStructure::Simultaneous,
        speed: GameSpeed::Online.id().to_owned(),
        disaster_intensity: 0,
        barbarians: false,
        seat_cheat_levels: (0..2).map(|p| (p, 0)).collect(),
        ..GameOptions::new(2, 42, 28, 33021, 250, 0)
    });
    table.duel_trades = Some(DuelTrades::CplFfa);
    table.set_fog_memory(true);
    for p in 0..2 {
        table.players[p].government = Some("chiefdom".to_owned());
        table.players[p].civics.insert(crate::name!("code_of_laws"));
    }
    for cap in 1..=5 {
        let mut g = table.clone();
        let mut rows = vec![];
        let mut counts = SimultaneousCensus::default();
        let limit = NonZeroUsize::new(cap);
        assert!(step_observed_cycle_with_receipts(
            &mut g,
            &mut [EditThenChange, EditThenChange],
            &mut counts,
            limit,
            &mut rows
        ));
        assert_eq!(rows.len(), 2 * cap);
        let mut other = table.clone();
        let mut plain = SimultaneousCensus::default();
        assert!(crate::simultaneous::step_observed_cycle_with_limit(
            &mut other,
            &mut [EditThenChange, EditThenChange],
            &mut plain,
            limit.unwrap()
        ));
        assert_eq!(counts.applied, plain.applied);
        assert_eq!(counts.dropped, plain.dropped);
        for p in 0..2 {
            let cards = &g.players[p].policies;
            assert_eq!(cards, &other.players[p].policies);
            assert_eq!(cards.len(), if cap == 1 { 0 } else { 2 });
            assert_eq!(cards.contains(&crate::name!("god_king")), cap >= 2);
        }
        for row in rows {
            assert_eq!(
                row.outcome,
                if cap >= 2 && row.index < 3 {
                    OrderOutcome::Committed
                } else {
                    OrderOutcome::Dropped
                }
            );
        }
    }
}
