//! `city-rings-hold-the-one-blow`: at war with a major, the heal rotation
//! leaves a healthy soldier within two of any city of ours on its post.

use super::battle_planner::{DangerField, ROTATE_HP};
use super::defenders_hold_the_walls::WALL_THREAT_REACH;
use super::*;
use crate::game::VictoryConditions;
use crate::setup::{GameSpeed, MapScript};
use std::sync::Arc;

fn at(col: i32, row: i32) -> Pos {
    crate::hex::offset_to_axial(col, row)
}

/// A game at war that is not a native duel (Science and Culture Victory are
/// open, as in the north-star games), turn 110, on flat grassland: our
/// capital at (6, 8), a second city of ours at (6, 16), the rival's capital
/// at (30, 8). A full-health Warrior of ours stands beside each of our
/// cities, and a rival Cuirassier stands beside each Warrior. Returns the
/// game, the capital's Warrior and the second city's Warrior.
fn front() -> (Game, u32, u32) {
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
    g.found_city_for(0, at(6, 8), None);
    g.found_city_for(1, at(30, 8), None);
    g.found_city_for(0, at(6, 16), None);
    for pid in 0..2 {
        g.players[pid].met.insert(1 - pid);
        g.players[pid].explored.extend(g.map.tiles.keys().copied());
    }
    g.turn = 110;
    g.current = 0;
    g.map_script = MapScript::Pangaea;
    g.game_speed = GameSpeed::Online;
    g.difficulty = "deity".into();
    g.victory_conditions = VictoryConditions::parse("science,culture,domination,score").unwrap();
    g.host_observed = Arc::new(g.map.tiles.keys().copied().collect());
    g.at_war.insert((0, 1));
    let ring = g.spawn_test_unit("warrior", 0, at(7, 8));
    g.spawn_test_unit("cuirassier", 1, at(8, 8));
    let other = g.spawn_test_unit("warrior", 0, at(7, 16));
    g.spawn_test_unit("cuirassier", 1, at(8, 16));
    (g, ring, other)
}

/// The probe genome's wall genes (`defenders-hold-the-walls`,
/// `walls-release-the-one-blow`, `duel-capital-ring-holds-the-one-blow`)
/// with this frame's one-blow list read off the board; `gene` adds
/// `city-rings-hold-the-one-blow`.
fn planner(g: &Game, gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_defenders_hold_the_walls();
    ai.enable_walls_release_the_one_blow();
    ai.enable_duel_capital_ring_holds_the_one_blow();
    if gene {
        ai.enable_city_rings_hold_the_one_blow();
    }
    let mut field = DangerField::new(g, 0);
    ai.walls_one_blow = ai.walls_one_blow_units(g, 0, &mut field);
    ai
}

/// Run the heal rotation once; where `uid` stands afterwards.
fn rotate(g: &mut Game, ai: &mut AdvancedAi, uid: u32) -> Pos {
    let mut field = DangerField::new(g, 0);
    ai.rotate_wounded(g, 0, &mut field, &BTreeSet::new(), &BTreeSet::new());
    g.units[&uid].pos
}

#[cfg(any())]
fn city_rings_hold_the_one_blow_is_opt_in() {
    super::test_support::opt_in_off_in_both_controllers("city-rings-hold-the-one-blow", |ai| {
        ai.city_rings_hold_the_one_blow
    });
}

#[cfg(any())]
fn the_fixture_is_not_a_duel_and_both_rings_read_lethal() {
    let (g, ring, other) = front();
    assert!(!DangerField::native_duel_city_trade(&g, 0));
    let ai = planner(&g, false);
    assert!(ai.walls_one_blow.contains(&ring));
    assert!(ai.walls_one_blow.contains(&other));
    let mut field = DangerField::new(&g, 0);
    for uid in [ring, other] {
        assert!(field.rotation_danger(g.units[&uid].pos, uid) >= 100.0);
    }
}

/// Seed 2026121290262 t110: the duel rule reads no duel, the wall rule
/// releases the one-blow defender, and the rotation walks it out; with the
/// gene both rings hold, the capital's and the second city's.
#[cfg(any())]
fn every_city_ring_holds_only_with_the_gene() {
    for (gene, stays) in [(false, false), (true, true)] {
        for which in 0..2 {
            let (mut g, ring, other) = front();
            let uid = [ring, other][which];
            let before = g.units[&uid].pos;
            let mut ai = planner(&g, gene);
            let after = rotate(&mut g, &mut ai, uid);
            assert_eq!(
                after == before,
                stays,
                "gene {gene}, city {which}: {before:?} -> {after:?}"
            );
        }
    }
}

/// No enemy soldier within two of the city: `defenders-hold-the-walls`
/// reads no threat, yet the field reads the ring lethal.
#[cfg(any())]
fn an_unthreatened_citys_lethal_ring_holds_only_with_the_gene() {
    for (gene, stays) in [(false, false), (true, true)] {
        let (mut g, _, other) = front();
        let near = g.unit_ids_at(at(8, 16))[0];
        g.remove_unit(near);
        let raider = at(9, 16);
        g.spawn_test_unit("cuirassier", 1, raider);
        let city = g.city_at(at(6, 16)).expect("our second city");
        assert!(g.wdist(raider, g.cities[&city].pos) > WALL_THREAT_REACH);
        let before = g.units[&other].pos;
        let mut ai = planner(&g, gene);
        assert!(!ai.holds_the_walls(&g, 0, other), "no threat within two");
        let mut field = DangerField::new(&g, 0);
        assert!(field.rotation_danger(before, other) >= f64::from(g.units[&other].hp));
        let after = rotate(&mut g, &mut ai, other);
        assert_eq!(
            after == before,
            stays,
            "gene {gene}: {before:?} -> {after:?}"
        );
    }
}

#[cfg(any())]
fn the_hold_is_at_war_for_the_healthy_on_a_ring() {
    let (g, _, other) = front();
    let ai = planner(&g, true);
    assert!(ai.city_ring_holds(&g, 0, other, 100.0));
    assert!(
        !planner(&g, false).city_ring_holds(&g, 0, other, 100.0),
        "off"
    );

    let (mut g, _, other) = front();
    g.at_war.remove(&(0, 1));
    assert!(!ai.city_ring_holds(&g, 0, other, 100.0), "at peace");

    let (mut g, _, other) = front();
    g.units.get_mut(&other).unwrap().hp = ROTATE_HP - 1;
    assert!(!ai.city_ring_holds(&g, 0, other, 100.0), "wounded");

    let (mut g, _, _) = front();
    let far = g.spawn_test_unit("warrior", 0, at(6, 12));
    assert!(!ai.city_ring_holds(&g, 0, far, 100.0), "out of every ring");

    let (g, _, other) = front();
    assert!(
        !ai.city_ring_holds(&g, 1, other, 100.0),
        "not the reader's unit"
    );
}

/// The wounded still rotate with the gene on.
#[cfg(any())]
fn a_wounded_ring_soldier_still_rotates() {
    let (mut g, _, other) = front();
    g.units.get_mut(&other).unwrap().hp = ROTATE_HP - 1;
    let before = g.units[&other].pos;
    let mut ai = planner(&g, true);
    assert_ne!(rotate(&mut g, &mut ai, other), before);
}
