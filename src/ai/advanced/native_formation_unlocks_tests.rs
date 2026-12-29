//! Native formation choices use the host civilization's own civic thresholds.

use super::*;

fn formation_board(civ: &str, observed: bool, civic: Name) -> (Game, u32, u32) {
    let mut g = Game::new_full(2, 24, 16, 171_802, 250, 0, false);
    for id in g.player_unit_ids(0) {
        g.remove_unit(id);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
    }
    g.players[0].civ = civ.to_owned();
    g.players[0].civics.clear();
    g.players[0].civics.insert(civic);
    if observed {
        g.host_observed = std::sync::Arc::new([(9, 7), (10, 7)].into_iter().collect());
    }
    // Enough combat bodies to combine the adjacent Archers exactly once.
    // Neither reinforcement nor a second candidate interferes.
    for pos in [(3, 4), (6, 5), (9, 4), (12, 5)] {
        g.spawn_test_unit("warrior", 0, pos);
    }
    let archer = g.spawn_test_unit("archer", 0, (9, 7));
    let partner = g.spawn_test_unit("archer", 0, (10, 7));
    (g, archer, partner)
}

#[cfg(any())]
fn native_shaka_forms_a_land_corps_at_mercenaries() {
    let (mut g, archer, partner) = formation_board("Zulu", true, crate::name!("mercenaries"));
    assert_eq!(g.can_combine_units(0, archer, partner), Some(1));
    AdvancedAi::new().advanced_formations(&mut g, 0);
    assert_eq!(g.player_unit_ids(0).len(), 5);
    assert_eq!(g.units[&archer].formation, 1);
    assert!(!g.units.contains_key(&partner));
}

#[cfg(any())]
fn native_shaka_forms_a_land_army_at_nationalism() {
    let (mut g, archer, partner) = formation_board("Zulu", true, crate::name!("nationalism"));
    g.units.get_mut(&archer).unwrap().formation = 1;
    assert!(!g.players[0].civics.contains(&crate::name!("mobilization")));
    assert_eq!(g.can_combine_units(0, archer, partner), Some(2));
    AdvancedAi::new().advanced_formations(&mut g, 0);
    assert_eq!(g.player_unit_ids(0).len(), 5);
    assert_eq!(g.units[&archer].formation, 2);
}

#[cfg(any())]
fn neither_a_non_zulu_native_seat_nor_a_standalone_zulu_changes_its_corps_unlock() {
    let (mut native, archer, _) = formation_board("Rome", true, crate::name!("mercenaries"));
    let ai = AdvancedAi::new();
    ai.advanced_formations(&mut native, 0);
    assert_eq!(native.units[&archer].formation, 0);
    native.players[0].civics.insert(crate::name!("nationalism"));
    ai.advanced_formations(&mut native, 0);
    assert_eq!(native.units[&archer].formation, 1);

    let (mut standalone, archer, _) = formation_board("Zulu", false, crate::name!("mercenaries"));
    AdvancedAi::legacy().advanced_formations(&mut standalone, 0);
    assert_eq!(standalone.units[&archer].formation, 0);
}

#[cfg(any())]
fn native_early_formation_still_requires_a_ready_unit_and_enough_bodies() {
    let (mut g, archer, partner) = formation_board("Zulu", true, crate::name!("mercenaries"));
    let ai = AdvancedAi::new();
    // The one that gives the order needs Movement; the one that joins it does not.
    g.units.get_mut(&archer).unwrap().moves_left = 0.0;
    ai.advanced_formations(&mut g, 0);
    assert_eq!(g.units[&archer].formation, 0);

    g.units.get_mut(&archer).unwrap().moves_left = 2.0;
    let reserve_body = g
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| *uid != archer && *uid != partner)
        .unwrap();
    g.remove_unit(reserve_body);
    ai.advanced_formations(&mut g, 0);
    assert_eq!(g.units[&archer].formation, 0);
    assert_eq!(g.player_unit_ids(0).len(), 5);
}

#[cfg(any())]
fn shakas_mercenaries_unlock_does_not_authorize_a_naval_fleet() {
    let (mut g, archer, partner) = formation_board("Zulu", true, crate::name!("mercenaries"));
    let a = g.units[&archer].pos;
    let b = g.units[&partner].pos;
    g.remove_unit(archer);
    g.remove_unit(partner);
    for pos in [a, b] {
        g.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("coast");
        g.spawn_test_unit("galley", 0, pos);
    }
    AdvancedAi::new().advanced_formations(&mut g, 0);
    assert!(g.units.values().all(|unit| unit.formation == 0));
    assert_eq!(g.player_unit_ids(0).len(), 6);
}

#[cfg(any())]
fn native_stack_is_not_spent_and_an_already_adjacent_pair_can_form() {
    let (mut g, archer, adjacent) = formation_board("Zulu", true, crate::name!("mercenaries"));
    let home = g.units[&archer].pos;
    let stacked = g.spawn_test_unit("archer", 0, home);
    g.units.get_mut(&archer).unwrap().xp = 35;
    g.units.get_mut(&stacked).unwrap().xp = 30;

    assert_eq!(g.can_combine_units(0, archer, stacked), None);
    assert_eq!(g.can_combine_units(0, archer, adjacent), Some(1));
    AdvancedAi::new().advanced_formations(&mut g, 0);
    assert_eq!(g.units[&archer].formation, 1);
    assert!(!g.units.contains_key(&adjacent));
    assert_eq!(g.units[&stacked].formation, 0);
    assert!(g.units[&stacked].moves_left > 0.0);
}

#[cfg(any())]
fn a_same_plot_army_pair_has_to_unstack_first() {
    for observed in [true, false] {
        let (mut g, archer, adjacent) =
            formation_board("Zulu", observed, crate::name!("nationalism"));
        let home = g.units[&archer].pos;
        g.units.get_mut(&archer).unwrap().formation = 1;
        let stacked = g.spawn_test_unit("archer", 0, home);
        assert_eq!(g.can_combine_units(0, archer, adjacent), Some(2));
        assert_eq!(g.can_combine_units(0, archer, stacked), None);
    }
}
