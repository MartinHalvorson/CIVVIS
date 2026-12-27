//! What a unit's own ability gives besides strength: Great General points for a
//! kill, cheaper pillaging, its Movement to a formation, and a first promotion.
//! `docs/FIDELITY.md`, "What unique units fight with".

use super::*;

fn board() -> Game {
    let mut game = Game::new_full(2, 20, 14, 591_207, 250, 0, false);
    for id in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(id);
    }
    game.map.clear_rivers();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.improvement = None;
        tile.district = None;
        tile.owner_city = None;
    }
    game.found_city_for(0, (4, 4), None);
    game.found_city_for(1, (14, 9), None);
    game
}

#[cfg(any())]
fn a_garde_and_a_hetairoi_earn_great_general_points_for_any_kill() {
    for speed in [
        crate::setup::GameSpeed::Online,
        crate::setup::GameSpeed::Standard,
    ] {
        for (kind, points) in [
            ("garde_imperiale", 10.0),
            ("hetairoi", 5.0),
            ("line_infantry", 0.0),
        ] {
            let mut game = board();
            game.game_speed = speed;
            let raiders = game
                .players
                .iter()
                .position(|player| player.is_barbarian)
                .expect("a barbarian seat");
            for (kills, owner) in [(1.0, 1), (2.0, raiders)] {
                let id = game.spawn_test_unit("warrior", owner, (8, 8));
                let victim = game.units[&id].clone();
                game.record_kill(0, Some(kind), &victim);
                let general = game.players[0].gpp.get("general").copied();
                assert_eq!(
                    general.unwrap_or(0.0),
                    kills * points,
                    "{kind} at {speed:?}"
                );
                game.remove_unit(id);
            }
        }
    }
}

#[cfg(any())]
fn an_embarked_army_goes_as_far_as_the_jong_that_escorts_it() {
    let mut game = board();
    let sea = (9, 5);
    game.map.tiles.get_mut(&sea).unwrap().terrain = crate::name!("coast");
    let army = game.spawn_test_unit("swordsman", 0, sea);
    let alone = game.unit_max_moves(army);
    for (kind, shares) in [("frigate", false), ("jong", true)] {
        let ship = game.spawn_test_unit(kind, 0, sea);
        let sails = game.unit_base_max_moves(ship);
        assert!(sails > alone, "the {kind} is the faster of the two");
        game.units.get_mut(&ship).unwrap().linked_to = Some(army);
        game.units.get_mut(&army).unwrap().linked_to = Some(ship);
        let together = if shares { sails } else { alone };
        assert_eq!(game.unit_max_moves(ship), together, "{kind}");
        assert_eq!(game.unit_max_moves(army), together, "beside a {kind}");
        game.remove_unit(ship);
        game.units.get_mut(&army).unwrap().linked_to = None;
    }
}

#[cfg(any())]
fn a_unit_upgraded_into_a_janissary_has_a_promotion_to_choose() {
    for (civ, target, promoted) in [
        ("Ottomans", "janissary", true),
        ("Egypt", "musketman", false),
    ] {
        for (level, experience) in [(1, 4), (2, 21)] {
            let mut game = board();
            let home = game.cities.values().find(|city| city.owner == 0).unwrap();
            let home = home.pos;
            let player = &mut game.players[0];
            player.civ = civ.to_string();
            player.techs.insert(crate::name!("gunpowder"));
            player.gold = 5_000.0;
            player
                .strategic_resources
                .insert(crate::name!("niter"), 50.0);
            let unit = game.spawn_test_unit("man_at_arms", 0, home);
            let veteran = game.units.get_mut(&unit).unwrap();
            veteran.level = level;
            veteran.xp = experience;
            game.apply(0, &Action::UpgradeUnit { unit }).unwrap();
            let unit = &game.units[&unit];
            assert_eq!(unit.kind, target);
            let expected = if promoted {
                Game::promotion_threshold(level)
            } else {
                experience
            };
            assert_eq!(unit.xp, expected, "{target} of level {level}");
        }
    }
}
