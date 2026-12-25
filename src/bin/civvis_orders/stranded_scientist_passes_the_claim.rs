//! `stranded-scientist-passes-the-claim` on the live bridge: while the Great
//! Scientist on offer is one the seat cannot use, no recruit or patronage
//! order goes for the class, and once the banked points meet the live cost a
//! `gp_pass` names that exact individual, or a `gp_recruit` claims them when
//! no rival can. The decision lives in
//! `src/ai/advanced/stranded_scientist_passes_the_claim.rs`; the control mod
//! re-checks the offer and `CanRejectPerson` before it passes.

//!
//! Version 2 (`stranded-scientist-passes-the-claim-2`) also reads the
//! Engineer class (von Braun and Korolev with the technology victory off), so
//! the bridge runs once per class with that class's host type.

use super::{Order, UnwantedPerson};

/// The classes the gene reads (mirror spelling, host class type): v1 reads
/// only Scientists, v2 adds Engineers.
pub(super) const CLASSES: [(&str, &str); 2] = [
    ("scientist", "GREAT_PERSON_CLASS_SCIENTIST"),
    ("engineer", "GREAT_PERSON_CLASS_ENGINEER"),
];

/// Apply the AI's decision for host class `class` (`individual`, what to do
/// about them) to this frame's orders. Returns
/// `(dropped, passed)`: the recruit or patronage orders removed for the
/// class, and whether a pass was added.
pub(super) fn apply(
    class: &str,
    decision: Option<(String, UnwantedPerson)>,
    orders: &mut Vec<Order>,
) -> (usize, bool) {
    let Some((individual, choice)) = decision else {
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
    let (kind, verb) = match choice {
        UnwantedPerson::Hold => return (dropped, false),
        UnwantedPerson::Pass => ("gp_pass", individual),
        UnwantedPerson::Claim => ("gp_recruit", class.to_string()),
    };
    orders.push(Order {
        kind,
        subject: None,
        verb: Some(verb),
        pos: None,
    });
    (dropped, choice == UnwantedPerson::Pass)
}

#[cfg(test)]
#[path = "stranded_scientist_passes_the_claim/tests.rs"]
mod tests;
