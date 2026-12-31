//! The search against a plain one that follows every Trader.

use super::*;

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
    let (mut untouched, mut other_ways) = (0, 0);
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
                let search =
                    |ground: &[u8], trips: &Trips, least: &[[u8; 2]], range: &TraderRange| {
                        game.cities_a_trader_reaches(ground, trips, least, *origin, range)
                    };
                let (found, stood) = search(&ground, &trips, &least, &range);
                let plain = plain_search(&game, &ground, &trips, *origin, &range);
                assert_eq!(found, plain, "board {board}, {water:?}, {origin:?}");
                paid += found.values().filter(|way| way.share > 0).count();
                longer += found
                    .iter()
                    .filter(|(dest, way)| way.tiles.len() as i32 > game.wdist(*origin, **dest))
                    .count();
                out_of_reach += homes.len() - 1 - found.len();
                let (bare, _) = search(&ground, &trips, &least, &without);
                past_a_post += usize::from(bare != found);
                let (round, _) = search(&ground, &Trips::new(), &least, &range);
                through += usize::from(round != found);
                // Whatever becomes of tiles it did not ask about, it finds the same.
                let mut after = ground.clone();
                for _ in 0..1 + roll(3) {
                    let (at, like) = (roll(after.len() as u64), roll(after.len() as u64));
                    if ground[at as usize] & CITY == 0 {
                        after[at as usize] = ground[like as usize] & !CITY;
                    }
                }
                let least_after = Game::least_of_use(&after, &to_a_city);
                let mut changed = TileBits::with_capacity(ground.len());
                (0..ground.len())
                    .filter(|&at| ground[at] != after[at] || least[at] != least_after[at])
                    .for_each(|at| changed.insert(at));
                let asked_by = game.a_step_from(changed, &trips);
                let (again, _) = search(&after, &trips, &least_after, &range);
                if !share_a_tile(&stood, &asked_by) {
                    assert_eq!(found, again, "board {board}, {water:?}, {origin:?}");
                    untouched += 1;
                } else {
                    other_ways += usize::from(found != again);
                }
            }
        }
    }
    assert!(paid > 1_000 && out_of_reach > 1_000 && past_a_post > 100 && longer > 1_000);
    assert!(through > 100, "{through}");
    assert!(
        untouched > 100 && other_ways > 100,
        "{untouched} {other_ways}"
    );
}

/// Roads far from every way leave a search standing, one on the way does not,
/// and a write that names no tile makes it read them all again.
#[test]
fn a_search_is_kept_until_a_tile_it_read_is_another() {
    let mut game = Game::new_full(2, 64, 30, 742_201, 250, 0, false);
    game.units.clear();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.wonder = None;
        tile.district = None;
        tile.road = 0;
    }
    let at = |x, y| crate::hex::offset_to_axial(x, y);
    game.place_city(0, at(5, 14), None);
    game.place_city(1, at(15, 14), None);
    game.place_city(1, at(45, 14), None);
    let (from, to) = (at(5, 14), at(15, 14));
    let way = |game: &Game| game.trade_route_way(0, from, to).unwrap();
    let fresh = |game: &Game| way(&game.clone());
    let first = way(&game);

    game.map.tiles.get_mut(&at(45, 10)).unwrap().road = 5;
    assert!(Arc::ptr_eq(&first.tiles, &way(&game).tiles));
    for tile in game.map.tiles.values_mut() {
        tile.resource = None;
    }
    assert!(Arc::ptr_eq(&first.tiles, &way(&game).tiles));
    assert_eq!(first, fresh(&game));

    let crossed = first.tiles[4];
    game.map.tiles.get_mut(&crossed).unwrap().terrain = crate::name!("mountain");
    let around = way(&game);
    assert!(!around.tiles.contains(&crossed));
    assert_eq!(around, fresh(&game));

    game.place_city(1, at(30, 14), None);
    assert_eq!(way(&game), fresh(&game));
}
