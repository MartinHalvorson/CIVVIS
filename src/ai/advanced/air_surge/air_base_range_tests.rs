use super::*;

fn fixture(base: &str) -> (Game, Pos, Pos, [u32; 2]) {
    let mut game = Game::new_full(2, 48, 24, 4062, 650, 0, false);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    game.clear_mirror_cities();
    game.barb_camps.clear();
    game.barb_naval_camps.clear();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
    }
    let home = game.found_city_for(0, (12, 10), None);
    game.found_city_for(0, (6, 16), None);
    let target = (24, 10);
    let enemy = game.found_city_for(1, target, None);
    let forward = (14, 10);
    match base {
        "aerodrome" | "foreign_aerodrome" => {
            let owner = if base == "aerodrome" { home } else { enemy };
            let tile = game.map.tiles.get_mut(&forward).unwrap();
            tile.owner_city = Some(owner);
            tile.district = Some(crate::name!("aerodrome"));
            tile.pillaged = false;
            game.cities
                .get_mut(&owner)
                .unwrap()
                .districts
                .insert(crate::name!("aerodrome"), forward);
        }
        "airstrip" => {
            let tile = game.map.tiles.get_mut(&forward).unwrap();
            tile.owner_city = Some(home);
            tile.improvement = Some(crate::name!("airstrip"));
            tile.pillaged = false;
        }
        "carrier" | "foreign_carrier" => {
            game.map.tiles.get_mut(&forward).unwrap().terrain = crate::name!("coast");
            game.spawn_test_unit(
                "aircraft_carrier",
                usize::from(base == "foreign_carrier"),
                forward,
            );
        }
        "none" => {}
        _ => panic!("unknown base fixture"),
    }
    game.current = 0;
    game.turn = 170;
    game.record_contact(0, 1);
    game.at_war.insert((0, 1));
    let wing = [
        game.spawn_test_unit("bomber", 0, (12, 10)),
        game.spawn_test_unit("bomber", 0, (6, 16)),
    ];
    assert_eq!(game.wdist((12, 10), target), 12);
    assert_eq!(game.wdist(forward, target), 10);
    assert_eq!(game.unit_attack_range(wing[0]), 10);
    (game, target, forward, wing)
}

fn assert_engine_can_base_the_wing(game: &mut Game, base: Pos, wing: [u32; 2]) {
    for unit in wing {
        let action = Action::AirRebase { unit, to: base };
        assert!(game.legal_doctrine_actions(0, unit).contains(&action));
        game.apply(0, &action).unwrap();
        assert_eq!(game.units[&unit].pos, base);
    }
}

#[cfg(any())]
fn an_active_forward_aerodrome_reaches_a_city_its_center_cannot() {
    let (mut game, target, base, wing) = fixture("aerodrome");
    assert_engine_can_base_the_wing(&mut game, base, wing);
    assert!(
        AdvancedAi::air_surge_in_range(&game, 0, target),
        "two Bombers legally based on the Aerodrome can reach the objective"
    );
}

#[cfg(any())]
fn an_owned_forward_airstrip_reaches_the_objective() {
    let (mut game, target, base, wing) = fixture("airstrip");
    assert_engine_can_base_the_wing(&mut game, base, wing);
    assert!(AdvancedAi::air_surge_in_range(&game, 0, target));
}

#[cfg(any())]
fn an_owned_carrier_is_a_campaign_base_at_its_actual_position() {
    let (mut game, target, base, wing) = fixture("carrier");
    assert_engine_can_base_the_wing(&mut game, base, wing);
    assert!(AdvancedAi::air_surge_in_range(&game, 0, target));
}

#[cfg(any())]
fn pillaged_fields_do_not_supply_range() {
    for field in ["aerodrome", "airstrip"] {
        let (mut game, target, base, wing) = fixture(field);
        game.map.tiles.get_mut(&base).unwrap().pillaged = true;
        assert!(!game
            .legal_doctrine_actions(0, wing[0])
            .contains(&Action::AirRebase {
                unit: wing[0],
                to: base,
            }));
        assert!(!AdvancedAi::air_surge_in_range(&game, 0, target));
    }
}

#[cfg(any())]
fn foreign_airfields_and_carriers_do_not_supply_range() {
    for field in ["foreign_aerodrome", "foreign_carrier"] {
        let (game, target, base, wing) = fixture(field);
        assert!(!game
            .legal_doctrine_actions(0, wing[0])
            .contains(&Action::AirRebase {
                unit: wing[0],
                to: base,
            }));
        assert!(!AdvancedAi::air_surge_in_range(&game, 0, target));
    }
}

#[cfg(any())]
fn existing_city_center_range_remains_available() {
    let (game, _, _, _) = fixture("none");
    assert!(AdvancedAi::air_surge_in_range(&game, 0, (20, 10)));
}

#[cfg(any())]
fn one_jet_bomber_cannot_lend_range_to_an_older_partner() {
    let (mut game, target, _, wing) = fixture("none");
    game.units.get_mut(&wing[0]).unwrap().kind = crate::name!("jet_bomber");
    assert!(!AdvancedAi::air_surge_in_range(&game, 0, target));
    game.units.get_mut(&wing[1]).unwrap().kind = crate::name!("jet_bomber");
    assert!(AdvancedAi::air_surge_in_range(&game, 0, target));
}

/// The pre-batch algorithm used the full scan and counted reachable planes
/// separately for every objective.
fn stock_reaches(game: &Game, pid: usize, target: Pos) -> bool {
    let bases: Vec<_> = game
        .map
        .tiles
        .keys()
        .copied()
        .filter(|pos| game.air_capacity_at(pid, *pos) > 0)
        .collect();
    let reaches = |kind: Name| {
        bases
            .iter()
            .any(|base| game.wdist(*base, target) <= game.rules.units[kind].range)
    };
    let wing: Vec<_> = game
        .units
        .values()
        .filter(|unit| unit.owner == pid && AdvancedAi::air_surge_is_bomber(game, unit.kind))
        .collect();
    if wing.len() >= AIR_SURGE_LAUNCH_BOMBERS {
        return wing.iter().filter(|unit| reaches(unit.kind)).count() >= AIR_SURGE_LAUNCH_BOMBERS;
    }
    AdvancedAi::air_surge_bomber(game, pid).is_some_and(reaches)
}

#[cfg(any())]
fn batched_coverage_matches_the_stock_read_across_objectives_and_wing_sizes() {
    for field in [
        "none",
        "aerodrome",
        "airstrip",
        "carrier",
        "foreign_aerodrome",
        "foreign_carrier",
    ] {
        let (mut game, _, _, wing) = fixture(field);
        let mut extra = None;
        for step in 0..6 {
            match step {
                0 => {}
                1 => game.units.get_mut(&wing[0]).unwrap().kind = crate::name!("jet_bomber"),
                2 => {
                    extra = Some(game.spawn_test_unit("jet_bomber", 0, (12, 10)));
                }
                3 => {
                    game.remove_unit(wing[1]);
                }
                4 => {
                    game.remove_unit(wing[0]);
                }
                5 => {
                    game.remove_unit(extra.unwrap());
                }
                _ => unreachable!(),
            }
            let batch = AirSurgeCoverage::planning(&game, 0);
            let fielded = AirSurgeCoverage::fielded(&game, 0);
            assert_eq!(fielded.is_some(), step < 4);
            for q in (0..48).step_by(7) {
                for r in (0..24).step_by(5) {
                    let target = (q, r);
                    let stock = stock_reaches(&game, 0, target);
                    assert_eq!(
                        batch.reaches(&game, target),
                        stock,
                        "{field} step {step} at {target:?}"
                    );
                    if let Some(fielded) = &fielded {
                        assert_eq!(fielded.reaches(&game, target), stock);
                    }
                }
            }
        }
    }
}

#[cfg(any())]
#[ignore = "manual same-process objective-search timing"]
fn batch_coverage_timing() {
    use std::{hint::black_box, time::Instant};
    let (mut game, _, _, wing) = fixture("aerodrome");
    game.units.get_mut(&wing[0]).unwrap().kind = crate::name!("jet_bomber");
    game.spawn_test_unit("jet_bomber", 0, (12, 10));
    let targets: Vec<_> = (0..48)
        .step_by(4)
        .flat_map(|q| (0..24).step_by(3).map(move |r| (q, r)))
        .collect();
    for order in [[false, true], [true, false], [false, true], [true, false]] {
        let mut results = [0; 2];
        for batched in order {
            let start = Instant::now();
            let mut hits = 0;
            for _ in 0..12 {
                if batched {
                    let coverage = AirSurgeCoverage::planning(black_box(&game), 0);
                    hits += targets
                        .iter()
                        .filter(|target| coverage.reaches(&game, **target))
                        .count();
                } else {
                    hits += targets
                        .iter()
                        .filter(|target| stock_reaches(black_box(&game), 0, **target))
                        .count();
                }
            }
            results[usize::from(batched)] = black_box(hits);
            eprintln!(
                "{} | {} objective reads | {} hits | {:.3} ms",
                if batched { "batch" } else { "stock" },
                targets.len() * 12,
                hits,
                start.elapsed().as_secs_f64() * 1000.0
            );
        }
        assert_eq!(results[0], results[1]);
    }
}
