//! Host combat deaths keyed by player and stable unit id, read only up to the
//! selected state line so later results cannot leak backwards.

use super::{combat_line_may_match_in_log, line_ranges_containing_rc, EVENTS_READ};
use std::collections::BTreeMap;

/// A host combat result, keyed by both player and stable unit id.
#[derive(Clone, Debug, PartialEq)]
pub struct HostUnitDeath {
    pub player: usize,
    pub unit: i64,
    pub turn: u32,
    /// The other combatant's owner; absent in older or incomplete events.
    pub opponent: Option<usize>,
}

#[derive(Clone, Default)]
pub(super) struct HostDeaths(BTreeMap<(usize, i64), HostUnitDeath>);

impl HostDeaths {
    pub(super) fn observe(&mut self, line: &str) {
        // ★★★★★ MATCH THE EVENT KIND, NOT THE WORD. `"combat"` is also a key in
        // every exported unit, so the old `contains("\"combat\"")` sent every
        // state record (100-300 KB each, ~690 by turn 220) through a full
        // `serde_json::Value` build on every frame, only to read `kind` and
        // discard it. Profiled on a t220 frame of civvis-20261003T164758Z that
        // was a third of the decider's CPU. On that run's 96 MB log the old
        // filter passed 1,418 lines and this one passes exactly its 730 combat
        // events; the `kind` check below still decides.
        if !super::json_may_have_value(line, "\"kind\"", "\"combat\"") {
            return;
        }
        let Ok(event) = serde_json::from_str::<serde_json::Value>(line) else {
            return;
        };
        if event["kind"].as_str() != Some("combat") {
            return;
        }
        let Some(turn) = event["turn"].as_u64().and_then(|t| u32::try_from(t).ok()) else {
            return;
        };
        for (side, killed, other) in [
            ("attacker", "attacker_killed", "defender"),
            ("defender", "defender_killed", "attacker"),
        ] {
            let participant = &event[side];
            if event[killed].as_bool() != Some(true) || participant["type"].as_str() != Some("unit")
            {
                continue;
            }
            let (Some(player), Some(unit)) = (
                participant["player"]
                    .as_u64()
                    .and_then(|p| usize::try_from(p).ok()),
                participant["id"].as_i64().filter(|id| *id >= 0),
            ) else {
                continue;
            };
            let opponent = event[other]["player"]
                .as_u64()
                .and_then(|p| usize::try_from(p).ok())
                .filter(|other| *other != player);
            self.0.insert(
                (player, unit),
                HostUnitDeath {
                    player,
                    unit,
                    turn,
                    opponent,
                },
            );
        }
    }

    /// Called at the selected state line: later combat results cannot leak
    /// backwards into an earlier turn or an earlier frame of the same turn.
    pub(super) fn through(&self, turn: u32) -> Vec<HostUnitDeath> {
        self.0
            .values()
            .filter(|death| death.turn <= turn)
            .cloned()
            .collect()
    }
}

/// The deaths of a prefix of the kept log. A game has hundreds of blows, and
/// each board is told of all of them.
#[derive(Clone, Default)]
pub(super) struct Kept {
    deaths: HostDeaths,
    /// Every line that starts before this byte has been observed.
    pub(super) seen: usize,
}

/// The deaths known at the board of `turn` whose line starts at `board`. That
/// line counts as well.
pub(super) fn through(raw: &str, board: usize, turn: u32) -> Vec<HostUnitDeath> {
    // Not left in the log meanwhile: the readers below borrow it themselves.
    let mut kept = EVENTS_READ
        .with_borrow_mut(|slot| {
            let read = slot.as_mut().filter(|read| read.is_current_text(raw))?;
            Some(std::mem::take(&mut read.deaths))
        })
        .filter(|kept| kept.seen <= board + 1)
        .unwrap_or_default();
    let ranges = line_ranges_containing_rc(raw, "\"combat\"");
    let new = ranges.partition_point(|&(start, _)| start < kept.seen);
    for &range in ranges[new..].iter().take_while(|range| range.0 <= board) {
        if combat_line_may_match_in_log(raw, range) {
            kept.deaths.observe(&raw[range.0..range.1]);
        }
    }
    kept.seen = board + 1;
    let deaths = kept.deaths.through(turn);
    EVENTS_READ.with_borrow_mut(|slot| {
        if let Some(read) = slot.as_mut().filter(|read| read.is_current_text(raw)) {
            read.deaths = kept;
        }
    });
    deaths
}

#[cfg(test)]
mod tests;
