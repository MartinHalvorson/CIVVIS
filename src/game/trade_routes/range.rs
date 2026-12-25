//! How far a Trade Route reaches.
//!
//! A Trader has a number of tiles to walk and not a distance to span:
//! `TRADE_ROUTE_BASE_RANGE` 15 from a city's land and twice that from its
//! shore, once Traders can embark. It changes between land and water only at a
//! City Center or a Harbor, and it lands with 15 tiles at the most. A Trading
//! Post of the route owner's on the way, in any city but an enemy's, fills it
//! up again:
//! `TRADE_ROUTE_LAND_RANGE_REFUEL` 15, `TRADE_ROUTE_WATER_RANGE_REFUEL` 30.
//! `docs/FIDELITY.md`, "How far a Trade Route reaches", has the live counts.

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
/// Land and water meet: a City Center, a Harbor or a shore of ours.
const MEETS: u8 = 4;
/// Neither a mountain nor ice.
const OPEN: u8 = 8;

/// The cities each origin reaches, kept until the ground a route crosses is
/// another. Tiles are written on nearly every order, and hardly ever so.
#[derive(Default)]
pub(in crate::game) struct TradeReaches {
    /// `TileGrid::state_id` when `ground` was last brought up to date.
    state: u64,
    /// By tile index, the bits above.
    ground: Vec<u8>,
    /// By player and origin: the range it was worked out for, and the cities.
    kept: crate::fast_map::FastMap<(usize, Pos), (TraderRange, BTreeSet<Pos>)>,
}

impl Game {
    /// Whether a Trade Route of `pid`'s from `origin` gets as far as `dest`.
    pub(super) fn trade_route_reaches(&self, pid: usize, origin: Pos, dest: Pos) -> bool {
        let range = self.trader_range(pid);
        // No path is shorter than the line between the two.
        let longest = range.water.unwrap_or(0).max(LAND_RANGE);
        if range.posts.is_empty() && self.wdist(origin, dest) > i32::from(longest) {
            return false;
        }
        let mut reaches = self.query_memo.trade_reaches.borrow_mut();
        self.read_trade_ground(&mut reaches);
        let TradeReaches { ground, kept, .. } = &mut *reaches;
        if let Some((of, cities)) = kept.get(&(pid, origin)) {
            if *of == range {
                return cities.contains(&dest);
            }
        }
        let cities = self.cities_a_trader_reaches(ground, origin, &range);
        let reached = cities.contains(&dest);
        kept.insert((pid, origin), (range, cities));
        reached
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
        bit(is_city, CITY)
            | bit(self.rules.terrains[tile.terrain].water, WATER)
            | bit(is_city || self.embarkation_facility_at(tile.pos), MEETS)
            | bit(self.rules.is_passable(tile), OPEN)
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

    /// Every city within the range of a route from `origin`.
    fn cities_a_trader_reaches(
        &self,
        ground: &[u8],
        origin: Pos,
        range: &TraderRange,
    ) -> BTreeSet<Pos> {
        let tiles = &self.map.tiles;
        let index_of = |pos: Pos| tiles.index_of(pos).expect("a city stands on the map");
        let posts: Vec<usize> = range
            .posts
            .iter()
            .map(|id| index_of(self.cities[id].pos))
            .collect();
        let origin = index_of(origin);
        let mut walk = Walk::new(range, tiles.len());
        let mut cities = BTreeSet::new();
        walk.set_out(origin);
        while let Some((left, at, by)) = walk.furthest() {
            for &next in self.map.neighbor_indices(at).as_slice() {
                let next = next as usize;
                let found = ground[next];
                // Both ways meet at a City Center or a Harbor.
                let meets = found & MEETS != 0;
                let is_water = found & WATER != 0;
                if !meets && (is_water != (by == BY_WATER) || found & OPEN == 0) {
                    continue;
                }
                if found & CITY != 0 && next != origin {
                    cities.insert(tiles.values().as_slice()[next].pos);
                }
                if posts.contains(&next) {
                    walk.set_out(next);
                    continue;
                }
                let left = left - 1;
                walk.reach(left, next, by);
                if meets && range.water.is_some() {
                    let ashore = if by == BY_WATER { LAND_RANGE } else { u8::MAX };
                    walk.reach(left.min(ashore), next, 1 - by);
                }
            }
        }
        cities
    }
}

const BY_LAND: usize = 0;
const BY_WATER: usize = 1;

/// A search by the most tiles a Trader can still have left on reaching each
/// tile by land and by water.
struct Walk {
    water: Option<u8>,
    most: Vec<[u8; 2]>,
    /// Where to go on from, by the tiles left there.
    open: Vec<Vec<(usize, usize)>>,
    /// No tile in `open` has more left than this.
    top: usize,
}

impl Walk {
    fn new(range: &TraderRange, tiles: usize) -> Self {
        let longest = usize::from(range.water.unwrap_or(0).max(LAND_RANGE));
        Self {
            water: range.water,
            most: vec![[0; 2]; tiles],
            open: vec![Vec::new(); longest + 1],
            top: 0,
        }
    }

    /// Leave a city with a full range.
    fn set_out(&mut self, at: usize) {
        self.reach(LAND_RANGE, at, BY_LAND);
        if let Some(water) = self.water {
            self.reach(water, at, BY_WATER);
        }
    }

    fn reach(&mut self, left: u8, at: usize, by: usize) {
        if left > self.most[at][by] {
            self.most[at][by] = left;
            self.open[usize::from(left)].push((at, by));
            self.top = self.top.max(usize::from(left));
        }
    }

    /// The place with the most tiles left that was not gone on from yet.
    fn furthest(&mut self) -> Option<(u8, usize, usize)> {
        while self.top > 0 {
            match self.open[self.top].pop() {
                // Passed since with more left.
                Some((at, by)) if usize::from(self.most[at][by]) > self.top => {}
                Some((at, by)) => return Some((self.top as u8, at, by)),
                None => self.top -= 1,
            }
        }
        None
    }
}
