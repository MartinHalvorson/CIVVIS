use super::*;
use crate::mirror::{apply_explored, grow_frontier, rebuild_game, Snapshot, TilesChunk};

/// A mirrored island (`on_a_mirrored_board_the_sea_scout_arm_reads_the_fog_past_charted_water`):
/// one fresh coastal city with an empty queue, Sailing known, no hull afloat
/// and fog past the charted coast, so the sea scout is the missing arm.
fn island() -> (Game, u32, StrategicPlan) {
    let center = crate::hex::offset_to_axial(12, 10);
    let mut plots = Vec::new();
    for y in 0..24 {
        for x in 0..24 {
            let here = crate::hex::offset_to_axial(x, y);
            let terrain = match crate::hex::distance(here, center) {
                0..=1 => "TERRAIN_GRASS",
                2..=4 => "TERRAIN_COAST",
                _ => continue,
            };
            plots.push(serde_json::json!({"x": x, "y": y, "t": terrain}));
        }
    }
    let chunk: TilesChunk = serde_json::from_value(serde_json::json!({
        "turn": 44, "width": 24, "height": 24, "chunk": 1, "plots": plots,
    }))
    .expect("the fixture chunk parses like a mod export");
    let snapshot = Snapshot::from_chunks(&[chunk]);
    let mut game = rebuild_game(&snapshot, 4, 7);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    game.current = 0;
    apply_explored(&mut game, &snapshot);
    game.players[0].techs.insert(crate::name!("sailing"));
    let rim = game
        .nbrs(center)
        .into_iter()
        .min()
        .expect("the island has a rim");
    let city = game.place_city(0, rim, None);
    grow_frontier(&mut game, &snapshot, 6);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: game.turn,
        rush: false,
    };
    (game, city, plan)
}

fn seat(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_live_bridge_universe();
    if gene {
        ai.enable_idle_sea_scout_within_reach();
    }
    ai
}

fn hull(game: &Game, city: u32) -> Option<Item> {
    game.cities[&city]
        .queue
        .first()
        .filter(|item| {
            matches!(item, Item::Unit { unit }
                if game.rules.units[unit].domain.as_deref() == Some("sea"))
        })
        .cloned()
}

/// The launch time the reservation reads for `item` in `city`.
fn launch_turns(game: &Game, city: u32, item: &Item) -> f64 {
    game.item_remaining_cost_for_city(0, city, item) / game.city_yields(city).production.max(1.0)
}

#[cfg(any())]
fn idle_sea_scout_within_reach_is_opt_in() {
    super::super::test_support::opt_in_off_in_both_controllers(
        "idle-sea-scout-within-reach",
        |ai| ai.idle_sea_scout_within_reach,
    );
}

/// A fresh city's hull is quoted far over the bar: off, the idle queue lays
/// it down; on, the queue stays empty for the governors.
#[cfg(any())]
fn a_launch_far_off_leaves_the_idle_queue_alone() {
    let (game, city, plan) = island();
    assert!(seat(false).base.naval_recon_is_the_missing_arm(&game, 0));

    let mut off = game.clone();
    seat(false).reserve_idle_naval_recon(&mut off, 0, &plan);
    let item = hull(&off, city).expect("off: the idle coastal city lays the hull down");
    let turns = launch_turns(&game, city, &item);
    assert!(
        turns > IDLE_SEA_SCOUT_MAX_TURNS,
        "fixture: the fresh city's hull is far off ({turns:.1} turns)"
    );

    let mut on = game.clone();
    seat(true).reserve_idle_naval_recon(&mut on, 0, &plan);
    assert!(
        on.cities[&city].queue.is_empty(),
        "on: a {turns:.1}-turn sea scout is not started"
    );
}

/// A hull already paid down to within the bar is still laid down with the
/// gene on.
#[cfg(any())]
fn a_launch_within_reach_still_sails() {
    let (mut game, city, plan) = island();
    let mut probe = game.clone();
    seat(false).reserve_idle_naval_recon(&mut probe, 0, &plan);
    let item = hull(&probe, city).expect("fixture: a hull is chosen");
    let cost = game.item_cost_for_city(0, city, &item);
    let production = game.city_yields(city).production.max(1.0);
    let paid = (cost - production * (IDLE_SEA_SCOUT_MAX_TURNS - 2.0)).max(0.0);
    game.cities
        .get_mut(&city)
        .unwrap()
        .production_progress
        .insert(Game::item_progress_key(&item), paid);
    let turns = launch_turns(&game, city, &item);
    assert!(
        turns <= IDLE_SEA_SCOUT_MAX_TURNS,
        "fixture: {turns:.1} turns"
    );

    seat(true).reserve_idle_naval_recon(&mut game, 0, &plan);
    assert_eq!(hull(&game, city), Some(item));
}
