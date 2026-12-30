//! Reconcile an observed major's submitted orders with the real commit.
//! The controller never gets this journal. In particular, a failed binding
//! must not reveal a different player's creation or a partially remapped id.
use super::Action;
use std::ops::Range;

/// What happened to one order in the submitted prefix of a major's plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrderOutcome {
    /// The engine accepted the bound action.
    Committed,
    /// The cursor reached this order but could not bind or execute it.
    Dropped,
    /// Elimination, victory or an aborted cycle left this order unattempted.
    Skipped,
}

/// One postgame record from [`super::step_observed_cycle_with_receipts`].
/// For example, the Trader named in `planned` can have a different id in
/// `bound` if an earlier seat created a unit before the Trader was trained.
#[derive(Clone, Debug, PartialEq)]
pub struct OrderReceipt {
    pub turn: u32,
    pub seat: usize,
    /// Zero-based index in this seat's submitted prefix, excluding EndTurn.
    pub index: usize,
    /// The order as planned on the seat's own board.
    pub planned: Action,
    /// The exact action after binding, even if the engine then refused it.
    /// Absent when the order was skipped or could not be safely bound.
    pub bound: Option<Action>,
    pub outcome: OrderOutcome,
}

// Record every submitted order before the commit cursor can skip a seat.
// A seat owns a contiguous range even when several plans use the same ids.
pub(super) fn submit(
    rows: &mut Vec<OrderReceipt>,
    turn: u32,
    seat: usize,
    orders: &[Action],
) -> Range<usize> {
    let start = rows.len();
    rows.extend(
        orders
            .iter()
            .enumerate()
            .map(|(index, action)| OrderReceipt {
                turn,
                seat,
                index,
                planned: action.clone(),
                bound: None,
                outcome: OrderOutcome::Skipped,
            }),
    );
    start..rows.len()
}
