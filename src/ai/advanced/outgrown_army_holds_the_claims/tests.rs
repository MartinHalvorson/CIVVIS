use super::super::near_rival_deterrence::{
    DETERRENCE_END_STANDARD, DETERRENCE_NEAR_TILES, DETERRENCE_START_STANDARD,
};
use super::super::near_rival_deterrence_holds_late::DeterrencePhase;
use super::super::near_rival_deterrence_holds_late_2::BUILDUP_WINDOW_STANDARD;
use super::*;

/// Two majors who have met, each with one city within the neighbour radius,
/// our capital idle at population 4, every unit removed, five turns past the
/// opening window. Returns the game and our capital.
fn neighbours() -> (Game, u32) {
    let mut game = Game::new_full(2, 32, 20, 936_221, 400, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .expect("a settler");
    game.apply(0, &Action::FoundCity { unit: settler })
        .expect("founded");
    for pid in [0, 1] {
        for uid in game.player_unit_ids(pid) {
            game.remove_unit(uid);
        }
    }
    let ours = game.player_city_ids(0)[0];
    let home = game.cities[&ours].pos;
    let mut sites: Vec<Pos> = game
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| {
            (5..=DETERRENCE_NEAR_TILES).contains(&game.wdist(**pos, home))
                && !game.rules.is_water(tile)
        })
        .map(|(pos, _)| *pos)
        .collect();
    sites.sort();
    game.place_city(1, sites[0], None);
    game.players[0].met.insert(1);
    game.players[1].met.insert(0);
    let city = game.cities.get_mut(&ours).unwrap();
    city.pop = 4;
    city.queue.clear();
    game.players[0].techs.insert(crate::name!("bronze_working"));
    game.turn = game.standard_duration(DETERRENCE_END_STANDARD) + 5;
    (game, ours)
}

fn power(game: &mut Game, pid: usize, value: f64) {
    std::sync::Arc::make_mut(&mut game.observed_military_power).insert(pid, value);
}

/// The live deterrence pair (opening gene and version 2 of the late one) on
/// a Domination seat, with this gene on or off.
fn domination(on: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_near_rival_deterrence();
    if on {}
    ai.victory_target = Some(VictoryTarget::Domination);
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

/// One reading a turn over a full window ending at `end`, the neighbour's
/// power going from `from` to `to` while ours holds at `ours`.
fn history(ai: &mut AdvancedAi, game: &mut Game, end: u32, ours: f64, from: f64, to: f64) {
    let window = game.standard_duration(BUILDUP_WINDOW_STANDARD).max(2);
    let start = end + 1 - window;
    for step in 0..window {
        game.turn = start + step;
        let theirs = from + (to - from) * f64::from(step) / f64::from(window - 1);
        power(game, 0, ours);
        power(game, 1, theirs);
        ai.record_deterrence_buildup();
    }
}

/// A buildup read before the opening window opens it; without one the
/// window waits for its turn.
#[test]
fn the_buildup_opens_the_opening_deterrent_early() {
    let (mut game, ours) = neighbours();
    let early = game.standard_duration(DETERRENCE_START_STANDARD) - 3;
    assert!(early >= game.standard_duration(BUILDUP_WINDOW_STANDARD));

    let mut live = domination(false);
    let mut off_game = game.clone();
    history(&mut live, &mut off_game, early, 50.0, 100.0, 300.0);
    assert_eq!(live.deterrence_phase(&off_game), None);
    assert!(!land_unit_queued(&claim(&live, &off_game), ours));

    let mut ai = domination(true);
    history(&mut ai, &mut game, early, 50.0, 100.0, 300.0);
    assert_eq!(ai.deterrence_phase(&game), Some(DeterrencePhase::Opening));
    assert!(land_unit_queued(&claim(&ai, &game), ours));
}
