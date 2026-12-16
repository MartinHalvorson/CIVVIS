use super::*;

mod park_purchases;

const TAGS: [&str; 10] = [
    "victory-deadline-budget",
    "culture-tourism-payback",
    "siege-positive-damage-budget",
    "culture-faith-reservation",
    "capital-campaign-router",
    "great-work-completion-value",
    "upgrade-window-campaign",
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
        rush: false,
    }
}

fn theater(g: &mut Game, cid: u32) {
    let pos = g.nbrs(g.cities[&cid].pos)[0];
    g.cities
        .get_mut(&cid)
        .unwrap()
        .districts
        .insert(crate::name!("theater_square"), pos);
    g.map.tiles.get_mut(&pos).unwrap().district = Some(crate::name!("theater_square"));
    g.map.tiles.get_mut(&pos).unwrap().owner_city = Some(cid);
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

#[test]
fn all_ten_genes_are_independent_reversible_opt_ins() {
    let mut ai = AdvancedAi::legacy();
    for tag in TAGS {
        let gene = super::super::genes::GENES
            .iter()
            .find(|gene| gene.tag == tag)
            .expect(tag);
        assert!(matches!(gene.kind, super::super::genes::Kind::OptIn));
        (gene.enable)(&mut ai);
        (gene.disable)(&mut ai);
    }
    assert!(
        !ai.victory_deadline_budget
            && !ai.culture_tourism_payback
            && !ai.siege_positive_damage_budget
            && !ai.culture_faith_reservation
            && !ai.capital_campaign_router
            && !ai.great_work_completion_value
            && !ai.upgrade_window_campaign
            && !ai.tourism_land_reservation
            && !ai.reinforce_before_stall
            && !ai.capture_hold_chain
    );
}

#[test]
fn deadline_requires_sustained_closing_in_the_same_lane() {
    let samples = VecDeque::from([
        (20, GrandStrategy::Culture, 50.0),
        (30, GrandStrategy::Culture, 70.0),
    ]);
    assert_eq!(closing_eta(&samples), Some(15.5));
    assert_eq!(
        closing_eta(&VecDeque::from([
            (20, GrandStrategy::Culture, 70.0),
            (30, GrandStrategy::Culture, 60.0)
        ])),
        None
    );
    assert_eq!(
        closing_eta(&VecDeque::from([
            (20, GrandStrategy::Science, 50.0),
            (30, GrandStrategy::Culture, 70.0)
        ])),
        None
    );
    assert_eq!(
        closing_eta(&VecDeque::from([
            (29, GrandStrategy::Culture, 50.0),
            (30, GrandStrategy::Culture, 70.0)
        ])),
        None
    );
}

#[test]
fn deadline_cuts_late_settlers_but_preserves_emergency_defense() {
    let (g, mut ai, home, enemy) = board(VictoryTarget::Domination);
    let mut p = plan(&g, enemy, GrandStrategy::Conquest);
    let settler = Item::Unit {
        unit: crate::name!("settler"),
    };
    ai.conversion.horizon = Some(12.0);
    assert_eq!(
        ai.conversion_production_adjustment(
            &g,
            0,
            home,
            &settler,
            &p,
            ProductionQuote {
                turns: 10.0,
                raw: 1000.0
            }
        ),
        0.0
    );
    ai.enable_victory_deadline_budget();
    assert!(
        ai.conversion_production_adjustment(
            &g,
            0,
            home,
            &settler,
            &p,
            ProductionQuote {
                turns: 10.0,
                raw: 1000.0
            }
        ) < 0.0
    );
    p.threatened_city = Some(home);
    assert_eq!(
        ai.conversion_production_adjustment(
            &g,
            0,
            home,
            &Item::Unit {
                unit: crate::name!("archer")
            },
            &p,
            ProductionQuote {
                turns: 20.0,
                raw: 1000.0
            }
        ),
        0.0
    );
}

#[test]
fn tourism_payback_values_housing_that_activates_owned_works() {
    let (mut g, mut ai, home, enemy) = board(VictoryTarget::Culture);
    theater(&mut g, home);
    g.players[0].counters.insert("great_work:writing".into(), 4);
    let item = Item::Building {
        building: crate::name!("amphitheater"),
    };
    let p = plan(&g, enemy, GrandStrategy::Culture);
    let before = g.tourism_per_turn_model(0);
    ai.enable_culture_tourism_payback();
    let early = ai.conversion_production_adjustment(
        &g,
        0,
        home,
        &item,
        &p,
        ProductionQuote {
            turns: 5.0,
            raw: 1000.0,
        },
    );
    assert!(early > 0.0, "housing preview must activate owned writings");
    assert_eq!(
        g.tourism_per_turn_model(0),
        before,
        "preview must not mutate real game"
    );
    ai.enable_victory_deadline_budget();
    ai.conversion.horizon = Some(5.0);
    assert!(
        ai.conversion_production_adjustment(
            &g,
            0,
            home,
            &item,
            &p,
            ProductionQuote {
                turns: 10.0,
                raw: 1000.0
            }
        ) < early
    );
}

#[test]
fn completion_gene_prices_a_filled_building_above_an_empty_one() {
    let (mut g, mut ai, home, enemy) = board(VictoryTarget::Culture);
    theater(&mut g, home);
    let item = Item::Building {
        building: crate::name!("amphitheater"),
    };
    let p = plan(&g, enemy, GrandStrategy::Culture);
    ai.enable_great_work_completion_value();
    assert_eq!(
        ai.conversion_production_adjustment(
            &g,
            0,
            home,
            &item,
            &p,
            ProductionQuote {
                turns: 5.0,
                raw: 1000.0
            }
        ),
        0.0
    );
    g.players[0].counters.insert("great_work:writing".into(), 4);
    assert!(
        ai.conversion_production_adjustment(
            &g,
            0,
            home,
            &item,
            &p,
            ProductionQuote {
                turns: 5.0,
                raw: 1000.0
            }
        ) > 0.0
    );
}

#[test]
fn live_housing_preview_sees_a_blocked_creator_without_mutating_the_snapshot() {
    let (mut g, _, home, _) = board(VictoryTarget::Culture);
    theater(&mut g, home);
    g.observed_great_work_housing = Some(Arc::new(BTreeMap::new()));
    g.players[0].live_great_person_activation_needs.push(
        crate::game::LiveGreatPersonActivationNeed {
            kind: "writer".into(),
            required_great_work: Some("writing".into()),
            ..Default::default()
        },
    );
    let (gain, completes) =
        AdvancedAi::building_tourism_gain(&g, 0, home, crate::name!("amphitheater"));
    assert!(gain > 0.3 && completes);
    assert!(g.observed_great_work_housing.as_ref().unwrap().is_empty());
    assert!(!g.players[0].counters.contains_key("great_work:writing"));
    assert!(!g.cities[&home]
        .buildings
        .contains(&crate::name!("amphitheater")));
}

#[test]
fn first_band_uses_a_known_reachable_venue_and_a_real_purchase_city() {
    let (mut g, mut ai, home, enemy) = board(VictoryTarget::Culture);
    let venue = g.nbrs(g.cities[&enemy].pos)[0];
    g.map.tiles.get_mut(&venue).unwrap().owner_city = Some(enemy);
    g.map.tiles.get_mut(&venue).unwrap().wonder = Some(crate::name!("pyramids"));
    g.cities
        .get_mut(&enemy)
        .unwrap()
        .wonders
        .insert(crate::name!("pyramids"), venue);
    g.players[0].civics.insert(crate::name!("cold_war"));
    g.players[0].faith = 10_000.0;
    ai.enable_culture_faith_reservation();
    assert_eq!(
        ai.tourism_opportunity(&g, 0),
        None,
        "hidden venues cannot justify buying a band"
    );
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    let (kind, _, city) = ai
        .tourism_opportunity(&g, 0)
        .expect("a reachable first tour");
    assert_eq!(kind, "rock_band");
    assert_eq!(city, home);
    assert!(ai.conversion_culture_purchase(&mut g, 0));
    assert!(g
        .units
        .values()
        .any(|u| u.owner == 0 && u.kind == "rock_band" && u.pos == g.cities[&home].pos));
}

#[test]
fn work_deal_preview_values_a_real_transfer_without_executing_it() {
    let (mut g, mut ai, home, enemy) = board(VictoryTarget::Culture);
    for cid in [home, enemy] {
        theater(&mut g, cid);
        g.cities
            .get_mut(&cid)
            .unwrap()
            .buildings
            .push(crate::name!("amphitheater"));
    }
    g.players[0].gold = 1_000.0;
    g.players[1].gold = 1_000.0;
    g.grant_great_work(1, "writing", 1, "test-writer");
    g.grant_great_work(1, "writing", 1, "second-writer");
    let deal = g
        .quick_deals(0)
        .into_iter()
        .find(|d| d.category == "great_work" && d.direction == "buy")
        .expect("legal work quote");
    assert_eq!(ai.completion_deal_bonus(&g, 0, &deal), 0.0);
    ai.enable_great_work_completion_value();
    assert!(ai.completion_deal_bonus(&g, 0, &deal) > 0.0);
    assert_eq!(g.players[0].gold, 1_000.0);
    assert_eq!(g.players[1].counters["great_work:writing"], 2);
}

#[test]
fn faith_reservation_requires_a_reachable_opportunity_and_releases_for_purchase() {
    let (mut g, mut ai, home, _) = board(VictoryTarget::Culture);
    ai.enable_culture_faith_reservation();
    assert_eq!(ai.conversion_faith_reserve(&g, 0, 700.0), 0.0);
    let site = park(&mut g, home);
    g.players[0].civic = Some("conservation".into());
    assert!(ai.conversion_faith_reserve(&g, 0, 100.0) > 100.0);
    assert!(!g.players[0].civics.contains(&crate::name!("conservation")));
    g.players[0].civics.insert(crate::name!("conservation"));
    assert!(g.national_park_sites(0).contains(&site));
    g.players[0].faith = 10_000.0;
    assert!(ai.conversion_culture_purchase(&mut g, 0));
    assert_eq!(
        g.units
            .values()
            .filter(|u| u.owner == 0 && u.kind == "naturalist")
            .count(),
        1
    );
    assert_eq!(
        ai.conversion_faith_reserve(&g, 0, 700.0),
        0.0,
        "do not reserve a second naturalist behind the first"
    );
}

#[test]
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

#[test]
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

fn unwalled_swarm_with_a_resting_member() -> (Game, AdvancedAi, u32, [u32; 2]) {
    let (mut game, mut ai, _, enemy) = board(VictoryTarget::Domination);
    game.at_war.insert((0, 1));
    let city = game.cities[&enemy].pos;
    game.cities.get_mut(&enemy).unwrap().wall_hp = 0;
    std::sync::Arc::make_mut(&mut game.observed_city_max_wall_hp).insert(enemy, 0);
    std::sync::Arc::make_mut(&mut game.observed_city_strength).insert(enemy, 45.0);
    std::sync::Arc::make_mut(&mut game.observed_city_ranged_strength).insert(enemy, 40.0);
    let active = game.spawn_test_unit("man_at_arms", 0, (city.0 - 2, city.1));
    let resting = game.spawn_test_unit("man_at_arms", 0, (city.0 - 3, city.1));
    game.units.get_mut(&resting).unwrap().hp = super::super::battle_planner::ROTATE_HP - 1;
    ai.enable_siege_positive_damage_budget();
    ai.enable_siege_budget_counts_what_fires();
    ai.enable_unwalled_city_takes_the_swarm();
    ai.enable_unwalled_city_spares_the_train();
    let (sealed, ring) = super::super::siege_train::ring_state(&game, enemy);
    assert!(sealed < ring);
    assert!(ai.siege_member_fit(&game, active));
    assert!(!ai.siege_member_fit(&game, resting));
    (game, ai, enemy, [active, resting])
}

fn swarm_melee_exchange_endurance(game: &Game, city: u32, force: &[u32]) -> f64 {
    force
        .iter()
        .map(|uid| {
            let unit = &game.units[uid];
            let reply = expected_damage(game.city_strength(city), game.unit_strength(unit, true));
            f64::from((unit.hp - 20).max(0)) / reply.max(1.0)
        })
        .sum()
}

#[test]
fn a_resting_swarm_finisher_pays_its_melee_reply_in_the_entry_budget() {
    let (game, ai, city, force) = unwalled_swarm_with_a_resting_member();
    let (_, endurance) = ai
        .conversion_siege_entry_budget(&game, 0, city, &force, 5)
        .unwrap();
    let expected = swarm_melee_exchange_endurance(&game, city, &force);
    assert!(
        (endurance - expected).abs() < 1e-9,
        "{endurance} against {expected}"
    );
}

#[test]
fn a_resting_swarm_member_cannot_supply_a_free_entry_window() {
    let (game, ai, city, force) = unwalled_swarm_with_a_resting_member();
    let (turns, endurance) = ai
        .conversion_siege_entry_budget(&game, 0, city, &force, 5)
        .unwrap();
    assert!(turns.is_finite());
    assert!(
        turns > endurance * 0.8,
        "{turns} turns against {endurance} endurance"
    );
    assert!(!ai.conversion_siege_ready(&game, 0, city, &force));
}

#[test]
fn a_recovering_swarm_finisher_pays_its_reply_even_at_full_health() {
    let (mut game, mut ai, city, force) = unwalled_swarm_with_a_resting_member();
    game.units.get_mut(&force[1]).unwrap().hp = 100;
    ai.battle_planner_recovering.insert(force[1]);
    assert!(!ai.siege_member_fit(&game, force[1]));
    let (_, endurance) = ai
        .conversion_siege_entry_budget(&game, 0, city, &force, 5)
        .unwrap();
    let expected = swarm_melee_exchange_endurance(&game, city, &force);
    assert!(
        (endurance - expected).abs() < 1e-9,
        "{endurance} against {expected}"
    );
    assert!(!ai.conversion_siege_ready(&game, 0, city, &force));
}

#[test]
fn a_swarm_member_that_cannot_survive_the_reply_does_not_lend_free_endurance() {
    let (mut game, ai, city, force) = unwalled_swarm_with_a_resting_member();
    game.units.get_mut(&force[1]).unwrap().hp = super::super::battle_planner::ROTATE_HP;
    std::sync::Arc::make_mut(&mut game.observed_city_strength).insert(city, 90.0);
    assert!(ai.siege_member_fit(&game, force[1]));
    let reply = expected_damage(
        game.city_strength(city),
        game.unit_strength(&game.units[&force[1]], true),
    );
    assert!(
        f64::from(game.units[&force[1]].hp) - reply
            < f64::from(super::super::siege_train::ASSAULT_SURVIVOR_HP)
    );
    let (_, endurance) = ai
        .conversion_siege_entry_budget(&game, 0, city, &force, 5)
        .unwrap();
    let expected = swarm_melee_exchange_endurance(&game, city, &force);
    assert!(
        (endurance - expected).abs() < 1e-9,
        "{endurance} against {expected}"
    );
}

#[test]
fn a_fit_unwalled_swarm_still_has_a_ready_entry() {
    let (mut game, ai, city, force) = unwalled_swarm_with_a_resting_member();
    game.units.get_mut(&force[1]).unwrap().hp = 100;
    let position = game.cities[&city].pos;
    let third = game.spawn_test_unit("man_at_arms", 0, (position.0, position.1 + 2));
    let force = [force[0], force[1], third];
    let (_, endurance) = ai
        .conversion_siege_entry_budget(&game, 0, city, &force, 5)
        .unwrap();
    let expected = swarm_melee_exchange_endurance(&game, city, &force);
    assert!((endurance - expected).abs() < 1e-9);
    assert!(ai.conversion_siege_ready(&game, 0, city, &force));
}

#[test]
fn a_swarm_off_entry_keeps_the_existing_unwalled_budget() {
    let (game, mut ai, city, force) = unwalled_swarm_with_a_resting_member();
    ai.disable_unwalled_city_takes_the_swarm();
    let (_, endurance) = ai
        .conversion_siege_entry_budget(&game, 0, city, &force, 5)
        .unwrap();
    let expected: f64 = force
        .iter()
        .map(|uid| f64::from((game.units[uid].hp - 20).max(0)))
        .sum();
    assert!((endurance - expected).abs() < 1e-9);
}

#[test]
fn production_and_spares_off_swarm_reads_keep_the_existing_reply_cost() {
    let (game, mut ai, city, force) = unwalled_swarm_with_a_resting_member();
    let expected: f64 = force
        .iter()
        .map(|uid| {
            let unit = &game.units[uid];
            let strike = expected_damage(
                game.city_ranged_strength(city),
                game.unit_strength(unit, false),
            );
            let reply = if ai.siege_member_fit(&game, *uid) {
                expected_damage(game.city_strength(city), game.unit_strength(unit, true))
            } else {
                0.0
            };
            f64::from((unit.hp - 20).max(0)) / (strike + reply).max(1.0)
        })
        .sum();
    let production = ai.conversion_siege_budget(&game, 0, city, &force).unwrap();
    assert!((production.1 - expected).abs() < 1e-9);
    ai.disable_unwalled_city_spares_the_train();
    let entry = ai
        .conversion_siege_entry_budget(&game, 0, city, &force, 5)
        .unwrap();
    assert_eq!(entry, production);
}

#[test]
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

#[test]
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

#[test]
fn reinforcement_orders_the_missing_breach_role_and_stops_at_the_deadline() {
    let (mut g, mut ai, home, enemy) = board(VictoryTarget::Domination);
    g.at_war.insert((0, 1));
    g.cities.get_mut(&enemy).unwrap().wall_hp = 100;
    g.cities
        .get_mut(&enemy)
        .unwrap()
        .buildings
        .push(crate::name!("walls"));
    let pos = g.nbrs(g.cities[&enemy].pos)[0];
    g.spawn_test_unit("warrior", 0, pos);
    ai.enable_reinforce_before_stall();
    let p = plan(&g, enemy, GrandStrategy::Conquest);
    let siege = Item::Unit {
        unit: crate::name!("catapult"),
    };
    assert!(
        ai.conversion_production_adjustment(
            &g,
            0,
            home,
            &siege,
            &p,
            ProductionQuote {
                turns: 5.0,
                raw: 1000.0
            }
        ) > 0.0
    );
    ai.enable_victory_deadline_budget();
    ai.conversion.horizon = Some(2.0);
    assert!(
        ai.conversion_production_adjustment(
            &g,
            0,
            home,
            &siege,
            &p,
            ProductionQuote {
                turns: 5.0,
                raw: 1000.0
            }
        ) <= 0.0
    );
}

#[test]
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

#[test]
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

#[test]
fn upgrade_window_reserves_a_package_and_never_declares_before_it_is_ready() {
    let (mut g, mut ai, home, _) = board(VictoryTarget::Domination);
    let pos = g.cities[&home].pos;
    g.spawn_test_unit("warrior", 0, pos);
    g.spawn_test_unit("warrior", 0, g.nbrs(pos)[0]);
    let next = g.player_unit_replacement(0, g.rules.units["warrior"].upgrade_to.unwrap());
    let goal = g.rules.units[next].tech.unwrap();
    g.players[0].techs.extend(g.rules.techs.keys().copied());
    g.players[0].techs.remove(&goal);
    g.players[0].research = Some(goal.as_str().into());
    g.players[0].research_progress = g.tech_cost(goal.as_str()) - 1.0;
    ai.enable_upgrade_window_campaign();
    ai.plan_upgrade_window(&g, 0);
    assert_eq!(ai.conversion.upgrade_goal, Some(goal));
    assert_eq!(ai.conversion.upgrade_units.len(), 2);
    assert!(ai.conversion.upgrade_reserve > 0.0);
    assert!(!ai.conversion_upgrade_launch_ready(&g, 0));
    g.turn += 100;
    ai.plan_upgrade_window(&g, 0);
    assert_eq!(
        ai.conversion.upgrade_reserve, 0.0,
        "resource shortage must not bank forever"
    );
    assert!(ai.conversion_upgrade_launch_ready(&g, 0));
}

#[test]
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

#[test]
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

#[test]
fn all_genes_respect_recovery_and_other_victory_targets() {
    let (g, mut ai, home, enemy) = board(VictoryTarget::Science);
    for tag in TAGS {
        let gene = super::super::genes::GENES
            .iter()
            .find(|gene| gene.tag == tag)
            .unwrap();
        (gene.enable)(&mut ai);
    }
    ai.observe_victory_conversion(&g, 0);
    let p = plan(&g, enemy, GrandStrategy::Science);
    assert_eq!(
        ai.conversion_production_adjustment(
            &g,
            0,
            home,
            &Item::Building {
                building: crate::name!("library")
            },
            &p,
            ProductionQuote {
                turns: 5.0,
                raw: 1000.0
            }
        ),
        0.0
    );
    assert!(ai.conversion.parks.is_empty());
    assert!(ai.conversion.upgrade_units.is_empty());
    assert_eq!(ai.conversion_faith_reserve(&g, 0, 700.0), 700.0);
}

/// Manual, paired native Emperor measurement. Full games are intentionally
/// outside the unit-test gate; run this explicitly as documented in the
/// experiment note. Each arm changes only the measured seat's ten switches.
#[test]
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
                        } else if !game.players[pid].is_minor && !game.players[pid].is_barbarian {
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

#[test]
fn tour_probes_include_the_close_stage_even_when_its_city_was_founded_fourth() {
    let (mut g, mut ai, _, enemy) = board(VictoryTarget::Culture);
    g.found_city_for(0, (3, 10), None);
    g.found_city_for(0, (8, 12), None);
    let front = g.found_city_for(0, (12, 8), None);
    let venue = (15, 8);
    let tile = g.map.tiles.get_mut(&venue).unwrap();
    tile.owner_city = Some(enemy);
    tile.wonder = Some(crate::name!("pyramids"));
    g.cities
        .get_mut(&enemy)
        .unwrap()
        .wonders
        .insert(crate::name!("pyramids"), venue);
    g.players[0].civics.insert(crate::name!("cold_war"));
    g.players[0].faith = 10_000.0;
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    ai.enable_culture_faith_reservation();
    assert_ne!(ai.tourism_opportunity(&g, 0).unwrap().2, front);
    ai.enable_band_buys_near_the_stage();
    assert_eq!(ai.tourism_opportunity(&g, 0).unwrap().2, front);
    assert!(ai.conversion_culture_purchase(&mut g, 0));
    assert!(g
        .units
        .values()
        .any(|u| u.owner == 0 && u.kind == "rock_band" && u.pos == g.cities[&front].pos));
}
