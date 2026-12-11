//! `stranded-scientist-passes-the-claim` on the live bridge: while the Great
//! Scientist on offer is one the seat cannot use, no recruit or patronage
//! order goes for the class, and once the banked points meet the live cost a
//! `gp_pass` names that exact individual. The decision lives in
//! `src/ai/advanced/stranded_scientist_passes_the_claim.rs`; the control mod
//! re-checks the offer and `CanRejectPerson` before it passes.

//!
//! Version 2 (`stranded-scientist-passes-the-claim-2`) also reads the
//! Engineer class (von Braun and Korolev with the technology victory off), so
//! the bridge runs once per class with that class's host type.

use super::Order;

/// The classes the gene reads (mirror spelling, host class type): v1 reads
/// only Scientists, v2 adds Engineers.
pub(super) const CLASSES: [(&str, &str); 2] = [
    ("scientist", "GREAT_PERSON_CLASS_SCIENTIST"),
    ("engineer", "GREAT_PERSON_CLASS_ENGINEER"),
];

/// Apply the AI's pass decision for host class `class` (`individual`,
/// whether the claim is due) to this frame's orders. Returns
/// `(dropped, passed)`: the recruit or patronage orders removed for the
/// class, and whether a pass was added.
pub(super) fn apply(
    class: &str,
    decision: Option<(String, bool)>,
    orders: &mut Vec<Order>,
) -> (usize, bool) {
    let Some((individual, due)) = decision else {
        return (0, false);
    };
    let before = orders.len();
    orders.retain(|order| {
        !(matches!(
            order.kind,
            "gp_recruit" | "gp_patronize" | "gp_patronize_faith"
        ) && order.verb.as_deref() == Some(class))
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
