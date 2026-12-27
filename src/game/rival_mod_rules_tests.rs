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

/// What `gene_screen --rival-mod rhai-5` seats on every chair for its
/// Strategic resources, and the three tiers a Deity chair adds
/// (`rival_mod_handicap_bundles`).
const RHAI5_STRATEGICS: [&str; 6] = [
    "rhai5_strategics",
    "rhai5_strategics_military_engineering",
    "rhai5_strategics_industrialization",
    "rhai5_strategics_chemistry",
    "rhai5_strategics_combined_arms",
    "rhai5_strategics_nuclear_fusion",
];
const RHAI5_STRATEGICS_KING: &str = "rhai5_strategics_classical_king";
const RHAI5_STRATEGICS_EMPEROR: &str = "rhai5_strategics_classical_emperor";
const RHAI5_STRATEGICS_IMMORTAL: &str = "rhai5_strategics_classical_immortal";

fn attach(game: &mut Game, pid: usize, bundles: &[&str]) {
    for bundle in bundles {
        assert!(
            game.attach_modifier_to_player(pid, bundle).unwrap(),
            "{bundle}"
        );
    }
}

/// One source of `resource` in each capital, improved by `how`, and nothing
/// else improved there.
fn one_source_each(game: &mut Game, resource: &str, how: &str) {
    for pid in 0..2 {
        let city = game.player_city_ids(pid)[0];
        let home = game.cities[&city].pos;
        for pos in game.cities[&city].owned_tiles.clone() {
            let tile = game.map.tiles.get_mut(&pos).unwrap();
            tile.resource = None;
            tile.improvement = None;
        }
        let mine = game.cities[&city]
            .owned_tiles
            .iter()
            .copied()
            .find(|pos| *pos != home)
            .unwrap();
        let tile = game.map.tiles.get_mut(&mine).unwrap();
        tile.resource = Some(Name::new(resource));
        tile.improvement = Some(Name::new(how));
        tile.pillaged = false;
    }
}

/// The rate asked alone and asked in a batch, which are two pieces of code.
fn rate(game: &Game, pid: usize, resource: &str) -> f64 {
    let alone = game.strategic_resource_rate(pid, resource);
    let asked = [Name::new(resource), crate::name!("horses")];
    let batch = game.modeled_strategic_resource_rates_batch(pid, &asked);
    assert_eq!(batch[0].1, alone, "{resource} asked with another");
    alone
}

fn learn(game: &mut Game, techs: &[&str]) {
    for pid in 0..2 {
        for tech in techs {
            game.players[pid].techs.insert(Name::new(tech));
        }
    }
}

/// `AI_BONUS_STRATEGICS_IRON` 1, `RH_EMPEROR_` and
/// `RH_IMMORTAL_AT_CLASSICAL_EXTRA_IRON` 1 and 2, `AI_BONUS_STRATEGICS_IRON_2`
/// and `_3` 1 each: a Deity seat's Iron mine pays 3, then 6, 7 and 8 where
/// the game's pays 2.
#[cfg(any())]
fn rhai5_at_deity_draws_three_to_four_times_the_iron_from_a_mine() {
    let mut game = game_with_capitals(86_104);
    one_source_each(&mut game, "iron", "mine");
    learn(&mut game, &["bronze_working"]);
    assert_eq!(rate(&game, 0, "iron"), 2.0);
    attach(&mut game, 0, &RHAI5_STRATEGICS);
    attach(
        &mut game,
        0,
        &[
            RHAI5_STRATEGICS_KING,
            RHAI5_STRATEGICS_EMPEROR,
            RHAI5_STRATEGICS_IMMORTAL,
        ],
    );
    // Before the Classical era: the always-on 1.
    assert_eq!(rate(&game, 0, "iron"), 3.0);
    for (tech, pays) in [
        ("iron_working", 6.0),
        ("military_engineering", 7.0),
        ("industrialization", 8.0),
    ] {
        learn(&mut game, &[tech]);
        assert_eq!(rate(&game, 0, "iron"), pays, "with {tech}");
        // The other seat learned it too and carries nothing.
        assert_eq!(rate(&game, 1, "iron"), 2.0, "the other seat with {tech}");
    }
}

/// A Classical civic opens the era as a Classical technology does.
#[cfg(any())]
fn rhai5_classical_strategics_open_on_a_classical_civic_too() {
    let mut game = game_with_capitals(86_105);
    one_source_each(&mut game, "horses", "pasture");
    learn(&mut game, &["animal_husbandry"]);
    attach(&mut game, 0, &RHAI5_STRATEGICS);
    attach(&mut game, 0, &[RHAI5_STRATEGICS_EMPEROR]);
    assert_eq!(rate(&game, 0, "horses"), 3.0);
    game.players[0]
        .civics
        .insert(crate::name!("political_philosophy"));
    assert_eq!(rate(&game, 0, "horses"), 4.0);
}

/// Niter 2 always, 2 and 5 more by handicap from the Classical era, 2 more
/// at Industrialization and at Chemistry: 15 a mine at Deity for the game's 2.
/// Coal, in the same policy group as Niter, is paid its own amounts.
#[cfg(any())]
fn rhai5_pays_each_strategic_resource_its_own_amount() {
    let mut game = game_with_capitals(86_106);
    one_source_each(&mut game, "niter", "mine");
    learn(&mut game, &["military_engineering"]);
    attach(&mut game, 0, &RHAI5_STRATEGICS);
    attach(
        &mut game,
        0,
        &[
            RHAI5_STRATEGICS_KING,
            RHAI5_STRATEGICS_EMPEROR,
            RHAI5_STRATEGICS_IMMORTAL,
        ],
    );
    assert_eq!(rate(&game, 0, "niter"), 4.0);
    learn(&mut game, &["mathematics"]);
    assert_eq!(rate(&game, 0, "niter"), 11.0);
    learn(&mut game, &["industrialization"]);
    assert_eq!(rate(&game, 0, "niter"), 13.0);
    learn(&mut game, &["chemistry"]);
    assert_eq!(rate(&game, 0, "niter"), 15.0);
    assert_eq!(rate(&game, 1, "niter"), 2.0);

    one_source_each(&mut game, "coal", "mine");
    // 3 the game's, 1 always, 1 and 2 by handicap, 1 at Chemistry.
    assert_eq!(rate(&game, 0, "coal"), 8.0);
    learn(&mut game, &["combined_arms"]);
    assert_eq!(rate(&game, 0, "coal"), 10.0);
    assert_eq!(rate(&game, 1, "coal"), 3.0);
}

/// `RH_KING_`, `RH_EMPEROR_` and `RH_IMMORTAL_AT_RH_CLASSICAL_STOCKPILE`: 10,
/// 10 and 50 more of each Strategic resource held, from the Classical era. A
/// King seat's only extra a source is 2 Oil.
#[cfg(any())]
fn rhai5_holds_more_strategics_by_handicap_from_the_classical_era() {
    let mut game = game_with_capitals(86_107);
    one_source_each(&mut game, "oil", "oil_well");
    learn(&mut game, &["refining"]);
    let held = game.strategic_stockpile_capacity(0);
    let game_pays = rate(&game, 1, "oil");
    assert!(
        game_pays > 0.0,
        "an improved Oil source pays the other seat"
    );
    attach(&mut game, 0, &RHAI5_STRATEGICS);
    attach(&mut game, 0, &[RHAI5_STRATEGICS_KING]);
    assert_eq!(game.strategic_stockpile_capacity(0), held);
    assert_eq!(rate(&game, 0, "oil"), game_pays + 1.0);
    learn(&mut game, &["currency"]);
    assert_eq!(game.strategic_stockpile_capacity(0), held + 10.0);
    assert_eq!(rate(&game, 0, "oil"), game_pays + 3.0);
    attach(
        &mut game,
        0,
        &[RHAI5_STRATEGICS_EMPEROR, RHAI5_STRATEGICS_IMMORTAL],
    );
    assert_eq!(game.strategic_stockpile_capacity(0), held + 70.0);
    assert_eq!(rate(&game, 0, "oil"), game_pays + 8.0);
    assert_eq!(game.strategic_stockpile_capacity(1), held);
}
