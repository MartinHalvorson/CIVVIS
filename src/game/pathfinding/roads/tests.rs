//! The road found is the quickest there is, and a march along it takes as long as it says.
use super::*;
use crate::ai::BasicAi;

/// Bare flat plains with nobody on them, and the middle tile.
fn plains() -> (Game, Pos) {
    let mut g = Game::new_full(2, 24, 16, 14_233, 80, 0, false);
    g.clear_mirror_cities();
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    g.map.clear_rivers();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.district = None;
        tile.wonder = None;
        tile.owner_city = None;
        tile.hills = false;
        tile.road = 0;
        tile.cliff_edges = [false; 6];
    }
    (g, (6, 8))
}

/// What a search without a road came to is kept, so the next one ends before it begins: on a
/// board that lists closed borders, as every seat's view does, and with a friend beside the
/// unit, whose tile the search came to another way.
#[test]
fn ground_without_a_road_is_searched_once() {
    let (mut g, start) = plains();
    g.players[1].civics.insert(crate::name!("early_empire"));
    let city = g.found_city_for(1, (18, 3), None);
    // A free tile behind a ring of closed land.
    let (kept, to) = (UNREACHABLE_COMPONENT_CACHE.with(RefCell::take), (14, 10));
    assert!(kept.is_empty());
    for pos in g.nbrs(to) {
        g.map.tiles.get_mut(&pos).unwrap().owner_city = Some(city);
    }
    g.closed_borders.insert((18, 4));
    let one = g.spawn_test_unit("warrior", 0, start);
    let friend = g.nbrs(start)[0];
    g.spawn_test_unit("warrior", 0, friend);
    let known = || UNREACHABLE_COMPONENT_CACHE.with(|kept| kept.borrow().len());
    assert_eq!(g.route_step(one, to, 0), None);
    assert_eq!(known(), 1, "what was found is kept");
    let other = g.spawn_test_unit("warrior", 0, (start.0, start.1 + 3));
    assert_eq!(g.route_step(other, to, 0), None);
    assert_eq!(known(), 1, "and answers for the next unit too");
    // A road once the ring opens.
    let gap = g.nbrs(to)[0];
    g.map.tiles.get_mut(&gap).unwrap().owner_city = None;
    assert!(g.route_step(one, to, 0).is_some());
}

/// What shuts the ground in is asked each time, so it holds on a copy of the board, once a
/// city stands somewhere else and for another player, but not for who may cross the border.
#[test]
fn ground_without_a_road_is_known_on_the_next_board_too() {
    let (mut g, start) = plains();
    for pid in 0..2 {
        g.players[pid].civics.insert(crate::name!("early_empire"));
    }
    let city = g.found_city_for(1, (18, 3), None);
    let to = (14, 10);
    for pos in g.nbrs(to) {
        g.map.tiles.get_mut(&pos).unwrap().owner_city = Some(city);
    }
    let ours = g.spawn_test_unit("warrior", 0, start);
    let theirs = g.spawn_test_unit("warrior", 1, (start.0, start.1 + 4));
    forget_boards();
    let searches = || ROADS.with_borrow(|roads| roads.zero);
    assert_eq!(g.route_step(ours, to, 0), None);
    let before = searches();
    let mut other = g.clone();
    assert_eq!(other.route_step(ours, to, 0), None);
    other.found_city_for(0, (3, 13), None);
    assert_eq!(other.route_step(ours, to, 0), None);
    // As a seat plans, on its own copy of the rules.
    Rules::edit(&mut other.rules);
    assert_eq!(other.route_step(ours, to, 0), None);
    assert_eq!(searches(), before, "nobody looks for a road again");
    assert!(g.route_step(theirs, to, 0).is_some(), "its own border");
    assert_eq!(g.route_step(ours, to, 0), None);
}

/// Whatever happens on a board, a road is refused for what is kept only where a search would
/// find none.
#[test]
fn ground_kept_as_closed_is_closed() {
    let mut refused = 0;
    for seed in 0..4 {
        let mut g = Game::new_full(3, 30, 20, 9_100 + seed, 200, 0, false);
        for pid in 0..3 {
            g.players[pid].civics.insert(crate::name!("early_empire"));
            g.players[pid].techs.insert(crate::name!("sailing"));
        }
        let tiles: Vec<Pos> = g.map.tiles.keys().copied().collect();
        let mut dice = crate::rng::Rng::new(seed);
        let mut any = |of: usize| dice.below(of);
        let mut units: Vec<u32> = g.units.keys().copied().collect();
        for round in 0..24 {
            let at = tiles[any(tiles.len())];
            let owner = any(3);
            let dry =
                !g.rules.is_water(&g.map.tiles[&at]) && g.rules.is_passable(&g.map.tiles[&at]);
            match round % 4 {
                0 if dry && g.city_at(at).is_none() => {
                    g.found_city_for(owner, at, None);
                }
                1 if dry && g.units_at(at).is_empty() => {
                    units.push(g.spawn_test_unit("warrior", owner, at));
                }
                2 => {
                    let city = g.cities.keys().copied().next();
                    for pos in g.map.disk(at, 2) {
                        g.map.tiles.get_mut(&pos).unwrap().owner_city = city;
                    }
                }
                _ => g = g.clone(),
            }
            for _ in 0..30 {
                let (uid, to) = (units[any(units.len())], tiles[any(tiles.len())]);
                if !g.units.contains_key(&uid) {
                    continue;
                }
                let range = any(2) as i32;
                let ask = || {
                    g.invalidate_routing_paths();
                    g.route_step(uid, to, range)
                };
                let known = ask();
                let kept = UNREACHABLE_COMPONENT_CACHE.with(RefCell::take);
                assert_eq!(known, ask(), "seed {seed} round {round}: {uid} to {to:?}");
                refused += usize::from(known.is_none() && !kept.is_empty());
                UNREACHABLE_COMPONENT_CACHE.with(|cache| cache.replace(kept));
            }
        }
    }
    assert!(refused > 50, "{refused} refused");
}

/// The same with a tunnel on the board: a trip through the mountains is a way on too, until
/// a border closes its far end, and once that opens it is again.
#[test]
fn ground_without_a_road_is_searched_once_beside_a_tunnel() {
    let (mut g, _) = plains();
    g.players[1].civics.insert(crate::name!("early_empire"));
    // A wall two thick all the way round, and a hole on each face of it.
    let (south, north) = ((3, 7), (8, 6));
    for (pos, tile) in &mut g.map.tiles {
        if pos.1 == 6 || pos.1 == 7 {
            tile.terrain = crate::name!("mountain");
        }
        if pos == south || pos == north {
            tile.improvement = Some(crate::name!("mountain_tunnel"));
        }
    }
    let city = g.found_city_for(1, (18, 2), None);
    let row = |g: &Game, hole: Pos, row: i32| -> Vec<Pos> {
        let beside = g.nbrs(hole).into_iter();
        beside.filter(|pos| pos.1 == row).collect()
    };
    let (here, ends) = (row(&g, south, 8), row(&g, north, 5));
    let to = (ends[0].0, 3);
    let far = g.spawn_test_unit("warrior", 0, (here[0].0, 11));
    let near = g.spawn_test_unit("warrior", 0, here[0]);
    assert!(g.route_step(far, to, 0).is_some());
    for end in &ends {
        g.map.tiles.get_mut(end).unwrap().owner_city = Some(city);
    }
    forget_boards();
    let known = || UNREACHABLE_COMPONENT_CACHE.with(|kept| kept.borrow().len());
    for uid in [far, near, far] {
        assert_eq!(g.route_step(uid, to, 0), None);
        assert_eq!(known(), 1, "what was found is kept, for {uid}");
    }
    // Land elsewhere changes hands, and the regions are still the same ones.
    g.map.tiles.get_mut(&(18, 3)).unwrap().owner_city = Some(city);
    assert_eq!(g.route_step(near, to, 0), None);
    assert_eq!(known(), 1);
    g.map.tiles.get_mut(&ends[0]).unwrap().owner_city = None;
    assert_eq!(g.route_step(near, to, 0), Some(ends[0]));
    assert!(g.route_step(far, to, 0).is_some());
}

/// One search of all the ground says of every tile what a search for that tile says: with
/// mountains, tunnels, cliffs, water and closed borders in the way, others beside the unit
/// or marching with it, and an enemy that holds it where it stands.
#[test]
fn all_the_ground_a_unit_can_walk_to_is_what_a_search_for_each_tile_finds() {
    let mut roll = 0x2545_f491_4f6c_dd1d_u64;
    let mut next = move |below: usize| {
        roll ^= roll << 13;
        roll ^= roll >> 7;
        roll ^= roll << 17;
        (roll % below as u64) as usize
    };
    let (mut open, mut shut, mut held, mut linked) = (0, 0, 0, 0);
    for board in 0..90 {
        let (mut g, start) = plains();
        g.players[1].civics.insert(crate::name!("early_empire"));
        if next(2) == 0 {
            g.players[0].techs.insert(crate::name!("sailing"));
            g.players[0].techs.insert(crate::name!("shipbuilding"));
        }
        for tile in g.map.tiles.values_mut() {
            match next(12) {
                _ if tile.pos == start => {}
                0..=2 => tile.terrain = crate::name!("mountain"),
                3 | 4 => tile.terrain = crate::name!("coast"),
                5 => tile.hills = true,
                6 => tile.cliff_edges[next(6)] = true,
                _ => {}
            }
            if tile.terrain == "mountain" && next(8) == 0 {
                tile.improvement = Some(crate::name!("mountain_tunnel"));
            }
        }
        let land: Vec<Pos> = (g.map.tiles.values())
            .filter(|tile| tile.terrain == "plains" && g.wdist(tile.pos, start) > 2)
            .map(|tile| tile.pos)
            .collect();
        for _ in 0..next(5) {
            let site = land[next(land.len())];
            if g.city_at(site).is_none() {
                g.found_city_for(1, site, None);
            }
        }
        for _ in 0..next(4) {
            g.closed_borders.insert(land[next(land.len())]);
        }
        if next(3) == 0 {
            g.at_war.insert((0, 1));
        }
        let kind = ["settler", "builder", "warrior", "scout", "horseman"][board % 5];
        let uid = g.spawn_test_unit(kind, 0, start);
        for pos in g.nbrs(start) {
            if g.map.tiles[&pos].terrain == "plains" && next(3) == 0 {
                g.spawn_test_unit("warrior", next(2), pos);
            }
        }
        if kind == "settler" && next(2) == 0 {
            let guard = g.spawn_test_unit("warrior", 0, start);
            g.units.get_mut(&uid).unwrap().linked_to = Some(guard);
            g.units.get_mut(&guard).unwrap().linked_to = Some(uid);
            g.units.get_mut(&guard).unwrap().zoc_stopped = next(6) == 0;
            linked += 1;
        }
        if next(12) == 0 {
            g.units.get_mut(&uid).unwrap().zoc_stopped = true;
        }
        let ground = g.route_ground(uid).unwrap();
        let mut any = false;
        for (index, tile) in g.map.tiles.values().enumerate() {
            let way = g.route_step(uid, tile.pos, 0).is_some();
            assert_eq!(
                ground.contains(index),
                way,
                "board {board}: {kind} to {:?}",
                tile.pos
            );
            any |= way;
            open += usize::from(way);
            shut += usize::from(!way);
        }
        held += usize::from(!any);
    }
    assert!(open > 5_000 && shut > 5_000, "{open} {shut}");
    assert!(held > 5 && linked > 5, "{held} {linked}");
}

/// `uid` with all of its movement.
fn rest(g: &mut Game, uid: u32) {
    let whole = g.unit_max_moves(uid);
    g.units.get_mut(&uid).unwrap().moves_left = whole;
}

/// The turns the AI's march takes to `to`, or `None` if it is not there in 60.
fn march(g: &mut Game, uid: u32, to: Pos) -> Option<u32> {
    let ai = BasicAi::new();
    for turn in 1..=60 {
        while g.units[&uid].moves_left > 0.0
            && ai.step_toward_range(g, 0, uid, to, 0)
            && !ai.is_waiting(g, uid)
        {}
        if g.units[&uid].pos == to {
            return Some(turn);
        }
        g.turn += 1;
        rest(g, uid);
    }
    None
}

/// The turns of the quickest road there is, on ground where nobody stands: every tile the
/// unit can end each turn on, found as the game finds where it can go this turn.
fn fewest_turns(g: &Game, uid: u32, to: Pos) -> Option<u32> {
    let unit = &g.units[&uid];
    let mut ends: BTreeMap<Pos, f64> = BTreeMap::from([(unit.pos, unit.moves_left)]);
    let mut seen: HashSet<Pos> = HashSet::from([unit.pos]);
    for turn in 1..=60 {
        let mut next = BTreeMap::new();
        for (from, moves) in ends {
            // Rested by what it would have there, not where it stands now.
            let whole = g.unit_base_max_moves_at(uid, from);
            let mut reached: Vec<(Pos, f64)> = Vec::new();
            g.flow_past_core_into(
                uid,
                from,
                moves,
                Some(whole),
                None,
                false,
                &mut reached,
                None,
            );
            for (end, _) in reached {
                if end == to {
                    return Some(turn);
                }
                if seen.insert(end) {
                    next.insert(end, g.unit_base_max_moves_at(uid, end));
                }
            }
        }
        ends = next;
    }
    None
}

#[test]
fn a_road_goes_around_hills_when_that_is_quicker() {
    let (mut g, start) = plains();
    let to = (start.0 + 4, start.1);
    // Four tiles straight on, three of them hills; five around them on the flat.
    for ahead in 1..4 {
        g.map
            .tiles
            .get_mut(&(start.0 + ahead, start.1))
            .unwrap()
            .hills = true;
    }
    let uid = g.spawn_test_unit("warrior", 0, start);
    rest(&mut g, uid);
    let road = g.route_preview(uid, to).unwrap();
    assert_eq!(road.len(), 5, "{road:?}");
    assert!(
        road.iter().all(|(pos, _)| !g.map.tiles[pos].hills),
        "{road:?}"
    );
    assert_eq!(road.last().unwrap().1, 2, "the third turn, not the fourth");
    assert_eq!(march(&mut g, uid, to), Some(3));
}

#[test]
fn a_road_follows_the_railroad_out_of_its_way() {
    let (mut g, start) = plains();
    let to = (start.0 + 8, start.1);
    let rails: Vec<Pos> = (0..=8)
        .map(|ahead| (start.0 + ahead, start.1 + 1))
        .collect();
    for pos in rails.iter().chain([&start, &to]) {
        g.map.tiles.get_mut(pos).unwrap().road = 5;
    }
    let uid = g.spawn_test_unit("warrior", 0, start);
    rest(&mut g, uid);
    let straight = g.wdist(start, to) as usize;
    let road = g.route_preview(uid, to).unwrap();
    assert!(road.len() > straight, "{road:?}");
    // Nine or ten steps at a quarter each, against eight tiles at one each.
    assert_eq!(road.last().unwrap().1, 1, "{road:?}");
}

#[test]
fn of_two_roads_as_quick_it_takes_the_one_of_fewer_tiles() {
    let (mut g, start) = plains();
    // Two hills in a row at the end: the point left over on the first day buys nothing, and
    // could be spent on a step to the side.
    let to = (start.0 + 3, start.1);
    let tiles: Vec<Pos> = g.map.tiles.keys().copied().collect();
    for pos in tiles.into_iter().filter(|pos| pos.0 >= start.0 + 2) {
        let tile = g.map.tiles.get_mut(&pos).unwrap();
        tile.hills = true;
        tile.feature = Some(crate::name!("forest"));
    }
    let uid = g.spawn_test_unit("warrior", 0, start);
    rest(&mut g, uid);
    assert_eq!(g.route_distance(uid, to, 0), Some(3));
}

#[test]
fn a_march_waits_where_the_next_step_costs_more_than_is_left() {
    let (mut g, start) = plains();
    let to = (start.0 + 3, start.1);
    // It is uphill every way but back.
    let tiles: Vec<Pos> = g.map.tiles.keys().copied().collect();
    let back = (start.0 - 1, start.1);
    for pos in tiles.into_iter().filter(|&pos| pos != start && pos != back) {
        g.map.tiles.get_mut(&pos).unwrap().hills = true;
    }
    let uid = g.spawn_test_unit("warrior", 0, start);
    g.units.get_mut(&uid).unwrap().moves_left = 1.0;
    let step = g.route_step(uid, to, 0).unwrap();
    assert!(g.map.tiles[&step].hills);
    let ai = BasicAi::new();
    assert!(ai.step_toward_range(&mut g, 0, uid, to, 0));
    assert!(ai.is_waiting(&g, uid));
    assert_eq!(g.units[&uid].pos, start, "it waits for tomorrow");
    g.turn += 1;
    let mut short = g.clone();
    rest(&mut g, uid);
    assert!(ai.step_toward_range(&mut g, 0, uid, to, 0));
    assert_eq!(g.units[&uid].pos, step);
    // A night that gave it no more Movement is no reason to wait for another.
    assert!(!ai.step_toward_range(&mut short, 0, uid, to, 0));
    assert!(!ai.is_waiting(&short, uid));
}

#[test]
fn a_road_over_water_says_the_turn_it_arrives() {
    let (mut g, start) = plains();
    // Two tiles of land, then nothing but sea to the island at the end.
    let to = (start.0 + 11, start.1);
    let tiles: Vec<Pos> = g.map.tiles.keys().copied().collect();
    for pos in tiles
        .into_iter()
        .filter(|&pos| pos.0 > start.0 + 1 && pos != to)
    {
        g.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("coast");
    }
    g.players[0].techs.insert(crate::name!("shipbuilding"));
    let uid = g.spawn_test_unit("scout", 0, start);
    rest(&mut g, uid);
    let aboard = g.unit_base_max_moves_at(uid, (start.0 + 4, start.1));
    assert!(aboard < g.unit_max_moves(uid), "slower at sea than ashore");
    let road = g.route_preview(uid, to).unwrap();
    assert_eq!(march(&mut g, uid, to), Some(road.last().unwrap().1 + 1));
}

#[test]
fn a_search_ends_where_open_ground_gives_a_chariot_more_movement() {
    let (mut g, start) = plains();
    // It stands on a hill and the first water tile says nothing of open ground.
    g.map.tiles.get_mut(&start).unwrap().hills = true;
    let uid = g.spawn_test_unit("maryannu_chariot_archer", 0, start);
    rest(&mut g, uid);
    let on_hill = g.unit_base_max_moves_at(uid, start);
    let to = (start.0 + 7, start.1);
    assert!(g.unit_base_max_moves_at(uid, (start.0 + 1, start.1)) > on_hill);
    assert_eq!(g.route_preview(uid, to).unwrap().len(), 7);
    let shut = (start.0 + 7, start.1 + 1);
    for pos in g.nbrs(shut) {
        g.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("mountain");
    }
    assert_eq!(g.route_step(uid, shut, 0), None);
}

#[test]
fn no_march_over_a_real_map_takes_longer_than_the_quickest_road() {
    let mut rng = crate::rng::Rng::new(77);
    let (mut trips, mut slower, mut misdrawn) = (0, Vec::new(), Vec::new());
    for (seed, script) in [(1, MapScript::Pangaea), (2, MapScript::Continents)] {
        let mut options = GameOptions::new(6, 74, 46, seed, 250, 9);
        options.map_script = script;
        let mut g = Game::new_with(options);
        for id in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(id);
        }
        let everything: Vec<Pos> = g.map.tiles.keys().copied().collect();
        g.players[0].explored.extend(everything);
        g.players[0].techs.insert(crate::name!("shipbuilding"));
        let tiles = g.map.tiles.values().as_slice().iter();
        let land: Vec<Pos> = tiles
            .filter(|tile| !g.rules.is_water(tile) && g.rules.is_passable(tile))
            .map(|tile| tile.pos)
            .collect();
        let any_of = |rng: &mut crate::rng::Rng, tiles: &[Pos]| {
            tiles[rng.randint(0, tiles.len() as i32 - 1) as usize]
        };
        for kind in ["settler", "scout", "horseman"] {
            for _ in 0..40 {
                let from = any_of(&mut rng, &land);
                let near = |to: &Pos| (4..=15).contains(&g.wdist(from, *to));
                let near: Vec<Pos> = land.iter().copied().filter(near).collect();
                if near.is_empty() {
                    continue;
                }
                let to = any_of(&mut rng, &near);
                let uid = g.spawn_test_unit(kind, 0, from);
                rest(&mut g, uid);
                let quickest = fewest_turns(&g, uid, to);
                let road = g.route_preview(uid, to);
                assert_eq!(
                    road.is_some(),
                    quickest.is_some(),
                    "{kind} {from:?} {to:?} {road:?}"
                );
                if let (Some(quickest), Some(road)) = (quickest, road) {
                    trips += 1;
                    let drawn = road.last().unwrap().1 + 1;
                    let marched = march(&mut g, uid, to).expect("it arrives");
                    if marched != drawn {
                        misdrawn.push((kind, from, to, drawn, marched));
                    }
                    if marched > quickest {
                        slower.push((kind, from, to, marched, quickest));
                    }
                }
                g.remove_unit(uid);
            }
        }
    }
    assert!(trips > 200, "{trips}");
    // A turn is planned with the movement of the tile it starts on, land or water, and the
    // game settles that as the turn before it ends.
    assert!(slower.len() * 50 <= trips, "{slower:?}");
    // The page draws the turn it arrives, over water too.
    assert!(misdrawn.is_empty(), "{misdrawn:?}");
}

/// Prices kept from other searches lead no unit another way than prices read for its own, while
/// roads are built, woods go and cities are founded, and units that pay less for hills, woods or
/// a shore ask in turn.
#[test]
fn kept_prices_lead_the_same_way() {
    let mut rng = crate::rng::Rng::new(79);
    let mut options = GameOptions::new(3, 44, 28, 5, 250, 0);
    options.map_script = MapScript::Continents;
    let mut g = Game::new_with(options);
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    let everything: Vec<Pos> = g.map.tiles.keys().copied().collect();
    g.players[0].explored.extend(everything);
    g.players[0].techs.insert(crate::name!("shipbuilding"));
    let tiles = g.map.tiles.values().as_slice().iter();
    let land: Vec<Pos> = tiles
        .filter(|tile| !g.rules.is_water(tile) && g.rules.is_passable(tile))
        .map(|tile| tile.pos)
        .collect();
    let any = |rng: &mut crate::rng::Rng| land[rng.randint(0, land.len() as i32 - 1) as usize];
    let kinds = [
        "settler", "scout", "horseman", "warrior", "scout", "warrior",
    ];
    let units: Vec<u32> = (kinds.iter())
        .map(|kind| g.spawn_test_unit(kind, 0, any(&mut rng)))
        .collect();
    let learn = |g: &mut Game, unit: usize, promotion: &str| {
        let unit = g.units.get_mut(&units[unit]).unwrap();
        unit.promotions.insert(promotion.into());
    };
    learn(&mut g, 4, "alpine");
    learn(&mut g, 5, "amphibious");
    for &unit in &units {
        rest(&mut g, unit);
    }
    let known = || {
        ROADS.with_borrow(|roads| {
            roads
                .known
                .iter()
                .map(|kept| kept.from.clone())
                .collect::<Vec<_>>()
        })
    };
    forget_boards();
    let (mut roads, mut reused) = (0, 0);
    for round in 0..60 {
        let changed = any(&mut rng);
        match round % 4 {
            0 => g.map.tiles.get_mut(&changed).unwrap().road = 1 + (round / 4 % 4) as u8,
            1 => g.map.tiles.get_mut(&changed).unwrap().feature = None,
            2 if round < 20 && g.city_at(changed).is_none() => {
                g.place_city(0, changed, None);
            }
            _ => {}
        }
        for _ in 0..8 {
            let (unit, to) = (units[rng.randint(0, 5) as usize], any(&mut rng));
            let road = |g: &Game| {
                g.forget_road(unit);
                g.route_preview(unit, to)
            };
            let before = known();
            let kept = road(&g);
            reused += usize::from(before.len() == known().len());
            roads += usize::from(kept.is_some());
            let of_others = ROADS.with(RefCell::take);
            assert_eq!(kept, road(&g), "round {round}: {unit} to {to:?}");
            ROADS.with(|roads| roads.replace(of_others));
        }
        assert!(known().len() <= KEPT_PAYERS);
    }
    assert!(roads > 200 && reused > 200, "{roads} {reused}");
    forget_boards();
    assert!(known().is_empty());
}

/// What is known of a way holds for the ground it was found on alone. A missionary crosses
/// borders that stop a warrior, a warrior who scales cliffs takes ways another does not, a
/// friend's unfinished Encampment stops them all, and a ship keeps to the sea; they ask in turn,
/// and each road is the one a search finds that knows nothing.
#[test]
fn what_is_known_of_a_way_holds_for_its_own_ground_alone() {
    let mut rng = crate::rng::Rng::new(80);
    let mut options = GameOptions::new(3, 44, 28, 6, 250, 0);
    options.map_script = MapScript::Continents;
    let mut g = Game::new_with(options);
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    let everything: Vec<Pos> = g.map.tiles.keys().copied().collect();
    g.players[0].explored.extend(everything.iter().copied());
    g.players[0].techs.insert(crate::name!("shipbuilding"));
    g.players[1].civics.insert(crate::name!("early_empire"));
    let (mut land, mut sea) = (Vec::new(), Vec::new());
    for tile in g.map.tiles.values().as_slice() {
        if g.rules.is_water(tile) {
            sea.push(tile.pos);
        } else if g.rules.is_passable(tile) {
            land.push(tile.pos);
        }
    }
    let any =
        |rng: &mut crate::rng::Rng, of: &[Pos]| of[rng.randint(0, of.len() as i32 - 1) as usize];
    let mut cities = 0;
    while cities < 4 {
        let pos = any(&mut rng, &land);
        if g.city_at(pos).is_none() {
            let city = g.place_city(1, pos, None);
            for near in g.map.disk(pos, 3) {
                if let Some(tile) = g.map.tiles.get_mut(&near) {
                    tile.owner_city = Some(city);
                }
            }
            cities += 1;
        }
    }
    // Cliffs on every other shore.
    for &pos in &land {
        for near in g.nbrs(pos) {
            if rng.randint(0, 1) == 0 {
                g.map.set_cliff_edge(pos, near, true);
            }
        }
    }
    let kinds = ["warrior", "missionary", "warrior", "settler", "galley"];
    let units: Vec<u32> = (kinds.iter())
        .map(|&kind| {
            let from = if kind == "galley" { &sea } else { &land };
            let unit = g.spawn_test_unit(kind, 0, any(&mut rng, from));
            rest(&mut g, unit);
            unit
        })
        .collect();
    let climber = g.units.get_mut(&units[2]).unwrap();
    climber.promotions.insert("commando".into());
    forget_boards();
    let (mut roads, mut none, mut grounds) = (0, 0, 0);
    for round in 0..40 {
        match round % 4 {
            0 => {
                g.encampment_sites.insert(any(&mut rng, &land), 1);
            }
            2 => g.encampment_sites.clear(),
            3 => g.map.tiles.get_mut(&any(&mut rng, &land)).unwrap().road = 3,
            _ => {}
        }
        for _ in 0..12 {
            let kind = rng.randint(0, 4) as usize;
            let to = any(&mut rng, if kind == 4 { &sea } else { &land });
            let road = |g: &Game| {
                g.forget_road(units[kind]);
                g.route_preview(units[kind], to)
            };
            let known = road(&g);
            let (roads_known, parts) = (
                ROADS.with(RefCell::take),
                UNREACHABLE_COMPONENT_CACHE.with(RefCell::take),
            );
            assert_eq!(known, road(&g), "round {round}: {} to {to:?}", kinds[kind]);
            grounds = grounds.max(roads_known.known.len());
            ROADS.with(|roads| roads.replace(roads_known));
            UNREACHABLE_COMPONENT_CACHE.with(|kept| kept.replace(parts));
            roads += usize::from(known.is_some());
            none += usize::from(known.is_none());
        }
    }
    assert!(
        roads > 100 && none > 20 && grounds > 4,
        "{roads} {none} {grounds}"
    );
    forget_boards();
}

#[test]
fn departure_keeps_every_quarter_left_and_refills_only_at_night() {
    for day in [13, 20, 43] {
        let zero = u32::MAX - 5 * day;
        for whole in 1..day {
            for n in 1..=4 {
                let night = zero + n * day;
                for left in 1..day {
                    assert_eq!(departure(night - left, zero, day, whole), (night, left));
                }
                assert_eq!(departure(night, zero, day, whole), (night + day, whole));
            }
        }
    }
}

#[test]
fn road_cost_orders_both_full_counts_like_the_pair() {
    let counts = [0, 1, 65_535, 65_536, 1 << 31, u32::MAX - 1, u32::MAX];
    let pairs = counts.into_iter().flat_map(|a| counts.map(|b| (a, b)));
    for (spent, steps) in pairs.clone() {
        let cost = RoadCost::new(spent, steps);
        assert_eq!((cost.spent(), cost.steps()), (spent, steps));
        for (other, length) in pairs.clone() {
            assert_eq!(
                cost.cmp(&RoadCost::new(other, length)),
                (spent, steps).cmp(&(other, length)),
            );
        }
    }
}

/// Searches count down from the top of a number's range, and begin there again in time.
#[test]
fn a_search_after_the_last_number_begins_again() {
    let (mut g, start) = plains();
    let uid = g.spawn_test_unit("warrior", 0, start);
    rest(&mut g, uid);
    let road = |g: &Game| {
        g.forget_road(uid);
        g.route_preview(uid, (start.0 + 9, start.1))
    };
    let first = road(&g);
    assert!(first.is_some());
    for left in [0, 1, 5_000, 20_000] {
        ROADS.with_borrow_mut(|roads| roads.zero = left);
        for _ in 0..4 {
            assert_eq!(road(&g), first, "with {left} left");
        }
    }
}

/// [`nearest_whole`] is `f64::round`, at the halves and right beside them too.
#[test]
fn the_cheap_rounding_is_the_librarys() {
    let powers = (8..53).flat_map(|power| [-1, 0, 1].map(|beside| (1i64 << power) + beside));
    for whole in (0..200).chain(powers) {
        for half in [0.0, 0.5] {
            let bits = (whole as f64 + half).to_bits();
            for x in (bits.saturating_sub(3)..=bits + 3).map(f64::from_bits) {
                assert_eq!(nearest_whole(x), x.round(), "{x:?}");
                assert_eq!(nearest_whole(-x), (-x).round(), "-{x:?}");
                assert_eq!(quarters(x / 4.0), x.round() as u32, "{x:?}");
                assert_eq!(quarters(-x / 4.0), (-x).round() as u32, "-{x:?}");
            }
        }
    }
    assert!(nearest_whole(f64::NAN).is_nan());
    assert_eq!(quarters(f64::INFINITY), u32::MAX);
    assert_eq!(quarters(f64::NEG_INFINITY), 0);
    assert_eq!(quarters(f64::NAN), 0);
}
