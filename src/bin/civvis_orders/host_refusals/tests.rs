//! A refused city shot, from the host's receipt to the next plan.
use super::*;
use civvis::hex::offset_to_axial;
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
        let reply: serde_json::Value = serde_json::from_str(&decide(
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
        ))
        .unwrap();
        let shots: Vec<_> = reply["orders"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|o| o["kind"] == "city_strike")
            .map(|o| {
                (
                    o["x"].as_i64().unwrap() as i32,
                    o["y"].as_i64().unwrap() as i32,
                )
            })
            .collect();
        assert_eq!(shots.len(), 1, "the battery has two targets and one shot");
        shots[0]
    };
    let mut records = HostOrderRefusals::default();
    let first = fire(&mut records);
    let mut failed = refused();
    failed.order.pos = Some(first);
    for turn in state.turn - ORDER_REFUSAL_STRIKES..state.turn {
        records.observe(std::slice::from_ref(&failed), turn);
    }
    let next = fire(&mut records);
    assert_ne!(first, next);
    assert!([first, next].contains(&(4, 3)) && [first, next].contains(&(5, 4)));
}

#[test]
fn only_the_refused_city_and_plot_drop_out_of_the_plan() {
    let (board, state) = siege();
    let mut records = cooldown();
    let mut plan = board.game.clone();
    let city = board.cid_of[&7];
    let target = offset_to_axial(5, 4);
    let blocked = Action::CityStrike { city, target };
    let alternate = Action::CityStrike {
        city,
        target: offset_to_axial(4, 3),
    };
    let neighbor = Action::CityStrike {
        city: board.cid_of[&42],
        target,
    };
    let original = plan.legal_actions(0);
    for action in [&blocked, &alternate, &neighbor] {
        assert!(original.contains(action), "{action:?}");
    }
    records.apply_city_strike_cooldowns(&mut plan, &board.cid_of, state.turn, &original);
    let legal = plan.legal_actions(0);
    assert!(!legal.contains(&blocked));
    assert!(legal.contains(&alternate));
    assert!(legal.contains(&neighbor));
    assert!(!plan.strike_blocked(city, target), "unit with the same ID");
    assert!(board.game.blocked_city_strikes.is_empty());
    assert!(plan.apply(0, &blocked).is_err());
    assert!(!plan.cities[&city].struck);
    plan.apply(0, &alternate).unwrap();
    assert!(plan.cities[&city].struck);
    let orders = [&blocked, &alternate, &neighbor]
        .into_iter()
        .map(|action| translate(action, &board, &state).unwrap())
        .collect();
    let (sent, withheld) = withhold_refused_orders(orders, &state, &mut records);
    assert_eq!(withheld.len(), 1);
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0].pos, Some((4, 3)));
    assert_eq!(sent[1].subject, Some(42));
}

#[test]
fn only_a_current_cooldown_reaches_the_observed_turn() {
    let (board, state) = siege();
    let city = board.cid_of[&7];
    let action = Action::CityStrike {
        city,
        target: offset_to_axial(5, 4),
    };
    let mut records = cooldown();
    let expires = state.turn - 1 + ORDER_REFUSAL_COOLDOWN_TURNS;
    let mut last = board.game.clone();
    let legal = board.game.legal_actions(0);
    records.apply_city_strike_cooldowns(&mut last, &board.cid_of, expires - 1, &legal);
    assert!(!last.legal_actions(0).contains(&action));
    last.turn += 1;
    assert!(last.legal_actions(0).contains(&action));
    let mut later = board.game.clone();
    records.apply_city_strike_cooldowns(&mut later, &board.cid_of, expires, &legal);
    assert!(later.blocked_city_strikes.is_empty());
    let mut success = refused();
    success.verdict = Verdict::Verified;
    records.observe(&[success], state.turn);
    records.apply_city_strike_cooldowns(&mut later, &board.cid_of, state.turn, &legal);
    assert!(later.blocked_city_strikes.is_empty());
}

#[test]
fn unmatched_or_pending_refusals_cannot_block_a_city() {
    let (board, state) = siege();
    let mut plan = board.game.clone();
    let mut records = HostOrderRefusals::default();
    let mut other = refused();
    other.order.kind = "encampment_strike".into();
    let mut verb = refused();
    verb.order.verb = Some("other".into());
    let mut gone = refused();
    gone.order.subject = Some(9001);
    let others = [other, verb, gone];
    for turn in 30 - ORDER_REFUSAL_STRIKES..30 {
        records.observe(&others, turn);
    }
    records.observe(&[refused()], state.turn - 1);
    records.apply_city_strike_cooldowns(
        &mut plan,
        &board.cid_of,
        state.turn,
        &board.game.legal_actions(0),
    );
    assert!(plan.blocked_city_strikes.is_empty());
    assert_eq!(plan.legal_actions(0), board.game.legal_actions(0));
}

#[test]
fn no_alternative_keeps_the_plan_and_the_final_refusal_filter() {
    let (board, state) = siege();
    let mut records = cooldown();
    let city = board.cid_of[&7];
    let target = offset_to_axial(5, 4);
    let blocked = Action::CityStrike { city, target };
    let neighbor = Action::CityStrike {
        city: board.cid_of[&42],
        target,
    };
    let mut plan = board.game.clone();
    let mut menu = vec![blocked, neighbor];
    records.apply_city_strike_cooldowns(&mut plan, &board.cid_of, state.turn, &menu);
    assert!(plan.blocked_city_strikes.is_empty());

    let mut alternate = refused();
    alternate.order.pos = Some((4, 3));
    for turn in 30 - ORDER_REFUSAL_STRIKES..30 {
        records.observe(std::slice::from_ref(&alternate), turn);
    }
    menu.push(Action::CityStrike {
        city,
        target: offset_to_axial(4, 3),
    });
    records.apply_city_strike_cooldowns(&mut plan, &board.cid_of, state.turn, &menu);
    assert!(plan.blocked_city_strikes.is_empty());
    let orders = menu
        .iter()
        .map(|a| translate(a, &board, &state).unwrap())
        .collect();
    let (sent, withheld) = withhold_refused_orders(orders, &state, &mut records);
    assert_eq!(withheld.len(), 2);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].subject, Some(42));
}
