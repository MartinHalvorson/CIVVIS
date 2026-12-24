use super::*;
use crate::setup::{MapPoles, MapScript, MapTopology};

/// Mirror Continents at a Tiny world's size, for four with six city-states.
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
        MapScript::MirrorContinents,
        // Asked for flat on purpose: the world is a globe regardless.
        MapTopology::Flat,
        MapPoles::Poles,
        &mut rng,
    )
}

fn world(seed: u64) -> (WorldMap, Vec<Pos>) {
    world_of(seed, OFFERED)
}

/// The layout a seed's world was built on. The generator draws the seed of
/// the stream its coastlines come from before it draws anything else.
fn laid_out(seed: u64, wm: &WorldMap) -> Faces {
    let mut coastlines = Rng::new(Rng::new(seed).next_u64());
    Faces::continents(wm, &mut coastlines).expect("a globe has the three half-turns")
}

fn layout(faces: &Faces) -> &Layout {
    faces
        .layout
        .as_ref()
        .expect("a continent world has a layout")
}

fn walks(rules: &Rules, wm: &WorldMap, pos: Pos) -> bool {
    let tile = &wm.tiles[&pos];
    !rules.is_water(tile) && rules.is_passable(tile)
}

fn luxury(rules: &Rules, wm: &WorldMap, pos: Pos) -> Option<Name> {
    wm.tiles[&pos]
        .resource
        .filter(|resource| rules.resources[resource].class == "luxury")
}

/// Which body of the layout a tile is ground of, the continents first.
fn body_of(layout: &Layout, pos: Pos) -> Option<usize> {
    layout
        .mainland
        .iter()
        .chain(&layout.small)
        .chain(&layout.big)
        .position(|body| body.contains(&pos))
}

/// The turns are the whole mechanism, so they are checked as what they claim
/// to be, and the layout as what it claims to be: four continents that are
/// each other's copies, six small islands and four large ones all of a size,
/// every one a body of its own with sea all round it.
#[cfg(any())]
fn the_half_turns_carry_the_globe_and_its_layout_onto_itself() {
    for frequency in [12, 16, 18, 22, 30] {
        let wm = WorldMap::globe(frequency);
        for draw in 0..3 {
            let faces = Faces::continents(&wm, &mut Rng::new(draw))
                .expect("a globe has the three half-turns");
            let layout = layout(&faces);
            assert_eq!(faces.boards(), 4);
            for image in &faces.images {
                let reached: BTreeSet<Pos> = image.values().copied().collect();
                assert_eq!(reached.len(), wm.tiles.len(), "frequency {frequency}");
                for (pos, moved) in image {
                    assert_eq!(image[moved], *pos, "a half-turn twice is no turn");
                    for neighbor in wm.neighbors(*pos) {
                        assert!(wm.neighbors(*moved).contains(&image[&neighbor]));
                    }
                    assert_eq!(faces.sea.contains(pos), faces.sea.contains(moved));
                    assert_eq!(layout.on_mainland(*pos), layout.on_mainland(*moved));
                    assert_eq!(layout.on_island(*pos), layout.on_island(*moved));
                    assert_eq!(layout.heart.contains(pos), layout.heart.contains(moved));
                    assert_eq!(layout.lanes.contains(pos), layout.lanes.contains(moved));
                }
            }
            // The turn about axis `k` carries the kept continent onto
            // continent `k + 1`, and leaves the two small islands on its own
            // axis where they are, turned end for end.
            for (axis, image) in faces.images.iter().enumerate() {
                let moved: BTreeSet<Pos> =
                    layout.mainland[0].iter().map(|pos| image[pos]).collect();
                assert_eq!(moved, layout.mainland[axis + 1], "frequency {frequency}");
                for island in &layout.small[2 * axis..2 * axis + 2] {
                    let turned: BTreeSet<Pos> = island.iter().map(|pos| image[pos]).collect();
                    assert_eq!(&turned, island, "frequency {frequency}");
                }
            }

            // Every body is one body, and nothing but sea touches it.
            let bodies: Vec<&BTreeSet<Pos>> = layout
                .mainland
                .iter()
                .chain(&layout.small)
                .chain(&layout.big)
                .collect();
            assert_eq!(bodies.len(), 14);
            for (index, body) in bodies.iter().enumerate() {
                assert_eq!(
                    connected_components(&wm, body).len(),
                    1,
                    "frequency {frequency}: body {index} is in pieces"
                );
                for pos in body.iter() {
                    assert!(!faces.sea.contains(pos));
                    for neighbor in wm.neighbors(*pos) {
                        assert!(
                            body.contains(&neighbor) || faces.sea.contains(&neighbor),
                            "frequency {frequency}: body {index} touches another at {pos:?}"
                        );
                    }
                }
            }
            let ground: usize = bodies.iter().map(|body| body.len()).sum();
            assert_eq!(ground + faces.sea.len(), wm.tiles.len());

            // The sizes: a continent is far the largest thing on the map, a
            // large island is several cities' worth and a small one is one.
            let size = |bodies: &[BTreeSet<Pos>]| -> usize {
                assert!(
                    bodies.iter().all(|body| body.len() == bodies[0].len()),
                    "frequency {frequency}: bodies of a kind differ in size"
                );
                bodies[0].len()
            };
            let (mainland, small, big) = (
                size(&layout.mainland),
                size(&layout.small),
                size(&layout.big),
            );
            assert!(small >= 7, "frequency {frequency}: an island of {small}");
            // The proportions. At a four-player world's size and above a
            // large island is nearly three small ones and a continent about
            // two and a half large islands; half as big again is asked of
            // both, which leaves the coastlines their room. On a coarser
            // globe an island is a few tiles across whatever the world's
            // size, and only the order is asked.
            if frequency >= 16 {
                assert!(
                    2 * big >= 3 * small,
                    "frequency {frequency}: {big} to {small}"
                );
                assert!(
                    2 * mainland >= 3 * big,
                    "frequency {frequency}: {mainland} to {big}"
                );
            }
            assert!(big > small, "frequency {frequency}: {big} to {small}");
            assert!(mainland > big, "frequency {frequency}: {mainland} to {big}");

            // An even lattice has a tile at the middle of each small island,
            // which a half-turn leaves where it is.
            assert_eq!(layout.middles.len(), 6, "frequency {frequency}");
            for (index, middle) in layout.middles.iter().enumerate() {
                assert!(layout.small[index].contains(middle));
                assert_eq!(faces.copies(*middle).len(), 2);
                assert_eq!(faces.images[index / 2][middle], *middle);
            }
            // A capital's ground is on a continent, well in from the sea.
            assert!(!layout.heart.is_empty());
            for pos in &layout.heart {
                assert!(layout.on_mainland(*pos));
                assert_eq!(faces.copies(*pos).len(), 4);
                assert!(faces.off_border(*pos) >= 2.0, "frequency {frequency}");
            }
        }
    }
}

/// Every tile, river and cliff is the same on all four boards, the capitals
/// are copies of one capital with the same view of everyone else, and each
/// has a continent to itself.
#[cfg(any())]
fn a_mirror_continents_world_is_the_same_board_four_times() {
    let rules = Rules::embedded();
    let (_, _, majors, minors) = OFFERED;
    for seed in SEEDS {
        let (wm, spawns) = world(seed);
        // A Tiny world's globe is frequency 15; this one is the next even.
        assert_eq!(wm.topology, crate::world::Topology::Globe(16));
        let faces = laid_out(seed, &wm);
        let layout = layout(&faces);
        for image in &faces.images {
            for (pos, moved) in image {
                let (a, b) = (&wm.tiles[pos], &wm.tiles[moved]);
                assert_eq!(
                    (a.terrain, a.hills, a.feature, a.resource, a.improvement),
                    (b.terrain, b.hills, b.feature, b.resource, b.improvement),
                    "seed {seed}: {pos:?} is not its copy {moved:?}"
                );
                for neighbor in wm.neighbors(*pos) {
                    assert_eq!(
                        wm.has_river_edge(*pos, neighbor),
                        wm.has_river_edge(*moved, image[&neighbor]),
                        "seed {seed}: the river on {pos:?}-{neighbor:?} is on one board only"
                    );
                    assert_eq!(
                        wm.has_cliff_edge(*pos, neighbor),
                        wm.has_cliff_edge(*moved, image[&neighbor]),
                    );
                }
            }
        }
        // The layout is the world's: its sea is water and its islands ground.
        for pos in &faces.sea {
            assert!(rules.is_water(&wm.tiles[pos]), "seed {seed}: sea {pos:?}");
        }
        for pos in layout.islands() {
            assert!(walks(&rules, &wm, pos), "seed {seed}: island {pos:?}");
        }
        assert!(wm
            .tiles
            .values()
            .all(|tile| !tile.feature.is_some_and(|feature| rules
                .features
                .get(feature)
                .is_some_and(|feature| feature.natural_wonder))));

        // Each continent is a continent of its own, the small islands are a
        // fifth together and the large ones a sixth.
        for (pos, tile) in wm.tiles.iter() {
            let expected = match body_of(layout, *pos) {
                Some(_) if rules.is_water(tile) => None,
                Some(body @ 0..=3) => Some(body),
                Some(4..=9) => Some(4),
                Some(_) => Some(5),
                None => None,
            };
            assert_eq!(tile.continent, expected, "seed {seed}: {pos:?}");
        }

        assert_eq!(spawns.len(), majors + minors, "seed {seed}");
        let distinct: BTreeSet<Pos> = spawns.iter().copied().collect();
        assert_eq!(distinct.len(), spawns.len(), "seed {seed}");
        let capitals: BTreeSet<Pos> = spawns[..majors].iter().copied().collect();
        let city_states: BTreeSet<Pos> = spawns[majors..].iter().copied().collect();
        for image in &faces.images {
            for capital in &capitals {
                assert!(capitals.contains(&image[capital]), "seed {seed}");
            }
            for city_state in &city_states {
                assert!(city_states.contains(&image[city_state]), "seed {seed}");
            }
        }
        // One capital to a continent, about its middle.
        let homes: BTreeSet<usize> = capitals
            .iter()
            .map(|capital| body_of(layout, *capital).expect("a capital stands on a body"))
            .collect();
        assert_eq!(homes, (0..4).collect(), "seed {seed}");
        for capital in &capitals {
            assert!(layout.heart.contains(capital), "seed {seed}: {capital:?}");
            assert!(walks(&rules, &wm, *capital));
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
        // The continents are all the same distance apart, and a capital is
        // within two tiles of its continent's middle, so the three other
        // capitals are nearly the same distance from it too.
        let apart: Vec<i32> = spawns[1..majors]
            .iter()
            .map(|other| wm.distance(spawns[0], *other))
            .collect();
        let (nearest, furthest) = (
            apart.iter().copied().min().unwrap(),
            apart.iter().copied().max().unwrap(),
        );
        assert!(
            furthest - nearest <= 8 && nearest >= 20,
            "seed {seed}: the other capitals are {apart:?} away"
        );
        // Nobody walks to anybody: each capital's ground holds no other.
        let walkable: BTreeSet<Pos> = wm
            .tiles
            .keys()
            .copied()
            .filter(|pos| walks(&rules, &wm, *pos))
            .collect();
        let ground = connected_components(&wm, &walkable);
        for capital in &capitals {
            let home = ground.iter().find(|body| body.contains(capital)).unwrap();
            assert_eq!(
                capitals.iter().filter(|other| home.contains(other)).count(),
                1,
                "seed {seed}"
            );
            assert!(
                home.len() >= 60,
                "seed {seed}: a capital on {} tiles of ground",
                home.len()
            );
        }
    }
}

/// An island is fertile whatever was rolled there, and carries what makes it
/// worth sailing to: a Tribal Village at the middle of a small one and three
/// on a large one, and luxuries no continent has.
#[cfg(any())]
fn the_islands_are_worth_the_voyage() {
    let rules = Rules::embedded();
    let village = crate::name!("goody_hut");
    for seed in SEEDS.into_iter().chain(3000..3008) {
        let (wm, spawns) = world(seed);
        let faces = laid_out(seed, &wm);
        let layout = layout(&faces);
        let seated: BTreeSet<Pos> = spawns.iter().copied().collect();
        let on_mainland: BTreeSet<Name> = layout
            .mainland
            .iter()
            .flatten()
            .filter_map(|pos| luxury(&rules, &wm, *pos))
            .collect();
        for pos in layout.islands() {
            let tile = &wm.tiles[&pos];
            assert!(
                matches!(tile.terrain.as_str(), "grassland" | "plains"),
                "seed {seed}: island {pos:?} is {}",
                tile.terrain.as_str()
            );
            assert!(rules.is_passable(tile), "seed {seed}: island {pos:?}");
            if let Some(resource) = tile.resource {
                assert!(
                    fits(&rules, tile, resource),
                    "seed {seed}: {} does not belong on {pos:?}",
                    resource.as_str()
                );
            }
        }
        let villages = |island: &BTreeSet<Pos>| -> usize {
            island
                .iter()
                .filter(|pos| wm.tiles[*pos].improvement == Some(village))
                .count()
        };
        // Deposits of kinds no continent has, by kind.
        let prizes = |island: &BTreeSet<Pos>| -> BTreeMap<Name, usize> {
            let mut kinds = BTreeMap::new();
            for pos in island {
                if let Some(kind) = luxury(&rules, &wm, *pos) {
                    if !on_mainland.contains(&kind) {
                        *kinds.entry(kind).or_default() += 1;
                    }
                }
            }
            kinds
        };
        for (index, island) in layout.small.iter().enumerate() {
            let middle = layout.middles[index];
            // The village is at the middle, unless a city-state is.
            if seated.contains(&middle) {
                assert_eq!(villages(island), 0, "seed {seed}: small island {index}");
            } else {
                assert_eq!(villages(island), 1, "seed {seed}: small island {index}");
                assert_eq!(wm.tiles[&middle].improvement, Some(village));
            }
            // One kind, a deposit either side of the middle and beside it.
            let prizes = prizes(island);
            assert!(
                prizes.values().any(|deposits| *deposits >= 2),
                "seed {seed}: small island {index} holds {prizes:?}"
            );
            let beside = wm
                .neighbors(middle)
                .into_iter()
                .filter(|pos| {
                    luxury(&rules, &wm, *pos).is_some_and(|kind| !on_mainland.contains(&kind))
                })
                .count();
            assert!(beside >= 2, "seed {seed}: small island {index}");
        }
        for (index, island) in layout.big.iter().enumerate() {
            assert_eq!(villages(island), 3, "seed {seed}: large island {index}");
            let prizes = prizes(island);
            assert!(
                prizes.len() >= 3,
                "seed {seed}: large island {index} holds {prizes:?}"
            );
        }
        // And the two that share an axis hold the same.
        for axis in 0..3 {
            assert_eq!(
                prizes(&layout.small[2 * axis]),
                prizes(&layout.small[2 * axis + 1])
            );
        }
        for island in &layout.big[1..] {
            assert_eq!(prizes(island), prizes(&layout.big[0]), "seed {seed}");
        }
    }
}

/// From any continent's shore a ship that cannot leave shallow water reaches
/// every island beside that continent: the three small ones and the three
/// large ones. Through a small island it reaches the continent beyond.
#[cfg(any())]
fn shallow_water_runs_from_every_continent_to_the_islands_beside_it() {
    for seed in SEEDS.into_iter().chain(3000..3008) {
        let (wm, _) = world(seed);
        let faces = laid_out(seed, &wm);
        let layout = layout(&faces);
        let shallow: BTreeSet<Pos> = wm
            .tiles
            .iter()
            .filter(|(_, tile)| tile.terrain == "coast")
            .map(|(pos, _)| *pos)
            .collect();
        let waters = connected_components(&wm, &shallow);
        let washes = |water: &BTreeSet<Pos>, body: &BTreeSet<Pos>| -> bool {
            body.iter().any(|pos| {
                wm.neighbors(*pos)
                    .into_iter()
                    .any(|near| water.contains(&near))
            })
        };
        // The open shelf: the one body of shallow water that washes the
        // first continent and an island. A sea cut inside a continent is
        // shallow water too, and washes nothing else.
        let shelf = waters
            .iter()
            .find(|water| washes(water, &layout.mainland[0]) && washes(water, &layout.small[0]))
            .unwrap_or_else(|| panic!("seed {seed}: no shallow water from the first continent"));
        for (index, body) in layout
            .mainland
            .iter()
            .chain(&layout.small)
            .chain(&layout.big)
            .enumerate()
        {
            assert!(
                washes(shelf, body),
                "seed {seed}: body {index} is cut off by open ocean"
            );
        }
        // The lanes are what does it: every tile of one is shallow or ground.
        for pos in &layout.lanes {
            assert_ne!(wm.tiles[pos].terrain, "ocean", "seed {seed}: lane {pos:?}");
        }
        // And the ocean is still most of the sea.
        let ocean = wm
            .tiles
            .values()
            .filter(|tile| tile.terrain == "ocean")
            .count();
        assert!(
            ocean > shallow.len() / 2,
            "seed {seed}: {ocean} of ocean to {} of shallows",
            shallow.len()
        );
    }
}

/// City-states stand on the continents, four at a time, each a copy of the
/// others. A pair left over take the middles of two opposite small islands,
/// which is the one ground that is as near one neighbour as the other. None
/// ever stands on a large island, and none anywhere else on a small one.
#[cfg(any())]
fn city_states_keep_to_the_continents_and_leave_the_islands_free() {
    let rules = Rules::embedded();
    for (seed, minors) in [
        (1, 6),
        (7, 6),
        (42, 6),
        (1013, 6),
        (5, 4),
        (6, 4),
        (8, 8),
        (9, 8),
    ] {
        let (wm, spawns) = world_of(seed, (60, 38, 4, minors));
        let faces = laid_out(seed, &wm);
        let layout = layout(&faces);
        assert_eq!(spawns.len(), 4 + minors, "seed {seed}");
        let city_states = &spawns[4..];
        let mut by_continent = [0usize; 4];
        let mut on_middles: Vec<usize> = Vec::new();
        for city_state in city_states {
            assert!(walks(&rules, &wm, *city_state));
            match body_of(layout, *city_state) {
                Some(body @ 0..=3) => by_continent[body] += 1,
                Some(body @ 4..=9) => {
                    assert_eq!(layout.middles[body - 4], *city_state, "seed {seed}");
                    on_middles.push(body - 4);
                }
                other => panic!("seed {seed}: a city-state on {other:?}"),
            }
        }
        assert_eq!(by_continent, [minors / 4; 4], "seed {seed}");
        on_middles.sort();
        match minors % 4 {
            0 => assert!(on_middles.is_empty(), "seed {seed}"),
            _ => {
                assert_eq!(on_middles.len(), 2, "seed {seed}");
                assert_eq!(on_middles[0] / 2, on_middles[1] / 2, "seed {seed}");
            }
        }
        for city_state in city_states {
            for capital in &spawns[..4] {
                assert!(wm.distance(*city_state, *capital) >= MINOR_MAJOR_BUFFER);
            }
        }
    }
}

/// The share of the world that is ground is the share the type says it is.
#[cfg(any())]
fn a_mirror_continents_world_is_about_as_much_ground_as_it_says() {
    let rules = Rules::embedded();
    let said = MapScript::MirrorContinents.land_percent() as usize;
    for seed in SEEDS {
        let (wm, _) = world(seed);
        let ground = wm
            .tiles
            .values()
            .filter(|tile| !rules.is_water(tile))
            .count();
        let share = ground * 100 / wm.tiles.len();
        assert!(
            share.abs_diff(said) <= 5,
            "seed {seed}: {share}% ground on a world that says {said}%"
        );
    }
}

/// Two seats open on two continents, and any table is seated on ground.
#[cfg(any())]
fn a_mirror_continents_world_seats_other_tables_too() {
    let rules = Rules::embedded();
    for (seed, table) in [
        (11, (44, 26, 2, 3)),
        (12, (74, 46, 6, 10)),
        (13, (60, 38, 3, 0)),
    ] {
        let (wm, spawns) = world_of(seed, table);
        let faces = laid_out(seed, &wm);
        let layout = layout(&faces);
        assert_eq!(spawns.len(), table.2 + table.3, "{table:?}");
        let distinct: BTreeSet<Pos> = spawns.iter().copied().collect();
        assert_eq!(distinct.len(), spawns.len(), "{table:?}");
        for spawn in &spawns {
            assert!(walks(&rules, &wm, *spawn), "{table:?}");
            assert!(layout.seats(*spawn), "{table:?}: a seat on an island");
        }
        if table.2 <= 4 {
            let homes: BTreeSet<Option<usize>> = spawns[..table.2]
                .iter()
                .map(|capital| body_of(layout, *capital))
                .collect();
            assert_eq!(homes.len(), table.2, "{table:?}: two capitals share ground");
        }
    }
}

#[cfg(any())]
fn a_mirror_continents_world_changes_with_its_seed_and_only_with_it() {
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
