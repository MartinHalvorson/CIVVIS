//! Generals and Admirals as units, from the day they are recruited to the deed
//! they are remembered for.
use super::*;
use crate::game::great_people::gifts::tests::offer_in;

/// Bring the General or Admiral `person` of `pid`'s to where they can retire,
/// and have them, once for each charge. They stay where they are when there is
/// no such place.
pub(in crate::game) fn retire_wherever_they_can(game: &mut Game, pid: usize, person: &str) {
    while let Some(unit) = commander(game, person) {
        let places = game.commander_places(pid, unit);
        let best = game.best_commander_place(pid, unit, &places);
        let Some(place) = best.or_else(|| places.first().copied()) else {
            return;
        };
        if game.units[&unit].pos != place {
            game.relocate(unit, place);
        }
        let allowance = game.unit_max_moves(unit);
        game.units.get_mut(&unit).unwrap().moves_left = allowance;
        game.do_retire_great_person(pid, unit).unwrap();
    }
}

pub(in crate::game) fn commander(game: &Game, person: &str) -> Option<u32> {
    game.great_commanders
        .iter()
        .find(|commander| commander.person == Some(Name::new(person)))
        .and_then(|commander| commander.unit)
}

/// Seat 0 has one city and has just recruited `id`.
fn recruited(id: &str) -> (Game, u32, u32) {
    let game = Game::new_full(1, 24, 16, 95_018, 250, 0, false);
    let (mut game, city) = offer_in(game, id, &[]);
    for unit in game.player_unit_ids(0) {
        game.remove_unit(unit);
    }
    recruit(&mut game, id);
    let unit = commander(&game, id).unwrap();
    (game, city, unit)
}

fn recruit(game: &mut Game, id: &str) {
    let kind = game.rules.great_people[id].kind.clone();
    game.apply(0, &Action::RecruitGreatPerson { kind }).unwrap();
}

/// A tile with only grass on it, `steps` from `from`.
fn meadow(game: &mut Game, from: Pos, steps: i32) -> Pos {
    let at = game.wring(from, steps)[0];
    for near in game.wdisk(at, 1) {
        let tile = game.map.tiles.get_mut(&near).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
    }
    at
}

#[cfg(any())]
fn a_general_appears_in_the_largest_city_with_an_encampment() {
    let game = Game::new_full(1, 32, 20, 95_018, 250, 0, false);
    let (mut game, capital) = offer_in(game, "hannibal_barca", &[]);
    let home = game.cities[&capital].pos;
    assert_eq!(game.commander_station(0, "general"), Some(home));
    let mut others = Vec::new();
    for _ in 0..2 {
        let at = game
            .map
            .tiles
            .values()
            .filter(|tile| game.rules.is_passable(tile) && !game.rules.is_water(tile))
            .map(|tile| tile.pos)
            .find(|&at| {
                game.cities
                    .values()
                    .all(|city| game.wdist(at, city.pos) >= 4)
            })
            .unwrap();
        others.push(game.found_city_for(0, at, None));
    }
    for (city, pop) in [(capital, 9), (others[0], 3), (others[1], 5)] {
        game.cities.get_mut(&city).unwrap().pop = pop;
    }
    for &city in &others {
        crate::game::install_test_district(&mut game, city, "encampment");
    }
    let expected = game.cities[&others[1]].pos;
    assert_eq!(game.commander_station(0, "general"), Some(expected));
    recruit(&mut game, "hannibal_barca");
    let unit = commander(&game, "hannibal_barca").unwrap();
    assert!(game.wdist(game.units[&unit].pos, expected) <= 1);
    assert_eq!(game.units[&unit].kind, "great_general");
    assert_eq!(game.unit_max_moves(unit), 4.0, "nothing from himself");
    game.players[0]
        .policies
        .insert(crate::name!("military_organization"));
    assert_eq!(game.unit_max_moves(unit), 6.0);
}

#[cfg(any())]
fn he_helps_who_starts_a_turn_beside_him_until_he_retires() {
    let (mut game, city, general) = recruited("hannibal_barca");
    let home = game.cities[&city].pos;
    let at = meadow(&mut game, home, 3);
    let far = game.wring(at, 4)[0];
    let swordsman = game.spawn_unit("swordsman", 0, at);
    let reading = |game: &Game| {
        let unit = &game.units[&swordsman];
        (
            game.unit_strength(unit, true),
            game.unit_max_moves(swordsman),
        )
    };
    game.relocate(general, far);
    let alone = reading(&game);
    game.relocate(general, at);
    let led = reading(&game);
    assert_eq!((led.0 - alone.0, led.1 - alone.1), (5.0, 1.0));

    game.units.get_mut(&general).unwrap().moves_left = 0.0;
    assert!(!game.can_retire_commander(0, general), "he is spent");
    let retire = Action::RetireGreatPerson { unit: general };
    assert!(game.apply(0, &retire).is_err());
    game.units.get_mut(&general).unwrap().moves_left = 1.0;
    assert!(game.legal_actions(0).contains(&retire));
    game.apply(0, &retire).unwrap();
    assert!(!game.units.contains_key(&general));
    assert!(game.great_commanders.is_empty());
    assert!(game.promotion_pending(swordsman));
    assert_eq!(reading(&game), alone);
}

#[cfg(any())]
fn his_deed_wants_somebody_beside_him() {
    let (mut game, city, general) = recruited("hannibal_barca");
    let home = game.cities[&city].pos;
    assert!(!game.can_retire_commander(0, general));
    assert!(game.commander_places(0, general).is_empty());
    let at = meadow(&mut game, home, 3);
    game.spawn_unit("builder", 0, at);
    assert!(game.commander_places(0, general).is_empty(), "no soldier");
    game.spawn_unit("warrior", 0, at);
    assert_eq!(game.commander_places(0, general), [at]);
}

/// Joan of Arc's `ActionRequiresPlayerRelicSlot`. She is recruited all the same.
#[cfg(any())]
fn joan_waits_for_a_place_for_her_relic() {
    let (mut game, _, joan) = recruited("joan_of_arc");
    let held = |game: &mut Game, relics: i64| {
        let counters = &mut game.players[0].counters;
        counters.insert("great_work:relic".to_string(), relics);
    };
    held(&mut game, 1);
    assert!(!game.can_retire_commander(0, joan), "the Palace is full");
    held(&mut game, 0);
    assert!(game.can_retire_commander(0, joan));
}

/// `CanRetreatWhenCaptured`.
#[cfg(any())]
fn he_goes_home_when_an_enemy_steps_on_his_tile() {
    let game = Game::new_full(2, 32, 20, 95_019, 250, 0, false);
    let (mut game, city) = offer_in(game, "hannibal_barca", &[]);
    for unit in game.player_unit_ids(0) {
        game.remove_unit(unit);
    }
    recruit(&mut game, "hannibal_barca");
    let general = commander(&game, "hannibal_barca").unwrap();
    let home = game.cities[&city].pos;
    let at = meadow(&mut game, home, 3);
    game.relocate(general, at);
    let beside = *game
        .nbrs(at)
        .iter()
        .find(|near| game.wdist(**near, home) == 3)
        .unwrap();
    let raider = game.spawn_unit("warrior", 1, beside);
    game.at_war.insert(pair(0, 1));
    game.current = 1;
    game.units.get_mut(&raider).unwrap().moves_left = 2.0;
    game.apply(
        1,
        &Action::MoveTo {
            unit: raider,
            to: at,
        },
    )
    .unwrap();
    assert_eq!(game.units[&general].owner, 0);
    assert_ne!(game.units[&general].pos, at);
    let stands = game.great_commanders[0].pos;
    assert_eq!(stands, game.units[&general].pos);
}

#[cfg(any())]
fn a_save_keeps_who_he_is_and_a_rival_out_of_sight_sees_no_general() {
    let game = Game::new_full(2, 32, 20, 95_019, 250, 0, false);
    let (mut game, _) = offer_in(game, "hannibal_barca", &[]);
    recruit(&mut game, "hannibal_barca");
    let unit = commander(&game, "hannibal_barca").unwrap();
    let loaded: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    assert_eq!(
        loaded.commander_person(unit),
        Some(Name::new("hannibal_barca"))
    );
    assert_eq!(game.player_decision_view(0).great_commanders.len(), 1);
    assert!(game.player_decision_view(1).great_commanders.is_empty());
}

/// An Admiral who needs a tile without a soldier is only kept from it by a ship.
#[cfg(any())]
fn only_a_ship_keeps_an_admiral_from_retiring() {
    let (mut game, city, _) = recruited("themistocles");
    let home = game.cities[&city].pos;
    let sea = meadow(&mut game, home, 4);
    game.map.tiles.get_mut(&sea).unwrap().terrain = crate::name!("coast");
    game.board_written();
    let admiral = game.rules.great_people["themistocles"].clone();
    assert!(game.retires_at(0, &admiral, sea));
    let warrior = game.spawn_test_unit("warrior", 0, sea);
    assert!(game.retires_at(0, &admiral, sea));
    game.remove_unit(warrior);
    game.spawn_test_unit("galley", 0, sea);
    assert!(!game.retires_at(0, &admiral, sea));
}

/// With every tile about their port taken, a new Admiral starts on the nearest free water.
#[cfg(any())]
fn a_new_admiral_joins_no_other_civilian() {
    let game = Game::new_full(1, 32, 20, 95_019, 250, 0, false);
    let (mut game, city) = offer_in(game, "themistocles", &[]);
    for unit in game.player_unit_ids(0) {
        game.remove_unit(unit);
    }
    let home = game.cities[&city].pos;
    for near in game.wdisk(home, 4) {
        let tile = game.map.tiles.get_mut(&near).unwrap();
        tile.terrain = crate::name!("coast");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
    }
    game.map.tiles.get_mut(&home).unwrap().terrain = crate::name!("grassland");
    game.board_written();
    for near in game.wdisk(home, 1) {
        game.spawn_test_unit("builder", 0, near);
    }
    recruit(&mut game, "themistocles");
    let admiral = commander(&game, "themistocles").unwrap();
    let at = game.units[&admiral].pos;
    assert_eq!(game.unit_ids_at(at), [admiral]);
    assert_eq!(game.wdist(home, at), 2);
}
