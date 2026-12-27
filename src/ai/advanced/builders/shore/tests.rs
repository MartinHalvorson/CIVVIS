//! The only beach is west of the Builder. Its fishing job is east.

use super::*;
use std::sync::Arc;

const START: Pos = (9, 8);
const JOB: Pos = (11, 10);
const BEACH: Pos = (7, 8);
const WEST: Pos = (8, 8);

fn coast() -> (Game, AdvancedAi, u32) {
    let mut g = Game::new_full(2, 30, 20, 312_402, 200, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = match tile.pos {
            (6..=13, 8) | (18, 11) => crate::name!("grassland"),
            (6..=13, 9..=10) => crate::name!("coast"),
            _ => crate::name!("mountain"),
        };
        tile.feature = None;
        tile.wonder = None;
        tile.resource = None;
        tile.hills = false;
        tile.cliff_edges = [false; 6];
        tile.river_edges = [false; 6];
    }
    for x in 6..=13 {
        let p = (x, 8);
        for q in g.nbrs(p) {
            if q.1 == 9 && (6..=13).contains(&q.0) && (p, q) != (BEACH, (7, 9)) {
                assert!(g.map.set_cliff_edge(p, q, true));
            }
        }
    }
    g.players[0]
        .techs
        .extend([crate::name!("sailing"), crate::name!("shipbuilding")]);
    let cid = g.found_city_for(0, (18, 11), None);
    let crab = g.map.tiles.get_mut(&JOB).unwrap();
    crab.resource = Some(crate::name!("crabs"));
    crab.owner_city = Some(cid);
    g.cities.get_mut(&cid).unwrap().owned_tiles.push(JOB);
    assert!(g
        .valid_builder_improvements(0, JOB)
        .contains(&crate::name!("fishing_boats")));
    g.host_observed = Arc::new(g.wdisk(START, 9).into_iter().collect());
    let worker = g.spawn_test_unit("builder", 0, START);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.live_settler_capture_lessons = true;
    ai.builders_work_through_raiders = false;
    ai.base.unit_motion.entry(worker).or_default().tiles = VecDeque::from([START, (10, 8), START]);
    assert!(ai.builder_reach_safety_on());
    (g, ai, worker)
}

#[cfg(any())]
fn builder_walks_away_from_the_job_to_embark_and_reaches_it() {
    let (mut g, mut ai, uid) = coast();
    let first = g.route_step(uid, JOB, 0).unwrap();
    assert_eq!(first, WEST, "the road goes round by the beach");
    assert_eq!(detour(&ai, &g, 0, uid, first, JOB), Some(WEST));
    let mut path = vec![START];
    for _ in 0..12 {
        let from = g.units[&uid].pos;
        g.units.get_mut(&uid).unwrap().moves_left = g.unit_max_moves(uid);
        assert!(ai.builder_step_toward_job(&mut g, 0, uid, JOB), "{path:?}");
        let to = g.units[&uid].pos;
        assert!(!g.map.has_cliff_edge(from, to));
        assert!(!path.contains(&to), "{path:?} to {to:?}");
        assert_eq!(ai.builder_targets.get(&uid), Some(&JOB));
        path.push(to);
        if to == JOB {
            break;
        }
        g.turn += 1;
    }
    assert_eq!(&path[..4], &[START, WEST, BEACH, (7, 9)]);
    assert_eq!(path.last(), Some(&JOB));
    g.units.get_mut(&uid).unwrap().moves_left = g.unit_max_moves(uid);
    let order = g.improve_order(uid, crate::name!("fishing_boats"), JOB);
    g.apply(0, &order)
        .expect("the Builder can actually work here");
    assert_eq!(
        g.map.tiles[&JOB].improvement,
        Some(crate::name!("fishing_boats"))
    );
}

#[cfg(any())]
fn no_change_for_an_ordinary_trip_or_for_a_stationary_builder() {
    let (g, mut ai, uid) = coast();
    let first = g.route_step(uid, JOB, 0).unwrap();
    for trail in [vec![START], vec![(11, 8), (10, 8), START], vec![START; 5]] {
        ai.base.unit_motion.get_mut(&uid).unwrap().tiles = trail.into();
        assert_eq!(detour(&ai, &g, 0, uid, first, JOB), None);
    }
}

#[cfg(any())]
fn leave_a_distant_job_to_the_long_route() {
    let (mut g, ai, uid) = coast();
    let far = (13, 10);
    let cid = g.map.tiles[&JOB].owner_city.unwrap();
    let site = g.map.tiles.get_mut(&far).unwrap();
    site.resource = Some(crate::name!("crabs"));
    site.owner_city = Some(cid);
    g.cities.get_mut(&cid).unwrap().owned_tiles.push(far);
    g.units.get_mut(&uid).unwrap().pos = BEACH;
    assert!(g.wdist(BEACH, far) > 2 * crate::game::CITY_WORK_RANGE);
    assert!(g
        .valid_builder_improvements(0, far)
        .contains(&crate::name!("fishing_boats")));
    assert!(g.can_move(uid, (7, 9)));
    assert_eq!(detour(&ai, &g, 0, uid, (7, 9), far), None);
}

#[cfg(any())]
fn a_well_or_a_repair_keeps_its_own_route() {
    let (mut g, ai, uid) = coast();
    let first = g.route_step(uid, JOB, 0).unwrap();
    g.map.tiles.get_mut(&JOB).unwrap().resource = Some(crate::name!("oil"));
    assert_eq!(detour(&ai, &g, 0, uid, first, JOB), None);
    let site = g.map.tiles.get_mut(&JOB).unwrap();
    site.resource = Some(crate::name!("crabs"));
    site.improvement = Some(crate::name!("fishing_boats"));
    site.pillaged = true;
    assert_eq!(detour(&ai, &g, 0, uid, first, JOB), None);
}

#[cfg(any())]
fn no_detour_through_fog_or_on_an_offline_board() {
    let (mut g, ai, uid) = coast();
    let first = g.route_step(uid, JOB, 0).unwrap();
    Arc::make_mut(&mut g.host_observed).remove(&BEACH);
    assert_eq!(detour(&ai, &g, 0, uid, first, JOB), None);
    g.host_observed = Arc::default();
    assert_eq!(detour(&ai, &g, 0, uid, first, JOB), None);
}

#[cfg(any())]
fn an_open_shore_keeps_the_route_step() {
    let (mut g, ai, uid) = coast();
    for tile in g.map.tiles.values_mut() {
        tile.cliff_edges = [false; 6];
    }
    let first = g.route_step(uid, JOB, 0).unwrap();
    assert_eq!(detour(&ai, &g, 0, uid, first, JOB).unwrap_or(first), first);
}

#[cfg(any())]
fn a_builder_does_not_detour_into_capture_reach() {
    let (mut g, mut ai, uid) = coast();
    g.at_war.insert((0, 1));
    let camp = (8, 7);
    g.map.tiles.get_mut(&camp).unwrap().terrain = crate::name!("grassland");
    g.spawn_test_unit("warrior", 1, camp);
    let first = g.route_step(uid, JOB, 0).unwrap();
    assert_eq!(detour(&ai, &g, 0, uid, first, JOB), Some(WEST));
    assert!(!ai.builder_step_toward_job(&mut g, 0, uid, JOB));
    assert_eq!(g.units[&uid].pos, START);
}
