use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;

/// A Religion seat at war with its only rival, two Archers at home and
/// Machinery known.
fn at_war() -> (Game, AdvancedAi, Vec<u32>) {
    let mut g = Game::new_full(2, 24, 16, 366_400, 250, 0, false);
    g.units.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
    }
    g.found_city_for(0, (4, 4), None);
    g.found_city_for(1, (18, 10), None);
    g.current = 0;
    g.turn = 125;
    g.at_war.insert((0, 1));
    g.players[0].techs.insert(crate::name!("machinery"));
    g.players[0].civics.extend(
        ["political_philosophy", "feudalism", "military_training"]
            .into_iter()
            .map(Name::new),
    );
    g.players[0].government = Some("monarchy".to_string());
    let units = [(4, 4), (4, 5)]
        .into_iter()
        .map(|pos| g.spawn_test_unit("archer", 0, pos))
        .collect();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    ai.enable_war_seats_the_upgrade_card();
    (g, ai, units)
}

#[test]
fn the_gene_is_off_by_default() {
    opt_in_off_in_both_controllers(
        "war-seats-the-upgrade-card",
        |ai| ai.war_seats_the_upgrade_card,
        AdvancedAi::enable_war_seats_the_upgrade_card,
        AdvancedAi::disable_war_seats_the_upgrade_card,
    );
}

#[test]
fn a_religion_seat_at_war_asks_for_the_card() {
    let (mut g, mut ai, _) = at_war();
    g.players[0].civics.insert(crate::name!("mercenaries"));
    assert_eq!(
        ai.domination_upgrade_policy(&g, 0),
        Some("professional_army")
    );
    ai.disable_war_seats_the_upgrade_card();
    assert!(ai.domination_upgrade_policy(&g, 0).is_none());
}

#[test]
fn at_peace_nothing_changes() {
    let (mut g, ai, _) = at_war();
    g.players[0].civics.insert(crate::name!("mercenaries"));
    g.at_war.clear();
    assert!(ai.domination_upgrade_policy(&g, 0).is_none());
    assert!(ai.domination_upgrade_civic_goal(&g, 0).is_none());
}

#[test]
fn one_waiting_soldier_does_not_seat_the_card() {
    let (mut g, ai, units) = at_war();
    g.players[0].civics.insert(crate::name!("mercenaries"));
    g.remove_unit(units[1]);
    assert!(ai.domination_upgrade_policy(&g, 0).is_none());
    // A card already held stays for the last one.
    g.players[0]
        .policies
        .insert(crate::name!("professional_army"));
    assert_eq!(
        ai.domination_upgrade_policy(&g, 0),
        Some("professional_army")
    );
}

#[test]
fn the_civic_is_a_goal_only_when_it_comes_next() {
    let (mut g, ai, _) = at_war();
    assert!(g.available_civics(0).contains(&crate::name!("mercenaries")));
    assert_eq!(ai.domination_upgrade_civic_goal(&g, 0), Some("mercenaries"));
    g.players[0]
        .civics
        .remove(&crate::name!("military_training"));
    assert!(ai.domination_upgrade_civic_goal(&g, 0).is_none());
}
