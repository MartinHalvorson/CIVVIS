use super::*;
use std::sync::Arc;

const HOME: Pos = (6, 10);
const FRONT: Pos = (10, 10);
const TARGET: Pos = (10, 9);

fn watch() -> (Game, AdvancedAi, u32, u32) {
    let mut g = Game::new_full(2, 36, 22, 742_169, 250, 0, false);
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    g.barb_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.resource = None;
        tile.feature = None;
        tile.hills = false;
        tile.river_edges = [false; 6];
    }
    g.found_city_for(0, HOME, None);
    let frontier = g.found_city_for(0, FRONT, None);
    g.found_city_for(1, (21, 10), None);
    g.cities.get_mut(&frontier).unwrap().hp -= 20;
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    g.host_observed = Arc::new(g.wdisk(HOME, 9).into_iter().collect());
    g.current = 0;
    g.turn = 47;
    g.at_war.insert((0, 1));
    g.spawn_test_unit("archer", 0, HOME);
    g.spawn_test_unit("archer", 0, (5, 10));
    let spare = g.spawn_test_unit("archer", 0, (7, 10));
    let enemy = g.spawn_test_unit("warrior", 1, TARGET);
    g.spawn_test_unit("warrior", 1, (12, 10));
    let mut ai = AdvancedAi::new();
    ai.enable_shooters_man_the_capital();
    (g, ai, spare, enemy)
}

#[cfg(any())]
fn a_spare_shooter_can_fire_between_two_towns() {
    let (mut g, mut ai, spare, enemy) = watch();
    let called = ai.plan_shooters_man_the_capital(&mut g, 0);
    assert_eq!(called.len(), 3);
    assert_eq!(g.wdist(g.units[&spare].pos, HOME), 2);
    assert!(g.units.get(&enemy).is_none_or(|u| u.hp < 100));
    assert_eq!(
        called
            .iter()
            .filter(|id| g.wdist(g.units[id].pos, HOME) <= 1)
            .count(),
        2
    );
}

fn cover(g: &mut Game, ai: &mut AdvancedAi) -> Option<u32> {
    let reading = ai.shooters_man_reading(g, 0)?;
    let called = ai.shooters_man_called(g, 0, &reading);
    ai.cover_nearby_front(g, 0, &reading, &called)
}

#[cfg(any())]
fn an_undamaged_town_or_a_second_threat_keeps_the_watch_home() {
    let (g, mut ai, _, _) = watch();
    for pos in [HOME, FRONT] {
        let mut board = g.clone();
        let id = board.city_at(pos).unwrap();
        board.cities.get_mut(&id).unwrap().hp = if pos == HOME {
            CITY_MAX_HP - 1
        } else {
            CITY_MAX_HP
        };
        assert_eq!(cover(&mut board, &mut ai), None);
    }
    for (kind, pos) in [
        ("warrior", (4, 10)),
        ("warrior", (3, 10)),
        ("catapult", (12, 9)),
    ] {
        let mut board = g.clone();
        board.spawn_test_unit(kind, 1, pos);
        assert_eq!(cover(&mut board, &mut ai), None);
    }
}

#[cfg(any())]
fn do_not_spend_the_second_guard_or_the_last_move() {
    let (mut g, mut ai, spare, _) = watch();
    g.units.get_mut(&spare).unwrap().moves_left = 1.0;
    assert_eq!(cover(&mut g, &mut ai), None);
    g.units.get_mut(&spare).unwrap().moves_left = 2.0;
    let guard = g.unit_ids_at((5, 10))[0];
    g.remove_unit(guard);
    assert_eq!(cover(&mut g, &mut ai), None);
}
