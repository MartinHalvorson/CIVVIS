//! A rebase waits when the previous aircraft has yet to leave. In a Single
//! Player game the Fighter reached its next city between two boards of turn
//! 181. The queue had already dropped the Bomber's flight into Berlin. The
//! planner chose Berlin again, but the same-turn filter still held its key.

use super::*;
use mirror::StateSnapshot;
use std::path::Path;

/// The receipt names the aircraft, not the base. Require a single flight
/// for this aircraft and positive evidence that the aircraft ahead landed.
fn cleared(previous: &PendingOrders, i: usize, now: &StateSnapshot) -> Option<i64> {
    let flight = &previous.orders[i];
    let id = flight.subject?;
    let to = flight.pos?;
    let before = own_unit(&previous.before, id)?;
    let here = own_unit(now, id)?;
    if before.kind != here.kind
        || (before.x, before.y) != (here.x, here.y)
        || here.moves <= 0.0
        || here.moves != before.moves
        || here.activity.as_deref() != Some("awake")
        || here.queued_dest.is_some()
        || previous
            .orders
            .iter()
            .filter(|o| o.kind == "unit" && o.subject == Some(id))
            .count()
            != 1
    {
        return None;
    }
    previous.orders[..i].iter().find_map(|o| {
        if o.kind != "unit" || o.verb.as_deref() != Some("REBASE") {
            return None;
        }
        let other = o.subject?;
        let from = own_unit(&previous.before, other)?;
        let landed = own_unit(now, other)?;
        (from.kind == landed.kind
            && (from.x, from.y) == to
            && (landed.x, landed.y) != to
            && o.pos == Some((landed.x, landed.y)))
        .then_some(id)
    })
}

/// Look strictly between the two boards. A delayed landing alone does
/// not prove the second plane's request was discarded before dispatch.
fn abandoned(events: &Path, turn: u32, id: i64) -> bool {
    let Ok(raw) = mirror::read_events(events) else {
        return false;
    };
    let boards = mirror::line_ranges_containing(&raw, "\"state\"");
    let [.., (_, lo), (hi, _)] = boards.as_slice() else {
        return false;
    };
    let mut found = false;
    for line in raw[*lo..*hi]
        .lines()
        .filter(|s| s.contains("\"queue_move_departure_abandoned\""))
    {
        let Ok(e) = serde_json::from_str::<serde_json::Value>(line) else {
            return false;
        };
        if e["kind"] != "queue_move_departure_abandoned" || e["turn"] != turn || e["unit"] != id {
            continue;
        }
        if found || e["verb"] != "REBASE" || e["ahead"] != "leaving" {
            return false;
        }
        found = true;
    }
    found
}

impl HostMoveRefusals {
    /// Reopen only the dropped flight. The next plan must still choose it.
    pub(in super::super) fn release_discarded_rebases(
        &mut self,
        previous: &mut PendingOrders,
        now: &StateSnapshot,
        events: &Path,
        discarded: &mut DiscardedOrders,
    ) {
        if self.same_turn != Some(now.turn)
            || previous.turn != now.turn
            || previous.frame.checked_add(1) != Some(now.frame)
            || previous.before.seat.local_player != now.seat.local_player
        {
            return;
        }
        for i in (1..previous.orders.len()).rev() {
            let order = &previous.orders[i];
            if order.kind != "unit" || order.verb.as_deref() != Some("REBASE") {
                continue;
            }
            let Some(id) = cleared(previous, i, now) else {
                continue;
            };
            if !abandoned(events, now.turn, id) {
                continue;
            }
            let key = HostUnitOrderKey {
                verb: "REBASE".into(),
                pos: order.pos,
                builder_charges: None,
            };
            if self
                .same_turn_orders
                .get_mut(&id)
                .is_some_and(|seen| seen.remove(&key))
            {
                discarded.record(previous, i);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mirror::StateUnit;

    const ABANDONED: &str = r#"{"kind":"queue_move_departure_abandoned","unit":9,"turn":181,"verb":"REBASE","ahead":"leaving","waited":18}"#;

    fn flight(id: i64, to: (i32, i32)) -> Order {
        Order {
            kind: "unit",
            subject: Some(id),
            verb: Some("REBASE".into()),
            pos: Some(to),
        }
    }

    fn berlin() -> (HostMoveRefusals, PendingOrders, StateSnapshot) {
        let aircraft = |id, kind: &str, y| StateUnit {
            id,
            kind: kind.into(),
            x: 44,
            y,
            moves: 10.0,
            activity: Some("awake".into()),
            ..Default::default()
        };
        let before = StateSnapshot {
            turn: 181,
            units: vec![
                aircraft(8, "UNIT_FIGHTER", 25),
                aircraft(9, "UNIT_BOMBER", 29),
            ],
            ..Default::default()
        };
        let mut after = before.clone();
        after.frame = 1;
        let fighter = &mut after.units[0];
        (fighter.x, fighter.y, fighter.moves) = (48, 17, 0.0);
        let mut orders = vec![flight(8, (48, 17)), flight(9, (44, 25))];
        let mut memory = HostMoveRefusals::default();
        memory.suppress_same_turn_replays(&mut orders, &before, &mut Default::default());
        let orders = orders
            .into_iter()
            .map(|o| IssuedOrder {
                kind: o.kind.into(),
                subject: o.subject,
                verb: o.verb,
                pos: o.pos,
            })
            .collect();
        (
            memory,
            PendingOrders {
                turn: 181,
                frame: 0,
                orders,
                before,
            },
            after,
        )
    }

    fn next(
        mut memory: HostMoveRefusals,
        mut previous: PendingOrders,
        after: StateSnapshot,
        event: &str,
    ) -> (Vec<Order>, Vec<OrderCheck>) {
        let path = std::env::temp_dir().join(format!(
            "civvis-dropped-flight-{}-{:?}.jsonl",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::write(&path, format!("{{\"kind\":\"state\",\"turn\":181,\"frame\":0}}\n{event}\n{{\"kind\":\"state\",\"turn\":181,\"frame\":1}}\n")).unwrap();
        let mut discarded = DiscardedOrders::default();
        memory.release_discarded_rebases(&mut previous, &after, &path, &mut discarded);
        std::fs::remove_file(path).unwrap();
        let mut checks = Vec::new();
        discarded.append_untried(181, &mut checks);
        let mut orders = vec![flight(8, (48, 17)), flight(9, (44, 25))];
        memory.suppress_same_turn_replays(&mut orders, &after, &mut Default::default());
        let mut later = vec![flight(9, (44, 25))];
        memory.suppress_same_turn_replays(&mut later, &after, &mut Default::default());
        assert!(later.is_empty());
        (orders, checks)
    }

    #[test]
    fn only_the_abandoned_rebase_can_be_chosen_again() {
        let (memory, previous, now) = berlin();
        let (orders, checks) = next(memory, previous, now, ABANDONED);
        assert_eq!(orders.len(), 1);
        assert_eq!(
            (orders[0].subject, orders[0].pos),
            (Some(9), Some((44, 25)))
        );
        assert_eq!(checks.len(), 1);
        assert_eq!(checks[0].order.subject, Some(9));
        assert_eq!(checks[0].verdict, Verdict::Unverifiable);
    }

    #[test]
    fn a_departure_alone_is_not_a_rebase_receipt() {
        for receipt in [
            String::new(),
            ABANDONED.replace("181", "180"),
            ABANDONED.replace(":9", ":8"),
            ABANDONED.replace("REBASE", "MOVE_TO"),
            ABANDONED.replace("leaving", "stuck"),
            format!("{ABANDONED}\n{ABANDONED}"),
            format!("{ABANDONED}\n{{\"kind\":\"state\"}}"),
        ] {
            let (memory, previous, now) = berlin();
            let (orders, checks) = next(memory, previous, now, &receipt);
            assert!(orders.is_empty() && checks.is_empty(), "{receipt}");
        }
    }

    #[test]
    fn require_an_idle_plane_a_confirmed_exit_and_consecutive_boards() {
        for change in 0..10 {
            let (memory, mut previous, mut now) = berlin();
            match change {
                0 => now.units[0].x = 49,
                1 => now.units[1].x = 43,
                2 => now.units[1].moves = 0.0,
                3 => now.units[1].queued_dest = Some((44, 25)),
                4 => now.units[1].activity = Some("operation".into()),
                5 => now.frame = 2,
                6 => previous.orders.swap(0, 1),
                7 => previous.before.seat.local_player += 1,
                8 => previous.turn -= 1,
                _ => previous.orders.push(previous.orders[1].clone()),
            }
            let (orders, checks) = next(memory, previous, now, ABANDONED);
            assert!(orders.is_empty() && checks.is_empty(), "change {change}");
        }
    }
}
