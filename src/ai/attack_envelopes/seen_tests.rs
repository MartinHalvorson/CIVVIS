use super::*;
use crate::game::Game;

/// Two majors at war on open grassland: our Warrior at (10, 10), theirs an
/// Archer six tiles east, out of a Warrior's two-tile sight.
fn board() -> (Game, u32) {
    let mut g = Game::new_full(2, 40, 24, 81_804, 300, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    g.spawn_test_unit("warrior", 0, (10, 10));
    let archer = g.spawn_test_unit("archer", 1, (16, 10));
    (g, archer)
}

/// A fog-honest seat reads the envelope of a hostile it can see and no
/// other, and reads the same table again while nothing changed; a seat that
/// reads through fog (the frozen anchor) gets every hostile.
#[cfg(any())]
fn a_fog_honest_seat_reads_only_the_envelopes_of_hostiles_in_sight() {
    let (mut g, archer) = board();
    let mut ai = BasicAi::new();
    let holds = |table: &AttackEnvelopes| table.iter().any(|(uid, _)| *uid == archer);
    assert!(holds(&ai.enemy_attack_envelopes(&g, 0)), "off");
    ai.fog_honest_targets = true;
    assert!(!holds(&ai.enemy_attack_envelopes(&g, 0)), "in the fog");
    g.spawn_test_unit("builder", 0, (15, 11));
    let seen = ai.enemy_attack_envelopes(&g, 0);
    assert!(holds(&seen), "in sight");
    assert!(std::sync::Arc::ptr_eq(
        &seen,
        &ai.enemy_attack_envelopes(&g, 0)
    ));
}

/// A board that is the seat's own observation holds only hostiles it saw, and
/// a hostile does not move in the seat's turn: it stays read after the unit
/// that saw it walks away. On the authoritative board it leaves with the
/// sight.
#[cfg(any())]
fn an_observed_board_keeps_a_hostile_its_spotter_left() {
    let (mut g, archer) = board();
    let builder = g.spawn_test_unit("builder", 0, (15, 11));
    let mut ai = BasicAi::new();
    ai.fog_honest_targets = true;
    let holds = |table: &AttackEnvelopes| table.iter().any(|(uid, _)| *uid == archer);
    let mut view = g.player_decision_view(0);
    assert!(
        view.units.get(&archer).is_some(),
        "seen as the view was taken"
    );
    assert!(view.rival_unit_sight(0).is_none() && g.rival_unit_sight(0).is_some());
    view.remove_unit(builder);
    g.remove_unit(builder);
    assert!(
        holds(&ai.enemy_attack_envelopes(&view, 0)),
        "the observation"
    );
    assert!(!holds(&ai.enemy_attack_envelopes(&g, 0)), "the board");
}
