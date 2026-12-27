//! Rise and Fall's Governors have another tree, and some titles pay otherwise.

use super::*;

/// The first player's Governor, at work in `city` for long.
fn appoint(g: &mut Game, governor: &str, city: u32, titles: &[&str]) {
    g.turn = 20;
    let state = GovernorState {
        city: Some(city),
        assigned_turn: 0,
        disabled_until: 0,
        promotions: titles.iter().map(|title| title.to_string()).collect(),
    };
    let roster = &mut g.players[0].governor_roster;
    roster.clear();
    roster.insert(governor.to_string(), state);
    g.sync_governor_cities(0);
    assert!(g.governor_established(0, governor), "{governor}");
}

/// Three plots of the city's beside its center.
fn plots(g: &Game, city: u32) -> [Pos; 3] {
    let plots = g.cities[&city].owned_tiles.iter().copied();
    let ring: Vec<Pos> = plots.filter(|pos| *pos != HOME).take(3).collect();
    ring.try_into().unwrap()
}

#[cfg(any())]
fn a_title_hurries_the_buildings_of_its_district() {
    let speed = |g: &Game, city: u32, building: &str| {
        let building = Name::new(building);
        g.item_prod_mult(0, city, Some(&Item::Building { building }))
    };
    let cases: [(&str, &str, f64, &[&str]); 6] = [
        ("pingala", "researcher", 0.2, &["library", "university"]),
        ("pingala", "connoisseur", 0.2, &["amphitheater"]),
        ("moksha", "divine_architect", 0.2, &["shrine", "temple"]),
        ("magnus", "provision", 0.2, &["workshop"]),
        ("liang", "architect", 0.3, &["arena", "zoo", "ferris_wheel"]),
        (
            "liang",
            "infrastructure",
            0.3,
            &[
                "ancestral_hall",
                "granary",
                "monument",
                "sewer",
                "water_mill",
            ],
        ),
    ];
    let hurried: Vec<&str> = cases.iter().flat_map(|case| case.3).copied().collect();
    for (governor, title, gain, buildings) in cases {
        let (mut g, city) = board(BaseRuleset::RiseAndFall);
        appoint(&mut g, governor, city, &[]);
        let before: Vec<f64> = hurried.iter().map(|it| speed(&g, city, it)).collect();
        appoint(&mut g, governor, city, &[title]);
        for (building, before) in hurried.iter().zip(before) {
            let expected = if buildings.contains(building) {
                gain
            } else {
                0.0
            };
            let gained = speed(&g, city, building) - before;
            assert!(
                (gained - expected).abs() < 1e-9,
                "{title}: {building} {gained}"
            );
        }
    }
}

/// Prestige is Amani's what Garrison Commander is Victor's since Gathering Storm, and
/// Promoter fills the city she is in.
#[cfg(any())]
fn amani_keeps_the_cities_around_her_loyal() {
    for (base, governor, title, loyal) in [
        (BaseRuleset::RiseAndFall, "amani", "prestige", 2.0),
        (
            BaseRuleset::RiseAndFall,
            "victor",
            "garrison_commander",
            0.0,
        ),
        (BaseRuleset::Civ6, "victor", "garrison_commander", 4.0),
    ] {
        let (mut g, city) = board(base);
        let seat = g.found_city_for(0, (HOME.0 + 4, HOME.1), None);
        let loyalty = |g: &Game| g.city_loyalty_per_turn(&g.cities[&city]);
        appoint(&mut g, governor, seat, &[]);
        let before = loyalty(&g);
        appoint(&mut g, governor, seat, &[title]);
        assert!(
            (loyalty(&g) - before - loyal).abs() < 1e-9,
            "{base:?} {governor}"
        );
    }
    let (mut g, city) = board(BaseRuleset::RiseAndFall);
    let amenities = |g: &Game| g.city_local_amenities(&g.cities[&city]);
    appoint(&mut g, "amani", city, &["prestige"]);
    let before = amenities(&g);
    appoint(&mut g, "amani", city, &["prestige", "promoter"]);
    assert_eq!(amenities(&g), before + 4);
}

#[cfg(any())]
fn laying_on_of_hands_was_for_the_faithful_alone() {
    for (base, soldiers_too) in [(BaseRuleset::RiseAndFall, false), (BaseRuleset::Civ6, true)] {
        let (mut g, city) = board(base);
        let [first, second, _] = plots(&g, city);
        let missionary = g.spawn_test_unit("missionary", 0, first);
        let warrior = g.spawn_test_unit("warrior", 0, second);
        appoint(&mut g, "moksha", city, &["grand_inquisitor"]);
        let rested = g.unit_heal_rate(warrior);
        assert!(rested < 100 && g.unit_heal_rate(missionary) < 100);
        appoint(
            &mut g,
            "moksha",
            city,
            &["grand_inquisitor", "laying_on_of_hands"],
        );
        assert_eq!(g.unit_heal_rate(missionary), 100, "{base:?}");
        let expected = if soldiers_too { 100 } else { rested };
        assert_eq!(g.unit_heal_rate(warrior), expected, "{base:?}");
    }
}

/// A Production for each strategic resource the city has, worked by an improvement or
/// not, once its owner can see it.
#[cfg(any())]
fn an_industrialist_pays_for_what_lies_in_the_ground() {
    let (mut g, city) = board(BaseRuleset::RiseAndFall);
    let sites = plots(&g, city);
    for (pos, resource) in sites.iter().zip(["iron", "wheat"]) {
        g.map.tiles.get_mut(pos).unwrap().resource = Some(Name::new(resource));
    }
    g.board_written();
    let production =
        |g: &Game| sites.map(|pos| g.player_tile_yields(0, pos, &g.map.tiles[&pos]).production);
    appoint(&mut g, "magnus", city, &["surplus_logistics"]);
    let before = production(&g);
    appoint(
        &mut g,
        "magnus",
        city,
        &["surplus_logistics", "industrialist"],
    );
    let [iron, wheat, bare] = before;
    assert_eq!(production(&g), [iron + 1.0, wheat, bare]);
    let reveals = g.rules.resources["iron"].tech.unwrap();
    g.players[0].techs.remove(&reveals);
    g.board_written();
    assert_eq!(production(&g)[0], bare);
}

/// What the ages offer opens and closes in other eras, and Automaton Warfare came later.
#[cfg(any())]
fn a_dedication_is_offered_in_the_eras_it_had() {
    let (mut g, _) = board(BaseRuleset::RiseAndFall);
    g.players[0].dedication_choices = 1;
    let mut offered = |name: &str| -> Vec<usize> {
        let eras = 0..=8;
        let is_there = |era: &usize| {
            g.world_era = *era;
            g.available_dedications(0).contains(&Name::new(name))
        };
        eras.filter(is_there).collect()
    };
    assert_eq!(offered("sky_and_stars"), [6, 7, 8]);
    assert_eq!(offered("wish_you_were_here"), [5, 6, 7, 8]);
    assert_eq!(offered("heartbeat_of_steam"), [4, 5]);
    assert_eq!(offered("hic_sunt_dracones"), [3, 4]);
    assert_eq!(offered("to_arms"), [4, 5, 6, 7, 8]);
    assert_eq!(offered("monumentality"), [1, 2, 3]);
    assert!(offered("automaton_warfare").is_empty());
}

/// In a Golden Age it brings the Eurekas of the era the world is in.
#[cfg(any())]
fn sky_and_stars_brings_the_eurekas_of_its_era() {
    let cases: [(BaseRuleset, usize, &[&str]); 3] = [
        (
            BaseRuleset::RiseAndFall,
            6,
            &["advanced_flight", "nuclear_fission", "rocketry"],
        ),
        (
            BaseRuleset::RiseAndFall,
            7,
            &["nanotechnology", "nuclear_fusion", "robotics", "satellites"],
        ),
        (
            BaseRuleset::Civ6,
            7,
            &["nanotechnology", "nuclear_fusion", "satellites"],
        ),
    ];
    for (base, era, boosted) in cases {
        let (mut g, _) = board(base);
        g.world_era = era;
        let player = &mut g.players[0];
        player.techs.clear();
        player.age = "golden".into();
        player.dedication_choices = 1;
        g.do_choose_dedication(0, "sky_and_stars").unwrap();
        let boosts = g.players[0].boosted_techs.iter();
        let mut had: Vec<&str> = boosts.map(|tech| tech.as_str()).collect();
        had.sort_unstable();
        assert_eq!(had, boosted, "{base:?} in era {era}");
    }
}
