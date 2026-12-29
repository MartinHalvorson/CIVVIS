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

#[cfg(any())]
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

#[cfg(any())]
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
#[cfg(any())]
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
#[cfg(any())]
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

#[cfg(any())]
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

#[cfg(any())]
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

#[cfg(any())]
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
#[cfg(any())]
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

#[cfg(any())]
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

/// Where a unit may stop, and every tile it can be on with what is left there.
type Flood = (Vec<Pos>, Vec<(Pos, f64)>);

/// The plain flood is the one a board with tunnels has: without a trip in it,
/// it must answer as the ordinary one does.
#[cfg(any())]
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
#[cfg(any())]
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
