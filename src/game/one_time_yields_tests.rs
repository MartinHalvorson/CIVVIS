//! What a tribal village, a Barbarian camp and a kill pay at each game speed.
//! The Online figures are ones logged live games were paid.

use super::*;
use crate::setup::GameSpeed;

fn game_at(speed: GameSpeed) -> (Game, u32) {
    let mut game = Game::new_full(2, 24, 16, 91_880, 200, 0, false);
    game.game_speed = speed;
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.found_city_for(0, game.units[&settler].pos, None);
    let warrior = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "warrior")
        .unwrap();
    (game, warrior)
}

#[cfg(any())]
fn a_village_pays_gold_faith_and_resources_by_game_speed_and_favor_in_full() {
    for (speed, amount, want) in [
        (GameSpeed::Standard, 75.0, 75.0),
        (GameSpeed::Online, 40.0, 20.0),
        (GameSpeed::Online, 75.0, 37.0),
        (GameSpeed::Online, 120.0, 60.0),
    ] {
        let (mut game, warrior) = game_at(speed);
        let at = game.units[&warrior].pos;
        for kind in ["gold", "faith", "favor"] {
            let seat = &game.players[0];
            let before = [seat.gold, seat.faith, seat.diplomatic_favor];
            let reward = BTreeMap::from([(kind.to_string(), amount)]);
            game.grant_goody_reward(0, Some(warrior), at, &reward);
            let seat = &game.players[0];
            let paid = [
                seat.gold - before[0],
                seat.faith - before[1],
                seat.diplomatic_favor - before[2],
            ];
            let expected = match kind {
                "gold" => [want, 0.0, 0.0],
                "faith" => [0.0, want, 0.0],
                _ => [0.0, 0.0, amount],
            };
            assert_eq!(paid, expected, "{amount} {kind} at {speed:?}");
        }
    }

    let (mut game, warrior) = game_at(GameSpeed::Online);
    let at = game.units[&warrior].pos;
    game.players[0].techs.insert(crate::name!("bronze_working"));
    let held = |game: &Game| game.players[0].strategic_resources.values().sum::<f64>();
    let before = held(&game);
    let reward = BTreeMap::from([("strategic_resources".to_string(), 20.0)]);
    game.grant_goody_reward(0, Some(warrior), at, &reward);
    assert_eq!(held(&game) - before, 10.0);
}

#[cfg(any())]
fn a_camp_pays_the_logged_gold_at_every_difficulty() {
    for (difficulty, online, standard) in [
        ("prince", 25.0, 50.0),
        ("king", 22.0, 45.0),
        ("emperor", 20.0, 40.0),
        ("immortal", 17.0, 35.0),
        ("deity", 15.0, 30.0),
    ] {
        for (speed, want) in [(GameSpeed::Online, online), (GameSpeed::Standard, standard)] {
            let (mut game, warrior) = game_at(speed);
            game.difficulty = difficulty.to_string();
            game.human_seats.insert(0);
            let at = game.units[&warrior].pos;
            game.barb_camps.insert(at, game.turn);
            let before = game.players[0].gold;
            assert!(game.clear_barbarian_camp(warrior, at, false));
            assert_eq!(
                game.players[0].gold - before,
                want,
                "{difficulty} at {speed:?}"
            );
        }
    }
}

#[cfg(any())]
fn a_kill_pays_half_the_strength_the_host_shows_for_the_dead_unit() {
    let (mut game, warrior) = game_at(GameSpeed::Online);
    let killer = game.units[&warrior].clone();
    game.players[0]
        .policies
        .insert(crate::name!("native_conquest"));
    for node in ["cartography", "ballistics", "replaceable_parts"] {
        game.players[0].techs.insert(Name::new(node));
    }
    for (kind, formation, strength, paid) in [
        ("warrior", 0, 20.0, 5.0),
        ("galley", 0, 30.0, 7.0),
        ("man_at_arms", 0, 45.0, 11.0),
        ("knight", 1, 60.0, 15.0),
        ("knight", 2, 67.0, 16.0),
    ] {
        let mut dead = killer.clone();
        dead.owner = 1;
        dead.kind = Name::new(kind);
        dead.formation = formation;
        dead.host_embarked = Some((dead.pos, false));
        assert_eq!(game.strength_a_kill_pays_on(&dead), strength, "{kind}");
        let before = game.players[0].gold;
        game.kill_rewards(&killer, &dead);
        assert_eq!(game.players[0].gold - before, paid, "{kind} {formation}");
    }

    // A land unit killed at sea counts its embarked strength.
    let mut dead = killer.clone();
    dead.owner = 1;
    dead.kind = crate::name!("knight");
    dead.host_embarked = Some((dead.pos, true));
    assert_eq!(game.strength_a_kill_pays_on(&dead), 10.0);
}
