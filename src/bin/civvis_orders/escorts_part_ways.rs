//! A Settler leaves its escort before the two are sent to different tiles.
//!
//! Units linked on the host move as one: an order to either takes both along.
//! In a single player game Civ VI links a computer player's Settler to the unit
//! on its tile as the turn ends, a link CIVVIS never ordered. In
//! `single-20261224T091016Z` (seat 1, t25 to t27) the Settler walked onto its
//! site, its Archer's own order then walked both off it, and no city was founded
//! for three turns.

use super::{offset_distance, Order};
use civvis::mirror::StateSnapshot;

/// Where this reply's orders leave the unit, if they move it.
fn walks_to(orders: &[Order], id: i64) -> Option<(i32, i32)> {
    orders
        .iter()
        .rev()
        .find(|order| {
            order.kind == "unit"
                && order.subject == Some(id)
                && order.verb.as_deref() == Some("MOVE_TO")
        })
        .and_then(|order| order.pos)
}

/// The simulated Settler has to unlink to walk on its own. When its guard
/// then chooses exactly the same step, leave the native escort intact. Keep
/// both MOVE_TO rows for the mod's reach, escort and capture checks.
pub(super) fn keep_shared_steps(orders: &mut Vec<Order>, state: &StateSnapshot) -> usize {
    if state.frame != 0 || !state.seat.order_queue || state.deals.is_none() {
        return 0;
    }
    let mut kept = 0;
    for index in (0..orders.len()).rev() {
        let exit = &orders[index];
        if exit.kind != "unit" || exit.verb.as_deref() != Some("EXIT_FORMATION") {
            continue;
        }
        let Some(settler) = state.units.iter().find(|u| {
            Some(u.id) == exit.subject && u.kind == "UNIT_SETTLER" && u.formation_count == 2
        }) else {
            continue;
        };
        let from = (settler.x, settler.y);
        let mut others = state
            .units
            .iter()
            .filter(|u| u.id != settler.id && (u.x, u.y) == from);
        let Some(guard) = others.next() else {
            continue;
        };
        if others.next().is_some()
            || guard.formation_count != 2
            || guard.combat <= 0.0
            || [settler, guard]
                .iter()
                .any(|u| u.embarked != Some(false) || u.moves <= 0.0)
        {
            continue;
        }
        // An attachment from a third unit can change what moves together.
        let member = |id| id == settler.id || id == guard.id;
        if orders.iter().any(|row| {
            row.kind == "unit"
                && matches!(
                    row.verb.as_deref(),
                    Some("ENTER_FORMATION" | "FORM_CORPS" | "FORM_ARMY")
                )
                && row.pos.is_some_and(|(_, id)| member(i64::from(id)))
        }) {
            continue;
        }
        let mut pair = orders
            .iter()
            .enumerate()
            .filter(|(_, row)| row.kind == "unit" && row.subject.is_some_and(member));
        let (Some((first, _)), Some((_, walk)), Some((_, escort)), None) =
            (pair.next(), pair.next(), pair.next(), pair.next())
        else {
            continue;
        };
        if first == index
            && walk.subject == Some(settler.id)
            && escort.subject == Some(guard.id)
            && walk.verb.as_deref() == Some("MOVE_TO")
            && escort.verb == walk.verb
            && walk.pos == escort.pos
            && walk.pos.is_some_and(|to| offset_distance(from, to) == 1)
        {
            orders.remove(index);
            kept += 1;
        }
    }
    kept
}

/// Put an `EXIT_FORMATION` before the first order of every linked Settler whose
/// tile mate is sent somewhere else. Returns how many were put in.
pub(super) fn part(orders: &mut Vec<Order>, state: &StateSnapshot) -> usize {
    let mut parted = 0;
    for settler in state
        .units
        .iter()
        .filter(|unit| unit.kind == "UNIT_SETTLER" && unit.formation_count > 1)
    {
        let Some(site) = walks_to(orders, settler.id) else {
            continue;
        };
        let mates: Vec<i64> = state
            .units
            .iter()
            .filter(|unit| {
                unit.id != settler.id
                    && unit.formation_count > 1
                    && (unit.x, unit.y) == (settler.x, settler.y)
            })
            .map(|unit| unit.id)
            .collect();
        let ours = |order: &Order| {
            order.kind == "unit"
                && order
                    .subject
                    .is_some_and(|id| id == settler.id || mates.contains(&id))
        };
        let walks_apart = mates
            .iter()
            .any(|mate| walks_to(orders, *mate).is_some_and(|to| to != site));
        let link_already_ordered = orders.iter().any(|order| {
            ours(order)
                && matches!(
                    order.verb.as_deref(),
                    Some("EXIT_FORMATION" | "ENTER_FORMATION")
                )
        });
        if !walks_apart || link_already_ordered {
            continue;
        }
        let Some(first) = orders.iter().position(ours) else {
            continue;
        };
        orders.insert(
            first,
            Order {
                kind: "unit",
                subject: Some(settler.id),
                verb: Some("EXIT_FORMATION".to_string()),
                pos: None,
            },
        );
        parted += 1;
    }
    parted
}

#[cfg(test)]
mod tests {
    use super::*;
    use civvis::mirror::StateUnit;

    const SETTLER: i64 = 1376267;
    const ARCHER: i64 = 1310733;

    fn unit(subject: i64, verb: &str, pos: Option<(i32, i32)>) -> Order {
        Order {
            kind: "unit",
            subject: Some(subject),
            verb: Some(verb.to_string()),
            pos,
        }
    }

    /// `single-20261224T091016Z` seat 1 t25: both on (14, 29), linked.
    fn board() -> StateSnapshot {
        let units = [(SETTLER, "UNIT_SETTLER"), (ARCHER, "UNIT_ARCHER")]
            .into_iter()
            .map(|(id, kind)| StateUnit {
                id,
                kind: kind.to_string(),
                x: 14,
                y: 29,
                formation_count: 2,
                ..Default::default()
            })
            .collect();
        StateSnapshot {
            units,
            ..Default::default()
        }
    }

    fn verbs(orders: &[Order]) -> Vec<(Option<i64>, &str)> {
        orders
            .iter()
            .map(|order| (order.subject, order.verb.as_deref().unwrap_or("")))
            .collect()
    }

    #[test]
    fn a_settler_founding_here_leaves_the_archer_that_walks_on() {
        let city = Order {
            kind: "produce",
            subject: Some(ARCHER), // Native cities and units can share an id.
            verb: Some("UNIT_BUILDER".to_string()),
            pos: None,
        };
        let mut orders = vec![
            city,
            unit(SETTLER, "MOVE_TO", Some((14, 28))),
            unit(ARCHER, "MOVE_TO", Some((15, 28))),
            unit(SETTLER, "FOUND_CITY", Some((14, 28))),
        ];
        assert_eq!(part(&mut orders, &board()), 1);
        assert_eq!(
            verbs(&orders),
            vec![
                (Some(ARCHER), "UNIT_BUILDER"),
                (Some(SETTLER), "EXIT_FORMATION"),
                (Some(SETTLER), "MOVE_TO"),
                (Some(ARCHER), "MOVE_TO"),
                (Some(SETTLER), "FOUND_CITY"),
            ]
        );
        assert_eq!(part(&mut orders, &board()), 0, "asked once");
    }

    #[test]
    fn the_link_goes_before_the_escorts_order_when_that_comes_first() {
        let mut orders = vec![
            unit(ARCHER, "MOVE_TO", Some((15, 28))),
            unit(SETTLER, "MOVE_TO", Some((14, 28))),
        ];
        assert_eq!(part(&mut orders, &board()), 1);
        assert_eq!(verbs(&orders)[0], (Some(SETTLER), "EXIT_FORMATION"));
    }

    #[test]
    fn a_pair_that_ends_together_stays_linked() {
        let mut orders = vec![
            unit(SETTLER, "MOVE_TO", Some((14, 28))),
            unit(ARCHER, "MOVE_TO", Some((15, 29))),
            unit(ARCHER, "MOVE_TO", Some((14, 28))),
        ];
        assert_eq!(part(&mut orders, &board()), 0);
        assert_eq!(orders.len(), 3);
    }

    fn shared_step() -> (StateSnapshot, Vec<Order>) {
        let mut state = board();
        state.seat.order_queue = true;
        state.deals = Some(serde_json::json!({}));
        for actor in &mut state.units {
            actor.moves = 2.0;
            actor.embarked = Some(false);
        }
        state.units[1].combat = 15.0;
        let to = Some((14, 28));
        let orders = vec![
            unit(SETTLER, "EXIT_FORMATION", None),
            unit(SETTLER, "MOVE_TO", to),
            unit(ARCHER, "MOVE_TO", to),
        ];
        (state, orders)
    }

    #[test]
    fn one_step_under_escort_keeps_both_walks_for_the_capture_check() {
        let (state, mut orders) = shared_step();
        assert_eq!(keep_shared_steps(&mut orders, &state), 1);
        assert_eq!(part(&mut orders, &state), 0);
        assert_eq!(
            verbs(&orders),
            [(Some(SETTLER), "MOVE_TO"), (Some(ARCHER), "MOVE_TO")]
        );
        assert!(orders.iter().all(|order| order.pos == Some((14, 28))));
    }

    #[test]
    fn only_a_single_shared_leg_can_cancel_an_explicit_split() {
        for case in 0..17 {
            let (mut state, mut orders) = shared_step();
            match case {
                0 => state.frame = 1,
                1 => state.seat.order_queue = false,
                2 => state.deals = None,
                3 => state.units[0].formation_count = 1,
                4 => state.units[1].formation_count = 0,
                5 => state.units[1].x += 1,
                6 => state.units[1].combat = 0.0,
                7 => state.units[1].moves = 0.0,
                8 => state.units[0].embarked = None,
                9 => state.units[1].embarked = Some(true),
                10 => orders[2].pos = Some((15, 29)),
                11 => orders[1..].iter_mut().for_each(|o| o.pos = Some((14, 27))),
                12 => orders.push(unit(SETTLER, "FOUND_CITY", Some((14, 28)))),
                13 => orders.swap(1, 2),
                14 => orders.push(unit(ARCHER, "FORTIFY", None)),
                15 => orders.push(unit(1, "ENTER_FORMATION", Some((0, ARCHER as i32)))),
                16 => state.units.push(StateUnit {
                    id: 1,
                    x: 14,
                    y: 29,
                    ..Default::default()
                }),
                _ => unreachable!(),
            }
            assert_eq!(keep_shared_steps(&mut orders, &state), 0, "case {case}");
            assert_eq!(orders[0].verb.as_deref(), Some("EXIT_FORMATION"));
        }
    }

    #[test]
    fn unlinked_distant_or_waiting_units_and_a_link_already_ordered_change_nothing() {
        for case in 0..6 {
            let mut state = board();
            let mut orders = vec![
                unit(SETTLER, "MOVE_TO", Some((14, 28))),
                unit(ARCHER, "MOVE_TO", Some((15, 28))),
            ];
            match case {
                0 => state.units[0].formation_count = 1,
                1 => state.units[1].formation_count = 1,
                2 => state.units[1].x += 1,
                3 => {
                    orders.pop();
                }
                4 => orders.insert(0, unit(SETTLER, "EXIT_FORMATION", None)),
                5 => orders.insert(0, unit(ARCHER, "EXIT_FORMATION", None)),
                _ => unreachable!(),
            }
            let before = orders.len();
            assert_eq!(part(&mut orders, &state), 0, "case {case}");
            assert_eq!(orders.len(), before);
        }
    }
}
