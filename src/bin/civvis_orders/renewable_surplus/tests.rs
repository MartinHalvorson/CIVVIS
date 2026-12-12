//! The host price can change only for one covered, replenishing sale.

use super::*;

fn position() -> (StateSnapshot, Vec<BarterSpare>, Vec<Order>) {
    let state = serde_json::from_value(serde_json::json!({
        "turn":60, "seat":{"speed":"GAMESPEED_ONLINE","local_player":0},
        "strategic_resources":{"RESOURCE_IRON":25,"RESOURCE_HORSES":25},
        "strategic_resource_income":{"RESOURCE_IRON":2,"RESOURCE_HORSES":2},
        "rivals":[
            {"player":3,"at_war":false,"diplomatic_state":"DIPLO_STATE_UNFRIENDLY"},
            {"player":5,"at_war":false,"diplomatic_state":"DIPLO_STATE_DECLARED_FRIEND"}
        ]
    }))
    .unwrap();
    let spare = BarterSpare {
        resource: "RESOURCE_IRON".into(),
        resource_id: "iron".into(),
        amount: 15,
        luxury: false,
    };
    let order = Order {
        kind: "sell",
        subject: Some(5),
        verb: Some("RESOURCE_IRON=10".into()),
        pos: Some((200, 0)),
    };
    (state, vec![spare], vec![order])
}

#[test]
fn the_same_six_per_turn_only_clears_the_friendly_sale() {
    // 064031Z t48 and t60, both quotes for 10 of 25 Iron earning 2 per turn.
    let (mut state, spares, mut orders) = position();
    state.turn = 48;
    orders[0].subject = Some(3);
    assert_eq!(price_sale(&state, &spares, &mut orders), None);
    assert_eq!(orders[0].pos, Some((200, 0)));
    state.turn = 60;
    orders[0].subject = Some(5);
    assert_eq!(
        price_sale(&state, &spares, &mut orders),
        Some("RESOURCE_IRON")
    );
    assert_eq!(orders.len(), 1);
    assert_eq!(orders[0].subject, Some(5));
    assert_eq!(orders[0].verb.as_deref(), Some("RESOURCE_IRON=10"));
    assert_eq!(orders[0].pos, Some((100, 0)));
    assert_eq!(price_sale(&state, &spares, &mut orders), None);
}

#[test]
fn an_allied_horse_sale_needs_the_full_free_lot() {
    let (mut state, mut spares, mut orders) = position();
    orders[0].verb = Some("RESOURCE_HORSES=10".into());
    state.rivals[1].diplomatic_state = Some("DIPLO_STATE_ALLIED".into());
    assert_eq!(price_sale(&state, &spares, &mut orders), None);
    spares[0].resource = "RESOURCE_HORSES".into();
    spares[0].resource_id = "horses".into();
    spares[0].amount = 9;
    assert_eq!(price_sale(&state, &spares, &mut orders), None);
    spares[0].amount = 10;
    assert_eq!(
        price_sale(&state, &spares, &mut orders),
        Some("RESOURCE_HORSES")
    );
    assert_eq!(orders[0].pos, Some((100, 0)));
}

#[test]
fn preserve_the_book_without_a_safe_buyer_stockpile_income_and_reserve() {
    for case in 0..15 {
        let (mut state, mut spares, mut orders) = position();
        match case {
            0 => state.strategic_resources = None,
            1 => {
                *state
                    .strategic_resources
                    .as_mut()
                    .unwrap()
                    .get_mut("RESOURCE_IRON")
                    .unwrap() = 24.0
            }
            2 => state.strategic_resource_income = None,
            3 | 4 => {
                *state
                    .strategic_resource_income
                    .as_mut()
                    .unwrap()
                    .get_mut("RESOURCE_IRON")
                    .unwrap() = if case == 3 { 1.0 } else { f64::NAN }
            }
            5 => state.rivals[1].diplomatic_state = None,
            6 => state.rivals[1].diplomatic_state = Some("DIPLO_STATE_FRIENDLY".into()),
            7 => state.rivals[0].at_war = true,
            8 => state.seat.speed = "GAMESPEED_STANDARD".into(),
            9 => state.turn = 121,
            10 => spares.clear(),
            11 => spares[0].luxury = true,
            12 => orders[0].subject = None,
            13 => state.deals = Some(serde_json::json!({})),
            _ => orders[0].kind = "buy",
        }
        assert_eq!(
            price_sale(&state, &spares, &mut orders),
            None,
            "case {case}"
        );
        assert_eq!(orders[0].pos, Some((200, 0)));
    }
}

#[test]
fn do_not_reprice_mixed_new_or_competing_deals() {
    for verb in [
        "RESOURCE_IRON=10,FAVOR=1",
        "RESOURCE_IRON=9",
        "RESOURCE_COAL=10",
        "FAVOR=10",
    ] {
        let (state, spares, mut orders) = position();
        orders[0].verb = Some(verb.into());
        assert_eq!(price_sale(&state, &spares, &mut orders), None);
        assert_eq!(orders[0].pos, Some((200, 0)));
    }
    for (kind, verb) in [
        ("buy", "LUXURY_ANY;RESOURCE_IRON=5"),
        ("sell", "RESOURCE_IRON=10"),
        ("war", ""),
    ] {
        let (state, spares, mut orders) = position();
        orders.push(Order {
            kind,
            subject: Some(3),
            verb: Some(verb.into()),
            pos: None,
        });
        assert_eq!(price_sale(&state, &spares, &mut orders), None);
        assert_eq!(orders[0].pos, Some((200, 0)));
    }
}
