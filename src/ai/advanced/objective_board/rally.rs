//! Where a force gathers before it fights.

use super::*;
use std::cell::RefCell;
use std::collections::VecDeque;

/// How far, in land steps, a siege rally is searched for from its force.
#[allow(non_snake_case)]
#[inline(always)]
pub(super) fn SIEGE_RALLY_LAND_REACH() -> i32 { crate::ai::knobs::i(1607, 60) }
/// Land steps past the nearest reachable ring tile still on the near side.
#[allow(non_snake_case)]
#[inline(always)]
pub(super) fn SIEGE_RALLY_LAND_SLACK() -> i32 { crate::ai::knobs::i(1608, 2) }
/// `siege-rally-holds`: how much better, in tiles, a fresh siege rally must
/// score before the force abandons the one it is marching to. See
/// [`AdvancedAi::held_siege_rally`].
#[allow(non_snake_case)]
#[inline(always)]
fn SIEGE_RALLY_SWITCH_MARGIN() -> i32 { crate::ai::knobs::i(1609, 2) }

/// Reusable generation-stamped BFS buffers for [`best_siege_rally_by_land_steps`].
struct LandStepBfs {
    gen: u32,
    cand_gen: u32,
    seen_gen: Vec<u32>,
    cand_mark: Vec<u32>,
    dist: Vec<i32>,
    queue: VecDeque<(usize, i32)>,
}

impl LandStepBfs {
    const fn new() -> Self {
        Self {
            gen: 0,
            cand_gen: 0,
            seen_gen: Vec::new(),
            cand_mark: Vec::new(),
            dist: Vec::new(),
            queue: VecDeque::new(),
        }
    }
}

thread_local! {
    static LAND_STEP_BFS: RefCell<LandStepBfs> = const { RefCell::new(LandStepBfs::new()) };
}

/// Land steps from `from` to every passable land tile within `reach`,
/// ignoring units and borders. Empty when `from` is not on land.
#[cfg(test)]
pub(super) fn land_steps(g: &Game, from: Pos, reach: i32) -> BTreeMap<Pos, i32> {
    let land = |pos: Pos| {
        g.map
            .get(pos)
            .is_some_and(|tile| g.rules.is_passable(tile) && !g.rules.is_water(tile))
    };
    let mut steps = BTreeMap::new();
    if !land(from) {
        return steps;
    }
    steps.insert(from, 0);
    let mut queue = VecDeque::from([from]);
    while let Some(pos) = queue.pop_front() {
        let here = steps[&pos];
        if here >= reach {
            continue;
        }
        for next in g.nbrs(pos) {
            if !steps.contains_key(&next) && land(next) {
                steps.insert(next, here + 1);
                queue.push_back(next);
            }
        }
    }
    steps
}

/// Choose the highest-scoring land-reachable candidate within `reach` steps of
/// `from` and within `slack` steps of the nearest reachable candidate. Stops
/// expanding once `nearest + slack` is reached instead of flooding the whole
/// map out to `reach`.
fn best_siege_rally_by_land_steps(
    g: &Game,
    from: Pos,
    reach: i32,
    slack: i32,
    candidates: &[Pos],
    enemy: Option<Pos>,
) -> Option<Pos> {
    if candidates.is_empty() {
        return None;
    }
    let tiles = g.map.tiles.values().as_slice();
    let from_idx = g.map.tiles.index_of(from)?;
    let from_tile = &tiles[from_idx];
    if !g.rules.is_passable(from_tile) || g.rules.is_water(from_tile) {
        return None;
    }
    LAND_STEP_BFS.with(|cell| {
        let mut bfs = cell.borrow_mut();
        let n = tiles.len();
        if bfs.seen_gen.len() < n {
            bfs.seen_gen.resize(n, 0);
            bfs.cand_mark.resize(n, 0);
            bfs.dist.resize(n, 0);
        }
        bfs.gen = bfs.gen.wrapping_add(1);
        if bfs.gen == 0 {
            bfs.seen_gen.fill(0);
            bfs.gen = 1;
        }
        bfs.cand_gen = bfs.cand_gen.wrapping_add(1);
        if bfs.cand_gen == 0 {
            bfs.cand_mark.fill(0);
            bfs.cand_gen = 1;
        }
        let cur_gen = bfs.gen;
        let cand_gen = bfs.cand_gen;
        let mut any_cand = false;
        for &pos in candidates {
            if let Some(idx) = g.map.tiles.index_of(pos) {
                bfs.cand_mark[idx] = cand_gen;
                any_cand = true;
            }
        }
        if !any_cand {
            return None;
        }
        bfs.queue.clear();
        bfs.seen_gen[from_idx] = cur_gen;
        bfs.dist[from_idx] = 0;
        let mut nearest = i32::MAX;
        let mut limit = reach;
        if bfs.cand_mark[from_idx] == cand_gen {
            nearest = 0;
            limit = limit.min(slack);
        }
        bfs.queue.push_back((from_idx, 0));
        while let Some((idx, here)) = bfs.queue.pop_front() {
            if here >= limit {
                continue;
            }
            let next_dist = here + 1;
            for &nb_raw in g.map.neighbor_indices(idx).as_slice() {
                let nb_idx = nb_raw as usize;
                if bfs.seen_gen[nb_idx] == cur_gen {
                    continue;
                }
                let nb_tile = &tiles[nb_idx];
                if !g.rules.is_passable(nb_tile) || g.rules.is_water(nb_tile) {
                    continue;
                }
                bfs.seen_gen[nb_idx] = cur_gen;
                bfs.dist[nb_idx] = next_dist;
                if bfs.cand_mark[nb_idx] == cand_gen && next_dist < nearest {
                    nearest = next_dist;
                    limit = limit.min(nearest + slack);
                }
                if next_dist < limit {
                    bfs.queue.push_back((nb_idx, next_dist));
                }
            }
        }
        if nearest == i32::MAX {
            return None;
        }
        let near_side = nearest + slack;
        candidates
            .iter()
            .copied()
            .filter_map(|pos| {
                let idx = g.map.tiles.index_of(pos)?;
                if bfs.seen_gen[idx] == cur_gen && bfs.dist[idx] <= near_side {
                    Some((pos, bfs.dist[idx]))
                } else {
                    None
                }
            })
            .max_by_key(|&(pos, steps)| (enemy.map_or(0, |e| g.wdist(pos, e)), -steps, pos))
            .map(|(pos, _)| pos)
    })
}
impl AdvancedAi {
    /// The far side of `objective` from the enemy near it: a passable land
    /// tile two or three out, farthest from the hostile centroid, nearest
    /// the force. The force's own medoid when nothing hostile is in sight.
    /// Siege forces prefer land on their approach side before pricing safety:
    /// a refuge beyond the enemy city is not a place to muster for taking it.
    /// If terrain leaves no approach-side land, retain the available ring.
    pub(super) fn far_side(
        &self,
        g: &Game,
        pid: usize,
        objective: Pos,
        force_medoid: Pos,
        visible: &TileBits,
        approach_only: bool,
    ) -> Pos {
        let enemy = self.rally_enemy(g, pid, objective, visible);
        // A siege still needs to reach its city when no defending units are
        // visible. Mustering at the remote force center can otherwise keep
        // SiegeStage::Stage from ever gathering units near the objective.
        // Defensive rallies retain their existing no-contact fallback.
        if enemy.is_none() && !approach_only {
            return force_medoid;
        }
        let mut candidates: Vec<Pos> = Vec::with_capacity(30);
        g.map.for_each_disk(objective, 3, |pos| {
            if g.wdist(pos, objective) >= 2
                && g.map
                    .get(pos)
                    .is_some_and(|tile| g.rules.is_passable(tile) && !g.rules.is_water(tile))
            {
                candidates.push(pos);
            }
        });
        // A siege rally the force can walk to. The straight-line approach
        // side can lie across water: live King civvis-20261003T131343Z
        // (game 37) mustered 17-25 bodies for coastal Bristol at a rally on
        // its side of a bay, the army stood on the far shore for twelve turns
        // ("0 of 17-22 units staged"), and the only road rounded the bay 37
        // steps away (diagnosed by -60). Read the ring by land path from the
        // force; where no ring tile is reachable by land, keep the line.
        if approach_only {
            if let Some(pos) = best_siege_rally_by_land_steps(
                g,
                force_medoid,
                SIEGE_RALLY_LAND_REACH(),
                SIEGE_RALLY_LAND_SLACK(),
                &candidates,
                enemy,
            ) {
                return pos;
            }
        }
        let approach_distance = g.wdist(force_medoid, objective);
        let approach_available = approach_only
            && candidates
                .iter()
                .any(|pos| g.wdist(*pos, force_medoid) < approach_distance);
        candidates
            .into_iter()
            .filter(|pos| !approach_available || g.wdist(*pos, force_medoid) < approach_distance)
            .max_by_key(|pos| {
                (
                    enemy.map_or(0, |enemy| g.wdist(*pos, enemy)),
                    -g.wdist(*pos, force_medoid),
                    *pos,
                )
            })
            .unwrap_or(force_medoid)
    }

    /// The medoid of the hostile soldiers we can see around `objective`.
    fn rally_enemy(&self, g: &Game, pid: usize, objective: Pos, visible: &TileBits) -> Option<Pos> {
        let hostile: Vec<Pos> = self
            .hostiles_near(g, pid, objective, THREAT_RELIEF_RADIUS() + 2, visible)
            .map(|unit| unit.pos)
            .collect();
        medoid(g, &hostile)
    }

    /// `siege-rally-holds`: keep last turn's siege rally while it is still a
    /// land tile on the city's staging ring and the fresh `far_side` pick is
    /// not better by [`SIEGE_RALLY_SWITCH_MARGIN`] (distance from the
    /// defenders less distance from the force). The fresh pick reads two
    /// moving inputs, the defenders and a force whose membership changes
    /// every turn, so it flips across the city. Live King
    /// civvis-20261003T081800Z mustered for unwalled Helsingborg from turn 68
    /// to 150: the anchor jumped between (1, 20) and (5, 18) or (6, 16), the
    /// force was 0% ready on almost every turn, and its soldiers stood 9-12
    /// tiles out.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn held_siege_rally(
        &self,
        g: &Game,
        pid: usize,
        objective: Pos,
        force_medoid: Pos,
        visible: &TileBits,
        prior: Pos,
        fresh: Pos,
    ) -> Pos {
        let on_ring = |pos: Pos| {
            (2..=3).contains(&g.wdist(pos, objective))
                && g.map
                    .get(pos)
                    .is_some_and(|tile| g.rules.is_passable(tile) && !g.rules.is_water(tile))
        };
        if prior == fresh || !on_ring(prior) {
            return fresh;
        }
        let enemy = self.rally_enemy(g, pid, objective, visible);
        let score =
            |pos: Pos| enemy.map_or(0, |enemy| g.wdist(pos, enemy)) - g.wdist(pos, force_medoid);
        if score(fresh) >= score(prior) + SIEGE_RALLY_SWITCH_MARGIN() {
            fresh
        } else {
            prior
        }
    }
}
