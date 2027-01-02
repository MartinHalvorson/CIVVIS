use super::*;
use crate::name::Name;

/// Blocks of `now` that are not the very ones `before` holds.
fn apart<T>(now: &[Arc<[T]>], before: &[Arc<[T]>]) -> usize {
    assert_eq!(now.len(), before.len());
    let pairs = now.iter().zip(before);
    pairs.filter(|(a, b)| !Arc::ptr_eq(a, b)).count()
}

fn remembering(grid: &TileGrid, places: usize, turn: u32) -> TileMemory {
    let mut memory = TileMemory::default();
    for tile in grid.values().take(places) {
        let seen = RememberedTile {
            tile: *tile,
            owner: None,
            seen_turn: 0,
        };
        memory.remember(tile.pos, seen, turn);
    }
    memory
}

fn same_memory(a: &TileMemory, b: &TileMemory) {
    assert_eq!(a.len(), b.len());
    for ((pos, hex), (other, its)) in a.iter().zip(b.iter()) {
        assert_eq!(pos, other);
        assert!(hex == its);
        assert_eq!(a.seen_turn(pos), b.seen_turn(pos));
    }
    assert_eq!(a.content_epoch(), b.content_epoch());
    assert!(a == b);
}

#[test]
fn a_kept_map_shares_every_block_that_was_not_written_to() {
    let mut grid = TileGrid::new(40, 20);
    let first = FoldedGround::of(&grid, None);
    assert_eq!(first.blocks.len(), 800_usize.div_ceil(BLOCK));
    let untouched = FoldedGround::of(&grid, Some(&first));
    assert_eq!(apart(&untouched.blocks, &first.blocks), 0);

    let place = grid.tiles.tiles[130].pos;
    grid.get_mut(&place).unwrap().hills = true;
    let second = FoldedGround::of(&grid, Some(&first));
    assert_eq!(apart(&second.blocks, &first.blocks), 1);
    // Opened for writing, and left as it was: the block is the same one.
    grid.get_mut(&place).unwrap().hills = true;
    let third = FoldedGround::of(&grid, Some(&second));
    assert_eq!(apart(&third.blocks, &second.blocks), 0);

    for (kept, hills) in [(&first, false), (&second, true), (&third, true)] {
        let whole = kept.whole();
        assert_eq!(whole.len(), grid.len());
        assert_eq!(whole.get(&place).unwrap().hills, hills);
        assert!(whole.keys().eq(grid.keys()));
    }
    let whole = third.whole();
    assert!(whole.values().eq(grid.values()));
    assert_eq!(whole.state_id(), grid.state_id());
    assert_eq!(whole.stamps(), grid.stamps());
    // What is written from here on can be told, and nothing from before.
    let mut played = whole.clone();
    played.get_mut(&place).unwrap().hills = false;
    assert_eq!(played.writes_since(whole.write_chain()), Some(vec![place]));
    assert!(grid.get(&place).unwrap().hills);
}

#[test]
fn a_map_of_another_shape_shares_nothing() {
    let (wide, tall) = (TileGrid::new(40, 20), TileGrid::new(20, 40));
    let first = FoldedGround::of(&wide, None);
    let second = FoldedGround::of(&tall, Some(&first));
    assert!(second.whole().values().eq(tall.values()));
}

#[test]
fn a_kept_memory_shares_the_blocks_it_did_not_change() {
    let grid = TileGrid::new(40, 20);
    let mut memory = remembering(&grid, 400, 3);
    let first = FoldedMemory::of(&memory, &grid, None);
    same_memory(&first.whole(), &memory);
    fn hexes(kept: &FoldedMemory) -> &Blocks<RememberedTile> {
        kept.hexes.as_ref().expect("the memory is of this map")
    }

    // Looked at again and found as it was: only the turn is another.
    let place = grid.tiles.tiles[70].pos;
    memory.mark_seen(place, 4);
    let second = FoldedMemory::of(&memory, &grid, Some(&first));
    assert!(Arc::ptr_eq(hexes(&second), hexes(&first)));
    same_memory(&second.whole(), &memory);
    // Half of it stays in sight, turn after turn: that is nothing new to keep.
    let sights = |memory: &mut TileMemory, turn| {
        let sighted = grid.keys().take(200).copied();
        memory.mark_seen_many(sighted, turn);
    };
    sights(&mut memory, 5);
    let watched = FoldedMemory::of(&memory, &grid, Some(&second));
    sights(&mut memory, 6);
    let watching = FoldedMemory::of(&memory, &grid, Some(&watched));
    assert!(!Arc::ptr_eq(&watched.seen, &second.seen));
    assert!(Arc::ptr_eq(&watching.seen, &watched.seen));
    same_memory(&watching.whole(), &memory);

    // Changed, one of them by becoming the place of a resource.
    let mut hex = memory[&place];
    hex.tile.resource = Some(Name::new("iron"));
    memory.remember(place, hex, 7);
    let fresh = &grid.tiles.tiles[450];
    let hex = RememberedTile {
        tile: *fresh,
        owner: Some(1),
        seen_turn: 0,
    };
    memory.remember(fresh.pos, hex, 7);
    let third = FoldedMemory::of(&memory, &grid, Some(&watching));
    assert_eq!(apart(hexes(&third), hexes(&watching)), 2);
    let whole = third.whole();
    same_memory(&whole, &memory);
    assert!(whole.has_hidden_resource(|name| name.as_str() == "iron"));
    same_memory(&first.whole(), &remembering_again(&first, &grid));
}

/// The memory `first` was folded from, made once more under the same number.
fn remembering_again(first: &FoldedMemory, grid: &TileGrid) -> TileMemory {
    let mut memory = remembering(grid, 400, 3);
    memory.content_epoch = first.shell.content_epoch;
    memory
}

#[test]
fn a_memory_with_small_changes_laid_over_it_is_folded_whole() {
    let grid = TileGrid::new(40, 20);
    let base = remembering(&grid, 300, 2);
    let mut memory = base.clone();
    for at in [5, 64, 299, 310] {
        let mut hex = RememberedTile {
            tile: grid.tiles.tiles[at],
            owner: Some(2),
            seen_turn: 0,
        };
        hex.tile.hills = true;
        memory.remember_many(vec![(hex.tile.pos, hex)], 9);
    }
    let kept = FoldedMemory::of(&memory, &grid, Some(&FoldedMemory::of(&base, &grid, None)));
    same_memory(&kept.whole(), &memory);
}

#[test]
fn a_memory_of_places_the_map_does_not_have_is_kept_as_it_is() {
    let grid = TileGrid::new(40, 20);
    let memory = remembering(&TileGrid::new(60, 20), 1000, 1);
    let kept = FoldedMemory::of(&memory, &grid, None);
    assert!(kept.hexes.is_none());
    same_memory(&kept.whole(), &memory);
    let none = TileMemory::default();
    assert!(FoldedMemory::of(&none, &grid, Some(&kept))
        .whole()
        .is_empty());
}
