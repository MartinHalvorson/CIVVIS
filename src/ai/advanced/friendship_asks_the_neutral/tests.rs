use super::super::test_support::opt_in_off_in_both_controllers;
use super::*;

#[test]
fn friendship_asks_the_neutral_is_opt_in() {
    opt_in_off_in_both_controllers("friendship-asks-the-neutral", |ai| {
        ai.friendship_asks_the_neutral
    });
}

/// Three majors in contact, each with a capital, on a turn the three-turn
/// cadence does not ask on.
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
    game.turn = 31;
    game.players[0].gold = 0.0;
    game
}

fn reads(game: &mut Game, rival: usize, state: &str) {
    game.players[rival]
        .observed_diplomatic_state
        .insert(0, state.to_string());
}

fn seat(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_befriend_the_strongest();
    ai.enable_delegations_reach_every_rival();
    if gene {
        ai.enable_friendship_asks_the_neutral();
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

#[test]
fn a_neutral_rival_is_asked_off_the_cadence_and_only_with_the_gene() {
    let mut game = three_majors();
    reads(&mut game, 1, "NEUTRAL");
    reads(&mut game, 2, "UNFRIENDLY");
    for turn in 30..33 {
        game.turn = turn;
        assert!(asked(&seat(false), &mut game).is_empty(), "off at {turn}");
        assert_eq!(asked(&seat(true), &mut game), [1], "on at {turn}");
    }
    reads(&mut game, 1, "UNFRIENDLY");
    assert!(
        asked(&seat(true), &mut game).is_empty(),
        "an Unfriendly rival is not asked"
    );
}

#[test]
fn a_neutral_rival_is_asked_before_a_friendly_one_and_once_a_spell() {
    let mut game = three_majors();
    game.turn = 30;
    reads(&mut game, 1, "NEUTRAL");
    reads(&mut game, 2, "FRIENDLY");
    let ai = seat(true);
    assert_eq!(asked(&ai, &mut game), [1]);
    assert_eq!(asked(&ai, &mut game), [2], "the next frame asks the friend");
    reads(&mut game, 2, "UNFRIENDLY");
    game.turn = 33;
    assert!(asked(&ai, &mut game).is_empty(), "asked already");
    // The refused Neutral ask does not hold back a Friendly rival's.
    reads(&mut game, 1, "FRIENDLY");
    assert_eq!(asked(&ai, &mut game), [1]);
    reads(&mut game, 1, "NEUTRAL");
    game.turn = 30 + game.standard_duration(NEUTRAL_FRIENDSHIP_RETRY);
    assert_eq!(asked(&ai, &mut game), [1], "a later spell is asked again");
}

#[test]
fn our_delegation_goes_first_when_we_can_pay_for_it() {
    let mut game = three_majors();
    reads(&mut game, 1, "NEUTRAL");
    game.players[0].gold = game.diplomatic_mission_gold(DELEGATION_GOLD);
    let mut ai = seat(true);
    assert!(asked(&ai, &mut game).is_empty(), "the mission goes first");
    let mission = Action::SendDelegation { player: 1 };
    ai.record_mission_ask(&game, &mission);
    assert_eq!(asked(&ai, &mut game), [1], "the next frame asks");
}

/// A friend of twenty turns is asked again on the turn its friendship ends,
/// with the Gold for a Delegation in hand.
#[test]
fn a_pact_that_has_just_run_out_does_not_wait_for_our_delegation() {
    let mut game = three_majors();
    reads(&mut game, 1, "NEUTRAL");
    game.players[0].gold = 500.0;
    let ai = seat(true);
    assert!(ai.mission_goes_first(&game, 0, 1));
    assert!(ai.neutral_friendship_wait(&game, 0, 1, false).is_some());
    assert_eq!(ai.neutral_friendship_wait(&game, 0, 1, true), None);
    // One ask a spell, as before.
    ai.neutral_friendships_asked
        .borrow_mut()
        .insert(1, game.turn - 1);
    assert!(ai.neutral_friendship_wait(&game, 0, 1, true).is_some());
}

#[test]
fn mission_priority_tracks_game_speed_and_diplomatic_service() {
    use crate::setup::GameSpeed;

    for (speed, delegation, embassy) in [
        (GameSpeed::Online, 10.0, 25.0),
        (GameSpeed::Quick, 15.0, 30.0),
        (GameSpeed::Standard, 25.0, 50.0),
        (GameSpeed::Epic, 35.0, 75.0),
    ] {
        let mut game = three_majors();
        game.game_speed = speed;
        reads(&mut game, 1, "NEUTRAL");
        for (service, price) in [(false, delegation), (true, embassy)] {
            if service {
                game.players[0]
                    .civics
                    .insert(crate::name!("diplomatic_service"));
            }
            game.players[0].gold = price - 1.0;
            assert_eq!(
                asked(&seat(true), &mut game),
                [1],
                "{speed:?} below {price}"
            );
            game.players[0].gold = price;
            assert!(
                asked(&seat(true), &mut game).is_empty(),
                "{speed:?} at {price}"
            );
        }
    }
}

#[test]
fn every_other_gate_still_stands() {
    let mut game = three_majors();
    reads(&mut game, 1, "NEUTRAL");
    game.players[1].denounced_until.insert(0, 60);
    assert!(
        asked(&seat(true), &mut game).is_empty(),
        "they denounced us"
    );
}

#[test]
fn a_native_board_is_unchanged() {
    for turn in 30..33 {
        let mut off = three_majors();
        off.turn = turn;
        let mut on = off.clone();
        assert_eq!(
            asked(&seat(false), &mut off),
            asked(&seat(true), &mut on),
            "no host reading, no change at {turn}"
        );
    }
}

/// The live bridge's Gold gift goes out before the friendship ask, and our
/// Delegation before both; each is remembered so neither is waited for twice.
#[test]
fn a_neutral_rival_waits_for_the_gift_the_bridge_expects() {
    let mut game = three_majors();
    let ai = seat(true);
    reads(&mut game, 1, "NEUTRAL");
    assert!(!ai.mission_goes_first(&game, 0, 1), "no Gold for a mission");
    ai.expect_friend_gift(Some(1));
    assert!(asked(&ai, &mut game).is_empty());
    ai.expect_friend_gift(Some(2));
    assert_eq!(asked(&ai, &mut game), vec![1], "only that rival waits");

    assert!(!ai.friend_gift_sent_lately(4, 31));
    ai.note_friend_gift(4, 31);
    assert!(ai.friend_gift_sent_lately(4, 60));
    assert!(!ai.friend_gift_sent_lately(4, 61));
    assert!(!ai.friend_gift_sent_lately(5, 31));
}
