use super::*;
use crate::game::espionage_runtime_tests::{game_with_spy_cities, spy_with};

fn at_work(game: &mut Game, city: u32, target: Pos, turns: u32) -> (u32, SpyMission) {
    let spy = spy_with(game, 0, city, "");
    let mission = SpyMission {
        kind: "siphon_funds".to_string(),
        city,
        target,
        started: game.turn,
        ends: game.turn + turns,
    };
    game.spies.get_mut(&spy).unwrap().mission = Some(mission.clone());
    (spy, mission)
}

fn city_gold(game: &mut Game, city: u32) -> i64 {
    game.board_written();
    game.city_yields(city).gold.floor() as i64
}

#[cfg(any())]
fn the_best_turn_before_the_last_counts() {
    let (mut game, _, target, district) = game_with_spy_cities(774_301);
    let (spy, mission) = at_work(&mut game, target, district, 4);
    let rich = city_gold(&mut game, target);
    assert!(rich >= 2, "{rich}");
    game.turn += 1;
    game.siphon_goes_on(spy);
    assert_eq!(game.siphoned_haul(spy, &mission), 4 * (rich + 1));

    // The Market falls, and what was counted stays.
    let hub = game.cities.get_mut(&target).unwrap();
    hub.pillaged_buildings.insert(crate::name!("market"));
    assert!(city_gold(&mut game, target) < rich);
    game.turn += 1;
    game.siphon_goes_on(spy);
    assert_eq!(game.siphoned_haul(spy, &mission), 4 * (rich + 1));
}

#[cfg(any())]
fn a_mission_of_one_turn_brings_nothing() {
    let (mut game, _, target, district) = game_with_spy_cities(774_302);
    let (spy, mission) = at_work(&mut game, target, district, 1);
    assert_eq!(game.siphoned_haul(spy, &mission), 0);
}

/// The thief has everything at once. The victim's treasury is left alone, and the city
/// keeps its Gold back until the sum is made up.
#[cfg(any())]
fn the_city_makes_up_what_was_taken_turn_by_turn() {
    let (mut game, _, target, district) = game_with_spy_cities(774_303);
    for uid in game.player_unit_ids(1) {
        game.remove_unit(uid);
    }
    let (spy, mission) = at_work(&mut game, target, district, 4);
    game.players[1].gold = 3.0;
    let before = game.players[0].gold;
    game.apply_spy_mission_effect(spy, &mission, true);
    let haul = game.siphoned_haul(spy, &mission);
    assert!(haul > 3, "more than the victim has");
    assert_eq!(game.players[0].gold - before, haul as f64);
    assert_eq!(game.players[1].gold, 3.0);
    assert_eq!(game.cities[&target].siphoned.owed, haul);

    let mut untouched = game.clone();
    untouched.cities.get_mut(&target).unwrap().siphoned = Siphoned::default();
    let mut owed = haul;
    for turn in 0..12 {
        let had = [&game, &untouched].map(|game| game.players[1].gold);
        game.begin_turn(1);
        untouched.begin_turn(1);
        let got = untouched.players[1].gold - had[1] - (game.players[1].gold - had[0]);
        let left = game.cities[&target].siphoned.owed;
        assert!(
            (got - (owed - left) as f64).abs() < 1e-6,
            "turn {turn}: {got}"
        );
        assert!(left < owed || owed == 0, "turn {turn}: {left} of {owed}");
        assert_eq!(
            game.players[1].gold_per_turn,
            untouched.players[1].gold_per_turn
        );
        owed = left;
    }
    assert_eq!(owed, 0);
}

#[cfg(any())]
fn a_city_that_changes_hands_owes_nothing() {
    let (mut game, home, target, _) = game_with_spy_cities(774_304);
    game.cities.get_mut(&target).unwrap().siphoned.owed = 50;
    game.transfer_city(target, 0, true);
    assert!(game.cities[&target].siphoned.is_empty());
    assert_eq!(game.cities[&home].siphoned, Siphoned::default());
}

/// Gold, technologies and Great Works come home with the Spy or not at all.
#[cfg(any())]
fn a_spy_caught_on_its_way_out_brings_nothing() {
    let (mut game, home, target, district) = game_with_spy_cities(774_305);
    let (mut stayed, mut out, mut caught) = (0, 0, 0);
    for _ in 0..600 {
        let (spy, _) = at_work(&mut game, target, district, 4);
        let before = game.players[0].gold;
        game.resolve_spy_mission(spy);
        let paid = game.players[0].gold > before;
        let gained = game.spies.get(&spy).is_some_and(|spy| spy.level == 1);
        match game.spies.get(&spy) {
            Some(agent) if agent.captured_by.is_none() && agent.city == Some(home) => {
                out += u32::from(paid);
                assert_eq!(paid, gained);
            }
            Some(agent) if agent.captured_by.is_none() => {
                stayed += u32::from(paid);
                assert_eq!(paid, gained);
            }
            _ => {
                caught += 1;
                assert!(!paid && !gained);
            }
        }
        game.spies.remove(&spy);
    }
    assert!(
        stayed > 0 && out > 0 && caught > 0,
        "{stayed} {out} {caught}"
    );
}

/// The first Counterspy to have come answers, whoever is the better one. A catch at the
/// mission brings it a level and takes it off duty; the police's catch does neither.
#[cfg(any())]
fn a_counterspy_goes_off_duty_after_a_catch() {
    let (mut game, _, target, district) = game_with_spy_cities(774_306);
    let guard = |game: &mut Game, level: i64, came: u32| {
        let id = spy_with(game, 1, target, "");
        let spy = game.spies.get_mut(&id).unwrap();
        spy.level = level;
        spy.ready_turn = came;
        id
    };
    let better = guard(&mut game, 2, 1);
    let first = guard(&mut game, 0, 0);
    let post = SpyMission {
        kind: "counterspy".to_string(),
        city: target,
        target: district,
        started: 0,
        ends: 90,
    };
    let (mut by_the_guard, mut by_the_police) = (0, 0);
    for _ in 0..600 {
        for id in [better, first] {
            game.spies.get_mut(&id).unwrap().mission = Some(post.clone());
        }
        game.spies.get_mut(&first).unwrap().level = 0;
        assert_eq!(game.defending_counterspy(1, target, district), Some(first));
        let (spy, _) = at_work(&mut game, target, district, 4);
        game.resolve_spy_mission(spy);
        let lost = (game.spies.get(&spy)).is_none_or(|spy| spy.captured_by.is_some());
        let on_duty = game.spies[&first].mission.is_some();
        assert_eq!(game.spies[&first].level, i64::from(!on_duty));
        assert!(lost || on_duty);
        assert!(game.spies[&better].mission.is_some());
        assert_eq!(game.spies[&better].level, 2);
        by_the_guard += u32::from(!on_duty);
        by_the_police += u32::from(lost && on_duty);
        game.spies.remove(&spy);
    }
    assert!(
        by_the_guard > 0 && by_the_police > 0,
        "{by_the_guard} {by_the_police}"
    );
}
