use super::*;

fn fixture(on: bool) -> (Game, AdvancedAi, StrategicPlan) {
    let mut g = Game::new_full(2, 24, 16, 366_801, 250, 0, false);
    g.units.clear();
    g.barb_camps.clear();
    g.at_war.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.owner_city = None;
    }
    g.found_city_for(0, (4, 4), None);
    g.found_city_for(1, (18, 10), None);
    g.current = 0;
    g.turn = 40;
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    if on {
        ai.enable_research_parks_at_boost_line();
    }
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
    };
    (g, ai, plan)
}

#[test]
fn off_by_default_and_legacy_and_frozen_rival_do_not_park() {
    let (mut g, off, plan) = fixture(false);
    let cid = g.player_city_ids(0)[0];
    g.players[0].civics.insert(crate::name!("code_of_laws"));
    g.players[0].civic = Some("state_workforce".into());
    let cost = g.civic_cost("state_workforce");
    let credit = g.node_boost_credit(0, crate::name!("state_workforce"), false);
    g.players[0].civic_progress = (cost - credit).max(0.0);
    g.cities.get_mut(&cid).unwrap().queue.push(Item::District {
        district: crate::name!("campus"),
        pos: (5, 4),
    });

    assert!(off
        .parked_research_alternative(&g, 0, &plan, crate::name!("state_workforce"), false)
        .is_none());

    let legacy = AdvancedAi::legacy();
    assert!(legacy
        .parked_research_alternative(&g, 0, &plan, crate::name!("state_workforce"), false)
        .is_none());

    let mut frozen = AdvancedAi::targeting(VictoryTarget::Science);
    frozen.enable_research_parks_at_boost_line();
    frozen.set_rival_rules_frozen();
    assert!(frozen
        .parked_research_alternative(&g, 0, &plan, crate::name!("state_workforce"), false)
        .is_none());
}

#[test]
fn parks_in_progress_civic_at_boost_line_when_specialty_district_is_building() {
    let (mut g, ai, plan) = fixture(true);
    let cid = g.player_city_ids(0)[0];
    g.players[0].civics.extend(
        ["code_of_laws", "craftsmanship", "foreign_trade"]
            .into_iter()
            .map(Name::new),
    );
    g.players[0].civic = Some("state_workforce".into());
    let cost = g.civic_cost("state_workforce");
    let credit = g.node_boost_credit(0, crate::name!("state_workforce"), false);

    // Queue a Campus completing within the wait window so State Workforce's
    // `specialty_districts` inspiration is visibly imminent.
    let campus = Item::District {
        district: crate::name!("campus"),
        pos: (5, 4),
    };
    let campus_cost = g.item_cost_for_city(0, cid, &campus);
    g.cities.get_mut(&cid).unwrap().queue.clear();
    g.cities.get_mut(&cid).unwrap().queue.push(campus);
    g.cities.get_mut(&cid).unwrap().production = (campus_cost - 5.0).max(0.0);

    // Well below the 60% line: keep studying State Workforce.
    g.players[0].civic_progress = 0.0;
    assert!(ai
        .parked_research_alternative(&g, 0, &plan, crate::name!("state_workforce"), false)
        .is_none());

    // At the 60% line: park State Workforce and switch to another civic,
    // banking the progress cleanly.
    g.players[0].civic_progress = (cost - credit).max(0.0);
    let banked_expected = g.players[0].civic_progress;
    ai.advanced_research(&mut g, 0, &plan);
    assert_ne!(
        g.players[0].civic.as_deref(),
        Some("state_workforce"),
        "civic at boost line with imminent Campus should park"
    );
    assert!(
        (g.banked_culture(0, crate::name!("state_workforce")) - banked_expected).abs() < 1e-6,
        "parked civic progress must stay banked"
    );
}

/// Apprenticeship at its boost line, one Mine short of its Eureka, and a
/// Builder on the map that could build it.
fn apprenticeship_one_mine_short() -> (Game, AdvancedAi, StrategicPlan, u32) {
    let (mut g, ai, plan) = fixture(true);
    g.players[0].techs.extend(
        ["pottery", "animal_husbandry", "mining", "wheel"]
            .into_iter()
            .map(Name::new),
    );
    // Apprenticeship's Eureka is 3 Mines (`improvement:mine`). Put 2 Mines on
    // owned tiles and an active Builder on the map so 1 Mine remains.
    let cid = g.player_city_ids(0)[0];
    let owned: Vec<Pos> = g.cities[&cid]
        .owned_tiles
        .iter()
        .copied()
        .filter(|pos| *pos != (4, 4))
        .take(2)
        .collect();
    for pos in owned {
        if let Some(tile) = g.map.tiles.get_mut(&pos) {
            tile.hills = true;
            tile.improvement = Some(crate::name!("mine"));
        }
    }
    let builder = g.spawn_test_unit("builder", 0, (4, 4));
    g.units.get_mut(&builder).unwrap().charges = 3;

    g.players[0].research = Some("apprenticeship".into());
    let cost = g.tech_cost("apprenticeship");
    let credit = g.node_boost_credit(0, crate::name!("apprenticeship"), true);
    g.players[0].research_progress = (cost - credit).max(0.0);

    // Confirm Apprenticeship is available (currency + horseback_riding prereqs).
    g.players[0].techs.insert(crate::name!("currency"));
    g.players[0].techs.insert(crate::name!("horseback_riding"));
    (g, ai, plan, builder)
}

/// Film, Series 5 Game 13: the Builder worked elsewhere, the forecast read
/// "2 turns" again every turn, and Apprenticeship stood one turn from done for
/// over thirty turns. A node waits the turns first forecast and no more.
#[test]
fn a_parked_tech_waits_no_longer_than_first_forecast() {
    let (mut g, ai, plan, _builder) = apprenticeship_one_mine_short();
    let parked = |g: &Game| {
        ai.parked_research_alternative(g, 0, &plan, crate::name!("apprenticeship"), true)
            .is_some()
    };
    let first = g.turn;
    let waited: Vec<u32> = (first..first + 30)
        .filter(|turn| {
            g.turn = *turn;
            parked(&g)
        })
        .collect();
    assert_eq!(
        waited,
        vec![first, first + 1, first + 2],
        "one Mine short with one Builder is forecast at three turns"
    );
}

#[test]
fn parks_in_progress_tech_at_boost_line_when_eureka_builder_is_active() {
    let (mut g, ai, plan, builder) = apprenticeship_one_mine_short();
    let alt = ai.parked_research_alternative(&g, 0, &plan, crate::name!("apprenticeship"), true);
    assert!(
        alt.is_some() && alt != Some(crate::name!("apprenticeship")),
        "tech at 60% line with 1 Mine remaining and active Builder should park, got {alt:?}"
    );

    // Without an active Builder, do not park.
    g.units.remove(&builder);
    assert!(ai
        .parked_research_alternative(&g, 0, &plan, crate::name!("apprenticeship"), true)
        .is_none());
}

#[test]
fn never_parks_protected_endgame_tech_or_political_philosophy() {
    let (mut g, ai, plan) = fixture(true);
    assert!(ai.node_is_protected_from_parking(&g, 0, &plan, crate::name!("rocketry"), true));
    assert!(ai.node_is_protected_from_parking(
        &g,
        0,
        &plan,
        crate::name!("political_philosophy"),
        false
    ));
    assert!(ai.node_is_protected_from_parking(&g, 0, &plan, crate::name!("space_race"), false));
    g.at_war.insert((0, 1));
    assert!(ai.node_is_protected_from_parking(&g, 0, &plan, crate::name!("masonry"), true));
}

#[test]
fn large_no_barbarians_planning_game_auto_arms_boost_parking() {
    let mut g = Game::new_full(6, 74, 46, 366_809, 250, 0, false);
    g.units.clear();
    g.barb_camps.clear();
    g.at_war.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.owner_city = None;
    }
    let cid = g.found_city_for(0, (10, 10), None);
    g.current = 0;
    g.turn = 40;
    g.players[0].civics.extend(
        ["code_of_laws", "craftsmanship", "foreign_trade"]
            .into_iter()
            .map(Name::new),
    );
    g.players[0].civic = Some("state_workforce".into());
    let cost = g.civic_cost("state_workforce");
    let credit = g.node_boost_credit(0, crate::name!("state_workforce"), false);
    g.players[0].civic_progress = (cost - credit).max(0.0);
    let campus = Item::District {
        district: crate::name!("campus"),
        pos: (11, 10),
    };
    let campus_cost = g.item_cost_for_city(0, cid, &campus);
    g.cities.get_mut(&cid).unwrap().queue = vec![campus];
    g.cities.get_mut(&cid).unwrap().production = (campus_cost - 5.0).max(0.0);

    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: g.turn,
    };
    assert!(
        ai.parked_research_alternative(&g, 0, &plan, crate::name!("state_workforce"), false)
            .is_some(),
        "large No-Barbarians planning game should auto-arm boost-line parking"
    );

    g.barb_pid = Some(6);
    assert!(
        ai.parked_research_alternative(&g, 0, &plan, crate::name!("state_workforce"), false)
            .is_none(),
        "games with barbarians remain opt-in only"
    );
}

/// Series 5 Game 17: Nuclear Fusion waited three turns for its Eureka at
/// Electricity, Computers and Telecommunications, none of which the lasers needed.
#[test]
fn a_science_seat_near_its_launches_fills_in_only_on_their_road() {
    let mut g = Game::new(2, 24, 16, 21, 250, 0);
    let late = [
        "lasers",
        "nuclear_fusion",
        "telecommunications",
        "stealth_technology",
        "advanced_ai",
        "offworld_mission",
        "future_tech",
    ];
    g.players[0].techs = g
        .rules
        .techs
        .keys()
        .copied()
        .filter(|tech| !late.contains(&tech.as_str()))
        .collect();
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    let leaves = |g: &Game, tech: &str| ai.leaves_the_launch_road(g, 0, Name::new(tech));
    assert!(!leaves(&g, "telecommunications"), "no launch is near yet");

    g.players[0]
        .science_projects
        .insert("launch_moon_landing".into());
    assert_eq!(
        ai.science_endgame_research_goal(&g, 0),
        Some("offworld_mission")
    );
    // Nobody has seen what Offworld Mission needs: no filler is known to help.
    assert!(leaves(&g, "lasers"));
    assert!(leaves(&g, "telecommunications"));

    g.set_host_research_prerequisites(BTreeMap::from([
        (
            crate::name!("offworld_mission"),
            vec![crate::name!("advanced_ai")],
        ),
        (
            crate::name!("advanced_ai"),
            vec![crate::name!("nuclear_fusion")],
        ),
    ]))
    .unwrap();
    assert!(!leaves(&g, "lasers"), "Nuclear Fusion needs it");
    assert!(leaves(&g, "telecommunications"));
    assert!(leaves(&g, "stealth_technology"));
}
