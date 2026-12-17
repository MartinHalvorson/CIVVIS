use super::*;

// Gaul's late backlog in 171031Z after taking the Nuclear Fusion branch.
// Give the host a draw where that branch opens Seasteads immediately.
fn offered_point() -> (Game, AdvancedAi) {
    let mut g = Game::new(2, 24, 16, 764, 250, 0);
    g.turn = 194;
    g.world_era = 7;
    g.players[0].dvp = 19;
    g.players[0].techs = g
        .rules
        .techs
        .iter()
        .filter(|(tech, spec)| {
            !spec.random_prereqs
                && !matches!(
                    tech.as_str(),
                    "advanced_flight"
                        | "computers"
                        | "electricity"
                        | "flight"
                        | "guidance_systems"
                        | "radio"
                        | "robotics"
                        | "rocketry"
                        | "satellites"
                        | "stealth_technology"
                        | "telecommunications"
                )
        })
        .map(|(tech, _)| *tech)
        .collect();
    let point = crate::name!("seasteads");
    g.set_host_research_prerequisites(BTreeMap::from([(
        point,
        vec![crate::name!("nuclear_fusion")],
    )]))
    .unwrap();
    g.host_research_eligibility = Arc::new(BTreeMap::from([(0, BTreeMap::from([(point, true)]))]));
    assert!(g.available_techs(0).contains(&point));
    assert!(!BasicAi::era_window_techs(&g, 0).contains(&point));
    let mut ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    ai.enable_diplo_match_point_beelines_the_points();
    (g, ai)
}

#[test]
fn an_offered_point_crosses_the_window_before_the_old_branches() {
    use crate::ai::advanced::tests::wonder_plan;
    let (mut g, ai) = offered_point();
    let plan = wonder_plan(GrandStrategy::Recovery, g.turn);
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(g.players[0].research.as_deref(), Some("seasteads"));
}

#[test]
fn only_an_active_match_point_with_a_confirmed_offer_crosses() {
    let (mut g, ai) = offered_point();
    let point = crate::name!("seasteads");
    let offered = |game: &Game, selected: &str| {
        let mut window = BasicAi::era_window_techs(game, 0);
        ai.admit_offered_seasteads(game, 0, Some(selected), &mut window);
        window.contains(&point)
    };
    assert!(offered(&g, "seasteads"));
    assert!(!offered(&g, "rocketry"));
    g.players[0].dvp = 15;
    assert!(!offered(&g, "seasteads"));
    g.players[0].dvp = 19;
    g.victory_conditions.diplomatic = false;
    assert!(!offered(&g, "seasteads"));
    g.victory_conditions.diplomatic = true;
    g.host_research_eligibility = Arc::new(BTreeMap::from([(0, BTreeMap::from([(point, false)]))]));
    assert!(!offered(&g, "seasteads"));
    g.host_research_eligibility = Arc::default();
    assert!(!offered(&g, "seasteads"));
}

#[test]
fn a_diplomatic_seat_at_match_point_names_both_points() {
    let mut g = Game::new(2, 24, 16, 72, 200, 0);
    let mut seat = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    g.players[0].dvp = DIPLO_MATCH_POINT_DVP;
    assert_eq!(seat.diplo_match_point_tech(&g, 0), None, "off");
    seat.enable_diplo_match_point_beelines_the_points();
    assert_eq!(seat.diplo_match_point_tech(&g, 0), Some("seasteads"));
    assert_eq!(
        seat.diplo_match_point_civic(&g, 0),
        Some("global_warming_mitigation")
    );

    // Below the bar: nothing.
    g.players[0].dvp = DIPLO_MATCH_POINT_DVP - 1;
    assert_eq!(seat.diplo_match_point_tech(&g, 0), None);
    assert_eq!(seat.diplo_match_point_civic(&g, 0), None);
    g.players[0].dvp = 18;

    // Each goal stops once its point is in.
    g.players[0].techs.insert(crate::name!("seasteads"));
    assert_eq!(seat.diplo_match_point_tech(&g, 0), None);
    assert_eq!(
        seat.diplo_match_point_civic(&g, 0),
        Some("global_warming_mitigation")
    );
    g.players[0]
        .civics
        .insert(crate::name!("global_warming_mitigation"));
    assert_eq!(seat.diplo_match_point_civic(&g, 0), None);
    g.players[0].techs.remove(&crate::name!("seasteads"));

    // A lost lane, or another lane, never.
    let mut lost = seat.clone();
    lost.lane_lost = true;
    assert_eq!(lost.diplo_match_point_tech(&g, 0), None);
    let mut culture = AdvancedAi::targeting(VictoryTarget::Culture);
    culture.enable_diplo_match_point_beelines_the_points();
    assert_eq!(culture.diplo_match_point_tech(&g, 0), None);
}

/// The goals reach the research slot: under a Recovery plan -- the plan live
/// civvis-20261030T111154Z read from t197 -- a Diplomatic seat at match point
/// with the Future era open researches Seasteads itself and adopts Global
/// Warming Mitigation itself, among the other Future-era nodes on offer.
#[test]
fn a_recovery_plan_still_researches_the_points_at_match_point() {
    use crate::ai::advanced::tests::wonder_plan;
    let mut g = Game::new_full(1, 20, 14, 764, 300, 0, false);
    g.turn = g.max_turns * 3 / 4;
    let before_future: Vec<Name> = g
        .rules
        .techs
        .iter()
        .filter(|(_, spec)| spec.era < 8)
        .map(|(tech, _)| Name::new(tech))
        .collect();
    g.players[0].techs.extend(before_future);
    // This case is about choosing an offered Seasteads. It can be
    // downstream of other Future technologies in the random draw.
    g.players[0].techs.extend(
        g.rules.tech_ancestors["seasteads"]
            .iter()
            .map(|tech| Name::new(tech)),
    );
    assert!(g.available_techs(0).contains(&crate::name!("seasteads")));
    let civics_before: Vec<Name> = g
        .rules
        .civics
        .iter()
        .filter(|(_, spec)| spec.era < 8)
        .map(|(civic, _)| Name::new(civic))
        .collect();
    g.players[0].civics.extend(civics_before);
    g.players[0].dvp = DIPLO_MATCH_POINT_DVP;
    let recovery = wonder_plan(GrandStrategy::Recovery, g.turn);

    let mut seat = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    seat.enable_diplo_match_point_beelines_the_points();
    let mut on = g.clone();
    seat.advanced_research(&mut on, 0, &recovery);
    assert_eq!(on.players[0].research.as_deref(), Some("seasteads"));
    assert_eq!(
        on.players[0].civic.as_deref(),
        Some("global_warming_mitigation")
    );

    // Below the bar the same seat leaves the slot to the plan.
    let mut below = g.clone();
    below.players[0].dvp = DIPLO_MATCH_POINT_DVP - 1;
    seat.advanced_research(&mut below, 0, &recovery);
    assert!(below.players[0].research.is_some());
}

/// The civic point comes before the government ladder: live Immortal
/// civvis-20261030T190332Z stood on 18 of 20 from t172 with its civic slot on
/// `government_ladder_goal`'s Corporate Libertarianism, and lost to
/// Technology at t175.
#[test]
fn the_civic_point_comes_before_the_government_ladder() {
    use crate::ai::advanced::tests::wonder_plan;
    let mut g = Game::new_full(1, 20, 14, 764, 300, 0, false);
    // Inside the ladder's window (half the clock while not behind on slots).
    g.turn = g.max_turns * 2 / 5;
    let techs: Vec<Name> = g
        .rules
        .techs
        .iter()
        .filter(|(_, spec)| spec.era < 8)
        .map(|(tech, _)| Name::new(tech))
        .collect();
    g.players[0].techs.extend(techs);
    // Every tier-three government stays unadopted, so the ladder has a rung
    // to name; the civic point's prerequisites are cleared, so this seed's
    // Future layout cannot make the ladder's rung a step toward it.
    let tier_three = [
        "corporate_libertarianism",
        "digital_democracy",
        "synthetic_technocracy",
    ];
    {
        let rules = std::sync::Arc::make_mut(&mut g.rules);
        rules
            .civics
            .get_mut("global_warming_mitigation")
            .expect("the civic point exists")
            .requires
            .clear();
        if let Some(ancestors) = rules.civic_ancestors.get_mut("global_warming_mitigation") {
            ancestors.clear();
        }
    }
    let civics: Vec<Name> = g
        .rules
        .civics
        .iter()
        .filter(|(civic, spec)| spec.era < 8 && !tier_three.contains(&civic.as_str()))
        .map(|(civic, _)| Name::new(civic))
        .collect();
    g.players[0].civics.extend(civics);
    g.players[0].dvp = DIPLO_MATCH_POINT_DVP + 2;
    let plan = wonder_plan(GrandStrategy::Expansion, g.turn);

    let mut seat = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    seat.enable_government_ladder_2();
    assert!(
        seat.government_ladder_goal(&g, 0, GrandStrategy::Expansion)
            .is_some(),
        "fixture: the ladder names a tier-three government"
    );
    let mut off = g.clone();
    seat.advanced_research(&mut off, 0, &plan);
    assert_ne!(
        off.players[0].civic.as_deref(),
        Some("global_warming_mitigation"),
        "off: the ladder takes the slot"
    );
    seat.enable_diplo_match_point_beelines_the_points();
    let mut on = g.clone();
    seat.advanced_research(&mut on, 0, &plan);
    assert_eq!(
        on.players[0].civic.as_deref(),
        Some("global_warming_mitigation"),
        "on: the point first"
    );
}

/// The tech point comes before the war arms: live Immortal
/// civvis-20261031T011801Z stood on 19 of 20 from t172 while the war plan's
/// and the counter plan's research took the slot, and lost to Technology at
/// t205 with Seasteads three turns started. Here an appointed war's
/// breakthrough, the arm that leads every war arm, stands unresearched.
#[test]
fn the_tech_point_comes_before_the_war_breakthrough() {
    use crate::ai::advanced::tests::wonder_plan;
    let mut g = Game::new_full(2, 24, 16, 764, 300, 0, false);
    g.turn = g.max_turns * 3 / 4;
    let techs: Vec<Name> = g
        .rules
        .techs
        .iter()
        .filter(|(tech, spec)| spec.era < 8 && tech.as_str() != "rocketry")
        .map(|(tech, _)| Name::new(tech))
        .collect();
    g.players[0].techs.extend(techs);
    // The tech point's prerequisites are cleared, so this seed's Future
    // layout cannot make the breakthrough a step toward it.
    {
        let rules = std::sync::Arc::make_mut(&mut g.rules);
        rules
            .techs
            .get_mut("seasteads")
            .expect("the tech point exists")
            .requires
            .clear();
        if let Some(ancestors) = rules.tech_ancestors.get_mut("seasteads") {
            ancestors.clear();
        }
    }
    g.players[0].dvp = 19;
    let plan = wonder_plan(GrandStrategy::Science, g.turn);
    let mut seat = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    seat.war_plan = Some(WarPlan {
        target_player: 1,
        objective_city: g.player_city_ids(1).first().copied().unwrap_or(0),
        breakthrough_tech: crate::name!("rocketry"),
        assault_unit: crate::name!("bombard"),
        predecessor: None,
        breach_unit: None,
        estimated_research_turns: 1,
        estimated_production_turns: 3,
        estimated_upgrade_gold: 0.0,
        estimated_march_turns: 2,
        phase: WarPhase::Research,
        appointed_turn: g.turn - 5,
        tech_turn: None,
        declared_turn: None,
        last_reviewed_turn: g.turn,
        recovery_assessments: 0,
    });
    let mut off = g.clone();
    seat.advanced_research(&mut off, 0, &plan);
    assert_eq!(
        off.players[0].research.as_deref(),
        Some("rocketry"),
        "off: the breakthrough takes the slot"
    );
    seat.enable_diplo_match_point_beelines_the_points();
    let mut on = g.clone();
    seat.advanced_research(&mut on, 0, &plan);
    assert_eq!(
        on.players[0].research.as_deref(),
        Some("seasteads"),
        "on: the point first"
    );
}

#[test]
fn post_statue_diplomatic_seat_enters_match_point_at_fourteen_points() {
    let mut g = Game::new(2, 24, 16, 72, 200, 0);
    let mut seat = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    seat.enable_diplo_match_point_beelines_the_points();

    // While the Statue of Liberty is still open, 14-15 DVP stays below the bar
    // so Civil Engineering is not displaced by Global Warming Mitigation.
    g.players[0].dvp = DIPLO_POST_STATUE_MATCH_POINT_DVP;
    assert_eq!(seat.diplo_match_point_tech(&g, 0), None);
    assert_eq!(seat.diplo_match_point_civic(&g, 0), None);

    // Once the Statue is no longer open, 14+ DVP triggers match point; 13 stays below.
    Arc::make_mut(&mut g.host_unavailable_wonders).insert(crate::name!("statue_of_liberty"));
    assert_eq!(seat.diplo_match_point_tech(&g, 0), Some("seasteads"));
    assert_eq!(
        seat.diplo_match_point_civic(&g, 0),
        Some("global_warming_mitigation")
    );
    g.players[0].dvp = DIPLO_POST_STATUE_MATCH_POINT_DVP - 1;
    assert_eq!(seat.diplo_match_point_tech(&g, 0), None);
    assert_eq!(seat.diplo_match_point_civic(&g, 0), None);
}

#[test]
fn held_statue_finisher_points_count_toward_diplomatic_match_point() {
    use crate::ai::advanced::tests::strategic_wonder_fixture;
    let (mut g, cid) = strategic_wonder_fixture(6_401, "mahabodhi_temple");
    let item = g
        .producible_items(0, cid)
        .into_iter()
        .find(|item| matches!(item, Item::Wonder { wonder, .. } if *wonder == "mahabodhi_temple"))
        .expect("fixture: the Mahabodhi Temple is producible");
    Arc::make_mut(&mut g.rules)
        .wonders
        .get_mut("mahabodhi_temple")
        .unwrap()
        .effects
        .insert("diplomatic_victory_points".to_string(), 4.0);
    let cost = g.item_cost_for_city(0, cid, &item);
    let key = Game::item_progress_key(&item);
    g.cities
        .get_mut(&cid)
        .unwrap()
        .production_progress
        .insert(key, cost - 0.25);

    let mut seat = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    seat.enable_diplo_match_point_beelines_the_points();
    seat.enable_diplo_seat_wonder_claim();
    seat.enable_diplo_seat_statue_is_the_finisher();

    // 12 DVP on the scoreboard + 4 banked = 16 -> match point.
    g.players[0].dvp = 12;
    assert_eq!(seat.diplo_finisher_banked_points(&g, 0), 4);
    assert_eq!(seat.diplo_match_point_tech(&g, 0), Some("seasteads"));
    assert_eq!(
        seat.diplo_match_point_civic(&g, 0),
        Some("global_warming_mitigation")
    );

    // 11 DVP + 4 banked = 15: still below the bar.
    g.players[0].dvp = 11;
    assert_eq!(seat.diplo_match_point_tech(&g, 0), None);
}

#[test]
fn non_diplomatic_seat_closes_unblockable_twenty_dvp_from_trees() {
    let mut g = Game::new(2, 24, 16, 72, 200, 0);
    let mut culture = AdvancedAi::targeting(VictoryTarget::Culture);
    culture.enable_diplo_match_point_beelines_the_points();

    // 19 DVP with Global Warming Mitigation still open: closes 20/20 directly.
    g.players[0].dvp = 19;
    assert_eq!(
        culture.diplo_match_point_civic(&g, 0),
        Some("global_warming_mitigation")
    );
    assert_eq!(culture.diplo_match_point_tech(&g, 0), Some("seasteads"));

    // 18 DVP (two short of 20): a non-Diplomatic seat keeps its own lane and
    // spy civics rather than diverting prematurely.
    g.players[0].dvp = 18;
    assert_eq!(culture.diplo_match_point_tech(&g, 0), None);
    assert_eq!(culture.diplo_match_point_civic(&g, 0), None);

    // 19 DVP with one tree point already taken: still takes the other open point.
    g.players[0].dvp = 19;
    g.players[0]
        .civics
        .insert(crate::name!("global_warming_mitigation"));
    assert_eq!(culture.diplo_match_point_tech(&g, 0), Some("seasteads"));
    assert_eq!(culture.diplo_match_point_civic(&g, 0), None);

    // 17 DVP even with both points open: 17 + 2 = 19 < 20, leaves lane alone.
    g.players[0]
        .civics
        .remove(&crate::name!("global_warming_mitigation"));
    g.players[0].dvp = 17;
    assert_eq!(culture.diplo_match_point_tech(&g, 0), None);
    assert_eq!(culture.diplo_match_point_civic(&g, 0), None);

    // With Diplomatic victory disabled, never fires.
    g.players[0].dvp = 19;
    g.victory_conditions.diplomatic = false;
    assert_eq!(culture.diplo_match_point_tech(&g, 0), None);
    assert_eq!(culture.diplo_match_point_civic(&g, 0), None);
}
