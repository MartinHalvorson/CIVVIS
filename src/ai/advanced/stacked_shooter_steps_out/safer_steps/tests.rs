use super::*;
use crate::ai::advanced::battle_planner::DangerField;

const HOME: Pos = (12, 10);
const HILL: Pos = (13, 10);
const BATTERY: Pos = (15, 10);

/// The high ground faces the cannons. The other side of town is out of range.
fn valley() -> (Game, u32, u32) {
    let seed = crate::rng::fixture_seed("CITYEXIT", 96);
    let mut g = Game::new_full(3, 40, 24, seed, 250, 0, false);
    g.units.clear();
    g.map.clear_rivers();
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    g.map.tiles.get_mut(&HILL).unwrap().hills = true;
    let city = g.place_city(0, HOME, None);
    g.place_city(1, (24, 6), None);
    g.place_city(2, (22, 14), None);
    for pos in g.nbrs(HOME) {
        g.map.tiles.get_mut(&pos).unwrap().owner_city = Some(city);
    }
    g.turn = 96;
    g.current = 0;
    g.host_observed = Arc::new(g.wdisk(HOME, 7).into_iter().collect());
    g.players[0].met.insert(2);
    g.at_war.insert((0, 2));
    let guard = g.spawn_test_unit("archer", 0, HOME);
    let soldier = g.spawn_test_unit("spearman", 0, HOME);
    let gun = g.spawn_test_unit("field_cannon", 2, BATTERY);
    for id in [soldier, guard, gun] {
        let moves = g.unit_max_moves(id);
        let u = g.units.get_mut(&id).unwrap();
        u.moves_left = moves;
        u.attacks_left = 1;
        u.acted = false;
        u.moved = false;
    }
    g.units.get_mut(&soldier).unwrap().hp = 60;
    (g, soldier, guard)
}

fn options(g: &Game, uid: u32) -> Vec<(i64, Pos, bool)> {
    let enemies = AdvancedAi::step_out_enemies(g, 0, HOME, 6);
    AdvancedAi::step_out_tiles(g, 0, uid, HOME, &enemies)
}

#[cfg(any())]
fn a_stacked_spearman_takes_the_exit_outside_cannon_fire() {
    let (mut g, soldier, guard) = valley();
    let mut field = DangerField::with_reach(&g, 0, true);
    let hp = f64::from(g.units[&soldier].hp);
    assert!(field.danger(HILL, soldier) >= hp);
    let tiles = options(&g, soldier);
    assert_eq!(tiles.len(), 6);
    let exit = tiles[0].1;
    assert!(field.upper_danger(exit, soldier) < hp, "exit {exit:?}");
    assert_eq!(tiles[1].1, HILL, "the old fallback remains available");
    let mut ai = AdvancedAi::new();
    ai.enable_stacked_shooter_steps_out();
    assert_eq!(ai.step_stacked_soldiers_out(&mut g, 0), 1);
    assert_eq!(g.units[&soldier].pos, exit);
    assert_eq!(g.units[&guard].pos, HOME);
}

const BACK: Pos = (11, 10);

#[cfg(any())]
fn the_same_exit_is_used_when_a_stack_is_split_after_combat() {
    let (mut g, soldier, guard) = valley();
    let exit = options(&g, soldier)[0].1;
    assert_ne!(exit, HILL);
    let mut ai = AdvancedAi::new();
    ai.enable_stacked_soldiers_step_apart();
    assert_eq!(ai.step_stacked_soldiers_apart(&mut g, 0), 1);
    assert_eq!(g.units[&soldier].pos, exit);
    assert_eq!(g.units[&guard].pos, HOME);
}

#[cfg(any())]
fn keep_the_old_choice_without_a_usable_safer_tile() {
    let (g, soldier, _) = valley();
    let choices = [(4, HILL, false), (1, BACK, false)];
    let order = |game: &Game, foes: &[StepOutEnemy]| {
        let mut tiles = choices;
        prefer_surviving_exit(game, 0, soldier, HOME, foes, &mut tiles);
        tiles
    };
    assert_eq!(order(&g, &[]), [choices[1], choices[0]]);
    let mut single = [choices[0]];
    prefer_surviving_exit(&g, 0, soldier, HOME, &[], &mut single);
    assert_eq!(single, [choices[0]]);
    let mut shot = [(7, HILL, true), choices[1]];
    prefer_surviving_exit(&g, 0, soldier, HOME, &[], &mut shot);
    assert_eq!(shot[0].1, HILL);
    let other = StepOutEnemy {
        pos: (10, 10),
        melee: true,
    };
    assert_eq!(order(&g, &[other]), choices);
    for p in [HOME, HILL, BATTERY, BACK] {
        let mut blind = g.clone();
        Arc::make_mut(&mut blind.host_observed).remove(&p);
        assert_eq!(order(&blind, &[]), choices, "unseen tile {p:?}");
    }
    for p in [HILL, BACK] {
        let mut civilian = g.clone();
        civilian.spawn_test_unit("builder", 0, p);
        assert_eq!(order(&civilian, &[]), choices, "civilian at {p:?}");
    }
    let mut neutral = g.clone();
    neutral.map.tiles.get_mut(&BACK).unwrap().owner_city = None;
    assert_eq!(order(&neutral, &[]), choices);
    let mut covered = g.clone();
    covered.spawn_test_unit("field_cannon", 2, (9, 10));
    assert_eq!(order(&covered, &[]), choices);
    let mut barbarians = g.clone();
    barbarians.players[2].is_barbarian = true;
    barbarians.barb_pid = Some(2);
    assert_eq!(order(&barbarians, &[]), choices);
    let mut lighter = g.clone();
    let gun = lighter.unit_ids_at(BATTERY)[0];
    lighter.remove_unit(gun);
    lighter.spawn_test_unit("archer", 2, BATTERY);
    let damage = DangerField::with_reach(&lighter, 0, true).danger(HILL, soldier);
    assert!(damage > 0.0 && damage < f64::from(lighter.units[&soldier].hp));
    assert_eq!(order(&lighter, &[]), choices, "the hit is survivable");
    let mut peace = g.clone();
    peace.at_war.clear();
    assert_eq!(order(&peace, &[]), choices);
}
