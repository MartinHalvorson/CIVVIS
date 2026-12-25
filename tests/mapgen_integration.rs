//! Cross-crate integration tests verifying `civvis-mapgen` portals, historical
//! battlefields, and Trafalgar scenarios wired into full `civvis::game::Game`
//! instances.

use std::collections::BTreeSet;

use civvis::game::{Action, Game, GameOptions};
use civvis::hex;
use civvis::historical_scenarios;
use civvis::historical_terrain;
use civvis::name::Name;
use civvis::obs;
use civvis::rules::Rules;
use civvis::setup::{MapScript, MapTopology, TacticsRules};
use civvis::trafalgar::{
    self, admiral_formation, cell, rate_promotions, Ship, ADMIRAL_MOVEMENT_BONUS, BRITISH,
    COMBINED, FLAGSHIPS, HEIGHT, SHIP_OF_THE_LINE, WIDTH,
};
use civvis::Pos;

fn portals_game(script: MapScript) -> Game {
    Game::new_with(GameOptions {
        map_script: script,
        map_topology: MapTopology::Portals,
        ..GameOptions::new(6, 74, 46, 77, 100, 0)
    })
}

#[test]
fn portals_show_the_return_number_and_let_a_unit_step_through() {
    let mut game = portals_game(MapScript::Lakes);
    let view = obs::observation_spectator(&game, 0);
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
    let mut game = portals_game(MapScript::WaterWorld);
    let zones = game.map.portal_zones().unwrap();
    let a = zones[0].gates[2].tiles[2];
    let b = zones[3].gates[2].tiles[2];
    let ship = game.spawn_unit("galley", 0, a);
    assert!(game.reachable(ship).contains(&b));
    game.apply(0, &Action::Move { unit: ship, to: b }).unwrap();
    assert_eq!(game.units[&ship].pos, b);
}

/// An army that stood in a line opens in a line. Every piece of a force
/// has to come down on that side's own front rather than in a clump around
/// one tile — and, at Thermopylae in particular, the Greeks have to be in
/// the gate and the Persians outside it, because a rearguard that opens
/// west of the wall is not holding anything.
#[test]
fn each_force_forms_up_along_its_own_front() {
    for scenario in historical_scenarios::generic_scenarios() {
        let mut options =
            GameOptions::new(2, scenario.width, scenario.height, 2026, scenario.turns, 0);
        options.map_script = historical_scenarios::script_from_id(scenario.id).unwrap();
        options.start_era = scenario.era_index;
        options.barbarians = false;
        let game = Game::new_with(options);
        let plan = historical_terrain::by_id(scenario.id).unwrap();
        let rules = Rules::embedded();
        for side in 0..2 {
            // Aircraft are based rather than drawn up: a squadron belongs
            // to whatever can carry it, not to a place in the line, so it
            // is not held to the front the ground and the ships form on.
            let placed: Vec<Pos> = game
                .player_unit_ids(side)
                .iter()
                .filter_map(|uid| game.units.get(uid))
                .filter(|unit| {
                    rules
                        .units
                        .get(unit.kind.as_str())
                        .is_none_or(|spec| spec.domain.as_deref() != Some("air"))
                })
                .map(|unit| unit.pos)
                .collect();
            assert!(
                !placed.is_empty(),
                "{} side {side} deployed nothing",
                scenario.id
            );
            // Every piece within reach of the segment its side formed on.
            // Four hexes is loose on purpose: a line spills backward when
            // its own front is short, and some of these fronts are two
            // tiles wide by design.
            let front = plan.fronts[side];
            let (fx, fy) = historical_terrain::chart_point(&game.map, front.from);
            let (tx, ty) = historical_terrain::chart_point(&game.map, front.to);
            for pos in &placed {
                let (col, row) = hex::axial_to_offset(pos.0, pos.1);
                let off = historical_terrain::distance_to_segment(
                    (col as f32, row as f32),
                    (fx, fy),
                    (tx, ty),
                );
                assert!(
                    off <= 4.5,
                    "{} side {side} put a unit {off:.1} from its front at {pos:?}",
                    scenario.id
                );
            }
        }
    }
}

/// The Greeks hold the gate and the Persians are outside it: the one
/// arrangement that makes Thermopylae the battle it was, checked on the
/// board rather than in the briefing.
#[test]
fn leonidas_opens_inside_the_gate_and_xerxes_outside_it() {
    let scenario = historical_scenarios::by_id("thermopylae").unwrap();
    let mut options = GameOptions::new(2, scenario.width, scenario.height, 2026, scenario.turns, 0);
    options.map_script = historical_scenarios::script_from_id("thermopylae").unwrap();
    options.start_era = scenario.era_index;
    options.barbarians = false;
    let game = Game::new_with(options);
    let column = |side: usize| {
        game.player_unit_ids(side)
            .iter()
            .filter_map(|uid| game.units.get(uid))
            .map(|unit| hex::axial_to_offset(unit.pos.0, unit.pos.1).0)
            .collect::<Vec<_>>()
    };
    let greeks = column(0);
    let persians = column(1);
    let gate = game.map.width / 2;
    assert!(
        greeks.iter().all(|col| *col >= gate),
        "the Hellenic rearguard must stand at or east of the Middle Gate, got {greeks:?}"
    );
    assert!(
        persians.iter().all(|col| *col < gate),
        "the Persian host must still be west of the gate, got {persians:?}"
    );
}

/// The Trafalgar scenario as the lobby and the launcher actually build it.
fn battle(seed: u64) -> Game {
    Game::new_with(GameOptions {
        map_script: MapScript::Trafalgar,
        map_topology: MapTopology::Flat,
        // Everything a player could ask for and a scenario refuses: a
        // city each, production, gold, research, uniques and a flag.
        tactics: TacticsRules {
            cities: 1,
            production: 90,
            gold: 90,
            turns_per_tech: 3,
            unique_units: true,
            flag: true,
            heal: false,
            ..TacticsRules::default()
        },
        civs: vec!["Nubia".to_string(), "Scythia".to_string()],
        randomize_civs: true,
        ..GameOptions::new(2, WIDTH, HEIGHT, seed, 100, 4)
    })
}

/// The whole scenario, built the way the lobby builds it: sixty ships of
/// the line on the water, twenty-seven to thirty-three, each one on the
/// tile its table names.
#[test]
fn the_two_fleets_reach_the_board_ship_for_ship() {
    let game = battle(1_805);
    for (pid, fleet) in [(0usize, &BRITISH[..]), (1, &COMBINED[..])] {
        for Ship {
            at: (col, row),
            name: ship,
            ..
        } in fleet
        {
            let pos = hex::offset_to_axial(*col, *row);
            let standing = game.units_at(pos);
            assert_eq!(standing.len(), 1, "no ship stands where {ship} should");
            let unit = &game.units[&standing[0]];
            assert_eq!(unit.owner, pid, "{ship} is flying the wrong flag");
            assert_eq!(
                unit.kind.as_str(),
                SHIP_OF_THE_LINE,
                "{ship} is the wrong ship"
            );
        }
    }
    let afloat = |pid: usize| game.player_unit_ids(pid).len();
    assert_eq!(afloat(0), BRITISH.len());
    assert_eq!(afloat(1), COMBINED.len());
}

/// The admirals reach the board: every flagship sails a tile further, and
/// the ones worth a fighting tier fire ten heavier.
#[test]
fn an_admirals_stars_reach_his_flagship() {
    let game = battle(1_805);
    let plain = game.rules.units[SHIP_OF_THE_LINE].moves;
    for (pid, fleet) in [(0usize, &BRITISH[..]), (1, &COMBINED[..])] {
        for ship in fleet {
            let uid = game.units_at(hex::offset_to_axial(ship.at.0, ship.at.1))[0];
            let flagship = ship.stars > 0;
            let moves = game.unit_max_moves(uid);
            let expected = plain
                + if flagship {
                    ADMIRAL_MOVEMENT_BONUS
                } else {
                    0.0
                };
            assert!(
                (moves - expected).abs() < 1e-9,
                "{} (seat {pid}) has {moves} movement, not {expected}",
                ship.name
            );
            assert_eq!(
                game.units[&uid].formation,
                admiral_formation(ship.stars),
                "{} is in the wrong fighting tier",
                ship.name
            );
        }
    }

    // Two ships alike in every way but the flag aboard, in separate copies
    // of the same battle, firing on the same enemy from the same water.
    let one_broadside = |stars: u8| -> i32 {
        let mut game = battle(1_805);
        let (from, at) = (hex::offset_to_axial(4, 2), hex::offset_to_axial(5, 2));
        let firing = game.spawn_unit(SHIP_OF_THE_LINE, 0, from);
        let struck = game.spawn_unit(SHIP_OF_THE_LINE, 1, at);
        let unit = game.units.get_mut(&firing).unwrap();
        unit.promotions
            .extend(rate_promotions(100).iter().map(|name| Name::new(name)));
        unit.formation = admiral_formation(stars);
        game.apply(
            0,
            &Action::Ranged {
                unit: firing,
                target: at,
            },
        )
        .expect("a ship of the line can fire on an enemy alongside");
        game.units[&struck].hp
    };
    let (nelson, villeneuve) = (one_broadside(5), one_broadside(2));
    assert!(
        nelson < villeneuve,
        "a five-star admiral's ship left {nelson} hit points where a two-star's left \
             {villeneuve}"
    );
    assert_eq!(
        one_broadside(4),
        nelson,
        "four and five stars are the same tier"
    );
    assert_eq!(
        one_broadside(3),
        villeneuve,
        "three stars is not a fighting tier"
    );
}

#[test]
fn a_ship_of_the_line_fights_heavier_than_a_sixty_four() {
    let game = battle(1_805);
    let afloat = |at: (i32, i32)| {
        let standing = game.units_at(hex::offset_to_axial(at.0, at.1));
        &game.units[&standing[0]]
    };
    for ship in BRITISH.iter().chain(COMBINED.iter()) {
        let unit = afloat(ship.at);
        let expected: BTreeSet<String> = rate_promotions(ship.guns)
            .iter()
            .map(|name| (*name).to_string())
            .collect();
        let held: BTreeSet<String> = unit
            .promotions
            .iter()
            .map(|name| name.to_string())
            .collect();
        assert_eq!(held, expected, "{} carries the wrong rate", ship.name);
        assert_eq!(
            unit.level,
            1 + expected.len() as i32,
            "{}'s level",
            ship.name
        );
    }

    // Santisima Trinidad, 136, against San Leandro, 64 — the heaviest and
    // the lightest ship in the same line, so nothing but the rate differs.
    let trinidad = afloat(COMBINED[10].at);
    let leandro = afloat(COMBINED[15].at);
    assert!(COMBINED[10].name.starts_with("Santisima Trinidad"));
    assert!(COMBINED[15].name.starts_with("San Leandro"));
    assert_eq!(trinidad.kind, leandro.kind, "the two differ by rate alone");

    // Reach is deliberately equal: every ship on the board fires two
    // tiles, whatever she rates.
    for at in [trinidad.id, leandro.id, afloat(COMBINED[12].at).id] {
        assert_eq!(
            game.unit_attack_range(at),
            2,
            "reach is not a rate difference here"
        );
    }

    // Two identical ships on the same empty water at the top of the chart,
    // in separate copies of the same battle, so the only difference
    // between the two firings is the rate of the ship firing.
    let one_broadside = |rate: u16| -> i32 {
        let mut game = battle(1_805);
        let (from, at) = (hex::offset_to_axial(4, 2), hex::offset_to_axial(5, 2));
        assert!(game.units_at(from).is_empty() && game.units_at(at).is_empty());
        let firing = game.spawn_unit(SHIP_OF_THE_LINE, 0, from);
        let struck = game.spawn_unit(SHIP_OF_THE_LINE, 1, at);
        let promotions: Vec<Name> = rate_promotions(rate)
            .iter()
            .map(|name| Name::new(name))
            .collect();
        game.units
            .get_mut(&firing)
            .unwrap()
            .promotions
            .extend(promotions);
        game.apply(
            0,
            &Action::Ranged {
                unit: firing,
                target: at,
            },
        )
        .expect("a ship of the line can fire on an enemy alongside");
        game.units[&struck].hp
    };
    let (heavy, light) = (one_broadside(74), one_broadside(64));
    assert!(
        heavy < light,
        "a ship of the line's broadside left {heavy} hit points where a 64 left {light}"
    );
}

/// Britain moves first. Seat 0 is Britain, seat 0 opens the game, and
/// nothing about the roster the caller asked for changes either.
#[test]
fn britain_holds_the_first_seat_and_the_first_turn() {
    let game = battle(1_805);
    assert_eq!(game.players[0].civ, "England");
    assert_eq!(game.players[1].civ, "France");
    assert_eq!(game.current, 0, "Britain moves first");
    assert_eq!(game.turn, 1);
}

/// The seed rolls the map on every other script. Here it must move
/// nothing: two launches of a scenario are the same battle or the
/// scenario is not one.
#[test]
fn two_seeds_produce_the_same_battle() {
    let first = battle(1_805);
    let second = battle(20_261_021);
    let fleet = |game: &Game| {
        let mut ships: Vec<(usize, (i32, i32))> = game
            .units
            .values()
            .map(|unit| (unit.owner, hex::axial_to_offset(unit.pos.0, unit.pos.1)))
            .collect();
        ships.sort();
        ships
    };
    assert_eq!(
        fleet(&first),
        fleet(&second),
        "the fleets moved with the seed"
    );
    let ground = |game: &Game| {
        let mut chart: Vec<((i32, i32), String, Option<String>)> = game
            .map
            .tiles
            .iter()
            .map(|(pos, tile)| {
                (
                    hex::axial_to_offset(pos.0, pos.1),
                    tile.terrain.to_string(),
                    tile.feature.map(|feature| feature.to_string()),
                )
            })
            .collect();
        chart.sort();
        chart
    };
    assert_eq!(
        ground(&first),
        ground(&second),
        "the chart moved with the seed"
    );
}

/// The board is the chart: the sea both fleets manoeuvre over is sailable
/// coast, Cape Trafalgar is dry land, and the shoals are reef.
#[test]
fn the_board_is_the_chart_that_was_drawn() {
    let game = battle(1_805);
    let (mut sea, mut shore, mut shoal) = (0, 0, 0);
    for row in 0..HEIGHT {
        for col in 0..WIDTH {
            let tile = &game.map.tiles[&hex::offset_to_axial(col, row)];
            let feature = tile.feature.map(|feature| feature.to_string());
            match cell(col, row) {
                Some(b'~') => {
                    assert_eq!(tile.terrain.as_str(), "coast", "({col}, {row}) is not sea");
                    assert_eq!(feature, None, "({col}, {row}) grew something in open water");
                    sea += 1;
                }
                Some(b':') => {
                    assert_eq!(tile.terrain.as_str(), "coast");
                    assert_eq!(
                        feature.as_deref(),
                        Some("reef"),
                        "({col}, {row}) is not shoal"
                    );
                    shoal += 1;
                }
                _ => {
                    assert!(
                        !game.rules.is_water(tile),
                        "({col}, {row}) should be the Andalusian shore"
                    );
                    shore += 1;
                }
            }
        }
    }
    assert_eq!(sea + shoal + shore, WIDTH * HEIGHT);
    assert!(
        shoal > 0 && shore > 0 && sea > shore * 8,
        "{sea} sea, {shoal} shoal, {shore} shore"
    );
}

/// A scenario overrules the arena economy it was handed.
#[test]
fn the_scenario_fixes_the_economy_it_is_fought_under() {
    let game = battle(1_805);
    assert_eq!(game.tactics.cities, 0);
    assert_eq!(game.tactics.production, 0);
    assert_eq!(game.tactics.gold, 0);
    assert_eq!(game.tactics.turns_per_tech, 0);
    assert!(!game.tactics.unique_units);
    assert!(!game.tactics.flag);
    assert!(!game.tactics.fog);
    assert!(game.cities.is_empty(), "no city stands on this water");
    assert!(
        game.arena_flags.is_empty(),
        "no flag is planted on this water"
    );
    assert_eq!(game.tactics.turn_limit, TacticsRules::default().turn_limit);
    assert_eq!(game.tactics.best_of, TacticsRules::default().best_of);
    assert_eq!(
        game.players
            .iter()
            .filter(|player| player.is_minor && !player.is_free_city)
            .count(),
        0
    );
}

/// The two sides are at war and know it, and every ship can reach the
/// fighting.
#[test]
fn both_fleets_open_at_war_with_the_water_between_them_sailable() {
    let game = battle(1_805);
    assert!(game.is_at_war(0, 1), "the fleets must open in action");
    let victory = game.units_at(hex::offset_to_axial(FLAGSHIPS[0].0, FLAGSHIPS[0].1))[0];
    let bucentaure = hex::offset_to_axial(FLAGSHIPS[1].0, FLAGSHIPS[1].1);
    assert!(
        game.route_step(victory, bucentaure, 0).is_some(),
        "Victory cannot bear down on Bucentaure"
    );
    let africa_at = BRITISH.last().unwrap().at;
    let africa = game.units_at(hex::offset_to_axial(africa_at.0, africa_at.1))[0];
    let rear = COMBINED.last().unwrap().at;
    assert!(
        game.route_step(africa, hex::offset_to_axial(rear.0, rear.1), 0)
            .is_some(),
        "Africa cannot reach the enemy rear"
    );
}

#[test]
fn trafalgar_exports_reexport_verbatim() {
    assert_eq!(trafalgar::WIDTH, WIDTH);
    assert_eq!(trafalgar::HEIGHT, HEIGHT);
}

#[derive(Clone, Debug)]
struct RefusingGate {
    target_pid: usize,
    refusals: u32,
}

impl civvis::game::ActionGate for RefusingGate {
    fn refuses(
        &mut self,
        _game: &mut Game,
        pid: usize,
        action: &Action,
    ) -> Option<&'static str> {
        if pid == self.target_pid && matches!(action, Action::EndTurn) {
            self.refusals += 1;
            Some("custom action gate refused EndTurn")
        } else {
            None
        }
    }

    fn clone_box(&self) -> Box<dyn civvis::game::ActionGate> {
        Box::new(self.clone())
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn into_any(self: Box<Self>) -> Box<dyn std::any::Any> {
        self
    }
}

#[test]
fn custom_action_gate_and_mercy_evaluator_seams_work_without_downstream_types() {
    let mut game = Game::new_with(GameOptions::new(2, 20, 14, 42_001, 50, 0));
    game.host_gate = Some(Box::new(RefusingGate {
        target_pid: 0,
        refusals: 0,
    }));

    // Cloning the game clones the boxed gate cleanly.
    let mut cloned = game.clone();
    let err = cloned.apply(0, &Action::EndTurn).unwrap_err();
    assert_eq!(err, "custom action gate refused EndTurn");
    let cloned_gate = cloned
        .host_gate
        .as_deref()
        .and_then(|gate| gate.as_any().downcast_ref::<RefusingGate>())
        .unwrap();
    assert_eq!(cloned_gate.refusals, 1);

    // Original gate was untouched by the clone's refusal.
    let orig_gate = game
        .host_gate
        .as_deref()
        .and_then(|gate| gate.as_any().downcast_ref::<RefusingGate>())
        .unwrap();
    assert_eq!(orig_gate.refusals, 0);

    // Remove the gate and test custom MercyEvaluator callback injection.
    game.host_gate = None;
    fn always_seat_zero(_game: &Game, threshold: f64) -> Option<usize> {
        (threshold <= 0.5).then_some(0)
    }
    game.mercy_rule = Some(0.5);
    game.set_mercy_evaluator(Some(always_seat_zero));
    while !game.is_finished() && game.turn < 3 {
        let pid = game.current;
        game.apply(pid, &Action::EndTurn).unwrap();
    }
    assert_eq!(game.winner, Some(0));
    assert_eq!(
        game.victory_type.as_deref(),
        Some(civvis::game::MERCY_VICTORY)
    );
}

#[test]
fn game_non_test_sources_have_zero_downstream_crate_edges() {
    use std::path::Path;

    let forbidden = [
        "ai",
        "chaos_monkey",
        "doctrine",
        "elo",
        "evolve",
        "host_tactics",
        "mirror",
        "odds",
        "rival_war_pace",
        "routes",
        "server",
        "simultaneous",
        "skirmish",
        "strategic",
        "strategies",
        "trade_decider",
        "valuenet",
    ];

    fn collect_rs(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                collect_rs(&path, out);
            } else if path.extension().and_then(|s| s.to_str()) == Some("rs") {
                out.push(path);
            }
        }
    }

    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = vec![root.join("src/game.rs")];
    collect_rs(&root.join("src/game"), &mut files);
    files.sort();

    // Known test-only module files included behind `#[cfg(test)] mod ...;` in src/game.rs.
    let test_only_stems = [
        "combat_scenarios.rs",
        "district_mechanics.rs",
        "victory_conditions.rs",
        "government_deck.rs",
    ];

    let mut violations = Vec::new();
    for file in files {
        let rel = file.strip_prefix(root).unwrap().to_string_lossy();
        if rel.ends_with("tests.rs")
            || rel.ends_with("_tests.rs")
            || rel.contains("/tests/")
            || test_only_stems.iter().any(|name| rel.ends_with(name))
        {
            continue;
        }
        let text = std::fs::read_to_string(&file).unwrap();
        let mut in_cfg_test = false;
        let mut depth: i32 = 0;
        let mut saw_brace = false;
        for (line_no, line) in text.lines().enumerate() {
            let trimmed = line.trim();
            if !in_cfg_test && trimmed.starts_with("#[cfg(test)]") {
                in_cfg_test = true;
                depth = 0;
                saw_brace = false;
                continue;
            }
            if in_cfg_test {
                for ch in line.chars() {
                    if ch == '{' {
                        depth += 1;
                        saw_brace = true;
                    } else if ch == '}' {
                        depth -= 1;
                    }
                }
                if (saw_brace && depth <= 0) || (!saw_brace && trimmed.ends_with(';')) {
                    in_cfg_test = false;
                }
                continue;
            }
            if trimmed.starts_with("//") {
                continue;
            }
            for banned in forbidden {
                let needle = format!("crate::{banned}");
                if let Some(pos) = line.find(&needle) {
                    let after = line.as_bytes().get(pos + needle.len()).copied();
                    let boundary = after.is_none_or(|b| !b.is_ascii_alphanumeric() && b != b'_');
                    if boundary {
                        violations.push(format!("{rel}:{}: {trimmed}", line_no + 1));
                    }
                }
            }
        }
    }
    assert!(
        violations.is_empty(),
        "non-test code under src/game/ must not import downstream modules:\n{}",
        violations.join("\n")
    );
}
