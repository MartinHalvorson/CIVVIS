use super::super::test_support::opt_in_off_in_both_controllers;
use super::*;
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

#[test]
fn the_gene_ships_off_and_is_registered() {
    opt_in_off_in_both_controllers("outgrown-hold-lets-the-first-campus-through", |ai| {
        ai.outgrown_hold_lets_the_first_campus_through
    });
}
