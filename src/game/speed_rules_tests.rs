//! Rules every game speed keeps the same way, at the amounts it scales them to.

use super::*;
use crate::setup::GameSpeed;

const SPEEDS: [GameSpeed; 7] = [
    GameSpeed::Online,
    GameSpeed::Quick,
    GameSpeed::Standard,
    GameSpeed::Epic,
    GameSpeed::Marathon,
    GameSpeed::Ultramarathon,
    GameSpeed::SuperUltramarathon,
];

fn capital(speed: GameSpeed) -> (Game, u32) {
    let mut game = Game::new_full(2, 44, 26, 11, 200, 0, false);
    game.game_speed = speed;
    for tile in game.map.tiles.values_mut() {
        tile.terrain = "grassland".into();
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
    }
    let city = game.found_city_for(0, hex::offset_to_axial(10, 10), None);
    (game, city)
}

/// `AdjustForGameSpeed` cuts a cost to a whole number. Recorded Online games
/// ask 32 Production for a Granary and 97 for a Workshop, and sell them for 130
/// and 390 Gold, which is four times the cost before the cut.
#[test]
fn a_building_costs_whole_production_and_sells_from_the_uncut_cost() {
    let (mut game, city) = capital(GameSpeed::Online);
    game.players[0].techs.insert(crate::name!("pottery"));
    for (building, production, gold) in [("granary", 32.0, 130.0), ("workshop", 97.0, 390.0)] {
        let item = Item::Building {
            building: Name::new(building),
        };
        assert_eq!(game.item_cost_for_city(0, city, &item), production);
        assert_eq!(
            Game::round_purchase_cost(game.building_price_basis(0, city, &item) * 4.0),
            gold,
            "{building}"
        );
    }
    assert_eq!(
        game.building_gold_purchase_cost(0, city, "granary"),
        Some(130.0)
    );
    for speed in SPEEDS {
        game.game_speed = speed;
        for building in game.rules.buildings.keys() {
            let item = Item::Building {
                building: *building,
            };
            let cost = game.item_cost(&item);
            assert_eq!(cost, cost.floor(), "{building} at {speed:?}");
        }
    }
}

/// `RandomEvents.Duration` 5 and 10, on the cost scale.
#[test]
fn a_drought_runs_by_the_speed() {
    let turns = SPEEDS.map(|speed| {
        let (game, _) = capital(speed);
        (game.drought_turns(5), game.drought_turns(10))
    });
    let shipped = [(2, 5), (3, 6), (5, 10), (7, 15), (15, 30)];
    assert_eq!(turns[..5], shipped);
    assert_eq!(turns[5..], [(50, 100), (100, 200)]);
}

/// The World Congress opens as the world turns Medieval, its vote lasts one
/// round, and the next one comes 30 turns later by the speed's own scale.
#[test]
fn the_congress_keeps_one_calendar_at_every_speed() {
    for speed in SPEEDS {
        let (mut game, _) = capital(speed);
        game.found_city_for(1, hex::offset_to_axial(30, 12), None);
        game.world_era = 1;
        game.turn = 40;
        game.process_congress();
        assert!(game.congress.is_none(), "{speed:?} opened too soon");
        game.turn = 47;
        game.world_era = 2;
        game.world_era_since = 47;
        game.process_congress();
        let session = game.congress.as_ref().expect("Medieval opens it");
        assert_eq!((session.convened, session.closes), (47, 48), "{speed:?}");
        let next = 47 + game.standard_duration(30);
        game.turn = 48;
        game.process_congress();
        assert!(game.congress.is_none(), "{speed:?} is still voting");
        game.turn = next - 1;
        game.process_congress();
        assert!(game.congress.is_none(), "{speed:?} opened early");
        game.turn = next;
        game.process_congress();
        assert_eq!(game.congress.as_ref().map(|s| s.convened), Some(next));
    }
}

/// `WC_RES_SOVEREIGNTY` names a last era and no speed, and the Diplomatic
/// Victory's own resolution needs that victory to be on.
#[test]
fn the_ballot_does_not_depend_on_the_speed() {
    for speed in SPEEDS {
        let (mut game, _) = capital(speed);
        let offered = |game: &Game| {
            game.regular_congress_candidates()
                .iter()
                .any(|resolution| resolution.id == "sovereignty")
        };
        game.world_era = 5;
        assert!(offered(&game), "{speed:?}");
        game.world_era = 6;
        assert!(!offered(&game), "{speed:?}");
        for on in [true, false] {
            game.victory_conditions.diplomatic = on;
            game.congress = None;
            game.convene_congress();
            let voted = game.congress.as_ref().is_some_and(|session| {
                session
                    .resolutions
                    .iter()
                    .any(|resolution| resolution.id == "world_leader")
            });
            assert_eq!(voted, on, "{speed:?}");
        }
    }
}

/// `ESPIONAGE_NEUTRALIZE_GOVERNOR_BASE_TURNS` 6 is 3 at Online. The Governor
/// loses his seat, cannot be sent anywhere until then, and has to establish
/// again.
#[test]
fn a_neutralized_governor_has_to_be_sent_back() {
    let (mut game, city) = capital(GameSpeed::Online);
    game.turn = 40;
    game.players[0].governor_roster.insert(
        "pingala".to_string(),
        GovernorState {
            city: None,
            assigned_turn: 0,
            disabled_until: 43,
            promotions: BTreeSet::new(),
        },
    );
    let send = Action::ReassignGovernor {
        governor: crate::name!("pingala"),
        city,
    };
    assert!(!game.legal_actions(0).contains(&send));
    assert!(game.do_reassign_governor(0, "pingala", city).is_err());
    game.turn = 43;
    assert!(game.legal_actions(0).contains(&send));
    game.do_reassign_governor(0, "pingala", city).unwrap();
    assert_eq!(game.players[0].governor_roster["pingala"].assigned_turn, 43);
    assert!(!game.governor_established(0, "pingala"));
}
