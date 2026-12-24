//! `scouts-cover-new-ground`: a Scout goes where a turn of walking uncovers
//! the most.
//!
//! ## Why
//!
//! 443 live six-player games of 2026-12-12..23, every Scout-turn to turn 150
//! against the tiles that turn uncovered: 2.5 new tiles a turn to turn 20, 1.1
//! from turn 41 to 60 and 0.8 after it; 42%, 71% and 79% of those turns
//! uncovered nothing at all, and 38 to 42% of them were spent within three
//! tiles of our own cities. The seat knew 363 of 3,400 tiles at turn 60. The
//! goal was the fog that uncovers most, with a flat price a step: civvis-t12-
//! 20261216T043433Z's Scout, two tiles from fog worth 9, walked sixteen tiles
//! back across its own country for fog worth 15.
//!
//! ## What it does
//!
//! For a land recon unit on land, the goal is the fog tile beside charted
//! ground it can walk to with the best rate: what the tile would uncover
//! (four points a tile, plus the charted-terrain prior and
//! [`OUTWARD_POINTS`] a tile from home) over the turns of the walk plus one.
//! The goal it holds stands until another is worth [`BETTER_BY`] times as
//! much. A unit with no such fog keeps the ordinary search.
use super::*;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// What a tile of distance from home adds to a goal, a tile uncovered being 4.
const OUTWARD_POINTS: f64 = 1.0;
/// How much better a new goal must be before the held one is dropped.
const BETTER_BY: f64 = 1.3;
/// The longest walk considered, in turns.
const LONGEST_WALK: f64 = 14.0;

impl BasicAi {
    /// EXPERIMENT ONLY: a number from the environment for the measured seat.
    pub(super) fn scout_trial(g: &Game, pid: usize, name: &str, shipped: f64) -> f64 {
        if !g.is_handicap_exempt(pid) && g.host_observed.is_empty() {
            return shipped;
        }
        std::env::var(name)
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(shipped)
    }

    /// See the module. `barred` says whether a fog tile may not be a goal:
    /// written off, under threat, or beside another explorer's goal.
    pub(super) fn new_ground_goal(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        home: Option<Pos>,
        barred: &dyn Fn(Pos) -> bool,
    ) -> Option<Pos> {
        if self.minor || self.barb || Self::scout_trial(g, pid, "CIVVIS_NEW_GROUND", 0.0) <= 0.0 {
            return None;
        }
        let unit = g.units.get(&uid)?;
        let spec = &g.rules.units[unit.kind];
        if spec.promotion_class != "recon" || spec.domain.as_deref() == Some("sea") {
            return None;
        }
        let outward = Self::scout_trial(g, pid, "CIVVIS_OUTWARD", OUTWARD_POINTS);
        let class = g.unit_traversal(uid)?;
        let tables = g.movement_tables();
        let tiles = g.map.tiles.values().as_slice();
        let start = g.map.tiles.index_of(unit.pos)?;
        if tables.is_unknown(&tiles[start]) || tables.is_water(&tiles[start]) {
            return None;
        }
        let explored = &g.players[pid].explored;
        let open = |pos: Pos, tile: &crate::world::Tile| {
            let ours_to_cross =
                |held: usize| held == pid || g.is_at_war(pid, held) || g.has_open_borders(pid, held);
            !g.closed_borders.contains(&pos)
                && g.city_at(pos)
                    .is_none_or(|cid| g.cities.get(&cid).is_some_and(|city| city.owner == pid))
                && tile
                    .owner_city
                    .and_then(|cid| g.cities.get(&cid))
                    .is_none_or(|city| ours_to_cross(city.owner))
        };
        let pace = g.unit_max_moves(uid).max(1.0);
        let sight = g.unit_sight(uid);
        let prior = super::scout_inference::RivalFrontierContext::new(g, pid, uid, home, None);
        let held = self.explore_goal.borrow().get(&uid).map(|(goal, _)| *goal);
        let mut walk = vec![f64::INFINITY; tiles.len()];
        let mut queue = BinaryHeap::new();
        walk[start] = 0.0;
        queue.push((Reverse(0u32), start));
        let mut best: Option<(f64, Pos)> = None;
        let mut kept = None;
        while let Some((Reverse(at), index)) = queue.pop() {
            let spent = f64::from(at) / 100.0;
            if spent > walk[index] + 1e-6 {
                continue;
            }
            let here = tiles[index].pos;
            if index != start && !explored.contains(&here) {
                // Fog beside charted ground: a goal, and the end of this walk.
                if barred(here) {
                    continue;
                }
                let uncovers = Self::frontier_reveal_value_with_sight(g, pid, sight, here);
                let points = f64::from(uncovers as i32 * 4 + prior.prior(g, pid, here))
                    + outward * home.map_or(0.0, |home| f64::from(g.wdist(home, here)));
                let rate = points.max(1.0) / (spent / pace + 1.0);
                if held == Some(here) {
                    kept = Some(rate);
                }
                if best.is_none_or(|(most, pos)| (rate, here) > (most, pos)) {
                    best = Some((rate, here));
                }
                continue;
            }
            for &next in g.map.neighbor_indices(index).as_slice() {
                let next = next as usize;
                let tile = &tiles[next];
                if !g.class_can_enter_index(tables, class, next, tile)
                    || (explored.contains(&tile.pos)
                        && (tables.is_unknown(tile) || tables.is_water(tile)))
                    || !open(tile.pos, tile)
                {
                    continue;
                }
                let step = if explored.contains(&tile.pos) {
                    g.step_cost_for(uid, here, tile.pos).clamp(1.0, pace)
                } else {
                    1.0
                };
                let total = spent + step;
                if total + 1e-6 < walk[next] && total <= LONGEST_WALK * pace {
                    walk[next] = total;
                    queue.push((Reverse((total * 100.0).round() as u32), next));
                }
            }
        }
        let (rate, goal) = best?;
        match (held, kept) {
            (Some(held), Some(kept)) if rate < kept * BETTER_BY => Some(held),
            _ => Some(goal),
        }
    }
}
