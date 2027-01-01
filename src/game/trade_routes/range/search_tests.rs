//! The search against a plain one that follows every Trader.

use super::*;

/// The tiles from `stood` back to the first step, the last one first.
fn way_back(trail: &[(u32, u32)], stood: u32) -> Vec<u32> {
    let mut steps = Vec::new();
    let (mut at, mut from) = trail[stood as usize];
    while from != NOWHERE {
        steps.push(at);
        (at, from) = trail[from as usize];
    }
    steps
}

/// Every Trader takes every step open to it, the best of all those on the road
/// first, and those that come to a tile with less left than another before them
/// stop there.
fn plain_search(
    game: &Game,
    ground: &[u8],
    trips: &Trips,
    origin: Pos,
    range: &TraderRange,
) -> BTreeMap<Pos, Way> {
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
    let mut trail: Vec<(u32, u32)> = Vec::new();
    // By what they have spent, their rank among as cheap, and their turn to ask.
    let mut waiting = BTreeMap::new();
    let mut asked = 0;
    let mut wait = |waiting: &mut BTreeMap<_, Trader>, spent: usize, trader: Trader| {
        asked += 1;
        let passed = std::cmp::Reverse(trader.cities);
        waiting.insert((spent, trader.bare, passed, trader.steps, asked), trader);
    };
    let whole = full_range(range).map(|(by, left)| left.map(|left| (by, left)));
    for (by, left) in whole.into_iter().flatten() {
        let trader = Trader::sets_out(origin, ground[origin], by, left);
        wait(&mut waiting, 0, trader);
    }
    while let Some(((spent, ..), trader)) = waiting.pop_first() {
        let (stands, by) = (trader.at as usize, usize::from(trader.by));
        if trader.left < most[stands][by] {
            continue;
        }
        most[stands][by] = trader.left + 1;
        let stood = trail.len() as u32;
        trail.push((trader.at, trader.from));
        if ground[stands] & CITY != 0 && stands != origin {
            let steps = way_back(&trail, stood);
            let pos = |&at: &u32| tiles.values().as_slice()[at as usize].pos;
            let way = Way {
                share: share_of(trader.score, steps.len() as u32, WHOLE),
                tiles: steps.iter().rev().map(pos).collect(),
            };
            cities.entry(pos(&trader.at)).or_insert(way);
        }
        if trader.left == 0 {
            continue;
        }
        let beside = game.map.neighbor_indices(stands);
        let beside = beside.as_slice().iter().map(|&at| (at as usize, 0));
        let mut open: Vec<(usize, u32)> = beside.collect();
        if by == BY_LAND {
            let through = trips.get(&stands).into_iter().flatten();
            open.extend(through.map(|&at| (at, PORTAL_USE)));
        }
        for (at, trip) in open {
            let found = ground[at];
            let same_way = (found & WATER != 0) == (by == BY_WATER) && found & OPEN != 0;
            if found & (MEETS | PORTAL) == 0 && !same_way {
                continue;
            }
            let left = trader.left - 1;
            let there = |by, left| trader.steps_onto(at, found, trip, stood, by, left);
            let spent = spent + step_cost(found);
            if posts.contains(&at) {
                for (by, left) in whole.into_iter().flatten() {
                    wait(&mut waiting, spent, there(by, left));
                }
                continue;
            }
            wait(&mut waiting, spent, there(by, left));
            if found & MEETS != 0 && range.water.is_some() {
                let ashore = by == BY_WATER;
                let left = if ashore { left.min(LAND_RANGE) } else { left };
                wait(&mut waiting, spent, there(1 - by, left));
            }
        }
    }
    cities
}

#[test]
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
    let (mut longer, mut through) = (0, 0);
    for board in 0..60 {
        let sea = 15 + 10 * (board % 5);
        let mut ground: Vec<u8> = (0..game.map.tiles.len())
            .map(|_| {
                let water = if roll(100) < sea { WATER } else { 0 };
                let open = if roll(100) < 85 { OPEN } else { 0 };
                let meets = if roll(100) < 4 { MEETS } else { 0 };
                let portal = if roll(100) < 2 { PORTAL } else { 0 };
                // Flat, hills or woods, both, and roads, some of them Railroads.
                let cost = if water != 0 { 0 } else { roll(4) as u8 };
                let rail = cost == PAVED && roll(100) < 40;
                let rail = if rail { RAILROAD } else { 0 };
                water | open | meets | rail | portal | cost << COST_SHIFT
            })
            .collect();
        for (_, pos) in &homes {
            let at = game.map.tiles.index_of(*pos).unwrap();
            ground[at] = CITY | MEETS | OPEN;
        }
        // On every other board a range or two that some tiles lie beside.
        let mut trips = Trips::new();
        for _ in 0..roll(3) * (board % 2) {
            let mut doors: Vec<usize> = (0..2 + roll(5))
                .map(|_| roll(ground.len() as u64) as usize)
                .filter(|&door| ground[door] & WATER == 0)
                .collect();
            doors.sort_unstable();
            doors.dedup();
            for &door in &doors {
                let others = doors.iter().copied().filter(|&other| other != door);
                trips.entry(door).or_default().extend(others);
            }
        }
        let to_a_city = game.steps_to_a_city(&ground, &trips);
        let least = Game::least_of_use(&ground, &to_a_city);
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
                let found = game.cities_a_trader_reaches(&ground, &trips, &least, *origin, &range);
                let plain = plain_search(&game, &ground, &trips, *origin, &range);
                assert_eq!(found, plain, "board {board}, {water:?}, {origin:?}");
                paid += found.values().filter(|way| way.share > 0).count();
                longer += found
                    .iter()
                    .filter(|(dest, way)| way.tiles.len() as i32 > game.wdist(*origin, **dest))
                    .count();
                out_of_reach += homes.len() - 1 - found.len();
                let bare = game.cities_a_trader_reaches(&ground, &trips, &least, *origin, &without);
                past_a_post += usize::from(bare != found);
                let round = Trips::new();
                let round = game.cities_a_trader_reaches(&ground, &round, &least, *origin, &range);
                through += usize::from(round != found);
            }
        }
    }
    assert!(paid > 1_000 && out_of_reach > 1_000 && past_a_post > 100 && longer > 1_000);
    assert!(through > 100, "{through}");
}

/// A trip begins and ends on land, so the tunnels are other ones once a tile
/// beside them goes under water or comes out of it.
#[test]
fn trips_follow_the_shore_beside_a_tunnel() {
    let mut game = Game::new_full(2, 24, 16, 742_203, 250, 0, false);
    let holes: [Pos; 2] = [(3, 4), (8, 5)];
    for (pos, tile) in &mut game.map.tiles {
        let wall = pos.1 == 4 || pos.1 == 5;
        tile.terrain = Name::new(if wall { "mountain" } else { "plains" });
        tile.improvement = holes
            .contains(&pos)
            .then_some(crate::name!("mountain_tunnel"));
        (tile.feature, tile.district, tile.wonder) = (None, None, None);
    }
    let end = game.nbrs(holes[1]).into_iter().find(|pos| pos.1 == 6);
    let end = end.expect("a tile below the wall");
    let mut reaches = TradeReaches::default();
    game.read_trade_ground(&mut reaches);
    for one_write in [true, false] {
        for terrain in ["coast", "plains"] {
            let before = reaches.trips.clone();
            if one_write {
                game.map.tiles.get_mut(&end).unwrap().terrain = Name::new(terrain);
            } else {
                for (pos, tile) in &mut game.map.tiles {
                    if pos == end {
                        tile.terrain = Name::new(terrain);
                    }
                }
            }
            game.read_trade_ground(&mut reaches);
            let tunnels = game.tunnels().unwrap();
            assert_eq!(reaches.trips, game.trader_trips(&tunnels));
            assert_ne!(reaches.trips, before, "{terrain}, one write: {one_write}");
        }
    }
}

#[test]
fn several_writes_invalidate_a_copy_once_and_only_for_what_changed() {
    let mut game = Game::new_full(2, 24, 16, 742_204, 250, 0, false);
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.district = None;
        tile.wonder = None;
        tile.hills = false;
        tile.road = 0;
    }
    let at = |col| crate::hex::offset_to_axial(col, 8);
    game.place_city(0, at(4), None);
    game.place_city(1, at(16), None);
    let range = TraderRange {
        water: None,
        posts: Vec::new(),
    };
    let first = game.trade_ways(0, at(4), range.clone());
    let earlier = game.query_memo.trade_reaches.borrow().clone();
    assert!(first.contains_key(&at(16)));
    assert_eq!(earlier.searches_kept(), 1);

    // A tile write need not change the ground a Trader sees.
    let mut copy = earlier.clone();
    game.map.tiles.get_mut(&at(6)).unwrap().resource = None;
    game.read_trade_ground(&mut copy);
    assert!(Arc::ptr_eq(&copy.kept.0, &earlier.kept.0));
    assert_eq!(copy.least, earlier.least);

    // Equal changes on two tiles must not cancel. Roads change the price,
    // not the distance to the nearest city.
    for x in [6, 8] {
        game.map.tiles.get_mut(&at(x)).unwrap().road = RAILROAD_LEVEL;
    }
    game.read_trade_ground(&mut copy);
    assert_eq!(copy.to_a_city, earlier.to_a_city);
    assert!(!copy.to_a_city.is_empty());
    assert!(copy.least.is_empty());
    assert_eq!(copy.searches_kept(), 0);
    assert_eq!(earlier.searches_kept(), 1);
    let now = game.trade_ways(0, at(4), range.clone());
    assert!(now[&at(16)].share > first[&at(16)].share);

    // A full read must drop both bounds, leaving the previous copy intact.
    let before = game.query_memo.trade_reaches.borrow().clone();
    let mut reread = before.clone();
    for tile in game.map.tiles.values_mut() {
        tile.road = 0;
    }
    game.read_trade_ground(&mut reread);
    assert_eq!(reread.ground, earlier.ground);
    assert!(reread.to_a_city.is_empty());
    assert!(reread.least.is_empty());
    assert_eq!(reread.searches_kept(), 0);
    assert_eq!(before.searches_kept(), 1);
    assert_eq!(game.trade_ways(0, at(4), range), first);
}
