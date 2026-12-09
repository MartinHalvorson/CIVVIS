//! `space-person-is-worth-the-wait` on the live bridge: while a Science seat
//! waits out a non-space Atomic or Information era Engineer or Scientist, no
//! recruit order goes for that class (a recruit spends the bank), and once
//! the banked points meet the live cost a `gp_pass` names that exact
//! individual. Patronage is left alone: it pays Gold or Faith, keeps the bank
//! whole and moves the class on just as a rival's claim would, so a frame
//! that buys the person sends no pass. The decision
//! lives in `src/ai/advanced/space_person_is_worth_the_wait.rs`; the control
//! mod re-checks the offer, the claim and `CanRejectPerson` before it passes.

use super::Order;

/// Apply the AI's pass decisions (host class, host individual, whether the
/// claim is due) to this frame's orders. Returns `(dropped, passed)`: the
/// recruit orders removed for those classes, and the passes added. No pass
/// goes when the frame patronizes the class, or when one for the same
/// individual is already queued (by `stranded-scientist-passes-the-claim`).
pub(super) fn apply(
    decisions: Vec<(&'static str, String, bool)>,
    orders: &mut Vec<Order>,
) -> (usize, usize) {
    let (mut dropped, mut passed) = (0, 0);
    for (class, individual, due) in decisions {
        let before = orders.len();
        orders
            .retain(|order| !(order.kind == "gp_recruit" && order.verb.as_deref() == Some(class)));
        dropped += before - orders.len();
        let bought = orders.iter().any(|order| {
            matches!(order.kind, "gp_patronize" | "gp_patronize_faith")
                && order.verb.as_deref() == Some(class)
        });
        let queued = orders
            .iter()
            .any(|order| order.kind == "gp_pass" && order.verb.as_deref() == Some(&individual));
        if due && !bought && !queued {
            orders.push(Order {
                kind: "gp_pass",
                subject: None,
                verb: Some(individual),
                pos: None,
            });
            passed += 1;
        }
    }
    (dropped, passed)
}

#[cfg(test)]
#[path = "space_person_is_worth_the_wait/tests.rs"]
mod tests;
