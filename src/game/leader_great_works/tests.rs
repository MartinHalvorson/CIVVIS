use super::*;

fn capital(civ: &str) -> (Game, u32) {
    let mut game = Game::new_full(1, 24, 16, 4_121, 300, 0, false);
    game.players[0].civ = civ.to_string();
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    let city = game.found_city_for(0, game.units[&settler].pos, None);
    (game, city)
}

/// What the city earns more with `kind` works by `creator` than without.
fn paid(civ: &str, kind: &str, creator: &str, works: usize) -> Yields {
    let (mut game, city) = capital(civ);
    let before = game.city_yields(city);
    for _ in 0..works {
        game.grant_great_work(0, kind, 0, creator);
    }
    let after = game.city_yields(city);
    Yields {
        food: after.food - before.food,
        production: after.production - before.production,
        gold: after.gold - before.gold,
        science: after.science - before.science,
        culture: after.culture - before.culture,
        faith: after.faith - before.faith,
    }
}

fn close(a: Yields, b: [f64; 6]) {
    let a = [a.food, a.production, a.gold, a.science, a.culture, a.faith];
    assert!(
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-6),
        "{a:?} is not {b:?}"
    );
}

#[test]
fn a_relic_pays_kongo_and_poland_more() {
    close(
        paid("Rome", "relic", "shrine", 1),
        [0.0, 0.0, 0.0, 0.0, 0.0, 4.0],
    );
    close(
        paid("Kongo", "relic", "shrine", 1),
        [2.0, 2.0, 4.0, 0.0, 0.0, 5.0],
    );
    close(
        paid("Poland", "relic", "shrine", 1),
        [0.0, 0.0, 4.0, 0.0, 2.0, 6.0],
    );
}

#[test]
fn kongo_is_paid_for_a_sculpture_and_not_for_a_portrait() {
    close(
        paid("Kongo", "art", "donatello", 1),
        [2.0, 2.0, 4.0, 0.0, 3.0, 1.0],
    );
    close(
        paid("Kongo", "art", "mary_cassatt", 1),
        [0.0, 0.0, 0.0, 0.0, 3.0, 0.0],
    );
    close(
        paid("Poland", "art", "donatello", 1),
        [0.0, 0.0, 0.0, 0.0, 3.0, 0.0],
    );
}

#[test]
fn kongos_palace_holds_five_works() {
    let housed = |civ: &str| {
        let (mut game, city) = capital(civ);
        for _ in 0..7 {
            game.grant_great_work(0, "relic", 0, "shrine");
        }
        game.players[0]
            .counters
            .insert("great_work:relic".to_string(), 7);
        game.housed_great_works(0)[&city]["relic"]
    };
    assert_eq!(housed("Rome"), 1);
    assert_eq!(housed("Kongo"), 5);
}

/// The logged Kongo game: a Commercial Hub earned 1.5 Merchant points a turn
/// and its Market another 1.5, while a Campus and its Library earned one each.
#[test]
fn three_kinds_of_great_people_come_faster_to_kongo() {
    let points = |civ: &str| {
        let (mut game, city) = capital(civ);
        for (district, building) in [("commercial_hub", "market"), ("campus", "library")] {
            install_test_district(&mut game, city, district);
            let city = game.cities.get_mut(&city).unwrap();
            city.buildings.push(Name::new(building));
        }
        let points = game.great_person_points_per_turn(0);
        (points["merchant"], points["scientist"])
    };
    assert_eq!(points("Rome"), (2.0, 2.0));
    assert_eq!(points("Kongo"), (3.0, 2.0));
}

#[test]
fn league_nkisi_pays_more_faith_and_merchant_points_move_to_mbande() {
    use crate::setup::BaseRuleset;
    for rules in [BaseRuleset::Bbg, BaseRuleset::CplPractice] {
        let (mut g, city) = capital("Kongo");
        g.base_ruleset = rules;
        g.rules = crate::rules::Rules::base(rules);
        g.grant_great_work(0, "art", 0, "donatello");
        let works = BTreeMap::from([
            ("relic".to_string(), 1),
            ("artifact".to_string(), 1),
            ("art".to_string(), 1),
        ]);
        for leader in [None, Some("LEADER_MVEMBA"), Some("LEADER_NZINGA_MBANDE")] {
            if let Some(name) = leader {
                Arc::make_mut(&mut Arc::make_mut(&mut g.host).observed_leader_types)
                    .insert(0, name.to_string());
            }
            close(
                g.leader_great_work_yields(0, city, &works),
                [6., 6., 12., 0., 0., 6.],
            );
            for kind in ["writer", "artist", "musician"] {
                assert_eq!(g.leader_great_person_pct(0, kind), 50.);
            }
            assert_eq!(
                g.leader_great_person_pct(0, "merchant"),
                if leader == Some("LEADER_NZINGA_MBANDE") {
                    50.
                } else {
                    0.
                }
            );
        }
    }
}

/// The logged Polish game, 11 readings: Chiefdom one Economic and one
/// Wildcard slot, Monarchy and Theocracy one Military slot fewer and one
/// Wildcard more than the government's own.
#[test]
fn poland_trades_one_military_slot_for_a_wildcard() {
    let slots = |civ: &str, government: &str| {
        let (mut game, _) = capital(civ);
        game.players[0].government = Some(government.to_string());
        let slots = game.gov_slots(0);
        [
            slots.military,
            slots.economic,
            slots.diplomatic,
            slots.wildcard,
        ]
    };
    assert_eq!(slots("Rome", "chiefdom"), [1, 1, 0, 0]);
    assert_eq!(slots("Poland", "chiefdom"), [0, 1, 0, 1]);
    for government in ["monarchy", "theocracy"] {
        let [military, economic, diplomatic, wildcard] = slots("Rome", government);
        assert_eq!(
            slots("Poland", government),
            [military - 1, economic, diplomatic, wildcard + 1]
        );
    }
    // A government with no Military slot has none to trade.
    assert_eq!(
        slots("Poland", "classical_republic"),
        slots("Rome", "classical_republic")
    );
}

#[test]
fn league_poland_must_complete_early_empire_to_seat_two_economic_cards() {
    use crate::setup::BaseRuleset;
    for base_ruleset in [BaseRuleset::Bbg, BaseRuleset::CplPractice] {
        let mut g = Game::new_with(GameOptions {
            base_ruleset,
            ..GameOptions::new(2, 24, 16, 207, 40, 0)
        });
        g.players[0].civ = "Poland".to_owned();
        g.players[0].civics.insert(crate::name!("code_of_laws"));
        g.players[0].civic = Some("early_empire".to_owned());
        g.apply(
            0,
            &Action::Government {
                government: crate::name!("chiefdom"),
            },
        )
        .unwrap();
        let put = |key| Action::SlotPolicy {
            policy: Name::new(key),
        };
        g.apply(0, &put("god_king")).unwrap();

        let slots = g.gov_slots(0);
        assert_eq!((slots.military, slots.economic, slots.wildcard), (1, 1, 0));
        assert!(g.leader_claims_land_around(0, "fort"));
        assert!(g.leader_claims_land_around(0, "encampment"));
        let menu = g.legal_actions(0);
        assert!(menu.contains(&put("discipline")));
        assert!(!menu.contains(&put("urban_planning")));
        assert!(g.apply(0, &put("urban_planning")).is_err());

        g.players[0].civic = None;
        g.players[0].civics.insert(crate::name!("early_empire"));
        let slots = g.gov_slots(0);
        assert_eq!((slots.military, slots.economic, slots.wildcard), (0, 1, 1));
        assert!(g.legal_actions(0).contains(&put("urban_planning")));
        g.apply(0, &put("urban_planning")).unwrap();
        assert_eq!(g.players[0].policies.len(), 2);
    }
}

#[test]
fn a_polish_encampment_claims_the_land_around_it() {
    let claimed = |civ: &str| {
        let (mut game, city) = capital(civ);
        let center = game.cities[&city].pos;
        let site = game
            .wdisk(center, 2)
            .into_iter()
            .find(|&at| {
                game.wdist(at, center) == 2
                    && game
                        .nbrs(at)
                        .iter()
                        .any(|next| game.map.tiles[next].owner_city.is_none())
            })
            .unwrap();
        game.players[0].techs.insert(crate::name!("bronze_working"));
        let tile = game.map.tiles.get_mut(&site).unwrap();
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
        tile.owner_city = Some(city);
        game.cities.get_mut(&city).unwrap().owned_tiles.push(site);
        let free: Vec<Pos> = game
            .nbrs(site)
            .into_iter()
            .filter(|next| game.map.tiles[next].owner_city.is_none())
            .collect();
        assert!(game.complete_item(
            0,
            city,
            &Item::District {
                district: crate::name!("encampment"),
                pos: site,
            },
        ));
        free.iter()
            .all(|at| game.map.tiles[at].owner_city == Some(city))
    };
    assert!(!claimed("Rome"));
    assert!(claimed("Poland"));
}

#[test]
fn an_improvement_claims_the_land_around_it() {
    let claimed = |civ: &str, improvement: &str| {
        let (mut game, city) = capital(civ);
        let center = game.cities[&city].pos;
        let site = game
            .wdisk(center, 2)
            .into_iter()
            .find(|&at| game.wdist(at, center) == 2)
            .unwrap();
        let (terrain, resource, tech, unit) = match improvement {
            "fort" => ("plains", None, "siege_tactics", "military_engineer"),
            "pasture" => ("plains", Some("sheep"), "animal_husbandry", "builder"),
            "mine" => ("plains", Some("copper"), "mining", "builder"),
            _ => ("coast", Some("fish"), "sailing", "builder"),
        };
        let tile = game.map.tiles.get_mut(&site).unwrap();
        tile.terrain = Name::new(terrain);
        tile.feature = None;
        tile.resource = resource.map(Name::new);
        tile.improvement = None;
        tile.hills = false;
        tile.owner_city = Some(city);
        game.cities.get_mut(&city).unwrap().owned_tiles.push(site);
        game.players[0].techs.insert(Name::new(tech));
        let unit = game.spawn_test_unit(unit, 0, site);
        let free: Vec<Pos> = game
            .nbrs(site)
            .into_iter()
            .filter(|next| game.map.tiles[next].owner_city.is_none())
            .collect();
        assert!(!free.is_empty());
        game.apply(
            0,
            &Action::Improve {
                unit,
                improvement: Name::new(improvement),
            },
        )
        .unwrap();
        free.iter()
            .all(|at| game.map.tiles[at].owner_city == Some(city))
    };
    for (civ, improvement) in [
        ("Poland", "fort"),
        ("Maori", "fishing_boats"),
        ("Australia", "pasture"),
        ("Gaul", "mine"),
    ] {
        assert!(claimed(civ, improvement), "{civ}");
        assert!(!claimed("Rome", improvement), "{improvement}");
    }
}

#[test]
fn ambiorix_is_paid_culture_for_the_fighters_he_trains() {
    let culture = |civ: &str, unit: &str| {
        let (mut game, city) = capital(civ);
        game.game_speed = GameSpeed::Online;
        let before = game.players[0].civic_overflow;
        let item = Item::Unit {
            unit: Name::new(unit),
        };
        assert!(game.complete_item(0, city, &item));
        game.players[0].civic_overflow - before
    };
    // A fifth of a Warrior's 40, which Online halves.
    assert_eq!(culture("Gaul", "warrior"), 4.0);
    assert_eq!(culture("Gaul", "builder"), 0.0);
    assert_eq!(culture("Rome", "warrior"), 0.0);
}

/// 686 logged city-turns of Sundiata Keita, in founded and taken cities, all paid this.
#[test]
fn sundiata_keita_is_paid_for_writings_and_mansa_musa_is_not() {
    for (civ, leader, more) in [
        (
            "Mali",
            "LEADER_SUNDIATA_KEITA",
            [0.0, 2.0, 4.0, 0.0, 0.0, 0.0],
        ),
        ("Mali", "LEADER_MANSA_MUSA", [0.0; 6]),
        ("Rome", "LEADER_TRAJAN", [0.0; 6]),
    ] {
        let (mut game, city) = capital(civ);
        Arc::make_mut(&mut game.observed_leader_types).insert(0, leader.to_string());
        let amphitheater = crate::name!("amphitheater");
        install_test_district(&mut game, city, "theater_square");
        let buildings = &mut game.cities.get_mut(&city).unwrap().buildings;
        buildings.push(amphitheater);
        for works in 1..=2 {
            game.grant_great_work(0, "writing", 0, "homer");
            game.board_written();
            let count = std::iter::once(("writing".to_string(), works)).collect();
            let pays = game.leader_great_work_yields(0, city, &count);
            close(pays, more.map(|one| one * works as f64));
        }
        let with = game.city_yields(city);
        Arc::make_mut(&mut game.observed_leader_types).remove(&0);
        game.board_written();
        let without = game.city_yields(city);
        assert_eq!(with.gold - without.gold, 2.0 * more[2], "{leader}");
        let production = with.production - without.production;
        assert!((production - 2.0 * more[1]).abs() < 1e-6, "{leader}");
    }
}

#[test]
fn sundiata_keita_pays_a_fifth_less_gold_for_a_great_person() {
    let (mut game, _) = capital("Mali");
    // The full prices of 30, 60, 120 and 17 missing points, and what the game asked.
    for (full, asked) in [
        (650.0, 521.0),
        (1_100.0, 881.0),
        (2_000.0, 1_602.0),
        (455.0, 365.0),
    ] {
        assert_eq!(game.leader_patronage_gold(0, full), full);
        let mut keita = game.clone();
        Arc::make_mut(&mut keita.observed_leader_types).insert(0, "LEADER_SUNDIATA_KEITA".into());
        assert_eq!(keita.leader_patronage_gold(0, full), asked);
    }
    let price = |game: &Game, with: &str| {
        (game.great_person_patronage_price(0, "scientist", with)).unwrap()
    };
    let (gold, faith) = (price(&game, "gold"), price(&game, "faith"));
    Arc::make_mut(&mut game.observed_leader_types).insert(0, "LEADER_SUNDIATA_KEITA".into());
    game.board_written();
    assert_eq!(price(&game, "gold"), game.leader_patronage_gold(0, gold));
    assert!(price(&game, "gold") < gold);
    assert_eq!(price(&game, "faith"), faith, "Faith costs what it did");
}
