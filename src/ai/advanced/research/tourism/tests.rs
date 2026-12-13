use super::*;
use std::sync::Arc;

// Known technologies and era from Greece at 135/0. Other objects are a
// synthetic position so no other priority owns the initial research choice.
fn greece() -> (Game, AdvancedAi, StrategicPlan) {
    let mut g = Game::new_full(2, 20, 14, 7610, 250, 0, false);
    g.turn = 135;
    g.world_era = 6;
    g.victory_conditions.religious = false;
    g.victory_conditions.diplomatic = false;
    for uid in g.player_unit_ids(0) {
        g.remove_unit(uid);
    }
    g.players[0].techs = g
        .rules
        .techs
        .iter()
        .filter(|(k, v)| v.era <= 2 && !matches!(k.as_str(), "castles" | "military_engineering"))
        .map(|(k, _)| *k)
        .chain(
            [
                "astronomy",
                "banking",
                "cartography",
                "industrialization",
                "mass_production",
                "printing",
                "scientific_theory",
                "square_rigging",
                "steam_power",
            ]
            .into_iter()
            .map(Name::new),
        )
        .collect();
    g.players[0].research = None;
    let plan = StrategicPlan {
        strategy: GrandStrategy::Culture,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: g.turn,
        rush: false,
    };
    (g, AdvancedAi::targeting(VictoryTarget::Culture), plan)
}

#[test]
fn ordinary_culture_research_stays_in_the_window() {
    let (mut g, ai, plan) = greece();
    for tech in ["flight", "radio", "electricity", "computers"] {
        let window = BasicAi::era_window_techs(&g, 0);
        assert!(!window.is_empty());
        assert!(!window.contains(&Name::new(tech)));
        assert!(g.available_techs(0).contains(&Name::new(tech)));
        ai.advanced_research(&mut g, 0, &plan);
        let picked = g.players[0].research.as_deref().unwrap();
        assert!(
            window.contains(&Name::new(picked)),
            "{tech} led to {picked}"
        );
        g.players[0].techs.insert(Name::new(tech));
        g.players[0].research = None;
    }
}

fn add_musician(g: &mut Game) {
    g.players[0].live_great_person_activation_needs.push(
        crate::game::LiveGreatPersonActivationNeed {
            kind: "musician".into(),
            required_district: Some("theater_square".into()),
            ..Default::default()
        },
    );
}

#[test]
fn a_waiting_musician_reaches_radio_then_releases_the_slot() {
    let (mut g, ai, plan) = greece();
    add_musician(&mut g);
    for tech in ["flight", "radio"] {
        assert_eq!(
            BasicAi::live_great_person_tech_goal(&g, 0).as_deref(),
            Some("radio")
        );
        ai.advanced_research(&mut g, 0, &plan);
        assert_eq!(g.players[0].research.as_deref(), Some(tech));
        g.players[0].techs.insert(Name::new(tech));
        g.players[0].research = None;
    }
    assert!(BasicAi::live_great_person_tech_goal(&g, 0).is_none());
    ai.advanced_research(&mut g, 0, &plan);
    let picked = g.players[0].research.as_deref().unwrap();
    assert!(BasicAi::era_window_techs(&g, 0).contains(&Name::new(picked)));
}

#[test]
fn an_in_window_step_keeps_its_place_unless_the_host_refuses_it() {
    let (mut g, ai, plan) = greece();
    add_musician(&mut g);
    let steam = crate::name!("steam_power");
    let flight = crate::name!("flight");
    g.players[0].techs.remove(&steam);
    let mut choices = BasicAi::era_window_techs(&g, 0);
    assert!(choices.contains(&steam));
    let initial = choices.clone();
    ai.admit_musician_steps(&g, 0, &mut choices);
    assert_eq!(choices, initial);
    g.host_research_eligibility = Arc::new(BTreeMap::from([(
        0,
        BTreeMap::from([(steam, false), (flight, true)]),
    )]));
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(g.players[0].research.as_deref(), Some("flight"));
    g.players[0].research = None;
    Arc::make_mut(&mut g.host_research_eligibility)
        .get_mut(&0)
        .unwrap()
        .insert(flight, false);
    ai.advanced_research(&mut g, 0, &plan);
    let other = g.players[0].research.as_deref().unwrap();
    assert_ne!(other, "steam_power");
    assert!(initial.contains(&Name::new(other)));
}

#[test]
fn assigned_culture_and_the_two_closed_victories_are_required() {
    let (mut g, mut ai, _) = greece();
    let initial = BasicAi::era_window_techs(&g, 0);
    let unchanged = |g: &Game, ai: &AdvancedAi| {
        let mut choices = initial.clone();
        ai.admit_musician_steps(g, 0, &mut choices);
        assert_eq!(choices, initial);
    };
    g.victory_conditions.diplomatic = true;
    unchanged(&g, &ai);
    g.victory_conditions.diplomatic = false;
    g.victory_conditions.religious = true;
    unchanged(&g, &ai);
    g.victory_conditions.religious = false;
    g.victory_conditions.culture = false;
    unchanged(&g, &ai);
    g.victory_conditions.culture = true;
    ai.lane_lost = true;
    unchanged(&g, &ai);
    unchanged(&g, &AdvancedAi::targeting(VictoryTarget::Science));
}

#[test]
fn current_research_and_the_wartime_upgrade_stay_ahead_of_tourism() {
    let (mut g, ai, plan) = greece();
    add_musician(&mut g);
    g.players[0].research = Some("castles".to_string());
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(g.players[0].research.as_deref(), Some("castles"));
    g.players[0].research = None;
    let pos = g.units[&g.player_unit_ids(1)[0]].pos;
    for _ in 0..2 {
        g.spawn_test_unit("crossbowman", 0, pos);
    }
    g.at_war.insert((0, 1));
    let goal = ai.wartime_modernization_tech(&g, 0).unwrap();
    ai.advanced_research(&mut g, 0, &plan);
    let step = g.players[0].research.as_deref().unwrap();
    assert_ne!(step, "flight");
    assert!(ai.tech_leads_to(&g, step, &goal));
}
