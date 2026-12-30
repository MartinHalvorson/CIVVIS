//! Describe refused one-hex orders on the committing board. A failed
//! step can leave an entire route out of reach. No planner sees this data.
use super::{Action, Game};
use std::collections::{BTreeMap, BTreeSet};

/// Per game, split at the first refused step for each unit in each seat plan.
/// A later step might have failed independently.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct StepRefusals {
    pub first: BTreeMap<&'static str, u64>,
    pub later: BTreeMap<&'static str, u64>,
}

impl StepRefusals {
    pub(super) fn record(
        &mut self,
        g: &Game,
        action: &Action,
        reason: &str,
        mover: Option<u32>,
        failed: &mut BTreeSet<u32>,
    ) {
        let Action::Move { unit, to } = action else {
            return;
        };
        // Keep a bounded vocabulary. Never export an error string or the
        // identity, location or owner of a unit under fog.
        let label = match reason {
            "unmatched new unit" => "unmatched_new_unit",
            "no moves left" => "no_moves",
            "not your unit" => "unit_gone_or_captured",
            "stopped by zone of control"
            | "non-combat unit cannot act after entering zone of control" => "zone_of_control",
            "resolve the captured city's fate first" => "capture_pending",
            // The host gives no further reason. Report facts about the
            // destination, without inferring what made the move illegal.
            "invalid move" => match g.units.get(unit) {
                None => "unit_gone_or_captured",
                Some(u) if u.pos == *to => "already_there",
                Some(u) if g.wdist(u.pos, *to) > 1 => "distant",
                Some(u) => {
                    let others = g.unit_ids_at(*to);
                    if others.is_empty() {
                        "adjacent_empty"
                    } else if others.iter().any(|id| g.units[id].owner != u.owner) {
                        "adjacent_other_player"
                    } else {
                        "adjacent_own_units"
                    }
                }
            },
            _ => "other",
        };
        let counts = if failed.insert(mover.unwrap_or(*unit)) {
            &mut self.first
        } else {
            &mut self.later
        };
        *counts.entry(label).or_default() += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::simultaneous::SimultaneousCensus;

    #[test]
    fn first_refusal_is_per_unit_per_plan_and_independent_of_other_orders() {
        let mut g = Game::new(2, 24, 16, 77, 20, 0);
        let seat = g.current;
        let id = g.player_unit_ids(seat)[0];
        let to = g.units[&id].pos;
        g.units.get_mut(&id).unwrap().moves_left = 0.0;
        let tired = Action::Move { unit: id, to };
        let missing = Action::Move {
            unit: u32::MAX - 1,
            to,
        };
        let other = Action::Fortify { unit: u32::MAX };
        let mut census = SimultaneousCensus::default();
        census.commit_orders(
            &mut g,
            seat,
            &mut [
                other,
                missing.clone(),
                tired.clone(),
                missing,
                tired.clone(),
            ],
            super::super::Bindings::default(),
            u32::MAX,
            &mut [],
        );
        census.commit_orders(
            &mut g,
            seat,
            &mut [tired],
            super::super::Bindings::default(),
            u32::MAX,
            &mut [],
        );
        let counts = &census.step_refusals;
        assert_eq!(counts.first["no_moves"], 2);
        assert_eq!(counts.first["unit_gone_or_captured"], 1);
        assert_eq!(counts.later["no_moves"], 1);
        assert_eq!(counts.later["unit_gone_or_captured"], 1);
        assert_eq!(census.dropped, 6);
        assert_eq!(census.dropped_by_kind["move"], 5);
        assert_eq!(
            counts
                .first
                .values()
                .chain(counts.later.values())
                .sum::<u64>(),
            5
        );
    }
}
