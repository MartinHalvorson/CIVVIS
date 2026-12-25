//! `space-person-is-worth-the-wait` on the live bridge: while a Science seat
//! waits out a non-space Atomic or Information era Engineer or Scientist, no
//! claim or patronage order goes for that class. Once
//! the banked points meet the live cost a `gp_pass` names that exact
//! individual, or a `gp_recruit` claims them when no rival can. Patronage would spend the banked points too. The decision
//! lives in `src/ai/advanced/space_person_is_worth_the_wait.rs`; the control
//! mod re-checks the offer, the claim and `CanRejectPerson` before it passes.

use super::{Order, UnwantedPerson};

/// Apply the AI's decisions (host class, host individual, what to do about
/// them) to this frame's orders. Returns `(dropped, passed)`: the
/// claims and purchases removed for those classes, and the passes added.
/// Skip a pass when one for the same
/// individual is already queued (by `stranded-scientist-passes-the-claim`).
pub(super) fn apply(
    decisions: Vec<(&'static str, String, UnwantedPerson)>,
    orders: &mut Vec<Order>,
) -> (usize, usize) {
    let (mut dropped, mut passed) = (0, 0);
    for (class, individual, choice) in decisions {
        let before = orders.len();
        orders.retain(|order| {
            order.verb.as_deref() != Some(class)
                || !matches!(
                    order.kind,
                    "gp_recruit" | "gp_patronize" | "gp_patronize_faith"
                )
        });
        dropped += before - orders.len();
        let (kind, verb) = match choice {
            UnwantedPerson::Hold => continue,
            UnwantedPerson::Pass => ("gp_pass", individual),
            UnwantedPerson::Claim => ("gp_recruit", class.to_string()),
        };
        let queued = orders
            .iter()
            .any(|order| order.kind == kind && order.verb.as_deref() == Some(&verb));
        if !queued {
            passed += usize::from(choice == UnwantedPerson::Pass);
            orders.push(Order {
                kind,
                subject: None,
                verb: Some(verb),
                pos: None,
            });
        }
    }
    (dropped, passed)
}

#[cfg(test)]
#[path = "space_person_is_worth_the_wait/tests.rs"]
mod tests;
