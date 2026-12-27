use super::*;
use serde_json::json;

fn game_with_capitals(players: usize, seed: u64, max_turns: u32) -> Game {
    let mut game = Game::new_full(players, 26, 16, seed, max_turns, 0, false);
    for pid in 0..players {
        let position = game
            .player_unit_ids(pid)
            .into_iter()
            .find_map(|unit| {
                let unit = &game.units[&unit];
                (unit.kind == "settler").then_some(unit.pos)
            })
            .unwrap();
        game.found_city_for(pid, position, None);
    }
    game
}

fn rules_with_runtime_modifier() -> Rules {
    // Merged into the imported catalog rather than replacing it: the shipped
    // ruleset attaches imported bundles by name and will not build without them.
    let files = Rules::shipped_values_with(json!({
        "congress_public_works": {
            "effects": {"builder_production_pct": 25}
        }
    }));
    Rules::from_values(files).unwrap()
}

fn install_runtime_modifier(game: &mut Game) {
    let modifiers = rules_with_runtime_modifier().modifiers.clone();
    game.edit_rules().modifiers = modifiers;
}

#[test]
fn an_attachment_reaches_engine_consumers_and_detaches_cleanly() {
    let mut game = game_with_capitals(2, 86_001, 80);
    install_runtime_modifier(&mut game);
    let city = game.player_city_ids(0)[0];
    let builder = Item::Unit {
        unit: crate::name!("builder"),
    };
    let baseline = game.item_prod_mult(0, city, Some(&builder));

    assert!(game
        .attach_modifier_to_player(0, "congress_public_works")
        .unwrap());
    assert_eq!(
        game.player_modifier_effect(0, "builder_production_pct"),
        25.0
    );
    assert_eq!(
        game.policy_effect(0, crate::name!("builder_production_pct")),
        25.0
    );
    assert_eq!(
        game.item_prod_mult(0, city, Some(&builder)),
        baseline + 0.25
    );
    assert!(game.players[1].attached_modifiers.is_empty());

    // Modifier identity is stable: applying one resolution twice does
    // not stack it, and expiry removes exactly the original target.
    assert!(!game
        .attach_modifier_to_player(0, "congress_public_works")
        .unwrap());
    assert!(game.detach_modifier_from_player(0, "congress_public_works"));
    assert_eq!(game.item_prod_mult(0, city, Some(&builder)), baseline);
    assert!(game
        .attach_modifier_to_player(0, "missing")
        .unwrap_err()
        .contains("unknown modifier"));
}

#[test]
fn runtime_modifier_attachments_survive_save_round_trip() {
    let mut game = game_with_capitals(2, 86_003, 80);
    install_runtime_modifier(&mut game);
    game.attach_modifier_to_player(0, "congress_public_works")
        .unwrap();

    let restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    assert!(restored.players[0]
        .attached_modifiers
        .iter()
        .any(|name| name.as_str() == "congress_public_works"));
    assert!(restored.players[1].attached_modifiers.is_empty());
}

#[test]
fn conditional_collections_follow_player_state_without_leaking_scope() {
    let mut game = game_with_capitals(2, 86_004, 80);
    let city = game.player_city_ids(0)[0];
    let files = Rules::shipped_values_with(json!({
        "democracy_cities": {
            "collection": "player_cities",
            "requirements": {"all": [{"government": "democracy"}]},
            "effects": {"city_production": 7}
        },
        "democracy_units": {
            "collection": "player_units",
            "requirements": {"all": [{"government": "democracy"}]},
            "effects": {"infantry_production_pct": 11}
        },
        "democracy_player": {
            "requirements": {"all": [{"government": "democracy"}]},
            "effects": {"city_gold": 3}
        }
    }));
    game.edit_rules().modifiers = Rules::from_values(files).unwrap().modifiers.clone();
    for modifier in ["democracy_cities", "democracy_units", "democracy_player"] {
        game.attach_modifier_to_player(0, modifier).unwrap();
    }

    // Requirements are live facts, not an attach-time snapshot. Before the
    // government exists none of the three bundles contributes.
    assert_eq!(game.player_modifier_effect(0, "city_gold"), 0.0);
    assert_eq!(game.policy_effect(0, crate::name!("city_production")), 0.0);

    game.players[0].government = Some("democracy".to_string());
    assert_eq!(game.player_modifier_effect(0, "city_gold"), 3.0);
    assert_eq!(game.policy_effect(0, crate::name!("city_production")), 7.0);
    assert_eq!(game.player_modifier_effect(0, "city_production"), 0.0);

    let warrior = Item::Unit {
        unit: crate::name!("warrior"),
    };
    let baseline = {
        game.players[0].government = Some("oligarchy".to_string());
        game.item_prod_mult(0, city, Some(&warrior))
    };
    game.players[0].government = Some("democracy".to_string());
    let before = game.item_prod_mult(0, city, Some(&warrior));
    assert!(
        (before - baseline - 0.11).abs() < 1e-9,
        "unit collection was not applied: {before}"
    );

    game.players[0].government = Some("oligarchy".to_string());
    assert_eq!(game.player_modifier_effect(0, "city_gold"), 0.0);
    assert_eq!(game.policy_effect(0, crate::name!("city_production")), 0.0);
    let after = game.item_prod_mult(0, city, Some(&warrior));
    assert!(
        (after - baseline).abs() < 1e-9,
        "conditional unit modifier leaked: {after}"
    );
}

#[test]
fn an_attachment_opens_only_the_effects_it_carries() {
    let mut game = game_with_capitals(2, 86_004, 80);
    let files = Rules::shipped_values_with(json!({
        "congress_temples": {
            "building_yields": {"palace": {"faith": 3}},
            "abilities": ["knarr"]
        },
        "card_bound": {
            "effects": {"builder_production_pct": 25},
            "requirements": {"any": [{"policy": "urban_planning"}]}
        }
    }));
    game.edit_rules().modifiers = Rules::from_values(files).unwrap().modifiers.clone();
    let city = game.player_city_ids(0)[0];
    let palace = |game: &Game| game.building_modifier_yields(&game.cities[&city], "palace");
    let opaque = |game: &Game| {
        let trace = game.trace_policy_reads(0);
        trace.finish().is_opaque()
    };
    let plain = palace(&game);

    // A bundle that names neither leaves both answers to the index.
    game.attach_modifier_to_player(0, "rhai5").unwrap();
    assert_eq!(palace(&game).faith, plain.faith);
    assert!(!game.modifier_grants_ability(0, "knarr"));
    assert!(!opaque(&game));
    assert_eq!(game.policy_effect(0, "upgrade_gold_discount_pct"), 45.0);

    game.attach_modifier_to_player(0, "congress_temples")
        .unwrap();
    assert_eq!(palace(&game).faith, plain.faith + 3.0);
    assert!(game.modifier_grants_ability(0, "knarr"));
    assert!(!opaque(&game));

    // One that requires a card is matched against the deck by name.
    game.attach_modifier_to_player(0, "card_bound").unwrap();
    assert!(opaque(&game));
    assert_eq!(game.policy_effect(0, "builder_production_pct"), 0.0);
    game.players[0]
        .policies
        .insert(crate::name!("urban_planning"));
    assert_eq!(game.policy_effect(0, "builder_production_pct"), 25.0);
}

/// The shipped bundles and these, each worth its amount of one effect.
fn rules_with_bundles(bundles: &[(&str, f64)]) -> Rules {
    let mut added = serde_json::Map::new();
    for &(name, worth) in bundles {
        added.insert(
            name.to_string(),
            json!({"effects": {"builder_production_pct": worth}}),
        );
    }
    Rules::from_values(Rules::shipped_values_with(added.into())).unwrap()
}

#[test]
fn a_seats_bundles_are_kept_added_and_saved_in_the_order_of_their_text() {
    // A name's number follows the order names were first met. These three
    // are met last name first, here and nowhere else in the tests.
    let met = [
        "zz_order_bundle_86005",
        "mm_order_bundle_86005",
        "aa_order_bundle_86005",
    ]
    .map(crate::name::Name::new);
    assert!(
        met[0].id() < met[1].id() && met[1].id() < met[2].id(),
        "the test needs them met in this order"
    );

    // Worth amounts whose sum depends on the order they are added in:
    // by text it is (1e16 - 1e16) + 1, by number (1 - 1e16) + 1e16, which
    // is nothing, because 1 is lost beside 1e16.
    let mut game = game_with_capitals(2, 86_005, 80);
    game.edit_rules().modifiers = rules_with_bundles(&[
        ("aa_order_bundle_86005", 1e16),
        ("mm_order_bundle_86005", -1e16),
        ("zz_order_bundle_86005", 1.0),
    ])
    .modifiers
    .clone();
    for name in met {
        assert!(game.attach_modifier_to_player(0, name.as_str()).unwrap());
    }

    let held: Vec<&str> = game.players[0]
        .attached_modifiers
        .iter()
        .map(|name| name.as_str())
        .collect();
    let by_text = [
        "aa_order_bundle_86005",
        "mm_order_bundle_86005",
        "zz_order_bundle_86005",
    ];
    assert_eq!(held, by_text);
    assert_eq!(
        game.policy_effect(0, crate::name!("builder_production_pct")),
        1.0
    );
    assert_eq!(
        game.player_modifier_effect(0, "builder_production_pct"),
        1.0
    );

    let saved = serde_json::to_value(&game.players[0]).unwrap();
    assert_eq!(saved["attached_modifiers"], json!(by_text));
    let restored: Player = serde_json::from_value(saved).unwrap();
    assert!(restored.attached_modifiers == game.players[0].attached_modifiers);
}

#[test]
fn a_bundle_found_by_name_is_the_one_its_text_finds() {
    let mut game = game_with_capitals(2, 86_006, 80);
    game.edit_rules().modifiers = rules_with_bundles(&[("lookup_bundle_86006", 0.25)])
        .modifiers
        .clone();
    let names: Vec<String> = game
        .rules
        .modifiers
        .keys()
        .map(|name| name.as_str().to_string())
        .collect();
    assert!(names.len() > 1, "the shipped bundles are in the table too");
    for text in &names {
        let by_text = game.rules.modifiers.get(text).map(std::ptr::from_ref);
        let by_name = game
            .rules
            .modifiers
            .get_interned(crate::name::Name::new(text))
            .map(std::ptr::from_ref);
        assert!(by_text.is_some(), "{text}");
        assert_eq!(by_text, by_name, "{text}");
    }

    // A bundle the seat still carries after the table that held it is
    // replaced counts for nothing, by name as it did by text.
    game.attach_modifier_to_player(0, "lookup_bundle_86006")
        .unwrap();
    assert_eq!(
        game.policy_effect(0, crate::name!("builder_production_pct")),
        0.25
    );
    install_runtime_modifier(&mut game);
    assert_eq!(game.players[0].attached_modifiers.len(), 1);
    assert_eq!(
        game.policy_effect(0, crate::name!("builder_production_pct")),
        0.0
    );
}

#[test]
fn only_the_seat_that_carries_a_bundle_can_lose_it() {
    let mut game = game_with_capitals(2, 86_007, 80);
    install_runtime_modifier(&mut game);
    game.attach_modifier_to_player(0, "congress_public_works")
        .unwrap();
    assert!(!game.detach_modifier_from_player(0, "a_bundle_no_rules_ever_named_86007"));
    assert!(!game.detach_modifier_from_player(1, "congress_public_works"));
    assert!(!game.detach_modifier_from_player(9, "congress_public_works"));
    assert_eq!(game.players[0].attached_modifiers.len(), 1);
    assert!(game.detach_modifier_from_player(0, "congress_public_works"));
    assert!(game.players[0].attached_modifiers.is_empty());
}
