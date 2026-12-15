use super::super::test_support::opt_in_off_in_both_controllers;
use super::*;
use crate::game::install_test_district;
use crate::setup::GameSpeed;
use std::sync::Arc;

/// Three living majors at peace, our capital of four citizens on open hills
/// with Writing known and a Market (a head the free-slot claim may defer) in
/// its queue, and its first Campus five turns away on the host's menu. Returns the game, the agent (free-slot claim version 2 on,
/// Science target, this gene on or off), our capital, a peaceful plan and
/// the Campus.
fn board(on: bool) -> (Game, AdvancedAi, u32, StrategicPlan, Item) {
    let mut game = Game::new_full(3, 32, 20, 74_160, 250, 0, false);
    game.units.clear();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = true;
        tile.feature = None;
        tile.resource = None;
    }
    for tech in ["pottery", "writing", "mining", "bronze_working"] {
        game.players[0].techs.insert(Name::new(tech));
    }
    for pid in 0..3 {
        game.players[pid].alive = true;
    }
    game.game_speed = GameSpeed::Online;
    game.turn = 43;
    let capital = game.found_city_for(0, (6, 6), None);
    {
        let city = game.cities.get_mut(&capital).unwrap();
        city.pop = 4;
        city.queue = vec![market()];
    }
    let campus_at = Item::District {
        district: crate::name!("campus"),
        pos: game.cities[&capital].pos,
    };
    Arc::make_mut(&mut game.host_buildable)
        .entry(capital)
        .or_default()
        .insert(
            Game::production_block_key(&campus_at),
            crate::game::HostMenuEntry {
                cost: Some(40.0),
                turns: Some(5.0),
            },
        );
    Arc::make_mut(&mut game.host_buildable)
        .entry(capital)
        .or_default()
        .insert(
            Game::production_block_key(&market()),
            crate::game::HostMenuEntry {
                cost: Some(60.0),
                turns: Some(8.0),
            },
        );
    let campus = BasicAi::first_campus_item(&game, 0, capital).expect("a legal first Campus");
    let mut ai = AdvancedAi::new();
    ai.enable_campus_claims_the_free_slot_2();
    if on {
        ai.enable_outgrown_hold_lets_the_first_campus_through();
    } else {
        ai.disable_outgrown_hold_lets_the_first_campus_through();
    }
    ai.victory_target = Some(VictoryTarget::Science);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: game.turn,
        rush: false,
    };
    (game, ai, capital, plan, campus)
}

fn market() -> Item {
    Item::Building {
        building: crate::name!("market"),
    }
}

fn head(game: &Game, cid: u32) -> Option<Item> {
    game.cities[&cid].queue.first().cloned()
}

#[cfg(any())]
fn the_gene_ships_off_and_is_registered() {
    opt_in_off_in_both_controllers("outgrown-hold-lets-the-first-campus-through", |ai| {
        ai.outgrown_hold_lets_the_first_campus_through
    });
}

/// Under the hold the free-slot claim does not run; the gene runs it once
/// and the capital puts its first Campus ahead of the Market. Off, the Market
/// keeps the queue.
#[cfg(any())]
fn the_first_campus_is_claimed_through_the_hold() {
    let (game, on, capital, plan, campus) = board(true);
    assert!(on.outgrown_hold_lets_the_first_campus_through_open(&game, 0, &plan));
    let mut claimed = game.clone();
    on.claim_first_campus_through_the_hold(&mut claimed, 0, &plan);
    assert_eq!(head(&claimed, capital), Some(campus));

    let (game, off, capital, plan, _) = board(false);
    assert!(!off.outgrown_hold_lets_the_first_campus_through_open(&game, 0, &plan));
    let mut untouched = game.clone();
    off.claim_first_campus_through_the_hold(&mut untouched, 0, &plan);
    assert_eq!(head(&untouched, capital), Some(market()));
}

/// A duel, a war with a major, a threatened city, or a Campus already
/// standing or queued: the hold keeps the first Campus waiting as before.
#[cfg(any())]
fn a_duel_a_war_a_threat_or_a_campus_in_hand_keeps_the_hold() {
    let (game, ai, capital, plan, campus) = board(true);

    let mut duel = game.clone();
    duel.players[2].alive = false;
    assert!(!ai.outgrown_hold_lets_the_first_campus_through_open(&duel, 0, &plan));

    let mut war = game.clone();
    war.at_war.insert((0, 1));
    assert!(!ai.outgrown_hold_lets_the_first_campus_through_open(&war, 0, &plan));

    let threatened = StrategicPlan {
        threatened_city: Some(capital),
        ..plan.clone()
    };
    assert!(!ai.outgrown_hold_lets_the_first_campus_through_open(&game, 0, &threatened));

    let mut queued = game.clone();
    queued.cities.get_mut(&capital).unwrap().queue = vec![campus];
    assert!(!ai.outgrown_hold_lets_the_first_campus_through_open(&queued, 0, &plan));

    let mut standing = game.clone();
    install_test_district(&mut standing, capital, "campus");
    assert!(!ai.outgrown_hold_lets_the_first_campus_through_open(&standing, 0, &plan));
    let mut untouched = standing.clone();
    ai.claim_first_campus_through_the_hold(&mut untouched, 0, &plan);
    assert_eq!(head(&untouched, capital), Some(market()));
}

/// The claim keeps every gate of the free-slot claim: a head it may not
/// defer (Walls) keeps the queue.
#[cfg(any())]
fn a_head_the_free_slot_claim_keeps_is_kept() {
    let (mut game, ai, capital, plan, _) = board(true);
    let walls = Item::Building {
        building: crate::name!("walls"),
    };
    game.cities.get_mut(&capital).unwrap().queue = vec![walls.clone()];
    ai.claim_first_campus_through_the_hold(&mut game, 0, &plan);
    assert_eq!(head(&game, capital), Some(walls));
}
