use super::*;

/// Two majors, our capital founded, the Science victory enabled.
fn board() -> Game {
    let mut game = Game::new_full(2, 32, 20, 936_221, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .expect("fixture: a settler");
    game.apply(0, &Action::FoundCity { unit: settler })
        .expect("fixture: the capital founds");
    game.victory_conditions.science = true;
    game.turn = 180;
    game
}

fn seat(target: VictoryTarget, gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(target);
    if gene {}
    ai
}

fn launched(mut game: Game) -> Game {
    game.players[0]
        .science_projects
        .insert("launch_earth_satellite".to_string());
    game
}
