//! Compare the bounded searches with all distances from every side.
use super::*;
use crate::world::WorldMap;
use std::collections::VecDeque;

fn exhaustive(g: &Game, gate: Pos, member: &dyn Fn(Pos) -> bool) -> (Vec<Pos>, f64) {
    let mut ring: BTreeSet<_> = g.nbrs(gate).into_iter().filter(|&p| member(p)).collect();
    let mut sides = Vec::new();
    while let Some(first) = ring.pop_first() {
        let mut stack = vec![first];
        while let Some(current) = stack.pop() {
            ring.retain(|&other| {
                if g.wdist(current, other) == 1 {
                    stack.push(other);
                    false
                } else {
                    true
                }
            });
        }
        sides.push(first);
    }

    let mut floods = Vec::new();
    for &first in &sides {
        let mut steps = BTreeMap::from([(first, 0)]);
        let mut queue = VecDeque::from([first]);
        while let Some(at) = queue.pop_front() {
            let next = steps[&at] + 1;
            for p in g.nbrs(at) {
                if p != gate && !steps.contains_key(&p) && g.wdist(p, gate) <= WINDOW && member(p) {
                    steps.insert(p, next);
                    queue.push_back(p);
                }
            }
        }
        if steps.len() >= MIN_BODY {
            floods.push((first, steps));
        }
    }

    let mut worst = 0.0f64;
    for (i, (_, near)) in floods.iter().enumerate() {
        for (far, _) in &floods[i + 1..] {
            worst = worst.max(near.get(far).map_or(CUT_DETOUR, |&n| n as f64 - 2.0));
        }
    }
    let answer = if worst < MIN_DETOUR {
        0.0
    } else {
        worst.min(CUT_DETOUR)
    };
    (sides, answer)
}

fn compare(g: &Game, gate: Pos, member: impl Fn(Pos) -> bool) -> f64 {
    let (sides, detour) = exhaustive(g, gate, &member);
    assert_eq!(
        &*AdvancedAi::arcs_around(g, gate, &member),
        sides,
        "{gate:?}"
    );
    assert_eq!(
        AdvancedAi::gate_detour(g, gate, &member),
        detour,
        "{gate:?}"
    );
    detour
}

#[cfg(any())]
fn every_ring_pattern_keeps_its_representatives_and_detour() {
    let mut g = Game::new_full(2, 20, 14, 91361, 250, 0, false);
    for map in [
        WorldMap::new(15, 13),
        WorldMap::arena(15, 13),
        WorldMap::mobius(15, 13),
        WorldMap::globe(4),
    ] {
        g.map = map;
        let positions: Vec<_> = g.map.tiles.keys().copied().collect();
        // Sample both sides of the seam, map edges and reduced-degree rings.
        for &gate in positions.iter().step_by(23) {
            let ring = g.nbrs(gate);
            for mask in 0..(1 << ring.len()) {
                compare(&g, gate, |at| match ring.iter().position(|&p| p == at) {
                    Some(i) => mask & (1 << i) != 0,
                    None => (g.map.tiles.index_of(at).unwrap() * 37 + mask * 11) % 23 < 13,
                });
            }
        }
    }
}

#[cfg(any())]
fn both_sides_need_enough_ground_before_a_cut_counts() {
    let mut g = Game::new_full(2, 24, 18, 91362, 250, 0, false);
    g.map = WorldMap::arena(24, 18);
    let gate = crate::hex::offset_to_axial(12, 9);
    let mut halves = [Vec::new(), Vec::new()];
    for &p in g.map.tiles.keys() {
        if p.0 == gate.0 || g.wdist(gate, p) > WINDOW {
            continue;
        }
        halves[usize::from(p.0 > gate.0)].push(p);
    }
    for side in &mut halves {
        side.sort_by_key(|&at| g.wdist(gate, at));
    }
    for n in [MIN_BODY - 1, MIN_BODY] {
        for m in [MIN_BODY - 1, MIN_BODY] {
            let answer = compare(&g, gate, |at| {
                halves[0][..n].contains(&at) || halves[1][..m].contains(&at)
            });
            assert_eq!(
                answer,
                if n == MIN_BODY && m == MIN_BODY {
                    CUT_DETOUR
                } else {
                    0.0
                }
            );
        }
    }
    // A bridge outside the window cannot rejoin the two sides.
    let wall = |at: Pos| at.0 != gate.0 || g.wdist(gate, at) > WINDOW;
    assert_eq!(compare(&g, gate, wall), CUT_DETOUR);
    // A gap closer to the gate has a finite cost.
    let gap = |at: Pos| wall(at) || at == (gate.0, gate.1 + 4);
    let finite = compare(&g, gate, gap);
    assert!((MIN_DETOUR..CUT_DETOUR).contains(&finite));
}
