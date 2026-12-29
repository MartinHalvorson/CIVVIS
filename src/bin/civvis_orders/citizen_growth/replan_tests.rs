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

fn food_board(turn: u32, frame: u32, active: bool) -> StateSnapshot {
    let mut state = board(turn, frame, false);
    let city = &mut state.cities[0];
    city.food_favored = Some(active);
    city.food_disfavored = Some(false);
    city.food_focus_managed = Some(active);
    city.food_focus_release_blocked = Some(false);
    state
}

fn food_pair() -> [PendingOrders; 2] {
    let mut frames = pair();
    for (i, verb) in ["FAVOR_FOOD", "RELEASE_FOOD"].into_iter().enumerate() {
        frames[i].orders[0].verb = Some(verb.into());
        frames[i].before = food_board(180, i as u32, i == 1);
    }
    frames
}

#[test]
fn a_new_city_favored_food_then_released_it_to_train_a_settler() {
    let mut frames = food_pair();
    frames[1].before.cities[0].producing = Some("UNIT_SETTLER".into());
    let after = food_board(181, 0, false);
    assert_eq!(
        judge(&frames, &after),
        [Verdict::Verified, Verdict::Verified]
    );
    let missed = |frames: &[PendingOrders]| {
        assert_eq!(
            judge(frames, &after)[0],
            Verdict::Failed("food_focus_unchanged".into())
        );
    };
    missed(&frames[..1]);
    frames[1].before.cities[0].food_focus_managed = Some(false);
    missed(&frames);
    frames = food_pair();
    frames[1].before.cities[0].food_focus_release_blocked = None;
    missed(&frames);
    frames = food_pair();
    frames[1].orders[0].verb = Some("RELEASE_PRODUCTION".into());
    missed(&frames);
    frames = food_pair();
    frames[1].before.cities[0].food_disfavored = Some(true);
    missed(&frames);
}

#[test]
fn a_provisional_release_that_would_starve_the_city_is_not_a_strike() {
    let mut frames = food_pair();
    frames[0].before = food_board(180, 0, true);
    frames[0].orders[0].verb = Some("RELEASE_FOOD".into());
    frames[1].orders.clear();
    frames[1].before = serde_json::from_value(serde_json::json!({
        "turn":180, "frame":1, "cities":[{
            "id":65536, "x":44, "y":29, "pop":10, "food_surplus":-1,
            "yields":{"food":19,"production":10,"gold":0,"science":0,"culture":0,"faith":0},
            "food_favored":false, "food_focus_managed":true,
            "food_disfavored":false, "food_focus_release_blocked":true
        }]
    }))
    .unwrap();
    let after = food_board(181, 0, true);
    assert_eq!(judge(&frames, &after), [Verdict::Unverifiable]);
    let missed = |frames: &[PendingOrders]| {
        assert_eq!(
            judge(frames, &after)[0],
            Verdict::Failed("food_focus_unchanged".into())
        );
    };
    missed(&frames[..1]);
    frames[1].before.cities[0].x += 1;
    missed(&frames);
    frames[1].before.cities[0].x -= 1;
    frames[1].before.seat.local_player += 1;
    missed(&frames);
    frames[1].before.seat.local_player -= 1;
    frames[1].before.cities[0].food_focus_release_blocked = Some(false);
    missed(&frames);
    frames[1].before.cities[0].food_focus_release_blocked = Some(true);
    // The failed-read sentinel alone must never prove a deficit.
    frames[1].before.cities[0].yields.as_mut().unwrap().food = 24.0;
    missed(&frames);
}
