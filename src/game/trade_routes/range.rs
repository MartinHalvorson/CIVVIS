//! How far a Trade Route reaches, and what its way there adds to its Gold.
//!
//! A Trader has a number of tiles to walk and not a distance to span:
//! `TRADE_ROUTE_BASE_RANGE` 15 from a city's land and twice that from its
//! shore, once Traders can embark. It changes between land and water only at a
//! City Center, a Harbor or a Canal, and it lands with 15 tiles at the most. A
//! Trading Post of the route owner's on the way, in any city but an enemy's,
//! fills it up again: `TRADE_ROUTE_LAND_RANGE_REFUEL` 15,
//! `TRADE_ROUTE_WATER_RANGE_REFUEL` 30. `docs/FIDELITY.md`, "How far a Trade
//! Route reaches", has the live counts, and "What a route's way adds to its
//! Gold" those of the bonus.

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
/// The Golden Gate Bridge or the Panama Canal, open by land and by water.
const PORTAL: u8 = 32;
/// A Trading Post of the route owner's: set for one search only.
const POST: u8 = 64;

/// `TRADE_ROUTE_TRANSPORTATION_EFFICIENCY_SCORE_WATER_TILE` and
/// `_SCORE_BEST_ROUTE_TILE`.
const FAST_TILE: u32 = 2;
/// `TRADE_ROUTE_TRANSPORTATION_EFFICIENCY_SCORE_PORTAL_USE`.
const PORTAL_USE: u32 = 15;
/// The bonus is kept in 256ths, as the host cuts it, and
/// `TRADE_ROUTE_TRANSPORTATION_EFFICIENCY_MAX_RATIO` 1 is the most it can be.
const WHOLE: u32 = 256;

/// What a route's way adds to the Gold of its destination's districts, fixed
/// when its Trader leaves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouteBonus {
    pub origin: u32,
    pub dest: u32,
    /// In 256ths of that Gold.
    pub share: u16,
}

/// The cities a Trader reaches, each with what the way there adds in 256ths.
type TradeWays = Arc<BTreeMap<Pos, u16>>;

/// The cities each origin reaches with the bonus of the way there, kept until
/// the ground a route crosses is another. Tiles are written on nearly every order, and hardly ever so.
#[derive(Default)]
pub(in crate::game) struct TradeReaches {
    /// `TileGrid::state_id` when `ground` was last brought up to date.
    state: u64,
    /// By tile index, the bits above.
    ground: Vec<u8>,
    /// By player and origin: the range it was worked out for, and the cities.
    kept: crate::fast_map::FastMap<(usize, Pos), (TraderRange, TradeWays)>,
}

impl Game {
    /// Whether a Trade Route of `pid`'s from `origin` gets as far as `dest`.
    pub(super) fn trade_route_reaches(&self, pid: usize, origin: Pos, dest: Pos) -> bool {
        self.trade_route_way(pid, origin, dest).is_some()
    }

    /// What the way from `origin` to `dest` adds to a route of `pid`'s, in
    /// 256ths of the destination's district Gold; `None` out of range.
    pub(super) fn trade_route_way(&self, pid: usize, origin: Pos, dest: Pos) -> Option<u16> {
        let range = self.trader_range(pid);
        // No path is shorter than the line between the two.
        let longest = range.water.unwrap_or(0).max(LAND_RANGE);
        if range.posts.is_empty() && self.wdist(origin, dest) > i32::from(longest) {
            return None;
        }
        self.trade_ways(pid, origin, range).get(&dest).copied()
    }

    /// Every city a route of `pid`'s reaches from `origin`, each with what its
    /// way adds.
    fn trade_ways(&self, pid: usize, origin: Pos, range: TraderRange) -> TradeWays {
        let mut reaches = self.query_memo.trade_reaches.borrow_mut();
        self.read_trade_ground(&mut reaches);
        let TradeReaches { ground, kept, .. } = &mut *reaches;
        if let Some((of, cities)) = kept.get(&(pid, origin)) {
            if *of == range {
                return Arc::clone(cities);
            }
        }
        let cities = Arc::new(self.cities_a_trader_reaches(ground, origin, &range));
        kept.insert((pid, origin), (range, Arc::clone(&cities)));
        cities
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
                ways.get_or_init(|| self.trade_ways(pid, from, self.trader_range(pid)))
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
        let share = self.trade_route_way(pid, origin.pos, dest.pos).unwrap_or(0);
        self.way_gold(dest, share)
    }

    /// The same for a route on the road, as it was when its Trader left.
    pub(in crate::game) fn route_way_gold(&self, origin: u32, dest: &City) -> f64 {
        self.way_gold(dest, self.route_share(origin, dest.id))
    }

    /// The share that route left with.
    pub(in crate::game) fn route_share(&self, origin: u32, dest: u32) -> u16 {
        self.route_bonuses
            .iter()
            .find(|bonus| (bonus.origin, bonus.dest) == (origin, dest))
            .map_or(0, |bonus| bonus.share)
    }

    fn way_gold(&self, dest: &City, share: u16) -> f64 {
        if share == 0 {
            return 0.0;
        }
        self.route_yields_for_city(dest, false).gold * f64::from(share) / f64::from(WHOLE)
    }

    /// Fix the bonus of the route `pid`'s Trader takes from `origin` to `dest`,
    /// and forget those of routes that ended.
    pub(super) fn note_route_bonus(&mut self, pid: usize, origin: u32, dest: u32) {
        let (from, to) = (&self.cities[&origin], &self.cities[&dest]);
        let share = if to.owner == pid {
            0
        } else {
            self.trade_route_way(pid, from.pos, to.pos).unwrap_or(0)
        };
        let routes = &self.routes;
        self.route_bonuses.retain(|bonus| {
            (bonus.origin, bonus.dest) != (origin, dest)
                && routes
                    .iter()
                    .any(|route| (route.origin, route.dest) == (bonus.origin, bonus.dest))
        });
        if share > 0 {
            self.route_bonuses.push(RouteBonus {
                origin,
                dest,
                share,
            });
        }
    }

    /// Read again the tiles written since the last look, and forget every
    /// reach if a route finds something else on one of them.
    fn read_trade_ground(&self, reaches: &mut TradeReaches) {
        let tiles = &self.map.tiles;
        let TradeReaches {
            state,
            ground,
            kept,
        } = reaches;
        let mut read = |index: usize, ground: &mut Vec<u8>| {
            let found = self.trade_ground(index);
            if ground[index] != found {
                ground[index] = found;
                kept.clear();
            }
        };
        match tiles.single_writes_since_state(*state) {
            Some(written) if ground.len() == tiles.len() => {
                for index in written.iter().filter_map(|&(_, _, at)| tiles.index_of(at?)) {
                    read(index, ground);
                }
            }
            _ => {
                ground.clear();
                ground.resize(tiles.len(), u8::MAX);
                for index in 0..tiles.len() {
                    read(index, ground);
                }
            }
        }
        *state = tiles.state_id();
    }

    fn trade_ground(&self, index: usize) -> u8 {
        let tile = &self.map.tiles.values().as_slice()[index];
        let is_city = self.city_by_pos.get_index(index).is_some();
        let bit = |holds: bool, bit: u8| if holds { bit } else { 0 };
        let changes_here = tile.district.is_some_and(|district| {
            self.district_is_family(district, crate::name!("harbor"))
                || self.district_is_family(district, crate::name!("canal"))
        });
        let is_portal = tile.wonder.is_some_and(|wonder| {
            let spec = &self.rules.wonders[wonder];
            spec.effects
                .get_name(crate::name!("trade_route_portal"))
                .is_some()
        });
        bit(is_city, CITY)
            | bit(self.rules.terrains[tile.terrain].water, WATER)
            | bit(is_city || changes_here, MEETS)
            | bit(self.rules.is_passable(tile), OPEN)
            | bit(tile.road == RAILROAD_LEVEL, RAILROAD)
            | bit(is_portal, PORTAL)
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
        } else if self.players[pid].counters.has_trading_post_rules() {
            self.players[pid].counters.for_each_rule_in_range(
                "trading_post_city:",
                "trading_post_city;",
                |key, _| {
                    let id = key["trading_post_city:".len()..].parse().unwrap_or(0);
                    let open = |city: &City| !self.is_at_war(pid, city.owner);
                    if self.cities.get(&id).is_some_and(open) {
                        posts.push(id);
                    }
                },
            );
        }
        TraderRange {
            water: sails.then_some(water),
            posts,
        }
    }

    /// Every city within the range of a route from `origin`, with the bonus of
    /// the way a Trader takes there: the fewest tiles, of two such ways the one
    /// past more posts, and then the one with more water and Railroads.
    fn cities_a_trader_reaches(
        &self,
        ground: &[u8],
        origin: Pos,
        range: &TraderRange,
    ) -> BTreeMap<Pos, u16> {
        let tiles = &self.map.tiles;
        let index_of = |pos: Pos| tiles.index_of(pos).expect("a city stands on the map");
        let mut ground = ground.to_vec();
        for post in &range.posts {
            ground[index_of(self.cities[post].pos)] |= POST;
        }
        let origin = index_of(origin);
        let mut cities = BTreeMap::new();
        // The most tiles a Trader had left on each tile, by land and by water,
        // one more than that: 0 is a tile not reached.
        let mut most = vec![[0u8; 2]; tiles.len()];
        let mut here = Vec::new();
        let mut next: Vec<Trader> = Vec::new();
        Trader::sets_out(origin, range).for_each(|mut trader| {
            trader.crosses(ground[origin]);
            most[origin][trader.by] = trader.left + 1;
            here.push(trader);
        });
        let mut steps = 0u32;
        while !here.is_empty() {
            here.sort_by_key_shared(|trader| std::cmp::Reverse((trader.posts, trader.score)));
            for trader in &here {
                if ground[trader.at] & CITY != 0 && trader.at != origin {
                    let share = trader.score * WHOLE / (steps + 1);
                    cities
                        .entry(tiles.values().as_slice()[trader.at].pos)
                        .or_insert(share.min(WHOLE) as u16);
                }
                if trader.left == 0 {
                    continue;
                }
                for &at in self.map.neighbor_indices(trader.at).as_slice() {
                    let at = at as usize;
                    let found = ground[at];
                    let meets = found & MEETS != 0;
                    let is_water = found & WATER != 0;
                    if !meets
                        && found & PORTAL == 0
                        && (is_water != (trader.by == BY_WATER) || found & OPEN == 0)
                    {
                        continue;
                    }
                    let mut there = Trader {
                        at,
                        left: trader.left - 1,
                        ..*trader
                    };
                    // The better way comes first, so a later one to the same
                    // tile is of use only with more tiles left.
                    let mut go_on = |to: Trader| {
                        let left = &mut most[to.at][to.by];
                        if to.left >= *left {
                            *left = to.left + 1;
                            next.push(to);
                        }
                    };
                    there.crosses(found);
                    if found & POST != 0 {
                        there.posts += 1;
                        Trader::sets_out(at, range).for_each(|full| {
                            go_on(Trader {
                                by: full.by,
                                left: full.left,
                                ..there
                            });
                        });
                        continue;
                    }
                    go_on(there);
                    if meets && range.water.is_some() {
                        let ashore = if trader.by == BY_WATER {
                            LAND_RANGE
                        } else {
                            u8::MAX
                        };
                        go_on(Trader {
                            by: 1 - trader.by,
                            left: there.left.min(ashore),
                            ..there
                        });
                    }
                }
            }
            std::mem::swap(&mut here, &mut next);
            next.clear();
            steps += 1;
        }
        cities
    }
}

const BY_LAND: usize = 0;
const BY_WATER: usize = 1;

/// A Trader as far as the search has followed it.
#[derive(Clone, Copy)]
struct Trader {
    at: usize,
    by: usize,
    /// The tiles it may still walk.
    left: u8,
    /// The Trading Posts it passed.
    posts: u16,
    /// What its tiles are worth, the first and the last included.
    score: u32,
}

impl Trader {
    /// Leaving a city with a full range, by land and, if it can, by water.
    fn sets_out(at: usize, range: &TraderRange) -> impl Iterator<Item = Trader> {
        let by_water = range.water.map(|left| (BY_WATER, left));
        std::iter::once((BY_LAND, LAND_RANGE))
            .chain(by_water)
            .map(move |(by, left)| Trader {
                at,
                by,
                left,
                posts: 0,
                score: 0,
            })
    }

    fn crosses(&mut self, ground: u8) {
        if ground & PORTAL != 0 {
            self.score += PORTAL_USE;
        } else if ground & (WATER | RAILROAD) != 0 {
            self.score += FAST_TILE;
        }
    }
}

#[cfg(test)]
mod search_tests;
