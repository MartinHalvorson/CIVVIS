//! The Great People we have already used, as this run's log tells it.
//!
//! The host's state export names the people on offer and the ones still on the
//! map. One that has been activated is gone from both, and so was what it left
//! behind: Einstein's +4 Science on every Research Lab, Newton's +2 on every
//! University. Nubia had used him on turn 109 of
//! civvis-t11-20261222T205532Z, and on turn 177 the model was 4 Science short
//! in each of its nine cities with a Lab, before their percentages. Of the 65
//! longest games to 2026-12-22, 23 had used somebody with a lasting bonus.
//!
//! The control mod writes a `gp` row for each activation, so the log is where
//! they are.

use super::{lines_through, HostStepCtx};
use serde::Deserialize;
use std::collections::BTreeSet;

#[derive(Deserialize)]
struct Row {
    kind: String,
    action: Option<String>,
    individual: Option<String>,
}

/// Everyone activated before the state row that starts at `state_start`, by
/// CIVVIS's own name for them. One activation is written twice, by the order
/// (`activated_by_civvis`) and by the mod's own driver (`activated`), and
/// nobody with a lasting bonus can be used a second time: a set is the count.
pub(super) fn before(raw: &str, state_start: usize) -> BTreeSet<String> {
    lines_through(raw, "\"gp\"", state_start)
        .filter_map(|line| serde_json::from_str::<Row>(line).ok())
        .filter(|row| {
            row.kind == "gp"
                && matches!(
                    row.action.as_deref(),
                    Some("activated" | "activated_by_civvis")
                )
        })
        .filter_map(|row| {
            let name = row.individual?;
            let name = name.strip_prefix("GREAT_PERSON_INDIVIDUAL_")?;
            Some(name.to_ascii_lowercase())
        })
        .collect()
}

/// Before the strategic income and the city yields are compared with the
/// host's: both corrections are what the model still misses after this.
pub(super) fn apply(ctx: &mut HostStepCtx<'_>) {
    ctx.game
        .set_used_great_people(0, &ctx.state.great_people_used);
}

#[cfg(test)]
mod tests;
