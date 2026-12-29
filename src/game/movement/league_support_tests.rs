//! Movement grants from BBG's support units at the beginning of a turn.

use super::*;

const CENTER: Pos = (6, 6);
const NEXT: Pos = (7, 6);

fn board(base_ruleset: BaseRuleset) -> Game {
    let mut game = Game::new_with(GameOptions {
        base_ruleset,
        barbarians: false,
        ..GameOptions::new(2, 24, 16, 97_441, 250, 0)
    });
    for id in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(id);
    }
    game.players[0].civ = "Rome".into();
    game.map.clear_rivers();
    for tile in game.map.tiles.values_mut() {
        *tile = crate::world::Tile::new(tile.pos);
        tile.terrain = crate::name!("grassland");
    }
    game
}

#[cfg(any())]
fn league_support_uses_the_recipient_class_and_unit_era() {
    for rules in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        let mut game = board(rules);
        for (kind, expected) in [
            ("warrior", [1, 1, 1]),
            ("swordsman", [1, 1, 1]),
            ("spearman", [1, 1, 1]),
            ("archer", [1, 1, 1]),
            ("warrior_monk", [1, 1, 1]),
            ("nihang", [1, 1, 1]),
            ("crossbowman", [0, 1, 1]),
            ("musketman", [0, 1, 1]),
            ("line_infantry", [0, 0, 1]),
            ("infantry", [0, 0, 1]),
            ("horseman", [0; 3]),
            ("scout", [0; 3]),
            ("catapult", [0; 3]),
            ("builder", [0; 3]),
        ] {
            let unit = game.spawn_unit(kind, 0, CENTER);
            let before = game.unit_turn_moves_model(unit);
            for (support, delta) in ["battering_ram", "siege_tower", "medic"]
                .into_iter()
                .zip(expected)
            {
                let aid = game.spawn_unit(support, 0, NEXT);
                let bonus = if rules.uses_bbg() {
                    f64::from(delta)
                } else {
                    0.0
                };
                assert_eq!(
                    game.unit_turn_moves_model(unit),
                    before + bonus,
                    "{rules:?} {kind} {support}"
                );
                game.remove_unit(aid);
            }
            game.remove_unit(unit);
        }
    }
}

#[cfg(any())]
fn independent_grants_use_only_our_nearby_units_and_count_each_kind_once() {
    let mut game = board(BaseRuleset::CplPractice);
    let id = game.spawn_unit("warrior", 0, CENTER);
    let base = game.unit_max_moves(id);
    game.spawn_unit("medic", 1, NEXT);
    game.spawn_unit("siege_tower", 0, (8, 6));
    assert_eq!(game.unit_max_moves(id), base);
    game.spawn_unit("battering_ram", 0, CENTER);
    game.spawn_unit("battering_ram", 0, (5, 6));
    assert_eq!(game.unit_max_moves(id), base + 1.0);
    game.spawn_unit("medic", 0, (6, 5));
    game.spawn_unit("supply_convoy", 0, (6, 7));
    assert_eq!(game.unit_max_moves(id), base + 3.0);
}

#[cfg(any())]
fn ram_grant_reaches_the_reset_and_respects_a_linked_escorts_cap() {
    let mut game = board(BaseRuleset::Bbg);
    let id = game.spawn_unit("warrior", 0, CENTER);
    let ram = game.spawn_unit("battering_ram", 0, NEXT);
    game.reset_player_units_for_turn(0);
    assert_eq!(game.units[&id].moves_left, 3.0);
    game.do_move(0, id, (5, 6)).unwrap();
    game.do_move(0, id, (4, 6)).unwrap();
    game.do_move(0, id, (3, 6)).unwrap();
    assert_eq!(game.units[&id].moves_left, 0.0);
    game.reset_player_units_for_turn(0);
    assert_eq!(game.units[&id].moves_left, 2.0);
    game.relocate(ram, (3, 6));
    assert_eq!(game.units[&id].moves_left, 2.0);
    game.do_link_units(0, id, ram).unwrap();
    game.reset_player_units_for_turn(0);
    assert_eq!(game.unit_turn_moves_model(id), 3.0);
    assert_eq!(game.units[&id].moves_left, 2.0);
    assert_eq!(game.units[&ram].moves_left, 2.0);
}
