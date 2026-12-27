use super::*;

fn league_board(on: bool) -> (Game, AdvancedAi, usize) {
    let mut g = Game::new_full(2, 24, 16, 512_903, 250, 2, false);
    g.units.clear();
    g.barb_camps.clear();
    g.at_war.clear();
    g.found_city_for(0, (4, 4), None);
    g.found_city_for(1, (18, 10), None);
    let cs = g
        .players
        .iter()
        .find(|p| p.is_city_state() && p.alive)
        .expect("board must have a city-state")
        .id;
    g.players[0].met.insert(cs);
    g.players[cs].met.insert(0);
    g.current = 0;
    g.turn = 40;
    g.players[0].civics.insert(crate::name!("code_of_laws"));
    g.players[0].civics.insert(crate::name!("craftsmanship"));
    g.players[0].civics.insert(crate::name!("foreign_trade"));
    g.players[0].civics.insert(crate::name!("early_empire"));
    g.players[0].civics.insert(crate::name!("state_workforce"));
    g.players[0]
        .civics
        .insert(crate::name!("political_philosophy"));
    g.players[0].government = Some("classical_republic".to_string());
    g.players[0].policies = [
        crate::name!("urban_planning"),
        crate::name!("ilkum"),
        crate::name!("charismatic_leader"),
        crate::name!("literary_tradition"),
    ]
    .into_iter()
    .collect();
    g.players[0].gold = 200.0;
    g.players[0].gold_per_turn = 15.0;
    g.players[0].envoys_free = 1;
    // Open free policy swap on this turn.
    g.players[0].policy_clock.civic = Some(g.turn);

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    if on {
        ai.enable_diplomatic_league_doubles_the_envoys();
    }
    (g, ai, cs)
}

#[test]
fn off_by_default_and_legacy_and_frozen_rival_never_activate() {
    let (g, off, cs) = league_board(false);
    assert!(!off.diplomatic_league_wanted(&g, 0));
    assert!(!off.diplomatic_league_swaps_before_envoys(&g, 0));
    assert!(!off.diplomatic_league_waits_for_swap(&g, 0));
    assert_eq!(off.diplomatic_league_first_envoy_bonus(&g, 0, cs), 0);

    let legacy = AdvancedAi::legacy();
    assert!(!legacy.diplomatic_league_wanted(&g, 0));

    let mut frozen = AdvancedAi::targeting(VictoryTarget::Science);
    frozen.enable_diplomatic_league_doubles_the_envoys();
    frozen.set_rival_rules_frozen();
    assert!(!frozen.diplomatic_league_wanted(&g, 0));
}

#[test]
fn free_swap_turn_slots_diplomatic_league_before_envoys_and_doubles_first_envoy() {
    let (mut off_g, mut off_ai, cs) = league_board(false);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: off_g.turn,
    };
    off_ai.govern(&mut off_g, 0, &plan);
    assert!(
        !off_g.players[0]
            .policies
            .contains(&crate::name!("diplomatic_league")),
        "control must not slot diplomatic_league"
    );
    assert!(
        off_g.envoys_at(0, cs) <= 1,
        "control sends at most 1 envoy without Diplomatic League"
    );

    let (mut on_g, mut on_ai, cs_on) = league_board(true);
    assert!(on_ai.diplomatic_league_swaps_before_envoys(&on_g, 0));
    on_ai.govern(&mut on_g, 0, &plan);
    assert!(
        on_g.players[0]
            .policies
            .contains(&crate::name!("diplomatic_league")),
        "Diplomatic League must stay seated for the turn (strictly one legal policy swap)"
    );
    assert_eq!(
        on_g.envoys_at(0, cs_on),
        2,
        "single Envoy placed after slotting Diplomatic League must become 2 Envoys"
    );
    assert_eq!(on_g.players[0].envoys_free, 0);

    // On the next free policy-swap turn with 0 unspent Envoys, Diplomatic League
    // drops off the wanted list so routine diplomatic cards reclaim the slot.
    on_g.turn += 1;
    on_g.players[0].policy_clock.civic = Some(on_g.turn);
    assert!(!on_ai.diplomatic_league_wanted(&on_g, 0));
    on_ai.strategic_government(&mut on_g, 0, GrandStrategy::Science);
    assert!(
        !on_g.players[0]
            .policies
            .contains(&crate::name!("diplomatic_league")),
        "Diplomatic League must swap back out once Envoys are spent"
    );
}

#[test]
fn holds_envoys_when_free_swap_is_imminent_and_deck_is_closed() {
    let (mut g, mut ai, cs) = league_board(true);
    // Close the deck today, with a civic finishing in 2 turns.
    g.players[0].policy_clock.civic = None;
    g.players[0].policy_clock.opened = None;
    g.players[0].policy_clock.changed = Some(g.turn - 2);
    let civic = crate::name!("games_and_recreation");
    g.players[0].civic = Some(civic);
    let cost = g.civic_cost(civic);
    let rate = AdvancedAi::research_rate(&g, 0, false).max(1.0);
    g.players[0]
        .civic_progress
        .insert(civic, (cost - 1.5 * rate).max(0.0));

    assert!(g.policy_deck_closed(0));
    assert!(ai.diplomatic_league_waits_for_swap(&g, 0));

    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: g.turn,
    };
    ai.govern(&mut g, 0, &plan);
    assert_eq!(
        g.players[0].envoys_free, 1,
        "must hold the unspent Envoy for the imminent free policy swap"
    );
    assert_eq!(g.envoys_at(0, cs), 0);
}
