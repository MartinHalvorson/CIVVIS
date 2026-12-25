//! A list that lives on the stack until it outgrows its room.
//!
//! The engine asks many small questions a turn ("which of these resources has this seat
//! not unlocked?") whose answer is a handful of `Copy` values, and an allocation each
//! would show in a game's time. A [`SmallList`] keeps up to `N` of them in place and moves
//! to a `Vec` when one more arrives, so a caller never has to handle the two cases itself.
//!
//! It is a slice to read: `len`, `iter`, `contains`, `sort_unstable`, `list[i]`.

use std::ops::{Deref, DerefMut};

#[derive(Clone, Debug)]
pub struct SmallList<T, const N: usize> {
    /// The values while there are at most `N`; the rest of the room holds a filler.
    room: [T; N],
    len: usize,
    /// All the values once there are more than `N`.
    spilled: Vec<T>,
}

impl<T: Copy, const N: usize> SmallList<T, N> {
    /// An empty list. `filler` is any value of the type: it holds the unused room and is
    /// never read.
    #[inline]
    pub fn new(filler: T) -> Self {
        Self {
            room: [filler; N],
            len: 0,
            spilled: Vec::new(),
        }
    }

    /// The values of `values`; `filler` as in [`SmallList::new`].
    #[inline]
    pub fn of(filler: T, values: &[T]) -> Self {
        let mut list = Self::new(filler);
        list.len = values.len();
        if let Some(room) = list.room.get_mut(..values.len()) {
            room.copy_from_slice(values);
        } else {
            list.spilled = values.to_vec();
        }
        list
    }

    /// `len` copies of `value`, to be written by index.
    #[inline]
    pub fn filled(value: T, len: usize) -> Self {
        Self {
            room: [value; N],
            len,
            spilled: if len > N {
                vec![value; len]
            } else {
                Vec::new()
            },
        }
    }

    #[inline]
    pub fn push(&mut self, value: T) {
        if self.len < N {
            self.room[self.len] = value;
        } else {
            self.spill(value);
        }
        self.len += 1;
    }

    #[cold]
    fn spill(&mut self, value: T) {
        if self.len == N {
            self.spilled.extend_from_slice(&self.room);
        }
        self.spilled.push(value);
    }

    /// Adds `value` unless the list has it. Whether it was added.
    #[inline]
    pub fn push_new(&mut self, value: T) -> bool
    where
        T: PartialEq,
    {
        let new = !self.contains(&value);
        if new {
            self.push(value);
        }
        new
    }
}

impl<T: Copy + Default, const N: usize> Default for SmallList<T, N> {
    fn default() -> Self {
        Self::new(T::default())
    }
}

impl<T: Copy, const N: usize> Extend<T> for SmallList<T, N> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, values: I) {
        for value in values {
            self.push(value);
        }
    }
}

impl<T, const N: usize> Deref for SmallList<T, N> {
    type Target = [T];

    #[inline]
    fn deref(&self) -> &[T] {
        if self.len <= N {
            &self.room[..self.len]
        } else {
            &self.spilled
        }
    }
}

impl<T, const N: usize> DerefMut for SmallList<T, N> {
    #[inline]
    fn deref_mut(&mut self) -> &mut [T] {
        if self.len <= N {
            &mut self.room[..self.len]
        } else {
            &mut self.spilled
        }
    }
}

impl<'a, T, const N: usize> IntoIterator for &'a SmallList<T, N> {
    type Item = &'a T;
    type IntoIter = std::slice::Iter<'a, T>;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_reads_like_a_vec_below_at_and_past_its_room() {
        let mut list = SmallList::<u32, 4>::new(99);
        let mut vec = Vec::new();
        assert!(list.is_empty());
        for value in [7, 3, 9, 1, 5, 3, 8, 2, 6] {
            list.push(value);
            vec.push(value);
            assert_eq!(&list[..], &vec[..]);
            assert_eq!(list.spilled.is_empty(), vec.len() <= 4);
            assert!(!list.contains(&99), "the filler is not a value");
        }
        list.sort_unstable();
        vec.sort_unstable();
        list[0] = 40;
        vec[0] = 40;
        assert_eq!(&list[..], &vec[..]);
        assert!((&list).into_iter().eq(&vec));
    }

    #[test]
    fn a_filled_list_has_every_place_and_takes_more() {
        for len in [0, 1, 3, 4, 5, 9] {
            let mut list = SmallList::<usize, 4>::filled(6, len);
            assert_eq!(&list[..], &vec![6; len][..]);
            assert_eq!(&SmallList::<usize, 4>::of(1, &list)[..], &list[..]);
            for (i, place) in list.iter_mut().enumerate() {
                *place = i;
            }
            list.extend([70, 71]);
            assert_eq!(list.len(), len + 2);
            assert_eq!(&list[len..], [70, 71]);
            assert!(list[..len].iter().copied().eq(0..len));
        }
    }

    #[test]
    fn a_value_it_has_is_not_added_again() {
        let mut list = SmallList::<u8, 2>::new(0);
        assert_eq!(
            [5, 5, 6, 7, 5, 7].map(|value| list.push_new(value)),
            [true, false, true, true, false, false]
        );
        assert_eq!(&list[..], [5, 6, 7]);
        assert!(list.push_new(0), "the filler was never in the list");
    }
}
