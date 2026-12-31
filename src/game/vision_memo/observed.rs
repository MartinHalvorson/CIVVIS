//! The plots the host reported in sight, in the mirrored seat's stamp and frame.
use super::{vision_key, vision_key_iter, Arc, BTreeSet, Game, Pos, TileBits};
use crate::world::TileGridWeak;
use std::cell::RefCell;
use std::sync::Weak;

/// Add the plots the host reported in sight to a stamp.
#[inline]
pub(super) fn extend(start: u64, observed: &Arc<BTreeSet<Pos>>) -> u64 {
    if observed.is_empty() {
        return start;
    }
    vision_key(&[start, digest(observed)])
}

/// One number for all these plots.
fn fold(observed: &BTreeSet<Pos>) -> u64 {
    vision_key_iter(
        observed
            .iter()
            .map(|&(q, r)| u64::from(q as u32) | u64::from(r as u32) << 32),
    )
}

/// [`fold`], kept for the set it was last asked of. A single frame asks
/// hundreds of times about the same thousand plots, with other units standing
/// in front of them each time, and the Workshop runs these 64-bit operations
/// in Lua.
fn digest(observed: &Arc<BTreeSet<Pos>>) -> u64 {
    #[derive(Default)]
    struct Last {
        plots: Weak<BTreeSet<Pos>>,
        digest: u64,
    }

    thread_local! {
        static LAST: RefCell<Last> = RefCell::default();
    }
    LAST.with_borrow_mut(|last| {
        // This is an immutable set. A weak handle prevents address reuse
        // and Arc::get_mut. Arc::make_mut copies the data or dissociates
        // this handle before a writer gets it. Keep no old board alive.
        if last.plots.as_ptr() != Arc::as_ptr(observed) {
            *last = Last {
                plots: Arc::downgrade(observed),
                digest: fold(observed),
            };
        }
        last.digest
    })
}

impl Game {
    /// Each move can change the army's sight while leaving the same host
    /// plots to add to it. Keep just those plots, in this grid's tile order.
    pub(in crate::game) fn add_host_sight(&self, visible: &mut TileBits) {
        struct Projection {
            plots: Weak<BTreeSet<Pos>>,
            grid: TileGridWeak,
            bits: TileBits,
        }
        thread_local! {
            static LAST: RefCell<Option<Projection>> = const { RefCell::new(None) };
        }
        let plots = &self.host_observed;
        let grid = &self.map.tiles;
        LAST.with_borrow_mut(|last| {
            // The weak handle has the same guarantee as in digest. The grid
            // token also rules out a different map with the same tile count.
            if let Some(held) = last {
                if held.plots.as_ptr() == Arc::as_ptr(plots) && held.grid.matches(grid) {
                    visible.union_with(&held.bits);
                    return;
                }
            }
            let mut bits = TileBits::with_capacity(grid.len());
            for &pos in plots.iter() {
                if let Some(index) = grid.index_of(pos) {
                    bits.insert(index);
                }
            }
            visible.union_with(&bits);
            *last = Some(Projection {
                plots: Arc::downgrade(plots),
                grid: grid.weak_token(),
                bits,
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let weak = Arc::downgrade(&game.host_observed);
        drop(game);
        assert!(weak.upgrade().is_none());
    }

    #[test]
    fn one_set_has_one_digest_and_every_start_its_own_stamp() {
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
        assert_eq!(extend(51, &first), 51);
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
