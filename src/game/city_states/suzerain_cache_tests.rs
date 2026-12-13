use super::*;

fn board() -> Game {
    let mut g = Game::new_full(4, 40, 24, 73_571, 250, 0, false);
    g.players[2].is_minor = true;
    g.players[3].is_minor = true;
    g
}

fn check(g: &Game, minor: usize, expected: Option<usize>) {
    assert_eq!(g.suzerain_of_uncached(minor), expected);
    assert_eq!(g.suzerain_of(minor), expected);
    let _outer = g.query_memo();
    assert_eq!(g.suzerain_of(minor), expected);
    {
        let _inner = g.query_memo();
        assert_eq!(g.suzerain_of(minor), expected);
    }
    let scope = g.query_memo.suzerain.borrow();
    assert_eq!(scope.as_ref().unwrap().get(minor), Some(expected));
}

#[test]
fn a_tie_is_cached_for_its_seat_until_a_delegation_changes() {
    let mut g = board();
    g.players[0].envoys = vec![(2, 3), (3, 2)];
    g.players[1].envoys = vec![(2, 3), (3, 4)];
    check(&g, 2, None);
    check(&g, 3, Some(1));
    check(&g, 2, None);
    assert!(g.query_memo.suzerain.borrow().is_none());
    g.players[0].envoys[0].1 += 1;
    check(&g, 2, Some(0));
    check(&g, 3, Some(1));
    g.players[0].alive = false;
    check(&g, 2, Some(1));
    let next = g.players.len();
    g.players.push(Player::new(next, "Kumasi", true));
    g.players[1].envoys.push((next, 3));
    check(&g, next, Some(1));
}

#[test]
fn amanis_return_move_and_displacement_each_change_the_poll() {
    let mut g = board();
    let first = g.found_city_for(2, (8, 12), None);
    let second = g.found_city_for(3, (16, 12), None);
    g.turn = 30;
    g.players[0].envoys = vec![(2, 1), (3, 1)];
    g.players[0].governor_roster.insert(
        "amani".into(),
        GovernorState {
            city: Some(first),
            assigned_turn: 0,
            disabled_until: 31,
            promotions: Default::default(),
        },
    );
    check(&g, 2, None);
    g.turn += 1;
    check(&g, 2, Some(0));
    check(&g, 3, None);
    g.players[0].governor_roster.get_mut("amani").unwrap().city = Some(second);
    check(&g, 2, None);
    check(&g, 3, Some(0));
    g.cities.get_mut(&second).unwrap().owner = 1;
    check(&g, 3, None);
}

#[test]
fn an_off_roster_entry_never_sizes_the_tables() {
    let mut g = board();
    g.players[1].envoys.push((usize::MAX, 4));
    let _memo = g.query_memo();
    assert_eq!(g.suzerain_of(usize::MAX), Some(1));
    assert!(g
        .query_memo
        .suzerain
        .borrow()
        .as_ref()
        .unwrap()
        .0
        .is_empty());
    assert_eq!(g.suzerain_of(2), None);
    assert_eq!(
        g.query_memo.suzerain_stable.borrow().1 .0.len(),
        g.players.len()
    );
}
