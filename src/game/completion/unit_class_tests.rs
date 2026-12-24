//! Rules that hang off a unit's class tags (`TypeTags`): who is taught in a
//! training building, which ships the Venetian Arsenal copies, who sets up
//! before firing, and what a Tank and an Inquisitor have of their own.
use super::*;

fn capital() -> (Game, u32) {
    let mut game = Game::new_full(2, 24, 16, 95_018, 250, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .unwrap();
    let city = game.found_city_for(0, game.units[&settler].pos, None);
    (game, city)
}

/// The experience bonus a unit leaves a city with these buildings with.
fn taught(buildings: &[&str], kind: &str) -> f64 {
    let (mut game, city) = capital();
    install_test_district(&mut game, city, "encampment");
    for building in buildings {
        game.cities
            .get_mut(&city)
            .unwrap()
            .buildings
            .push(Name::new(building));
    }
    let center = game.cities[&city].pos;
    let unit = game.spawn_test_unit(kind, 0, center);
    game.units.get_mut(&unit).unwrap().xp_bonus_pct = 0.0;
    game.apply_training_district_effects(city, unit);
    game.units[&unit].xp_bonus_pct
}

#[cfg(any())]
fn training_buildings_teach_the_classes_on_their_lists() {
    // `ABILITY_BARRACKS_TRAINED_UNIT_XP`, `ABILITY_STABLE_TRAINED_UNIT_XP` and
    // `ABILITY_ARMORY_TRAINED_UNIT_XP`, in that order.
    for (kind, barracks, stable, armory) in [
        ("warrior", 25.0, 0.0, 25.0),
        ("spearman", 25.0, 0.0, 25.0),
        ("archer", 25.0, 0.0, 25.0),
        ("horseman", 0.0, 25.0, 25.0),
        ("knight", 0.0, 25.0, 25.0),
        ("catapult", 0.0, 25.0, 25.0),
        // Recon is on no list, and a Ranger is `CLASS_RANGED` as well.
        ("scout", 0.0, 0.0, 0.0),
        ("skirmisher", 0.0, 0.0, 0.0),
        ("spec_ops", 0.0, 0.0, 0.0),
        ("ranger", 25.0, 0.0, 25.0),
        // Ranged cavalry is on none; the Keshig is on the Ordu's.
        ("saka_horse_archer", 0.0, 0.0, 0.0),
        ("keshig", 0.0, 25.0, 25.0),
        ("giant_death_robot", 0.0, 0.0, 0.0),
        ("builder", 0.0, 0.0, 0.0),
    ] {
        assert_eq!(
            taught(&["barracks"], kind),
            barracks,
            "{kind} in a Barracks"
        );
        assert_eq!(taught(&["stable"], kind), stable, "{kind} in a Stable");
        assert_eq!(taught(&["armory"], kind), armory, "{kind} in an Armory");
    }
    for (kind, xp) in [("hetairoi", 25.0), ("catapult", 25.0), ("knight", 0.0)] {
        assert_eq!(taught(&["basilikoi_paides"], kind), xp, "{kind}");
    }
}

#[cfg(any())]
fn the_venetian_arsenal_copies_every_ship_but_a_raider() {
    let (mut game, city) = capital();
    let center = game.cities[&city].pos;
    let wonder = crate::name!("venetian_arsenal");
    assert!(!game.arsenal_copies(0, crate::name!("galley")));
    game.cities
        .get_mut(&city)
        .unwrap()
        .wonders
        .insert(wonder, center);
    for (kind, copied) in [
        ("galley", true),
        ("frigate", true),
        ("aircraft_carrier", true),
        ("privateer", false),
        ("submarine", false),
        ("nuclear_submarine", false),
        ("sea_dog", false),
        ("warrior", false),
    ] {
        assert_eq!(game.arsenal_copies(0, Name::new(kind)), copied, "{kind}");
        assert!(!game.arsenal_copies(1, Name::new(kind)), "{kind}");
    }
}

#[cfg(any())]
fn a_hwacha_sets_up_and_a_domrey_does_not() {
    let (mut game, city) = capital();
    let center = game.cities[&city].pos;
    for (kind, held) in [
        ("catapult", true),
        ("domrey", false),
        ("hwacha", true),
        ("field_cannon", false),
    ] {
        let unit = game.spawn_test_unit(kind, 0, center);
        let unit = &game.units[&unit];
        let spec = &game.rules.units[unit.kind];
        assert_eq!(
            spec.sets_up() && !game.siege_may_attack_after_moving(unit),
            held,
            "{kind}"
        );
    }
}

#[cfg(any())]
fn a_tank_starts_faster_on_open_ground() {
    let (mut game, city) = capital();
    let center = game.cities[&city].pos;
    let site = game.nbrs(center)[0];
    let mut moves = |kind: &str, hills: bool| {
        let tile = game.map.tiles.get_mut(&site).unwrap();
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.hills = hills;
        let unit = game.spawn_test_unit(kind, 0, site);
        let moves = game.unit_max_moves(unit);
        game.remove_unit(unit);
        moves
    };
    for (kind, open, hills) in [
        ("tank", 5.0, 4.0),
        ("modern_armor", 5.0, 4.0),
        ("heavy_chariot", 3.0, 2.0),
        ("cuirassier", 4.0, 4.0),
    ] {
        assert_eq!(moves(kind, false), open, "{kind} on open ground");
        assert_eq!(moves(kind, true), hills, "{kind} on hills");
    }
}

#[cfg(any())]
fn an_inquisitor_is_stronger_on_its_own_land_and_an_apostle_is_not() {
    let (mut game, city) = capital();
    let home = game.cities[&city].pos;
    let away = *game
        .map
        .tiles
        .keys()
        .find(|at| game.map.tiles[at].owner_city.is_none())
        .unwrap();
    let mut edge = |kind: &str| {
        let unit = game.spawn_test_unit(kind, 0, home);
        let mut unit = game.units[&unit].clone();
        let at_home = game.theological_strength(&unit);
        unit.pos = away;
        at_home - game.theological_strength(&unit)
    };
    assert_eq!(edge("inquisitor"), 35.0);
    assert_eq!(edge("apostle"), 0.0);
}
