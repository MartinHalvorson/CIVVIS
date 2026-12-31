//! Where an explorer goes next: [`BasicAi::exploration_goal`].
//!
//! [`Fog`] knows which unseen tiles the unit may aim at and finds the nearest of them.
//! [`Worth`] ranks them.

use super::super::scout_inference::RivalFrontierContext;
use super::*;
use crate::explored_set::ExploredSet;
use crate::fast_map::{FastMap, FastSet};
use crate::game::{MovementTables, TraversalClass};
use crate::world::Ruler;
use crate::world::{TileBits, Topology, WorldMap};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// What the empire has seen of a flat map, one row of bits at a time.
#[derive(Clone, Copy)]
struct SeenRows<'a> {
    bits: &'a [u64],
    width: i32,
    height: i32,
    wraps: bool,
}

/// The lowest `count` bits.
fn low_bits(count: i32) -> u128 {
    if count >= 128 {
        u128::MAX
    } else {
        (1 << count) - 1
    }
}

impl<'a> SeenRows<'a> {
    /// `None` for a globe, and for a map that is larger than the table.
    fn of(map: &WorldMap, seen: &'a ExploredSet) -> Option<Self> {
        let flat = map.sphere().is_none()
            && matches!(map.topology, Topology::Cylinder | Topology::Rectangle)
            && map.tiles.is_complete_dense()
            && map.tiles.slot_slice().len() == (map.width * map.height) as usize;
        let fits = (1..=128).contains(&map.width) && (1..=256).contains(&map.height);
        (flat && fits).then(|| SeenRows {
            bits: seen.inline_offset_bits(),
            width: map.width,
            height: map.height,
            wraps: map.topology.wraps_east_west(),
        })
    }

    fn row(self, row: i32) -> u128 {
        let word = |at: usize| u128::from(self.bits.get(at).copied().unwrap_or(0));
        let first = (row as usize) << 1;
        word(first) | (word(first + 1) << 64)
    }

    /// The bits of the `len` columns that start at `from`, which may lie off the map.
    fn span(self, from: i32, len: i32) -> u128 {
        if self.wraps {
            let from = if (0..self.width).contains(&from) {
                from
            } else {
                from.rem_euclid(self.width)
            };
            let before_the_seam = self.width - from;
            if len <= before_the_seam {
                low_bits(len) << from
            } else {
                (low_bits(before_the_seam) << from) | low_bits(len - before_the_seam)
            }
        } else {
            let (from, to) = (from.max(0), (from + len).min(self.width));
            if from < to {
                low_bits(to - from) << from
            } else {
                0
            }
        }
    }

    /// How many unseen tiles lie within `sight` of `target`. `None` where that disk would
    /// meet itself around the map.
    fn unseen_within(self, sight: i32, target: Pos) -> Option<usize> {
        if sight < 0 || (self.wraps && self.width <= sight * 2) {
            return None;
        }
        let mut unseen = 0;
        for dr in (-sight).max(-target.1)..=sight.min(self.height - 1 - target.1) {
            let row = target.1 + dr;
            let first = (-sight).max(-sight - dr);
            let last = sight.min(sight - dr);
            let columns = self.span(target.0 + first + (row >> 1), last - first + 1);
            unseen += (columns & !self.row(row)).count_ones() as usize;
        }
        Some(unseen)
    }
}

/// Unseen tiles that the unit may aim at.
#[derive(Default)]
struct Frontier {
    tiles: Vec<Pos>,
    /// How far away the nearest one is.
    nearest: Option<i32>,
}

impl Frontier {
    /// Those of `found` that are at most `beyond` rings farther than the nearest.
    fn within(found: Vec<(i32, Pos)>, beyond: i32) -> Self {
        let Some(nearest) = found.iter().map(|(distance, _)| *distance).min() else {
            return Self::default();
        };
        let near = found.into_iter().filter(|(d, _)| *d <= nearest + beyond);
        Self {
            tiles: near.map(|(_, pos)| pos).collect(),
            nearest: Some(nearest),
        }
    }
}

/// The open tiles of a search that comes by them in no order of distance.
struct Nearby<'a> {
    fog: &'a Fog<'a>,
    beyond: i32,
    found: Vec<(i32, Pos)>,
    nearest: i32,
}

impl<'a> Nearby<'a> {
    fn new(fog: &'a Fog<'a>, beyond: i32) -> Self {
        Self {
            fog,
            beyond,
            found: Vec::new(),
            nearest: i32::MAX,
        }
    }

    /// The farthest that a tile may lie and still belong to the frontier.
    fn reach(&self) -> i32 {
        self.nearest.saturating_add(self.beyond)
    }

    /// Ask an unseen tile how far it is, and only if that is near enough whether it is open.
    #[inline]
    fn ask(&mut self, index: usize, pos: Pos) {
        let distance = self.fog.distance(pos);
        if 0 < distance && distance <= self.reach() && self.fog.may_aim_at(index, pos) {
            self.nearest = self.nearest.min(distance);
            self.found.push((distance, pos));
        }
    }

    fn frontier(self) -> Frontier {
        Frontier::within(self.found, self.beyond)
    }
}

fn rulers<'a>(g: &'a Game, spots: &[Pos]) -> Vec<Ruler<'a>> {
    spots.iter().map(|spot| g.map.ruler(*spot)).collect()
}

fn any_within(spots: &[Ruler<'_>], pos: Pos, radius: i32) -> bool {
    spots.iter().any(|spot| spot.reaches(pos, radius))
}

/// Rings around an explorer that hold more than this part of a globe, and no goal, are not
/// widened any further.
const RINGS_BEFORE_THE_LIST: usize = 16;

/// The unseen part of the map, as one unit may enter it.
struct Fog<'a> {
    g: &'a Game,
    origin: Pos,
    from_origin: Ruler<'a>,
    seen: &'a ExploredSet,
    rows: Option<SeenRows<'a>>,
    class: Option<TraversalClass>,
    tables: &'a MovementTables,
    dry_only: bool,
    /// Goals that the host does not walk this unit to.
    dead: &'a FastSet<Pos>,
    /// Enemy soldiers in sight.
    threats: &'a [Ruler<'a>],
    /// The goals of our other explorers.
    reserved: &'a [Ruler<'a>],
}

impl Fog<'_> {
    fn distance(&self, pos: Pos) -> i32 {
        self.from_origin.to(pos)
    }

    /// Whether the unit may aim at the unseen tile `pos`.
    #[inline]
    fn may_aim_at(&self, index: usize, pos: Pos) -> bool {
        let tile = &self.g.map.tiles.values().as_slice()[index];
        let near = |spots, radius| any_within(spots, pos, radius);
        (self.dead.is_empty() || !self.dead.contains(&pos))
            && self.class.is_some_and(|class| {
                self.g
                    .class_can_enter_index(self.tables, class, index, tile)
            })
            && (!self.dry_only || !self.tables.is_water(tile))
            && !near(self.reserved, EXPLORE_COMMIT_SEPARATION)
            && !near(self.threats, EXPLORE_COMMIT_THREAT_RADIUS)
    }

    #[inline]
    fn is_open(&self, index: usize, pos: Pos) -> bool {
        !self.seen.contains(&pos) && self.may_aim_at(index, pos)
    }

    /// The open tiles among those that a charted walk reaches.
    fn charted(&self, walks: &FastMap<Pos, i32>, beyond: i32) -> Frontier {
        let tiles = &self.g.map.tiles;
        let open = walks.keys().copied().filter(|pos| {
            let index = tiles.index_of(*pos);
            index.is_some_and(|index| self.is_open(index, *pos))
        });
        let found = open.map(|pos| (self.distance(pos), pos));
        Frontier::within(found.filter(|(d, _)| *d >= 1).collect(), beyond)
    }

    /// The open tiles on the first ring that has one, and on `beyond` more rings.
    fn nearest(&self, beyond: i32) -> Frontier {
        // A deep search nearly always reaches around the map, where the rows give up.
        let rows = self
            .rows
            .filter(|_| beyond < EXPLORE_CONTACT_SWEEP_LOOKAHEAD);
        rows.and_then(|rows| self.nearest_by_rows(rows, beyond))
            .unwrap_or_else(|| self.nearest_by_rings(beyond))
    }

    /// `None` where the search would reach around the map: a ring counts a tile there by its
    /// longer way as well.
    fn nearest_by_rows(&self, rows: SeenRows, beyond: i32) -> Option<Frontier> {
        let here = self.origin.1;
        if !(0..rows.height).contains(&here) {
            return None;
        }
        let slots = self.g.map.tiles.slot_slice();
        let tiles = self.g.map.tiles.values().as_slice();
        let mut nearby = Nearby::new(self, beyond);
        for away in 0..=here.max(rows.height - 1 - here) {
            if away > nearby.reach() {
                break;
            }
            for row in [here - away, here + away] {
                if !(0..rows.height).contains(&row) {
                    continue;
                }
                let mut unseen = !rows.row(row) & low_bits(rows.width);
                while unseen != 0 {
                    let column = unseen.trailing_zeros() as i32;
                    unseen &= unseen - 1;
                    let index = slots[(row * rows.width + column) as usize] as usize;
                    nearby.ask(index, tiles[index].pos);
                }
                if away == 0 {
                    break;
                }
            }
        }
        let meets_itself = rows.wraps && nearby.reach().saturating_mul(2) >= rows.width;
        (nearby.found.is_empty() || !meets_itself).then(|| nearby.frontier())
    }

    /// The same from the list of all tiles, for a globe: its rings show each tile once.
    fn nearest_by_list(&self, beyond: i32) -> Frontier {
        let mut nearby = Nearby::new(self, beyond);
        for (index, tile) in self.g.map.tiles.values().enumerate() {
            if !self.seen.contains(&tile.pos) {
                nearby.ask(index, tile.pos);
            }
        }
        nearby.frontier()
    }

    fn nearest_by_rings(&self, beyond: i32) -> Frontier {
        let map = &self.g.map;
        let flat = matches!(map.topology, Topology::Cylinder | Topology::Rectangle);
        let mut globe = map
            .sphere()
            .and_then(|sphere| sphere.outward_ring_search(self.origin));
        let mut frontier = Frontier::default();
        let mut examined = 0;
        let mut radius = 1;
        while examined < map.tiles.len() {
            // Late in a game the rings lead over thousands of seen tiles to the last fog, or to
            // none that this unit can enter. One pass over the list of tiles finds the same.
            let far = examined > map.tiles.len() / RINGS_BEFORE_THE_LIST;
            if globe.is_some() && far && frontier.tiles.is_empty() {
                return self.nearest_by_list(beyond);
            }
            let tiles = &mut frontier.tiles;
            let mut visit = |pos: Pos| {
                let index = map.tiles.index_of(pos);
                if index.is_some_and(|index| self.is_open(index, pos)) {
                    tiles.push(pos);
                }
            };
            let count = if let Some(search) = &mut globe {
                search.visit_next_ring(visit)
            } else if flat {
                self.visit_flat_ring(radius, visit)
            } else {
                let ring = self.g.wring(self.origin, radius);
                ring.iter().for_each(|pos| visit(*pos));
                ring.len()
            };
            if count == 0 {
                break;
            }
            examined += count;
            if !frontier.tiles.is_empty() {
                frontier.nearest.get_or_insert(radius);
            }
            if frontier
                .nearest
                .is_some_and(|nearest| radius >= nearest + beyond)
            {
                break;
            }
            radius += 1;
        }
        frontier
    }

    /// Show `visit` each tile of the ring once, and count them. On a map that wraps, a wide
    /// ring crosses itself.
    fn visit_flat_ring(&self, radius: i32, mut visit: impl FnMut(Pos)) -> usize {
        let map = &self.g.map;
        let crosses_itself = map.topology.wraps_east_west() && radius * 2 >= map.width;
        let mut visited = crosses_itself.then(|| TileBits::with_capacity(map.tiles.len()));
        let mut count = 0;
        let mut cell = |dq: i32, dr: i32| {
            let pos = map.folded((self.origin.0 + dq, self.origin.1 + dr));
            let Some(index) = map.tiles.index_of(pos) else {
                return;
            };
            if let Some(visited) = &mut visited {
                if visited.contains(index) {
                    return;
                }
                visited.insert(index);
            }
            count += 1;
            visit(pos);
        };
        let (top, bottom) = (-self.origin.1, map.height - 1 - self.origin.1);
        for dq in -radius..=radius {
            let first = (-radius).max(-dq - radius);
            let last = radius.min(radius - dq);
            if dq.abs() == radius {
                (first.max(top)..=last.min(bottom)).for_each(|dr| cell(dq, dr));
            } else {
                let on_map = [first, last]
                    .into_iter()
                    .filter(|dr| (top..=bottom).contains(dr));
                on_map.for_each(|dr| cell(dq, dr));
            }
        }
        count
    }
}

/// The directions of goals that this unit could not be walked to. See
/// `EXPLORE_FAILED_BEARING_PENALTY`.
struct FailedBearings(Vec<(f64, f64)>);

impl FailedBearings {
    fn of(fog: &Fog) -> Self {
        // The stored coordinates of a globe carry no direction.
        if fog.g.map.sphere().is_some() {
            return Self(Vec::new());
        }
        let far = fog
            .dead
            .iter()
            .filter(|pos| fog.g.wdist(fog.origin, **pos) >= EXPLORE_FAILED_BEARING_MIN_DISTANCE);
        Self(
            far.filter_map(|pos| Self::heading(&fog.g.map, fog.origin, *pos))
                .collect(),
        )
    }

    fn heading(map: &WorldMap, from: Pos, to: Pos) -> Option<(f64, f64)> {
        let mut delta = (to.0 - from.0, to.1 - from.1);
        if map.topology.wraps_east_west() {
            for shift in [-map.width, map.width] {
                let wrapped = (delta.0 + shift, delta.1);
                if crate::hex::distance((0, 0), wrapped) < crate::hex::distance((0, 0), delta) {
                    delta = wrapped;
                }
            }
        }
        let x = delta.0 as f64 + delta.1 as f64 / 2.0;
        let y = delta.1 as f64 * 0.866;
        let length = (x * x + y * y).sqrt();
        (length > 0.0).then_some((x / length, y / length))
    }

    fn penalty(&self, fog: &Fog, target: Pos) -> i32 {
        if self.0.is_empty() {
            return 0;
        }
        let heading = Self::heading(&fog.g.map, fog.origin, target);
        let failed = heading.is_some_and(|to| {
            let mut bearings = self.0.iter();
            bearings.any(|failed| failed.0 * to.0 + failed.1 * to.1 >= 0.5)
        });
        if failed {
            EXPLORE_FAILED_BEARING_PENALTY
        } else {
            0
        }
    }
}

/// How much a tile of the frontier is worth to an explorer.
struct Worth<'a> {
    ai: &'a BasicAi,
    fog: &'a Fog<'a>,
    pid: usize,
    sight: i32,
    home: Option<Pos>,
    /// The continent of the capital, for a ship that looks for another.
    island: Option<&'a TileBits>,
    charted: Option<&'a FastMap<Pos, i32>>,
    bearings: FailedBearings,
    /// Where the charted land suggests a rival. A ship that looks for land goes without.
    rivals: Option<RivalFrontierContext<'a>>,
}

/// What a goal is judged by: foreign land to set foot on, then what the unit would learn.
/// Between equals the one farther from home wins, so that explorers fan out, and then the one
/// nearer the unit.
type Rank = (usize, i32, i32, Reverse<i32>, Reverse<Pos>);

impl Worth<'_> {
    /// The rank of `target` if the ground around it looked as much like a rival's as can be.
    fn at_most(&self, target: Pos) -> Rank {
        let g = self.fog.g;
        let landfall = self.island.map_or(0, |home| {
            self.ai
                .island_landfall_value_with_sight(g, self.pid, self.sight, target, home)
        });
        let reveals = self.reveals(target) as i32;
        let learns = self.rivals.as_ref().map_or(reveals, |rivals| {
            reveals * 4
                + rivals.prior_at_most(g, target)
                + BasicAi::charted_fog_bonus(g, self.charted, self.home, target)
                - self.bearings.penalty(self.fog, target)
        });
        let from_home = self.home.map_or(0, |home| g.wdist(home, target));
        let walk = self.fog.distance(target);
        (landfall, learns, from_home, Reverse(walk), Reverse(target))
    }

    /// The rank of the target that `at_most` ranks so.
    fn exactly(&self, at_most: Rank) -> Rank {
        let (landfall, learns, from_home, walk, Reverse(target)) = at_most;
        let excess = self.rivals.as_ref().map_or(0, |rivals| {
            let g = self.fog.g;
            rivals.prior_at_most(g, target) - rivals.prior(g, self.pid, target)
        });
        debug_assert!(excess >= 0);
        (landfall, learns - excess, from_home, walk, Reverse(target))
    }

    /// The targets, best first. The ground around one is looked at only when nothing else
    /// could rank above it.
    fn best_first(&self, targets: Vec<Pos>) -> impl Iterator<Item = Pos> + '_ {
        let at_most = targets.into_iter().map(|pos| (self.at_most(pos), false));
        let mut ranks: BinaryHeap<(Rank, bool)> = at_most.collect();
        std::iter::from_fn(move || loop {
            let (rank, exact) = ranks.pop()?;
            if exact {
                let Reverse(target) = rank.4;
                return Some(target);
            }
            ranks.push((self.exactly(rank), true));
        })
    }

    fn reveals(&self, target: Pos) -> usize {
        let slowly =
            || BasicAi::frontier_reveal_value_with_sight(self.fog.g, self.pid, self.sight, target);
        let rows = self.fog.rows;
        let Some(unseen) = rows.and_then(|rows| rows.unseen_within(self.sight, target)) else {
            return slowly();
        };
        debug_assert_eq!(unseen, slowly());
        unseen
    }
}

impl BasicAi {
    /// Choose an unexplored target for a reconnaissance unit.
    ///
    /// The frozen controllers take the nearest fog. With `explore_commit` the unit looks some
    /// rings beyond that, aims at the tile that uncovers the most, and keeps its goal until
    /// it is reached or spoiled. A Scout so opens a new region instead of shaving the edge of
    /// the same one, and meets other civilizations earlier.
    pub(in crate::ai) fn exploration_goal(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        dry_only: bool,
    ) -> Option<Pos> {
        let origin = g.units[&uid].pos;
        let dead = self.dead_explore_targets(g, uid);
        let (cities, home) = self.explorer_home(g, pid);
        let opening = self.garrison_under_fire
            && cities <= 2
            && advanced::AdvancedAi::early_archers_window_open(g, pid);
        let wary = (self.explore_commit || opening) && !g.players[pid].is_barbarian;
        let threats = if wary {
            Self::enemy_soldiers_in_sight(g, pid)
        } else {
            Vec::new()
        };

        // A natural wonder close to home comes before every other goal: see `wonder_ring_recon`.
        let mut reserved = None;
        if self.wonder_ring_recon || opening {
            let reserved = reserved.insert(self.reserved_explore_goals(g, pid, uid));
            let goal = if opening {
                self.wonder_ring_goal_2(g, pid, uid, dry_only, &dead, &threats, reserved)
            } else {
                self.wonder_ring_goal(g, pid, uid, dry_only, &dead, &threats, reserved)
            };
            if let Some(goal) = goal {
                self.commit_to_explore(g, uid, goal);
                return Some(goal);
            }
        }
        let threats = rulers(g, &threats);
        let spoiled = |goal: Pos| {
            dead.contains(&goal) || any_within(&threats, goal, EXPLORE_COMMIT_THREAT_RADIUS)
        };
        if let Some(goal) = self.held_explore_goal(g, pid, uid, dry_only, spoiled) {
            return Some(goal);
        }
        // EXPERIMENT, arm 258: see `advanced/x_gap_search.rs`.
        if let Some(goal) = advanced::AdvancedAi::x_scout_gap(g, pid, uid) {
            self.commit_to_explore(g, uid, goal);
            return Some(goal);
        }

        let island = self.explorer_home_landmass(g, pid, uid, dry_only);
        let reserved = reserved.unwrap_or_else(|| self.reserved_explore_goals(g, pid, uid));
        let reserved = rulers(g, &reserved);
        let seen = &g.players[pid].explored;
        let fog = Fog {
            g,
            origin,
            from_origin: g.map.ruler(origin),
            seen,
            rows: SeenRows::of(&g.map, seen),
            class: g.unit_traversal(uid),
            tables: g.movement_tables(),
            dry_only,
            dead: &dead,
            threats: &threats,
            reserved: &reserved,
        };
        // Only the live game reports the goals that it does not walk to, and so can send a
        // Scout across a continent while there are city-states to meet.
        let contact_sweep = self.explore_commit
            && self.explore_dead_targets
            && g.rules.units[g.units[&uid].kind].promotion_class == "recon"
            && Self::city_state_contacts_remain(g, pid);
        let looks_ahead = self.explore_commit || island.is_some();
        let beyond = match (contact_sweep, looks_ahead) {
            (true, _) => EXPLORE_CONTACT_SWEEP_LOOKAHEAD,
            (false, true) => EXPLORE_COMMIT_LOOKAHEAD,
            (false, false) => 0,
        };
        let _memo = g.movement_query_memo();
        let walks = match island {
            Some(_) => None,
            None => self.charted_fog_frontier(g, pid, uid),
        };
        let charted = walks
            .as_ref()
            .map(|walks| (walks, fog.charted(walks, beyond)));
        let (walks, frontier) = match charted.filter(|(_, near)| near.nearest.is_some()) {
            Some((walks, near)) => (Some(walks), near),
            None => (None, fog.nearest(beyond)),
        };
        if !looks_ahead {
            let tiles = frontier.tiles.into_iter();
            return tiles.min_by_key(|target| (fog.distance(*target), *target));
        }
        let nearest = frontier.nearest?;
        let rivals = (contact_sweep || island.is_none())
            .then(|| RivalFrontierContext::new(g, pid, uid, home, fog.rows.map(|rows| rows.bits)));
        let worth = Worth {
            ai: self,
            fog: &fog,
            pid,
            sight: g.unit_sight(uid),
            home,
            island: island.as_ref(),
            charted: walks,
            bearings: FailedBearings::of(&fog),
            rivals,
        };
        let goal = if contact_sweep {
            Self::best_reachable_fog(&worth, uid, frontier.tiles, nearest)?
        } else {
            worth.best_first(frontier.tiles).next()?
        };
        self.commit_to_explore(g, uid, goal);
        if self.explore_commit {
            if let Some(walk) = walks.and_then(|walks| walks.get(&goal)) {
                think!(self.journal, Military, Detail,
                       "{} {uid} aims at the fog at {goal:?}", g.units[&uid].kind;
                       "a charted walk of {walk} reaches it, {} from home, and it uncovers \
                        {} tiles",
                       home.map_or(0, |home| g.wdist(home, goal)),
                       Self::frontier_reveal_value(g, pid, uid, goal);
                       goal);
            }
        }
        Some(goal)
    }

    /// The best goal of a long search to which a route leads. When the first ones are all
    /// barred, by a closed border for example, the best one close by will do.
    fn best_reachable_fog(worth: &Worth, uid: u32, tiles: Vec<Pos>, nearest: i32) -> Option<Pos> {
        let fog = worth.fog;
        let mut unreachable = None;
        let mut leads_there = |target: Pos| {
            let step = fog
                .g
                .route_step_with_unreachable(uid, target, 0, &mut unreachable);
            step.is_some()
        };
        let mut ranked = worth.best_first(tiles);
        let mut barred = Vec::new();
        for target in ranked.by_ref().take(EXPLORE_CONTACT_SWEEP_ROUTE_PROBES) {
            if leads_there(target) {
                return Some(target);
            }
            barred.push(target);
        }
        let close = nearest + EXPLORE_COMMIT_LOOKAHEAD;
        let mut ranked = barred.into_iter().chain(ranked);
        ranked.find(|target| fog.distance(*target) <= close)
    }

    /// The goals to which the host has not walked this unit, for as long as that counts. See
    /// `explore_dead_targets`.
    fn dead_explore_targets(&self, g: &Game, uid: u32) -> FastSet<Pos> {
        if !self.explore_dead_targets {
            return FastSet::default();
        }
        let dead = self.explore_dead.borrow();
        let dead = dead.get(&uid).into_iter().flatten();
        dead.filter(|(_, expiry)| **expiry > g.turn)
            .map(|(pos, _)| *pos)
            .collect()
    }

    /// How many cities the empire has, and where its Palace is, or else its oldest city.
    /// Only a unit that commits to its goals asks for the second.
    fn explorer_home(&self, g: &Game, pid: usize) -> (usize, Option<Pos>) {
        let mut found = (0, None);
        g.cities.with_ids_for_owner(pid, |cids| {
            found.0 = cids.len();
            if self.explore_commit {
                let cities = cids.iter().filter_map(|cid| g.cities.get(cid));
                let home = cities.min_by_key(|city| (!g.city_has_palace(city), city.id));
                found.1 = home.map(|city| city.pos);
            }
        });
        found
    }

    /// The soldiers of everyone at war with `pid`, as far as the empire sees them now.
    fn enemy_soldiers_in_sight(g: &Game, pid: usize) -> Vec<Pos> {
        let enemies = g.war_mask_cached(pid);
        if enemies == Some(0) {
            return Vec::new();
        }
        let visible = g.player_vision_frame(pid);
        let in_sight = |unit: &&crate::game::Unit| {
            g.sees(&visible, unit.pos) && g.rules.units[unit.kind].class == "military"
        };
        let Some(mut enemies) = enemies else {
            let units = g.units.values();
            let hostile = units.filter(|u| u.owner != pid && g.is_at_war(pid, u.owner));
            return hostile.filter(in_sight).map(|unit| unit.pos).collect();
        };
        let by_owner = g.units.by_owner_arc();
        let mut soldiers = Vec::new();
        while enemies != 0 {
            let enemy = enemies.trailing_zeros() as usize;
            enemies &= enemies - 1;
            let units = by_owner.get(enemy).into_iter().flatten();
            let units = units.map(|uid| &g.units[uid]);
            soldiers.extend(units.filter(in_sight).map(|unit| unit.pos));
        }
        soldiers
    }

    /// The goal that this unit already walks to, while it is still worth the walk. See
    /// `explore_commit`.
    fn held_explore_goal(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        dry_only: bool,
        spoiled: impl Fn(Pos) -> bool,
    ) -> Option<Pos> {
        if !self.explore_commit {
            return None;
        }
        let (goal, since) = self.explore_goal.borrow().get(&uid).copied()?;
        let is_dry = |pos: Pos| g.map.get(pos).is_some_and(|tile| !g.rules.is_water(tile));
        let wanted = g.turn.saturating_sub(since) <= EXPLORE_COMMIT_TURNS
            && goal != g.units[&uid].pos
            && !g.players[pid].explored.contains(&goal)
            && !spoiled(goal)
            && g.unit_can_traverse(uid, goal)
            && (!dry_only || is_dry(goal));
        if !wanted {
            self.explore_goal.borrow_mut().remove(&uid);
        }
        wanted.then_some(goal)
    }

    fn commit_to_explore(&self, g: &Game, uid: u32, goal: Pos) {
        if self.explore_commit {
            self.explore_goal.borrow_mut().insert(uid, (goal, g.turn));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_span_holds_the_columns_that_lie_on_the_map() {
        for (width, wraps) in [(5, true), (5, false), (128, true), (128, false)] {
            let rows = SeenRows {
                bits: &[],
                width,
                height: 1,
                wraps,
            };
            for from in -width..2 * width {
                for len in 1..=width {
                    let columns = (from..from + len).filter_map(|column| {
                        let on_map = (0..width).contains(&column);
                        (wraps || on_map).then(|| column.rem_euclid(width))
                    });
                    let expected = columns.fold(0, |bits: u128, column| bits | 1 << column);
                    assert_eq!(rows.span(from, len), expected, "{width} {from} {len}");
                }
            }
        }
    }

    /// Goals that are only looked at when they could still win come out in the order of a full
    /// look at every one of them.
    #[test]
    fn goals_come_best_first() {
        for seed in 0..6 {
            let mut g = Game::new_full(2, 24, 16, 91_780 + seed, 250, 0, false);
            let tiles: Vec<Pos> = g.map.tiles.keys().copied().collect();
            let at = |share: usize| tiles[tiles.len() * share / 7 + seed as usize];
            let (origin, home) = (at(3), at(5));
            let scout = g.spawn_test_unit("scout", 0, origin);
            g.players[0].explored.clear();
            let seen = g.wdisk(origin, 4).into_iter().chain(g.wdisk(home, 3));
            g.players[0].explored.extend(seen);
            let nothing = FastSet::default();
            let explored = &g.players[0].explored;
            let fog = Fog {
                g: &g,
                origin,
                from_origin: g.map.ruler(origin),
                seen: explored,
                rows: SeenRows::of(&g.map, explored),
                class: g.unit_traversal(scout),
                tables: g.movement_tables(),
                dry_only: false,
                dead: &nothing,
                threats: &[],
                reserved: &[],
            };
            let rows = fog.rows.map(|rows| rows.bits);
            let ai = BasicAi::new();
            let worth = Worth {
                ai: &ai,
                fog: &fog,
                pid: 0,
                sight: 2,
                home: Some(home),
                island: None,
                charted: None,
                bearings: FailedBearings::of(&fog),
                rivals: Some(RivalFrontierContext::new(&g, 0, scout, Some(home), rows)),
            };
            let goals = fog.nearest(EXPLORE_COMMIT_LOOKAHEAD).tiles;
            assert!(goals.len() > 20, "seed {seed}: {} goals", goals.len());
            let mut looked_at = goals.clone();
            looked_at.sort_by_key(|goal| Reverse(worth.exactly(worth.at_most(*goal))));
            let ranked: Vec<Pos> = worth.best_first(goals).collect();
            assert_eq!(ranked, looked_at, "seed {seed}");
        }
    }

    /// However the frontier is looked for, it holds the same tiles as often: ring by ring, from
    /// the rows of a flat map, or from the list of a globe's tiles.
    #[test]
    fn every_search_finds_the_same_frontier() {
        use crate::game::GameOptions;
        use crate::setup::{MapSize, MapTopology};
        for (topology, seed) in [
            (MapTopology::Flat, 41),
            (MapTopology::Flat, 42),
            (MapTopology::Planet, 43),
            (MapTopology::Planet, 44),
        ] {
            let (width, height) = MapSize::for_players(2).dimensions(topology);
            let mut g = Game::new_with(GameOptions {
                map_topology: topology,
                ..GameOptions::new(2, width, height, seed, 120, 0)
            });
            let tiles: Vec<Pos> = g.map.tiles.keys().copied().collect();
            let land = |g: &Game, pos: &Pos| !g.rules.is_water(&g.map.tiles[pos]);
            let dry: Vec<Pos> = tiles.iter().copied().filter(|pos| land(&g, pos)).collect();
            let origin = dry[dry.len() / 3];
            let scout = g.spawn_test_unit("scout", 0, origin);
            let nothing = FastSet::default();
            // All of the map unseen, then ever less of it, then a few tiles far away, and
            // last the sea alone, which this Scout cannot enter.
            let far = |g: &Game, pos: &Pos| g.wdist(origin, *pos) > 11 && land(g, pos);
            type Unseen<'a> = &'a dyn Fn(&Game, usize, &Pos) -> bool;
            let kept: [Unseen; 5] = [
                &|_, _, _| true,
                &|_, at, _| at % 7 == 3,
                &|_, at, _| at % 97 == 5,
                &|g, at, pos| at % 11 == 2 && far(g, pos),
                &|g, _, pos| !land(g, pos),
            ];
            let (mut by_list, mut twice) = (0, 0);
            for unseen in kept {
                let seen = tiles.iter().enumerate();
                let seen: Vec<Pos> = seen
                    .filter(|(at, pos)| **pos == origin || !unseen(&g, *at, pos))
                    .map(|(_, pos)| *pos)
                    .collect();
                g.players[0].explored.clear();
                g.players[0].explored.extend(seen);
                let explored = &g.players[0].explored;
                let fog = Fog {
                    g: &g,
                    origin,
                    from_origin: g.map.ruler(origin),
                    seen: explored,
                    rows: SeenRows::of(&g.map, explored),
                    class: g.unit_traversal(scout),
                    tables: g.movement_tables(),
                    dry_only: false,
                    dead: &nothing,
                    threats: &[],
                    reserved: &[],
                };
                assert_eq!(fog.rows.is_some(), topology == MapTopology::Flat);
                for beyond in [
                    0,
                    3,
                    EXPLORE_COMMIT_LOOKAHEAD,
                    EXPLORE_CONTACT_SWEEP_LOOKAHEAD,
                ] {
                    let ring_by_ring = |radius: i32| {
                        let on_ring = tiles.iter().copied();
                        let on_ring = on_ring.filter(|pos| g.wdist(origin, *pos) == radius);
                        let open = on_ring.filter(|pos| {
                            let index = g.map.tiles.index_of(*pos).unwrap();
                            fog.is_open(index, *pos)
                        });
                        open.collect::<Vec<_>>()
                    };
                    let nearest = (1..=60).find(|radius| !ring_by_ring(*radius).is_empty());
                    let rings = nearest.map_or(0..0, |near| near..near + beyond + 1);
                    let expected: FastSet<Pos> = rings.flat_map(ring_by_ring).collect();
                    let sorted = |frontier: Frontier| {
                        assert_eq!(frontier.nearest, nearest, "{topology:?} {beyond}");
                        let mut tiles = frontier.tiles;
                        tiles.sort_unstable();
                        tiles
                    };
                    // Only the list on a globe and the rows on a flat map stand in for rings.
                    let mut one_by_one = Vec::new();
                    let mut globe = g.map.sphere().and_then(|s| s.outward_ring_search(origin));
                    for radius in 1..=nearest.map_or(0, |near| near + beyond) {
                        let mut visit = |pos: Pos| {
                            if fog.is_open(g.map.tiles.index_of(pos).unwrap(), pos) {
                                one_by_one.push(pos);
                            }
                        };
                        match &mut globe {
                            Some(search) => search.visit_next_ring(&mut visit),
                            None => fog.visit_flat_ring(radius, &mut visit),
                        };
                    }
                    one_by_one.sort_unstable();
                    assert_eq!(one_by_one.iter().copied().collect::<FastSet<_>>(), expected);
                    if globe.is_some() {
                        assert_eq!(sorted(fog.nearest(beyond)), one_by_one);
                        assert_eq!(sorted(fog.nearest_by_list(beyond)), one_by_one);
                    } else if let Some(rows) = fog.nearest_by_rows(fog.rows.unwrap(), beyond) {
                        assert_eq!(sorted(rows), one_by_one, "{beyond}");
                    } else {
                        twice += usize::from(one_by_one.len() > expected.len());
                    }
                    by_list += usize::from(nearest.is_none_or(|near| near > 11));
                }
            }
            assert!(by_list >= 6, "{topology:?}: the rings were never left");
            assert_eq!(twice > 0, topology == MapTopology::Flat, "{twice}");
        }
    }

    #[test]
    fn a_frontier_reaches_past_its_nearest_tile_only_as_far_as_asked() {
        let found = vec![(7, (7, 0)), (3, (3, 0)), (5, (5, 0))];
        let near = Frontier::within(found.clone(), 2);
        assert_eq!((near.nearest, near.tiles), (Some(3), vec![(3, 0), (5, 0)]));
        assert_eq!(Frontier::within(found, 0).tiles, vec![(3, 0)]);
        assert_eq!(Frontier::within(Vec::new(), 8).nearest, None);
    }
}
