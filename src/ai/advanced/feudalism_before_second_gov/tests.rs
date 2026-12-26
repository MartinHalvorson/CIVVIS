use super::*;

fn board_after_political_philosophy() -> Game {
    let mut g = Game::new_full(2, 32, 20, 415_200, 250, 0, false);
    g.current = 0;
    g.turn = 45;
    let known = [
        "code_of_laws",
        "foreign_trade",
        "craftsmanship",
        "early_empire",
        "state_workforce",
        "political_philosophy",
    ];
    g.players[0].civics = known.iter().map(|c| Name::new(c)).collect();
    g.players[0].government = Some("classical_republic".into());
    g.players[0].civic = None;
    g
}

fn plan_for(strategy: GrandStrategy) -> StrategicPlan {
    StrategicPlan {
        strategy,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: 45,
    }
}

#[test]
fn off_by_default_and_legacy_and_frozen_rival_stay_unchanged() {
    let g = board_after_political_philosophy();
    let off = AdvancedAi::targeting(VictoryTarget::Science);
    assert_eq!(off.feudalism_before_second_government_goal(&g, 0), None);

    let legacy = AdvancedAi::legacy();
    assert_eq!(legacy.feudalism_before_second_government_goal(&g, 0), None);

    let mut frozen = AdvancedAi::targeting(VictoryTarget::Science);
    frozen.set_rival_rules_frozen(true);
    assert_eq!(frozen.feudalism_before_second_government_goal(&g, 0), None);
}

#[test]
fn waits_for_political_philosophy_then_routes_through_feudalism_ahead_of_divine_right() {
    let mut g = board_after_political_philosophy();
    g.players[0]
        .civics
        .remove(&crate::name!("political_philosophy"));

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_government_ladder_3();
    ai.enable_feudalism_before_the_second_government();

    assert_eq!(
        ai.feudalism_before_second_government_goal(&g, 0),
        None,
        "must not fire before Political Philosophy"
    );

    // Once Political Philosophy is owned, route to Feudalism (starting with
    // Games & Recreation -> Defensive Tactics -> Feudalism).
    g.players[0]
        .civics
        .insert(crate::name!("political_philosophy"));
    assert_eq!(
        ai.feudalism_before_second_government_goal(&g, 0),
        Some("feudalism")
    );
    let plan = plan_for(GrandStrategy::Science);
    let first_step = ai.civic_to_adopt(&g, 0, &plan);
    assert_eq!(
        first_step,
        Some(crate::name!("games_recreation")),
        "first step toward Feudalism after Political Philosophy is Games and Recreation"
    );

    // Once Defensive Tactics is owned, adopt Feudalism immediately rather than
    // detouring to Theology / Civil Service / Divine Right.
    g.players[0].civics.insert(crate::name!("games_recreation"));
    g.players[0]
        .civics
        .insert(crate::name!("defensive_tactics"));
    assert_eq!(
        ai.civic_to_adopt(&g, 0, &plan),
        Some(crate::name!("feudalism")),
        "takes Feudalism directly after Defensive Tactics"
    );

    // Once Feudalism is owned, retire immediately so the government ladder resumes.
    g.players[0].civics.insert(crate::name!("feudalism"));
    assert_eq!(ai.feudalism_before_second_government_goal(&g, 0), None);
}

#[test]
fn religious_founder_keeps_theology_ahead_of_feudalism() {
    let mut g = board_after_political_philosophy();
    g.players[0].religion = Some("TestFaith".into());
    g.players[0].civics.insert(crate::name!("mysticism"));
    g.players[0].civics.insert(crate::name!("games_recreation"));
    g.players[0]
        .civics
        .insert(crate::name!("defensive_tactics"));

    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    ai.enable_government_ladder_3();
    ai.enable_religion_seat_fields_apostles();
    ai.enable_feudalism_before_the_second_government();

    let plan = plan_for(GrandStrategy::Religion);
    assert_eq!(
        ai.civic_to_adopt(&g, 0, &plan),
        Some(crate::name!("theology")),
        "Religious founder still secures Theology for Temples before Feudalism"
    );

    g.players[0].civics.insert(crate::name!("theology"));
    assert_eq!(
        ai.civic_to_adopt(&g, 0, &plan),
        Some(crate::name!("feudalism")),
        "after Theology, Religious founder takes Feudalism before Divine Right"
    );
}
