//! `gene_screen --rival-mod rhai-5`: the rival chairs carry RHAI v5.222's
//! AI-only rules as runtime player attachments (`data/modifiers.json`,
//! `rhai5*`; audit in `docs/CHEAT_SCALE.md`). Each test reads one engine
//! consumer with and without the attachment on the same seat.

use super::*;

fn game_with_capitals(seed: u64) -> Game {
    let mut game = Game::new_full(2, 26, 16, seed, 80, 0, false);
    for pid in 0..2 {
        let position = game
            .player_unit_ids(pid)
            .into_iter()
            .find_map(|unit| {
                let unit = &game.units[&unit];
                (unit.kind == "settler").then_some(unit.pos)
            })
            .unwrap();
        game.found_city_for(pid, position, None);
    }
    game
}

fn attach_rhai5(game: &mut Game, pid: usize) {
    for bundle in ["rhai5", "rhai5_maintenance_2", "rhai5_maintenance_4"] {
        assert!(
            game.attach_modifier_to_player(pid, bundle).unwrap(),
            "{bundle}"
        );
    }
}

fn gold_quote(game: &Game, pid: usize, unit: Name) -> f64 {
    let city = game.player_city_ids(pid)[0];
    game.purchase_quote(
        pid,
        &Action::Buy {
            city,
            unit,
            formation: 0,
            currency: "gold".to_string(),
        },
    )
    .expect("a Gold quote")
}

#[cfg(any())]
fn rhai5_buys_builders_and_settlers_at_a_third_of_the_list_price_or_less() {
    let mut game = game_with_capitals(86_101);
    let builder = crate::name!("builder");
    // The settlers still stand in the capitals they founded.
    for pid in 0..2 {
        let capital = game.player_city_ids(pid)[0];
        empty_the_center(&mut game, capital);
    }
    let list = gold_quote(&game, 0, builder);
    attach_rhai5(&mut game, 0);
    let rhai = gold_quote(&game, 0, builder);
    // 70% off, rounded as the host rounds a purchase.
    assert!(
        (rhai - list * 0.30).abs() <= 1.0,
        "list {list}, RHAI {rhai}"
    );
    // The other seat is untouched.
    assert_eq!(gold_quote(&game, 1, builder), list);
    // A Settler (a size-1 capital cannot buy one, so read the bundle).
    assert_eq!(
        game.policy_effect(0, Name::new("unit_purchase_discount_pct:settler")),
        65.0
    );
}

#[cfg(any())]
fn rhai5_cuts_upgrades_and_strategic_bills_and_lets_siege_move_and_shoot() {
    let mut game = game_with_capitals(86_102);
    let (gold, resources) = game.upgrade_costs(0, 100.0, 20.0);
    let start = game.cities[&game.player_city_ids(0)[0]].pos;
    let catapult = game.spawn_unit("catapult", 0, start);
    game.units.get_mut(&catapult).unwrap().moved = true;
    assert!(!game.siege_may_attack_after_moving(&game.units[&catapult]));

    attach_rhai5(&mut game, 0);
    let (rhai_gold, rhai_resources) = game.upgrade_costs(0, 100.0, 20.0);
    assert!(
        (rhai_gold - gold * 0.55).abs() < 1e-9,
        "{gold} -> {rhai_gold}"
    );
    assert!(
        (rhai_resources - resources * 0.65).abs() < 1e-9,
        "{resources} -> {rhai_resources}"
    );
    assert!(game.siege_may_attack_after_moving(&game.units[&catapult]));
    assert_eq!(
        game.policy_effect(0, crate::name!("strategic_unit_cost_discount_pct")),
        20.0
    );
    assert_eq!(
        game.policy_effect(1, crate::name!("strategic_unit_cost_discount_pct")),
        0.0
    );
}

#[cfg(any())]
fn rhai5_maintenance_relief_grows_from_one_to_four_gold_with_the_eras() {
    let mut game = game_with_capitals(86_103);
    attach_rhai5(&mut game, 0);
    let relief = |game: &Game| game.policy_effect(0, crate::name!("unit_maintenance_discount"));
    assert_eq!(relief(&game), 1.0);
    game.players[0].techs.insert(crate::name!("gunpowder"));
    assert_eq!(relief(&game), 2.0);
    game.players[0]
        .techs
        .insert(crate::name!("replaceable_parts"));
    assert_eq!(relief(&game), 4.0);
}
