//! The search against a plain one that follows every Trader.

use super::*;

/// Every Trader takes every step open to it, and those that come to a tile
/// with less left than another before them stop there.
fn plain_search(
    game: &Game,
    ground: &[u8],
    origin: Pos,
    range: &TraderRange,
) -> BTreeMap<Pos, u16> {
    let tiles = &game.map.tiles;
    let index_of = |pos: Pos| tiles.index_of(pos).unwrap();
    let posts: Vec<usize> = range
        .posts
        .iter()
        .map(|id| index_of(game.cities[id].pos))
        .collect();
    let origin = index_of(origin);
    let mut cities = BTreeMap::new();
    let mut most = vec![[0u8; 2]; tiles.len()];
    let mut here: Vec<Trader> = Trader::sets_out(origin, range).collect();
    for trader in &mut here {
        trader.crosses(ground[origin]);
    }
    let mut steps = 0;
    while !here.is_empty() {
        here.sort_by_key(|trader| std::cmp::Reverse((trader.posts, trader.score)));
        let mut next = Vec::new();
        for trader in &here {
            if trader.left < most[trader.at][trader.by] {
                continue;
            }
            most[trader.at][trader.by] = trader.left + 1;
            if ground[trader.at] & CITY != 0 && trader.at != origin {
                let share = trader.score * WHOLE / (steps + 1);
                cities
                    .entry(tiles.values().as_slice()[trader.at].pos)
                    .or_insert(share.min(WHOLE) as u16);
            }
            if trader.left == 0 {
                continue;
            }
            for &at in game.map.neighbor_indices(trader.at).as_slice() {
                let at = at as usize;
                let found = ground[at];
                let same_way = (found & WATER != 0) == (trader.by == BY_WATER) && found & OPEN != 0;
                if found & (MEETS | PORTAL) == 0 && !same_way {
                    continue;
                }
                let left = trader.left - 1;
                let mut there = Trader {
                    at,
                    left,
                    ..*trader
                };
                there.crosses(found);
                if posts.contains(&at) {
                    there.posts += 1;
                    next.extend(Trader::sets_out(at, range).map(|full| Trader {
                        by: full.by,
                        left: full.left,
                        ..there
                    }));
                    continue;
                }
                next.push(there);
                if found & MEETS != 0 && range.water.is_some() {
                    let ashore = trader.by == BY_WATER;
                    next.push(Trader {
                        by: 1 - trader.by,
                        left: if ashore { left.min(LAND_RANGE) } else { left },
                        ..there
                    });
                }
            }
        }
        here = next;
        steps += 1;
    }
    cities
}

#[cfg(any())]
fn the_search_finds_what_following_every_trader_finds() {
    let mut game = Game::new_full(2, 40, 26, 742_377, 250, 0, false);
    game.units.clear();
    let spots = [(4, 4), (11, 6), (18, 4), (26, 7), (33, 5), (7, 14)];
    let more = [(15, 13), (22, 15), (30, 14), (36, 18), (10, 21), (24, 22)];
    let homes: Vec<(u32, Pos)> = spots
        .into_iter()
        .chain(more)
        .map(|(col, row)| {
            let pos = crate::hex::offset_to_axial(col, row);
            (game.place_city(0, pos, None), pos)
        })
        .collect();
    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    let mut roll = |below: u64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state % below
    };
    let (mut paid, mut out_of_reach, mut past_a_post) = (0, 0, 0);
    for board in 0..60 {
        let sea = 15 + 10 * (board % 5);
        let mut ground: Vec<u8> = (0..game.map.tiles.len())
            .map(|_| {
                let water = if roll(100) < sea { WATER } else { 0 };
                let open = if roll(100) < 85 { OPEN } else { 0 };
                let meets = if roll(100) < 4 { MEETS } else { 0 };
                let rail = if roll(100) < 30 { RAILROAD } else { 0 };
                let portal = if roll(100) < 2 { PORTAL } else { 0 };
                water | open | meets | rail | portal
            })
            .collect();
        for (_, pos) in &homes {
            let at = game.map.tiles.index_of(*pos).unwrap();
            ground[at] = ground[at] & !WATER | CITY | MEETS | OPEN;
        }
        for water in [None, Some(WATER_RANGE), Some(45)] {
            let posts: Vec<u32> = homes
                .iter()
                .filter(|_| roll(4) == 0)
                .map(|(id, _)| *id)
                .collect();
            let without = TraderRange {
                water,
                posts: Vec::new(),
            };
            let range = TraderRange { water, posts };
            for (_, origin) in &homes {
                let found = game.cities_a_trader_reaches(&ground, *origin, &range);
                let plain = plain_search(&game, &ground, *origin, &range);
                assert_eq!(found, plain, "board {board}, {water:?}, {origin:?}");
                paid += found.values().filter(|share| **share > 0).count();
                out_of_reach += homes.len() - 1 - found.len();
                let bare = game.cities_a_trader_reaches(&ground, *origin, &without);
                past_a_post += usize::from(bare != found);
            }
        }
    }
    assert!(paid > 1_000 && out_of_reach > 1_000 && past_a_post > 100);
}
