use super::*;
use crate::Pos;

/// Our capital and a second city at 150 of 200 health, a barbarian warrior
/// beside the second city, and the second city building a Builder.
fn raided() -> (Game, u32, u32) {
    raid_with(150, (25, 10), true)
}

fn raid_with(hp: i32, raider: Pos, barbarian: bool) -> (Game, u32, u32) {
    let mut game = Game::new_full(2, 48, 24, 4063, 650, 0, true);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    game.clear_mirror_cities();
    game.barb_camps.clear();
    game.barb_naval_camps.clear();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
    }
    game.found_city_for(0, (12, 10), None);
    let city = game.found_city_for(0, (24, 10), None);
    game.found_city_for(1, (40, 10), None);
    assert!(!game.cities[&city].is_capital);
    game.cities.get_mut(&city).unwrap().pop = 4;
    game.cities.get_mut(&city).unwrap().hp = hp;
    game.current = 0;
    game.turn = 45;
    game.record_contact(0, 1);
    game.players[0].techs.insert(crate::name!("mining"));
    game.players[0].techs.insert(crate::name!("masonry"));
    let owner = if barbarian {
        game.barb_pid
            .expect("new_full's last argument seats the barbarians")
    } else {
        1
    };
    assert_eq!(game.players[owner].is_barbarian, barbarian);
    let unit = game.spawn_test_unit("warrior", owner, raider);
    game.host_observed = Arc::new(game.wdisk((24, 10), 8).into_iter().collect());
    game.apply(
        0,
        &Action::Produce {
            city,
            item: builder(),
        },
    )
    .unwrap();
    (game, city, unit)
}

fn armed() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_raided_city_builds_its_walls();
    ai
}

fn walls() -> Item {
    Item::Building {
        building: crate::name!("walls"),
    }
}

fn builder() -> Item {
    Item::Unit {
        unit: crate::name!("builder"),
    }
}

fn claimed(ai: &mut AdvancedAi, game: &Game) -> Game {
    ai.remember_raided_cities(game, 0);
    let mut after = game.clone();
    ai.claim_raided_city_walls(&mut after, 0);
    after
}

#[cfg(any())]
fn a_city_barbarians_struck_starts_its_walls() {
    let (game, city, _) = raided();
    assert!(game.can_produce(0, city, &walls()));

    let mut off = AdvancedAi::new();
    let unarmed = claimed(&mut off, &game);
    assert!(off.raided_city_strikes.is_empty());
    assert_eq!(unarmed.cities[&city].queue.first(), Some(&builder()));

    let mut ai = armed();
    let after = claimed(&mut ai, &game);
    assert_eq!(ai.raided_city_struck_on(&game, 0, city), Some(45));
    assert_eq!(
        after.cities[&city].queue.first(),
        Some(&walls()),
        "the raided city builds its walls before the next raid"
    );
}

#[cfg(any())]
fn no_damage_a_distant_raider_or_a_major_soldier_starts_nothing() {
    // Full health: a barbarian walking past is not a strike.
    let (game, city, _) = raid_with(CITY_MAX_HP, (25, 10), true);
    let mut ai = armed();
    let after = claimed(&mut ai, &game);
    assert!(ai.raided_city_strikes.is_empty());
    assert_eq!(after.cities[&city].queue.first(), Some(&builder()));

    // The raider stands three tiles off.
    let (game, city, _) = raid_with(150, (27, 10), true);
    assert!(game.wdist(game.cities[&city].pos, (27, 10)) > RAID_TILES);
    let mut ai = armed();
    let after = claimed(&mut ai, &game);
    assert_eq!(after.cities[&city].queue.first(), Some(&builder()));

    // A major's soldier: the war and frontier wall genes' job.
    let (game, city, _) = raid_with(150, (25, 10), false);
    let mut ai = armed();
    let after = claimed(&mut ai, &game);
    assert!(ai.raided_city_strikes.is_empty());
    assert_eq!(after.cities[&city].queue.first(), Some(&builder()));
}

#[cfg(any())]
fn the_strike_outlasts_the_raider_and_ends_with_its_window() {
    let (game, city, unit) = raided();
    let mut ai = armed();
    ai.remember_raided_cities(&game, 0);

    let mut later = game.clone();
    later.remove_unit(unit);
    later.cities.get_mut(&city).unwrap().hp = CITY_MAX_HP;
    later.turn += 10;
    let after = claimed(&mut ai, &later);
    assert_eq!(after.cities[&city].queue.first(), Some(&walls()));

    let mut expired = later.clone();
    expired.turn = game.turn + game.standard_duration(RAID_STANDARD) + 1;
    let after = claimed(&mut ai, &expired);
    assert!(ai.raided_city_struck_on(&expired, 0, city).is_none());
    assert_eq!(after.cities[&city].queue.first(), Some(&builder()));
}

#[cfg(any())]
fn invested_walls_finish_after_the_window() {
    let (game, city, unit) = raided();
    let mut ai = armed();
    let mut started = claimed(&mut ai, &game);
    assert_eq!(started.cities[&city].queue.first(), Some(&walls()));
    // The wall is paused behind a Builder with work saved on it.
    started
        .apply(
            0,
            &Action::Produce {
                city,
                item: builder(),
            },
        )
        .unwrap();
    let key = Game::item_progress_key(&walls());
    started
        .cities
        .get_mut(&city)
        .unwrap()
        .production_progress
        .insert(key, 5.0);
    assert_eq!(started.cities[&city].queue.first(), Some(&builder()));
    assert!(started.item_invested_production(city, &walls()) > 0.0);
    started.remove_unit(unit);
    started.turn = game.turn + game.standard_duration(RAID_STANDARD) + 1;
    let after = claimed(&mut ai, &started);
    assert!(ai.raided_city_struck_on(&started, 0, city).is_none());
    assert_eq!(after.cities[&city].queue.first(), Some(&walls()));
}

#[cfg(any())]
fn a_walled_city_is_left_alone() {
    let (mut game, city, _) = raided();
    game.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("walls"));
    assert!(game.city_max_wall_hp(&game.cities[&city]) > 0);
    let mut ai = armed();
    let after = claimed(&mut ai, &game);
    assert!(ai.raided_city_strikes.is_empty());
    assert_eq!(after.cities[&city].queue.first(), Some(&builder()));
}

#[cfg(any())]
fn a_soldier_nearly_trained_keeps_the_queue() {
    let warrior = Item::Unit {
        unit: crate::name!("warrior"),
    };
    let (mut game, city, _) = raided();
    game.apply(
        0,
        &Action::Produce {
            city,
            item: warrior.clone(),
        },
    )
    .unwrap();
    let cost = game.item_remaining_cost_for_city(0, city, &warrior);
    let production = game.city_yields(city).production.max(0.1);
    // Invest all but a turn and a half of the soldier.
    game.cities.get_mut(&city).unwrap().production = (cost - 1.5 * production).max(0.0);
    let left = game.item_remaining_cost_for_city(0, city, &warrior);
    assert!(left > production && left <= RAID_DEFENDER_TURNS * production);
    let mut ai = armed();
    let after = claimed(&mut ai, &game);
    assert_eq!(after.cities[&city].queue.first(), Some(&warrior));
}
