//! A refused city shot, from the host's receipt to the next dispatch.
use super::*;
use civvis::mirror::{LiveMirror, StateSnapshot};

fn siege() -> (LiveMirror, StateSnapshot) {
    let (snapshot, mut state) = crate::tests::local_barbarian_defense_board();
    let city = &mut state.cities[0];
    city.buildings = vec!["BUILDING_WALLS".into()];
    city.max_wall_damage = 100.0;
    let mut second = city.clone();
    second.id = 42;
    second.x = 7;
    second.name = "Antium".into();
    state.cities.push(second);
    let mut other = state.hostiles[0].clone();
    other.id = 404;
    other.x = 4;
    other.y = 3;
    state.hostiles.push(other);
    (LiveMirror::new(&snapshot, &state, 4, 1, 250, 0), state)
}

fn refused() -> OrderCheck {
    OrderCheck {
        order: IssuedOrder {
            kind: "city_strike".into(),
            subject: Some(7),
            verb: None,
            pos: Some((5, 4)),
        },
        verdict: Verdict::Failed("target_unharmed".into()),
    }
}

fn cooldown() -> HostOrderRefusals {
    let mut records = HostOrderRefusals::default();
    for turn in 30 - ORDER_REFUSAL_STRIKES..30 {
        records.observe(&[refused()], turn);
    }
    records
}

#[test]
fn a_live_frame_chooses_a_second_target_before_the_order_filter_runs() {
    let (snapshot, _) = crate::tests::local_barbarian_defense_board();
    let (_, mut state) = siege();
    state.cities.truncate(1);
    state.units.clear();
    let fire = |records: &mut HostOrderRefusals| {
        let mut mirror = LiveMirror::new(&snapshot, &state, 4, 1, 250, 0);
        let mut ai = victory_lane("domination").unwrap();
        let raw = decide(
            &mut mirror,
            &mut ai,
            &snapshot,
            &state,
            DecisionArm {
                war_from_plan: false,
                forced_on: &[],
                withheld: &[],
            },
            DecisionMemory {
                ours: &mut std::collections::BTreeMap::new(),
                host_peace_retries: &mut HostPeaceRetries::default(),
                host_move_refusals: &mut HostMoveRefusals::default(),
                host_order_refusals: records,
                air_assault_continuation: &mut air_assault_continuation::Continuation::default(),
                governor_exchange: &mut governor_exchange::Continuation::default(),
            },
        );
        let sent = IssuedOrder::from_reply(&raw);
        let shots: Vec<_> = sent.iter().filter(|o| o.kind == "city_strike").collect();
        assert_eq!(shots.len(), 1, "the battery has two targets and one shot");
        assert_eq!(shots[0].subject, Some(7));
        let mut spent = HostCityStrikes::default();
        spent.observe(state.turn, &sent);
        let mut next_frame = LiveMirror::new(&snapshot, &state, 4, 1, 250, 0);
        spent.apply(&mut next_frame, state.turn);
        assert!(next_frame.game.cities[&next_frame.cid_of[&7]].struck);
        let reply: serde_json::Value = serde_json::from_str(&raw).unwrap();
        (
            shots[0].pos.unwrap(),
            reply["decision"]["native_actions"].clone(),
            reply["note"].clone(),
        )
    };
    let mut records = HostOrderRefusals::default();
    let (first, plan, _) = fire(&mut records);
    assert!(plan
        .as_array()
        .unwrap()
        .iter()
        .any(|a| a["type"] == "city_strike"));
    let mut failed = refused();
    failed.order.pos = Some(first);
    for turn in state.turn - ORDER_REFUSAL_STRIKES..state.turn {
        records.observe(std::slice::from_ref(&failed), turn);
    }
    let (next, revised, note) = fire(&mut records);
    assert_eq!(
        plan, revised,
        "changing the volley can displace a unit kill"
    );
    assert!(note.as_str().unwrap().contains("city_strike_retargeted=1"));
    assert_ne!(first, next);
    assert!([first, next].contains(&(4, 3)) && [first, next].contains(&(5, 4)));
}

fn shot(city: i64, pos: (i32, i32)) -> Order {
    Order {
        kind: "city_strike",
        subject: Some(city),
        verb: None,
        pos: Some(pos),
    }
}

#[test]
fn one_unclaimed_alternative_goes_to_the_right_city_once() {
    let (board, state) = siege();
    let mut records = cooldown();
    let mut orders = vec![shot(7, (5, 4)), shot(42, (5, 4)), shot(7, (5, 4))];
    assert_eq!(
        records.retarget_city_strikes(&board, &state, &mut orders),
        1
    );
    let (sent, withheld) = withhold_refused_orders(orders, &state, &mut records);
    assert_eq!(withheld.len(), 1);
    assert_eq!(sent.len(), 2);
    assert_eq!((sent[0].subject, sent[0].pos), (Some(7), Some((4, 3))));
    assert_eq!((sent[1].subject, sent[1].pos), (Some(42), Some((5, 4))));
}

#[test]
fn another_attack_keeps_its_target() {
    let (board, state) = siege();
    for (kind, verb) in [
        ("unit", Some("RANGE_ATTACK")),
        ("unit", Some("ATTACK")),
        ("unit", Some("MOVE_TO")),
        ("city_strike", None),
        ("district_strike", None),
        ("encampment_strike", None),
    ] {
        let mut other = shot(42, (4, 3));
        other.kind = kind;
        other.verb = verb.map(str::to_owned);
        let mut orders = vec![shot(7, (5, 4)), other];
        let mut records = cooldown();
        assert_eq!(
            records.retarget_city_strikes(&board, &state, &mut orders),
            0
        );
        let (sent, withheld) = withhold_refused_orders(orders, &state, &mut records);
        assert_eq!(withheld.len(), 1);
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].kind, kind);
        assert_eq!(sent[0].pos, Some((4, 3)));
    }
}

#[test]
fn a_second_refusal_or_a_spent_city_keeps_the_filter_in_charge() {
    let (mut board, state) = siege();
    let mut records = cooldown();
    let mut also = refused();
    also.order.pos = Some((4, 3));
    for turn in state.turn - ORDER_REFUSAL_STRIKES..state.turn {
        records.observe(std::slice::from_ref(&also), turn);
    }
    let mut orders = vec![shot(7, (5, 4))];
    assert_eq!(
        records.retarget_city_strikes(&board, &state, &mut orders),
        0
    );
    board.game.cities.get_mut(&board.cid_of[&7]).unwrap().struck = true;
    let mut records = cooldown();
    assert_eq!(
        records.retarget_city_strikes(&board, &state, &mut orders),
        0
    );
    let (sent, withheld) = withhold_refused_orders(orders, &state, &mut records);
    assert!(sent.is_empty());
    assert_eq!(withheld.len(), 1);
}

#[test]
fn a_pending_expired_or_cleared_refusal_leaves_the_shot_alone() {
    let (board, mut state) = siege();
    let mut pending = HostOrderRefusals::default();
    pending.observe(&[refused()], state.turn - 1);
    let mut cleared = cooldown();
    let mut ok = refused();
    ok.verdict = Verdict::Verified;
    cleared.observe(&[ok], state.turn);
    let turn = state.turn;
    for (mut records, when) in [
        (pending, turn),
        (cleared, turn),
        (cooldown(), turn - 1 + ORDER_REFUSAL_COOLDOWN_TURNS),
    ] {
        state.turn = when;
        let mut orders = vec![shot(7, (5, 4))];
        assert_eq!(
            records.retarget_city_strikes(&board, &state, &mut orders),
            0
        );
        let (sent, withheld) = withhold_refused_orders(orders, &state, &mut records);
        assert!(withheld.is_empty());
        assert_eq!(sent[0].pos, Some((5, 4)));
    }
}

#[test]
fn choosing_between_open_targets_belongs_to_the_planner() {
    let (snapshot, _) = crate::tests::local_barbarian_defense_board();
    let (_, mut state) = siege();
    let mut third = state.hostiles[0].clone();
    third.id = 405;
    third.x = 3;
    third.y = 4;
    state.hostiles.push(third);
    let board = LiveMirror::new(&snapshot, &state, 4, 1, 250, 0);
    assert_eq!(
        board
            .game
            .legal_actions(0)
            .iter()
            .filter(|a| matches!(a, Action::CityStrike { city, .. } if *city == board.cid_of[&7]))
            .count(),
        3
    );
    let mut orders = vec![shot(7, (5, 4))];
    assert_eq!(
        cooldown().retarget_city_strikes(&board, &state, &mut orders),
        0
    );
    assert_eq!(orders[0].pos, Some((5, 4)));
}
