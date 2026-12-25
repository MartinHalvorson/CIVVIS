//! A city strike names the owning city. Combat reports the firing district.
//! Its component ID can even be the ID of an unrelated unit. Match the two
//! plots and the attacking player while the host still records the damage.

use super::Readback;

/// Aachen's three hits on a Digger did 5, 6 and 5 damage on turns 148–150.
/// Each time it was back to full health by the next board. Failure number
/// three would stop Aachen from firing at the same plot for ten turns.
pub(super) fn hit(strike: &Readback) -> bool {
    let (order, before) = (strike.order, strike.before);
    let (Some(id), Some((x, y))) = (order.subject, order.pos) else {
        return false;
    };
    let Some(city) = before.cities.iter().find(|city| city.id == id) else {
        return false;
    };
    let player = before.seat.local_player;
    if player < 0 || city.x < 0 || city.y < 0 || x < 0 || y < 0
        // A single callback cannot establish which of two attempts landed.
        || strike.later.same_turn_orders.iter().filter(|other| *other == order).nth(1).is_some()
    {
        return false;
    }
    strike.events("combat").any(|event| {
        let source = &event["attacker"];
        let target = &event["defender"];
        event["ours"] == true
            && event["our_turn"] == true
            && event["against_us"] == false
            && source["type"] == "district"
            && source["player"] == player
            && source["x"] == city.x
            && source["y"] == city.y
            && target["type"] == "unit"
            && target["player"]
                .as_i64()
                .is_some_and(|p| p >= 0 && p != i64::from(player))
            && target["x"] == x
            && target["y"] == y
            && event["damage_to_defender"]
                .as_f64()
                .is_some_and(|d| d > 0.0)
    })
}

#[cfg(test)]
mod tests {
    use super::super::{
        verify_order, verify_order_later, HostOrderRefusals, IssuedOrder, Later, Order, OrderCheck,
        Verdict,
    };
    use civvis::mirror::{Snapshot, StateCity, StateRival, StateSnapshot, StateUnit};
    use serde_json::{json, Value};

    /// Whether the log alone proves the shot: both boards are the same.
    fn credited(before: &StateSnapshot, event: Value, orders: &[IssuedOrder]) -> bool {
        let tiles = Snapshot::from_chunks(&[]);
        let later = Later {
            same_turn_orders: orders,
            ..Later::default()
        };
        verify_order_later(&shot(), 148, before, before, &tiles, &[event], later)
            == Verdict::Verified
    }

    fn board(turn: u32) -> StateSnapshot {
        let mut s = StateSnapshot {
            turn,
            ..Default::default()
        };
        s.seat.local_player = 0;
        s.cities.push(StateCity {
            id: 262147,
            x: 56,
            y: 37,
            ..Default::default()
        });
        s.rivals.push(StateRival {
            player: 1,
            units: vec![StateUnit {
                id: 16056327,
                x: 56,
                y: 36,
                hp: 100.0,
                ..Default::default()
            }],
            ..Default::default()
        });
        s
    }
    fn shot() -> IssuedOrder {
        IssuedOrder {
            kind: "city_strike".into(),
            subject: Some(262147),
            pos: Some((56, 36)),
            verb: None,
        }
    }
    fn combat(turn: u32) -> Value {
        json!({"kind":"combat","turn":turn,"ours":true,"our_turn":true,"against_us":false,
            "attacker":{"type":"district","id":393221,"player":0,"x":56,"y":37},
            "defender":{"type":"unit","id":16056327,"player":1,"x":56,"y":36},
            "damage_to_defender":5})
    }
    #[test]
    fn healing_cannot_put_the_gun_on_cooldown() {
        let shot = shot();
        let next = Order {
            kind: "city_strike",
            subject: shot.subject,
            verb: None,
            pos: shot.pos,
        };
        for observed in [false, true] {
            let mut ledger = HostOrderRefusals::default();
            for t in 148..=150 {
                let evidence = if observed { vec![combat(t)] } else { vec![] };
                let verdict = verify_order(
                    &shot,
                    t,
                    &board(t),
                    &board(t + 1),
                    &Snapshot::from_chunks(&[]),
                    &evidence,
                );
                assert_eq!(verdict == Verdict::Verified, observed);
                ledger.observe(
                    &[OrderCheck {
                        order: shot.clone(),
                        verdict,
                    }],
                    t,
                );
            }
            assert_eq!(ledger.withheld(&next, 151).is_none(), observed);
        }
    }
    #[test]
    fn the_firing_player_can_occupy_a_later_hot_seat() {
        let mut before = board(148);
        before.seat.local_player = 2;
        let mut event = combat(148);
        event["attacker"]["player"] = json!(2);
        assert!(credited(&before, event, &[shot()]));
    }

    #[test]
    fn no_credit_for_other_shots_or_unproven_damage() {
        let before = board(148);
        for (path, value) in [
            ("/turn", json!(149)),
            ("/ours", json!(false)),
            ("/our_turn", json!(false)),
            ("/against_us", json!(true)),
            ("/attacker/type", json!("unit")),
            ("/attacker/player", json!(2)),
            ("/attacker/x", json!(55)),
            ("/attacker/y", json!(36)),
            ("/defender/player", json!(0)),
            ("/defender/x", json!(55)),
            ("/defender/y", json!(35)),
            ("/damage_to_defender", json!(0)),
            ("/damage_to_defender", Value::Null),
        ] {
            let mut event = combat(148);
            *event.pointer_mut(path).unwrap() = value;
            assert!(!credited(&before, event, &[shot()]), "{path}");
        }
        assert!(!credited(&before, combat(148), &[shot(), shot()]));
    }
}
