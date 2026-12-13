use super::*;
use crate::ai::AdvancedAi;
use crate::doctrine::{build, position};
use crate::game::Game;
use std::collections::BTreeMap;

// Four Archers in range, of which the host maps three and reserves one.
fn field() -> (Game, [u32; 4], u32) {
    let mut game = build(position("the_reserve").unwrap(), 3).unwrap();
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    let archers =
        [(3, 8), (4, 7), (5, 6), (3, 9)].map(|pos| game.spawn_test_unit("archer", 0, pos));
    let target = game.spawn_test_unit("warrior", 1, (5, 8));
    (game, archers, target)
}

#[test]
fn no_wounded_enemy_leaves_every_actor_available() {
    let (mut game, archers, target) = field();
    let mapped = BTreeMap::from(archers.map(|id| (id, i64::from(id))));
    let volley = finish_live_war_units(&mut game, 0, &mapped);
    assert!(volley.actions.is_empty() && volley.execution.is_empty());
    assert_eq!(game.units[&target].hp, 100);
    assert!(archers.iter().all(|id| game.units[id].attacks_left > 0));
}

#[test]
fn reservations_match_removing_actors_for_primaries_and_backups() {
    let (game, [guard, a, b, unmapped], target) = field();
    let mapped = BTreeMap::from([(guard, 20), (a, 40), (b, 80)]);
    let trimmed = BTreeMap::from([(a, 40), (b, 80)]);
    let ai = AdvancedAi::new();
    let mut saw_reserve = false;
    let mut saw_second_hit = false;
    for hp in (1..100).step_by(3) {
        let mut view = game.clone();
        view.units.get_mut(&target).unwrap().hp = hp;
        let expected = finish_live_war_units(&mut view.clone(), 0, &trimmed);
        let actual =
            finish_live_war_units_excluding(&mut view, 0, &mapped, &BTreeSet::from([guard]), &ai);
        assert_eq!(actual.actions, expected.actions);
        assert_eq!(actual.execution, expected.execution);
        assert_eq!(actual.reserves, expected.reserves);
        assert_eq!(actual.targets, expected.targets);
        for id in [guard, unmapped] {
            assert_eq!(view.units[&id].attacks_left, game.units[&id].attacks_left);
        }
        saw_reserve |= actual.reserves == 1;
        saw_second_hit |= actual.actions.len() == 2 && actual.reserves == 0;
    }
    assert!(saw_reserve && saw_second_hit);
}
