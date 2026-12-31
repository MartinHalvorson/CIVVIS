use super::*;

fn plain_game(seed: u64, topology: crate::world::Topology) -> Game {
    plain_field(18, 12, seed, topology)
}

fn plain_field(width: i32, height: i32, seed: u64, topology: crate::world::Topology) -> Game {
    let mut g = Game::new_full(2, width, height, seed, 200, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.cities.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.owner_city = None;
    }
    g.map.topology = topology;
    g
}

/// Every goal, asked in a scrambled order of one shared search, answers what
/// its own per-target search answers, including goals the per-target
/// predicate frees from the shared blocked set (the siege train's ring tile).
#[test]
fn one_shared_search_answers_every_goal_as_its_own_search_does() {
    let mut reachable = 0;
    let mut unreachable = 0;
    for topology in [
        crate::world::Topology::Rectangle,
        crate::world::Topology::Cylinder,
    ] {
        for seed in [40810011, 40810012, 40810013] {
            let mut g = plain_game(seed, topology);
            let positions: Vec<Pos> = g.map.tiles.keys().copied().collect();
            let start = positions[positions.len() / 3];
            for (index, pos) in positions.iter().enumerate() {
                if *pos != start && index % 7 == 3 {
                    g.map.tiles.get_mut(pos).unwrap().terrain = crate::name!("mountain");
                }
            }
            let uid = g.spawn_unit("warrior", 0, start);
            // A foreign unit beside the start: the first edge's own rule.
            if let Some(beside) = g.nbrs(start).into_iter().find(|pos| {
                g.map
                    .get(*pos)
                    .is_some_and(|tile| tile.terrain != crate::name!("mountain"))
            }) {
                g.spawn_unit("warrior", 1, beside);
            }
            for stride in [0usize, 5, 13] {
                let shared: BTreeSet<Pos> = positions
                    .iter()
                    .enumerate()
                    .filter(|(index, pos)| stride > 0 && index % stride == 0 && **pos != start)
                    .map(|(_, pos)| *pos)
                    .collect();
                let mut reach = g.route_reach(uid).expect("the unit stands");
                let mut goals: Vec<(usize, Pos)> = positions.iter().copied().enumerate().collect();
                // Far goals first, then near ones, then the rest: the search
                // is grown and re-read out of order.
                goals.sort_by_key(|(index, _)| (index * 7919) % positions.len());
                for (index, goal) in goals {
                    // One goal in three is freed from the shared set, as the
                    // siege train frees the ring tile it asks about.
                    let freed = index % 3 == 0;
                    let target_blocked = shared.contains(&goal) && !freed;
                    let expected = g
                        .route_step_avoiding_when(uid, goal, |pos| {
                            shared.contains(&pos) && !(freed && pos == goal)
                        })
                        .is_some();
                    let actual =
                        reach.reaches(&g, goal, target_blocked, |pos| shared.contains(&pos));
                    assert_eq!(
                        actual, expected,
                        "goal {goal:?}, stride {stride}, seed {seed}"
                    );
                    if expected {
                        reachable += 1;
                    } else {
                        unreachable += 1;
                    }
                }
            }
        }
    }
    assert!(
        reachable > 500,
        "the matrix exercises real routes: {reachable}"
    );
    assert!(unreachable > 100, "and real refusals: {unreachable}");
}

#[test]
fn a_missing_unit_has_no_search() {
    let g = plain_game(40810014, crate::world::Topology::Rectangle);
    assert!(g.route_reach(987_654).is_none());
}

/// With cliffs along some of the shores a goal may be open from one side and
/// shut from another, and the shared search still answers each goal exactly.
#[test]
fn a_goal_behind_a_cliff_is_reached_only_from_its_open_side() {
    let (mut reached, mut refused, mut parted) = (0, 0, 0);
    for seed in [40810021, 40810022, 40810023] {
        let mut g = plain_game(seed, crate::world::Topology::Cylinder);
        let positions: Vec<Pos> = g.map.tiles.keys().copied().collect();
        let start = positions[positions.len() / 3];
        for (index, pos) in positions.iter().enumerate() {
            let tile = g.map.tiles.get_mut(pos).unwrap();
            tile.cliff_edges = [false; 6];
            if *pos != start && (index * 7919 + seed as usize) % 5 < 2 {
                tile.terrain = crate::name!("coast");
            }
        }
        for (index, pos) in positions.iter().enumerate() {
            for (side, next) in g.nbrs(*pos).into_iter().enumerate() {
                if *pos < next && (index * 31 + side * 17) % 4 != 0 {
                    g.map.set_cliff_edge(*pos, next, true);
                }
            }
        }
        g.players[0].techs.insert(crate::name!("shipbuilding"));
        let uid = g.spawn_unit("warrior", 0, start);
        let mut reach = g.route_reach(uid).expect("the unit stands");
        for index in 0..positions.len() {
            // Every goal once, near and far mixed.
            let goal = positions[(index * 7919) % positions.len()];
            let expected = g.route_step_avoiding_when(uid, goal, |_| false).is_some();
            let actual = reach.reaches(&g, goal, false, |_| false);
            assert_eq!(actual, expected, "goal {goal:?}, seed {seed}");
            reached += usize::from(expected);
            refused += usize::from(!expected);
            let shut = |pos: &Pos| !g.unit_can_cross_cliff(uid, *pos, goal);
            parted += usize::from(expected && g.nbrs(goal).iter().any(shut));
        }
    }
    assert!(reached > 100 && refused > 0, "{reached} and {refused}");
    assert!(parted > 20, "goals with one side shut: {parted}");
}

/// Mountains shut in a clearing of 1, 7, 19, 37 or 61 tiles around the goal, then open a gap.
/// The answers are the per-target router's, and no small clearing makes the unit search the
/// whole field for it.
#[test]
fn a_goal_that_is_shut_in_is_told_without_searching_the_whole_field() {
    for radius in 0..=4 {
        let mut g = plain_field(44, 26, 40810031, crate::world::Topology::Rectangle);
        let goal = crate::hex::offset_to_axial(22, 13);
        let ring = g.wring(goal, radius + 1);
        let start = crate::hex::offset_to_axial(2, 2);
        for pos in &ring {
            g.map.tiles.get_mut(pos).unwrap().terrain = crate::name!("mountain");
        }
        let uid = g.spawn_unit("warrior", 0, start);
        let mut reach = g.route_reach(uid).unwrap();
        for goal in g.wdisk(goal, radius) {
            assert!(g.route_step_avoiding_when(uid, goal, |_| false).is_none());
            assert!(!reach.reaches(&g, goal, false, |_| false));
        }
        let searched = reach.seen.iter().filter(|seen| **seen).count();
        let shut_in = g.wdisk(goal, radius).len();
        assert_eq!(
            searched < 100,
            shut_in <= POCKET_TILES,
            "{searched} tiles, {shut_in} shut in"
        );
        // One tile of the ring let through: every goal inside is open again.
        for (index, gap) in ring.iter().enumerate() {
            g.map.tiles.get_mut(gap).unwrap().terrain = crate::name!("grassland");
            let mut reach = g.route_reach(uid).unwrap();
            assert!(reach.reaches(&g, goal, false, |_| false), "gap {index}");
            assert!(g.route_step_avoiding_when(uid, goal, |_| false).is_some());
            g.map.tiles.get_mut(gap).unwrap().terrain = crate::name!("mountain");
        }
    }
}

/// Over open ground the search looks at a strip of tiles and not at all that is as near to
/// the unit as the goal, and a second goal beside the first adds next to nothing.
#[test]
fn a_far_goal_over_open_ground_is_reached_along_a_strip() {
    let mut g = plain_field(44, 26, 40810041, crate::world::Topology::Rectangle);
    let start = crate::hex::offset_to_axial(4, 13);
    let uid = g.spawn_unit("warrior", 0, start);
    let mut reach = g.route_reach(uid).unwrap();
    let goal = crate::hex::offset_to_axial(34, 13);
    assert!(reach.reaches(&g, goal, false, |_| false));
    let seen = |reach: &RouteReach| reach.seen.iter().filter(|seen| **seen).count();
    let strip = seen(&reach);
    assert!((29..160).contains(&strip), "{strip} tiles");
    for goal in g.nbrs(goal) {
        assert!(reach.reaches(&g, goal, false, |_| false));
    }
    assert!(seen(&reach) <= strip + 12, "{} tiles", seen(&reach));
}
