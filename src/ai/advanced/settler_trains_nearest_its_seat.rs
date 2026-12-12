//! `settler-trains-nearest-its-seat`: the early city floor
//! (`early-settler-floor`) and the holdable-land claim
//! (`holdable-land-keeps-settling`) queue their Settler in the city that
//! founds soonest, not the city that trains soonest. A city's founding time is
//! its Settler's production turns plus the walk from the city to the seat its
//! own site list ranks first, priced at
//! [`SETTLER_SEAT_WALK_TURNS_PER_TILE`] turns a tile.
//!
//! ## Why (live games of 2026-12-12)
//!
//! Both claims rank their cities by production turns alone, so the best
//! producer, most often the capital, trains every Settler while the land
//! still free lies at the far frontier. The census reads the 62 games with a
//! state journal: every Settler born after turn 2 that founded a city by
//! turn 120 (349 of them), the straight-line distance from its birth tile to
//! its city, and the turns it took.
//!
//! - The cities themselves are packed: a new city stands a median 4 tiles
//!   from our nearest city (89% within 5). The walk is long because the
//!   Settler was trained far from the free land, not because the seat is
//!   spread out.
//! - A Settler founding 4 tiles from its birth city took a median 5 turns
//!   (118 Settlers); one founding 9 or more tiles away took a median 12
//!   (101 Settlers).
//! - 129 Settlers walked 7 tiles or more while a city of ours of
//!   population 2 or more stood at least 3 tiles nearer their seat when they
//!   were born, 904 tiles of walk between them. Of the far walks' Settler
//!   turns, 1,204 belong to the holdable-land claim's Settlers and 1,149 to
//!   the early floor's.
//! - civvis-t12-20261212T023923Z: Funchal's Settler walked 16 tiles from t76
//!   to t95 to a seat 4 tiles from Braga, a city of population 4.
//!   civvis-t12-20261212T044448Z: Mpinda's walked 10 tiles from t76 to t95
//!   to a seat 4 tiles from Kinchassa.
//!
//! In the losing Domination duels of the day the rival held 4 or 5 cities to
//! our 3 at turn 40 and the gap never closed.
//!
//! ## What the gene does
//!
//! Each claim keeps every gate it has: the cities it passes over, the
//! Settler's build cap and the holdable seat. Among the cities left, it
//! ranks by founding time instead of production turns, ties to the lower
//! city id as before. The early floor reads each city's first-ranked site
//! within [`SETTLER_SEAT_WALK_RADIUS`] tiles (the ranking already discounts
//! distance from that city); the holdable-land claim reads the holdable seat
//! it already finds for each city. A city with no site in reach is priced as
//! one tile past the radius. Where the Settler then walks is unchanged: the
//! Settler picks its own site from where it stands.
//!
//! Off (the default), both claims rank by production turns alone, exactly
//! as before.

use super::*;

/// Turns the claim charges for each tile from the training city to its seat.
/// The opening walk already prices a hex a turn (`opening_walk_turns` in
/// `settling.rs`); the census above read about 1.2 turns a tile, so one turn
/// a tile errs toward the faster producer.
pub(crate) const SETTLER_SEAT_WALK_TURNS_PER_TILE: f64 = 1.0;

/// How far the early floor looks for a city's seat: the holdable-land
/// claim's own site radius.
pub(crate) const SETTLER_SEAT_WALK_RADIUS: i32 = 11;

impl AdvancedAi {
    /// When a Settler trained in `turns` at `from` founds at `seat`: the
    /// production turns plus the walk, a tile at a time.
    pub(super) fn settler_seat_founding_turns(g: &Game, from: Pos, turns: f64, seat: Pos) -> f64 {
        turns + g.wdist(from, seat).max(0) as f64 * SETTLER_SEAT_WALK_TURNS_PER_TILE
    }

    /// The early floor's ranking key for a city at `from` that trains its
    /// Settler in `turns`: the founding time at the first site its own site
    /// list ranks within [`SETTLER_SEAT_WALK_RADIUS`], or one tile past the
    /// radius when it has none. `None` with the gene off, where the floor
    /// ranks by `turns` alone.
    pub(super) fn settler_founding_turns_from(
        &self,
        g: &Game,
        pid: usize,
        from: Pos,
        turns: f64,
    ) -> Option<f64> {
        if !self.settler_trains_nearest_its_seat {
            return None;
        }
        Some(
            match self
                .settle_sites(g, pid, from, SETTLER_SEAT_WALK_RADIUS)
                .first()
            {
                Some((seat, _)) => Self::settler_seat_founding_turns(g, from, turns, *seat),
                None => {
                    turns + (SETTLER_SEAT_WALK_RADIUS + 1) as f64 * SETTLER_SEAT_WALK_TURNS_PER_TILE
                }
            },
        )
    }

    /// Whether a city whose Settler founds at `key` replaces the claim's
    /// current pick `best` (its key and city): sooner wins, a tie goes to the
    /// lower city id. The claims' own rule, shared by both.
    pub(super) fn settler_founds_sooner(key: f64, cid: u32, best: Option<(f64, u32)>) -> bool {
        best.is_none_or(|(old, old_city)| {
            key + 1e-9 < old || ((key - old).abs() <= 1e-9 && cid < old_city)
        })
    }
}

#[cfg(test)]
mod tests;
