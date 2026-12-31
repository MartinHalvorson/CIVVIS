//! The plots the host reported in sight, in the mirrored seat's stamp and frame.
use super::{vision_key, vision_key_iter, Arc, BTreeSet, Game, Pos, TileBits};
use crate::world::TileGrid;
use std::cell::RefCell;
use std::sync::Weak;

#[inline]
pub(super) fn extend(start: u64, plots: &Arc<BTreeSet<Pos>>, grid: &TileGrid) -> u64 {
    if plots.is_empty() {
        return start;
    }
    vision_key(&[start, project(plots, grid, None)])
}

impl Game {
    /// Add just the plots reported by the host to this army's sight.
    pub(in crate::game) fn add_host_sight(&self, visible: &mut TileBits) {
        project(&self.host_observed, &self.map.tiles, Some(visible));
    }
}

/// Each move can change the army's sight while leaving the same thousand
/// host plots to add to it. Read them once for both the stamp and the frame.
fn project(plots: &Arc<BTreeSet<Pos>>, grid: &TileGrid, visible: Option<&mut TileBits>) -> u64 {
    struct Projection {
        plots: Weak<BTreeSet<Pos>>,
        slots: Weak<Vec<u32>>,
        digest: u64,
        bits: TileBits,
    }
    thread_local! {
        static LAST: RefCell<Option<Projection>> = const { RefCell::new(None) };
    }
    LAST.with_borrow_mut(|last| {
        // Weak handles prevent address reuse. Arc::make_mut copies the set
        // or dissociates the handle before a writer gets it. The grid's
        // coordinate index is immutable, replaced in full on a rebuild and
        // shared across tile edits. A sparse save can have different slots.
        let slots = grid.slot_arc();
        let held = match last {
            Some(held)
                if held.plots.as_ptr() == Arc::as_ptr(plots)
                    && held.slots.as_ptr() == Arc::as_ptr(slots) =>
            {
                held
            }
            _ => {
                let mut bits = TileBits::with_capacity(grid.len());
                let digest = vision_key_iter(plots.iter().map(|&(q, r)| {
                    if let Some(index) = grid.index_of((q, r)) {
                        bits.insert(index);
                    }
                    // Include even off-map positions in the stamp, as before.
                    u64::from(q as u32) | u64::from(r as u32) << 32
                }));
                last.insert(Projection {
                    plots: Arc::downgrade(plots),
                    slots: Arc::downgrade(slots),
                    digest,
                    bits,
                })
            }
        };
        if let Some(visible) = visible {
            visible.union_with(&held.bits);
        }
        held.digest
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fold(observed: &BTreeSet<Pos>) -> u64 {
        vision_key_iter(
            observed
                .iter()
                .map(|&(q, r)| u64::from(q as u32) | u64::from(r as u32) << 32),
        )
    }

    #[test]
    fn host_sight_follows_the_plots_and_the_grid_but_never_keeps_the_army() {
        let mut game = Game::new_full(2, 26, 16, 86_014, 100, 0, false);
        let check = |game: &Game, army| {
            let grid = &game.map.tiles;
            let mut actual = TileBits::with_capacity(grid.len());
            actual.insert(army);
            let mut expected = actual.clone();
            for &pos in game.host_observed.iter() {
                if let Some(index) = grid.index_of(pos) {
                    expected.insert(index);
                }
            }
            game.add_host_sight(&mut actual);
            assert_eq!(actual.words(), expected.words());
        };
        game.host_observed = Arc::new(BTreeSet::from([(-2, 6), (1, 2), (18, 0), (90, 0)]));
        check(&game, 0);
        check(&game, 33);
        let grid = Arc::downgrade(game.map.tiles.slot_arc());
        game.map.tiles.get_mut(&(1, 2)).unwrap().pillaged = true;
        check(&game, 17);
        assert_eq!(grid.as_ptr(), Arc::as_ptr(game.map.tiles.slot_arc()));

        let mut branch = game.clone();
        let change = |game: &mut Game, new| {
            let plots = Arc::make_mut(&mut game.host_observed);
            assert!(plots.remove(&(1, 2)));
            assert!(plots.insert(new));
        };
        change(&mut branch, (3, 4));
        check(&branch, 9);
        check(&game, 9);
        change(&mut game, (4, 4));
        check(&game, 9);

        let other = crate::world::TileGrid::new(13, 32);
        assert_eq!(game.map.tiles.len(), other.len());
        game.map.tiles = other;
        check(&game, 7);
        let slots = Arc::downgrade(game.map.tiles.slot_arc());
        let weak = Arc::downgrade(&game.host_observed);
        drop(game);
        assert!(slots.upgrade().is_none());
        assert!(weak.upgrade().is_none());
    }

    #[test]
    fn one_set_has_one_digest_and_every_start_its_own_stamp() {
        let grid = TileGrid::new(8, 8);
        let extend = |seed, seen: &Arc<BTreeSet<Pos>>| super::extend(seed, seen, &grid);
        let seen = Arc::new(BTreeSet::from([(-3, 1), (2, 0), (4, -5)]));
        for seed in [0, 0, u64::MAX, 2, 2] {
            let expected = vision_key(&[seed, fold(&seen)]);
            assert_eq!(extend(seed, &seen), expected);
            assert_eq!(extend(seed, &Arc::clone(&seen)), expected);
            assert_ne!(expected, seed);
            assert_ne!(expected, extend(seed ^ 1, &seen));
        }
        assert_eq!(extend(7, &Arc::default()), 7);
        let weak = Arc::downgrade(&seen);
        drop(seen);
        assert!(weak.upgrade().is_none());
    }

    #[test]
    fn an_independent_board_a_sibling_and_a_sole_writer_cannot_read_the_old_digest() {
        let grid = TileGrid::new(8, 8);
        let digest = |seen: &Arc<BTreeSet<Pos>>| project(seen, &grid, None);
        let mut first = Arc::new(BTreeSet::from([(1, 2)]));
        let old = digest(&first);
        let mut branch = Arc::clone(&first);
        Arc::make_mut(&mut branch).insert((3, 5));
        assert_eq!(digest(&branch), fold(&branch));
        assert_eq!(digest(&first), old);
        let seen = Arc::make_mut(&mut first);
        seen.remove(&(1, 2));
        seen.insert((1, 3));
        assert_ne!(old, fold(&first));
        assert_eq!(digest(&first), fold(&first));
        let other = Arc::new(BTreeSet::from([(0, 4)]));
        assert_eq!(digest(&other), fold(&other));
        Arc::make_mut(&mut first).clear();
        assert_eq!(digest(&first), fold(&first));
        assert_eq!(extend(51, &first, &grid), 51);
    }

    /// A stamp that says "nothing moved" of two different sights hands a seat
    /// the frame of the other. Every single step, swap and lost plot of a
    /// spread of sights is told apart, west and north of the origin too.
    #[test]
    fn nearby_sights_have_different_digests() {
        let mut met = std::collections::HashMap::new();
        for size in 1..7 {
            for q in -6..6 {
                for r in -6..6 {
                    let block: BTreeSet<Pos> = (0..size)
                        .flat_map(|x| (0..size).map(move |y| (q + x, r + y)))
                        .collect();
                    let mut sights = vec![block.clone()];
                    for &gone in &block {
                        let mut fewer = block.clone();
                        fewer.remove(&gone);
                        sights.push(fewer.clone());
                        fewer.insert((gone.0 + 40, gone.1));
                        sights.push(fewer);
                    }
                    for sight in sights {
                        let digest = fold(&sight);
                        let other = met.entry(digest).or_insert_with(|| sight.clone());
                        assert_eq!(*other, sight);
                    }
                }
            }
        }
        assert!(met.len() > 5_000, "{} sights", met.len());
    }
}
