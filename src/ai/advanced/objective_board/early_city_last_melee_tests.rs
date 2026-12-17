use super::tests::{at, conquest, flat_board, on};
use super::*;

fn fixture() -> (Game, AdvancedAi, u32, u32, u32, TaskForce) {
    let mut g = flat_board(917800, &[at(6, 8), at(30, 8)], false);
    let city = g.city_at(at(6, 8)).unwrap();
    let guard = g.spawn_test_unit("warrior", 0, at(6, 8));
    let archer = g.spawn_test_unit("archer", 0, at(7, 8));
    let force = TaskForce {
        id: 1,
        objective_key: ObjectiveKey::Defend(city),
        domain: ForceDomain::Land,
        units: vec![guard, archer],
        rally: at(6, 8),
        doctrine_state: ForcePosture::Hold,
        aimed_at: at(6, 8),
        formed: g.turn - 1,
    };
    let mut ai = on();
    ai.battlefront_observation = false;
    (g, ai, city, guard, archer, force)
}
