//! Lengths, thresholds and prices that scale with the game speed the way the
//! game scales them: most as costs do, none by an estimate.

use super::{Game, GameOptions, GameSpeed, DELEGATION_GOLD, EMBASSY_GOLD};

const SPEEDS: [GameSpeed; 7] = [
    GameSpeed::Online,
    GameSpeed::Quick,
    GameSpeed::Standard,
    GameSpeed::Epic,
    GameSpeed::Marathon,
    GameSpeed::Ultramarathon,
    GameSpeed::SuperUltramarathon,
];

fn table() -> Game {
    Game::new_full(2, 30, 18, 90_417, 300, 0, false)
}

#[test]
fn an_era_lasts_and_warns_as_long_as_the_speed_says() {
    // The last two are eras of about 500 and about 1000 turns.
    let bounds = [
        (20, 30),
        (26, 40),
        (40, 60),
        (60, 90),
        (120, 180),
        (500, 750),
        (1000, 1500),
    ];
    for (speed, (shortest, longest)) in SPEEDS.into_iter().zip(bounds) {
        let mut game = table();
        game.game_speed = speed;
        game.world_era = 2;
        game.world_era_since = 100;
        // Nobody is ahead: only the longest era ends.
        game.turn = 100 + longest - 11;
        assert_eq!(game.era_warning_end(), None, "{speed:?}");
        game.turn += 1;
        assert_eq!(game.era_warning_end(), Some(100 + longest), "{speed:?}");
        // Everybody is: the shortest does.
        for player in game.players.iter_mut() {
            player.techs.insert(crate::name!("telecommunications"));
        }
        game.turn = 100 + shortest - 11;
        assert_eq!(game.era_warning_end(), None, "{speed:?}");
        game.turn += 1;
        assert_eq!(game.era_warning_end(), Some(100 + shortest), "{speed:?}");
    }
}

#[test]
fn alliance_levels_ask_the_scaled_points() {
    // XP over the four it counts for each point: 320 and 960 at Standard.
    let asked = [
        (40.0, 120.0),
        (53.5, 160.75),
        (80.0, 240.0),
        (120.0, 360.0),
        (240.0, 720.0),
        (1000.0, 3000.0),
        (2000.0, 6000.0),
    ];
    for (speed, (two, three)) in SPEEDS.into_iter().zip(asked) {
        let mut game = table();
        game.game_speed = speed;
        for (points, level) in [
            (0.0, 1),
            (two - 0.25, 1),
            (two, 2),
            (three - 0.25, 2),
            (three, 3),
        ] {
            assert_eq!(game.alliance_level(points), level, "{speed:?} {points}");
        }
    }
}

#[test]
fn missions_cost_the_scaled_price_in_fives() {
    let prices = [
        (10.0, 25.0),
        (15.0, 30.0),
        (25.0, 50.0),
        (35.0, 75.0),
        (75.0, 150.0),
        (310.0, 625.0),
        (625.0, 1250.0),
    ];
    for (speed, (delegation, embassy)) in SPEEDS.into_iter().zip(prices) {
        let mut game = table();
        game.game_speed = speed;
        assert_eq!(game.diplomatic_mission_gold(DELEGATION_GOLD), delegation);
        assert_eq!(game.diplomatic_mission_gold(EMBASSY_GOLD), embassy);
    }
}

#[test]
fn civilizations_open_with_the_start_eras_treasury() {
    for (speed, era, gold, faith, points) in [
        ("online", 0, 5.0, 0.0, 0),
        ("standard", 0, 10.0, 0.0, 0),
        ("marathon", 0, 30.0, 0.0, 0),
        // The Industrial era.
        ("online", 4, 180.0, 200.0, 4),
    ] {
        let game = Game::new_with(GameOptions {
            speed: speed.to_string(),
            start_era: era,
            ..GameOptions::new(2, 30, 18, 517, 300, 1)
        });
        for player in game.players.iter() {
            let expected = if player.is_major() {
                (gold, faith, points)
            } else {
                (0.0, 0.0, 0)
            };
            let opens_with = (player.gold, player.faith, player.dvp);
            assert_eq!(opens_with, expected, "{speed} {era}");
        }
    }
}
