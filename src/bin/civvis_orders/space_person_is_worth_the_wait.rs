//! `space-person-is-worth-the-wait` on the live bridge: while a Science seat
//! waits out a non-space Atomic or Information era Engineer or Scientist, no
//! claim or patronage order goes for that class. Once
//! the banked points meet the live cost a `gp_pass` names that exact
//! individual. Patronage would spend the banked points too. The decision
//! lives in `src/ai/advanced/space_person_is_worth_the_wait.rs`; the control
//! mod re-checks the offer, the claim and `CanRejectPerson` before it passes.

use super::Order;

/// Apply the AI's pass decisions (host class, host individual, whether the
/// claim is due) to this frame's orders. Returns `(dropped, passed)`: the
/// claims and purchases removed for those classes, and the passes added.
/// Skip a pass when one for the same
/// individual is already queued (by `stranded-scientist-passes-the-claim`).
pub(super) fn apply(
    decisions: Vec<(&'static str, String, bool)>,
    orders: &mut Vec<Order>,
) -> (usize, usize) {
    let (mut dropped, mut passed) = (0, 0);
    for (class, individual, due) in decisions {
        let before = orders.len();
        orders.retain(|order| {
            order.verb.as_deref() != Some(class)
                || !matches!(
                    order.kind,
                    "gp_recruit" | "gp_patronize" | "gp_patronize_faith"
                )
        });
        dropped += before - orders.len();
        let queued = orders
            .iter()
            .any(|order| order.kind == "gp_pass" && order.verb.as_deref() == Some(&individual));
        if due && !queued {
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
