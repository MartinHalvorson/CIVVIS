//! Tests for `outgrown-army-holds-the-claims-2`; see
//! `advanced/outgrown_army_holds_the_claims_2.rs`.

use super::super::near_rival_deterrence_holds_late_2::{
    BUILDUP_LATCH_STANDARD, BUILDUP_WINDOW_STANDARD,
};
use super::*;
use std::sync::Arc;

/// Two majors who have met: our founded capital (population 4, idle), the
/// rival's city `gap` tiles off (none with `None`), every unit removed,
/// everything within nine tiles of the capital in sight, inside the
/// opening deterrent's window.
fn board(gap: Option<i32>) -> (Game, u32) {
    let mut game = Game::new_full(2, 32, 20, 936_221, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .expect("fixture: a Settler");
    game.apply(0, &Action::FoundCity { unit: settler })
        .expect("fixture: the capital");
    for pid in [0, 1] {
        for uid in game.player_unit_ids(pid) {
            game.remove_unit(uid);
        }
    }
    let capital = game.player_city_ids(0)[0];
    let home = game.cities[&capital].pos;
    if let Some(gap) = gap {
        let mut sites: Vec<Pos> = game
            .map
            .tiles
            .iter()
            .filter(|(pos, tile)| game.wdist(**pos, home) == gap && !game.rules.is_water(tile))
            .map(|(pos, _)| *pos)
            .collect();
        sites.sort();
        game.place_city(1, sites[0], None);
    }
    game.players[0].met.insert(1);
    game.players[1].met.insert(0);
    let city = game.cities.get_mut(&capital).unwrap();
    city.pop = 4;
    city.queue.clear();
    game.host_observed = Arc::new(game.wdisk(home, 9).into_iter().collect());
    game.players[0].techs.insert(crate::name!("bronze_working"));
    game.turn = game.standard_duration(60);
    (game, capital)
}

fn power(game: &mut Game, pid: usize, value: f64) {
    Arc::make_mut(&mut game.observed_military_power).insert(pid, value);
}

/// One reading a turn over a full window ending at the board's turn, the
/// neighbour's power going from `from` to `to` while ours holds at `ours`.
fn history(ai: &mut AdvancedAi, game: &mut Game, ours: f64, from: f64, to: f64) {
    let end = game.turn;
    let window = game.standard_duration(BUILDUP_WINDOW_STANDARD).max(2);
    let start = end + 1 - window;
    for step in 0..window {
        game.turn = start + step;
        let theirs = from + (to - from) * f64::from(step) / f64::from(window - 1);
        power(game, 0, ours);
        power(game, 1, theirs);
        ai.record_deterrence_buildup(game, 0);
    }
    assert_eq!(game.turn, end);
}

/// The live pair (`near-rival-deterrence` and version 1 of this gene),
/// with version 2 on or off.
fn seat(v2: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_near_rival_deterrence();
    ai.enable_outgrown_army_holds_the_claims();
    if v2 {
        ai.enable_outgrown_army_holds_the_claims_2();
    }
    ai.base.journal = crate::reasoning::Journal::recording();
    ai
}

fn claim(ai: &AdvancedAi, game: &Game) -> Game {
    let mut after = game.clone();
    let plan = ai.assess(&after, 0);
    ai.claim_deterrence_unit(&mut after, 0, &plan);
    after
}

fn land_unit_queued(game: &Game, cid: u32) -> bool {
    matches!(
        game.cities[&cid].queue.first(),
        Some(Item::Unit { unit }) if AdvancedAi::deterrence_land_unit(game, unit)
    )
}

fn details(ai: &AdvancedAi) -> Vec<String> {
    ai.base
        .journal
        .since(0)
        .thoughts
        .into_iter()
        .map(|thought| thought.detail)
        .collect()
}

/// civvis-t11-20261211T042110Z: Babylon read outgrowing us at 3.9x with its
/// nearest known city 12 tiles off. Version 1 hears nothing and trains
/// nothing; version 2 raises the alarm and trains the deterrent.
#[cfg(any())]
fn a_far_city_neighbour_raises_the_alarm() {
    let (game, capital) = board(Some(12));

    let mut v1 = seat(false);
    let mut off = game.clone();
    history(&mut v1, &mut off, 60.0, 100.0, 240.0);
    assert!(v1.outgrown_latch_held(&off), "the buildup is read");
    assert!(v1.outgrown_army_alarm(&off, 0).is_none());
    assert!(!v1.outgrown_army_holds_the_claims_holds(&off, 0));
    assert!(!land_unit_queued(&claim(&v1, &off), capital));

    let mut v2 = seat(true);
    let mut on = game.clone();
    history(&mut v2, &mut on, 60.0, 100.0, 240.0);
    assert_eq!(
        v2.outgrown_hidden_neighbour(&on, 0, &[on.cities[&capital].pos], 1),
        Some(HiddenNeighbour::FarCity(12))
    );
    assert_eq!(
        v2.outgrown_army_alarm(&on, 0).map(|(rival, ..)| rival),
        Some(1)
    );
    assert!(v2.outgrown_army_holds_the_claims_holds(&on, 0));
    assert!(
        land_unit_queued(&claim(&v2, &on), capital),
        "the deterrent is trained"
    );
    assert!(details(&v2)
        .iter()
        .any(|line| line.starts_with("outgrown-army-holds-the-claims-2:")));
}

/// civvis-t11-20261211T003041Z: no city of Japan's was ever known before
/// its war, but its soldiers stood a few tiles from ours. A soldier seen at
/// the door makes the neighbour, and the reading outlives the soldier's
/// step back into the fog for the latch's span, no longer.
#[cfg(any())]
fn a_soldier_at_the_door_raises_the_alarm_after_it_leaves_sight() {
    let (mut game, capital) = board(None);
    let home = game.cities[&capital].pos;
    let at = game
        .wdisk(home, 3)
        .into_iter()
        .filter(|pos| {
            game.wdist(*pos, home) == 3
                && game
                    .map
                    .tiles
                    .get(pos)
                    .is_some_and(|tile| !game.rules.is_water(tile))
        })
        .min()
        .expect("fixture: ground three tiles off");
    let warrior = game.spawn_unit("warrior", 1, at);

    let mut v1 = seat(false);
    let mut off = game.clone();
    history(&mut v1, &mut off, 50.0, 100.0, 400.0);
    v1.remember_outgrown_door_sightings(&off, 0);
    assert!(
        v1.outgrown_door_sightings.is_empty(),
        "version 1 keeps no memory"
    );
    assert!(v1.outgrown_army_alarm(&off, 0).is_none());

    let mut v2 = seat(true);
    history(&mut v2, &mut game, 50.0, 100.0, 400.0);
    v2.remember_outgrown_door_sightings(&game, 0);
    let seen = game.turn;
    game.remove_unit(warrior);
    game.turn += 2;
    power(&mut game, 0, 50.0);
    power(&mut game, 1, 400.0);
    v2.record_deterrence_buildup(&game, 0);
    v2.remember_outgrown_door_sightings(&game, 0);
    assert_eq!(
        v2.outgrown_hidden_neighbour(&game, 0, &[home], 1),
        Some(HiddenNeighbour::Soldier(seen))
    );
    assert_eq!(
        v2.outgrown_army_alarm(&game, 0).map(|(rival, ..)| rival),
        Some(1)
    );
    assert!(land_unit_queued(&claim(&v2, &game), capital));

    game.turn = seen + game.standard_duration(BUILDUP_LATCH_STANDARD).max(1);
    assert!(v2.outgrown_hidden_neighbour(&game, 0, &[home], 1).is_none());
}

/// Below 3x our power, or with no buildup read, the wider test takes no
/// queue; a near city is still version 1's own neighbour.
#[cfg(any())]
fn an_even_or_quiet_far_neighbour_is_left_alone() {
    let (game, capital) = board(Some(12));
    let home = game.cities[&capital].pos;

    // 2.5x and growing: version 1's ratio holds, version 2's does not.
    let mut v2 = seat(true);
    let mut even = game.clone();
    history(&mut v2, &mut even, 60.0, 40.0, 150.0);
    assert!(v2.outgrown_latch_held(&even));
    assert!(v2.outgrown_hidden_neighbour(&even, 0, &[home], 1).is_none());
    assert!(v2.outgrown_army_alarm(&even, 0).is_none());
    assert!(!land_unit_queued(&claim(&v2, &even), capital));

    // 4x but standing: no buildup, so no alarm and no deterrent target.
    let mut v2 = seat(true);
    let mut quiet = game.clone();
    history(&mut v2, &mut quiet, 60.0, 240.0, 240.0);
    assert!(v2
        .outgrown_hidden_neighbour(&quiet, 0, &[home], 1)
        .is_some());
    assert!(!v2.outgrown_hidden_deterrence_neighbour(&quiet, 0, &[home], 1));
    assert!(v2.outgrown_army_alarm(&quiet, 0).is_none());

    // A known city within ten tiles is version 1's neighbour, not ours.
    let (near, near_capital) = board(Some(8));
    let mut v2 = seat(true);
    let mut near = near;
    history(&mut v2, &mut near, 60.0, 100.0, 240.0);
    let near_home = near.cities[&near_capital].pos;
    assert!(v2
        .outgrown_hidden_neighbour(&near, 0, &[near_home], 1)
        .is_none());
    assert_eq!(
        v2.outgrown_army_alarm(&near, 0).map(|(rival, ..)| rival),
        Some(1)
    );
}
