use super::*;

mod park_purchases;

const TAGS: [&str; 7] = [
    "victory-deadline-budget",
    "siege-positive-damage-budget",
    "culture-faith-reservation",
    "capital-campaign-router",
    "tourism-land-reservation",
    "reinforce-before-stall",
    "capture-hold-chain",
];

fn board(target: VictoryTarget) -> (Game, AdvancedAi, u32, u32) {
    let mut g = Game::new_full(2, 24, 16, 91_120, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
    }
    let home = g.found_city_for(0, (4, 4), None);
    let enemy = g.found_city_for(1, (16, 8), None);
    g.record_contact(0, 1);
    g.current = 0;
    g.turn = 80;
    let ai = AdvancedAi::targeting(target);
    (g, ai, home, enemy)
}

fn plan(g: &Game, target: u32, strategy: GrandStrategy) -> StrategicPlan {
    StrategicPlan {
        strategy,
        target_player: Some(1),
        target_city: Some(target),
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
    }
}

fn park(g: &mut Game, cid: u32) -> [Pos; 4] {
    let site = [(6, 4), (5, 5), (6, 5), (5, 6)];
    for pos in site {
        let tile = g.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = crate::name!("mountain");
        tile.owner_city = Some(cid);
        tile.resource = None;
        tile.district = None;
        tile.wonder = None;
        tile.improvement = None;
        if !g.cities[&cid].owned_tiles.contains(&pos) {
            g.cities.get_mut(&cid).unwrap().owned_tiles.push(pos);
        }
    }
    g.map.tiles.get_mut(&site[0]).unwrap().terrain = crate::name!("grassland");
    g.spawn_test_unit("warrior", 0, site[0]);
    site
}

#[cfg(any())]
fn land_reservation_precedes_unlock_and_never_changes_real_terrain() {
    let (mut g, mut ai, home, enemy) = board(VictoryTarget::Culture);
    let site = park(&mut g, home);
    g.players[0].civics.insert(crate::name!("humanism"));
    ai.enable_tourism_land_reservation();
    ai.plan_tourism_land(&g, 0);
    assert!(site.iter().all(|p| ai.conversion.parks.contains(p)));
    assert!(ai.conversion_land_penalty(&g, site[0], "farm") < 0.0);
    let item = Item::District {
        district: crate::name!("campus"),
        pos: site[0],
    };
    assert!(
        ai.conversion_production_adjustment(
            &g,
            0,
            home,
            &item,
            &plan(&g, enemy, GrandStrategy::Culture),
            ProductionQuote {
                turns: 5.0,
                raw: 1000.0
            }
        ) < 0.0
    );
    assert!(!g.players[0].civics.contains(&crate::name!("conservation")));
    assert!(g.map.tiles[&site[0]].improvement.is_none());
    ai.disable_tourism_land_reservation();
    assert_eq!(ai.conversion_land_penalty(&g, site[0], "farm"), 0.0);
}

#[cfg(any())]
fn large_no_barbarians_board_arms_tourism_land_reservation_with_parity() {
    let mut g = Game::new_full(6, 74, 46, 91_121, 250, 0, false);
    assert!(g.barb_pid.is_none());
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
    }
    let home = g.found_city_for(0, (4, 4), None);
    g.current = 0;
    g.turn = 80;
    let site = park(&mut g, home);
    g.players[0].civics.insert(crate::name!("humanism"));

    let mut culture = AdvancedAi::targeting(VictoryTarget::Culture);
    assert!(!culture.tourism_land_reservation);
    culture.plan_tourism_land(&g, 0);
    assert!(
        site.iter().all(|p| culture.conversion.parks.contains(p)),
        "Culture seat auto-arms tourism-land-reservation on large No-Barbarians board"
    );
    assert!(culture.conversion_land_penalty(&g, site[0], "farm") < 0.0);

    let mut adaptive = AdvancedAi::new();
    adaptive.plan = Some(StrategicPlan {
        strategy: GrandStrategy::Culture,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: g.turn,
    });
    adaptive.plan_tourism_land(&g, 0);
    assert!(
        site.iter().all(|p| adaptive.conversion.parks.contains(p)),
        "Adaptive seat pursuing Culture auto-arms tourism-land-reservation on large No-Barbarians board"
    );

    let mut frozen = AdvancedAi::targeting(VictoryTarget::Culture);
    frozen.rival_rules_frozen = true;
    frozen.plan_tourism_land(&g, 0);
    assert!(
        frozen.conversion.parks.is_empty(),
        "frozen rival keeps explicit opt-in parity"
    );

    let mut with_barbs = g.clone();
    with_barbs.barb_pid = Some(6);
    let mut barbs_culture = AdvancedAi::targeting(VictoryTarget::Culture);
    barbs_culture.plan_tourism_land(&with_barbs, 0);
    assert!(
        barbs_culture.conversion.parks.is_empty(),
        "Barbarian-active board keeps explicit opt-in parity"
    );
}

#[cfg(any())]
fn siege_budget_rejects_an_archer_only_train_and_accepts_a_capable_force() {
    let (mut g, mut ai, _, enemy) = board(VictoryTarget::Domination);
    g.at_war.insert((0, 1));
    let pos = g.nbrs(g.cities[&enemy].pos)[0];
    let archer = g.spawn_test_unit("archer", 0, pos);
    ai.enable_siege_positive_damage_budget();
    assert!(!ai.conversion_siege_ready(&g, 0, enemy, &[archer]));
    let mut force = vec![archer];
    for p in g.nbrs(g.cities[&enemy].pos) {
        force.push(g.spawn_test_unit("modern_armor", 0, p));
    }
    assert!(ai.conversion_siege_ready(&g, 0, enemy, &force));
    ai.disable_siege_positive_damage_budget();
    assert!(ai.conversion_siege_ready(&g, 0, enemy, &[archer]));
}

#[cfg(any())]
fn staged_siege_can_budget_a_last_seen_city_outside_current_sight() {
    let (mut g, mut ai, _, enemy) = board(VictoryTarget::Domination);
    g.at_war.insert((0, 1));
    let city_pos = g.cities[&enemy].pos;
    g.cities
        .get_mut(&enemy)
        .unwrap()
        .buildings
        .push(crate::name!("walls"));
    g.cities.get_mut(&enemy).unwrap().wall_hp = 100;
    let gun = g.spawn_test_unit("rocket_artillery", 0, (city_pos.0 - 5, city_pos.1));
    let taker = g.spawn_test_unit("modern_armor", 0, (city_pos.0 - 4, city_pos.1));
    let force = [gun, taker];
    assert!(!g.player_visibility(0).contains(&city_pos));
    ai.enable_siege_positive_damage_budget();
    g.players[0].remembered_cities.remove(&enemy);
    assert!(ai.conversion_siege_budget(&g, 0, enemy, &force).is_none());

    let memory = g.remember_city(&g.cities[&enemy]);
    g.players[0].remembered_cities.insert(enemy, memory);
    let (turns, endurance) = ai
        .conversion_siege_budget(&g, 0, enemy, &force)
        .expect("a known city keeps a siege budget through fog");
    assert!(turns.is_finite(), "a gun and taker can breach: {turns}");
    assert!(endurance > 0.0);
}

#[cfg(any())]
fn siege_budget_does_not_credit_melee_that_will_hold_outside_strong_walls() {
    let (mut g, mut ai, _, enemy) = board(VictoryTarget::Domination);
    g.at_war.insert((0, 1));
    g.cities
        .get_mut(&enemy)
        .unwrap()
        .buildings
        .push(crate::name!("walls"));
    let full_wall = g.city_max_wall_hp(&g.cities[&enemy]);
    assert!(full_wall > 0);
    g.cities.get_mut(&enemy).unwrap().wall_hp = full_wall;
    let force: Vec<_> = g
        .nbrs(g.cities[&enemy].pos)
        .into_iter()
        .map(|pos| g.spawn_test_unit("modern_armor", 0, pos))
        .collect();
    ai.enable_siege_positive_damage_budget();
    let (turns, _) = ai.conversion_siege_budget(&g, 0, enemy, &force).unwrap();
    assert!(
        turns.is_infinite(),
        "the force has no executable wall damage"
    );
    assert!(!ai.conversion_siege_ready(&g, 0, enemy, &force));

    g.cities.get_mut(&enemy).unwrap().wall_hp = full_wall / 5;
    let (turns, _) = ai.conversion_siege_budget(&g, 0, enemy, &force).unwrap();
    assert!(
        turns.is_finite(),
        "melee can strike a wall at one fifth health"
    );
}

#[cfg(any())]
fn a_single_gun_does_not_hide_a_losing_wall_damage_budget() {
    let (mut g, mut ai, home, enemy) = board(VictoryTarget::Domination);
    g.at_war.insert((0, 1));
    g.cities
        .get_mut(&enemy)
        .unwrap()
        .buildings
        .push(crate::name!("renaissance_walls"));
    g.cities.get_mut(&enemy).unwrap().wall_hp = 300;
    let pos = g.cities[&enemy].pos;
    g.spawn_test_unit("modern_armor", 1, pos);
    let gun = g.spawn_test_unit("catapult", 0, (pos.0 - 2, pos.1));
    let taker = g.spawn_test_unit("swordsman", 0, (pos.0 - 1, pos.1));
    let (finish, endurance) = ai
        .conversion_siege_budget(&g, 0, enemy, &[gun, taker])
        .unwrap();
    assert!(
        finish > endurance * 0.8,
        "{finish} turns against {endurance} endurance"
    );
    let item = Item::Unit {
        unit: crate::name!("catapult"),
    };
    let quote = ProductionQuote {
        turns: 5.0,
        raw: 1000.0,
    };
    let plan = plan(&g, enemy, GrandStrategy::Conquest);
    assert_eq!(
        ai.conversion_reinforcement_bonus(&g, 0, home, &item, &plan, quote),
        0.0
    );
    ai.enable_siege_positive_damage_budget();
    assert!(ai.conversion_reinforcement_bonus(&g, 0, home, &item, &plan, quote) > 0.0);
}

#[cfg(any())]
fn capital_router_needs_a_known_reachable_objective_and_keeps_the_opponent() {
    let (mut g, mut ai, _, enemy) = board(VictoryTarget::Domination);
    ai.enable_capital_campaign_router();
    assert_eq!(ai.conversion_campaign_target(&g, 0, Some(1)), None);
    g.at_war.insert((0, 1));
    g.spawn_test_unit("warrior", 0, g.nbrs(g.cities[&enemy].pos)[0]);
    assert_eq!(ai.conversion_campaign_target(&g, 0, Some(1)), Some(enemy));
    assert_eq!(ai.conversion_campaign_target(&g, 0, None), None);
    assert_eq!(ai.conversion_campaign_target(&g, 0, Some(0)), None);
}

#[cfg(any())]
fn capture_hold_uses_time_to_revolt_and_prioritizes_victor_and_repairs() {
    let (mut g, mut ai, home, enemy) = board(VictoryTarget::Domination);
    g.cities.get_mut(&enemy).unwrap().owner = 0;
    g.cities.get_mut(&enemy).unwrap().occupied_from = Some(1);
    g.cities.get_mut(&enemy).unwrap().loyalty = 60.0;
    g.cities.get_mut(&enemy).unwrap().hp = 100;
    Arc::make_mut(&mut g.observed_city_loyalty_per_turn).insert(enemy, -20.0);
    ai.enable_capture_hold_chain();
    assert_eq!(ai.conversion_garrison_priority(&g, &g.cities[&enemy]), 3.0);
    assert!(
        ai.conversion_garrison_priority(&g, &g.cities[&enemy])
            < ai.conversion_garrison_priority(&g, &g.cities[&home])
    );
    assert!(ai.conversion_hold_governor_bonus(&g, 0, enemy, "victor") > 800.0);
    assert_eq!(
        ai.conversion_hold_governor_bonus(&g, 0, enemy, "pingala"),
        0.0
    );
    let repair = Item::Repair {
        repair: crate::name!("monument"),
        pos: g.cities[&enemy].pos,
    };
    assert!(
        ai.conversion_production_adjustment(
            &g,
            0,
            enemy,
            &repair,
            &plan(&g, enemy, GrandStrategy::Conquest),
            ProductionQuote {
                turns: 3.0,
                raw: 1000.0
            }
        ) > 0.0
    );
}

#[cfg(any())]
fn capture_hold_stabilizes_occupied_cities_for_non_domination_lanes() {
    let (mut g, mut ai, _, enemy) = board(VictoryTarget::Science);
    g.cities.get_mut(&enemy).unwrap().owner = 0;
    g.cities.get_mut(&enemy).unwrap().occupied_from = Some(1);
    g.cities.get_mut(&enemy).unwrap().loyalty = 55.0;
    g.cities.get_mut(&enemy).unwrap().hp = 120;
    Arc::make_mut(&mut g.observed_city_loyalty_per_turn).insert(enemy, -18.0);
    ai.enable_capture_hold_chain();
    assert!(
        ai.conversion_hold_governor_bonus(&g, 0, enemy, "victor") > 800.0,
        "Science seat should send Victor to stabilize a loyalty-bleeding occupied city"
    );
    let repair = Item::Repair {
        repair: crate::name!("monument"),
        pos: g.cities[&enemy].pos,
    };
    assert!(
        ai.conversion_production_adjustment(
            &g,
            0,
            enemy,
            &repair,
            &plan(&g, enemy, GrandStrategy::Science),
            ProductionQuote {
                turns: 3.0,
                raw: 1000.0
            }
        ) > 0.0,
        "Science seat should prioritize repairing occupied cities"
    );
}

/// Manual, paired native Emperor measurement. Full games are intentionally
/// outside the unit-test gate; run this explicitly as documented in the
/// experiment note. Each arm changes only the measured seat's ten switches.
#[cfg(any())]
#[ignore]
fn emperor_conversion_paired_census() {
    let seeds: usize = std::env::var("CIVVIS_CONVERSION_SEEDS")
        .unwrap_or_else(|_| "2".into())
        .parse()
        .expect("positive seed count");
    assert!(seeds > 0);
    let mut results = Vec::new();
    for target in [VictoryTarget::Culture, VictoryTarget::Domination] {
        for index in 0..seeds {
            let seat = index % 4;
            for enabled in [false, true] {
                let mut game = Game::new_with(crate::game::GameOptions {
                    difficulty: "emperor".into(),
                    speed: "online".into(),
                    handicap_exempt: BTreeSet::from([seat]),
                    randomize_civs: true,
                    map_script: crate::setup::MapScript::Pangaea,
                    ..crate::game::GameOptions::new(4, 40, 24, 91_110_000 + index as u64, 250, 4)
                });
                game.native_competitions = true;
                let mut ais: Vec<_> = (0..game.players.len())
                    .map(|pid| {
                        let mut ai = AdvancedAi::new();
                        if pid == seat {
                            ai.retarget(target);
                            for tag in TAGS {
                                let gene = super::super::genes::GENES
                                    .iter()
                                    .find(|gene| gene.tag == tag)
                                    .unwrap();
                                if enabled {
                                    (gene.enable)(&mut ai);
                                } else {
                                    (gene.disable)(&mut ai);
                                }
                            }
                        } else if game.players[pid].is_major() {
                            ai.retarget(
                                [
                                    VictoryTarget::Science,
                                    VictoryTarget::Culture,
                                    VictoryTarget::Domination,
                                ][(pid + index) % 3],
                            );
                        }
                        ai
                    })
                    .collect();
                let started = std::time::Instant::now();
                crate::ai::run_game(&mut game, &mut ais);
                let requested = match target {
                    VictoryTarget::Culture => "culture",
                    _ => "domination",
                };
                let won = game.winning_players().contains(&seat);
                let row = serde_json::json!({"seed":91_110_000+index as u64,"seat":seat,"target":requested,"bundle_on":enabled,"winner":game.winner,"victory":game.victory_type,"target_win":won && game.victory_type.as_deref()==Some(requested),"any_win":won,"turn":game.reported_turn(),"seconds":started.elapsed().as_secs_f64(),"cities":game.player_city_ids(seat).len(),"foreign_tourists":game.foreign_tourists(seat)});
                println!("CONVERSION_RESULT {row}");
                results.push(row);
            }
        }
    }
    if let Ok(path) = std::env::var("CIVVIS_CONVERSION_OUT") {
        std::fs::write(path,serde_json::to_string_pretty(&serde_json::json!({"difficulty":"emperor","speed":"online","map":"pangaea","players":4,"city_states":4,"turn_cap":250,"handicap":"rivals only","genes":TAGS,"rows":results})).unwrap()).unwrap();
    }
}
