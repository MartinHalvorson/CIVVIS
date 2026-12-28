use super::*;

fn grid() -> TileGrid {
    TileGrid::new(8, 6)
}

#[test]
fn an_unwritten_grid_reports_nothing_written() {
    let g = grid();
    assert_eq!(g.writes_since(g.write_chain()), Some(Vec::new()));
}

#[test]
fn single_tile_writes_are_listed_in_order_and_move_the_epoch() {
    let mut g = grid();
    let start = g.clone();
    let (a, b) = (*g.keys().next().unwrap(), *g.keys().nth(9).unwrap());
    let (chain, epoch) = (g.write_chain(), g.epoch());
    g.get_mut(&a).unwrap().hills = true;
    g.get_mut(&b);
    g.get_mut(&a);
    assert_eq!(g.epoch(), epoch + 3, "every route still moves the epoch");
    assert_eq!(g.writes_since(chain), Some(vec![a, b, a]));
    let middle = {
        let mut probe = start.clone();
        probe.get_mut(&a);
        probe.write_chain()
    };
    assert_eq!(
        g.writes_since(middle),
        Some(vec![b, a]),
        "the same history from the same start reaches the same chain"
    );
}

#[test]
fn a_whole_map_route_cannot_be_told() {
    let mut g = grid();
    let a = *g.keys().next().unwrap();
    let chain = g.write_chain();
    g.get_mut(&a);
    let _ = g.values_mut();
    assert_eq!(g.writes_since(chain), None);
    let chain = g.write_chain();
    for (_, tile) in &mut g {
        tile.hills = false;
    }
    assert_eq!(g.writes_since(chain), None, "the mutable iterator too");
}

#[test]
fn another_branch_of_a_cloned_map_cannot_be_told() {
    let mut trunk = grid();
    let (a, b) = (*trunk.keys().next().unwrap(), *trunk.keys().nth(3).unwrap());
    let mut branch = trunk.clone();
    branch.get_mut(&a);
    trunk.get_mut(&b);
    assert_eq!(
        trunk.epoch(),
        branch.epoch(),
        "the epochs agree and mean nothing"
    );
    assert_eq!(trunk.writes_since(branch.write_chain()), None);
    assert_eq!(branch.writes_since(trunk.write_chain()), None);
}

#[test]
fn a_reader_further_behind_than_the_log_is_told_nothing_is_known() {
    let mut g = grid();
    let a = *g.keys().next().unwrap();
    let chain = g.write_chain();
    for _ in 0..WRITE_LOG + 1 {
        g.get_mut(&a);
    }
    assert_eq!(g.writes_since(chain), None);
    let recent = g.write_chain();
    g.get_mut(&a);
    assert_eq!(g.writes_since(recent), Some(vec![a]));
}

#[test]
fn differing_positions_names_only_the_tiles_whose_content_changed() {
    let base = grid();
    let mut g = base.clone();
    assert_eq!(
        g.differing_positions(&base),
        Some(Vec::new()),
        "a grid still sharing its tiles differs nowhere"
    );
    let (a, b) = (*g.keys().next().unwrap(), *g.keys().nth(9).unwrap());
    g.get_mut(&a).unwrap().hills = true;
    g.get_mut(&b);
    assert_eq!(
        g.differing_positions(&base),
        Some(vec![a]),
        "a tile opened for writing but left as it was has not changed"
    );
    assert_eq!(
        TileGrid::new(9, 6).differing_positions(&base),
        None,
        "a grid of another map is not compared"
    );
}

#[test]
fn sort_positions_is_sort_then_dedup() {
    let g = TileGrid::new(20, 12);
    let keys: Vec<Pos> = g.keys().copied().collect();
    // Long enough for the bit set, out of order and with repeats.
    let mut long: Vec<Pos> = keys.iter().rev().step_by(2).copied().collect();
    long.extend(keys.iter().step_by(3).copied());
    long.extend(keys.iter().step_by(3).copied());
    assert!(
        long.len() >= 96,
        "the grid gives the bit set something to do"
    );
    let mut expected = long.clone();
    expected.sort_unstable();
    expected.dedup();
    g.sort_positions(&mut long);
    assert_eq!(long, expected);
    // Short, and with a position off the map: the comparison sort.
    let mut short = vec![keys[5], keys[1], keys[5]];
    g.sort_positions(&mut short);
    assert_eq!(short, vec![keys[1], keys[5]]);
    let mut off = long.clone();
    off.push((-99, -99));
    let mut sorted_off = off.clone();
    sorted_off.sort_unstable();
    sorted_off.dedup();
    g.sort_positions(&mut off);
    assert_eq!(off, sorted_off);
}

/// ★ Two clones of one grid that each rewrote the whole map are two different
/// histories, whatever they wrote: the chain cannot tell what a whole-map
/// write wrote, so it must never call two of them the same. Building a grid is
/// one such write, so two grids built apart never share a history either.
#[test]
fn two_whole_map_rewrites_of_one_grid_are_different_histories() {
    let trunk = grid();
    let (mut seen, mut explored) = (trunk.clone(), trunk.clone());
    let _ = seen.values_mut();
    for tile in explored.values_mut() {
        tile.hills = true;
    }
    assert_ne!(seen.write_chain(), explored.write_chain());
    assert_eq!(explored.writes_since(seen.write_chain()), None);
    assert_eq!(seen.writes_since(explored.write_chain()), None);
    assert_ne!(grid().write_chain(), grid().write_chain());
}

/// Two boards laid on one ground write the same tile, each something else on it.
#[test]
fn copies_of_one_ground_have_histories_of_their_own() {
    let mut ground = grid();
    let (a, b) = (
        *ground.keys().next().unwrap(),
        *ground.keys().nth(3).unwrap(),
    );
    for _ in 0..5 {
        ground.get_mut(&b);
    }
    let state = ground.state_id();
    let (mut one, mut other) = (ground.clone(), ground.clone());
    let (first, second) = (one.start_own_history(), other.start_own_history());
    assert_ne!(first, second);
    assert_eq!(one.writes_since(first), Some(Vec::new()));
    one.get_mut(&a).unwrap().hills = true;
    other.get_mut(&a).unwrap().road = 1;
    assert_ne!(one.write_chain(), other.write_chain());
    assert_eq!(one.writes_since(first), Some(vec![a]));
    assert_eq!(one.writes_since(second), None);
    assert_eq!(one.writes_since(ground.write_chain()), None);
    // By its state the ground they share is still found.
    let since = one.single_writes_since_state(state);
    assert_eq!(since.map(<[_]>::len), Some(1));
    assert_eq!(one.differing_positions(&other), Some(vec![a]));
}

/// A patch is told tile by tile to a reader who holds the grid as it was, and
/// not at all to one who holds another patch of the same tiles: the chain
/// cannot tell what was written there. A large patch is a whole-map write.
#[test]
fn a_patch_names_its_tiles_and_is_a_history_of_its_own() {
    let mut trunk = WorldMap::new(40, 26);
    let at = |index: usize| *TileGrid::new(40, 26).keys().nth(index).unwrap();
    trunk.tiles.get_mut(&at(70)).unwrap().hills = true;
    let (chain, state) = (trunk.tiles.write_chain(), trunk.tiles.state_id());
    let patch = |map: &mut WorldMap, count: usize, road: u8| {
        assert!(map.patch_tiles(|_, tiles, changed| {
            for index in (0..count).map(|i| i * 3 + 3) {
                tiles[index].road = road;
                changed.push(index);
            }
        }));
    };
    let (mut one, mut other) = (trunk.clone(), trunk.clone());
    patch(&mut one, 30, 1);
    patch(&mut other, 30, 2);
    let named = one
        .tiles
        .writes_since(chain)
        .expect("a small patch is named");
    assert_eq!(named.len(), 30);
    assert_eq!(named[0], at(3));
    assert_eq!(
        one.tiles.single_writes_since_state(state).map(<[_]>::len),
        Some(30)
    );
    assert_eq!(one.tiles.differing_positions(&trunk.tiles), Some(named));
    assert_eq!(one.tiles.writes_since(other.tiles.write_chain()), None);
    assert_eq!(other.tiles.writes_since(one.tiles.write_chain()), None);
    assert_eq!(
        one.tiles.differing_positions(&other.tiles).map(|d| d.len()),
        Some(30),
        "the tiles are compared, not only the histories"
    );
    let unwritten = one.tiles.write_chain();
    patch(&mut one, 0, 0);
    assert_eq!(one.tiles.write_chain(), unwritten);
    patch(&mut one, NAMED_PATCH + 1, 3);
    assert_eq!(one.tiles.writes_since(unwritten), None);
    assert_eq!(
        one.tiles.differing_positions(&other.tiles).map(|d| d.len()),
        Some(NAMED_PATCH + 1)
    );
}

/// Every state still in the log is told exactly what was written after it,
/// and a state that is not there is told nothing, wherever its number falls.
#[test]
fn a_state_is_found_wherever_it_stands_in_the_log() {
    let mut grid = grid();
    let tiles: Vec<Pos> = grid.keys().copied().collect();
    let mut other = grid.clone();
    let mut states = vec![grid.state_id()];
    let mut elsewhere = Vec::new();
    for step in 0..WRITE_LOG + 40 {
        grid.get_mut(&tiles[step % tiles.len()]);
        states.push(grid.state_id());
        if step % 7 == 0 {
            other.get_mut(&tiles[0]);
            elsewhere.push(other.state_id());
        }
    }
    let kept = grid.writes.len();
    assert!(kept < WRITE_LOG, "the log dropped its oldest half");
    for (behind, &state) in states.iter().rev().enumerate() {
        let written = grid.single_writes_since_state(state).map(<[_]>::len);
        assert_eq!(written, (behind <= kept).then_some(behind));
    }
    for state in elsewhere.into_iter().chain([0, u64::MAX]) {
        assert!(grid.single_writes_since_state(state).is_none());
    }
}
