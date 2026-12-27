//! Host mission offers and the roll thresholds behind them.

use super::{at_least, escape, escape_chance, outcome, success, Escape, Outcome, AT_LEAST};
use crate::game::{Game, HostSpyTarget, HostUnitFacts, Item, SpyMission};
use std::sync::Arc;

#[cfg(any())]
fn the_roll_table_counts_all_three_dice_and_recovers_the_observed_offers() {
    for (i, &ways) in AT_LEAST.iter().enumerate() {
        let mut counted = 0;
        for a in 1..=6 {
            for b in 1..=6 {
                for c in 1..=6 {
                    counted += u32::from(a + b + c >= i + 3);
                }
            }
        }
        assert_eq!(ways, counted);
    }
    // Every distinct risky success quote on the T11 Deity spy menus.
    for (level, ticks) in (-3..=6).zip([11, 22, 40, 65, 95, 127, 160, 189, 214, 231]) {
        assert_eq!(success(15, level), f64::from(ticks) / 256.0);
    }
    assert_eq!(success(16, -8), 11.0 / 256.0);
    assert_eq!(success(13, 9), 231.0 / 256.0);
}

/// The ways, out of 216, that a mission ends in each outcome.
fn ways(base: i64, level: i64) -> [u32; 6] {
    let mut ways = [0; 6];
    for roll in 3..=18 {
        ways[outcome(base, level, roll) as usize] += at_least(roll) - at_least_above(roll);
    }
    ways
}

fn at_least_above(roll: i64) -> u32 {
    if roll == 18 {
        0
    } else {
        at_least(roll + 1)
    }
}

#[cfg(any())]
fn one_roll_gives_the_menus_success_and_failure_quotes() {
    // `success` and `fail` of a live menu, in units of 1/256. `fail` adds the
    // two failures that leave the Spy free.
    for (level, quoted, failed) in [
        (-3, 11, 53),
        (-2, 22, 71),
        (-1, 40, 85),
        (0, 65, 93),
        (1, 95, 93),
        (2, 127, 86),
        (3, 160, 71),
        (4, 189, 53),
        (5, 214, 35),
        (6, 231, 18),
    ] {
        let ways = ways(15, level);
        let ticks = |ways: u32| ways * 256 / 216;
        assert_eq!(ways.iter().sum::<u32>(), 216);
        assert_eq!(ticks(ways[0]) + ticks(ways[1]), quoted, "level {level}");
        assert_eq!(ticks(ways[2]) + ticks(ways[3]), failed, "level {level}");
    }
}

#[cfg(any())]
fn no_spy_is_too_good_to_fail() {
    for level in 7..30 {
        assert_eq!(ways(15, level), [181, 15, 10, 6, 3, 1], "level {level}");
        assert_eq!(success(15, level), 231.0 / 256.0);
    }
    assert_eq!(outcome(13, 0, 13), Outcome::SuccessUndetected);
    assert_eq!(outcome(13, 0, 11), Outcome::SuccessMustEscape);
    assert_eq!(outcome(13, 0, 10), Outcome::FailUndetected);
    assert_eq!(outcome(13, 0, 8), Outcome::FailMustEscape);
    assert_eq!(outcome(13, 0, 6), Outcome::Captured);
    assert_eq!(outcome(13, 0, 5), Outcome::Killed);
}

#[cfg(any())]
fn a_detected_spy_escapes_on_ten_and_on_fourteen_past_the_police() {
    assert_eq!(escape_chance(0, false), 135.0 / 216.0);
    assert_eq!(escape_chance(1, false), 160.0 / 216.0);
    assert_eq!(escape_chance(3, false), 196.0 / 216.0);
    // Ace Driver is worth four levels, as much as the police cost.
    assert_eq!(escape_chance(0, true), 35.0 / 216.0);
    assert_eq!(escape_chance(4, true), 135.0 / 216.0);
    for (police, needed) in [(false, 10), (true, 14)] {
        assert_eq!(escape(0, police, needed), Escape::Escaped);
        assert_eq!(escape(0, police, needed - 1), Escape::Captured);
        assert_eq!(escape(0, police, needed - 2), Escape::Captured);
        assert_eq!(escape(0, police, needed - 3), Escape::Killed);
    }
}

fn posting() -> (Game, u32, SpyMission) {
    let mut g = Game::new_full(2, 24, 16, 774_260, 250, 0, false);
    for owner in 0..2 {
        let settler = g
            .player_unit_ids(owner)
            .into_iter()
            .find(|u| g.units[u].kind == "settler")
            .unwrap();
        g.found_city_for(owner, g.units[&settler].pos, None);
    }
    let home = g.player_city_ids(0)[0];
    let city = g.player_city_ids(1)[0];
    g.players[0]
        .civics
        .insert(crate::name!("diplomatic_service"));
    assert!(g.complete_item(
        0,
        home,
        &Item::Unit {
            unit: crate::name!("spy")
        }
    ));
    let spy = *g.spies.keys().next().unwrap();
    let agent = g.spies.get_mut(&spy).unwrap();
    agent.city = Some(city);
    agent.ready_turn = g.turn;
    let mission = SpyMission {
        kind: "gain_sources".to_string(),
        city,
        target: g.cities[&city].pos,
        started: g.turn,
        ends: g.turn,
    };
    (g, spy, mission)
}

#[cfg(any())]
fn the_offered_mission_selects_its_own_difficulty_and_sources_advance_two_steps() {
    let (mut g, spy, mission) = posting();
    let chance = |game: &Game, kind: &str| {
        game.spy_success_chance(
            spy,
            &SpyMission {
                kind: kind.to_string(),
                ..mission.clone()
            },
        )
    };
    for (kind, ticks) in [
        ("counterspy", 256),
        ("listening_post", 256),
        ("gain_sources", 256),
        ("fabricate_scandal", 127),
        ("siphon_funds", 127),
        ("foment_unrest", 127),
        ("neutralize_governor", 95),
        ("sabotage_production", 95),
        ("steal_tech_boost", 95),
        ("great_work_heist", 65),
        ("disrupt_rocketry", 65),
        ("breach_dam", 65),
        ("recruit_partisans", 40),
        ("unknown", 0),
    ] {
        assert_eq!(chance(&g, kind), f64::from(ticks) / 256.0, "{kind}");
    }
    g.apply_spy_mission_effect(spy, &mission, true);
    assert_eq!(chance(&g, "disrupt_rocketry"), 127.0 / 256.0);
    assert_eq!(chance(&g, "steal_tech_boost"), 160.0 / 256.0);
    g.turn = g.spies[&spy].sources_until;
    assert_eq!(chance(&g, "disrupt_rocketry"), 65.0 / 256.0);
}

#[cfg(any())]
fn only_the_current_ready_spy_may_use_the_hosts_quote_for_this_target() {
    let (mut g, id, mut mission) = posting();
    mission.kind = "steal_tech_boost".into();
    let estimate = g.spy_success_chance(id, &mission);
    let quote = |game: &mut Game, success, on_menu| {
        let mut menu = std::collections::BTreeSet::new();
        if on_menu {
            menu.insert(mission.kind.clone());
        }
        let offer = HostSpyTarget {
            pos: mission.target,
            observed_turn: Some(game.turn),
            turns: Some(4),
            success,
            fail: None,
        };
        Arc::make_mut(&mut game.host_unit_facts).insert(
            id,
            HostUnitFacts {
                spy_missions: Some(menu),
                spy_targets: Some([(mission.kind.clone(), offer)].into()),
                ..Default::default()
            },
        );
    };
    for p in [None, Some(f64::NAN), Some(-0.5), Some(1.01)] {
        quote(&mut g, p, true);
        assert_eq!(g.spy_success_chance(id, &mission), estimate);
    }
    quote(&mut g, Some(0.625), false);
    assert_eq!(g.spy_success_chance(id, &mission), estimate);
    for chance in [0.0, 1.0, 0.625] {
        quote(&mut g, Some(chance), true);
        assert_eq!(g.spy_success_chance(id, &mission), chance);
    }

    let mut other = mission.clone();
    other.target.0 += 1;
    assert_eq!(g.spy_success_chance(id, &other), estimate);
    let mut busy = g.clone();
    busy.spies.get_mut(&id).unwrap().mission = Some(mission.clone());
    assert_eq!(busy.spy_success_chance(id, &mission), estimate);
    let mut arriving = g.clone();
    arriving.spies.get_mut(&id).unwrap().ready_turn = g.turn + 1;
    assert_eq!(arriving.spy_success_chance(id, &mission), estimate);
    g.turn += 1;
    mission.started = g.turn;
    assert_eq!(g.spy_success_chance(id, &mission), estimate);
}
