use super::*;

/// The first turn of an Online game it wants a war on: where a race can end the
/// game, and where only conquest and the count can.
const FIRST_WAR: u32 = 80;
const FIRST_WAR_TO_THE_COUNT: u32 = 120;

fn conqueror() -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.conquer_to_the_end();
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

fn ally(game: &mut Game, a: usize, b: usize) {
    let ends = game.agreement_end();
    for (one, other) in [(a, b), (b, a)] {
        game.players[one].alliances.insert(
            other,
            crate::game::AllianceState {
                kind: "military".to_string(),
                ends,
                points: 0.0,
                level: 1,
            },
        );
    }
}

#[test]
fn whom_it_could_beat_today_is_a_friend_only_until_a_pact_would_reach_the_war() {
    let mut game = table([9, 3, 3]);
    let ai = conqueror();
    for (race, first_war) in [(false, FIRST_WAR_TO_THE_COUNT), (true, FIRST_WAR)] {
        game.victory_conditions.science = race;
        game.turn = 40;
        let length = game.agreement_end() - game.turn;
        for rival in 1..3 {
            game.turn = 40;
            let war = ai.earliest_war_from_peace(&game, 0, rival);
            assert_eq!(war, f64::from(first_war));
            // The last pact that is over in time, and the first that is not.
            game.turn = first_war - length;
            assert!(!ai.war_comes_before_a_pact_ends(&game, 0, rival));
            game.turn += 1;
            assert!(ai.war_comes_before_a_pact_ends(&game, 0, rival));
            assert!(ai.campaign_bars_pact(&game, 0, rival), "nor by their offer");
        }
    }
}

/// An army that is not large enough yet may be before the pact ends.
#[test]
fn a_rival_its_army_may_outgrow_in_time_is_refused() {
    let mut game = table([6, 5, 5]);
    game.turn = 130;
    let ai = conqueror();
    for rival in 1..3 {
        assert!(ai.war_comes_before_a_pact_ends(&game, 0, rival));
    }
}

/// The pact keeps that ally out of the war the seat wants first.
#[test]
fn the_next_targets_ally_is_worth_a_pact_and_the_target_is_not() {
    let mut game = table([6, 5, 5]);
    game.turn = 130;
    let ai = conqueror();
    ally(&mut game, 1, 2);
    game.board_written();
    let view = game.player_decision_view(0);
    for board in [&game, &view] {
        let (first, second) = targets(&ai, board);
        assert!(ai.war_comes_before_a_pact_ends(board, 0, first));
        assert!(!ai.war_comes_before_a_pact_ends(board, 0, second));
    }
    // An alliance that has run out defends nobody.
    game.turn = game.players[1].alliances[&2].ends;
    for rival in 1..3 {
        assert!(ai.war_comes_before_a_pact_ends(&game, 0, rival));
    }
}

#[test]
fn a_rival_too_strong_to_be_beaten_in_time_is_worth_a_pact() {
    let mut game = table([2, 9, 9]);
    game.turn = 130;
    let ai = conqueror();
    for rival in 1..3 {
        assert!(!ai.war_comes_before_a_pact_ends(&game, 0, rival));
    }
}

/// Its army is busy, and a friend does not attack it in the back. The next target is
/// let go as the war nears its end.
#[test]
fn while_it_is_at_war_a_rival_it_could_not_beat_today_is_worth_a_pact() {
    let mut game = table([6, 5, 5]);
    game.turn = 130;
    let mut ai = conqueror();
    let (first, second) = targets(&ai, &game);
    game.at_war.insert((0, first));
    ai.major_war_since = Some(130);
    assert!(!ai.war_comes_before_a_pact_ends(&game, 0, second));
    game.turn = 145;
    assert!(ai.war_comes_before_a_pact_ends(&game, 0, second));
}

/// It may open a second war on that one at any time.
#[test]
fn while_it_is_at_war_a_rival_it_could_beat_today_is_refused() {
    let mut game = table([9, 3, 3]);
    game.turn = 130;
    let mut ai = conqueror();
    let (first, second) = targets(&ai, &game);
    game.at_war.insert((0, first));
    ai.major_war_since = Some(130);
    assert!(ai.war_comes_before_a_pact_ends(&game, 0, second));
}

/// It may live next door.
#[test]
fn a_rival_none_of_whose_cities_it_has_seen_is_refused_like_a_neighbour() {
    let mut game = table([6, 5, 5]);
    game.turn = 130;
    let ai = conqueror();
    game.players[0].explored.clear();
    assert_eq!(AdvancedAi::tiles_between(&game, 0, 1), None);
    assert!(ai.war_comes_before_a_pact_ends(&game, 0, 1));
}

/// The board it decides on names the allies of a rival, and only to who met both.
#[test]
fn a_rivals_allies_count_toward_the_army_it_has_to_beat() {
    let mut game = table([6, 3, 3]);
    game.turn = 130;
    let ai = conqueror();
    assert!(!ai.allies_outweigh_the_war(&game.player_decision_view(0), 0, 1));
    ally(&mut game, 1, 2);
    game.board_written();
    let view = game.player_decision_view(0);
    assert_eq!(view.players[1].shown_allies, vec![2]);
    assert!(view.players[1].alliances.is_empty());
    assert_eq!(view.allies_who_would_answer(0, 1), BTreeSet::from([2]));
    assert!(ai.allies_outweigh_the_war(&view, 0, 1));
    let again = view.player_decision_view(0);
    assert_eq!(again.players[1].shown_allies, vec![2], "a second look");

    // A friend of its own stays out of the war, and so does whoever is in it.
    let mut friend = view.clone();
    let ends = friend.agreement_end();
    friend.players[0].friends_until.insert(2, ends);
    friend.players[2].friends_until.insert(0, ends);
    assert!(!ai.allies_outweigh_the_war(&friend, 0, 1));
    let mut at_war = view.clone();
    at_war.at_war.insert((0, 2));
    assert!(at_war.allies_who_would_answer(0, 1).is_empty());

    // No other Domination seat holds back.
    let other = AdvancedAi::targeting(VictoryTarget::Domination);
    assert!(!other.allies_outweigh_the_war(&view, 0, 1));

    game.players[0].met.remove(&2);
    game.board_written();
    let view = game.player_decision_view(0);
    assert!(view.players[1].shown_allies.is_empty());
    game.record_contact(0, 2);
    let view = game.player_decision_view(0);
    assert_eq!(view.players[1].shown_allies, vec![2], "met since");
}

/// Every other Domination seat leaves for Science with nothing taken by now.
#[test]
fn it_never_hands_conquest_over_with_every_victory_open() {
    let mut game = table([3, 3, 3]);
    game.victory_conditions = Default::default();
    game.turn = 150;
    let mut siege = crate::strategies::planner_named("siege").unwrap().0;
    assert!(siege.stalled_conquest_takes_science);
    siege.retarget(VictoryTarget::Domination);
    siege.hand_over_a_stalled_conquest(&game, 0);
    assert_eq!(siege.victory_target, Some(VictoryTarget::Domination));

    let mut other = crate::strategies::planner_named("jack@domination")
        .unwrap()
        .0;
    other.hand_over_a_stalled_conquest(&game, 0);
    assert_ne!(other.victory_target, Some(VictoryTarget::Domination));
}

/// An early war somebody else began ends in a friendship if they offer one.
#[test]
fn an_attacker_it_did_not_want_to_fight_yet_may_become_a_friend() {
    let mut game = table([9, 3, 3]);
    game.turn = 40;
    let ai = conqueror();
    let (first, _) = targets(&ai, &game);
    game.at_war.insert((0, first));
    assert!(!ai.war_comes_before_a_pact_ends(&game, 0, first));
}

#[test]
fn nobody_else_plays_it() {
    let mut game = table([9, 3, 3]);
    game.turn = 125;
    let mut ai = conqueror();
    assert!(ai.war_comes_before_a_pact_ends(&game, 0, 1));
    ai.retarget(VictoryTarget::Diplomacy);
    assert!(!ai.war_comes_before_a_pact_ends(&game, 0, 1));

    let other = AdvancedAi::targeting(VictoryTarget::Domination);
    assert!(!other.war_comes_before_a_pact_ends(&game, 0, 1));
}

#[test]
fn nobody_it_could_not_attack_is_refused() {
    let mut game = table([9, 3, 3]);
    game.turn = 125;
    let ai = conqueror();
    game.players[1].alive = false;
    assert!(!ai.war_comes_before_a_pact_ends(&game, 0, 1), "gone");
    assert!(!ai.war_comes_before_a_pact_ends(&game, 0, 0), "itself");
    assert!(ai.war_comes_before_a_pact_ends(&game, 0, 2));
    game.players[0].met.remove(&2);
    assert!(!ai.war_comes_before_a_pact_ends(&game, 0, 2), "not met");
}
