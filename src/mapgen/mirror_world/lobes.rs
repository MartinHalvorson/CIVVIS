//! Lobe worlds: a Tennis Ball whose two lobes are the same board.
//!
//! A Tennis Ball is two lobes of ground with a seam of sea between them, and
//! the seam has symmetries of its own: a half-turn about the line through the
//! middles of the two lobes carries each lobe onto itself, end for end, and a
//! half-turn about either of the two lines square to that one, through points
//! of the seam, carries one lobe onto the other. An icosahedron has three
//! half-turn axes square to each other (five such sets), so with the seam laid
//! round one set a globe's lattice has all three half-turns, and each carries
//! every tile onto a tile.
//!
//! So one half of one lobe is rolled and the other three halves are that half
//! again: four boards for four seats, two to a lobe. The boards meet at the
//! seam, which is sea, and across the waist of each lobe, which is this
//! world's border: a ridge or a channel with a pass at its middle, laid out
//! the way a tetrahedron's edges are. A half-turn does not join its copies
//! without a seam the way a mirror does; here that seam is under the border
//! or under the sea.
//!
//! With two seats the pair open on opposite lobes.
//!
//! The mirrors a Tennis Ball seam has do not help. They are at forty-five
//! degrees to the half-turn axes, and no icosahedron has mirrors there.
//!
//! What the world knows is held in a [`Faces`], whose copying, seating and
//! border planning it shares.

use super::faces::{images_of, steps_from, tile_finder, Faces, Likeness, Turn};
use super::*;

/// The frame the seam is drawn in: the two axes that swap the lobes, then the
/// one through the lobes' middles. They are the axes of the box
/// [`Kind::mirrors`] describes, whose faces Mirror Planet's mirrors lie in.
pub(super) fn frame() -> [[f64; 3]; 3] {
    let root5 = 5f64.sqrt();
    let along = normalize([2.0 / root5, 0.0, 1.0 + 1.0 / root5]);
    let across = [along[2], 0.0, -along[0]];
    [across, [0.0, 1.0, 0.0], along]
}

/// The half-turn about a unit axis.
pub(super) fn half_turn(axis: [f64; 3]) -> Turn {
    let mut turn = [[0.0; 3]; 3];
    for (row, line) in turn.iter_mut().enumerate() {
        for (column, entry) in line.iter_mut().enumerate() {
            *entry = 2.0 * axis[row] * axis[column] - if row == column { 1.0 } else { 0.0 };
        }
    }
    turn
}

/// How far a point is on the first lobe's side of the seam's middle line, as
/// an angle of latitude in the seam's own frame.
fn lobe_side(local: [f64; 3]) -> f64 {
    trig::asin(local[2].clamp(-1.0, 1.0))
        - TENNIS_BALL_SEAM_AMPLITUDE * trig::sin(2.0 * trig::atan2(local[1], local[0]))
}

/// How close to zero a tile centre's distance from the plane across a lobe's
/// waist has to be for the tile to be standing on it.
const ON_WAIST: f64 = 1.0e-9;

impl Faces {
    /// Work out a lobe world on a globe. `None` on any other shape.
    pub(super) fn lobes(wm: &WorldMap) -> Option<Faces> {
        let sphere = wm.sphere()?;
        if sphere.solid() != crate::sphere::Solid::Icosahedron {
            return None;
        }
        let frame = frame();
        let local = |p: [f64; 3]| [dot(p, frame[0]), dot(p, frame[1]), dot(p, frame[2])];
        let world = |q: [f64; 3]| {
            [
                q[0] * frame[0][0] + q[1] * frame[1][0] + q[2] * frame[2][0],
                q[0] * frame[0][1] + q[1] * frame[1][1] + q[2] * frame[2][1],
                q[0] * frame[0][2] + q[1] * frame[1][2] + q[2] * frame[2][2],
            ]
        };
        // The lobe-swapping turns first, so two seats are dealt opposite
        // lobes before a third shares one.
        let turns: Vec<Turn> = frame.iter().map(|axis| half_turn(*axis)).collect();
        let tile_at = tile_finder(sphere);
        let images = images_of(sphere, &turns, &tile_at)?;
        let (swap, end_for_end) = (&images[0], &images[2]);
        // Everything below is asked of one tile of each four and answered for
        // all of them, so the world is its own copy before any ground is.
        let head = |pos: Pos| -> Pos {
            images
                .iter()
                .map(|image| image[&pos])
                .fold(pos, |least, copy| least.min(copy))
        };

        let arc = tile_arc(wm);
        let half_width = tennis_ball_gap_tiles(wm) as f64 * arc / 2.0;
        let seam_cutoff = trig::cos(half_width);
        let samples = (std::f64::consts::PI / arc).ceil().clamp(
            TENNIS_BALL_SEAM_MIN_SAMPLES as f64,
            TENNIS_BALL_SEAM_MAX_SAMPLES as f64,
        ) as usize;
        let mut sea: BTreeSet<Pos> = BTreeSet::new();
        for cell in sphere.cells() {
            let point = local(sphere.center(head(cell.pos))?);
            if tennis_ball_seam_proximity(point, samples) >= seam_cutoff {
                sea.insert(cell.pos);
            }
        }

        // The first lobe is fattest where the seam swings deepest the other
        // way, at 135 and 315 degrees of its own longitude, and its waist
        // runs square to that, over the lobe's middle from 45 degrees to 225.
        let root_half = std::f64::consts::FRAC_1_SQRT_2;
        let fat = [-root_half, root_half, 0.0];
        let waist = [root_half, root_half, 0.0];
        let side_of_waist = |q: [f64; 3]| -> i32 {
            let off = dot(q, fat);
            if off.abs() <= ON_WAIST {
                0
            } else if off > 0.0 {
                1
            } else {
                -1
            }
        };
        let mut home: BTreeSet<Pos> = BTreeSet::new();
        let mut line: BTreeMap<Pos, f64> = BTreeMap::new();
        for cell in sphere.cells() {
            let q = local(cell.center);
            if sea.contains(&cell.pos) || lobe_side(q) <= 0.0 {
                continue;
            }
            let side = side_of_waist(q);
            if side > 0 {
                home.insert(cell.pos);
            }
            // The border is one tile thick: the tiles standing on the waist,
            // and of each pair that face each other across it the one on the
            // home side. That is said for one half of the waist's length and
            // turned end for end to give the other, so the two halves of the
            // lobe are walled alike.
            if side < 0 || dot(q, waist) < -ON_WAIST {
                continue;
            }
            let faces_across = side == 0
                || wm.neighbors(cell.pos).into_iter().any(|neighbor| {
                    sphere
                        .center(neighbor)
                        .is_some_and(|there| side_of_waist(local(there)) < 0)
                });
            if faces_across {
                let out = angle(q, [0.0, 0.0, 1.0]) / arc;
                line.insert(cell.pos, out);
                line.insert(end_for_end[&cell.pos], out);
            }
        }
        let mut on_edge: BTreeMap<Pos, Vec<(usize, f64)>> = BTreeMap::new();
        for (pos, out) in &line {
            if sea.contains(pos) {
                continue;
            }
            on_edge.insert(*pos, vec![(0, *out)]);
            on_edge.insert(swap[pos], vec![(1, *out)]);
        }
        let (off_edge, depth) = steps_from(wm, on_edge.keys().chain(sea.iter()).copied());

        // The middle of the kept half-lobe, leaning a little toward one end
        // of the waist so the tiles on the waist are not a tie.
        let (longitude, latitude) = (
            0.75 * std::f64::consts::PI - 0.02,
            (std::f64::consts::FRAC_PI_2 - TENNIS_BALL_SEAM_AMPLITUDE) / 2.0,
        );
        let seed = world([
            trig::cos(latitude) * trig::cos(longitude),
            trig::cos(latitude) * trig::sin(longitude),
            trig::sin(latitude),
        ]);
        Some(Faces {
            likeness: Likeness::Turned,
            turns,
            images,
            seed,
            home,
            on_edge,
            off_edge,
            depth,
            edge_class: vec![0, 0],
            middles: Vec::new(),
            reach: (std::f64::consts::FRAC_PI_2 - TENNIS_BALL_SEAM_AMPLITUDE - half_width) / arc,
            sea,
            layout: None,
        })
    }
}

#[cfg(test)]
#[path = "lobes_tests.rs"]
mod tests;
