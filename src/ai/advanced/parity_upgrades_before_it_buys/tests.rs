use super::*;

/// One city of ours holding a single Archer, Machinery researched (the
/// Crossbowman unlocked) and `gold` in the treasury.
fn archer_seat(gold: f64) -> (Game, u32) {
    let mut game = Game::new_full(2, 40, 24, 91_776, 250, 0, false);
    game.current = 0;
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .expect("a starting settler");
    let pos = game.units[&settler].pos;
    game.remove_unit(settler);
    game.found_city_for(0, pos, None);
    for unit in game.player_unit_ids(0) {
        game.remove_unit(unit);
    }
    let archer = game.spawn_test_unit("archer", 0, pos);
    game.players[0].techs.insert(crate::name!("machinery"));
    game.players[0].gold = gold;
    (game, archer)
}
