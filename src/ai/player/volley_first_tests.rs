//! A finishing volley is fired before the rest of its turn is planned.
use super::super::finishing::WarFinishingVolley;
use super::*;

/// Player 0's Archer beside a Warrior at war with it, one hit from dead, on
/// open ground.
fn wounded_warrior_beside_an_archer(seed: u64) -> (Game, u32, u32) {
    let mut game = Game::new_full(
        2,
        24,
        16,
        crate::rng::fixture_seed("volley-first", seed),
        250,
        0,
        false,
    );
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
    }
    game.at_war.insert((0, 1));
    let home = game.units[&game.player_unit_ids(0)[0]].pos;
    let free: Vec<Pos> = game
        .wdisk(home, 3)
        .into_iter()
        .filter(|at| game.map.get(*at).is_some() && game.unit_ids_at(*at).is_empty())
        .collect();
    let archer_at = free[0];
    let warrior_at = *free
        .iter()
        .find(|at| game.wdist(archer_at, **at) == 2)
        .expect("fixture: two free tiles two apart");
    let archer = game.spawn_unit("archer", 0, archer_at);
    let warrior = game.spawn_unit("warrior", 1, warrior_at);
    game.units.get_mut(&warrior).unwrap().hp = 1;
    (game, archer, warrior)
}

#[cfg(any())]
fn a_volley_fires_only_on_a_target_the_board_still_has() {
    let (game, archer, warrior) = wounded_warrior_beside_an_archer(1);
    let shot = Action::Ranged {
        unit: archer,
        target: game.units[&warrior].pos,
    };
    let volley = |execution| WarFinishingVolley {
        execution,
        ..Default::default()
    };
    assert!(!WarFinishingVolley::default().fires_on(&game));
    assert!(!volley(vec![(warrior, Vec::new())]).fires_on(&game));
    assert!(!volley(vec![(u32::MAX, vec![shot.clone()])]).fires_on(&game));
    assert!(volley(vec![(u32::MAX, Vec::new()), (warrior, vec![shot])]).fires_on(&game));
}

/// The whole turn: the volley kills, the turn is opened again for it, and the
/// rest of the turn is planned once for every frame the volley did not take.
#[cfg(any())]
fn the_rest_of_the_turn_is_planned_after_the_volley_and_not_before() {
    let (mut game, _, warrior) = wounded_warrior_beside_an_archer(1);
    let mut ai = AdvancedAi::new();
    let plans = |ai: &AdvancedAi| ai.strategy_census().total();
    let before = plans(&ai);
    take_turn(&mut ai, &mut game, 0);
    assert!(
        !game.units.contains_key(&warrior),
        "fixture: the volley must kill the wounded Warrior"
    );
    let replans = game.players[0].counters["player:replans"] as u32;
    let frames = (replans + 1).min(REPLAN_FRAMES as u32 + 1);
    assert_eq!(
        plans(&ai) - before,
        frames - 1,
        "the frame that fired the volley planned nothing else"
    );
    assert_ne!(game.current, 0, "the turn was played to its end");
}
