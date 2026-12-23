//! The public map, movement and spectator paths all see the same gates.

use super::*;
use crate::game::{Action, Game};
use crate::setup::{GameSpeed, MapSize};

fn distances(world: &WorldMap, start: Pos, rules: Option<&Rules>) -> BTreeMap<Pos, i32> {
    let mut visited = BTreeMap::from([(start, 0)]);
    let mut queue = VecDeque::from([start]);
    while let Some(p) = queue.pop_front() {
        let d = visited[&p] + 1;
        for n in world.neighbors(p) {
            let tile = &world.tiles[&n];
            if rules.is_some_and(|r| r.is_water(tile) || !r.is_passable(tile)) {
                continue;
            }
            if let std::collections::btree_map::Entry::Vacant(e) = visited.entry(n) {
                e.insert(d);
                queue.push_back(n);
            }
        }
    }
    visited
}

#[test]
fn portals_give_every_pair_a_direct_land_crossing() {
    let rules = Rules::embedded();
    for (count, seed) in [
        (2, 7),
        (4, 1013),
        (6, 1),
        (6, 31_337),
        (6, 42),
        (8, 912),
        (12, 19),
        (20, 2),
    ] {
        let size = MapSize::for_players(count);
        let minors = size.default_city_states;
        let (map, starts) = generate_with_script(
            &rules,
            size.width,
            size.height,
            count,
            minors,
            4,
            3,
            MapScript::Portals,
            MapTopology::Planet,
            MapPoles::Poles,
            &mut Rng::new(seed),
        );
        assert!(!map.wraps_east_west());
        let zones = map.portal_zones().unwrap();
        assert_eq!(zones.len(), count);
        assert_eq!(starts.iter().collect::<BTreeSet<_>>().len(), count + minors);
        let water = map.tiles.values().filter(|t| rules.is_water(t)).count();
        assert!((count..map.tiles.len() / 4).contains(&water));
        let radius = hex::distance(starts[0], zones[0].gates[0].tiles[0]);
        let walking = distances(&map, starts[0], Some(&rules));
        if count == 6 {
            let columns: BTreeSet<_> = starts[..count]
                .iter()
                .map(|&(q, r)| hex::axial_to_offset(q, r).0)
                .collect();
            assert_eq!(columns.len(), 3);
            assert_eq!(
                starts[..count]
                    .iter()
                    .map(|p| p.1)
                    .collect::<BTreeSet<_>>()
                    .len(),
                2
            );
        }
        for (i, zone) in zones.iter().enumerate() {
            assert_eq!(starts[i], zone.center);
            assert_eq!(zone.gates.len(), count - 1);
            if i > 0 {
                assert_eq!(map.distance(starts[0], zone.center), 2 * radius + 1);
                if count <= 6 {
                    assert_eq!(walking[&zone.center], 2 * radius + 1);
                } else {
                    assert!(walking[&zone.center] <= 2 * radius + 3);
                }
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
                for (&p, &q) in gate.tiles.iter().zip(&back.tiles) {
                    assert!(used.insert(p) && walking.contains_key(&p));
                    assert_eq!(hex::distance(zone.center, p), radius);
                    assert!(map.neighbors(p).contains(&q));
                    assert_eq!(map.distance(p, q), 1);
                    assert_eq!(map.step(p, map.direction_to(p, q).unwrap()), Some(q));
                }
            }
        }
    }
}

#[test]
fn portals_disks_follow_shortest_paths_after_a_save() {
    let (map, _) = generate(&Rules::embedded(), 74, 46, 6, 9, &mut Rng::new(3));
    let saved = serde_json::to_vec(&map).unwrap();
    let map: WorldMap = serde_json::from_slice(&saved).unwrap();
    for zone in map.portal_zones().unwrap() {
        let p = zone.gates[1].tiles[2];
        let steps = distances(&map, p, None);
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

#[test]
fn portals_show_the_return_number_and_let_a_unit_step_through() {
    let mut game = Game::new_with_setup(
        6,
        74,
        46,
        77,
        100,
        0,
        MapScript::Portals,
        GameSpeed::Online,
        false,
    );
    let view = crate::obs::observation_spectator(&game, 0);
    assert_eq!(view["map"]["script"], "portals");
    assert_eq!(view["map"]["shape"], "flat");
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
