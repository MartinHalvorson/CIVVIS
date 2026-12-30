//! The road that takes a unit the fewest turns.
//!
//! A unit pays for each tile it enters by the ground, the river and the shore it crosses,
//! and what a turn has left over when the next step costs more is lost. So the road of
//! fewest tiles is often not the quickest: on journeys of 4 to 15 tiles over empty maps it
//! took a Settler 12 to 15% more turns, and a Scout or a Horseman 21 to 25%. The search here
//! prices a road as the walk will be charged for it, turn by turn.
use super::*;

/// Movement in quarters: a Railroad's step, the least there is.
fn quarters(moves: f64) -> u32 {
    // The cast already truncates positive values and saturates negative
    // ones to zero. Use the same half-step as nearest_whole.
    (moves * 4.0 + BELOW_HALF) as u32
}

/// What the search takes each tile still to go to cost, in quarters. Open ground costs 4, but
/// a day's end and rough ground make it about 6 on real maps, and an estimate as low as 4 has
/// the search look at 250 tiles for a road of 14. On 1,890 journeys with 8, it looks at 150
/// and the roads take 0.01% more turns (0.2% for ships). Over Modern roads and Railroads 8
/// misses quicker ways round by them (0.5% and 2%), and 6 does not (0.1% and 0.7%).
const PER_TILE: u32 = 8;
const PER_TILE_WITH_MODERN_ROADS: u32 = 6;

/// The least Movement any unit has on any ground, and the least a step off the roads costs.
const ONE_MOVE: u32 = 4;

/// No tile comes before the first.
const NONE: u32 = u32::MAX;

/// The best way found to one tile: what it spends, the tile before it, and how many tiles.
#[derive(Clone, Copy, Default)]
struct Reached {
    search: u32,
    spent: u32,
    before: u32,
    steps: u32,
}

/// One search's tiles, and those still to look on from. These wait by the least that a road
/// through them can spend past the start. The newest of a kind goes first: it is furthest on.
#[derive(Default)]
pub(super) struct Roads {
    search: u32,
    reached: Vec<Reached>,
    waiting: Vec<Vec<(u32, u32)>>,
    /// The first and last kinds that may hold a tile.
    held: (usize, usize),
    /// A first step leads off the ground this unit's roads keep to.
    pub(super) first_step_off_ground: bool,
}

impl Roads {
    fn begin(&mut self, tiles: usize) {
        if self.reached.len() < tiles {
            self.reached.resize(tiles, Reached::default());
        }
        self.search = self.search.wrapping_add(1);
        if self.search == 0 {
            self.reached.fill(Reached::default());
            self.search = 1;
        }
        let end = self.waiting.len().min(self.held.1 + 1);
        let start = self.held.0.min(end);
        self.waiting[start..end].iter_mut().for_each(Vec::clear);
        self.first_step_off_ground = false;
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

    /// The tiles the last search came to, in order.
    pub(super) fn tiles(&self) -> impl Iterator<Item = usize> + '_ {
        let of_it = self.reached.iter().enumerate();
        of_it.filter_map(|(index, tile)| (tile.search == self.search).then_some(index))
    }

    /// Whether the last search came to this tile.
    pub(super) fn came_to(&self, index: usize) -> bool {
        self.reached[index].search == self.search
    }

    fn road_to(&self, mut at: usize, tiles: &[Tile]) -> Vec<Pos> {
        let mut road = vec![tiles[at].pos];
        while self.reached[at].before != NONE {
            at = self.reached[at].before as usize;
            road.push(tiles[at].pos);
        }
        road.reverse();
        road
    }
}

/// The ground one unit's roads keep to: where its kind can go, and neither closed borders nor
/// another player's city.
pub(super) struct RoadGround<'a> {
    pub(super) owner: usize,
    pub(super) zones: &'a [u32],
    pub(super) access: &'a [bool],
    any_denied: bool,
    masks: RouteCityMasks,
}

impl<'a> RoadGround<'a> {
    pub(super) fn new(g: &Game, unit: &Unit, zones: &'a [u32], access: &'a [bool]) -> Self {
        let any_denied = access.iter().any(|&open| !open);
        let masks = g.unit_route_masks(unit, access, any_denied);
        Self {
            owner: unit.owner,
            zones,
            access,
            any_denied,
            masks,
        }
    }

    #[inline]
    pub(super) fn open(&self, g: &Game, index: usize) -> bool {
        let (fit, denied, foreign, blocked) = &self.masks;
        self.zones[index] != 0
            && match blocked.as_deref() {
                Some(bits) if index >> 6 < bits.len() => {
                    (bits[index >> 6] >> (index & 63)) & 1 == 0
                }
                _ => g.can_path_through_index_fast(
                    self.owner,
                    index,
                    self.access,
                    self.any_denied,
                    *fit,
                    denied,
                    foreign,
                    g.map.tiles.values().as_slice(),
                    g.city_by_pos.slots().as_slice(),
                ),
            }
    }
}

impl Game {
    /// The whole road, both ends included, that brings `unit` within `range` of `to` soonest,
    /// of two as soon the one that leaves it more movement, and of two alike the one of fewer
    /// tiles. The first step reads who stands there now, later ones only the ground.
    pub(super) fn quickest_road(
        &self,
        unit: &Unit,
        start: usize,
        to: Pos,
        range: i32,
        ground: &RoadGround<'_>,
        roads: &mut Roads,
    ) -> Option<Vec<Pos>> {
        let uid = unit.id;
        let tiles = self.map.tiles.values().as_slice();
        let tables = movement::movement_tables(&self.rules);
        let terms = self.step_terms(unit);
        let position = self.step_on_tile(unit);
        let mut allowance = self.flood_allowance_for(unit);
        let mut whole_on = |at: movement::StepPosition<'_>| quarters(allowance(at)).max(1);
        let here = &tiles[start];
        let wet = tables.is_water(here);
        let whole = [here]
            .into_iter()
            .chain(tiles.iter().find(|tile| tables.is_water(tile) != wet))
            .map(|tile| whole_on(position(tile)))
            .max()?;
        // Turns lie end to end, each `day` long, and a road's price is where it stops: at the
        // day's end, less the movement left. Some ground gives a unit more movement than the
        // two tiles asked (a chariot's open start), so a day has room for more. No day's
        // movement may reach its length: a step that cost nothing would be walked for ever.
        let day = whole + 12;
        let tunnels = self.tunnels();
        // A trip through the mountains is one step however long it is, so where there are
        // tunnels the way to one and on from another may be shorter than the way across.
        let goal = self.map.tiles.index_of(to);
        let at_home = self.road_level_for(unit.owner) + self.satrapies_road_level(unit.owner);
        let per_tile = if at_home >= 4 {
            PER_TILE_WITH_MODERN_ROADS
        } else {
            PER_TILE
        };
        let ahead = |index: usize| {
            let across = (self.wdist(tiles[index].pos, to) - range).max(0);
            let steps = tunnels.as_deref().map_or(across, |tunnels| {
                across.min(goal.map_or(1, |goal| tunnels.fewest_steps(index, goal, range)))
            });
            steps as u32 * per_tile
        };
        let city_slots = self.city_by_pos.slots().as_slice();
        let adjacent = self.map.cached_neighbor_indices();

        roads.begin(tiles.len());
        let search = roads.search;
        let least = day - quarters(unit.moves_left).min(day - 1);
        roads.reached[start] = Reached {
            search,
            spent: least,
            before: NONE,
            steps: 0,
        };
        let kind = ahead(start) as usize;
        roads.held = (kind, kind);
        roads.wait(kind, least, start as u32);
        while let Some((kind, spent, at)) = roads.next() {
            let at = at as usize;
            if roads.reached[at].spent != spent {
                continue;
            }
            let from = &tiles[at];
            if kind as u32 + least == spent {
                return Some(roads.road_to(at, tiles));
            }
            let steps = roads.reached[at].steps + 1;
            let used = spent % day;
            let left = if used == 0 { 0 } else { day - used };
            let night = spent + left;
            let departure = position(from);
            let whole = whole_on(departure).min(day - 1);
            let river = from.river_edges != [false; 6] && !tables.is_water(from);
            let bridge = from.wonder == Some(tables.golden_gate_bridge);
            // No way on from here spends less than this, so a tile already reached for that
            // or less is passed over before its step is priced.
            let least_step = if from.road == 0 {
                whole.min(ONE_MOVE)
            } else {
                1
            };
            let mut facility = None;
            let uncached;
            let neighbors = match adjacent {
                Some(table) => &table[at],
                None => {
                    uncached = self.map.neighbor_indices(at);
                    &uncached
                }
            };
            let beside = neighbors
                .as_slice()
                .iter()
                .map(|&index| (index as usize, false));
            let ways = tunnels
                .as_deref()
                .map_or_else(Vec::new, |tunnels| self.ways_through(tunnels, unit, at));
            let exits = ways.into_iter().map(|index| (index, true));
            for (index, through) in beside.chain(exits) {
                let there = &roads.reached[index];
                let known = there.search == search;
                let no_better = |after| known && (after, steps) >= (there.spent, there.steps);
                // The way back to a tile already reached sooner needs
                // neither a border check nor another price for its terrain.
                if no_better(spent + least_step) || (at != start && !ground.open(self, index)) {
                    continue;
                }
                let tile = &tiles[index];
                let arrival = position(tile);
                let cost = quarters(if through {
                    self.trip_price(&terms, from, tile)
                } else {
                    self.price_step_for_flood(
                        &terms,
                        tables,
                        departure,
                        at,
                        from.road,
                        river,
                        bridge,
                        &mut facility,
                        arrival,
                        index,
                        city_slots,
                    )
                });
                let (night, left) = if left == 0 || (left < cost && left < whole) {
                    // Tomorrow, with all of its movement.
                    (night + day, whole)
                } else {
                    (night, left)
                };
                if no_better(night - left.saturating_sub(cost)) {
                    continue;
                }
                // No tile leaves a unit more than it would have there after a night, and one
                // that goes aboard or ashore pays for that out of what it would have there.
                let crosses_shore = departure.embarked != arrival.embarked
                    && terms.amphibious <= 0.0
                    && !terms.ignores_shores;
                let left = if crosses_shore {
                    let room = whole_on(arrival).min(day - 1);
                    left.min(room).saturating_sub(cost)
                } else if left <= cost + ONE_MOVE {
                    left.saturating_sub(cost)
                } else {
                    let room = whole_on(arrival).min(day - 1);
                    (left - cost).min(room)
                };
                let after = night - left;
                debug_assert!(after >= spent + least_step && (left > 0 || after > least));
                if no_better(after) {
                    continue;
                }
                let open = if at == start {
                    let steps = self.can_enter_neighbor(uid, from.pos, tile.pos);
                    let ground = ground.open(self, index);
                    roads.first_step_off_ground |= steps && !ground;
                    steps
                } else {
                    through || !self.cliff_ends_road(uid, from, tile)
                };
                if !open {
                    continue;
                }
                roads.reached[index] = Reached {
                    search,
                    spent: after,
                    before: at as u32,
                    steps,
                };
                let kind = after + ahead(index) - least;
                roads.wait(kind as usize, after, index as u32);
            }
        }
        None
    }

    /// `uid` asked for another road and was answered without a search: the one kept for it is no
    /// longer the last it asked for, and it goes on by none but that.
    pub(crate) fn forget_road(&self, uid: u32) {
        let mut routing = self.routing.borrow_mut();
        routing.paths.retain(|route| route.unit != uid);
    }
}

#[cfg(test)]
mod tests;
