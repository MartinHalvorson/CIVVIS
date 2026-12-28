//! Where a civilization that opens at sea begins: `OceanStart` in the shipped
//! `Leaders_XP2`, which is Kupe's alone.
//!
//! Such a seat takes no part in the division of the land. Once everyone else
//! is placed it is given the middle of the open sea that lies farthest from
//! every other civilization (`StartPositioner.PlaceOceanStartCivs`, read in
//! the installed game's own library on 2026-12-25). City-states are not asked
//! after. On a map with too little open sea it is dealt land like the rest.

use super::*;

/// How many plots of open sea the library wants each way of the start.
const REACH: usize = 3;

/// Whether `pos` is Ocean with nothing on it, or off the map.
fn is_open(wm: &WorldMap, pos: Pos) -> bool {
    wm.get(pos)
        .is_none_or(|tile| tile.terrain == crate::name!("ocean") && tile.feature.is_none())
}

/// The middle plot of every stretch of open sea `2 * reach + 1` plots long, in
/// the order of the map's plots. A stretch runs on from the end of one row to
/// the start of the next, as the library counts it.
fn middles(wm: &WorldMap, rows: Rows, reach: usize) -> Vec<Pos> {
    let plots = rows.south_to_north(wm);
    let mut open = 0;
    let mut middles = Vec::new();
    for (at, pos) in plots.iter().enumerate() {
        open = if is_open(wm, *pos) { open + 1 } else { 0 };
        if open > 2 * reach {
            middles.push(plots[at - reach]);
        }
    }
    middles
}

/// Whether the script finds room at sea for `seats` of them: eight middles for
/// each, or one of a shorter stretch on a water map
/// (`TILES_NEEDED_FOR_WATER_START`, `GetTotalOceanStartCandidates`).
pub(super) fn has_room(wm: &WorldMap, rows: Rows, water_map: bool, seats: usize) -> bool {
    let (reach, each) = if water_map {
        (REACH - 1, 1)
    } else {
        (REACH, 8)
    };
    middles(wm, rows, reach).len() >= each * seats
}

/// A start at sea for each of `seats`, given the other civilizations' `starts`.
pub(super) fn place(
    wm: &WorldMap,
    rows: Rows,
    water_map: bool,
    starts: &[Pos],
    seats: usize,
) -> Vec<Pos> {
    let reach = if water_map { REACH - 2 } else { REACH };
    let middles = middles(wm, rows, reach);
    // Wide open all round if enough of them are, and less wide if not.
    let mut sites: Vec<Pos> = Vec::new();
    for radius in (0..=reach as i32).rev() {
        let open = |at: &Pos| {
            let mut near = wm.disk(*at, radius).into_iter();
            near.all(|plot| is_open(wm, plot))
        };
        sites.extend(middles.iter().copied().filter(open));
        if sites.len() >= seats {
            break;
        }
    }
    let mut placed: Vec<Pos> = Vec::with_capacity(seats);
    if sites.len() < seats {
        return placed;
    }
    for _ in 0..seats {
        let mut farthest: Option<(i32, Pos)> = None;
        for site in &sites {
            let others = starts.iter().chain(&placed);
            let near = others.map(|start| wm.distance(*site, *start)).min();
            let near = near.unwrap_or(i32::MAX);
            if farthest.is_none_or(|(most, _)| near > most) {
                farthest = Some((near, *site));
            }
        }
        placed.extend(farthest.map(|(_, site)| site));
    }
    placed
}
