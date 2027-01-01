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

/// Compare movement spent first and the number of steps on a tie. Keeping
/// both full-width counts in one word lets every neighbour use one comparison.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct RoadCost(u64);

impl RoadCost {
    const fn new(spent: u32, steps: u32) -> Self {
        Self(((spent as u64) << 32) | steps as u64)
    }

    /// Counted from [`Roads::zero`]. A new search spends less than anything
    /// the previous search found, and an unreached tile spends the most.
    fn spent(self) -> u32 {
        (self.0 >> 32) as u32
    }

    fn steps(self) -> u32 {
        self.0 as u32
    }
}

const NOT_REACHED: RoadCost = RoadCost::new(u32::MAX, 0);

/// The end of the day a unit can next move and how much movement it has.
/// On a day boundary every way out starts tomorrow, even a free step.
#[inline]
fn departure(spent: u32, zero: u32, day: u32, whole: u32) -> (u32, u32) {
    let since = spent - zero;
    let used = if since < day { since } else { since % day };
    let remaining = day - used;
    (spent + remaining, if used == 0 { whole } else { remaining })
}

/// How many kinds of unit keep what is known of their steps across a turn.
const KEPT_PAYERS: usize = 16;

/// What is known of the way to a neighbour takes five bits: 0 for nothing, a price in quarters
/// below [`CLOSED`], `CLOSED` itself where no road leads on, and above it a way aboard or ashore,
/// whose price is so many whole points of Movement as the code is above `CLOSED`. A price that
/// fits none of these is read each time.
const WAY_BITS: u32 = 5;
const WAYS: u32 = 1 << WAY_BITS;
const CLOSED: u32 = 23;

/// Above its six ways, a tile with neither a road nor a tunnel beside it says whether the unit is
/// ashore or aboard there. Its road, its ways through mountains and its ground need no look then.
const BARE: u32 = 1 << (6 * WAY_BITS);
const ASHORE: u32 = 1;
const ABOARD: u32 = 2;

/// What the ways between tiles are to one kind of unit on one board and one ground, as far as a
/// search has asked. Searches go over the same ground again and again: of the prices in recorded
/// games 85% were known, and 98% where they took longest.
pub(super) struct KnownWays {
    /// The tiles, the cities on them and the rules that were read. They are not kept alive.
    board: u64,
    cities: Weak<Vec<u32>>,
    rules: Weak<Rules>,
    /// Where the unit's kind can go, and what borders and cities close to it.
    zones: Weak<Vec<u32>>,
    blocked: Weak<Vec<u64>>,
    payer: movement::StepPayer,
    /// By the tile a way leaves: the ways to its neighbours, the first in the lowest bits, and
    /// [`BARE`].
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
    /// What the last search counted from, and what none of its roads spends.
    zero: u32,
    beyond: u32,
    reached: Vec<RoadCost>,
    /// Predecessors are read only when tracing a road back. Keeping them
    /// separate avoids padding every tile to two words.
    before: Vec<u32>,
    queue: RoadQueue,
    /// A first step leads off the ground this unit's roads keep to.
    pub(super) first_step_off_ground: bool,
    /// The newest last.
    pub(super) known: Vec<KnownWays>,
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

    /// What is known of `unit`'s ways over this ground, for the search to add to.
    fn take_known(&mut self, g: &Game, unit: &Unit, ground: &RoadGround<'_>) -> KnownWays {
        let blocked = ground.masks.3.as_ref();
        // Without the closed tiles of the whole map there is nothing to tell one ground from
        // another by, and what is found then holds for this search alone.
        let board = blocked.map_or(0, |_| g.map.tiles.state_id());
        let blocked = blocked.map_or_else(Weak::new, Arc::downgrade);
        let cities = g.city_by_pos.slots();
        let payer = g.step_payer(unit);
        let of_this_board = |kept: &KnownWays| {
            kept.board == board
                && board != 0
                && std::ptr::eq(kept.cities.as_ptr(), Arc::as_ptr(cities))
                && std::ptr::eq(kept.rules.as_ptr(), Arc::as_ptr(&g.rules))
        };
        let known = self.known.iter().position(|kept| {
            of_this_board(kept)
                && std::ptr::eq(kept.zones.as_ptr(), Arc::as_ptr(ground.zones))
                && Weak::ptr_eq(&kept.blocked, &blocked)
                && kept.payer == payer
        });
        if let Some(known) = known {
            return self.known.remove(known);
        }
        let stale = self.known.iter().position(|kept| !of_this_board(kept));
        let mut from = if let Some(stale) = stale {
            self.known.swap_remove(stale).from
        } else if self.known.len() < KEPT_PAYERS {
            Vec::new()
        } else {
            self.known.remove(0).from
        };
        from.clear();
        from.resize(g.map.tiles.len(), 0);
        KnownWays {
            board,
            cities: Arc::downgrade(cities),
            rules: Arc::downgrade(&g.rules),
            zones: Arc::downgrade(ground.zones),
            blocked,
            payer,
            from,
        }
    }

    /// Makes room for a search over `tiles` tiles whose turns are `day` long. No road stays a
    /// whole turn on more tiles than there are.
    fn begin(&mut self, tiles: usize, day: u32) {
        let span = day.saturating_mul(tiles as u32 + 1);
        if self.reached.len() < tiles {
            self.reached.resize(tiles, NOT_REACHED);
            self.before.resize(tiles, NONE);
        }
        if self.zero < span {
            self.reached.fill(NOT_REACHED);
            self.zero = u32::MAX - 1;
        }
        self.beyond = self.zero;
        self.zero -= span;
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
        if kind < self.held.0 {
            self.held.0 = kind;
        }
        if kind > self.held.1 {
            self.held.1 = kind;
        }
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
        (0..self.reached.len()).filter(|&index| self.came_to(index))
    }

    /// Whether the last search came to this tile.
    pub(super) fn came_to(&self, index: usize) -> bool {
        self.reached[index].spent() < self.beyond
    }

    fn road_to(&self, mut at: usize, tiles: &[Tile]) -> Vec<Pos> {
        let mut road = Vec::with_capacity(self.reached[at].steps() as usize + 1);
        road.push(tiles[at].pos);
        while self.before[at] != NONE {
            at = self.before[at] as usize;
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
    pub(super) zones: &'a Arc<Vec<u32>>,
    pub(super) access: &'a [bool],
    any_denied: bool,
    masks: RouteCityMasks,
}

impl<'a> RoadGround<'a> {
    pub(super) fn new(g: &Game, unit: &Unit, zones: &'a Arc<Vec<u32>>, access: &'a [bool]) -> Self {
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

/// What a search asks of a way it comes to for the first time.
struct Walker<'a, P> {
    game: &'a Game,
    tiles: &'a [Tile],
    cities: &'a [u32],
    tables: &'a movement::MovementTables,
    terms: StepTerms,
    ground: &'a RoadGround<'a>,
    climbs_cliffs: bool,
    position: P,
}

/// No road leads on this way.
const NO_WAY: u32 = u32::MAX;

/// A way from a tile to one beside it, or `through` the mountains. The unit is `aboard` where it
/// begins, and it is the `first` of its road or a later one.
#[derive(Clone, Copy)]
struct Way {
    at: usize,
    index: usize,
    through: bool,
    aboard: bool,
    first: bool,
}

impl<'a, P: Fn(&'a Tile) -> movement::StepPosition<'a>> Walker<'a, P> {
    /// Twice the price in quarters of a way, and one more if it leads aboard or ashore; or
    /// [`NO_WAY`]. It is noted in `known`, by the `number` of the neighbour. The first step of a
    /// road goes by who stands there instead, so neither borders nor cliffs close it here.
    ///
    /// This is out of the search's way: most ways it comes to are known. Where they are not it
    /// is asked thousands of times a turn, so what the search has in hand comes with the way,
    /// and a closed one is not priced.
    #[inline(never)]
    fn first_look(&self, known: &mut u32, number: usize, way: Way) -> u32 {
        if way.through {
            // No cliff stops a trip through the mountains, but a border does.
            if !way.first && !self.ground.open(self.game, way.index) {
                return NO_WAY;
            }
            let (cost, shore) = self.price(way);
            return cost * 2 + u32::from(shore);
        }
        let place = WAY_BITS * number as u32;
        let closed = self.closed(way.at, way.index);
        if closed {
            *known |= CLOSED << place;
            if !way.first {
                return NO_WAY;
            }
        }
        let (cost, shore) = self.price(way);
        if !closed {
            let code = if !shore {
                if cost < CLOSED {
                    cost
                } else {
                    0
                }
            } else if cost != 0 && cost % ONE_MOVE == 0 && cost / ONE_MOVE < WAYS - CLOSED {
                CLOSED + cost / ONE_MOVE
            } else {
                0
            };
            *known |= code << place;
        }
        cost * 2 + u32::from(shore)
    }

    /// Whether borders, the ground or a cliff end every road here.
    #[inline(always)]
    fn closed(&self, at: usize, index: usize) -> bool {
        let (from, to) = (&self.tiles[at], &self.tiles[index]);
        !self.ground.open(self.game, index)
            || (!self.climbs_cliffs
                && from.cliff_edges != [false; 6]
                && self.game.cliff_stands_between(from, to))
    }

    /// What the way costs in quarters, and whether it leads aboard or ashore.
    #[inline(always)]
    fn price(&self, way: Way) -> (u32, bool) {
        let (g, tables) = (self.game, self.tables);
        let (from, to) = (&self.tiles[way.at], &self.tiles[way.index]);
        let departure = movement::StepPosition {
            tile: from,
            embarked: way.aboard,
        };
        let arrival = (self.position)(to);
        let shore = way.aboard != arrival.embarked;
        let price = if way.through {
            g.trip_price(&self.terms, from, to)
        } else {
            g.price_step_for_flood(
                &self.terms,
                tables,
                departure,
                way.at,
                from.road,
                from.river_edges != [false; 6] && !tables.is_water(from),
                from.wonder == Some(tables.golden_gate_bridge),
                &mut None,
                arrival,
                way.index,
                self.cities,
            )
        };
        (quarters(price), shore)
    }
}

/// The Movement a unit has where a night ends, ashore and aboard, once it was asked. 0 until
/// then, and always where each tile may give another Movement.
struct Rooms {
    ashore: u32,
    aboard: u32,
    one_on_all_ground: bool,
}

impl Rooms {
    #[inline(always)]
    fn on(&mut self, aboard: bool, ask: impl FnOnce() -> u32) -> u32 {
        let kept = if aboard { self.aboard } else { self.ashore };
        if kept != 0 {
            return kept;
        }
        let room = ask();
        if self.one_on_all_ground {
            if aboard {
                self.aboard = room;
            } else {
                self.ashore = room;
            }
        }
        room
    }
}

/// The least that is left of a road.
struct Ahead<'a, F> {
    from_the_goal: crate::world::Ruler<'a>,
    by_tunnel: Option<F>,
    range: i32,
    per_tile: u32,
}

impl<F: Fn(usize, i32) -> i32> Ahead<'_, F> {
    /// In quarters, from the tile of this number and place.
    #[inline(always)]
    fn of(&self, index: usize, pos: Pos) -> u32 {
        let across = (self.from_the_goal.to_in_loop(pos) - self.range).max(0);
        let steps = match &self.by_tunnel {
            Some(fewest) => fewest(index, across),
            None => across,
        };
        steps as u32 * self.per_tile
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
        let board = self.map.tiles.state_id();
        let rules_ptr = Arc::as_ptr(&self.rules) as usize;
        let tiles = self.map.tiles.values().as_slice();
        let tables = movement::movement_tables(&self.rules);
        let position = self.step_on_tile(unit);
        let (mut allowance, one_on_all_ground) = self.flood_allowance_and_reach(unit);
        let mut whole_on = |at: movement::StepPosition<'_>| quarters(allowance(at)).max(1);
        let here = &tiles[start];
        let wet = tables.is_water(here);
        let other_domain = roads.first_tile_of_domain(board, rules_ptr, tiles, tables, !wet);
        let here_whole = whole_on(position(here));
        let whole =
            other_domain.map_or(here_whole, |tile| here_whole.max(whole_on(position(tile))));
        // Turns lie end to end, each `day` long, and a road's price is where it stops: at the
        // day's end, less the movement left. Some ground gives a unit more movement than the
        // two tiles asked (a chariot's open start), so a day has room for more. No day's
        // movement may reach its length: a step that cost nothing would be walked for ever.
        let day = whole + 12;
        let tunnels_arc = self.tunnels();
        let tunnels = tunnels_arc.as_deref();
        // A trip through the mountains is one step however long it is, so where there are
        // tunnels the way to one and on from another may be shorter than the way across.
        let by_tunnel =
            tunnels.map(|tunnels| tunnels.fewest_steps_to(self.map.tiles.index_of(to), range));
        let at_home = self.road_level_for(unit.owner) + self.satrapies_road_level(unit.owner);
        let per_tile = if at_home >= 4 {
            PER_TILE_WITH_MODERN_ROADS
        } else {
            PER_TILE
        };
        let ahead = Ahead {
            from_the_goal: self.map.ruler(to),
            by_tunnel,
            range,
            per_tile,
        };
        let mut rooms = Rooms {
            ashore: 0,
            aboard: 0,
            one_on_all_ground,
        };
        let mut ask_room = |index: usize| whole_on(position(&tiles[index])).min(day - 1);
        let adjacent = self.map.cached_neighbor_indices();
        let mut known = roads.take_known(self, unit, ground);
        let walker = Walker {
            game: self,
            tiles,
            cities: self.city_by_pos.slots().as_slice(),
            tables,
            // The search has just matched these terms against the kept prices.
            terms: known.payer.terms,
            ground,
            climbs_cliffs: known.payer.climbs_cliffs,
            position: &position,
        };
        let pays_for_shores = walker.terms.amphibious <= 0.0 && !walker.terms.ignores_shores;

        roads.begin(tiles.len(), day);
        let zero = roads.zero;
        let least = zero + day - quarters(unit.moves_left).min(day - 1);
        let reached = roads.reached.as_mut_slice();
        let known_from = known.from.as_mut_slice();
        reached[start] = RoadCost::new(least, 0);
        roads.before[start] = NONE;
        let kind = ahead.of(start, here.pos) as usize;
        roads.queue.held = (kind, kind);
        roads.queue.wait(kind, least, start as u32);
        let mut end = None;
        while let Some((kind, spent, at)) = roads.queue.next() {
            let at = at as usize;
            if reached[at].spent() != spent {
                continue;
            }
            if kind as u32 + least == spent {
                end = Some(at);
                break;
            }
            let steps = reached[at].steps() + 1;
            let first = at == start;
            let from = &tiles[at];
            let uncached;
            let with_exits;
            let mut beside = usize::MAX;
            let mut ways = match adjacent {
                Some(table) => table[at].as_slice(),
                None => {
                    uncached = self.map.neighbor_indices(at);
                    uncached.as_slice()
                }
            };
            let mut known = known_from[at];
            let mut stands = known / BARE;
            let bare = stands != 0;
            if !bare {
                stands = if (walker.position)(from).embarked {
                    ABOARD
                } else {
                    ASHORE
                };
                if tunnels.is_some_and(|tunnels| tunnels.is_door(at)) {
                    let exits = tunnels.and_then(|tunnels| self.tunnel_exits(tunnels, unit, at));
                    let exits = exits.as_deref().unwrap_or_default().iter();
                    let ends = exits.map(|&end| end as u32);
                    beside = ways.len();
                    with_exits = ways.iter().copied().chain(ends).collect::<Vec<_>>();
                    ways = with_exits.as_slice();
                } else if from.road == 0 {
                    known_from[at] |= stands * BARE;
                }
            }
            let aboard = stands == ABOARD;
            let whole = rooms.on(aboard, || ask_room(at));
            // No way on from here spends less than this, so a tile already reached for that
            // or less is passed over before its step is looked at.
            let least_step = if bare || from.road == 0 {
                whole.min(ONE_MOVE)
            } else {
                1
            };
            let (night, left) = departure(spent, zero, day, whole);
            // Even a free step cannot arrive before the next departure.
            let cheapest = RoadCost::new((spent + least_step).max(night - left), steps);
            for (number, &index) in ways.iter().enumerate() {
                let index = index as usize;
                let code = known % WAYS;
                known /= WAYS;
                debug_assert!(code == 0 || (code == CLOSED) == walker.closed(at, index));
                if code == CLOSED && !first {
                    continue;
                }
                // The way back to a tile already reached sooner is not looked at.
                let there = reached[index];
                if cheapest >= there {
                    continue;
                }
                let (cost, shore) = if code == 0 || code == CLOSED {
                    let way = Way {
                        at,
                        index,
                        through: number >= beside,
                        aboard,
                        first,
                    };
                    let read = walker.first_look(&mut known_from[at], number, way);
                    if read == NO_WAY {
                        continue;
                    }
                    (read / 2, read % 2 != 0)
                } else if code > CLOSED {
                    ((code - CLOSED) * ONE_MOVE, true)
                } else {
                    (code, false)
                };
                debug_assert!(
                    code == 0
                        || (cost, shore)
                            == walker.price(Way {
                                at,
                                index,
                                through: false,
                                aboard,
                                first,
                            })
                );
                let (night, left) = if left < cost && left < whole {
                    // Tomorrow, with all of its movement.
                    (night + day, whole)
                } else {
                    (night, left)
                };
                // No tile leaves a unit more than it would have there after a night, and one
                // that goes aboard or ashore pays for that out of what it would have there.
                let left = if shore && pays_for_shores {
                    let room = rooms.on(!aboard, || ask_room(index));
                    left.min(room).saturating_sub(cost)
                } else if left <= cost + ONE_MOVE {
                    left.saturating_sub(cost)
                } else if one_on_all_ground && !shore {
                    (left - cost).min(whole)
                } else {
                    // Where each tile may give another Movement, that is dear to ask.
                    if RoadCost::new(night - (left - cost), steps) >= there {
                        continue;
                    }
                    (left - cost).min(rooms.on(aboard != shore, || ask_room(index)))
                };
                let after = night - left;
                debug_assert!(after >= spent + least_step && (left > 0 || after > least));
                let arrival = RoadCost::new(after, steps);
                if arrival >= there {
                    continue;
                }
                if first {
                    if !self.can_enter_neighbor(unit.id, from.pos, tiles[index].pos) {
                        continue;
                    }
                    roads.first_step_off_ground |= !ground.open(self, index);
                }
                reached[index] = arrival;
                roads.before[index] = at as u32;
                let kind = after + ahead.of(index, tiles[index].pos) - least;
                roads.queue.wait(kind as usize, after, index as u32);
            }
        }
        roads.known.push(known);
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
