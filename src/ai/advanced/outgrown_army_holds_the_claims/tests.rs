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
    ai.enable_near_rival_deterrence_holds_late_2();
    if on {
        ai.enable_outgrown_army_holds_the_claims();
    }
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
        ai.record_deterrence_buildup(game, 0);
    }
}

/// Past the window on a Domination seat, the live pair trains nothing
/// against a neighbour that quadrupled its army (the late claim skips the
/// seat); this gene trains the deterrent. A standing gap still costs nothing.
#[cfg(any())]
fn a_domination_seat_answers_the_buildup() {
    let (mut game, ours) = neighbours();
    let end = game.turn;

    let mut live = domination(false);
    let mut off_game = game.clone();
    history(&mut live, &mut off_game, end, 100.0, 100.0, 400.0);
    assert_eq!(live.deterrence_phase(&off_game), None);
    assert!(!land_unit_queued(&claim(&live, &off_game), ours));
    assert!(!live.outgrown_army_holds_the_claims_holds(&off_game, 0));

    let mut ai = domination(true);
    history(&mut ai, &mut game, end, 100.0, 100.0, 400.0);
    assert_eq!(ai.deterrence_phase(&game), Some(DeterrencePhase::Late));
    assert_eq!(
        ai.outgrown_army_alarm(&game, 0).map(|(rival, ..)| rival),
        Some(1)
    );
    assert!(ai.outgrown_army_holds_the_claims_holds(&game, 0));
    let after = claim(&ai, &game);
    assert!(land_unit_queued(&after, ours), "the deterrent is trained");

    // A standing gap: 400 against our 100 the whole window.
    let (mut standing, ours) = neighbours();
    let mut ai = domination(true);
    history(&mut ai, &mut standing, end, 100.0, 400.0, 400.0);
    assert!(ai.outgrown_army_alarm(&standing, 0).is_none());
    assert!(!ai.outgrown_army_holds_the_claims_holds(&standing, 0));
    assert!(!land_unit_queued(&claim(&ai, &standing), ours));
}

/// A buildup read before the opening window opens it; without one the
/// window waits for its turn.
#[cfg(any())]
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

/// The alarm lapses at war, with a friend under `deterrence-trusts-a-friend`,
/// and once our power reaches 0.8 of theirs; more cities may train at once
/// only under it.
#[cfg(any())]
fn the_alarm_reads_peace_and_the_gap() {
    let (mut game, _) = neighbours();
    let end = game.turn;
    let mut ai = domination(true);
    history(&mut ai, &mut game, end, 100.0, 100.0, 400.0);
    assert!(ai.outgrown_army_alarm(&game, 0).is_some());
    assert_eq!(ai.deterrence_max_queued(&game, 0, 9), 5);
    assert_eq!(ai.deterrence_max_queued(&game, 0, 2), DETERRENCE_MAX_QUEUED);

    let mut level = game.clone();
    power(&mut level, 0, 330.0);
    assert!(ai.outgrown_army_alarm(&level, 0).is_none());
    assert_eq!(
        ai.deterrence_max_queued(&level, 0, 9),
        DETERRENCE_MAX_QUEUED
    );

    let mut war = game.clone();
    war.at_war.insert((0, 1));
    assert!(ai.outgrown_army_alarm(&war, 0).is_none());

    let mut off = ai.clone();
    off.disable_outgrown_army_holds_the_claims();
    assert!(off.outgrown_army_alarm(&game, 0).is_none());
    assert!(!off.outgrown_latch_held(&game));
}
