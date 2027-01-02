use super::*;
use crate::game::GameOptions;
use crate::setup::BaseRuleset;

/// A major with a capital, a bare Industrial Zone in it and no units. Its one military
/// seat holds Craftsmen, which the Science plan does not name, and Levee en Masse, which it
/// does, is on the menu.
fn workshop(ruleset: BaseRuleset) -> (Game, AdvancedAi) {
    let mut g = Game::new_with(GameOptions {
        base_ruleset: ruleset,
        ..GameOptions::new(2, 32, 20, 22_024, 250, 0)
    });
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    let city = g.found_city_for(0, crate::hex::offset_to_axial(6, 6), None);
    g.found_city_for(1, crate::hex::offset_to_axial(25, 10), None);
    crate::game::install_test_district(&mut g, city, "industrial_zone");
    for unit in g.player_unit_ids(0) {
        g.remove_unit(unit);
    }
    let player = &mut g.players[0];
    player.government = Some("chiefdom".into());
    for civic in ["code_of_laws", "guilds", "mobilization"] {
        player.civics.insert(Name::new(civic));
    }
    player.policies.insert(crate::name!("craftsmen"));
    g.board_written();
    let levee = crate::name!("levee_en_masse");
    assert!(g.available_policies(0).contains(&levee));
    (g, AdvancedAi::targeting(VictoryTarget::Science))
}

#[test]
fn a_card_that_pays_keeps_its_seat_in_a_league_game() {
    for (ruleset, stays) in [
        (BaseRuleset::Bbg, true),
        (BaseRuleset::CplPractice, true),
        (BaseRuleset::Civ6, false),
    ] {
        let (mut g, ai) = workshop(ruleset);
        ai.strategic_policies(&mut g, 0, GrandStrategy::Science);
        let held = &g.players[0].policies;
        assert_eq!(
            held.contains(&crate::name!("craftsmen")),
            stays,
            "{ruleset:?}: {held:?}"
        );
    }
}

#[test]
fn a_card_that_answers_a_danger_does_not_have_to_compare() {
    let (mut g, ai) = workshop(BaseRuleset::Bbg);
    let now = ai.policy_outlook(&g, 0, GrandStrategy::Science);
    let mut deck = ai.wanted_cards(&g, &now);
    ai.measure_the_league_deck(&mut g, &now, &mut deck);
    let craftsmen = crate::name!("craftsmen");
    let keeps = |deck: &Deck, card| AdvancedAi::outearns_the_claim(&now, deck, card, craftsmen);
    assert!(deck.measured.get(craftsmen) > Some(0.0));
    assert!(keeps(&deck, "levee_en_masse"));
    // Not one of the plan's, and one that wins the game.
    assert!(!keeps(&deck, "praetorium"));
    assert!(!keeps(&deck, "integrated_space_cell"));
    deck.upkeep.emergency = true;
    assert!(!keeps(&deck, "levee_en_masse"));
}

/// The league retires Professional Army at Nationalism, before Force Modernization.
#[test]
fn a_league_army_is_upgraded_with_the_leagues_card() {
    let (mut g, _) = workshop(BaseRuleset::Bbg);
    let ai = AdvancedAi::targeting(VictoryTarget::Domination);
    for civic in ["mercenaries", "nationalism"] {
        g.players[0].civics.insert(Name::new(civic));
    }
    g.players[0].techs.insert(crate::name!("archery"));
    for x in 7..11 {
        g.spawn_test_unit("slinger", 0, crate::hex::offset_to_axial(x, 6));
    }
    g.board_written();
    assert_eq!(
        ai.domination_upgrade_policy(&g, 0),
        Some("military_standardization")
    );
}

/// An empire under Democracy, all of whose card seats are taken, with works of Music in its
/// Broadcast Center and a Trade Route to the one rival it has met.
fn concert_hall(ruleset: BaseRuleset) -> Game {
    let (mut g, _) = workshop(ruleset);
    let (city, abroad) = (g.player_city_ids(0)[0], g.player_city_ids(1)[0]);
    crate::game::install_test_district(&mut g, city, "theater_square");
    (g.cities.get_mut(&city).unwrap().buildings)
        .extend(["amphitheater", "art_museum", "broadcast_center"].map(Name::new));
    for _ in 0..3 {
        g.grant_great_work(0, "music", 5, "Test fixture");
    }
    g.record_contact(0, 1);
    g.routes.push(crate::game::TradeRoute {
        origin: city,
        dest: abroad,
        owner: 0,
        ends: g.turn + 30,
    });
    let civics: Vec<Name> = g.rules.civics.keys().copied().collect();
    let player = &mut g.players[0];
    player.civics.extend(civics);
    player.government = Some("democracy".into());
    player.policies.clear();
    g.board_written();
    for card in [
        "ecommerce",
        "market_economy",
        "public_works",
        "collectivization",
    ] {
        let _ = g.apply(
            0,
            &Action::SlotPolicy {
                policy: Name::new(card),
            },
        );
    }
    while let Some(card) = (g.available_policies(0).into_iter()).find(|&card| {
        !TOURISM.contains(&card.as_str())
            && g.apply(0, &Action::SlotPolicy { policy: card }).is_ok()
    }) {
        assert!(g.players[0].policies.contains(&card));
    }
    g
}

const TOURISM: [&str; 3] = [
    "heritage_tourism",
    "satellite_broadcasts",
    "online_communities",
];

#[test]
fn a_card_brings_the_tourism_of_our_music_and_our_routes() {
    let mut g = concert_hall(BaseRuleset::CplPractice);
    let brings = |g: &Game, card: &str| g.tourism_a_card_brings(0, Name::new(card));
    // The Broadcast Center houses two of the three works. Each brings 8, and the card
    // adds twice that.
    assert_eq!(brings(&g, "satellite_broadcasts"), 32.0);
    assert_eq!(
        brings(&g, "online_communities"),
        g.tourism_per_turn(0) / 2.0
    );
    assert_eq!(brings(&g, "heritage_tourism"), 0.0);
    assert_eq!(brings(&g, "ecommerce"), 0.0);
    g.routes.clear();
    g.board_written();
    assert_eq!(brings(&g, "online_communities"), 0.0);
}

#[test]
fn a_culture_seat_in_a_league_game_holds_the_cards_that_bring_tourism() {
    for (objective, target, holds) in [
        (GrandStrategy::Culture, VictoryTarget::Culture, true),
        (GrandStrategy::Science, VictoryTarget::Science, false),
    ] {
        let mut g = concert_hall(BaseRuleset::CplPractice);
        let ai = AdvancedAi::targeting(target);
        ai.strategic_policies(&mut g, 0, objective);
        let held = &g.players[0].policies;
        for card in ["satellite_broadcasts", "online_communities"] {
            assert_eq!(held.contains(&Name::new(card)), holds, "{card}: {held:?}");
        }
    }
}

/// The base review prices yields alone, and dropped them again every time.
#[test]
fn the_base_review_leaves_the_cards_that_bring_tourism() {
    let mut g = concert_hall(BaseRuleset::CplPractice);
    let ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.strategic_policies(&mut g, 0, GrandStrategy::Culture);
    let w = ai.base.w.clone();
    crate::ai::policy_deck::revise_policy_deck(&mut g, 0, &w, None, false, false, true);
    for card in ["satellite_broadcasts", "online_communities"] {
        assert!(g.players[0].policies.contains(&Name::new(card)), "{card}");
    }
}
