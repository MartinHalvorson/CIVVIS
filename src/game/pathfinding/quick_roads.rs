//! Experiment only: the road that takes the fewest turns, not the fewest tiles.
use super::*;

/// 1: the measured seat plans by turns. 2: everybody does.
pub static QUICK_ROADS: std::sync::OnceLock<u8> = std::sync::OnceLock::new();

/// The best way found to one tile: what it spends, and the tile before it.
#[derive(Clone, Copy, Default)]
struct Reached {
    gen: u32,
    spent: u32,
    before: u32,
}

/// One search's tiles, and those still to look from by the least a road through each can
/// spend past the start. The newest of a kind goes first: it has gone furthest.
#[derive(Default)]
struct Scratch {
    gen: u32,
    reached: Vec<Reached>,
    waiting: Vec<Vec<(u32, u32)>>,
    /// The first and last kinds that may hold a tile.
    held: (usize, usize),
}

impl Scratch {
    fn begin(&mut self, tiles: usize) {
        if self.reached.len() < tiles {
            self.reached.resize(tiles, Reached::default());
        }
        self.gen = self.gen.wrapping_add(1);
        if self.gen == 0 {
            self.reached.fill(Reached::default());
            self.gen = 1;
        }
        let end = self.waiting.len().min(self.held.1 + 1);
        self.waiting[self.held.0.min(end)..end].iter_mut().for_each(Vec::clear);
    }

    #[inline]
    fn wait(&mut self, kind: usize, spent: u32, tile: u32) {
        if kind >= self.waiting.len() {
            self.waiting.resize_with(kind + 64, Vec::new);
        }
        self.waiting[kind].push((spent, tile));
        self.held = (self.held.0.min(kind), self.held.1.max(kind));
    }

    #[inline]
    fn next(&mut self) -> Option<(usize, u32, u32)> {
        while self.held.0 <= self.held.1 {
            let kind = self.held.0;
            if let Some((spent, tile)) = self.waiting.get_mut(kind).and_then(Vec::pop) {
                return Some((kind, spent, tile));
            }
            self.held.0 += 1;
        }
        None
    }
}

thread_local! {
    static SCRATCH: std::cell::RefCell<Scratch> = std::cell::RefCell::new(Scratch::default());
}

/// Movement in quarters: a Railroad's step, the least there is.
fn quarters(moves: f64) -> u32 {
    (moves * 4.0).round() as u32
}

impl Game {
    pub(crate) fn plans_by_turns(&self, owner: usize) -> bool {
        match QUICK_ROADS.get() {
            Some(1) => self.is_handicap_exempt(owner),
            Some(_) => true,
            None => false,
        }
    }

    /// The whole road, both ends included, that brings `unit` within `range` of `to`
    /// soonest, and of two as soon the one that leaves more movement. The first step
    /// reads who stands there now, later ones only terrain, borders, cities and cliffs.
    pub(super) fn quickest_road(
        &self,
        unit: &Unit,
        start_index: usize,
        to: Pos,
        range: i32,
        access: &[bool],
        zones: &[u32],
    ) -> Option<Vec<Pos>> {
        let uid = unit.id;
        let tiles = self.map.tiles.values().as_slice();
        let tables = movement::movement_tables(&self.rules);
        let terms = self.step_terms(unit);
        let position = self.step_on_tile(unit);
        let mut allowance = self.flood_allowance_for(unit);
        let mut whole_on = |at: movement::StepPosition<'_>| quarters(allowance(at)).max(1);
        let here = &tiles[start_index];
        let wet = tables.is_water(here);
        let whole = [here]
            .into_iter()
            .chain(tiles.iter().find(|tile| tables.is_water(tile) != wet))
            .map(|tile| whole_on(position(tile)))
            .max()?;
        // A day is `day` long, and a tile's price is what is spent of it. What a day's
        // end leaves unspent is lost.
        // Some ground gives a unit more movement than the two tiles asked (a chariot's open
        // start), so a day is longer than the most of them, and no day's movement reaches it:
        // a step that cost nothing at all would send the search round for ever.
        let day = whole + 12;
        let per_tile = PER_TILE.load(std::sync::atomic::Ordering::Relaxed);
        let ahead = |pos: Pos| (self.wdist(pos, to) - range).max(0) as u32 * per_tile;
        let denied = access.iter().any(|&open| !open);
        let (fits, denied_cities, foreign_cities, _) =
            self.build_route_city_masks(unit.owner, access, denied);
        let city_slots = self.city_by_pos.slots().as_slice();
        let adjacent = self.map.cached_neighbor_indices();
        SCRATCH.with(|cell| {
            let scratch = &mut *cell.borrow_mut();
            scratch.begin(tiles.len());
            let gen = scratch.gen;
            let spent = day - quarters(unit.moves_left).min(day - 1);
            // No road spends less than this, so none is of a kind before the first.
            let least = spent;
            scratch.reached[start_index] = Reached { gen, spent, before: u32::MAX };
            let kind = ahead(unit.pos) as usize;
            scratch.held = (kind, kind);
            scratch.wait(kind, spent, start_index as u32);
            while let Some((kind, spent, at)) = scratch.next() {
                let at = at as usize;
                if scratch.reached[at].spent != spent {
                    continue;
                }
                let from = &tiles[at];
                if kind as u32 + least == spent {
                    let mut road = vec![from.pos];
                    let mut at = scratch.reached[at].before;
                    while at != u32::MAX {
                        road.push(tiles[at as usize].pos);
                        at = scratch.reached[at as usize].before;
                    }
                    road.reverse();
                    return Some(road);
                }
                let left = (day - spent % day) % day;
                let night = spent + left;
                let source = position(from);
                let whole = whole_on(position(from)).min(day - 1);
                let source_is_water = tables.is_water(from);
                let river = from.river_edges != [false; 6]
                    && !source_is_water
                    && terms.amphibious <= 0.0
                    && !terms.ignores_river_movement_cost;
                let bridge = from.wonder == Some(tables.golden_gate_bridge);
                let mut facility = None;
                let fallback;
                let nbrs = match adjacent {
                    Some(table) => table[at].as_slice(),
                    None => {
                        fallback = self.map.neighbor_indices(at);
                        fallback.as_slice()
                    }
                };
                for &next in nbrs {
                    let index = next as usize;
                    let there = scratch.reached[index];
                    let known = there.gen == gen;
                    if zones[index] == 0 || known && spent >= there.spent {
                        continue;
                    }
                    let tile = &tiles[index];
                    let cost = quarters(self.price_step_for_flood(
                        &terms, tables, source, at, from.road, river, bridge, &mut facility,
                        position(tile), index, city_slots,
                    ));
                    let after = if left == 0 || (left < cost && left < whole) {
                        // Tomorrow, with all of its movement.
                        night + day - whole.saturating_sub(cost)
                    } else {
                        night - left.saturating_sub(cost)
                    };
                    debug_assert!(after >= spent && (left > 0 || after > spent));
                    if known && after >= there.spent {
                        continue;
                    }
                    let open = if at == start_index {
                        self.can_enter_neighbor(uid, from.pos, tile.pos)
                    } else {
                        self.can_path_through_index_fast(
                            unit.owner, index, access, denied, fits, &denied_cities,
                            &foreign_cities, tiles, city_slots,
                        ) && !self.cliff_ends_road(uid, from, tile)
                    };
                    if !open {
                        continue;
                    }
                    scratch.reached[index] = Reached { gen, spent: after, before: at as u32 };
                    let kind = after + ahead(tile.pos) - least;
                    scratch.wait(kind as usize, after, next);
                }
            }
            None
        })
    }
}

/// What the search takes a tile still to go to cost at least, in quarters. Under the
/// true least it finds the quickest road of all; over it, a road nearly as quick sooner.
pub static PER_TILE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(4);
