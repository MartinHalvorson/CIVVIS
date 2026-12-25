//! Face worlds: a solid whose faces are all the same board.
//!
//! A tetrahedron has four faces and four seats. One face is rolled and the
//! other three are that face again, so every seat opens on the same ground
//! with the same neighbours the same way round, and a new seed is a new board
//! for all four. The solid's edges are where the boards meet, and they are
//! the world's borders: a ridge of mountains or a channel of sea along each,
//! opened by passes.
//!
//! What carries one face onto another is a symmetry of the solid, and a
//! tetrahedron has more than one family of them to choose from. A world draws
//! one ([`Likeness`]):
//!
//! * **Turned.** The three half-turns about the lines through the middles of
//!   opposite edges. Each face is the next one turned over an edge, and within
//!   itself a face is free: no part of it repeats.
//! * **Halved.** Those, and two mirrors. Each face is also its own reflection
//!   down the middle.
//! * **Sixfold.** Every symmetry the solid has. Each face is the same six ways
//!   round its middle, and each edge is a mirror.
//!
//! Unlike a mirror world's, these copies do not all meet without a seam: a
//! half-turn about the middle of an edge lays one face's ground beside the
//! same ground the other way round. The seam is under the border, which is a
//! wall or the sea nearly everywhere, and where a pass crosses it the ground
//! changes as it would at any border.
//!
//! This is the part of [`Symmetry`] that a face world does differently. The
//! copying, the seating and the borders' effect on the ground are the mirror
//! worlds' own.
//!
//! A Tennis Ball's lobes are made one board the same way, by half-turns of a
//! globe, and are held in the same struct: see [`super::lobes`].

use super::*;

/// One symmetry of the solid, as the matrix that moves a point.
pub(super) type Turn = [[f64; 3]; 3];

pub(super) fn turned(turn: &Turn, p: [f64; 3]) -> [f64; 3] {
    [dot(turn[0], p), dot(turn[1], p), dot(turn[2], p)]
}

/// Which tile stands at a point of the world, for points that are tile
/// centres: a turned centre is asked which tile it is. The grid is much finer
/// than the spacing between tiles and coarser than the error in a centre, and
/// a point is looked for in its own bucket and the 26 around it.
pub(super) fn tile_finder(
    sphere: &crate::sphere::Sphere,
) -> impl Fn([f64; 3]) -> Option<Pos> + use<> {
    const GRID: f64 = 1.0e5;
    let key = |p: [f64; 3]| {
        (
            (p[0] * GRID).round() as i64,
            (p[1] * GRID).round() as i64,
            (p[2] * GRID).round() as i64,
        )
    };
    let mut by_place: BTreeMap<(i64, i64, i64), Pos> = BTreeMap::new();
    for cell in sphere.cells() {
        by_place.insert(key(cell.center), cell.pos);
    }
    move |p: [f64; 3]| -> Option<Pos> {
        let (x, y, z) = key(p);
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if let Some(found) = by_place.get(&(x + dx, y + dy, z + dz)) {
                        return Some(*found);
                    }
                }
            }
        }
        None
    }
}

/// Where each symmetry sends each tile. `None` when one of them does not
/// carry the lattice onto itself.
pub(super) fn images_of(
    sphere: &crate::sphere::Sphere,
    turns: &[Turn],
    tile_at: &impl Fn([f64; 3]) -> Option<Pos>,
) -> Option<Vec<BTreeMap<Pos, Pos>>> {
    let mut images = Vec::with_capacity(turns.len());
    for turn in turns {
        let mut image = BTreeMap::new();
        for cell in sphere.cells() {
            image.insert(cell.pos, tile_at(turned(turn, cell.center))?);
        }
        images.push(image);
    }
    Some(images)
}

/// How much nearer the seed a tile of [`Faces::home`] counts as being: more
/// than any two points of a unit sphere can differ by.
const AT_HOME: f64 = 4.0;

/// How alike the faces are, beyond being the same board.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::mapgen) enum Likeness {
    Turned,
    Halved,
    Sixfold,
}

/// Every symmetry of a likeness, the identity first.
///
/// The tetrahedron's corners are every other corner of a cube
/// (`sphere::tetrahedron`), so its symmetries are the ways of reordering the
/// three axes together with turning an even number of them round. Leaving the
/// axes in order gives the three half-turns; also swapping the first two gives
/// the mirrors through the two polar edges; every order gives them all.
fn group(likeness: Likeness) -> Vec<Turn> {
    const FLIPS: [[f64; 3]; 4] = [
        [1.0, 1.0, 1.0],
        [1.0, -1.0, -1.0],
        [-1.0, 1.0, -1.0],
        [-1.0, -1.0, 1.0],
    ];
    let orders: &[[usize; 3]] = match likeness {
        Likeness::Turned => &[[0, 1, 2]],
        Likeness::Halved => &[[0, 1, 2], [1, 0, 2]],
        Likeness::Sixfold => &[
            [0, 1, 2],
            [1, 0, 2],
            [0, 2, 1],
            [2, 1, 0],
            [1, 2, 0],
            [2, 0, 1],
        ],
    };
    let mut out = Vec::with_capacity(orders.len() * FLIPS.len());
    for order in orders {
        for flip in FLIPS {
            let mut turn = [[0.0; 3]; 3];
            for row in 0..3 {
                turn[row][order[row]] = flip[row];
            }
            out.push(turn);
        }
    }
    out
}

/// One stretch of an edge's border, read outward from the middle of the edge.
pub(super) struct EdgePlan {
    /// The passes, as how far from the middle of the edge each is centred and
    /// half its width, in tiles.
    passes: Vec<(f64, f64)>,
    /// What stands outward of each pass, as far as the next.
    walls: Vec<Wall>,
}

impl EdgePlan {
    fn pass_at(&self, out: f64) -> bool {
        self.passes
            .iter()
            .any(|(middle, half)| (out - middle).abs() <= *half + 1.0e-6)
    }

    fn wall_at(&self, out: f64) -> Wall {
        self.passes
            .iter()
            .zip(&self.walls)
            .rfind(|((middle, _), _)| *middle <= out)
            .map_or(Wall::Ridge, |(_, wall)| *wall)
    }
}

/// What a face world knows beyond its tiles' copies.
pub(in crate::mapgen) struct Faces {
    pub(in crate::mapgen) likeness: Likeness,
    /// Every symmetry but the identity.
    pub(super) turns: Vec<Turn>,
    /// Where each of those sends each tile.
    pub(super) images: Vec<BTreeMap<Pos, Pos>>,
    /// The kept board is the ground nearer this point than any copy of it.
    pub(super) seed: [f64; 3],
    /// Tiles that are the kept board wherever the seed is. A tetrahedron
    /// names none: its boards are its faces, which nearness to the seed
    /// already tells apart. A lobe is not the ground nearest any one point,
    /// so a lobe world names the half-lobe it keeps.
    pub(super) home: BTreeSet<Pos>,
    /// The tiles along the borders: which border each is on and how far from
    /// the middle of it, in tiles. On a tetrahedron the borders are the
    /// solid's edges, and a corner of the solid is on three.
    pub(super) on_edge: BTreeMap<Pos, Vec<(usize, f64)>>,
    /// Steps from each tile to the nearest border, or to the sea a lobe
    /// world's boards are also bounded by.
    pub(super) off_edge: BTreeMap<Pos, i32>,
    /// The deepest any tile stands inside a board.
    pub(super) depth: i32,
    /// Which borders are the same border to this world's symmetries.
    pub(super) edge_class: Vec<usize>,
    /// The tile at the very middle of each face, where the lattice has one.
    pub(super) middles: Vec<Pos>,
    /// How far a border runs from its middle to its end, in tiles.
    pub(super) reach: f64,
    /// Water that is part of the world's design and not its border: the seam
    /// between a Tennis Ball's lobes. A tetrahedron has none.
    pub(super) sea: BTreeSet<Pos>,
    /// A continent world's continents and islands. No other world has any.
    pub(in crate::mapgen) layout: Option<super::continents::Layout>,
}

/// Steps from a set of tiles to every tile, by a flood from all of them at
/// once, and the furthest it reached.
pub(super) fn steps_from(
    wm: &WorldMap,
    from: impl Iterator<Item = Pos>,
) -> (BTreeMap<Pos, i32>, i32) {
    let mut off: BTreeMap<Pos, i32> = BTreeMap::new();
    let mut frontier: Vec<Pos> = Vec::new();
    for pos in from {
        if off.insert(pos, 0).is_none() {
            frontier.push(pos);
        }
    }
    let mut depth = 0;
    while !frontier.is_empty() {
        let mut next = Vec::new();
        for pos in frontier {
            for neighbor in wm.neighbors(pos) {
                if let std::collections::btree_map::Entry::Vacant(slot) = off.entry(neighbor) {
                    slot.insert(depth + 1);
                    next.push(neighbor);
                }
            }
        }
        if !next.is_empty() {
            depth += 1;
        }
        frontier = next;
    }
    (off, depth)
}

impl Faces {
    /// Work out a face world on a tetrahedron. `None` on any other shape.
    /// Draws the likeness from `rng`.
    pub(super) fn of(wm: &WorldMap, rng: &mut Rng) -> Option<Faces> {
        let n = wm.sphere()?.frequency();
        // Sixfold needs a tile at the middle of each face to seat on, which
        // the lattice has when its frequency divides by three.
        let draw = rng.below(10);
        let likeness = match draw {
            0..=4 => Likeness::Turned,
            8..=9 if n % 3 == 0 => Likeness::Sixfold,
            _ => Likeness::Halved,
        };
        Faces::with(wm, likeness)
    }

    /// The face world of one likeness. `None` on any shape but a tetrahedron.
    pub(super) fn with(wm: &WorldMap, likeness: Likeness) -> Option<Faces> {
        let sphere = wm.sphere()?;
        if sphere.solid() != crate::sphere::Solid::Tetrahedron {
            return None;
        }
        let n = sphere.frequency();

        let tile_at = tile_finder(sphere);
        let turns: Vec<Turn> = group(likeness).into_iter().skip(1).collect();
        let images = images_of(sphere, &turns, &tile_at)?;

        let corners = crate::sphere::Solid::Tetrahedron.vertices();
        let normals = crate::sphere::Solid::Tetrahedron.faces();
        // The first face, nudged off its middle toward one of its corners
        // more than another. Dead on the middle, a tile on an edge and its
        // copy further along the same edge would be exactly as near, and
        // which of the two was kept would be decided by the last bit of a
        // sum, tile by tile. The nudge is far smaller than a tile and decides
        // it one way for the whole of an edge's half.
        let seed = normalize([
            normals[0][0]
                + 1.0e-3 * (0.3 * corners[1][0] + 0.5 * corners[2][0] + 0.2 * corners[3][0]),
            normals[0][1]
                + 1.0e-3 * (0.3 * corners[1][1] + 0.5 * corners[2][1] + 0.2 * corners[3][1]),
            normals[0][2]
                + 1.0e-3 * (0.3 * corners[1][2] + 0.5 * corners[2][2] + 0.2 * corners[3][2]),
        ]);

        // The solid's six edges, and the tiles strung along each.
        let mut edges: Vec<(usize, usize)> = Vec::new();
        for a in 0..corners.len() {
            for b in a + 1..corners.len() {
                edges.push((a, b));
            }
        }
        let between = angle(corners[0], corners[1]);
        let mut on_edge: BTreeMap<Pos, Vec<(usize, f64)>> = BTreeMap::new();
        for (index, (a, b)) in edges.iter().enumerate() {
            let pole = normalize(cross(corners[*a], corners[*b]));
            let middle = [
                corners[*a][0] + corners[*b][0],
                corners[*a][1] + corners[*b][1],
                corners[*a][2] + corners[*b][2],
            ];
            for cell in sphere.cells() {
                if dot(cell.center, pole).abs() > 1.0e-9 || dot(cell.center, middle) <= 0.0 {
                    continue;
                }
                let along = (angle(corners[*a], cell.center) / between * n as f64).round();
                on_edge
                    .entry(cell.pos)
                    .or_default()
                    .push((index, (along - n as f64 / 2.0).abs()));
            }
        }
        // Which edges a symmetry carries onto each other.
        let corner_after = |turn: &Turn, corner: usize| -> usize {
            let moved = turned(turn, corners[corner]);
            (0..corners.len())
                .max_by(|a, b| {
                    dot(moved, corners[*a])
                        .partial_cmp(&dot(moved, corners[*b]))
                        .unwrap()
                })
                .unwrap()
        };
        let mut edge_class: Vec<usize> = (0..edges.len()).collect();
        for (index, (a, b)) in edges.iter().enumerate() {
            for turn in &turns {
                let (moved_a, moved_b) = (corner_after(turn, *a), corner_after(turn, *b));
                let moved = (moved_a.min(moved_b), moved_a.max(moved_b));
                let other = edges.iter().position(|edge| *edge == moved).unwrap();
                edge_class[index] = edge_class[index].min(other);
            }
        }

        let (off_edge, depth) = steps_from(wm, on_edge.keys().copied());

        let middles = normals
            .iter()
            .filter_map(|normal| tile_at(*normal))
            .collect();
        Some(Faces {
            likeness,
            turns,
            images,
            seed,
            home: BTreeSet::new(),
            on_edge,
            off_edge,
            depth,
            edge_class,
            middles,
            reach: n as f64 / 2.0,
            sea: BTreeSet::new(),
            layout: None,
        })
    }

    /// How many boards the world could be made from: one for each symmetry.
    pub(super) fn boards(&self) -> usize {
        self.turns.len() + 1
    }

    /// The same world keeping another board: the one this world's `board`th
    /// symmetry carries the first onto.
    pub(super) fn keeping(&self, board: usize) -> Faces {
        Faces {
            likeness: self.likeness,
            turns: self.turns.clone(),
            images: self.images.clone(),
            seed: match board.checked_sub(1) {
                Some(index) => turned(&self.turns[index], self.seed),
                None => self.seed,
            },
            home: match board.checked_sub(1) {
                Some(index) => self
                    .home
                    .iter()
                    .map(|pos| self.images[index][pos])
                    .collect(),
                None => self.home.clone(),
            },
            on_edge: self.on_edge.clone(),
            off_edge: self.off_edge.clone(),
            depth: self.depth,
            edge_class: self.edge_class.clone(),
            middles: self.middles.clone(),
            reach: self.reach,
            sea: self.sea.clone(),
            // Every copy of a continent is a continent, and of an island an
            // island, so the layout is the same whichever board is kept.
            layout: self.layout.clone(),
        }
    }

    /// How near the seed a tile counts as being: how near it is, and nearer
    /// than anything else if it is one of the tiles the board is named by.
    fn near(&self, center: [f64; 3], pos: Pos) -> f64 {
        dot(center, self.seed)
            + if self.home.contains(&pos) {
                AT_HOME
            } else {
                0.0
            }
    }

    /// Every tile a tile is copied onto, itself first, each once.
    pub(super) fn copies(&self, pos: Pos) -> Vec<Pos> {
        let mut out = vec![pos];
        for image in &self.images {
            let copy = image[&pos];
            if !out.contains(&copy) {
                out.push(copy);
            }
        }
        out
    }

    /// Every pair an edge between two tiles is copied onto, itself first.
    pub(super) fn edge_copies(&self, a: Pos, b: Pos) -> Vec<(Pos, Pos)> {
        let mut out = vec![(a, b)];
        out.extend(self.images.iter().map(|image| (image[&a], image[&b])));
        out
    }

    /// The tile of the kept board each tile is a copy of: of all a tile's
    /// copies, the one nearest the seed.
    pub(super) fn sources(&self, sphere: &crate::sphere::Sphere) -> Option<BTreeMap<Pos, Pos>> {
        let mut source = BTreeMap::new();
        for cell in sphere.cells() {
            let mut best = (self.near(cell.center, cell.pos), cell.pos);
            for image in &self.images {
                let copy = image[&cell.pos];
                let near = self.near(sphere.center(copy)?, copy);
                if near > best.0 + 1.0e-12 || ((near - best.0).abs() <= 1.0e-12 && copy < best.1) {
                    best = (near, copy);
                }
            }
            source.insert(cell.pos, best.1);
        }
        Some(source)
    }

    /// Whether the edge between two tiles belongs to the kept board: whether
    /// its middle is as near the seed as any copy of it is.
    pub(super) fn keeps_edge(&self, sphere: &crate::sphere::Sphere, a: Pos, b: Pos) -> bool {
        let near = |a: Pos, b: Pos| -> f64 {
            match (sphere.center(a), sphere.center(b)) {
                (Some(here), Some(there)) => self.near(here, a) + self.near(there, b),
                _ => f64::MIN,
            }
        };
        let own = near(a, b);
        self.images
            .iter()
            .all(|image| near(image[&a], image[&b]) <= own + 1.0e-12)
    }

    /// How far a tile stands from the nearest edge of the solid, in tiles.
    pub(super) fn off_border(&self, pos: Pos) -> f64 {
        self.off_edge.get(&pos).copied().unwrap_or(0) as f64
    }

    /// Whether a tile of the kept board is where the layout wants the first
    /// capital: about the middle of its face, and somewhere its copies are
    /// one to a face. A free face has such tiles everywhere; a halved one
    /// has them down its middle line; a sixfold one has the one tile at its
    /// very middle.
    pub(super) fn first_seat_fits(&self, pos: Pos) -> bool {
        if let Some(layout) = &self.layout {
            // A continent world says where itself: about the middle of a
            // continent, as near one neighbour as another.
            return layout.heart.contains(&pos);
        }
        let slack = (self.depth / 3).max(2);
        self.off_edge.get(&pos).copied().unwrap_or(0) >= self.depth - slack
            && self.copies(pos).len() == 4
    }

    /// Lay the borders out along the solid's edges.
    ///
    /// Every edge of one class has the same border, and a border is the same
    /// read from either end, so the plan is already what its copies would
    /// make of it. A pass always stands at the middle of an edge: it is the
    /// one place on an edge that a single city-state can be equally near to
    /// everyone who can reach it.
    pub(super) fn barrier(&self, wm: &WorldMap, rng: &mut Rng) -> Barrier {
        let mut barrier = Barrier {
            ridge: BTreeSet::new(),
            water: BTreeSet::new(),
            open: BTreeSet::new(),
            ground: BTreeSet::new(),
        };
        let Some(sphere) = wm.sphere() else {
            return barrier;
        };
        let half = self.reach;
        // One world in four is a world of channels: every border is sea and
        // the passes are the land bridges across it.
        let channels = rng.below(4) == 0;
        let mut classes: Vec<usize> = self.edge_class.clone();
        classes.sort();
        classes.dedup();
        let mut plans: BTreeMap<usize, EdgePlan> = BTreeMap::new();
        for class in classes {
            let mut passes = vec![(0.0, 2.0)];
            // Further passes every twelve to eighteen tiles, kept clear of
            // the corners, where three borders meet.
            let mut middle = 10.0 + rng.below(6) as f64;
            while middle + 2.0 <= half - 4.0 {
                passes.push((middle, 1.0 + rng.below(2) as f64));
                middle += 12.0 + rng.below(7) as f64;
            }
            let walls = passes
                .iter()
                .map(|_| {
                    if channels || rng.chance(0.35) {
                        Wall::Water
                    } else {
                        Wall::Ridge
                    }
                })
                .collect();
            plans.insert(class, EdgePlan { passes, walls });
        }

        // What each tile of an edge is: a pass, or the wall standing there.
        let mut line: BTreeMap<Pos, Option<Wall>> = BTreeMap::new();
        for (pos, edges) in &self.on_edge {
            if edges.len() > 1 {
                // A corner of the solid, which the generator leaves under
                // water as it does a globe's pentagons.
                continue;
            }
            let (edge, out) = edges[0];
            let plan = &plans[&self.edge_class[edge]];
            line.insert(
                *pos,
                if plan.pass_at(out) {
                    None
                } else {
                    Some(plan.wall_at(out))
                },
            );
        }
        for (pos, role) in &line {
            match role {
                None => {
                    barrier.open.insert(*pos);
                }
                Some(Wall::Ridge) => {
                    barrier.ridge.insert(*pos);
                }
                Some(Wall::Water) => {
                    barrier.water.insert(*pos);
                }
            }
        }
        // The tiles beside the line: a pass is kept open a tile either side
        // as well, and a sea border is a channel three tiles across.
        for cell in sphere.cells() {
            if self.off_edge.get(&cell.pos) != Some(&1) {
                continue;
            }
            let beside: Vec<Option<Wall>> = wm
                .neighbors(cell.pos)
                .into_iter()
                .filter_map(|neighbor| line.get(&neighbor).copied())
                .collect();
            if beside.contains(&None) {
                barrier.open.insert(cell.pos);
            } else if beside.contains(&Some(Wall::Water)) {
                barrier.water.insert(cell.pos);
            }
        }
        // A sixfold world seats its capitals on the one tile at the middle of
        // each face, so that tile is ground whatever was rolled there.
        if self.likeness == Likeness::Sixfold {
            barrier.open.extend(self.middles.iter().copied());
        }
        // A pass is a pass only if it is ground.
        barrier.ground = barrier.open.clone();
        // A lobe world's seam is sea whatever was rolled there.
        barrier.water.extend(self.sea.iter().copied());
        // And a continent world's islands are ground whatever was.
        if let Some(layout) = &self.layout {
            barrier.ground.extend(layout.islands());
        }
        barrier
    }
}

#[cfg(test)]
#[path = "faces_tests.rs"]
mod tests;
