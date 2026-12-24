//! How far a Trade Route reaches.
//!
//! A Trader has a number of tiles to walk and not a distance to span:
//! `TRADE_ROUTE_BASE_RANGE` 15 from a city's land and twice that from its
//! shore, once Traders can embark. It changes between land and water only at a
//! City Center or a Harbor, and it lands with 15 tiles at the most. A Trading
//! Post in one of the route owner's own cities on the way fills it up again:
//! `TRADE_ROUTE_LAND_RANGE_REFUEL` 15, `TRADE_ROUTE_WATER_RANGE_REFUEL` 30.
//! `docs/FIDELITY.md`, "How far a Trade Route reaches", has the live counts.

use std::collections::BinaryHeap;
use std::sync::Arc;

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
    /// The player's own cities that hold a Trading Post of the player's.
    posts: Vec<u32>,
}

/// What one origin reaches, and the range it was worked out for.
type KeptReach = (TraderRange, Arc<BTreeSet<Pos>>);

/// The cities each origin reaches, and the tile grid's epoch they were found
/// at. A tile written anywhere drops them all.
#[derive(Default)]
pub(in crate::game) struct TradeReaches {
    epoch: u64,
    kept: crate::fast_map::FastMap<(usize, Pos), KeptReach>,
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
        let epoch = self.map.tiles.epoch();
        {
            let reaches = self.query_memo.trade_reaches.borrow();
            if reaches.epoch == epoch {
                if let Some((of, cities)) = reaches.kept.get(&(pid, origin)) {
                    if *of == range {
                        return cities.contains(&dest);
                    }
                }
            }
        }
        let cities = Arc::new(self.cities_a_trader_reaches(origin, &range));
        let reached = cities.contains(&dest);
        let mut reaches = self.query_memo.trade_reaches.borrow_mut();
        if reaches.epoch != epoch {
            reaches.kept.clear();
            reaches.epoch = epoch;
        }
        reaches.kept.insert((pid, origin), (range, cities));
        reached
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
                    if self.cities.get(&id).is_some_and(|city| city.owner == pid) {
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

    /// Every city within the range of a route from `origin`, by the most tiles
    /// a Trader can still have left on reaching each tile by land and by water.
    fn cities_a_trader_reaches(&self, origin: Pos, range: &TraderRange) -> BTreeSet<Pos> {
        const LAND: usize = 0;
        const WATER: usize = 1;
        let posts: BTreeSet<Pos> = range.posts.iter().map(|id| self.cities[id].pos).collect();
        let mut left: crate::fast_map::FastMap<(Pos, usize), u8> = Default::default();
        let mut open: BinaryHeap<(u8, Pos, usize)> = BinaryHeap::new();
        let mut cities = BTreeSet::new();
        let mut reach = |tiles: u8, pos: Pos, by: usize, open: &mut BinaryHeap<_>| {
            let most = left.entry((pos, by)).or_insert(0);
            if tiles > *most {
                *most = tiles;
                open.push((tiles, pos, by));
            }
            *most
        };
        reach(LAND_RANGE, origin, LAND, &mut open);
        if let Some(water) = range.water {
            reach(water, origin, WATER, &mut open);
        }
        while let Some((tiles, pos, by)) = open.pop() {
            if reach(tiles, pos, by, &mut open) > tiles {
                continue;
            }
            for next in self.nbrs(pos) {
                let Some(tile) = self.map.get(next) else {
                    continue;
                };
                let is_city = self.city_at(next).is_some();
                let is_water = self.rules.terrains[tile.terrain].water;
                // Both ways meet at a City Center or a Harbor.
                let changes = is_city || self.embarkation_facility_at(next);
                if !changes && (is_water != (by == WATER) || !self.rules.is_passable(tile)) {
                    continue;
                }
                let tiles = tiles - 1;
                if is_city {
                    cities.insert(next);
                }
                if posts.contains(&next) {
                    reach(LAND_RANGE, next, LAND, &mut open);
                    if let Some(water) = range.water {
                        reach(water, next, WATER, &mut open);
                    }
                    continue;
                }
                reach(tiles, next, by, &mut open);
                if changes && range.water.is_some() {
                    let other = if by == WATER {
                        tiles.min(LAND_RANGE)
                    } else {
                        tiles
                    };
                    reach(other, next, 1 - by, &mut open);
                }
            }
        }
        cities.remove(&origin);
        cities
    }
}
