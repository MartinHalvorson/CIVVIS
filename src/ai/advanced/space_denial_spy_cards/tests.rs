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
    (game, ai)
}

#[test]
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

#[test]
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

#[test]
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

#[test]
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

#[test]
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
