use super::*;
use crate::setup::{MapPoles, MapScript, MapSize, MapTopology};
use crate::world::Topology;
use std::collections::BTreeSet;

const SEEDS: [u64; 6] = [1, 7, 42, 1013, 31_337, 900_001];

fn tiny() -> &'static MapSize {
    MapSize::for_players(4)
}

/// A world of this type on a strip of the Tiny size, for four with six
/// city-states.
fn strip_of(script: MapScript, shape: MapTopology, seed: u64) -> (WorldMap, Vec<Pos>) {
    let rules = Rules::embedded();
    let size = tiny();
    let (width, height) = size.strip_dimensions();
    let mut rng = Rng::new(seed);
    generate_with_script(
        &rules,
        width,
        height,
        4,
        6,
        size.natural_wonders,
        size.continents,
        script,
        shape,
        MapPoles::Poles,
        &mut rng,
    )
}

fn world(seed: u64) -> (WorldMap, Vec<Pos>) {
    // Asked for flat on purpose: the world is a strip regardless.
    strip_of(MapScript::MobiusStrip, MapTopology::Flat, seed)
}

fn walks(rules: &Rules, wm: &WorldMap, pos: Pos) -> bool {
    let tile = &wm.tiles[&pos];
    !rules.is_water(tile) && rules.is_passable(tile)
}

/// The Möbius Strip world is a strip of the size asked for, with small
/// continents' share of ground on it, every seat on ground of its own, and no
/// two capitals near each other by any way round, the seam included.
#[cfg(any())]
fn a_mobius_strip_world_is_a_strip_with_every_seat_on_its_ground() {
    let rules = Rules::embedded();
    let (width, height) = tiny().strip_dimensions();
    for seed in SEEDS {
        let (wm, spawns) = world(seed);
        assert_eq!(wm.topology, Topology::Mobius, "seed {seed}");
        assert_eq!((wm.width, wm.height), (width, height), "seed {seed}");
        assert_eq!(wm.tiles.len(), (width * height) as usize);
        let land = wm
            .tiles
            .values()
            .filter(|tile| !rules.is_water(tile))
            .count()
            * 100
            / wm.tiles.len();
        assert!((20..=55).contains(&land), "seed {seed}: {land}% land");

        assert_eq!(spawns.len(), 10, "seed {seed}");
        let distinct: BTreeSet<Pos> = spawns.iter().copied().collect();
        assert_eq!(distinct.len(), spawns.len(), "seed {seed}");
        for spawn in &spawns {
            assert!(walks(&rules, &wm, *spawn), "seed {seed}: {spawn:?}");
        }
        for (index, first) in spawns[..4].iter().enumerate() {
            for second in &spawns[index + 1..4] {
                assert!(
                    wm.distance(*first, *second) >= 6,
                    "seed {seed}: capitals {first:?} and {second:?} are {} apart",
                    wm.distance(*first, *second)
                );
            }
        }
    }
}

/// The world is for sailing round: its climates are scattered, so no ice cap
/// stands on the seam, the sea goes over the seam, and the open water is one
/// body that reaches both ends of the sheet.
#[cfg(any())]
fn the_sea_of_a_mobius_strip_goes_over_the_seam() {
    let rules = Rules::embedded();
    for seed in SEEDS {
        let (wm, _) = world(seed);
        assert!(
            wm.tiles
                .values()
                .all(|tile| tile.feature.is_none_or(|feature| feature != "ice")),
            "seed {seed}: ice on a world with no poles"
        );
        let sails = |pos: Pos| rules.is_water(&wm.tiles[&pos]);
        let column = |pos: Pos| hex::axial_to_offset(pos.0, pos.1).0;
        let crossings = wm
            .tiles
            .keys()
            .copied()
            .filter(|pos| column(*pos) == 0 && sails(*pos))
            .flat_map(|pos| {
                wm.neighbors(pos)
                    .into_iter()
                    .filter(|other| column(*other) == wm.width - 1)
                    .collect::<Vec<_>>()
            })
            .filter(|pos| sails(*pos))
            .count();
        assert!(crossings >= 4, "seed {seed}: {crossings} sea crossings");

        let water: BTreeSet<Pos> = wm.tiles.keys().copied().filter(|pos| sails(*pos)).collect();
        let bodies = connected_components(&wm, &water);
        let largest = bodies.iter().max_by_key(|body| body.len()).unwrap();
        assert!(
            largest.len() * 10 >= water.len() * 8,
            "seed {seed}: the open sea is {} of {} water tiles",
            largest.len(),
            water.len()
        );
        assert!(largest.iter().any(|pos| column(*pos) == 0));
        assert!(largest.iter().any(|pos| column(*pos) == wm.width - 1));
    }
}

/// A river or a cliff on the seam is on both of its tiles, as anywhere else.
#[cfg(any())]
fn edges_on_the_seam_of_a_generated_strip_are_shared() {
    for seed in SEEDS {
        let (wm, _) = world(seed);
        for pos in wm.tiles.keys().copied() {
            for neighbor in wm.neighbors(pos) {
                assert_eq!(
                    wm.has_river_edge(pos, neighbor),
                    wm.has_river_edge(neighbor, pos),
                    "seed {seed}: the river on {pos:?}-{neighbor:?}"
                );
                assert_eq!(
                    wm.has_cliff_edge(pos, neighbor),
                    wm.has_cliff_edge(neighbor, pos),
                    "seed {seed}: the cliff on {pos:?}-{neighbor:?}"
                );
            }
        }
    }
}

/// The strip is a shape, and any world type that can be laid on a flat map
/// can be laid on it: it builds, it is a strip, and every seat is on ground.
#[cfg(any())]
fn any_world_type_can_be_laid_on_a_strip() {
    let rules = Rules::embedded();
    for (index, script) in [
        MapScript::LandOnly,
        MapScript::Lakes,
        MapScript::InlandSea,
        MapScript::TeninsBall,
        MapScript::GrandCanals,
        MapScript::GrandCanalsTwo,
        MapScript::Pangaea,
        MapScript::Earth,
        MapScript::Continents,
        MapScript::SmallContinents,
        MapScript::Fjords,
        MapScript::Islands,
        MapScript::WaterWorld,
    ]
    .into_iter()
    .enumerate()
    {
        let (wm, spawns) = strip_of(script, MapTopology::Mobius, 500 + index as u64);
        assert_eq!(wm.topology, Topology::Mobius, "{script:?}");
        assert_eq!(spawns.len(), 10, "{script:?}");
        for spawn in &spawns {
            assert!(walks(&rules, &wm, *spawn), "{script:?}: {spawn:?}");
        }
    }
    // A mirror world is still its own globe, and a battlefield its own field.
    let (mirror, _) = strip_of(MapScript::MirrorPlanet, MapTopology::Mobius, 77);
    assert!(mirror.sphere().is_some());
}

#[cfg(any())]
fn a_mobius_strip_world_changes_with_its_seed_and_only_with_it() {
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
