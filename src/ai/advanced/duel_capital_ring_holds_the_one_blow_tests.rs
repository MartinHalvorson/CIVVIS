//! `duel-capital-ring-holds-the-one-blow`: in a duel at war, the heal
//! rotation leaves a healthy soldier beside our original capital on its post.

use super::battle_planner::{DangerField, ROTATE_HP};
use super::defenders_hold_the_walls::WALL_THREAT_REACH;
use super::*;
use crate::game::VictoryConditions;
use crate::setup::{GameSpeed, MapScript};
use std::sync::Arc;

fn at(col: i32, row: i32) -> Pos {
    crate::hex::offset_to_axial(col, row)
}

/// A native Domination and Score duel at war, turn 100, on flat grassland:
/// our capital at (6, 8), a second city of ours at (6, 16), the rival's
/// capital at (30, 8). A full-health Warrior of ours stands beside each of
/// our cities, and a rival Cuirassier stands beside each Warrior, within two
/// of that city. Returns the game, the capital's Warrior and the second
/// city's Warrior.
fn duel_ring() -> (Game, u32, u32) {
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
    g.turn = 100;
    g.current = 0;
    g.map_script = MapScript::Pangaea;
    g.game_speed = GameSpeed::Online;
    g.difficulty = "deity".into();
    g.victory_conditions = VictoryConditions::parse("domination,score").unwrap();
    g.host_observed = Arc::new(g.map.tiles.keys().copied().collect());
    g.at_war.insert((0, 1));
    let ring = g.spawn_test_unit("warrior", 0, at(7, 8));
    g.spawn_test_unit("cuirassier", 1, at(8, 8));
    let other = g.spawn_test_unit("warrior", 0, at(7, 16));
    g.spawn_test_unit("cuirassier", 1, at(8, 16));
    (g, ring, other)
}

/// The live genome's wall genes (`defenders-hold-the-walls`,
/// `walls-release-the-one-blow`) with this frame's one-blow list read off
/// the board; `gene` adds `duel-capital-ring-holds-the-one-blow`.
fn planner(g: &Game, gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_defenders_hold_the_walls();
    ai.enable_walls_release_the_one_blow();
    if gene {
        ai.enable_duel_capital_ring_holds_the_one_blow();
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

/// Remove the rival's unit standing at `pos`.
fn clear(g: &mut Game, pos: Pos) {
    let unit = g
        .unit_ids_at(pos)
        .first()
        .copied()
        .expect("a rival unit there");
    g.remove_unit(unit);
}

#[cfg(any())]
fn duel_capital_ring_holds_the_one_blow_is_opt_in() {
    super::test_support::opt_in_off_in_both_controllers(
        "duel-capital-ring-holds-the-one-blow",
        |ai| ai.duel_capital_ring_holds_the_one_blow,
    );
}

#[cfg(any())]
fn the_fixture_is_a_native_duel_whose_ring_reads_lethal() {
    let (g, ring, other) = duel_ring();
    assert!(DangerField::native_duel_city_trade(&g, 0));
    let ai = planner(&g, false);
    assert!(ai.walls_one_blow.contains(&ring));
    assert!(ai.walls_one_blow.contains(&other));
    let mut field = DangerField::new(&g, 0);
    assert!(field.rotation_danger(g.units[&ring].pos, ring) >= 100.0);
}

#[cfg(any())]
fn the_released_ring_warrior_holds_only_with_the_gene() {
    for (gene, stays) in [(false, false), (true, true)] {
        let (mut g, ring, _) = duel_ring();
        let before = g.units[&ring].pos;
        let mut ai = planner(&g, gene);
        let after = rotate(&mut g, &mut ai, ring);
        assert_eq!(
            after == before,
            stays,
            "gene {gene}: {before:?} -> {after:?}"
        );
    }
}

/// `civvis-t12-20261206T100951Z` t168: no enemy soldier within two of the
/// capital, so `defenders-hold-the-walls` reads no threat, yet the field
/// reads the ring lethal and the rotation walks a healthy soldier out.
#[cfg(any())]
fn an_unthreatened_capitals_lethal_ring_holds_only_with_the_gene() {
    for (gene, stays) in [(false, false), (true, true)] {
        let (mut g, ring, _) = duel_ring();
        clear(&mut g, at(8, 8));
        let raider = at(9, 8);
        g.spawn_test_unit("cuirassier", 1, raider);
        let capital = g.city_at(at(6, 8)).expect("our capital");
        assert!(g.wdist(raider, g.cities[&capital].pos) > WALL_THREAT_REACH);
        let before = g.units[&ring].pos;
        let mut ai = planner(&g, gene);
        assert!(!ai.holds_the_walls(&g, 0, ring), "no threat within two");
        let mut field = DangerField::new(&g, 0);
        assert!(field.rotation_danger(before, ring) >= f64::from(g.units[&ring].hp));
        let after = rotate(&mut g, &mut ai, ring);
        assert_eq!(
            after == before,
            stays,
            "gene {gene}: {before:?} -> {after:?}"
        );
    }
}

#[cfg(any())]
fn only_the_original_capitals_ring_holds() {
    let (mut g, _, other) = duel_ring();
    let before = g.units[&other].pos;
    let mut ai = planner(&g, true);
    assert_ne!(
        rotate(&mut g, &mut ai, other),
        before,
        "beside another city it still rotates"
    );
}

#[cfg(any())]
fn the_hold_is_the_duels_alone_at_war_and_for_the_healthy() {
    let (mut g, ring, _) = duel_ring();
    let ai = planner(&g, true);
    assert!(ai.duel_ring_holds(&g, 0, ring, 100.0));
    assert!(
        !planner(&g, false).duel_ring_holds(&g, 0, ring, 100.0),
        "off"
    );

    g.victory_conditions = VictoryConditions::parse("domination,score,science").unwrap();
    assert!(!DangerField::native_duel_city_trade(&g, 0));
    assert!(!ai.duel_ring_holds(&g, 0, ring, 100.0), "not a native duel");

    let (mut g, ring, _) = duel_ring();
    g.at_war.remove(&(0, 1));
    assert!(!ai.duel_ring_holds(&g, 0, ring, 100.0), "at peace");

    let (mut g, ring, _) = duel_ring();
    g.units.get_mut(&ring).unwrap().hp = ROTATE_HP - 1;
    assert!(!ai.duel_ring_holds(&g, 0, ring, 100.0), "wounded");

    let (mut g, _, _) = duel_ring();
    let far = g.spawn_test_unit("warrior", 0, at(6, 11));
    assert!(!ai.duel_ring_holds(&g, 0, far, 100.0), "three out");
}
