//! Sparse set for the plots read in one immutable query. A citizen plan
//! values every available plot, then the city asks for the worked subset.

use super::Yields;

#[derive(Default)]
pub(in crate::game) struct TileYields {
    active: bool,
    slots: Vec<u32>,
    rows: Vec<(usize, Yields)>,
}

impl TileYields {
    pub(super) fn begin(&mut self) {
        self.active = true;
    }

    pub(in crate::game) fn finish(&mut self) {
        self.active = false;
        self.rows.clear();
    }

    #[inline]
    pub(super) fn get(&self, index: usize) -> Option<Yields> {
        // The slot is only a hint. It may point outside the current rows
        // or into a row now occupied by a completely different plot.
        let slot = *self.slots.get(index)?;
        let &(key, value) = self.rows.get(slot as usize)?;
        (key == index).then_some(value)
    }

    #[inline]
    pub(super) fn keep(&mut self, index: usize, count: usize, value: Yields) {
        if !self.active {
            return;
        }
        if index >= self.slots.len() {
            self.slots.resize(count, u32::MAX);
        }
        self.slots[index] = self.rows.len() as u32;
        self.rows.push((index, value));
    }
}

#[cfg(test)]
mod tests {
    use super::super::*;

    #[test]
    fn tile_yields_require_a_current_row_for_the_same_plot() {
        let mut memo = tile_cache::TileYields::default();
        let first = Yields {
            gold: 2.0,
            ..Yields::default()
        };
        let next = Yields {
            science: 3.0,
            ..Yields::default()
        };
        memo.keep(3, 8, first);
        assert!(memo.get(3).is_none());
        memo.begin();
        memo.keep(3, 8, first);
        assert_eq!(memo.get(3), Some(first));
        memo.finish();
        assert!(memo.get(3).is_none());
        memo.begin();
        memo.keep(4, 8, next);
        assert!(memo.get(3).is_none());
        memo.keep(12, 16, first);
        assert_eq!(memo.get(4), Some(next));
        assert_eq!(memo.get(12), Some(first));
    }

    #[test]
    fn nested_tile_reads_reuse_only_the_current_boards_answers() {
        let mut g = Game::new_full(2, 24, 16, 3_715, 200, 0, false);
        let positions: Vec<_> = g.map.tiles.keys().copied().collect();
        let first = positions[0];
        let cache = |game: &Game| game.query_memo.tile_yields.borrow().rows.len();
        let before: Vec<_> = positions
            .iter()
            .map(|&p| g.modeled_tile_yields(p))
            .collect();
        assert_eq!(cache(&g), 0);
        {
            let _guard = g.query_memo();
            assert_eq!(g.modeled_tile_yields(first), before[0]);
            {
                let _nested = g.query_memo();
                for (&p, &expected) in positions.iter().zip(&before) {
                    assert_eq!(g.modeled_tile_yields(p), expected);
                }
            }
            assert_eq!(cache(&g), positions.len());
            assert_eq!(cache(&g.clone()), 0);
        }
        assert_eq!(cache(&g), 0);
        let pos = positions
            .iter()
            .copied()
            .find(|p| g.modeled_tile_yields(*p).total() > 0.0)
            .unwrap();
        g.map.tiles.get_mut(&pos).unwrap().disaster_food += 4.0;
        let after: Vec<_> = positions
            .iter()
            .map(|&p| g.modeled_tile_yields(p))
            .collect();
        assert_ne!(before, after);
        let _guard = g.query_memo();
        for (&p, &expected) in positions.iter().zip(&after).rev() {
            assert_eq!(g.modeled_tile_yields(p), expected);
        }
    }
}
