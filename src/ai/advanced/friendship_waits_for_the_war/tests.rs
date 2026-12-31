use super::*;

/// Turns a pact signed now bars a war for, on Online.
const PACT: u32 = 21;
/// The first turn of an Online game on which its wars take cities.
const PAYS: u32 = 120;

fn conqueror() -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.plan_wars_around_pacts();
    ai
}

/// Three majors on Online that have met and seen each other's capitals, with
/// `armies` Warriors each, in a lobby only conquest and the count can win.
fn table(armies: [usize; 3]) -> Game {
    let mut game = Game::new_full(3, 40, 24, 7_923, 250, 0, false);
    game.game_speed = crate::setup::GameSpeed::Online;
    let rules = &mut game.victory_conditions;
    (rules.science, rules.culture) = (false, false);
    (rules.religious, rules.diplomatic) = (false, false);
    for (pid, army) in armies.into_iter().enumerate() {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .expect("every major starts with a settler");
        let home = game.units[&settler].pos;
        game.found_city_for(pid, home, None);
        for unit in game.player_unit_ids(pid) {
            game.remove_unit(unit);
        }
        for _ in 0..army {
            game.spawn_test_unit("warrior", pid, home);
        }
    }
    for pid in 1..3 {
        game.record_contact(0, pid);
        let capital = game.cities[&game.player_city_ids(pid)[0]].pos;
        game.players[0].explored.insert(capital);
    }
    game
}

/// Whom it would fight first and second.
fn targets(ai: &AdvancedAi, game: &Game) -> (usize, usize) {
    let order = ai.order_of_wars(game, 0);
    assert_eq!(order.len(), 2);
    (order[0], order[1])
}

#[test]
fn a_weak_neighbour_is_a_friend_until_a_pact_would_reach_the_war() {
    let mut game = table([9, 3, 3]);
    let ai = conqueror();
    let (first, second) = targets(&ai, &game);
    game.turn = 60;
    assert_eq!(game.agreement_end() - game.turn, PACT);
    assert_eq!(ai.turn_of_the_war(&game, 0, first), Some(f64::from(PAYS)));
    assert!(!ai.war_comes_before_a_pact_ends(&game, 0, first));

    // The last pact that is over in time, and the first that is not.
    game.turn = PAYS - PACT;
    assert!(!ai.war_comes_before_a_pact_ends(&game, 0, first));
    game.turn += 1;
    assert!(ai.war_comes_before_a_pact_ends(&game, 0, first));
    assert!(ai.campaign_bars_pact(&game, 0, first), "nor by their offer");

    // The other waits its turn: one war at a time.
    assert!(!ai.war_comes_before_a_pact_ends(&game, 0, second));
    assert!(!ai.campaign_bars_pact(&game, 0, second));
}

#[test]
fn a_rival_as_strong_as_the_seat_is_worth_a_pact() {
    let mut game = table([5, 5, 5]);
    game.turn = 130;
    let ai = conqueror();
    for rival in 1..3 {
        assert!(!ai.war_comes_before_a_pact_ends(&game, 0, rival));
    }
}

#[test]
fn the_next_target_is_let_go_as_the_war_nears_its_end() {
    let mut game = table([9, 3, 3]);
    game.turn = 130;
    let mut ai = conqueror();
    let (first, second) = targets(&ai, &game);
    game.at_war.insert((0, first));
    ai.major_war_since = Some(130);
    assert!(ai.war_comes_before_a_pact_ends(&game, 0, first));
    assert!(!ai.war_comes_before_a_pact_ends(&game, 0, second));
    game.turn = 145;
    assert!(ai.war_comes_before_a_pact_ends(&game, 0, second));
}

/// With the other victories open it gives conquest up about turn 120, before its
/// first war could be over.
#[test]
fn no_friend_is_refused_for_a_war_it_will_not_be_there_to_fight() {
    let mut game = table([9, 3, 3]);
    game.turn = 110;
    let mut ai = crate::strategies::planner_named("siege").unwrap().0;
    assert!(ai.stalled_conquest_takes_science);
    ai.retarget(VictoryTarget::Domination);
    let (first, _) = targets(&ai, &game);
    assert_eq!(ai.turn_conquest_is_given_up(&game, 0), None);
    assert!(ai.war_comes_before_a_pact_ends(&game, 0, first));

    (
        game.victory_conditions.science,
        game.victory_conditions.culture,
    ) = (true, true);
    let end = ai.turn_conquest_is_given_up(&game, 0).expect("it leaves");
    assert!(end < PAYS + game.standard_duration(WAR_STANDARD_TURNS));
    assert!(!ai.war_comes_before_a_pact_ends(&game, 0, first));

    // With a capital of theirs it plays conquest to the end.
    let taken = game.player_city_ids(first)[0];
    game.cities.get_mut(&taken).unwrap().owner = 0;
    assert_eq!(ai.turn_conquest_is_given_up(&game, 0), None);
}

/// An early war somebody else began ends in a friendship if they offer one.
#[test]
fn an_attacker_it_did_not_want_to_fight_yet_may_become_a_friend() {
    let mut game = table([9, 3, 3]);
    game.turn = 40;
    let mut ai = conqueror();
    let (first, _) = targets(&ai, &game);
    game.at_war.insert((0, first));
    ai.major_war_since = Some(38);
    assert!(!ai.war_comes_before_a_pact_ends(&game, 0, first));
}

#[test]
fn nobody_else_plays_it_and_a_conquest_given_up_makes_friends_again() {
    let mut game = table([9, 3, 3]);
    game.turn = 125;
    let mut ai = conqueror();
    let (first, _) = targets(&ai, &game);
    assert!(ai.war_comes_before_a_pact_ends(&game, 0, first));
    ai.retarget(VictoryTarget::Diplomacy);
    assert!(!ai.war_comes_before_a_pact_ends(&game, 0, first));

    let other = AdvancedAi::targeting(VictoryTarget::Domination);
    assert!(!other.war_comes_before_a_pact_ends(&game, 0, first));
}

#[test]
fn a_rival_it_has_not_met_or_that_is_gone_has_no_date() {
    let mut game = table([9, 3, 3]);
    game.turn = 125;
    let ai = conqueror();
    game.players[1].alive = false;
    assert_eq!(ai.turn_of_the_war(&game, 0, 1), None);
    assert_eq!(ai.turn_of_the_war(&game, 0, 0), None);
    assert!(ai.turn_of_the_war(&game, 0, 2).is_some());
}
