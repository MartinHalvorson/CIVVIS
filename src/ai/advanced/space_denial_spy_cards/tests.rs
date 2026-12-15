use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;

/// Communism (one Diplomatic seat, one wildcard) with Gunboat Diplomacy in
/// the Diplomatic seat and Cryptography in the wildcard, both cards the
/// Culture portfolio wants; Diplomatic Service and Cold War adopted, so
/// Machiavellianism and Cryptography are on the menu; seat 1 a met rival
/// with `projects` space projects landed.
fn board(target: VictoryTarget, projects: usize) -> (Game, AdvancedAi) {
    let mut game = Game::new(2, 24, 16, 936_017, 200, 0);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|id| game.units[id].kind == "settler")
        .unwrap();
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    game.players[0].government = Some("communism".to_string());
    game.players[0].civics.extend([
        crate::name!("code_of_laws"),
        crate::name!("political_philosophy"),
        crate::name!("ideology"),
        crate::name!("class_struggle"),
        crate::name!("diplomatic_service"),
        crate::name!("cold_war"),
    ]);
    game.players[0].policies.clear();
    game.players[0].policies.extend([
        crate::name!("gunboat_diplomacy"),
        crate::name!("cryptography"),
    ]);
    game.record_contact(0, 1);
    for project in ["launch_earth_satellite", "launch_moon_landing"]
        .into_iter()
        .take(projects)
    {
        game.players[1].science_projects.insert(project.to_string());
    }
    let mut ai = AdvancedAi::targeting(target);
    let strategy = match target {
        VictoryTarget::Science => GrandStrategy::Science,
        VictoryTarget::Domination => GrandStrategy::Conquest,
        _ => GrandStrategy::Culture,
    };
    ai.plan = Some(StrategicPlan {
        strategy,
        target_player: Some(1),
        target_city: None,
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: game.turn,
        rush: false,
    });
    (game, ai)
}

fn slotted(game: &Game, card: &str) -> bool {
    game.players[0].policies.contains(&Name::new(card))
}

fn deck(game: &mut Game, ai: &AdvancedAi) {
    let strategy = ai.plan.as_ref().unwrap().strategy;
    ai.strategic_policies(game, 0, strategy);
}

#[cfg(any())]
fn the_gene_ships_off() {
    opt_in_off_in_both_controllers("space-denial-slots-the-spy-cards", |ai| {
        ai.space_denial_slots_the_spy_cards
    });
}

#[cfg(any())]
fn off_the_culture_deck_keeps_gunboat_diplomacy_and_never_asks_for_machiavellianism() {
    let (mut game, ai) = board(VictoryTarget::Culture, 2);
    assert!(game
        .available_policies(0)
        .contains(&crate::name!("machiavellianism")));
    assert!(ai.denial_spy_cards(&game, 0).is_empty());
    deck(&mut game, &ai);
    assert!(slotted(&game, "gunboat_diplomacy") && slotted(&game, "cryptography"));
    assert!(!slotted(&game, "machiavellianism"));
}

#[cfg(any())]
fn on_a_culture_seat_against_a_decisive_racer_slots_both_spy_cards() {
    let (mut game, mut ai) = board(VictoryTarget::Culture, 2);
    ai.enable_space_denial_slots_the_spy_cards();
    assert_eq!(
        ai.denial_spy_cards(&game, 0),
        vec!["machiavellianism", "cryptography"]
    );
    deck(&mut game, &ai);
    assert!(
        slotted(&game, "machiavellianism") && slotted(&game, "cryptography"),
        "{:?}",
        game.players[0].policies
    );
    assert!(!slotted(&game, "gunboat_diplomacy"));
    // A second pass is stable: the spy cards hold their seats.
    deck(&mut game, &ai);
    assert!(slotted(&game, "machiavellianism") && slotted(&game, "cryptography"));
}

#[cfg(any())]
fn on_a_domination_seat_slots_them_too() {
    let (mut game, mut ai) = board(VictoryTarget::Domination, 2);
    ai.enable_space_denial_slots_the_spy_cards();
    deck(&mut game, &ai);
    assert!(
        slotted(&game, "machiavellianism"),
        "{:?}",
        game.players[0].policies
    );
}

#[cfg(any())]
fn on_a_headless_science_seat_reads_as_off() {
    let (mut game, ai) = posted_science_spy(2);
    game.host_policy_windows.clear();
    assert!(ai.denial_spy_cards(&game, 0).is_empty());
    let mut control = game.clone();
    let (_, off) = board(VictoryTarget::Science, 2);
    deck(&mut game, &ai);
    deck(&mut control, &off);
    assert_eq!(game.players[0].policies, control.players[0].policies);
    assert!(!slotted(&game, "machiavellianism"));
}

const SCIENCE_SPY: u32 = 80_015;

fn posted_science_spy(projects: usize) -> (Game, AdvancedAi) {
    let (mut game, mut ai) = board(VictoryTarget::Science, projects);
    let settler = game
        .player_unit_ids(1)
        .into_iter()
        .find(|id| game.units[id].kind == "settler")
        .unwrap();
    let pos = game.units[&settler].pos;
    let city = game.found_city_for(1, pos, None);
    let turn = game.turn;
    game.spies.insert(
        SCIENCE_SPY,
        crate::game::Spy {
            id: SCIENCE_SPY,
            owner: 0,
            level: 1,
            promotions: Default::default(),
            city: Some(city),
            ready_turn: turn,
            mission: None,
            sources_city: None,
            sources_until: 0,
            captured_by: None,
        },
    );
    game.host_policy_windows
        .insert(0, crate::game::HostPolicyWindow { turn, open: true });
    ai.enable_space_denial_slots_the_spy_cards();
    (game, ai)
}

#[cfg(any())]
fn trailing_science_uses_a_free_native_window_with_a_posted_spy() {
    let (mut game, ai) = posted_science_spy(2);
    game.players[0].civics.remove(&crate::name!("cold_war"));
    game.players[0]
        .policies
        .remove(&crate::name!("cryptography"));
    assert_eq!(ai.denial_spy_cards(&game, 0), ["machiavellianism"]);
    deck(&mut game, &ai);
    assert!(slotted(&game, "machiavellianism"));
    assert!(!slotted(&game, "cryptography"));
}

#[cfg(any())]
fn trailing_science_prefers_cryptography_when_the_host_offers_it() {
    let (mut game, ai) = posted_science_spy(2);
    game.players[0]
        .policies
        .remove(&crate::name!("cryptography"));
    game.players[0]
        .policies
        .insert(crate::name!("machiavellianism"));
    assert_eq!(ai.denial_spy_cards(&game, 0), ["cryptography"]);
    assert!(AdvancedAi::denial_spy_card_may_displace(
        &game,
        &["cryptography"],
        0,
        "cryptography",
        "machiavellianism",
        &|_: &str| false,
    ));
    deck(&mut game, &ai);
    assert!(slotted(&game, "cryptography"));
}

#[cfg(any())]
fn science_can_give_an_unwanted_wildcard_seat_to_cryptography() {
    let (game, _) = posted_science_spy(2);
    let protected = |card: &str| AdvancedAi::denial_spy_card_spares_research(&game.rules, card);
    let desired = [
        "cryptography",
        "international_space_agency",
        "levee_en_masse",
    ];
    let may = |current| {
        AdvancedAi::science_denial_spy_card_may_displace(
            &game,
            &desired,
            0,
            "cryptography",
            current,
            &protected,
        )
    };
    assert!(may("after_action_reports"), "an unwanted wildcard donor");
    assert!(!may("international_space_agency"), "a wanted Science card");
    assert!(!may("natural_philosophy"), "even an unwanted Science card");
    assert!(
        !may("five_year_plan"),
        "Campus adjacency still pays Science"
    );
    assert!(
        !may("future_victory_science"),
        "Spaceport power and Aluminum survive"
    );
    assert!(!may("levee_en_masse"), "a wanted non-Diplomatic card");
}

#[cfg(any())]
fn science_requires_the_same_open_turn_and_a_spy_in_racer_territory() {
    let (mut game, ai) = posted_science_spy(2);
    game.host_policy_windows.get_mut(&0).unwrap().open = false;
    assert!(ai.denial_spy_cards(&game, 0).is_empty());
    game.host_policy_windows.get_mut(&0).unwrap().open = true;
    game.turn += 1;
    assert!(ai.denial_spy_cards(&game, 0).is_empty());
    game.host_policy_windows.get_mut(&0).unwrap().turn = game.turn;
    let spy = game.spies[&SCIENCE_SPY].clone();
    game.spies.get_mut(&SCIENCE_SPY).unwrap().captured_by = Some(1);
    assert!(ai.denial_spy_cards(&game, 0).is_empty());
    let home = game.player_city_ids(0)[0];
    game.spies.insert(
        SCIENCE_SPY,
        crate::game::Spy {
            city: Some(home),
            ..spy
        },
    );
    assert!(ai.denial_spy_cards(&game, 0).is_empty());
}

#[cfg(any())]
fn science_needs_a_rival_ahead_in_projects_or_in_observed_flight_time() {
    let (early, ai) = posted_science_spy(1);
    assert!(ai.denial_spy_cards(&early, 0).is_empty());
    let (mut game, ai) = posted_science_spy(2);
    game.players[0].science_projects = game.players[1].science_projects.clone();
    assert!(
        ai.denial_spy_cards(&game, 0).is_empty(),
        "tied before launch"
    );
    game.players[0]
        .science_projects
        .insert("launch_mars_colony".into());
    assert!(
        ai.denial_spy_cards(&game, 0).is_empty(),
        "our projects lead"
    );
    game.players[0]
        .science_projects
        .insert("exoplanet_expedition".into());
    game.players[1].science_projects = game.players[0].science_projects.clone();
    assert!(
        ai.denial_spy_cards(&game, 0).is_empty(),
        "no public flight time"
    );
    let stats = std::sync::Arc::make_mut(&mut game.observed_public_empire_stats);
    for (pid, points, speed) in [(0, 10.0, 1.0), (1, 5.0, 2.0)] {
        stats.insert(
            pid,
            crate::game::ObservedPublicEmpireStats {
                science_victory_points: Some(points),
                science_victory_points_per_turn: Some(speed),
                science_victory_points_needed: Some(25.0),
                ..Default::default()
            },
        );
    }
    assert_eq!(ai.denial_spy_cards(&game, 0), ["cryptography"]);
    std::sync::Arc::make_mut(&mut game.observed_public_empire_stats)
        .get_mut(&1)
        .unwrap()
        .science_victory_points_per_turn = Some(1.0);
    assert!(ai.denial_spy_cards(&game, 0).is_empty(), "our flight leads");
}

#[cfg(any())]
fn on_without_a_racer_reads_as_off() {
    let (mut game, mut ai) = board(VictoryTarget::Culture, 1);
    ai.enable_space_denial_slots_the_spy_cards();
    assert!(ai.denial_spy_racers(&game, 0).is_empty());
    assert!(ai.denial_spy_cards(&game, 0).is_empty());
    deck(&mut game, &ai);
    assert!(slotted(&game, "gunboat_diplomacy"));
    assert!(!slotted(&game, "machiavellianism"));
}

#[cfg(any())]
fn on_with_the_science_victory_off_reads_as_off() {
    let (mut game, mut ai) = board(VictoryTarget::Culture, 2);
    game.victory_conditions.science = false;
    ai.enable_space_denial_slots_the_spy_cards();
    assert!(ai.denial_spy_cards(&game, 0).is_empty());
}

#[cfg(any())]
fn the_cards_go_just_ahead_of_the_first_ordinary_diplomatic_card() {
    let (game, _) = board(VictoryTarget::Culture, 2);
    let mut desired = vec![
        "music_censorship",
        "heritage_tourism",
        "gunboat_diplomacy",
        "cryptography",
        "levee_en_masse",
    ];
    let protected = |card: &str| card == "music_censorship";
    AdvancedAi::place_denial_spy_cards(
        &game,
        &mut desired,
        &["machiavellianism", "cryptography"],
        &protected,
        None,
    );
    assert_eq!(
        desired,
        vec![
            "music_censorship",
            "heritage_tourism",
            "machiavellianism",
            "cryptography",
            "gunboat_diplomacy",
            "levee_en_masse",
        ]
    );
}

#[cfg(any())]
fn collective_activism_keeps_its_place_ahead_of_the_spy_cards() {
    let (game, _) = board(VictoryTarget::Culture, 2);
    let mut desired = vec![
        "heritage_tourism",
        "collective_activism",
        "gunboat_diplomacy",
    ];
    AdvancedAi::place_denial_spy_cards(
        &game,
        &mut desired,
        &["machiavellianism", "cryptography"],
        &|_: &str| false,
        None,
    );
    assert_eq!(
        desired,
        vec![
            "heritage_tourism",
            "collective_activism",
            "machiavellianism",
            "cryptography",
            "gunboat_diplomacy",
        ]
    );
    assert!(!AdvancedAi::denial_spy_card_may_displace(
        &game,
        &desired,
        2,
        "machiavellianism",
        "collective_activism",
        &|_: &str| false,
    ));
}

#[cfg(any())]
fn science_research_keeps_priority_and_cannot_fund_a_spy_card() {
    let (mut game, ai) = posted_science_spy(2);
    game.players[0].civics.insert(crate::name!("globalization"));
    let research = "international_space_agency";
    assert!(game.available_policies(0).contains(&Name::new(research)));
    assert!(AdvancedAi::denial_spy_card_spares_research(
        &game.rules,
        "integrated_space_cell"
    ));
    assert!(AdvancedAi::denial_spy_card_spares_research(
        &game.rules,
        "raj"
    ));
    let protected = |card: &str| AdvancedAi::denial_spy_card_spares_research(&game.rules, card);
    let mut desired = vec!["merchant_confederation", research, "gunboat_diplomacy"];
    AdvancedAi::place_denial_spy_cards(&game, &mut desired, &DENIAL_SPY_CARDS, &protected, Some(0));
    assert_eq!(
        desired,
        vec![
            "merchant_confederation",
            research,
            "machiavellianism",
            "cryptography",
            "gunboat_diplomacy",
        ]
    );
    assert!(!AdvancedAi::denial_spy_card_may_displace(
        &game,
        &desired,
        2,
        "machiavellianism",
        research,
        &protected
    ));
    // Even ordinary fallback swaps must not evict it when outside the plan.
    game.players[0]
        .policies
        .remove(&crate::name!("gunboat_diplomacy"));
    game.players[0].policies.insert(Name::new(research));
    deck(&mut game, &ai);
    assert!(slotted(&game, research));
}

#[cfg(any())]
fn a_spy_card_displaces_only_a_later_ordinary_diplomatic_card() {
    let (game, _) = board(VictoryTarget::Culture, 2);
    let desired = vec![
        "music_censorship",
        "merchant_confederation",
        "machiavellianism",
        "gunboat_diplomacy",
        "ecommerce",
    ];
    let protected = |card: &str| card == "music_censorship";
    let may = |current: &str| {
        AdvancedAi::denial_spy_card_may_displace(
            &game,
            &desired,
            2,
            "machiavellianism",
            current,
            &protected,
        )
    };
    assert!(may("gunboat_diplomacy"), "ranked after it");
    assert!(
        may("charismatic_leader"),
        "a Diplomatic card the deck does not want"
    );
    assert!(!may("merchant_confederation"), "ranked ahead of it");
    assert!(!may("music_censorship"), "protected");
    assert!(!may("ecommerce"), "not a Diplomatic card");
    assert!(!may("cryptography"), "the other spy card");
}
