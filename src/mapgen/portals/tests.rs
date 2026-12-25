//! The public map, movement and spectator paths all see the same gates.

use super::*;
use crate::game::{Action, Game, GameOptions};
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

            let radius = zones[0].radius;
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
                    assert_eq!(
                        map.distance(starts[0], zone.center),
                        2 * radius + 1,
                        "{case}"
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
                        assert_eq!(hex::distance(zone.center, p), radius);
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
                            assert_eq!(walking[&zones[gate.to - 1].center], 2 * radius + 1);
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

fn game(script: MapScript) -> Game {
    Game::new_with(GameOptions {
        map_script: script,
        map_topology: MapTopology::Portals,
        ..GameOptions::new(6, 74, 46, 77, 100, 0)
    })
}

#[test]
fn portals_show_the_return_number_and_let_a_unit_step_through() {
    let mut game = game(MapScript::Lakes);
    let view = crate::obs::observation_spectator(&game, 0);
    assert_eq!(view["map"]["script"], "lakes");
    assert_eq!(view["map"]["shape"], "portals");
    let zones = &view["map"]["zones"];
    let from = &zones[0]["gates"][2];
    let back = &zones[3]["gates"][2];
    assert_eq!(from["to"], 4);
    assert_eq!(back["to"], 1);
    let a: Pos = serde_json::from_value(from["tiles"][2].clone()).unwrap();
    let b: Pos = serde_json::from_value(back["tiles"][2].clone()).unwrap();
    let unit = game.spawn_unit("warrior", 0, a);
    assert!(game.unit_visible_tiles(unit).contains(&b));
    assert!(game.reachable(unit).contains(&b));
    game.apply(0, &Action::Move { unit, to: b }).unwrap();
    assert_eq!(game.units[&unit].pos, b);

    // A mountain at the far end screens the first interior tile.
    let center: Pos = serde_json::from_value(zones[3]["center"].clone()).unwrap();
    let c = game
        .map
        .neighbors(b)
        .into_iter()
        .find(|&p| hex::distance(p, center) < hex::distance(b, center))
        .unwrap();
    for p in [a, b, c] {
        let tile = game.map.tiles.get_mut(&p).unwrap();
        tile.terrain = "grassland".into();
        tile.hills = false;
        tile.feature = None;
    }
    assert_eq!(game.map.distance(a, c), 2);
    assert!(game.line_of_sight_from(a, c));
    game.map.tiles.get_mut(&b).unwrap().terrain = "mountain".into();
    assert!(!game.line_of_sight_from(a, c));
}

#[test]
fn a_ship_sails_through_a_gate_at_sea() {
    let mut game = game(MapScript::WaterWorld);
    let zones = game.map.portal_zones().unwrap();
    let a = zones[0].gates[2].tiles[2];
    let b = zones[3].gates[2].tiles[2];
    let ship = game.spawn_unit("galley", 0, a);
    assert!(game.reachable(ship).contains(&b));
    game.apply(0, &Action::Move { unit: ship, to: b }).unwrap();
    assert_eq!(game.units[&ship].pos, b);
}
