use super::*;

#[test]
fn non_conquest_unchosen_war_seeks_peace_is_opt_in() {
    super::super::test_support::opt_in_off_in_both_controllers(
        "non-conquest-unchosen-war-seeks-peace",
        |ai| ai.non_conquest_unchosen_war_seeks_peace,
    );
    let mut frozen = AdvancedAi::targeting(VictoryTarget::Science);
    frozen.enable_non_conquest_unchosen_war_seeks_peace();
    frozen.set_rival_rules_frozen();
    let game = Game::new_full(3, 24, 16, 42_135, 300, 0, false);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 2,
        assessed_turn: 1,
    };
    assert!(!frozen.non_conquest_unchosen_peace_lane(&game, 1, &plan));
}

fn unchosen_war_board() -> (Game, StrategicPlan) {
    let mut game = Game::new_full(3, 24, 16, 42_135, 300, 0, false);
    for pid in 0..3 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|u| game.units[u].kind == "settler")
            .expect("settler");
        game.found_city_for(pid, game.units[&settler].pos, None);
        game.remove_unit(settler);
    }
    game.record_contact(0, 1);
    game.turn = 40;
    game.at_war.insert((0, 1));
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 1, // Already holds >= desired_cities!
        assessed_turn: 40,
    };
    (game, plan)
}

#[test]
fn science_and_diplomatic_seats_seek_unchosen_peace_even_at_desired_cities() {
    let (game, plan) = unchosen_war_board();

    for target in [
        VictoryTarget::Science,
        VictoryTarget::Diplomacy,
        VictoryTarget::Score,
    ] {
        let mut off = AdvancedAi::targeting(target);
        off.enable_unchosen_war_takes_the_first_peace();
        off.unchosen_war_since.insert(1, 20);
        assert_eq!(
            off.unchosen_war_peace_since(&game, 0, 1, &plan),
            None,
            "{target:?} blocked at desired_cities when gene off"
        );

        let mut on = AdvancedAi::targeting(target);
        on.enable_unchosen_war_takes_the_first_peace();
        on.enable_non_conquest_unchosen_war_seeks_peace();
        on.unchosen_war_since.insert(1, 20);
        assert_eq!(
            on.unchosen_war_peace_since(&game, 0, 1, &plan),
            Some(20),
            "{target:?} seeks peace on unchosen war when gene on"
        );
    }
}

#[test]
fn domination_and_active_conquest_target_stay_excluded() {
    let (game, sci_plan) = unchosen_war_board();

    let mut dom = AdvancedAi::targeting(VictoryTarget::Domination);
    dom.enable_unchosen_war_takes_the_first_peace();
    dom.enable_non_conquest_unchosen_war_seeks_peace();
    dom.unchosen_war_since.insert(1, 20);
    assert_eq!(dom.unchosen_war_peace_since(&game, 0, 1, &sci_plan), None);

    let conquest_plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: None,
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: 40,
    };
    let mut sci = AdvancedAi::targeting(VictoryTarget::Science);
    sci.enable_unchosen_war_takes_the_first_peace();
    sci.enable_non_conquest_unchosen_war_seeks_peace();
    sci.unchosen_war_since.insert(1, 20);
    assert_eq!(
        sci.unchosen_war_peace_since(&game, 0, 1, &conquest_plan),
        None
    );
}
