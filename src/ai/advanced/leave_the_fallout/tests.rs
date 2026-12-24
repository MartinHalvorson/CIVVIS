use super::*;

const HOME: Pos = (8, 8);

/// Open grassland with our city, contaminated `radius` around it, and nobody
/// on the board.
fn struck(radius: i32) -> (Game, AdvancedAi) {
    let mut g = Game::new_full(2, 30, 20, 71_204, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        tile.river_edges = [false; 6];
    }
    g.found_city_for(0, HOME, None);
    g.turn = 180;
    g.current = 0;
    for pos in g.wdisk(HOME, radius) {
        g.map.tiles.get_mut(&pos).unwrap().fallout_until = 190;
    }
    (g, AdvancedAi::new())
}

fn leave(g: &mut Game, ai: &AdvancedAi) {
    ai.leave_the_fallout(g, 0);
}

#[cfg(any())]
fn a_settler_and_a_soldier_walk_to_clean_ground() {
    let (mut g, ai) = struck(1);
    let settler = g.spawn_test_unit("settler", 0, HOME);
    let guard = g.spawn_test_unit("warrior", 0, HOME);
    leave(&mut g, &ai);
    for uid in [settler, guard] {
        assert!(!g.fallout_at(g.units[&uid].pos), "{uid}");
        assert_eq!(
            g.wdist(HOME, g.units[&uid].pos),
            2,
            "no farther than it must"
        );
    }
}

#[cfg(any())]
fn clean_ground_and_a_spent_unit_change_nothing() {
    let (mut g, ai) = struck(1);
    let away = g.spawn_test_unit("builder", 0, (14, 8));
    let spent = g.spawn_test_unit("settler", 0, HOME);
    g.units.get_mut(&spent).unwrap().moves_left = 0.0;
    leave(&mut g, &ai);
    assert_eq!(g.units[&away].pos, (14, 8));
    assert_eq!(g.units[&spent].pos, HOME);
}

#[cfg(any())]
fn a_wide_zone_is_left_as_far_as_the_walk_goes() {
    let (mut g, ai) = struck(3);
    let settler = g.spawn_test_unit("settler", 0, HOME);
    leave(&mut g, &ai);
    let first = g.units[&settler].pos;
    assert!(g.fallout_at(first));
    assert_eq!(g.wdist(HOME, first), 2, "two moves on open ground");
}

/// An enemy on every side: a unit that survives the turn stays where nobody
/// reaches it, one that would die in the fallout takes its chance outside.
#[cfg(any())]
fn an_enemy_outside_holds_only_a_unit_that_survives_the_turn() {
    let (mut g, ai) = struck(1);
    g.at_war.insert((0, 1));
    for pos in g.wdisk(HOME, 4) {
        if g.wdist(HOME, pos) == 4 {
            g.spawn_test_unit("warrior", 1, pos);
        }
    }
    let settler = g.spawn_test_unit("settler", 0, HOME);
    let quiet = g.clone();
    leave(&mut g, &ai);
    assert_eq!(g.units[&settler].pos, HOME);

    let mut dying = quiet;
    dying.units.get_mut(&settler).unwrap().hp = 50;
    leave(&mut dying, &ai);
    assert!(!dying.fallout_at(dying.units[&settler].pos));
}

/// With no clean tile in reach, one that would die uses a charge on its own
/// tile, which saves the soldier beside it too.
#[cfg(any())]
fn a_trapped_builder_cleans_the_ground_it_stands_on() {
    let (mut g, ai) = struck(3);
    let builder = g.spawn_test_unit("builder", 0, (9, 8));
    let guard = g.spawn_test_unit("warrior", 0, (9, 8));
    g.units.get_mut(&builder).unwrap().hp = 50;
    g.units.get_mut(&guard).unwrap().moves_left = 0.0;
    leave(&mut g, &ai);
    assert!(!g.fallout_at((9, 8)));
    assert!(!g.fallout_at(g.units[&builder].pos));
}
