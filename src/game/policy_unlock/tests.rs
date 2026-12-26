use super::*;

/// A Chiefdom whose two slots were filled on turn 10.
fn full_deck(speed: GameSpeed) -> Game {
    let mut game = Game::new_full(1, 20, 14, 7_717, 300, 0, false);
    game.game_speed = speed;
    game.turn = 10;
    game.players[0].government = Some("chiefdom".to_string());
    game.players[0].civics.insert(crate::name!("code_of_laws"));
    for policy in ["discipline", "god_king"] {
        let policy = Name::new(policy);
        game.apply(0, &Action::SlotPolicy { policy }).unwrap();
    }
    game.players[0].gold = 500.0;
    game
}

fn drop_god_king() -> Action {
    Action::UnslotPolicy {
        policy: crate::name!("god_king"),
    }
}

#[cfg(any())]
fn the_price_falls_from_the_turn_after_the_last_change() {
    // `GameSpeeds.CivicUnlockMaxCost`, `PerTurnDrop` and `MinCost`, with one
    // civic of 61 known: 1%, so Online reads 50 + 4, 5 + 0 and 10 + 0.
    // `civvis-20261223T084202Z` read 50, 45, 40, 35, 30 on turns 10 to 14.
    let mut game = full_deck(GameSpeed::Online);
    assert_eq!(
        game.policy_change_cost(0),
        0.0,
        "open on the turn of the change"
    );
    let mut read = Vec::new();
    for turn in 11..=22 {
        game.turn = turn;
        read.push(game.policy_change_cost(0));
    }
    assert_eq!(
        read,
        [50.0, 45.0, 40.0, 35.0, 30.0, 25.0, 20.0, 15.0, 10.0, 10.0, 10.0, 10.0]
    );
    for (speed, first, second) in [
        (GameSpeed::Quick, 80.0, 70.0),
        (GameSpeed::Standard, 105.0, 95.0),
        (GameSpeed::Epic, 160.0, 145.0),
        (GameSpeed::Marathon, 325.0, 295.0),
    ] {
        let mut game = full_deck(speed);
        game.turn = 11;
        assert_eq!(game.policy_change_cost(0), first, "{speed:?}");
        game.turn = 12;
        assert_eq!(game.policy_change_cost(0), second, "{speed:?}");
    }
}

#[cfg(any())]
fn a_closed_deck_opens_for_the_turn_once_paid() {
    let mut game = full_deck(GameSpeed::Online);
    game.turn = 11;
    assert!(game.legal_actions(0).contains(&drop_god_king()));
    game.apply(0, &drop_god_king()).unwrap();
    assert_eq!(game.players[0].gold, 450.0);
    let policy = crate::name!("urban_planning");
    game.apply(0, &Action::SlotPolicy { policy }).unwrap();
    assert_eq!(game.players[0].gold, 450.0, "one price opens the deck");
    game.turn = 12;
    assert_eq!(
        game.policy_change_cost(0),
        50.0,
        "and starts the clock again"
    );

    game.players[0].gold = 49.0;
    let offered = game.legal_actions(0);
    assert!(!offered.iter().any(|action| matches!(
        action,
        Action::SlotPolicy { .. } | Action::UnslotPolicy { .. }
    )));
    let discipline = Action::UnslotPolicy {
        policy: crate::name!("discipline"),
    };
    assert!(game.apply(0, &discipline).is_err());
    assert_eq!(game.players[0].gold, 49.0);
    assert!(game.players[0]
        .policies
        .contains(&crate::name!("discipline")));
}

#[cfg(any())]
fn a_civic_or_an_empty_slot_opens_the_deck_for_nothing() {
    let mut game = full_deck(GameSpeed::Online);
    game.turn = 15;
    assert!(game.policy_change_cost(0) > 0.0);
    game.players[0].civics.insert(crate::name!("craftsmanship"));
    game.apply_tree_completion(0, false, "craftsmanship", true);
    assert_eq!(game.policy_change_cost(0), 0.0);
    // A free turn nobody uses does not start the price again. Two civics are
    // 3%: 63 - 5 * 6.
    game.turn = 16;
    assert_eq!(game.policy_change_cost(0), 30.0);
    game.players[0].policies.remove(&crate::name!("god_king"));
    assert_eq!(game.policy_change_cost(0), 0.0);
}

#[cfg(any())]
fn a_named_host_window_is_the_whole_answer() {
    let mut game = full_deck(GameSpeed::Online);
    game.turn = 11;
    let turn = game.turn;
    for open in [true, false] {
        game.host_policy_windows
            .insert(0, HostPolicyWindow { turn, open });
        assert_eq!(game.policy_change_cost(0), 0.0);
        assert_eq!(game.policy_deck_closed(0), !open);
        assert_eq!(game.clone().apply(0, &drop_god_king()).is_ok(), open);
    }
}

fn oligarchy() -> Action {
    Action::Government {
        government: crate::name!("oligarchy"),
    }
}

/// The full deck of turn 10 five turns later, with Political Philosophy known.
fn between_civics() -> Game {
    let mut game = full_deck(GameSpeed::Online);
    game.players[0]
        .civics
        .insert(crate::name!("political_philosophy"));
    game.turn = 15;
    game
}

#[cfg(any())]
fn a_government_changes_for_nothing_only_on_a_civics_turn() {
    let mut game = between_civics();
    game.players[0].gold = 0.0;
    assert!(!game.legal_actions(0).contains(&oligarchy()));
    assert!(game.apply(0, &oligarchy()).is_err());

    // An empty slot opens the deck and not the government.
    game.players[0].gold = 500.0;
    game.players[0].policies.remove(&crate::name!("god_king"));
    assert_eq!(game.policy_change_cost(0), 0.0);
    assert_eq!(game.government_change_cost(0), None);
    assert!(!game.legal_actions(0).contains(&oligarchy()));

    game.players[0].civics.insert(crate::name!("craftsmanship"));
    game.apply_tree_completion(0, false, "craftsmanship", true);
    assert!(game.legal_actions(0).contains(&oligarchy()));
    game.apply(0, &oligarchy()).unwrap();
    assert_eq!(game.players[0].government.as_deref(), Some("oligarchy"));
    assert_eq!(game.players[0].gold, 500.0);
    // Once a turn.
    let autocracy = Action::Government {
        government: crate::name!("autocracy"),
    };
    assert!(game.apply(0, &autocracy).is_err());
}

#[cfg(any())]
fn paying_for_the_deck_opens_the_government() {
    let mut game = between_civics();
    let price = game.policy_change_cost(0);
    assert!(price > 0.0);
    assert_eq!(game.government_change_cost(0), Some(price));
    assert!(!game.government_is_free_to_change(0));
    let mut cards_first = game.clone();
    game.apply(0, &oligarchy()).unwrap();
    assert_eq!(game.players[0].gold, 500.0 - price);

    cards_first.apply(0, &drop_god_king()).unwrap();
    assert_eq!(cards_first.government_change_cost(0), Some(0.0));
    cards_first.apply(0, &oligarchy()).unwrap();
    assert_eq!(
        cards_first.players[0].gold,
        500.0 - price,
        "one price for both"
    );
}

#[cfg(any())]
fn a_new_policy_slot_opens_the_government() {
    let mut game = between_civics();
    game.note_wonder_slots(0, crate::name!("petra"));
    assert_ne!(game.government_change_cost(0), Some(0.0));
    game.note_wonder_slots(0, crate::name!("alhambra"));
    assert_eq!(game.government_change_cost(0), Some(0.0));
    game.turn = 16;
    assert_ne!(game.government_change_cost(0), Some(0.0));

    let effect = CongressEffect {
        resolution: "world_ideology".to_string(),
        outcome: "A".to_string(),
        target: "chiefdom".to_string(),
        expires: 16,
    };
    game.active_congress_effects.push(effect);
    game.expire_congress_effects();
    assert_eq!(game.government_change_cost(0), Some(0.0));
}
