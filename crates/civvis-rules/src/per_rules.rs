//! Tables worked out from a ruleset, kept for every copy of it in play.
//!
//! A world has more copies than one. Each major civilization plans on its own,
//! with its own guess at the future technologies it has not been shown
//! (`game/hidden_future_tree.rs`), beside the board's and the plain planning
//! view's. The seats take turns, so a store with room for fewer copies than
//! there are seats never finds the one it is asked for: nine stores of four
//! rebuilt their tables all game long.

use crate::rules::Rules;
use std::cell::RefCell;
use std::sync::{Arc, Weak};

/// Copies of the rules one thread keeps tables for.
const ROOM: usize = 32;

/// One kind of table, for a `thread_local!`. `T` is a shared pointer to it.
pub struct PerRules<T> {
    /// The copy last asked for comes first. The `Weak` keeps its address from
    /// being used again, so an equal address is the same rules.
    kept: RefCell<Vec<(Weak<Rules>, T)>>,
}

impl<T: Clone> Default for PerRules<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Clone> PerRules<T> {
    pub const fn new() -> Self {
        Self {
            kept: RefCell::new(Vec::new()),
        }
    }

    /// The table for `rules`, built the first time it is asked for.
    #[inline]
    pub fn get(&self, rules: &Arc<Rules>, build: impl FnOnce(&Rules) -> T) -> T {
        let mut kept = self.kept.borrow_mut();
        let same = |held: &Weak<Rules>| std::ptr::eq(held.as_ptr(), Arc::as_ptr(rules));
        if let Some(at) = kept.iter().position(|(held, _)| same(held)) {
            kept[..=at].rotate_right(1);
            return kept[0].1.clone();
        }
        drop(kept);
        let table = build(rules);
        let mut kept = self.kept.borrow_mut();
        kept.retain(|(held, _)| held.strong_count() > 0);
        kept.truncate(ROOM - 1);
        kept.insert(0, (Arc::downgrade(rules), table.clone()));
        table
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    #[test]
    fn every_seat_s_copy_keeps_its_table_and_a_dropped_copy_is_forgotten() {
        let store = PerRules::new();
        let built = Cell::new(0);
        let get = |rules: &Arc<Rules>| {
            store.get(rules, |_| {
                built.set(built.get() + 1);
                Rc::new(built.get())
            })
        };
        let copy = |rules: &Arc<Rules>| {
            let mut own = rules.clone();
            Rules::edit(&mut own);
            own
        };
        let seats: Vec<Arc<Rules>> = (0..8).map(|_| copy(&Rules::shared())).collect();
        let first: Vec<i32> = seats.iter().map(|rules| *get(rules)).collect();
        assert_eq!(first, (1..=8).collect::<Vec<_>>());
        for _ in 0..3 {
            let again: Vec<i32> = seats.iter().map(|rules| *get(rules)).collect();
            assert_eq!(again, first, "the seats take turns and none is rebuilt");
        }

        // Changed rules are other rules, whoever held them.
        let mut edited = seats[0].clone();
        Rules::edit(&mut edited).enable_unknown_terrain();
        assert_eq!(*get(&edited), 9);
        assert_eq!(*get(&seats[0]), 1);
        let mut alone = edited;
        Rules::edit(&mut alone).enable_unknown_terrain();
        assert_eq!(*get(&alone), 10);

        drop(seats);
        get(&copy(&alone));
        assert_eq!(store.kept.borrow().len(), 2, "one alive and the new one");
        let many: Vec<_> = (0..ROOM + 3).map(|_| copy(&alone)).collect();
        many.iter().for_each(|rules| drop(get(rules)));
        assert_eq!(store.kept.borrow().len(), ROOM);
    }
}
