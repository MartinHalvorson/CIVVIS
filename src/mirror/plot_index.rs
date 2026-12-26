//! Direct access to known plots without copying their strings on every board.
//!
//! The decision worker reads the same ground many times. Its next board
//! starts with a clone of the accumulated snapshot and often changes only
//! a few plots. Share that layout until a new coordinate is seen, and share
//! the plots until replaced or edited. Ordered scans still follow (x, y).
use super::Plot;
use std::collections::BTreeMap;
use std::sync::Arc;

type Pos = (i32, i32);

#[derive(Clone, Debug, Default)]
pub(super) struct PlotIndex {
    layout: Arc<Layout>,
    plots: Arc<Vec<Arc<Plot>>>,
}

#[derive(Clone, Debug, Default)]
struct Layout {
    ordered: BTreeMap<Pos, usize>,
    // One-based. Zero and an unallocated slot both mean unknown ground.
    slots: Vec<usize>,
}

// Bound the cost of a sparse or malformed export independently of its
// advertised dimensions. Larger maps use the same ordered lookup as before
// for coordinates beyond this rectangle. Never wrap one row into another.
fn slot((x, y): Pos) -> Option<usize> {
    if (0..256).contains(&x) && (0..128).contains(&y) {
        Some(x as usize * 128 + y as usize)
    } else {
        None
    }
}

impl PlotIndex {
    fn index(&self, pos: Pos) -> Option<usize> {
        match slot(pos) {
            Some(i) => self.layout.slots.get(i)?.checked_sub(1),
            None => self.layout.ordered.get(&pos).copied(),
        }
    }

    pub(super) fn insert(&mut self, pos: Pos, plot: Plot) {
        if let Some(i) = self.index(pos) {
            Arc::make_mut(&mut self.plots)[i] = Arc::new(plot);
            return;
        }
        let index = self.plots.len();
        let layout = Arc::make_mut(&mut self.layout);
        layout.ordered.insert(pos, index);
        if let Some(i) = slot(pos) {
            if i >= layout.slots.len() {
                layout.slots.resize(i + 1, 0);
            }
            layout.slots[i] = index + 1;
        }
        Arc::make_mut(&mut self.plots).push(Arc::new(plot));
    }

    pub(super) fn contains_key(&self, pos: &Pos) -> bool {
        self.index(*pos).is_some()
    }

    pub(super) fn get(&self, pos: &Pos) -> Option<&Plot> {
        Some(&self.plots[self.index(*pos)?])
    }

    pub(super) fn get_mut(&mut self, pos: &Pos) -> Option<&mut Plot> {
        let i = self.index(*pos)?;
        Some(Arc::make_mut(&mut Arc::make_mut(&mut self.plots)[i]))
    }

    pub(super) fn keys(&self) -> impl Iterator<Item = &Pos> {
        self.layout.ordered.keys()
    }

    pub(super) fn len(&self) -> usize {
        self.plots.len()
    }

    pub(super) fn values(&self) -> impl Iterator<Item = &Plot> {
        self.layout.ordered.values().map(|&i| &*self.plots[i])
    }
}

// Fixtures can also hide a plot or change every plot on a copied board.
// A real export never forgets ground once revealed.
#[cfg(test)]
impl PlotIndex {
    pub(super) fn remove(&mut self, pos: &Pos) {
        let mut kept = Self::default();
        for (&key, plot) in self.keys().zip(self.values()) {
            if key != *pos {
                kept.insert(key, plot.clone());
            }
        }
        *self = kept;
    }

    pub(super) fn values_mut(&mut self) -> impl Iterator<Item = &mut Plot> {
        Arc::make_mut(&mut self.plots).iter_mut().map(Arc::make_mut)
    }
}

#[cfg(test)]
impl std::ops::Index<&Pos> for PlotIndex {
    type Output = Plot;

    fn index(&self, pos: &Pos) -> &Plot {
        self.get(pos).expect("revealed plot in fixture")
    }
}

#[cfg(test)]
mod tests;
