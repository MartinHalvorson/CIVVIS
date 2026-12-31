//! Exceptional routing around temporarily unavailable tiles.
use super::Game;
use crate::world::Ruler;
use crate::Pos;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, VecDeque};

impl Game {
    /// Shortest tile route excluding a known unavailable tile. Like ordinary
    /// routing, the first edge checks current occupancy and later edges check
    /// terrain, cliffs, territory access and city entry. Do not populate the
    /// ordinary route cache: its key does not include the temporary exclusion.
    pub(crate) fn route_step_avoiding(&self, uid: u32, target: Pos, avoid: Pos) -> Option<Pos> {
        self.route_step_avoiding_tiles(uid, target, &BTreeSet::from([avoid]))
    }

    /// Route around a formation's occupied or reserved tiles without changing
    /// the ordinary route cache or relaxing the engine's entry rules.
    pub(crate) fn route_step_avoiding_tiles(
        &self,
        uid: u32,
        target: Pos,
        avoid: &BTreeSet<Pos>,
    ) -> Option<Pos> {
        let unit = self.units.get(&uid)?;
        let start = unit.pos;
        if start == target || avoid.contains(&target) || self.formation_movement_locked_by_zoc(uid)
        {
            return None;
        }
        let access = self.unit_territory_access(unit);
        if !self.can_path_through_neighbor(uid, target, &access) {
            return None;
        }
        let _memo = self.query_memo();
        let mut seen = avoid.clone();
        seen.insert(start);
        let mut queue = VecDeque::from([(start, start)]);
        while let Some((current, first)) = queue.pop_front() {
            for next in self.nbrs(current) {
                if seen.contains(&next) {
                    continue;
                }
                let allowed = if current == start {
                    self.can_enter_neighbor(uid, current, next)
                } else {
                    self.can_path_through_neighbor(uid, next, &access)
                        && self.unit_can_cross_cliff(uid, current, next)
                };
                if !allowed {
                    continue;
                }
                seen.insert(next);
                let first = if current == start { next } else { first };
                if next == target {
                    return Some(first);
                }
                queue.push_back((next, first));
            }
        }
        None
    }

    /// The first step and length of the shortest route over dry land to a
    /// tile within `range` of `target`, no longer than `max_len` steps. The
    /// ordinary router prices every step at 1, so a land unit that can embark
    /// crosses any bay that is shorter in tiles; in the host an embark spends
    /// the turn, an embarked unit is slow and defenceless, and moves out of
    /// the water are often refused. Like ordinary routing, the first edge
    /// checks current occupancy and later edges check terrain, territory
    /// access and city entry. No route cache is written.
    pub(crate) fn route_step_dry(
        &self,
        uid: u32,
        target: Pos,
        range: i32,
        max_len: usize,
    ) -> Option<(Pos, usize)> {
        let unit = self.units.get(&uid)?;
        let start = unit.pos;
        if self.wdist(start, target) <= range || self.formation_movement_locked_by_zoc(uid) {
            return None;
        }
        // An army on an island asks for a city overseas unit by unit, and each search went
        // over the whole island: seven in ten of the tiles these searches looked at.
        if !self.landmass_reaches(start, target, range) {
            debug_assert_eq!(self.search_dry(uid, start, target, range, max_len), None);
            return None;
        }
        self.search_dry(uid, start, target, range, max_len)
    }

    /// The steps of the road that the ordinary router last found for `uid` to `target`, if
    /// [`Self::route_step_dry`] could walk that road too.
    pub(crate) fn dry_steps_of_last_road(
        &self,
        uid: u32,
        target: Pos,
        range: i32,
    ) -> Option<usize> {
        let unit = self.units.get(&uid)?;
        let routing = self.routing.borrow();
        let kept = (routing.paths.iter())
            .find(|road| (road.unit, road.target, road.range) == (uid, target, range))?;
        let at = kept.path.iter().position(|tile| *tile == unit.pos)?;
        let road = kept.path[at..].to_vec();
        drop(routing);
        let access = self.unit_territory_access(unit);
        let _memo = self.query_memo();
        let walks = |step: &[Pos]| {
            let (from, next) = (step[0], step[1]);
            self.nbrs(from).contains(&next)
                && (self.map.get(next)).is_some_and(|tile| !self.rules.is_water(tile))
                && if from == unit.pos {
                    self.can_enter_neighbor(uid, from, next)
                } else {
                    self.can_path_through_neighbor(uid, next, &access)
                }
        };
        road.windows(2).all(walks).then(|| road.len() - 1)
    }

    /// The search of [`Self::route_step_dry`].
    fn search_dry(
        &self,
        uid: u32,
        start: Pos,
        target: Pos,
        range: i32,
        max_len: usize,
    ) -> Option<(Pos, usize)> {
        let access = self.unit_territory_access(self.units.get(&uid)?);
        let _memo = self.query_memo();
        // Only ever asked and added to, never walked, so a hashed set visits
        // the same tiles in the same order. As a `BTreeSet` its descents were
        // most of this search's own time (a siege train's dry march asks it
        // for every gun every step).
        let mut seen = crate::fast_map::FastSet::default();
        seen.insert(start);
        let mut queue = VecDeque::from([(start, start, 0usize)]);
        while let Some((current, first, steps)) = queue.pop_front() {
            if steps >= max_len {
                continue;
            }
            for next in self.nbrs(current) {
                if seen.contains(&next)
                    || self
                        .map
                        .get(next)
                        .is_none_or(|tile| self.rules.is_water(tile))
                {
                    continue;
                }
                let allowed = if current == start {
                    self.can_enter_neighbor(uid, current, next)
                } else {
                    self.can_path_through_neighbor(uid, next, &access)
                };
                if !allowed {
                    continue;
                }
                seen.insert(next);
                let first = if current == start { next } else { first };
                if self.wdist(next, target) <= range {
                    return Some((first, steps + 1));
                }
                queue.push_back((next, first, steps + 1));
            }
        }
        None
    }

    /// The steps over dry land from each tile to a tile within `range` of
    /// `target`, as `uid` would walk them, at most `max_len` steps out: a
    /// breadth-first flood back from the dry tiles within `range`. Terrain,
    /// territory access and city entry are read as [`Self::route_step_dry`]
    /// reads them past its first edge; occupancy is not read at all, the
    /// field being a road map rather than this turn's route. A tile with no
    /// dry road is absent. No route cache is written.
    /// Whether `uid` may plan a road through `pos`: its terrain and domain
    /// (water for an embarking land unit), its owner's territory access, and
    /// no city but its owner's. Occupancy is not read. One territory reading
    /// serves every tile asked.
    pub(crate) fn road_plan_passable(&self, uid: u32) -> impl Fn(Pos) -> bool + '_ {
        let access = self
            .units
            .get(&uid)
            .map(|unit| self.unit_territory_access(unit));
        move |pos| {
            access
                .as_ref()
                .is_some_and(|access| self.can_path_through_neighbor(uid, pos, access))
        }
    }

    pub(crate) fn dry_road_steps(
        &self,
        uid: u32,
        target: Pos,
        range: i32,
        max_len: usize,
    ) -> BTreeMap<Pos, usize> {
        let mut steps = BTreeMap::new();
        let Some(unit) = self.units.get(&uid) else {
            return steps;
        };
        let access = self.unit_territory_access(unit);
        let owner = unit.owner;
        let class = self.traversal_class(uid);
        let zones_arc = self.routing_zones(class);
        let zones = zones_arc.as_slice();
        let tables = super::movement::movement_tables(&self.rules);
        let grid = &self.map.tiles;
        let map_tiles = grid.values().as_slice();
        let tile_count = map_tiles.len();
        let city_slots = self.city_by_pos.slots().as_slice();
        let adj = self.map.cached_neighbor_indices();
        let any_denied = access.iter().any(|&ok| !ok);

        let walkable_idx = |idx: usize| -> bool {
            let tile = &map_tiles[idx];
            if tables.is_water(tile) || zones[idx] == 0 {
                return false;
            }
            if any_denied {
                if let Some(cid) = tile.owner_city {
                    if self
                        .cities
                        .owner_of(cid)
                        .is_some_and(|c_owner| !access[c_owner])
                    {
                        return false;
                    }
                }
            }
            let slot = city_slots.get(idx);
            if super::pos_map::CityIndex::names_a_city(slot) {
                let cid = *slot.unwrap();
                self.cities.owner_of(cid) == Some(owner)
            } else {
                true
            }
        };

        struct DryRoadScratch {
            gen: u32,
            seen_gen: Vec<u32>,
            queue: VecDeque<(usize, usize)>,
        }
        thread_local! {
            static DRY_ROAD_SCRATCH: std::cell::RefCell<DryRoadScratch> = const {
                std::cell::RefCell::new(DryRoadScratch {
                    gen: 0,
                    seen_gen: Vec::new(),
                    queue: VecDeque::new(),
                })
            };
        }

        DRY_ROAD_SCRATCH.with(|cell| {
            let mut scratch = cell.borrow_mut();
            if scratch.seen_gen.len() < tile_count {
                scratch.seen_gen.resize(tile_count, 0);
            }
            scratch.gen = scratch.gen.wrapping_add(1);
            if scratch.gen == 0 {
                scratch.seen_gen.fill(0);
                scratch.gen = 1;
            }
            let cur_gen = scratch.gen;
            scratch.queue.clear();
            let DryRoadScratch {
                seen_gen, queue, ..
            } = &mut *scratch;

            for pos in self.wdisk(target, range) {
                let Some(idx) = grid.index_of(pos) else {
                    continue;
                };
                if seen_gen[idx] != cur_gen && walkable_idx(idx) {
                    seen_gen[idx] = cur_gen;
                    steps.insert(pos, 0);
                    if max_len > 0 {
                        queue.push_back((idx, 0));
                    }
                }
            }
            while let Some((cur_idx, at)) = queue.pop_front() {
                let next_at = at + 1;
                let fallback_nbrs;
                let nbrs = match adj {
                    Some(table) => table[cur_idx].as_slice(),
                    None => {
                        fallback_nbrs = self.map.neighbor_indices(cur_idx);
                        fallback_nbrs.as_slice()
                    }
                };
                for &ni_u32 in nbrs {
                    let ni = ni_u32 as usize;
                    if seen_gen[ni] == cur_gen || !walkable_idx(ni) {
                        continue;
                    }
                    seen_gen[ni] = cur_gen;
                    steps.insert(map_tiles[ni].pos, next_at);
                    if next_at < max_len {
                        queue.push_back((ni, next_at));
                    }
                }
            }
        });
        steps
    }
}

impl Game {
    /// Predicate counterpart of the set-based exceptional router. The blocked
    /// predicate is stable throughout this search; no ordinary route is cached.
    pub(crate) fn route_step_avoiding_when(
        &self,
        uid: u32,
        target: Pos,
        blocked: impl Fn(Pos) -> bool,
    ) -> Option<Pos> {
        let unit = self.units.get(&uid)?;
        let start = unit.pos;
        if start == target || blocked(target) || self.formation_movement_locked_by_zoc(uid) {
            return None;
        }
        let access = self.unit_territory_access(unit);
        if !self.can_path_through_neighbor(uid, target, &access) {
            return None;
        }
        let _memo = self.query_memo();
        let grid = &self.map.tiles;
        let map_tiles = grid.values().as_slice();
        let tile_count = map_tiles.len();
        let adj = self.map.cached_neighbor_indices();
        struct AvoidScratch {
            gen: u32,
            seen_gen: Vec<u32>,
        }
        thread_local! {
            static ROUTE_AVOID_SCRATCH: std::cell::RefCell<AvoidScratch> = const {
                std::cell::RefCell::new(AvoidScratch {
                    gen: 0,
                    seen_gen: Vec::new(),
                })
            };
        }
        // Take scratch out of TLS so `blocked` can safely re-enter pathfinding if needed.
        let mut scratch = ROUTE_AVOID_SCRATCH.with(|cell| {
            std::mem::replace(
                &mut *cell.borrow_mut(),
                AvoidScratch {
                    gen: 0,
                    seen_gen: Vec::new(),
                },
            )
        });
        if scratch.seen_gen.len() < tile_count {
            scratch.seen_gen.resize(tile_count, 0);
        }
        scratch.gen = scratch.gen.wrapping_add(1);
        if scratch.gen == 0 {
            scratch.seen_gen.fill(0);
            scratch.gen = 1;
        }
        let cur_gen = scratch.gen;
        let mut unindexed_seen = BTreeSet::new();
        let start_idx = grid.index_of(start);
        if let Some(index) = start_idx {
            scratch.seen_gen[index] = cur_gen;
        } else {
            unindexed_seen.insert(start);
        }
        let mut queue = VecDeque::from([(start, start_idx, start)]);
        let mut result = None;
        'bfs: while let Some((current, current_idx, first)) = queue.pop_front() {
            if let Some(ci) = current_idx {
                let fallback_nbrs;
                let nbrs = match adj {
                    Some(table) => table[ci].as_slice(),
                    None => {
                        fallback_nbrs = self.map.neighbor_indices(ci);
                        fallback_nbrs.as_slice()
                    }
                };
                for &ni_u32 in nbrs {
                    let index = ni_u32 as usize;
                    if scratch.seen_gen[index] == cur_gen {
                        continue;
                    }
                    let next = map_tiles[index].pos;
                    if blocked(next) {
                        continue;
                    }
                    let allowed = if current == start {
                        self.can_enter_neighbor(uid, current, next)
                    } else {
                        self.can_path_through_neighbor(uid, next, &access)
                            && self.unit_can_cross_cliff(uid, current, next)
                    };
                    if !allowed {
                        continue;
                    }
                    scratch.seen_gen[index] = cur_gen;
                    let first = if current == start { next } else { first };
                    if next == target {
                        result = Some(first);
                        break 'bfs;
                    }
                    queue.push_back((next, Some(index), first));
                }
            } else {
                for next in self.nbrs(current) {
                    let index = grid.index_of(next);
                    let visited = index.map_or_else(
                        || unindexed_seen.contains(&next),
                        |index| scratch.seen_gen[index] == cur_gen,
                    );
                    if visited || blocked(next) {
                        continue;
                    }
                    let allowed = if current == start {
                        self.can_enter_neighbor(uid, current, next)
                    } else {
                        self.can_path_through_neighbor(uid, next, &access)
                            && self.unit_can_cross_cliff(uid, current, next)
                    };
                    if !allowed {
                        continue;
                    }
                    if let Some(index) = index {
                        scratch.seen_gen[index] = cur_gen;
                    } else {
                        unindexed_seen.insert(next);
                    }
                    let first = if current == start { next } else { first };
                    if next == target {
                        result = Some(first);
                        break 'bfs;
                    }
                    queue.push_back((next, index, first));
                }
            }
        }
        ROUTE_AVOID_SCRATCH.with(|cell| {
            let mut slot = cell.borrow_mut();
            if scratch.seen_gen.capacity() >= slot.seen_gen.capacity() {
                *slot = scratch;
            }
        });
        result
    }
}

/// How many tiles a [`RouteReach`] looks at from its unit before it looks from a target too.
const NEAR_TILES: usize = 16;
/// How many tiles it then looks at from there.
const POCKET_TILES: usize = 48;

/// One unit's answers to many [`Game::route_step_avoiding_when`] (or
/// [`Game::route_step_avoiding_tiles`]) reachability questions, from one
/// search grown only as far as each question needs.
///
/// It grows from the tile nearest to the target of the question. Whether a tile
/// can be reached does not depend on the order in which the others are looked at,
/// and on open ground this looks at a strip of them, where rings around the unit
/// take in all that is as near to it as the target.
///
/// The questions must share a blocked predicate everywhere except, possibly,
/// at each question's own target: the siege train asks "can this gun reach
/// this firing post" for every candidate post around a city, and its avoided
/// tiles are the city's ring plus every occupied tile, less the one goal ring
/// tile it is asking about. Asked one by one, every post that cannot be reached
/// re-floods the unit's whole region.
///
/// The answer is exact. Before the per-target search discovers its target it
/// explores exactly the tiles this search explores with the target blocked,
/// because the two predicates agree everywhere else; and it discovers the
/// target from the first explored tile beside it with a legal edge in. From
/// the start that edge is `can_enter_neighbor`; from any other tile it is
/// `can_path_through_neighbor(uid, target, ..)`, which the per-target search
/// requires of its target before it begins and which does not depend on the
/// tile the edge leaves, with no cliff between the two. So the target is
/// reached exactly when the start can enter it, or when any other tile beside
/// it that no cliff parts from it is explored at all.
pub(crate) struct RouteReach {
    uid: u32,
    start: Pos,
    locked: bool,
    class: Option<super::TraversalClass>,
    access: std::sync::Arc<Vec<bool>>,
    seen: Vec<bool>,
    unindexed_seen: BTreeSet<Pos>,
    /// The seen tiles whose neighbours have not been looked at.
    edge: Vec<Pos>,
    /// How many tiles have left `edge`.
    searched: usize,
}

impl Game {
    /// A [`RouteReach`] for `uid`, or `None` when the unit is gone (the
    /// per-target routers answer `None` then too).
    pub(crate) fn route_reach(&self, uid: u32) -> Option<RouteReach> {
        let unit = self.units.get(&uid)?;
        let start = unit.pos;
        let mut seen = vec![false; self.map.tiles.len()];
        let mut unindexed_seen = BTreeSet::new();
        if let Some(index) = self.map.tiles.index_of(start) {
            seen[index] = true;
        } else {
            unindexed_seen.insert(start);
        }
        Some(RouteReach {
            uid,
            start,
            locked: self.formation_movement_locked_by_zoc(uid),
            class: self.unit_traversal(uid),
            access: self.unit_territory_access(unit),
            seen,
            unindexed_seen,
            edge: vec![start],
            searched: 0,
        })
    }
}

impl RouteReach {
    fn explored(&self, g: &Game, pos: Pos) -> bool {
        g.map.tiles.index_of(pos).map_or_else(
            || self.unindexed_seen.contains(&pos),
            |index| self.seen[index],
        )
    }

    /// `can_path_through_neighbor`, with the unit's class read once.
    fn may_pass(&self, g: &Game, pos: Pos) -> bool {
        self.class
            .is_some_and(|class| g.class_can_enter(class, pos))
            && g.can_path_through_known_traversable(self.uid, pos, &self.access)
    }

    /// Whether the per-target router would find a route to `target`.
    /// `target_blocked` is what its predicate says of `target` itself;
    /// `blocked` is the shared predicate, consulted for every other tile and
    /// never for `target`. Every call on one `RouteReach` must pass the same
    /// `blocked` and the same unchanged `g`.
    pub(crate) fn reaches(
        &mut self,
        g: &Game,
        target: Pos,
        target_blocked: bool,
        blocked: impl Fn(Pos) -> bool,
    ) -> bool {
        if self.start == target || target_blocked || self.locked {
            return false;
        }
        if !self.may_pass(g, target) {
            return false;
        }
        let beside: Vec<Pos> = g
            .nbrs(target)
            .into_iter()
            .filter(|pos| *pos != self.start && g.unit_can_cross_cliff(self.uid, *pos, target))
            .collect();
        if g.nbrs(self.start).into_iter().any(|pos| pos == target)
            && g.can_enter_neighbor(self.uid, self.start, target)
        {
            return true;
        }
        if beside.iter().any(|pos| self.explored(g, *pos)) {
            return true;
        }
        let _memo = g.query_memo();
        let away = g.map.ruler(target);
        let edge = std::mem::take(&mut self.edge);
        let mut edge: BinaryHeap<_> = edge
            .into_iter()
            .map(|pos| Reverse((away.to(pos), pos)))
            .collect();
        let open = self.grow_to(g, &away, &beside, &blocked, &mut edge);
        self.edge = edge.into_iter().map(|Reverse((_, pos))| pos).collect();
        open
    }

    /// Grows the search from `edge`, its tiles by their distance to the target, until it
    /// has seen a tile `beside` the target. Whether it has.
    fn grow_to(
        &mut self,
        g: &Game,
        away: &Ruler,
        beside: &[Pos],
        blocked: &impl Fn(Pos) -> bool,
        edge: &mut BinaryHeap<Reverse<(i32, Pos)>>,
    ) -> bool {
        let mut from_there = false;
        while let Some(nearest) = edge.pop() {
            if self.searched >= NEAR_TILES && !from_there {
                from_there = true;
                if let Some(open) = self.seen_from_the_target(g, beside, blocked) {
                    edge.push(nearest);
                    return open;
                }
            }
            let Reverse((_, current)) = nearest;
            self.searched += 1;
            let mut found = false;
            // `target` is searched by the shared predicate like any tile. If
            // the search can enter it, a tile beside it was explored first.
            // If it cannot, the per-target search stops on discovering it
            // and never explores past it either.
            for next in g.nbrs(current) {
                let index = g.map.tiles.index_of(next);
                let visited = index.map_or_else(
                    || self.unindexed_seen.contains(&next),
                    |index| self.seen[index],
                );
                if visited || blocked(next) {
                    continue;
                }
                let allowed = if current == self.start {
                    g.can_enter_neighbor(self.uid, current, next)
                } else {
                    self.may_pass(g, next) && g.unit_can_cross_cliff(self.uid, current, next)
                };
                if !allowed {
                    continue;
                }
                if let Some(index) = index {
                    self.seen[index] = true;
                } else {
                    self.unindexed_seen.insert(next);
                }
                found |= beside.contains(&next);
                edge.push(Reverse((away.to(next), next)));
            }
            if found {
                return true;
            }
        }
        false
    }

    /// The same question asked from the other end: back from the tiles `beside` the target,
    /// over every tile a route could come in by. A target shut in by units, borders or water
    /// has few, and the search from the unit goes over its whole region to find that out.
    /// `None` when there are more than [`POCKET_TILES`].
    fn seen_from_the_target(
        &self,
        g: &Game,
        beside: &[Pos],
        blocked: &impl Fn(Pos) -> bool,
    ) -> Option<bool> {
        let first_steps = g.nbrs(self.start);
        // Whether a route comes to this tile, if that is known without looking further.
        let arrives = |pos: Pos| {
            self.explored(g, pos)
                // The first step has a rule of its own.
                || (first_steps.into_iter().any(|step| step == pos)
                    && g.can_enter_neighbor(self.uid, self.start, pos))
        };
        let mut pocket: Vec<Pos> = Vec::with_capacity(POCKET_TILES);
        let mut looked_from = 0;
        let mut before: Vec<Pos> = beside.to_vec();
        loop {
            for pos in before {
                if pocket.contains(&pos) || blocked(pos) {
                    continue;
                }
                if arrives(pos) {
                    return Some(true);
                }
                if self.may_pass(g, pos) {
                    if pocket.len() == POCKET_TILES {
                        return None;
                    }
                    pocket.push(pos);
                }
            }
            let Some(&tile) = pocket.get(looked_from) else {
                return Some(false);
            };
            looked_from += 1;
            before = g
                .nbrs(tile)
                .into_iter()
                .filter(|pos| *pos != self.start && g.unit_can_cross_cliff(self.uid, *pos, tile))
                .collect();
        }
    }
}

#[cfg(test)]
mod native_dense_visit_tests;
#[cfg(test)]
mod route_reach_tests;

#[cfg(test)]
mod dry_tests;
