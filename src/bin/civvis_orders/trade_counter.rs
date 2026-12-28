//! An AI in Hot Seat can answer a buy or sell with a second, simultaneous
//! proposal. Its counter proves an answer, regardless of whether we accept it.

use super::{IssuedOrder, Readback};
use serde_json::Value;

fn sent_to(event: &Value, turn: u32, rival: i64) -> bool {
    event["kind"] == "deal_offer"
        && event["turn"] == turn
        && event["target"] == rival
        && event["submitted"] == true
}

// CivvisControlAgent emits the base verb after unpacking barter or a GPT cap.
// The sale arm records a floor, while a purchase names its direction.
fn submitted(event: &Value, order: &IssuedOrder, turn: u32, rival: i64) -> bool {
    let Some(verb) = order.verb.as_deref() else {
        return false;
    };
    let wire = match (order.kind.as_str(), verb.split_once(';')) {
        ("buy", Some((base @ ("LUXURY_ANY" | "CAPTIVE" | "GREATWORK_ANY"), _))) => base,
        ("buy", Some((base, terms))) if base.starts_with("RESOURCE_") => {
            let Some(income) = terms
                .strip_prefix("GPT_CAP=")
                .and_then(|v| v.parse::<u32>().ok())
            else {
                return false;
            };
            let Some((price, cash)) = order.pos else {
                return false;
            };
            if event["ceiling"] != price
                || event["gold_cap"] != cash
                || event["gpt_cap"] != income
                || cash < 0
                || i64::from(price) != i64::from(cash) + 25 * i64::from(income)
            {
                return false;
            }
            base
        }
        _ => verb,
    };
    sent_to(event, turn, rival)
        && event["verb"] == wire
        && match order.kind.as_str() {
            "buy" => event["direction"] == "buy",
            "sell" => event["direction"].is_null() && event["floor"].is_number(),
            _ => false,
        }
}

/// Older replies carry no request verb. An order replayed against this
/// board may have asked for something else entirely.
pub(super) fn conflicting_offer(ask: &Readback, rival: i64) -> bool {
    ask.evidence.iter().any(|event| {
        sent_to(event, ask.turn, rival) && !submitted(event, ask.order, ask.turn, rival)
    })
}

fn crossed(board: &Value, turn: u32, rival: i64) -> bool {
    let (Some(outgoing), Some(incoming)) =
        (board["outgoing"].as_array(), board["incoming"].as_array())
    else {
        return false;
    };
    outgoing.iter().any(|offer| {
        offer["to"] == rival
            && offer["to_kind"] == "ai"
            && offer["proposed_turn"] == turn
            && offer["id"].is_i64()
            && incoming.iter().any(|answer| {
                answer["from"] == rival
                    && answer["from_kind"] == "ai"
                    && answer["first_seen_turn"] == turn
                    && answer["counter_of"] == offer["id"]
            })
    })
}

/// In the Gaul game on turn 66, seat 5 answered Pearls with 4 Gold per turn.
/// The ordinary session never opened. Three false failures can keep the
/// next request to that rival out of play for ten turns.
pub(super) fn answered(ask: &Readback) -> bool {
    let (order, turn, before) = (ask.order, ask.turn, ask.before);
    let (Some(rival), Some(board)) = (order.subject, &before.deals) else {
        return false;
    };
    // Only credit a fresh request. Each AI has one outgoing deal slot in
    // Hot Seat. An older pending proposal or two attempts are ambiguous.
    let Some(outgoing) = board["outgoing"].as_array() else {
        return false;
    };
    if outgoing.iter().any(|offer| offer["to"] == rival)
        || ask
            .later
            .same_turn_orders
            .iter()
            .filter(|other| {
                other.subject == Some(rival) && matches!(other.kind.as_str(), "buy" | "sell")
            })
            .count()
            != 1
        || !ask
            .evidence
            .iter()
            .any(|event| submitted(event, order, turn, rival))
    {
        return false;
    }
    ask.later.states.iter().any(|later| {
        later.turn == turn
            && later.frame > before.frame
            && later.seat.local_player == before.seat.local_player
            && later
                .deals
                .as_ref()
                .is_some_and(|d| crossed(d, turn, rival))
    })
}

#[cfg(test)]
mod tests {
    use super::super::{
        settle_pending_orders, HostOrderRefusals, Order, OrderCheck, PendingOrders, Verdict,
    };
    use super::*;
    use civvis::mirror::StateSnapshot;
    use serde_json::json;

    fn sale() -> IssuedOrder {
        IssuedOrder {
            kind: "sell".into(),
            subject: Some(5),
            verb: Some("RESOURCE_PEARLS=1".into()),
            pos: None,
        }
    }

    fn offer() -> Value {
        json!({"kind":"deal_offer", "target":5, "turn":66, "submitted":true,
            "floor":24, "verb":"RESOURCE_PEARLS=1"})
    }

    fn proposals() -> Value {
        json!({"outgoing":[{"to":5,"to_kind":"ai","id":1057850084,"proposed_turn":66}],
            "incoming":[{"from":5,"from_kind":"ai","id":1562776253,
                "first_seen_turn":66,"counter_of":1057850084}]})
    }

    #[test]
    fn an_answer_needs_both_sides_of_this_trade_on_one_board() {
        let mut board = proposals();
        assert!(crossed(&board, 66, 5));
        assert!(!crossed(&board, 67, 5));
        assert!(!crossed(&board, 66, 4));
        for (side, field, value) in [
            ("outgoing", "to", json!(4)),
            ("incoming", "from", json!(1)),
            ("outgoing", "to_kind", json!("civvis")),
            ("incoming", "from_kind", json!("person")),
            ("outgoing", "proposed_turn", json!(65)),
            ("incoming", "first_seen_turn", json!(65)),
            ("incoming", "counter_of", json!(1057850085)),
        ] {
            let mut changed = board.clone();
            changed[side][0][field] = value;
            assert!(!crossed(&changed, 66, 5), "{side} {field}");
        }
        board["outgoing"][0]["id"] = Value::Null;
        board["incoming"][0]["counter_of"] = Value::Null;
        assert!(!crossed(&board, 66, 5));
    }

    #[test]
    fn barter_matches_the_base_verb_only_for_a_submitted_purchase() {
        let order = IssuedOrder {
            kind: "buy".into(),
            verb: Some("LUXURY_ANY;RESOURCE_AMBER=1".into()),
            ..sale()
        };
        let mut event = json!({"kind":"deal_offer","direction":"buy","submitted":true,
            "turn":66,"target":5,"verb":"LUXURY_ANY"});
        assert!(submitted(&event, &order, 66, 5));
        assert!(!submitted(&event, &order, 65, 5));
        assert!(!submitted(&event, &order, 66, 1));
        assert!(!submitted(&event, &sale(), 66, 5));
        event["direction"] = json!("sell");
        assert!(!submitted(&event, &order, 66, 5));
        event["direction"] = json!("buy");
        event["submitted"] = json!(false);
        assert!(!submitted(&event, &order, 66, 5));
    }

    #[test]
    fn a_named_purchase_matches_both_caps_of_the_submitted_bid() {
        let mut order = IssuedOrder {
            kind: "buy".into(),
            verb: Some("RESOURCE_JADE;GPT_CAP=1".into()),
            pos: Some((51, 26)),
            ..sale()
        };
        let event = json!({"kind":"deal_offer","direction":"buy","submitted":true,
            "turn":66,"target":5,"verb":"RESOURCE_JADE","ceiling":51,"gold_cap":26,"gpt_cap":1});
        assert!(submitted(&event, &order, 66, 5));
        for (field, value) in [
            ("verb", json!("RESOURCE_AMBER")),
            ("gold_cap", json!(27)),
            ("gpt_cap", json!(0)),
            ("ceiling", json!(50)),
            ("gpt_cap", Value::Null),
            ("submitted", json!(false)),
        ] {
            let mut changed = event.clone();
            changed[field] = value;
            assert!(!submitted(&changed, &order, 66, 5), "{field}");
        }
        order.pos = None;
        assert!(!submitted(&event, &order, 66, 5));
        order.pos = Some((51, 26));
        order.verb = Some("RESOURCE_JADE;GPT_CAP=-1".into());
        assert!(!submitted(&event, &order, 66, 5));
    }

    #[test]
    fn the_cleared_pearls_counter_resets_the_refusal_count() {
        let events = std::env::temp_dir().join(format!(
            "civvis-pearls-counter-{}.jsonl",
            std::process::id()
        ));
        let after = StateSnapshot {
            turn: 67,
            ..Default::default()
        };
        let check = |prior: Value, response: Value, attempts: usize, submitted: Value| {
            let mut pending = vec![PendingOrders {
                turn: 66,
                frame: 0,
                orders: vec![sale(); attempts],
                before: StateSnapshot {
                    turn: 66,
                    deals: Some(prior),
                    ..Default::default()
                },
            }];
            std::fs::write(&events, format!("{submitted}\n{response}\n")).unwrap();
            let mut refusals = HostOrderRefusals::default();
            for turn in [58, 62] {
                refusals.observe(
                    &[OrderCheck {
                        order: sale(),
                        verdict: Verdict::Failed("no_deal_response".into()),
                    }],
                    turn,
                );
            }
            let rows = settle_pending_orders(
                &mut pending,
                &events,
                &after,
                &civvis::mirror::Snapshot::from_chunks(&[]),
                &mut refusals,
            );
            assert!(pending.is_empty());
            let next = Order {
                kind: "sell",
                verb: sale().verb,
                subject: Some(5),
                pos: None,
            };
            assert_eq!(
                refusals.withheld(&next, 70).is_some(),
                rows[0].kind == "order_failed"
            );
            rows[0].kind
        };
        let prior = json!({"outgoing":[],"incoming":[]});
        let response = json!({"kind":"state","turn":66,"frame":1,"deals":proposals()});
        assert_eq!(
            check(prior.clone(), response.clone(), 1, offer()),
            "order_verified"
        );
        assert_eq!(
            check(prior.clone(), response.clone(), 1, Value::Null),
            "order_failed"
        );
        assert_eq!(
            check(prior.clone(), response.clone(), 2, offer()),
            "order_failed"
        );
        assert_eq!(
            check(proposals(), response.clone(), 1, offer()),
            "order_failed"
        );
        let mut stale = response;
        stale["frame"] = json!(0);
        assert_eq!(check(prior, stale, 1, offer()), "order_failed");
        std::fs::remove_file(events).unwrap();
    }
}
