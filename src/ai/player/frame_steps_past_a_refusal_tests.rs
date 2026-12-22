use super::*;

/// The batch executor, which still carries the finishing volley and a scripted
/// player's turn, stops at the first refusal: nothing behind it runs.
#[test]
fn a_refusal_first_stops_the_frame_before_the_orders_behind_it() {
    let mut game = Game::new_full(2, 24, 16, 41, 20, 0, false);
    let research = game
        .legal_actions(0)
        .into_iter()
        .find(|a| matches!(a, Action::Research { .. }))
        .expect("a research choice");
    let prior = game.players[0].research.clone();
    let orders = [(0, Action::FoundCity { unit: u32::MAX }), (0, research)];
    assert!(execute_frame(
        &mut game,
        0,
        &Default::default(),
        orders.iter()
    ));
    assert_eq!(
        game.players[0].research, prior,
        "the order behind the refusal never ran"
    );
    assert_eq!(game.players[0].counters["player:refused"], 1);
}

/// A frame's ordinary orders behind a refusal still land, only the refusal is
/// counted, and it alone re-opens the turn.
#[test]
fn a_frame_runs_the_order_behind_a_refusal() {
    let mut game = Game::new_full(2, 24, 16, 41, 20, 0, false);
    let research = game
        .legal_actions(0)
        .into_iter()
        .find(|a| matches!(a, Action::Research { .. }))
        .expect("a research choice");
    let prior = game.players[0].research.clone();
    let founding = (0, Action::FoundCity { unit: u32::MAX });
    let research = (0, research);
    let mut run = |orders: Vec<&(usize, Action)>| {
        let (reopened, stepped) = execute_past_refusals(
            &mut game,
            0,
            orders,
            false,
            &mut Vec::new(),
            &mut Vec::new(),
            &mut BTreeSet::new(),
        );
        (reopened, stepped.len())
    };
    assert_eq!(run(Vec::new()), (false, 0), "nothing was refused");
    assert_eq!(run(vec![&founding, &research]), (true, 1));
    assert_ne!(
        game.players[0].research, prior,
        "the order behind the refusal ran"
    );
    assert_eq!(game.players[0].counters["player:refused"], 1);
}

/// A frame journals only the refusals that once stopped it: the per-order step
/// answers `None` for a refused unit order and `Some(true)` for a refused
/// economic order such as a plot purchase, which never stopped one.
#[test]
fn only_a_refusal_that_stops_the_frame_is_stepped_past() {
    let mut game = Game::new_full(2, 24, 16, 41, 20, 0, false);
    let plot = Action::BuyPlot {
        city: u32::MAX,
        pos: (0, 0),
        cost: 0.0,
    };
    assert_eq!(execute_observed_action(&mut game, 0, &plot), Some(true));
    let founding = Action::FoundCity { unit: u32::MAX };
    assert_eq!(execute_observed_action(&mut game, 0, &founding), None);
    assert_eq!(game.players[0].counters["player:refused"], 2);
}
