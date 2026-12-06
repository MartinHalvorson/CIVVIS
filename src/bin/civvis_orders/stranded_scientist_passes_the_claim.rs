//! `stranded-scientist-passes-the-claim` on the live bridge: while the Great
//! Scientist on offer is one the seat cannot use, no recruit or patronage
//! order goes for the class, and once the banked points meet the live cost a
//! `gp_pass` names that exact individual. The decision lives in
//! `src/ai/advanced/stranded_scientist_passes_the_claim.rs`; the control mod
//! re-checks the offer and `CanRejectPerson` before it passes.

use super::Order;

const SCIENTIST: &str = "GREAT_PERSON_CLASS_SCIENTIST";

/// Apply the AI's pass decision (`individual`, whether the claim is due) to
/// this frame's orders. Returns `(dropped, passed)`: the recruit or
/// patronage orders removed for the class, and whether a pass was added.
pub(super) fn apply(decision: Option<(String, bool)>, orders: &mut Vec<Order>) -> (usize, bool) {
    let Some((individual, due)) = decision else {
        return (0, false);
    };
    let before = orders.len();
    orders.retain(|order| {
        !(matches!(
            order.kind,
            "gp_recruit" | "gp_patronize" | "gp_patronize_faith"
        ) && order.verb.as_deref() == Some(SCIENTIST))
    });
    let dropped = before - orders.len();
    if due {
        orders.push(Order {
            kind: "gp_pass",
            subject: None,
            verb: Some(individual),
            pos: None,
        });
    }
    (dropped, due)
}

#[cfg(test)]
#[path = "stranded_scientist_passes_the_claim/tests.rs"]
mod tests;
