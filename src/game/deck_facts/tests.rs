use super::*;
use crate::name::Name;
use std::borrow::Cow;

fn game() -> Game {
    let seed = crate::rng::fixture_seed("DECKFACTS", 9_908);
    Game::new_full(2, 24, 16, seed, 120, 0, false)
}

fn legacy_card(game: &Game) -> Name {
    let (&card, _) = game
        .rules
        .policies
        .iter()
        .find(|(_, spec)| spec.legacy_effects.is_some())
        .expect("a government leaves a card");
    card
}

/// The stamp the kept one stands for.
fn read_again(game: &Game, pid: usize) -> u64 {
    settings_of(&game.players[pid])
}

#[test]
fn every_way_to_write_a_player_is_noticed() {
    let mut game = game();
    let bare = game.own_settings_stamp(0);
    let other = game.own_settings_stamp(1);
    assert_eq!(bare, read_again(&game, 0));

    game.players[0].policies.insert(crate::name!("discipline"));
    let slotted = game.own_settings_stamp(0);
    assert_ne!(slotted, bare);
    assert_eq!(slotted, read_again(&game, 0));

    game.players.mutate_policies_only(0, |cards| {
        cards.remove(&crate::name!("discipline"));
    });
    assert_eq!(game.own_settings_stamp(0), bare);

    game.players.get_mut(0).unwrap().citizen_food_bias = 0.5;
    assert_eq!(game.own_settings_stamp(0), read_again(&game, 0));
    assert_ne!(game.own_settings_stamp(0), bare);

    for player in game.players.iter_mut() {
        player.policies.insert(crate::name!("survey"));
    }
    assert_eq!(game.own_settings_stamp(0), read_again(&game, 0));
    assert_ne!(game.own_settings_stamp(1), other);

    let blank = game.players[1].clone();
    game.players.replace(0, blank);
    assert_eq!(game.own_settings_stamp(0), read_again(&game, 0));
    assert_eq!(game.own_settings_stamp(game.players.len()), 0);
}

#[test]
fn a_legacy_card_is_found_the_moment_it_is_slotted() {
    let mut game = game();
    let card = legacy_card(&game);
    game.players[0].government = Some("chiefdom".to_string());
    let kept = |game: &Game| serde_json::to_value(game.gov_effects(0)).unwrap();
    game.players[0].policies.insert(crate::name!("discipline"));
    let without = kept(&game);
    assert!(!game.deck_fact(0).holds_legacy);
    assert!(matches!(game.gov_effects(0), Cow::Borrowed(_)));

    let with = game.with_toggled_policy(0, card, false, kept);
    assert_ne!(with, without);
    assert_eq!(kept(&game), without);

    game.players[0].policies.insert(card);
    assert!(game.deck_fact(0).holds_legacy);
    assert!(!game.deck_fact(1).holds_legacy);
    assert_eq!(kept(&game), with);
    assert!(matches!(game.gov_effects(0), Cow::Owned(_)));

    // Another ruleset may leave no such cards.
    let rules = game.edit_rules();
    rules.policies.get_mut(card).unwrap().legacy_effects = None;
    assert!(!game.deck_fact(0).holds_legacy);
    assert_eq!(kept(&game), without);
}

#[test]
fn a_copy_of_a_game_reads_its_own_players() {
    let mut game = game();
    let bare = game.own_settings_stamp(0);
    let mut ahead = game.clone();
    ahead.players[0].policies.insert(crate::name!("discipline"));
    assert_ne!(ahead.own_settings_stamp(0), bare);
    assert_eq!(game.own_settings_stamp(0), bare);
    game.players[0].policies.insert(crate::name!("survey"));
    assert_eq!(game.own_settings_stamp(0), read_again(&game, 0));
    assert_eq!(ahead.own_settings_stamp(0), read_again(&ahead, 0));
}
