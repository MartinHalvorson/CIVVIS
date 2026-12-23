use super::*;
use crate::setup::{MapPoles, MapScript, MapTopology};

/// Mirror Tennis Ball at a Tiny world's size, for four with six city-states.
const OFFERED: (i32, i32, usize, usize) = (60, 38, 4, 6);

const SEEDS: [u64; 8] = [1, 7, 42, 1013, 38_412, 900_001, 31_337, 5];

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
        MapScript::MirrorTennisBall,
        // Asked for flat on purpose: the world is a globe regardless.
        MapTopology::Flat,
        MapPoles::Poles,
        &mut rng,
    )
}

fn world(seed: u64) -> (WorldMap, Vec<Pos>) {
    world_of(seed, OFFERED)
}

fn walks(rules: &Rules, wm: &WorldMap, pos: Pos) -> bool {
    let tile = &wm.tiles[&pos];
    !rules.is_water(tile) && rules.is_passable(tile)
}

/// The half-turns are the whole mechanism, so they are checked as what they
/// claim to be: each sends every tile to a tile, each tile once, keeps
/// neighbours neighbours and is its own undoing. The seam is sea in every
/// copy, the kept half-lobe is one tile of every four it names, and the two
/// lobes are two bodies of ground with the seam between them.
#[cfg(any())]
fn every_half_turn_carries_the_globe_and_its_seam_onto_itself() {
    for frequency in [4, 6, 10, 12, 16, 22] {
        let wm = WorldMap::globe(frequency);
        let lobes = Faces::lobes(&wm).expect("a globe has the three half-turns");
        assert_eq!(lobes.boards(), 4);
        for image in &lobes.images {
            let reached: BTreeSet<Pos> = image.values().copied().collect();
            assert_eq!(reached.len(), wm.tiles.len(), "frequency {frequency}");
            for (pos, moved) in image {
                assert_eq!(image[moved], *pos, "a half-turn twice is no turn");
                for neighbor in wm.neighbors(*pos) {
                    assert!(wm.neighbors(*moved).contains(&image[&neighbor]));
                }
                assert_eq!(lobes.sea.contains(pos), lobes.sea.contains(moved));
                assert_eq!(
                    lobes.on_edge.contains_key(pos),
                    lobes.on_edge.contains_key(moved)
                );
            }
        }
        for pos in &lobes.home {
            let copies = lobes.copies(*pos);
            assert_eq!(copies.len(), 4, "frequency {frequency}: {pos:?}");
            assert_eq!(
                copies
                    .iter()
                    .filter(|copy| lobes.home.contains(copy))
                    .count(),
                1
            );
        }
        // Every tile is a copy of one tile that is its own source.
        let sphere = wm.sphere().unwrap();
        let source = lobes.sources(sphere).unwrap();
        for (pos, from) in &source {
            assert_eq!(source[from], *from);
            assert!(lobes.copies(*from).contains(pos));
            if lobes.home.contains(from) {
                continue;
            }
            assert!(
                lobes.sea.contains(pos) || lobes.on_edge.contains_key(pos),
                "frequency {frequency}: dry tile {pos:?} off the waist has no home copy"
            );
        }
        // Two lobes: the ground off the seam is two bodies, each the other's
        // copy. Nothing crosses a waist except through its line: off the
        // line, each lobe is two bodies more.
        let dry: BTreeSet<Pos> = wm
            .tiles
            .keys()
            .copied()
            .filter(|pos| !lobes.sea.contains(pos))
            .collect();
        let bodies = connected_components(&wm, &dry);
        assert_eq!(bodies.len(), 2, "frequency {frequency}");
        assert_eq!(bodies[0].len(), bodies[1].len());
        let off_line: BTreeSet<Pos> = dry
            .iter()
            .copied()
            .filter(|pos| !lobes.on_edge.contains_key(pos))
            .collect();
        let halves = connected_components(&wm, &off_line);
        assert_eq!(halves.len(), 4, "frequency {frequency}");
        assert!(halves.iter().all(|half| half.len() == halves[0].len()));
        // The middle of each lobe is a tile, and it is on the waist.
        let middles = lobes
            .on_edge
            .values()
            .filter(|edges| edges[0].1 < 0.5)
            .count();
        assert_eq!(middles, 2, "frequency {frequency}");
    }
}

/// Every tile, river and cliff is the same in all four boards, the seats are
/// copies of one seat with the same view of everyone else, two to a lobe, and
/// each is well inside its own half.
#[cfg(any())]
fn a_mirror_tennis_ball_is_the_same_board_four_times() {
    let rules = Rules::embedded();
    let (_, _, majors, minors) = OFFERED;
    for seed in SEEDS {
        let (wm, spawns) = world(seed);
        // A Tiny world's globe is frequency 15; this one is the next even.
        assert_eq!(wm.topology, crate::world::Topology::Globe(16));
        let lobes = Faces::lobes(&wm).unwrap();
        for image in &lobes.images {
            for (pos, moved) in image {
                let (a, b) = (&wm.tiles[pos], &wm.tiles[moved]);
                assert_eq!(
                    (a.terrain, a.hills, a.feature, a.resource, a.improvement),
                    (b.terrain, b.hills, b.feature, b.resource, b.improvement),
                    "seed {seed}: {pos:?} is not its copy {moved:?}"
                );
                assert_eq!(a.continent, b.continent);
                for neighbor in wm.neighbors(*pos) {
                    assert_eq!(
                        wm.has_river_edge(*pos, neighbor),
                        wm.has_river_edge(*moved, image[&neighbor]),
                        "seed {seed}: the river on {pos:?}-{neighbor:?} is in one board only"
                    );
                    assert_eq!(
                        wm.has_cliff_edge(*pos, neighbor),
                        wm.has_cliff_edge(*moved, image[&neighbor]),
                    );
                }
            }
        }
        for pos in &lobes.sea {
            assert!(rules.is_water(&wm.tiles[pos]), "seed {seed}: seam {pos:?}");
        }
        assert!(wm
            .tiles
            .values()
            .all(|tile| !tile.feature.is_some_and(|feature| rules
                .features
                .get(feature)
                .is_some_and(|feature| feature.natural_wonder))));

        assert_eq!(spawns.len(), majors + minors, "seed {seed}");
        let distinct: BTreeSet<Pos> = spawns.iter().copied().collect();
        assert_eq!(distinct.len(), spawns.len(), "seed {seed}");
        let capitals: BTreeSet<Pos> = spawns[..majors].iter().copied().collect();
        let city_states: BTreeSet<Pos> = spawns[majors..].iter().copied().collect();
        for image in &lobes.images {
            for capital in &capitals {
                assert!(capitals.contains(&image[capital]), "seed {seed}");
            }
            for city_state in &city_states {
                assert!(city_states.contains(&image[city_state]), "seed {seed}");
            }
        }
        for capital in &capitals {
            assert!(
                lobes.off_border(*capital) >= MAJOR_START_BUFFER as f64 / 2.0,
                "seed {seed}: capital {capital:?} stands {} from a border",
                lobes.off_border(*capital)
            );
        }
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
        // Two to a lobe: by land a capital reaches exactly one other.
        let walkable: BTreeSet<Pos> = wm
            .tiles
            .keys()
            .copied()
            .filter(|pos| walks(&rules, &wm, *pos))
            .collect();
        let bodies = connected_components(&wm, &walkable);
        for capital in &capitals {
            let body = bodies.iter().find(|body| body.contains(capital)).unwrap();
            let sharing = capitals.iter().filter(|other| body.contains(other)).count();
            assert!(sharing <= 2, "seed {seed}: {sharing} capitals on one lobe");
        }
    }
}

/// The waist of each lobe is its border: mostly shut, open at its middle.
/// Unless the border is a channel, the two capitals of a lobe can walk to
/// each other, and the middle of the waist is ground either way.
#[cfg(any())]
fn each_lobe_is_split_at_its_waist_with_a_pass_at_the_middle() {
    let rules = Rules::embedded();
    for seed in SEEDS.into_iter().chain(3000..3008) {
        let (wm, spawns) = world(seed);
        let lobes = Faces::lobes(&wm).unwrap();
        for border in 0..2 {
            let line: Vec<(Pos, f64)> = lobes
                .on_edge
                .iter()
                .filter(|(_, edges)| edges[0].0 == border)
                .map(|(pos, edges)| (*pos, edges[0].1))
                .collect();
            assert!(line.len() >= 10, "seed {seed}: a waist of {}", line.len());
            let open = line
                .iter()
                .filter(|(pos, _)| walks(&rules, &wm, *pos))
                .count();
            assert!(
                line.iter()
                    .any(|(pos, out)| *out <= 2.0 && walks(&rules, &wm, *pos)),
                "seed {seed}: waist {border} is shut at its middle"
            );
            assert!(
                open * 100 <= line.len() * 60,
                "seed {seed}: waist {border} is {open} of {} open, which is no border",
                line.len()
            );
        }
        let walkable: BTreeSet<Pos> = wm
            .tiles
            .keys()
            .copied()
            .filter(|pos| walks(&rules, &wm, *pos))
            .collect();
        let bodies = connected_components(&wm, &walkable);
        let partners = spawns[1..OFFERED.2]
            .iter()
            .filter(|other| {
                bodies
                    .iter()
                    .any(|body| body.contains(&spawns[0]) && body.contains(other))
            })
            .count();
        assert_eq!(
            partners, 1,
            "seed {seed}: the first capital walks to {partners} others"
        );
    }
}

/// Two seats open on opposite lobes, and any table is seated on ground.
#[cfg(any())]
fn a_mirror_tennis_ball_seats_other_tables_too() {
    let rules = Rules::embedded();
    for (seed, table) in [
        (11, (44, 26, 2, 3)),
        (12, (74, 46, 6, 10)),
        (13, (60, 38, 3, 0)),
    ] {
        let (wm, spawns) = world_of(seed, table);
        assert_eq!(spawns.len(), table.2 + table.3, "{table:?}");
        let distinct: BTreeSet<Pos> = spawns.iter().copied().collect();
        assert_eq!(distinct.len(), spawns.len(), "{table:?}");
        for spawn in &spawns {
            assert!(walks(&rules, &wm, *spawn), "{table:?}");
        }
        if table.2 == 2 {
            let walkable: BTreeSet<Pos> = wm
                .tiles
                .keys()
                .copied()
                .filter(|pos| walks(&rules, &wm, *pos))
                .collect();
            let bodies = connected_components(&wm, &walkable);
            assert!(
                !bodies
                    .iter()
                    .any(|body| body.contains(&spawns[0]) && body.contains(&spawns[1])),
                "a duel's two capitals share a lobe"
            );
        }
    }
}

#[cfg(any())]
fn a_mirror_tennis_ball_changes_with_its_seed_and_only_with_it() {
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
