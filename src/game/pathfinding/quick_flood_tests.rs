//! The flood that plays answers as the plain one does, through tunnels too.
use super::*;

/// Three seats, two of them at war, on random ground with cliffs, rivers and
/// roads. Some mountains have a tunnel if `tunnels`.
fn board(seed: u64, tunnels: bool) -> (Game, Vec<u32>) {
    let mut g = Game::new_full(3, 26, 16, 9_100 + seed, 40, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    let mut roll = |sides: u64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state % sides
    };
    for tile in g.map.tiles.values_mut() {
        let kind = roll(20);
        tile.terrain = match kind {
            0..=4 => crate::name!("mountain"),
            5 | 6 => crate::name!("coast"),
            _ => crate::name!("plains"),
        };
        let open = kind > 6;
        tile.hills = open && roll(4) == 0;
        tile.feature = (open && roll(5) == 0).then_some(crate::name!("forest"));
        tile.road = if open && roll(3) == 0 { 2 } else { 0 };
        let hole = kind <= 4 && roll(3) == 0 && tunnels;
        tile.improvement = hole.then_some(crate::name!("mountain_tunnel"));
        (tile.resource, tile.district, tile.wonder) = (None, None, None);
        (tile.owner_city, tile.cliff_edges) = (None, [false; 6]);
    }
    let tiles: Vec<Pos> = g.map.tiles.keys().copied().collect();
    for &pos in &tiles {
        for beside in g.nbrs(pos) {
            // Only a shore takes a cliff.
            if roll(3) == 0 {
                g.map.set_cliff_edge(pos, beside, true);
            }
        }
    }
    g.at_war.insert(pair(0, 1));
    if seed % 2 == 0 {
        g.players[0].techs.insert(crate::name!("shipbuilding"));
    }
    let is_open = |g: &Game, pos: Pos| g.map.tiles[&pos].terrain == crate::name!("plains");
    let open: Vec<Pos> = tiles.into_iter().filter(|&pos| is_open(&g, pos)).collect();
    let ours = ["horseman", "warrior", "builder", "missionary", "horseman"];
    let theirs = ["warrior", "archer", "horseman", "missionary"];
    let mut uids = Vec::new();
    for (owner, kind) in ours
        .iter()
        .map(|kind| (0, kind))
        .chain(theirs.iter().map(|k| (1, k)))
    {
        for _ in 0..2 {
            let at = open[roll(open.len() as u64) as usize];
            uids.push(g.spawn_test_unit(kind, owner, at));
        }
    }
    g.begin_turn(0);
    (g, uids)
}

/// The tiles a flood reached, and those whose occupants it asked for.
type Reached = (Vec<(usize, Pos)>, Vec<u32>);

/// Everything the floods of one unit answer, in the order they answer it.
#[derive(Debug, PartialEq)]
struct Answers {
    left: Vec<(Pos, f64)>,
    reached: [Reached; 3],
    parents: Vec<(Pos, Pos)>,
    stands: Vec<(Pos, f64)>,
    paths: Vec<Option<Vec<Pos>>>,
}

fn answers(g: &Game, uid: u32, moves: f64) -> Answers {
    let start = g.units[&uid].pos;
    let past = |through_units| {
        let (mut reached, mut asked) = (IndexedReach(Vec::new()), Vec::new());
        let asks = Some(&mut asked);
        g.flow_past_core_into(
            uid,
            start,
            moves,
            None,
            None,
            through_units,
            &mut reached,
            asks,
        );
        (reached.0, asked)
    };
    let (parents, reached, asked) = g.flood_with_parents_indexed(uid, start, moves);
    let mut parents: Vec<_> = parents.into_iter().collect();
    parents.sort_unstable();
    let mut stands = Vec::new();
    g.approach_arrivals_on_a_fresh_turn(uid, &mut stands);
    let paths = reached.iter().map(|&(_, to)| g.path_to(uid, to));
    Answers {
        left: g.flow_past(uid, start, moves, false),
        paths: paths.collect(),
        reached: [past(false), past(true), (reached, asked)],
        parents,
        stands,
    }
}

fn quick<T>(ask: impl FnOnce() -> T) -> T {
    QUICK_FLOODS.set(true);
    let answer = ask();
    QUICK_FLOODS.set(false);
    answer
}

#[test]
fn a_flood_through_tunnels_answers_as_the_plain_one_does() {
    let (mut trips, mut stopped) = (0, 0);
    for seed in 0..12 {
        let (g, uids) = board(seed, true);
        assert!(g.tunnels().is_some());
        for uid in uids {
            for moves in [1.0, 2.5, g.unit_max_moves(uid), 7.0] {
                let plain = answers(&g, uid, moves);
                assert_eq!(quick(|| answers(&g, uid, moves)), plain, "{seed} {uid}");
                // A flood inside a flood finds the numbers in use.
                let inside =
                    TLS_MOVEMENT_SCRATCH.with_borrow_mut(|_| quick(|| answers(&g, uid, moves)));
                assert_eq!(inside, plain, "{seed} {uid}, inside another");
                let far = |&&(to, from): &&(Pos, Pos)| g.wdist(to, from) > 1;
                trips += plain.parents.iter().filter(far).count();
                stopped += plain.left.iter().filter(|(_, left)| *left == 0.0).count();
            }
        }
    }
    assert!(trips > 100, "{trips} trips");
    assert!(stopped > 100, "{stopped} spent or stopped");
}

#[test]
fn a_flood_without_tunnels_answers_as_the_checked_one_does() {
    for seed in 0..12 {
        let (g, uids) = board(seed, false);
        assert!(g.tunnels().is_none());
        for uid in uids {
            for moves in [1.0, 2.5, g.unit_max_moves(uid), 7.0] {
                let mut checked = answers(&g, uid, moves);
                let mut quick = quick(|| answers(&g, uid, moves));
                // The checked form also walks on from tiles with too little left to leave.
                for asked in [&mut checked, &mut quick] {
                    asked
                        .reached
                        .iter_mut()
                        .for_each(|(_, asked)| asked.clear());
                }
                assert_eq!(quick, checked, "{seed} {uid}");
            }
        }
    }
}
