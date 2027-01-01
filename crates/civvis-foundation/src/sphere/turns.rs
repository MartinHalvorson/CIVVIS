//! Every distance on a globe, from a few searches of it.
//!
//! A solid turned onto itself takes each tile to a tile and neighbours to
//! neighbours, so it changes no distance. An icosahedron has 60 such turns
//! and a tetrahedron 12. Tiles that turns take to one another share one row
//! of distances: the site's globe of 3,242 tiles needs 56 searches, and any
//! distance on it is then a few reads.

use super::{Sphere, EMPTY};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

/// What one globe's rows may take. Each is searched for when first asked
/// for, and all of the largest stock globe's come to 56 MB. Only the largest
/// tetrahedron (278 MB) and globes past the size table could ask for more,
/// and those are searched from tile to tile once this is spent.
const ROW_BYTES: usize = 256 * 1024 * 1024;

#[derive(Default)]
pub(super) struct Turns {
    /// Each tile's row in `rows`, and where in `moved` the turn that takes
    /// the tile to that row's own tile begins.
    seats: Vec<(u32, u32)>,
    /// Where each turn takes each tile: one turn after another.
    moved: Vec<u32>,
    /// The tile each row is measured from, and its distances.
    rows: Vec<(u32, OnceLock<Steps>)>,
    /// Bytes in `rows`.
    kept: AtomicUsize,
}

impl Turns {
    /// The turns of a globe, and for each tile one that takes its row's own
    /// tile to it, which is what [`Turns::carried`] wants.
    pub(super) fn of(sphere: &Sphere) -> (Turns, Vec<u32>) {
        let tiles = sphere.len();
        let corners: Vec<usize> = (0..tiles)
            .filter(|tile| sphere.degree[*tile] != 6)
            .collect();
        // Two neighbours tell a turn: no two turns take both where the other
        // does. The first corner and a neighbour of it are asked.
        let asked = (corners[0], sphere.adjacent[corners[0]][0] as usize);
        let known_by = |turn: &[u32]| (turn[asked.0], turn[asked.1]);
        // Two of them make all the others, one after another: a spin about the
        // first corner, and a move of that corner to another. Only these are
        // walked over the globe. (A move to the corner opposite makes too few,
        // and then the next corner out of reach gives one more.)
        let mut moved: Vec<u32> = (0..tiles as u32).collect();
        let mut known = vec![known_by(&moved)];
        let mut makers: Vec<Vec<u32>> = Vec::new();
        for (at, &corner) in corners.iter().enumerate() {
            if at > 0 && known.iter().any(|(image, _)| *image as usize == corner) {
                continue;
            }
            let Some(maker) = turn(sphere, corners[0], corner, usize::from(at == 0)) else {
                continue;
            };
            makers.push(maker);
            let mut next = 0;
            while next < known.len() {
                for maker in &makers {
                    let (a, b) = known[next];
                    let made = (maker[a as usize], maker[b as usize]);
                    if !known.contains(&made) {
                        known.push(made);
                        let from = next * tiles;
                        moved.reserve(tiles);
                        for tile in from..from + tiles {
                            moved.push(maker[moved[tile] as usize]);
                        }
                    }
                }
                next += 1;
            }
        }
        // Where the turn begins that undoes each.
        let undone: Vec<u32> = (known.iter())
            .map(|(a, b)| {
                let back = moved
                    .chunks_exact(tiles)
                    .position(|turn| (turn[*a as usize], turn[*b as usize]) == known[0]);
                (back.expect("what turns a globe is undone by another") * tiles) as u32
            })
            .collect();
        // The first tile of each kind has a row, and the turns take it to all
        // the others of its kind.
        let mut rows: Vec<(u32, OnceLock<Steps>)> = Vec::new();
        let mut seats = vec![(EMPTY, EMPTY); tiles];
        let mut carriers = vec![0; tiles];
        for first in 0..tiles {
            if seats[first].0 != EMPTY {
                continue;
            }
            for (&back, start) in undone.iter().zip((0..).step_by(tiles)) {
                let tile = moved[start + first] as usize;
                seats[tile] = (rows.len() as u32, back.min(seats[tile].1));
                carriers[tile] = start as u32;
            }
            rows.push((first as u32, OnceLock::new()));
        }
        let turns = Turns {
            seats,
            moved,
            rows,
            kept: AtomicUsize::new(0),
        };
        (turns, carriers)
    }

    /// The tiles that have a row of their own, in the order of the rows.
    pub(super) fn firsts(&self) -> impl Iterator<Item = u32> + '_ {
        self.rows.iter().map(|(first, _)| *first)
    }

    /// Which row is a tile's, and where the turn that begins at `carrier`
    /// takes each tile.
    pub(super) fn carried(&self, tile: usize, carrier: u32) -> (usize, &[u32]) {
        let start = carrier as usize;
        (
            self.seats[tile].0 as usize,
            &self.moved[start..start + self.seats.len()],
        )
    }

    /// Steps from one tile to another; `None` until `from` has its row.
    #[inline(always)]
    pub(super) fn steps(&self, from: u32, to: u32) -> Option<u16> {
        let (row, start) = self.seats[from as usize];
        let steps = self.rows[row as usize].1.get()?;
        Some(steps.at(self.moved[start as usize + to as usize]))
    }

    /// The same, `from`'s row searched for first. Without room for one, `to`'s
    /// will do; `None` when neither has any.
    pub(super) fn first_steps(&self, sphere: &Sphere, from: u32, to: u32) -> Option<u16> {
        match self.row(sphere, from) {
            Some(row) => Some(row.at(to)),
            None => self.row(sphere, to).map(|row| row.at(from)),
        }
    }

    /// Every distance from `from`; `None` when there is no room for a row.
    #[inline]
    pub(super) fn row<'a>(&'a self, sphere: &Sphere, from: u32) -> Option<TurnedRow<'a>> {
        let (row, start) = self.seats[from as usize];
        let steps = match self.rows[row as usize].1.get() {
            Some(steps) => steps,
            None => self.search(sphere, row)?,
        };
        let start = start as usize;
        Some(TurnedRow {
            moved: &self.moved[start..start + self.seats.len()],
            steps,
        })
    }

    #[cold]
    fn search(&self, sphere: &Sphere, row: u32) -> Option<&Steps> {
        if self.kept.load(Ordering::Relaxed) >= ROW_BYTES {
            return None;
        }
        let (first, steps) = &self.rows[row as usize];
        Some(steps.get_or_init(|| {
            let steps = Steps::new(sphere.search_all(*first));
            self.kept.fetch_add(steps.bytes(), Ordering::Relaxed);
            steps
        }))
    }
}

/// One tile's distances: another's, read through a turn.
#[derive(Clone, Copy)]
pub(super) struct TurnedRow<'a> {
    moved: &'a [u32],
    steps: &'a Steps,
}

impl TurnedRow<'_> {
    #[inline]
    pub(super) fn at(&self, to: u32) -> u16 {
        self.steps.at(self.moved[to as usize])
    }
}

/// Stock worlds fit a distance in one byte. Each row is looked through once
/// it is made, so larger worlds stay exact.
enum Steps {
    Short(Box<[u8]>),
    Wide(Box<[u16]>),
}

impl Steps {
    fn new(row: Box<[u16]>) -> Self {
        if row.iter().any(|&steps| steps > u8::MAX as u16) {
            Self::Wide(row)
        } else {
            Self::Short(row.iter().map(|&steps| steps as u8).collect())
        }
    }

    #[inline]
    fn at(&self, tile: u32) -> u16 {
        match self {
            Self::Short(row) => row[tile as usize] as u16,
            Self::Wide(row) => row[tile as usize],
        }
    }

    fn bytes(&self) -> usize {
        match self {
            Self::Short(row) => row.len(),
            Self::Wide(row) => row.len() * 2,
        }
    }
}

/// The turn that takes tile `from` to tile `to`, and the neighbour `from`
/// lists first to the one `to` lists at `spin`: where it takes every tile.
/// Neighbours are listed counter-clockwise, so the rest follows from those
/// two. `None` where the globe does not look alike from the two.
fn turn(sphere: &Sphere, from: usize, to: usize, spin: usize) -> Option<Vec<u32>> {
    let around = |tile: usize| &sphere.adjacent[tile][..sphere.degree[tile] as usize];
    let mut moved = vec![EMPTY; sphere.len()];
    let mut spins = vec![0; sphere.len()];
    moved[from] = to as u32;
    spins[from] = spin;
    let mut open = vec![from];
    while let Some(tile) = open.pop() {
        let image = moved[tile] as usize;
        let (here, there) = (around(tile), around(image));
        if here.len() != there.len() {
            return None;
        }
        for (at, &next) in here.iter().enumerate() {
            let next = next as usize;
            let onto = there[(at + spins[tile]) % there.len()];
            if moved[next] == onto {
                continue;
            }
            if moved[next] != EMPTY {
                return None;
            }
            // Both list the tile just left; how far apart is `next`'s spin.
            let back = |tile: usize, of: usize| around(tile).iter().position(|n| *n as usize == of);
            let sides = around(next).len();
            spins[next] = (back(onto as usize, image)? + sides - back(next, tile)?) % sides;
            moved[next] = onto;
            open.push(next);
        }
    }
    Some(moved)
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use super::*;

    #[test]
    fn a_turned_row_is_the_row_a_search_finds() {
        for (solid, turns, frequencies) in [
            (Solid::Icosahedron, 60, &[1, 2, 3, 5, 8][..]),
            (Solid::Tetrahedron, 12, &[2, 3, 5, 8, 12][..]),
        ] {
            for &frequency in frequencies {
                let globe = lattice(solid, frequency);
                let made = &globe.turns;
                let named = format!("{solid:?} {frequency}");
                assert_eq!(made.moved.len(), turns * globe.len(), "{named}");
                for from in 0..globe.len() as u32 {
                    let row = made.row(&globe, from).unwrap();
                    let turned: Vec<u16> = (0..globe.len() as u32).map(|to| row.at(to)).collect();
                    assert_eq!(turned[..], globe.search_all(from)[..], "{named}, {from}");
                }
            }
        }
    }

    /// The site's globe is searched 56 times, the largest stock one 964.
    #[test]
    fn a_globe_is_searched_once_for_all_the_tiles_a_turn_takes_to_one_another() {
        let globe = build(18);
        assert!(globe.turns.rows.iter().all(|(_, row)| row.get().is_none()));
        assert_eq!((globe.len(), globe.turns.rows.len()), (3_242, 56));
        for to in globe.positions() {
            globe.distance(globe.pos[7], to);
        }
        let made = |globe: &Sphere| {
            let rows = globe.turns.rows.iter();
            rows.filter(|(_, row)| row.get().is_some()).count()
        };
        assert_eq!(made(&globe), 1);
        assert_eq!(globe.turns.kept.load(Ordering::Relaxed), globe.len());
    }

    #[test]
    fn a_globe_with_no_room_for_rows_answers_the_same() {
        let (full, roomy) = (build(9), build(9));
        full.turns.kept.store(ROW_BYTES, Ordering::Relaxed);
        let tiles: Vec<Pos> = roomy.positions().collect();
        for &a in tiles.iter().step_by(37) {
            assert!(full.cached_row_to(a).is_none());
            assert_eq!(full.distance_row(a), roomy.distance_row(a));
            for &b in &tiles {
                assert_eq!(full.distance(a, b), roomy.distance(a, b));
                for cap in [-2, 0, 1, 3, 7, 12, i32::MAX] {
                    assert_eq!(
                        full.distance_capped(a, b, cap),
                        roomy.distance_capped(a, b, cap)
                    );
                }
            }
        }
        // One end's row is enough.
        let row = full.turns.seats[5].0 as usize;
        let (first, steps) = &full.turns.rows[row];
        steps.get_or_init(|| Steps::new(full.search_all(*first)));
        assert_eq!(
            full.turns.first_steps(&full, 400, 5),
            Some(full.search_all(400)[5])
        );
    }

    #[test]
    fn a_row_keeps_the_full_range_of_distances() {
        let short = Steps::new(Box::new([0, 1, 255]));
        assert!(matches!(short, Steps::Short(_)));
        assert_eq!((short.at(2), short.bytes()), (255, 3));
        for steps in [256, u16::MAX] {
            let wide = Steps::new(Box::new([0, steps, 1]));
            assert!(matches!(wide, Steps::Wide(_)));
            assert_eq!((wide.at(1), wide.bytes()), (steps, 6));
        }
    }
}
