//! Pathfinding: routes for units across the map.
//!
//! `path_to` and `paths_to`, `route_step` and its cache, the first step
//! and steps toward any of several goals, route distance and access keys,
//! movement relaxation (`relax_movement`, `relax_movement_into`), the
//! traversal checks, the movement-shortfall step, and invalidating cached
//! paths. Routing around temporarily unavailable tiles is in
//! `game/route_avoidance.rs`.
//!
//! Reach and flow fields: where a unit can get to this turn
//! (`reachable`, `reach_steps`, `step_cost_for`), how close it can
//! approach a target and who can arrive (`approach_reach`,
//! `approach_arrivals`, `pass_through_destination`), the threat reach an
//! enemy projects (`threat_reach`), routing zones and their cache stamp,
//! and the reverse flow fields that answer "how far is every tile from any
//! of these goals" (`reverse_goal_distance`, `build_reverse_flow_field`,
//! `march_reach_toward_any`, `flow`, `flow_past`). These moved verbatim out
//! of the main `impl Game` block in `game.rs` later the same day; the
//! rules a step obeys are in `game/movement.rs`.
//!
//! Moved verbatim out of the main `impl Game` block in `game.rs`
//! (2026-11-05). Methods the rest of `game` calls are `pub(super)`; public
//! methods stay public; the code is otherwise unchanged.

use super::*;
use crate::shared_sort::SharedSort;

/// Each tile a movement flood improved, with the tile it was improved from.
pub(super) type FloodParents = crate::fast_map::FastMap<Pos, Pos>;

impl Game {
    pub fn can_move(&self, uid: u32, pos: Pos) -> bool {
        self.can_move_step(uid, pos, true)
    }

    /// The movement `uid` has left and the cost of one step onto `to`, when
    /// it cannot pay that step (see [`Self::can_pay_step`]). `None` when the
    /// step is affordable or the unit is unknown. Civilization VI charges the
    /// whole terrain cost before entering, so a unit with 1 point left stops
    /// in front of a 2-point hill and walks on next turn: the end of a move,
    /// not a hold.
    pub(crate) fn step_movement_shortfall(&self, uid: u32, to: Pos) -> Option<(f64, f64)> {
        let unit = self.units.get(&uid)?;
        (!self.can_pay_step(uid, unit.pos, to))
            .then(|| (unit.moves_left, self.unit_step_cost(uid, unit.pos, to)))
    }

    /// Every destination [`Self::path_to`] can answer this turn, with its
    /// exact path.
    ///
    /// A caller that compares several destinations from one unchanged board
    /// must not rebuild the same movement flood for each one.  Keep the
    /// `f64` arrival mode from `path_to` here: a tile inside enemy zone of
    /// control records zero movement, so the strict-improvement rule retains
    /// the same parent and tie-breaking path as an individual query.
    pub(crate) fn paths_to(&self, uid: u32) -> BTreeMap<Pos, Vec<Pos>> {
        let mut paths = BTreeMap::new();
        let Some(unit) = self.units.get(&uid) else {
            return paths;
        };
        let (start, moves) = (unit.pos, unit.moves_left);
        // `path_to` treats the current tile as an empty legal path before it
        // checks movement, formation locks, or whether the tile can stop a
        // different unit.  Preserve that observable answer in the bulk form.
        paths.insert(start, Vec::new());
        if !self.formation_movement_locked_by_zoc(uid) {
            let _memo = self.query_memo();
            let mut parent: crate::fast_map::FastMap<Pos, Pos> =
                crate::fast_map::FastMap::default();
            let reach: BTreeMap<Pos, f64> = self.relax_movement(
                uid,
                start,
                moves,
                self.neighbor_passer(uid, false),
                |next, cur| {
                    parent.insert(next, cur);
                },
            );
            for (to, _) in reach {
                if to == start || !self.can_stop(uid, to) {
                    continue;
                }
                let mut path = vec![to];
                let mut cur = to;
                while let Some(previous) = parent.get(&cur) {
                    if *previous == start {
                        break;
                    }
                    path.push(*previous);
                    cur = *previous;
                }
                path.reverse();
                paths.insert(to, path);
            }
        }
        // `path_to` deliberately handles adjacent destinations through
        // `can_move`: that carries immediate movement/attack and linked-unit
        // gates which a longer-path flood has historically not asked.  Replace
        // the flood's answer for precisely those six destinations so this
        // bulk reader stays byte-for-byte equivalent to individual queries.
        for to in self.nbrs(start) {
            if self.can_move(uid, to) {
                paths.insert(to, vec![to]);
            } else {
                paths.remove(&to);
            }
        }
        paths
    }

    /// First step of a deterministic long-range route to `to`, stopping once
    /// the unit is within `stop_range`. Unlike `reachable`, this plans across
    /// future turns so AI units can detour around mountains, coastlines, and
    /// occupied choke points instead of getting stuck in a greedy local
    /// minimum. The returned step is still validated against the current
    /// turn by the caller's normal Move action.
    pub fn route_step(&self, uid: u32, to: Pos, stop_range: i32) -> Option<Pos> {
        let unit = self.units.get(&uid)?;
        let start = unit.pos;
        let range = stop_range.max(0);
        if self.formation_movement_locked_by_zoc(uid)
            || self.wdist_capped(start, to, range) <= range
        {
            return None;
        }
        if range == 0 {
            self.map.get(to)?;
            if !self.unit_can_traverse(uid, to) {
                return None;
            }
        }
        // Refresh the cheap epoch guard before consulting a retained path.
        // This lets a cache hit bypass the full connected-region proof while
        // still dropping paths after a map write, turn change, or city-count
        // change.
        self.refresh_routing_cache_stamp();
        let has_path = {
            let routing = self.routing.borrow();
            routing
                .paths
                .iter()
                .any(|route| route.unit == uid && route.target == to && route.range == range)
        };
        if has_path {
            if let Some(cached_step) = self.cached_route_step(unit, start, to, range) {
                return Some(cached_step);
            }
        }
        if !self.zone_connected(uid, to, range) {
            return None; // proven: no chain of traversable tiles links them
        }
        let territory_access = self.unit_territory_access(unit);
        if range == 0
            && self
                .territory_owner_at(to)
                .is_some_and(|owner| !territory_access[owner])
        {
            return None;
        }
        let access_key = self.route_access_key(unit, territory_access.as_slice());
        let traversal_zones = self.routing_zones(self.traversal_class(uid));

        // A* keeps known-target routing cheap enough for high-throughput
        // self-play: the zone check above has already rejected disconnected
        // targets, so the consistent hex-distance heuristic bounds the search
        // to roughly the corridor of the route itself, however long the
        // detour. Tuple ordering gives deterministic tie-breaking.
        // Same A*, same tie-breaking, but the frontier's bookkeeping is two
        // dense vectors indexed by the map's own tile numbering rather than
        // hash maps keyed by a hex coordinate; and the whole search asks the
        // unit how it moves once instead of at every neighbour it considers.
        const UNREACHED: i32 = i32::MAX;
        const NO_PARENT: u32 = u32::MAX;
        let _memo = self.query_memo();
        let tile_count = self.map.tiles.len();
        let start_index = self.map.tiles.index_of(start)?;
        let mut scratch = self.route_scratch.borrow_mut();
        if scratch.parent.len() < tile_count {
            scratch.parent.resize(tile_count, NO_PARENT);
        }
        if scratch.distance.len() < tile_count {
            scratch.distance.resize(tile_count, UNREACHED);
        }
        let touched = scratch.astar_touched.len();
        for index in 0..touched {
            let slot = scratch.astar_touched[index];
            scratch.parent[slot] = NO_PARENT;
            scratch.distance[slot] = UNREACHED;
        }
        scratch.astar_touched.clear();
        scratch.astar_frontier.clear();
        scratch.path.clear();
        scratch.parent[start_index] = NO_PARENT;
        scratch.distance[start_index] = 0;
        scratch.astar_touched.push(start_index);
        // On equal f-scores, prefer the node furthest along the route. This
        // avoids breadth-first expansion of an entire open plain/ocean before
        // following one of several equally short paths to the destination.
        scratch.astar_frontier.push(Reverse(Self::astar_key(
            self.wdist(start, to),
            0,
            start_index,
        )));

        let mut goal = None;
        let map_tiles = self.map.tiles.values().as_slice();
        let city_slots = self.city_by_pos.slots().as_slice();
        // Every tile queued is measured against `to`. On a globe whose shared
        // table already holds the target's row, that is one read a tile.
        let toward = self
            .map
            .sphere()
            .and_then(|sphere| sphere.cached_row_to(to));
        while let Some(Reverse(key)) = scratch.astar_frontier.pop() {
            let (estimate, traveled, cur_index) = Self::astar_unkey(key);
            // The start is queued under the caller's own position; every
            // other entry is a tile the grid handed out.
            let cur = if cur_index == start_index {
                start
            } else {
                map_tiles[cur_index].pos
            };
            if traveled != scratch.distance[cur_index] {
                continue;
            }
            // The queued estimate is traveled + max(distance - range, 0).
            // It equals traveled exactly at a goal, so do not measure this
            // globe distance a second time when the node leaves the queue.
            // The initial node has a positive estimate and is already known
            // to be outside the goal range by the guard above.
            debug_assert_eq!(estimate == traveled, self.wdist(cur, to) <= range);
            if estimate == traveled {
                goal = Some(cur_index);
                break;
            }
            let neighbors = self.map.neighbor_indices(cur_index);
            for &neighbor_index in neighbors.as_slice() {
                let index = neighbor_index as usize;
                let n = map_tiles[index].pos;
                // As in `first_route_step`: the distance test is a array read
                // and `can_path_through_known_traversable` is a ruleset sweep, so test the
                // cheap one first. Every edge cost here is 1, so a neighbour
                // that cannot improve on the distance already recorded is the
                // common case, and both orders leave state untouched when
                // they skip.
                let next_distance = traveled + 1;
                if next_distance >= scratch.distance[index] {
                    continue;
                }
                let enterable = if cur == start {
                    self.can_enter_neighbor(uid, cur, n)
                } else {
                    if traversal_zones[index] == 0 {
                        continue;
                    }
                    let enterable = self.can_path_through_index(
                        unit.owner,
                        index,
                        territory_access.as_slice(),
                        city_slots,
                    );
                    debug_assert_eq!(
                        enterable,
                        self.can_path_through_known_traversable(
                            uid,
                            n,
                            territory_access.as_slice()
                        )
                    );
                    enterable
                };
                if !enterable {
                    continue;
                }
                if scratch.distance[index] == UNREACHED {
                    scratch.astar_touched.push(index);
                }
                scratch.distance[index] = next_distance;
                scratch.parent[index] = cur_index as u32;
                let to_go = toward
                    .as_ref()
                    .and_then(|row| row.distance_from(n))
                    .unwrap_or_else(|| self.wdist(n, to));
                let estimate = next_distance + (to_go - range).max(0);
                scratch.astar_frontier.push(Reverse(Self::astar_key(
                    estimate,
                    next_distance,
                    index,
                )));
            }
        }
        let mut cursor = goal?;
        scratch.path.push(map_tiles[cursor].pos);
        while cursor != start_index {
            let previous = scratch.parent[cursor];
            if previous == NO_PARENT {
                return None;
            }
            cursor = previous as usize;
            scratch.path.push(map_tiles[cursor].pos);
        }
        scratch.path.reverse();
        let step = *scratch.path.get(1)?;
        let mut routing = self.routing.borrow_mut();
        routing.paths.retain(|route| route.unit != uid);
        routing.paths.push(PlannedRoute {
            unit: uid,
            target: to,
            range,
            access_key,
            path: std::mem::take(&mut scratch.path),
        });
        Some(step)
    }

    /// `(estimate, Reverse(traveled), pos, index)` as one integer in the same
    /// order: estimate ascending, then the longer walk first, then the tile.
    /// The tile's index stands in for its position because the grid keeps
    /// its tiles in position order (`TileGrid::sort_positions` relies on the
    /// same), so the two order alike and an equal index is an equal
    /// position. Both counts are steps, never negative, so each fits 32 bits.
    #[inline]
    fn astar_key(estimate: i32, traveled: i32, index: usize) -> u128 {
        debug_assert!(estimate >= 0 && traveled >= 0);
        ((estimate as u32 as u128) << 96)
            | (((u32::MAX - traveled as u32) as u128) << 64)
            | index as u64 as u128
    }

    /// [`Self::astar_key`] read back: `(estimate, traveled, index)`.
    #[inline]
    fn astar_unkey(key: u128) -> (i32, i32, usize) {
        (
            (key >> 96) as u32 as i32,
            (u32::MAX - (key >> 64) as u32) as i32,
            key as u64 as usize,
        )
    }

    fn cached_route_step(&self, unit: &Unit, start: Pos, to: Pos, range: i32) -> Option<Pos> {
        let territory_access = self.unit_territory_access(unit);
        if range == 0
            && self
                .territory_owner_at(to)
                .is_some_and(|owner| !territory_access[owner])
        {
            return None;
        }
        let access_key = self.route_access_key(unit, territory_access.as_slice());
        let cached_step = {
            let routing = self.routing.borrow();
            routing
                .paths
                .iter()
                .find(|route| {
                    route.unit == unit.id
                        && route.target == to
                        && route.range == range
                        && route.access_key == access_key
                })
                .and_then(|route| {
                    route
                        .path
                        .iter()
                        .position(|position| *position == start)
                        .and_then(|index| route.path.get(index + 1).copied())
                })
        };
        cached_step.filter(|next| self.can_enter(unit.id, start, *next))
    }

    /// Exact number of hex steps in the deterministic long-range route used by
    /// [`Self::route_step`], stopping within `stop_range` of `to`.
    ///
    /// Strategic planning needs the whole march length, not merely proof that
    /// a first step exists. Reuse the router and its cached path so campaign
    /// feasibility, staging movement, and launch estimates cannot disagree.
    pub fn route_distance(&self, uid: u32, to: Pos, stop_range: i32) -> Option<usize> {
        let unit = self.units.get(&uid)?;
        let start = unit.pos;
        let range = stop_range.max(0);
        if self.wdist_capped(start, to, range) <= range {
            return Some(0);
        }
        self.route_step(uid, to, range)?;
        let territory_access = self.unit_territory_access(unit);
        let access_key = self.route_access_key(unit, territory_access.as_slice());
        self.routing
            .borrow()
            .paths
            .iter()
            .find(|route| {
                route.unit == uid
                    && route.target == to
                    && route.range == range
                    && route.access_key == access_key
            })
            .and_then(|route| {
                route
                    .path
                    .iter()
                    .position(|position| *position == start)
                    .map(|index| route.path.len().saturating_sub(index + 1))
            })
    }

    /// The whole walk behind [`Game::route_step`], with the turn each tile is
    /// reached on (0 is this turn), for a client to draw before the order is
    /// given. It spends movement by the rule a real step is held to
    /// ([`Game::can_pay_step`]): a step needs its whole cost in hand, and a
    /// unit with its full allowance may always take one.
    ///
    /// A reading, never a permission. Every step is still validated by the
    /// ordinary move when it is taken, and whatever stands in the way by then
    /// may make the walk longer than it was drawn.
    pub fn route_preview(&self, uid: u32, to: Pos) -> Option<Vec<(Pos, u32)>> {
        let unit = self.units.get(&uid)?;
        let start = unit.pos;
        self.route_step(uid, to, 0)?;
        let territory_access = self.unit_territory_access(unit);
        let access_key = self.route_access_key(unit, territory_access.as_slice());
        let path: Vec<Pos> = self
            .routing
            .borrow()
            .paths
            .iter()
            .find(|route| {
                route.unit == uid
                    && route.target == to
                    && route.range == 0
                    && route.access_key == access_key
            })
            .and_then(|route| {
                route
                    .path
                    .iter()
                    .position(|position| *position == start)
                    .map(|index| route.path[index + 1..].to_vec())
            })?;
        let full = self.unit_max_moves(uid);
        let mut left = unit.moves_left;
        let mut turn = 0u32;
        let mut from = start;
        let mut walk = Vec::with_capacity(path.len());
        for pos in path {
            let cost = self.step_cost_for(uid, from, pos);
            if left <= 0.0 || (left < cost && left < full) {
                turn += 1;
                left = full;
            }
            left = (left - cost).max(0.0);
            walk.push((pos, turn));
            from = pos;
        }
        Some(walk)
    }

    /// Everything which can change whether this unit may cross a border
    /// without changing the map itself. Player access is already the complete
    /// shared predicate; city owners distinguish a same-turn city transfer
    /// whose tiles retain their existing owner-city ids.
    pub(super) fn route_access_key(&self, unit: &Unit, territory_access: &[bool]) -> u64 {
        let cached_city_owner_key = self.routing.borrow().city_owner_key;
        let city_owner_key = match cached_city_owner_key {
            Some(key) => key,
            None => {
                let mut key = vision_key(&[self.cities.len() as u64]);
                for city in self.cities.values() {
                    key = vision_key(&[key, city.id as u64, city.owner as u64]);
                }
                let mut routing = self.routing.borrow_mut();
                *routing.city_owner_key.get_or_insert(key)
            }
        };
        let mut key = vision_key(&[unit.owner as u64, self.players.len() as u64, city_owner_key]);
        for (owner, access) in territory_access.iter().enumerate() {
            key = vision_key(&[key, owner as u64, *access as u64]);
        }
        key
    }

    pub(super) fn invalidate_routing_paths(&self) {
        let mut routing = self.routing.borrow_mut();
        routing.paths.clear();
        routing.reverse_fields.clear();
        routing.city_owner_key = None;
    }

    /// Terrain/domain legality for a future route segment whose destination
    /// came directly from [`Self::nbrs`] for the current route tile. Dynamic
    /// unit occupancy is enforced on the returned first step; ignoring it
    /// deeper in the plan avoids expensive scans and lets moving units clear
    /// before the traveler arrives. Routes are recalculated whenever the
    /// immediate step remains blocked.
    pub(super) fn can_path_through_neighbor(
        &self,
        uid: u32,
        pos: Pos,
        territory_access: &[bool],
    ) -> bool {
        if !self.unit_can_traverse(uid, pos) {
            return false;
        }
        self.can_path_through_known_traversable(uid, pos, territory_access)
    }

    /// The dynamic half of [`Self::can_path_through_neighbor`]. The route A* already
    /// has a routing-zone label for every neighbor, so it can skip the static
    /// terrain/domain predicate on future segments and retain only these
    /// diplomacy and city gates.
    pub(super) fn can_path_through_known_traversable(
        &self,
        uid: u32,
        pos: Pos,
        territory_access: &[bool],
    ) -> bool {
        let unit = &self.units[&uid];
        if self
            .territory_owner_at(pos)
            .is_some_and(|owner| !territory_access[owner])
        {
            return false;
        }
        self.city_at(pos)
            .map(|cid| self.cities[&cid].owner == unit.owner)
            .unwrap_or(true)
    }

    /// [`Self::can_path_through_known_traversable`] for the tile at grid
    /// index `index`, for a unit of `owner`, read through the index the
    /// caller already holds. The same two reads, in the same order: the
    /// tile's owning city (`territory_owner_at`) and the city standing on it
    /// (`city_at`, which is `city_slots[index]` for every tile on the grid).
    ///
    /// ★ A* and the reverse-distance flood ask this of every neighbour they
    /// expand, and the position form found the unit, the tile and the city
    /// slot again by hash and by cell each time.
    #[inline]
    fn can_path_through_index(
        &self,
        owner: usize,
        index: usize,
        territory_access: &[bool],
        city_slots: &[u32],
    ) -> bool {
        let tile = &self.map.tiles.values().as_slice()[index];
        if tile
            .owner_city
            .and_then(|city| self.cities.get(&city))
            .is_some_and(|city| !territory_access[city.owner])
        {
            return false;
        }
        let slot = city_slots.get(index);
        if pos_map::CityIndex::names_a_city(slot) {
            self.cities[slot.unwrap()].owner == owner
        } else {
            true
        }
    }

    /// Whether some chain of statically-traversable tiles links the unit to
    /// a tile within `range` of `to`. `false` is proof that no route exists;
    /// `true` still leaves per-step rules for the search to verify. The
    /// answer is a lookup in a cached region labeling, which is what lets
    /// the router refuse a target across an unreachable strait without
    /// flooding the map to find that out, every call, for every unit.
    fn zone_connected(&self, uid: u32, to: Pos, range: i32) -> bool {
        let Some(unit) = self.units.get(&uid) else {
            return false;
        };
        let zones = self.routing_zones(self.traversal_class(uid));
        let start_zone = self.map.tiles.index_of(unit.pos).map_or(0, |i| zones[i]);
        if start_zone == 0 {
            // A unit somewhere its class says it cannot stand (a mod or a
            // scenario teleport): trust the search over the labeling.
            return true;
        }
        let in_start_zone =
            |p: Pos| self.map.tiles.index_of(p).map_or(0, |i| zones[i]) == start_zone;
        if range == 0 {
            in_start_zone(to)
        } else {
            // The route may stop on any traversable tile within range.
            self.wdisk(to, range).into_iter().any(in_start_zone)
        }
    }

    /// First step toward the nearest reachable member of `goals`. This is
    /// useful for exploration, where the geometrically nearest hidden tile
    /// may be on the far side of an impassable ridge or pre-embarkation sea.
    pub fn route_step_to_any<S: std::hash::BuildHasher>(
        &self,
        uid: u32,
        goals: &HashSet<Pos, S>,
    ) -> Option<Pos> {
        if goals.is_empty() {
            return None;
        }
        let unit = self.units.get(&uid)?;
        let zones = self.routing_zones(self.traversal_class(uid));
        let start = unit.pos;
        let start_index = self.map.tiles.index_of(start)?;
        let start_zone = zones[start_index];
        // Goals the labeling can disprove would each cost the breadth-first
        // search below a full flood of the unit's region to disprove again.
        if start_zone != 0
            && !goals
                .iter()
                .any(|p| self.map.tiles.index_of(*p).map_or(0, |i| zones[i]) == start_zone)
        {
            return None;
        }
        // Keep the historical short-circuit: callers use a set that may also
        // contain the unit's current tile to mean "already at a valid goal".
        if goals.contains(&start) || self.formation_movement_locked_by_zoc(uid) {
            return None;
        }

        // A singleton target is usually a one-off city/ring query. Flooding
        // its whole region would cost more than the forward search that stops
        // as soon as that one target is found; reserve fields for the
        // multi-source queries that can amortize their construction across
        // units and turns within this routing epoch.
        if goals.len() < 2 {
            return self.first_route_step(uid, |position| goals.contains(&position));
        }

        // A malformed scenario can place a unit on a tile outside its static
        // traversal labeling. The reverse field deliberately labels only
        // ordinary interior tiles, so retain the old proof-producing search
        // for that exceptional starting state.
        if start_zone == 0 {
            return self.first_route_step(uid, |position| goals.contains(&position));
        }

        let _memo = self.query_memo();
        let distance = self.reverse_goal_distance(uid, goals, &zones)?;

        // The reverse field gives the distance from every interior tile to
        // its nearest goal. Read the first edge in the same neighbour order as
        // the forward BFS; among equal distances this preserves its stable
        // tie-break while avoiding a fresh flood for every unit.
        let mut best_distance = i32::MAX;
        let mut best = None;
        let map_tiles = self.map.tiles.values().as_slice();
        let neighbors = self.map.neighbor_indices(start_index);
        for &neighbor_index in neighbors.as_slice() {
            let index = neighbor_index as usize;
            let next = map_tiles[index].pos;
            if !self.can_enter_neighbor(uid, start, next) {
                continue;
            }
            let steps = distance[index];
            if steps < best_distance {
                best_distance = steps;
                best = Some(next);
            }
        }
        best
    }

    pub(super) fn first_route_step<F>(&self, uid: u32, is_goal: F) -> Option<Pos>
    where
        F: Fn(Pos) -> bool,
    {
        let unit = self.units.get(&uid)?;
        let start = unit.pos;
        if self.formation_movement_locked_by_zoc(uid) || is_goal(start) {
            return None;
        }
        let _memo = self.query_memo();
        let territory_access = self.unit_territory_access(unit);

        // Same breadth-first walk in the same neighbour order, but the map
        // already numbers its tiles, so the frontier's bookkeeping is two
        // dense vectors indexed by that number rather than hash maps keyed by
        // a hex coordinate. Every tile a unit may enter is on the map —
        // `can_enter_neighbor` and `can_path_through_neighbor` both go through
        // `unit_can_traverse`, which rejects a position the grid does not
        // hold — so an index always exists for a reachable neighbour.
        const NO_PARENT: u32 = u32::MAX;
        let tile_count = self.map.tiles.len();
        let mut scratch = self.route_scratch.borrow_mut();
        if scratch.parent.len() < tile_count {
            scratch.parent.resize(tile_count, NO_PARENT);
        }
        if scratch.seen.len() < tile_count {
            scratch.seen.resize(tile_count, false);
        }
        let touched = scratch.bfs_touched.len();
        for index in 0..touched {
            let slot = scratch.bfs_touched[index];
            scratch.parent[slot] = NO_PARENT;
            scratch.seen[slot] = false;
        }
        scratch.bfs_touched.clear();
        scratch.bfs_frontier.clear();
        let start_index = self.map.tiles.index_of(start)?;
        scratch.parent[start_index] = NO_PARENT;
        scratch.seen[start_index] = true;
        scratch.bfs_touched.push(start_index);
        scratch.bfs_frontier.push_back((start, start_index));
        let map_tiles = self.map.tiles.values().as_slice();

        let mut goal = None;
        'search: while let Some((cur, cur_index)) = scratch.bfs_frontier.pop_front() {
            let neighbors = self.map.neighbor_indices(cur_index);
            for &neighbor_index in neighbors.as_slice() {
                let index = neighbor_index as usize;
                let n = map_tiles[index].pos;
                // Settle the cheap disqualifiers before asking whether the
                // unit may enter. Every interior tile is reached as a
                // neighbour of all six of its own neighbours, so five of
                // those six arrivals find it already seen — and asking
                // `can_path_through_neighbor` first meant paying for a traversal
                // class, a passability sweep over the ruleset, a territory
                // owner and a city lookup, only to discard the answer.
                // Skipping earlier cannot change the walk: both orders
                // `continue` without touching any state.
                if scratch.seen[index] {
                    continue;
                }
                let enterable = if cur == start {
                    self.can_enter_neighbor(uid, cur, n)
                } else {
                    self.can_path_through_neighbor(uid, n, territory_access.as_slice())
                };
                if !enterable {
                    continue;
                }
                scratch.seen[index] = true;
                scratch.bfs_touched.push(index);
                scratch.parent[index] = cur_index as u32;
                if is_goal(n) {
                    goal = Some(index);
                    break 'search;
                }
                scratch.bfs_frontier.push_back((n, index));
            }
        }

        let mut step = goal?;
        while scratch.parent[step] != start_index as u32 {
            let previous = scratch.parent[step];
            if previous == NO_PARENT {
                return None;
            }
            step = previous as usize;
        }
        Some(self.map.tiles.values().as_slice()[step].pos)
    }

    /// The one movement relaxation in the engine: every tile this unit's
    /// remaining movement can occupy or cross, with what it keeps there.
    ///
    /// `passable` is the whole difference between a flood that reads the board
    /// as it stands and one that reads through what is parked on it; `V`
    /// carries the zone-of-control rule (see [`FloodArrival`]);
    /// `record_parent(tile, from)` is called on exactly the relaxations that
    /// improve a tile, so a caller that wants the walk gets the flood's own
    /// parents and a caller that does not pays nothing for them.
    ///
    /// ⚠ THE VISITATION ORDER IS PART OF THE ANSWER, not an implementation
    /// detail. The stack is LIFO and re-pushes a tile every time it improves,
    /// the neighbour order is `nbrs`, and the improvement test is a strict
    /// `>`; between them they decide which parent wins a tie, and therefore
    /// which of several equally long walks `path_to` returns. Two floods can
    /// agree on every distance and still hand back different paths. Change any
    /// of the three and the engine plays a different game.
    ///
    /// The caller opens the [`Game::query_memo`] scope and applies its own
    /// guards (`formation_movement_locked_by_zoc`) before calling: the three
    /// callers return different empty answers, and two of them read the flood's
    /// parents after it, still inside their scope.
    pub(super) fn relax_movement_into<V, P, R, O>(
        &self,
        uid: u32,
        start: Pos,
        moves: f64,
        passable: P,
        mut record_parent: R,
        output: &mut O,
    ) where
        V: FloodArrival,
        P: Fn(Pos, Pos) -> bool,
        R: FnMut(Pos, Pos),
        O: MovementFloodOutput<V>,
    {
        let max_moves = self.unit_max_moves(uid);
        // One formation on an immutable board. Only the endpoints change
        // between steps, and the source is shared by all its neighbours.
        let unit = &self.units[&uid];
        let terms = self.step_terms(unit);
        let mut allowance = self.flood_allowance(uid);
        let zoc = self.formation_zoc_test(uid);
        const UNSEEN: f64 = f64::NEG_INFINITY;
        let tile_count = self.map.tiles.len();
        let mut scratch = self.route_scratch.borrow_mut();
        if scratch.movement_seen.len() < tile_count {
            scratch.movement_seen.resize(tile_count, false);
            scratch.movement_score.resize(tile_count, UNSEEN);
            scratch.movement_stopped.resize(tile_count, false);
            scratch.movement_zoc.resize(tile_count, None);
        }
        let touched = scratch.movement_touched.len();
        for index in 0..touched {
            let slot = scratch.movement_touched[index];
            scratch.movement_seen[slot] = false;
            scratch.movement_score[slot] = UNSEEN;
            scratch.movement_stopped[slot] = false;
            scratch.movement_zoc[slot] = None;
        }
        scratch.movement_touched.clear();
        scratch.movement_frontier.clear();
        let start_index =
            self.map.tiles.index_of(start).unwrap_or_else(|| {
                panic!("movement flood started outside the world map at {start:?}")
            });
        scratch.movement_seen[start_index] = true;
        scratch.movement_score[start_index] = moves;
        scratch.movement_touched.push(start_index);
        scratch.movement_frontier.push(start_index);
        let map_tiles = self.map.tiles.values().as_slice();
        while let Some(cur_index) = scratch.movement_frontier.pop() {
            let cur = map_tiles[cur_index].pos;
            let rem = scratch.movement_score[cur_index];
            let stopped = scratch.movement_stopped[cur_index];
            if rem <= 0.0 || stopped {
                continue;
            }
            let source = self.step_position(unit, cur);
            let fresh = cur == start && rem >= max_moves;
            let neighbors = self.map.neighbor_indices(cur_index);
            for &neighbor_index in neighbors.as_slice() {
                let neighbor_index = neighbor_index as usize;
                let n = map_tiles[neighbor_index].pos;
                let index = neighbor_index;
                // ⭐ SKIP THE ARRIVALS THAT CANNOT WIN, BEFORE PAYING FOR THEM.
                // An arrival never carries more movement than the tile it came
                // from: `unit_step_cost` ends `cost.max(0.0)` and asserts that
                // "a step never grants movement", `(rem - cost).max(0.0)` is at
                // most `rem` because `rem > 0` is already guaranteed above,
                // `.min(capped_moves_at(..))` only lowers it, and every
                // `FloodArrival::arrival` either keeps that value or zeroes it
                // for a zone of control. So `score <= rem`, and a tile already
                // holding `rem` or better can never lose the strict `>` test
                // below.
                //
                // Every interior tile is reached from all six of its neighbours
                // and re-pushed on each improvement, so roughly half of those
                // arrivals come from a tile nearer the source and are discarded
                // — after paying `passable`, `unit_step_cost`, `capped_moves_at`
                // and the zone-of-control walk. `in_enemy_zoc_for` alone visits
                // all six neighbours of the arrival, every unit standing on
                // them, and a `zone_of_control` effect lookup per neighbour.
                //
                // ⚠ This skips only where the improvement test is PROVABLY
                // false, so it writes nothing the test below would have written
                // and pushes nothing it would have pushed: the LIFO order, the
                // `nbrs` order and the strict `>` that together decide which
                // parent `path_to` returns are all untouched. The sibling BFS
                // above already skips on the same argument. Do not weaken `>=`
                // to `>` here — equal scores must still fall through to the
                // test, which rejects them.
                if scratch.movement_seen[index] && scratch.movement_score[index] >= rem {
                    continue;
                }
                let destination = self.step_position(unit, n);
                let cost = self.price_step(unit, &terms, source, destination);
                // No route can improve this tile beyond the amount left
                // after paying for this step. The allowance can only lower
                // it and a zone of control can only stop or exhaust it.
                // Test this before checking territory, units and patrols.
                // A full turn can take an otherwise unaffordable step, but
                // then it cannot strike or continue from the destination.
                if (rem < cost && !fresh) || (O::NEEDS_MOVEMENT_LEFT && rem <= cost) {
                    continue;
                }
                let paid = (rem - cost).max(0.0);
                if (scratch.movement_seen[index] && scratch.movement_score[index] >= paid)
                    || !passable(cur, n)
                {
                    continue;
                }
                let new_rem = paid.min(allowance(destination));
                // Entry may be reconsidered from several neighbors, especially
                // when ZOC zeroes an earlier arrival. Only the remaining
                // movement depends on the route: this predicate reads the
                // fixed formation, destination and board. Its result expires
                // with this flood, using the same touched list as its scores.
                let enters_zoc = if let Some(cached) = scratch.movement_zoc[index] {
                    debug_assert_eq!(cached, self.enters_enemy_zoc(&zoc, n));
                    cached
                } else {
                    let value = self.enters_enemy_zoc(&zoc, n);
                    scratch.movement_zoc[index] = Some(value);
                    value
                };
                let arrival = V::arrival(new_rem, enters_zoc);
                // ⚠ The zone-of-control rule is applied BEFORE the improvement
                // test, not after it: `flow_past` and `path_to` compare the
                // zeroed value, so a second arrival at a tile inside a zone of
                // control never improves on the first and never re-parents it.
                // Comparing the pre-ZOC movement instead leaves every distance
                // identical and hands `path_to` a different walk to a
                // destination under a zone of control.
                let score = arrival.remaining();
                // ⭐ THE SKIP ABOVE IS AN ARITHMETIC ARGUMENT, SO CHECK IT.
                // The guard at the top of this body drops an arrival whose tile
                // already holds `rem` or better, on the grounds that no arrival
                // can carry more movement than the tile it came from:
                // `unit_step_cost` ends `cost.max(0.0)`, `rem > 0` is guaranteed
                // above, `(rem - cost).max(0.0) <= rem`, `.min(capped_moves_at)`
                // only lowers it, and both `FloodArrival::arrival` impls keep
                // that value or zero it for a zone of control. Nothing in the
                // suite tested that chain -- it held by reading, and a later
                // change to any link would silently turn the skip into a
                // wrong answer that only a paired A/B would notice.
                //
                // `[profile.ci]` sets `debug-assertions = true` precisely so
                // guards like this run in the build that gates a merge, so this
                // is a real check on every one of the ~3,200 tests and costs
                // nothing in `release`.
                debug_assert!(
                    score <= paid && paid <= rem,
                    "movement arrival at {n:?} kept {score} with {paid} left \
                     from {rem}: a step granted movement, which makes the \
                     unimprovable-arrival skip above unsound"
                );
                if !scratch.movement_seen[index] || score > scratch.movement_score[index] {
                    if !scratch.movement_seen[index] {
                        scratch.movement_seen[index] = true;
                        scratch.movement_touched.push(index);
                    }
                    scratch.movement_score[index] = score;
                    scratch.movement_stopped[index] = arrival.stopped();
                    record_parent(n, cur);
                    scratch.movement_frontier.push(index);
                }
            }
        }
        output.reserve_reached(scratch.movement_touched.len());
        for &index in &scratch.movement_touched {
            let value = if index == start_index {
                V::start(moves)
            } else {
                V::recorded(
                    scratch.movement_score[index],
                    scratch.movement_stopped[index],
                )
            };
            output.push_reached(map_tiles[index].pos, value);
        }
    }

    pub(super) fn relax_movement<V, P, R>(
        &self,
        uid: u32,
        start: Pos,
        moves: f64,
        passable: P,
        record_parent: R,
    ) -> BTreeMap<Pos, V>
    where
        V: FloodArrival,
        P: Fn(Pos, Pos) -> bool,
        R: FnMut(Pos, Pos),
    {
        let mut best = BTreeMap::new();
        self.relax_movement_into(uid, start, moves, passable, record_parent, &mut best);
        best
    }

    /// This turn's cheapest legal path to `to`, or `None` when the unit cannot
    /// finish there this turn.
    ///
    /// Intermediate hexes may hold the unit's own units — Civilization VI lets
    /// a unit walk through its own column and forbids only ending stacked, see
    /// [`Game::entry_at`] — so the returned path is a sequence of steps to
    /// execute together, not a list of places the unit may be left standing.
    /// `Action::MoveTo` is the only thing that may execute it.
    pub(crate) fn path_to(&self, uid: u32, to: Pos) -> Option<Vec<Pos>> {
        self.path_to_in(uid, to, &mut None)
    }

    /// [`Game::path_to`], keeping the unit's flood in `flood` for the next
    /// target. The flood covers the unit's whole remaining movement and
    /// does not depend on the target, so a caller asking one unit on one
    /// board for paths to many targets floods once instead of once a target.
    /// Every per-target check runs as before, in the same order.
    fn path_to_in(
        &self,
        uid: u32,
        to: Pos,
        flood: &mut Option<Arc<FloodParents>>,
    ) -> Option<Vec<Pos>> {
        let (start, moves) = {
            let u = self.units.get(&uid)?;
            (u.pos, u.moves_left)
        };
        if start == to {
            return Some(vec![]);
        }
        if !self.can_stop(uid, to) {
            return None;
        }
        // MoveTo is also the protocol used for an AI route's already chosen
        // adjacent step. Do not flood the unit's whole remaining movement
        // area merely to rediscover that one-edge path.
        if self.wdist_capped(start, to, 1) == 1 {
            return self.can_move(uid, to).then_some(vec![to]);
        }
        if self.formation_movement_locked_by_zoc(uid) {
            return None;
        }
        let parent = flood.get_or_insert_with(|| {
            let _memo = self.query_memo();
            let mut parent = FloodParents::default();
            // Run for its parents: `f64` is the zone-of-control rule `flow`
            // uses, which is what this path has always been read against.
            // What the flood reached is not read, so it is not kept; the
            // parents are only ever asked one tile at a time, so they are
            // hashed.
            self.relax_movement_into::<f64, _, _, _>(
                uid,
                start,
                moves,
                self.neighbor_passer(uid, false),
                |n, cur| {
                    parent.insert(n, cur);
                },
                &mut DiscardReached,
            );
            Arc::new(parent)
        });
        parent.get(&to)?;
        let mut path = vec![to];
        let mut cur = to;
        while let Some(p) = parent.get(&cur) {
            if *p == start {
                break;
            }
            path.push(*p);
            cur = *p;
        }
        path.reverse();
        Some(path)
    }

    /// Every tile this unit can end a move on this turn, with the movement it
    /// keeps THERE for a blow, and the path that gets it there.
    ///
    /// The same flood as [`Game::reachable`] with one difference that matters
    /// to a planner: entering enemy zone of control still stops further
    /// movement (the flood does not expand past such a tile), but the
    /// movement the unit keeps on arrival is reported rather than zeroed —
    /// `flow` writes 0 there, which is right for "can it move on" and wrong
    /// for "can it still strike", since a unit that stops in a zone of
    /// control keeps its unused movement for the attack (`do_attack`,
    /// `do_ranged`, `can_pay_melee_entry`). Paths are the flood's own
    /// parents, so every step is one the engine will accept in sequence.
    ///
    /// A reading for candidate generation, never a permission: the engine
    /// re-decides every step when the line is played.
    ///
    /// ⚠ A path may cross tiles held by this unit's own units — Civilization
    /// VI forbids ending stacked, not passing through, see [`Game::entry_at`]
    /// — so a path is a single order and not a list of places to leave the
    /// unit. Replay one with `Action::MoveTo`; walking it with one `Move` per
    /// step stops dead at the first friendly tile.
    pub(crate) fn approach_reach(&self, uid: u32) -> BTreeMap<Pos, (f64, Vec<Pos>)> {
        let mut out = BTreeMap::new();
        let Some(unit) = self.units.get(&uid) else {
            return out;
        };
        let (start, moves) = (unit.pos, unit.moves_left);
        if moves <= 0.0 || self.formation_movement_locked_by_zoc(uid) {
            return out;
        }
        let _memo = self.query_memo();
        // Per tile: movement kept on arrival, and whether the arrival stopped
        // the unit (zone of control) so nothing expands from it.
        let mut parent: crate::fast_map::FastMap<Pos, Pos> = crate::fast_map::FastMap::default();
        let best: BTreeMap<Pos, (f64, bool)> = self.relax_movement(
            uid,
            start,
            moves,
            self.neighbor_passer(uid, false),
            |n, cur| {
                parent.insert(n, cur);
            },
        );
        for (pos, (rem, _)) in best {
            // The flood crosses our own column and never ends on it, so a
            // stand behind a friendly unit is a step on the way and not a
            // candidate. See `Game::entry_at`.
            if pos == start || !self.can_stop(uid, pos) {
                continue;
            }
            let mut path = vec![pos];
            let mut cur = pos;
            while let Some(p) = parent.get(&cur) {
                if *p == start {
                    break;
                }
                path.push(*p);
                cur = *p;
            }
            path.reverse();
            out.insert(pos, (rem, path));
        }
        out
    }

    /// Attack arrival movement without materializing a path for each stand.
    /// Uses the same flood and stopping gates as `approach_reach`. Discovery
    /// order is private to readers that sort their resulting target set.
    pub(crate) fn approach_arrivals(&self, uid: u32) -> Vec<(Pos, f64)> {
        let Some(unit) = self.units.get(&uid) else {
            return Vec::new();
        };
        let (start, moves) = (unit.pos, unit.moves_left);
        if moves <= 0.0 || self.formation_movement_locked_by_zoc(uid) {
            return Vec::new();
        }
        self.approach_arrivals_with(uid, start, moves)
    }

    /// Append the fresh turn's [`Self::approach_arrivals`] with movement
    /// left to strike. The caller supplies the unit's own stand first.
    ///
    /// ★★★ THE BOARD IS READ, NOT REWRITTEN. The one caller that wants this
    /// (`strike_reach_of`, an enemy's reach on its next turn) used to get it
    /// by taking a copy of the whole game, writing `moves_left`, `moved`,
    /// `acted`, `zoc_stopped` and `started_turn_in_zoc` on the unit, asking
    /// `approach_arrivals`, and writing them back — a copy of the game for
    /// every table of reaches it rebuilt, and no query scope could span two
    /// enemies because the board was being written between them.
    ///
    /// Exact because those five fields have exactly two readers on this
    /// path. `moves_left` is read by the line above that seeds the flood, and
    /// here the seed is `unit_max_moves`, the value that was written. The
    /// other four are read only by `formation_movement_locked_by_zoc`
    /// (`zone_of_control.rs`), and `formation_movement_locked_on_a_fresh_turn`
    /// is that function with them cleared. The flood itself is given its
    /// start and its movement and asks the unit for nothing a turn changes:
    /// `relax_movement_into`, `can_pass_neighbor`, `unit_step_cost`,
    /// `capped_moves_at`, `enters_enemy_zoc` and `can_stop` read its kind,
    /// owner, place, formation and link. `strike_reach_tests` holds the two
    /// routes equal over every military unit of a played game, with the
    /// flags set every way round.
    pub(crate) fn approach_arrivals_on_a_fresh_turn(&self, uid: u32, stands: &mut Vec<(Pos, f64)>) {
        let Some((start, moves)) = self.fresh_turn_approach(uid) else {
            return;
        };
        let _memo = self.query_memo();
        self.relax_movement_into(
            uid,
            start,
            moves,
            self.neighbor_passer(uid, false),
            |_, _| {},
            &mut StrikeStands {
                game: self,
                uid,
                start,
                stands,
            },
        );
    }

    /// All fresh-turn arrivals, including exhausted ones, and every tile
    /// the flood relaxed, even those it only crossed. For a
    /// caller that must know how far out the answer read the board (see
    /// `unit_preservation`'s `TrialReach`).
    pub(crate) fn approach_arrivals_on_a_fresh_turn_with_flood(
        &self,
        uid: u32,
    ) -> (Vec<(Pos, f64)>, Vec<Pos>) {
        let Some(unit) = self.units.get(&uid) else {
            return (Vec::new(), Vec::new());
        };
        let Some((start, moves)) = self.fresh_turn_approach(uid) else {
            return (Vec::new(), vec![unit.pos]);
        };
        let flood = self.approach_flood(uid, start, moves);
        let mut relaxed: Vec<Pos> = flood.iter().map(|(pos, _)| *pos).collect();
        relaxed.push(start);
        (self.approach_stops(uid, start, flood), relaxed)
    }

    /// Where a fresh turn's approach starts and with how much movement, or
    /// `None` when it cannot move at all (no movement, or locked in place).
    fn fresh_turn_approach(&self, uid: u32) -> Option<(Pos, f64)> {
        let unit = self.units.get(&uid)?;
        let (start, moves) = (unit.pos, self.unit_max_moves(uid));
        (moves > 0.0 && !self.formation_movement_locked_on_a_fresh_turn(uid))
            .then_some((start, moves))
    }

    /// The flood both of the above run, once each has settled where the unit
    /// starts and with how much movement.
    fn approach_arrivals_with(&self, uid: u32, start: Pos, moves: f64) -> Vec<(Pos, f64)> {
        let flood = self.approach_flood(uid, start, moves);
        self.approach_stops(uid, start, flood)
    }

    /// Every tile the approach relaxes, with the movement it keeps there.
    fn approach_flood(&self, uid: u32, start: Pos, moves: f64) -> Vec<(Pos, (f64, bool))> {
        let _memo = self.query_memo();
        let mut arrivals: Vec<(Pos, (f64, bool))> = Vec::new();
        self.relax_movement_into(
            uid,
            start,
            moves,
            self.neighbor_passer(uid, false),
            |_, _| {},
            &mut arrivals,
        );
        arrivals
    }

    /// The tiles of an approach flood the unit may end on.
    fn approach_stops(
        &self,
        uid: u32,
        start: Pos,
        flood: Vec<(Pos, (f64, bool))>,
    ) -> Vec<(Pos, f64)> {
        flood
            .into_iter()
            .filter(|(pos, _)| *pos != start && self.can_stop(uid, *pos))
            .map(|(pos, (kept, _))| (pos, kept))
            .collect()
    }

    /// Where to walk toward `target` when the way forward is blocked by
    /// nothing but this unit's own units.
    ///
    /// The cheap gate first: unless some neighbour is a tile this unit may
    /// cross and may not stand on, there is no crossing to look for — and that
    /// is exactly one of ours on our own stacking layer, because every other
    /// refusal ([`Game::entry_at`]) blocks the crossing too. Past that gate the
    /// answer is the reachable tile that most improves the distance to
    /// `target` and whose walk actually crosses one of ours, which is what
    /// keeps this from quietly becoming a second mover competing with an
    /// ordinary march. Execute it with `Action::MoveTo`, the only action that
    /// may cross.
    ///
    /// Both a controller and the browser's travel order need this, and for the
    /// same reason: a router that only ever offers a tile the unit may stand
    /// on has nothing to say about a column in a defile.
    ///
    /// Deliberately unbounded: a caller reaches this only when every ordinary
    /// step has already been refused, so the unit is boxed in and its
    /// reachable set is small. A cap here would silently drop the far end of a
    /// long column.
    pub fn pass_through_destination(&self, uid: u32, target: Pos, stop_range: i32) -> Option<Pos> {
        let cur = self.units.get(&uid)?.pos;
        let here = self.wdist(cur, target);
        if here <= stop_range {
            return None;
        }
        if !self
            .nbrs(cur)
            .into_iter()
            .any(|n| self.can_pass_neighbor(uid, cur, n) && !self.can_stop(uid, n))
        {
            return None;
        }
        let (reachable, mut flood) = self.reachable_with_parents(uid);
        let kept_without_parents = flood.is_none();
        let mut candidates: Vec<(i32, Pos)> = reachable
            .into_iter()
            .map(|pos| (self.wdist(pos, target), pos))
            .filter(|(distance, _)| *distance < here && *distance >= stop_range)
            .collect();
        candidates.sort_unstable();
        // One flood for every candidate: the unit and the board are the same
        // for each, and only the walk back from the candidate differs. It is
        // the flood `reachable` just ran, when it ran one, or the parents kept
        // with its answer.
        let destination = candidates
            .into_iter()
            .find(|(_, pos)| {
                self.path_to_in(uid, *pos, &mut flood)
                    .is_some_and(|path| path.iter().any(|step| !self.can_stop(uid, *step)))
            })
            .map(|(_, pos)| pos);
        // ★ A unit boxed in by its own column is asked again, for its next
        // goal, on a board nothing has moved on: the walk this found is
        // refused when it would retrace the unit's steps, and the unit is
        // left where it stood. On site-bench seed 11 (200 turns) 69,422 of
        // 69,483 floods here were such a second ask, each flooding again
        // because only the stops were kept. The parents are kept beside them
        // now: the answer `reachable` gave was found holding just above, and
        // nothing has been written since.
        if kept_without_parents {
            if let Some(parents) = &flood {
                self.keep_flood_parents(uid, Arc::clone(parents));
            }
        }
        destination
    }

    /// The movement a unit would pay to enter `to` from `from` — the exact
    /// preflight a melee blow needs after a move (`can_pay_melee_entry`).
    pub(crate) fn step_cost_for(&self, uid: u32, from: Pos, to: Pos) -> f64 {
        self.unit_step_cost(uid, from, to)
    }

    /// All tiles the unit can reach this turn with its remaining movement
    /// (Dijkstra maximizing leftover MP; every intermediate tile must be
    /// legally crossable, and the destination legally stoppable).
    ///
    /// A tile occupied by one of this unit's own units on the same stacking
    /// layer is crossed, never offered: the flood expands through it and
    /// [`Game::can_stop`] then drops it. That is the Civilization VI rule, and
    /// it is why this is not simply the flood's key set — see
    /// [`Game::entry_at`].
    ///
    /// Kept, like [`Self::threat_reach`], while nothing the flood read has
    /// moved: see `ThreatReaches`.
    pub fn reachable(&self, uid: u32) -> Vec<Pos> {
        let (start, moves) = match self.units.get(&uid) {
            Some(u) => (u.pos, u.moves_left),
            None => return vec![],
        };
        if let Some(stops) = self.kept_stops(uid, start, moves) {
            return stops;
        }
        let best = self.flow(uid, start, moves);
        self.keep_stops(uid, start, best)
    }

    /// [`Self::reachable`], and the parents of the flood it ran to answer, for
    /// a caller about to walk back from the tiles it offers. When the answer
    /// was kept, the parents kept with it; `None` when the answer was kept
    /// without them (see [`Self::keep_flood_parents`]) and nothing was flooded.
    ///
    /// The flood is `flow`'s, with each improved arrival's parent recorded as
    /// [`Self::path_to_in`] records them: the same relaxation from the same
    /// unit, movement and passer, and the relaxation does not read what it
    /// records. So the parents are the ones `path_to_in` would flood again
    /// for, and seeding its `flood` with them answers every path the same.
    fn reachable_with_parents(&self, uid: u32) -> (Vec<Pos>, Option<Arc<FloodParents>>) {
        let Some((start, moves)) = self.units.get(&uid).map(|u| (u.pos, u.moves_left)) else {
            return (vec![], None);
        };
        if let Some((stops, parents)) = self.kept_stops_and_parents(uid, start, moves) {
            return (stops, parents);
        }
        let (parent, best) = self.flood_with_parents(uid, start, moves);
        let stops = self.keep_stops(uid, start, best);
        let parent = Arc::new(parent);
        self.keep_flood_parents(uid, Arc::clone(&parent));
        (stops, Some(parent))
    }

    /// The flood [`Self::reachable_with_parents`] runs, with its parents, in
    /// `flow_past`'s order.
    fn flood_with_parents(
        &self,
        uid: u32,
        start: Pos,
        moves: f64,
    ) -> (FloodParents, Vec<(Pos, f64)>) {
        let mut parent = FloodParents::default();
        let mut best = Vec::new();
        // `flow_past_into`'s guard and scope; a locked formation floods
        // nothing, and `path_to_in` refuses it before reading any parent.
        if !self.formation_movement_locked_by_zoc(uid) {
            let _memo = self.query_memo();
            self.relax_movement_into::<f64, _, _, _>(
                uid,
                start,
                moves,
                self.neighbor_passer(uid, false),
                |n, cur| {
                    parent.insert(n, cur);
                },
                &mut best,
            );
        }
        // `flow_past`'s order.
        best.sort_unstable_by_key_shared(|(pos, _)| *pos);
        (parent, best)
    }

    /// The kept answer [`Self::reachable`] gives for a unit at `start` with
    /// `moves` left, checked against a fresh flood under the audit.
    fn kept_stops(&self, uid: u32, start: Pos, moves: f64) -> Option<Vec<Pos>> {
        self.kept_stops_and_parents(uid, start, moves)
            .map(|(stops, _)| stops)
    }

    /// [`Self::kept_stops`], and the parents kept with them if any, the
    /// parents too checked against a fresh flood under the audit.
    fn kept_stops_and_parents(
        &self,
        uid: u32,
        start: Pos,
        moves: f64,
    ) -> Option<(Vec<Pos>, Option<Arc<FloodParents>>)> {
        let (stops, parents) = self.kept_flood_read(uid, KeptFloodKind::Stops, |entry| {
            (entry.reach.to_vec(), entry.parents.clone())
        })?;
        if Self::threat_reach_audit_enabled() {
            let best = self.flow(uid, start, moves);
            let fresh = self.stops_in(uid, start, best.into_iter().map(|(pos, _)| pos));
            assert_eq!(
                stops, fresh,
                "CIVVIS_THREAT_REACH_AUDIT: unit {uid}'s kept reachable tiles \
                 differ from a fresh flood on turn {}",
                self.turn
            );
            if let Some(parents) = &parents {
                let (fresh, _) = self.flood_with_parents(uid, start, moves);
                assert!(
                    **parents == fresh,
                    "CIVVIS_THREAT_REACH_AUDIT: unit {uid}'s kept flood parents \
                     differ from a fresh flood on turn {}",
                    self.turn
                );
            }
        }
        Some((stops, parents))
    }

    /// [`Self::reachable`]'s answer from `flow`'s flood `best`, kept.
    fn keep_stops(&self, uid: u32, start: Pos, best: Vec<(Pos, f64)>) -> Vec<Pos> {
        let region = self.flood_region(start, best.iter().map(|(pos, _)| *pos));
        let stops = self.stops_in(uid, start, best.into_iter().map(|(pos, _)| pos));
        let entry = self.kept_flood(uid, &stops, region);
        self.keep_flood(uid, KeptFloodKind::Stops, entry);
        stops
    }

    /// [`Self::reachable`], and every tile its flood relaxed (the start
    /// included), for a caller that must know how far out it read the board.
    pub(crate) fn reachable_with_flood(&self, uid: u32) -> (Vec<Pos>, Vec<Pos>) {
        let Some((start, moves)) = self.units.get(&uid).map(|u| (u.pos, u.moves_left)) else {
            return (vec![], vec![]);
        };
        let best = self.flow(uid, start, moves);
        let mut relaxed: Vec<Pos> = best.iter().map(|(pos, _)| *pos).collect();
        relaxed.push(start);
        (
            self.stops_in(uid, start, best.into_iter().map(|(pos, _)| pos)),
            relaxed,
        )
    }

    fn stops_in(&self, uid: u32, start: Pos, tiles: impl Iterator<Item = Pos>) -> Vec<Pos> {
        tiles
            .filter(|p| *p != start && self.can_stop(uid, *p))
            .collect()
    }

    /// How far a unit reaches: everywhere it could stand at the end of a whole
    /// turn's movement, read as though nothing were parked in the way.
    ///
    /// Two deliberate differences from [`Game::reachable`], which answers what
    /// a unit's owner may legally do right now.
    ///
    /// It spends a *full* allowance rather than what is left. Outside its own
    /// turn a unit has no movement points at all, so the honest answer to
    /// "what can it do this instant" is almost always nothing — which is not
    /// the question anyone points at an enemy to ask. The threat a Knight
    /// poses does not switch off between its turns, and a reading that went
    /// blank for every unit except the one currently acting would be empty
    /// nearly all the time in the only mode that has no acting seat at all.
    ///
    /// And it reads through units. Whatever is standing on a tile can walk off
    /// it or die on it well before the threat expires, so for this question it
    /// is noise — while zone of control, terrain, cliffs, rivers, borders and
    /// hostile cities all stay exactly as binding as they are for a real move,
    /// because none of those move out of the way.
    ///
    /// This is a reading and never a permission. Nothing in the simulation may
    /// move a unit by it: a step onto an occupied tile is illegal and asking
    /// this does not make it legal.
    pub fn threat_reach(&self, uid: u32) -> Vec<Pos> {
        let Some(start) = self.units.get(&uid).map(|u| u.pos) else {
            return vec![];
        };
        if let Some(reach) = self.kept_flood_answer(uid, KeptFloodKind::Threat) {
            if Self::threat_reach_audit_enabled() {
                let fresh = self.threat_reach_flood(uid, start);
                assert_eq!(
                    reach, fresh,
                    "CIVVIS_THREAT_REACH_AUDIT: unit {uid}'s kept threat reach \
                     differs from a fresh flood on turn {}",
                    self.turn
                );
            }
            return reach;
        }
        let reach = self.threat_reach_flood(uid, start);
        let region = self.flood_region(start, reach.iter().copied());
        let entry = self.kept_flood(uid, &reach, region);
        self.keep_flood(uid, KeptFloodKind::Threat, entry);
        reach
    }

    /// The kept answer of `kind` for `uid`, if the board still answers it the
    /// same; otherwise `None`, and whatever no longer holds is let go.
    fn kept_flood_answer(&self, uid: u32, kind: KeptFloodKind) -> Option<Vec<Pos>> {
        self.kept_flood_read(uid, kind, |entry| entry.reach.to_vec())
    }

    /// [`Self::kept_flood_answer`], reading what `read` takes from the kept
    /// entry.
    fn kept_flood_read<R>(
        &self,
        uid: u32,
        kind: KeptFloodKind,
        read: impl FnOnce(&KeptThreatReach) -> R,
    ) -> Option<R> {
        let mut kept = self.query_memo.threat_reaches.borrow_mut();
        if !kept
            .stamp
            .as_ref()
            .is_some_and(|stamp| stamp.holds_for(self))
        {
            kept.stamp = None;
            kept.reaches.clear();
            kept.stops.clear();
            return None;
        }
        let units_epoch = self.units.vision_epoch();
        let floods = kept.floods(kind);
        let held = floods.get_mut(&uid).and_then(|entry| {
            let holds = entry.units_epoch == units_epoch || entry.units_hold_for(self, uid);
            holds.then(|| {
                entry.units_epoch = units_epoch;
                read(entry)
            })
        });
        if held.is_none() {
            floods.remove(&uid);
        }
        held
    }

    /// Keep `parents` beside the [`Self::reachable`] answer kept for `uid`,
    /// which must be the answer of the flood they are the parents of: one
    /// kept by this ask, or one just found holding with nothing written since.
    fn keep_flood_parents(&self, uid: u32, parents: Arc<FloodParents>) {
        let mut kept = self.query_memo.threat_reaches.borrow_mut();
        if let Some(entry) = kept.floods(KeptFloodKind::Stops).get_mut(&uid) {
            entry.parents = Some(parents);
        }
    }

    /// Keep a flood just taken under the board's stamp, taking the stamp
    /// first if nothing is kept.
    fn keep_flood(&self, uid: u32, kind: KeptFloodKind, entry: Option<KeptThreatReach>) {
        let mut kept = self.query_memo.threat_reaches.borrow_mut();
        if kept.stamp.is_none() {
            kept.stamp = Some(ThreatReachStamp::of(self));
        }
        if let Some(entry) = entry {
            kept.floods(kind).insert(uid, entry);
        }
    }

    /// The flood reads two rings around every tile it relaxed, including
    /// tiles the mover cannot stop on. Only the first ring needs a worklist.
    fn flood_region(&self, start: Pos, flooded: impl Iterator<Item = Pos> + Clone) -> Box<[Pos]> {
        let tiles = &self.map.tiles;
        let mut region = TileBits::with_capacity(tiles.len());
        let reached = std::iter::once(start).chain(flooded);
        for position in reached.clone() {
            if let Some(index) = tiles.index_of(position) {
                region.insert(index);
            }
        }
        let mut edge = Vec::with_capacity(reached.size_hint().0);
        let mut visit = |index| {
            if !region.contains(index) {
                region.insert(index);
                edge.push(index);
            }
        };
        for position in reached {
            if let Some(index) = tiles.index_of(position) {
                for &neighbor in self.map.neighbor_indices(index).as_slice() {
                    visit(neighbor as usize);
                }
            } else {
                // A position outside a hand-built grid can still border it.
                for neighbor in self.nbrs(position) {
                    if let Some(index) = tiles.index_of(neighbor) {
                        visit(index);
                    }
                }
            }
        }
        for index in edge {
            for &neighbor in self.map.neighbor_indices(index).as_slice() {
                region.insert(neighbor as usize);
            }
        }
        tiles.positions(&region).collect()
    }

    /// Keep the answer and every unit the flood read (see `KeptThreatReach`).
    fn kept_flood(&self, uid: u32, answer: &[Pos], region: Box<[Pos]>) -> Option<KeptThreatReach> {
        let mover = self.units.get_shared(&uid)?;
        let mut movers = vec![Arc::clone(mover)];
        if let Some(peer) = mover
            .linked_to
            .and_then(|peer| self.units.get_shared(&peer))
        {
            movers.push(Arc::clone(peer));
        }
        let occupants = region
            .iter()
            .flat_map(|position| self.unit_ids_at(*position))
            .filter_map(|id| self.units.get_shared(id).map(Arc::clone))
            .collect();
        Some(KeptThreatReach {
            reach: Arc::from(answer),
            units_epoch: self.units.vision_epoch(),
            movers,
            region,
            occupants,
            patrols: self.air_patrols(),
            parents: None,
        })
    }

    /// [`Self::threat_reach`] without what was kept: the flood itself.
    fn threat_reach_flood(&self, uid: u32, start: Pos) -> Vec<Pos> {
        let best = self.flow_past(uid, start, self.unit_max_moves(uid), true);
        best.into_iter()
            .map(|(pos, _)| pos)
            .filter(|p| *p != start)
            .collect()
    }

    /// ⚠ DIAGNOSTIC ONLY. With `CIVVIS_THREAT_REACH_AUDIT` set, every kept
    /// threat reach and kept [`Self::reachable`] answer is flooded again and
    /// compared, and a difference panics naming the unit: the way to find an
    /// input [`ThreatReachStamp`] or `KeptThreatReach` does not hold.
    fn threat_reach_audit_enabled() -> bool {
        static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *ENABLED.get_or_init(|| std::env::var_os("CIVVIS_THREAT_REACH_AUDIT").is_some())
    }

    /// Every legal single step inside this turn's remaining movement, as
    /// ordered `(from, to)` pairs: a step is listed when some legal move
    /// sequence this turn arrives at `from` with enough movement left to
    /// enter `to`. The per-edge companion to [`Game::reachable`] — it shows
    /// *how* the range is entered, not only where it ends. Direction matters:
    /// stepping into enemy ZOC ends movement, so the reverse step can be
    /// absent while the forward one is offered.
    ///
    /// Every pair here is a legal `Action::Move` on its own, which is the
    /// contract a client draws from. A tile held by one of this unit's own
    /// units is therefore neither an endpoint nor an origin: the flood crosses
    /// it, and the unit is never standing on it to take a step from. The whole
    /// crossing is one `Action::MoveTo` and appears in [`Game::path_to`]
    /// instead — see [`Game::entry_at`].
    pub fn reach_steps(&self, uid: u32) -> Vec<(Pos, Pos)> {
        let (start, moves) = match self.units.get(&uid) {
            Some(u) => (u.pos, u.moves_left),
            None => return vec![],
        };
        let max_moves = self.unit_max_moves(uid);
        if self.formation_movement_locked_by_zoc(uid) {
            return vec![];
        }
        let _memo = self.query_memo();
        let best = self.flow(uid, start, moves);
        let mut steps = Vec::new();
        for &(from, rem) in &best {
            if rem <= 0.0 {
                continue;
            }
            // The flood crosses tiles held by our own units and never stands
            // on one, so a step *out of* one is not a single move anybody can
            // make. Every pair advertised here is a legal `Move` on its own.
            if from != start && !self.can_stop(uid, from) {
                continue;
            }
            let Some(from_index) = self.map.tiles.index_of(from) else {
                continue;
            };
            let neighbors = self.map.neighbor_indices(from_index);
            let map_tiles = self.map.tiles.values().as_slice();
            for &neighbor_index in neighbors.as_slice() {
                let to = map_tiles[neighbor_index as usize].pos;
                if !self.can_enter_neighbor(uid, from, to) {
                    continue;
                }
                let cost = self.unit_step_cost(uid, from, to);
                let fresh = from == start && rem >= max_moves;
                if rem < cost && !fresh {
                    continue; // MP paid up front (Civ 6), same rule as `flow`
                }
                steps.push((from, to));
            }
        }
        steps
    }

    /// Refresh the shared routing epoch and discard derived paths when a
    /// world write has made their static assumptions stale.
    pub(super) fn refresh_routing_cache_stamp(&self) -> u64 {
        // Cities grant naval passage but live beside the map, so fold their
        // count in with the tile epoch; the turn bounds any residual
        // staleness (a found-and-razed pair the same turn) to one turn.
        let stamp = vision_key(&[
            self.map.tiles.epoch(),
            self.turn as u64,
            self.cities.len() as u64,
        ]);
        let mut cache = self.routing.borrow_mut();
        if cache.stamp != stamp {
            cache.stamp = stamp;
            cache.zones.clear();
            cache.paths.clear();
            cache.reverse_fields.clear();
            cache.city_owner_key = None;
        }
        stamp
    }

    /// The region labeling for `class`, rebuilt lazily whenever the world
    /// stamp moves and shared by every unit of the class until then.
    pub(super) fn routing_zones(&self, class: TraversalClass) -> std::sync::Arc<Vec<u32>> {
        let stamp = self.refresh_routing_cache_stamp();
        {
            let cache = self.routing.borrow();
            if let Some((_, zones)) = cache.zones.iter().find(|(c, _)| *c == class) {
                return zones.clone();
            }
        }
        // Built outside the borrow: the flood only reads map and rules.
        let zones = self.kept_routing_zones(class);
        let mut cache = self.routing.borrow_mut();
        if cache.stamp == stamp && !cache.zones.iter().any(|(c, _)| *c == class) {
            cache.zones.push((class, zones.clone()));
        }
        zones
    }

    /// [`Self::routing_zones`] past a stamp change: the class's kept labels
    /// when nothing they were drawn from has moved, else what changed re-read,
    /// else the whole map. See [`KeptZones`].
    fn kept_routing_zones(&self, class: TraversalClass) -> std::sync::Arc<Vec<u32>> {
        let prior = self
            .routing
            .borrow()
            .kept
            .iter()
            .find(|kept| kept.class == class)
            .cloned();
        let kept = prior
            .and_then(|prior| self.refresh_kept_zones(prior))
            .unwrap_or_else(|| {
                let traversable = self.routing_traversable(class);
                let zones = self.label_routing_zones(&traversable);
                KeptZones {
                    class,
                    rules: Arc::clone(&self.rules),
                    chain: self.map.tiles.write_chain(),
                    cities: Arc::clone(self.city_by_pos.slots()),
                    traversable: Arc::new(traversable),
                    zones: Arc::new(zones),
                }
            });
        if Self::routing_zones_audit_enabled() {
            assert_eq!(
                *kept.zones,
                self.build_routing_zones(class),
                "CIVVIS_ROUTING_ZONES_AUDIT: kept {class:?} region labels differ from a fresh \
                 flood on turn {}",
                self.turn
            );
        }
        let zones = Arc::clone(&kept.zones);
        let mut cache = self.routing.borrow_mut();
        match cache.kept.iter_mut().find(|slot| slot.class == class) {
            Some(slot) => *slot = kept,
            None => cache.kept.push(kept),
        }
        zones
    }

    /// Take the region labels `probe` drew and this game can use as they
    /// stand: a planner that forks several probes from one game (each with a
    /// unit spawned for it) otherwise draws the same labels in every probe and
    /// drops them with it.
    ///
    /// Exact by construction. A labeling is taken only when it was drawn under
    /// this game's rules and at this grid's write chain, and
    /// [`Self::kept_routing_zones`] still checks the rules, the chain and the
    /// city slots before it answers from one, re-reading what moved; a
    /// labeling it cannot vouch for is drawn afresh, as it would have been.
    pub(crate) fn adopt_routing_zones_of(&self, probe: &Game) {
        let chain = self.map.tiles.write_chain();
        let drawn: Vec<KeptZones> = probe
            .routing
            .borrow()
            .kept
            .iter()
            .filter(|kept| kept.chain == chain && Arc::ptr_eq(&kept.rules, &self.rules))
            .cloned()
            .collect();
        let mut cache = self.routing.borrow_mut();
        for kept in drawn {
            match cache.kept.iter_mut().find(|slot| slot.class == kept.class) {
                Some(slot) => *slot = kept,
                None => cache.kept.push(kept),
            }
        }
    }

    /// `kept` brought up to the board, re-reading only the tiles written
    /// since and the tiles whose city changed. `None` when that cannot be
    /// told: another ruleset, another grid, or a write log that no longer
    /// reaches back to the kept chain.
    fn refresh_kept_zones(&self, mut kept: KeptZones) -> Option<KeptZones> {
        let grid = &self.map.tiles;
        let cities = self.city_by_pos.slots();
        if !Arc::ptr_eq(&kept.rules, &self.rules) || kept.traversable.len() != grid.len() {
            return None;
        }
        let chain = grid.write_chain();
        let mut stale = Vec::new();
        if kept.chain != chain {
            for position in grid.writes_since(kept.chain)? {
                if let Some(index) = grid.index_of(position) {
                    stale.push(index);
                }
            }
        }
        if !Arc::ptr_eq(&kept.cities, cities) {
            let span = kept.cities.len().max(cities.len());
            if span > grid.len() {
                return None;
            }
            for index in 0..span {
                if pos_map::CityIndex::names_a_city(kept.cities.get(index))
                    != pos_map::CityIndex::names_a_city(cities.get(index))
                {
                    stale.push(index);
                }
            }
        }
        let tiles = grid.values().as_slice();
        let mut moved = false;
        for index in stale {
            let fresh = self.class_can_traverse(kept.class, &tiles[index]) as u8;
            if kept.traversable[index] != fresh {
                Arc::make_mut(&mut kept.traversable)[index] = fresh;
                moved = true;
            }
        }
        if moved {
            kept.zones = Arc::new(self.label_routing_zones(&kept.traversable));
        }
        kept.chain = chain;
        kept.cities = Arc::clone(cities);
        Some(kept)
    }

    /// ⚠ DIAGNOSTIC ONLY. With `CIVVIS_ROUTING_ZONES_AUDIT` set, every region
    /// labeling [`KeptZones`] answers is flooded again from the whole map and
    /// compared, and a difference panics: the way to find an input
    /// `class_can_traverse` reads that the kept bits do not follow.
    fn routing_zones_audit_enabled() -> bool {
        static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *ENABLED.get_or_init(|| std::env::var_os("CIVVIS_ROUTING_ZONES_AUDIT").is_some())
    }

    /// Label every tile with its connected region under `class`, 0 for
    /// impassable, from the whole map: what [`KeptZones`] keeps.
    pub(super) fn build_routing_zones(&self, class: TraversalClass) -> Vec<u32> {
        self.label_routing_zones(&self.routing_traversable(class))
    }

    /// `class_can_traverse` of every tile, in map order.
    fn routing_traversable(&self, class: TraversalClass) -> Vec<u8> {
        // ⚠ #2309 moved `improvements[name].effects["passage"]` behind
        // `Game::passage_improvements`, which builds a table over the whole
        // improvement list and keeps it for the memo scope — and *rebuilds it
        // per call* when there is no scope to keep it in. That is the right
        // trade for the movement flood, which always has one, and the wrong
        // one here: this sweep asks `class_can_traverse` for every tile on the
        // map with no scope open, so an improved tile paid a lookup per
        // improvement in the ruleset instead of one. Opening a scope over the
        // sweep is all it needs; the guard borrows the world immutably, so the
        // flood below cannot see a table it did not build.
        let _memo = self.query_memo();
        // The flood visits a tile once as a seed or neighbor and may inspect
        // it many more times from adjacent frontier tiles. Evaluate the
        // static terrain/domain predicate once per tile, then let the BFS
        // read the dense result. This preserves map-order labels while
        // avoiding repeated ruleset and city-passage lookups on Ludicrous
        // maps.
        self.map
            .tiles
            .values()
            .map(|tile| self.class_can_traverse(class, tile) as u8)
            .collect()
    }

    /// Connected regions over `traversable`: a breadth-first flood in map
    /// order keeps labels deterministic, though only label *equality* ever
    /// matters.
    fn label_routing_zones(&self, traversable: &[u8]) -> Vec<u32> {
        let mut zones = vec![0u32; self.map.tiles.len()];
        let mut label = 0u32;
        let mut queue = VecDeque::new();
        for index in 0..self.map.tiles.len() {
            if zones[index] != 0 {
                continue;
            }
            if traversable[index] == 0 {
                continue;
            }
            label += 1;
            zones[index] = label;
            queue.push_back(index);
            while let Some(cur_index) = queue.pop_front() {
                let neighbors = self.map.neighbor_indices(cur_index);
                for &neighbor_index in neighbors.as_slice() {
                    let slot = neighbor_index as usize;
                    if zones[slot] == 0 && traversable[slot] != 0 {
                        zones[slot] = label;
                        queue.push_back(slot);
                    }
                }
            }
        }
        zones
    }

    /// The reverse route field `route_step_to_any` walks: for every tile, the
    /// number of route steps from it to the nearest of `goals` (`i32::MAX`
    /// where none is reachable), cached per traversal class, territory access
    /// and goal set within the routing epoch.
    pub(super) fn reverse_goal_distance<S: std::hash::BuildHasher>(
        &self,
        uid: u32,
        goals: &HashSet<Pos, S>,
        zones: &[u32],
    ) -> Option<Arc<Vec<i32>>> {
        let _memo = self.query_memo();
        let unit = self.units.get(&uid)?;
        let territory_access = self.unit_territory_access(unit);
        let access_key = self.route_access_key(unit, territory_access.as_slice());
        let class = self.traversal_class(uid);
        let mut ordered_goals: Vec<Pos> = goals.iter().copied().collect();
        ordered_goals.sort_unstable();
        let goals = Arc::new(ordered_goals);
        let stamp = self.refresh_routing_cache_stamp();

        let cached = {
            let routing = self.routing.borrow();
            routing
                .reverse_fields
                .iter()
                .find(|field| {
                    field.class == class
                        && field.access_key == access_key
                        && field.goals.as_slice() == goals.as_slice()
                })
                .map(|field| field.distance.clone())
        };
        let distance = match cached {
            Some(distance) => distance,
            None => {
                let distance = Arc::new(self.build_reverse_flow_field(
                    uid,
                    class,
                    territory_access.as_slice(),
                    goals.as_slice(),
                    zones,
                ));
                let mut routing = self.routing.borrow_mut();
                if routing.stamp == stamp {
                    routing.reverse_fields.retain(|field| {
                        !(field.class == class
                            && field.access_key == access_key
                            && field.goals.as_slice() == goals.as_slice())
                    });
                    if routing.reverse_fields.len() >= MAX_REVERSE_FLOW_FIELDS {
                        routing.reverse_fields.remove(0);
                    }
                    routing.reverse_fields.push(ReverseFlowField {
                        class,
                        access_key,
                        goals,
                        distance: distance.clone(),
                    });
                }
                distance
            }
        };
        Some(distance)
    }

    /// `march-uses-its-moves`: every tile `uid` can stop on this turn that
    /// has a route to `goals`, with the route steps from it to the nearest
    /// goal (read on the reverse field [`Game::route_step_to_any`] walks) and
    /// the movement left on arriving, nearest first, then most movement left,
    /// then position. The first value is the start tile's own step count.
    ///
    /// `None` wherever `route_step_to_any` declines before reading its field,
    /// for a unit that moves as a formation, and for one without movement.
    #[allow(clippy::type_complexity)]
    pub(crate) fn march_reach_toward_any<S: std::hash::BuildHasher>(
        &self,
        uid: u32,
        goals: &HashSet<Pos, S>,
    ) -> Option<(i32, Vec<(Pos, i32, f64)>)> {
        if goals.is_empty() {
            return None;
        }
        let unit = self.units.get(&uid)?;
        if unit.linked_to.is_some() || unit.moves_left <= 0.0 {
            return None;
        }
        let zones = self.routing_zones(self.traversal_class(uid));
        let start = unit.pos;
        let start_index = self.map.tiles.index_of(start)?;
        let start_zone = zones[start_index];
        if start_zone == 0
            || goals.contains(&start)
            || self.formation_movement_locked_by_zoc(uid)
            || !goals
                .iter()
                .any(|p| self.map.tiles.index_of(*p).map_or(0, |i| zones[i]) == start_zone)
        {
            return None;
        }
        let _memo = self.query_memo();
        let distance = self.reverse_goal_distance(uid, goals, &zones)?;
        let start_steps = distance[start_index];
        if start_steps == i32::MAX {
            return None;
        }
        let mut reach: Vec<(Pos, i32, f64)> = self
            .flow(uid, start, unit.moves_left)
            .into_iter()
            .filter(|(pos, _)| *pos != start && self.can_stop(uid, *pos))
            .filter_map(|(pos, left)| {
                let steps = distance[self.map.tiles.index_of(pos)?];
                (steps != i32::MAX).then_some((pos, steps, left))
            })
            .collect();
        reach.sort_by_shared(|a, b| {
            a.1.cmp(&b.1)
                .then_with(|| b.2.total_cmp(&a.2))
                .then_with(|| a.0.cmp(&b.0))
        });
        Some((start_steps, reach))
    }

    /// Build a multi-source distance field by walking route edges backwards
    /// from every valid goal. Interior route edges are symmetric: after the
    /// static traversal zone has accepted a tile, the future-segment gate is
    /// only territory/city ownership on the destination. The live unit still
    /// validates its selected first edge with `can_enter` below.
    fn build_reverse_flow_field(
        &self,
        uid: u32,
        class: TraversalClass,
        territory_access: &[bool],
        goals: &[Pos],
        zones: &[u32],
    ) -> Vec<i32> {
        const UNREACHED: i32 = i32::MAX;
        let mut distance = vec![UNREACHED; self.map.tiles.len()];
        let map_tiles = self.map.tiles.values().as_slice();
        let owner = self.units[&uid].owner;
        let city_slots = self.city_by_pos.slots().as_slice();
        let mut queue = VecDeque::new();
        for &goal in goals {
            let Some(index) = self.map.tiles.index_of(goal) else {
                continue;
            };
            if zones[index] == 0
                || distance[index] != UNREACHED
                || !self.can_path_through_known_traversable(uid, goal, territory_access)
            {
                continue;
            }
            distance[index] = 0;
            queue.push_back(index);
        }

        while let Some(current_index) = queue.pop_front() {
            let next_distance = distance[current_index].saturating_add(1);
            let neighbors = self.map.neighbor_indices(current_index);
            for &neighbor_index in neighbors.as_slice() {
                let index = neighbor_index as usize;
                let predecessor = map_tiles[index].pos;
                if distance[index] != UNREACHED || zones[index] == 0 {
                    continue;
                }
                // `class` is passed explicitly so a field cannot silently use
                // a changed unit traversal answer while its owning memo is
                // still active. The zone already came from this class; the
                // assertion documents that invariant for debug builds.
                debug_assert!(self.class_can_traverse(class, &self.map.tiles[&predecessor]));
                debug_assert_eq!(
                    self.can_path_through_index(owner, index, territory_access, city_slots),
                    self.can_path_through_known_traversable(uid, predecessor, territory_access)
                );
                if !self.can_path_through_index(owner, index, territory_access, city_slots) {
                    continue;
                }
                distance[index] = next_distance;
                queue.push_back(index);
            }
        }
        distance
    }

    pub(super) fn flow(&self, uid: u32, start: Pos, moves: f64) -> Vec<(Pos, f64)> {
        self.flow_past(uid, start, moves, false)
    }

    /// `flow`, optionally reading the board as if the tiles in the way were
    /// empty. See [`Game::entry_at`]: nothing the rules decide uses that,
    /// only the range a watcher is shown for somebody else's unit.
    ///
    /// ⚠ The result is every tile this movement can **occupy or cross**, not
    /// every tile it may finish on: a tile held by one of the unit's own units
    /// on the same stacking layer is walked through and never landed on. Ask
    /// [`Game::can_stop`] before offering one of these as a destination —
    /// [`Game::reachable`] is the filtered form.
    pub(super) fn flow_past_into<O>(
        &self,
        uid: u32,
        start: Pos,
        moves: f64,
        through_units: bool,
        output: &mut O,
    ) where
        O: MovementFloodOutput<f64>,
    {
        if self.formation_movement_locked_by_zoc(uid) {
            return;
        }
        let _memo = self.query_memo();
        self.relax_movement_into(
            uid,
            start,
            moves,
            self.neighbor_passer(uid, through_units),
            |_, _| {}, // nobody asks this flood for the walk
            output,
        );
    }

    pub(super) fn flow_past(
        &self,
        uid: u32,
        start: Pos,
        moves: f64,
        through_units: bool,
    ) -> Vec<(Pos, f64)> {
        // Every caller walks the flood in map order and none asks it for one
        // tile, so it is a list sorted by position: the same pairs in the same
        // order the ordered map it used to be iterated, without a tree node
        // allocated for every tile reached. The flood reaches each tile once.
        let mut best = Vec::new();
        self.flow_past_into(uid, start, moves, through_units, &mut best);
        best.sort_unstable_by_key_shared(|(pos, _)| *pos);
        best
    }
}

/// Only strike forecasts can discard exhausted arrivals. Their caller uses
/// the union of all targets, so an arrival discovered later with movement
/// left can be appended in that later position. An approach stopped by a
/// zone of control still keeps its remaining movement for a blow.
struct StrikeStands<'a> {
    game: &'a Game,
    uid: u32,
    start: Pos,
    stands: &'a mut Vec<(Pos, f64)>,
}

impl MovementFloodOutput<(f64, bool)> for StrikeStands<'_> {
    const NEEDS_MOVEMENT_LEFT: bool = true;

    fn reserve_reached(&mut self, count: usize) {
        self.stands.reserve(count.saturating_sub(1));
    }

    fn push_reached(&mut self, pos: Pos, (kept, _): (f64, bool)) {
        if pos != self.start && kept > 0.0 && self.game.can_stop(self.uid, pos) {
            self.stands.push((pos, kept));
        }
    }
}

#[cfg(test)]
mod arrival_budget_tests;

#[cfg(test)]
mod kept_zones_tests;

#[cfg(test)]
mod threat_reach_tests;
