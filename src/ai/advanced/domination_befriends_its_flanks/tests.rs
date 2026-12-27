use super::*;

#[test]
fn domination_befriends_its_flanks_is_opt_in() {
    super::super::test_support::opt_in_off_in_both_controllers(
        "domination-befriends-its-flanks",
        |ai| ai.domination_befriends_its_flanks,
    );
    let mut frozen = AdvancedAi::targeting(VictoryTarget::Domination);
    frozen.enable_domination_befriends_its_flanks();
    frozen.set_rival_rules_frozen();
    let game = three_majors();
    assert!(!frozen.domination_flank_friends_active(&game));
}

fn three_majors() -> Game {
    let mut game = Game::new_full(3, 24, 16, 7_923, 300, 0, false);
    for pid in 0..3 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .expect("every major starts with a settler");
        game.found_city_for(pid, game.units[&settler].pos, None);
        game.remove_unit(settler);
    }
    for pid in 0..3 {
        for other in pid + 1..3 {
            game.record_contact(pid, other);
        }
    }
    // Give major 2 a clearly stronger army so major 1 is the weakest rival.
    let cap2 = game.cities[&game.player_city_ids(2)[0]].pos;
    for _ in 0..4 {
        game.spawn_test_unit("warrior", 2, cap2);
    }
    game.turn = 31;
    game
}

#[test]
fn domination_seat_befriends_flank_but_spares_campaign_target_and_weakest_corridor() {
    let mut game = three_majors();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.disable_befriend_the_strongest();
    ai.enable_score_seat_keeps_friends();
    ai.enable_domination_befriends_its_flanks();

    // Without a named target, major 1 (weakest) stays spared while major 2 (strong flank) is open.
    assert!(ai.score_keeps_friends_on(&game));
    let lease = ai
        .score_seat_keeps_friends_lease(&game, 0)
        .expect("domination flank lease active");
    assert!(lease.contains(&1), "weakest rival stays open for conquest");
    assert!(!lease.contains(&2), "stronger flank can be befriended");

    ai.propose_protective_friendship(&mut game, 0);
    let asked: Vec<usize> = game
        .pending_deals
        .iter()
        .filter(|d| d.from == 0 && d.friendship)
        .map(|d| d.to)
        .collect();
    assert_eq!(asked, vec![2], "offers friendship only to the flank");

    // Naming major 2 as campaign target flips the spare to major 2 and lets us denounce them.
    ai.plan = Some(StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(2),
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: game.turn,
    });
    assert!(ai.domination_flank_spares(&game, 0, 2));
    assert!(!ai.score_friends_hold_the_denouncement(&game, 2));
    assert!(ai.score_friends_hold_the_denouncement(&game, 1));
}

#[test]
fn two_player_duel_stays_off() {
    let mut game = Game::new_full(2, 24, 16, 7_923, 300, 0, false);
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .expect("every major starts with a settler");
        game.found_city_for(pid, game.units[&settler].pos, None);
        game.remove_unit(settler);
    }
    game.record_contact(0, 1);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_score_seat_keeps_friends();
    ai.enable_domination_befriends_its_flanks();
    assert!(!ai.domination_flank_friends_active(&game));
    assert_eq!(ai.score_seat_keeps_friends_lease(&game, 0), None);
}
