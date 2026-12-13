//! Credit the Inspiration at the price and in the age in which it was earned.
use super::*;

fn board() -> Game {
    let mut game = Game::new_full(2, 24, 16, 730_101, 250, 0, false);
    game.players[0].civ = "Rome".into();
    game.game_speed = crate::setup::GameSpeed::Online;
    game.world_era = 0;
    game.players[0]
        .civics
        .insert(crate::name!("defensive_tactics"));
    game
}

#[test]
fn the_same_inspiration_funds_tourism_then_the_civic_across_a_save_and_era_change() {
    let node = crate::name!("feudalism");
    let mut game = board();
    game.players[0].culture_lifetime = 34.0;
    assert_eq!(game.civic_cost("feudalism"), 180.0);
    game.grant_civic_inspiration(0, node);
    assert_eq!(game.players[0].culture_lifetime, 106.0);
    assert_eq!(game.players[0].banked_inspirations[&node], 72.0);
    assert_eq!(game.players[0].civic_progress, 0.0);
    assert!(game.players[1].banked_inspirations.is_empty());

    let mut later: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    later.world_era = 3;
    assert_eq!(later.civic_cost("feudalism"), 120.0);
    later.players[0].civic_overflow = 1.25;
    later.grant_civic_inspiration(0, node);
    later.apply(0, &Action::Civic { civic: node }).unwrap();
    later.grant_civic_inspiration(0, node);
    assert_eq!(later.players[0].civic_progress, 73.25);
    assert_eq!(later.players[0].civic_overflow, 0.0);
    assert_eq!(later.players[0].culture_lifetime, 106.0);
    assert!(later.players[0].banked_inspirations.is_empty());
}

#[test]
fn pen_brush_and_voice_adds_ten_points_when_earned_and_stacks_with_dynastic_cycle() {
    let node = crate::name!("feudalism");
    for (age, civ, amount) in [
        ("normal", "Rome", 60.0),
        ("dark", "Rome", 60.0),
        ("golden", "Rome", 75.0),
        ("heroic", "China", 90.0),
    ] {
        let mut game = board();
        game.world_era = 2;
        game.players[0].age = age.into();
        game.players[0].civ = civ.into();
        game.players[0]
            .dedications
            .insert("pen_brush_and_voice".into());
        assert_eq!(
            game.node_boost_frac(0, "writing", true),
            if civ == "China" { 0.5 } else { 0.4 }
        );
        let mut active = game.clone();
        active.do_civic(0, "feudalism").unwrap();
        active.grant_civic_inspiration(0, node);
        assert_eq!(active.players[0].civic_progress, amount);
        assert_eq!(active.players[0].culture_lifetime, amount);
        assert!(active.players[0].banked_inspirations.is_empty());

        game.grant_civic_inspiration(0, node);
        game.players[0].dedications.clear();
        game.world_era = 3;
        game.do_civic(0, "feudalism").unwrap();
        assert_eq!(game.players[0].civic_progress, amount);
        assert_eq!(game.players[0].culture_lifetime, amount);
    }
}

#[test]
fn a_free_civic_spends_a_random_inspiration_even_if_never_selected() {
    let mut game = board();
    let node = crate::name!("feudalism");
    game.players[0]
        .civics
        .extend(game.rules.civics.keys().copied().filter(|n| *n != node));
    game.grant_random_boosts(0, 1, false);
    assert_eq!(game.players[0].banked_inspirations[&node], 72.0);
    game.complete_random_nodes(0, 1, false);
    assert!(game.players[0].civics.contains(&node));
    game.grant_civic_inspiration(0, node);
    assert_eq!(game.players[0].culture_lifetime, 72.0);
    assert!(game.players[0].banked_inspirations.is_empty());
}

#[test]
fn legacy_flags_use_the_current_price_but_an_explicit_zero_survives_selection() {
    let mut game = board();
    let node = crate::name!("feudalism");
    game.players[0].boosted_civics.insert(node);
    let save = serde_json::to_string(&game).unwrap();
    assert!(!save.contains("banked_inspirations"));
    let mut restored: Game = serde_json::from_str(&save).unwrap();
    restored.do_civic(0, "feudalism").unwrap();
    assert_eq!(restored.players[0].civic_progress, 72.0);
    for credit in [0.0, 61.25] {
        let mut mirror = game.clone();
        mirror.players[0].banked_inspirations.insert(node, credit);
        mirror.do_civic(0, "feudalism").unwrap();
        assert_eq!(mirror.players[0].civic_progress, credit);
    }
}
