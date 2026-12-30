//! The public map, movement and spectator paths all see the same gates.

use super::*;
use crate::setup::MapSize;

/// Every map Portals can be filled with.
const MAPS: [MapScript; 16] = [
    MapScript::LandOnly,
    MapScript::Lakes,
    MapScript::InlandSea,
    MapScript::SevenSeas,
    MapScript::TeninsBall,
    MapScript::GrandCanals,
    MapScript::GrandCanalsTwo,
    MapScript::Pangaea,
    MapScript::Earth,
    MapScript::Continents,
    MapScript::ContinentsIslands,
    MapScript::SmallContinents,
    MapScript::Primordial,
    MapScript::Fjords,
    MapScript::Islands,
    MapScript::WaterWorld,
];

fn world(rules: &Rules, script: MapScript, count: usize, seed: u64) -> (WorldMap, Vec<Pos>) {
    let size = MapSize::for_players(count);
    generate_with_script(
        rules,
        size.width,
        size.height,
        count,
        size.default_city_states,
        4,
        3,
        script,
        MapTopology::Portals,
        MapPoles::Poles,
        &mut Rng::new(seed),
    )
}

/// How far apart two tiles are as the crow flies, squared.
fn crow(a: Pos, b: Pos) -> i32 {
    let (q, r) = (b.0 - a.0, b.1 - a.1);
    q * q + q * r + r * r
}

fn distances(
    world: &WorldMap,
    start: Pos,
    enters: impl Fn(Pos, Pos) -> bool,
) -> BTreeMap<Pos, i32> {
    let mut visited = BTreeMap::from([(start, 0)]);
    let mut queue = VecDeque::from([start]);
    while let Some(p) = queue.pop_front() {
        let d = visited[&p] + 1;
        for n in world.neighbors(p) {
            if !visited.contains_key(&n) && enters(p, n) {
                visited.insert(n, d);
                queue.push_back(n);
            }
        }
    }
    visited
}

/// Every map, at every lobby size up to twenty: identical zones, a two-way
/// gate between each pair with one element at both ends, everyone seated on
/// land, and a way from the settler through every gate that needs neither a
/// mountain tunnel nor the deep sea.
#[test]
fn portals_lay_out_every_map_with_a_usable_gate_between_every_pair() {
    let rules = Rules::embedded();
    let mut sea_gates = BTreeMap::new();
    for (index, script) in MAPS.into_iter().enumerate() {
        for (count, seed) in [
            (2, 7),
            (4, 1013),
            (6, 1),
            (6, 42),
            (8, 912),
            (12, 19),
            (20, 2),
        ] {
            let case = format!("{script:?} for {count}, seed {seed}");
            let minors = MapSize::for_players(count).default_city_states;
            let (map, starts) = world(&rules, script, count, seed + 100 * index as u64);
            assert!(!map.wraps_east_west());
            assert_eq!(MapTopology::of_world(&map), MapTopology::Portals);
            let zones = map.portal_zones().unwrap();
            assert_eq!(zones.len(), count, "{case}");
            assert_eq!(
                starts.iter().collect::<BTreeSet<_>>().len(),
                count + minors,
                "{case}"
            );
            for start in &starts {
                let tile = &map.tiles[start];
                assert!(!rules.is_water(tile) && rules.is_passable(tile), "{case}");
            }
            let capital = &map.tiles[&starts[0]];
            let ring = map.neighbors(starts[0]);
            assert!(
                capital.has_river() || ring.into_iter().any(|p| map.tiles[&p].terrain == "lake"),
                "{case}: no fresh water at the capital"
            );
            let per_zone = map.tiles.len() / count;
            let alike = |zone: usize| -> Vec<_> {
                let (q, r) = zones[zone].center;
                let mut tiles: Vec<_> = map
                    .tiles
                    .values()
                    .filter(|t| hex::distance(t.pos, zones[zone].center) <= zones[zone].radius)
                    .map(|t| {
                        let at = (t.pos.0 - q, t.pos.1 - r);
                        (at, t.terrain, t.hills, t.feature, t.resource, t.river_edges)
                    })
                    .collect();
                tiles.sort();
                tiles
            };
            let first = alike(0);
            assert_eq!(first.len(), per_zone, "{case}");
            assert!((1..count).all(|zone| alike(zone) == first), "{case}");

            // The walk from one settler to another through the middle of a gate
            // between them, told by which gate of the first zone it is.
            let radius = zones[0].radius;
            let far = |gate: usize| {
                let tiles = &zones[0].gates[gate].tiles;
                hex::distance(zones[0].center, tiles[tiles.len() / 2])
            };
            let walk = |gate: usize| far(gate) + 1 + far(count - 2 - gate);
            let water = |p: Pos| rules.is_water(&map.tiles[&p]);
            let walking = distances(&map, starts[0], |_, p| {
                !water(p) && rules.is_passable(&map.tiles[&p])
            });
            let wading = distances(&map, starts[0], |from, p| {
                let tile = &map.tiles[&p];
                rules.is_passable(tile)
                    && tile.terrain != "ocean"
                    && tile.feature.as_deref() != Some("ice")
                    && !map.has_cliff_edge(from, p)
            });
            for (i, zone) in zones.iter().enumerate() {
                assert_eq!(starts[i], zone.center, "{case}");
                assert_eq!(zone.gates.len(), count - 1, "{case}");
                if i > 0 {
                    // Nobody is much nearer than anybody else, and no shortcut
                    // through a third zone is worth the walk.
                    let apart = map.distance(starts[0], zone.center);
                    assert!(
                        (walk(i - 1) - 4..=walk(i - 1)).contains(&apart),
                        "{case}: zone {} is {apart} away and {} through its gate",
                        i + 1,
                        walk(i - 1)
                    );
                    assert!(
                        (7 * radius / 4 - 2..=2 * radius + 1).contains(&apart),
                        "{case}: {apart} at radius {radius}"
                    );
                    assert!(wading.contains_key(&zone.center), "{case}: zone {}", i + 1);
                }
                let mut seen = BTreeSet::new();
                let mut used = BTreeSet::new();
                for gate in &zone.gates {
                    assert!(seen.insert(gate.to) && gate.to != i + 1);
                    if count <= 12 {
                        assert_eq!(gate.tiles.len(), 5);
                    }
                    assert!(gate
                        .tiles
                        .windows(2)
                        .all(|pair| hex::distance(pair[0], pair[1]) == 1));
                    let back = zones[gate.to - 1]
                        .gates
                        .iter()
                        .find(|g| g.to == i + 1)
                        .unwrap();
                    let at_sea = water(gate.tiles[0]);
                    for (&p, &q) in gate.tiles.iter().zip(&back.tiles) {
                        assert!(used.insert(p));
                        assert_eq!((water(p), water(q)), (at_sea, at_sea), "{case}");
                        // On the rim: it is ground, and one more step out is not.
                        assert!(crow(zone.center, p) <= zone.core);
                        assert!(hex::neighbors(p)
                            .iter()
                            .any(|&n| crow(zone.center, n) > zone.core));
                        assert!(map.neighbors(p).contains(&q));
                        assert_eq!(map.distance(p, q), 1);
                        assert_eq!(map.step(p, map.direction_to(p, q).unwrap()), Some(q));
                    }
                    if i == 0 {
                        let (sea, all) = sea_gates.entry(script.id()).or_insert((0, 0));
                        *sea += usize::from(at_sea);
                        *all += 1;
                        if !at_sea {
                            // Nobody needs a ship to use a gate that is on land.
                            assert!(walking[&zones[gate.to - 1].center] <= walk(gate.to - 2));
                        }
                    }
                }
            }
        }
    }
    println!("sea gates of all gates: {sea_gates:?}");
    // The map decides what a gate is: land worlds are walked and sea worlds
    // are sailed.
    // (Land Only has a few inland seas, and a gate can fall across one.)
    for land in ["land_only", "lakes"] {
        let (sea, all) = sea_gates[land];
        assert!(sea * 10 <= all, "{land}: {sea} of {all}");
    }
    let (sea, all) = sea_gates["water_world"];
    assert_eq!(sea, all);
    let (sea, all) = sea_gates["continents"];
    assert!(0 < sea && sea < all, "{sea} of {all}");
}

/// The map chosen is what fills the zones: they hold about its share of land,
/// and the climate setting reaches them.
#[test]
fn portals_zones_are_made_of_the_map_that_was_chosen() {
    let rules = Rules::embedded();
    let share = |script| {
        let (land, all) = [3, 5, 8, 13].into_iter().fold((0, 0), |(land, all), seed| {
            let (map, _) = world(&rules, script, 6, seed);
            let dry = map.tiles.values().filter(|t| !rules.is_water(t)).count();
            (land + dry, all + map.tiles.len())
        });
        100 * land / all
    };
    let shares: Vec<_> = MAPS.into_iter().map(|s| (s.id(), share(s))).collect();
    println!("land percent: {shares:?}");
    let of = |id| shares.iter().find(|(name, _)| *name == id).unwrap().1;
    assert!(of("land_only") >= 85, "{shares:?}");
    assert!(of("lakes") >= 75, "{shares:?}");
    assert!((35..80).contains(&of("continents")), "{shares:?}");
    assert!(of("islands") < of("continents"), "{shares:?}");
    assert!(of("water_world") <= 25, "{shares:?}");
}

/// A zone is round: every tile within its circle is on it and none past it,
/// and it holds about the share of the map a zone was given before.
#[test]
fn portals_zones_are_round_and_keep_their_size() {
    let rules = Rules::embedded();
    for count in [2, 4, 6, 8, 12, 20] {
        let (map, _) = world(&rules, MapScript::Continents, count, 11);
        let zone = &map.portal_zones().unwrap()[0];
        let board: BTreeSet<Pos> = map
            .tiles
            .keys()
            .copied()
            .filter(|&p| hex::distance(p, zone.center) <= zone.radius)
            .collect();
        let circle: BTreeSet<Pos> = hex::disk(zone.center, zone.radius + 2)
            .into_iter()
            .filter(|&p| crow(zone.center, p) <= zone.core)
            .collect();
        assert_eq!(board, circle, "{count}");
        // The outline is nowhere more than a tile nearer than anywhere else.
        let rim = board.iter().filter(|&&p| {
            map.neighbors(p).len() < 6 || { hex::neighbors(p).iter().any(|n| !board.contains(n)) }
        });
        let nearest = rim.map(|&p| crow(zone.center, p)).min().unwrap();
        let (near, far) = (f64::from(nearest).sqrt(), f64::from(zone.core).sqrt());
        assert!(far - near < 1.0, "{count}: {near:.1} to {far:.1}");
        let size = MapSize::for_players(count);
        let share = (size.width * size.height) as f64 / count as f64;
        let held = board.len() as f64 / share;
        assert!(
            (0.9..1.1).contains(&held),
            "{count}: {held:.2} of its share"
        );
    }
}

#[test]
fn portals_disks_follow_shortest_paths_after_a_save() {
    let (map, _) = world(&Rules::embedded(), MapScript::Continents, 6, 3);
    let saved = serde_json::to_vec(&map).unwrap();
    let map: WorldMap = serde_json::from_slice(&saved).unwrap();
    for zone in map.portal_zones().unwrap() {
        let p = zone.gates[1].tiles[2];
        let steps = distances(&map, p, |_, _| true);
        assert_eq!(steps.len(), map.tiles.len());
        for (&q, &d) in &steps {
            assert_eq!(map.distance(p, q), d);
            assert_eq!(map.distance_capped(p, q, 2), d.min(3));
        }
        for radius in [0, 1, 2, 6, 7, 20] {
            let disk: Vec<_> = steps
                .iter()
                .filter(|(_, d)| **d <= radius)
                .map(|(&q, _)| q)
                .collect();
            assert_eq!(map.disk(p, radius), disk);
            assert_eq!(map.disk_count(p, radius, |_| true), disk.len());
            assert_eq!(
                map.ring(p, radius),
                disk.into_iter()
                    .filter(|q| steps[q] == radius)
                    .collect::<Vec<_>>()
            );
        }
    }
}
