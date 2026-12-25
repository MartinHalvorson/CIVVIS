use super::*;

/// Open grassland without rivers, roads or owners, and one Warrior of ours.
fn board() -> (Game, u32, Pos) {
    let mut g = Game::new_full(2, 32, 20, 73_625, 100, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.map.clear_rivers();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.resource = None;
        tile.feature = None;
        tile.wonder = None;
        tile.owner_city = None;
        tile.road = 0;
    }
    let start = crate::hex::offset_to_axial(12, 10);
    let uid = g.spawn_test_unit("warrior", 0, start);
    (g, uid, start)
}

fn arrival(g: &Game, uid: u32, to: Pos) -> u32 {
    g.route_preview(uid, to)
        .and_then(|walk| walk.last().map(|(_, turn)| *turn))
        .expect("the target can be reached")
}

/// A ridge of hills lies on the straight line, with open ground beside it.
fn ridge() -> (Game, u32, Pos) {
    let (mut g, uid, start) = board();
    for east in 1..6 {
        let hill = (start.0 + east, start.1);
        g.map.tiles.get_mut(&hill).unwrap().hills = true;
    }
    (g, uid, (start.0 + 6, start.1))
}

#[test]
fn a_walk_goes_round_the_hills_when_that_is_sooner() {
    let (mut g, uid, to) = ridge();
    assert_eq!(
        (g.route_distance(uid, to, 0), arrival(&g, uid, to)),
        (Some(6), 5)
    );
    g.set_quick_routes(0, true);
    // One tile further, all of it open ground at two tiles a turn.
    assert_eq!(
        (g.route_distance(uid, to, 0), arrival(&g, uid, to)),
        (Some(7), 3)
    );
    g.set_quick_routes(0, false);
    assert_eq!(
        (g.route_distance(uid, to, 0), arrival(&g, uid, to)),
        (Some(6), 5)
    );
}

#[test]
fn only_the_seat_that_asked_walks_quicker() {
    let (mut g, uid, to) = ridge();
    g.set_quick_routes(1, true);
    assert_eq!(g.route_distance(uid, to, 0), Some(6));
    assert!(g.takes_quick_routes(1) && !g.takes_quick_routes(0));
    g.set_quick_routes(500, true);
    assert!(!g.takes_quick_routes(500));
}

#[test]
fn a_step_waits_for_its_whole_cost() {
    // Two points a turn: a hill after one open tile waits for the next turn.
    assert_eq!(after_step(0, 2_000, 1_000), 1_000);
    assert_eq!(after_step(1_000, 2_000, 2_000), 4_000);
    assert_eq!(after_step(2_000, 2_000, 2_000), 4_000);
    // A full allowance always pays for one step.
    assert_eq!(after_step(2_000, 2_000, 3_000), 4_000);
}

/// On a generated map, for many units and targets: the same targets can be
/// reached, no walk ends later, and every step is a neighbour of the last.
#[test]
fn no_walk_on_a_real_map_ends_later() {
    let mut sooner = 0;
    for seed in [11, 12, 13] {
        let mut g = Game::new_full(4, 44, 26, seed, 100, 0, false);
        let units: Vec<u32> = (0..4).flat_map(|pid| g.player_unit_ids(pid)).collect();
        for uid in units {
            let (owner, start) = (g.units[&uid].owner, g.units[&uid].pos);
            let targets: Vec<Pos> = g
                .map
                .tiles
                .keys()
                .copied()
                .filter(|to| (2..=9).contains(&g.wdist(start, *to)) && (to.0 + to.1) % 5 == 0)
                .collect();
            for to in targets {
                for range in [0, 1] {
                    g.set_quick_routes(owner, false);
                    let by_tiles = g.route_distance(uid, to, range);
                    let slow = g.route_preview(uid, to);
                    g.set_quick_routes(owner, true);
                    let by_turns = g.route_distance(uid, to, range);
                    let quick = g.route_preview(uid, to);
                    assert_eq!(by_tiles.is_some(), by_turns.is_some());
                    assert!(by_turns >= by_tiles);
                    let (Some(slow), Some(quick)) = (slow, quick) else {
                        continue;
                    };
                    let ends = |walk: &[(Pos, u32)]| walk.last().map(|(_, turn)| *turn);
                    assert!(ends(&quick) <= ends(&slow));
                    sooner += usize::from(ends(&quick) < ends(&slow));
                    let mut from = start;
                    for (step, _) in quick {
                        assert_eq!(g.wdist(from, step), 1);
                        from = step;
                    }
                }
            }
        }
    }
    assert!(sooner > 0);
}
