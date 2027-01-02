//! How far a Trade Route reaches, by which way, and what that adds to its Gold.
//!
//! A Trader has a number of tiles to walk and not a distance to span:
//! `TRADE_ROUTE_BASE_RANGE` 15 from a city's land and twice that from its
//! shore, once Traders can embark. It changes between land and water only at a
//! City Center, a Harbor or a Canal, and it lands with 15 tiles at the most. A
//! Trading Post of the route owner's on the way, in any city but an enemy's,
//! fills it up again: `TRADE_ROUTE_LAND_RANGE_REFUEL` 15,
//! `TRADE_ROUTE_WATER_RANGE_REFUEL` 30. A trip through a mountain range by its
//! tunnels is one tile, however long.
//!
//! Of the ways within that range it takes the one that costs a walker least,
//! which is seldom the shortest where there are hills, woods or roads.
//! `docs/FIDELITY.md`, "How far a Trade Route reaches" and "The way a Trader
//! goes", has the live counts, and "What a route's way adds to its Gold" those
//! of the bonus.

use super::super::movement::{MovementTables, Tunnels};
use super::super::*;

/// `TRADE_ROUTE_BASE_RANGE` and `TRADE_ROUTE_LAND_RANGE_REFUEL`.
const LAND_RANGE: u8 = 15;
/// `TRADE_ROUTE_WATER_RANGE_REFUEL`, which a route that starts afloat has too.
const WATER_RANGE: u8 = 30;
/// `TRAIT_WATER_TRADE_ROUTE_RANGE`, Portugal's.
const PORTUGUESE_WATER_RANGE: u8 = 15;

/// What a player's Traders can do, whatever city they leave from.
#[derive(Clone, PartialEq, Eq)]
struct TraderRange {
    /// Tiles on water from a shore or a post; none before Traders embark.
    water: Option<u8>,
    /// The cities that hold a Trading Post of the player's, an enemy's left out.
    posts: Vec<u32>,
}

// What a route finds on a tile, all that its search reads of the map.
/// A City Center stands here.
const CITY: u8 = 1;
/// The way across is by water.
const WATER: u8 = 2;
/// Land and water meet: a City Center, a Harbor or a Canal.
const MEETS: u8 = 4;
/// Neither a mountain nor ice.
const OPEN: u8 = 8;
/// A Railroad, `Tile::road` 5.
const RAILROAD: u8 = 16;
const RAILROAD_LEVEL: u8 = 5;
/// A Canal, the Panama Canal or the Golden Gate Bridge.
const PORTAL: u8 = 32;
/// The two bits above hold what stepping onto the tile costs, less one, or
/// `PAVED` for a road, which costs 1.
const COST_SHIFT: u32 = 6;
const PAVED: u8 = 3;
/// The dearest step: hills under woods.
const DEAREST: usize = 3;

/// `TRADE_ROUTE_TRANSPORTATION_EFFICIENCY_SCORE_WATER_TILE` and
/// `_SCORE_BEST_ROUTE_TILE`.
const FAST_TILE: u32 = 2;
/// `TRADE_ROUTE_TRANSPORTATION_EFFICIENCY_SCORE_PORTAL_USE`, for those two and
/// for each trip through a mountain range.
const PORTAL_USE: u32 = 15;
/// The bonus is kept in 256ths, as the host cuts it.
const WHOLE: u32 = 256;

/// The way of a route on the road, fixed when its Trader leaves.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouteWay {
    pub origin: u32,
    pub dest: u32,
    /// The unit that departed, for its movement trail while it is off the
    /// unit list. Older saves kept only the way.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trader: Option<u32>,
    /// What it adds to the Gold of the destination's districts, in 256ths. It
    /// grows as Railroads are laid under the Trader.
    pub share: u16,
    /// The tiles stepped onto, the destination the last.
    pub tiles: Vec<Pos>,
}

/// The way a Trader would take to a city within its range.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::game) struct Way {
    /// See [`RouteWay::share`].
    pub(super) share: u16,
    /// See [`RouteWay::tiles`].
    pub(in crate::game) tiles: Arc<[Pos]>,
}

/// The cities a Trader reaches, each with the way there.
pub(in crate::game) type TradeWays = Arc<BTreeMap<Pos, Way>>;

/// By tile index, the tiles that tunnels lead to from there.
type Trips = BTreeMap<usize, Vec<usize>>;

/// The cities each origin reaches and the ways there, kept until the ground a
/// route crosses is another. Tiles are written on nearly every order, and
/// hardly ever so.
#[derive(Clone, Default)]
pub(in crate::game) struct TradeReaches {
    /// `TileGrid::state_id` when `ground` was last brought up to date.
    state: u64,
    /// By tile index, the bits above.
    ground: Vec<u8>,
    /// The tunnels of that state, and where they lead.
    tunnels: Option<Arc<Tunnels>>,
    trips: Trips,
    /// By tile index, the fewest steps to a city; empty until asked for.
    to_a_city: Vec<u8>,
    /// [`Game::least_of_use`] of these; empty until asked for.
    least: Vec<[u8; 2]>,
    kept: Kept,
}

/// By player and origin: the range it was worked out for, and the cities. A
/// copy of the board adds to the same ones until the ground differs.
#[derive(Clone, Default)]
struct Kept(Arc<std::sync::Mutex<KeptWays>>);

type KeptWays = crate::fast_map::FastMap<(usize, Pos), (TraderRange, TradeWays)>;

#[cfg(test)]
impl TradeReaches {
    pub(in crate::game) fn searches_kept(&self) -> usize {
        self.kept.ways().len()
    }
}

impl Kept {
    fn ways(&self) -> std::sync::MutexGuard<'_, KeptWays> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn is_empty(&self) -> bool {
        self.ways().is_empty()
    }

    /// Start anew, and leave the others theirs. One that is still empty is
    /// theirs too: what is found on this ground would be an answer on theirs.
    fn forget(&mut self) {
        match Arc::get_mut(&mut self.0) {
            Some(own) => own
                .get_mut()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .clear(),
            None => *self = Self::default(),
        }
    }
}

impl Game {
    /// The most a way can add to a route's Gold, in 256ths
    /// (`TRADE_ROUTE_TRANSPORTATION_EFFICIENCY_MAX_RATIO`).
    fn most_of_a_way(&self) -> u32 {
        let ratio = self
            .rules
            .parameters
            .trade_route_transportation_efficiency_max_ratio;
        (ratio * f64::from(WHOLE)) as u32
    }

    /// Whether a Trade Route of `pid`'s from `origin` gets as far as `dest`.
    pub(super) fn trade_route_reaches(&self, pid: usize, origin: Pos, dest: Pos) -> bool {
        self.trade_route_way(pid, origin, dest).is_some()
    }

    /// The way a Trader of `pid`'s that left now would take from `origin` to
    /// `dest`; `None` out of range.
    pub(in crate::game) fn trade_route_way(
        &self,
        pid: usize,
        origin: Pos,
        dest: Pos,
    ) -> Option<Way> {
        if let Some(ways) = self.memo.trade_ways.get(&(pid, origin)) {
            let way = ways.get(&dest).cloned();
            debug_assert_eq!(
                way.as_ref(),
                self.trade_ways(pid, origin, self.trader_range(pid))
                    .get(&dest)
            );
            return way;
        }
        let range = self.trader_range(pid);
        // Without a tunnel no path is shorter than the line between the two.
        let longest = range.water.unwrap_or(0).max(LAND_RANGE);
        if range.posts.is_empty()
            && self.wdist(origin, dest) > i32::from(longest)
            && self.tunnels().is_none()
        {
            return None;
        }
        let ways = self.trade_ways(pid, origin, range);
        self.memo.trade_ways.keep((pid, origin), Arc::clone(&ways));
        ways.get(&dest).cloned()
    }

    /// Every city a route of `pid`'s reaches from `origin`, each with its way.
    fn trade_ways(&self, pid: usize, origin: Pos, range: TraderRange) -> TradeWays {
        let mut reaches = self.query_memo.trade_reaches.borrow_mut();
        self.read_trade_ground(&mut reaches);
        let TradeReaches {
            ground,
            trips,
            to_a_city,
            least,
            kept,
            ..
        } = &mut *reaches;
        if let Some((of, cities)) = kept.ways().get(&(pid, origin)) {
            if *of == range {
                return Arc::clone(cities);
            }
        }
        if to_a_city.is_empty() {
            *to_a_city = self.steps_to_a_city(ground, trips);
        }
        if least.is_empty() {
            *least = Self::least_of_use(ground, to_a_city);
        }
        let cities = self.cities_a_trader_reaches(ground, trips, least, origin, &range);
        let cities = Arc::new(cities);
        kept.ways()
            .insert((pid, origin), (range, Arc::clone(&cities)));
        cities
    }

    /// A copy of this board for looking up routes, which knows the ground and
    /// shares the searches made on either.
    pub(in crate::game) fn clone_for_route_searches(&self) -> Self {
        let mut board = self.speculative_clone();
        let mut reaches = self.query_memo.trade_reaches.borrow_mut();
        self.read_trade_ground(&mut reaches);
        *board.query_memo.trade_reaches.get_mut() = reaches.clone();
        board
    }

    /// The cities `pid` may start a route to from its city `origin`, in order.
    /// For a caller that goes through them: what its Traders can do and how
    /// far they get are looked up once, not for every city.
    pub(crate) fn trade_route_destinations(
        &self,
        pid: usize,
        origin: u32,
    ) -> impl Iterator<Item = u32> + '_ {
        let ways = std::cell::OnceCell::new();
        self.cities.keys().copied().filter(move |&dest| {
            let reaches = |from: Pos, to: Pos| {
                ways.get_or_init(|| {
                    self.memo.trade_ways.remembered((pid, from), || {
                        self.trade_ways(pid, from, self.trader_range(pid))
                    })
                })
                .contains_key(&to)
            };
            self.validate_trade_route(pid, origin, dest, reaches)
                .is_ok()
        })
    }

    /// The Gold the way itself would add to a route of `pid`'s that left now:
    /// a part of what the districts of a city abroad pay.
    pub(super) fn offered_way_gold(&self, pid: usize, origin: &City, dest: &City) -> f64 {
        if dest.owner == pid {
            return 0.0;
        }
        let way = self.trade_route_way(pid, origin.pos, dest.pos);
        self.way_gold(dest, way.map_or(0, |way| way.share))
    }

    /// The same for a route on the road.
    pub(in crate::game) fn route_way_gold(&self, origin: u32, dest: &City) -> f64 {
        self.way_gold(dest, self.route_share(origin, dest.id))
    }

    /// The Gold of the way a route of `pid`'s on the road took. A board that does not know
    /// the way, one that mirrors a host or an old save, looks for the one to take now.
    pub(super) fn taken_way_gold(&self, pid: usize, origin: &City, dest: &City) -> f64 {
        match self.kept_way(origin.id, dest.id) {
            Some(way) => self.way_gold(dest, way.share),
            None => self.offered_way_gold(pid, origin, dest),
        }
    }

    /// The share the way of that route has now.
    pub(in crate::game) fn route_share(&self, origin: u32, dest: u32) -> u16 {
        self.known_route_share(origin, dest).unwrap_or(0)
    }

    /// The same, or nothing if the way of that route is not known.
    pub(in crate::game) fn known_route_share(&self, origin: u32, dest: u32) -> Option<u16> {
        self.kept_way(origin, dest).map(|way| way.share)
    }

    /// The way of the route on the road from `origin` to `dest`.
    pub(super) fn kept_way(&self, origin: u32, dest: u32) -> Option<&RouteWay> {
        self.route_ways
            .iter()
            .find(|way| (way.origin, way.dest) == (origin, dest))
    }

    /// The same while its Trader walks it.
    pub(super) fn way_on_the_road(&self, origin: u32, dest: u32) -> Option<&RouteWay> {
        self.kept_way(origin, dest).filter(|_| {
            self.routes
                .iter()
                .any(|route| (route.origin, route.dest) == (origin, dest))
        })
    }

    /// The tiles of a route's way, the city it leaves among them: of the way
    /// it walks, or of the one it would take now. Where neither is known, of
    /// the line between the two, and no way is shorter.
    pub(in crate::game) fn route_length(&self, owner: usize, origin: &City, dest: &City) -> usize {
        let steps = match self.way_on_the_road(origin.id, dest.id) {
            Some(way) => way.tiles.len(),
            None => self
                .trade_route_way(owner, origin.pos, dest.pos)
                .map_or(0, |way| way.tiles.len()),
        };
        1 + match steps {
            0 => self.wdist(origin.pos, dest.pos) as usize,
            _ => steps,
        }
    }

    /// Foreign routes that cross the City Center of `city` and go on. As one
    /// starts, the host adds it to `m_iNumForeignRoutesPassingThrough` of each
    /// foreign City Center on its way (`b59834`), the one it ends in too.
    pub(in crate::game) fn foreign_routes_through(&self, city: &City) -> f64 {
        let crosses = |way: &&RouteWay| way.dest != city.id && way.tiles.contains(&city.pos);
        let foreign = |way: &RouteWay| {
            self.routes.iter().any(|route| {
                (route.origin, route.dest) == (way.origin, way.dest) && route.owner != city.owner
            })
        };
        (self.route_ways.iter().filter(crosses))
            .filter(|way| foreign(way))
            .count() as f64
    }

    fn way_gold(&self, dest: &City, share: u16) -> f64 {
        if share == 0 {
            return 0.0;
        }
        self.route_yields_for_city(dest, false).gold * f64::from(share) / f64::from(WHOLE)
    }

    /// Fix the way of the route `pid`'s Trader takes from `origin` to `dest`.
    pub(super) fn keep_route_way(&mut self, pid: usize, trader: u32, origin: u32, dest: u32) {
        let (from, to) = (&self.cities[&origin], &self.cities[&dest]);
        let abroad = to.owner != pid;
        let way = self.trade_route_way(pid, from.pos, to.pos);
        self.forget_ended_ways();
        self.route_ways
            .retain(|kept| (kept.origin, kept.dest) != (origin, dest));
        if let Some(way) = way {
            self.route_ways.push(RouteWay {
                origin,
                dest,
                trader: Some(trader),
                share: if abroad { way.share } else { 0 },
                tiles: way.tiles.to_vec(),
            });
        }
    }

    /// Forget the ways of routes that ended.
    pub(super) fn forget_ended_ways(&mut self) {
        let routes = &self.routes;
        self.route_ways.retain(|way| {
            routes
                .iter()
                .any(|route| (route.origin, route.dest) == (way.origin, way.dest))
        });
    }

    /// Count again what the ways of `pid`'s routes abroad are worth, for the
    /// Railroads laid since.
    pub(super) fn value_route_ways(&mut self, pid: usize) {
        let abroad = |way: &RouteWay| {
            self.cities.owner_of(way.origin) == Some(pid)
                && self.cities.owner_of(way.dest) != Some(pid)
        };
        if !self.route_ways.iter().any(abroad) {
            return;
        }
        let mut reaches = self.query_memo.trade_reaches.borrow_mut();
        self.read_trade_ground(&mut reaches);
        let tiles = &self.map.tiles;
        let worth = |pos: Pos| {
            tiles
                .index_of(pos)
                .map_or(0, |index| tile_score(reaches.ground[index]))
        };
        let most = self.most_of_a_way();
        let shares: Vec<(usize, u16)> = self
            .route_ways
            .iter()
            .enumerate()
            .filter(|(_, way)| abroad(way))
            .map(|(index, way)| {
                let mut stood = self.cities[&way.origin].pos;
                let mut score = 0;
                for &pos in &way.tiles {
                    // Only a trip through the mountains goes further than a tile.
                    if self.wdist_capped(stood, pos, 1) != 1 {
                        score += PORTAL_USE;
                    }
                    score += worth(pos);
                    stood = pos;
                }
                (index, share_of(score, way.tiles.len() as u32, most))
            })
            .collect();
        drop(reaches);
        for (index, share) in shares {
            let way = &mut self.route_ways[index];
            if way.share != share {
                way.share = share;
                self.query_memo.forget_kept_city(way.origin);
            }
        }
    }

    /// Read again the tiles written since the last look, and forget every
    /// reach if a route finds something else on one of them.
    fn read_trade_ground(&self, reaches: &mut TradeReaches) {
        let tiles = &self.map.tiles;
        let TradeReaches {
            state,
            ground,
            tunnels,
            trips,
            to_a_city,
            least,
            kept,
        } = reaches;
        let written = tiles
            .single_writes_since_state(*state)
            .filter(|_| ground.len() == tiles.len());
        if written.is_some_and(|changes| changes.is_empty()) {
            return;
        }
        // Invalidate the shared searches once, even on a full map read.
        // For a partial read, only cities and tunnel trips affect the distances.
        let costs = self.movement_tables();
        let mut changed = 0;
        if let Some(written) = written {
            for index in written.iter().filter_map(|&(_, _, at)| tiles.index_of(at?)) {
                let found = self.trade_ground(index, costs);
                changed |= ground[index] ^ found;
                ground[index] = found;
            }
        } else {
            ground.clear();
            ground.extend((0..tiles.len()).map(|index| self.trade_ground(index, costs)));
            changed = u8::MAX;
        }
        *state = tiles.state_id();
        let now = self.tunnels();
        if now.as_ref().map(Arc::as_ptr) != tunnels.as_ref().map(Arc::as_ptr) {
            let lead = now.as_ref().map(|now| self.trader_trips(now));
            let lead = lead.unwrap_or_default();
            if *trips != lead {
                *trips = lead;
                changed = u8::MAX;
            }
            *tunnels = now;
        }
        if changed & CITY != 0 {
            to_a_city.clear();
        }
        if changed != 0 {
            least.clear();
            kept.forget();
        }
    }

    fn trade_ground(&self, index: usize, costs: &MovementTables) -> u8 {
        let tile = &self.map.tiles.values().as_slice()[index];
        let is_city = self.city_by_pos.get_index(index).is_some();
        let bit = |holds: bool, bit: u8| if holds { bit } else { 0 };
        let holds = |family| {
            tile.district
                .is_some_and(|district| self.district_is_family(district, family))
        };
        let is_canal = holds(crate::name!("canal"));
        let changes_here = is_canal || holds(crate::name!("harbor"));
        let is_water = self.rules.terrains[tile.terrain].water;
        let cost = if is_city || is_water {
            0
        } else if tile.road > 0 {
            PAVED
        } else {
            (costs.move_cost(&self.rules, tile) as u8).clamp(1, DEAREST as u8) - 1
        };
        let is_portal = is_canal
            || tile.wonder.is_some_and(|wonder| {
                let spec = &self.rules.wonders[wonder];
                spec.effects
                    .get_name(crate::name!("trade_route_portal"))
                    .is_some()
            });
        bit(is_city, CITY)
            | bit(is_water, WATER)
            | bit(is_city || changes_here, MEETS)
            | bit(self.rules.is_passable(tile), OPEN)
            | bit(tile.road == RAILROAD_LEVEL, RAILROAD)
            | bit(is_portal, PORTAL)
            | cost << COST_SHIFT
    }

    fn trader_range(&self, pid: usize) -> TraderRange {
        let portuguese = self.owns_civ_unique(pid, "Portugal");
        let sails = portuguese || self.embarkation_from_research(pid, "trader");
        let water = WATER_RANGE
            + if portuguese {
                PORTUGUESE_WATER_RANGE
            } else {
                0
            };
        let mut posts = Vec::new();
        if self.civ_effect(pid, crate::name!("free_trading_posts")) > 0.0 {
            posts = self.player_city_ids(pid);
        } else {
            let open = |city: &City| !self.is_at_war(pid, city.owner);
            let held = self.players[pid].counters.trading_posts().iter();
            posts.extend(held.filter(|id| self.cities.get(id).is_some_and(open)));
        }
        TraderRange {
            water: sails.then_some(water),
            posts,
        }
    }

    /// The fewest steps from each tile to a city, whatever lies between.
    fn steps_to_a_city(&self, ground: &[u8], trips: &Trips) -> Vec<u8> {
        let mut steps = vec![u8::MAX; ground.len()];
        let is_city = |at: &usize| ground[*at] & CITY != 0;
        let mut queue: Vec<usize> = (0..ground.len()).filter(is_city).collect();
        queue.iter().for_each(|&at| steps[at] = 0);
        let mut asked = 0;
        while let Some(&at) = queue.get(asked) {
            asked += 1;
            let away = steps[at].saturating_add(1);
            let beside = self.map.neighbor_indices(at);
            let beside = beside.as_slice().iter().map(|&near| near as usize);
            for near in beside.chain(trips_from(trips, at).iter().copied()) {
                if steps[near] > away {
                    steps[near] = away;
                    queue.push(near);
                }
            }
        }
        steps
    }

    /// By tile, the tiles a Trader must have left to be of use there, by land
    /// and by water: enough to get to a city still, and more than any has where
    /// that way of travel does not go.
    fn least_of_use(ground: &[u8], to_a_city: &[u8]) -> Vec<[u8; 2]> {
        let least = |(&ground, &to_a_city): (&u8, &u8)| {
            [BY_LAND, BY_WATER].map(|by| {
                let its_own = (ground & WATER != 0) == (by == BY_WATER) && ground & OPEN != 0;
                if its_own || ground & (MEETS | PORTAL) != 0 {
                    to_a_city
                } else {
                    u8::MAX
                }
            })
        };
        ground.iter().zip(to_a_city).map(least).collect()
    }

    /// Every city within the range of a route from `origin`, with the way a
    /// Trader takes there, which is the one that costs least to walk. A tile
    /// costs what its ground does, or 1 under a road, on water and in a city;
    /// a river, going aboard and the way through a mountain range cost nothing.
    /// Of two ways as cheap it takes the
    /// one with less land that has neither road nor city, then the one through
    /// more cities, then the shorter.
    ///
    /// A Trader is let go where it has fewer tiles left than are of use. It
    /// would find nothing, and nor would any it kept from the tile, which has
    /// less. Where one has been, only one with more left is of use after it.
    fn cities_a_trader_reaches(
        &self,
        ground: &[u8],
        trips: &Trips,
        least: &[[u8; 2]],
        origin: Pos,
        range: &TraderRange,
    ) -> BTreeMap<Pos, Way> {
        let tiles = &self.map.tiles;
        let index_of = |pos: Pos| tiles.index_of(pos).expect("a city stands on the map");
        let posts = range.posts.iter().map(|id| index_of(self.cities[id].pos));
        let posts: Vec<usize> = posts.collect();
        let mut least = least.to_vec();
        let origin = index_of(origin);
        let neighbors = self.map.cached_neighbor_indices();
        let mut cities = BTreeMap::new();
        // Each tile a Trader stood on, and which of these it came from.
        let mut trail: Vec<(u32, u32)> = Vec::with_capacity(1024);
        // The Traders still to follow by what they have spent. No step costs
        // more than `DEAREST`, so so many piles and one are enough.
        let mut piles: [Vec<Trader>; DEAREST + 1] = Default::default();
        for (by, left) in full_range(range) {
            let Some(left) = left else { continue };
            least[origin][by] = left + 1;
            piles[0].push(Trader::sets_out(origin, ground[origin], by, left));
        }
        let most = self.most_of_a_way();
        let mut here = Vec::new();
        let mut in_turn: Vec<u64> = Vec::new();
        let mut spent = 0;
        while piles.iter().any(|pile| !pile.is_empty()) {
            here.clear();
            std::mem::swap(&mut here, &mut piles[spent % (DEAREST + 1)]);
            // Of two alike the first to come goes first.
            in_turn.clear();
            in_turn.extend(
                (0..)
                    .zip(&here)
                    .map(|(n, one): (u64, _)| one.order() << 16 | n),
            );
            in_turn.sort_unstable();
            for &next in &in_turn {
                let trader = &here[usize::from(next as u16)];
                let stands = trader.at as usize;
                if ground[stands] & CITY != 0 && stands != origin {
                    let pos = |at: u32| tiles.values().as_slice()[at as usize].pos;
                    cities.entry(pos(trader.at)).or_insert_with(|| Way {
                        share: share_of(trader.score, trader.steps.into(), most),
                        tiles: trader.path(&trail, pos),
                    });
                }
                if trader.left == 0 {
                    continue;
                }
                let by = usize::from(trader.by);
                let left = trader.left - 1;
                let beside = match neighbors {
                    Some(neighbors) => &neighbors[stands],
                    None => &self.map.neighbor_indices(stands),
                };
                // Five steps in six are of no use, mostly as one with more left has been
                // there. All sides are asked about that at once, before anything else.
                let sides = beside.as_slice();
                let mut open = sides.iter().enumerate().fold(0_u32, |open, (side, &at)| {
                    open | u32::from(left >= least[at as usize][by]) << side
                });
                if open == 0 && (by != BY_LAND || trips.is_empty()) {
                    continue;
                }
                // Only a Trader with another step to take can be a predecessor.
                let stood = trail.len() as u32;
                trail.push((trader.at, trader.from));
                let mut step = |at: usize, trip: u32| {
                    // The same tile can occur again, including as a tunnel exit.
                    let needed = &mut least[at];
                    if left < needed[by] {
                        return;
                    }
                    let found = ground[at];
                    let pile = &mut piles[(spent + step_cost(found)) % (DEAREST + 1)];
                    // A step costs the same from every side. A later arrival
                    // helps only if it can go farther, in that mode of travel.
                    let mut send = |mode: usize, left: u8| {
                        if left >= needed[mode] {
                            needed[mode] = left + 1;
                            pile.push(trader.steps_onto(at, found, trip, stood, mode, left));
                        }
                    };
                    if found & MEETS == 0 {
                        send(by, left);
                    } else if posts.contains(&at) {
                        for (mode, range) in full_range(range) {
                            if let Some(left) = range {
                                send(mode, left);
                            }
                        }
                    } else {
                        send(by, left);
                        if range.water.is_some() {
                            let ashore = by == BY_WATER;
                            send(1 - by, if ashore { left.min(LAND_RANGE) } else { left });
                        }
                    }
                };
                // Follow just the open sides, in the original order for ties.
                while open != 0 {
                    let side = open.trailing_zeros() as usize;
                    open &= open - 1;
                    step(sides[side] as usize, 0);
                }
                if by == BY_LAND {
                    for &at in trips_from(trips, stands) {
                        step(at, PORTAL_USE);
                    }
                }
            }
            spent += 1;
        }
        cities
    }
}

/// The tiles of a Trader that leaves a city, by land and, if it can, by water.
fn full_range(range: &TraderRange) -> [(usize, Option<u8>); 2] {
    [(BY_LAND, Some(LAND_RANGE)), (BY_WATER, range.water)]
}

/// The tiles that tunnels lead to from `at`.
fn trips_from(trips: &Trips, at: usize) -> &[usize] {
    trips.get(&at).map_or(&[], Vec::as_slice)
}

/// What it costs to step onto a tile.
fn step_cost(ground: u8) -> usize {
    match ground >> COST_SHIFT {
        PAVED => 1,
        more => usize::from(more) + 1,
    }
}

/// What a tile of a route's way is worth to its Gold.
fn tile_score(ground: u8) -> u32 {
    if ground & PORTAL != 0 {
        PORTAL_USE
    } else if ground & (WATER | RAILROAD) != 0 {
        FAST_TILE
    } else {
        0
    }
}

/// The part that `score` is of a way `steps` tiles long, the city it leaves
/// from counted as well, and `most` at the most.
fn share_of(score: u32, steps: u32, most: u32) -> u16 {
    (score * WHOLE / (steps + 1)).min(most) as u16
}

const BY_LAND: usize = 0;
const BY_WATER: usize = 1;

/// Where a Trader that has not left yet came from.
const NOWHERE: u32 = u32::MAX;

/// A Trader as far as the search has followed it. A search makes a thousand of
/// them and sorts them, so they are small.
#[derive(Clone, Copy)]
struct Trader {
    at: u32,
    /// The last tile it stood on, in the search's trail.
    from: u32,
    /// What its tiles are worth, all but the one it left from.
    score: u32,
    /// The tiles it walked.
    steps: u16,
    /// Those of land with neither a road nor a city.
    bare: u16,
    /// The cities it passed.
    cities: u16,
    by: u8,
    /// The tiles it may still walk.
    left: u8,
}

impl Trader {
    /// Leaving the city at `at`.
    fn sets_out(at: usize, ground: u8, by: usize, left: u8) -> Self {
        let nowhere = Trader {
            at: 0,
            from: NOWHERE,
            score: 0,
            steps: 0,
            bare: 0,
            cities: 0,
            by: 0,
            left: 0,
        };
        // The game scores a way from its second tile on, and divides by them all.
        Trader {
            steps: 0,
            score: 0,
            ..nowhere.steps_onto(at, ground, 0, NOWHERE, by, left)
        }
    }

    /// The same Trader a step further, from the tile `stood` in the trail onto
    /// `at`, with `left` tiles still to walk.
    fn steps_onto(
        &self,
        at: usize,
        ground: u8,
        trip: u32,
        stood: u32,
        by: usize,
        left: u8,
    ) -> Self {
        let bare = ground & (WATER | CITY) == 0 && ground >> COST_SHIFT != PAVED;
        Trader {
            at: at as u32,
            from: stood,
            score: self.score + trip + tile_score(ground),
            steps: self.steps + 1,
            bare: self.bare + u16::from(bare),
            cities: self.cities + u16::from(ground & CITY != 0),
            by: by as u8,
            left,
        }
    }

    /// The path into a city, without the starting tile. The last step is
    /// this Trader's, so it need not be entered in the trail to finish a way.
    fn path(&self, trail: &[(u32, u32)], pos: impl Fn(u32) -> Pos) -> Arc<[Pos]> {
        let mut tiles = Vec::with_capacity(usize::from(self.steps));
        let (mut at, mut from) = (self.at, self.from);
        while from != NOWHERE {
            tiles.push(pos(at));
            (at, from) = trail[from as usize];
        }
        tiles.reverse();
        tiles.into()
    }

    /// Of two that spent as much, the one to follow first: less bare land,
    /// then more cities, then fewer steps. 48 bits.
    fn order(&self) -> u64 {
        u64::from(self.bare) << 32 | u64::from(!self.cities) << 16 | u64::from(self.steps)
    }
}

mod live_frames;

#[cfg(test)]
mod search_tests;
