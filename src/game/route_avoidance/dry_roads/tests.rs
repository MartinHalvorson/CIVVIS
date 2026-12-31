//! The search by places against the one by positions that it stands for.
use super::*;
use std::collections::{BTreeSet, VecDeque};

/// The search as it was, on a set and a queue of positions.
fn by_position(
    g: &Game,
    uid: u32,
    target: Pos,
    range: i32,
    max_len: usize,
) -> Option<(Pos, usize)> {
    let unit = &g.units[&uid];
    let start = unit.pos;
    let access = g.unit_territory_access(unit);
    let mut seen = BTreeSet::from([start]);
    let mut queue = VecDeque::from([(start, start, 0usize)]);
    while let Some((current, first, steps)) = queue.pop_front() {
        if steps >= max_len {
            continue;
        }
        for next in g.nbrs(current) {
            let dry = g.map.get(next).is_some_and(|tile| !g.rules.is_water(tile));
            if seen.contains(&next) || !dry {
                continue;
            }
            let allowed = if current == start {
                g.can_enter_neighbor(uid, current, next)
            } else {
                g.can_path_through_neighbor(uid, next, &access)
            };
            if !allowed {
                continue;
            }
            seen.insert(next);
            let first = if current == start { next } else { first };
            if g.wdist(next, target) <= range {
                return Some((first, steps + 1));
            }
            queue.push_back((next, first, steps + 1));
        }
    }
    None
}

/// Land with lakes and mountains, two towns of players who let nobody through, and a crowd.
fn crowded(seed: u64) -> (Game, Vec<Pos>) {
    let mut g = Game::new_full(3, 26, 18, seed, 60, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    let mut draw = crate::rng::Rng::new(seed ^ 0xD27);
    for tile in g.map.tiles.values_mut() {
        tile.terrain = match draw.next_u64() % 12 {
            0 | 1 => crate::name!("coast"),
            2 => crate::name!("mountain"),
            3 => crate::name!("desert"),
            _ => crate::name!("plains"),
        };
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
    }
    let tiles = g.map.tiles.iter();
    let open = tiles.filter(|(_, tile)| g.rules.is_passable(tile) && !g.rules.is_water(tile));
    let open: Vec<Pos> = open.map(|(pos, _)| *pos).collect();
    for (seat, at) in [(1, open.len() / 3), (2, open.len() * 2 / 3)] {
        g.found_city_for(seat, open[at], None);
    }
    g.players[1].civics.insert(crate::name!("early_empire"));
    g.players[2].civics.insert(crate::name!("early_empire"));
    let free = |g: &Game, pos: Pos| g.unit_ids_at(pos).is_empty() && g.city_at(pos).is_none();
    for at in (0..open.len()).step_by(5) {
        if free(&g, open[at]) {
            g.spawn_unit("warrior", at % 3, open[at]);
        }
    }
    let open = open.into_iter().filter(|pos| free(&g, *pos)).collect();
    (g, open)
}

#[test]
fn the_dry_road_is_the_one_that_was_found_position_by_position() {
    let (mut found, mut none, mut round) = (0, 0, 0);
    for seed in 0..10 {
        let (mut g, open) = crowded(seed);
        for (at, &start) in open.iter().enumerate().step_by(19) {
            let uid = g.spawn_unit("warrior", 0, start);
            for &target in open.iter().skip(at % 5).step_by(13) {
                for (range, max_len) in [(0, 64), (2, 64), (1, 6)] {
                    if g.wdist(start, target) <= range {
                        continue;
                    }
                    let road = g.search_dry(uid, start, target, range, max_len);
                    assert_eq!(
                        road,
                        by_position(&g, uid, target, range, max_len),
                        "seed {seed}: {start:?} to {target:?} within {range}, {max_len} steps"
                    );
                    match road {
                        Some((_, steps)) => {
                            found += 1;
                            round += usize::from(steps as i32 > g.wdist(start, target) - range);
                        }
                        None => none += 1,
                    }
                }
            }
            g.remove_unit(uid);
        }
    }
    assert!(
        found > 1_000 && none > 100 && round > 100,
        "{found} {none} {round}"
    );
}
