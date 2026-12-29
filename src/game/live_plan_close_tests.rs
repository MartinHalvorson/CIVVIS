//! How a live seat's plan closes ([`Game::close_without_a_next_turn`]).

use super::combat_scenarios::controlled_game_of;
use super::*;

/// The orders are made from what the plan did, the path each unit walked and the board
/// its own side sees. With the next seat's turn left out all of that is the same, and
/// nobody else's turn has begun.
#[cfg(any())]
fn a_plan_that_begins_no_next_turn_is_otherwise_the_same_plan() {
    let (mut whole, center, ring) = controlled_game_of(3, 8_815);
    let away = |game: &Game, steps: i32| {
        let mut ground = game.map.tiles.keys().copied();
        ground
            .find(|&pos| game.wdist(pos, center) == steps)
            .unwrap()
    };
    let scout = whole.spawn_unit("scout", 0, ring[0]);
    let hurt = whole.spawn_unit("warrior", 1, away(&whole, 6));
    whole.units.get_mut(&hurt).unwrap().hp = 50;
    let mut plan = whole.clone();
    plan.close_without_a_next_turn();

    for board in [&mut whole, &mut plan] {
        board.with_deferred_visibility(|board| {
            for _ in 0..2 {
                let from = board.units[&scout].pos;
                let mut on = board.nbrs(from).into_iter();
                let to = on
                    .find(|&to| {
                        board.wdist(to, center) > board.wdist(from, center)
                            && board.can_move(scout, to)
                    })
                    .unwrap();
                board.apply(0, &Action::Move { unit: scout, to }).unwrap();
            }
            board.apply(0, &Action::EndTurn).unwrap();
        });
    }

    assert_eq!(plan.log, whole.log);
    let walked = &plan.chronicle.unit_move_trails;
    assert_eq!(walked.first().unwrap().path.len(), 3);
    assert_eq!(*walked, whole.chronicle.unit_move_trails);
    assert_eq!((plan.current, plan.turn), (whole.current, whole.turn));
    assert_eq!(plan.units[&scout].pos, whole.units[&scout].pos);
    let known = |game: &Game| {
        let seat = &game.players[0];
        (seat.explored.len(), seat.turn_visible.len())
    };
    assert_eq!(known(&plan), known(&whole));
    assert_eq!((plan.current, plan.units[&hurt].hp), (1, 50));
    assert!(
        whole.units[&hurt].hp > 50,
        "the next seat's turn began here"
    );
}
