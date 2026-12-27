//! Rise & Fall Ages: the Normal-Age half of every Dedication, the era each
//! Dedication can be chosen in, and the Dark/Normal/Golden/Heroic ladder.
use super::{Action, Emergency, Game, GameSpeed, GreatCommander, Item, Leads, TradeRoute};
use crate::name::Name;
use std::sync::Arc;

fn two_player_game() -> Game {
    let seed = crate::rng::fixture_seed("AGETWOPLAYER", 516);
    Game::new_full(2, 30, 18, seed, 300, 0, false)
}

fn finish_minimum_era_countdown(game: &mut Game) {
    // The first era's clock starts on the first playable turn.
    let since = game.world_era_since.max(1);
    game.turn = since + 30;
    game.process_eras();
    game.turn = since + 40;
    game.process_eras();
}

fn found_capital(game: &mut Game, pid: usize) -> u32 {
    game.current = pid;
    let settler = game
        .player_unit_ids(pid)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.apply(pid, &Action::FoundCity { unit: settler })
        .unwrap();
    game.player_city_ids(pid)[0]
}

#[cfg(any())]
fn a_late_unlock_cannot_skip_world_eras() {
    let mut game = two_player_game();
    game.world_era = 2;
    game.players[0]
        .techs
        .insert(crate::name!("telecommunications"));
    assert_eq!(
        game.era_from_progress(),
        7,
        "exactly half of an even field arms the era countdown"
    );

    for expected in 3..=7 {
        // Shipped Eras_XP1.GameEraMinimumTurns holds each era open for 40
        // standard turns, so the intervening eras arrive one after another
        // rather than all on the same turn -- but every one of them still
        // arrives, which is what this test is about.
        finish_minimum_era_countdown(&mut game);
        assert_eq!(
            game.world_era, expected,
            "the world must enter every era between Medieval and Information"
        );
    }
}

#[cfg(any())]
fn an_era_is_held_open_for_its_shipped_minimum() {
    // Before this floor existed the world era tracked the single most advanced
    // civilization with nothing holding it back: measured over 60 six-seat
    // games the 10th percentile gap between age transitions was ONE turn, and
    // an age nobody had turns to bank Era Score in is a Dark Age for the whole
    // table. 79% of all transitions were Dark.
    let mut game = two_player_game();
    game.world_era = 1;
    game.world_era_since = 10;
    game.players[0]
        .techs
        .insert(crate::name!("telecommunications"));
    game.players[1]
        .techs
        .insert(crate::name!("telecommunications"));

    game.turn = 40;
    game.process_eras();
    assert_eq!(
        game.world_era, 1,
        "39 turns into the era is too early for the next one"
    );

    game.turn = 50;
    game.process_eras();
    assert_eq!(game.world_era, 2, "40 turns in, the era may turn over");
    assert_eq!(
        game.world_era_since, 50,
        "and the clock restarts for the era just entered"
    );
}

#[cfg(any())]
fn an_era_turns_over_at_its_shipped_maximum() {
    let mut game = two_player_game();
    game.world_era = 0;
    game.world_era_since = 0;
    game.turn = 60;
    game.process_eras();
    assert_eq!(
        game.world_era, 0,
        "the Ancient era is still open 59 turns after the first"
    );

    game.turn = 61;
    game.process_eras();
    assert_eq!(
        game.world_era, 1,
        "GameEraMaximumTurns advances even before the research median"
    );
}

#[cfg(any())]
fn online_ages_count_the_full_warning_from_the_first_playable_turn() {
    let mut game = two_player_game();
    game.game_speed = GameSpeed::Online;
    assert_eq!(game.turn, 1);
    assert_eq!(game.world_era_since, 0);
    for turn in 1..31 {
        game.turn = turn;
        game.process_eras();
        assert_eq!(game.world_era, 0);
        assert_eq!(game.world_era_countdown_end, (turn >= 21).then_some(31));
    }
    game.turn = 31;
    game.process_eras();
    assert_eq!(game.world_era, 1);
    assert_eq!(game.world_era_since, 31);
    assert_eq!(game.world_era_countdown_end, None);

    // Half the living majors are already far ahead. One era at a time
    // still passes, with ten playable turns of warning in each.
    game.players[0]
        .techs
        .insert(crate::name!("telecommunications"));
    for era in 1..=6 {
        let start = game.world_era_since;
        for elapsed in 1..20 {
            game.turn = start + elapsed;
            game.process_eras();
            assert_eq!(game.world_era, era);
            assert_eq!(
                game.world_era_countdown_end,
                (elapsed >= 10).then_some(start + 20)
            );
        }
        game.turn = start + 20;
        game.process_eras();
        assert_eq!(game.world_era, era + 1);
        assert_eq!(game.world_era_since, start + 20);
        assert_eq!(game.world_era_countdown_end, None);
    }
}

#[cfg(any())]
fn online_era_progress_can_arm_an_intermediate_date_and_cannot_change_it() {
    let mut game = two_player_game();
    game.game_speed = GameSpeed::Online;
    game.world_era_since = 41;
    game.world_era = 2;
    game.turn = 56;
    game.process_eras();
    assert_eq!(game.world_era_countdown_end, None);
    let tech = crate::name!("telecommunications");
    game.players[0].techs.insert(tech);
    game.process_eras();
    assert_eq!(game.world_era_countdown_end, Some(66));
    game.players[0].techs.remove(&tech);
    game.turn = 65;
    game.process_eras();
    assert_eq!(game.world_era, 2);
    game.turn = 66;
    game.process_eras();
    assert_eq!(game.world_era, 3);
    assert_eq!(game.world_era_since, 66);

    // A supplied countdown wins even outside the locally inferred bounds.
    game.world_era_countdown_end = Some(68);
    game.turn = 68;
    game.process_eras();
    assert_eq!(game.world_era, 4);
    assert_eq!(game.world_era_countdown_end, None);
}

#[cfg(any())]
fn a_legacy_save_recovers_the_exact_dynamic_threshold() {
    let mut game = two_player_game();
    game.world_era = 2;
    game.world_era_since = 0;
    for pid in 0..2 {
        game.players[pid].techs.insert(crate::name!("gunpowder"));
        game.players[pid].normal_age_threshold = 0;
        game.players[pid].golden_age_threshold = 0;
        game.players[pid].past_dark_ages = 1;
        game.players[pid].era_score = 10;
    }

    finish_minimum_era_countdown(&mut game);

    assert_eq!(game.players[0].age, "normal");
    assert_eq!(
        game.players[0].normal_age_threshold, 9,
        "the next threshold keeps Gathering Storm's shipped -5 past-Dark adjustment"
    );
}

/// Thresholds logged by live Online games (docs/FIDELITY.md, "What an age asks").
#[cfg(any())]
fn an_online_game_asks_the_live_era_score() {
    let ask = |era, cities, dark, golden| {
        Game::age_thresholds(14, GameSpeed::Online, era, cities, dark, golden)
    };
    // Every one of 313 logged games opens at 8 and 19.
    assert_eq!(ask(0, 1, 0, 0), (8, 19));
    // civvis-20261223T080602Z, less the score each era opened with: Golden
    // with three cities, then Dark with five, Golden with eight.
    assert_eq!(ask(1, 3, 0, 1), (37 - 19, 48 - 19));
    assert_eq!(ask(2, 5, 1, 1), (44 - 29, 55 - 29));
    assert_eq!(ask(3, 8, 1, 2), (85 - 62, 96 - 62));
    // `SCALING_SLIGHT` on the bases 14 and 28, for the other speeds.
    for (speed, bases) in [
        (GameSpeed::Quick, (12, 25)),
        (GameSpeed::Standard, (14, 28)),
        (GameSpeed::Epic, (15, 30)),
        (GameSpeed::Marathon, (16, 33)),
    ] {
        assert_eq!(Game::age_thresholds(14, speed, 1, 1, 0, 0), bases);
        let shifted = (bases.0 + 7, bases.1 + 7);
        assert_eq!(Game::age_thresholds(14, speed, 1, 3, 0, 1), shifted);
    }
}

#[cfg(any())]
fn a_new_game_opens_with_its_own_speeds_thresholds() {
    for (speed, normal, golden) in [("online", 8, 19), ("standard", 11, 25)] {
        let game = Game::new_with(super::GameOptions {
            speed: speed.to_string(),
            ..super::GameOptions::new(2, 30, 18, 517, 300, 0)
        });
        for player in game.players.iter().filter(|player| !player.is_minor) {
            assert_eq!(
                (player.normal_age_threshold, player.golden_age_threshold),
                (normal, golden)
            );
        }
    }
}

#[cfg(any())]
fn every_dedication_carries_both_halves_and_an_era_span() {
    let rules = crate::rules::Rules::embedded();
    assert_eq!(
        rules.dedications.len(),
        12,
        "Rise & Fall ships twelve Dedications"
    );
    for (name, spec) in rules.dedications.iter() {
        assert!(!spec.normal.is_empty(), "{name} has no Normal-Age text");
        assert!(!spec.golden.is_empty(), "{name} has no Golden-Age text");
        assert!(
            !spec.triggers.is_empty(),
            "{name} pays no Era Score in a Normal Age"
        );
        assert!(
            spec.eras.0 >= 1 && spec.eras.1 < crate::rules::ERA_NAMES.len(),
            "{name} spans {:?}, which is not a run of real eras",
            spec.eras
        );
        assert!(spec.eras.0 <= spec.eras.1, "{name} spans backwards");
    }
}

#[cfg(any())]
fn dedications_are_offered_only_in_their_own_eras() {
    let mut game = two_player_game();
    game.players[0].dedication_choices = 1;

    // Classical: the early four are on offer and the late ones are not.
    game.world_era = 1;
    let classical = game.available_dedications(0);
    assert!(classical.contains(&crate::name!("monumentality")));
    assert!(classical.contains(&crate::name!("exodus_of_the_evangelists")));
    assert!(!classical.contains(&crate::name!("automaton_warfare")));
    assert!(!classical.contains(&crate::name!("wish_you_were_here")));

    // Information: the late ones are, and the Classical-only ones are gone.
    game.world_era = 7;
    let information = game.available_dedications(0);
    assert!(information.contains(&crate::name!("automaton_warfare")));
    assert!(information.contains(&crate::name!("wish_you_were_here")));
    assert!(!information.contains(&crate::name!("exodus_of_the_evangelists")));
    assert!(!information.contains(&crate::name!("monumentality")));
}

#[cfg(any())]
fn the_two_gathering_storm_dedications_exist_and_can_be_chosen() {
    let mut game = two_player_game();
    game.world_era = 7;
    game.players[0].dedication_choices = 2;
    for dedication in ["wish_you_were_here", "bodyguard_of_lies"] {
        game.apply(
            0,
            &Action::ChooseDedication {
                dedication: Name::new(dedication),
            },
        )
        .unwrap_or_else(|error| panic!("{dedication} should be choosable: {error}"));
        assert!(game.players[0].dedications.contains(dedication));
    }
}

#[cfg(any())]
fn a_normal_age_dedication_still_pays_era_score() {
    let mut game = two_player_game();
    game.players[0].age = "normal".to_string();
    game.players[0]
        .dedications
        .insert("free_inquiry".to_string());
    let before = game.players[0].era_score;

    game.dedication_trigger(0, "eureka", 1);

    assert_eq!(
        game.players[0].era_score,
        before + 1,
        "Free Inquiry pays +1 Era Score per Eureka in a Normal Age"
    );
}

#[cfg(any())]
fn a_dark_age_dedication_pays_the_same_score_but_not_the_golden_bonus() {
    let mut game = two_player_game();
    game.players[0].age = "dark".to_string();
    game.players[0]
        .dedications
        .insert("monumentality".to_string());
    let before = game.players[0].era_score;

    // PER_DISTRICT_CONSTRUCTED, not specialty -- see note_dedicated_building.
    game.dedication_trigger(0, "district", 1);

    assert_eq!(
        game.players[0].era_score,
        before + 1,
        "a Dark Age Dedication is how a civilization climbs out of it"
    );
    assert!(
        !game.dedication_active(0, "monumentality"),
        "but the Golden-Age half stays off"
    );

    game.players[0].age = "golden".to_string();
    assert!(game.dedication_active(0, "monumentality"));
}

#[cfg(any())]
fn a_dedication_pays_only_for_its_own_trigger() {
    let mut game = two_player_game();
    game.players[0].age = "normal".to_string();
    game.players[0].dedications.insert("to_arms".to_string());
    let before = game.players[0].era_score;

    game.dedication_trigger(0, "eureka", 3);
    assert_eq!(
        game.players[0].era_score, before,
        "To Arms! is not a Eureka"
    );

    game.dedication_trigger(0, "army_kill", 2);
    assert_eq!(
        game.players[0].era_score,
        before + 4,
        "two Army kills at +2 Era Score each"
    );
}

#[cfg(any())]
fn a_heroic_age_still_grants_three_dedications() {
    let mut game = two_player_game();
    game.players[0].age = "dark".to_string();
    game.players[0].era_score = game.players[0].golden_age_threshold;
    game.players[1].era_score = 0;
    game.players[0]
        .techs
        .insert(crate::name!("horseback_riding"));
    game.players[1]
        .techs
        .insert(crate::name!("horseback_riding"));
    // An era is held open for its shipped 40-turn minimum, so a fixture that
    // wants the next one has to stand far enough into this one.
    finish_minimum_era_countdown(&mut game);
    assert_eq!(game.players[0].age, "heroic");
    assert_eq!(game.players[0].dedication_choices, 3);
    assert_eq!(
        game.players[1].dedication_choices, 1,
        "and every other age grants exactly one"
    );
}

#[cfg(any())]
fn an_age_transition_clears_last_age_dedications() {
    let mut game = two_player_game();
    game.players[0]
        .dedications
        .insert("monumentality".to_string());
    game.players[0]
        .techs
        .insert(crate::name!("horseback_riding"));
    game.players[1]
        .techs
        .insert(crate::name!("horseback_riding"));
    // An era is held open for its shipped 40-turn minimum, so a fixture that
    // wants the next one has to stand far enough into this one.
    finish_minimum_era_countdown(&mut game);
    assert!(
        game.players[0].dedications.is_empty(),
        "a Dedication lasts one age"
    );
}

#[cfg(any())]
fn dark_age_policy_cards_are_offered_only_inside_a_dark_age() {
    let mut game = two_player_game();
    game.world_era = 2;
    game.players[0].civics.insert(crate::name!("code_of_laws"));

    game.players[0].age = "normal".to_string();
    let normal = game.available_policies(0);
    assert!(
        !normal.contains(&crate::name!("monasticism")),
        "a Normal Age never sees a Dark Age card"
    );
    assert!(
        normal.contains(&crate::name!("discipline")),
        "but the ordinary cards it has unlocked are still there"
    );

    game.players[0].age = "dark".to_string();
    let dark = game.available_policies(0);
    assert!(dark.contains(&crate::name!("monasticism")));
    assert!(dark.contains(&crate::name!("inquisition")));
    assert!(
        !dark.contains(&crate::name!("robber_barons")),
        "Robber Barons is an Industrial-era card"
    );
    assert!(
        !dark.contains(&crate::name!("automated_workforce")),
        "Automated Workforce is an Information-era card"
    );
}

#[cfg(any())]
fn the_two_dark_age_war_cards_are_offered_in_their_own_eras() {
    let mut game = two_player_game();
    game.players[0].age = "dark".to_string();
    // `Policies_XP1`: Classical to Renaissance, and Renaissance to Modern.
    for (card, eras) in [("twilight_valor", 1..=3), ("letters_of_marque", 3..=5)] {
        for era in 0..8 {
            game.world_era = era;
            assert_eq!(
                game.available_policies(0).contains(&Name::new(card)),
                eras.contains(&era),
                "{card} in era {era}"
            );
        }
    }
    game.world_era = 3;
    game.players[0].age = "normal".to_string();
    let marque = crate::name!("letters_of_marque");
    assert!(!game.available_policies(0).contains(&marque));
}

/// `LETTEROFMARQUE_*`: raiders are built at twice the pace and go two tiles
/// further, and no other ship does.
#[cfg(any())]
fn letters_of_marque_builds_raiders_faster_and_sends_them_further() {
    let mut game = two_player_game();
    let city = found_capital(&mut game, 0);
    let reads = |game: &mut Game| {
        ["privateer", "submarine", "caravel", "frigate"].map(|kind| {
            let item = Item::Unit {
                unit: Name::new(kind),
            };
            let coast = game.cities[&city].pos;
            let ship = game.spawn_test_unit(kind, 0, coast);
            let moves = game.unit_base_max_moves(ship);
            game.remove_unit(ship);
            (game.item_prod_mult(0, city, Some(&item)), moves)
        })
    };
    let before = reads(&mut game);
    game.players[0].age = "dark".to_string();
    game.players[0]
        .policies
        .insert(crate::name!("letters_of_marque"));
    let after = reads(&mut game);
    let gained: Vec<(f64, f64)> = (0..4)
        .map(|i| (after[i].0 - before[i].0, after[i].1 - before[i].1))
        .collect();
    assert_eq!(gained, [(1.0, 2.0), (1.0, 2.0), (0.0, 0.0), (0.0, 0.0)]);
}

#[cfg(any())]
fn every_dark_age_card_is_a_wildcard_with_a_cost() {
    let rules = crate::rules::Rules::embedded();
    let dark: Vec<_> = rules
        .policies
        .iter()
        .filter(|(_, spec)| spec.dark_age)
        .collect();
    // All thirteen that ship: only the Dramatic Ages mode deletes two of them.
    assert_eq!(dark.len(), 13);
    for (name, spec) in dark {
        assert_eq!(spec.slot, "wildcard", "{name} must take a Wildcard slot");
        assert!(
            spec.civic.is_none(),
            "{name} is unlocked by an age, not a civic"
        );
        assert!(spec.eras.is_some(), "{name} needs an era span");
        assert!(
            spec.effects.values().any(|value| *value < 0.0)
                || spec
                    .effects
                    .keys()
                    .any(|key| key.starts_with("no_") || key.ends_with("_surcharge")),
            "{name} is a Dark Age card and must carry a drawback"
        );
    }
}

#[cfg(any())]
fn leaving_a_dark_age_takes_the_card_back_out_of_its_slot() {
    let mut game = two_player_game();
    game.world_era = 1;
    game.players[0].age = "dark".to_string();
    game.players[0].policies.insert(crate::name!("monasticism"));
    game.players[0].policies.insert(crate::name!("discipline"));
    // Cross into the Classical era with enough Era Score for a Heroic Age.
    game.players[0].era_score = game.players[0].golden_age_threshold;
    game.players[0]
        .techs
        .insert(crate::name!("horseback_riding"));
    game.players[1]
        .techs
        .insert(crate::name!("horseback_riding"));
    game.world_era = 0;
    // An era is held open for its shipped 40-turn minimum, so a fixture that
    // wants the next one has to stand far enough into this one.
    finish_minimum_era_countdown(&mut game);

    assert_eq!(game.players[0].age, "heroic");
    assert!(
        !game.players[0]
            .policies
            .contains(&crate::name!("monasticism")),
        "the Dark Age card goes back when the Dark Age does"
    );
    assert!(
        game.players[0]
            .policies
            .contains(&crate::name!("discipline")),
        "ordinary cards stay slotted"
    );
}

#[cfg(any())]
fn isolationism_closes_the_frontier_and_pays_at_home() {
    let mut game = two_player_game();
    game.players[0].age = "dark".to_string();
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.current = 0;
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let city = game.player_city_ids(0)[0];
    game.cities.get_mut(&city).unwrap().pop = 4;
    let settler = Item::Unit {
        unit: crate::name!("settler"),
    };
    assert!(game.can_produce(0, city, &settler));
    let center = game.cities[&city].pos;
    let site = (game.map.tiles.values())
        .find(|tile| game.wdist(tile.pos, center) >= 6 && game.terrain_allows_founding(tile))
        .unwrap()
        .pos;
    let found = Action::FoundCity {
        unit: game.spawn_unit("settler", 0, site),
    };
    assert!(game.legal_actions(0).contains(&found));

    game.players[0]
        .policies
        .insert(crate::name!("isolationism"));
    assert!(!game.legal_actions(0).contains(&found));
    assert!(game.apply(0, &found).is_err());
    assert!(
        !game.can_produce(0, city, &settler),
        "Isolationism forbids training Settlers"
    );
    // The shipped rows (ISOLATIONISM_DOMESTIC_TRADE_ROUTE_FODD/_PRODUCTION):
    // +2 Food and +2 Production on a domestic route that stays on one
    // continent (`Intercontinental=0`), and nothing else — no Gold, no
    // route capacity.
    assert_eq!(
        game.policy_effect(0, crate::name!("domestic_same_continent_trade_food")),
        2.0
    );
    assert_eq!(
        game.policy_effect(0, crate::name!("domestic_same_continent_trade_production")),
        2.0
    );
    assert_eq!(
        game.policy_effect(0, crate::name!("domestic_trade_food")),
        0.0
    );
    assert_eq!(
        game.policy_effect(0, crate::name!("domestic_trade_gold")),
        0.0
    );
    assert_eq!(
        game.policy_effect(0, crate::name!("policy_trade_route_capacity")),
        0.0
    );
}

#[cfg(any())]
fn the_dark_age_cards_carry_the_shipped_modifier_amounts() {
    // Every figure below is a `PolicyModifiers` → `ModifierArguments` row of
    // the live game's rules database; the ones this replaced were guesses.
    let rules = crate::rules::Rules::embedded();
    let effect = |card: &str, key: &str| rules.policies[card].effects.get(key).copied();
    // Inquisition: INQUISITION_SCIENCE_MODIFIER Amount=-25 — read on live
    // Rome (run civvis-20260816T223457Z, t57-61) as "-25% from Modifiers"
    // in every city.
    assert_eq!(effect("inquisition", "city_science_pct"), Some(-25.0));
    // Monasticism: the Culture penalty has no requirement set.
    assert_eq!(effect("monasticism", "city_culture_pct"), Some(-25.0));
    assert_eq!(
        effect("monasticism", "holy_site_city_science_pct"),
        Some(75.0)
    );
    assert_eq!(effect("monasticism", "no_holy_site_city_culture_pct"), None);
    // Robber Barons: Stock Exchange for the Gold, Factory for the Production.
    assert_eq!(
        effect("robber_barons", "stock_exchange_city_gold_pct"),
        Some(50.0)
    );
    assert_eq!(
        effect("robber_barons", "factory_city_production_pct"),
        Some(25.0)
    );
    assert_eq!(effect("robber_barons", "city_amenities"), Some(-2.0));
    // Elite Forces: ELITEFORCES_EXTRA_MAINTENANCE Amount=-2.
    assert_eq!(
        effect("elite_forces", "unit_maintenance_surcharge"),
        Some(2.0)
    );
    // The six late cards CIVVIS now carries.
    assert_eq!(
        effect("disinformation_campaign", "city_science_pct"),
        Some(-10.0)
    );
    assert_eq!(
        effect("disinformation_campaign", "city_culture_pct"),
        Some(-10.0)
    );
    assert_eq!(effect("automated_workforce", "city_amenities"), Some(-1.0));
    assert_eq!(effect("automated_workforce", "city_loyalty"), Some(-5.0));
    assert_eq!(
        effect("automated_workforce", "project_production_pct"),
        Some(20.0)
    );
    assert_eq!(effect("collectivism", "city_housing"), Some(2.0));
    assert_eq!(effect("collectivism", "great_people_pct"), Some(-50.0));
    assert_eq!(
        effect("rogue_state", "nuclear_project_production_pct"),
        Some(50.0)
    );
    assert_eq!(effect("flower_power", "unit_production_pct"), Some(-100.0));
    assert_eq!(
        effect("cyber_warfare", "combat_vs_information_era"),
        Some(10.0)
    );
}

#[cfg(any())]
fn monasticism_docks_culture_in_every_city_and_robber_barons_reads_its_own_buildings() {
    let mut game = two_player_game();
    game.players[0].age = "dark".to_string();
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.current = 0;
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let city = game.player_city_ids(0)[0];
    game.cities.get_mut(&city).unwrap().pop = 3;
    let before = game.city_yields(city);
    assert!(before.culture > 0.0);
    // No Holy Site here, and the Culture is docked all the same.
    game.players[0].policies.insert(crate::name!("monasticism"));
    let after = game.city_yields(city);
    assert!(
        (after.culture - before.culture * 0.75).abs() < 1e-9,
        "-25% Culture without a Holy Site: {} -> {}",
        before.culture,
        after.culture
    );
    assert!(
        (after.science - before.science).abs() < 1e-9,
        "no Holy Site, no Science bonus"
    );
    game.players[0].policies.clear();

    // Robber Barons pays nothing until the named building stands.
    game.players[0]
        .policies
        .insert(crate::name!("robber_barons"));
    let plain = game.city_yields(city);
    let bank = game.clone();
    // A building is active only on its standing district: place the
    // Commercial Hub and Industrial Zone the two buildings live in.
    let mut ring = game
        .nbrs(game.cities[&city].pos)
        .into_iter()
        .filter(|position| {
            game.map
                .get(*position)
                .is_some_and(|tile| tile.district.is_none() && tile.wonder.is_none())
        });
    let hub = ring.next().unwrap();
    let zone = ring.next().unwrap();
    let mut with_stock_exchange = game.clone();
    with_stock_exchange
        .map
        .tiles
        .get_mut(&hub)
        .unwrap()
        .district = Some(crate::name!("commercial_hub"));
    with_stock_exchange
        .cities
        .get_mut(&city)
        .unwrap()
        .districts
        .insert(crate::name!("commercial_hub"), hub);
    with_stock_exchange
        .cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("stock_exchange"));
    let mut with_factory = game.clone();
    with_factory.map.tiles.get_mut(&zone).unwrap().district = Some(crate::name!("industrial_zone"));
    with_factory
        .cities
        .get_mut(&city)
        .unwrap()
        .districts
        .insert(crate::name!("industrial_zone"), zone);
    with_factory
        .cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("factory"));
    assert!((bank.city_yields(city).gold - plain.gold).abs() < 1e-9);
    // The building's own yields ride along and the card also costs two
    // Amenities, so compare at the percentage level: percentages SUM, and
    // the card's term is +50 Gold / +25 Production on top of whatever band
    // the city is in with the card.
    let pct_of = |game: &Game, key: &str| {
        let c = &game.cities[&city];
        (game.amenity_yield_mult(c) - 1.0) * 100.0
            + (Game::loyalty_yield_mult(c.loyalty) - 1.0) * 100.0
            + match key {
                "gold" => game.handicap_yield_pct(0).gold,
                _ => game.handicap_yield_pct(0).production,
            }
    };
    let mut stock_exchange_no_card = with_stock_exchange.clone();
    stock_exchange_no_card.players[0].policies.clear();
    let base = stock_exchange_no_card.city_yields(city).gold
        / (1.0 + pct_of(&stock_exchange_no_card, "gold") / 100.0);
    let expected = base * (1.0 + (pct_of(&with_stock_exchange, "gold") + 50.0) / 100.0);
    assert!(
        (with_stock_exchange.city_yields(city).gold - expected).abs() < 1e-9,
        "+50% Gold with a Stock Exchange: {} vs {}",
        with_stock_exchange.city_yields(city).gold,
        expected
    );
    let mut factory_no_card = with_factory.clone();
    factory_no_card.players[0].policies.clear();
    let base = factory_no_card.city_yields(city).production
        / (1.0 + pct_of(&factory_no_card, "production") / 100.0);
    let expected = base * (1.0 + (pct_of(&with_factory, "production") + 25.0) / 100.0);
    assert!(
        (with_factory.city_yields(city).production - expected).abs() < 1e-9,
        "+25% Production with a Factory: {} vs {}",
        with_factory.city_yields(city).production,
        expected
    );
}

#[cfg(any())]
fn an_evangelists_age_hurries_three_units_and_not_the_guru() {
    // `UNIT_IS_RELIGIOUS` names three units. In 24 logged games with such an
    // age, over 1,648 turns, those had 6 Movement and the Gurus beside them 4.
    let mut game = two_player_game();
    let position = game.units[&game.player_unit_ids(0)[0]].pos;
    game.players[0]
        .dedications
        .insert("exodus_of_the_evangelists".to_string());
    for (age, more) in [("normal", 0.0), ("golden", 2.0)] {
        game.players[0].age = age.to_string();
        for (kind, more) in [
            ("missionary", more),
            ("apostle", more),
            ("inquisitor", more),
            ("guru", 0.0),
        ] {
            let unit = game.spawn_unit(kind, 0, position);
            assert_eq!(
                game.unit_base_max_moves(unit),
                game.rules.units[kind].moves + more,
                "{kind} in a {age} age"
            );
        }
    }
}

#[cfg(any())]
fn exodus_of_the_evangelists_pays_four_prophet_points_a_turn_in_a_golden_age() {
    // COMMEMORATION_RELIGIOUS_GA_GREAT_PROPHET_POINTS: +4 Great Prophet points
    // at the player level (live Rome, run civvis-20260816T223457Z t66: 8.04 a
    // turn from Holy Site + Shrine + Temple under Classical Republic, i.e.
    // (3 + 4) × 1.15, against a model 3.45).
    let mut game = two_player_game();
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.current = 0;
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let before = game
        .great_person_points_per_turn(0)
        .get("prophet")
        .copied()
        .unwrap_or(0.0);
    game.players[0]
        .dedications
        .insert("exodus_of_the_evangelists".to_string());
    game.players[0].age = "normal".to_string();
    assert_eq!(
        game.great_person_points_per_turn(0)
            .get("prophet")
            .copied()
            .unwrap_or(0.0),
        before,
        "the Normal-Age half is Era Score, not points"
    );
    game.players[0].age = "golden".to_string();
    let mult = 1.0 + game.gov_effects(0).great_people_pct / 100.0;
    let golden = game
        .great_person_points_per_turn(0)
        .get("prophet")
        .copied()
        .unwrap_or(0.0);
    assert!(
        (golden - (before + 4.0 * mult)).abs() < 1e-9,
        "+4 Prophet points a turn, under the government's multiplier: {before} -> {golden}"
    );
}

#[cfg(any())]
fn robber_barons_costs_amenities_everywhere_it_pays() {
    let mut game = two_player_game();
    game.players[0].age = "dark".to_string();
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.current = 0;
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let city = game.player_city_ids(0)[0];
    let before = game.city_local_amenities(&game.cities[&city]);

    game.players[0]
        .policies
        .insert(crate::name!("robber_barons"));
    assert_eq!(
        game.city_local_amenities(&game.cities[&city]),
        before - 2,
        "-2 Amenities in every city is what the Gold and Production cost"
    );
}

#[cfg(any())]
fn a_building_pays_the_dedication_its_yields_name_not_its_slots() {
    // PER_CULTURE_BUILDING_CONSTRUCTED and PER_SCIENCE_BUILDING_CONSTRUCTED are
    // named the same way as each other, so they must be read the same way: a
    // building that yields that yield. CIVVIS read the Culture one as "has a
    // Great Work slot", and the two sets differ in both directions -- a
    // Monument yields Culture with no slot, a Temple has a slot and no Culture.
    let mut game = two_player_game();
    let rules = crate::rules::Rules::embedded();
    let culture = |name: &str| rules.buildings[name].yields.culture > 0.0;
    let slotted = |name: &str| {
        rules.buildings[name]
            .great_work_slots
            .values()
            .any(|slots| *slots > 0)
    };
    assert!(culture("monument") && !slotted("monument"));
    assert!(slotted("temple") && !culture("temple"));

    game.players[0]
        .dedications
        .insert("pen_brush_and_voice".to_string());
    let score = |game: &Game| game.players[0].era_score;
    let before = score(&game);
    let monument = rules.buildings["monument"].clone();
    game.note_dedicated_building(0, "monument", &monument);
    assert_eq!(score(&game), before + 1, "a Monument yields Culture");
    let temple = rules.buildings["temple"].clone();
    game.note_dedicated_building(0, "temple", &temple);
    assert_eq!(score(&game), before + 1, "a Temple does not");
}

#[cfg(any())]
fn heartbeat_of_steam_pays_one_era_score_per_industrial_building() {
    // ADJUST_PLAYER_ERA_SCORE_PER_INDUSTRIAL_BUILDING_CONSTRUCTED is 1. Every
    // other building-shaped dedication trigger ships 1 as well; only Religious
    // conversions and Army kills pay 2.
    let rules = crate::rules::Rules::embedded();
    assert_eq!(
        rules.dedications["heartbeat_of_steam"].triggers["industrial_building"],
        1
    );
    assert_eq!(
        rules.dedications["exodus_of_the_evangelists"].triggers["city_converted"],
        2
    );
    assert_eq!(rules.dedications["to_arms"].triggers["army_kill"], 2);

    let mut game = two_player_game();
    game.players[0]
        .dedications
        .insert("heartbeat_of_steam".to_string());
    let before = game.players[0].era_score;
    let factory = rules.buildings["factory"].clone();
    game.note_dedicated_building(0, "factory", &factory);
    assert_eq!(game.players[0].era_score, before + 1);
}

#[cfg(any())]
fn kill_dedications_use_domain_formation_and_weapon_and_exclude_barbarians() {
    let mut game = two_player_game();
    game.players[0].dedications.extend([
        "hic_sunt_dracones".to_string(),
        "to_arms".to_string(),
        "automaton_warfare".to_string(),
    ]);
    let mut victim = game
        .units
        .values()
        .find(|unit| unit.owner == 1)
        .unwrap()
        .clone();
    victim.kind = crate::name!("galley");
    victim.formation = 2;

    game.players[0].era_score = 0;
    game.record_kill(0, Some("giant_death_robot"), &victim);
    assert_eq!(
        game.players[0].era_score, 4,
        "a non-Barbarian Armada killed by a GDR pays naval + Army + robot triggers"
    );

    victim.owner = game
        .players
        .iter()
        .find(|player| player.is_barbarian)
        .unwrap()
        .id;
    game.record_kill(0, Some("giant_death_robot"), &victim);
    assert_eq!(
        game.players[0].era_score, 4,
        "none of the three kill Dedications pays for a Barbarian"
    );
}

#[cfg(any())]
fn era_score_moments_pay_what_the_moments_table_ships() {
    // Moments carries an EraScore per moment, and several of CIVVIS' awards had
    // drifted from it. The first-in-world variants are separate rows, which is
    // why the plain ones are worth less than CIVVIS was paying.
    let mut game = two_player_game();
    let score = |game: &Game, pid: usize| game.players[pid].era_score;

    // MOMENT_PANTHEON_FOUNDED 1, _FIRST_IN_WORLD 2.
    let before = score(&game, 0);
    game.players[0].faith = 1_000.0;
    game.do_choose_pantheon(0, "god_of_the_forge").unwrap();
    assert_eq!(score(&game, 0) - before, 2, "the world's first Pantheon");
    let before = score(&game, 1);
    game.players[1].faith = 1_000.0;
    game.do_choose_pantheon(1, "divine_spark").unwrap();
    assert_eq!(score(&game, 1) - before, 1, "the second is worth one");

    // MOMENT_BARBARIAN_CAMP_DESTROYED is 2, with an ANCIENT-through-MEDIEVAL
    // availability window.
    game.world_era = 0;
    assert_eq!(game.barbarian_camp_era_score(), 2);
    game.world_era = 2;
    assert_eq!(game.barbarian_camp_era_score(), 2, "Medieval still pays");
    game.world_era = 3;
    assert_eq!(
        game.barbarian_camp_era_score(),
        0,
        "the Renaissance does not"
    );

    let mut late = two_player_game();
    late.world_era = 2;
    late.players[0].faith = 1_000.0;
    late.do_choose_pantheon(0, "god_of_the_forge").unwrap();
    assert_eq!(
        late.players[0].era_score, 0,
        "Pantheon moments are obsolete in Medieval"
    );
}

#[cfg(any())]
fn high_adjacency_moments_use_each_shipped_threshold() {
    for family in ["campus", "holy_site", "theater_square"] {
        assert_eq!(Game::district_historic_moment_threshold(family), Some(3.0));
    }
    for family in ["commercial_hub", "harbor", "industrial_zone"] {
        assert_eq!(Game::district_historic_moment_threshold(family), Some(4.0));
    }
    assert_eq!(Game::district_historic_moment_threshold("encampment"), None);
}

#[cfg(any())]
fn first_in_world_moments_replace_instead_of_stack() {
    let mut game = two_player_game();
    let ordinary = Some("MOMENT_PLAYER_MET_ALL_MAJORS");
    let world_first = Some("MOMENT_PLAYER_MET_ALL_MAJORS_FIRST_IN_WORLD");
    assert!(game.first_historic_moment(0, "test_first", ordinary, world_first));
    assert_eq!(game.players[0].era_score, 5);
    assert!(!game.first_historic_moment(0, "test_first", ordinary, world_first));
    assert_eq!(game.players[0].era_score, 5, "a moment is paid once");

    assert!(!game.first_historic_moment(1, "test_first", ordinary, world_first));
    assert_eq!(
        game.players[1].era_score, 3,
        "the ordinary row replaces the first-in-world row for later civs"
    );
}

#[cfg(any())]
fn the_first_node_of_an_era_is_a_world_first_while_nobody_else_knows_one() {
    let learn = |game: &mut Game, pid: usize, technology: bool, node: &str| {
        game.players[pid].era_score = 0;
        let known = if technology {
            &mut game.players[pid].techs
        } else {
            &mut game.players[pid].civics
        };
        known.insert(Name::new(node));
        game.note_era_first_tree_node(pid, technology, node);
        game.players[pid].era_score
    };
    let mut game = Game::new_full(2, 40, 30, 11, 300, 0, true);
    assert_eq!(learn(&mut game, 0, true, "mining"), 0, "the first era");
    assert_eq!(learn(&mut game, 0, false, "code_of_laws"), 0);
    // The Barbarians know Shipbuilding.
    assert_eq!(learn(&mut game, 0, true, "currency"), 1);
    assert_eq!(learn(&mut game, 0, true, "horseback_riding"), 0);
    assert_eq!(learn(&mut game, 0, false, "drama_poetry"), 2);
    assert_eq!(learn(&mut game, 1, false, "political_philosophy"), 1);

    let mut late = game.clone();
    late.start_era = 2;
    assert_eq!(learn(&mut late, 0, true, "apprenticeship"), 0);
    // A player that is gone still knew it.
    game.players[1].alive = false;
    assert_eq!(learn(&mut game, 1, true, "apprenticeship"), 2);
    assert_eq!(learn(&mut game, 0, true, "stirrups"), 1);

    let mut quiet = Game::new_full(2, 40, 30, 11, 300, 0, false);
    assert_eq!(learn(&mut quiet, 0, true, "currency"), 2);
}

#[cfg(any())]
fn meeting_everybody_pays_in_place_of_meeting_one_more() {
    let mut game = Game::new_full(4, 40, 30, 11, 300, 0, false);
    for pid in 0..4 {
        game.players[pid].met.clear();
        game.players[pid].era_score = 0;
    }
    let scores = |game: &Game| [0, 1, 2, 3].map(|pid: usize| game.players[pid].era_score);
    game.record_contact(0, 1);
    game.record_contact(0, 2);
    assert_eq!(scores(&game), [2, 1, 1, 0]);
    game.record_contact(0, 3);
    assert_eq!(scores(&game), [7, 1, 1, 1], "the first to know them all: 5");
    game.record_contact(1, 2);
    game.record_contact(3, 1);
    assert_eq!(
        scores(&game),
        [7, 5, 2, 2],
        "the second: 3, for the last of them"
    );

    let mut duel = two_player_game();
    for pid in 0..2 {
        duel.players[pid].met.clear();
        duel.players[pid].era_score = 0;
    }
    duel.record_contact(0, 1);
    assert_eq!([0, 1].map(|pid: usize| duel.players[pid].era_score), [5, 5]);

    // A teammate is known from the start.
    game.players[2].team = Some(7);
    game.players[3].team = Some(7);
    let before = game.players[2].era_score;
    game.record_contact(2, 3);
    assert_eq!(game.players[2].era_score, before);
}

#[cfg(any())]
fn a_city_on_a_continent_without_another_of_ones_own_pays_each_time() {
    let mut game = two_player_game();
    let home = found_capital(&mut game, 0);
    for tile in game.map.tiles.values_mut() {
        (tile.continent, tile.feature) = (Some(1), None);
        tile.terrain = crate::name!("grassland");
    }
    let at = game.cities[&home].pos;
    let (first, second, third) = {
        let far = |least: i32| {
            (game.map.tiles.keys().copied())
                .filter(|&to| game.wdist(at, to) >= least)
                .min_by_key(|&to| (game.wdist(at, to), to))
        };
        (far(6).unwrap(), far(10).unwrap(), far(14).unwrap())
    };
    let paid = |game: &Game, moment: &str| {
        let key = format!("historic_moment_awards:{moment}");
        game.players[0].counters.get(&key).copied().unwrap_or(0)
    };
    let mut settle = |pos: (i32, i32), continent: usize| {
        game.map.tiles.get_mut(&pos).unwrap().continent = Some(continent);
        let city = game.place_city(0, pos, None);
        game.transfer_city(city, 1, true);
        paid(&game, "MOMENT_CITY_BUILT_NEW_CONTINENT")
    };
    assert_eq!(settle(first, 1), 0);
    assert_eq!(settle(second, 2), 1);
    assert_eq!(settle(third, 2), 2, "the other one is lost");
}

#[cfg(any())]
fn a_granted_prophet_is_the_one_on_offer() {
    let mut game = two_player_game();
    let offered =
        |game: &Game| (game.current_great_person("prophet")).map(|(id, _)| id.to_string());
    let first = offered(&game).unwrap();
    game.world_era = 2;
    game.grant_great_prophet(0);
    assert!(game.players[0].prophet_pending);
    assert!(game.retired_great_people.contains(&first));
    assert_ne!(offered(&game), Some(first));
    // The next one has a price at once, as in a game saved now and loaded.
    let priced = game.great_person_offer_costs.clone();
    game.refresh_great_person_offers();
    assert_eq!(game.great_person_offer_costs, priced);
    let old = "historic_moment_awards:MOMENT_GREAT_PERSON_CREATED_PAST_ERA";
    assert_eq!(game.players[0].counters.get(old), Some(&1));
}

#[cfg(any())]
fn a_natural_wonder_city_site_is_worth_three() {
    let mut game = two_player_game();
    let position = game
        .units
        .values()
        .find(|unit| unit.owner == 0)
        .unwrap()
        .pos;
    for tile in game.wdisk(position, 2) {
        let tile = game.map.tiles.get_mut(&tile).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
    }
    let wonder = game.nbrs(position)[0];
    game.map.tiles.get_mut(&wonder).unwrap().feature = Some(crate::name!("crater_lake"));
    game.players[0].era_score = 0;

    game.note_city_founding_moments(0, position);

    assert_eq!(game.players[0].era_score, 3);
}

#[cfg(any())]
fn founded_projects_pay_their_world_and_ordinary_rows() {
    let mut game = two_player_game();
    for pid in 0..2 {
        game.current = pid;
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
        // Nothing is left for the satellite to find, which pays on its own.
        game.show_the_world(pid);
        game.players[pid].era_score = 0;
    }
    let first_city = game.player_city_ids(0)[0];
    let second_city = game.player_city_ids(1)[0];
    let satellite = Item::Project {
        project: crate::name!("launch_earth_satellite"),
    };

    assert!(game.complete_item(0, first_city, &satellite));
    assert_eq!(game.players[0].era_score, 4);
    assert!(game.complete_item(1, second_city, &satellite));
    assert_eq!(game.players[1].era_score, 2);
}

#[cfg(any())]
fn unit_and_formation_firsts_pay_their_exact_variants() {
    let mut game = two_player_game();
    let mut cities = Vec::new();
    for pid in 0..2 {
        game.current = pid;
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
        game.players[pid].era_score = 0;
        cities.push(game.player_city_ids(pid)[0]);
    }

    game.note_unit_created_moments(0, "biplane");
    game.note_unit_created_moments(1, "biplane");
    assert_eq!(
        game.players[0].era_score, 7,
        "world's first air unit (+5) also fields the world's first Oil unit (+2)"
    );
    assert_eq!(
        game.players[1].era_score, 4,
        "the later civilization earns ordinary air (+3) and Oil (+1) rows"
    );

    game.players[0].era_score = 0;
    game.players[1].era_score = 0;
    let first = game.spawn_unit("warrior", 0, game.cities[&cities[0]].pos);
    game.units.get_mut(&first).unwrap().formation = 1;
    game.note_formation_moment(0, first);
    let second = game.spawn_unit("warrior", 1, game.cities[&cities[1]].pos);
    game.units.get_mut(&second).unwrap().formation = 1;
    game.note_formation_moment(1, second);
    assert_eq!(game.players[0].era_score, 2, "world's first Corps");
    assert_eq!(
        game.players[1].era_score, 1,
        "later civilization's first Corps"
    );
}

#[cfg(any())]
fn taj_mahal_modifies_moments_but_never_dedication_score() {
    let mut game = two_player_game();
    let city = found_capital(&mut game, 0);
    let position = game.cities[&city].pos;
    game.cities
        .get_mut(&city)
        .unwrap()
        .wonders
        .insert(crate::name!("taj_mahal"), position);

    game.players[0].era_score = 0;
    game.add_historic_moment(0, "MOMENT_BARBARIAN_CAMP_DESTROYED");
    assert_eq!(game.players[0].era_score, 3, "a +2 moment gets Taj's +1");

    game.players[0].era_score = 0;
    game.players[0].age = "normal".to_string();
    game.players[0]
        .dedications
        .insert("exodus_of_the_evangelists".to_string());
    game.dedication_trigger(0, "city_converted", 1);
    assert_eq!(
        game.players[0].era_score, 2,
        "a +2 Dedication trigger is not a Historic Moment and gets no Taj bonus"
    );
}

#[cfg(any())]
fn national_parks_keep_paying_after_the_world_first() {
    let mut game = two_player_game();
    game.players[0].era_score = 0;
    game.players[1].era_score = 0;

    assert!(game.repeatable_world_first_moment(
        0,
        "test_park",
        "MOMENT_NATIONAL_PARK_CREATED",
        "MOMENT_NATIONAL_PARK_CREATED_FIRST_IN_WORLD",
    ));
    assert!(!game.repeatable_world_first_moment(
        0,
        "test_park",
        "MOMENT_NATIONAL_PARK_CREATED",
        "MOMENT_NATIONAL_PARK_CREATED_FIRST_IN_WORLD",
    ));
    assert!(!game.repeatable_world_first_moment(
        1,
        "test_park",
        "MOMENT_NATIONAL_PARK_CREATED",
        "MOMENT_NATIONAL_PARK_CREATED_FIRST_IN_WORLD",
    ));

    assert_eq!(game.players[0].era_score, 7, "+4 first, then +3 again");
    assert_eq!(game.players[1].era_score, 3, "another civilization gets +3");
}

#[cfg(any())]
fn distinguished_units_and_underdog_kills_pay_their_rows() {
    let mut game = two_player_game();
    let city = found_capital(&mut game, 0);
    let position = game.cities[&city].pos;
    let veteran = game.spawn_unit("warrior", 0, position);
    game.players[0].era_score = 0;
    for expected_level in 2..=5 {
        assert_eq!(game.players[0].era_score, 0, "level {expected_level}");
        {
            let unit = game.units.get_mut(&veteran).unwrap();
            unit.xp = 10_000;
            unit.moves_left = 2.0;
            unit.acted = false;
        }
        let promotion = game.available_promotions(veteran)[0];
        game.do_promote(0, veteran, &promotion).unwrap();
        assert_eq!(game.units[&veteran].level, expected_level);
    }
    assert_eq!(
        game.players[0].era_score, 1,
        "the fourth promotion pays exactly +1"
    );

    let attacker = game.units[&veteran].clone();
    let mut victim = attacker.clone();
    victim.owner = 1;
    victim.formation = attacker.formation + 1;
    victim.level = attacker.level + 1;
    game.players[0].era_score = 0;
    game.note_kill_moment(0, &attacker, &victim);
    assert_eq!(game.players[0].era_score, 1, "a larger formation");
    victim.level += 1;
    game.players[0].era_score = 0;
    game.note_kill_moment(0, &attacker, &victim);
    assert_eq!(game.players[0].era_score, 3, "two levels up, and only that");

    let leads = |person: &str, leads| GreatCommander {
        owner: 0,
        pos: position,
        leads,
        unit: None,
        person: Some(Name::new(person)),
    };
    game.great_commanders = Arc::new(vec![leads("hannibal_barca", Leads::Land(1))]);
    let mut attacker = attacker;
    attacker.kind = crate::name!("swordsman");
    let mut plain = victim.clone();
    (plain.formation, plain.level) = (attacker.formation, attacker.level);
    game.players[0].era_score = 0;
    game.note_kill_moment(0, &attacker, &victim);
    assert_eq!(
        game.players[0].era_score, 2,
        "the first for a General goes before the rest"
    );
    game.note_kill_moment(0, &attacker, &plain);
    assert_eq!(game.players[0].era_score, 2, "a General pays once");

    Arc::make_mut(&mut game.great_commanders).push(leads("gaius_duilius", Leads::Sea(1)));
    let mut galley = attacker.clone();
    galley.kind = crate::name!("quadrireme");
    game.note_kill_moment(0, &galley, &plain);
    assert_eq!(
        game.players[0].era_score, 4,
        "a Great Admiral independently pays for a naval offensive"
    );
}

#[cfg(any())]
fn a_trading_post_with_everybody_pays_in_place_of_one_more() {
    let mut game = Game::new_full(3, 40, 30, 11, 300, 0, false);
    let homes = [0, 1, 2].map(|pid| found_capital(&mut game, pid));
    let trade = |game: &mut Game, owner: usize, host: usize| {
        game.players[owner].era_score = 0;
        game.note_completed_trade_route_moments(
            owner,
            &TradeRoute {
                origin: homes[owner],
                dest: homes[host],
                owner,
                ends: 1,
            },
        );
        game.players[owner].era_score
    };
    assert_eq!(trade(&mut game, 0, 1), 1);
    assert_eq!(trade(&mut game, 0, 1), 0, "the same post");
    assert_eq!(trade(&mut game, 0, 2), 5, "the first with everybody");
    assert_eq!(trade(&mut game, 1, 0), 1);
    assert_eq!(trade(&mut game, 1, 2), 3);
}

#[cfg(any())]
fn envoys_and_levies_pay_city_state_moments() {
    let mut game = Game::new_full(2, 30, 18, 516, 300, 1, false);
    let minor = game
        .players
        .iter()
        .find(|player| player.is_city_state())
        .unwrap()
        .id;
    game.players[0].met.insert(minor);
    game.players[minor].met.insert(0);
    game.players[0].envoys_free = 3;
    game.players[0].era_score = 0;
    for _ in 0..3 {
        game.do_send_envoy(0, minor).unwrap();
    }
    assert_eq!(game.suzerain_of_uncached(minor), Some(0));
    assert_eq!(
        game.players[0].era_score, 2,
        "the city-state's first Suzerain before Medieval pays +2"
    );

    game.players[0].gold = 1_000.0;
    let levy_score = game.players[0].era_score;
    game.do_levy_military(0, minor).unwrap();
    assert!(
        matches!(game.players[0].era_score - levy_score, 1 | 2),
        "a levy pays +1, replaced by +2 when the city-state is within six tiles of an enemy"
    );
}

#[cfg(any())]
fn as_many_envoys_as_a_hostile_suzerain_topple_it() {
    let mut game = Game::new_full(2, 30, 18, 516, 300, 1, false);
    let minor = game
        .players
        .iter()
        .find(|player| player.is_city_state())
        .unwrap()
        .id;
    // Everyone has met, as whoever sends an Envoy has: a first meeting brings one.
    for (seat, others) in [(0, [1, minor]), (1, [0, minor]), (minor, [0, 1])] {
        game.players[seat].met.extend(others);
    }
    let toppled = "MOMENT_PLAYER_GAVE_ENVOY_CANCELED_SUZERAIN_DURING_WAR";
    let canceled = "MOMENT_PLAYER_GAVE_ENVOY_CANCELED_LEVY";
    game.land_envoys(1, minor, 4);
    let army = game
        .units
        .values()
        .find(|unit| unit.owner == minor)
        .map(|unit| unit.id)
        .unwrap();
    game.units.get_mut(&army).unwrap().levied_from = Some(minor);
    game.at_war.insert((0, 1));

    game.land_envoys(0, minor, 3);
    assert_eq!(game.suzerain_of_uncached(minor), Some(1));
    assert_eq!(awards(&game, 0, toppled), 0, "still one Envoy short");
    assert_eq!(awards(&game, 0, canceled), 0);

    game.land_envoys(0, minor, 1);
    assert_eq!(game.suzerain_of_uncached(minor), None);
    assert_eq!(awards(&game, 0, toppled), 1, "a tie leaves it without one");
    assert_eq!(awards(&game, 0, canceled), 1);

    game.land_envoys(0, minor, 1);
    assert_eq!(game.suzerain_of_uncached(minor), Some(0));
    assert_eq!(awards(&game, 0, toppled), 1, "nobody was left to topple");
    assert_eq!(awards(&game, 0, canceled), 1);

    // At peace with the Suzerain only the levy counts.
    game.at_war.clear();
    game.land_envoys(1, minor, 1);
    assert_eq!(game.suzerain_of_uncached(minor), None);
    assert_eq!(awards(&game, 1, toppled), 0);
    assert_eq!(awards(&game, 1, canceled), 1);
}

#[cfg(any())]
fn emergency_winners_pay_member_and_target_moments() {
    let mut game = two_player_game();
    let target_city = found_capital(&mut game, 1);
    game.players[0].era_score = 0;
    game.players[1].era_score = 0;
    let emergency = |id, contributions| Emergency {
        id,
        kind: "military".to_string(),
        target: 1,
        city: target_city,
        original_owner: 0,
        members: [0].into_iter().collect(),
        contributions,
        started: 0,
        ends: 30,
        religion: None,
        turns_held: 0,
    };

    game.active_emergencies
        .push(emergency(1, [(0, 1)].into_iter().collect()));
    game.resolve_emergency(1, true);
    assert_eq!(game.players[0].era_score, 3);

    game.active_emergencies
        .push(emergency(2, [(0, 1)].into_iter().collect()));
    game.resolve_emergency(2, false);
    assert_eq!(game.players[1].era_score, 4);
}

#[cfg(any())]
fn a_wonder_is_worth_more_while_it_is_still_current() {
    // MOMENT_BUILDING_CONSTRUCTED_GAME_ERA_WONDER is 4 and _PAST_ERA_WONDER is
    // 3. CIVVIS paid a flat 3 for every wonder.
    let rules = crate::rules::Rules::embedded();
    // pyramids unlock in the Ancient era, big_ben in the Industrial.
    let mut game = two_player_game();
    assert_eq!(game.wonder_era("pyramids"), 0);
    assert_eq!(game.wonder_era("big_ben"), 4);

    game.world_era = 0;
    assert!(game.wonder_era("pyramids") >= game.world_era, "current era");
    game.world_era = 4;
    assert!(game.wonder_era("pyramids") < game.world_era, "long past");
    let _ = rules;
}

#[cfg(any())]
fn a_golden_age_pays_its_bonus_and_banks_nothing() {
    // Every COMMEMORATION_*_QUEST modifier hangs off
    // PLAYER_ELIGIBLE_FOR_COMMEMORATION_QUEST, a TEST_ANY set whose only two
    // members are an inverted REQUIREMENT_PLAYER_HAS_GOLDEN_AGE and a
    // REQUIREMENT_PLAYER_ALWAYS_ALLOWED_COMMEMORATION_QUEST nothing in the
    // shipped data grants. So the two halves are exclusive, and a Golden Age
    // cannot finance its own successor.
    let mut game = two_player_game();
    game.players[0]
        .dedications
        .insert("free_inquiry".to_string());

    for age in ["golden", "heroic"] {
        game.players[0].age = age.to_string();
        game.players[0].era_score = 0;
        game.dedication_trigger(0, "eureka", 4);
        assert_eq!(
            game.players[0].era_score, 0,
            "a {age} Age banks no Era Score"
        );
        assert!(
            game.dedication_active(0, "free_inquiry"),
            "it is paid in the Golden-Age half instead"
        );
    }

    game.players[0].age = "normal".to_string();
    game.players[0].era_score = 0;
    game.dedication_trigger(0, "eureka", 4);
    assert_eq!(
        game.players[0].era_score, 4,
        "and a Normal Age banks, which is the whole trade"
    );
}

#[cfg(any())]
fn georgia_banks_dedication_score_during_golden_and_heroic_ages() {
    for age in ["golden", "heroic"] {
        let mut game = two_player_game();
        game.players[0].civ = "Georgia".to_string();
        game.players[0].age = age.to_string();
        game.players[0]
            .dedications
            .insert("exodus_of_the_evangelists".to_string());
        game.dedication_trigger(0, "city_converted", 1);
        assert_eq!(
            game.players[0].era_score, 2,
            "Strength in Unity failed in a {age} age"
        );
    }
}

#[cfg(any())]
fn the_trigger_tally_counts_behaviour_not_what_was_paid_for() {
    // The tally is what `projected_dedication_score` reads, so it has to be
    // the behaviour itself: kept whether or not the trigger was dedicated, and
    // kept through a Golden Age that pays nothing for it.
    let mut game = two_player_game();
    game.players[0].age = "golden".to_string();
    game.dedication_trigger(0, "eureka", 3);
    game.dedication_trigger(0, "district", 2);

    assert_eq!(game.players[0].era_triggers.get("eureka"), Some(&3));
    assert_eq!(game.players[0].era_triggers.get("district"), Some(&2));
    assert_eq!(
        game.players[0].era_score, 0,
        "counted, but not paid, and no Dedication was even held"
    );
}

#[cfg(any())]
fn a_dedication_is_projected_from_the_era_that_just_ended() {
    let mut game = two_player_game();
    game.players[0].age = "normal".to_string();
    game.dedication_trigger(0, "eureka", 5);
    game.dedication_trigger(0, "science_building", 2);
    game.dedication_trigger(0, "district", 1);
    assert_eq!(
        game.projected_dedication_score(0, "free_inquiry"),
        0,
        "an era in progress is not yet evidence"
    );

    game.players[0]
        .techs
        .insert(crate::name!("horseback_riding"));
    game.players[1]
        .techs
        .insert(crate::name!("horseback_riding"));
    // An era is held open for its shipped 40-turn minimum, so a fixture that
    // wants the next one has to stand far enough into this one.
    finish_minimum_era_countdown(&mut game);

    // Free Inquiry pays 1 per Eureka and 1 per Science building: 5 + 2.
    assert_eq!(game.projected_dedication_score(0, "free_inquiry"), 7);
    // Monumentality pays 1 per District: 1.
    assert_eq!(game.projected_dedication_score(0, "monumentality"), 1);
    // Nothing naval happened, so Hic Sunt Dracones projects nothing.
    assert_eq!(game.projected_dedication_score(0, "hic_sunt_dracones"), 0);
    assert!(
        game.players[0].era_triggers.is_empty(),
        "and the new era starts its own tally"
    );
}

#[cfg(any())]
fn the_dedication_arms_choose_differently_and_the_default_banks() {
    use crate::ai::{choose_dedications, DedicationChoice, Weights};

    // Alphabetically the Classical era offers exodus_of_the_evangelists first,
    // and that is what both AI tiers took for the whole history of the repo.
    // Ranking BOTH halves on projected Era Score lost to it 41.2% to 58.8%;
    // ranking only the half where Era Score is the objective beat it 57.7% to
    // 42.3% over a pre-registered 300 maps. See the DedicationChoice docs.
    assert_eq!(
        Weights::default().dedication_choice,
        DedicationChoice::Banking,
        "the shipped agent is the one that passed its gate"
    );
    let mut game = two_player_game();
    game.world_era = 1;
    game.players[0].age = "normal".to_string();
    game.players[0].dedication_choices = 1;
    game.players[0]
        .last_era_triggers
        .insert("eureka".to_string(), 6);

    let mut shipped = game.clone();
    choose_dedications(&mut shipped, 0, DedicationChoice::Alphabetical);
    assert!(
        shipped.players[0]
            .dedications
            .contains("exodus_of_the_evangelists"),
        "the shipped arm takes the first name in the map"
    );

    choose_dedications(&mut game, 0, DedicationChoice::Measured);
    assert!(
        game.players[0].dedications.contains("free_inquiry"),
        "six Eurekas last era say Free Inquiry, not a religion this civ has not founded"
    );
    assert_eq!(game.players[0].dedication_choices, 0);
}

#[cfg(any())]
fn a_heroic_age_takes_the_three_best_dedications() {
    use crate::ai::{choose_dedications, DedicationChoice};

    let mut game = two_player_game();
    game.world_era = 1;
    game.players[0].age = "heroic".to_string();
    game.players[0].dedication_choices = 3;
    for (trigger, count) in [("eureka", 9), ("district", 5), ("inspiration", 2)] {
        game.players[0]
            .last_era_triggers
            .insert(trigger.to_string(), count);
    }

    choose_dedications(&mut game, 0, DedicationChoice::Measured);

    let held = &game.players[0].dedications;
    assert_eq!(held.len(), 3, "a Heroic Age dedicates three times");
    assert!(held.contains("free_inquiry"), "9 Eurekas");
    assert!(held.contains("monumentality"), "5 Districts");
    assert!(held.contains("pen_brush_and_voice"), "2 Inspirations");
    assert!(
        !held.contains("exodus_of_the_evangelists"),
        "and the one with no record behind it is the one left out"
    );
}

#[cfg(any())]
fn every_dark_age_card_spans_the_eras_the_shipped_game_offers_it_in() {
    // Policies_XP1.MinimumGameEra / MaximumGameEra, as ChronologyIndex - 1.
    let rules = crate::rules::Rules::embedded();
    for (name, first, last) in [
        ("monasticism", 1, 2),
        ("inquisition", 1, 3),
        ("isolationism", 1, 4),
        ("robber_barons", 4, 6),
        ("elite_forces", 4, 8),
        ("collectivism", 5, 6),
        ("rogue_state", 6, 8),
        ("flower_power", 6, 8),
        ("cyber_warfare", 7, 8),
        ("automated_workforce", 7, 8),
        ("disinformation_campaign", 7, 8),
    ] {
        let spec = &rules.policies[name];
        assert!(spec.dark_age, "{name} is a Dark Age card");
        assert_eq!(
            spec.eras,
            Some((first, last)),
            "{name} spans the wrong eras"
        );
        assert!(!spec.offered("normal", first), "{name} needs a Dark Age");
        assert!(spec.offered("dark", first), "{name} opens at {first}");
        assert!(spec.offered("dark", last), "{name} closes after {last}");
        assert!(
            !spec.offered("dark", last + 1),
            "{name} is gone by {}",
            last + 1
        );
    }
}

#[cfg(any())]
fn the_banking_arm_ranks_only_where_era_score_is_the_objective() {
    use crate::ai::{choose_dedications, DedicationChoice};

    // A Normal or Dark Age banks Era Score, so the projection is the literal
    // objective and Banking ranks on it exactly as Measured does.
    for age in ["normal", "dark"] {
        let mut game = two_player_game();
        game.world_era = 1;
        game.players[0].age = age.to_string();
        game.players[0].dedication_choices = 1;
        game.players[0]
            .last_era_triggers
            .insert("eureka".to_string(), 6);

        choose_dedications(&mut game, 0, DedicationChoice::Banking);
        assert!(
            game.players[0].dedications.contains("free_inquiry"),
            "a {age} age banks, so six Eurekas name Free Inquiry"
        );
    }

    // A Golden or Heroic Age banks nothing, so the projection is only a
    // correlate there and Banking leaves that choice where the default puts it.
    // Ranking on a correlate is what lost the first gate.
    for age in ["golden", "heroic"] {
        let mut game = two_player_game();
        game.world_era = 1;
        game.players[0].age = age.to_string();
        game.players[0].dedication_choices = 1;
        game.players[0]
            .last_era_triggers
            .insert("eureka".to_string(), 6);

        let mut ranked = game.clone();
        choose_dedications(&mut ranked, 0, DedicationChoice::Measured);
        assert!(ranked.players[0].dedications.contains("free_inquiry"));

        choose_dedications(&mut game, 0, DedicationChoice::Banking);
        assert!(
            game.players[0]
                .dedications
                .contains("exodus_of_the_evangelists"),
            "a {age} age keeps the default choice, which is the one that wins"
        );

        let mut georgia = two_player_game();
        georgia.world_era = 1;
        georgia.players[0].civ = "Georgia".to_string();
        georgia.players[0].age = age.to_string();
        georgia.players[0].dedication_choices = 1;
        georgia.players[0]
            .last_era_triggers
            .insert("eureka".to_string(), 6);

        choose_dedications(&mut georgia, 0, DedicationChoice::Banking);
        assert!(
            georgia.players[0].dedications.contains("free_inquiry"),
            "Strength in Unity lets Georgia bank in a {age} age"
        );
    }
}

#[cfg(any())]
fn a_golden_age_dedicates_to_the_conquest_under_the_gene() {
    use crate::ai::{choose_conquest_dedications, choose_dedications, DedicationChoice};

    // A Classical Golden Age offers Exodus, Free Inquiry, Monumentality and
    // Pen, Brush and Voice. Banking keeps the alphabetical Exodus; the
    // conquest order takes Monumentality.
    let mut game = two_player_game();
    game.world_era = 1;
    game.players[0].age = "golden".to_string();
    game.players[0].dedication_choices = 1;
    game.players[0]
        .last_era_triggers
        .insert("eureka".to_string(), 6);
    let mut stock = game.clone();
    choose_dedications(&mut stock, 0, DedicationChoice::Banking);
    assert!(stock.players[0]
        .dedications
        .contains("exodus_of_the_evangelists"));

    let chosen = choose_conquest_dedications(&mut game, 0, DedicationChoice::Banking);
    assert_eq!(
        chosen.iter().map(|name| name.as_str()).collect::<Vec<_>>(),
        ["monumentality"]
    );
    assert!(game.players[0].dedications.contains("monumentality"));
    assert!(!game.players[0]
        .dedications
        .contains("exodus_of_the_evangelists"));

    // An Industrial Golden Age takes To Arms!.
    let mut industrial = two_player_game();
    industrial.world_era = 4;
    industrial.players[0].age = "golden".to_string();
    industrial.players[0].dedication_choices = 1;
    choose_conquest_dedications(&mut industrial, 0, DedicationChoice::Banking);
    assert!(industrial.players[0].dedications.contains("to_arms"));
}

#[cfg(any())]
fn a_heroic_age_takes_the_top_three_of_the_conquest_order() {
    use crate::ai::{choose_conquest_dedications, DedicationChoice};

    let mut game = two_player_game();
    game.world_era = 1;
    game.players[0].age = "heroic".to_string();
    game.players[0].dedication_choices = 3;

    let chosen = choose_conquest_dedications(&mut game, 0, DedicationChoice::Banking);
    assert_eq!(
        chosen.iter().map(|name| name.as_str()).collect::<Vec<_>>(),
        ["monumentality", "free_inquiry", "pen_brush_and_voice"]
    );
    assert!(!game.players[0]
        .dedications
        .contains("exodus_of_the_evangelists"));
}

#[cfg(any())]
fn an_age_that_banks_keeps_its_choice_under_the_conquest_gene() {
    use crate::ai::{choose_conquest_dedications, choose_dedications, DedicationChoice};

    // A Normal or Dark Age banks Era Score: the gene defers to the strategy's
    // own choice, so the outcome is the stock one.
    for age in ["normal", "dark"] {
        let mut game = two_player_game();
        game.world_era = 1;
        game.players[0].age = age.to_string();
        game.players[0].dedication_choices = 1;
        game.players[0]
            .last_era_triggers
            .insert("eureka".to_string(), 6);
        let mut stock = game.clone();
        choose_dedications(&mut stock, 0, DedicationChoice::Banking);

        let chosen = choose_conquest_dedications(&mut game, 0, DedicationChoice::Banking);
        assert!(chosen.is_empty(), "a {age} age is not the conquest order's");
        assert_eq!(game.players[0].dedications, stock.players[0].dedications);
        assert!(game.players[0].dedications.contains("free_inquiry"));
    }

    // Georgia's Strength in Unity banks in a Golden Age too.
    let mut georgia = two_player_game();
    georgia.world_era = 1;
    georgia.players[0].civ = "Georgia".to_string();
    georgia.players[0].age = "golden".to_string();
    georgia.players[0].dedication_choices = 1;
    georgia.players[0]
        .last_era_triggers
        .insert("eureka".to_string(), 6);
    let chosen = choose_conquest_dedications(&mut georgia, 0, DedicationChoice::Banking);
    assert!(chosen.is_empty());
    assert!(georgia.players[0].dedications.contains("free_inquiry"));
}

#[cfg(any())]
fn every_catalogued_moment_pays_its_score_only_inside_its_window() {
    let mut game = two_player_game();
    let catalogue: Vec<_> = game
        .rules
        .historic_moments
        .iter()
        .map(|(id, spec)| (id.to_string(), spec.clone()))
        .collect();
    assert_eq!(catalogue.len(), 149);

    for (id, spec) in catalogue {
        game.world_era = spec.minimum_game_era.unwrap_or(0);
        game.players[0].era_score = 0;
        assert!(game.add_historic_moment(0, &id), "{id} was not awardable");
        assert_eq!(game.players[0].era_score, spec.era_score, "{id}");

        if let Some(minimum) = spec.minimum_game_era.filter(|minimum| *minimum > 0) {
            game.world_era = minimum - 1;
            game.players[0].era_score = 0;
            assert!(
                !game.add_historic_moment(0, &id),
                "{id} ignored its minimum era"
            );
            assert_eq!(game.players[0].era_score, 0);
        }
        if let Some(maximum) = spec
            .maximum_game_era
            .filter(|maximum| *maximum + 1 < crate::rules::ERA_NAMES.len())
        {
            game.world_era = maximum + 1;
            game.players[0].era_score = 0;
            assert!(
                !game.add_historic_moment(0, &id),
                "{id} ignored its maximum era"
            );
            assert_eq!(game.players[0].era_score, 0);
        }
        if let Some(obsolete) = spec.obsolete_era {
            game.world_era = obsolete;
            game.players[0].era_score = 0;
            assert!(
                !game.add_historic_moment(0, &id),
                "{id} ignored ObsoleteEra"
            );
            assert_eq!(game.players[0].era_score, 0);
        }
    }
    assert!(!game.add_historic_moment(0, "MOMENT_NOT_IN_THE_RULESET"));
}

#[cfg(any())]
fn unique_replacement_districts_do_not_claim_base_district_moments() {
    let mut korea = two_player_game();
    korea.players[0].civ = "Korea".to_string();
    korea.players[0].era_score = 0;
    let seowon = korea
        .units
        .values()
        .find(|unit| unit.owner == 0)
        .unwrap()
        .pos;
    korea.note_district_completed_moments(0, "seowon", seowon);
    assert_eq!(
        korea.players[0].era_score, 4,
        "Seowon earns only the unique-district Moment"
    );
    assert!(!korea.players[0]
        .counters
        .contains_key("historic_moment:high_adjacency:campus"));

    let mut kongo = two_player_game();
    kongo.players[0].civ = "Kongo".to_string();
    kongo.players[0].era_score = 0;
    let mbanza = kongo
        .units
        .values()
        .find(|unit| unit.owner == 0)
        .unwrap()
        .pos;
    kongo.note_district_completed_moments(0, "mbanza", mbanza);
    assert_eq!(
        kongo.players[0].era_score, 4,
        "Mbanza earns only the unique-district Moment"
    );
    assert!(!kongo.players[0]
        .counters
        .contains_key("historic_moment:neighborhood_district"));
}

#[cfg(any())]
fn free_population_unique_buildings_and_prophets_reach_moment_hooks() {
    let mut game = two_player_game();
    game.players[0].civ = "Arabia".to_string();
    let city = found_capital(&mut game, 0);
    game.players[0].era_score = 0;

    game.cities.get_mut(&city).unwrap().pop = 9;
    game.increase_city_population(city, 1);
    assert_eq!(
        game.players[0].era_score, 2,
        "a granted tenth Citizen is still a world first"
    );

    game.grant_free_building_family(0, city, "university");
    assert!(game.cities[&city]
        .buildings
        .contains(&crate::name!("madrasa")));
    assert_eq!(
        game.players[0]
            .counters
            .get("historic_moment_awards:MOMENT_BUILDING_CONSTRUCTED_FIRST_UNIQUE"),
        Some(&1)
    );

    let stonehenge = game.rules.wonders["stonehenge"].clone();
    let position = game.cities[&city].pos;
    game.cities
        .get_mut(&city)
        .unwrap()
        .wonders
        .insert(crate::name!("stonehenge"), position);
    game.apply_wonder_completion_effects(0, city, "stonehenge", position, &stonehenge);
    assert!(game.players[0].prophet_pending);
    assert_eq!(
        game.players[0]
            .counters
            .get("historic_moment_awards:MOMENT_GREAT_PERSON_CREATED_GAME_ERA"),
        Some(&1)
    );
}

#[cfg(any())]
fn a_city_converted_twice_brings_its_moments_and_its_dedication_once() {
    let mut game = two_player_game();
    let _founder_city = found_capital(&mut game, 0);
    let holy_city = found_capital(&mut game, 1);
    game.players[0].religion = Some("First Faith".to_string());
    game.players[1].religion = Some("Second Faith".to_string());
    game.players[1].holy_city = Some(holy_city);
    game.cities
        .get_mut(&holy_city)
        .unwrap()
        .pressure
        .insert("First Faith".to_string(), 10_000.0);
    game.at_war.insert((0, 1));
    game.players[0].era_score = 0;
    let before = vec![(holy_city, Some("Second Faith".to_string()))];

    let (mut free, mut ours) = (game.clone(), game.clone());

    game.award_conversion_era_score(&before);
    game.award_conversion_era_score(&before);

    // 3 for an enemy's city and 4 for the Holy City of another religion.
    assert_eq!(game.players[0].era_score, 7);
    assert_eq!(game.players[0].converted_cities.len(), 1);

    // No war counts against the Free Cities, and a Holy City is one whoever holds it.
    free.revolt_to_free_cities(holy_city, 0);
    free.award_conversion_era_score(&before);
    assert_eq!(free.players[0].era_score, 4);
    ours.cities.get_mut(&holy_city).unwrap().owner = 0;
    ours.award_conversion_era_score(&before);
    assert_eq!(ours.players[0].era_score, 4);
}

#[cfg(any())]
fn final_capitals_and_invalid_casus_belli_do_not_misaward() {
    let mut conquest = two_player_game();
    let _own = found_capital(&mut conquest, 0);
    let foreign = found_capital(&mut conquest, 1);
    conquest.players[0].era_score = 0;
    conquest.transfer_city(foreign, 0, true);
    conquest.capture_rewards(0, 1, foreign, false);
    assert_eq!(
        conquest.players[0].era_score, 5,
        "the final original capital pays Final Foreign City only, not another +4"
    );

    let mut war = two_player_game();
    war.players[0].met.insert(1);
    assert!(war
        .do_declare_war_with_casus_belli(0, 1, "golden_age_war")
        .is_err());
    assert_eq!(war.players[0].era_score, 0);
}

#[cfg(any())]
fn only_a_war_with_a_cause_of_its_own_is_a_moment() {
    let mut game = two_player_game();
    found_capital(&mut game, 0);
    found_capital(&mut game, 1);
    game.players[0].met.insert(1);
    game.players[1].met.insert(0);
    game.players[0].civics.insert(crate::name!("mobilization"));
    game.players[0].era_score = 0;
    game.do_denounce(0, 1).unwrap();
    game.turn += 10;
    game.world_era = 4;
    game.players[0].dedications.insert("to_arms".to_string());
    game.players[0].age = "golden".to_string();
    let after = |cause: &str| {
        let mut game = game.clone();
        game.do_declare_war_with_casus_belli(0, 1, cause).unwrap();
        game.players[0].era_score
    };
    assert_eq!(after("formal_war"), 0);
    assert_eq!(after("golden_age_war"), 2);
}

#[cfg(any())]
fn a_city_scores_for_who_takes_it_from_whom() {
    let mut game = two_player_game();
    found_capital(&mut game, 0);
    let theirs = found_capital(&mut game, 1);
    let far = (0..40)
        .flat_map(|q| (0..40).map(move |r| (q, r)))
        .find(|pos| {
            game.map
                .get(*pos)
                .is_some_and(|tile| game.rules.is_passable(tile) && !game.rules.is_water(tile))
                && game.city_at(*pos).is_none()
        })
        .unwrap();
    game.place_city(1, far, None);
    let scored = |game: &mut Game, seat: usize, city: u32, conquest: bool| {
        game.players[seat].era_score = 0;
        game.transfer_city(city, seat, conquest);
        game.players[seat].era_score
    };
    // From the Free Cities it is nobody's capital.
    let mut free = game.clone();
    free.revolt_to_free_cities(theirs, 0);
    assert_eq!(scored(&mut free, 0, theirs, true), 0);

    assert_eq!(scored(&mut game, 0, theirs, true), 4, "a foreign capital");
    assert_eq!(scored(&mut game, 1, theirs, true), 2, "home again");
    assert_eq!(scored(&mut game, 0, theirs, true), 4);
    // Whoever gives it back gets nothing, and its founder no second time.
    game.players[0].era_score = 0;
    assert_eq!(scored(&mut game, 1, theirs, false), 0);
    assert_eq!(game.players[0].era_score, 0);
}

#[cfg(any())]
fn only_the_first_fully_promoted_governor_earns_the_moment() {
    let mut game = two_player_game();
    let city = found_capital(&mut game, 0);
    game.players[0]
        .counters
        .insert("district_governor_titles".to_string(), 20);
    game.do_appoint_governor(0, "pingala", city).unwrap();
    game.players[0]
        .governor_roster
        .get_mut("pingala")
        .unwrap()
        .promotions
        .extend(
            ["connoisseur", "researcher", "grants", "space_initiative"]
                .into_iter()
                .map(str::to_string),
        );
    game.players[0].era_score = 0;
    game.do_promote_governor(0, "pingala", "curator").unwrap();
    assert_eq!(game.players[0].era_score, 1);

    game.do_appoint_governor(0, "reyna", city).unwrap();
    game.players[0]
        .governor_roster
        .get_mut("reyna")
        .unwrap()
        .promotions
        .extend(
            [
                "harbormaster",
                "forestry_management",
                "tax_collector",
                "contractor",
            ]
            .into_iter()
            .map(str::to_string),
        );
    game.do_promote_governor(0, "reyna", "renewable_subsidizer")
        .unwrap();
    assert_eq!(
        game.players[0].era_score, 1,
        "a second Governor earns no second Moment"
    );
    assert_eq!(
        game.players[0]
            .counters
            .get("historic_moment_awards:MOMENT_GOVERNOR_FULLY_PROMOTED_FIRST"),
        Some(&1)
    );
}

/// How often `pid` was awarded `moment`.
fn awards(game: &Game, pid: usize, moment: &str) -> i64 {
    let key = format!("historic_moment_awards:{moment}");
    game.players[pid].counters.get(&key).copied().unwrap_or(0)
}

/// Two players on one grassland continent, 60 by 26 tiles, nobody on it yet
/// and nothing seen.
fn unseen_grassland() -> Game {
    let mut game = Game::new_full(2, 60, 26, 7_110, 300, 0, false);
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(uid);
    }
    for tile in game.map.tiles.values_mut() {
        *tile = crate::world::Tile::new(tile.pos);
        tile.terrain = crate::name!("grassland");
        tile.continent = Some(0);
    }
    game.map.clear_rivers();
    for pid in 0..2 {
        let player = &mut game.players[pid];
        player.explored.clear();
        player.counters = Default::default();
        player.era_score = 0;
    }
    game
}

fn at(col: i32, row: i32) -> crate::Pos {
    crate::hex::offset_to_axial(col, row)
}

#[cfg(any())]
fn a_floodable_river_a_volcano_and_each_natural_wonder_pay_one_city() {
    let mut game = unseen_grassland();
    let river = at(10, 5);
    assert!(game.map.set_river_edge(river, at(11, 5), true));
    for (tile, feature) in [
        (river, "grassland_floodplains"),
        (at(10, 7), "volcano"),
        (at(12, 6), "uluru"),
        (at(30, 6), "crater_lake"),
    ] {
        game.map.tiles.get_mut(&tile).unwrap().feature = Some(Name::new(feature));
    }
    let river = "MOMENT_CITY_BUILT_NEAR_FLOODABLE_RIVER";
    let volcano = "MOMENT_CITY_BUILT_NEAR_VOLCANO";
    let wonder = "MOMENT_CITY_BUILT_NEAR_NATURAL_WONDER";
    let counts = |game: &Game, pid| [river, volcano, wonder].map(|of| awards(game, pid, of));
    game.place_city(0, at(11, 6), None);
    assert_eq!(counts(&game, 0), [1, 1, 1]);
    game.place_city(0, at(9, 6), None);
    game.place_city(0, at(13, 6), None);
    assert_eq!(counts(&game, 0), [1, 1, 1], "beside the same three");
    game.place_city(0, at(31, 6), None);
    assert_eq!(counts(&game, 0), [1, 1, 2], "another Natural Wonder");
    // Each player has their own first.
    game.place_city(1, at(10, 6), None);
    assert_eq!(counts(&game, 1), [1, 1, 1]);
}

#[cfg(any())]
fn a_homeland_is_nobodys_find_and_another_continent_pays_who_sees_it_first() {
    let find = "MOMENT_FIND_NEW_CONTINENT_FIRST_IN_WORLD";
    let mut game = unseen_grassland();
    for tile in game.map.tiles.values_mut() {
        let col = crate::hex::axial_to_offset(tile.pos.0, tile.pos.1).0;
        tile.continent = Some(match col {
            0..=19 => 0,
            20..=39 => 1,
            _ => 2,
        });
    }
    // The second player's people start across the border, in sight of ours.
    game.place_new_unit("settler", 1, at(28, 13)).unwrap();
    game.place_new_unit("settler", 0, at(8, 13)).unwrap();
    game.refresh_all_visibility();
    assert_eq!([awards(&game, 0, find), awards(&game, 1, find)], [0, 0]);

    // Their homeland is no find of ours, the empty continent is.
    game.place_new_unit("scout", 0, at(22, 13)).unwrap();
    game.refresh_all_visibility();
    assert_eq!(awards(&game, 0, find), 0, "somebody's home");
    game.place_new_unit("scout", 0, at(42, 13)).unwrap();
    game.refresh_all_visibility();
    assert_eq!(awards(&game, 0, find), 1);
    game.place_new_unit("scout", 1, at(44, 13)).unwrap();
    game.refresh_all_visibility();
    assert_eq!(awards(&game, 1, find), 0, "found before");
}

#[cfg(any())]
fn a_second_continent_in_sight_of_the_start_pays_before_a_city_stands() {
    let mut game = unseen_grassland();
    for tile in game.map.tiles.values_mut() {
        if crate::hex::axial_to_offset(tile.pos.0, tile.pos.1).0 >= 20 {
            tile.continent = Some(1);
        }
    }
    game.place_new_unit("settler", 0, at(19, 13)).unwrap();
    game.refresh_all_visibility();
    let find = "MOMENT_FIND_NEW_CONTINENT_FIRST_IN_WORLD";
    assert_eq!(awards(&game, 0, find), 1);
}
