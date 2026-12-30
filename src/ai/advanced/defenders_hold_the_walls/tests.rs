use super::super::AdvancedAi;
use crate::game::Game;

/// Two majors at war, seat 0 with a capital and an Archer beside it; no
/// hostile near yet. Returns the board, the Archer and the capital's tile.
fn walls() -> (Game, u32, crate::Pos) {
    let mut game = Game::new_full(2, 24, 16, 7_961, 300, 0, false);
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .expect("every major starts with a settler");
        game.found_city_for(pid, game.units[&settler].pos, None);
        game.remove_unit(settler);
    }
    // Dry, open ground, so no unit below stands embarked or on a peak.
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    game.record_contact(0, 1);
    game.at_war.insert((0, 1));
    let capital = game.cities[&game.player_city_ids(0)[0]].pos;
    let beside = game
        .nbrs(capital)
        .into_iter()
        .find(|pos| game.unit_ids_at(*pos).is_empty())
        .expect("a free tile beside the capital");
    let archer = game.spawn_test_unit("archer", 0, beside);
    (game, archer, capital)
}

/// A free tile exactly `distance` from `from`.
fn free_at(game: &Game, from: crate::Pos, distance: i32) -> crate::Pos {
    game.wdisk(from, distance)
        .into_iter()
        .filter(|pos| game.wdist(*pos, from) == distance && game.unit_ids_at(*pos).is_empty())
        .min()
        .expect("a free tile at that distance")
}

#[test]
fn a_defender_holds_only_under_the_gene_and_a_threat() {
    let (mut game, archer, capital) = walls();
    let mut ai = AdvancedAi::new();
    ai.enable_defenders_hold_the_walls();
    assert!(
        !ai.holds_the_walls(&game, 0, archer),
        "no hostile near the walls"
    );

    let raider = free_at(&game, capital, super::WALL_THREAT_REACH);
    game.spawn_test_unit("warrior", 1, raider);
    assert!(ai.holds_the_walls(&game, 0, archer));
    assert!(!AdvancedAi::new().holds_the_walls(&game, 0, archer), "off");

    // A hostile at peace is no threat.
    game.at_war.remove(&(0, 1));
    assert!(!ai.holds_the_walls(&game, 0, archer), "at peace");
}

#[test]
fn the_wounded_and_the_distant_do_not_hold() {
    let (mut game, archer, capital) = walls();
    let raider = free_at(&game, capital, super::WALL_THREAT_REACH);
    game.spawn_test_unit("warrior", 1, raider);
    let mut ai = AdvancedAi::new();
    ai.enable_defenders_hold_the_walls();

    let far = free_at(&game, capital, super::WALL_DEFENDER_REACH + 1);
    let distant = game.spawn_test_unit("archer", 0, far);
    assert!(!ai.holds_the_walls(&game, 0, distant), "beyond the reach");

    game.units.get_mut(&archer).unwrap().hp = super::ROTATE_HP - 1;
    assert!(!ai.holds_the_walls(&game, 0, archer), "wounded");
}

#[test]
fn large_nobarb_board_auto_arms_wall_defenders_and_full_garrison_gold_reserve() {
    let make_board = |barb: bool| {
        let mut game = Game::new_full(6, 74, 46, 7_962, 250, 0, barb);
        for pid in 0..6 {
            let settler = game
                .player_unit_ids(pid)
                .into_iter()
                .find(|unit| game.units[unit].kind == "settler")
                .expect("every major starts with a settler");
            game.found_city_for(pid, game.units[&settler].pos, None);
            game.remove_unit(settler);
        }
        for tile in game.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
        }
        game.record_contact(0, 1);
        game.at_war.insert((0, 1));
        let capital = game.cities[&game.player_city_ids(0)[0]].pos;
        let beside = game
            .nbrs(capital)
            .into_iter()
            .find(|pos| game.unit_ids_at(*pos).is_empty())
            .expect("free tile beside capital");
        let archer = game.spawn_test_unit("archer", 0, beside);
        let raider = free_at(&game, capital, super::WALL_THREAT_REACH);
        game.spawn_test_unit("warrior", 1, raider);
        game.players[1]
            .observed_diplomatic_state
            .insert(0, "UNFRIENDLY".into());
        (game, archer)
    };

    let (game, archer) = make_board(false);
    let ai = AdvancedAi::new();
    assert!(
        ai.holds_the_walls(&game, 0, archer),
        "large No-Barbarians planning board auto-arms defenders-hold-the-walls"
    );
    assert!(
        ai.defender_gold_outlasts_the_garrison(&game, 0, 1, 2.5),
        "large No-Barbarians planning board auto-arms defender-gold-outlasts-the-full-garrison"
    );

    let (barb_game, barb_archer) = make_board(true);
    assert!(
        !ai.holds_the_walls(&barb_game, 0, barb_archer),
        "Barbarian board keeps defenders-hold-the-walls opt-in"
    );
    assert!(
        !ai.defender_gold_outlasts_the_garrison(&barb_game, 0, 1, 2.5),
        "Barbarian board keeps full-garrison defender gold opt-in"
    );

    let mut frozen = AdvancedAi::new();
    frozen.set_rival_rules_frozen();
    assert!(
        !frozen.holds_the_walls(&game, 0, archer),
        "frozen rival keeps defenders-hold-the-walls opt-in"
    );
    assert!(
        !frozen.defender_gold_outlasts_the_garrison(&game, 0, 1, 2.5),
        "frozen rival keeps full-garrison defender gold opt-in"
    );
}
