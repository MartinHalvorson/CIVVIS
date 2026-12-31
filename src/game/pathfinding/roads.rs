//! The road that takes a unit the fewest turns.
//!
//! A unit pays for each tile it enters by the ground, the river and the shore it crosses,
//! and what a turn has left over when the next step costs more is lost. So the road of
//! fewest tiles is often not the quickest: on journeys of 4 to 15 tiles over empty maps it
//! took a Settler 12 to 15% more turns, and a Scout or a Horseman 21 to 25%. The search here
//! prices a road as the walk will be charged for it, turn by turn.
use super::*;
use std::sync::Weak;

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

/// How many kinds of unit keep the prices of their steps across a turn.
const KEPT_PAYERS: usize = 16;
/// Five bits of a tile's prices for each of its six neighbours.
const PRICE_BITS: u32 = 5;
const PRICES: u32 = 1 << PRICE_BITS;

/// What steps cost one kind of unit on one board, in quarters, as far as a search has asked.
/// Searches go over the same ground again and again: of the prices in recorded games 85% were
/// known, and 98% where they took longest.
pub(super) struct StepPrices {
    /// The tiles, the cities on them and the rules that were read. They are not kept alive.
    board: u64,
    cities: Weak<Vec<u32>>,
    rules: Weak<Rules>,
    payer: movement::StepPayer,
    /// By the tile a step leaves: its price to each neighbour, the first in the lowest bits. 0
    /// is a price that is not known, or that is too high to keep, or a step across a shore,
    /// which may hang on more than the two tiles.
    from: Vec<u32>,
}

/// Tiles wait by the least that a road through them can spend past the
/// start. The newest of a kind goes first: it is furthest on.
#[derive(Default)]
struct RoadQueue {
    waiting: Vec<Vec<(u32, u32)>>,
    /// The first and last kinds that may hold a tile.
    held: (usize, usize),
}

/// Only the queue can grow during a search. The planner can keep the
/// address and length of the fixed slice of tiles as it works.
#[derive(Default)]
pub(super) struct Roads {
    search: u32,
    reached: Vec<Reached>,
    queue: RoadQueue,
    /// A first step leads off the ground this unit's roads keep to.
    pub(super) first_step_off_ground: bool,
    /// The newest last.
    pub(super) prices: Vec<StepPrices>,
    /// Cached first dry and first wet tile index on `sample_board`.
    sample_board: u64,
    sample_rules: usize,
    sample_tiles: usize,
    sample_domain_tile: [u32; 2],
}

impl Roads {
    /// The first tile on `tiles` whose `is_water` equals `want_wet`, cached per board.
    #[inline]
    fn first_tile_of_domain<'a>(
        &mut self,
        board: u64,
        rules_ptr: usize,
        tiles: &'a [Tile],
        tables: &movement::MovementTables,
        want_wet: bool,
    ) -> Option<&'a Tile> {
        const UNASKED: u32 = u32::MAX;
        const ABSENT: u32 = u32::MAX - 1;
        if board == 0 {
            return tiles.iter().find(|tile| tables.is_water(tile) == want_wet);
        }
        if self.sample_board != board
            || self.sample_rules != rules_ptr
            || self.sample_tiles != tiles.len()
        {
            self.sample_board = board;
            self.sample_rules = rules_ptr;
            self.sample_tiles = tiles.len();
            self.sample_domain_tile = [UNASKED; 2];
        }
        let slot = &mut self.sample_domain_tile[usize::from(want_wet)];
        if *slot == UNASKED {
            *slot = tiles
                .iter()
                .position(|tile| tables.is_water(tile) == want_wet)
                .map_or(ABSENT, |idx| idx as u32);
        }
        (*slot < ABSENT).then(|| &tiles[*slot as usize])
    }

    /// The prices known of `unit`'s steps on this board, for the search to add to.
    fn take_prices(&mut self, g: &Game, unit: &Unit) -> StepPrices {
        let board = g.map.tiles.state_id();
        let cities = g.city_by_pos.slots();
        let payer = g.step_payer(unit);
        let known = self.prices.iter().position(|kept| {
            kept.board == board
                && board != 0
                && kept.payer == payer
                && std::ptr::eq(kept.cities.as_ptr(), Arc::as_ptr(cities))
                && std::ptr::eq(kept.rules.as_ptr(), Arc::as_ptr(&g.rules))
        });
        if let Some(known) = known {
            return self.prices.remove(known);
        }
        let stale = self.prices.iter().position(|kept| {
            kept.board != board
                || board == 0
                || !std::ptr::eq(kept.cities.as_ptr(), Arc::as_ptr(cities))
                || !std::ptr::eq(kept.rules.as_ptr(), Arc::as_ptr(&g.rules))
        });
        let mut from = if let Some(stale) = stale {
            self.prices.swap_remove(stale).from
        } else if self.prices.len() < KEPT_PAYERS {
            Vec::new()
        } else {
            self.prices.remove(0).from
        };
        from.clear();
        from.resize(g.map.tiles.len(), 0);
        StepPrices {
            board,
            cities: Arc::downgrade(cities),
            rules: Arc::downgrade(&g.rules),
            payer,
            from,
        }
    }

    fn begin(&mut self, tiles: usize) {
        if self.reached.len() < tiles {
            self.reached.resize(tiles, Reached::default());
        }
        self.search = self.search.wrapping_add(1);
        if self.search == 0 {
            self.reached.fill(Reached::default());
            self.search = 1;
        }
        self.queue.clear();
        self.first_step_off_ground = false;
    }
}

impl RoadQueue {
    fn clear(&mut self) {
        let end = self.waiting.len().min(self.held.1 + 1);
        let start = self.held.0.min(end);
        self.waiting[start..end].iter_mut().for_each(Vec::clear);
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

impl Roads {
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
        let board = self.map.tiles.state_id();
        let rules_ptr = Arc::as_ptr(&self.rules) as usize;
        let tiles = self.map.tiles.values().as_slice();
        let tables = movement::movement_tables(&self.rules);
        let terms = self.step_terms(unit);
        let position = self.step_on_tile(unit);
        let (mut allowance, one_on_all_ground) = self.flood_allowance_and_reach(unit);
        let mut whole_on = |at: movement::StepPosition<'_>| quarters(allowance(at)).max(1);
        let here = &tiles[start];
        let wet = tables.is_water(here);
        let other_domain = roads.first_tile_of_domain(board, rules_ptr, tiles, tables, !wet);
        let here_pos = position(here);
        let here_whole = whole_on(here_pos);
        let other_sample = other_domain.map(|tile| {
            let at = position(tile);
            (at.embarked, whole_on(at))
        });
        let whole = other_sample.map_or(here_whole, |(_, other)| here_whole.max(other));
        // Turns lie end to end, each `day` long, and a road's price is where it stops: at the
        // day's end, less the movement left. Some ground gives a unit more movement than the
        // two tiles asked (a chariot's open start), so a day has room for more. No day's
        // movement may reach its length: a step that cost nothing would be walked for ever.
        let day = whole + 12;
        let tunnels_arc = self.tunnels();
        let tunnels = tunnels_arc.as_deref();
        // A trip through the mountains is one step however long it is, so where there are
        // tunnels the way to one and on from another may be shorter than the way across.
        let goal = self.map.tiles.index_of(to);
        let at_home = self.road_level_for(unit.owner) + self.satrapies_road_level(unit.owner);
        let per_tile = if at_home >= 4 {
            PER_TILE_WITH_MODERN_ROADS
        } else {
            PER_TILE
        };
        let from_the_goal = self.map.ruler(to);
        let ahead = |index: usize| {
            let across = (from_the_goal.to(tiles[index].pos) - range).max(0);
            let steps = match tunnels {
                None => across,
                Some(tunnels) => {
                    across.min(goal.map_or(1, |goal| tunnels.fewest_steps(index, goal, range)))
                }
            };
            steps as u32 * per_tile
        };
        // The Movement a unit has where a night ends, ashore and aboard, once it was asked.
        let mut on_all_ground = [0; 2];
        if one_on_all_ground {
            on_all_ground[usize::from(here_pos.embarked)] = here_whole.min(day - 1);
            if let Some((embarked, sample_whole)) = other_sample {
                if on_all_ground[usize::from(embarked)] == 0 {
                    on_all_ground[usize::from(embarked)] = sample_whole.min(day - 1);
                }
            }
        }
        let fixed_whole = if one_on_all_ground
            && on_all_ground[0] != 0
            && (on_all_ground[0] == on_all_ground[1]
                || (unit.host_embarked.is_none()
                    && (other_sample.is_none()
                        || matches!(
                            self.rules.units[unit.kind].domain.as_deref(),
                            Some("sea" | "air")
                        )))) {
            on_all_ground[0]
        } else {
            0
        };
        let dry_fast_whole =
            if one_on_all_ground && unit.host_embarked.is_none() && on_all_ground[0] != 0 {
                on_all_ground[0]
            } else {
                0
            };
        let mut room_on = |at: movement::StepPosition<'_>| {
            let kept = &mut on_all_ground[usize::from(at.embarked)];
            if *kept == 0 || !one_on_all_ground {
                *kept = whole_on(at).min(day - 1);
            }
            *kept
        };
        let city_slots = self.city_by_pos.slots().as_slice();
        let blocked_bits = ground.masks.3.as_deref();
        let zones = ground.zones;
        let ground_open = |index: usize| {
            zones[index] != 0
                && match blocked_bits {
                    Some(bits) if index >> 6 < bits.len() => {
                        (bits[index >> 6] >> (index & 63)) & 1 == 0
                    }
                    _ => self.can_path_through_index_fast(
                        ground.owner,
                        index,
                        ground.access,
                        ground.any_denied,
                        ground.masks.0,
                        &ground.masks.1,
                        &ground.masks.2,
                        tiles,
                        city_slots,
                    ),
                }
        };
        let adjacent = self.map.cached_neighbor_indices();
        let mut prices = roads.take_prices(self, unit);
        let mut can_climb_cliffs = None;

        roads.begin(tiles.len());
        let search = roads.search;
        let least = day - quarters(unit.moves_left).min(day - 1);
        let reached = roads.reached.as_mut_slice();
        let prices_from = prices.from.as_mut_slice();
        reached[start] = Reached {
            search,
            spent: least,
            before: NONE,
            steps: 0,
        };
        let kind = ahead(start) as usize;
        roads.queue.held = (kind, kind);
        roads.queue.wait(kind, least, start as u32);
        let mut end = None;
        while let Some((kind, spent, at)) = roads.queue.next() {
            let at = at as usize;
            if reached[at].spent != spent {
                continue;
            }
            let from = &tiles[at];
            if kind as u32 + least == spent {
                end = Some(at);
                break;
            }
            let steps = reached[at].steps + 1;
            let used = if spent < day { spent } else { spent % day };
            let left = if used == 0 { 0 } else { day - used };
            let night = spent + left;
            let mut departure_slot = None;
            let whole = if fixed_whole != 0 {
                fixed_whole
            } else if dry_fast_whole != 0 && !tables.is_water(from) {
                dry_fast_whole
            } else {
                room_on(*departure_slot.insert(position(from)))
            };
            // No way on from here spends less than this, so a tile already reached for that
            // or less is passed over before its step is priced.
            let least_step = if from.road == 0 {
                whole.min(ONE_MOVE)
            } else {
                1
            };
            let mut facility = None;
            let mut from_step_flags = None;
            let from_has_cliffs = at != start && from.cliff_edges != [false; 6];
            let uncached;
            let neighbors = match adjacent {
                Some(table) => &table[at],
                None => {
                    uncached = self.map.neighbor_indices(at);
                    &uncached
                }
            };
            let beside = neighbors.as_slice();
            let exits = tunnels.map(|tunnels| self.ways_through(tunnels, unit, at));
            let exits = exits.as_deref().unwrap_or_default();
            let known_prices = prices_from[at];
            for way in 0..beside.len() + exits.len() {
                let through = way >= beside.len();
                let index = if through {
                    exits[way - beside.len()]
                } else {
                    beside[way] as usize
                };
                let there = &reached[index];
                let known = there.search == search;
                let no_better = |after| known && (after, steps) >= (there.spent, there.steps);
                // The way back to a tile already reached sooner needs
                // neither a border check nor another price for its terrain.
                if no_better(spent + least_step) || (at != start && !ground_open(index)) {
                    continue;
                }
                // Most ways lead back to ground reached sooner. Read the five
                // bits for this neighbour only once the step needs a price.
                // Tunnel exits follow the neighbours and have no price
                // in the word, even when the exit list is long.
                let known_price = if through {
                    0
                } else {
                    (known_prices >> (PRICE_BITS * way as u32)) % PRICES
                };
                let tile = &tiles[index];
                let mut price = || {
                    let departure = *departure_slot.get_or_insert_with(|| position(from));
                    let arrival = position(tile);
                    let price = quarters(if through {
                        self.trip_price(&terms, from, tile)
                    } else {
                        let (dry_river, ggb) = *from_step_flags.get_or_insert_with(|| {
                            (
                                from.river_edges != [false; 6] && !tables.is_water(from),
                                from.wonder == Some(tables.golden_gate_bridge),
                            )
                        });
                        self.price_step_for_flood(
                            &terms,
                            tables,
                            departure,
                            at,
                            from.road,
                            dry_river,
                            ggb,
                            &mut facility,
                            arrival,
                            index,
                            city_slots,
                        )
                    });
                    (price, departure.embarked != arrival.embarked)
                };
                let (cost, shore) = if known_price != 0 {
                    debug_assert_eq!(price(), (known_price, false));
                    (known_price, false)
                } else {
                    let (cost, shore) = price();
                    if !through && !shore && cost < PRICES {
                        prices_from[at] |= cost << (PRICE_BITS * way as u32);
                    }
                    (cost, shore)
                };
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
                let pays_for_shore = shore && terms.amphibious <= 0.0 && !terms.ignores_shores;
                let left = if pays_for_shore {
                    left.min(room_on(position(tile))).saturating_sub(cost)
                } else if left <= cost + ONE_MOVE {
                    left.saturating_sub(cost)
                } else {
                    let room = if one_on_all_ground && !shore {
                        whole
                    } else {
                        room_on(position(tile))
                    };
                    (left - cost).min(room)
                };
                let after = night - left;
                debug_assert!(after >= spent + least_step && (left > 0 || after > least));
                if no_better(after) {
                    continue;
                }
                let open = if at == start {
                    let steps = self.can_enter_neighbor(uid, from.pos, tile.pos);
                    let ground = ground_open(index);
                    roads.first_step_off_ground |= steps && !ground;
                    steps
                } else {
                    through
                        || !from_has_cliffs
                        || tile.cliff_edges == [false; 6]
                        || !self.cliff_stands_between(from, tile)
                        || *can_climb_cliffs.get_or_insert_with(|| self.climbs_cliffs(unit))
                };
                if !open {
                    continue;
                }
                reached[index] = Reached {
                    search,
                    spent: after,
                    before: at as u32,
                    steps,
                };
                let kind = after + ahead(index) - least;
                roads.queue.wait(kind as usize, after, index as u32);
            }
        }
        roads.prices.push(prices);
        end.map(|at| roads.road_to(at, tiles))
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
