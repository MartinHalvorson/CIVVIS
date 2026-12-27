use super::*;
use crate::game::espionage_runtime_tests::{game_with_spy_cities, spy_with};
use crate::game::Action;
use crate::Pos;

/// The foreign city with these ways out besides its City Center, each on a tile of its
/// own, and a Spy of player 0's that has just been seen siphoning there.
fn seen(seed: u64, exits: &[&str]) -> (Game, u32, u32, SpyMission) {
    let (mut game, _home, target, district) = game_with_spy_cities(seed);
    let city = game.cities.get_mut(&target).unwrap();
    for (exit, _) in WAYS_OUT {
        city.districts.remove(Name::new(exit));
    }
    let sites: Vec<Pos> = city
        .owned_tiles
        .iter()
        .copied()
        .filter(|tile| *tile != city.pos)
        .collect();
    for (exit, site) in exits.iter().zip(sites) {
        city.districts.insert(Name::new(exit), site);
        let tile = game.map.tiles.get_mut(&site).unwrap();
        tile.district = Some(Name::new(exit));
        tile.pillaged = false;
    }
    let spy = spy_with(&mut game, 0, target, "");
    let mission = SpyMission {
        kind: "fabricate_scandal".to_string(),
        city: target,
        target: district,
        started: game.turn,
        ends: game.turn,
    };
    game.spies.get_mut(&spy).unwrap().mission = Some(mission.clone());
    game.board_written();
    (game, target, spy, mission)
}

fn by_person(game: &mut Game, spy: u32, mission: &SpyMission) {
    game.human_seats.insert(0);
    let agent = game.spies[&spy].clone();
    game.spy_must_run(&agent, mission, false);
}

fn ways(game: &Game, spy: u32) -> Vec<String> {
    game.legal_spy_actions(0, spy)
        .into_iter()
        .map(|action| match action {
            Action::SpyEscape { by, .. } => by.to_string(),
            other => panic!("{other:?} is no way out"),
        })
        .collect()
}

#[test]
fn a_person_picks_among_the_exits_that_stand() {
    let (mut game, target, spy, mission) = seen(774_301, &["harbor", "aerodrome"]);
    assert!(ways(&game, spy).is_empty(), "nobody has seen it yet");
    by_person(&mut game, spy, &mission);
    assert_eq!(ways(&game, spy), ["city_center", "harbor", "aerodrome"]);
    // The seat's own board says the same, though it cannot look into the city.
    assert_eq!(
        game.player_decision_view(0).legal_spy_actions(0, spy),
        game.legal_spy_actions(0, spy)
    );

    let site = game.cities[&target].districts.0[0].1[0];
    let gone = game.cities[&target].districts.0[0].0.to_string();
    game.map.tiles.get_mut(&site).unwrap().pillaged = true;
    game.board_written();
    assert!(
        !ways(&game, spy).contains(&gone),
        "a pillaged {gone} is no way out"
    );
    let shut = Action::SpyEscape {
        spy,
        by: Name::new(&gone),
    };
    assert!(game.apply(0, &shut).is_err());
    let foot = Action::SpyEscape {
        spy,
        by: crate::name!("city_center"),
    };
    assert!(game.apply(1, &foot).is_err(), "not another player's Spy");
    game.apply(0, &foot).unwrap();
    assert!(game.spies.get(&spy).is_none_or(|spy| spy.mission.is_none()));
    assert!(game.apply(0, &foot).is_err(), "it has run");
}

/// Each way takes the turns of its district to come home, and the police stand in the
/// quicker ones more often.
#[test]
fn a_quicker_way_home_is_a_riskier_one() {
    let (mut game, _, spy, mission) = seen(774_302, &["aerodrome", "harbor", "commercial_hub"]);
    let start = game.spies[&spy].clone();
    let mut got_away = Vec::new();
    for (way, turns) in WAYS_OUT {
        let mut home = 0;
        for _ in 0..3_000 {
            game.spies.insert(spy, start.clone());
            by_person(&mut game, spy, &mission);
            game.do_spy_escape(0, spy, Name::new(way)).unwrap();
            if let Some(free) = game.spies.get(&spy).filter(|spy| spy.captured_by.is_none()) {
                assert_eq!(free.ready_turn, game.turn + turns, "{way}");
                assert_eq!(free.city, game.spy_home_city(0));
                home += 1;
            }
        }
        got_away.push(home);
    }
    // 135 of 216 rolls reach 10 and 35 reach 14, which is asked where the police wait.
    for (home, watched) in got_away.iter().zip([0.1, 0.2, 0.3, 0.4]) {
        let odds = (135.0 - 100.0 * watched) / 216.0;
        let expected = 3_000.0 * odds;
        assert!(
            (f64::from(*home) - expected).abs() < 110.0,
            "{got_away:?}: {expected} of 3,000"
        );
    }
}

/// A computer player's Spy takes any way, and one that nobody answered for by the end of
/// its owner's turn goes on foot.
#[test]
fn a_computer_picks_at_random_and_silence_means_on_foot() {
    let (mut game, _, spy, mission) = seen(774_303, &["aerodrome"]);
    let start = game.spies[&spy].clone();
    let mut quick = 0;
    let mut slow = 0;
    for _ in 0..400 {
        game.spies.insert(spy, start.clone());
        game.spy_must_run(&start, &mission, false);
        if let Some(free) = game.spies.get(&spy).filter(|spy| spy.captured_by.is_none()) {
            assert!(free.mission.is_none(), "nobody is asked");
            quick += usize::from(free.ready_turn == game.turn + 1);
            slow += usize::from(free.ready_turn == game.turn + 4);
        }
    }
    assert!(quick > 50 && slow > 50, "{quick} by air, {slow} on foot");

    let mut home = 0;
    for _ in 0..40 {
        game.spies.insert(spy, start.clone());
        by_person(&mut game, spy, &mission);
        game.spies_on_the_run_leave_on_foot(0);
        if let Some(free) = game.spies.get(&spy).filter(|spy| spy.captured_by.is_none()) {
            assert_eq!(free.ready_turn, game.turn + 4);
            home += 1;
        }
    }
    assert!(home > 0);
    let left = |key: &String| key.starts_with("spy_on_the_run");
    assert!(!game.players[0].counters.keys().any(left));
}

/// Where there is one way out there is nothing to ask.
#[test]
fn one_way_out_is_no_choice() {
    let (mut game, _, spy, mission) = seen(774_304, &[]);
    by_person(&mut game, spy, &mission);
    assert!(game.spies.get(&spy).is_none_or(|spy| spy.mission.is_none()));
}

/// A mission gives its level when it succeeds, so the Spy has it on the run. One with
/// something to carry off has not succeeded before it is out.
#[test]
fn a_mission_that_is_done_helps_the_spy_get_away() {
    for (kind, learned) in [("fabricate_scandal", true), ("siphon_funds", false)] {
        let (mut game, target, spy, mission) = seen(774_305, &["commercial_hub"]);
        game.human_seats.insert(0);
        let city = game.cities.get_mut(&target).unwrap();
        city.siphoned.hauls.insert(spy, 50);
        let mission = SpyMission {
            kind: kind.to_string(),
            ends: mission.started + 8,
            ..mission
        };
        let mut start = game.spies[&spy].clone();
        start.mission = Some(mission.clone());
        let mut levels = [0, 0];
        for _ in 0..600 {
            game.spies.insert(spy, start.clone());
            game.players[0].counters.remove(&on_the_run(spy));
            game.resolve_spy_mission(spy);
            let running = game.players[0].counters.contains_key(&on_the_run(spy));
            if running {
                assert_eq!(game.spies[&spy].mission.as_ref(), Some(&mission));
                levels[game.spies[&spy].level as usize] += 1;
            }
        }
        assert!(levels[0] > 0, "{kind}: a failure teaches nothing");
        assert_eq!(levels[1] > 0, learned, "{kind}: {levels:?}");
    }
}

/// A computer player's Spy also flies out of an Aerodrome that is still being built or lies
/// in ruins, where the police never wait. A person is not offered it.
#[test]
fn a_computer_takes_ways_that_do_not_stand() {
    for pillaged in [true, false] {
        let (mut game, target, spy, mission) = seen(774_306, &["aerodrome"]);
        let aerodrome = crate::name!("aerodrome");
        let city = game.cities.get_mut(&target).unwrap();
        let site = city.districts.0[0].1[0];
        if !pillaged {
            city.districts.remove(aerodrome);
        }
        let tile = game.map.tiles.get_mut(&site).unwrap();
        tile.pillaged = pillaged;
        if !pillaged {
            tile.district = None;
            tile.district_foundation = Some(crate::world::DistrictFoundation {
                district: aerodrome,
                cost: 100.0,
            });
        }
        game.board_written();
        let start = game.spies[&spy].clone();
        let mut by_air = 0;
        for _ in 0..2_000 {
            game.spies.insert(spy, start.clone());
            game.spy_must_run(&start, &mission, false);
            by_air +=
                u32::from(game.spies.get(&spy).is_some_and(|spy| {
                    spy.captured_by.is_none() && spy.ready_turn == game.turn + 1
                }));
        }
        // Half of them go that way, and 135 of 216 rolls let one go.
        assert!(by_air.abs_diff(625) < 90, "pillaged {pillaged}: {by_air}");
        game.spies.insert(spy, start);
        by_person(&mut game, spy, &mission);
        assert!(game.legal_spy_actions(0, spy).is_empty());
    }
}
