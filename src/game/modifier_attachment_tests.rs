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

#[cfg(any())]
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

#[cfg(any())]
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

#[cfg(any())]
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

#[cfg(any())]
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

#[cfg(any())]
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

#[cfg(any())]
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

#[cfg(any())]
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

/// The shipped bundles and five more: four that name effects of every
/// family, some of them shared and one of them nothing, and one that names
/// seventy effects of its own, so that a bundle's bits fill more than a word.
fn rules_for_the_bundle_index() -> Rules {
    let many: serde_json::Map<String, serde_json::Value> = (0..70)
        .map(|at| (format!("index_many_86008_{at:02}"), json!(at + 1)))
        .collect();
    Rules::from_values(Rules::shipped_values_with(json!({
        "index_bundle_many_86008": {"effects": many},
        "index_bundle_yields_86008": {
            "building_yields": {"palace": {"faith": 3}},
            "effects": {"builder_production_pct": 10}
        },
        "index_bundle_abilities_86008": {
            "abilities": ["knarr"],
            "unit_purchase_discount_pct": {"warrior": 20},
            "effects": {"builder_production_pct": 5, "index_effect_86008": 1}
        },
        "index_bundle_near_86008": {
            "effects": {"grant_abilit": 1, "grant_ability": 1, "unit_purchase_discount_pc:x": 1}
        },
        "index_bundle_empty_86008": {}
    })))
    .unwrap()
}

#[cfg(any())]
fn the_bundle_index_says_what_each_bundles_own_table_says() {
    use crate::rules::EffectFamily;
    let rules = rules_for_the_bundle_index();
    let index = rules.bundle_index();
    let mut effects: BTreeSet<&str> = rules
        .modifiers
        .values()
        .flat_map(|bundle| bundle.effects.keys())
        .map(String::as_str)
        .collect();
    assert!(
        effects.len() > 128,
        "more effects than two words of bits hold"
    );
    // Effects no bundle names: before the first, after the last, and one that
    // only begins like a family.
    effects.extend([
        "",
        "an_effect_no_bundle_names_86008",
        "grant_ability:",
        "zzzz_86008",
    ]);

    let (mut named, mut families) = (0, 0);
    for (bundle, (name, spec)) in rules.modifiers.iter().enumerate() {
        assert_eq!(rules.modifiers.position_of(*name), Some(bundle));
        for &effect in &effects {
            let own = spec.effects.contains_key(effect);
            let by_text = index
                .effect(effect)
                .is_some_and(|at| index.names(bundle, at));
            let by_name = index
                .effect(crate::name::Name::new(effect))
                .is_some_and(|at| index.names(bundle, at));
            assert_eq!(by_text, own, "{name} {effect}");
            assert_eq!(by_name, own, "{name} {effect}");
            named += usize::from(own);
        }
        for family in EffectFamily::ALL {
            let own = spec
                .effects
                .keys()
                .any(|key| key.starts_with(family.prefix()));
            assert_eq!(index.names_family(bundle, family), own, "{name} {family:?}");
            families += usize::from(own);
        }
    }
    assert!(named > 100 && families >= 2, "{named} {families}");
    // An ability is found where its key is, and only one that is granted.
    let key = crate::rules::grant_ability_effect_key("knarr");
    assert!(index.ability("knarr").is_some());
    assert_eq!(index.ability("knarr"), index.effect(key.as_str()));
    for other in ["", "knar", "knarrs", "mana", key.as_str()] {
        assert_eq!(index.ability(other), None, "{other}");
    }
    // The last of the seventy is named by its bundle and by no other.
    let last = index.effect("index_many_86008_69").unwrap();
    let holders: Vec<&str> = rules
        .modifiers
        .keys()
        .enumerate()
        .filter(|&(bundle, _)| index.names(bundle, last))
        .map(|(_, name)| name.as_str())
        .collect();
    assert_eq!(holders, ["index_bundle_many_86008"]);
    // A family is named when one of the bundles names it: both by these
    // rules, and by the shipped ones only what the shipped bundles name.
    let shipped = Rules::from_values(Rules::shipped_values_with(json!({}))).unwrap();
    for (rules, all) in [(&rules, true), (&shipped, false)] {
        let index = rules.bundle_index();
        let named = EffectFamily::ALL.map(|family| {
            let mut bundles = 0..rules.modifiers.len();
            let own = bundles.any(|bundle| index.names_family(bundle, family));
            assert_eq!(index.family_is_named(family), own, "{family:?}");
            own
        });
        assert_eq!(named == [true; 2], all, "{named:?}");
    }
    // A bundle past the table names nothing.
    let past = rules.modifiers.len();
    assert!(!index.names(past, 0));
    assert!(!index.names_family(past, EffectFamily::UnitPurchase));
}

#[cfg(any())]
fn a_seat_is_asked_about_its_own_bundles_of_its_own_rules() {
    let mut game = game_with_capitals(2, 86_009, 80);
    game.edit_rules().modifiers = rules_for_the_bundle_index().modifiers.clone();
    let palace_faith_of = |game: &Game, pid: usize| {
        let city = &game.cities[&game.player_city_ids(pid)[0]];
        game.building_modifier_yields(city, "palace").faith
    };
    let palace_faith = |game: &Game| palace_faith_of(game, 0);
    let plain = palace_faith(&game);
    let plain_of_the_other = palace_faith_of(&game, 1);
    let discount = |game: &Game, pid: usize| {
        let city = &game.cities[&game.player_city_ids(pid)[0]];
        game.unit_purchase_modifier_discount(city, "warrior")
    };
    let plain_discount = discount(&game, 0);

    // The bundles are in the rules and on nobody: no seat is answered by them.
    for pid in 0..2 {
        assert_eq!(game.policy_effect(pid, "index_effect_86008"), 0.0);
        assert!(!game.modifier_grants_ability(pid, "knarr"));
    }

    // The near bundle names no family: its keys only begin like one.
    game.attach_modifier_to_player(0, "index_bundle_near_86008")
        .unwrap();
    game.attach_modifier_to_player(0, "index_bundle_empty_86008")
        .unwrap();
    assert!(!game.modifier_grants_ability(0, "knarr"));
    assert_eq!(palace_faith(&game), plain);
    assert_eq!(discount(&game, 0), plain_discount);
    assert_eq!(game.policy_effect(0, "grant_ability"), 1.0);

    // Seat 1 carries the abilities bundle: seat 0 is not answered by it.
    game.attach_modifier_to_player(1, "index_bundle_abilities_86008")
        .unwrap();
    assert!(game.modifier_grants_ability(1, "knarr"));
    assert!(!game.modifier_grants_ability(1, "mana"));
    assert!(!game.modifier_grants_ability(0, "knarr"));
    assert_eq!(game.policy_effect(1, "index_effect_86008"), 1.0);
    assert_eq!(
        game.policy_effect(1, crate::name::Name::new("index_effect_86008")),
        1.0
    );
    assert_eq!(game.policy_effect(0, "index_effect_86008"), 0.0);
    assert_ne!(discount(&game, 1), plain_discount);
    assert_eq!(discount(&game, 0), plain_discount);

    game.attach_modifier_to_player(0, "index_bundle_yields_86008")
        .unwrap();
    assert_eq!(palace_faith(&game), plain + 3.0);

    // A copy of the game gives the abilities bundle's name to other effects.
    // The copy is answered by its own rules, and the first game by its own.
    let mut copy = game.clone();
    let mut swapped = rules_for_the_bundle_index().modifiers.clone();
    let yields = swapped["index_bundle_yields_86008"].clone();
    swapped.insert("index_bundle_abilities_86008".to_string(), yields);
    copy.edit_rules().modifiers = swapped;
    assert!(!copy.modifier_grants_ability(1, "knarr"));
    assert_eq!(copy.policy_effect(1, "index_effect_86008"), 0.0);
    assert_eq!(copy.policy_effect(1, "builder_production_pct"), 10.0);
    assert_eq!(palace_faith_of(&copy, 1), plain_of_the_other + 3.0);
    assert_eq!(palace_faith_of(&game, 1), plain_of_the_other);
    assert!(game.modifier_grants_ability(1, "knarr"));
    assert_eq!(game.policy_effect(1, "index_effect_86008"), 1.0);
    assert_eq!(game.policy_effect(1, "builder_production_pct"), 5.0);
}

/// A seat that carries bundles which say nothing of sight sees as one that
/// carries none, and is not held to a look unit by unit for them. One that
/// speaks of it is heard, and is not heard any more once it is gone.
#[cfg(any())]
fn only_a_bundle_that_speaks_of_sight_changes_how_a_seat_looks() {
    let mut game = game_with_capitals(2, 86_010, 80);
    let files = Rules::shipped_values_with(json!({
        "silent_86010": {"effects": {"upgrade_gold_discount_pct": 45}},
        "lookouts_86010": {"collection": "player_units", "effects": {"sight": 2}},
        "seat_sight_86010": {"effects": {"sight": 2}}
    }));
    game.edit_rules().modifiers = Rules::from_values(files).unwrap().modifiers.clone();
    let warrior = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "warrior")
        .unwrap();
    let look = |game: &mut Game| -> (bool, i32, BTreeSet<Pos>) {
        game.refresh_player_visibility(0);
        let seen = game.player_visibility(0);
        let tiles = game.map.tiles.keys().copied();
        let seen = tiles.filter(|pos| seen.contains(pos)).collect();
        let told = game.player_has_unit_sight_modifiers(0);
        (told, game.unit_sight(warrior), seen)
    };

    let plain = look(&mut game);
    assert!(!plain.0 && !plain.2.is_empty());
    for _ in 0..2 {
        game.attach_modifier_to_player(0, "silent_86010").unwrap();
        assert_eq!(look(&mut game), plain, "a bundle of discounts");
        // The look before was kept: the next must not be answered by it.
        game.attach_modifier_to_player(0, "lookouts_86010").unwrap();
        let further = look(&mut game);
        assert!(further.0);
        assert_eq!(further.1, plain.1 + 2);
        assert!(further.2.is_superset(&plain.2) && further.2.len() > plain.2.len());
        // Nor this one, by the further look, with the other bundle still held.
        assert!(game.detach_modifier_from_player(0, "lookouts_86010"));
        assert_eq!(look(&mut game), plain, "the lookouts are gone");
    }
    // The other seat is told nothing by any of them.
    game.attach_modifier_to_player(0, "lookouts_86010").unwrap();
    assert!(!game.player_has_unit_sight_modifiers(1));
    assert!(game.detach_modifier_from_player(0, "lookouts_86010"));
    // Sight given to the seat is no unit's.
    game.attach_modifier_to_player(0, "seat_sight_86010")
        .unwrap();
    let seat = look(&mut game);
    assert_eq!((seat.1, seat.2), (plain.1, plain.2));
}

/// The league's Discipline shows a Recon unit one ring more, and Leif Erikson a
/// ship. No unit moves here: what is kept of a seat's sight has to go all the
/// same, both when the card goes in and when it comes out.
#[cfg(any())]
fn what_a_seat_sees_follows_a_card_while_its_units_stand_still() {
    let mut game = Game::new_with(GameOptions {
        base_ruleset: crate::setup::BaseRuleset::Bbg,
        barbarians: false,
        ..GameOptions::new(2, 40, 26, 86_012, 80, 0)
    });
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(uid);
    }
    for tile in game.map.tiles.values_mut() {
        tile.terrain = "grassland".into();
        (tile.feature, tile.hills, tile.resource) = (None, false, None);
    }
    let scout = game.spawn_test_unit("scout", 0, (8, 12));
    game.board_written();
    let look = |game: &mut Game| -> (i32, BTreeSet<Pos>) {
        game.refresh_player_visibility(0);
        let seen = game.player_visibility(0);
        let tiles = game.map.tiles.keys().copied();
        let seen = tiles.filter(|pos| seen.contains(pos)).collect();
        (game.unit_sight(scout), seen)
    };

    let discipline = crate::name!("discipline");
    let plain = look(&mut game);
    assert!(!plain.1.is_empty());
    for _ in 0..2 {
        game.players[0].policies.insert(discipline);
        let further = look(&mut game);
        assert_eq!(further.0, plain.0 + 1);
        assert!(
            further.1.is_superset(&plain.1) && further.1.len() > plain.1.len(),
            "the card is in: {} tiles, {} without it",
            further.1.len(),
            plain.1.len()
        );
        game.players[0].policies.remove(&discipline);
        assert_eq!(look(&mut game), plain, "the card is out");
    }
}

/// The sum taken at once over a seat's cards is each effect asked for alone,
/// for a seat with no bundle, with bundles that name none of the effects, and
/// with one that names one of them, in and out of anarchy.
#[cfg(any())]
fn what_a_seats_cards_add_at_once_is_what_each_effect_adds_alone() {
    let mut game = game_with_capitals(2, 86_011, 80);
    // Three cards of the shipped rules, each with an effect of its own.
    let mut cards: Vec<(Name, Name)> = Vec::new();
    for (card, spec) in game.rules.policies.iter() {
        let own = spec.effects.iter().map(|(effect, _)| Name::new(effect));
        let new = own
            .into_iter()
            .find(|effect| cards.iter().all(|(_, held)| held != effect));
        if let Some(effect) = new.filter(|_| cards.len() < 3) {
            cards.push((*card, effect));
        }
    }
    let effects = [cards[0].1, cards[1].1, cards[2].1];
    let files = Rules::shipped_values_with(json!({
        "silent_86011": {"effects": {"upgrade_gold_discount_pct": 45}},
        "carded_86011": {"effects": {effects[1].as_str(): 7}}
    }));
    game.edit_rules().modifiers = Rules::from_values(files).unwrap().modifiers.clone();
    game.players.mutate_policies_only(0, |held| {
        held.extend(cards.iter().map(|(card, _)| *card));
    });
    let rows = crate::effect_map::EffectRows::of(
        effects,
        game.rules
            .policies
            .iter()
            .map(|(name, spec)| (name, &spec.effects)),
    );
    let read = |game: &Game| -> [f64; 3] {
        let at_once = game.card_effects(0, &rows);
        let alone = effects.map(|effect| game.policy_effect(0, effect));
        assert_eq!([0, 1, 2].map(|at| at_once.at(at)), alone);
        assert_eq!(effects.map(|effect| at_once.of(effect)), alone);
        alone
    };

    let cards_alone = read(&game);
    assert!(cards_alone.iter().any(|&worth| worth != 0.0));
    game.attach_modifier_to_player(0, "silent_86011").unwrap();
    assert_eq!(read(&game), cards_alone);
    game.attach_modifier_to_player(0, "carded_86011").unwrap();
    let mut with_the_bundle = cards_alone;
    with_the_bundle[1] += 7.0;
    assert_eq!(read(&game), with_the_bundle);
    // Anarchy takes the cards out and leaves the bundle.
    game.players[0].anarchy_turns = 2;
    assert_eq!(read(&game), [0.0, 7.0, 0.0]);
}
