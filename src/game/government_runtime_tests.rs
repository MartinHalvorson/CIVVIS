use super::*;

fn one_city(seed: u64) -> (Game, u32) {
    let mut game = Game::new_full(1, 24, 16, seed, 120, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    let city = game.found_city_for(0, game.units[&settler].pos, None);
    (game, city)
}

fn two_cities(seed: u64) -> (Game, u32, u32) {
    let mut game = Game::new_full(2, 26, 16, seed, 120, 0, false);
    let mut cities = Vec::new();
    for player in 0..2 {
        let settler = game
            .player_unit_ids(player)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        cities.push(game.found_city_for(player, game.units[&settler].pos, None));
    }
    (game, cities[0], cities[1])
}

fn install_alliance(game: &mut Game, first: usize, second: usize) {
    let alliance = AllianceState {
        kind: "economic".to_string(),
        points: 0.0,
        level: 1,
        ends: game.turn + 60,
    };
    game.players[first]
        .alliances
        .insert(second, alliance.clone());
    game.players[second].alliances.insert(first, alliance);
}

#[cfg(any())]
fn market_economy_is_worth_what_the_far_city_owns() {
    let (mut game, home, abroad) = two_cities(88_206);
    game.routes.push(TradeRoute {
        origin: home,
        dest: abroad,
        owner: 0,
        ends: game.turn + 30,
    });
    let yields = |game: &Game| game.city_yields(home);
    let base = yields(&game);

    // Both cards ship as ADJUST_TRADE_ROUTE_YIELD_FOR_INTERNATIONAL, so a
    // route to another civilization earns them and a domestic one does not.
    game.players[0].policies = [crate::name!("trade_confederation")].into_iter().collect();
    assert_eq!(yields(&game).culture - base.culture, 1.0);
    assert_eq!(yields(&game).science - base.science, 1.0);

    game.players[0].policies = [crate::name!("market_economy")].into_iter().collect();
    assert_eq!(yields(&game).culture - base.culture, 2.0);
    assert_eq!(yields(&game).science - base.science, 2.0);

    // Its Gold is one per luxury and one per strategic resource the
    // DESTINATION owns, so it is worth nothing into a bare city and grows
    // with what the far city actually holds.
    let gold_for = |game: &mut Game, resources: &[&str]| {
        let tiles = game.cities[&abroad].owned_tiles.to_vec();
        for position in &tiles {
            game.map.tiles.get_mut(position).unwrap().resource = None;
        }
        for (position, resource) in tiles.iter().zip(resources) {
            game.map.tiles.get_mut(position).unwrap().resource = Some(Name::new(resource));
        }
        game.query_memo();
        game.city_yields(home).gold
    };
    let bare = gold_for(&mut game, &[]);
    assert_eq!(gold_for(&mut game, &["wine"]) - bare, 1.0, "one luxury");
    assert_eq!(
        gold_for(&mut game, &["wine", "iron"]) - bare,
        1.0,
        "Iron its owner cannot see"
    );
    let far = &mut game.players[1];
    far.techs.insert(crate::name!("bronze_working"));
    assert_eq!(
        gold_for(&mut game, &["wine", "iron"]) - bare,
        2.0,
        "plus one strategic"
    );
    assert_eq!(
        gold_for(&mut game, &["wine", "iron", "rice"]) - bare,
        2.0,
        "a bonus resource is worth nothing"
    );
    // Land the far city owns and cannot work is not counted.
    let bare = gold_for(&mut game, &[]);
    let center = game.cities[&abroad].pos;
    for (tiles_away, gold) in [(4, 0.0), (3, 1.0)] {
        let ring = game.map.tiles.keys().copied().filter(|at| {
            let free = game.map.tiles[at].owner_city.is_none();
            free && game.wdist(center, *at) == tiles_away
        });
        let at = ring.min().unwrap();
        game.map.tiles.get_mut(&at).unwrap().resource = Some(crate::name!("wine"));
        let city = game.cities.get_mut(&abroad).unwrap();
        city.owned_tiles.push(at);
        game.query_memo();
        let paid = game.city_yields(home).gold - bare;
        assert_eq!(paid, gold, "{tiles_away} tiles away");
        game.cities.get_mut(&abroad).unwrap().owned_tiles.pop();
    }

    // A domestic route earns none of it.
    game.routes.clear();
    game.routes.push(TradeRoute {
        origin: home,
        dest: home,
        owner: 0,
        ends: game.turn + 30,
    });
    let domestic = yields(&game);
    game.players[0].policies.clear();
    assert_eq!(yields(&game).culture, domestic.culture);
    assert_eq!(yields(&game).science, domestic.science);
}

#[cfg(any())]
fn the_unit_ladders_repeat_their_predecessors_eras_instead_of_succeeding_them() {
    let (mut game, city) = one_city(60_318);
    let pct = |game: &Game, unit: &str| {
        let item = Item::Unit {
            unit: Name::new(unit),
        };
        ((game.item_prod_mult(0, city, Some(&item)) - 1.0) * 100.0).round()
    };
    let card = |game: &mut Game, policy: &str| {
        game.players[0].policies = [Name::new(policy)].into_iter().collect();
    };

    // Each ADJUST_UNIT_TAG_ERA_PRODUCTION card ships one row per era, and
    // every card in a ladder REPEATS its predecessor's eras rather than
    // starting where that one stopped. Agoge covers Ancient-Classical
    // infantry; Feudal Contract covers those two AGAIN plus Medieval and
    // Renaissance, and Military First covers every era there is.
    card(&mut game, "agoge");
    assert_eq!(pct(&game, "warrior"), 50.0);
    assert_eq!(pct(&game, "man_at_arms"), 0.0);

    card(&mut game, "feudal_contract");
    assert_eq!(
        pct(&game, "warrior"),
        50.0,
        "Ancient melee is still covered"
    );
    assert_eq!(pct(&game, "musketman"), 50.0);
    assert_eq!(pct(&game, "line_infantry"), 0.0, "Industrial is past it");

    card(&mut game, "military_first");
    for unit in [
        "warrior",
        "man_at_arms",
        "line_infantry",
        "mechanized_infantry",
    ] {
        assert_eq!(pct(&game, unit), 50.0, "{unit}");
    }

    // The one hole Firaxis left: every infantry card after Agoge omits the
    // Classical row for ranged units, which is invisible unless a
    // civilization fields a Classical ranged unique.
    card(&mut game, "agoge");
    assert_eq!(pct(&game, "saka_horse_archer"), 50.0);
    for policy in ["feudal_contract", "grande_armee", "military_first"] {
        card(&mut game, policy);
        assert_eq!(pct(&game, "archer"), 50.0, "{policy} covers Ancient ranged");
        assert_eq!(
            pct(&game, "saka_horse_archer"),
            0.0,
            "{policy} skips Classical ranged"
        );
    }

    // The naval ladder runs the same way, and Press Gangs stops after the
    // Industrial era rather than covering every later hull.
    card(&mut game, "maritime_industries");
    assert_eq!(pct(&game, "galley"), 100.0);
    assert_eq!(pct(&game, "caravel"), 0.0);
    card(&mut game, "press_gangs");
    assert_eq!(pct(&game, "galley"), 100.0);
    assert_eq!(pct(&game, "ironclad"), 100.0);
    assert_eq!(pct(&game, "destroyer"), 0.0);

    // Strategic Air Force is one card covering two classes over different
    // windows: Information-era air, but Carriers from the Atomic era.
    card(&mut game, "strategic_air_force");
    assert_eq!(pct(&game, "fighter"), 0.0, "Atomic-era air is not covered");
    assert_eq!(pct(&game, "jet_fighter"), 50.0);
    assert_eq!(pct(&game, "jet_bomber"), 50.0);
    assert_eq!(pct(&game, "aircraft_carrier"), 50.0);
}

#[cfg(any())]
fn the_wonder_cards_stop_at_the_era_their_arguments_name() {
    let (mut game, city) = one_city(33_812);
    let at = |game: &Game, wonder: &str| {
        let item = Item::Wonder {
            wonder: Name::new(wonder),
            pos: game.cities[&city].pos,
        };
        game.item_prod_mult(0, city, Some(&item))
    };
    // pyramids Ancient, colosseum Classical, hagia_sophia Medieval,
    // taj_mahal Renaissance, big_ben Industrial.
    let subjects = [
        "pyramids",
        "colosseum",
        "hagia_sophia",
        "taj_mahal",
        "big_ben",
    ];
    let base: Vec<f64> = subjects.iter().map(|w| at(&game, w)).collect();
    let gain = |game: &Game| -> Vec<f64> {
        subjects
            .iter()
            .enumerate()
            .map(|(i, w)| ((at(game, w) - base[i]) * 100.0).round())
            .collect()
    };

    // CORVEE_ANCIENTCLASSICALWONDER is StartEra ANCIENT, EndEra CLASSICAL.
    game.players[0].policies = [crate::name!("corvee")].into_iter().collect();
    assert_eq!(gain(&game), vec![15.0, 15.0, 0.0, 0.0, 0.0]);

    // GOTHICARCHITECTURE_MEDIEVALRENAISSANCEWONDER is named for a window it
    // does not have: its StartEra is ANCIENT, so it also pays the Ancient
    // and Classical wonders Corvee covered, through Renaissance.
    game.players[0].policies = [crate::name!("gothic_architecture")].into_iter().collect();
    assert_eq!(gain(&game), vec![15.0, 15.0, 15.0, 15.0, 0.0]);

    // SKYSCRAPERS_INDUSTRIALINFORMATION is likewise misnamed: ANCIENT to
    // FUTURE is every wonder in the game, so it stays ungated.
    game.players[0].policies = [crate::name!("skyscrapers")].into_iter().collect();
    assert_eq!(gain(&game), vec![15.0, 15.0, 15.0, 15.0, 15.0]);
}

#[cfg(any())]
fn founding_fathers_replaces_every_diplomatic_slot_and_pays_for_all_wildcards() {
    let (mut game, home) = one_city(70_445);
    game.players[0].civ = "America".to_string();
    game.players[0].policies.clear();
    for (government, military, economic, wildcard, favor) in [
        ("chiefdom", 1, 1, 0, 0.0),
        ("classical_republic", 0, 2, 2, 3.0),
        ("monarchy", 2, 1, 3, 5.0),
        ("merchant_republic", 1, 2, 3, 5.0),
    ] {
        game.players[0].government = Some(government.to_string());
        let slots = game.gov_slots(0);
        assert_eq!(
            (
                slots.military,
                slots.economic,
                slots.diplomatic,
                slots.wildcard
            ),
            (military, economic, 0, wildcard),
            "{government}"
        );
        game.players[0].diplomatic_favor = 0.0;
        game.process_diplomacy(0);
        assert_eq!(game.players[0].diplomatic_favor, favor, "{government}");
    }
    let pos = game.cities[&home].pos;
    game.cities.get_mut(&home).unwrap().wonders.extend([
        (crate::name!("potala_palace"), pos),
        (crate::name!("forbidden_city"), pos),
    ]);
    let slots = game.gov_slots(0);
    assert_eq!((slots.diplomatic, slots.wildcard), (0, 5));
    game.players[0].diplomatic_favor = 0.0;
    game.process_diplomacy(0);
    assert_eq!(game.players[0].diplomatic_favor, 7.0);
    game.players[0].anarchy_turns = 1;
    assert_eq!(game.gov_slots(0).wildcard, 0);
}

#[cfg(any())]
fn the_same_deck_can_fit_an_american_government_but_require_a_diplomatic_card_elsewhere() {
    let (mut game, _) = one_city(70_446);
    game.players[0].government = Some("classical_republic".to_string());
    let deck = ["agoge", "discipline", "god_king", "urban_planning"]
        .map(Name::new)
        .into_iter()
        .collect();
    game.players[0].civ = "America".to_string();
    assert!(game.policies_fit(0, &deck));
    game.players[0].civ = "Rome".to_string();
    assert!(!game.policies_fit(0, &deck));
    let slots = game.gov_slots(0);
    assert_eq!((slots.diplomatic, slots.wildcard), (1, 1));
}

#[cfg(any())]
fn monarchy_pays_favor_for_each_walled_city_not_once() {
    let (mut game, home, _) = two_cities(70_441);
    game.players[0].government = Some("monarchy".to_string());
    let favor = |game: &mut Game| {
        game.players[0].diplomatic_favor = 0.0;
        game.process_diplomacy(0);
        game.players[0].diplomatic_favor
    };
    // Monarchy is Tier2, so the government itself pays 2 a turn.
    let bare = favor(&mut game);
    assert_eq!(bare, 2.0);

    // MONARCHY_STARFORT_FAVOR is a PLAYER_CITIES modifier gated on
    // BUILDING_STAR_FORT, which is Renaissance Walls. Earlier walls do not
    // qualify, and the bonus lands once per city that does.
    for building in ["walls", "medieval_walls"] {
        game.cities
            .get_mut(&home)
            .unwrap()
            .buildings
            .push(Name::new(building));
        assert_eq!(favor(&mut game), bare, "{building} is not a Star Fort");
    }
    game.cities
        .get_mut(&home)
        .unwrap()
        .buildings
        .push(crate::name!("renaissance_walls"));
    assert_eq!(favor(&mut game), bare + 2.0);
}

#[cfg(any())]
fn wisselbanken_and_collectivization_pay_only_the_routes_they_name() {
    let (mut game, home, abroad) = two_cities(51_207);
    game.routes.push(TradeRoute {
        origin: home,
        dest: abroad,
        owner: 0,
        ends: game.turn + 30,
    });
    let food = |game: &Game| game.city_yields(home).food;
    let production = |game: &Game| game.city_yields(home).production;
    let (base_food, base_production) = (food(&game), production(&game));

    // WISSELBANKEN ships eight rows, and every one of them is
    // _FOR_ALLY_ROUTE or _FOR_SUZERAIN_ROUTE. A route to a civilization
    // that is neither pays nothing at all.
    game.players[0].policies = [crate::name!("wisselbanken")].into_iter().collect();
    assert_eq!(food(&game), base_food);
    assert_eq!(production(&game), base_production);

    install_alliance(&mut game, 0, 1);
    assert_eq!(food(&game), base_food + 2.0);
    assert_eq!(production(&game), base_production + 2.0);

    // COLLECTIVIZATION is ADJUST_TRADE_ROUTE_YIELD_FOR_DOMESTIC, so the
    // same allied foreign route it just paid for earns it nothing.
    game.players[0].policies = [crate::name!("collectivization")].into_iter().collect();
    assert_eq!(food(&game), base_food);
    assert_eq!(production(&game), base_production);

    game.routes.clear();
    game.routes.push(TradeRoute {
        origin: home,
        dest: home,
        owner: 0,
        ends: game.turn + 30,
    });
    let (domestic_food, domestic_production) = (food(&game), production(&game));
    game.players[0].policies.clear();
    assert_eq!(domestic_food - food(&game), 4.0);
    assert_eq!(domestic_production - production(&game), 2.0);
}

fn without_government(game: &Game) -> Game {
    let mut baseline = game.clone();
    baseline.players[0].government = None;
    baseline
}

fn assert_yield_delta(actual: Yields, baseline: Yields, expected: f64) {
    // These capitals sit in the Content amenity band, so only the tested
    // effect changes their yields.
    assert!((actual.food - baseline.food - expected).abs() < 1e-9);
    assert!((actual.production - baseline.production - expected).abs() < 1e-9);
    assert!((actual.gold - baseline.gold - expected).abs() < 1e-9);
    assert!((actual.science - baseline.science - expected).abs() < 1e-9);
    assert!((actual.culture - baseline.culture - expected).abs() < 1e-9);
    assert!((actual.faith - baseline.faith - expected).abs() < 1e-9);
}

#[cfg(any())]
fn autocracy_counts_active_government_buildings_and_boosts_wonders() {
    let (mut game, city) = one_city(774_501);
    game.players[0].government = Some("autocracy".to_string());

    let baseline = without_government(&game);
    assert_yield_delta(game.city_yields(city), baseline.city_yields(city), 1.0);

    install_test_district(&mut game, city, "government_plaza");
    game.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("ancestral_hall"));
    let baseline = without_government(&game);
    assert_yield_delta(game.city_yields(city), baseline.city_yields(city), 2.0);

    let diplomatic_quarter = install_test_district(&mut game, city, "diplomatic_quarter");
    game.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("consulate"));
    let baseline = without_government(&game);
    assert_yield_delta(game.city_yields(city), baseline.city_yields(city), 3.0);

    game.cities
        .get_mut(&city)
        .unwrap()
        .pillaged_buildings
        .insert(crate::name!("consulate"));
    let baseline = without_government(&game);
    assert_yield_delta(game.city_yields(city), baseline.city_yields(city), 2.0);
    game.cities
        .get_mut(&city)
        .unwrap()
        .pillaged_buildings
        .remove(&Name::new("consulate"));
    // The mark of the district alone stops nothing that stands whole in it.
    game.map
        .tiles
        .get_mut(&diplomatic_quarter)
        .unwrap()
        .pillaged = true;
    let baseline = without_government(&game);
    assert_yield_delta(game.city_yields(city), baseline.city_yields(city), 3.0);

    let wonder = Item::Wonder {
        wonder: crate::name!("pyramids"),
        pos: game.cities[&city].pos,
    };
    let baseline = without_government(&game);
    assert!(
        (game.item_prod_mult(0, city, Some(&wonder))
            - baseline.item_prod_mult(0, city, Some(&wonder))
            - 0.10)
            .abs()
            < 1e-9
    );
}

#[cfg(any())]
fn classical_republic_housing_requires_a_working_specialty_district() {
    let (mut game, city) = one_city(774_502);
    game.players[0].government = Some("classical_republic".to_string());
    let baseline = without_government(&game);
    assert_eq!(
        game.city_housing(&game.cities[&city]),
        baseline.city_housing(&baseline.cities[&city])
    );
    assert_eq!(
        game.city_local_amenities(&game.cities[&city]),
        baseline.city_local_amenities(&baseline.cities[&city])
    );

    let district = install_test_district(&mut game, city, "campus");
    let baseline = without_government(&game);
    assert_eq!(
        game.city_housing(&game.cities[&city]),
        baseline.city_housing(&baseline.cities[&city]) + 1.0
    );
    assert_eq!(
        game.city_local_amenities(&game.cities[&city]),
        baseline.city_local_amenities(&baseline.cities[&city]) + 1
    );

    // A completed Aqueduct cannot take the pillaged Campus's place.
    install_test_district(&mut game, city, "aqueduct");
    game.map.tiles.get_mut(&district).unwrap().pillaged = true;
    assert_eq!(game.city_specialty_district_count(&game.cities[&city]), 1);
    let baseline = without_government(&game);
    assert_eq!(
        game.city_housing(&game.cities[&city]),
        baseline.city_housing(&baseline.cities[&city])
    );
    game.map.tiles.get_mut(&district).unwrap().pillaged = false;
    let baseline = without_government(&game);
    assert_eq!(
        game.city_housing(&game.cities[&city]),
        baseline.city_housing(&baseline.cities[&city]) + 1.0
    );
}

/// "from having 3 districts": Hariharalaya, t73 of civvis-t12-20261225T083604Z,
/// had an Aqueduct beside its Industrial Zone, Campus and Diplomatic Quarter,
/// and 2 on t72, the turn after its Campus was pillaged.
#[cfg(any())]
fn a_bonus_a_district_counts_the_specialty_districts_that_work() {
    let (mut game, city) = one_city(774_513);
    let campus = install_test_district(&mut game, city, "campus");
    for district in ["industrial_zone", "aerodrome", "aqueduct", "neighborhood"] {
        install_test_district(&mut game, city, district);
    }
    game.players[0].age = "golden".to_string();
    let moksha = |game: &mut Game| {
        let state = GovernorState {
            city: Some(city),
            assigned_turn: 0,
            disabled_until: 0,
            promotions: Default::default(),
        };
        (game.players[0].governor_roster).insert("moksha".to_string(), state);
        game.turn = 10;
        game.sync_governor_cities(0);
    };
    let read = |game: &Game| {
        let yields = game.city_yields(city);
        (yields.culture, yields.faith)
    };
    let gain = |game: &Game, change: &dyn Fn(&mut Game)| {
        let mut changed = game.clone();
        changed.turn = 10;
        let before = read(&changed);
        change(&mut changed);
        let after = read(&changed);
        (after.0 - before.0, after.1 - before.1)
    };
    let pen = |game: &mut Game| {
        let dedication = "pen_brush_and_voice".to_string();
        game.players[0].dedications.insert(dedication);
    };
    for working in [3.0, 2.0] {
        game.map.tiles.get_mut(&campus).unwrap().pillaged = working < 3.0;
        assert_eq!(gain(&game, &pen), (working, 0.0));
        assert_eq!(gain(&game, &moksha), (0.0, 2.0 * working));
        let pillaged = &game.cities[&city];
        assert_eq!(game.working_specialty_districts(pillaged) as f64, working);
        assert_eq!(game.city_specialty_district_count(pillaged), 3);
    }
    // Digital Democracy: 2 Culture each, beside 2 Amenities that make the
    // city happy.
    game.players[0].government = Some("digital_democracy".to_string());
    let happy = game.amenity_yield_mult(&game.cities[&city]);
    let pillaged = read(&game).0;
    game.map.tiles.get_mut(&campus).unwrap().pillaged = false;
    assert_eq!(game.amenity_yield_mult(&game.cities[&city]), happy);
    assert!((read(&game).0 - pillaged - 2.0 * happy).abs() < 1e-9);
}

#[cfg(any())]
fn housing_cards_lose_and_regain_their_bonus_at_the_working_district_threshold() {
    let (mut game, city) = one_city(774_512);
    let campus = install_test_district(&mut game, city, "campus");
    install_test_district(&mut game, city, "holy_site");
    let housing = |g: &Game| g.city_housing_sources(&g.cities[&city]).civics;
    let base = housing(&game);
    game.players[0].policies.insert(crate::name!("insulae"));
    assert_eq!(housing(&game), base + 1.0);
    game.map.tiles.get_mut(&campus).unwrap().pillaged = true;
    assert_eq!(housing(&game), base);
    game.map.tiles.get_mut(&campus).unwrap().pillaged = false;
    assert_eq!(housing(&game), base + 1.0);
    game.players[0].policies.remove(&crate::name!("insulae"));
    let third = install_test_district(&mut game, city, "encampment");
    for (card, bonus) in [
        (crate::name!("medina_quarter"), 2.0),
        (crate::name!("new_deal"), 4.0),
    ] {
        game.players[0].policies.insert(card);
        assert_eq!(housing(&game), base + bonus);
        game.cities.get_mut(&city).unwrap().encampment_pillaged = true;
        assert_eq!(housing(&game), base);
        game.cities.get_mut(&city).unwrap().encampment_pillaged = false;
        game.map.tiles.get_mut(&third).unwrap().pillaged = true;
        assert_eq!(housing(&game), base);
        assert_eq!(game.city_specialty_district_count(&game.cities[&city]), 3);
        game.map.tiles.get_mut(&third).unwrap().pillaged = false;
        assert_eq!(housing(&game), base + bonus);
        game.players[0].policies.remove(&card);
    }
}

#[cfg(any())]
fn monarchy_counts_active_wall_levels_and_multiplies_influence() {
    let (mut game, city) = one_city(774_503);
    game.players[0].government = Some("monarchy".to_string());
    let baseline = without_government(&game);
    assert_eq!(
        game.city_housing(&game.cities[&city]),
        baseline.city_housing(&baseline.cities[&city])
    );

    game.cities.get_mut(&city).unwrap().buildings.extend([
        crate::name!("walls"),
        crate::name!("medieval_walls"),
        crate::name!("renaissance_walls"),
    ]);
    let baseline = without_government(&game);
    assert_eq!(
        game.city_housing(&game.cities[&city]),
        baseline.city_housing(&baseline.cities[&city]) + 3.0
    );
    game.cities
        .get_mut(&city)
        .unwrap()
        .pillaged_buildings
        .insert(crate::name!("medieval_walls"));
    let baseline = without_government(&game);
    assert_eq!(
        game.city_housing(&game.cities[&city]),
        baseline.city_housing(&baseline.cities[&city]) + 2.0
    );

    let mut merchant = game.clone();
    merchant.players[0].government = Some("merchant_republic".to_string());
    game.players[0].influence = 0.0;
    merchant.players[0].influence = 0.0;
    game.begin_turn(0);
    merchant.begin_turn(0);
    assert!((game.players[0].influence - merchant.players[0].influence * 1.5).abs() < 1e-9);
}

#[cfg(any())]
fn theocracy_faith_per_population_requires_an_established_governor() {
    let (mut game, city) = one_city(774_504);
    game.cities.get_mut(&city).unwrap().pop = 2;
    game.players[0].government = Some("theocracy".to_string());
    let baseline = without_government(&game);
    assert_eq!(
        game.city_yields(city).faith,
        baseline.city_yields(city).faith
    );

    game.players[0]
        .civics
        .insert(crate::name!("state_workforce"));
    game.do_appoint_governor(0, "pingala", city).unwrap();
    let faith = |game: &Game| {
        game.city_yields(city).faith - without_government(game).city_yields(city).faith
    };
    assert!(faith(&game).abs() < 1e-9, "arrived, not established");
    game.turn += game.rules.governors["pingala"].establish_turns;
    assert!((faith(&game) - 1.0).abs() < 1e-9);
}

#[cfg(any())]
fn communism_gates_population_production_but_multiplies_science_empire_wide() {
    let (mut game, city) = one_city(774_505);
    game.cities.get_mut(&city).unwrap().pop = 2;
    game.players[0].government = Some("communism".to_string());
    let baseline = without_government(&game);
    assert_eq!(
        game.city_yields(city).production,
        baseline.city_yields(city).production
    );
    assert!(
        (game.city_yields(city).science - baseline.city_yields(city).science * 1.10).abs() < 1e-9
    );

    game.players[0]
        .civics
        .insert(crate::name!("state_workforce"));
    game.do_appoint_governor(0, "pingala", city).unwrap();
    game.turn += game.rules.governors["pingala"].establish_turns;
    let baseline = without_government(&game);
    assert!(
        (game.city_yields(city).production - baseline.city_yields(city).production - 1.2).abs()
            < 1e-9
    );
}

#[cfg(any())]
fn democracy_trade_bonus_requires_an_ally_or_suzerained_city_state() {
    let (mut game, origin, destination) = two_cities(774_506);
    game.players[0].government = Some("democracy".to_string());
    game.routes.push(TradeRoute {
        origin,
        dest: destination,
        owner: 0,
        ends: game.turn + 30,
    });
    let baseline = without_government(&game);
    assert_eq!(game.city_yields(origin), baseline.city_yields(origin));
    assert_eq!(
        game.city_yields(destination),
        baseline.city_yields(destination)
    );

    install_alliance(&mut game, 0, 1);
    let baseline = without_government(&game);
    let origin_yields = game.city_yields(origin);
    let origin_baseline = baseline.city_yields(origin);
    let destination_yields = game.city_yields(destination);
    let destination_baseline = baseline.city_yields(destination);
    assert_eq!(origin_yields.food, origin_baseline.food + 4.0);
    assert!((origin_yields.production - origin_baseline.production - 4.0).abs() < 1e-9);
    assert_eq!(destination_yields.food, destination_baseline.food + 4.0);
    assert!((destination_yields.production - destination_baseline.production - 4.0).abs() < 1e-9);

    game.players[0].alliances.clear();
    game.players[1].alliances.clear();
    game.players[1].is_minor = true;
    game.players[0].envoys.push((1, 3));
    let baseline = without_government(&game);
    assert!(
        (game.city_yields(origin).production - baseline.city_yields(origin).production - 4.0).abs()
            < 1e-9
    );
    // A city-state's -50% Production halves its share of the same +4.
    assert!(
        (game.city_yields(destination).production
            - baseline.city_yields(destination).production
            - 2.0)
            .abs()
            < 1e-9
    );

    game.players[1].is_minor = false;
    install_alliance(&mut game, 0, 1);
    game.routes.clear();
    game.process_diplomacy(0);
    assert_eq!(game.players[0].alliances[&1].points, 1.25);
}

#[cfg(any())]
fn democracy_discounts_gold_unit_building_and_district_purchases() {
    let (mut game, city) = one_city(774_507);
    vacate_land_combat_purchase_slot(&mut game, 0, city);
    game.players[0].government = Some("democracy".to_string());
    game.players[0].gold = 100_000.0;
    game.players[0].techs.insert(crate::name!("pottery"));
    game.players[0].techs.insert(crate::name!("writing"));

    // 65 * 4 = 260, and 85% of that is 221, rounded down to 220.
    let baseline = without_government(&game);
    let granary = baseline
        .building_gold_purchase_cost(0, city, "granary")
        .unwrap();
    assert_eq!(
        game.building_gold_purchase_cost(0, city, "granary"),
        Some(Game::round_purchase_cost(granary * 0.85))
    );

    let warrior = Item::Unit {
        unit: crate::name!("warrior"),
    };
    // 40 * 4 * 0.85 = 136, rounded down to PURCHASE_DIVISOR = 5 -> 135.
    let unit_cost = ((game.item_cost_for(0, &warrior) * 4.0 * 0.85) / 5.0 + 1e-9).floor() * 5.0;
    let gold_before = game.players[0].gold;
    game.do_buy(0, city, "warrior", "gold").unwrap();
    assert!((gold_before - game.players[0].gold - unit_cost).abs() < 1e-9);

    game.turn = 10;
    game.players[0].governor_roster.insert(
        "reyna".to_string(),
        GovernorState {
            city: Some(city),
            assigned_turn: 0,
            disabled_until: 0,
            promotions: BTreeSet::from(["contractor".to_string()]),
        },
    );
    game.sync_governor_cities(0);
    let district_site = game.district_sites(city, crate::name!("campus"))[0];
    let district_cost =
        Game::round_purchase_cost(game.district_cost_for_placement(0, "campus") * 4.0 * 0.85);
    let gold_before = game.players[0].gold;
    game.do_buy_district(0, city, "campus", district_site, "gold")
        .unwrap();
    assert!((gold_before - game.players[0].gold - district_cost).abs() < 1e-9);
}

#[cfg(any())]
fn fascism_applies_combat_production_bonuses_and_a_weariness_penalty() {
    let (mut game, city) = one_city(774_508);
    game.players[0].government = Some("fascism".to_string());
    let baseline = without_government(&game);
    for unit in ["warrior", "builder"] {
        let item = Item::Unit {
            unit: Name::new(unit),
        };
        assert!(
            (game.item_prod_mult(0, city, Some(&item))
                - baseline.item_prod_mult(0, city, Some(&item))
                - 0.50)
                .abs()
                < 1e-9
        );
    }
    let warrior = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "warrior")
        .unwrap();
    assert!(
        (game.unit_strength(&game.units[&warrior], false)
            - baseline.unit_strength(&baseline.units[&warrior], false)
            - 5.0)
            .abs()
            < 1e-9
    );
    // FASCISM_WAR_WEARINESS is +20, a penalty — see
    // fascism_endures_war_worse_than_every_other_government.
    assert_eq!(game.war_weariness_multiplier(0, false), 1.2);
    assert_eq!(game.war_weariness_multiplier(0, true), 1.2);
}

#[cfg(any())]
fn corporate_libertarianism_gates_production_and_rewards_improved_resources() {
    let (mut game, city) = one_city(774_509);
    game.players[0].government = Some("corporate_libertarianism".to_string());
    let baseline = without_government(&game);
    assert_eq!(
        game.city_yields(city).production,
        baseline.city_yields(city).production
    );
    assert!(
        (game.city_yields(city).science - baseline.city_yields(city).science * 0.90).abs() < 1e-9
    );

    let commercial_hub = install_test_district(&mut game, city, "commercial_hub");
    let baseline = without_government(&game);
    assert!(
        (game.city_yields(city).production - baseline.city_yields(city).production * 1.10).abs()
            < 1e-9
    );
    install_test_district(&mut game, city, "encampment");
    let baseline = without_government(&game);
    assert!(
        (game.city_yields(city).production - baseline.city_yields(city).production * 1.20).abs()
            < 1e-9,
        "the Encampment has a row of its own"
    );
    game.map.tiles.get_mut(&commercial_hub).unwrap().pillaged = true;
    let encampment = game.cities[&city]
        .districts
        .iter()
        .find_map(|(district, position)| {
            game.district_is_family(district, crate::name!("encampment"))
                .then_some(*position)
        })
        .unwrap();
    game.map.tiles.get_mut(&encampment).unwrap().pillaged = true;
    let baseline = without_government(&game);
    assert_eq!(
        game.city_yields(city).production,
        baseline.city_yields(city).production
    );

    game.players[0].techs.insert(crate::name!("bronze_working"));
    let center = game.cities[&city].pos;
    game.map.tiles.get_mut(&center).unwrap().resource = Some(crate::name!("iron"));
    let resource_tile = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .find(|position| *position != center && game.map.tiles[position].district.is_none())
        .unwrap();
    let tile = game.map.tiles.get_mut(&resource_tile).unwrap();
    tile.resource = Some(crate::name!("iron"));
    tile.improvement = Some(crate::name!("mine"));
    tile.pillaged = false;
    let baseline = without_government(&game);
    assert_eq!(
        game.strategic_resource_rate(0, "iron"),
        baseline.strategic_resource_rate(0, "iron") + 2.0,
        "+1 for each source, the one under the City Center too (`a11900`)"
    );
    game.map.tiles.get_mut(&resource_tile).unwrap().pillaged = true;
    let baseline = without_government(&game);
    assert_eq!(
        game.strategic_resource_rate(0, "iron"),
        baseline.strategic_resource_rate(0, "iron") + 1.0
    );
}

#[cfg(any())]
fn digital_democracy_applies_city_bonuses_and_unit_penalty() {
    let (mut game, city) = one_city(774_510);
    game.players[0].government = Some("digital_democracy".to_string());
    let baseline = without_government(&game);
    assert_eq!(
        game.city_local_amenities(&game.cities[&city]),
        baseline.city_local_amenities(&baseline.cities[&city]) + 2
    );
    // The two government Amenities can lift the city a happiness band, so
    // compare the yields with each side's own band factored out.
    let band = |g: &Game| g.amenity_yield_mult(&g.cities[&city]);
    assert!(
        (game.city_yields(city).culture / band(&game)
            - baseline.city_yields(city).culture / band(&baseline))
        .abs()
            < 1e-9
    );
    let warrior = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "warrior")
        .unwrap();
    assert!(
        (game.unit_strength(&game.units[&warrior], false)
            - baseline.unit_strength(&baseline.units[&warrior], false)
            + 3.0)
            .abs()
            < 1e-9
    );

    install_test_district(&mut game, city, "campus");
    let baseline = without_government(&game);
    assert!(
        (game.city_yields(city).culture / band(&game)
            - (baseline.city_yields(city).culture / band(&baseline) + 2.0))
            .abs()
            < 1e-9
    );
}

#[cfg(any())]
fn synthetic_technocracy_powers_cities_boosts_projects_and_reduces_tourism() {
    let (mut game, city) = one_city(774_511);
    game.players[0].government = Some("synthetic_technocracy".to_string());
    install_test_district(&mut game, city, "campus");
    game.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("research_lab"));
    let baseline = without_government(&game);
    assert_eq!(game.city_power_demand(&game.cities[&city]), 3.0);
    assert_eq!(game.city_power_supply(&game.cities[&city]), 3.0);
    assert_eq!(baseline.city_power_supply(&baseline.cities[&city]), 0.0);
    assert!(game.city_is_powered(&game.cities[&city]));
    assert!(!baseline.city_is_powered(&baseline.cities[&city]));

    let project = Item::Project {
        project: crate::name!("campus_research_grants"),
    };
    assert!(
        (game.item_prod_mult(0, city, Some(&project))
            - baseline.item_prod_mult(0, city, Some(&project))
            - 0.30)
            .abs()
            < 1e-9
    );

    let city_position = game.cities[&city].pos;
    game.cities
        .get_mut(&city)
        .unwrap()
        .wonders
        .insert(crate::name!("pyramids"), city_position);
    let baseline = without_government(&game);
    let whole = (baseline.tourism_per_turn(0) * 0.90).trunc();
    assert_eq!(game.tourism_per_turn(0), whole);
}

/// `GovernmentTierRequirement` (`Expansion1_Buildings.xml`): the Plaza's
/// buildings wait for a Tier 1, Tier 2 and Tier 3 government. Both answers are
/// asked, the single-item check and the whole menu, and the menu is asked
/// before each change of government, so a kept menu cannot answer for a new one.
#[cfg(any())]
fn plaza_buildings_wait_for_their_government_tier() {
    let (mut game, city) = one_city(774_519);
    install_test_district(&mut game, city, "government_plaza");
    let offered = |game: &Game, building: &str| {
        let item = Item::Building {
            building: Name::new(building),
        };
        let single = game.can_produce(0, city, &item);
        let menu = game.producible_items(0, city).contains(&item);
        assert_eq!(single, menu, "{building}: the check and the menu agree");
        menu
    };
    let adopt = |game: &mut Game, government: &str| {
        game.players[0].government = Some(government.to_string());
        game.players[0]
            .past_governments
            .insert(government.to_string());
        // An action clears this memo; the caches behind it stay warm.
        game.query_memo.producible.borrow_mut().clear();
    };
    let finish = |game: &mut Game, building: &str| {
        game.cities
            .get_mut(&city)
            .unwrap()
            .buildings
            .push(Name::new(building));
        game.query_memo.producible.borrow_mut().clear();
    };

    adopt(&mut game, "chiefdom");
    assert!(!offered(&game, "ancestral_hall"));
    adopt(&mut game, "classical_republic");
    assert!(offered(&game, "ancestral_hall"));

    finish(&mut game, "ancestral_hall");
    assert!(!offered(&game, "foreign_ministry"));
    assert!(!offered(&game, "intelligence_agency"));
    adopt(&mut game, "monarchy");
    assert!(offered(&game, "foreign_ministry"));
    assert!(offered(&game, "intelligence_agency"));

    finish(&mut game, "foreign_ministry");
    assert!(!offered(&game, "royal_society"));
    adopt(&mut game, "democracy");
    assert!(offered(&game, "royal_society"));
    // It is the government of the moment that counts, and Anarchy is none.
    adopt(&mut game, "monarchy");
    assert!(!offered(&game, "royal_society"));
    game.players[0].government = None;
    game.query_memo.producible.borrow_mut().clear();
    assert!(!offered(&game, "royal_society"));
}

/// Every building of the Plaza names its tier, and nothing else does.
#[cfg(any())]
fn only_the_plaza_buildings_name_a_government_tier() {
    let game = Game::new_full(1, 24, 16, 774_520, 120, 0, false);
    let mut tiers = std::collections::BTreeMap::<u8, usize>::new();
    for (name, spec) in game.rules.buildings.iter() {
        let plaza = spec.district == Some(crate::name!("government_plaza"));
        assert_eq!(spec.government_tier > 0, plaza, "{name}");
        if plaza {
            *tiers.entry(spec.government_tier).or_default() += 1;
        }
    }
    // Sweden's Queen's Bibliotheque is the fourth of the second tier.
    assert_eq!(tiers, [(1, 3), (2, 4), (3, 3)].into());
}
