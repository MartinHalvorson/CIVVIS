use super::*;
use civvis::mirror::{StateActivationPlot, StateGreatPerson, StateSnapshot, StateUnit};

const BELIEFS: &str = "BELIEF_WORK_ETHIC,BELIEF_TITHE";

fn order() -> Order {
    Order {
        kind: "religion",
        verb: Some(BELIEFS.into()),
        subject: None,
        pos: None,
    }
}

fn ready() -> StateSnapshot {
    StateSnapshot {
        turn: 75,
        frame: 1,
        pantheon: Some("BELIEF_DIVINE_SPARK".into()),
        prophet_pending: true,
        units: vec![StateUnit {
            id: 32,
            kind: "UNIT_GREAT_PROPHET".into(),
            x: 6,
            y: 4,
            moves: 1.0,
            great_person: Some(StateGreatPerson {
                activation_plots: vec![StateActivationPlot {
                    x: 6,
                    y: 4,
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn strike(refusals: &mut HostOrderRefusals, start: u32, kind: &str, reason: &str) {
    let check = OrderCheck {
        order: IssuedOrder {
            kind: kind.into(),
            verb: Some(BELIEFS.into()),
            subject: None,
            pos: None,
        },
        verdict: Verdict::Failed(reason.into()),
    };
    for t in start..start + ORDER_REFUSAL_STRIKES {
        refusals.observe(std::slice::from_ref(&check), t);
    }
}

fn released(state: &StateSnapshot, refusals: &mut HostOrderRefusals) -> bool {
    !withhold_refused_orders(vec![order()], state, refusals)
        .0
        .is_empty()
}

#[test]
fn arrival_reopens_beliefs_on_the_first_matching_frame() {
    let mut refusals = HostOrderRefusals::default();
    strike(&mut refusals, 69, "religion", "not_founded");
    strike(&mut refusals, 69, "unit", "not_founded");
    let mut state = ready();
    state.frame = 0;
    state.units[0].x -= 1;
    assert!(!released(&state, &mut refusals));
    assert!(released(&ready(), &mut refusals));
    assert_eq!(refusals.seen.len(), 1);
    assert_eq!(refusals.failed_on.len(), 1);
    assert_eq!(refusals.failed_on.keys().next().unwrap().0, "unit");
}

#[test]
fn pantheon_can_arrive_after_the_prophet() {
    let mut refusals = HostOrderRefusals::default();
    strike(&mut refusals, 70, "religion", "not_founded");
    let mut state = ready();
    state.pantheon = None;
    assert!(!released(&state, &mut refusals));
    assert!(released(&ready(), &mut refusals));
}

#[test]
fn incomplete_evidence_and_other_failures_keep_the_normal_cooldown() {
    let mut refusals = HostOrderRefusals::default();
    strike(&mut refusals, 70, "religion", "not_founded");
    let mut state = ready();
    state.units[0].moves = 0.0;
    assert!(!released(&state, &mut refusals));
    let mut state = ready();
    state.units[0].great_person = None;
    assert!(!released(&state, &mut refusals));
    let mut state = ready();
    state.units[0].kind = "UNIT_GREAT_WRITER".into();
    assert!(!released(&state, &mut refusals));
    assert!(!released(
        &StateSnapshot {
            prophet_pending: false,
            ..ready()
        },
        &mut refusals
    ));
    assert!(!released(
        &StateSnapshot {
            founded_religion: Some("RELIGION_BUDDHISM".into()),
            ..ready()
        },
        &mut refusals
    ));
    strike(&mut refusals, 73, "religion", "another_reason");
    assert!(!released(&ready(), &mut refusals));
}

#[test]
fn refreshed_moves_and_highlights_do_not_clear_new_strikes_at_the_same_site() {
    let mut refusals = HostOrderRefusals::default();
    assert!(released(&ready(), &mut refusals));
    strike(&mut refusals, 75, "religion", "not_founded");
    let mut state = ready();
    state.turn = 78;
    assert!(!released(&state, &mut refusals));
    state.units[0].moves = 0.0;
    state.units[0].great_person = None;
    assert!(!released(&state, &mut refusals));
    assert!(!released(
        &StateSnapshot {
            turn: 79,
            ..ready()
        },
        &mut refusals
    ));
}
