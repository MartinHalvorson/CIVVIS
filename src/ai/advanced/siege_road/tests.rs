use super::super::{AdvancedAi, GrandStrategy, StrategicPlan, VictoryTarget};
use crate::game::Game;

/// A land strip: us at the west end, a civilization with closed borders
/// across the middle, the target at the east end (at war with us). The
/// strip is closed at both ends so the wrap cannot go round the middle.
fn strip() -> (Game, u32, u32) {
    let mut g = Game::new_full(3, 40, 12, 931_036, 300, 0, false);
    for unit in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(unit);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = if (4..=8).contains(&tile.pos.1) && (2..=36).contains(&tile.pos.0) {
            crate::name!("grassland")
        } else {
            crate::name!("ocean")
        };
        tile.feature = None;
        tile.hills = false;
    }
    g.found_city_for(0, (4, 6), None);
    let screen = g.found_city_for(1, (18, 6), None);
    let target = g.found_city_for(2, (32, 6), None);
    for tile in g.map.tiles.values_mut() {
        if (14..=22).contains(&tile.pos.0) && (4..=8).contains(&tile.pos.1) {
            tile.owner_city = Some(screen);
        }
    }
    g.players[1].borders_enforced = Some(true);
    g.at_war.insert((0, 2));
    g.at_war.insert((2, 0));
    let soldier = g.spawn_test_unit("warrior", 0, (8, 6));
    (g, target, soldier)
}

/// `closed-border-blocker-declares`: `strip` with powers read from the
/// host -- ours 4,000, the screen's `screen`, the target's 500 -- and
/// two marchers beside the held soldier, so the train is never half held
/// and no road stand-down fires: the shape of a siege that holds short
/// of closed borders instead.
fn held_strip(screen: f64) -> (Game, u32, u32, Vec<u32>) {
    let (mut game, target, soldier) = strip();
    game.record_contact(0, 1);
    game.record_contact(0, 2);
    for (seat, power) in [(0, 4000.0), (1, screen), (2, 500.0)] {
        std::sync::Arc::make_mut(&mut game.observed_military_power).insert(seat, power);
    }
    let mates = [(9, 6), (9, 5)]
        .into_iter()
        .map(|pos| game.spawn_test_unit("warrior", 0, pos))
        .collect();
    (game, target, soldier, mates)
}

fn blocker_ai(g: &Game, target: u32) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.plan = Some(StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(2),
        target_city: Some(target),
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
        rush: false,
    });
    ai.disable_capital_prey_opens_a_front();
    ai.disable_capital_prey_opens_a_front_2();
    ai
}

/// `closed-border-blocker-declares`: a city-state screen is named alone
/// or under a suzerain we outgun; a strong suzerain at peace with us
/// keeps it off the list, and so does our own suzerainty.
#[test]
fn a_city_state_blocker_needs_a_weak_suzerain() {
    let (mut game, target, _, _) = held_strip(300.0);
    game.players[1].is_minor = true;
    let ai = blocker_ai(&game, target);
    assert!(
        ai.closed_border_blocker_is_weak(&game, 0, 1),
        "no suzerain: named"
    );

    // The target, at war with us, is its suzerain: the city-state is in
    // that war already, its borders open, and there is nothing to declare.
    let mut fought = game.clone();
    fought.players[2].envoys.push((1, 5));
    assert_eq!(
        fought.suzerain_of(1),
        Some(2),
        "fixture: the target holds it"
    );
    assert!(
        fought.is_at_war(0, 1),
        "fixture: dragged into its suzerain's war"
    );
    assert!(
        !ai.closed_border_blocker_is_weak(&fought, 0, 1),
        "already at war: not named"
    );

    // At peace with that suzerain, and it at strength.
    let mut strong = fought.clone();
    strong.at_war.remove(&(0, 2));
    strong.at_war.remove(&(2, 0));
    std::sync::Arc::make_mut(&mut strong.observed_military_power).insert(2, 2_500.0);
    assert!(
        !ai.closed_border_blocker_is_weak(&strong, 0, 1),
        "a strong suzerain at peace"
    );
    // At peace, but weak.
    std::sync::Arc::make_mut(&mut strong.observed_military_power).insert(2, 900.0);
    assert!(
        ai.closed_border_blocker_is_weak(&strong, 0, 1),
        "a weak suzerain at peace"
    );

    // Ours.
    let mut ours = game.clone();
    ours.players[0].envoys.push((1, 5));
    assert!(
        !ai.closed_border_blocker_is_weak(&ours, 0, 1),
        "our own city-state"
    );
}
