//! A single Civ VI turn can ask the planner for several fresh boards. The
//! control agent confirms DELETE with the same event for a retired Great
//! Person and a disbanded soldier. Count only the latter, once per host id.
use super::{line_ranges_containing_rc, resolved_civvis_unit_name, HostStepCtx};
use crate::game::{Game, MIRRORED_SEAT};
use serde::Deserialize;
use std::collections::BTreeMap;

const COUNT: &str = "host_military_disbands";
const TURN: &str = "host_military_disband_turn";

#[derive(Debug, Clone, Default)]
pub(super) struct Retirements {
    turn: u32,
    kinds: Vec<String>,
}

#[derive(Deserialize)]
struct Order<'a> {
    kind: &'a str,
    ctx: &'a str,
    run: Option<&'a str>,
    turn: u32,
    action: &'a str,
    unit: i64,
    kind_name: &'a str,
}

#[derive(Deserialize)]
struct Board<'a> {
    run: Option<&'a str>,
}

pub(super) fn read(raw: &str, start: usize, end: usize, turn: u32) -> Retirements {
    let mut units = BTreeMap::new();
    let mut board = None;
    // Both logs retain the complete gp event. Ask the embedded index for
    // that event kind, then distinguish DELETE from ordinary activations.
    let events = line_ranges_containing_rc(raw, "\"gp\"");
    let prior = events.partition_point(|&(at, _)| at < start);
    for &(from, to) in &events[..prior] {
        let line = &raw[from..to];
        if !line.contains("\"retired_by_civvis\"") {
            continue;
        }
        let Ok(order) = serde_json::from_str::<Order>(line) else {
            continue;
        };
        if order.turn != turn
            || order.ctx != "agent"
            || order.kind != "gp"
            || order.action != "retired_by_civvis"
            || order.unit < 0
        {
            continue;
        }
        // Read the run name only when an earlier order on this turn needs it.
        let current =
            board.get_or_insert_with(|| serde_json::from_str::<Board>(&raw[start..end]).ok());
        if current.as_ref().is_some_and(|row| row.run == order.run) {
            units.insert(order.unit, order.kind_name.to_owned());
        }
    }
    Retirements {
        turn,
        kinds: units.into_values().collect(),
    }
}

pub(super) fn apply(ctx: &mut HostStepCtx<'_>) {
    let seen = &ctx.snapshot.retirements;
    let rules = &ctx.game.rules;
    let counters = &mut ctx.game.players[MIRRORED_SEAT].counters;
    if counters.remove(COUNT).is_some() {
        counters.remove(TURN);
    }
    if seen.turn != ctx.state.turn {
        return;
    }
    let count = seen
        .kinds
        .iter()
        .filter_map(|kind| resolved_civvis_unit_name(rules, kind))
        .filter(|name| {
            rules
                .units
                .get(name.as_str())
                .is_some_and(|unit| unit.class == "military")
        })
        .count();
    if count > 0 {
        counters.insert(COUNT.into(), count as i64);
        counters.insert(TURN.into(), i64::from(ctx.game.turn));
    }
}

pub(crate) fn military_disbands_this_turn(g: &Game, pid: usize) -> usize {
    let counters = &g.players[pid].counters;
    if pid != MIRRORED_SEAT || counters.get(TURN).copied() != Some(i64::from(g.turn)) {
        return 0;
    }
    counters.get(COUNT).copied().unwrap_or(0).max(0) as usize
}

#[cfg(test)]
mod tests;
