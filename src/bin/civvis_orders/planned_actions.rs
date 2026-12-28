//! The turn the AI took on its own copy of the board, as orders for the host.

use super::*;
use civvis::ai::AdvancedAi;
use civvis::game::Game;
use std::collections::BTreeMap;

/// What the planned actions left beside the orders.
#[derive(Default)]
pub(super) struct Crossed {
    /// Work held to the plot the plan chose for it.
    pub(super) bound_work: builder_work_sites::BoundSites,
    /// Actions that became no order.
    pub(super) skipped: untranslated::Tally,
}

/// Add an order for every action of ours that `planned_game` logged from entry
/// `begin` on. `ours` learns what each city was asked for, so that the next
/// turn can tell our own plan from the ladder's. `positions` holds where the
/// orders before these leave a unit that moved, and is kept up to date.
#[allow(clippy::too_many_arguments)]
pub(super) fn append(
    ai: &AdvancedAi,
    mirror_state: &mirror::LiveMirror,
    state: &mirror::StateSnapshot,
    planned_game: &Game,
    begin: usize,
    ours: &mut BTreeMap<i64, String>,
    positions: &mut BTreeMap<u32, civvis::Pos>,
    orders: &mut Vec<Order>,
    note_bits: &mut Vec<String>,
) -> Crossed {
    let mut crossed = Crossed::default();
    let mut walks = walk_steps::Reader::default();
    let paid_scout = native_contact_hull::paid_scout(ai, mirror_state, state);
    let mut scout_kept = false;
    let mut policies_changed = false;
    for (index, (seat, action)) in (begin..).zip(planned_game.log.since(begin)) {
        if *seat != 0 {
            continue;
        }
        if matches!(
            action,
            Action::SlotPolicy { .. } | Action::UnslotPolicy { .. }
        ) {
            policies_changed = true;
            continue;
        }
        if let Action::MoveTo { unit, .. } | Action::Move { unit, .. } = action {
            // A one-order walk crosses with the steps it took. Each step is the
            // order a hand-stepped walk would have sent; `decide` folds them
            // and sends the host the last hex.
            let trails = planned_game.chronicle.unit_move_trails.iter();
            let steps = walks.steps_before(trails, planned_game.turn, action);
            orders.extend(steps.into_iter().filter_map(|to| {
                let step = Action::Move { unit: *unit, to };
                translate_with_pos(&step, mirror_state, state, positions)
                    .filter(|order| order.verb.as_deref() == Some("MOVE_TO"))
            }));
        }
        if matches!(action, Action::Trade { offer, .. } if !offer.great_works.is_empty())
            && (ai.culture_keeps_its_great_works(&mirror_state.game) || work_sale::queued(orders))
        {
            crossed.skipped.record(mirror_state, positions, action);
            continue;
        }
        let Some(mut order) = translate_with_pos(action, mirror_state, state, positions) else {
            crossed.skipped.record(mirror_state, positions, action);
            continue;
        };
        if let Action::Spread { unit } = action {
            if let (Some(actor), Some(&intended)) = (order.subject, positions.get(unit)) {
                crossed
                    .bound_work
                    .bind_spread(actor, intended, &mirror_state.game);
            }
        }
        if let Some(site) = planned_game.log.work_site(index) {
            crossed.bound_work.bind(&mut order, site);
        }
        if let (Action::Produce { item, .. }, "produce") = (action, order.kind) {
            let keeps_its_scout = paid_scout.filter(|(city, _)| {
                Some(city.id) == order.subject
                    && order
                        .verb
                        .as_deref()
                        .is_some_and(|next| native_contact_hull::routine_work_can_wait(city, next))
                    && AdvancedAi::routine_contact_hull_displacement(&mirror_state.game, item)
            });
            if let Some((city, scout)) = keeps_its_scout {
                ours.insert(city.id, scout.to_string());
                scout_kept = true;
                continue;
            }
        }
        if order.kind == "produce" {
            if let (Some(city), Some(item)) = (order.subject, &order.verb) {
                ours.insert(city, item.clone());
            }
        }
        orders.push(order);
    }
    let gated = filter_live_fortify_orders(orders, mirror_state, planned_game, begin, state);
    crossed.skipped.add("fortify_spent_or_swapped", gated);
    let stacked = defer_same_frame_stacked_ranged_attacks(orders, mirror_state);
    note_bits.push_count("deferred_stacked_ranged", stacked);
    if policies_changed {
        let locked = policy_deck_cards_not_currently_legal(planned_game, &mirror_state.game, 0);
        if locked.is_empty() {
            orders.push(policy_deck_order(planned_game, 0));
        } else {
            note_bits.push(format!(
                "policy_deck_deferred_future_unlocks={}",
                locked.join(",")
            ));
        }
    }
    if scout_kept {
        note_bits.push("native_paid_contact_hull_kept=1".to_string());
    }
    crossed
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The board of `tests::local_barbarian_defense_board`, its city's host
    /// number, and what `append` makes of `actions` taken on a copy of it.
    fn cross(actions: &[(usize, Action)]) -> (Vec<Order>, Vec<String>, BTreeMap<i64, String>) {
        let (snapshot, state) = crate::tests::local_barbarian_defense_board();
        let mirror = mirror::LiveMirror::new(&snapshot, &state, 2, 1, 500, 0);
        let mut planned = mirror.game.clone();
        let begin = planned.log.len();
        for (seat, action) in actions {
            planned.log.push(*seat, action.clone());
        }
        let (mut orders, mut note, mut ours) = (Vec::new(), Vec::new(), BTreeMap::new());
        let crossed = append(
            &AdvancedAi::new(),
            &mirror,
            &state,
            &planned,
            begin,
            &mut ours,
            &mut BTreeMap::new(),
            &mut orders,
            &mut note,
        );
        crossed.skipped.note(&mut note);
        (orders, note, ours)
    }

    #[test]
    fn a_shortened_walk_can_still_spread_only_to_the_planned_city() {
        use civvis::hex::offset_to_axial;
        let (snapshot, mut state) = crate::tests::local_barbarian_defense_board();
        state.cities.push(mirror::StateCity {
            id: 8,
            name: "Other".to_string(),
            x: 8,
            y: 4,
            pop: 4,
            ..Default::default()
        });
        state.units = vec![mirror::StateUnit {
            id: 91,
            kind: "UNIT_APOSTLE".to_string(),
            x: 7,
            y: 4,
            spread_charges: Some(4),
            ..Default::default()
        }];
        let mirror = mirror::LiveMirror::new(&snapshot, &state, 2, 1, 500, 0);
        let unit = mirror.uid_of[&91];
        let mut planned = mirror.game.clone();
        let start = planned.log.len();
        for x in [6, 5] {
            planned.log.push(
                0,
                Action::Move {
                    unit,
                    to: offset_to_axial(x, 4),
                },
            );
        }
        planned.log.push(0, Action::Spread { unit });
        let mut orders = vec![];
        let work = append(
            &AdvancedAi::new(),
            &mirror,
            &state,
            &planned,
            start,
            &mut Default::default(),
            &mut Default::default(),
            &mut orders,
            &mut vec![],
        )
        .bound_work;
        assert_eq!(orders.len(), 3);
        let spread = orders.pop().unwrap();
        assert_eq!(spread.verb.as_deref(), Some("SPREAD_RELIGION"));
        assert_eq!(spread.pos, None);
        let check = |arrival: Option<(i32, i32)>, expected: usize| {
            let mut steps = Vec::new();
            if let Some(pos) = arrival {
                steps.push(Order {
                    kind: "unit",
                    subject: Some(91),
                    verb: Some("MOVE_TO".into()),
                    pos: Some(pos),
                });
            }
            steps.push(Order {
                kind: spread.kind,
                subject: spread.subject,
                verb: spread.verb.clone(),
                pos: spread.pos,
            });
            assert_eq!(
                work.defer_unreached(&mut steps, &state),
                expected,
                "{arrival:?}"
            );
            assert_eq!(
                steps
                    .iter()
                    .any(|row| row.verb.as_deref() == Some("SPREAD_RELIGION")),
                expected == 0
            );
            assert_eq!(
                steps
                    .iter()
                    .filter(|row| row.verb.as_deref() == Some("MOVE_TO"))
                    .count(),
                usize::from(arrival.is_some())
            );
        };
        check(Some((5, 4)), 0);
        check(Some((4, 4)), 0);
        check(Some((3, 4)), 0);
        check(Some((6, 4)), 1);
        check(Some((8, 4)), 1);
        check(None, 1);
        // No charge of another unit can depend on this unit's walk.
        let mut other = vec![
            Order {
                kind: "unit",
                subject: Some(22),
                verb: Some("MOVE_TO".into()),
                pos: Some((5, 4)),
            },
            spread,
            Order {
                kind: "unit",
                subject: Some(22),
                verb: Some("SPREAD_RELIGION".into()),
                pos: None,
            },
        ];
        assert_eq!(work.defer_unreached(&mut other, &state), 1);
        assert_eq!(other.len(), 2);
        assert!(other.iter().all(|row| row.subject == Some(22)));
    }

    fn warrior() -> Action {
        let (snapshot, state) = crate::tests::local_barbarian_defense_board();
        let mirror = mirror::LiveMirror::new(&snapshot, &state, 2, 1, 500, 0);
        Action::Produce {
            city: mirror.cid_of[&7],
            item: civvis::game::Item::Unit {
                unit: civvis::name!("warrior"),
            },
        }
    }

    #[test]
    fn a_build_crosses_and_is_remembered_as_ours() {
        let (orders, note, ours) = cross(&[(0, warrior())]);
        assert_eq!(orders.len(), 1);
        assert_eq!((orders[0].kind, orders[0].subject), ("produce", Some(7)));
        assert_eq!(orders[0].verb.as_deref(), Some("UNIT_WARRIOR"));
        assert_eq!(ours, [(7, "UNIT_WARRIOR".to_string())].into());
        assert!(note.is_empty(), "{note:?}");
    }

    #[test]
    fn a_rivals_action_stays_out_and_our_own_is_never_lost_unsaid() {
        let (orders, note, ours) = cross(&[(1, warrior()), (0, Action::EndTurn)]);
        assert!(orders.is_empty() && ours.is_empty());
        assert_eq!(note[0], "skipped EndTurn=1");
    }

    #[test]
    fn a_changed_deck_crosses_once_and_whole() {
        let slot = |policy| Action::UnslotPolicy { policy };
        let (orders, _, _) = cross(&[
            (0, slot(civvis::name!("discipline"))),
            (0, slot(civvis::name!("survey"))),
        ]);
        let kinds: Vec<&str> = orders.iter().map(|order| order.kind).collect();
        assert_eq!(kinds, ["policy_deck"]);
    }
}
