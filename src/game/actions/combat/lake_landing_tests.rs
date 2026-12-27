use super::closed_border_and_stack_combat_tests::flat_combat_game;
use super::*;
use crate::hex::offset_to_axial;

fn lake_attack(kind: &str, target: &str) -> (Game, u32, u32) {
    let mut game = flat_combat_game(2);
    let lake = offset_to_axial(9, 8);
    let shore = offset_to_axial(10, 8);
    game.map.tiles.get_mut(&lake).unwrap().terrain = crate::name!("lake");
    let uid = game.spawn_test_unit(kind, 0, lake);
    let did = game.spawn_test_unit(target, 1, shore);
    game.at_war.insert(pair(0, 1));
    assert!(game.is_embarked(&game.units[&uid]));
    (game, uid, did)
}

#[cfg(any())]
fn a_scout_lands_with_embarked_strength_only_on_an_inland_shore() {
    let (mut game, uid, did) = lake_attack("scout", "warrior");
    game.start_era = 1;
    let attack = |game: &Game| game.melee_exchange_strengths(uid, did).unwrap().0;
    // On turn 52 Gran Colombia's Scout at (6,11) previewed a blow at (5,11)
    // with the Classical era's 15, although a Scout has only 10 on land.
    assert_eq!(attack(&game), 15.0);
    let across = offset_to_axial(11, 8);
    game.map.tiles.get_mut(&across).unwrap().terrain = crate::name!("coast");
    // A target on the sea is coastal even if the attacker is on a lake.
    assert_eq!(attack(&game), 0.0);
    let origin = game.units[&uid].pos;
    game.map.tiles.get_mut(&origin).unwrap().terrain = crate::name!("coast");
    game.map.tiles.get_mut(&across).unwrap().terrain = crate::name!("grassland");
    assert_eq!(attack(&game), 0.0);
    game.map.tiles.get_mut(&origin).unwrap().terrain = crate::name!("grassland");
    assert_eq!(attack(&game), 10.0);
}

#[cfg(any())]
fn only_the_base_changes_for_the_corps_that_fought_a_cuirassier_on_turn_90() {
    let (mut game, uid, did) = lake_attack("pike_and_shot", "cuirassier");
    game.start_era = 5;
    game.units.get_mut(&uid).unwrap().formation = 1;
    let attack = |game: &Game| game.melee_exchange_strengths(uid, did).unwrap().0;
    // Modern embarked 50 + Corps 10 + anti-cavalry 10. The host also
    // supplied +4 difficulty. This fixture starts at Prince.
    assert_eq!(attack(&game), 70.0);
    game.players[0].government = Some("oligarchy".into());
    assert_eq!(attack(&game), 74.0);
    game.units.get_mut(&uid).unwrap().hp = 67;
    assert_eq!(attack(&game), strength_in_a_blow(74.0, 67));
}

#[cfg(any())]
fn amphibious_veterans_keep_their_land_strength_on_either_shore() {
    let (mut game, uid, did) = lake_attack("warrior", "warrior");
    game.start_era = 1;
    game.units
        .get_mut(&uid)
        .unwrap()
        .promotions
        .insert(crate::name!("amphibious"));
    let attack = |game: &Game| game.melee_exchange_strengths(uid, did).unwrap().0;
    assert_eq!(attack(&game), 20.0);
    let across = offset_to_axial(11, 8);
    game.map.tiles.get_mut(&across).unwrap().terrain = crate::name!("coast");
    assert_eq!(attack(&game), 20.0);
}
