use super::*;

/// Player 0's city under Rome, whose trait speeds none of these builds, and its center.
fn board() -> (Game, u32, Pos) {
    let mut g = Game::new_full(2, 24, 16, 91_986, 120, 0, false);
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|id| g.units[id].kind == "settler")
        .unwrap();
    let center = g.units[&settler].pos;
    let cid = g.found_city_for(0, center, None);
    g.remove_unit(settler);
    g.map.clear_rivers();
    g.players[0].civ = "Rome".to_string();
    (g, cid, center)
}

fn unit(name: &str) -> Item {
    Item::Unit {
        unit: Name::new(name),
    }
}

fn building(name: &str) -> Item {
    Item::Building {
        building: Name::new(name),
    }
}

fn project(name: &str) -> Item {
    Item::Project {
        project: Name::new(name),
    }
}

/// By how many percent the build is sped up.
fn pct(g: &Game, cid: u32, item: &Item) -> i64 {
    let pid = g.cities[&cid].owner;
    ((g.item_prod_mult(pid, cid, Some(item)) - 1.0) * 100.0).round() as i64
}

#[test]
fn the_leagues_intelligence_agency_trains_spies_faster_in_every_city() {
    use crate::setup::BaseRuleset;
    for (base, gain) in [(BaseRuleset::Civ6, 0), (BaseRuleset::Bbg, 50)] {
        let (mut g, plaza, _) = board();
        g.base_ruleset = base;
        g.rules = crate::rules::Rules::base(base);
        let settler = (g.player_unit_ids(1).into_iter())
            .find(|id| g.units[id].kind == "settler")
            .unwrap();
        let remote = g.place_city(0, g.units[&settler].pos, None);
        g.remove_unit(settler);
        install_test_district(&mut g, plaza, "government_plaza");
        let speed = |g: &Game| [pct(g, remote, &unit("spy")), pct(g, remote, &unit("scout"))];
        let before = speed(&g);
        let agency = crate::name!("intelligence_agency");
        g.cities.get_mut(&plaza).unwrap().buildings.push(agency);
        assert_eq!(speed(&g), [before[0] + gain, before[1]], "{base:?}");
    }
}

#[test]
fn league_throne_trains_military_in_every_city_instead_of_rewarding_captures() {
    use crate::setup::{BaseRuleset, GameSpeed};
    let throne = crate::name!("warlords_throne");
    for base in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        let (mut g, plaza, _) = board();
        g.base_ruleset = base;
        g.rules = crate::rules::Rules::base(base);
        let settler = g
            .player_unit_ids(1)
            .into_iter()
            .find(|id| g.units[id].kind == "settler")
            .unwrap();
        let remote = g.place_city(0, g.units[&settler].pos, None);
        g.remove_unit(settler);
        install_test_district(&mut g, plaza, "government_plaza");
        let speed = |g: &Game| {
            [
                pct(g, plaza, &unit("warrior")),
                pct(g, remote, &unit("jet_fighter")),
                pct(g, remote, &unit("military_engineer")),
                pct(g, remote, &unit("settler")),
            ]
        };
        let normal = speed(&g);
        let discount = g.unit_maintenance_discount(0);
        let foreign = g.unit_maintenance_discount(1);
        let league = base.uses_bbg();
        g.cities.get_mut(&plaza).unwrap().buildings.push(throne);
        let gain = if league { 25 } else { 0 };
        assert_eq!(
            speed(&g),
            [normal[0] + gain, normal[1] + gain, normal[2], normal[3]],
            "{base:?}"
        );
        assert_eq!(
            g.unit_maintenance_discount(0) - discount,
            if league { 1.0 } else { 0.0 }
        );
        assert_eq!(g.unit_maintenance_discount(1), foreign);
        let capture = |effect: Name| g.city_building_effect(&g.cities[&plaza], effect);
        assert_eq!(
            capture(crate::name!("capture_city_duration")),
            if league { 0.0 } else { 5.0 }
        );
        assert_eq!(
            capture(crate::name!("capture_city_production_pct")),
            if league { 0.0 } else { 20.0 }
        );
        g.game_speed = GameSpeed::Online;
        assert_eq!(
            g.strategic_stockpile_capacity(0),
            if league { 40.0 } else { 25.0 }
        );
        g.cities
            .get_mut(&plaza)
            .unwrap()
            .pillaged_buildings
            .insert(throne);
        assert_eq!(speed(&g), normal);
        assert_eq!(g.unit_maintenance_discount(0), discount);
        assert_eq!(g.strategic_stockpile_capacity(0), 25.0);
    }
}

#[test]
fn league_england_gives_the_industrial_construction_bonus_to_steam_alone() {
    use crate::setup::BaseRuleset;
    for base in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        let (mut g, cid, _) = board();
        g.base_ruleset = base;
        g.rules = crate::rules::Rules::base(base);
        g.players[0].civ = "England".into();
        for leader in ["LEADER_VICTORIA", "LEADER_VICTORIA_ALT", "LEADER_ELIZABETH"] {
            std::sync::Arc::make_mut(&mut g.observed_leader_types).insert(0, leader.to_owned());
            let expected = if !base.uses_bbg() || leader == "LEADER_VICTORIA_ALT" {
                20
            } else {
                0
            };
            assert_eq!(pct(&g, cid, &building("workshop")), expected);
            assert_eq!(pct(&g, cid, &building("lighthouse")), 0);
        }
    }
}

#[test]
fn a_card_speeds_the_builds_it_names_and_no_others() {
    let (mut g, cid, pos) = board();
    let district = |name: &str| Item::District {
        district: Name::new(name),
        pos,
    };
    let wonder = |name: &str| Item::Wonder {
        wonder: Name::new(name),
        pos,
    };
    let cards = [
        (
            "agoge",
            50,
            vec![unit("warrior"), unit("spearman"), unit("archer")],
            unit("horseman"),
        ),
        ("maneuver", 50, vec![unit("horseman")], unit("warrior")),
        ("ilkum", 30, vec![unit("builder")], unit("settler")),
        ("colonization", 50, vec![unit("settler")], unit("builder")),
        (
            "maritime_industries",
            100,
            vec![unit("galley")],
            unit("warrior"),
        ),
        (
            "international_waters",
            100,
            vec![unit("destroyer")],
            unit("aircraft_carrier"),
        ),
        (
            "letters_of_marque",
            100,
            vec![unit("privateer")],
            unit("frigate"),
        ),
        (
            "strategic_air_force",
            50,
            vec![unit("aircraft_carrier"), unit("jet_bomber")],
            unit("bomber"),
        ),
        ("machiavellianism", 50, vec![unit("spy")], unit("trader")),
        (
            "future_victory_domination",
            50,
            vec![unit("giant_death_robot")],
            unit("warrior"),
        ),
        ("limes", 100, vec![building("walls")], building("monument")),
        (
            "veterancy",
            30,
            vec![
                district("encampment"),
                district("harbor"),
                building("barracks"),
                building("lighthouse"),
            ],
            building("library"),
        ),
        (
            "corvee",
            15,
            vec![wonder("pyramids"), wonder("oracle")],
            wonder("alhambra"),
        ),
        (
            "gothic_architecture",
            15,
            vec![wonder("pyramids"), wonder("taj_mahal")],
            wonder("big_ben"),
        ),
        (
            "skyscrapers",
            15,
            vec![wonder("pyramids"), wonder("big_ben")],
            building("monument"),
        ),
        (
            "rogue_state",
            50,
            vec![
                project("manhattan_project"),
                project("build_nuclear_device"),
            ],
            project("launch_moon_landing"),
        ),
        (
            "automated_workforce",
            20,
            vec![project("launch_moon_landing")],
            building("monument"),
        ),
    ];
    for (card, by, sped_up, left_alone) in cards {
        for item in sped_up.iter().chain([&left_alone]) {
            assert_eq!(pct(&g, cid, item), 0, "{item:?} without {card}");
        }
        g.players[0].policies.insert(Name::new(card));
        for item in &sped_up {
            assert_eq!(pct(&g, cid, item), by, "{item:?} under {card}");
        }
        assert_eq!(pct(&g, cid, &left_alone), 0, "{left_alone:?} under {card}");
        g.players[0].policies.remove(&Name::new(card));
    }
}

#[test]
fn a_pantheon_speeds_early_soldiers_early_wonders_or_a_first_district() {
    let (mut g, cid, pos) = board();
    let campus = Item::District {
        district: crate::name!("campus"),
        pos,
    };
    let [pyramids, alhambra] = ["pyramids", "alhambra"].map(|wonder| Item::Wonder {
        wonder: Name::new(wonder),
        pos,
    });
    g.players[0].pantheon = Some("god_of_the_forge".to_string());
    assert_eq!(pct(&g, cid, &unit("swordsman")), 25);
    assert_eq!(pct(&g, cid, &unit("crossbowman")), 0);
    assert_eq!(pct(&g, cid, &unit("settler")), 0);

    g.players[0].pantheon = Some("monument_to_the_gods".to_string());
    assert_eq!(pct(&g, cid, &pyramids), 15);
    assert_eq!(pct(&g, cid, &alhambra), 0);

    g.players[0].pantheon = Some("city_patron_goddess".to_string());
    let first = |g: &Game| g.order_production_pct(&g.cities[&cid], OrderKind::District);
    assert_eq!(first(&g), 25.0);
    assert_eq!(
        pct(&g, cid, &campus),
        0,
        "it is in the city's own Production"
    );
    let districts = &mut g.cities.get_mut(&cid).unwrap().districts;
    districts.insert(crate::name!("holy_site"), pos);
    assert_eq!(first(&g), 0.0, "no longer the city's first");
}

/// `2f8b28`: a percentage for any district joins the ones for Amenities and Loyalty.
#[test]
fn a_percentage_for_every_district_adds_to_the_city_s_own_instead_of_multiplying() {
    let (mut g, cid, pos) = board();
    let campus = Item::District {
        district: crate::name!("campus"),
        pos,
    };
    g.cities.get_mut(&cid).unwrap().loyalty = 100.0;
    let loyal = g.city_yields(cid).production;
    // Wavering Loyalty takes 25 points of the same base.
    g.cities.get_mut(&cid).unwrap().loyalty = 70.0;
    let wavering = g.city_yields(cid).production;
    assert!(wavering < loyal);

    g.players[0].pantheon = Some("city_patron_goddess".to_string());
    assert_eq!(g.city_yields(cid).production, wavering, "nothing on order");
    assert!((g.city_production_for_item(cid, &campus) - loyal).abs() < 1e-9);
    g.cities.get_mut(&cid).unwrap().queue = vec![campus.clone()];
    g.board_written();
    assert!((g.city_yields(cid).production - loyal).abs() < 1e-9);
    assert!((g.city_production_for_item(cid, &unit("warrior")) - wavering).abs() < 1e-9);
}

#[test]
fn a_city_state_trains_builders_and_its_first_ten_soldiers_faster() {
    let (mut g, cid, pos) = board();
    g.players[0].is_minor = true;
    for id in g.player_unit_ids(0) {
        g.remove_unit(id);
    }
    for soldiers in 0..10 {
        assert_eq!(pct(&g, cid, &unit("warrior")), 200, "with {soldiers}");
        g.spawn_unit("warrior", 0, pos);
    }
    assert_eq!(pct(&g, cid, &unit("warrior")), 0, "with ten");
    assert_eq!(pct(&g, cid, &unit("builder")), 200);
    assert_eq!(pct(&g, cid, &unit("trader")), 0);
    assert_eq!(pct(&g, cid, &building("walls")), 200);
    assert_eq!(pct(&g, cid, &building("monument")), 0);
}

/// The menu, the price, the work already begun and the shop all ask the one question.
#[test]
fn a_building_congress_forbids_cannot_be_begun_worked_on_or_bought() {
    let (mut g, cid, _) = board();
    let monument = building("monument");
    // Rome's cities come with one.
    g.cities.get_mut(&cid).unwrap().buildings.clear();
    g.players[0].gold = 10_000.0;
    let treaty = |target: &str| CongressEffect {
        resolution: "urban_development_treaty".into(),
        outcome: "B".into(),
        target: target.into(),
        expires: g.turn + 30,
    };
    let (elsewhere, here) = (treaty("campus"), treaty("city_center"));

    g.active_congress_effects.push(elsewhere);
    assert!(g.can_produce(0, cid, &monument));
    assert!(g.item_cost_for_city(0, cid, &monument).is_finite());
    assert_eq!(pct(&g, cid, &monument), 0);

    g.active_congress_effects.push(here);
    assert!(!g.can_produce(0, cid, &monument));
    assert!(g.item_cost_for_city(0, cid, &monument).is_infinite());
    assert_eq!(g.item_prod_mult(0, cid, Some(&monument)), 0.0);
    let refused = g.do_buy_building(0, cid, "monument", "gold").unwrap_err();
    assert_eq!(refused, "World Congress prohibits that building");
}
