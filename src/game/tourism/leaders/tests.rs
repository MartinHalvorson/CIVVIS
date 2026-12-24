use super::*;

const HOME: Pos = (6, 6);

/// A `civ` with a Capital in the middle of open grassland, and a rival it has
/// met.
fn board(civ: &str) -> (Game, u32) {
    let mut game = Game::new_full(2, 40, 20, 591_107, 250, 0, false);
    for id in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(id);
    }
    game.map.clear_rivers();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.improvement = None;
        tile.resource = None;
        tile.owner_city = None;
    }
    for player in game.players.iter_mut() {
        player.civ = "Rome".into();
    }
    game.players[0].civ = civ.into();
    let id = game.found_city_for(0, HOME, None);
    game.record_contact(0, 1);
    (game, id)
}

fn led_by(game: &mut Game, leader: &str) {
    Arc::make_mut(&mut game.observed_leader_types).insert(0, leader.into());
}

fn reported(game: &mut Game, tourism: f64) {
    Arc::make_mut(&mut game.observed_tourism_per_turn).insert(0, tourism);
}

fn tokugawa(techs: &[&str]) -> (Game, u32) {
    let (mut game, id) = board("Japan");
    led_by(&mut game, "LEADER_TOKUGAWA");
    for tech in techs {
        game.players[0].techs.insert(Name::new(tech));
    }
    (game, id)
}

fn wonder(game: &mut Game, id: u32, name: &str, at: Pos) {
    game.cities
        .get_mut(&id)
        .unwrap()
        .wonders
        .insert(Name::new(name), at);
}

#[cfg(any())]
fn france_gets_double_from_a_wonder_of_any_era() {
    let of = |civ: &str| {
        let (mut game, id) = board(civ);
        wonder(&mut game, id, "pyramids", (7, 6));
        let ancient = game.tourism_per_turn(0);
        game.players[0].techs.insert(crate::name!("computers"));
        (ancient, game.tourism_by_tile(0))
    };
    let (rome, rome_later) = of("Rome");
    let (france, france_later) = of("France");
    assert!(rome >= 2.0);
    assert_eq!(france, 2.0 * rome);
    // The points for later eras double as well, all on the Wonder's own tile.
    assert_eq!(rome_later.keys().collect::<Vec<_>>(), [&(7, 6)]);
    assert_eq!(france_later[&(7, 6)], 2.0 * rome_later[&(7, 6)]);
    assert!(rome_later[&(7, 6)] > rome);
}

#[cfg(any())]
fn tokugawa_is_paid_for_every_district_within_six_tiles_of_the_capital() {
    let (mut game, id) = tokugawa(&["flight"]);
    // The Capital's own City Center.
    assert_eq!(game.tourism_by_tile(0), BTreeMap::from([(HOME, 1.0)]));
    let (campus, pyramids) = ((7, 6), (5, 6));
    game.cities
        .get_mut(&id)
        .unwrap()
        .districts
        .insert(crate::name!("campus"), campus);
    game.map.tiles.get_mut(&campus).unwrap().pillaged = true;
    let without = game.tourism_per_turn(0);
    assert_eq!(without, 2.0, "a pillaged Campus pays like any other");
    wonder(&mut game, id, "pyramids", pyramids);
    let by_tile = game.tourism_by_tile(0);
    let (mut rome, _) = board("Rome");
    rome.players[0].techs.insert(crate::name!("flight"));
    wonder(&mut rome, id, "pyramids", pyramids);
    assert_eq!(by_tile[&pyramids], rome.tourism_per_turn(0) + 1.0);

    // A second city six tiles out counts, one seven tiles out does not.
    for (distance, paid) in [(6, 1.0), (7, 0.0)] {
        let mut game = game.clone();
        let before = game.tourism_per_turn(0);
        let at = (HOME.0 + distance, HOME.1);
        assert_eq!(game.wdist(HOME, at), distance);
        game.found_city_for(0, at, None);
        assert_eq!(game.tourism_per_turn(0) - before, paid, "{distance} tiles");
    }
}

/// civvis-t12-20261222T141223Z, Castles known from turn 65: the host's Tourism
/// ran 2, 4 and then 6 over ours as a first, second and third Wonder stood
/// beside a City Center.
#[cfg(any())]
fn ludwigs_culture_adjacency_is_tourism_too_once_he_has_castles() {
    let (mut game, id) = board("Germany");
    let (bath, stonehenge) = ((7, 6), (9, 6));
    wonder(&mut game, id, "great_bath", bath);
    wonder(&mut game, id, "stonehenge", stonehenge);
    game.players[0].techs.insert(crate::name!("castles"));
    let frederick = game.tourism_by_tile(0);
    led_by(&mut game, "LEADER_LUDWIG");
    let mut ludwig = game.tourism_by_tile(0);
    assert_eq!(ludwig[&bath], frederick[&bath] + 2.0);
    ludwig.insert(bath, frederick[&bath]);
    assert_eq!(ludwig, frederick, "Stonehenge has no district beside it");

    // A Theater Square's own Culture adjacency is paid again as well.
    let theater = (8, 6);
    game.map.tiles.get_mut(&bath).unwrap().wonder = Some(crate::name!("great_bath"));
    let tile = game.map.tiles.get_mut(&theater).unwrap();
    tile.district = Some(crate::name!("theater_square"));
    tile.owner_city = Some(id);
    let districts = &mut game.cities.get_mut(&id).unwrap().districts;
    districts.insert(crate::name!("theater_square"), theater);
    let adjacency = game
        .district_yields(crate::name!("theater_square"), theater)
        .culture;
    let by_tile = game.tourism_by_tile(0);
    assert!(adjacency > 0.0);
    assert_eq!(by_tile[&theater], adjacency);
    assert_eq!(by_tile[&stonehenge], frederick[&stonehenge] + 2.0);

    game.players[0].techs.remove(&crate::name!("castles"));
    assert_eq!(game.tourism_by_tile(0).get(&theater), None);
}

#[cfg(any())]
fn only_tokugawa_himself_and_only_with_flight() {
    let (early, _) = tokugawa(&[]);
    assert_eq!(early.tourism_per_turn(0), 0.0);
    let (mut hojo, _) = tokugawa(&["flight"]);
    led_by(&mut hojo, "LEADER_HOJO");
    assert_eq!(hojo.tourism_per_turn(0), 0.0);
    Arc::make_mut(&mut hojo.observed_leader_types).clear();
    assert_eq!(hojo.tourism_per_turn(0), 0.0);
}

#[cfg(any())]
fn a_trade_route_abroad_adds_nothing_to_tokugawas_tourism() {
    let (mut game, id) = tokugawa(&[]);
    let there = game.found_city_for(1, (20, 6), None);
    let without = game.international_tourism_multiplier(0, 1, false);
    game.routes.push(TradeRoute {
        owner: 0,
        origin: id,
        dest: there,
        ends: game.turn + 20,
    });
    assert!(game.has_tourism_trade_route(0, 1));
    assert_eq!(game.international_tourism_multiplier(0, 1, false), without);
    Arc::make_mut(&mut game.observed_leader_types).clear();
    assert_eq!(
        game.international_tourism_multiplier(0, 1, false),
        without + 0.25
    );
}

#[cfg(any())]
fn canada_gets_a_favor_for_every_whole_hundred_tourism() {
    // The steps of a logged Canadian game.
    let (mut game, _) = board("Canada");
    for (tourism, favor) in [
        (73.0, 0.0),
        (106.0, 1.0),
        (200.0, 2.0),
        (330.0, 3.0),
        (509.0, 5.0),
        (727.0, 7.0),
    ] {
        reported(&mut game, tourism);
        assert_eq!(game.tourism_favor(0), favor, "{tourism} Tourism");
    }
    let (mut rome, _) = board("Rome");
    reported(&mut rome, 727.0);
    assert_eq!(rome.tourism_favor(0), 0.0);
}

#[cfg(any())]
fn canadas_favor_is_paid_at_the_end_of_the_turn() {
    let paid = |tourism: f64| {
        let (mut game, _) = board("Canada");
        reported(&mut game, tourism);
        let before = game.players[0].diplomatic_favor;
        game.process_diplomacy(0);
        game.players[0].diplomatic_favor - before
    };
    assert_eq!(paid(250.0) - paid(0.0), 2.0);
}
