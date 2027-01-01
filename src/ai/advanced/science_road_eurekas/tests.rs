use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::ai::advanced::StrategicPlan;
use crate::name;

#[test]
fn science_road_earns_its_eurekas_is_a_native_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("science-road-earns-its-eurekas", |ai| {
        ai.science_road_earns_its_eurekas
    });
}

/// A one-city Science seat on an all-grassland map (no coast, no luxury, no
/// resources), `science` and `culture` a turn, `techs` and `civics` known
/// with every prerequisite, nothing in research.
fn road_seat(techs: &[&str], civics: &[&str], science: f64, culture: f64) -> Game {
    let mut g = Game::new_full(2, 40, 24, 61_128_401, 500, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
        tile.improvement = None;
    }
    let cid = g.found_city_for(0, (6, 12), None);
    g.found_city_for(1, (25, 12), None);
    g.spawn_test_unit("warrior", 0, (6, 12));
    std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        cid,
        crate::rules::Yields {
            science,
            culture,
            production: 20.0,
            ..Default::default()
        },
    );
    let mut stack: Vec<Name> = techs.iter().map(|tech| Name::new(tech)).collect();
    while let Some(tech) = stack.pop() {
        if g.players[0].techs.insert(tech) {
            stack.extend(g.rules.techs[tech.as_str()].requires.iter().copied());
        }
    }
    let mut stack: Vec<Name> = civics.iter().map(|civic| Name::new(civic)).collect();
    while let Some(civic) = stack.pop() {
        if g.players[0].civics.insert(civic) {
            stack.extend(g.rules.civics[civic.as_str()].requires.iter().copied());
        }
    }
    g.players[0].research = None;
    g.players[0].civic = None;
    g.at_war.clear();
    g.current = 0;
    g.turn = 95;
    g
}

fn science_ai(on: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.base.journal = crate::reasoning::Journal::recording();
    if on {
        ai.enable_science_road_earns_its_eurekas();
    }
    ai
}

#[test]
fn a_missing_wonder_is_not_an_eta_and_does_not_overflow() {
    let g = road_seat(&["industrialization", "scientific_theory"], &[], 60.0, 15.0);
    let boost = g.rules.techs["flight"]
        .boost
        .as_ref()
        .expect("Flight boost");
    assert_eq!(boost.trigger, "wonder_era");
    assert!(!g.boost_met(0, boost));
    assert_eq!(g.boost_progress(0, boost), (i64::MIN, 5));
    assert_eq!(
        science_ai(true).science_road_eureka_eta(&g, 0, "flight"),
        None
    );
}

#[test]
fn boost_forecast_keeps_real_gaps_and_drops_already_met_triggers() {
    assert_eq!(Game::boost_shortfall(2, 3), Some(1));
    assert_eq!(Game::boost_shortfall(-2, 4), Some(6));
    assert_eq!(Game::boost_shortfall(0, 0), Some(1));
    assert_eq!(Game::boost_shortfall(3, 3), None);
    assert_eq!(Game::boost_shortfall(4, 3), None);
    assert_eq!(Game::boost_shortfall(i64::MIN, 5), None);
}

fn lines(ai: &AdvancedAi) -> Vec<String> {
    ai.base
        .journal
        .since(u64::MAX)
        .thoughts
        .into_iter()
        .filter(|thought| thought.detail.contains("science-road-earns-its-eurekas:"))
        .map(|thought| format!("{} | {}", thought.headline, thought.detail))
        .collect()
}

/// Run civvis-t7-20261123T081624Z at t94: Astronomy and Banking known, The
/// Enlightenment in progress and landing in a few turns, Scientific Theory a
/// turn of Science away. The seat researched Scientific Theory at once (t94,
/// known t95) and The Enlightenment landed at t95: the boost was lost.
fn enlightenment_board(science: f64) -> Game {
    let mut g = road_seat(
        &["astronomy", "banking", "military_engineering"],
        &["humanism", "diplomatic_service"],
        science,
        250.0,
    );
    g.players[0].civic = Some("the_enlightenment".to_string());
    g.players[0].civic_progress = 0.0;
    g
}

fn step(ai: &AdvancedAi, g: &Game, pick: &str) -> Option<Name> {
    let available = g.available_techs(0);
    assert!(
        available.iter().any(|tech| *tech == pick),
        "{pick} is researchable: {available:?}"
    );
    ai.science_road_tech_step(
        g,
        0,
        &available,
        Some(Name::new(pick)),
        Some(SCIENCE_ROAD_GOAL),
        GrandStrategy::Science,
    )
}

#[test]
fn scientific_theory_waits_for_the_enlightenment_in_progress() {
    let g = enlightenment_board(2_000.0);
    let ai = science_ai(true);
    assert!(ai.science_road_active(&g, 0));
    let (eta, trigger) = ai
        .science_road_eureka_eta(&g, 0, "scientific_theory")
        .expect("The Enlightenment is in progress");
    assert_eq!(trigger, "civic the enlightenment");
    assert!(eta >= 2.0, "eta {eta}");
    assert_eq!(
        AdvancedAi::science_road_finish_turns(&g, 0, "scientific_theory"),
        1.0
    );
    let choice = step(&ai, &g, "scientific_theory").expect("a pick");
    assert_ne!(choice, "scientific_theory");
    assert!(
        ai.science_road_tech(&g, choice.as_str()),
        "{choice} is a road step"
    );
    let said = lines(&ai);
    assert_eq!(said.len(), 1, "{said:#?}");
    assert!(said[0].contains("civic the enlightenment"), "{said:#?}");
    // Off, the beeline's pick stands.
    assert_eq!(
        step(&science_ai(false), &g, "scientific_theory").as_deref(),
        Some("scientific_theory")
    );
    // `chemistry-before-the-rocket`'s goal is a road technology: the same wait
    // (the pre-cut live list played it; 081624Z t93 walked toward Chemistry).
    let available = g.available_techs(0);
    let toward_chemistry = ai
        .science_road_tech_step(
            &g,
            0,
            &available,
            Some(name!("scientific_theory")),
            Some("chemistry"),
            GrandStrategy::Science,
        )
        .expect("a pick");
    assert_ne!(toward_chemistry, "scientific_theory");
    assert!(ai.tech_leads_to(&g, toward_chemistry.as_str(), "chemistry"));
}

#[test]
fn a_eureka_landing_mid_research_does_not_wait() {
    // Slow Science: Scientific Theory runs past The Enlightenment's landing,
    // and the host credits the boost mid-research.
    let g = enlightenment_board(30.0);
    let ai = science_ai(true);
    assert!(AdvancedAi::science_road_finish_turns(&g, 0, "scientific_theory") > 20.0);
    assert!(ai.science_road_waits(&g, 0, "scientific_theory").is_none());
    assert_eq!(
        step(&ai, &g, "scientific_theory").as_deref(),
        Some("scientific_theory")
    );
    assert!(lines(&ai).is_empty());
}

#[test]
fn an_open_enlightenment_counts_once_part_two_will_take_it() {
    // The civic slot empty and The Enlightenment open: part 2 takes it next,
    // so Scientific Theory waits for it.
    let mut g = enlightenment_board(2_000.0);
    g.players[0].civic = None;
    let ai = science_ai(true);
    assert!(ai.science_road_waits(&g, 0, "scientific_theory").is_some());
    let civics = g.available_civics(0);
    assert!(civics.contains(&name!("the_enlightenment")));
    assert!(civics.contains(&name!("mercantilism")));
    assert_eq!(
        ai.science_road_civic_first(
            &g,
            0,
            &civics,
            Some(name!("mercantilism")),
            Some("space_race")
        ),
        Some(name!("the_enlightenment"))
    );
    assert!(lines(&ai)
        .iter()
        .any(|line| line.contains("the enlightenment is the Eureka of scientific theory")));
    assert_eq!(
        science_ai(false).science_road_civic_first(
            &g,
            0,
            &civics,
            Some(name!("mercantilism")),
            Some("space_race")
        ),
        Some(name!("mercantilism")),
        "off"
    );
    // Scientific Theory known: nothing to take The Enlightenment for.
    g.players[0].techs.insert(name!("scientific_theory"));
    assert_eq!(
        ai.science_road_civic_first(
            &g,
            0,
            &civics,
            Some(name!("mercantilism")),
            Some("space_race")
        ),
        Some(name!("mercantilism"))
    );
}

#[test]
fn a_civic_whose_own_inspiration_is_pending_is_not_taken_first() {
    // Stirrups open, Feudalism open: Feudalism's own six Farms are still ours
    // to earn, so part 2 leaves the civic beeline alone and part 1 does not
    // count on it.
    let g = road_seat(
        &["horseback_riding", "apprenticeship"],
        &["defensive_tactics", "recorded_history"],
        2_000.0,
        250.0,
    );
    let ai = science_ai(true);
    assert!(g.available_techs(0).contains(&name!("stirrups")));
    let civics = g.available_civics(0);
    assert!(civics.contains(&name!("feudalism")));
    assert!(AdvancedAi::civic_inspiration_pending(&g, 0, "feudalism"));
    assert_eq!(
        ai.science_road_civic_first(
            &g,
            0,
            &civics,
            Some(name!("civil_service")),
            Some("space_race")
        ),
        Some(name!("civil_service"))
    );
    assert!(ai.science_road_eureka_eta(&g, 0, "stirrups").is_none());
}

#[test]
fn the_last_unit_at_a_queue_head_holds_its_technology() {
    // Metal Casting counts two Crossbowmen: one stands, the second heads the
    // capital's queue.
    let mut g = road_seat(&["gunpowder", "machinery"], &[], 2_000.0, 50.0);
    let cid = g.player_city_ids(0)[0];
    let pos = g.cities[&cid].pos;
    g.spawn_test_unit("crossbowman", 0, pos);
    let ai = science_ai(true);
    assert!(
        ai.science_road_eureka_eta(&g, 0, "metal_casting").is_none(),
        "nothing queued"
    );
    g.cities.get_mut(&cid).unwrap().queue = vec![Item::Unit {
        unit: name!("crossbowman"),
    }];
    let (eta, trigger) = ai
        .science_road_eureka_eta(&g, 0, "metal_casting")
        .expect("the second Crossbowman heads the queue");
    assert_eq!(trigger, "units of crossbowman");
    assert!(eta >= 1.0);
    assert!(ai.science_road_waits(&g, 0, "metal_casting").is_some());
    let choice = step(&ai, &g, "metal_casting").expect("a pick");
    assert_ne!(choice, "metal_casting");
}

#[test]
fn the_scope_is_an_active_science_seat_before_rocketry() {
    let mut g = enlightenment_board(2_000.0);
    let mut ai = science_ai(true);
    assert!(ai.science_road_active(&g, 0));
    for target in [
        Some(VictoryTarget::Culture),
        Some(VictoryTarget::Domination),
        None,
    ] {
        ai.victory_target = target;
        assert!(!ai.science_road_active(&g, 0), "{target:?}");
        assert_eq!(
            step(&ai, &g, "scientific_theory").as_deref(),
            Some("scientific_theory"),
            "{target:?}"
        );
    }
    ai.victory_target = Some(VictoryTarget::Science);
    // A goal off the road is left alone.
    let available = g.available_techs(0);
    assert_eq!(
        ai.science_road_tech_step(
            &g,
            0,
            &available,
            Some(name!("scientific_theory")),
            Some("celestial_navigation"),
            GrandStrategy::Science,
        ),
        Some(name!("scientific_theory"))
    );
    // Rocketry known: the launch lane's research.
    g.players[0].techs.insert(name!("rocketry"));
    assert!(!ai.science_road_active(&g, 0));
    // The boost in hand: nothing to wait for.
    g.players[0].techs.remove(&name!("rocketry"));
    g.players[0]
        .boosted_techs
        .insert(name!("scientific_theory"));
    assert!(ai
        .science_road_eureka_eta(&g, 0, "scientific_theory")
        .is_none());
}

/// The whole research turn: the hook sits on the live seat's path.
#[test]
fn the_research_turn_takes_another_road_step_while_the_enlightenment_lands() {
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: 95,
    };
    let run = |on: bool| {
        let mut g = enlightenment_board(2_000.0);
        let ai = science_ai(on);
        ai.advanced_research(&mut g, 0, &plan);
        (g.players[0].research.clone(), lines(&ai))
    };
    let (off, off_lines) = run(false);
    let (on, on_lines) = run(true);
    assert!(off_lines.is_empty(), "{off_lines:#?}");
    assert!(on.is_some(), "on, the seat researches something");
    if off.as_deref() == Some("scientific_theory") {
        assert_ne!(on.as_deref(), Some("scientific_theory"));
        assert_eq!(on_lines.len(), 1, "{on_lines:#?}");
    } else {
        // The beeline took another step anyway: nothing to wait for.
        assert_eq!(on, off);
    }
}

#[test]
fn large_no_barbarians_auto_arms_science_road_eurekas_with_parity() {
    let make_board = |barb: bool| {
        let mut options = crate::game::GameOptions::new(8, 76, 48, 61_128_499, 250, 0);
        options.barbarians = barb;
        let mut g = Game::new_with(options);
        for uid in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(uid);
        }
        let cid = g.found_city_for(0, (10, 12), None);
        std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
            cid,
            crate::rules::Yields {
                science: 2_000.0,
                culture: 250.0,
                production: 20.0,
                ..Default::default()
            },
        );
        let mut stack: Vec<Name> = ["astronomy", "banking", "military_engineering"]
            .into_iter()
            .map(Name::new)
            .collect();
        while let Some(tech) = stack.pop() {
            if g.players[0].techs.insert(tech) {
                stack.extend(g.rules.techs[tech.as_str()].requires.iter().copied());
            }
        }
        let mut cstack: Vec<Name> = ["humanism", "diplomatic_service"]
            .into_iter()
            .map(Name::new)
            .collect();
        while let Some(civic) = cstack.pop() {
            if g.players[0].civics.insert(civic) {
                cstack.extend(g.rules.civics[civic.as_str()].requires.iter().copied());
            }
        }
        g.players[0].civic = Some("the_enlightenment".to_string());
        g.players[0].research = None;
        g.current = 0;
        g.turn = 95;
        g
    };

    let g = make_board(false);
    let sci = science_ai(false);
    assert!(!sci.science_road_earns_its_eurekas);
    assert!(sci.science_road_active(&g, 0));
    assert_ne!(
        step(&sci, &g, "scientific_theory").as_deref(),
        Some("scientific_theory"),
        "large No-Barbarians Science seat auto-arms Eureka waiting without opt-in flag"
    );

    // Adaptive Science seat also activates once on the Science plan.
    let mut adaptive = AdvancedAi::new();
    adaptive.plan = Some(StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 10,
        assessed_turn: 95,
    });
    assert!(adaptive.science_road_active(&g, 0));

    // Parity: Barbarian-active boards and frozen rivals remain opt-in only.
    let with_barbs = make_board(true);
    assert!(!sci.science_road_active(&with_barbs, 0));
    let mut frozen = sci.clone();
    frozen.set_rival_rules_frozen();
    assert!(!frozen.science_road_active(&g, 0));
}

#[test]
fn babylon_enuma_anu_enlil_auto_arms_extended_eureka_horizon_with_rival_parity() {
    let mut g = enlightenment_board(600.0);
    g.players[0].civ = "Babylon".to_string();
    // Slow Culture so The Enlightenment lands at 30 standard turns (>24 normal
    // horizon, <=40 Babylon horizon).
    let cid = g.player_city_ids(0)[0];
    std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        cid,
        crate::rules::Yields {
            science: 600.0,
            culture: 24.0,
            production: 20.0,
            ..Default::default()
        },
    );

    // Even on a Domination or Culture lane without the opt-in flag, Babylon
    // avoids hard-researching technologies whose Eurekas are queued.
    let dom = AdvancedAi::targeting(VictoryTarget::Domination);
    assert!(!dom.science_road_earns_its_eurekas);
    assert!(dom.science_road_active(&g, 0));
    let (eta, _) = dom
        .science_road_eureka_eta(&g, 0, "scientific_theory")
        .expect("Babylon sees Eureka inside 40-turn horizon");
    assert!(eta > SCIENCE_ROAD_HORIZON as f64 && eta <= BABYLON_EUREKA_HORIZON as f64);
    assert!(dom.science_road_waits(&g, 0, "scientific_theory").is_some());
    assert_ne!(
        step(&dom, &g, "scientific_theory").as_deref(),
        Some("scientific_theory")
    );

    // Religion lane stays untouched, and frozen rivals preserve baseline parity.
    let rel = AdvancedAi::targeting(VictoryTarget::Religion);
    assert!(!rel.science_road_active(&g, 0));
    let mut frozen = dom.clone();
    frozen.set_rival_rules_frozen();
    assert!(!frozen.science_road_active(&g, 0));
}
