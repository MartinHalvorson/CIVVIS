//! The focal player can report a reason for an extra decision. Match
//! orders to host receipts after resolution. The channel is one-way.
use civvis::game::Action;
use civvis::simultaneous::{OrderOutcome, OrderReceipt};
use serde_json::{json, Value};
use std::sync::mpsc::{self, Receiver, Sender};

#[derive(Clone)]
pub(super) struct Notes(Sender<Choice>);
pub(super) struct Review(Receiver<Choice>);

struct Choice {
    turn: u32,
    index: usize,
    reason: &'static str,
    order: Action,
    error: Option<String>,
}

pub(super) fn channel() -> (Notes, Review) {
    let (tx, rx) = mpsc::channel();
    (Notes(tx), Review(rx))
}

impl Notes {
    pub fn record(
        &self,
        turn: u32,
        index: usize,
        reason: &'static str,
        order: Action,
        result: Result<(), String>,
    ) {
        let _ = self.0.send(Choice {
            turn,
            index,
            reason,
            order,
            error: result.err(),
        });
    }
}

impl Review {
    pub fn cycle(
        &self,
        receipts: &[OrderReceipt],
        pid: usize,
        limit: Option<usize>,
    ) -> Result<Vec<Value>, String> {
        let mut choices = self.0.try_iter().peekable();
        if choices.peek().is_none() {
            return Ok(Vec::new());
        }
        let actions = receipts
            .iter()
            .filter(|r| r.seat == pid)
            .collect::<Vec<_>>();
        let mut previous = None;
        let mut events = Vec::new();
        for choice in choices {
            let planned = choice.error.is_none();
            let index = planned.then_some(choice.index);
            let submitted = planned && limit.is_none_or(|n| choice.index < n);
            let receipt = if submitted {
                let matched = actions
                    .get(choice.index)
                    .filter(|r| {
                        r.index == choice.index
                            && r.turn == choice.turn
                            && r.planned == choice.order
                            && previous.is_none_or(|i| i < choice.index)
                    })
                    .ok_or_else(|| {
                        format!(
                            "missing receipt for {} on turn {} order {}",
                            choice.reason, choice.turn, choice.index
                        )
                    })?;
                previous = Some(choice.index);
                Some(*matched)
            } else {
                None
            };
            let outcome = receipt.map(|r| match r.outcome {
                OrderOutcome::Committed => "committed",
                OrderOutcome::Dropped => "dropped",
                OrderOutcome::Skipped => "skipped",
            });
            let committed = receipt.map(|r| matches!(r.outcome, OrderOutcome::Committed));
            let bound = receipt.and_then(|r| r.bound.as_ref());
            events.push(json!({
                "turn": choice.turn, "index": index, "reason": choice.reason,
                "order": choice.order, "planned": planned, "submitted": submitted,
                "outcome": outcome, "bound": bound, "committed": committed, "error": choice.error
            }));
        }
        Ok(events)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_receipt_per_order_even_after_a_change_of_unit_id() {
        let (notes, review) = channel();
        let a = Action::FoundCity { unit: 7 };
        notes.record(8, 0, "one", a.clone(), Ok(()));
        notes.record(8, 1, "two", a.clone(), Ok(()));
        notes.record(8, 2, "three", a.clone(), Ok(()));
        notes.record(8, 2, "refused", a.clone(), Err("not available".into()));
        let r = OrderReceipt {
            turn: 8,
            seat: 0,
            index: 0,
            planned: a.clone(),
            bound: Some(Action::FoundCity { unit: 42 }),
            outcome: OrderOutcome::Committed,
        };
        let receipts = [
            r.clone(),
            OrderReceipt {
                index: 1,
                outcome: OrderOutcome::Dropped,
                bound: None,
                ..r
            },
        ];
        let rows = review.cycle(&receipts, 0, Some(2)).unwrap();
        assert_eq!(rows[0]["committed"], true);
        assert_eq!(rows[0]["bound"]["unit"], 42);
        assert_eq!(rows[1]["committed"], false);
        assert_eq!(rows[2]["submitted"], false);
        assert!(rows[2]["committed"].is_null());
        assert_eq!(rows[3]["planned"], false);
        assert!(review.cycle(&receipts, 0, None).unwrap().is_empty());
        notes.record(8, 0, "duplicate", a.clone(), Ok(()));
        notes.record(8, 0, "duplicate", a, Ok(()));
        assert!(review.cycle(&receipts, 0, None).is_err());
    }
}
