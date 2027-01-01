//! A turn 190 offer of peace, 27 Gold and 1 Gold per turn reached the
//! German seat. The barter pass ignored it because the seats were at war.
//! Read the original terms before the barter parser can drop unknown items.

use super::{HostOrderRefusals, Order, StateSnapshot};
use serde_json::Value;

fn peace(item: &Value) -> bool {
    item["type"] == "AGREEMENT"
        && item["name"] == "MAKE_PEACE"
        && item["duration"] == 0
        && item.as_object().is_some_and(|term| term.len() == 3)
}

/// Each party agrees to peace. Only the proposer can pay, once now
/// and/or at the standard rate for thirty turns. Decline to price cities,
/// items we cannot represent, and anything the receiving seat would pay.
fn terms(offer: &Value) -> Option<(u32, u32)> {
    let [ours] = offer["give"].as_array()?.as_slice() else {
        return None;
    };
    if !peace(ours) || !offer["counter_of"].is_null() || offer["round"] != 1 {
        return None;
    }
    let (mut gold, mut per_turn) = (None, None);
    let mut mutual = false;
    for item in offer["get"].as_array()? {
        if peace(item) && !mutual {
            mutual = true;
            continue;
        }
        if item["type"] != "GOLD" || item.as_object()?.len() != 3 {
            return None;
        }
        let amount = u32::try_from(item["amount"].as_u64()?).ok()?;
        match item["duration"].as_u64()? {
            0 if gold.is_none() && amount > 0 => gold = Some(amount),
            30 if per_turn.is_none() && amount > 0 => per_turn = Some(amount),
            _ => return None,
        }
    }
    mutual.then_some((gold.unwrap_or_default(), per_turn.unwrap_or_default()))
}

/// Answer at most one exact pending proposal. CivvisTrade.seatOrder
/// rechecks the deal ID and terms before opening the session.
pub(super) fn reply(
    state: &StateSnapshot,
    refusals: &HostOrderRefusals,
    welcomes: impl Fn(usize, u32, u32) -> bool,
) -> Option<Order> {
    let board = state.deals.as_ref()?;
    if !state.shows_the_opening() || board["v"] != 1 {
        return None;
    }
    let offers = board["incoming"].as_array()?;
    offers.iter().find_map(|offer| {
        let (gold, per_turn) = terms(offer)?;
        let from = usize::try_from(offer["from"].as_u64()?).ok()?;
        let id = i32::try_from(offer["id"].as_u64()?).ok()?;
        if !matches!(offer["from_kind"].as_str()?, "civvis" | "person")
            || !matches!(offer["source"].as_str()?, "incoming" | "their_outgoing")
            || !board["counterparts"]
                .as_array()?
                .iter()
                .any(|seat| seat["player"] == from && seat["kind"] == offer["from_kind"])
            || offers.iter().filter(|other| other["from"] == from).count() != 1
            || !state
                .rivals
                .iter()
                .any(|rival| rival.player == from && rival.at_war)
        {
            return None;
        }
        let order = Order {
            kind: "deal",
            subject: Some(i64::try_from(from).ok()?),
            verb: Some("ACCEPT".into()),
            pos: Some((id, 0)),
        };
        (refusals.withheld(&order, state.turn).is_none() && welcomes(from, gold, per_turn))
            .then_some(order)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn proposal() -> Value {
        json!({"from":3,"from_kind":"civvis","id":2048562691,"round":1,
            "source":"their_outgoing","first_seen_turn":190,"pending_turns":0,
            "give":[{"type":"AGREEMENT","name":"MAKE_PEACE","duration":0}],
            "get":[{"type":"AGREEMENT","name":"MAKE_PEACE","duration":0},
                   {"type":"GOLD","duration":0,"amount":27},
                   {"type":"GOLD","duration":30,"amount":1}]})
    }

    fn observed() -> StateSnapshot {
        let mut state = civvis::mirror::state_from_json(
            r#"{"turn":190,"cities":[{"id":1,"name":"Aachen","x":3,"y":3,"pop":5,"capital":true}],
                "rivals":[{"player":3,"civ":"CIVILIZATION_PERSIA","at_war":true},
                {"player":0,"civ":"CIVILIZATION_ROMAN","at_war":true}]}"#,
        )
        .unwrap();
        state.deals = Some(json!({"v":1,"incoming":[proposal()],
            "counterparts":[{"player":3,"kind":"civvis"},{"player":0,"kind":"person"}]}));
        state
    }

    #[test]
    fn the_receiving_seat_prices_exactly_what_the_proposer_pays() {
        let mut state = observed();
        let order = reply(&state, &Default::default(), |from, gold, rate| {
            assert_eq!((from, gold, rate), (3, 27, 1));
            true
        })
        .unwrap();
        assert_eq!(
            (order.kind, order.verb.as_deref(), order.subject, order.pos),
            ("deal", Some("ACCEPT"), Some(3), Some((2_048_562_691, 0)))
        );
        assert!(reply(&state, &Default::default(), |_, _, _| false).is_none());

        let offer = &mut state.deals.as_mut().unwrap()["incoming"][0];
        offer["get"] = offer["give"].clone();
        offer["source"] = json!("incoming");
        offer["from"] = json!(0);
        offer["from_kind"] = json!("person");
        let white = reply(&state, &Default::default(), |pid, gold, rate| {
            (pid, gold, rate) == (0, 0, 0)
        })
        .unwrap();
        assert_eq!(white.subject, Some(0));
    }

    #[test]
    fn a_city_counter_or_extra_price_cannot_be_dropped_by_the_reader() {
        let deal = proposal();
        let peace = deal["give"][0].clone();
        for get in [
            json!([]),
            json!([peace, peace]),
            json!([peace,{"type":"CITY","id":1}]),
            json!([peace,{"type":"GOLD","duration":5,"amount":40}]),
            json!([peace,{"type":"GOLD","duration":0,"amount":-1}]),
            json!([peace,{"type":"GOLD","duration":30,"amount":0.25}]),
            json!([peace,{"type":"GOLD","duration":30,"amount":4294967296_u64}]),
            json!([peace, deal["get"][1], deal["get"][1]]),
        ] {
            let mut other = deal.clone();
            other["get"] = get;
            assert_eq!(terms(&other), None);
        }
        for (key, change) in [
            ("give", json!([])),
            ("give", json!([peace, deal["get"][1]])),
            (
                "give",
                json!([{"type":"AGREEMENT","name":"OPEN_BORDERS","duration":0}]),
            ),
            ("round", json!(2)),
            ("counter_of", json!(55)),
        ] {
            let mut other = deal.clone();
            other[key] = change;
            assert_eq!(terms(&other), None);
        }
    }

    #[test]
    fn only_one_pending_offer_from_a_known_enemy_on_the_opening_frame() {
        let blocked = |s: &StateSnapshot| {
            assert!(reply(s, &Default::default(), |_, _, _| panic!("not our offer")).is_none())
        };
        let mut state = observed();
        state.frame = 1;
        blocked(&state);
        state.planned_ahead = true;
        assert!(reply(&state, &Default::default(), |_, _, _| true).is_some());
        state.planned_ahead = false;
        state.frame = 0;
        state.rivals[0].at_war = false;
        blocked(&state);
        for (key, value) in [
            ("id", json!(2_147_483_648_u64)),
            ("from", json!(7)),
            ("source", json!("ours")),
            ("from_kind", json!("person")),
            ("from_kind", json!("ai")),
        ] {
            let mut state = observed();
            state.deals.as_mut().unwrap()["incoming"][0][key] = value;
            blocked(&state);
        }
        let mut state = observed();
        state.deals.as_mut().unwrap()["incoming"] = json!([proposal(), proposal()]);
        blocked(&state);
        let mut state = observed();
        state.deals.as_mut().unwrap()["v"] = json!(2);
        blocked(&state);
    }
}
