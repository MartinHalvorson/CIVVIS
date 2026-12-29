use super::*;
use std::cmp::Reverse;

/// Rank every dry candidate and let the ordinary router reject each
/// unreachable target, without consulting a connectivity filter here.
fn exhaustive(g: &Game, uid: u32) -> Option<Pos> {
    let origin = g.units[&uid].pos;
    let class = g.unit_traversal(uid)?;
    let sight = g.unit_sight(uid);
    let seen = &g.players[0].explored;
    let mut candidates = Vec::new();
    for tile in g.map.tiles.values() {
        let pos = tile.pos;
        let distance = g.wdist(origin, pos);
        if pos == origin
            || distance > MISSIONARY_EXPEDITION_RADIUS
            || seen.contains(&pos)
            || g.rules.is_water(tile)
            || !g.rules.is_passable(tile)
            || !g.class_can_enter(class, pos)
        {
            continue;
        }
        let reveal = g.map.disk_count(pos, sight, |p| !seen.contains(&p));
        candidates.push((Reverse(reveal), Reverse(distance), pos));
    }
    candidates.sort_unstable();
    candidates
        .into_iter()
        .map(|(_, _, pos)| pos)
        .find(|&pos| g.route_step(uid, pos, 0).is_some())
}

fn divided_map() -> (Game, u32) {
    let mut g = Game::new_full(2, 40, 20, 51_213, 250, 0, false);
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = if tile.pos.1 == 9 {
            crate::name!("mountain")
        } else {
            crate::name!("grassland")
        };
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
    }
    let uid = g.spawn_test_unit("missionary", 0, (4, 4));
    g.players[0].explored.clear();
    g.board_written();
    (g, uid)
}

#[test]
fn the_missionary_ranks_the_same_fog_before_and_after_a_pass_opens() {
    let (mut g, uid) = divided_map();
    let goal = |g: &Game| AdvancedAi::missionary_expedition_goal(g, 0, uid, &[]);
    let close = goal(&g);
    assert_eq!(close, exhaustive(&g, uid));
    assert!(close.is_some_and(|p| p.1 < 9));

    let near: Vec<_> = g.map.tiles.keys().copied().filter(|p| p.1 <= 9).collect();
    g.players[0].explored.extend(near);
    g.board_written();
    assert_eq!(goal(&g), None);
    assert_eq!(exhaustive(&g, uid), None);

    g.map.tiles.get_mut(&(4, 9)).unwrap().terrain = crate::name!("grassland");
    g.board_written();
    let far = goal(&g);
    assert_eq!(far, exhaustive(&g, uid));
    assert!(far.is_some_and(|p| p.1 > 9));
}

#[test]
fn a_missionary_on_unusual_starting_ground_still_gets_a_route_search() {
    let (mut g, uid) = divided_map();
    let start = g.units[&uid].pos;
    g.map.tiles.get_mut(&start).unwrap().terrain = crate::name!("mountain");
    g.board_written();
    let filter = g.route_zone_filter(start, g.unit_traversal(uid).unwrap());
    assert!(filter.is_none());
    assert_eq!(
        AdvancedAi::missionary_expedition_goal(&g, 0, uid, &[]),
        exhaustive(&g, uid)
    );
}

#[test]
fn the_nearby_frontier_uses_only_real_tiles_including_across_the_seam() {
    let (mut g, uid) = divided_map();
    let from = g.units[&uid].pos;
    let sight = g.unit_sight(uid);
    let positions: Vec<_> = g.map.tiles.keys().copied().collect();
    for step in [5, 3, 2, 1] {
        g.players[0].explored.clear();
        g.players[0]
            .explored
            .extend(positions.iter().step_by(step).copied());
        g.players[0].explored.insert((400, 401));
        g.board_written();
        let seen = &g.players[0].explored;
        let expected = positions
            .iter()
            .copied()
            .filter(|&p| {
                let tile = &g.map.tiles[&p];
                p != from
                    && !seen.contains(&p)
                    && g.wdist(from, p) <= MISSIONARY_EXPLORE_RADIUS
                    && g.rules.is_passable(tile)
                    && !g.rules.is_water(tile)
            })
            .max_by_key(|&p| {
                let revealed = g
                    .wdisk(p, sight)
                    .iter()
                    .filter(|pos| !seen.contains(pos))
                    .count();
                (revealed, Reverse(g.wdist(from, p)), Reverse(p))
            });
        assert_eq!(
            AdvancedAi::missionary_frontier_goal(&g, 0, uid, &[]),
            expected
        );
    }
}
