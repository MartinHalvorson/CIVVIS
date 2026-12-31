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
    ai.measure_the_league_deck(&mut g, &now, &mut deck, &BTreeMap::new());
    let craftsmen = crate::name!("craftsmen");
    let keeps = |deck: &Deck, card| AdvancedAi::outearns_the_claim(&now, deck, card, craftsmen);
    assert!(deck.measured[&craftsmen] > 0.0, "{:?}", deck.measured);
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
