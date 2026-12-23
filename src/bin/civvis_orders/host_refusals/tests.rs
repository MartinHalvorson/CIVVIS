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
    records.apply_city_strike_cooldowns(&mut plan, &board.cid_of, state.turn);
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
    records.apply_city_strike_cooldowns(&mut last, &board.cid_of, expires - 1);
    assert!(!last.legal_actions(0).contains(&action));
    last.turn += 1;
    assert!(last.legal_actions(0).contains(&action));
    let mut later = board.game.clone();
    records.apply_city_strike_cooldowns(&mut later, &board.cid_of, expires);
    assert!(later.blocked_city_strikes.is_empty());
    let mut success = refused();
    success.verdict = Verdict::Verified;
    records.observe(&[success], state.turn);
    records.apply_city_strike_cooldowns(&mut later, &board.cid_of, state.turn);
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
    records.apply_city_strike_cooldowns(&mut plan, &board.cid_of, state.turn);
    assert!(plan.blocked_city_strikes.is_empty());
    assert_eq!(plan.legal_actions(0), board.game.legal_actions(0));
}
