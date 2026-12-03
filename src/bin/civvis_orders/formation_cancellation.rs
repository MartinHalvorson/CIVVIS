//! Avoid sending inverse native escort commands from one simulated reply.

use super::Order;
use civvis::mirror::StateSnapshot;

fn touches(order: &Order, a: i64, b: i64) -> bool {
    let member = |id| id == a || id == b;
    order.kind == "unit"
        && (order.subject.is_some_and(member)
            || (matches!(
                order.verb.as_deref(),
                Some("ENTER_FORMATION" | "FORM_CORPS" | "FORM_ARMY")
            ) && order.pos.is_some_and(|(_, id)| member(i64::from(id)))))
}

/// T9 Bolívar t76f1 and t77f1: both native actors were already separate, but
/// the simulated reply first linked the Tower to the Warrior and then unlinked
/// it before acting on either. Firaxis accepted the new escort and refused the
/// inverse, so the same pair came back linked on the next turn. Keep the net
/// decision on the host by removing both commands, not only the refusal.
/// Earlier or intervening actions of either actor can depend on the escort;
/// preserve them, real pre-existing formations, and unreadable host counts.
pub(super) fn cancel(orders: &mut Vec<Order>, state: &StateSnapshot) -> usize {
    let is_enter =
        |order: &Order| order.kind == "unit" && order.verb.as_deref() == Some("ENTER_FORMATION");
    if state.seat.local_player < 0 || !orders.iter().any(is_enter) {
        return 0;
    }
    let mut removed = vec![false; orders.len()];
    let mut pairs = 0;
    for (i, enter) in orders
        .iter()
        .enumerate()
        .filter(|(_, order)| is_enter(order))
    {
        let (Some(initiator), Some((player, target))) = (enter.subject, enter.pos) else {
            continue;
        };
        let peer = i64::from(target);
        if player != state.seat.local_player || initiator == peer {
            continue;
        }
        let observed_unlinked = |id| {
            state
                .units
                .iter()
                .find(|unit| unit.id == id && unit.formation_count == 1)
                .map(|unit| (unit.x, unit.y))
        };
        let Some(from) = observed_unlinked(initiator) else {
            continue;
        };
        if observed_unlinked(peer) != Some(from)
            || orders[..i]
                .iter()
                .enumerate()
                .any(|(k, order)| !removed[k] && touches(order, initiator, peer))
        {
            continue;
        }
        if let Some((j, order)) = orders
            .iter()
            .enumerate()
            .skip(i + 1)
            .find(|(k, order)| !removed[*k] && touches(order, initiator, peer))
        {
            if order.verb.as_deref() == Some("EXIT_FORMATION")
                && order.pos.is_none()
                && matches!(order.subject, Some(id) if id == initiator || id == peer)
            {
                removed[i] = true;
                removed[j] = true;
                pairs += 1;
            }
        }
    }
    if pairs != 0 {
        let mut i = 0;
        orders.retain(|_| {
            let keep = !removed[i];
            i += 1;
            keep
        });
    }
    pairs
}

#[cfg(test)]
mod tests {
    use super::*;
    use civvis::mirror::StateUnit;

    const WARRIOR: i64 = 131073;
    const TOWER: i64 = 3211281;

    fn unit(subject: i64, verb: &str, pos: Option<(i32, i32)>) -> Order {
        Order {
            kind: "unit",
            subject: Some(subject),
            verb: Some(verb.to_string()),
            pos,
        }
    }

    fn enter() -> Order {
        unit(WARRIOR, "ENTER_FORMATION", Some((0, TOWER as i32)))
    }

    fn board() -> StateSnapshot {
        let mut state = StateSnapshot::default();
        state.seat.local_player = 0;
        state.units = [WARRIOR, TOWER]
            .into_iter()
            .map(|id| StateUnit {
                id,
                x: 22,
                y: 18,
                formation_count: 1,
                ..Default::default()
            })
            .collect();
        state
    }

    #[test]
    fn native_inverse_leaves_only_independent_orders_and_the_towers_next_walk() {
        let city = Order {
            kind: "produce",
            subject: Some(WARRIOR), // Native cities and units can share an id.
            verb: Some("UNIT_MAN_AT_ARMS".to_string()),
            pos: None,
        };
        let mut orders = vec![
            city,
            enter(),
            unit(2097156, "MOVE_TO", Some((22, 18))),
            unit(TOWER, "EXIT_FORMATION", None),
            unit(TOWER, "MOVE_TO", Some((21, 17))),
        ];
        assert_eq!(cancel(&mut orders, &board()), 1);
        assert_eq!(
            orders
                .iter()
                .map(|o| (o.kind, o.subject, o.verb.as_deref()))
                .collect::<Vec<_>>(),
            vec![
                ("produce", Some(WARRIOR), Some("UNIT_MAN_AT_ARMS")),
                ("unit", Some(2097156), Some("MOVE_TO")),
                ("unit", Some(TOWER), Some("MOVE_TO"))
            ]
        );
    }

    #[test]
    fn native_unknown_or_existing_formations_and_different_tiles_keep_their_orders() {
        for case in 0..5 {
            let mut state = board();
            let mut enter = enter();
            match case {
                0 => state.units[0].formation_count = 2,
                1 => state.units[1].formation_count = 0,
                2 => state.units[1].x += 1,
                3 => {
                    state.units.pop();
                }
                4 => enter.pos = Some((1, TOWER as i32)),
                _ => unreachable!(),
            }
            let mut orders = vec![enter, unit(TOWER, "EXIT_FORMATION", None)];
            assert_eq!(cancel(&mut orders, &state), 0, "case {case}");
            assert_eq!(orders.len(), 2);
        }
    }

    #[test]
    fn a_pair_action_before_or_between_or_a_different_unlink_is_not_equivalent() {
        let state = board();
        for mut orders in [
            vec![
                unit(WARRIOR, "MOVE_TO", Some((21, 17))),
                enter(),
                unit(TOWER, "EXIT_FORMATION", None),
            ],
            vec![
                enter(),
                unit(TOWER, "MOVE_TO", Some((21, 17))),
                unit(TOWER, "EXIT_FORMATION", None),
            ],
            vec![
                enter(),
                unit(11, "ENTER_FORMATION", Some((0, TOWER as i32))),
                unit(TOWER, "EXIT_FORMATION", None),
            ],
            vec![enter(), unit(11, "EXIT_FORMATION", None)],
            vec![unit(TOWER, "EXIT_FORMATION", None), enter()],
        ] {
            assert_eq!(cancel(&mut orders, &state), 0);
        }
    }
}
