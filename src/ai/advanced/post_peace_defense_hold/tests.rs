use super::*;

fn post_peace_fixture(cities: usize, rival_swordsmen: usize, own_warriors: usize) -> Game {
    let mut g = Game::new_full(2, 24, 16, 7_991, 250, 0, false);
    for pid in 0..2 {
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|u| g.units[u].kind == "settler")
            .unwrap();
        g.found_city_for(pid, g.units[&settler].pos, None);
        g.remove_unit(settler);
    }
    let home0 = g.cities[&g.player_city_ids(0)[0]].pos;
    let home1 = g.cities[&g.player_city_ids(1)[0]].pos;
    // Place extra cities for seat 0 at spaced land positions.
    if cities > 1 {
        let candidates: Vec<Pos> = g
            .map
            .tiles
            .iter()
            .filter(|(pos, tile)| {
                g.rules.is_passable(tile)
                    && !g.rules.is_water(tile)
                    && g.wdist(**pos, home0) >= 4
                    && g.wdist(**pos, home1) >= 4
            })
            .map(|(pos, _)| *pos)
            .collect();
        let mut placed = vec![home0];
        for pos in candidates {
            if placed.len() >= cities {
                break;
            }
            if placed.iter().all(|p| g.wdist(*p, pos) >= 4) {
                g.found_city_for(0, pos, None);
                placed.push(pos);
            }
        }
    }
    for cid in g.player_city_ids(0) {
        let city = g.cities.get_mut(&cid).unwrap();
        city.pop = 4;
        let center = city.pos;
        if let Some(tile) = g.map.tiles.get_mut(&center) {
            tile.hills = true;
        }
        for n in g.nbrs(center) {
            if let Some(tile) = g.map.tiles.get_mut(&n) {
                if !g.rules.is_water(tile) && g.rules.is_passable(tile) {
                    tile.hills = true;
                }
            }
        }
    }
    g.units.clear();
    for _ in 0..own_warriors {
        g.spawn_test_unit("warrior", 0, home0);
    }
    for _ in 0..rival_swordsmen {
        g.spawn_test_unit("swordsman", 1, home1);
    }
    g.record_contact(0, 1);
    g.players[0].techs.insert(crate::name!("masonry"));
    g.players[0].techs.insert(crate::name!("archery"));
    g.players[0].gold = 60.0;
    g.players[0].gold_per_turn = 8.0;
    g.turn = 50;
    g
}

#[test]
fn post_peace_hold_pauses_fourth_settler_prioritizes_walls_and_garrisons_and_releases() {
    let mut g = post_peace_fixture(3, 6, 1);
    assert_eq!(g.player_city_ids(0).len(), 3);
    // Simulate a war against a stronger rival that just ended in peace.
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    let mut ai = AdvancedAi::new();
    ai.enable_early_settler_floor();
    ai.enable_holdable_land_keeps_settling();
    ai.observe_post_peace_defense_hold(&g, 0);
    assert!(ai.post_peace_stronger_wars.contains(&1));

    // Peace treaty concluded on turn 50 (holds for 10 turns through turn 60).
    g.at_war.remove(&(0, 1));
    g.at_war.remove(&(1, 0));
    g.peace_treaties.insert((0, 1), 60);
    ai.observe_post_peace_defense_hold(&g, 0);
    assert_eq!(ai.post_peace_hold_until, 60);
    assert!(ai.post_peace_defense_hold_threat(&g, 0).is_some());
    assert!(
        ai.post_peace_holds_extra_settlers(&g, 0),
        "3-city seat lagging stronger neighbor holds extra Settlers during 10-turn post-peace window"
    );
    assert_eq!(
        ai.settler_pipeline_width(&g, 0, 6, 3, 0),
        0,
        "settler pipeline closes at 3+ cities during post-peace defense hold"
    );

    // Queue an unstarted Settler in city 0 and check claim_early_settler_floor
    // refuses to start new Settlers while claim_post_peace_defense_hold
    // prioritizes Walls and garrison defenders.
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: g.turn,
    };
    ai.claim_early_settler_floor(&mut g, 0, &plan);
    assert!(
        g.player_city_ids(0)
            .into_iter()
            .all(|cid| !matches!(g.cities[&cid].queue.first(), Some(Item::Unit { unit }) if *unit == "settler")),
        "early_settler_floor does not queue a 4th-city Settler during post-peace defense hold"
    );

    ai.claim_post_peace_defense_hold(&mut g, 0);
    let wall_count = g
        .player_city_ids(0)
        .into_iter()
        .filter(|cid| {
            matches!(
                g.cities[cid].queue.first(),
                Some(Item::Building { building }) if *building == "walls"
            )
        })
        .count();
    let defender_count = g
        .player_city_ids(0)
        .into_iter()
        .filter(|cid| {
            matches!(
                g.cities[cid].queue.first(),
                Some(Item::Unit { unit }) if AdvancedAi::deterrence_land_unit(&g, unit)
            )
        })
        .count();
    assert_eq!(
        wall_count, 2,
        "up to two unwalled cities prioritize Ancient Walls during hold"
    );
    assert_eq!(
        defender_count, 1,
        "remaining city trains a garrison defender while military count lags"
    );

    // Releases cleanly once army catches up to safe parity.
    let home0 = g.cities[&g.player_city_ids(0)[0]].pos;
    let mut safe = g.clone();
    for _ in 0..8 {
        safe.spawn_test_unit("swordsman", 0, home0);
    }
    assert!(
        ai.post_peace_defense_hold_threat(&safe, 0).is_none(),
        "hold releases early once army power catches up to neighbors"
    );
    assert!(!ai.post_peace_holds_extra_settlers(&safe, 0));

    // Releases cleanly after the 10-turn window expires.
    g.turn = 60;
    assert!(
        ai.post_peace_defense_hold_threat(&g, 0).is_none(),
        "hold releases cleanly once 10 turns have elapsed"
    );
    assert!(!ai.post_peace_holds_extra_settlers(&g, 0));
    assert!(ai.settler_pipeline_width(&g, 0, 6, 3, 0) >= 1);
}

#[test]
fn post_peace_hold_stays_inert_for_small_empires_won_wars_and_legacy() {
    // Below 3 cities, extra Settlers are not paused even inside the hold.
    let mut small = post_peace_fixture(2, 6, 1);
    small.peace_treaties.insert((0, 1), 60);
    let ai = AdvancedAi::new();
    assert!(ai.post_peace_defense_hold_threat(&small, 0).is_some());
    assert!(
        !ai.post_peace_holds_extra_settlers(&small, 0),
        "2-city survivor may still build its 3rd Settler"
    );

    // A war we won from strength does not open the hold.
    let mut won = post_peace_fixture(3, 1, 6);
    won.at_war.insert((0, 1));
    won.at_war.insert((1, 0));
    let mut victor = AdvancedAi::new();
    victor.observe_post_peace_defense_hold(&won, 0);
    won.at_war.remove(&(0, 1));
    won.at_war.remove(&(1, 0));
    won.peace_treaties.insert((0, 1), 60);
    victor.observe_post_peace_defense_hold(&won, 0);
    assert_eq!(victor.post_peace_hold_until, 0);
    assert!(victor.post_peace_defense_hold_threat(&won, 0).is_none());

    // Frozen legacy() stays completely untouched.
    let mut g = post_peace_fixture(3, 6, 1);
    g.peace_treaties.insert((0, 1), 60);
    let mut legacy = AdvancedAi::legacy();
    legacy.observe_post_peace_defense_hold(&g, 0);
    assert!(legacy.post_peace_defense_hold_threat(&g, 0).is_none());
    assert!(!legacy.post_peace_holds_extra_settlers(&g, 0));
}

#[test]
fn post_peace_masonry_prioritizes_walls_tech_while_respecting_archery_and_legacy() {
    let mut g = post_peace_fixture(2, 6, 1);
    g.peace_treaties.insert((0, 1), 60);
    g.players[0].techs.remove(&crate::name!("masonry"));
    g.players[0].techs.insert(crate::name!("mining"));
    g.players[0].techs.insert(crate::name!("pottery"));
    g.players[0].techs.insert(crate::name!("animal_husbandry"));
    g.players[0].research = Some("writing".to_string());
    g.players[0].research_progress = 0.0;

    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
    };

    assert_eq!(
        ai.post_peace_masonry_research(&g, 0),
        Some(crate::name!("masonry"))
    );
    assert_eq!(
        ai.post_peace_masonry_research_switch(&g, 0),
        Some(crate::name!("masonry"))
    );
    // Interrupts non-essential peacetime Writing (banking progress) to finish
    // Masonry before the 10-turn peace treaty expires.
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(g.players[0].research.as_deref(), Some("masonry"));

    // When Mining is also unknown, steps through Mining first.
    let mut no_mining = post_peace_fixture(2, 6, 1);
    no_mining.peace_treaties.insert((0, 1), 60);
    no_mining.players[0].techs.remove(&crate::name!("masonry"));
    no_mining.players[0].techs.remove(&crate::name!("mining"));
    no_mining.players[0].techs.insert(crate::name!("pottery"));
    no_mining.players[0].research = Some("writing".to_string());
    no_mining.players[0].research_progress = 0.0;
    assert_eq!(
        ai.post_peace_masonry_research_switch(&no_mining, 0),
        Some(crate::name!("mining"))
    );
    ai.advanced_research(&mut no_mining, 0, &plan);
    assert_eq!(no_mining.players[0].research.as_deref(), Some("mining"));

    // Never interrupts Archery or a tech finishing within two turns.
    let mut archery_case = post_peace_fixture(2, 6, 1);
    archery_case.peace_treaties.insert((0, 1), 60);
    archery_case.players[0]
        .techs
        .remove(&crate::name!("masonry"));
    archery_case.players[0]
        .techs
        .remove(&crate::name!("archery"));
    archery_case.players[0]
        .techs
        .insert(crate::name!("animal_husbandry"));
    archery_case.players[0].techs.insert(crate::name!("mining"));
    archery_case.players[0].research = Some("archery".to_string());
    archery_case.players[0].research_progress = 0.0;
    assert_eq!(
        ai.post_peace_masonry_research_switch(&archery_case, 0),
        None
    );

    let mut almost_done = post_peace_fixture(2, 6, 1);
    almost_done.peace_treaties.insert((0, 1), 60);
    almost_done.players[0]
        .techs
        .remove(&crate::name!("masonry"));
    almost_done.players[0].techs.insert(crate::name!("mining"));
    almost_done.players[0].techs.insert(crate::name!("pottery"));
    almost_done.players[0].research = Some("writing".to_string());
    almost_done.players[0].research_progress = almost_done.tech_cost("writing") - 1.0;
    assert_eq!(ai.post_peace_masonry_research_switch(&almost_done, 0), None);

    // Inert when all cities are walled, while at war with a major, outside the hold, or on legacy().
    let mut second_war = no_mining.clone();
    second_war.at_war.insert((0, 1));
    second_war.at_war.insert((1, 0));
    assert_eq!(ai.post_peace_masonry_research(&second_war, 0), None);
    for cid in g.player_city_ids(0) {
        let city = g.cities.get_mut(&cid).unwrap();
        city.buildings.push(crate::name!("walls"));
        city.wall_hp = 100;
    }
    assert_eq!(ai.post_peace_masonry_research(&g, 0), None);
    let legacy = AdvancedAi::legacy();
    assert_eq!(legacy.post_peace_masonry_research(&no_mining, 0), None);
}

#[test]
fn post_peace_hold_escalates_to_medieval_walls_when_castles_known_army_ready_and_rival_strong() {
    let mut g = post_peace_fixture(2, 6, 1);
    g.peace_treaties.insert((0, 1), 60);
    g.players[0].techs.insert(crate::name!("castles"));
    let cids = g.player_city_ids(0);
    for &cid in &cids {
        let city = g.cities.get_mut(&cid).unwrap();
        city.buildings.push(crate::name!("walls"));
        city.wall_hp = 100;
    }
    // Give high production so Medieval Walls finish well within 12 turns.
    g.observed_city_yield_adjustments = std::sync::Arc::new(
        cids.iter()
            .map(|&cid| {
                (
                    cid,
                    crate::rules::Yields {
                        production: 30.0,
                        ..Default::default()
                    },
                )
            })
            .collect(),
    );
    let ai = AdvancedAi::new();

    // Below garrison_target (2 cities -> target 3, only 1 warrior), Pass 2
    // trains defenders and does NOT starve unit count for Medieval Walls.
    let mut undermanned = g.clone();
    ai.claim_post_peace_defense_hold(&mut undermanned, 0);
    assert!(
        undermanned.player_city_ids(0).into_iter().all(|cid| {
            undermanned.cities[&cid].queue.first()
                != Some(&Item::Building {
                    building: crate::name!("medieval_walls"),
                })
        }),
        "must not starve garrison count by queuing Medieval Walls before standing army readiness is met"
    );

    // Once standing army meets garrison_target (3 units for 2 cities) AND
    // neighbor holds >= 1.5x power, capital/frontier escalate to Medieval Walls.
    let home0 = g.cities[&cids[0]].pos;
    g.spawn_test_unit("warrior", 0, home0);
    g.spawn_test_unit("warrior", 0, home0);
    assert!(g.military_power(1) >= g.military_power(0) * POST_PEACE_MEDIEVAL_WALLS_RATIO);
    let mut ready = g.clone();
    ai.claim_post_peace_defense_hold(&mut ready, 0);
    assert_eq!(
        ready.cities[&cids[0]].queue.first(),
        Some(&Item::Building {
            building: crate::name!("medieval_walls"),
        }),
        "capital escalates from Ancient Walls to Medieval Walls once Castles is known and army is ready"
    );

    // Below 1.5x neighbor power (e.g. 4 swordsmen vs 3 swordsmen = ~1.33x:
    // still in hold < 0.85 safe ratio, but below 1.5x tier-2 escalation bar),
    // do not force Medieval Walls.
    let mut mild = g.clone();
    mild.units.clear();
    let home1 = mild.cities[&mild.player_city_ids(1)[0]].pos;
    for _ in 0..3 {
        mild.spawn_test_unit("swordsman", 0, home0);
    }
    for _ in 0..4 {
        mild.spawn_test_unit("swordsman", 1, home1);
    }
    assert!(ai.post_peace_defense_hold_threat(&mild, 0).is_some());
    assert!(mild.military_power(1) < mild.military_power(0) * POST_PEACE_MEDIEVAL_WALLS_RATIO);
    ai.claim_post_peace_defense_hold(&mut mild, 0);
    assert_ne!(
        mild.cities[&cids[0]].queue.first(),
        Some(&Item::Building {
            building: crate::name!("medieval_walls"),
        })
    );

    // Respects reasonable build-turn cap (> 12 turns skipped when uninvested).
    let mut slow = g.clone();
    slow.observed_city_yield_adjustments = std::sync::Arc::new(
        cids.iter()
            .map(|&cid| {
                (
                    cid,
                    crate::rules::Yields {
                        production: 0.0,
                        ..Default::default()
                    },
                )
            })
            .collect(),
    );
    // Lower city pop/hills to keep production low (> 12 turns for 220-cost Medieval Walls).
    for &cid in &cids {
        let pos = slow.cities[&cid].pos;
        slow.cities.get_mut(&cid).unwrap().pop = 1;
        if let Some(t) = slow.map.tiles.get_mut(&pos) {
            t.hills = false;
        }
        for n in slow.nbrs(pos) {
            if let Some(t) = slow.map.tiles.get_mut(&n) {
                t.hills = false;
            }
        }
    }
    ai.claim_post_peace_defense_hold(&mut slow, 0);
    assert_ne!(
        slow.cities[&cids[0]].queue.first(),
        Some(&Item::Building {
            building: crate::name!("medieval_walls"),
        })
    );

    // Frozen legacy() stays completely untouched.
    let legacy = AdvancedAi::legacy();
    let mut legacy_game = g.clone();
    legacy.claim_post_peace_defense_hold(&mut legacy_game, 0);
    assert_ne!(
        legacy_game.cities[&cids[0]].queue.first(),
        Some(&Item::Building {
            building: crate::name!("medieval_walls"),
        })
    );

    // Economy, victory, military, and late-era guards: never displace a Campus,
    // Art Museum, Archaeologist, or bankruptcy recovery, and stand down once
    // Rifling (gateway to Steel Urban Defenses) is known.
    let mut protected = g.clone();
    let art_museum = Item::Building {
        building: crate::name!("art_museum"),
    };
    protected.cities.get_mut(&cids[0]).unwrap().queue = vec![art_museum.clone()];
    ai.claim_post_peace_defense_hold(&mut protected, 0);
    assert_eq!(
        protected.cities[&cids[0]].queue.first(),
        Some(&art_museum),
        "tier-2 Medieval Walls never displaces a victory building like an Art Museum"
    );

    let mut drained_ai = AdvancedAi::new();
    drained_ai.enable_bankruptcy_exits_the_drain_2();
    let mut bankrupt = g.clone();
    bankrupt.players[0].gold = 0.0;
    bankrupt.players[0].gold_per_turn = -10.0;
    drained_ai.claim_post_peace_defense_hold(&mut bankrupt, 0);
    assert_ne!(
        bankrupt.cities[&cids[0]].queue.first(),
        Some(&Item::Building {
            building: crate::name!("medieval_walls"),
        }),
        "bankrupt seat keeps recovery production ahead of Medieval Walls"
    );

    let mut late_era = g.clone();
    late_era.players[0].techs.insert(crate::name!("rifling"));
    ai.claim_post_peace_defense_hold(&mut late_era, 0);
    assert_ne!(
        late_era.cities[&cids[0]].queue.first(),
        Some(&Item::Building {
            building: crate::name!("medieval_walls"),
        }),
        "once Rifling is known, Steel Urban Defenses supersedes Medieval Walls"
    );
}

#[test]
fn post_peace_defender_holds_against_granary_shrine_and_backlog_builder_with_frozen_parity() {
    let mut g = post_peace_fixture(3, 6, 1);
    g.peace_treaties.insert((0, 1), 60);
    g.players[0].techs.insert(crate::name!("pottery"));
    g.players[0].techs.insert(crate::name!("astrology"));
    let cids = g.player_city_ids(0);
    let cap = cids[0];
    let cap_housing = g.city_housing(&g.cities[&cap]).ceil() as i32;
    g.cities.get_mut(&cap).unwrap().pop = cap_housing.max(4);
    crate::game::install_test_district(&mut g, cap, "holy_site");
    let archer = Item::Unit {
        unit: crate::name!("archer"),
    };
    let granary = Item::Building {
        building: crate::name!("granary"),
    };
    assert!(g.can_produce(0, cap, &archer));
    assert!(g.can_produce(0, cap, &granary));
    g.cities.get_mut(&cap).unwrap().queue = vec![archer.clone()];
    g.board_written();

    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    ai.enable_granary_claims_the_bound_queue();
    ai.enable_prophet_race_earns_its_points();
    ai.enable_builders_cover_the_worked_backlog();
    ai.enable_backlog_builder_takes_the_queue();
    ai.enable_the_worked_backlog_gets_its_builder_first();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Religion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: g.turn,
    };
    assert!(
        ai.post_peace_defender_holds(&g, 0, &archer),
        "fixture: active post-peace hold protects garrison Archer"
    );

    let mut live = g.clone();
    ai.claim_worked_backlog_builder_first(&mut live, 0, &plan);
    ai.claim_bound_granaries(&mut live, 0, &plan);
    ai.reserve_race_shrine(&mut live, 0, &plan);
    assert_eq!(
        live.cities[&cap].queue.first(),
        Some(&archer),
        "peacetime Builder, Granary, and Shrine claims must not evict a post-peace garrison defender"
    );

    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    let mut frozen_g = g;
    frozen.claim_bound_granaries(&mut frozen_g, 0, &plan);
    assert_eq!(
        frozen_g.cities[&cap].queue.first(),
        Some(&granary),
        "frozen rival chair preserves pre-fix Granary displacement"
    );
}

/// Regression for Series 3 Game 5 (`p4` TouristTrap China t46–48): Culture
/// Monuments, Domination Monuments, and Industrial Zone producer claims must
/// spare an active post-peace garrison defender on planning seats while
/// keeping legacy/frozen rivals bit-identical.
#[test]
fn post_peace_defender_holds_against_monuments_and_producer_zone_with_frozen_parity() {
    let mut g = post_peace_fixture(3, 6, 1);
    g.players[0].civ = "Gran Colombia".to_string();
    g.peace_treaties.insert((0, 1), 60);
    g.players[0].techs.insert(crate::name!("apprenticeship"));
    let cids = g.player_city_ids(0);
    let cap = cids[0];
    let monument = Item::Building {
        building: crate::name!("monument"),
    };
    let workshop = Item::Building {
        building: crate::name!("workshop"),
    };
    let archer = Item::Unit {
        unit: crate::name!("archer"),
    };
    for &cid in &cids {
        let city = g.cities.get_mut(&cid).unwrap();
        city.buildings.retain(|b| b != "monument");
        city.production_progress
            .insert(Game::item_progress_key(&monument), 50.0);
        city.queue = vec![archer.clone()];
    }
    crate::game::install_test_district(&mut g, cap, "industrial_zone");
    g.board_written();

    let culture_plan = StrategicPlan {
        strategy: GrandStrategy::Culture,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: g.turn,
    };
    let mut culture_ai = AdvancedAi::targeting(VictoryTarget::Culture);
    culture_ai.enable_culture_seat_monuments();
    assert!(culture_ai.post_peace_defender_holds(&g, 0, &archer));
    assert!(culture_ai
        .culture_monument_item(&g, 0, cap, &culture_plan)
        .is_some());

    let mut live_culture = g.clone();
    culture_ai.claim_culture_monuments(&mut live_culture, 0, &culture_plan);
    assert_eq!(
        live_culture.cities[&cap].queue.first(),
        Some(&archer),
        "culture-seat-monuments must not overwrite post-peace garrison defender"
    );

    let mut frozen_culture = culture_ai;
    frozen_culture.set_rival_rules_frozen();
    let mut frozen_culture_g = g.clone();
    frozen_culture.claim_culture_monuments(&mut frozen_culture_g, 0, &culture_plan);
    assert_eq!(
        frozen_culture_g.cities[&cap].queue.first(),
        Some(&monument),
        "frozen rival preserves pre-fix Culture Monument displacement"
    );

    let mut dom_ai = AdvancedAi::targeting(VictoryTarget::Domination);
    dom_ai.enable_domination_seat_raises_its_culture();
    assert!(
        dom_ai
            .domination_monument_passes(&g, 0, cap, &archer, true)
            .is_none(),
        "domination-seat-raises-its-culture must not pass over post-peace garrison defender"
    );
    let mut frozen_dom = dom_ai;
    frozen_dom.set_rival_rules_frozen();
    assert!(
        frozen_dom
            .domination_monument_passes(&g, 0, cap, &archer, true)
            .is_some(),
        "frozen rival preserves pre-fix Domination Monument pass"
    );

    let sci_plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: g.turn,
    };
    let mut sci_ai = AdvancedAi::targeting(VictoryTarget::Science);
    sci_ai.enable_industrial_zone_claims_the_producer_queue();
    assert!(
        sci_ai
            .producer_zone_claim_item(&g, 0, cap, &sci_plan)
            .is_some(),
        "fixture: capital wants Workshop as producer zone claim"
    );
    let mut live_sci = g.clone();
    sci_ai.claim_producer_zone(&mut live_sci, 0, &sci_plan);
    assert_eq!(
        live_sci.cities[&cap].queue.first(),
        Some(&archer),
        "industrial-zone-claims-the-producer-queue must not overwrite post-peace garrison defender"
    );
    let mut frozen_sci = sci_ai;
    frozen_sci.set_rival_rules_frozen();
    let mut frozen_sci_g = g;
    frozen_sci.claim_producer_zone(&mut frozen_sci_g, 0, &sci_plan);
    assert_eq!(
        frozen_sci_g.cities[&cap].queue.first(),
        Some(&workshop),
        "frozen rival preserves pre-fix Workshop displacement"
    );
}

#[test]
fn post_peace_defender_gold_reserve_blocks_idle_trader_and_keeps_frozen_parity() {
    let mut g = post_peace_fixture(2, 6, 0);
    g.players[0].civics.insert(crate::name!("foreign_trade"));
    g.players[0].gold = 220.0;
    g.players[0].gold_per_turn = 10.0;
    g.board_written();

    let mut ai = AdvancedAi::new();
    ai.enable_gold_buys_the_idle_trader();
    ai.post_peace_hold_until = g.turn + 10;

    let reserve = ai.post_peace_defender_gold_reserve(&g, 0);
    assert!(
        reserve > 0.0,
        "outmatched post-peace hold with zero land soldiers reserves defender Gold"
    );
    assert!(
        ai.watched_capital_defender_reserve(&g, 0) >= reserve,
        "watched_capital_defender_reserve includes post-peace defender Gold reserve"
    );

    let plan = StrategicPlan {
        strategy: GrandStrategy::Culture,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: g.turn,
    };
    let mut live_g = g.clone();
    assert!(
        !ai.idle_trader_purchase(&mut live_g, 0, &plan),
        "idle Trader purchase must not spend the post-peace defender reserve"
    );

    // Once every city has a land garrison soldier, the reserve releases.
    let mut covered = g.clone();
    for cid in covered.player_city_ids(0) {
        let pos = covered.cities[&cid].pos;
        covered.spawn_test_unit("warrior", 0, pos);
    }
    assert_eq!(
        ai.post_peace_defender_gold_reserve(&covered, 0),
        0.0,
        "post-peace defender Gold reserve clears once every city has garrison cover"
    );

    // Frozen rival chair stays bit-identical (zero reserve).
    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    assert_eq!(
        frozen.post_peace_defender_gold_reserve(&g, 0),
        0.0,
        "frozen rival chair preserves pre-fix zero reserve"
    );
}

#[test]
fn large_nobarb_post_peace_releases_settlers_once_every_city_is_walled_and_garrisoned() {
    let mut g = Game::new_full(8, 84, 54, 731_303, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
    }
    let mut our_cities = Vec::new();
    for i in 0..4 {
        our_cities.push(g.found_city_for(0, (6 + i * 5, 10), None));
    }
    g.found_city_for(1, (10, 18), None);
    for pid in 2..8 {
        g.found_city_for(pid, (4 + pid as i32 * 8, 22), None);
    }
    for other in 1..8 {
        g.record_contact(0, other);
    }
    g.turn = 60;
    // Strong neighbor under active post-peace hold.
    for dy in 0..6 {
        g.spawn_test_unit("man_at_arms", 1, (10, 18 + dy));
    }
    for &cid in &our_cities {
        let pos = g.cities[&cid].pos;
        g.spawn_test_unit("archer", 0, pos);
    }
    g.board_written();

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.post_peace_hold_until = g.turn + 10;

    // While cities still lack walls, extra Settlers remain held.
    assert!(
        ai.post_peace_holds_extra_settlers(&g, 0),
        "unwalled cities keep holding extra Settlers during post-peace defense hold"
    );

    // Once every city has Ancient Walls and full land-soldier cover, release Settlers.
    let mut walled = g.clone();
    for &cid in &our_cities {
        let city = walled.cities.get_mut(&cid).unwrap();
        city.buildings.push(crate::name!("walls"));
        city.wall_hp = 100;
    }
    walled.board_written();
    assert!(
        !ai.post_peace_holds_extra_settlers(&walled, 0),
        "fully walled and garrisoned large No-Barbarians empire resumes Settlers"
    );

    // Dropping below 1 land soldier per city re-engages the Settler hold.
    let mut short_garrison = walled.clone();
    if let Some(uid) = short_garrison.player_unit_ids(0).first().copied() {
        short_garrison.remove_unit(uid);
    }
    short_garrison.board_written();
    assert!(
        ai.post_peace_holds_extra_settlers(&short_garrison, 0),
        "missing garrison soldier re-engages post-peace Settler hold"
    );

    // Frozen rival and Barbarian-active boards preserve pre-fix hold.
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    assert!(
        frozen.post_peace_holds_extra_settlers(&walled, 0),
        "frozen rival keeps pre-fix post-peace Settler hold"
    );
    let mut with_barbs = walled.clone();
    with_barbs.barb_pid = Some(8);
    assert!(
        ai.post_peace_holds_extra_settlers(&with_barbs, 0),
        "Barbarian-active board keeps pre-fix post-peace Settler hold"
    );
}
