//! `duel-capital-calls-the-garrisons`: in a duel at war, the Anvil's
//! one-blow rewrite at our original capital calls its members home from our
//! quiet cities.

use super::anvil_spares_the_one_blow::{spare_the_one_blow, spare_the_one_blow_calling};
use super::battle_planner::DangerField;
use super::duel_capital_calls_the_garrisons::CONTESTED_RADIUS;
use super::spared_soldiers_come_to_the_capital::CAPITAL_STAND_OFF;
use super::*;
use crate::game::VictoryConditions;
use crate::setup::{GameSpeed, MapScript};
use std::sync::Arc;

fn at(col: i32, row: i32) -> Pos {
    crate::hex::offset_to_axial(col, row)
}

/// A native Domination and Score duel at war, turn 100, on flat grassland:
/// our capital at (6, 8), a second city of ours eight tiles south at
/// (6, 16), the rival's capital at (30, 8). The rival's Musketman stands
/// two tiles east of our capital; no unit of ours is on the board. Returns
/// the game, our capital and our second city.
fn duel_at_war() -> (Game, u32, u32) {
    let mut g = Game::new_full(2, 36, 22, 424_243, 1_000, 0, false);
    for unit in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(unit);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    let capital = g.found_city_for(0, at(6, 8), None);
    g.found_city_for(1, at(30, 8), None);
    let second = g.found_city_for(0, at(6, 16), None);
    for pid in 0..2 {
        g.players[pid].met.insert(1 - pid);
        g.players[pid].explored.extend(g.map.tiles.keys().copied());
    }
    g.turn = 100;
    g.current = 0;
    g.map_script = MapScript::Pangaea;
    g.game_speed = GameSpeed::Online;
    g.difficulty = "deity".into();
    g.victory_conditions = VictoryConditions::parse("domination,score").unwrap();
    g.host_observed = Arc::new(g.map.tiles.keys().copied().collect());
    g.at_war.insert((0, 1));
    g.spawn_test_unit("musketman", 1, at(8, 8));
    (g, capital, second)
}

fn calling() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_duel_capital_calls_the_garrisons();
    ai
}

#[cfg(any())]
fn duel_capital_calls_the_garrisons_is_opt_in() {
    super::test_support::opt_in_off_in_both_controllers("duel-capital-calls-the-garrisons", |ai| {
        ai.duel_capital_calls_the_garrisons
    });
}

#[cfg(any())]
fn the_fixture_is_a_native_duel_at_war() {
    let (g, capital, second) = duel_at_war();
    assert!(DangerField::native_duel_city_trade(&g, 0));
    assert!(g.is_at_war(0, 1));
    let city = &g.cities[&capital];
    assert!(city.is_capital && city.original_owner == 0 && city.owner == 0);
    assert!(!g.cities[&second].is_capital);
    assert_eq!(g.cities[&second].owner, 0);
}

/// The call reads only our original capital, in a native duel, at war,
/// with the gene on.
#[cfg(any())]
fn the_call_is_the_duel_capitals_alone_at_war() {
    let (mut g, capital, second) = duel_at_war();
    assert_eq!(
        AdvancedAi::new().duel_garrisons_called(&g, 0, capital),
        None,
        "off, the rewrite is as it was"
    );
    let ai = calling();
    assert_eq!(
        ai.duel_garrisons_called(&g, 0, capital),
        Some(BTreeSet::new()),
        "no other city of ours has an enemy near it"
    );
    assert_eq!(
        ai.duel_garrisons_called(&g, 0, second),
        None,
        "another city of ours"
    );
    let rivals = g.player_city_ids(1)[0];
    assert_eq!(
        ai.duel_garrisons_called(&g, 1, rivals),
        None,
        "not the mirrored seat's"
    );

    let mut peace = g.clone();
    peace.at_war.clear();
    assert_eq!(
        ai.duel_garrisons_called(&peace, 0, capital),
        None,
        "at peace"
    );

    let mut science = g.clone();
    science.victory_conditions.science = true;
    assert_eq!(
        ai.duel_garrisons_called(&science, 0, capital),
        None,
        "not a native Domination and Score duel"
    );

    g.cities.get_mut(&capital).unwrap().original_owner = 1;
    assert_eq!(
        ai.duel_garrisons_called(&g, 0, capital),
        None,
        "a capital we took is not our original one"
    );
}

/// A city with an enemy soldier we see within the contested radius keeps its
/// garrison.
#[cfg(any())]
fn a_city_in_its_own_fight_keeps_its_garrison() {
    let (mut g, capital, second) = duel_at_war();
    let near = at(7, 16);
    assert!(g.wdist(near, g.cities[&second].pos) <= CONTESTED_RADIUS);
    g.spawn_test_unit("swordsman", 1, near);
    let kept = calling()
        .duel_garrisons_called(&g, 0, capital)
        .expect("the call holds");
    assert_eq!(kept, BTreeSet::from([g.cities[&second].pos]));
}

/// Live civvis-t11-20261206T145517Z t196-201: a member of Angkor Thom's
/// Defend force, posted to the ring where one blow at the top of the roll
/// removes it, stood in a quiet city of ours eight tiles out and was handed
/// its own tile there, turn after turn. Off, and under
/// `spared-soldiers-come-to-the-capital` alone, it keeps the city tile; with
/// the call it is ordered within two of the capital; a contested city keeps
/// it.
#[cfg(any())]
fn a_garrison_in_a_quiet_city_comes_in_to_the_duel_capital() {
    let (mut g, capital, second) = duel_at_war();
    let city = g.cities[&capital].pos;
    let home = g.cities[&second].pos;
    let front = at(7, 8);
    assert_eq!(g.wdist(front, city), 1);
    let archer = g.spawn_test_unit("archer", 0, city);
    let warrior = g.spawn_test_unit("warrior", 0, home);
    g.units.get_mut(&warrior).unwrap().hp = 30;
    let mut field = DangerField::new(&g, 0);
    assert!(
        field.upper_danger(front, warrior) >= 30.0,
        "the front removes the wounded Warrior"
    );
    assert!(
        field.upper_danger(home, warrior) < 30.0,
        "its own city is out of reach"
    );
    assert!(g.wdist(home, city) > CAPITAL_STAND_OFF + 1);
    let posts = BTreeMap::from([(archer, city), (warrior, front)]);
    let members = [archer, warrior];

    // Off: the soldier keeps its own city's tile.
    let mut orders = posts.clone();
    let spared = spare_the_one_blow(&g, 0, city, &members, &mut orders, &mut field, None);
    assert_eq!(spared.moved, vec![(warrior, front, home)]);
    assert_eq!(orders[&warrior], home);

    // `spared-soldiers-come-to-the-capital` alone exempts a city of ours.
    let mut orders = posts.clone();
    let spared = spare_the_one_blow(
        &g,
        0,
        city,
        &members,
        &mut orders,
        &mut field,
        Some(CAPITAL_STAND_OFF),
    );
    assert!(spared.called_in.is_empty());
    assert_eq!(orders[&warrior], home);

    // The call: ordered within two of the capital, and recorded.
    let quiet = BTreeSet::new();
    let mut orders = posts.clone();
    let spared = spare_the_one_blow_calling(
        &g,
        0,
        city,
        &members,
        &mut orders,
        &mut field,
        Some(CAPITAL_STAND_OFF),
        Some(&quiet),
    );
    let to = orders[&warrior];
    assert!(
        g.wdist(to, city) <= CAPITAL_STAND_OFF,
        "ordered to {to:?}, {} from the capital",
        g.wdist(to, city)
    );
    assert_eq!(spared.called_in, vec![(warrior, home, to)]);
    assert_eq!(orders[&archer], city, "the City Center keeps its post");

    // A contested city keeps its garrison.
    let contested = BTreeSet::from([home]);
    let mut orders = posts.clone();
    let spared = spare_the_one_blow_calling(
        &g,
        0,
        city,
        &members,
        &mut orders,
        &mut field,
        Some(CAPITAL_STAND_OFF),
        Some(&contested),
    );
    assert!(spared.called_in.is_empty());
    assert_eq!(orders[&warrior], home);
}

/// Through the Anvil's own step: with both genes on the posted member is
/// called in; with the call off it keeps its city.
#[cfg(any())]
fn the_anvil_step_calls_the_member_home_only_with_the_gene() {
    let (mut g, capital, second) = duel_at_war();
    let city = g.cities[&capital].pos;
    let home = g.cities[&second].pos;
    let front = at(7, 8);
    let archer = g.spawn_test_unit("archer", 0, city);
    let warrior = g.spawn_test_unit("warrior", 0, home);
    g.units.get_mut(&warrior).unwrap().hp = 30;
    let members = [archer, warrior];

    let mut off = AdvancedAi::new();
    off.enable_anvil_spares_the_one_blow();
    off.anvil_orders = BTreeMap::from([(archer, city), (warrior, front)]);
    off.anvil_spares_the_one_blow_step(&g, 0, capital, &members);
    assert_eq!(off.anvil_orders[&warrior], home);

    let mut on = calling();
    on.enable_anvil_spares_the_one_blow();
    on.anvil_orders = BTreeMap::from([(archer, city), (warrior, front)]);
    on.anvil_spares_the_one_blow_step(&g, 0, capital, &members);
    assert!(g.wdist(on.anvil_orders[&warrior], city) <= CAPITAL_STAND_OFF);
}
