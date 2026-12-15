use super::super::near_rival_deterrence::{DETERRENCE_END_STANDARD, DETERRENCE_NEAR_TILES};
use super::super::near_rival_deterrence_holds_late::DeterrencePhase;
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

fn v2() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_near_rival_deterrence();
    ai.enable_near_rival_deterrence_holds_late_2();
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

/// Feed `ai` one reading a turn over a full window, the neighbour's power
/// going from `from` to `to` while ours holds at `ours`; the game ends on
/// the window's last turn.
fn history(ai: &mut AdvancedAi, game: &mut Game, ours: f64, from: f64, to: f64) {
    let window = game.standard_duration(BUILDUP_WINDOW_STANDARD).max(2);
    let start = game.turn;
    for step in 0..window {
        game.turn = start + step;
        let theirs = from + (to - from) * f64::from(step) / f64::from(window - 1);
        power(game, 0, ours);
        power(game, 1, theirs);
        ai.record_deterrence_buildup(game, 0);
    }
}

#[cfg(any())]
fn the_reading_wants_growth_that_outpaces_ours() {
    let rising = [(0, 200.0, 100.0), (5, 220.0, 100.0), (20, 400.0, 110.0)];
    assert!(
        AdvancedAi::deterrence_buildup_reading(&rising, 20, 20).is_some(),
        "the neighbour doubled while we stood still"
    );
    let pace = [(0, 200.0, 100.0), (20, 400.0, 200.0)];
    assert!(
        AdvancedAi::deterrence_buildup_reading(&pace, 20, 20).is_none(),
        "we kept pace"
    );
    let standing = [(0, 400.0, 100.0), (20, 410.0, 100.0)];
    assert!(
        AdvancedAi::deterrence_buildup_reading(&standing, 20, 20).is_none(),
        "a standing gap is not a buildup"
    );
    let collapsed = [(0, 4.0, 100.0), (10, 380.0, 100.0), (20, 400.0, 100.0)];
    assert!(
        AdvancedAi::deterrence_buildup_reading(&collapsed, 20, 20).is_none(),
        "one collapsed public reading does not fake growth"
    );
    let tiny = [(0, 20.0, 10.0), (20, 50.0, 10.0)];
    assert!(
        AdvancedAi::deterrence_buildup_reading(&tiny, 20, 20).is_none(),
        "too small a gain"
    );
    let level = [(0, 200.0, 350.0), (20, 400.0, 360.0)];
    assert!(
        AdvancedAi::deterrence_buildup_reading(&level, 20, 20).is_none(),
        "already at the late target"
    );
}

/// Off records nothing; version 2 alone trains no deterrent against a
/// standing 2x gap past the window, but does once the neighbour's army
/// has doubled in the window against ours.
#[cfg(any())]
fn version_two_answers_the_buildup_not_the_standing_gap() {
    let (mut game, ours) = neighbours();

    let mut off = AdvancedAi::new();
    off.enable_near_rival_deterrence();
    history(&mut off, &mut game.clone(), 100.0, 100.0, 400.0);
    assert!(off.deterrence_power_seen.is_empty() && off.deterrence_buildup_latch.is_empty());

    // A standing gap: 200 against our 100 the whole window.
    let mut ai = v2();
    let mut standing = game.clone();
    history(&mut ai, &mut standing, 100.0, 200.0, 200.0);
    assert_eq!(ai.deterrence_phase(&standing), Some(DeterrencePhase::Late));
    assert!(
        ai.deterrence_threat(&standing, 0).is_none(),
        "no buildup read"
    );
    assert!(!land_unit_queued(&claim(&ai, &standing), ours));

    // Version 1 answers the same standing gap: version 2 is the narrower one.
    let mut v1 = AdvancedAi::new();
    v1.enable_near_rival_deterrence();
    v1.enable_near_rival_deterrence_holds_late();
    assert!(land_unit_queued(&claim(&v1, &standing), ours));

    // A buildup: 100 -> 400 against our 100.
    let mut ai = v2();
    history(&mut ai, &mut game, 100.0, 100.0, 400.0);
    assert!(ai.deterrence_buildup_holds(&game, 1));
    assert_eq!(
        ai.deterrence_threat(&game, 0).map(|(rival, _)| rival),
        Some(1)
    );
    let after = claim(&ai, &game);
    assert!(land_unit_queued(&after, ours), "the deterrent is trained");
    let head = after.cities[&ours].queue.first().cloned().unwrap();
    assert!(ai.deterrence_unit_holds(&after, 0, &head));

    // The latch lapses once the curve has been flat long enough.
    let lapse = game.standard_duration(BUILDUP_LATCH_STANDARD).max(1);
    let mut later = game.clone();
    later.turn += lapse;
    assert!(!ai.deterrence_buildup_holds(&later, 1));
}
