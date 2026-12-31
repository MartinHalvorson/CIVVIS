use super::*;

const EXPOSED: Pos = (6, 5);
const ABOVE: Pos = (6, 4);
const FAR: Pos = (7, 4);

fn between_debaters() -> (Game, AdvancedAi, u32, u32) {
    with_pair([ABOVE, FAR])
}

fn with_pair(pair: [Pos; 2]) -> (Game, AdvancedAi, u32, u32) {
    let (mut game, mut ai, unit) = detour_board();
    ai.enable_religion_seat_presses_the_campaign();
    ai.enable_corps_comes_home_alive();
    game.remove_unit(unit);
    let ours = game.spawn_unit("apostle", 0, DETOUR_START);
    let spreader = game.units.get_mut(&ours).unwrap();
    spreader.charges = 5;
    spreader.religion = Some("buddhism".into());
    spreader.moves_left = 4.0;
    std::sync::Arc::make_mut(&mut game.host_observed).extend([pair[0], pair[1], EXPOSED]);
    let mut debater = |pos| {
        let id = game.spawn_unit("apostle", 1, pos);
        let rival = game.units.get_mut(&id).unwrap();
        rival.religion = Some("orthodoxy".into());
        rival.promotions.insert(crate::name!("debater"));
        id
    };
    debater(pair[0]);
    let second = debater(pair[1]);
    game.units.get_mut(&second).unwrap().hp = 81;
    (game, ai, ours, second)
}

#[test]
fn a_healthy_apostle_carries_its_charges_around_a_lethal_pair() {
    let (mut game, ai, ours, _) = between_debaters();
    assert_eq!(game.route_step(ours, DETOUR_CITY, 1), Some(EXPOSED));
    assert!(ai.theological_threats(&game, 0, ours).is_empty());
    let ctx = ai.apostle_march_context(&game, 0, ours);
    assert!(ctx.active);
    assert!(!ctx.safe_legal_nbrs.tiles.contains(&EXPOSED));
    assert!(ctx.safe_legal_nbrs.tiles.contains(&DETOUR_SIDE));
    assert!(ai.religious_step_toward_range(&mut game, 0, ours, DETOUR_CITY, 1));
    assert_eq!(game.units[&ours].pos, DETOUR_SIDE);
    assert_eq!(game.units[&ours].charges, 5);
}

#[test]
fn a_single_debater_does_not_stop_the_march() {
    let (mut game, ai, ours, second) = between_debaters();
    game.units.get_mut(&second).unwrap().promotions.clear();
    assert!(!ai.apostle_march_context(&game, 0, ours).active);
    assert!(ai.religious_step_toward_range(&mut game, 0, ours, DETOUR_CITY, 1));
    assert_eq!(game.units[&ours].pos, EXPOSED);
}

#[test]
fn only_adjacent_visible_foes_of_another_faith_can_combine() {
    let (game, ai, ours, second) = between_debaters();
    let mut unseen = game.clone();
    std::sync::Arc::make_mut(&mut unseen.host_observed).remove(&FAR);
    assert!(!ai.apostle_march_context(&unseen, 0, ours).active);
    let mut friendly = game.clone();
    friendly.units.get_mut(&second).unwrap().religion = Some("buddhism".into());
    assert!(!ai.apostle_march_context(&friendly, 0, ours).active);
    let mut shelter = game.clone();
    shelter.found_city_for(0, EXPOSED, None);
    assert!(!ai.apostle_march_context(&shelter, 0, ours).active);
}

#[test]
fn the_march_checks_the_exit_on_the_far_side_of_a_tunnel() {
    let (mut game, ai, ours, _) = with_pair([FAR, DETOUR_CENTER]);
    let mountain = game.map.tiles.get_mut(&EXPOSED).unwrap();
    mountain.terrain = crate::name!("mountain");
    mountain.improvement = Some(crate::name!("mountain_tunnel"));
    let exit = (7, 5);
    for pos in [DETOUR_START, EXPOSED, exit] {
        game.map.tiles.get_mut(&pos).unwrap().road = 4;
    }
    assert!(!game.can_move(ours, EXPOSED));
    assert!(game.can_move(ours, exit));
    assert!(!game.nbrs(DETOUR_START).contains(&exit));
    assert_eq!(game.route_step(ours, DETOUR_CITY, 1), Some(exit));
    let ctx = ai.apostle_march_context(&game, 0, ours);
    assert!(ctx.active);
    assert!(!ctx.safe_legal_nbrs.tiles.contains(&exit));
    assert!(ctx.safe_legal_nbrs.tiles.contains(&DETOUR_SIDE));
}

#[test]
fn a_debater_pair_behind_the_spreader_does_not_interrupt_its_escape() {
    let (game, ai, ours, _) = between_debaters();
    ai.base.record_path_step(&game, ours, EXPOSED);
    assert!(!ai.apostle_march_context(&game, 0, ours).active);
}

#[test]
fn a_refused_retread_is_no_alternative_to_the_lethal_tile() {
    let (game, ai, ours, _) = between_debaters();
    ai.base.record_path_step(&game, ours, DETOUR_SIDE);
    let ctx = ai.apostle_march_context(&game, 0, ours);
    assert!(ctx.active);
    assert!(!ctx.safe_legal_nbrs.tiles.contains(&DETOUR_SIDE));
    assert!(!ctx.safe_legal_nbrs.tiles.contains(&EXPOSED));
}

#[test]
fn two_nonlethal_blows_do_not_hold_a_fresh_debater() {
    let (mut game, ai, ours, _) = between_debaters();
    game.units
        .get_mut(&ours)
        .unwrap()
        .promotions
        .insert(crate::name!("debater"));
    assert!(!ai.apostle_march_context(&game, 0, ours).active);
}

#[test]
fn a_last_charge_and_frozen_rules_keep_the_direct_march() {
    let (mut game, mut ai, ours, _) = between_debaters();
    game.units.get_mut(&ours).unwrap().charges = 1;
    assert!(!ai.apostle_march_context(&game, 0, ours).active);
    game.units.get_mut(&ours).unwrap().charges = 5;
    ai.set_rival_rules_frozen();
    assert!(!ai.apostle_march_context(&game, 0, ours).active);
}
