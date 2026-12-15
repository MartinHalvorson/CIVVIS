use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use std::collections::BTreeSet;

const FAITH: &str = "Orthodoxy";

const LANES: [Option<VictoryTarget>; 6] = [
    None,
    Some(VictoryTarget::Science),
    Some(VictoryTarget::Culture),
    Some(VictoryTarget::Diplomacy),
    Some(VictoryTarget::Religion),
    Some(VictoryTarget::Domination),
];

fn seat(lane: Option<VictoryTarget>) -> AdvancedAi {
    match lane {
        Some(lane) => AdvancedAi::targeting(lane),
        None => AdvancedAi::new(),
    }
}

/// Four majors on open grassland, every unit removed. We hold three cities;
/// seat 1 founded the faith, one city of ours leans to it and a Missionary of
/// it stands two tiles from that city. At peace, at twice the founder's
/// power, with a full treasury.
fn at_peace(lane: Option<VictoryTarget>) -> (Game, AdvancedAi, u32) {
    let mut g = Game::new_full(4, 40, 24, 581144, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
    }
    let leaning = g.found_city_for(0, (2, 8), None);
    g.found_city_for(0, (7, 8), None);
    g.found_city_for(0, (12, 8), None);
    for (rival, site) in [(1, (33, 8)), (2, (18, 8)), (3, (28, 8))] {
        g.found_city_for(rival, site, None);
        g.record_contact(0, rival);
    }
    g.players[1].religion = Some(FAITH.into());
    let city = g.cities.get_mut(&leaning).unwrap();
    city.atheist_pressure = 0.0;
    city.pressure.insert(FAITH.into(), 100.0);
    g.at_war.clear();
    g.current = 0;
    g.turn = 60;
    g.players[0].gold = 10000.0;
    g.players[0].gold_per_turn = 5.0;
    let missionary = g.spawn_test_unit("missionary", 1, (4, 8));
    g.units.get_mut(&missionary).unwrap().religion = Some(FAITH.into());
    std::sync::Arc::make_mut(&mut g.observed_military_power).extend([(0, 200.0), (1, 100.0)]);
    let mut ai = seat(lane);
    ai.enable_faith_war_before_the_flip_2();
    assert!(!g.civ_follows_religion(0, FAITH));
    (g, ai, missionary)
}

/// Off, the faith war is the Domination lane's. On, it opens on every lane
/// but Religion, on the family's own trigger and past the family's own gates.
#[cfg(any())]
fn the_faith_war_opens_on_every_lane_but_religion() {
    for lane in LANES {
        let stock = lane == Some(VictoryTarget::Domination);
        let (mut g, mut ai, _) = at_peace(lane);
        assert_eq!(ai.faith_war_lane(&g), stock, "{lane:?} off");
        assert_eq!(
            ai.faith_war_before_the_flip_opening(&mut g, 0),
            stock,
            "{lane:?} off"
        );
        assert_eq!(g.is_at_war(0, 1), stock, "{lane:?} off");

        let on = lane != Some(VictoryTarget::Religion);
        let (mut g, mut ai, _) = at_peace(lane);
        ai.enable_every_lane_fights_the_conversion();
        assert_eq!(ai.faith_war_lane(&g), on, "{lane:?} on");
        assert_eq!(
            ai.faith_war_before_the_flip_opening(&mut g, 0),
            on,
            "{lane:?} on"
        );
        assert_eq!(g.is_at_war(0, 1), on, "{lane:?} on");
        assert_eq!(
            ai.faith_war_before_the_flip_war.map(|war| war.rival),
            on.then_some(1),
            "{lane:?}: the war is the family's, so its exit ends it"
        );
    }
}

/// The gene moves no gate: a founder at twice our power holds the war on a
/// Culture seat exactly as it holds a Domination seat's, and a seat no city
/// of which leans to the faith opens nothing.
#[cfg(any())]
fn the_family_gates_still_hold_the_war_on_the_new_lanes() {
    let (mut g, mut ai, _) = at_peace(Some(VictoryTarget::Culture));
    ai.enable_every_lane_fights_the_conversion();
    std::sync::Arc::make_mut(&mut g.observed_military_power).extend([(0, 100.0), (1, 200.0)]);
    assert_eq!(
        ai.faith_war_gate(&g, 0, 1).map(|(gate, _)| gate),
        Some("power")
    );
    assert!(!ai.faith_war_before_the_flip_opening(&mut g, 0));
    assert!(!g.is_at_war(0, 1));

    let (mut g, mut ai, _) = at_peace(Some(VictoryTarget::Culture));
    ai.enable_every_lane_fights_the_conversion();
    for cid in g.player_city_ids(0) {
        g.cities.get_mut(&cid).unwrap().pressure.clear();
    }
    assert!(!ai.faith_war_before_the_flip_opening(&mut g, 0));
    assert!(!g.is_at_war(0, 1), "no city leans: no trigger");

    // Without the family's gene there is no war to open.
    let (mut g, mut ai, _) = at_peace(Some(VictoryTarget::Culture));
    ai.disable_faith_war_before_the_flip_2();
    ai.enable_every_lane_fights_the_conversion();
    assert!(!ai.faith_war_before_the_flip_opening(&mut g, 0));
    assert!(!g.is_at_war(0, 1));
}

/// Two majors at war on open grassland: our city at (10, 12), an enemy
/// Apostle three tiles east of it and a Cavalry of ours beside the city.
fn at_war(lane: Option<VictoryTarget>) -> (Game, AdvancedAi, u32, u32) {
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
    g.found_city_for(1, (26, 12), None);
    g.record_contact(0, 1);
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    g.current = 0;
    g.turn = 130;
    let apostle = g.spawn_test_unit("apostle", 1, (13, 12));
    g.units.get_mut(&apostle).unwrap().religion = Some("catholicism".to_string());
    let hunter = g.spawn_test_unit("cavalry", 0, (10, 13));
    (g, seat(lane), apostle, hunter)
}

/// Off, only a Domination seat under `air-surge-2` hunts. On, a seat on any
/// lane walks the soldier onto the spreader and condemns it.
#[cfg(any())]
fn the_heretic_hunt_runs_on_every_lane() {
    for lane in LANES {
        let (mut g, mut ai, apostle, hunter) = at_war(lane);
        assert!(!ai.heretic_hunt_runs(&g), "{lane:?} off");
        assert!(ai.plan_heretic_hunt(&mut g, 0, &BTreeSet::new()).is_empty());
        assert!(g.units.contains_key(&apostle), "{lane:?} off");

        let (mut g, mut ai, apostle, hunter_on) = at_war(lane);
        assert_eq!(hunter, hunter_on);
        ai.enable_every_lane_fights_the_conversion();
        assert!(ai.heretic_hunt_runs(&g), "{lane:?} on");
        let hunters = ai.plan_heretic_hunt(&mut g, 0, &BTreeSet::new());
        assert_eq!(hunters, BTreeSet::from([hunter]), "{lane:?} on");
        assert!(!g.units.contains_key(&apostle), "{lane:?}: condemned");
        assert_eq!(g.units[&hunter].pos, (13, 12));
    }
}

/// The hunt's own bounds hold on the new lanes: nothing at peace, nothing
/// with Religious Victory off, and nothing far from home.
#[cfg(any())]
fn the_hunt_keeps_its_bounds_on_the_new_lanes() {
    for case in ["peace", "no religious victory", "far"] {
        let (mut g, mut ai, apostle, _) = at_war(Some(VictoryTarget::Science));
        ai.enable_every_lane_fights_the_conversion();
        match case {
            "peace" => g.at_war.clear(),
            "no religious victory" => g.victory_conditions.religious = false,
            _ => g.units.get_mut(&apostle).unwrap().pos = (20, 12),
        }
        assert!(
            ai.plan_heretic_hunt(&mut g, 0, &BTreeSet::new()).is_empty(),
            "{case}"
        );
        assert!(g.units.contains_key(&apostle), "{case}");
    }
}

/// The religious interception reads the same lanes as the faith war.
#[cfg(any())]
fn the_interception_answers_every_lane_but_religion() {
    for lane in LANES {
        let (g, mut ai, _) = at_peace(lane);
        let stock = lane == Some(VictoryTarget::Domination);
        assert_eq!(ai.interception_lane(&g), stock, "{lane:?} off");
        ai.enable_every_lane_fights_the_conversion();
        assert_eq!(
            ai.interception_lane(&g),
            lane != Some(VictoryTarget::Religion),
            "{lane:?} on"
        );
    }
}

#[cfg(any())]
fn every_lane_fights_the_conversion_is_a_native_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("every-lane-fights-the-conversion", |ai| {
        ai.every_lane_fights_the_conversion
    });
}
