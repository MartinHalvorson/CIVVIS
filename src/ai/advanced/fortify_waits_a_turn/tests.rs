//! `fortify-waits-a-turn`: the orders copy the shapes the hotseat records
//! graded (`decisions.jsonl` orders rows): a MOVE_TO and a FORTIFY for one
//! unit in one frame (928 of the night's `not_fortified`), a FORTIFY in a
//! later frame for a unit the host had walked (190; the board reads it short
//! of its movement), and a FORTIFY for a unit standing still (371 of 397
//! verified), which must still go.

use super::*;

fn short(units: &[i64]) -> BTreeSet<i64> {
    units.iter().copied().collect()
}

#[cfg(any())]
fn the_gene_is_registered_opt_in_and_ships_off() {
    crate::ai::advanced::test_support::opt_in_off_in_both_controllers(
        "fortify-waits-a-turn",
        |ai| ai.fortify_waits_a_turn,
    );
    let mut ai = AdvancedAi::new();
    assert!(!ai.fortify_waits_a_turn_enabled());
    ai.enable_fortify_waits_a_turn();
    assert!(ai.fortify_waits_a_turn_enabled());
}

/// confirm-deals-1210Z seat p1 turn 14, frame 0 (`decisions.jsonl`:26): the
/// Warrior 131073 got `MOVE_TO (7,33)` then `FORTIFY`; the FORTIFY is the
/// one dropped. A unit standing still keeps its FORTIFY.
#[cfg(any())]
fn a_fortify_behind_a_move_in_the_same_reply_is_dropped() {
    let orders = [
        (131_073, "MOVE_TO"),
        (131_073, "FORTIFY"),
        (196_610, "FORTIFY"),
    ];
    assert_eq!(
        AdvancedAi::fortify_after_a_move(&orders, &short(&[])),
        vec![1]
    );
}

/// A FORTIFY ahead of the unit's own move is not this rule's (the move
/// cancels it; graded `superseded_by_move`), and SWAP and CAPTURE move a unit
/// as MOVE_TO does.
#[cfg(any())]
fn only_a_fortify_after_the_units_own_move_is_dropped() {
    let orders = [
        (1, "FORTIFY"),
        (1, "MOVE_TO"),
        (2, "SWAP"),
        (2, "FORTIFY"),
        (3, "CAPTURE"),
        (3, "FORTIFY"),
        (4, "MOVE_TO"),
        (5, "FORTIFY"),
    ];
    assert_eq!(
        AdvancedAi::fortify_after_a_move(&orders, &short(&[])),
        vec![3, 5]
    );
}

/// A later frame: the board reads the unit short of its movement (it walked
/// in frame 0), so its FORTIFY is dropped even with no move in this reply;
/// a unit at its whole movement keeps its FORTIFY.
#[cfg(any())]
fn a_fortify_for_a_unit_the_host_already_walked_is_dropped() {
    let orders = [(7, "FORTIFY"), (8, "FORTIFY"), (8, "ATTACK")];
    assert_eq!(
        AdvancedAi::fortify_after_a_move(&orders, &short(&[7])),
        vec![0]
    );
    assert!(AdvancedAi::fortify_after_a_move(&orders, &short(&[])).is_empty());
}
