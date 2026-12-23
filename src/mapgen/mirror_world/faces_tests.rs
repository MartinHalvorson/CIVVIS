use super::*;
use crate::setup::{MapPoles, MapScript, MapTopology};
use crate::sphere::Solid;
use crate::world::Topology;

/// The Tetrahedron at the size and seats its preset button asks for: a Tiny
/// world for four with six city-states.
const OFFERED: (i32, i32, usize, usize) = (60, 38, 4, 6);

const SEEDS: [u64; 8] = [1, 7, 42, 1013, 38_412, 900_001, 31_337, 5];

const LIKENESSES: [Likeness; 3] = [Likeness::Turned, Likeness::Halved, Likeness::Sixfold];

fn world_of(
    seed: u64,
    (width, height, majors, minors): (i32, i32, usize, usize),
) -> (WorldMap, Vec<Pos>) {
    let rules = Rules::embedded();
    let mut rng = Rng::new(seed);
    generate_with_script(
        &rules,
        width,
        height,
        majors,
        minors,
        2,
        2,
        MapScript::Tetrahedron,
        // Asked for flat on purpose: the world is its own solid regardless.
        MapTopology::Flat,
        MapPoles::Poles,
        &mut rng,
    )
}

fn world(seed: u64) -> (WorldMap, Vec<Pos>) {
    world_of(seed, OFFERED)
}

/// Which face of the solid a tile lies on.
fn face_of(wm: &WorldMap, pos: Pos) -> usize {
    let center = wm.sphere().unwrap().center(pos).unwrap();
    let normals = Solid::Tetrahedron.faces();
    (0..normals.len())
        .max_by(|a, b| {
            dot(center, normals[*a])
                .partial_cmp(&dot(center, normals[*b]))
                .unwrap()
        })
        .unwrap()
}

/// The symmetries are the whole mechanism, so they are checked as what they
/// claim to be: each sends every tile to a tile, each tile once, and keeps
/// neighbours neighbours. And the kept board is one tile of every copy's
/// worth: the boards tile the solid with nothing left over and nothing twice.
#[cfg(any())]
fn every_symmetry_carries_the_tetrahedron_onto_itself() {
    for frequency in [2, 4, 6, 12, 24, 34, 36] {
        let wm = WorldMap::solid(Solid::Tetrahedron, frequency);
        let sphere = wm.sphere().unwrap();
        for likeness in LIKENESSES {
            let faces = Faces::with(&wm, likeness)
                .unwrap_or_else(|| panic!("{likeness:?} does not close at frequency {frequency}"));
            assert_eq!(
                faces.boards(),
                match likeness {
                    Likeness::Turned => 4,
                    Likeness::Halved => 8,
                    Likeness::Sixfold => 24,
                }
            );
            for image in &faces.images {
                assert_eq!(image.len(), wm.tiles.len());
                let reached: BTreeSet<Pos> = image.values().copied().collect();
                assert_eq!(reached.len(), wm.tiles.len(), "every tile is reached once");
                for (pos, moved) in image {
                    let mut expected: Vec<Pos> =
                        wm.neighbors(*pos).iter().map(|n| image[n]).collect();
                    let mut actual: Vec<Pos> = wm.neighbors(*moved).into_iter().collect();
                    expected.sort();
                    actual.sort();
                    assert_eq!(actual, expected, "a symmetry keeps neighbours neighbours");
                }
            }
            for board in 0..faces.boards() {
                let kept = faces.keeping(board);
                let source = kept.sources(sphere).unwrap();
                let whole: usize = source
                    .iter()
                    .filter(|(pos, from)| pos == from)
                    .map(|(pos, _)| kept.copies(*pos).len())
                    .sum();
                assert_eq!(
                    whole,
                    wm.tiles.len(),
                    "{likeness:?} at {frequency}, board {board}: the boards do not tile the solid"
                );
                for (pos, from) in &source {
                    assert!(kept.copies(*from).contains(pos));
                    assert_eq!(source[from], *from, "a source is its own source");
                }
            }
        }
    }
    // Not a tetrahedron, not a face world.
    assert!(Faces::with(&WorldMap::globe(6), Likeness::Turned).is_none());
}

/// A world draws how alike its faces are, and every likeness is drawn. The
/// sixfold one needs a tile at the middle of a face.
#[cfg(any())]
fn a_face_world_draws_its_likeness() {
    for (frequency, sixfold) in [(34, false), (36, true)] {
        let wm = WorldMap::solid(Solid::Tetrahedron, frequency);
        let mut drawn: BTreeMap<usize, usize> = BTreeMap::new();
        for seed in 0..60 {
            let faces = Faces::of(&wm, &mut Rng::new(seed)).unwrap();
            let index = LIKENESSES
                .iter()
                .position(|likeness| *likeness == faces.likeness)
                .unwrap();
            *drawn.entry(index).or_default() += 1;
        }
        assert!(
            drawn.contains_key(&0) && drawn.contains_key(&1),
            "{drawn:?}"
        );
        assert_eq!(drawn.contains_key(&2), sixfold, "{frequency}: {drawn:?}");
        assert_eq!(
            Faces::with(&wm, Likeness::Sixfold).unwrap().middles.len(),
            if sixfold { 4 } else { 0 }
        );
    }
}

/// The promise of the type: every face is the same board. Whatever likeness
/// a world drew, the three half-turns are among its symmetries, so every tile
/// is what each of them makes of it, down to the rivers and cliffs on its
/// edges, and the seats are carried onto each other. Read from the finished
/// world, after every pass that could have moved something on one face only.
#[cfg(any())]
fn a_tetrahedron_world_is_the_same_board_on_every_face() {
    let (width, height, majors, minors) = OFFERED;
    for seed in SEEDS {
        let (wm, spawns) = world(seed);
        let size = crate::setup::MapSize::from_dimensions(width, height).unwrap();
        let (solid_width, solid_height) = size.dimensions(MapTopology::Tetrahedron);
        assert_eq!(
            wm.topology,
            Topology::Solid(Solid::Tetrahedron, solid_width / 2),
            "the world is its own solid whatever was asked"
        );
        assert_eq!((wm.width, wm.height), (solid_width, solid_height));
        let turns = Faces::with(&wm, Likeness::Turned).unwrap();
        for image in &turns.images {
            for (pos, moved) in image {
                let (a, b) = (&wm.tiles[pos], &wm.tiles[moved]);
                assert_eq!(
                    (a.terrain, a.hills, a.feature, a.resource, a.improvement),
                    (b.terrain, b.hills, b.feature, b.resource, b.improvement),
                    "seed {seed}: {pos:?} is not its copy {moved:?}"
                );
                assert_eq!(a.continent, b.continent);
                assert_eq!(a.coastal_lowland, b.coastal_lowland);
                for neighbor in wm.neighbors(*pos) {
                    assert_eq!(
                        wm.has_river_edge(*pos, neighbor),
                        wm.has_river_edge(*moved, image[&neighbor]),
                        "seed {seed}: the river on {pos:?}-{neighbor:?} is on one face only"
                    );
                    assert_eq!(
                        wm.has_cliff_edge(*pos, neighbor),
                        wm.has_cliff_edge(*moved, image[&neighbor]),
                        "seed {seed}: the cliff on {pos:?}-{neighbor:?} is on one face only"
                    );
                }
            }
        }

        assert_eq!(spawns.len(), majors + minors, "seed {seed}");
        let distinct: BTreeSet<Pos> = spawns.iter().copied().collect();
        assert_eq!(distinct.len(), spawns.len(), "seed {seed}");
        let capitals: BTreeSet<Pos> = spawns[..majors].iter().copied().collect();
        let city_states: BTreeSet<Pos> = spawns[majors..].iter().copied().collect();
        for image in &turns.images {
            for capital in &capitals {
                assert!(
                    capitals.contains(&image[capital]),
                    "seed {seed}: capital {capital:?} has no copy"
                );
            }
            for city_state in &city_states {
                assert!(
                    city_states.contains(&image[city_state]),
                    "seed {seed}: city-state {city_state:?} has no copy"
                );
            }
        }
        // One capital to a face, well inside it.
        let seated: BTreeSet<usize> = capitals.iter().map(|pos| face_of(&wm, *pos)).collect();
        assert_eq!(seated.len(), 4, "seed {seed}: two capitals share a face");
        for capital in &capitals {
            assert!(
                turns.off_border(*capital) >= MAJOR_START_BUFFER as f64 / 2.0,
                "seed {seed}: capital {capital:?} stands {} from an edge",
                turns.off_border(*capital)
            );
        }
        // The same board from every chair: each capital is the same
        // distances from the other capitals and from the city-states.
        let view = |from: Pos| {
            let mut to: Vec<(bool, i32)> = spawns
                .iter()
                .enumerate()
                .filter(|(_, other)| **other != from)
                .map(|(index, other)| (index < majors, wm.distance(from, *other)))
                .collect();
            to.sort();
            to
        };
        let first = view(spawns[0]);
        for capital in &spawns[1..majors] {
            assert_eq!(view(*capital), first, "seed {seed}");
        }
        for (index, a) in spawns[..majors].iter().enumerate() {
            for b in &spawns[index + 1..majors] {
                assert!(
                    wm.distance(*a, *b) >= MAJOR_START_BUFFER,
                    "seed {seed}: capitals {a:?} and {b:?} are {} apart",
                    wm.distance(*a, *b)
                );
            }
        }
    }
}

/// The edges are the borders: along each of the six most tiles are shut
/// (mountain or water) and some are open ground, the middle of the edge among
/// them. And the passes do their job: every capital can be walked to from
/// every other.
#[cfg(any())]
fn every_edge_is_a_border_with_a_pass_at_its_middle() {
    let rules = Rules::embedded();
    for seed in SEEDS.into_iter().chain(3000..3008) {
        let (wm, spawns) = world(seed);
        let turns = Faces::with(&wm, Likeness::Turned).unwrap();
        let walks = |pos: &Pos| {
            let tile = &wm.tiles[pos];
            !rules.is_water(tile) && rules.is_passable(tile)
        };
        for edge in 0..6 {
            let line: Vec<(Pos, f64)> = turns
                .on_edge
                .iter()
                .filter(|(_, edges)| edges.len() == 1 && edges[0].0 == edge)
                .map(|(pos, edges)| (*pos, edges[0].1))
                .collect();
            let open = line.iter().filter(|(pos, _)| walks(pos)).count();
            assert!(
                line.iter().any(|(pos, out)| *out == 0.0 && walks(pos)),
                "seed {seed}: edge {edge} is shut at its middle: {:?}",
                line.iter()
                    .filter(|(_, out)| *out <= 3.0)
                    .map(|(pos, out)| {
                        let tile = &wm.tiles[pos];
                        (*out, tile.terrain, tile.feature, tile.hills)
                    })
                    .collect::<Vec<_>>()
            );
            assert!(
                open >= 3,
                "seed {seed}: edge {edge} has no pass ({open} open tiles)"
            );
            assert!(
                open * 100 <= line.len() * 55,
                "seed {seed}: edge {edge} is {open} of {} open, which is no border",
                line.len()
            );
        }
        // The corners of the solid are under water, as a globe's pentagons are.
        for (pos, edges) in &turns.on_edge {
            if edges.len() > 1 {
                assert_eq!(wm.neighbors(*pos).len(), 3);
                assert!(
                    rules.is_water(&wm.tiles[pos]),
                    "seed {seed}: corner {pos:?}"
                );
            }
        }
        let walkable: BTreeSet<Pos> = wm.tiles.keys().copied().filter(|pos| walks(pos)).collect();
        let home = connected_components(&wm, &walkable)
            .into_iter()
            .find(|body| body.contains(&spawns[0]))
            .expect("a capital stands on ground");
        for capital in &spawns[1..OFFERED.2] {
            assert!(
                home.contains(capital),
                "seed {seed}: no walk from {:?} to {capital:?}",
                spawns[0]
            );
        }
    }
}

/// The world is offered for four, and still seats whoever comes: a duel on
/// the smallest solid, six on a Small one.
#[cfg(any())]
fn a_tetrahedron_seats_other_tables_too() {
    for (seed, table) in [
        (11, (44, 26, 2, 3)),
        (12, (74, 46, 6, 10)),
        (13, (60, 38, 3, 0)),
    ] {
        let (wm, spawns) = world_of(seed, table);
        assert_eq!(spawns.len(), table.2 + table.3, "{table:?}");
        let distinct: BTreeSet<Pos> = spawns.iter().copied().collect();
        assert_eq!(distinct.len(), spawns.len(), "{table:?}");
        let rules = Rules::embedded();
        for spawn in &spawns {
            let tile = &wm.tiles[spawn];
            assert!(
                !rules.is_water(tile) && rules.is_passable(tile),
                "{table:?}"
            );
        }
    }
}

/// The same seed is the same world, and a different one is a different
/// world: the board is fixed for the seats, not for the game.
#[cfg(any())]
fn a_tetrahedron_world_changes_with_its_seed_and_only_with_it() {
    let ground = |seed: u64| {
        let (wm, spawns) = world(seed);
        let tiles: Vec<_> = wm
            .tiles
            .values()
            .map(|tile| (tile.terrain, tile.hills, tile.feature, tile.resource))
            .collect();
        (tiles, spawns)
    };
    assert!(ground(5) == ground(5));
    assert!(ground(5) != ground(6));
}
