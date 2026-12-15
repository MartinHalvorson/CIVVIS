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

#[cfg(any())]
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

#[cfg(any())]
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

#[cfg(any())]
fn wonder_tourism_counts_personal_eras_from_each_unlock() {
    let (mut game, city) = capital();
    let ring = game.nbrs(game.cities[&city].pos);
    let (oracle, petra) = (ring[0], ring[1]);
    let wonders = &mut game.cities.get_mut(&city).unwrap().wonders;
    wonders.insert(crate::name!("oracle"), oracle);
    wonders.insert(crate::name!("petra"), petra);
    game.players[0].civics.insert(crate::name!("mysticism"));
    game.players[0].techs.insert(crate::name!("mathematics"));
    // The Oracle unlocks in the Ancient Era and Petra in the Classical.
    // A late build and a rival's progress leave those eras unchanged.
    game.world_era = 5;
    game.players[1].techs.insert(crate::name!("flight"));
    let check = |game: &Game, ancient: f64, classical: f64| {
        assert_eq!(
            game.tourism_by_tile(0),
            BTreeMap::from([(oracle, ancient), (petra, classical)])
        );
        assert_eq!(game.tourism_per_turn_model(0), ancient + classical);
    };
    check(&game, 3.0, 2.0);
    game.players[0].civics.insert(crate::name!("feudalism"));
    check(&game, 4.0, 3.0);
    game.players[0].techs.insert(crate::name!("printing"));
    check(&game, 5.0, 4.0);
    assert_eq!(game.tourism_per_turn_model(1), 0.0);
}

#[cfg(any())]
fn acquired_wonders_keep_the_base_and_use_the_new_owners_starting_era_floor() {
    let (mut game, city) = capital();
    let ring = game.nbrs(game.cities[&city].pos);
    let (oracle, taj_mahal) = (ring[0], ring[1]);
    let wonders = &mut game.cities.get_mut(&city).unwrap().wonders;
    wonders.insert(crate::name!("oracle"), oracle);
    wonders.insert(crate::name!("taj_mahal"), taj_mahal);
    game.start_era = 2;
    game.players[0]
        .civics
        .insert(crate::name!("natural_history"));
    assert_eq!(game.tourism_per_turn_model(0), 9.0);
    game.cities.get_mut(&city).unwrap().owner = 1;
    assert_eq!(game.tourism_per_turn_model(0), 0.0);
    assert_eq!(game.tourism_per_turn_model(1), 6.0);
    assert_eq!(
        game.tourism_by_tile(1),
        BTreeMap::from([(oracle, 4.0), (taj_mahal, 2.0)])
    );
}
