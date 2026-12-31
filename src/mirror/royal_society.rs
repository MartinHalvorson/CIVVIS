//! A Royal Society contribution is limited to one per city per turn. Rebuild
//! that fact when Civ VI asks again, as in Xanadu on turn 143 of Series 5
//! Game 10. A request alone cannot spend a Builder still on the next board.

use super::{line_ranges_containing_rc, HostStepCtx, MirrorMode};
use crate::game::MIRRORED_SEAT;
use crate::hex::offset_to_axial;
use serde::Deserialize;
use std::ops::Bound::{Included, Unbounded};

const PREFIX: &str = "royal_society_city:";

#[derive(Debug, Clone, Deserialize)]
pub(super) struct Contribution {
    turn: u32,
    unit: i64,
    x: i32,
    y: i32,
}

#[derive(Deserialize)]
struct Request<'a> {
    kind: &'a str,
    ctx: &'a str,
    run: Option<&'a str>,
    #[serde(flatten)]
    site: Contribution,
}

#[derive(Deserialize)]
struct Board<'a> {
    run: Option<&'a str>,
}

pub(super) fn read(raw: &str, start: usize, end: usize, turn: u32) -> Vec<Contribution> {
    let events = line_ranges_containing_rc(raw, "\"project_contribution_requested\"");
    let before = events.partition_point(|&(from, _)| from < start);
    let mut board = None;
    let mut spent = Vec::new();
    for &(from, to) in &events[..before] {
        let Ok(row) = serde_json::from_str::<Request>(&raw[from..to]) else {
            continue;
        };
        if row.kind != "project_contribution_requested"
            || row.ctx != "agent"
            || row.site.turn != turn
            || row.site.unit < 0
            || row.site.x < 0
            || row.site.y < 0
        {
            continue;
        }
        let selected =
            board.get_or_insert_with(|| serde_json::from_str::<Board>(&raw[start..end]).ok());
        if selected.as_ref().is_some_and(|b| b.run == row.run) {
            spent.push(row.site);
        }
    }
    spent
}

pub(super) fn apply(ctx: &mut HostStepCtx<'_>) {
    if ctx.mode == MirrorMode::Sync {
        // Replace speculative uses with the evidence for this board.
        let counters = &mut ctx.game.players[MIRRORED_SEAT].counters;
        let earlier: Vec<_> = counters
            .rules()
            .range::<str, _>((Included(PREFIX), Unbounded))
            .take_while(|(key, _)| key.starts_with(PREFIX))
            .map(|(key, _)| key.clone())
            .collect();
        for key in earlier {
            counters.remove(&key);
        }
    }
    for site in &ctx.snapshot.contributions {
        if !ctx.snapshot.is_revealed((site.x, site.y))
            || site.turn != ctx.state.turn
            || ctx.state.units.iter().any(|unit| unit.id == site.unit)
        {
            continue;
        }
        let Some(city) = ctx.state.cities.iter().find(|city| {
            city.districts
                .iter()
                .any(|d| d.complete && !d.pillaged && (d.x, d.y) == (site.x, site.y))
        }) else {
            continue;
        };
        // Host city ids are local to each civilization. Match the centre
        // of the seat's own city to the board, even if a rival shares its id.
        let Some(id) = ctx.game.city_at(offset_to_axial(city.x, city.y)) else {
            continue;
        };
        if ctx.game.cities[&id].owner == MIRRORED_SEAT {
            ctx.game.players[MIRRORED_SEAT]
                .counters
                .insert(format!("{PREFIX}{id}"), i64::from(ctx.game.turn));
        }
    }
}

#[cfg(test)]
mod tests;
