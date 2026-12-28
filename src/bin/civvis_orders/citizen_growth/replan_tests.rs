//! A later request can explain a changed focus only if we saw both transitions.
use super::super::{judge_turn, HostAnswer, IssuedOrder, PendingOrders, Verdict};
use civvis::mirror::{Snapshot, StateSnapshot};

fn board(turn: u32, frame: u32, active: bool) -> StateSnapshot {
    serde_json::from_value(serde_json::json!({
        "turn":turn, "frame":frame, "cities":[{
            "id":65536, "x":44, "y":29,
            "producing":if active { "UNIT_SPY" } else { "DISTRICT_SPACEPORT" },
            "production_favored":active,
            "production_focus_managed":active,
            "production_disfavored":false,
            "food_favored":false, "food_focus_managed":false
        }]
    }))
    .unwrap()
}

fn request(frame: u32, active: bool, verb: &str) -> PendingOrders {
    PendingOrders {
        turn: 180,
        frame,
        orders: vec![IssuedOrder {
            kind: "city_focus".into(),
            subject: Some(65536),
            verb: Some(verb.into()),
            pos: None,
        }],
        before: board(180, frame, active),
    }
}

fn pair() -> [PendingOrders; 2] {
    [
        request(0, false, "FAVOR_PRODUCTION"),
        request(1, true, "RELEASE_PRODUCTION"),
    ]
}

fn judge(frames: &[PendingOrders], after: &StateSnapshot) -> Vec<Verdict> {
    let answer = HostAnswer {
        after,
        tiles: &Snapshot::from_chunks(&[]),
        evidence: &[],
        states: &[],
        arrivals: &Default::default(),
    };
    judge_turn(frames, &answer)
        .into_iter()
        .flatten()
        .map(|c| c.verdict)
        .collect()
}

#[test]
fn a_spaceport_city_focused_then_released_when_it_switched_to_a_spy() {
    let frames = pair();
    let after = board(181, 0, false);
    assert_eq!(
        judge(&frames, &after),
        [Verdict::Verified, Verdict::Verified]
    );
    assert_eq!(
        judge(&frames[..1], &after),
        [Verdict::Failed("production_focus_unchanged".into())]
    );
    assert_eq!(
        judge(&frames, &board(181, 0, true)),
        [
            Verdict::Verified,
            Verdict::Failed("production_focus_unchanged".into())
        ]
    );
}

#[test]
fn a_release_can_also_be_observed_before_a_later_favor() {
    let frames = [
        request(0, true, "RELEASE_PRODUCTION"),
        request(2, false, "FAVOR_PRODUCTION_FINISH"),
    ];
    assert_eq!(
        judge(&frames, &board(181, 0, true)),
        [Verdict::Verified, Verdict::Verified]
    );
}

#[test]
fn a_later_release_does_not_by_itself_prove_the_original_change() {
    let after = board(181, 0, false);
    let missed = |frames: &[PendingOrders]| {
        assert_eq!(
            judge(frames, &after)[0],
            Verdict::Failed("production_focus_unchanged".into())
        )
    };
    let mut frames = pair();
    assert_eq!(
        judge(&frames, &board(182, 0, false))[0],
        Verdict::Failed("production_focus_unchanged".into())
    );
    frames[1].before.cities[0].production_disfavored = Some(true);
    missed(&frames);
    frames = pair();
    frames[1].before = board(180, 1, false);
    missed(&frames);
    frames = pair();
    frames[1].before.cities[0].production_focus_managed = None;
    missed(&frames);
    frames = pair();
    frames[0].before = board(180, 0, true);
    missed(&frames);
    frames = pair();
    frames[1].before.cities[0].x += 1;
    missed(&frames);
    frames = pair();
    frames[1].before.seat.local_player += 1;
    missed(&frames);
    frames = pair();
    frames[1].frame = 0;
    frames[1].before.frame = 0;
    missed(&frames);
    frames = pair();
    frames[1].before.turn = 179;
    missed(&frames);
    frames = pair();
    frames[1].orders[0].subject = Some(65537);
    missed(&frames);
    frames = pair();
    frames[1].orders[0].verb = Some("RELEASE_FOOD".into());
    missed(&frames);
    frames = pair();
    let repeated = frames[0].orders[0].clone();
    frames[0].orders.push(repeated);
    missed(&frames);
}
