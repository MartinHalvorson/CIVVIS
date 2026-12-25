//! Mirror worlds: one sector of a globe rolled, then reflected onto the rest,
//! so every seat opens on the same ground.
//!
//! A rolled world deals each seat different land, and a result on it measures
//! the deal as much as the play. A mirror world removes the deal. The globe's
//! own lattice has mirror planes (it is an icosahedron's, and keeps all fifteen
//! of them), and a reflection in one of those carries every tile exactly onto a
//! tile. So the generator draws an ordinary world, keeps the part of it on one
//! side of the mirrors, and writes that part's reflection over everything else:
//! terrain, relief, features, resources, rivers and cliffs. A reflection is
//! continuous across its own mirror, so the copies meet without a seam, which a
//! rotation would not give.
//!
//! * [`MapScript::DuelPangaea`] uses one mirror, the meridian plane through an
//!   icosahedron corner. Latitude is unchanged by it, so the world keeps its
//!   real poles and each side holds half of both.
//! * [`MapScript::MirrorPlanet`] uses two mirrors at right angles. They cut the
//!   globe into four lunes round an axis that is not the polar one, so this
//!   world scatters its climates instead of banding them: an ice cap on one
//!   lune's border would otherwise be copied to the middle latitudes of the
//!   next ([`MapScript::scatters_climate`]).
//!
//! The mirrors are also where the seats meet, so they are drawn as the world's
//! borders ([`Barrier`]): a line of mountains or of water along each mirror,
//! opened by a few passes, with spur ranges running in from the pass mouths.
//! That is the whole of the map's design; everything else on it is rolled.
//!
//! Starts are chosen once, in the kept sector, and reflected like the ground
//! ([`seat`]). City-states are too, which is why one of a duel's three stands
//! on the mirror itself: a tile there is its own reflection, so it is the one
//! place a single neutral city can be equally near to both sides.
//!
//! A tetrahedron's four faces are made the same board the same way
//! ([`MapScript::Tetrahedron`]), by the solid's own symmetries, which are not
//! all mirrors. What that world does differently is in [`faces`].
//!
//! [`MapScript::MirrorTennisBall`] is a Tennis Ball whose four half-lobes are
//! one board, carried onto each other by half-turns of the globe: [`lobes`].
//!
//! [`MapScript::MirrorContinents`] is four continents in open sea, one board
//! carried onto the other three by the same half-turns, with islands laid out
//! in the sea between them: [`continents`].

use super::*;
use crate::shared_sort::SharedSort;

mod continents;
mod faces;
mod lobes;

/// How close to zero a tile centre's distance from a mirror plane has to be
/// for the tile to be standing on the mirror. Centres are unit vectors built
/// from barycentric sums, exact to a few ulps; a tile beside the mirror is a
/// whole lattice step away, which on the largest globe is still 0.01.
const ON_MIRROR: f64 = 1.0e-7;

/// The mirrors of one world type, as unit normals. The kept sector is the set
/// of points on the positive side of every one of them.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Kind {
    /// One mirror: two half-worlds.
    Duel,
    /// Two mirrors at right angles: four lunes.
    Quarters,
    /// No mirrors of this module's own: the four faces of a tetrahedron, made
    /// one board by the solid's symmetries ([`faces`]).
    Faces,
    /// No mirrors either: the two lobes of a Tennis Ball, and the two halves
    /// of each, made one board by half-turns of the globe ([`lobes`]).
    Lobes,
    /// No mirrors, and no borders but the sea: four continents the same
    /// distance apart, made one board by those half-turns ([`continents`]).
    Continents,
}

/// The mirror world a script draws, if it draws one.
pub(super) fn kind(script: MapScript) -> Option<Kind> {
    match script {
        MapScript::DuelPangaea => Some(Kind::Duel),
        MapScript::MirrorPlanet => Some(Kind::Quarters),
        MapScript::MirrorTennisBall => Some(Kind::Lobes),
        MapScript::MirrorContinents => Some(Kind::Continents),
        MapScript::Tetrahedron => Some(Kind::Faces),
        _ => None,
    }
}

impl Kind {
    /// The world type whose generator draws the ground before it is mirrored.
    /// Land Only on a globe is cut rather than grown, so the sector that is
    /// kept is ground whichever sector it is. A continent world cuts its own
    /// coastlines out of that ground, and keeps the few seas the script cut
    /// inside them.
    pub(super) const fn base_script(self) -> MapScript {
        MapScript::LandOnly
    }

    /// The shape the world is built on, whatever shape was asked for.
    pub(super) const fn topology(self) -> MapTopology {
        match self {
            Kind::Duel | Kind::Quarters | Kind::Lobes | Kind::Continents => MapTopology::Planet,
            Kind::Faces => MapTopology::Tetrahedron,
        }
    }

    fn mirrors(self) -> Vec<[f64; 3]> {
        // `sphere::icosahedron` stands a corner on the north pole and the
        // next on the prime meridian at latitude atan(1/2). The plane of that
        // meridian (y = 0) is a mirror of the solid. So are the two planes
        // square to it through the middle of the edge joining those two
        // corners, `along`, and through the direction square to that in the
        // meridian plane, `across`: the three are the mirrors of one of the
        // icosahedron's five inscribed boxes.
        let root5 = 5f64.sqrt();
        let along = normalize([2.0 / root5, 0.0, 1.0 + 1.0 / root5]);
        let across = [along[2], 0.0, -along[0]];
        match self {
            Kind::Duel => vec![[0.0, 1.0, 0.0]],
            Kind::Quarters => vec![[0.0, 1.0, 0.0], across],
            Kind::Faces | Kind::Lobes | Kind::Continents => Vec::new(),
        }
    }
}

fn normalize(p: [f64; 3]) -> [f64; 3] {
    let length = dot(p, p).sqrt();
    [p[0] / length, p[1] / length, p[2] / length]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn reflect(p: [f64; 3], normal: [f64; 3]) -> [f64; 3] {
    let twice = 2.0 * dot(p, normal);
    [
        p[0] - twice * normal[0],
        p[1] - twice * normal[1],
        p[2] - twice * normal[2],
    ]
}

/// The angle between two unit vectors.
fn angle(a: [f64; 3], b: [f64; 3]) -> f64 {
    trig::acos(dot(a, b).clamp(-1.0, 1.0))
}

/// The angle from a point to the nearest point of the great-circle arc from
/// `from` to `to`.
fn angle_to_arc(point: [f64; 3], from: [f64; 3], to: [f64; 3]) -> f64 {
    let pole = cross(from, to);
    let length = dot(pole, pole).sqrt();
    if length < 1.0e-12 {
        return angle(point, from);
    }
    let pole = [pole[0] / length, pole[1] / length, pole[2] / length];
    let within = dot(cross(from, point), pole) >= 0.0 && dot(cross(point, to), pole) >= 0.0;
    if within {
        trig::asin(dot(point, pole).abs().clamp(0.0, 1.0))
    } else {
        angle(point, from).min(angle(point, to))
    }
}

/// How the tiles of one globe map onto each other under a world's mirrors.
pub(super) struct Symmetry {
    kind: Kind,
    mirrors: Vec<[f64; 3]>,
    /// For each mirror, where it sends each tile.
    images: Vec<BTreeMap<Pos, Pos>>,
    /// The tile of the kept sector each tile is a reflection of.
    source: BTreeMap<Pos, Pos>,
    /// A face world's own symmetries, which stand in for the mirrors.
    faces: Option<faces::Faces>,
}

impl Symmetry {
    /// Work out the reflections of a globe. `None` on any other shape, and on
    /// a globe a reflection does not close on, which no geodesic one is.
    ///
    /// A face world draws which symmetries it has from `rng`, and a continent
    /// world its coastlines; a mirror world draws nothing.
    pub(super) fn of(wm: &WorldMap, kind: Kind, rng: &mut Rng) -> Option<Symmetry> {
        let sphere = wm.sphere()?;
        if matches!(kind, Kind::Faces | Kind::Lobes | Kind::Continents) {
            let faces = match kind {
                Kind::Lobes => faces::Faces::lobes(wm)?,
                Kind::Continents => faces::Faces::continents(wm, rng)?,
                _ => faces::Faces::of(wm, rng)?,
            };
            return Some(Symmetry {
                kind,
                mirrors: Vec::new(),
                images: Vec::new(),
                source: faces.sources(sphere)?,
                faces: Some(faces),
            });
        }
        let mirrors = kind.mirrors();
        // Tile centres by where they are, so a reflected centre can be asked
        // which tile it is. The grid is much finer than the spacing between
        // tiles and coarser than the error in a centre, and a point is looked
        // for in its own bucket and the 26 around it.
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
        let tile_at = |p: [f64; 3]| -> Option<Pos> {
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
        };
        let mut images = Vec::with_capacity(mirrors.len());
        for normal in &mirrors {
            let mut image = BTreeMap::new();
            for cell in sphere.cells() {
                image.insert(cell.pos, tile_at(reflect(cell.center, *normal))?);
            }
            images.push(image);
        }
        let source = sources(sphere, &mirrors, &images)?;
        Some(Symmetry {
            kind,
            mirrors,
            images,
            source,
            faces: None,
        })
    }

    /// How many sectors the mirrors cut the world into.
    pub(super) fn sectors(&self) -> usize {
        match &self.faces {
            Some(faces) => faces.boards(),
            None => 1 << self.mirrors.len(),
        }
    }

    /// The same mirrors keeping another sector: bit `k` of `sector` puts the
    /// kept side of mirror `k` behind it instead of in front. The reflections
    /// themselves do not change, only which copy of the ground is the one
    /// the others are made from.
    pub(super) fn keeping(&self, wm: &WorldMap, sector: usize) -> Option<Symmetry> {
        if let Some(faces) = &self.faces {
            let faces = faces.keeping(sector);
            return Some(Symmetry {
                kind: self.kind,
                mirrors: Vec::new(),
                images: Vec::new(),
                source: faces.sources(wm.sphere()?)?,
                faces: Some(faces),
            });
        }
        let mirrors: Vec<[f64; 3]> = self
            .mirrors
            .iter()
            .enumerate()
            .map(|(index, normal)| {
                if sector >> index & 1 == 1 {
                    [-normal[0], -normal[1], -normal[2]]
                } else {
                    *normal
                }
            })
            .collect();
        let source = sources(wm.sphere()?, &mirrors, &self.images)?;
        Some(Symmetry {
            kind: self.kind,
            mirrors,
            images: self.images.clone(),
            source,
            faces: None,
        })
    }

    /// Every tile a tile is reflected onto, itself first. A tile standing on a
    /// mirror appears once for it rather than twice.
    pub(super) fn copies(&self, pos: Pos) -> Vec<Pos> {
        if let Some(faces) = &self.faces {
            return faces.copies(pos);
        }
        let mut out = vec![pos];
        for image in &self.images {
            for index in 0..out.len() {
                let reflected = image[&out[index]];
                if !out.contains(&reflected) {
                    out.push(reflected);
                }
            }
        }
        out
    }

    fn in_sector(&self, pos: Pos) -> bool {
        self.source[&pos] == pos
    }

    /// Whether a seat may be put on a tile at all. Anywhere, except on a
    /// continent world, which keeps its islands for the civilizations to
    /// settle ([`continents::Layout::seats`]).
    fn seats(&self, pos: Pos) -> bool {
        self.faces
            .as_ref()
            .and_then(|faces| faces.layout.as_ref())
            .is_none_or(|layout| layout.seats(pos))
    }

    /// How far a tile stands from the nearest border, in tiles: from the
    /// nearest mirror, or on a face world from the nearest edge of the solid.
    fn off_border(&self, wm: &WorldMap, pos: Pos) -> f64 {
        match &self.faces {
            Some(faces) => faces.off_border(pos),
            None => (0..self.mirrors.len())
                .map(|mirror| off_mirror(wm, self, pos, mirror))
                .fold(f64::MAX, f64::min),
        }
    }

    /// A point of the globe, folded into the kept sector.
    fn folded(&self, mut point: [f64; 3]) -> [f64; 3] {
        for normal in &self.mirrors {
            if dot(point, *normal) < 0.0 {
                point = reflect(point, *normal);
            }
        }
        point
    }

    /// The tiles that make up a mirror's line: the ones standing on it, and
    /// the pairs that face each other across it. Nothing crosses a mirror
    /// except through one of these, which is what lets a line of them be a
    /// wall.
    fn line(&self, wm: &WorldMap, mirror: usize) -> BTreeSet<Pos> {
        self.images[mirror]
            .iter()
            .filter(|(pos, image)| pos == image || wm.neighbors(**pos).contains(image))
            .map(|(pos, _)| *pos)
            .collect()
    }
}

/// The tile of the kept sector each tile is a reflection of. The mirrors are
/// square to each other, so folding a tile across each one it is behind,
/// once, lands it in the sector.
fn sources(
    sphere: &crate::sphere::Sphere,
    mirrors: &[[f64; 3]],
    images: &[BTreeMap<Pos, Pos>],
) -> Option<BTreeMap<Pos, Pos>> {
    let mut source = BTreeMap::new();
    for cell in sphere.cells() {
        let mut at = cell.pos;
        for (normal, image) in mirrors.iter().zip(images) {
            if dot(sphere.center(at)?, *normal) < -ON_MIRROR {
                at = image[&at];
            }
        }
        source.insert(cell.pos, at);
    }
    Some(source)
}

/// What a stretch of a border is made of.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Wall {
    Ridge,
    Water,
}

/// One mirror's border, laid out along the part of its great circle that
/// bounds the kept sector.
struct Border {
    mirror: usize,
    /// Two unit vectors in the mirror plane. A point of the border is at the
    /// angle `atan2(p·turn, p·zero)` along it.
    zero: [f64; 3],
    turn: [f64; 3],
    /// The passes, as the angle at the middle of each and half its width.
    passes: Vec<(f64, f64)>,
    /// What stands between one pass and the next, in the order of `passes`:
    /// entry `k` follows pass `k`.
    walls: Vec<Wall>,
    /// Whether the border runs all the way round (a duel's does) or from one
    /// end of the mirrors' shared axis to the other.
    closed: bool,
}

impl Border {
    fn along(&self, point: [f64; 3]) -> f64 {
        trig::atan2(dot(point, self.turn), dot(point, self.zero))
    }

    fn point(&self, along: f64) -> [f64; 3] {
        let (c, s) = (trig::cos(along), trig::sin(along));
        [
            c * self.zero[0] + s * self.turn[0],
            c * self.zero[1] + s * self.turn[1],
            c * self.zero[2] + s * self.turn[2],
        ]
    }

    fn pass_at(&self, along: f64) -> bool {
        self.passes
            .iter()
            .any(|(middle, half)| turn_between(along, *middle).abs() <= *half)
    }

    /// The wall standing at this angle, which is the one after the last pass
    /// before it.
    fn wall_at(&self, along: f64) -> Wall {
        let mut best: Option<(f64, usize)> = None;
        for (index, (middle, _)) in self.passes.iter().enumerate() {
            let mut after = along - *middle;
            if self.closed {
                after = after.rem_euclid(std::f64::consts::TAU);
            }
            if after >= 0.0 && best.is_none_or(|(least, _)| after < least) {
                best = Some((after, index));
            }
        }
        match best {
            Some((_, index)) => self.walls[index],
            // Before the first pass of an open border.
            None => *self.walls.last().unwrap_or(&Wall::Ridge),
        }
    }
}

/// The signed turn from one angle to another, the short way round.
fn turn_between(from: f64, to: f64) -> f64 {
    let tau = std::f64::consts::TAU;
    let mut turn = (from - to).rem_euclid(tau);
    if turn > tau / 2.0 {
        turn -= tau;
    }
    turn
}

/// The borders of a mirror world: which tiles are raised into mountains,
/// which are sunk, and which are kept open as passes.
pub(super) struct Barrier {
    pub(super) ridge: BTreeSet<Pos>,
    pub(super) water: BTreeSet<Pos>,
    /// Pass tiles, which must stay ground a unit can walk.
    pub(super) open: BTreeSet<Pos>,
    /// Tiles that are ground whatever was rolled there. A mirror world asks
    /// for none; a face world asks for its passes.
    pub(super) ground: BTreeSet<Pos>,
}

impl Barrier {
    /// Lay the borders out. Draws from `rng` and nothing else, so the same
    /// stream draws the same borders on the same globe.
    pub(super) fn plan(wm: &WorldMap, symmetry: &Symmetry, rng: &mut Rng) -> Barrier {
        if let Some(faces) = &symmetry.faces {
            return faces.barrier(wm, rng);
        }
        let arc = tile_arc(wm);
        let pi = std::f64::consts::PI;
        let kind = symmetry.kind;
        // A world in four is, one time in four, a world of channels: every
        // border is sea and the passes are the land bridges across it.
        let channels = kind == Kind::Quarters && rng.below(4) == 0;
        let water_share = match kind {
            Kind::Duel => 0.2,
            Kind::Quarters | Kind::Faces | Kind::Lobes | Kind::Continents => 0.4,
        };
        let mut borders = Vec::new();
        for mirror in 0..symmetry.mirrors.len() {
            let normal = symmetry.mirrors[mirror];
            let (zero, turn, closed) = match kind {
                // The whole meridian circle, counted from the north pole.
                Kind::Duel => ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], true),
                // From one end of the axis the two mirrors share to the
                // other, through the half of the circle the sector touches,
                // which is the half on the positive side of the other mirror.
                Kind::Quarters | Kind::Faces | Kind::Lobes | Kind::Continents => {
                    let other = symmetry.mirrors[1 - mirror];
                    (normalize(cross(normal, other)), other, false)
                }
            };
            let span = if closed { 2.0 * pi } else { pi };
            let tiles = span / arc;
            // A pass every twelve to eighteen tiles of border.
            let count = ((tiles / (12.0 + 6.0 * rng.f64())).round() as usize).max(2);
            let spacing = span / count as f64;
            let phase = rng.f64();
            let mut passes = Vec::with_capacity(count);
            for index in 0..count {
                let jitter = (rng.f64() - 0.5) * 0.5;
                let middle = if closed {
                    (index as f64 + phase + jitter) * spacing - pi
                } else {
                    // Kept clear of the two ends, where both borders meet.
                    (index as f64 + 0.5 + jitter) * spacing
                };
                let width = 3.0 + rng.below(3) as f64;
                passes.push((middle, width / 2.0 * arc));
            }
            let walls = (0..count)
                .map(|_| {
                    if channels || rng.chance(water_share) {
                        Wall::Water
                    } else {
                        Wall::Ridge
                    }
                })
                .collect();
            borders.push(Border {
                mirror,
                zero,
                turn,
                passes,
                walls,
                closed,
            });
        }

        // Spur ranges: from either mouth of a pass, a short line of mountains
        // running into the sector, so a pass opens into a valley rather than
        // onto open ground.
        let mut spurs: Vec<([f64; 3], [f64; 3])> = Vec::new();
        for border in &borders {
            let normal = symmetry.mirrors[border.mirror];
            for (index, (middle, half)) in border.passes.iter().enumerate() {
                for side in [-1.0, 1.0] {
                    let wall = if side < 0.0 {
                        border.walls[(index + border.walls.len() - 1) % border.walls.len()]
                    } else {
                        border.walls[index]
                    };
                    let draw = rng.f64();
                    let length = 3.0 + rng.below(4) as f64;
                    let lean = rng.f64() * 1.2 - 0.2;
                    if wall != Wall::Ridge || draw >= 0.6 {
                        continue;
                    }
                    let foot_at = middle + side * (half + 1.0 * arc);
                    let foot = border.point(foot_at);
                    // The far end leans away from the pass, so the valley
                    // widens as it leaves the border.
                    let over = border.point(foot_at + side * lean * length * arc * 0.5);
                    let reach = length * arc;
                    let head = normalize([
                        over[0] * trig::cos(reach) + normal[0] * trig::sin(reach),
                        over[1] * trig::cos(reach) + normal[1] * trig::sin(reach),
                        over[2] * trig::cos(reach) + normal[2] * trig::sin(reach),
                    ]);
                    spurs.push((foot, head));
                }
            }
        }

        let mut barrier = Barrier {
            ridge: BTreeSet::new(),
            water: BTreeSet::new(),
            open: BTreeSet::new(),
            ground: BTreeSet::new(),
        };
        let Some(sphere) = wm.sphere() else {
            return barrier;
        };
        let lines: Vec<BTreeSet<Pos>> = (0..symmetry.mirrors.len())
            .map(|mirror| symmetry.line(wm, mirror))
            .collect();
        for cell in sphere.cells() {
            // Everything is decided for the tile's reflection in the kept
            // sector, so the borders are the same in every copy before the
            // ground is.
            let point = symmetry.folded(cell.center);
            let mut wall = None;
            let mut open = false;
            for border in &borders {
                let off = trig::asin(
                    dot(point, symmetry.mirrors[border.mirror])
                        .abs()
                        .clamp(0.0, 1.0),
                ) / arc;
                let along = border.along(point);
                let on_line = lines[border.mirror].contains(&cell.pos);
                if border.pass_at(along) {
                    // A pass is kept open a tile either side of the line as
                    // well, so it is as wide where it is entered as where it
                    // is crossed.
                    if on_line || off <= 1.6 {
                        open = true;
                    }
                    continue;
                }
                let here = border.wall_at(along);
                let reach = match here {
                    // A sea border is a channel some three tiles across.
                    Wall::Water => on_line || off <= 1.3,
                    Wall::Ridge => on_line,
                };
                if reach && wall != Some(Wall::Water) {
                    wall = Some(here);
                }
            }
            if open {
                barrier.open.insert(cell.pos);
                continue;
            }
            if wall.is_none()
                && spurs
                    .iter()
                    .any(|(foot, head)| angle_to_arc(point, *foot, *head) <= 0.55 * arc)
            {
                wall = Some(Wall::Ridge);
            }
            match wall {
                Some(Wall::Ridge) => {
                    barrier.ridge.insert(cell.pos);
                }
                Some(Wall::Water) => {
                    barrier.water.insert(cell.pos);
                }
                None => {}
            }
        }
        barrier
    }

    /// Sink the sea stretches. Run on the land the base script cut, before
    /// anything is painted on it.
    pub(super) fn cut(&self, land: &mut BTreeSet<Pos>) {
        land.retain(|pos| !self.water.contains(pos));
        land.extend(self.ground.iter().copied());
    }

    /// Raise the ridges and level the passes. Run once the biomes are down,
    /// so a mountain remembers the ground it stands on and a levelled one
    /// gets that ground back.
    pub(super) fn raise(
        &self,
        wm: &mut WorldMap,
        land: &BTreeSet<Pos>,
        mountain_terrain: &mut BTreeMap<Pos, Name>,
    ) {
        for pos in &self.ridge {
            if !land.contains(pos) {
                continue;
            }
            let tile = wm.tiles.get_mut(pos).unwrap();
            if tile.terrain != "mountain" {
                mountain_terrain.insert(*pos, tile.terrain);
                tile.terrain = "mountain".into();
            }
            tile.hills = false;
        }
        for pos in &self.open {
            if !land.contains(pos) {
                continue;
            }
            let tile = wm.tiles.get_mut(pos).unwrap();
            if tile.terrain == "mountain" {
                tile.terrain = mountain_terrain
                    .remove(pos)
                    .unwrap_or_else(|| Name::new("plains"));
            }
        }
    }
}

/// Write the kept sector's reflection over the rest of the world.
///
/// A tile is copied whole. Its rivers and cliffs are on edges, which a
/// reflection turns round, so those are cleared and laid again from the
/// sector's own edges: an edge belongs to the sector when its middle does,
/// which takes in the edges that lie along a mirror and the ones that cross
/// it square.
pub(super) fn reflect_world(rules: &Rules, wm: &mut WorldMap, symmetry: &Symmetry) {
    let Some(sphere) = wm.sphere() else {
        return;
    };
    let mut rivers: Vec<(Pos, Pos)> = Vec::new();
    let mut cliffs: Vec<(Pos, Pos)> = Vec::new();
    for (pos, _) in symmetry.source.iter().filter(|(pos, from)| pos == from) {
        let Some(here) = sphere.center(*pos) else {
            continue;
        };
        for neighbor in wm.neighbors(*pos) {
            let Some(there) = sphere.center(neighbor) else {
                continue;
            };
            let middle = [here[0] + there[0], here[1] + there[1], here[2] + there[2]];
            let kept = match &symmetry.faces {
                Some(faces) => faces.keeps_edge(sphere, *pos, neighbor),
                None => !symmetry
                    .mirrors
                    .iter()
                    .any(|normal| dot(middle, *normal) < -ON_MIRROR),
            };
            if !kept {
                continue;
            }
            if wm.has_river_edge(*pos, neighbor) {
                rivers.push((*pos, neighbor));
            }
            if wm.has_cliff_edge(*pos, neighbor) {
                cliffs.push((*pos, neighbor));
            }
        }
    }
    for (pos, from) in &symmetry.source {
        let mut tile = wm.tiles[from];
        tile.pos = *pos;
        tile.river_edges = [false; 6];
        tile.cliff_edges = [false; 6];
        *wm.tiles.get_mut(pos).unwrap() = tile;
    }
    // Each edge is reflected through the same mirrors as its two ends, so a
    // river keeps its banks.
    let reflections = |a: Pos, b: Pos| -> Vec<(Pos, Pos)> {
        if let Some(faces) = &symmetry.faces {
            return faces.edge_copies(a, b);
        }
        let mut out = vec![(a, b)];
        for image in &symmetry.images {
            for index in 0..out.len() {
                let (a, b) = out[index];
                out.push((image[&a], image[&b]));
            }
        }
        out
    };
    for (a, b) in rivers {
        for (a, b) in reflections(a, b) {
            wm.set_river_edge(a, b, true);
        }
    }
    for (a, b) in cliffs {
        for (a, b) in reflections(a, b) {
            wm.set_cliff_edge(a, b, true);
        }
    }

    // A bay the mirror closes is a lake now, and what was legal beside the
    // sector's old neighbours is checked again beside its new ones. Every
    // rule here reads the finished ground and nothing else, so the world
    // stays its own reflection.
    classify_lakes(wm);
    remove_water_boundary_rivers(wm);
    let stale: Vec<Pos> = wm
        .tiles
        .iter()
        .filter(|(pos, tile)| match tile.feature.as_deref() {
            Some("floodplains" | "grassland_floodplains" | "plains_floodplains") => {
                !tile.has_river()
            }
            Some("oasis") => !placed_oasis_is_valid(wm, **pos),
            _ => false,
        })
        .map(|(pos, _)| *pos)
        .collect();
    for pos in stale {
        let tile = wm.tiles.get_mut(&pos).unwrap();
        tile.feature = None;
        // Sugar grows on a floodplain and not on the dry ground it leaves.
        if tile
            .resource
            .is_some_and(|resource| !continents::fits(rules, tile, resource))
        {
            tile.resource = None;
        }
    }
}

/// How far a tile stands from one of the mirrors, in tiles.
fn off_mirror(wm: &WorldMap, symmetry: &Symmetry, pos: Pos, mirror: usize) -> f64 {
    let center = wm
        .sphere()
        .and_then(|sphere| sphere.center(pos))
        .unwrap_or([0.0, 0.0, 1.0]);
    trig::asin(dot(center, symmetry.mirrors[mirror]).abs().clamp(0.0, 1.0)) / tile_arc(wm)
}

/// Whether a tile of the kept sector is where the layout wants the first
/// capital.
///
/// A duel's two capitals face each other across the mirror, between a half
/// and four fifths of the way from it to the middle of their own half-world:
/// near enough that the passes are a march rather than a voyage, far enough
/// that neither can see the other's border from its own. A world in four
/// seats each civilization about the middle of its lune, where both
/// neighbours are the same distance away.
fn first_seat_fits(wm: &WorldMap, symmetry: &Symmetry, pos: Pos) -> bool {
    if let Some(faces) = &symmetry.faces {
        return faces.first_seat_fits(pos);
    }
    let Some(sphere) = wm.sphere() else {
        return false;
    };
    let frequency = sphere.frequency() as f64;
    let floor = (MAJOR_START_BUFFER as f64 / 2.0).max(0.5 * frequency);
    match symmetry.kind {
        Kind::Duel => {
            (floor..=(0.8 * frequency).max(floor + 2.0)).contains(&off_mirror(wm, symmetry, pos, 0))
        }
        Kind::Quarters => {
            let middle = normalize([
                symmetry.mirrors[0][0] + symmetry.mirrors[1][0],
                symmetry.mirrors[0][1] + symmetry.mirrors[1][1],
                symmetry.mirrors[0][2] + symmetry.mirrors[1][2],
            ]);
            let center = sphere.center(pos).unwrap_or([0.0, 0.0, 1.0]);
            (0..symmetry.mirrors.len()).all(|mirror| {
                off_mirror(wm, symmetry, pos, mirror) >= MAJOR_START_BUFFER as f64 / 2.0
            }) && angle(center, middle) / tile_arc(wm) <= (0.3 * frequency).max(3.0)
        }
        // Answered above.
        Kind::Faces | Kind::Lobes | Kind::Continents => false,
    }
}

fn open_ground(wm: &WorldMap, pos: Pos) -> bool {
    let tile = &wm.tiles[&pos];
    matches!(tile.terrain.as_str(), "grassland" | "plains")
        && tile.feature.is_none()
        && tile.improvement.is_none()
}

/// Which sector of the rolled world to keep: the one with the best site for
/// a capital where the layout wants one. The world was rolled whole, so
/// there is one candidate per sector and nothing is lost by taking the best
/// of them: a capital hemmed in by snow or desert is the same for every seat
/// and still a worse game.
pub(super) fn best_sector(wm: &WorldMap, rules: &Rules, symmetry: Symmetry) -> Symmetry {
    let mut best: Option<(i32, Symmetry)> = None;
    for sector in 0..symmetry.sectors() {
        let Some(candidate) = symmetry.keeping(wm, sector) else {
            continue;
        };
        let score = wm
            .tiles
            .iter()
            .filter(|(pos, tile)| {
                candidate.in_sector(**pos)
                    && !rules.is_water(tile)
                    && rules.is_passable(tile)
                    && open_ground(wm, **pos)
                    && first_seat_fits(wm, &candidate, **pos)
            })
            .map(|(pos, _)| start_quality(rules, wm, *pos))
            .max()
            .unwrap_or(i32::MIN);
        if best.as_ref().is_none_or(|(held, _)| score > *held) {
            best = Some((score, candidate));
        }
    }
    best.map_or(symmetry, |(_, kept)| kept)
}

/// Choose the starts of a mirror world: one in the kept sector for every
/// reflection's worth of seats, and its reflections for the rest.
///
/// The civilizations come first in the answer and the city-states after, as
/// every other script hands them back. A world asked for more seats than its
/// mirrors divide evenly fills the last reflection only part of the way, and
/// that world is not a fair one; the two types are offered for two and for
/// four.
pub(super) fn seat(
    wm: &mut WorldMap,
    rules: &Rules,
    symmetry: &Symmetry,
    num_major_spawns: usize,
    num_minor_spawns: usize,
    rng: &mut Rng,
) -> Vec<Pos> {
    if wm.sphere().is_none() {
        return Vec::new();
    }
    // A continent world's islands are finished before anyone is seated, so a
    // seat is chosen on the ground the game will be played on.
    if let Some(faces) = &symmetry.faces {
        faces.dress(wm, rules, rng);
    }
    let nearest_mirror = |pos: Pos| -> f64 { symmetry.off_border(wm, pos) };
    let walkable: BTreeSet<Pos> = wm
        .tiles
        .iter()
        .filter(|(_, tile)| !rules.is_water(tile) && rules.is_passable(tile))
        .map(|(pos, _)| *pos)
        .collect();
    let landmasses = connected_components(wm, &walkable);
    let landmass_of = |pos: Pos| landmasses.iter().position(|body| body.contains(&pos));
    let open_ground = |pos: Pos| open_ground(wm, pos);
    let sector: Vec<Pos> = walkable
        .iter()
        .copied()
        .filter(|pos| symmetry.in_sector(*pos) && symmetry.seats(*pos))
        .collect();
    let mut quality: BTreeMap<Pos, i32> = BTreeMap::new();

    // --- the civilizations. The first is put where the layout wants it
    // (`first_seat_fits`); any after a whole reflection's worth are put
    // wherever there is room clear of the mirrors and of each other.
    let fits_first = |pos: Pos| first_seat_fits(wm, symmetry, pos);
    let mut majors: Vec<Pos> = Vec::new();
    let mut heads: Vec<Pos> = Vec::new();
    while majors.len() < num_major_spawns {
        let first = heads.is_empty();
        // Tried in order: open ground where the layout wants it, then any
        // ground there, then open ground anywhere clear of the mirrors and
        // of everyone seated, then any ground at all that is.
        let clear = |pos: Pos| {
            nearest_mirror(pos) >= MAJOR_START_BUFFER as f64 / 2.0
                && majors
                    .iter()
                    .all(|other| wm.distance(pos, *other) >= MAJOR_START_BUFFER)
        };
        let pools: [Vec<Pos>; 4] = [
            sector
                .iter()
                .copied()
                .filter(|pos| first && fits_first(*pos) && open_ground(*pos))
                .collect(),
            sector
                .iter()
                .copied()
                .filter(|pos| first && fits_first(*pos))
                .collect(),
            sector
                .iter()
                .copied()
                .filter(|pos| clear(*pos) && open_ground(*pos))
                .collect(),
            sector.iter().copied().filter(|pos| clear(*pos)).collect(),
        ];
        let Some(pool) = pools.into_iter().find(|pool| !pool.is_empty()) else {
            break;
        };
        // The best site, among those the others can walk to where there are
        // any: a capital whose reflections stand on other landmasses is a
        // start nobody can reach before they can sail.
        let joined = |pos: Pos| {
            let home = landmass_of(pos);
            symmetry
                .copies(pos)
                .into_iter()
                .all(|copy| landmass_of(copy) == home)
        };
        let mut ranked: Vec<(bool, i32, Pos)> = pool
            .into_iter()
            .map(|pos| {
                let score = *quality
                    .entry(pos)
                    .or_insert_with(|| start_quality(rules, wm, pos));
                (joined(pos), score, pos)
            })
            .collect();
        ranked.sort_by_shared(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)).then(a.2.cmp(&b.2)));
        let head = ranked[0].2;
        heads.push(head);
        for copy in symmetry.copies(head) {
            if majors.len() < num_major_spawns {
                majors.push(copy);
            }
        }
    }
    // Seat order should not follow the order the reflections were taken in.
    for index in (1..majors.len()).rev() {
        let other = rng.below(index + 1);
        majors.swap(index, other);
    }

    // --- the city-states, a reflection's worth at a time while that many are
    // still owed, then on a mirror, where a tile has half as many copies, and
    // last on the axis two mirrors share, where it has one.
    //
    // A lobe world has one tile to a lobe that has fewer copies than four,
    // the middle of its waist, a face world has its fewest where a turn's
    // axis comes out of the solid, and a continent world has the middles of
    // its six small islands. Where the tiles with fewer copies are that
    // few the odd ones are seated first: a reflection's worth seated earlier
    // is drawn to the same quiet ground and would leave that tile too near a
    // neighbour to use.
    let odd_first = matches!(symmetry.kind, Kind::Lobes | Kind::Faces | Kind::Continents);
    // How many copies a tile of this world can have, fewest first.
    let sizes: Vec<usize> = sector
        .iter()
        .map(|pos| symmetry.copies(*pos).len())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let mut minors: Vec<Pos> = Vec::new();
    while minors.len() < num_minor_spawns {
        let owed = num_minor_spawns - minors.len();
        // The odd ones: what is left of the seats owed once every larger
        // reflection has taken all it can.
        let odd = sizes
            .windows(2)
            .map(|pair| owed % pair[1])
            .find(|left| *left != 0)
            .unwrap_or(0);
        let spaced = |pos: Pos, copies: &[Pos]| {
            copies.iter().enumerate().all(|(index, copy)| {
                majors
                    .iter()
                    .all(|major| wm.distance(*copy, *major) >= MINOR_MAJOR_BUFFER)
                    && minors
                        .iter()
                        .all(|minor| wm.distance(*copy, *minor) >= MINOR_MINOR_BUFFER)
                    && copies[..index]
                        .iter()
                        .all(|other| wm.distance(*copy, *other) >= MINOR_MINOR_BUFFER)
            }) && !wm.tiles[&pos]
                .feature
                .as_ref()
                .and_then(|feature| rules.features.get(feature))
                .is_some_and(|feature| feature.natural_wonder)
        };
        // The largest reflection that is not more than is owed, and the best
        // ground it can be put on: far from everyone already seated first,
        // because a city-state is there to be reached by more than one side.
        let mut best: Option<(usize, i32, i32, Pos)> = None;
        let limits = if odd_first && odd != 0 {
            vec![odd, owed]
        } else {
            vec![owed]
        };
        for limit in limits {
            if best.is_some() {
                break;
            }
            for pos in &sector {
                let copies = symmetry.copies(*pos);
                if copies.len() > limit || !spaced(*pos, &copies) {
                    continue;
                }
                let room = majors
                    .iter()
                    .chain(minors.iter())
                    .map(|other| wm.distance(*pos, *other))
                    .min()
                    .unwrap_or(i32::MAX)
                    .min(MAJOR_START_BUFFER);
                let score = *quality
                    .entry(*pos)
                    .or_insert_with(|| start_quality(rules, wm, *pos));
                let open = i32::from(open_ground(*pos));
                let candidate = (copies.len(), room * 12 + open * 40 + score, 0, *pos);
                if best.is_none_or(|held| {
                    (candidate.0, candidate.1) > (held.0, held.1)
                        || ((candidate.0, candidate.1) == (held.0, held.1) && candidate.3 < held.3)
                }) {
                    best = Some(candidate);
                }
            }
        }
        let Some((_, _, _, head)) = best else {
            break;
        };
        minors.extend(symmetry.copies(head));
    }
    // A world with no room left for a reflection still owes its seats.
    let mut spawns = majors;
    spawns.extend(minors);
    let total = num_major_spawns + num_minor_spawns;
    if spawns.len() < total {
        let mut spare: Vec<Pos> = walkable
            .iter()
            .copied()
            .filter(|pos| {
                symmetry.seats(*pos)
                    && spawns
                        .iter()
                        .all(|other| wm.distance(*pos, *other) >= MIN_START_SEPARATION)
            })
            .collect();
        spare.sort();
        while spawns.len() < total {
            let Some(index) = (0..spare.len()).max_by_key(|index| {
                spawns
                    .iter()
                    .map(|other| wm.distance(spare[*index], *other))
                    .min()
                    .unwrap_or(i32::MAX)
            }) else {
                break;
            };
            spawns.push(spare.swap_remove(index));
        }
    }

    // A seat stands on bare ground, and a Tribal Village keeps the distance
    // from it that `add_goodies` would have kept. Both are done to every
    // reflection of a tile at once, so the ground stays mirrored.
    let mut bare: BTreeSet<Pos> = BTreeSet::new();
    let mut emptied: BTreeSet<Pos> = BTreeSet::new();
    for start in &spawns {
        bare.extend(symmetry.copies(*start));
        for near in wm.disk(*start, 3) {
            if wm.tiles[&near].improvement.as_deref() == Some("goody_hut") {
                emptied.extend(symmetry.copies(near));
            }
        }
    }
    for pos in bare {
        let tile = wm.tiles.get_mut(&pos).unwrap();
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
    }
    for pos in emptied {
        wm.tiles.get_mut(&pos).unwrap().improvement = None;
    }
    spawns
}

#[cfg(test)]
#[path = "mirror_world_tests.rs"]
mod tests;
