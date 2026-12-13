//! Check that the Tourism lens and pressure use the same eligible sources.
use super::*;

fn capital() -> (Game, u32) {
    let mut game = Game::new_full(2, 24, 16, 91_804, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|id| game.units[id].kind == "settler")
        .unwrap();
    let city = game.found_city_for(0, game.units[&settler].pos, None);
    game.remove_unit(settler);
    (game, city)
}

#[test]
fn palace_and_monument_culture_do_not_send_tourists_abroad() {
    let (mut game, city) = capital();
    let palace = game.city_yields(city).culture;
    assert!(palace > 0.0);
    assert_eq!(game.tourism_per_turn(0), 0.0);
    game.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("monument"));
    assert!(game.city_yields(city).culture > palace);
    game.players[0].culture_lifetime = 300.0;
    assert_eq!(game.domestic_tourists(0), 3);
    game.record_contact(0, 1);
    for flight in [false, true] {
        if flight {
            game.players[0].techs.insert(crate::name!("flight"));
        }
        let (total, studio) = game.tourism_components_per_turn(0);
        assert_eq!((total, studio), (0.0, 0.0));
        assert!(game.tourism_by_tile(0).is_empty());
        game.add_passive_tourism(0, total, 0.0, studio, 0.0);
        assert_eq!(game.tourism_pressure_against(0, 1), 0.0);
    }
}

#[test]
fn the_palace_counts_its_housed_writing_once_and_preserves_the_host_reading() {
    let (mut game, city) = capital();
    let pos = game.cities[&city].pos;
    game.grant_great_work(0, "writing", 1, "Homer");
    assert_eq!(game.tourism_per_turn(0), 2.0);
    game.players[0].techs.insert(crate::name!("printing"));
    assert_eq!(game.tourism_by_tile(0), BTreeMap::from([(pos, 4.0)]));
    assert_eq!(game.tourism_per_turn(0), 4.0);
    std::sync::Arc::make_mut(&mut game.observed_tourism_per_turn).insert(0, 11.0);
    assert_eq!(game.tourism_per_turn(0), 11.0);
    assert_eq!(game.tourism_per_turn_model(0), 4.0);
    assert_eq!(game.tourism_by_tile(0), BTreeMap::from([(pos, 4.0)]));
}
