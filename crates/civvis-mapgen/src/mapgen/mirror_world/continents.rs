//! Continent worlds: four identical continents on a globe, each the same
//! distance from the other three, with islands in the sea between them.
//!
//! Four points of a sphere that are all the same distance apart are the
//! corners of a tetrahedron, and a globe's lattice has such a set: four of the
//! icosahedron's twenty face middles. The three half-turns that carry a Tennis
//! Ball's lobes onto each other ([`super::lobes`]) carry those four points onto
//! each other too, each turn swapping them in pairs. So one continent is
//! rolled and the other three are that continent again, and a capital put on
//! one of them stands on the same spot of every one.
//!
//! The same turns leave ten more points with something to say for themselves:
//!
//! * the six where the turns' own axes come out of the globe. Each is midway
//!   between two continents and nearer those two than the others, and the turn
//!   about it swaps them. A **small island** stands on each.
//! * the four opposite the continents. Each is the same distance from three
//!   continents and as far as the globe allows from the fourth. A **large
//!   island** stands on each.
//!
//! The islands are what the world is for. A continent is room for a handful of
//! cities and no more, and everything past that is over water: an island
//! contested with one neighbour, then one contested with two. So an island is
//! made worth the voyage ([`Faces::dress`]): its ground is fertile whatever
//! climate was rolled there, it carries Tribal Villages, and it carries
//! luxuries no continent has. A lane of shallow water runs from every
//! continent to each island beside it, so the islands are reached with the
//! first ships that carry a Settler and not held back for ocean-going ones.
//!
//! Every coastline is drawn from the seed. The continents' is free, the same
//! on all four. The islands' is the same on every island of a size, and the
//! same seen from each continent an island lies between: a globe also has the
//! third-turns about the continents' own middles, and an island's outline is
//! drawn once for all of those. Its ground is not; like everything else it is
//! the kept board's, copied by the half-turns.
//!
//! What the world knows is held in a [`Faces`], whose copying and seating it
//! shares, and a [`Layout`] beside it.

use super::faces::{images_of, steps_from, tile_finder, Faces, Likeness, Turn};
use super::lobes::{frame, half_turn};
use super::*;

/// How far a continent reaches from its middle, as an angle, before its
/// coastline is drawn. The continents' middles are 109 degrees apart; this is
/// 26. It is kept small on purpose: a continent that had room for every city
/// a civilization wants would leave the islands unsettled, and in play on a
/// continent a third larger the islands were settled late and the small ones
/// not at all.
const MAINLAND_REACH: f64 = 0.45;

/// How much of that reach the coastline may add or take away.
const MAINLAND_SWELL: f64 = 0.22;

/// How far a small island reaches from its middle: this angle, or this many
/// tiles where the globe is coarse enough for that to be more.
const SMALL_REACH: f64 = 0.17;
const SMALL_REACH_TILES: f64 = 2.0;
/// And never more than this, however coarse: past it an island would close
/// the sea between itself and its neighbours.
const SMALL_REACH_MOST: f64 = 0.22;
const SMALL_SWELL: f64 = 0.16;

/// The ground a small island has whatever its coastline does: its middle and
/// the ring round it.
const SMALL_CORE_TILES: f64 = 1.15;

/// The same for a large island.
const BIG_REACH: f64 = 0.28;
const BIG_REACH_TILES: f64 = 3.0;
const BIG_REACH_MOST: f64 = 0.4;
const BIG_SWELL: f64 = 0.18;
const BIG_CORE_TILES: f64 = 2.2;

/// The sea kept between an island's furthest reach and any continent, in
/// tiles.
const STRAIT_TILES: f64 = 1.3;

/// Half the width of a shallow lane, in tiles. A tile's corners are 0.58 of
/// a tile from its middle, so this takes every tile the lane's line passes
/// through and the lane is whole; it is one tile wide, and two in places.
const LANE_HALF_TILES: f64 = 0.65;

/// How far from a continent's middle a capital may stand: this share of the
/// continent's reach, or this many tiles where that is more. The continents'
/// middles are all the same distance apart, and the capitals are as near to
/// that as this is small; a dozen tiles is still a choice of site.
const HEART_SHARE: f64 = 0.2;
const HEART_TILES: f64 = 1.6;

/// The continents' middles in the frame of the three half-turn axes: every
/// other corner of the cube those axes pass through the faces of. The first
/// is the kept one, and the turn about axis `k` carries it onto entry `k + 1`.
const CORNERS: [[f64; 3]; 4] = [
    [1.0, 1.0, 1.0],
    [1.0, -1.0, -1.0],
    [-1.0, 1.0, -1.0],
    [-1.0, -1.0, 1.0],
];

/// One swell of a coastline: a wave across the globe.
struct Wave {
    toward: [f64; 3],
    pitch: f64,
    phase: f64,
    height: f64,
}

/// Draw one wave for each `(least pitch, most pitch, height)`.
fn waves(rng: &mut Rng, bands: &[(f64, f64, f64)]) -> Vec<Wave> {
    bands
        .iter()
        .map(|(least, most, height)| {
            let rise = 2.0 * rng.f64() - 1.0;
            let round = std::f64::consts::TAU * rng.f64();
            let flat = (1.0 - rise * rise).max(0.0).sqrt();
            Wave {
                toward: [flat * trig::cos(round), flat * trig::sin(round), rise],
                pitch: least + (most - least) * rng.f64(),
                phase: std::f64::consts::TAU * rng.f64(),
                height: *height,
            }
        })
        .collect()
}

/// How far the waves push a coastline out at a point, as a share of its reach.
fn swell(waves: &[Wave], point: [f64; 3], most: f64) -> f64 {
    waves
        .iter()
        .map(|wave| wave.height * trig::sin(wave.pitch * dot(wave.toward, point) + wave.phase))
        .sum::<f64>()
        .clamp(-most, most)
}

/// The nearest of some points to a point: which, and the angle to it.
fn nearest(points: &[[f64; 3]], to: [f64; 3]) -> (usize, f64) {
    let mut best = (0, f64::MAX);
    for (index, point) in points.iter().enumerate() {
        let off = angle(*point, to);
        if off < best.1 {
            best = (index, off);
        }
    }
    best
}

/// What one tile of each twelve copies says for all of them.
#[derive(Clone, Copy)]
struct Shared {
    /// Ground of a small island, or of a large one.
    small: bool,
    big: bool,
    /// Too near an island for a continent to reach.
    strait: bool,
    /// In a lane of shallow water.
    lane: bool,
}

/// What a continent world lays out beyond its boards' copies.
#[derive(Clone)]
pub(in crate::mapgen) struct Layout {
    /// The four continents as laid out: their ground before the base script
    /// cuts its seas from it. The first is the kept board's.
    pub(in crate::mapgen) mainland: Vec<BTreeSet<Pos>>,
    /// The six small islands, two to an axis: the island where axis `k`
    /// comes out of the globe is entry `2k`, and the one opposite `2k + 1`.
    pub(in crate::mapgen) small: Vec<BTreeSet<Pos>>,
    /// The four large islands. Entry `k` is opposite continent `k`.
    pub(in crate::mapgen) big: Vec<BTreeSet<Pos>>,
    /// The tile at the middle of each small island, where the lattice has
    /// one: an even one does.
    pub(in crate::mapgen) middles: Vec<Pos>,
    /// The ground a capital may stand on: about the middle of a continent.
    pub(in crate::mapgen) heart: BTreeSet<Pos>,
    /// The lanes from each continent to the islands beside it.
    pub(in crate::mapgen) lanes: BTreeSet<Pos>,
    /// Where each landform's middle is.
    mainland_at: Vec<[f64; 3]>,
    small_at: Vec<[f64; 3]>,
    big_at: Vec<[f64; 3]>,
    /// How far a large island reaches before its coastline is drawn.
    big_reach: f64,
}

impl Layout {
    /// Whether a tile is one of an island's.
    #[cfg(test)]
    pub(in crate::mapgen) fn on_island(&self, pos: Pos) -> bool {
        self.small
            .iter()
            .chain(&self.big)
            .any(|island| island.contains(&pos))
    }

    /// Whether a tile is one of a continent's.
    pub(in crate::mapgen) fn on_mainland(&self, pos: Pos) -> bool {
        self.mainland.iter().any(|body| body.contains(&pos))
    }

    /// Whether a seat may be put on a tile. The islands are left for the
    /// civilizations to settle, so a seat stands on a continent, or on the
    /// middle of a small island: the one ground there is for a city-state
    /// that has to be as near one civilization as another.
    pub(super) fn seats(&self, pos: Pos) -> bool {
        self.on_mainland(pos) || self.middles.contains(&pos)
    }

    /// Every island tile.
    pub(super) fn islands(&self) -> impl Iterator<Item = Pos> + '_ {
        self.small.iter().chain(&self.big).flatten().copied()
    }
}

impl Faces {
    /// Work out a continent world on a globe. `None` on any other shape.
    /// Draws the coastlines from `rng`.
    pub(super) fn continents(wm: &WorldMap, rng: &mut Rng) -> Option<Faces> {
        let sphere = wm.sphere()?;
        if sphere.solid() != crate::sphere::Solid::Icosahedron {
            return None;
        }
        let frame = frame();
        let world = |q: [f64; 3]| {
            normalize([
                q[0] * frame[0][0] + q[1] * frame[1][0] + q[2] * frame[2][0],
                q[0] * frame[0][1] + q[1] * frame[1][1] + q[2] * frame[2][1],
                q[0] * frame[0][2] + q[1] * frame[1][2] + q[2] * frame[2][2],
            ])
        };
        let tile_at = tile_finder(sphere);
        let turns: Vec<Turn> = frame.iter().map(|axis| half_turn(*axis)).collect();
        let images = images_of(sphere, &turns, &tile_at)?;
        // The eight third-turns about the continents' middles. In the frame
        // each sends the three axes round in a ring and turns an even number
        // of them back to front.
        let mut thirds: Vec<Turn> = Vec::with_capacity(8);
        for order in [[1usize, 2, 0], [2, 0, 1]] {
            for flip in CORNERS {
                let mut turn = [[0.0; 3]; 3];
                for (row, line) in turn.iter_mut().enumerate() {
                    for (column, entry) in line.iter_mut().enumerate() {
                        *entry = (0..3)
                            .map(|axis| frame[axis][row] * flip[axis] * frame[order[axis]][column])
                            .sum();
                    }
                }
                thirds.push(turn);
            }
        }
        let third_images = images_of(sphere, &thirds, &tile_at)?;
        // Everything below is asked of one tile of each set of copies and
        // answered for all of them, so the world is its own copy before any
        // ground is: of each four for a continent's coastline, and of each
        // twelve for an island's.
        let head_of_four = |pos: Pos| -> Pos {
            images
                .iter()
                .map(|image| image[&pos])
                .fold(pos, |least, copy| least.min(copy))
        };
        let head_of_twelve = |pos: Pos| -> Pos {
            images
                .iter()
                .chain(&third_images)
                .map(|image| image[&pos])
                .fold(pos, |least, copy| least.min(copy))
        };

        let mainland_at: Vec<[f64; 3]> = CORNERS.iter().map(|corner| world(*corner)).collect();
        let big_at: Vec<[f64; 3]> = mainland_at
            .iter()
            .map(|at| [-at[0], -at[1], -at[2]])
            .collect();
        let small_at: Vec<[f64; 3]> = frame
            .iter()
            .flat_map(|axis| [*axis, [-axis[0], -axis[1], -axis[2]]])
            .collect();

        let arc = tile_arc(wm);
        let small_reach = SMALL_REACH
            .max(SMALL_REACH_TILES * arc)
            .min(SMALL_REACH_MOST);
        let big_reach = BIG_REACH.max(BIG_REACH_TILES * arc).min(BIG_REACH_MOST);
        let heart_reach = (HEART_SHARE * MAINLAND_REACH).max(HEART_TILES * arc);
        let small_zone = small_reach * (1.0 + SMALL_SWELL) + STRAIT_TILES * arc;
        let big_zone = big_reach * (1.0 + BIG_SWELL) + STRAIT_TILES * arc;

        let mainland_waves = waves(
            rng,
            &[
                (3.5, 5.5, 0.09),
                (5.5, 8.0, 0.07),
                (8.0, 11.0, 0.055),
                (11.0, 15.0, 0.04),
                (15.0, 20.0, 0.03),
            ],
        );
        let small_waves = waves(rng, &[(14.0, 20.0, 0.12), (20.0, 28.0, 0.1)]);
        let big_waves = waves(rng, &[(8.0, 14.0, 0.1), (14.0, 22.0, 0.08)]);

        // The lanes: from each continent's middle to the middle of each
        // island beside it. A small island is beside the two continents it
        // lies between, a large one beside every continent but the one it is
        // opposite.
        let mut lane_ends: Vec<([f64; 3], [f64; 3])> = Vec::new();
        for from in &mainland_at {
            for to in small_at.iter().chain(&big_at) {
                if angle(*from, *to) < std::f64::consts::FRAC_PI_2 {
                    lane_ends.push((*from, *to));
                }
            }
        }

        let mut shared: BTreeMap<Pos, Shared> = BTreeMap::new();
        let mut coast: BTreeMap<Pos, (bool, bool)> = BTreeMap::new();
        let mut layout = Layout {
            mainland: vec![BTreeSet::new(); 4],
            small: vec![BTreeSet::new(); 6],
            big: vec![BTreeSet::new(); 4],
            middles: Vec::new(),
            heart: BTreeSet::new(),
            lanes: BTreeSet::new(),
            mainland_at: mainland_at.clone(),
            small_at: small_at.clone(),
            big_at: big_at.clone(),
            big_reach,
        };
        let mut sea: BTreeSet<Pos> = BTreeSet::new();
        for cell in sphere.cells() {
            let twelve = head_of_twelve(cell.pos);
            let said = match shared.get(&twelve) {
                Some(said) => *said,
                None => {
                    let point = sphere.center(twelve)?;
                    let (_, off_small) = nearest(&small_at, point);
                    let (_, off_big) = nearest(&big_at, point);
                    let small = off_small <= SMALL_CORE_TILES * arc
                        || off_small
                            < small_reach * (1.0 + swell(&small_waves, point, SMALL_SWELL));
                    let big = off_big <= BIG_CORE_TILES * arc
                        || off_big < big_reach * (1.0 + swell(&big_waves, point, BIG_SWELL));
                    let lane = lane_ends
                        .iter()
                        .any(|(from, to)| angle_to_arc(point, *from, *to) <= LANE_HALF_TILES * arc);
                    let said = Shared {
                        small,
                        big,
                        strait: off_small < small_zone || off_big < big_zone,
                        lane,
                    };
                    shared.insert(twelve, said);
                    said
                }
            };
            if said.lane {
                layout.lanes.insert(cell.pos);
            }
            if said.small {
                layout.small[nearest(&small_at, cell.center).0].insert(cell.pos);
                continue;
            }
            if said.big {
                layout.big[nearest(&big_at, cell.center).0].insert(cell.pos);
                continue;
            }
            let four = head_of_four(cell.pos);
            let (ground, heart) = match coast.get(&four) {
                Some(drawn) => *drawn,
                None => {
                    let point = sphere.center(four)?;
                    let (_, off) = nearest(&mainland_at, point);
                    let reach =
                        MAINLAND_REACH * (1.0 + swell(&mainland_waves, point, MAINLAND_SWELL));
                    let drawn = (off < reach, off <= heart_reach);
                    coast.insert(four, drawn);
                    drawn
                }
            };
            if ground && !said.strait {
                layout.mainland[nearest(&mainland_at, cell.center).0].insert(cell.pos);
                if heart {
                    layout.heart.insert(cell.pos);
                }
            } else {
                sea.insert(cell.pos);
            }
        }
        // A middle is the tile a half-turn leaves where it is.
        for (island, at) in layout.small.iter().zip(&small_at) {
            if let Some(middle) = tile_at(*at).filter(|middle| island.contains(middle)) {
                layout.middles.push(middle);
            }
        }

        let (off_edge, depth) = steps_from(wm, sea.iter().copied());
        // The kept continent's middle, nudged toward one neighbour more than
        // another: a tile on the line between two boards and its copy further
        // along that line are then never exactly as near, and which is kept
        // is decided one way for the whole of the line's half.
        let seed = normalize([
            mainland_at[0][0]
                + 1.0e-3
                    * (0.3 * mainland_at[1][0] + 0.5 * mainland_at[2][0] + 0.2 * mainland_at[3][0]),
            mainland_at[0][1]
                + 1.0e-3
                    * (0.3 * mainland_at[1][1] + 0.5 * mainland_at[2][1] + 0.2 * mainland_at[3][1]),
            mainland_at[0][2]
                + 1.0e-3
                    * (0.3 * mainland_at[1][2] + 0.5 * mainland_at[2][2] + 0.2 * mainland_at[3][2]),
        ]);
        Some(Faces {
            likeness: Likeness::Turned,
            turns,
            images,
            seed,
            home: BTreeSet::new(),
            on_edge: BTreeMap::new(),
            off_edge,
            depth,
            edge_class: Vec::new(),
            middles: Vec::new(),
            reach: 0.0,
            sea,
            layout: Some(layout),
        })
    }

    /// Make a continent world's islands worth the voyage, and name its
    /// landmasses. Any other face world is left as it is.
    ///
    /// Run on the finished, copied world, before anyone is seated. Every
    /// change is made to all of a tile's copies at once, or follows from what
    /// stands on the tile and nothing else, so the world is still its own
    /// copy afterwards.
    ///
    /// * **Ground.** An island is where the kept board happened to be warm
    ///   or cold, and a prize that came up desert is no prize. Desert, tundra
    ///   and snow are made plains and grassland, and a mountain is levelled
    ///   to hills.
    /// * **Tribal Villages.** One at the middle of each small island, and one
    ///   in each third of a large one: the third nearest each of the three
    ///   continents it lies between. The villages the roll scattered there
    ///   are taken up first.
    /// * **Luxuries.** Six kinds, the ones the continents have fewest of and
    ///   none of where there are six such. Each pair of opposite small islands
    ///   carries one kind, a deposit on either side of its middle, and each
    ///   third of a large island carries another, so a large island holds
    ///   three kinds.
    /// * **Lanes.** The open ocean along each lane is made shallow.
    /// * **Continents.** Each of the four is its own, the small islands
    ///   together are a fifth and the large ones a sixth, so a city on an
    ///   island is a city on another continent to everyone.
    pub(super) fn dress(&self, wm: &mut WorldMap, rules: &Rules, rng: &mut Rng) {
        let Some(layout) = &self.layout else {
            return;
        };
        let village = crate::name!("goody_hut");

        // --- ground.
        for pos in layout.islands() {
            let river = wm.tiles[&pos].has_river();
            let tile = wm.tiles.get_mut(&pos).unwrap();
            let fertile = match tile.terrain.as_str() {
                "mountain" => {
                    tile.hills = true;
                    "plains"
                }
                "desert" => "plains",
                "tundra" | "snow" => "grassland",
                _ => {
                    if tile.improvement == Some(village) {
                        tile.improvement = None;
                    }
                    continue;
                }
            };
            tile.terrain = fertile.into();
            tile.feature = match tile.feature.as_deref() {
                Some("floodplains") if river => Some("plains_floodplains".into()),
                Some("forest") => tile.feature,
                _ => None,
            };
            if tile
                .resource
                .is_some_and(|resource| !fits(rules, tile, resource))
            {
                tile.resource = None;
            }
            if tile.improvement == Some(village) {
                tile.improvement = None;
            }
        }

        // --- luxuries. A kind is one an island can carry: found on open
        // grassland or plains, or in woods or rainforest, which either will
        // grow.
        let mut held: BTreeMap<Name, usize> = BTreeMap::new();
        for pos in layout.mainland.iter().flatten() {
            if let Some(resource) = wm.tiles[pos].resource {
                *held.entry(resource).or_default() += 1;
            }
        }
        let mut kinds: Vec<Name> = rules
            .resources
            .iter()
            .filter(|(_, spec)| spec.class == "luxury" && spec.frequency > 0)
            .filter(|(_, spec)| open_ground_for(spec).is_some() || cover_for(spec).is_some())
            .map(|(name, _)| *name)
            .collect();
        kinds.sort();
        for index in (1..kinds.len()).rev() {
            let other = rng.below(index + 1);
            kinds.swap(index, other);
        }
        kinds.sort_by_key_shared(|kind| held.get(kind).copied().unwrap_or(0));

        // Which continent a third of the first large island faces: the one
        // the turn about axis `k` carries the kept continent onto.
        let third_of = |pos: Pos, axis: usize| -> bool {
            wm.sphere()
                .and_then(|sphere| sphere.center(pos))
                .is_some_and(|center| nearest(&layout.mainland_at[1..], center).0 == axis)
        };
        let off = |pos: Pos, from: [f64; 3]| -> f64 {
            wm.sphere()
                .and_then(|sphere| sphere.center(pos))
                .map_or(f64::MAX, |center| angle(center, from))
        };
        let arc = tile_arc(wm);
        let mut villages: Vec<Pos> = Vec::new();
        let mut deposits: Vec<(Pos, Name)> = Vec::new();
        for axis in 0..3 {
            // The small island on this axis. Its middle takes the village;
            // the deposit goes beside the middle, where a city founded on
            // it works the deposit from its first turn.
            let island = &layout.small[2 * axis];
            let at = layout.small_at[2 * axis];
            let Some(middle) = island.iter().copied().min_by(|a, b| {
                off(*a, at)
                    .partial_cmp(&off(*b, at))
                    .unwrap()
                    .then(a.cmp(b))
            }) else {
                continue;
            };
            villages.push(middle);
            let mut beside: Vec<Pos> = island
                .iter()
                .copied()
                .filter(|pos| *pos != middle && off(*pos, at) <= 1.5 * arc)
                .collect();
            if beside.is_empty() {
                beside = island
                    .iter()
                    .copied()
                    .filter(|pos| *pos != middle)
                    .collect();
            }
            if !kinds.is_empty() && !beside.is_empty() {
                deposits.push((beside[rng.below(beside.len())], kinds[axis % kinds.len()]));
            }

            // The third of the first large island that faces this axis's
            // continent. Its village stands about halfway out from the
            // island's middle, and its deposit anywhere else in the third.
            let third: Vec<Pos> = layout.big[0]
                .iter()
                .copied()
                .filter(|pos| third_of(*pos, axis) && self.copies(*pos).len() == 4)
                .collect();
            let at = layout.big_at[0];
            let halfway = 0.55 * layout.big_reach;
            let Some(hut) = third.iter().copied().min_by(|a, b| {
                (off(*a, at) - halfway)
                    .abs()
                    .partial_cmp(&(off(*b, at) - halfway).abs())
                    .unwrap()
                    .then(a.cmp(b))
            }) else {
                continue;
            };
            villages.push(hut);
            let rest: Vec<Pos> = third.into_iter().filter(|pos| *pos != hut).collect();
            if !kinds.is_empty() && !rest.is_empty() {
                deposits.push((rest[rng.below(rest.len())], kinds[(3 + axis) % kinds.len()]));
            }
        }
        for (head, kind) in deposits {
            for pos in self.copies(head) {
                plant(rules, wm.tiles.get_mut(&pos).unwrap(), kind);
            }
        }
        if let Some(spec) = rules.improvements.get(village) {
            for head in villages {
                for pos in self.copies(head) {
                    let tile = wm.tiles.get_mut(&pos).unwrap();
                    if tile
                        .feature
                        .is_some_and(|feature| !spec.feature.contains(&feature))
                    {
                        tile.feature = None;
                    }
                    tile.resource = None;
                    tile.improvement = Some(village);
                }
            }
        }

        // --- lanes. Nothing the roll puts on a tile of water is put on open
        // ocean, so there is nothing on these to keep or to take off.
        for pos in &layout.lanes {
            let tile = wm.tiles.get_mut(pos).unwrap();
            if tile.terrain == "ocean" {
                tile.terrain = "coast".into();
            }
        }

        // --- continents.
        let named = layout
            .mainland
            .iter()
            .enumerate()
            .chain(layout.small.iter().map(|island| (4, island)))
            .chain(layout.big.iter().map(|island| (5, island)));
        for (continent, body) in named {
            for pos in body {
                let tile = wm.tiles.get_mut(pos).unwrap();
                tile.continent = (!rules.is_water(tile)).then_some(continent);
            }
        }
    }
}

/// The open ground a resource is found on that an island has: grassland or
/// plains.
fn open_ground_for(spec: &crate::rules::ResourceSpec) -> Option<Name> {
    spec.terrain
        .iter()
        .copied()
        .find(|terrain| matches!(terrain.as_str(), "grassland" | "plains"))
}

/// The cover a resource is found under that an island's ground will grow:
/// woods or rainforest.
fn cover_for(spec: &crate::rules::ResourceSpec) -> Option<Name> {
    spec.feature
        .iter()
        .copied()
        .find(|feature| matches!(feature.as_str(), "forest" | "jungle"))
}

/// Whether a resource could have been rolled on a tile as it stands: under a
/// feature it lists, or on bare terrain it lists, on hills or flat ground as
/// it asks. The rule the resource pass places by.
pub(super) fn fits(rules: &Rules, tile: &crate::world::Tile, resource: Name) -> bool {
    let Some(spec) = rules.resources.get(resource) else {
        return false;
    };
    let by_feature = tile
        .feature
        .is_some_and(|feature| spec.feature.contains(&feature));
    let by_terrain = tile.feature.is_none() && spec.on_bare_ground(tile.terrain, tile.hills);
    (by_feature || by_terrain) && spec.hills.is_none_or(|want| want == tile.hills)
}

/// Put a deposit on an island tile, and make the tile ground the deposit is
/// found on: open grassland or plains where it is found on those, and woods
/// or rainforest where it is found only under them.
fn plant(rules: &Rules, tile: &mut crate::world::Tile, resource: Name) {
    let Some(spec) = rules.resources.get(resource) else {
        return;
    };
    if let Some(open) = open_ground_for(spec) {
        if !spec.on_bare_ground(tile.terrain, tile.hills) {
            tile.terrain = open;
            if !spec.on_bare_ground(open, tile.hills) {
                tile.hills = false;
            }
        }
        tile.feature = None;
    } else if let Some(cover) = cover_for(spec) {
        // Rainforest grows on plains and nowhere else.
        if cover == "jungle" {
            tile.terrain = "plains".into();
        }
        tile.feature = Some(cover);
    }
    if let Some(want) = spec.hills {
        tile.hills = want;
    }
    tile.improvement = None;
    tile.resource = Some(resource);
}

#[cfg(test)]
#[path = "continents_tests.rs"]
mod tests;
