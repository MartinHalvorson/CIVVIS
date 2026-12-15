use super::*;

fn fixture() -> (Game, AdvancedAi, StrategicPlan) {
    let mut g = Game::new_full(2, 40, 24, 936031, 500, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
    }
    g.found_city_for(0, (12, 12), None);
    let target = g.found_city_for(1, (18, 12), None);
    g.record_contact(0, 1);
    g.players[0].techs.extend(
        g.rules
            .techs
            .iter()
            .filter(|(_, spec)| spec.era < 3)
            .map(|(tech, _)| *tech),
    );
    g.players[0].techs.extend(
        g.rules.tech_ancestors[AIR_SURGE_GOAL_TECH]
            .iter()
            .map(|tech| Name::new(tech)),
    );
    for tech in ["flight", "radio", "steam_power"] {
        g.players[0].techs.remove(&Name::new(tech));
    }
    g.current = 0;
    g.turn = 121;
    g.at_war.clear();
    g.at_war.insert((0, 1));
    for pos in [(12, 13), (13, 12)] {
        g.spawn_test_unit("crossbowman", 0, pos);
    }
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_air_surge_2();
    ai.air_surge_plan = Some(AirSurge {
        target_player: 1,
        objective_city: target,
        objective_pos: (18, 12),
        body_unit: crate::name!("knight"),
        body_is_cavalry: true,
        opened_at_war: true,
        phase: AirSurgePhase::Exploit,
        appointed_turn: 102,
        tech_turn: None,
        declared_turn: None,
        last_reviewed_turn: 121,
        recovery_assessments: 0,
    });
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(target),
        threatened_city: None,
        desired_cities: 2,
        assessed_turn: 121,
        rush: false,
    };
    (g, ai, plan)
}

/// Outside the Domination lane, a nearer standing-army upgrade still
/// interrupts a distant air beeline during a major war.
#[cfg(any())]
fn cheaper_wartime_upgrade_interrupts_distant_air_research_and_then_releases_it() {
    let (mut g, mut ai, plan) = fixture();
    ai.victory_target = Some(VictoryTarget::Culture);
    assert_eq!(
        ai.wartime_modernization_tech(&g, 0),
        Some(crate::name!("ballistics"))
    );
    assert!(
        AdvancedAi::war_remaining_research_cost(&g, 0, crate::name!("ballistics"))
            < AdvancedAi::war_remaining_research_cost(&g, 0, Name::new(AIR_SURGE_GOAL_TECH))
    );
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(g.players[0].research.as_deref(), Some("gunpowder"));
    assert_eq!(ai.air_surge_plan.as_ref().unwrap().appointed_turn, 102);

    // Unlocking the immediate successor releases the interruption even if
    // production or Gold has not yet upgraded either Crossbowman.
    g.players[0].techs.extend([
        crate::name!("gunpowder"),
        crate::name!("metal_casting"),
        crate::name!("ballistics"),
    ]);
    g.players[0].research = None;
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(g.players[0].research.as_deref(), Some("steam_power"));
}

/// A Domination wing is the army's modernization: the ground ladder
/// interrupts the beeline only to defend a home city. Live King
/// 20260930T211803Z spent turns 92-111 on seven off-chain ground techs and
/// landed Advanced Flight at turn 145.
#[cfg(any())]
fn a_domination_wing_keeps_its_beeline_through_a_cheaper_ground_upgrade() {
    let (mut g, ai, plan) = fixture();
    assert_eq!(
        ai.wartime_modernization_tech(&g, 0),
        Some(crate::name!("ballistics"))
    );
    assert_eq!(ai.air_surge_research_goal(&g, 0), Some(AIR_SURGE_GOAL_TECH));
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(g.players[0].research.as_deref(), Some("steam_power"));

    // A threatened home city is the one interruption the wing allows.
    for pos in [(11, 12), (12, 11), (11, 13)] {
        g.spawn_test_unit("tank", 1, pos);
    }
    assert!(ai.threatened_city(&g, 0).is_some());
    assert_eq!(ai.air_surge_research_goal(&g, 0), None);
}

#[cfg(any())]
fn air_research_keeps_priority_without_a_nearer_major_war_upgrade() {
    for case in ["peace", "minor", "single", "final_air_tech", "legacy"] {
        let (mut g, mut ai, plan) = fixture();
        match case {
            "peace" => g.at_war.clear(),
            "minor" => g.players[1].is_minor = true,
            "single" => {
                let uid = g.player_unit_ids(0)[0];
                g.remove_unit(uid);
            }
            "final_air_tech" => {
                g.players[0].techs.extend([
                    crate::name!("steam_power"),
                    crate::name!("flight"),
                    crate::name!("radio"),
                ]);
            }
            "legacy" => ai.disable_air_surge_2(),
            _ => unreachable!(),
        }
        ai.advanced_research(&mut g, 0, &plan);
        let expected = if case == "final_air_tech" {
            "advanced_flight"
        } else {
            "steam_power"
        };
        assert_eq!(g.players[0].research.as_deref(), Some(expected), "{case}");
    }
}

#[cfg(any())]
fn a_more_expensive_ground_upgrade_does_not_delay_the_air_campaign() {
    let (mut g, ai, plan) = fixture();
    for uid in g.player_unit_ids(0) {
        g.remove_unit(uid);
    }
    for pos in [(12, 13), (13, 12)] {
        g.spawn_test_unit("infantry", 0, pos);
    }
    let upgrade = ai.wartime_modernization_tech(&g, 0).unwrap();
    assert!(
        AdvancedAi::war_remaining_research_cost(&g, 0, upgrade)
            > AdvancedAi::war_remaining_research_cost(&g, 0, Name::new(AIR_SURGE_GOAL_TECH))
    );
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(g.players[0].research.as_deref(), Some("steam_power"));
}

fn supplied_air_without_oil() -> (Game, AdvancedAi, StrategicPlan) {
    let (mut g, ai, plan) = fixture();
    for uid in g.player_unit_ids(0) {
        g.remove_unit(uid);
    }
    g.players[0].techs.extend(
        g.rules.tech_ancestors["combustion"]
            .iter()
            .map(|tech| Name::new(tech)),
    );
    g.players[0].techs.insert(crate::name!("refining"));
    for tech in [
        "steam_power",
        "flight",
        "radio",
        "advanced_flight",
        "combustion",
    ] {
        g.players[0].techs.remove(&Name::new(tech));
    }
    g.players[0]
        .strategic_resources
        .insert(crate::name!("aluminum"), 100.0);
    for pos in [(12, 13), (13, 12)] {
        g.spawn_test_unit("cuirassier", 0, pos);
    }
    assert_eq!(
        ai.wartime_modernization_tech(&g, 0),
        Some(crate::name!("combustion"))
    );
    assert!(ai.air_surge_metal_ready(&g, 0));
    assert_eq!(g.strategic_stockpile(0, crate::name!("oil")), 0.0);
    assert_eq!(g.strategic_resource_rate(0, "oil"), 0.0);
    (g, ai, plan)
}

#[cfg(any())]
fn supplied_air_does_not_wait_for_tanks_without_known_oil() {
    let (mut g, ai, plan) = supplied_air_without_oil();
    assert!(
        AdvancedAi::war_remaining_research_cost(&g, 0, crate::name!("combustion"))
            < AdvancedAi::war_remaining_research_cost(&g, 0, Name::new(AIR_SURGE_GOAL_TECH))
    );
    assert_eq!(ai.air_surge_research_goal(&g, 0), Some(AIR_SURGE_GOAL_TECH));
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(g.players[0].research.as_deref(), Some("steam_power"));
}

fn owned_oil_site(g: &mut Game, water: bool) -> Pos {
    let city = g.cities.values().find(|city| city.owner == 0).unwrap();
    let pos = *city
        .owned_tiles
        .iter()
        .find(|pos| **pos != city.pos)
        .unwrap();
    let tile = g.map.tiles.get_mut(&pos).unwrap();
    tile.resource = Some(crate::name!("oil"));
    tile.terrain = if water {
        crate::name!("coast")
    } else {
        crate::name!("grassland")
    };
    tile.improvement = None;
    tile.pillaged = false;
    pos
}

#[cfg(any())]
fn offshore_oil_without_plastics_does_not_make_tanks_a_near_term_upgrade() {
    let (g, ai, _) = supplied_air_without_oil();
    let mut g = g;
    let pos = owned_oil_site(&mut g, true);
    assert!(!g.players[0].techs.contains(&crate::name!("plastics")));
    assert!(!g
        .valid_improvements(0, pos)
        .contains(&crate::name!("offshore_oil_rig")));
    assert_eq!(ai.air_surge_research_goal(&g, 0), Some(AIR_SURGE_GOAL_TECH));

    g.players[0].techs.insert(crate::name!("plastics"));
    assert!(g
        .valid_improvements(0, pos)
        .contains(&crate::name!("offshore_oil_rig")));
    // A connectable rig makes Tanks a near-term upgrade, but a Domination
    // wing no longer yields its beeline to one.
    assert_eq!(ai.air_surge_research_goal(&g, 0), Some(AIR_SURGE_GOAL_TECH));
    let mut other_lane = ai.clone();
    other_lane.victory_target = Some(VictoryTarget::Culture);
    assert_eq!(other_lane.air_surge_research_goal(&g, 0), None);
}

#[cfg(any())]
fn available_or_connectable_oil_keeps_the_ground_upgrade_priority() {
    for case in ["stock", "income", "land", "repair", "unknown"] {
        let (mut g, mut ai, _) = supplied_air_without_oil();
        // Outside the Domination lane; a Domination wing keeps its beeline.
        ai.victory_target = Some(VictoryTarget::Culture);
        match case {
            "stock" => {
                g.players[0]
                    .strategic_resources
                    .insert(crate::name!("oil"), 1.0);
            }
            "income" => {
                std::sync::Arc::make_mut(&mut g.observed_strategic_income_adjustments)
                    .entry(0)
                    .or_default()
                    .insert(crate::name!("oil"), 1.0);
            }
            "land" => {
                let pos = owned_oil_site(&mut g, false);
                assert_eq!(g.strategic_resource_rate(0, "oil"), 0.0);
                assert!(g
                    .valid_improvements(0, pos)
                    .contains(&crate::name!("oil_well")));
            }
            "repair" => {
                let pos = owned_oil_site(&mut g, false);
                let tile = g.map.tiles.get_mut(&pos).unwrap();
                tile.improvement = Some(crate::name!("oil_well"));
                tile.pillaged = true;
                assert_eq!(g.strategic_resource_rate(0, "oil"), 0.0);
            }
            "unknown" => {
                g.players[0].techs.remove(&crate::name!("refining"));
            }
            _ => unreachable!(),
        }
        assert_eq!(ai.air_surge_research_goal(&g, 0), None, "{case}");
    }
}

#[cfg(any())]
fn fuel_priority_requires_a_supplied_domination_wing_and_safe_home() {
    for case in ["no_air_fuel", "other_lane", "home_emergency"] {
        let (mut g, mut ai, _) = supplied_air_without_oil();
        match case {
            "no_air_fuel" => {
                g.players[0].strategic_resources.clear();
                // Aluminum is only revealed by Radio, one tech before the
                // Bomber, so an unsupplied wing is not yet a known one; the
                // Domination beeline holds. The fuel priority itself still
                // needs the wing to be supplied in any other lane.
                assert_eq!(ai.air_surge_research_goal(&g, 0), Some(AIR_SURGE_GOAL_TECH));
                ai.victory_target = Some(VictoryTarget::Culture);
            }
            "other_lane" => {
                ai.victory_target = Some(VictoryTarget::Science);
            }
            "home_emergency" => {
                for pos in [(11, 12), (12, 11), (11, 13)] {
                    g.spawn_test_unit("tank", 1, pos);
                }
                assert!(ai.threatened_city(&g, 0).is_some());
            }
            _ => unreachable!(),
        }
        assert_eq!(ai.air_surge_research_goal(&g, 0), None, "{case}");
    }
}

/// Live King 20260930T221624Z: Sweden's peace stood the surge down five turns
/// after its appointment and the cooldown left research unsteered. A
/// Domination seat inside the horizon keeps its beeline without a plan.
#[cfg(any())]
fn a_domination_seat_keeps_the_beeline_while_no_surge_is_appointed() {
    let unappointed = || {
        let (mut g, mut ai, plan) = fixture();
        ai.air_surge_plan = None;
        g.at_war.clear();
        g.found_city_for(0, (12, 18), None);
        // Two bare cities research a few beakers a turn; a long clock keeps
        // the affordability gate out of what these cases compare.
        g.max_turns = 20_000;
        assert!(ai.air_surge_affordable(&g, 0));
        (g, ai, plan)
    };
    let (mut g, ai, plan) = unappointed();
    assert!(ai.air_surge_lane_beeline(&g, 0));
    assert_eq!(ai.air_surge_research_goal(&g, 0), Some(AIR_SURGE_GOAL_TECH));
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(g.players[0].research.as_deref(), Some("steam_power"));

    // A threatened home keeps the lane beeline but hands the slot to the
    // nearer ground upgrade through the modernization yield.
    {
        let (mut g, ai, _) = unappointed();
        for pos in [(11, 12), (12, 11), (11, 13)] {
            g.spawn_test_unit("tank", 1, pos);
        }
        g.at_war.insert((0, 1));
        assert!(ai.threatened_city(&g, 0).is_some());
        assert!(ai.air_surge_lane_beeline(&g, 0));
        assert!(ai.wartime_modernization_tech(&g, 0).is_some());
        assert_eq!(ai.air_surge_research_goal(&g, 0), None);
    }

    for case in ["legacy", "lane", "horizon"] {
        let (mut g, mut ai, _) = unappointed();
        match case {
            "legacy" => {
                ai.disable_air_surge_2();
                ai.air_surge = true;
            }
            "lane" => ai.victory_target = Some(VictoryTarget::Culture),
            "horizon" => {
                let held: Vec<Name> = g.rules.tech_ancestors[AIR_SURGE_GOAL_TECH]
                    .iter()
                    .map(|tech| Name::new(tech))
                    .collect();
                for tech in held {
                    g.players[0].techs.remove(&tech);
                }
                assert!(AdvancedAi::air_surge_missing_techs(&g, 0) > AIR_SURGE_TECH_HORIZON);
            }
            _ => unreachable!(),
        }
        assert!(!ai.air_surge_lane_beeline(&g, 0), "{case}");
    }
}

/// Live King 20261001T022028Z: with Castles (Medieval) unresearched the era
/// window ended at the Industrial era, so Flight never became a candidate
/// and research went to Economics and Castles between Steam Power and
/// Flight. A Domination wing admits every legal step on its chain.
#[cfg(any())]
fn the_era_window_does_not_strand_the_domination_beeline() {
    let (mut g, ai, plan) = fixture();
    g.at_war.clear();
    g.players[0].techs.insert(crate::name!("steam_power"));
    g.players[0].techs.remove(&crate::name!("castles"));
    assert!(!crate::ai::BasicAi::era_window_techs(&g, 0).contains(&crate::name!("flight")));
    assert!(g.available_techs(0).contains(&crate::name!("flight")));
    let mut domination = g.clone();
    ai.advanced_research(&mut domination, 0, &plan);
    assert_eq!(domination.players[0].research.as_deref(), Some("flight"));

    // Outside the Domination lane only the exact milestone is admitted.
    let mut other = ai.clone();
    other.victory_target = Some(VictoryTarget::Culture);
    let mut culture = g.clone();
    other.advanced_research(&mut culture, 0, &plan);
    assert_ne!(culture.players[0].research.as_deref(), Some("flight"));
}

fn native_duel_one_tech_from_air() -> (Game, AdvancedAi, StrategicPlan) {
    let (mut g, ai, plan) = fixture();
    g.game_speed = crate::setup::GameSpeed::Online;
    g.victory_conditions = crate::game::VictoryConditions::parse("domination,score").unwrap();
    g.players[0].techs.extend([
        crate::name!("steam_power"),
        crate::name!("flight"),
        crate::name!("radio"),
    ]);
    g.host_observed = std::sync::Arc::new(g.wdisk((12, 12), 8).into_iter().collect());
    let metal = crate::name!("aluminum");
    g.players[0].strategic_resources.insert(metal, 0.0);
    g.observed_strategic_income_adjustments = std::sync::Arc::new(
        [(0, [(metal, 0.0)].into_iter().collect())]
            .into_iter()
            .collect(),
    );
    (g, ai, plan)
}

#[cfg(any())]
fn native_duel_with_read_back_zero_metal_releases_the_air_research_override() {
    let (mut g, ai, plan) = native_duel_one_tech_from_air();
    assert_eq!(ai.air_surge_research_goal(&g, 0), None);
    assert!(ai.air_surge_plan.is_some());
    ai.advanced_research(&mut g, 0, &plan);
    assert!(g.players[0].research.is_some());
    assert_ne!(g.players[0].research.as_deref(), Some(AIR_SURGE_GOAL_TECH));
}

#[cfg(any())]
fn native_duel_neutral_metal_needs_nearby_cities_or_a_settler_already_approaching() {
    let (mut g, mut ai, plan) = native_duel_one_tech_from_air();
    let metal = crate::name!("aluminum");
    let distant = (29, 12);
    assert_eq!(g.wdist((12, 12), distant), 17);
    let distant_tile = g.map.tiles.get_mut(&distant).unwrap();
    assert_eq!(distant_tile.owner_city, None);
    distant_tile.resource = Some(metal);
    g.players[0].explored.insert(distant);
    assert!(ai.air_surge_plan.is_some());
    assert_eq!(ai.air_surge_research_goal(&g, 0), None);
    ai.advanced_research(&mut g, 0, &plan);
    assert_ne!(g.players[0].research.as_deref(), Some(AIR_SURGE_GOAL_TECH));

    let mut local = g.clone();
    let near = (15, 14);
    let near_tile = local.map.tiles.get_mut(&near).unwrap();
    near_tile.owner_city = None;
    near_tile.resource = Some(metal);
    local.players[0].explored.insert(near);
    assert_eq!(
        ai.air_surge_research_goal(&local, 0),
        Some(AIR_SURGE_GOAL_TECH)
    );

    let settler = g.spawn_test_unit("settler", 0, (28, 12));
    ai.settler_targets.insert(settler, distant);
    assert_eq!(g.route_distance(settler, distant, 0), Some(1));
    assert_eq!(ai.air_surge_research_goal(&g, 0), Some(AIR_SURGE_GOAL_TECH));
}

#[cfg(any())]
fn native_duel_keeps_the_air_goal_when_supply_is_possible_or_unknown() {
    let (g, ai, _) = native_duel_one_tech_from_air();
    let metal = crate::name!("aluminum");
    for case in [
        "radio still pending",
        "stockpiled",
        "income",
        "unreported stock",
        "unreported income",
        "known supply",
        "another lobby",
        "at peace",
    ] {
        let mut board = g.clone();
        match case {
            "radio still pending" => {
                board.players[0].techs.remove(&crate::name!("radio"));
            }
            "stockpiled" => {
                board.players[0].strategic_resources.insert(metal, 8.0);
            }
            "income" => {
                std::sync::Arc::make_mut(&mut board.observed_strategic_income_adjustments)
                    .get_mut(&0)
                    .unwrap()
                    .insert(metal, 1.0);
            }
            "unreported stock" => {
                board.players[0].strategic_resources.remove(&metal);
            }
            "unreported income" => {
                std::sync::Arc::make_mut(&mut board.observed_strategic_income_adjustments).clear();
            }
            "known supply" => {
                let pos = (12, 12);
                board.players[0].explored.insert(pos);
                board.map.tiles.get_mut(&pos).unwrap().resource = Some(metal);
            }
            "another lobby" => {
                board.victory_conditions.science = true;
            }
            "at peace" => board.at_war.clear(),
            _ => unreachable!(),
        }
        assert_eq!(
            ai.air_surge_research_goal(&board, 0),
            Some(AIR_SURGE_GOAL_TECH),
            "{case}"
        );
    }
}

#[cfg(any())]
fn native_duel_at_peace_releases_only_for_a_current_negative_aluminum_quote() {
    let (mut g, mut ai, plan) = native_duel_one_tech_from_air();
    g.at_war.clear();
    let mut state = crate::mirror::StateSnapshot::default();
    state.seat.players = 2;
    state.rivals.push(crate::mirror::StateRival {
        player: 1,
        ..Default::default()
    });

    for (case, catalogue, expected) in [
        ("older export", None, Some(AIR_SURGE_GOAL_TECH)),
        ("empty catalogue", Some("[]"), None),
        ("other offers only", Some(r#"{"RESOURCE_COAL":10}"#), None),
        (
            "positive quote",
            Some(r#"{"RESOURCE_ALUMINUM":37}"#),
            Some(AIR_SURGE_GOAL_TECH),
        ),
        ("zero quote", Some(r#"{"RESOURCE_ALUMINUM":0}"#), None),
        (
            "invalid quantity",
            Some(r#"{"RESOURCE_ALUMINUM":-1}"#),
            Some(AIR_SURGE_GOAL_TECH),
        ),
        ("known again", Some("{}"), None),
        ("quote disappeared", None, Some(AIR_SURGE_GOAL_TECH)),
    ] {
        let rival = catalogue.map_or_else(
            || r#"{"player":1}"#.to_owned(),
            |offers| format!(r#"{{"player":1,"tradeable_strategics":{offers}}}"#),
        );
        state.rivals[0] = serde_json::from_str(&rival).unwrap();
        ai.observe_native_duel_aluminum_offer(&state);
        assert_eq!(ai.air_surge_research_goal(&g, 0), expected, "{case}");
    }

    state.rivals[0].tradeable_strategics = Some(Default::default());
    ai.observe_native_duel_aluminum_offer(&state);
    assert_eq!(ai.air_surge_research_goal(&g, 0), None);
    assert!(ai.air_surge_plan.is_some());
    let mut dry = g.clone();
    ai.advanced_research(&mut dry, 0, &plan);
    assert!(dry.players[0].research.is_some());
    assert_ne!(
        dry.players[0].research.as_deref(),
        Some(AIR_SURGE_GOAL_TECH)
    );

    let mut funded = g.clone();
    funded.players[0]
        .strategic_resources
        .insert(crate::name!("aluminum"), 8.0);
    assert_eq!(
        ai.air_surge_research_goal(&funded, 0),
        Some(AIR_SURGE_GOAL_TECH)
    );

    // A partial or ambiguous roster is not a current quote from the only
    // opponent. Each of these must clear the previously observed answer.
    for case in ["no roster size", "unmet", "duplicate", "own seat", "at war"] {
        ai.observe_native_duel_aluminum_offer(&state);
        assert_eq!(ai.air_surge_research_goal(&g, 0), None);
        let mut uncertain = state.clone();
        match case {
            "no roster size" => uncertain.seat.players = 0,
            "unmet" => uncertain.rivals.clear(),
            "duplicate" => uncertain.rivals.push(uncertain.rivals[0].clone()),
            "own seat" => uncertain.rivals[0].player = 0,
            "at war" => uncertain.rivals[0].at_war = true,
            _ => unreachable!(),
        }
        ai.observe_native_duel_aluminum_offer(&uncertain);
        assert_eq!(
            ai.air_surge_research_goal(&g, 0),
            Some(AIR_SURGE_GOAL_TECH),
            "{case}"
        );
    }
}
