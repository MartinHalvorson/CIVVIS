//! `duel-capital-ring-holds-the-one-blow`: in a duel at war, a healthy
//! soldier beside our threatened original capital holds the walls though one
//! blow removes it there.

use super::battle_planner::{DangerField, ROTATE_HP};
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

/// `defenders-hold-the-walls` and `walls-release-the-one-blow` on, as in the
/// live genome, with this frame's one-blow list read off the board; `gene`
/// adds `duel-capital-ring-holds-the-one-blow`.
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

#[test]
fn duel_capital_ring_holds_the_one_blow_is_opt_in() {
    super::test_support::opt_in_off_in_both_controllers(
        "duel-capital-ring-holds-the-one-blow",
        |ai| ai.duel_capital_ring_holds_the_one_blow,
    );
}

#[test]
fn the_fixture_is_a_native_duel_with_a_one_blow_ring() {
    let (g, ring, other) = duel_ring();
    assert!(DangerField::native_duel_city_trade(&g, 0));
    let ai = planner(&g, false);
    assert!(
        ai.walls_one_blow.contains(&ring),
        "one blow removes the capital's Warrior"
    );
    assert!(ai.walls_one_blow.contains(&other), "and the second city's");
    assert!(
        !ai.holds_the_walls(&g, 0, ring),
        "the release frees it without the gene"
    );
}

#[test]
fn the_capitals_ring_holds_only_with_the_gene() {
    let (g, ring, other) = duel_ring();
    let ai = planner(&g, true);
    assert!(
        ai.holds_the_walls(&g, 0, ring),
        "beside the original capital it holds"
    );
    assert!(
        !ai.holds_the_walls(&g, 0, other),
        "beside another city of ours the release still frees it"
    );
}

#[test]
fn the_hold_is_the_duels_alone_at_war() {
    let (mut g, ring, _) = duel_ring();
    g.victory_conditions = VictoryConditions::parse("domination,score,science").unwrap();
    assert!(!DangerField::native_duel_city_trade(&g, 0));
    assert!(
        !planner(&g, true).holds_the_walls(&g, 0, ring),
        "not a native duel"
    );

    let (mut g, ring, _) = duel_ring();
    let ai = planner(&g, true);
    g.at_war.remove(&(0, 1));
    assert!(!ai.duel_ring_holds_the_one_blow(&g, 0, ring), "at peace");
}

#[test]
fn a_wounded_soldier_and_an_unthreatened_capital_do_not_hold() {
    let (mut g, ring, _) = duel_ring();
    g.units.get_mut(&ring).unwrap().hp = ROTATE_HP - 1;
    assert!(!planner(&g, true).holds_the_walls(&g, 0, ring), "wounded");

    let (mut g, ring, _) = duel_ring();
    let cuirassier = g
        .unit_ids_at(at(8, 8))
        .first()
        .copied()
        .expect("the capital's Cuirassier");
    g.remove_unit(cuirassier);
    let ai = planner(&g, true);
    assert!(
        !ai.duel_ring_holds_the_one_blow(&g, 0, ring),
        "no hostile within two"
    );
}

#[test]
fn the_rotation_leaves_the_capitals_warrior_on_its_post_only_with_the_gene() {
    for (gene, stays) in [(false, false), (true, true)] {
        let (mut g, ring, _) = duel_ring();
        let before = g.units[&ring].pos;
        let mut ai = planner(&g, gene);
        let mut field = DangerField::new(&g, 0);
        ai.rotate_wounded(&mut g, 0, &mut field, &BTreeSet::new(), &BTreeSet::new());
        assert_eq!(
            g.units[&ring].pos == before,
            stays,
            "gene {gene}: the Warrior at {before:?} now stands at {:?}",
            g.units[&ring].pos
        );
    }
}
