use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::ai::advanced::{GrandStrategy, VictoryTarget};

fn fixture() -> (Game, AdvancedAi, u32) {
    let mut g = Game::new_full(2, 40, 24, 936302, 650, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
    }
    g.found_city_for(0, (10, 12), None);
    let rival_city = g.found_city_for(1, (26, 12), None);
    g.record_contact(0, 1);
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    g.current = 0;
    g.turn = 180;
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_war_kills_the_bands_2();
    (g, ai, rival_city)
}

fn plan_on(city: Option<u32>) -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: city,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: 0,
    }
}

/// G409's shape: a Spanish band three tiles from a cavalry of ours, at war.
#[cfg(any())]
fn a_band_in_reach_is_run_down() {
    let (mut g, mut ai, rival_city) = fixture();
    let band = g.spawn_test_unit("rock_band", 1, (16, 12));
    let hunter = g.spawn_test_unit("cavalry", 0, (13, 12));
    let hunters = ai.plan_band_hunt(&mut g, 0, &plan_on(None), &BTreeSet::new());
    assert_eq!(hunters, BTreeSet::from([hunter]));
    assert_eq!(
        g.units[&band].pos, g.cities[&rival_city].pos,
        "the band retreats to its owner's nearest friendly city"
    );
    assert_eq!(g.units[&hunter].pos, (16, 12));
    assert_eq!(g.players[0].counters.get("band_hunt:killed"), Some(&1));
}

#[cfg(any())]
fn both_hunts_reserve_the_army_for_enabled_victories() {
    for use_early_hunt in [false, true] {
        for culture_enabled in [false, true] {
            let (mut g, mut ai, rival_city) = fixture();
            g.victory_conditions = crate::game::VictoryConditions::parse(if culture_enabled {
                "domination,culture,score"
            } else {
                "domination,score"
            })
            .unwrap();
            if use_early_hunt {
                ai.disable_war_kills_the_bands_2();
                ai.enable_war_kills_the_bands_2();
            }
            let start = (13, 12);
            let at = (14, 12);
            let band = g.spawn_test_unit("rock_band", 1, at);
            let hunter = g.spawn_test_unit("musketman", 0, start);
            let moves = g.units[&hunter].moves_left;
            let hunters = ai.plan_band_hunt(&mut g, 0, &plan_on(None), &BTreeSet::new());
            assert_eq!(hunters.contains(&hunter), culture_enabled);
            assert_eq!(g.units[&band].pos == at, !culture_enabled);
            if culture_enabled {
                assert_eq!(g.units[&hunter].pos, at);
                assert_eq!(g.units[&band].pos, g.cities[&rival_city].pos);
            } else {
                assert_eq!(g.units[&hunter].pos, start);
                assert_eq!(g.units[&hunter].moves_left, moves);
                assert!(!g.players[0].counters.contains_key("band_hunt:killed"));
            }
        }
    }
}

#[cfg(any())]
fn war_kills_the_bands_2_is_opt_in() {
    opt_in_off_in_both_controllers("war-kills-the-bands-2", |ai| ai.war_kills_the_bands_2);
}

/// G424: the host let two Trebuchet `CAPTURE`s stand with the band alive.
/// Version one sends the nearest military body; version two only a
/// melee-capable one.
#[cfg(any())]
fn version_two_hunts_with_melee_bodies_only() {
    let run = |with_cavalry: bool| {
        let (mut g, mut ai, _) = fixture();
        ai.enable_war_kills_the_bands_2();
        let band = g.spawn_test_unit("rock_band", 1, (15, 12));
        g.spawn_test_unit("trebuchet", 0, (13, 12));
        let cavalry = with_cavalry.then(|| g.spawn_test_unit("cavalry", 0, (11, 12)));
        let hunters = ai.plan_band_hunt(&mut g, 0, &plan_on(None), &BTreeSet::new());
        (hunters, cavalry, g.units[&band].pos == (15, 12))
    };
    let (hunters, _, standing) = run(false);
    assert!(hunters.is_empty(), "a siege gun is no hunter");
    assert!(standing);
    let (hunters, cavalry, standing) = run(true);
    assert_eq!(
        hunters,
        BTreeSet::from([cavalry.unwrap()]),
        "the cavalry goes"
    );
    assert!(!standing);
}

/// The live military pass runs the version-two hunt before the battle is
/// planned, so the body is still free when the hunt reads it.
#[cfg(any())]
fn version_two_hunts_in_the_military_pass() {
    let run = |v2: bool| {
        let (mut g, mut ai, _) = fixture();
        ai.disable_war_kills_the_bands_2();
        if v2 {
            ai.enable_war_kills_the_bands_2();
        }
        let band = g.spawn_test_unit("rock_band", 1, (16, 12));
        g.spawn_test_unit("cavalry", 0, (13, 12));
        ai.advanced_units(&mut g, 0, &plan_on(None));
        (
            g.units[&band].pos == (16, 12),
            g.players[0].counters.get("band_hunt:killed").copied(),
        )
    };
    assert_eq!(run(false), (true, None), "off: the band stands");
    assert_eq!(run(true), (false, Some(1)), "v2: run down in the pass");
}
