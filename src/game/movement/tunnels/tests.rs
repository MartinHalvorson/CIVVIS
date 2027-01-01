//! Trips through the mountains, one test per rule.

use super::*;
use std::collections::HashSet;

/// Two seats at war on bare plains, with a wall of mountains two thick across
/// the map from `(x, 4)` to `(x, 5)`, and a tunnel at each of `holes`.
fn walled(holes: &[Pos]) -> Game {
    let mut g = Game::new_full(2, 20, 14, 7_301, 40, 0, false);
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    for player in g.players.iter_mut() {
        player.civ = "Rome".to_string();
        player.government = None;
        player.policies.clear();
        player.techs.clear();
        player.civics.clear();
    }
    g.map.clear_rivers();
    for (pos, tile) in &mut g.map.tiles {
        let wall = pos.1 == 4 || pos.1 == 5;
        tile.terrain = Name::new(if wall { "mountain" } else { "plains" });
        tile.improvement = holes
            .contains(&pos)
            .then_some(crate::name!("mountain_tunnel"));
        (tile.feature, tile.resource, tile.district) = (None, None, None);
        (tile.wonder, tile.owner_city) = (None, None);
        (tile.hills, tile.road) = (false, 0);
    }
    g
}

/// A tile beside `hole` on row `row`, and not beside the wall's other holes.
fn beside(g: &Game, hole: Pos, row: i32) -> Pos {
    let tile = |pos: &Pos| pos.1 == row;
    g.nbrs(hole).into_iter().find(tile).expect("a tile there")
}

/// A hole on each face of the wall, five tiles apart.
const NORTH: Pos = (3, 4);
const SOUTH: Pos = (8, 5);

fn at_the_north_hole(kind: &str) -> (Game, u32, Pos, Pos) {
    let mut g = walled(&[NORTH, SOUTH]);
    let (here, there) = (beside(&g, NORTH, 3), beside(&g, SOUTH, 6));
    let unit = g.spawn_unit(kind, 0, here);
    g.begin_turn(0);
    (g, unit, here, there)
}

#[test]
fn every_point_on_a_road_keeps_its_bound_via_the_mountains() {
    let g = walled(&[NORTH, SOUTH]);
    let tunnels = g.tunnels().unwrap();
    let tiles = g.map.tiles.len();
    for range in [0, 1, 4, 255, i32::MAX] {
        let off_board = tunnels.fewest_steps_to(None, range);
        for to in 0..tiles {
            assert_eq!(off_board(to, i32::MAX), 1);
            assert_eq!(off_board(to, 0), 0);
            let bound = tunnels.fewest_steps_to(Some(to), range);
            for from in 0..tiles {
                let before = i32::from(tunnels.to_door[from]);
                let after = i32::from(tunnels.to_door[to]) - range;
                let by_tunnel = before + 1 + after.max(0);
                for across in [0, 1, after.max(0) + 1, by_tunnel, 9, i32::MAX] {
                    assert_eq!(bound(from, across), across.min(by_tunnel));
                }
            }
        }
    }
}

#[test]
fn a_trip_is_one_step_to_the_other_side_of_the_range() {
    let (mut g, horse, here, there) = at_the_north_hole("horseman");
    assert_eq!(g.units[&horse].moves_left, 4.0);
    assert!(g.wdist(here, there) > 4);
    let reach = g.reachable(horse);
    assert!(reach.contains(&there));
    let peaks = |pos: &Pos| pos.1 == 4 || pos.1 == 5;
    assert!(!reach.iter().any(peaks), "nobody stands on a mountain");
    assert!(!g.can_move(horse, NORTH));
    assert_eq!(g.path_to(horse, there), Some(vec![there]));
    assert_eq!(g.route_step(horse, there, 0), Some(there));
    assert_eq!(g.route_distance(horse, there, 0), Some(1));
    let goals = HashSet::from([there]);
    assert_eq!(g.route_step_to_any(horse, &goals), Some(there));
    assert!(g.reach_steps(horse).contains(&(here, there)));
    // 2 to go in, for want of a road, and 1 onto the plains.
    g.apply(
        0,
        &Action::Move {
            unit: horse,
            to: there,
        },
    )
    .unwrap();
    assert_eq!(g.units[&horse].pos, there);
    assert_eq!(g.units[&horse].moves_left, 1.0);
}

#[test]
fn without_a_tunnel_the_range_is_closed() {
    let g = {
        let mut g = walled(&[]);
        let here = beside(&g, NORTH, 3);
        g.spawn_unit("horseman", 0, here);
        g.begin_turn(0);
        g
    };
    assert!(g.tunnels().is_none());
    let horse = *g.units.keys().next().unwrap();
    let there = beside(&g, SOUTH, 6);
    let goals = HashSet::from([there]);
    assert!(!g.can_move(horse, there));
    // The map is a cylinder, and the wall goes all the way round.
    assert_eq!(g.route_step(horse, there, 0), None);
    assert_eq!(g.route_step_to_any(horse, &goals), None);
    assert!(g.reachable(horse).iter().all(|pos| pos.1 < 4));
}

/// 7 of 81 live trips went in and came out by the same tunnel.
#[test]
fn one_tunnel_is_enough_where_the_range_is_one_mountain_thick() {
    let mut g = walled(&[NORTH]);
    for (pos, tile) in &mut g.map.tiles {
        if pos.1 == 5 {
            tile.terrain = crate::name!("plains");
        }
    }
    let (here, there) = (beside(&g, NORTH, 3), beside(&g, NORTH, 5));
    let warrior = g.spawn_unit("warrior", 0, here);
    g.begin_turn(0);
    // It has 2 Movement and the trip costs 3, but a unit that has not moved
    // can always take one step.
    assert_eq!(g.units[&warrior].moves_left, 2.0);
    assert!(g.reachable(warrior).contains(&there));
    g.units.get_mut(&warrior).unwrap().moves_left = 1.5;
    assert!(!g.reachable(warrior).contains(&there));
    assert!(!g.can_move(warrior, there));
}

/// Of 63 live turns with a trip, 58 cost exactly this.
#[test]
fn a_trip_costs_the_road_in_and_nothing_onto_a_road() {
    let (mut g, horse, here, there) = at_the_north_hole("horseman");
    let mut price = |into: u8, out: u8, hills: bool| {
        g.map.tiles.get_mut(&here).unwrap().road = into;
        let tile = g.map.tiles.get_mut(&there).unwrap();
        (tile.road, tile.hills) = (out, hills);
        let price = g.unit_step_cost(horse, here, there);
        let left = g.flow(horse, here, 4.0);
        let (_, left) = left.iter().find(|(pos, _)| *pos == there).unwrap();
        assert_eq!(4.0 - left, price, "a flood pays what a step does");
        price
    };
    assert_eq!(price(0, 0, false), 3.0);
    assert_eq!(price(0, 0, true), 4.0);
    assert_eq!(price(0, 4, true), 2.0);
    assert_eq!(price(4, 0, true), 2.5);
    assert_eq!(price(4, 4, true), 0.5);
    assert_eq!(price(5, 1, false), 0.25);
    assert_eq!(price(1, 5, false), 1.0);
}

#[test]
fn only_mountains_that_touch_join_two_tunnels() {
    let (mut g, horse, _, there) = at_the_north_hole("horseman");
    assert!(g.can_move(horse, there));
    // A gap on either side of the southern hole cuts its mountains off.
    for x in [5, 11] {
        for y in [4, 5] {
            g.map.tiles.get_mut(&(x, y)).unwrap().terrain = crate::name!("plains");
        }
    }
    assert_eq!(g.tunnels().unwrap().ranges.len(), 1, "kept from before");
    let g = {
        // Mountains do not come and go in a game: a new board reads them anew.
        let mut other = walled(&[NORTH, SOUTH]);
        for x in [5, 11] {
            for y in [4, 5] {
                other.map.tiles.get_mut(&(x, y)).unwrap().terrain = crate::name!("plains");
            }
        }
        other
    };
    KEPT.with(|kept| kept.borrow_mut().clear());
    assert_eq!(g.tunnels().unwrap().ranges.len(), 2);
}

/// A seat looks at the same mountains on a new board each time it plans.
#[test]
fn a_new_board_keeps_the_tunnels_until_its_mountains_change() {
    let mut g = walled(&[NORTH, SOUTH]);
    let holes = [NORTH, SOUTH].map(|hole| g.map.tiles.index_of(hole).unwrap() as u32);
    let write_all = |g: &mut Game, change: &dyn Fn(Pos, &mut Tile)| {
        for (pos, tile) in &mut g.map.tiles {
            change(pos, tile);
        }
    };
    let terrain = |g: &mut Game, at: Pos, name: &str| {
        write_all(g, &|pos, tile| {
            if pos == at {
                tile.terrain = Name::new(name);
            }
        });
    };
    let first = g.tunnels().unwrap();
    // Not one of them moves a mountain or a tunnel.
    write_all(&mut g, &|pos, tile| tile.hills = pos.1 == 7);
    write_all(&mut g, &|pos, tile| tile.road = u8::from(pos.1 == 3));
    terrain(&mut g, (6, 9), "coast");
    terrain(&mut g, (6, 11), "mountain");
    assert!(Arc::ptr_eq(&first, &g.tunnels().unwrap()));
    // A mountain at the foot of the range, the end of one, and no change.
    for (at, name, same) in [
        ((6, 6), "mountain", false),
        ((6, 6), "plains", false),
        ((6, 5), "plains", false),
        ((6, 5), "plains", true),
    ] {
        let before = g.tunnels().unwrap();
        terrain(&mut g, at, name);
        let now = g.tunnels().unwrap();
        assert!(
            *now == Tunnels::measured(&g, holes.to_vec()),
            "{at:?} {name}"
        );
        assert_eq!(*now == *before, same, "{at:?} {name}");
    }
    // One tunnel fewer, and none.
    write_all(&mut g, &|pos, tile| {
        if pos == SOUTH {
            tile.improvement = None;
        }
    });
    assert!(*g.tunnels().unwrap() == Tunnels::measured(&g, vec![holes[0]]));
    write_all(&mut g, &|_, tile| tile.improvement = None);
    assert!(g.tunnels().is_none());
}

#[test]
fn a_tunnel_built_later_opens_the_way() {
    let mut g = walled(&[]);
    let (here, there) = (beside(&g, NORTH, 3), beside(&g, SOUTH, 6));
    let horse = g.spawn_unit("horseman", 0, here);
    g.begin_turn(0);
    assert!(!g.reachable(horse).contains(&there));
    for (hole, open) in [(NORTH, false), (SOUTH, true)] {
        let tile = g.map.tiles.get_mut(&hole).unwrap();
        tile.improvement = Some(crate::name!("qhapaq_nan"));
        assert_eq!(g.reachable(horse).contains(&there), open);
        assert_eq!(g.route_step(horse, there, 0).is_some(), open);
    }
}

#[test]
fn a_trip_ends_where_a_step_could() {
    let (mut g, warrior, here, there) = at_the_north_hole("warrior");
    // One of ours holds the tile: crossed, not stopped on.
    let friend = g.spawn_unit("warrior", 0, there);
    assert!(!g.can_move(warrior, there));
    assert!(g.can_pass(warrior, here, there));
    g.remove_unit(friend);
    // An enemy's holds it.
    let foe = g.spawn_unit("warrior", 1, there);
    g.at_war.insert(pair(0, 1));
    assert!(!g.can_pass(warrior, here, there));
    // An enemy beside it stops the unit there. `past` is a tile beyond that no
    // other way out of the mountains touches, and the enemy stands on another.
    g.relocate(foe, (0, 0));
    let below = |pos: &Pos| pos.1 == 7;
    let out = g
        .nbrs(SOUTH)
        .into_iter()
        .find(|&pos| pos.1 == 6 && pos != there);
    let out = out.expect("two tiles below a mountain");
    let tiles = g.nbrs(there).into_iter().filter(below).collect::<Vec<_>>();
    let lone = |pos: &&Pos| g.wdist(**pos, out) > 1;
    let past = *tiles.iter().find(lone).expect("a tile of its own");
    let reaches = |g: &Game, pos: Pos| {
        let left = g.flow(warrior, here, 4.0);
        left.iter().any(|(tile, _)| *tile == pos)
    };
    assert!(reaches(&g, there) && reaches(&g, past));
    g.relocate(foe, *tiles.iter().find(|pos| **pos != past).unwrap());
    assert!(reaches(&g, there) && !reaches(&g, past));
}

/// The host asks who owns the tile a unit comes out on, not whose mountain it was.
#[test]
fn closed_borders_do_not_close_a_tunnel() {
    let (mut g, warrior, _, there) = at_the_north_hole("warrior");
    let theirs = g.place_city(1, (12, 9), None);
    g.players[1].civics.insert(crate::name!("early_empire"));
    let claim = |g: &mut Game, pos: Pos| {
        g.map.tiles.get_mut(&pos).unwrap().owner_city = Some(theirs);
        g.board_written();
    };
    claim(&mut g, NORTH);
    claim(&mut g, SOUTH);
    assert!(g.can_move(warrior, there));
    claim(&mut g, there);
    assert!(!g.can_move(warrior, there));
}

#[test]
fn ships_and_embarked_units_do_not_go_through() {
    let (mut g, horse, here, there) = at_the_north_hole("horseman");
    g.players[0].techs.insert(crate::name!("shipbuilding"));
    g.players[0].techs.insert(crate::name!("cartography"));
    g.map.tiles.get_mut(&there).unwrap().terrain = crate::name!("coast");
    assert!(!g.can_move(horse, there), "nobody comes out on the water");
    let galley = g.spawn_unit("galley", 0, here);
    let tile = g.map.tiles.get_mut(&there).unwrap();
    tile.terrain = crate::name!("plains");
    assert!(g.can_move(horse, there));
    assert!(!g.can_move(galley, there));
}

#[test]
fn searches_share_exits_but_a_new_shore_has_its_own() {
    let (mut g, horse, here, there) = at_the_north_hole("horseman");
    let ship = g.spawn_unit("galley", 0, here);
    let from = g.map.tiles.index_of(here).unwrap();
    let to = g.map.tiles.index_of(there).unwrap();
    let check = |g: &Game, dry| {
        let tunnels = g.tunnels().unwrap();
        let expected = g.ways_from(&tunnels, from);
        assert_eq!(expected.contains(&to), dry);
        let ask = |unit| g.ways_through(&tunnels, &g.units[&unit], from);
        let kept = || KEPT.with_borrow(|boards| boards[0].exits.as_ref()?.from.get(&from).cloned());
        assert!(ask(ship).is_empty());
        assert!(kept().is_none());
        assert_eq!(ask(horse), expected);
        let first = kept().unwrap();
        assert_eq!(&*first, expected.as_slice());
        let road = g.tunnel_exits(&tunnels, &g.units[&horse], from).unwrap();
        assert!(Rc::ptr_eq(&first, &road));
        let _search = g.movement_query_memo();
        assert_eq!(ask(horse), expected);
        assert!(ask(ship).is_empty());
    };
    check(&g, true);
    let dry = g.clone();
    g.map.tiles.get_mut(&there).unwrap().terrain = crate::name!("coast");
    check(&g, false);
    // A search on a second board may have brought its tunnels to the front.
    let wet = g.tunnels().unwrap();
    dry.tunnels().unwrap();
    assert!(!g.ways_through(&wet, &g.units[&horse], from).contains(&to));
    g.map.tiles.get_mut(&there).unwrap().terrain = crate::name!("plains");
    check(&g, true);
}

#[test]
fn separate_ranges_share_room_and_still_give_all_exits_when_full() {
    let mut g = walled(&[]);
    for (pos, tile) in &mut g.map.tiles {
        let wall = matches!(pos.1, 2 | 6 | 10);
        tile.terrain = Name::new(if wall { "mountain" } else { "plains" });
        tile.improvement = wall.then_some(crate::name!("mountain_tunnel"));
    }
    let unit = g.spawn_unit("warrior", 0, (3, 3));
    let tunnels = g.tunnels().unwrap();
    assert!(tunnels.beside.len() > 64);
    let mut total = 0;
    for &index in tunnels.beside.keys() {
        let from = index as usize;
        let expected = g.ways_from(&tunnels, from);
        total += expected.len();
        for _ in 0..2 {
            assert_eq!(g.ways_through(&tunnels, &g.units[&unit], from), expected);
        }
    }
    assert!(total > KEPT_DESTINATIONS);
    KEPT.with_borrow(|boards| {
        let exits = boards[0].exits.as_ref().unwrap();
        assert!(!exits.from.is_empty() && exits.from.len() <= KEPT_DOORS);
        assert!(exits.from.len() < tunnels.beside.len());
        assert_eq!(
            exits.room + exits.from.values().map(|ways| ways.len()).sum::<usize>(),
            KEPT_DESTINATIONS
        );
    });
}

#[test]
fn all_the_entrances_of_a_range_give_the_same_order_without_repeats() {
    let mut g = walled(&[NORTH, (4, 4), SOUTH, (9, 5)]);
    let here = beside(&g, NORTH, 3);
    let unit = g.spawn_unit("warrior", 0, here);
    let tunnels = g.tunnels().unwrap();
    let _query = g.query_memo();
    assert!(tunnels.beside.values().any(|holes| holes.len() > 1));
    for &index in tunnels.beside.keys() {
        let from = index as usize;
        let tiles = g.map.tiles.values().as_slice();
        let expected: Vec<_> = tunnels
            .beside
            .keys()
            .map(|&i| i as usize)
            .filter(|&i| g.wdist(tiles[i].pos, tiles[from].pos) > 1)
            .collect();
        for _ in 0..2 {
            assert_eq!(g.ways_through(&tunnels, &g.units[&unit], from), expected);
        }
    }
}

/// Where a unit may stop, and every tile it can be on with what is left there.
type Flood = (Vec<Pos>, Vec<(Pos, f64)>);

/// The plain flood is the one a board with tunnels has: without a trip in it,
/// it must answer as the ordinary one does.
#[test]
fn a_tunnel_nobody_is_near_changes_no_flood() {
    for seed in 0..6 {
        let mut g = Game::new_full(3, 30, 18, 7_400 + seed, 40, 2, false);
        let uids: Vec<u32> = g.units.keys().copied().collect();
        let floods = |g: &Game| -> Vec<Flood> {
            let one = |&uid: &u32| {
                let unit = &g.units[&uid];
                let mut flow = g.flow_past(uid, unit.pos, 5.0, false);
                flow.sort_by_key(|(pos, _)| *pos);
                (g.reachable(uid), flow)
            };
            uids.iter().map(one).collect()
        };
        assert!(g.tunnels().is_none());
        let before = floods(&g);
        let far = |pos: &Pos| uids.iter().all(|uid| g.wdist(g.units[uid].pos, *pos) > 7);
        let Some(hole) = g.map.tiles.keys().copied().find(far) else {
            continue;
        };
        let tile = g.map.tiles.get_mut(&hole).unwrap();
        (tile.terrain, tile.feature) = (crate::name!("mountain"), None);
        tile.improvement = Some(crate::name!("mountain_tunnel"));
        assert!(g.tunnels().is_some());
        assert_eq!(floods(&g), before, "seed {seed}");
    }
}

/// Nor does it change a road: the search looks as far ahead as without one.
#[test]
fn a_tunnel_nobody_is_near_changes_no_road() {
    let mut roads_seen = 0;
    for seed in 0..6 {
        let mut g = Game::new_full(3, 40, 24, 7_500 + seed, 40, 2, false);
        let uids: Vec<u32> = g.units.keys().copied().collect();
        let roads = |g: &Game| -> Vec<Vec<(Pos, u32)>> {
            let mut roads = Vec::new();
            for &uid in &uids {
                let here = g.units[&uid].pos;
                for to in g.map.disk(here, 3) {
                    roads.extend(g.route_preview(uid, to));
                }
            }
            roads
        };
        assert!(g.tunnels().is_none());
        let before = roads(&g);
        let far = |pos: &Pos| uids.iter().all(|uid| g.wdist(g.units[uid].pos, *pos) > 9);
        let Some(hole) = g.map.tiles.keys().copied().find(far) else {
            continue;
        };
        let tile = g.map.tiles.get_mut(&hole).unwrap();
        (tile.terrain, tile.feature) = (crate::name!("mountain"), None);
        tile.improvement = Some(crate::name!("mountain_tunnel"));
        assert!(g.tunnels().is_some());
        assert_eq!(roads(&g), before, "seed {seed}");
        roads_seen += before.len();
    }
    assert!(roads_seen > 200, "{roads_seen}");
}
