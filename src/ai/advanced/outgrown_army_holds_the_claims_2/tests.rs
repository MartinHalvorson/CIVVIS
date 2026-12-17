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
        ai.record_deterrence_buildup();
    }
    assert_eq!(game.turn, end);
}

/// The live pair (`near-rival-deterrence` and version 1 of this gene),
/// with version 2 on or off.
fn seat(v2: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_near_rival_deterrence();
    if v2 {}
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
