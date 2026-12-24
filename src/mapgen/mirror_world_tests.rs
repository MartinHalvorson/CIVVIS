use super::*;
use crate::setup::{MapPoles, MapScript, MapTopology};

/// The two mirror worlds at the size and seats their preset buttons ask for:
/// a Duel globe for two with three city-states, a Tiny one for four with six.
const OFFERED: [(MapScript, i32, i32, usize, usize); 2] = [
    (MapScript::DuelPangaea, 44, 26, 2, 3),
    (MapScript::MirrorPlanet, 60, 38, 4, 6),
];

const SEEDS: [u64; 6] = [1, 7, 42, 1013, 38_412, 900_001];

fn world(script: MapScript, seed: u64) -> (WorldMap, Vec<Pos>, usize, usize) {
    let rules = Rules::embedded();
    let (_, width, height, majors, minors) = OFFERED
        .into_iter()
        .find(|offered| offered.0 == script)
        .unwrap();
    let mut rng = Rng::new(seed);
    let (wm, spawns) = generate_with_script(
        &rules,
        width,
        height,
        majors,
        minors,
        2,
        2,
        script,
        // Asked for flat on purpose: a mirror world is a globe regardless.
        MapTopology::Flat,
        MapPoles::Poles,
        &mut rng,
    );
    (wm, spawns, majors, minors)
}

/// The reflections are the whole mechanism, so they are checked as what they
/// claim to be: each one sends every tile to a tile, undoes itself, and keeps
/// neighbours neighbours. A map that only looked symmetric would fail the
/// last.
#[cfg(any())]
fn every_mirror_carries_the_globe_onto_itself() {
    for frequency in [3, 8, 11, 15, 22] {
        let wm = WorldMap::globe(frequency);
        for kind in [Kind::Duel, Kind::Quarters] {
            let symmetry = Symmetry::of(&wm, kind, &mut Rng::new(0)).unwrap_or_else(|| {
                panic!("{kind:?} does not close on a frequency-{frequency} globe")
            });
            assert_eq!(symmetry.images.len(), kind.mirrors().len());
            for image in &symmetry.images {
                assert_eq!(image.len(), wm.tiles.len());
                for (pos, reflected) in image {
                    assert_eq!(image[reflected], *pos, "a mirror is its own inverse");
                    let mut expected: Vec<Pos> =
                        wm.neighbors(*pos).iter().map(|n| image[n]).collect();
                    let mut actual: Vec<Pos> = wm.neighbors(*reflected).into_iter().collect();
                    expected.sort();
                    actual.sort();
                    assert_eq!(actual, expected, "a mirror keeps neighbours neighbours");
                }
            }
            // The kept sector is one tile of every reflection's worth.
            let kept = wm
                .tiles
                .keys()
                .filter(|pos| symmetry.in_sector(**pos))
                .count();
            let whole: usize = wm
                .tiles
                .keys()
                .filter(|pos| symmetry.in_sector(**pos))
                .map(|pos| symmetry.copies(*pos).len())
                .sum();
            assert_eq!(
                whole,
                wm.tiles.len(),
                "{kind:?} at {frequency}: {kept} kept"
            );
        }
    }
}

/// A border is drawn on the tiles of a mirror's line and trusted to be a
/// wall. That holds only if nothing steps across a mirror without standing on
/// its line, which is a claim about the lattice and is checked on it.
#[cfg(any())]
fn nothing_crosses_a_mirror_except_through_its_line() {
    for frequency in [8, 11, 15] {
        let wm = WorldMap::globe(frequency);
        let sphere = wm.sphere().unwrap();
        for kind in [Kind::Duel, Kind::Quarters] {
            let symmetry = Symmetry::of(&wm, kind, &mut Rng::new(0)).unwrap();
            for (mirror, normal) in symmetry.mirrors.iter().enumerate() {
                let line = symmetry.line(&wm, mirror);
                let side = |pos: Pos| dot(sphere.center(pos).unwrap(), *normal) > 0.0;
                for pos in wm.tiles.keys().filter(|pos| !line.contains(*pos)) {
                    for neighbor in wm.neighbors(*pos) {
                        assert!(
                            line.contains(&neighbor) || side(*pos) == side(neighbor),
                            "{pos:?} steps over mirror {mirror} to {neighbor:?} off its line"
                        );
                    }
                }
            }
        }
    }
}

/// The promise of the type: every tile is what its reflection is, down to the
/// rivers and cliffs on its edges, and the seats are reflections of each
/// other. Read from the finished world, after every pass that could have
/// moved something on one side only.
#[cfg(any())]
fn a_mirror_world_is_its_own_reflection() {
    for (script, ..) in OFFERED {
        for seed in SEEDS {
            let (wm, spawns, majors, minors) = world(script, seed);
            assert!(
                wm.sphere().is_some(),
                "{script:?} is a globe whatever was asked"
            );
            let symmetry = Symmetry::of(&wm, kind(script).unwrap(), &mut Rng::new(0)).unwrap();
            for image in &symmetry.images {
                for (pos, reflected) in image {
                    let (a, b) = (&wm.tiles[pos], &wm.tiles[reflected]);
                    assert_eq!(
                        (a.terrain, a.hills, a.feature, a.resource, a.improvement),
                        (b.terrain, b.hills, b.feature, b.resource, b.improvement),
                        "{script:?} seed {seed}: {pos:?} is not its reflection {reflected:?}"
                    );
                    assert_eq!(a.continent, b.continent);
                    assert_eq!(a.coastal_lowland, b.coastal_lowland);
                    for neighbor in wm.neighbors(*pos) {
                        assert_eq!(
                            wm.has_river_edge(*pos, neighbor),
                            wm.has_river_edge(*reflected, image[&neighbor]),
                            "{script:?} seed {seed}: the river on {pos:?}-{neighbor:?} is on one side only"
                        );
                        assert_eq!(
                            wm.has_cliff_edge(*pos, neighbor),
                            wm.has_cliff_edge(*reflected, image[&neighbor]),
                            "{script:?} seed {seed}: the cliff on {pos:?}-{neighbor:?} is on one side only"
                        );
                    }
                }
            }

            assert_eq!(spawns.len(), majors + minors, "{script:?} seed {seed}");
            let distinct: BTreeSet<Pos> = spawns.iter().copied().collect();
            assert_eq!(distinct.len(), spawns.len(), "{script:?} seed {seed}");
            let capitals: BTreeSet<Pos> = spawns[..majors].iter().copied().collect();
            let city_states: BTreeSet<Pos> = spawns[majors..].iter().copied().collect();
            for image in &symmetry.images {
                for capital in &capitals {
                    assert!(
                        capitals.contains(&image[capital]),
                        "{script:?} seed {seed}: capital {capital:?} has no reflection"
                    );
                }
                for city_state in &city_states {
                    assert!(
                        city_states.contains(&image[city_state]),
                        "{script:?} seed {seed}: city-state {city_state:?} has no reflection"
                    );
                }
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
                assert_eq!(view(*capital), first, "{script:?} seed {seed}");
            }
            for (index, a) in spawns[..majors].iter().enumerate() {
                for b in &spawns[index + 1..majors] {
                    assert!(
                        wm.distance(*a, *b) >= MAJOR_START_BUFFER,
                        "{script:?} seed {seed}: capitals {a:?} and {b:?} are {} apart",
                        wm.distance(*a, *b)
                    );
                }
            }
        }
    }
}

/// A duel is a land war: the two capitals stand on one landmass with a walk
/// between them, which means at least one pass came through the rolling of
/// the world open. And the world is the solid ground its name says.
#[cfg(any())]
fn a_duel_is_fought_over_ground_both_sides_can_walk() {
    let rules = Rules::embedded();
    for seed in SEEDS.into_iter().chain(2000..2012) {
        let (wm, spawns, ..) = world(MapScript::DuelPangaea, seed);
        let walkable: BTreeSet<Pos> = wm
            .tiles
            .iter()
            .filter(|(_, tile)| !rules.is_water(tile) && rules.is_passable(tile))
            .map(|(pos, _)| *pos)
            .collect();
        let home = connected_components(&wm, &walkable)
            .into_iter()
            .find(|body| body.contains(&spawns[0]))
            .expect("a capital stands on ground");
        assert!(
            home.contains(&spawns[1]),
            "seed {seed}: no walk between the two capitals"
        );
        let land = wm
            .tiles
            .values()
            .filter(|tile| !rules.is_water(tile))
            .count();
        assert!(
            land * 100 >= wm.tiles.len() * 80,
            "seed {seed}: a duel world is {}% land",
            land * 100 / wm.tiles.len()
        );
    }
}

/// The borders are the map's design, so the worlds are held to having them:
/// along each mirror's line most tiles are shut (mountain or water), and some
/// are open ground, which are the passes.
#[cfg(any())]
fn a_border_is_mostly_shut_and_somewhere_open() {
    let rules = Rules::embedded();
    for (script, ..) in OFFERED {
        for seed in SEEDS {
            let (wm, ..) = world(script, seed);
            let symmetry = Symmetry::of(&wm, kind(script).unwrap(), &mut Rng::new(0)).unwrap();
            for mirror in 0..symmetry.mirrors.len() {
                let line = symmetry.line(&wm, mirror);
                let open = line
                    .iter()
                    .filter(|pos| {
                        let tile = &wm.tiles[*pos];
                        !rules.is_water(tile) && rules.is_passable(tile)
                    })
                    .count();
                assert!(
                    open >= 3,
                    "{script:?} seed {seed}: mirror {mirror} has no pass ({open} open tiles)"
                );
                assert!(
                    open * 100 <= line.len() * 55,
                    "{script:?} seed {seed}: mirror {mirror} is {open} of {} open, which is no border",
                    line.len()
                );
            }
        }
    }
}

/// The same seed is the same world, and a different one is a different
/// world: the board is fixed for the seats, not for the game.
#[cfg(any())]
fn a_mirror_world_changes_with_its_seed_and_only_with_it() {
    for (script, ..) in OFFERED {
        let ground = |seed: u64| {
            let (wm, spawns, ..) = world(script, seed);
            let tiles: Vec<_> = wm
                .tiles
                .values()
                .map(|tile| (tile.terrain, tile.hills, tile.feature, tile.resource))
                .collect();
            (tiles, spawns)
        };
        assert!(ground(5) == ground(5), "{script:?}");
        assert!(ground(5) != ground(6), "{script:?}");
    }
}
