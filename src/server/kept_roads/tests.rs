//! Kept clocks are the clocks a fresh reading gives, and any order but a walk
//! has them read again.

use super::*;

/// A played world some turns in, whose host keeps the clocks.
fn played(seed: u64, turns: u32) -> Session {
    let mut params = Params {
        num_players: 4,
        num_city_states: 2,
        width: 34,
        height: 22,
        seed,
        spectate: false,
        ..stock_opening_params(seed)
    };
    params.civs.clear();
    let mut session = Session::new(params);
    session.autoplay(turns);
    session.kept_roads.keep();
    session.kept_roads.forget();
    session
}

/// Every unit of the person's that can walk, one step each.
fn steps(session: &Session) -> Vec<Action> {
    let mut walked = BTreeSet::new();
    let moves = session.game.legal_actions(0).into_iter();
    moves
        .filter(|action| match action {
            Action::Move { unit, .. } => walked.insert(*unit),
            _ => false,
        })
        .collect()
}

#[test]
fn a_walk_keeps_the_rivals_clocks_and_they_are_the_ones_a_fresh_reading_gives() {
    let mut quiet = 0;
    for seed in [3, 11] {
        let mut session = played(seed, 45);
        for _ in 0..4 {
            session.state();
            for step in steps(&session) {
                let readings = session.kept_roads.whole_readings.get();
                let line = last_line(&session.game);
                if session.act(&json!(step)).is_some() {
                    continue;
                }
                let silent = last_line(&session.game) == line;
                assert_eq!(session.kept_roads.last.borrow().is_some(), silent);
                session.state();
                let fresh = session.kept_roads.whole_readings.get() - readings;
                assert_eq!(fresh, usize::from(!silent), "seed {seed}, {step:?}");
                let kept = session.kept_roads.last.borrow();
                assert_eq!(*kept, Some(victory_clocks(&session.game)), "{step:?}");
                quiet += usize::from(silent);
            }
            assert_eq!(session.act(&json!({"type": "end_turn"})), None);
            assert!(session.kept_roads.last.borrow().is_none());
        }
    }
    assert!(quiet > 12, "only {quiet} quiet steps were looked at");
}

#[test]
fn an_order_that_is_no_walk_has_every_rival_read_again() {
    let mut session = played(3, 20);
    session.state();
    let order = session.game.legal_actions(0).into_iter();
    let order = order
        .filter(|action| !matches!(action, Action::Move { .. } | Action::MoveTo { .. }))
        .find(|action| !matches!(action, Action::EndTurn))
        .expect("something to order");
    session.act(&json!(order));
    assert!(session.kept_roads.last.borrow().is_none(), "{order:?}");
}

/// The socket server has not said that it forgets, so it never keeps any.
#[test]
fn a_host_that_has_not_said_so_reads_them_every_time() {
    let mut session = played(3, 1);
    session.kept_roads = KeptRoads::default();
    session.state();
    session.state();
    assert_eq!(session.kept_roads.whole_readings.get(), 2);
}

#[test]
fn only_reads_and_orders_leave_them_standing() {
    for (method, path) in [
        ("GET", "/state"),
        ("GET", "/pedia"),
        ("POST", "/action"),
        ("POST", "/travel"),
        ("POST", "/route"),
    ] {
        assert!(stand_through(method, path), "{method} {path}");
    }
    for path in [
        "/debug",
        "/seek",
        "/autoplay",
        "/play-on",
        "/load",
        "/new",
        "/chaos",
        "/step",
        "/city-citizen",
        "/city-focus",
        "/fog-honest",
    ] {
        assert!(!stand_through("POST", path), "{path}");
    }
}
