//! The native highlight list can still offer a stage immediately after a
//! band has performed there. The concert-result callback, not the request or
//! the highlight, confirms that this particular band has used the venue.
//! Preserve that fact across replans using the model's once-per-venue rule.

use super::{line_ranges_containing_rc, HostStepCtx, MirrorMode};
use crate::game::MIRRORED_SEAT;
use crate::hex::offset_to_axial;
use serde::Deserialize;
use std::ops::Bound::{Included, Unbounded};

const CONCERT_COUNTER_PREFIX: &str = "rock_concert:";

#[derive(Debug, Clone, Deserialize)]
pub(super) struct Played {
    owner: i32,
    unit: i64,
    x: i32,
    y: i32,
}

#[derive(Deserialize)]
struct ResultEvent<'a> {
    kind: &'a str,
    ctx: &'a str,
    turn: u32,
    #[serde(flatten)]
    played: Played,
}

pub(super) fn read(raw: &str, state_start: usize, board_turn: u32) -> Vec<Played> {
    let ranges = line_ranges_containing_rc(raw, "\"rock_band_concert\"");
    let end_of_prefix = ranges.partition_point(|(start, _)| *start < state_start);
    ranges[..end_of_prefix]
        .iter()
        .filter_map(|&(start, end)| serde_json::from_str::<ResultEvent>(&raw[start..end]).ok())
        .filter(|event| {
            event.kind == "rock_band_concert" && event.ctx == "agent" && event.turn <= board_turn
        })
        .map(|event| event.played)
        .collect()
}

pub(super) fn apply(ctx: &mut HostStepCtx<'_>) {
    let counters = &mut ctx.game.players[MIRRORED_SEAT].counters;
    if ctx.mode == MirrorMode::Sync {
        // Unlike a headless match, the latest native prefix is authoritative.
        // Do not carry forward a simulated performance or a stale board id.
        let old: Vec<_> = counters
            .rules()
            .range::<str, _>((Included(CONCERT_COUNTER_PREFIX), Unbounded))
            .take_while(|(key, _)| key.starts_with(CONCERT_COUNTER_PREFIX))
            .map(|(key, _)| key.clone())
            .collect();
        for key in old {
            counters.remove(&key);
        }
    }
    for played in &ctx.snapshot.band_concerts {
        if played.owner != ctx.state.seat.local_player
            || !ctx.snapshot.is_revealed((played.x, played.y))
        {
            continue;
        }
        let Some(&uid) = ctx.own_unit_ids.get(&played.unit) else {
            continue;
        };
        if ctx
            .game
            .units
            .get(&uid)
            .is_none_or(|unit| unit.owner != MIRRORED_SEAT || unit.kind != "rock_band")
        {
            continue;
        }
        let (x, y) = offset_to_axial(played.x, played.y);
        counters.insert(format!("rock_concert:{uid}:{x},{y}"), 1);
    }
}

#[cfg(test)]
mod tests;
