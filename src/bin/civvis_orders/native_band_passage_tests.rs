//! Exercise native concert menus, seller eligibility and the emitted order.

use super::*;
use civvis::mirror::StateActivationPlot;
use serde_json::json;

fn board() -> (Snapshot, StateSnapshot) {
    let tiles = serde_json::from_value(json!({
        "turn":187,"width":16,"height":10,"chunk":1,"plots":[
            {"x":2,"y":2,"o":0},{"x":3,"y":2,"o":-1},
            {"x":5,"y":3,"o":3},{"x":6,"y":3,"o":3},{"x":8,"y":5,"o":4}
        ]
    }))
    .unwrap();
    let state = serde_json::from_value(json!({
        "turn":187,"gold":201,"civics":["CIVIC_EARLY_EMPIRE"],
        "rivals":[
            {"player":3,"open_borders":false,"enforces_borders":true,"diplomatic_state":"DIPLO_STATE_FRIENDLY"},
            {"player":4,"open_borders":true,"enforces_borders":true,"diplomatic_state":"DIPLO_STATE_DECLARED_FRIEND"}
        ],
        "units":[
            {"id":1,"kind":"UNIT_ROCK_BAND","x":2,"y":2,"rock_band_name":"First","concert_plots":[{"x":5,"y":3}]},
            {"id":2,"kind":"UNIT_ROCK_BAND","x":3,"y":2,"rock_band_name":"Second","concert_plots":[{"x":6,"y":3}]},
            {"id":3,"kind":"UNIT_ROCK_BAND","x":6,"y":3,"rock_band_name":"Third","concert_plots":[{"x":5,"y":3}]}
        ]
    })).unwrap();
    (Snapshot::from_chunks(&[tiles]), state)
}

fn buy(snapshot: &Snapshot, state: &StateSnapshot, orders: &mut Vec<Order>) -> Option<usize> {
    append_order(snapshot, state, orders, 28.0, |host| host == 3)
}

#[test]
fn a_closed_sole_host_gets_one_quote_before_the_next_trade_slot() {
    let (snapshot, mut state) = board();
    let mut orders = vec![];
    assert_eq!(buy(&snapshot, &state, &mut orders), Some(3));
    assert_eq!(orders.len(), 1);
    assert_eq!(orders[0].kind, "buy");
    assert_eq!(orders[0].subject, Some(3));
    assert_eq!(orders[0].verb.as_deref(), Some("OPEN_BORDERS"));
    assert_eq!(orders[0].pos, Some((30, 0)));
    assert_eq!(buy(&snapshot, &state, &mut orders), None);
    // What an export leaves out is a shut border (#13789).
    state.rivals[0].enforces_borders = None;
    assert_eq!(buy(&snapshot, &state, &mut vec![]), Some(3));
    state.rivals[0].enforces_borders = Some(false);
    assert_eq!(buy(&snapshot, &state, &mut vec![]), None);
    state.rivals[0].enforces_borders = Some(true);
    state.frame = 1;
    assert_eq!(buy(&snapshot, &state, &mut vec![]), None);
}

#[test]
fn other_stages_and_unknown_or_unneeded_passage_do_not_spend() {
    let (snapshot, state) = board();
    let no = |state: &StateSnapshot| assert_eq!(buy(&snapshot, state, &mut vec![]), None);

    for (x, y) in [(8, 5), (15, 9)] {
        let mut rival_offer = state.clone();
        rival_offer.units[0]
            .concert_plots
            .as_mut()
            .unwrap()
            .push(StateActivationPlot {
                x,
                y,
                ..Default::default()
            });
        no(&rival_offer);
    }

    let mut empty = state.clone();
    for unit in &mut empty.units {
        unit.concert_plots = Some(vec![]);
    }
    no(&empty);
    let mut unknown = state.clone();
    unknown.units[2].concert_plots = None;
    no(&unknown);

    let mut already_inside = state.clone();
    already_inside.units[0].x = 5;
    already_inside.units[0].y = 3;
    no(&already_inside);
    let mut unnamed = state.clone();
    unnamed.units[0].rock_band_name = Some("LOC_UNIT_ROCK_BAND_NAME".into());
    no(&unnamed);

    for grant in [None, Some(true)] {
        let mut open = state.clone();
        open.rivals[0].open_borders = grant;
        no(&open);
    }
    let mut war = state.clone();
    war.rivals[0].at_war = true;
    no(&war);
    let mut denounced = state.clone();
    denounced.rivals[0].diplomatic_state = Some("DIPLO_STATE_DENOUNCED".into());
    no(&denounced);
    let mut allies = state;
    allies.rivals[0].alliance_type = Some("ALLIANCE_CULTURAL".into());
    no(&allies);
}

#[test]
fn an_existing_deal_the_passage_gate_and_the_cash_reserve_still_apply() {
    let (snapshot, mut state) = board();
    let mut orders = vec![Order {
        kind: "sell",
        subject: Some(3),
        verb: Some("FAVOR".into()),
        pos: None,
    }];
    assert_eq!(buy(&snapshot, &state, &mut orders), None);
    assert_eq!(orders.len(), 1);
    assert_eq!(
        append_order(&snapshot, &state, &mut vec![], 30.0, |_| false),
        None
    );
    assert_eq!(
        append_order(&snapshot, &state, &mut vec![], f64::NAN, |_| true),
        None
    );
    state.gold = 89;
    assert_eq!(buy(&snapshot, &state, &mut vec![]), None);
    state.gold = 100;
    let mut capped = vec![];
    assert_eq!(
        append_order(&snapshot, &state, &mut capped, 90.0, |_| true),
        Some(3)
    );
    assert_eq!(capped[0].pos, Some((40, 0)));
    state.civics.clear();
    assert_eq!(buy(&snapshot, &state, &mut vec![]), None);
}
