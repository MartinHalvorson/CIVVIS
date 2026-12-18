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
#[test]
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
