//! What a city can train and buy, and where the new unit first stands
//! (docs/FIDELITY.md, "Where a new unit starts").
use super::*;

const CENTER: Pos = (12, 8);
/// Two tiles east of the Center, across dry land.
const HARBOR: Pos = (14, 8);

/// Two tiles north-west of the Center.
const ENCAMPMENT: Pos = (12, 6);

/// Dry land with one city of player 0's at [`CENTER`], who can train what the
/// tests ask for.
fn world() -> (Game, u32) {
    let mut game = Game::new_full(2, 26, 16, 914_358_102, 300, 0, false);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    let city = game.place_city(0, CENTER, None);
    game.cities.get_mut(&city).unwrap().pop = 5;
    for tech in ["sailing", "archery", "masonry"] {
        game.players[0].techs.insert(Name::new(tech));
    }
    game.players[0].civics.insert(crate::name!("foreign_trade"));
    game.players[0].gold = 100_000.0;
    std::sync::Arc::make_mut(&mut game.observed_trade_capacity).insert(0, 9);
    (game, city)
}

fn flood(game: &mut Game, positions: &[Pos]) {
    for pos in positions {
        game.map.tiles.get_mut(pos).unwrap().terrain = crate::name!("coast");
    }
}

fn build(game: &mut Game, city: u32, district: &str, pos: Pos) {
    let district = Name::new(district);
    let tile = game.map.tiles.get_mut(&pos).unwrap();
    tile.owner_city = Some(city);
    tile.district = Some(district);
    let city = game.cities.get_mut(&city).unwrap();
    city.districts.insert(district, pos);
}

fn build_harbor(game: &mut Game, city: u32, pos: Pos) {
    flood(game, &[pos]);
    build(game, city, "harbor", pos);
}

fn pillage(game: &mut Game, pos: Pos) {
    game.map.tiles.get_mut(&pos).unwrap().pillaged = true;
}

fn unit(kind: &str) -> Item {
    Item::Unit {
        unit: Name::new(kind),
    }
}

/// Whether the city can train a `kind`, on which one item, the kept menu and the actions
/// agree. The copy drops what earlier questions kept: these tests edit the board directly.
fn trains(game: &Game, city: u32, kind: &str) -> bool {
    let game = game.clone();
    let trains = game.can_produce(0, city, &unit(kind));
    assert_eq!(
        game.producible_items(0, city).contains(&unit(kind)),
        trains,
        "the menu on a {kind}"
    );
    let item = unit(kind);
    assert_eq!(
        game.legal_actions(0)
            .contains(&Action::Produce { city, item }),
        trains,
        "the actions on a {kind}"
    );
    trains
}

/// Whether the city can buy a `kind`, on which the price, the actions and the purchase
/// agree.
fn sells(game: &Game, city: u32, kind: &str) -> bool {
    let mut game = game.clone();
    let sells = game.unit_purchase_cost(0, city, kind, "gold").is_some();
    let purchase = Action::Buy {
        city,
        unit: Name::new(kind),
        formation: 0,
        currency: "gold".into(),
    };
    assert_eq!(
        game.legal_actions(0).contains(&purchase),
        sells,
        "the actions on a {kind}"
    );
    assert_eq!(game.apply(0, &purchase).is_ok(), sells, "buying a {kind}");
    sells
}

fn train(game: &mut Game, city: u32, kind: &str) -> Pos {
    let before = game.player_unit_ids(0);
    assert!(game.complete_item(0, city, &unit(kind)));
    let new: Vec<u32> = game
        .player_unit_ids(0)
        .into_iter()
        .filter(|unit| !before.contains(unit))
        .collect();
    assert_eq!(new.len(), 1);
    game.units[&new[0]].pos
}

#[cfg(any())]
fn an_inland_city_builds_ships_while_its_harbor_works() {
    let (mut game, city) = world();
    assert!(!trains(&game, city, "galley") && !sells(&game, city, "galley"));
    build_harbor(&mut game, city, HARBOR);
    assert!(trains(&game, city, "galley") && sells(&game, city, "galley"));
    assert_eq!(train(&mut game, city, "galley"), HARBOR);

    pillage(&mut game, HARBOR);
    assert!(!trains(&game, city, "galley") && !sells(&game, city, "galley"));
}

#[cfg(any())]
fn a_city_on_the_water_launches_from_its_center_past_the_garrison() {
    let (mut game, city) = world();
    flood(&mut game, &[(13, 8), (13, 7)]);
    game.spawn_unit("warrior", 0, CENTER);
    assert!(trains(&game, city, "galley") && sells(&game, city, "galley"));
    assert_eq!(train(&mut game, city, "galley"), CENTER);
    // The berth is taken: none can be bought, and the next one built lies beside it.
    assert!(trains(&game, city, "galley") && !sells(&game, city, "galley"));
    let second = train(&mut game, city, "galley");
    assert!([(13, 8), (13, 7)].contains(&second), "{second:?}");
}

#[cfg(any())]
fn a_harbor_comes_before_a_center_on_the_water() {
    let (mut game, city) = world();
    flood(&mut game, &[(13, 8), (15, 8)]);
    build_harbor(&mut game, city, HARBOR);
    assert_eq!(train(&mut game, city, "galley"), HARBOR);
    assert_eq!(train(&mut game, city, "galley"), CENTER);
    assert!(!sells(&game, city, "galley"), "both berths are taken");
    assert!([(13, 8), (15, 8)].contains(&train(&mut game, city, "galley")));

    let (mut game, city) = world();
    flood(&mut game, &[(13, 8)]);
    build_harbor(&mut game, city, HARBOR);
    pillage(&mut game, HARBOR);
    assert_eq!(train(&mut game, city, "galley"), CENTER);
}

#[cfg(any())]
fn soldiers_start_in_the_encampment_and_then_in_the_center() {
    let (mut game, city) = world();
    build(&mut game, city, "encampment", ENCAMPMENT);
    // Not a soldier: an engine of war and a Settler start in the Center.
    assert_eq!(train(&mut game, city, "battering_ram"), CENTER);
    assert_eq!(train(&mut game, city, "settler"), CENTER);
    assert_eq!(train(&mut game, city, "archer"), ENCAMPMENT);
    assert!(sells(&game, city, "archer"), "the Center has room");
    assert_eq!(train(&mut game, city, "archer"), CENTER);
    assert!(!sells(&game, city, "archer"), "neither has room");
    // Built, not bought: it starts beside the Encampment.
    let third = train(&mut game, city, "archer");
    assert_eq!(game.wdist(third, ENCAMPMENT), 1, "{third:?}");

    let (mut game, city) = world();
    build(&mut game, city, "encampment", ENCAMPMENT);
    pillage(&mut game, ENCAMPMENT);
    assert_eq!(train(&mut game, city, "archer"), CENTER);
    assert!(!sells(&game, city, "archer"));
}

#[cfg(any())]
fn a_purchase_needs_room_for_its_kind_alone() {
    let (mut game, city) = world();
    let kinds = ["archer", "settler", "builder", "trader", "battering_ram"];
    let sold = |game: &Game| kinds.map(|kind| sells(game, city, kind));
    assert_eq!(sold(&game), [true; 5]);
    // A Trader shares a tile with anybody.
    game.spawn_unit("trader", 0, CENTER);
    assert_eq!(sold(&game), [true; 5]);
    game.spawn_unit("builder", 0, CENTER);
    assert_eq!(sold(&game), [true, false, false, true, true]);
    // So does a Great Person, whom the live board keeps apart from the units.
    let mut hosts = game.clone();
    for uid in hosts.units_at(CENTER) {
        hosts.remove_unit(uid);
    }
    hosts.great_person_plots.insert(CENTER, 0);
    assert_eq!(sold(&hosts), [true, false, false, true, true]);
    game.spawn_unit("warrior", 0, CENTER);
    assert_eq!(sold(&game), [false, false, false, true, true]);
    game.spawn_unit("medic", 0, CENTER);
    assert_eq!(sold(&game), [false, false, false, true, false]);
}

/// Someone else's Trader rests in our cities on its way. Of the units of others
/// it alone is in nobody's way.
#[cfg(any())]
fn a_foreign_trader_leaves_the_center_free() {
    let (mut game, city) = world();
    let kinds = ["archer", "settler", "builder", "trader", "battering_ram"];
    let sold = |game: &Game| kinds.map(|kind| sells(game, city, kind));
    game.spawn_unit("trader", 1, CENTER);
    assert_eq!(sold(&game), [true; 5]);
    assert_eq!(train(&mut game, city, "archer"), CENTER);
    assert_eq!(sold(&game), [false, true, true, true, true]);

    let (mut game, city) = world();
    game.spawn_unit("builder", 1, CENTER);
    assert!(!sells(&game, city, "archer"));
}

#[cfg(any())]
fn a_ruined_center_trains_through_its_districts_alone() {
    let (mut game, city) = world();
    flood(&mut game, &[(13, 8)]);
    game.cities.get_mut(&city).unwrap().center_pillaged = true;
    let kinds = [
        "archer",
        "galley",
        "settler",
        "builder",
        "trader",
        "battering_ram",
    ];
    let offers = |game: &Game| {
        kinds.map(|kind| {
            let trains = trains(game, city, kind);
            assert_eq!(sells(game, city, kind), trains, "{kind}");
            trains
        })
    };
    assert_eq!(offers(&game), [false; 6]);
    build(&mut game, city, "encampment", ENCAMPMENT);
    assert_eq!(offers(&game), [true, false, false, false, false, false]);
    build_harbor(&mut game, city, HARBOR);
    assert_eq!(offers(&game), [true, true, false, false, false, false]);

    // Nor does it sell religious units: 0 of 202 readings with a working Holy Site.
    let missionary = crate::name!("missionary");
    assert!(!game.purchase_slot_open(&game.cities[&city], missionary));
    game.cities.get_mut(&city).unwrap().center_pillaged = false;
    assert!(game.purchase_slot_open(&game.cities[&city], missionary));
    game.cities.get_mut(&city).unwrap().center_pillaged = true;

    // Contaminated as well: Builders come, though the ruin cannot be repaired yet.
    game.map.tiles.get_mut(&CENTER).unwrap().fallout_until = game.turn + 10;
    assert_eq!(offers(&game), [true, true, false, true, false, false]);
    assert_eq!(train(&mut game, city, "archer"), ENCAMPMENT);
    assert_eq!(train(&mut game, city, "galley"), HARBOR);
}

/// Production and Gold bring the same unit, for the same citizen, and it is counted alike.
#[cfg(any())]
fn a_bought_unit_is_like_a_trained_one() {
    let (mut game, city) = world();
    game.players[0].civics.insert(crate::name!("nationalism"));
    build(&mut game, city, "encampment", ENCAMPMENT);
    let academy = crate::name!("military_academy");
    game.cities.get_mut(&city).unwrap().buildings.push(academy);
    game.board_written();
    for (kind, formation) in [("builder", 0), ("settler", 0), ("archer", 0), ("archer", 1)] {
        let kind = Name::new(kind);
        let item = match formation {
            0 => Item::Unit { unit: kind },
            _ => Item::Formation {
                unit: kind,
                formation,
            },
        };
        let (mut trained, mut bought) = (game.clone(), game.clone());
        assert!(trained.complete_item(0, city, &item));
        let purchase = Action::Buy {
            city,
            unit: kind,
            formation,
            currency: "gold".into(),
        };
        bought.apply(0, &purchase).unwrap();
        let left = |game: &Game| {
            let units: Vec<&Unit> = game.units.values().collect();
            let counters = &game.players[0].counters;
            serde_json::to_value((units, &game.cities[&city], counters)).unwrap()
        };
        assert_eq!(left(&bought), left(&trained), "{item:?}");
    }
}
