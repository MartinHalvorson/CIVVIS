//! A Settler leaves its escort before the two are sent to different tiles.
//!
//! Units linked on the host move as one: an order to either takes both along.
//! In a single player game Civ VI links a computer player's Settler to the unit
//! on its tile as the turn ends, a link CIVVIS never ordered. In
//! `single-20261224T091016Z` (seat 1, t25 to t27) the Settler walked onto its
//! site, its Archer's own order then walked both off it, and no city was founded
//! for three turns.

use super::Order;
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
