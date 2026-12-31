//! Direct access to known plots without copying their strings on every board.
//!
//! The decision worker reads the same ground many times. Its next board
//! starts with a clone of the accumulated snapshot and often changes only
//! a few plots. Share that layout until a new coordinate is seen, and share
//! the plots until replaced or edited. Ordered scans still follow (x, y).
use super::{Plot, Resolved, Vocabulary};
use crate::name::Name;
use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

type Pos = (i32, i32);
/// The turn and the frame a plot's record was written in.
type Stamp = (u32, u32);

#[derive(Clone, Debug, Default)]
pub(super) struct PlotIndex {
    layout: Arc<Layout>,
    // A new board often changes only a handful of plots. When the first
    // change detaches this list, copy one pointer per revealed plot. The
    // stamp and the result of looking up the ground stay with the record.
    plots: Arc<Vec<Arc<Known>>>,
}

/// A plot, and what every board built on this record asks of it again.
#[derive(Clone, Debug)]
pub(super) struct Known {
    plot: Plot,
    written: Stamp,
    ground: OnceLock<Ground>,
}

/// What the host's names for the ground of a plot mean here. None for a name
/// the vocabulary does not hold.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Ground {
    /// And whether it is hilly.
    pub terrain: Option<(Name, bool)>,
    pub feature: Option<Name>,
    pub resource: Option<Name>,
}

impl Ground {
    fn of(plot: &Plot) -> Self {
        fn known<T>(meaning: Resolved<T>) -> Option<T> {
            match meaning {
                Resolved::Known(value) => Some(value),
                Resolved::Excluded(_) | Resolved::Unknown(_) => None,
            }
        }
        let vocab = Vocabulary::embedded();
        Ground {
            terrain: (plot.t.as_deref()).and_then(|name| known(vocab.terrain(name))),
            feature: (plot.f.as_deref()).and_then(|name| known(vocab.feature(name))),
            resource: (plot.r.as_deref()).and_then(|name| known(vocab.resource(name))),
        }
    }
}

impl Known {
    pub(super) fn plot(&self) -> &Plot {
        &self.plot
    }

    /// The turn and the frame its record was written in.
    pub(super) fn written(&self) -> Stamp {
        self.written
    }

    /// Worked out once for the record, whoever asks and on however many boards.
    pub(super) fn ground(&self) -> Ground {
        *self.ground.get_or_init(|| Ground::of(&self.plot))
    }

    fn plot_mut(&mut self) -> &mut Plot {
        self.ground.take();
        &mut self.plot
    }
}

#[derive(Debug, Default)]
struct Layout {
    // One-based. Zero and an unallocated slot both mean unknown ground.
    slots: Vec<usize>,
    /// The plots of coordinates that have no slot.
    outlying: BTreeMap<Pos, usize>,
    /// Every coordinate with its plot, in order. A scan asks for it, and a new
    /// coordinate drops it.
    ordered: OnceLock<Vec<(Pos, usize)>>,
}

const ROWS: usize = 128;
const COLUMNS: i32 = 256;

// Bound the cost of a sparse or malformed export independently of its
// advertised dimensions. Larger maps use an ordered lookup for coordinates
// beyond this rectangle. Never wrap one row into another. A slot's number
// follows the order of the coordinates.
fn slot((x, y): Pos) -> Option<usize> {
    if (0..COLUMNS).contains(&x) && (0..ROWS as i32).contains(&y) {
        Some(x as usize * ROWS + y as usize)
    } else {
        None
    }
}

impl Clone for Layout {
    /// A layout is copied only for a new coordinate, which drops the order.
    fn clone(&self) -> Self {
        Layout {
            slots: self.slots.clone(),
            outlying: self.outlying.clone(),
            ordered: OnceLock::new(),
        }
    }
}

impl Layout {
    fn index(&self, pos: Pos) -> Option<usize> {
        match slot(pos) {
            Some(i) => self.slots.get(i)?.checked_sub(1),
            None => self.outlying.get(&pos).copied(),
        }
    }

    /// All `count` coordinates.
    fn ordered(&self, count: usize) -> &[(Pos, usize)] {
        self.ordered.get_or_init(|| {
            let mut outlying = self.outlying.iter().map(|(&pos, &i)| (pos, i)).peekable();
            let mut places = Vec::with_capacity(count);
            for (slot, &plot) in self.slots.iter().enumerate() {
                let Some(plot) = plot.checked_sub(1) else {
                    continue;
                };
                let pos = ((slot / ROWS) as i32, (slot % ROWS) as i32);
                while let Some(before) = outlying.next_if(|&(other, _)| other < pos) {
                    places.push(before);
                }
                places.push((pos, plot));
            }
            places.extend(outlying);
            places
        })
    }
}

impl PlotIndex {
    pub(super) fn insert(&mut self, pos: Pos, plot: Plot, written: Stamp) {
        let known = Arc::new(Known {
            plot,
            written,
            ground: OnceLock::new(),
        });
        let plots = Arc::make_mut(&mut self.plots);
        if let Some(i) = self.layout.index(pos) {
            plots[i] = known;
            return;
        }
        let index = plots.len();
        plots.push(known);
        let layout = Arc::make_mut(&mut self.layout);
        layout.ordered.take();
        let Some(i) = slot(pos) else {
            layout.outlying.insert(pos, index);
            return;
        };
        if i >= layout.slots.len() {
            layout.slots.resize(i + 1, 0);
        }
        layout.slots[i] = index + 1;
    }

    pub(super) fn contains_key(&self, pos: &Pos) -> bool {
        self.layout.index(*pos).is_some()
    }

    pub(super) fn known(&self, pos: &Pos) -> Option<&Known> {
        Some(&self.plots[self.layout.index(*pos)?])
    }

    fn known_mut(&mut self, pos: &Pos) -> Option<&mut Known> {
        let i = self.layout.index(*pos)?;
        let plots = Arc::make_mut(&mut self.plots);
        Some(Arc::make_mut(&mut plots[i]))
    }

    pub(super) fn get(&self, pos: &Pos) -> Option<&Plot> {
        self.known(pos).map(Known::plot)
    }

    /// The known plots of one row from west to east. A city's owned tiles
    /// follow this order, unlike the column order of a regular index scan.
    pub(super) fn row(&self, y: i32, width: i32) -> impl Iterator<Item = (i32, &Plot)> {
        let columns = if (0..ROWS as i32).contains(&y) {
            width.clamp(0, COLUMNS)
        } else {
            0
        };
        let slots = self.layout.slots.get(y as usize..).unwrap_or_default();
        let inside = slots
            .iter()
            .step_by(ROWS)
            .take(columns as usize)
            .enumerate()
            .filter_map(|(x, &slot)| Some((x as i32, self.plots[slot.checked_sub(1)?].plot())));
        // On a larger map the rest of this row uses the outlying index.
        inside.chain((columns..width).filter_map(move |x| self.get(&(x, y)).map(|plot| (x, plot))))
    }

    pub(super) fn get_mut(&mut self, pos: &Pos) -> Option<&mut Plot> {
        self.known_mut(pos).map(Known::plot_mut)
    }

    pub(super) fn written_mut(&mut self, pos: &Pos) -> Option<&mut Stamp> {
        self.known_mut(pos).map(|known| &mut known.written)
    }

    fn ordered(&self) -> &[(Pos, usize)] {
        self.layout.ordered(self.plots.len())
    }

    pub(super) fn keys(&self) -> impl Iterator<Item = &Pos> {
        self.ordered().iter().map(|(pos, _)| pos)
    }

    pub(super) fn len(&self) -> usize {
        self.plots.len()
    }

    pub(super) fn values(&self) -> impl Iterator<Item = &Plot> {
        self.iter().map(|(_, known)| known.plot())
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = (Pos, &Known)> {
        self.ordered()
            .iter()
            .map(|&(pos, i)| (pos, self.plots[i].as_ref()))
    }

    /// The plots with another record than `before` holds, and the new ones, in order.
    /// `None` when this index did not grow out of that one.
    ///
    /// A record is replaced and never written over while an older index shares it, so
    /// the same record is the same plot.
    pub(super) fn rewritten_since<'a>(&'a self, before: &'a Self) -> Option<Vec<Rewritten<'a>>> {
        let same_places = Arc::ptr_eq(&self.layout, &before.layout);
        if same_places && Arc::ptr_eq(&self.plots, &before.plots) {
            return Some(Vec::new());
        }
        let places = self.ordered();
        if !same_places {
            // An index that grows gives new coordinates new numbers and keeps the rest.
            let stayed = |&&(pos, i): &&(Pos, usize)| before.layout.index(pos) == Some(i);
            if places.iter().filter(stayed).count() != before.len() {
                return None;
            }
        }
        let rewritten = places.iter().filter_map(|&(place, i)| {
            let (now, before) = (&self.plots[i], before.plots.get(i));
            let same = before.is_some_and(|old| Arc::ptr_eq(old, now));
            (!same).then_some(Rewritten {
                place,
                now,
                before: before.map(Arc::as_ref),
            })
        });
        Some(rewritten.collect())
    }
}

/// A plot that got a new record.
pub(super) struct Rewritten<'a> {
    pub place: Pos,
    pub now: &'a Known,
    /// `None` for ground nobody had seen.
    pub before: Option<&'a Known>,
}

// Fixtures can also hide a plot or change every plot on a copied board.
// A real export never forgets ground once revealed.
#[cfg(test)]
impl PlotIndex {
    pub(super) fn remove(&mut self, pos: &Pos) {
        let mut kept = Self::default();
        for (key, known) in self.iter() {
            if key != *pos {
                kept.insert(key, known.plot().clone(), known.written());
            }
        }
        *self = kept;
    }

    pub(super) fn values_mut(&mut self) -> impl Iterator<Item = &mut Plot> {
        Arc::make_mut(&mut self.plots)
            .iter_mut()
            .map(|record| Arc::make_mut(record).plot_mut())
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
