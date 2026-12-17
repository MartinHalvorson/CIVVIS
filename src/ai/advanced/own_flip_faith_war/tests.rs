use super::*;
use crate::ai::advanced::faith_war_before_the_flip::{FaithWar, SmallWorldRace};
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use std::sync::Arc;

const FAITH: &str = "Orthodoxy";

/// Four majors. Seat 1 founded Orthodoxy and holds only its own majority
/// (its race reads 25%). Of our three cities one follows the faith and one
/// is being converted to it, so our flip is next while our majority still
/// holds out; one of its Missionaries stands two tiles from the first. We
/// are at peace, solvent, and at `ours` power against the founder's
/// `theirs`. Version 2, the armed edge and `faith-war-on-a-small-world` are
/// on.
fn own_flip(ours: f64, theirs: f64) -> (Game, AdvancedAi, StrategicPlan, u32) {
    fixture(ours, theirs, false, 3)
}

/// [`own_flip`] with `cities` of ours (2 or 3; with two, only the first
/// leans to the faith) and the world's barbarians when `barbarians`.
fn fixture(
    ours: f64,
    theirs: f64,
    barbarians: bool,
    cities: usize,
) -> (Game, AdvancedAi, StrategicPlan, u32) {
    let mut g = Game::new_full(4, 40, 24, 581144, 250, 0, barbarians);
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
    let second = g.found_city_for(0, (7, 8), None);
    if cities >= 3 {
        g.found_city_for(0, (12, 8), None);
    }
    for (rival, site) in [(1, (33, 8)), (2, (18, 8)), (3, (28, 8))] {
        g.found_city_for(rival, site, None);
        g.record_contact(0, rival);
    }
    g.players[1].religion = Some(FAITH.into());
    Arc::make_mut(&mut g.observed_majority_religion).insert(1, FAITH.into());
    let city = g.cities.get_mut(&leaning).unwrap();
    city.atheist_pressure = 0.0;
    city.pressure.insert(FAITH.into(), 100.0);
    // Converting, not converted: the faith leads the city's religions but
    // the city still follows none.
    if cities >= 3 {
        let city = g.cities.get_mut(&second).unwrap();
        city.atheist_pressure = 1_000.0;
        city.pressure.insert(FAITH.into(), 100.0);
    }
    g.at_war.clear();
    g.current = 0;
    g.turn = 60;
    g.players[0].gold = 10000.0;
    g.players[0].gold_per_turn = 5.0;
    let missionary = g.spawn_test_unit("missionary", 1, (4, 8));
    g.units.get_mut(&missionary).unwrap().religion = Some(FAITH.into());
    Arc::make_mut(&mut g.observed_military_power).extend([(0, ours), (1, theirs)]);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_faith_war_before_the_flip_2();
    ai.enable_faith_war_needs_the_edge();
    ai.enable_faith_war_on_a_small_world();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: g.turn,
        rush: false,
    };
    assert!(!g.civ_follows_religion(0, FAITH), "our majority holds out");
    assert!(!g.civ_follows_religion(2, FAITH) && !g.civ_follows_religion(3, FAITH));
    (g, ai, plan, leaning)
}

const READING: SmallWorldRace = SmallWorldRace {
    majors: 4,
    race: 25,
    others: 0,
};

/// The declaration desk's counter-war floor does not hold the founder on
/// the gene's reading.
#[test]
fn the_counter_floor_does_not_hold_the_founder() {
    let (g, mut ai, _, _) = own_flip(50.0, 200.0);
    ai.enable_counter_war_needs_parity();
    assert!(
        ai.counter_war_hopeless(&g, 0, 1),
        "fixture: under the floor"
    );
    assert!(ai.counter_floor_holds(&g, 0, 1, true), "off: held");
    assert!(!ai.counter_floor_holds(&g, 0, 1, true), "on: not held");
}

/// The faith war on record at turn 90, opened at 70, at 100 against 300
/// (the outmatched peace is due): no spreader at our cities since 70, no
/// city of ours converting, and our first city following the faith unless
/// `following` is false (civvis-20261112T160812Z at t74).
fn kept_war(on: bool, following: bool) -> (Game, AdvancedAi, StrategicPlan) {
    let (mut g, mut ai, mut plan, leaning) = own_flip(100.0, 300.0);
    if on {}
    let second = g
        .player_city_ids(0)
        .into_iter()
        .find(|cid| g.cities[cid].pos == (7, 8))
        .unwrap();
    g.cities.get_mut(&second).unwrap().pressure.clear();
    if !following {
        let city = g.cities.get_mut(&leaning).unwrap();
        city.pressure.clear();
        city.atheist_pressure = 50.0;
    }
    let missionary = g
        .units
        .values()
        .find(|unit| unit.kind == "missionary")
        .map(|unit| unit.id)
        .unwrap();
    g.units.get_mut(&missionary).unwrap().pos = (24, 8);
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    g.turn = 90;
    ai.faith_war_before_the_flip_war = Some(FaithWar {
        rival: 1,
        opened: 70,
        spreader_seen: 70,
    });
    plan.strategy = GrandStrategy::Conquest;
    (g, ai, plan)
}

/// The founder's own peace offer is refused while a city of ours follows
/// its faith under the gene, and taken off.
#[test]
fn the_founders_peace_is_refused_while_a_city_follows_its_faith() {
    let refused = |on: bool| {
        let (mut g, mut ai, plan) = kept_war(on, true);
        g.current = 1;
        g.apply(
            1,
            &Action::ProposeDeal {
                player: 0,
                give_gold: 0.0,
                request_gold: 0.0,
                open_borders: false,
                friendship: false,
                peace: true,
                alliance: None,
            },
        )
        .unwrap();
        g.current = 0;
        ai.advanced_diplomacy(&mut g, 0, &plan);
        g.is_at_war(0, 1)
    };
    assert!(refused(true), "on: refused");
    assert!(!refused(false), "off: taken");
}
