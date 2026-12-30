use super::super::test_support::opt_in_off_in_both_controllers;
use super::*;
use std::sync::Arc;

#[test]
fn friendship_asks_the_embattled_is_opt_in() {
    opt_in_off_in_both_controllers("friendship-asks-the-embattled", |ai| {
        ai.friendship_asks_the_embattled
    });
}

/// Us (0), another person's seat (1) and two computer players (2, 3), all met,
/// each with a capital.
fn table() -> Game {
    let mut game = Game::new_full(4, 32, 20, 7_924, 300, 0, false);
    for pid in 0..4 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .expect("every major starts with a settler");
        game.found_city_for(pid, game.units[&settler].pos, None);
        game.remove_unit(settler);
    }
    for pid in 0..4 {
        for other in pid + 1..4 {
            game.record_contact(pid, other);
        }
    }
    game.turn = 31;
    game.players[0].gold = 0.0;
    // The live board's own marks: a person at our level is paid nothing.
    game.seat_cheat_levels.insert(1, 0);
    reads(&mut game, 1, "UNFRIENDLY");
    reads(&mut game, 2, "UNFRIENDLY");
    reads(&mut game, 3, "UNFRIENDLY");
    game
}

fn reads(game: &mut Game, rival: usize, state: &str) {
    game.players[rival]
        .observed_diplomatic_state
        .insert(0, state.to_string());
}

/// The host's report that `rival` fights seat 1.
fn fights_the_other_person(game: &mut Game, rival: usize) {
    Arc::make_mut(&mut game.observed_rival_wars).insert((1, rival));
}

fn seat(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_befriend_the_strongest();
    ai.enable_friendship_asks_the_neutral();
    ai.enable_refused_friendship_waits();
    if gene {
        ai.enable_friendship_asks_the_embattled();
    }
    ai
}

/// Whom seat 0 asks for a friendship on this board, leaving no deal pending.
fn asked(ai: &AdvancedAi, game: &mut Game) -> Vec<usize> {
    ai.propose_protective_friendship(game, 0);
    let to = game
        .pending_deals
        .iter()
        .filter(|deal| deal.from == 0 && deal.friendship)
        .map(|deal| deal.to)
        .collect();
    game.pending_deals.clear();
    to
}

/// The turns from `from` to `to` on which seat 0 asks `rival`, each refused.
fn refused_asks(ai: &mut AdvancedAi, game: &mut Game, from: u32, to: u32) -> Vec<u32> {
    let mut turns = Vec::new();
    for turn in from..to {
        game.turn = turn;
        if let Some(&rival) = asked(ai, game).first() {
            turns.push(turn);
            ai.set_refused_friendships([(rival, turn)].into());
        }
    }
    turns
}

#[test]
fn a_neutral_rival_fighting_another_person_is_asked_every_five_turns() {
    let mut game = table();
    reads(&mut game, 2, "NEUTRAL");
    fights_the_other_person(&mut game, 2);
    assert_eq!(refused_asks(&mut seat(false), &mut game, 31, 42), [31]);
    assert_eq!(
        refused_asks(&mut seat(true), &mut game, 31, 42),
        [31, 36, 41]
    );
}

#[test]
fn an_unfriendly_rival_is_asked_only_while_it_fights_another_person() {
    let mut game = table();
    assert!(refused_asks(&mut seat(true), &mut game, 31, 60).is_empty());
    // A war between two computer players moves nobody.
    Arc::make_mut(&mut game.observed_rival_wars).insert((2, 3));
    assert!(refused_asks(&mut seat(true), &mut game, 31, 60).is_empty());
    fights_the_other_person(&mut game, 3);
    assert_eq!(
        refused_asks(&mut seat(true), &mut game, 31, 55),
        [31, 36, 41, 46, 51]
    );
    assert!(refused_asks(&mut seat(false), &mut game, 31, 55).is_empty());
    game.turn = 31;
    assert_eq!(asked(&seat(true), &mut game), [3], "and only that rival");
}

#[test]
fn a_neutral_rival_at_peace_is_asked_more_often_once_it_may_say_yes() {
    let mut game = table();
    reads(&mut game, 2, "NEUTRAL");
    let asks = refused_asks(&mut seat(true), &mut game, NEUTRAL_ANSWERS_FROM, 70);
    assert_eq!(asks, [45, 55, 65]);
    let before = refused_asks(&mut seat(true), &mut game, 31, NEUTRAL_ANSWERS_FROM);
    assert_eq!(before, [31], "before that the old wait stands");
}

/// The rival at war with another person is the likelier friend, so it is asked
/// before a Neutral one at peace, however near or strong that one is.
#[test]
fn the_embattled_rival_is_asked_first() {
    for embattled in [2, 3] {
        let mut game = table();
        game.turn = 50;
        reads(&mut game, 2, "NEUTRAL");
        reads(&mut game, 3, "NEUTRAL");
        fights_the_other_person(&mut game, embattled);
        assert_eq!(asked(&seat(true), &mut game), [embattled]);
    }
}

/// The turn a war with us ends is the one before the rival denounces us or
/// attacks again, so it is asked then, once, and before anybody else.
#[test]
fn a_rival_is_asked_at_once_when_its_war_with_us_ends() {
    let mut game = table();
    // A Neutral rival, stronger claims than an Unfriendly one but for the peace.
    reads(&mut game, 3, "NEUTRAL");
    let ai = seat(true);
    // Asked before the war, so its own clock is running.
    ai.neutral_friendships_asked.borrow_mut().insert(2, 28);
    game.turn = 30;
    ai.neutral_friendships_asked.borrow_mut().insert(3, 0);
    reads(&mut game, 2, "WAR");
    game.at_war.insert((0, 2));
    assert_eq!(asked(&ai, &mut game), [3], "not while we fight");
    assert!(!ai.peace_is_new(&game, 0, 2));
    // Peace lands on a later frame of the same turn.
    game.at_war.clear();
    reads(&mut game, 2, "UNFRIENDLY");
    ai.neutral_friendships_asked.borrow_mut().insert(3, 0);
    assert_eq!(asked(&ai, &mut game), [2], "the new peace first");
    ai.neutral_friendships_asked.borrow_mut().insert(3, 30);
    assert!(asked(&ai, &mut game).is_empty(), "and once");
    game.turn = 31;
    assert!(asked(&ai, &mut game).is_empty(), "once for this peace");
    game.turn = 32;
    assert!(!ai.peace_is_new(&game, 0, 2), "it is no longer new");
    assert!(asked(&ai, &mut game).is_empty());
    // With the gene off nothing is remembered.
    let off = seat(false);
    game.at_war.insert((0, 2));
    asked(&off, &mut game);
    game.at_war.clear();
    assert!(!off.peace_is_new(&game, 0, 2));
}

/// A peace first seen on the next turn is still new, and a denouncement ends it.
#[test]
fn a_peace_seen_a_turn_late_is_asked_unless_they_denounced_us() {
    for denounced in [false, true] {
        let mut game = table();
        let ai = seat(true);
        game.at_war.insert((0, 2));
        assert!(asked(&ai, &mut game).is_empty());
        game.at_war.clear();
        game.turn += 1;
        if denounced {
            reads(&mut game, 2, "DENOUNCED");
            game.players[2].denounced_until.insert(0, 60);
            assert!(asked(&ai, &mut game).is_empty());
        } else {
            assert_eq!(asked(&ai, &mut game), [2]);
        }
    }
}

/// A person's seat answers with its own judgment, so no war of its own opens
/// the ask, and a rival that has denounced us or fights us is not asked.
#[test]
fn a_person_an_enemy_and_a_denouncer_are_not_asked() {
    let mut game = table();
    fights_the_other_person(&mut game, 2);
    let ai = seat(true);
    assert!(!ai.fights_another_person(&game, 0, 1));
    reads(&mut game, 2, "DENOUNCED");
    game.players[2].denounced_until.insert(0, 60);
    assert!(asked(&ai, &mut game).is_empty(), "they denounced us");
    game.players[2].denounced_until.clear();
    reads(&mut game, 2, "WAR");
    game.at_war.insert((0, 2));
    assert!(asked(&ai, &mut game).is_empty(), "we are at war");
}

#[test]
fn a_native_board_is_unchanged() {
    for turn in 30..60 {
        let mut off = table();
        for pid in 0..4 {
            off.players[pid].observed_diplomatic_state.clear();
        }
        off.turn = turn;
        let mut on = off.clone();
        assert_eq!(
            asked(&seat(false), &mut off),
            asked(&seat(true), &mut on),
            "no host reading, no change at {turn}"
        );
    }
}
