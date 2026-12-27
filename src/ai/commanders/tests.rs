use super::*;

/// The nearest soldier with a promotion to earn is three tiles off.
#[cfg(any())]
fn a_general_walks_to_the_army_and_retires_there() {
    let mut game = Game::new_full(1, 24, 16, 95_018, 250, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    let home = game.units[&settler].pos;
    game.found_city_for(0, home, None);
    for unit in game.player_unit_ids(0) {
        game.remove_unit(unit);
    }
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    let all: Vec<Pos> = game.map.tiles.values().map(|tile| tile.pos).collect();
    game.players[0].explored.extend(all);
    let cost = game.gp_cost(0, "general");
    game.name_great_person_offer("general", Some("hannibal_barca"), cost);
    game.players[0].gpp.insert("general".into(), cost);
    game.apply(
        0,
        &Action::RecruitGreatPerson {
            kind: "general".into(),
        },
    )
    .unwrap();
    let general = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "great_general")
        .unwrap();
    let post = game.wring(home, 7)[0];
    let soldier = game.spawn_unit("swordsman", 0, post);
    let ai = BasicAi::new();
    for _ in 0..4 {
        while game.units.contains_key(&general) && game.units[&general].moves_left > 0.0 {
            if !ai.commander_step(&mut game, 0, general) {
                break;
            }
        }
        let allowance = 4.0;
        if let Some(unit) = game.units.get_mut(&general) {
            unit.moves_left = allowance;
        }
    }
    assert!(!game.units.contains_key(&general));
    assert!(game.promotion_pending(soldier));
}

#[cfg(any())]
fn a_comandante_walks_to_the_soldier_he_is_for() {
    let mut game = Game::new_full(1, 24, 16, 95_018, 250, 0, false);
    let home = game.units[&game.player_unit_ids(0)[0]].pos;
    game.players[0].civ = "Gran Colombia".to_string();
    game.found_city_for(0, home, None);
    for unit in game.player_unit_ids(0) {
        game.remove_unit(unit);
    }
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    let all: Vec<Pos> = game.map.tiles.values().map(|tile| tile.pos).collect();
    game.players[0].explored.extend(all);
    let him = game.a_comandante_for_a_test("manuel_piar", home);
    let post = game.wring(home, 3)[0];
    let soldier = game.spawn_unit("swordsman", 0, post);
    let places = game.commander_places(0, him);
    assert_eq!(places, [post]);
    assert_eq!(game.best_commander_place(0, him, &places), Some(post));
    while game.units.contains_key(&him) && BasicAi::new().commander_step(&mut game, 0, him) {}
    assert!(!game.units.contains_key(&him));
    assert_eq!(game.units[&soldier].pos, post);
}
