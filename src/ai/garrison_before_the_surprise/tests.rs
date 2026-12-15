use super::*;
use crate::game::Action;
use std::sync::Arc;

/// Our founded capital with no soldier in it, our Warrior six tiles out, and
/// a met major's soldiers two tiles from the capital: `rival_soldiers` of
/// them, so the rival's power against ours is the fixture's knob.
fn threatened_capital(rival_soldiers: usize) -> (Game, Pos, u32) {
    let seed = crate::rng::fixture_seed("GARRISONSURPRISE", 91_786);
    let mut g = Game::new_full(2, 24, 16, seed, 250, 0, false);
    g.current = 0;
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| g.units[uid].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    let cid = g.player_city_ids(0)[0];
    let home = g.cities[&cid].pos;
    let land_at = |g: &Game, distance: i32| {
        g.map
            .tiles
            .values()
            .filter(|tile| g.rules.is_passable(tile) && !g.rules.is_water(tile))
            .map(|tile| tile.pos)
            .filter(|pos| g.wdist(*pos, home) == distance)
            .collect::<Vec<_>>()
    };
    let post = *land_at(&g, 6).first().expect("fixture: land six tiles out");
    let warrior = g.spawn_test_unit("warrior", 0, post);
    let door = land_at(&g, 2);
    assert!(door.len() >= rival_soldiers, "fixture: room for the rival");
    for pos in door.iter().take(rival_soldiers) {
        g.spawn_test_unit("warrior", 1, *pos);
    }
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    (g, home, warrior)
}

fn armed() -> BasicAi {
    let mut ai = BasicAi::new();
    ai.enable_garrison_before_the_surprise();
    ai
}

#[cfg(any())]
fn a_stronger_neighbour_at_the_door_drafts_the_soldier_home() {
    let (mut g, home, warrior) = threatened_capital(3);
    assert!(g.military_power(1) >= GARRISON_CALL_RATIO * g.military_power(0));
    let mut ai = armed();
    assert_eq!(ai.garrison_called_cities(&g, 0), vec![home]);
    let start = g.wdist(g.units[&warrior].pos, home);
    assert_eq!(
        ai.garrison_before_the_surprise_step(&mut g, 0, warrior),
        Some(true)
    );
    assert!(g.wdist(g.units[&warrior].pos, home) < start);
}

/// Popayán at t102: the rival's total army looks smaller, but two strong
/// soldiers are visible in place and our one nearby soldier can occupy town.
fn native_frontage() -> (Game, Pos, u32) {
    let (mut g, home, _) = threatened_capital(0);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    let pos = |game: &Game, distance| {
        game.map
            .tiles
            .keys()
            .copied()
            .filter(|p| game.wdist(*p, home) == distance)
            .collect::<Vec<_>>()
    };
    let cid = g.player_city_ids(0)[0];
    Arc::make_mut(&mut g.observed_city_strength).insert(cid, 47.0);
    let nearby = pos(&g, 1);
    let column = pos(&g, 2);
    let reserve = pos(&g, 7);
    let defender = g.spawn_test_unit("man_at_arms", 0, nearby[0]);
    g.spawn_test_unit("line_infantry", 1, column[0]);
    g.spawn_test_unit("musketman", 1, column[1]);
    for at in reserve.into_iter().take(4) {
        g.spawn_test_unit("knight", 0, at);
    }
    g.players[1]
        .observed_diplomatic_state
        .insert(0, "UNFRIENDLY".into());
    assert!(g.military_power(1) < GARRISON_CALL_RATIO * g.military_power(0));
    (g, home, defender)
}

#[cfg(any())]
fn a_hostile_native_column_calls_the_adjacent_guard_even_at_empire_parity() {
    let (mut g, home, defender) = native_frontage();
    assert!(BasicAi::new()
        .garrison_before_the_surprise_step(&mut g, 0, defender)
        .is_none());
    let mut ai = armed();
    assert_eq!(ai.garrison_called_cities(&g, 0), vec![home]);
    assert_eq!(
        ai.garrison_before_the_surprise_step(&mut g, 0, defender),
        Some(true)
    );
    assert_eq!(g.units[&defender].pos, home);
}

#[cfg(any())]
fn native_frontage_needs_two_visible_units_hostile_intent_and_an_exposed_city() {
    let (g, home, defender) = native_frontage();
    let cid = g.player_city_ids(0)[0];
    let threat = g.player_unit_ids(1)[0];
    type Scenario = (&'static str, fn(&mut Game));
    let cases: [Scenario; 3] = [
        ("missing attitude", |g| {
            g.players[1].observed_diplomatic_state.clear();
        }),
        ("neutral", |g| {
            g.players[1]
                .observed_diplomatic_state
                .insert(0, "NEUTRAL".into());
        }),
        ("friends", |g| {
            g.players[0].friends_until.insert(1, g.turn + 2);
        }),
    ];
    for (label, edit) in cases {
        let mut board = g.clone();
        edit(&mut board);
        assert!(
            armed().garrison_called_cities(&board, 0).is_empty(),
            "{label}"
        );
    }
    let mut lone = g.clone();
    lone.remove_unit(threat);
    assert!(armed().garrison_called_cities(&lone, 0).is_empty());
    let mut walled = g.clone();
    Arc::make_mut(&mut walled.observed_city_max_wall_hp).insert(cid, 100);
    assert!(armed().garrison_called_cities(&walled, 0).is_empty());
    let mut equal_guard = g.clone();
    equal_guard.remove_unit(defender);
    equal_guard.spawn_test_unit("line_infantry", 0, home);
    assert!(armed().garrison_called_cities(&equal_guard, 0).is_empty());
}

#[cfg(any())]
fn off_or_an_even_neighbour_leaves_the_soldier_alone() {
    let (mut g, _home, warrior) = threatened_capital(3);
    let mut off = BasicAi::new();
    assert_eq!(
        off.garrison_before_the_surprise_step(&mut g, 0, warrior),
        None
    );
    // One rival Warrior against our one: no call.
    let (mut g, _home, warrior) = threatened_capital(1);
    assert!(g.military_power(1) < GARRISON_CALL_RATIO * g.military_power(0));
    assert_eq!(
        armed().garrison_before_the_surprise_step(&mut g, 0, warrior),
        None
    );
}

#[cfg(any())]
fn an_unmet_neighbour_calls_nothing() {
    let (mut g, _home, warrior) = threatened_capital(3);
    g.players[0].met.remove(&1);
    g.players[1].met.remove(&0);
    let mut ai = armed();
    assert!(ai.garrison_called_cities(&g, 0).is_empty());
    assert_eq!(
        ai.garrison_before_the_surprise_step(&mut g, 0, warrior),
        None
    );
}

#[cfg(any())]
fn the_garrison_holds_once_home() {
    let (mut g, home, walker) = threatened_capital(3);
    g.remove_unit(walker);
    let warrior = g.spawn_test_unit("warrior", 0, home);
    let mut ai = armed();
    // The step takes the unit (it does not fall through to exploring); a
    // freshly placed unit may not fortify this turn, so `acted` is not read.
    assert!(ai
        .garrison_before_the_surprise_step(&mut g, 0, warrior)
        .is_some());
    assert_eq!(g.units[&warrior].pos, home);
}
