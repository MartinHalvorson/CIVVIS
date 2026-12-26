use super::*;
use crate::name::Name;

fn scientist_game(seed: u64) -> (Game, u32, Pos) {
    let mut game = Game::new_full(1, 24, 16, seed, 300, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    let city = game.found_city_for(0, game.units[&settler].pos, None);
    let campus = install_test_district(&mut game, city, "campus");
    (game, city, campus)
}

fn set_test_city_amenity_surplus(game: &mut Game, city: u32, surplus: i64) {
    std::sync::Arc::make_mut(&mut game.observed_city_amenity_adjustments).remove(&city);
    let modeled = game.city_amenity_surplus(&game.cities[&city]);
    std::sync::Arc::make_mut(&mut game.observed_city_amenity_adjustments)
        .insert(city, surplus - modeled);
}

fn great_person_points(game: &Game, kind: &str) -> f64 {
    game.great_person_points_per_turn(0)
        .get(kind)
        .copied()
        .unwrap_or(0.0)
}

fn assert_close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-9,
        "expected {expected}, got {actual}"
    );
}

#[cfg(any())]
fn scottish_enlightenment_scales_happy_and_ecstatic_yields_and_gpp() {
    let (mut scotland, city, campus) = scientist_game(95_010);
    scotland.players[0].civ = "Scotland".to_string();
    install_test_district(&mut scotland, city, "industrial_zone");
    // Rome keeps precisely the same board and normal Happiness band. It is a
    // control for Scotland's source-specific portion of the additive percent
    // sum, independent of any unrelated city modifiers in the fixture.
    let mut rome = scotland.clone();
    rome.players[0].civ = "Rome".to_string();

    set_test_city_amenity_surplus(&mut scotland, city, 0);
    set_test_city_amenity_surplus(&mut rome, city, 0);
    assert_eq!(scotland.city_happiness(&scotland.cities[&city]), "content");
    let scotland_content = scotland.city_yields(city);
    let rome_content = rome.city_yields(city);
    assert_close(scotland_content.science, rome_content.science);
    assert_close(scotland_content.production, rome_content.production);
    assert_close(
        great_person_points(&scotland, "scientist"),
        great_person_points(&rome, "scientist"),
    );
    assert_close(
        great_person_points(&scotland, "engineer"),
        great_person_points(&rome, "engineer"),
    );

    set_test_city_amenity_surplus(&mut scotland, city, 3);
    set_test_city_amenity_surplus(&mut rome, city, 3);
    assert_eq!(scotland.city_happiness(&scotland.cities[&city]), "happy");
    let scotland_happy = scotland.city_yields(city);
    let rome_happy = rome.city_yields(city);
    // Scotland's +5% is half of the normal Happy +10% band, while its Great
    // Person modifiers give one point from each exact active district.
    assert_close(
        scotland_happy.science - rome_happy.science,
        (rome_happy.science - rome_content.science) / 2.0,
    );
    assert_close(
        scotland_happy.production - rome_happy.production,
        (rome_happy.production - rome_content.production) / 2.0,
    );
    assert_close(
        great_person_points(&scotland, "scientist") - great_person_points(&rome, "scientist"),
        1.0,
    );
    assert_close(
        great_person_points(&scotland, "engineer") - great_person_points(&rome, "engineer"),
        1.0,
    );

    set_test_city_amenity_surplus(&mut scotland, city, 5);
    set_test_city_amenity_surplus(&mut rome, city, 5);
    assert_eq!(scotland.city_happiness(&scotland.cities[&city]), "ecstatic");
    let scotland_ecstatic = scotland.city_yields(city);
    let rome_ecstatic = rome.city_yields(city);
    // Ecstatic doubles every Scottish Enlightenment amount: +10% yields and
    // two points from each matching district.
    assert_close(
        scotland_ecstatic.science - rome_ecstatic.science,
        (rome_ecstatic.science - rome_content.science) / 2.0,
    );
    assert_close(
        scotland_ecstatic.production - rome_ecstatic.production,
        (rome_ecstatic.production - rome_content.production) / 2.0,
    );
    assert_close(
        great_person_points(&scotland, "scientist") - great_person_points(&rome, "scientist"),
        2.0,
    );
    assert_close(
        great_person_points(&scotland, "engineer") - great_person_points(&rome, "engineer"),
        2.0,
    );

    // The source requirements name the active Campus exactly; a pillaged one
    // removes both its ordinary and Scottish Scientist points.
    scotland.map.tiles.get_mut(&campus).unwrap().pillaged = true;
    rome.map.tiles.get_mut(&campus).unwrap().pillaged = true;
    assert_close(
        great_person_points(&scotland, "scientist"),
        great_person_points(&rome, "scientist"),
    );
}

fn recruit_current_scientist(game: &mut Game) -> String {
    let expected = game
        .current_great_person("scientist")
        .unwrap()
        .0
        .to_string();
    let cost = game.gp_cost(0, "scientist");
    game.players[0].gpp.insert("scientist".to_string(), cost);
    game.claim_great_person(0, "scientist", None).unwrap();
    assert_eq!(game.players[0].great_people.last(), Some(&expected));
    expected
}

fn recruit_current_engineer(game: &mut Game) -> String {
    let expected = game.current_great_person("engineer").unwrap().0.to_string();
    let cost = game.gp_cost(0, "engineer");
    game.players[0].gpp.insert("engineer".to_string(), cost);
    game.claim_great_person(0, "engineer", None).unwrap();
    assert_eq!(game.players[0].great_people.last(), Some(&expected));
    expected
}

fn recruit_current_merchant(game: &mut Game) -> String {
    let expected = game.current_great_person("merchant").unwrap().0.to_string();
    let cost = game.gp_cost(0, "merchant");
    game.players[0].gpp.insert("merchant".to_string(), cost);
    game.claim_great_person(0, "merchant", None).unwrap();
    assert_eq!(game.players[0].great_people.last(), Some(&expected));
    expected
}

/// Move the global market on to a named individual by retiring everyone their
/// class offers first.
///
/// ⚠ THESE TESTS USED TO WALK THE QUEUE BY POSITION, and #2377 took the roster
/// from 65 individuals to 147. `Game::current_great_person` offers the lowest
/// era first and breaks ties alphabetically by id, so filling in Gathering
/// Storm's Classical Scientists put `aryabhata` in front of `hypatia` and every
/// "the third Scientist is Newton" assertion below became a statement about the
/// roster's length rather than about the person it names. Naming the person is
/// the assertion each of these tests was always making.
fn skip_to_great_person(game: &mut Game, id: &str) {
    let target = &game.rules.great_people[id];
    let kind = target.kind.clone();
    let target_era = target.era;
    let cost = game.great_person_market_cost(target);
    let earlier: Vec<String> = game
        .rules
        .great_people
        .iter()
        .filter(|(_, spec)| spec.kind == kind && spec.era < target_era)
        .map(|(other, _)| other.to_string())
        .collect();
    game.retired_great_people.extend(earlier);
    game.name_great_person_offer(&kind, Some(id), cost);
}

fn recruit_current_military_person(game: &mut Game, kind: &str) -> String {
    let expected = game.current_great_person(kind).unwrap().0.to_string();
    let cost = game.gp_cost(0, kind);
    game.players[0].gpp.insert(kind.to_string(), cost);
    game.claim_great_person(0, kind, None).unwrap();
    assert_eq!(game.players[0].great_people.last(), Some(&expected));
    super::great_commanders::field::tests::retire_wherever_they_can(game, 0, &expected);
    expected
}

#[cfg(any())]
fn scientist_eurekas_use_their_named_technology_and_era_limits() {
    for (id, named, lo, hi, draws) in [
        ("aryabhata", None, 1, 2, 3),
        ("euclid", Some("mathematics"), 2, 2, 1),
        ("abu_al_qasim_al_zahrawi", None, 2, 3, 1),
        ("emilie_du_chatelet", None, 3, 4, 3),
        ("dmitri_mendeleev", Some("chemistry"), 4, 4, 1),
        ("james_young", None, 4, 5, 2),
        ("alan_turing", Some("computers"), 5, 5, 1),
        ("erwin_schrodinger", None, 6, 7, 3),
    ] {
        let (mut game, _, _) = scientist_game(95_023);
        skip_to_great_person(&mut game, id);
        let before = game.players[0].boosted_techs.clone();
        assert_eq!(recruit_current_scientist(&mut game), id);
        let player = &game.players[0];
        let mut earned = player
            .boosted_techs
            .difference(&before)
            .copied()
            .collect::<std::collections::BTreeSet<_>>();
        if let Some(target) = named {
            assert!(
                earned.remove(&Name::new(target)),
                "{id} should boost {target}"
            );
        }
        assert_eq!(earned.len(), draws, "{id}");
        for tech in earned {
            assert!(
                (lo..=hi).contains(&game.rules.techs[tech].era),
                "{id} boosted {tech}"
            );
            assert!(game.banked_science(0, tech) > 0.0);
        }
        assert!(!player
            .counters
            .contains_key("great_person:research_lab_science"));
    }
}

#[cfg(any())]
fn known_named_tech_and_an_exhausted_era_cannot_turn_into_extra_eurekas() {
    let (mut game, _, _) = scientist_game(95_024);
    skip_to_great_person(&mut game, "alan_turing");
    let computers = crate::name!("computers");
    game.grant_eureka(0, computers);
    for (name, tech) in game.rules.techs.iter() {
        if tech.era == 5 {
            game.players[0].techs.insert(*name);
        }
    }
    let before = game.players[0].boosted_techs.clone();
    assert_eq!(recruit_current_scientist(&mut game), "alan_turing");
    assert_eq!(game.players[0].boosted_techs, before);
    assert!(!game.players[0].techs.contains(&computers));
}

#[cfg(any())]
fn zhang_heng_finishes_only_the_boosted_technology_and_clears_its_research() {
    let (mut game, _, _) = scientist_game(95_025);
    skip_to_great_person(&mut game, "zhang_heng");
    let engineering = crate::name!("engineering");
    let mathematics = crate::name!("mathematics");
    let navigation = crate::name!("celestial_navigation");
    game.players[0].techs.insert(navigation);
    game.grant_eureka(0, engineering);
    game.players[0].research = Some("engineering".to_owned());
    game.players[0].research_progress = 12.0;
    let before = game.players[0].boosted_techs.len();
    assert_eq!(recruit_current_scientist(&mut game), "zhang_heng");
    let p = &game.players[0];
    assert_eq!(p.boosted_techs.len(), before);
    assert!(p.boosted_techs.contains(&mathematics));
    assert!(!p.techs.contains(&mathematics));
    assert!(p.techs.contains(&engineering));
    assert!(!p.boosted_techs.contains(&engineering));
    assert!(!p.banked_eurekas.contains_key(&engineering));
    assert!(p.research.is_none());
    assert_eq!(p.research_progress, 0.0);
    assert_eq!(p.counters["tree_completions:engineering"], 1);
    assert!(!p
        .counters
        .contains_key("tree_completions:celestial_navigation"));
}

#[cfg(any())]
fn several_unrestricted_boosts_keep_the_same_draw_order_as_single_awards() {
    let (mut batch, _, _) = scientist_game(95_026);
    let mut singles = batch.clone();
    for techs in [true, false] {
        batch.grant_random_boosts(0, 5, techs);
        for _ in 0..5 {
            singles.grant_random_boosts(0, 1, techs);
        }
    }
    assert_eq!(
        batch.players[0].boosted_techs,
        singles.players[0].boosted_techs
    );
    assert_eq!(
        batch.players[0].boosted_civics,
        singles.players[0].boosted_civics
    );
    assert_eq!(batch.rng.below(1000), singles.rng.below(1000));
}

#[cfg(any())]
fn named_scientists_grant_exact_buildings_science_and_era_boosts() {
    let (mut game, city, _) = scientist_game(95_001);
    let initial_science = game.city_yields(city).science;
    let initial_boosts = game.players[0].boosted_techs.clone();

    skip_to_great_person(&mut game, "hypatia");
    assert_eq!(recruit_current_scientist(&mut game), "hypatia");
    assert!(game.cities[&city]
        .buildings
        .contains(&crate::name!("library")));
    assert_eq!(game.players[0].boosted_techs, initial_boosts);
    assert!(
        (game.city_yields(city).science
            - initial_science
            - (game.rules.buildings["library"].yields.science + 1.0))
            .abs()
            < 1e-9
    );

    let before_khayyam = game.city_yields(city).science;
    let before_civics = game.players[0].boosted_civics.clone();
    skip_to_great_person(&mut game, "omar_khayyam");
    assert_eq!(recruit_current_scientist(&mut game), "omar_khayyam");
    let after_khayyam = game.players[0].boosted_techs.clone();
    let techs: Vec<Name> = after_khayyam.difference(&initial_boosts).copied().collect();
    let civics = &game.players[0].boosted_civics;
    let civics: Vec<Name> = civics.difference(&before_civics).copied().collect();
    assert_eq!(techs.len(), 2);
    assert_eq!(civics.len(), 1);
    assert!(techs
        .iter()
        .all(|t| (2..=3).contains(&game.rules.techs[t].era)));
    assert!(civics
        .iter()
        .all(|c| (2..=3).contains(&game.rules.civics[c].era)));
    assert_close(game.city_yields(city).science, before_khayyam);

    let before_newton = game.city_yields(city).science;
    skip_to_great_person(&mut game, "isaac_newton");
    assert_eq!(recruit_current_scientist(&mut game), "isaac_newton");
    assert!(game.cities[&city]
        .buildings
        .contains(&crate::name!("university")));
    assert_eq!(game.players[0].boosted_techs, after_khayyam);
    assert!(
        (game.city_yields(city).science
            - before_newton
            - (game.rules.buildings["university"].yields.science + 2.0))
            .abs()
            < 1e-9
    );

    game.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("research_lab"));
    game.cities
        .get_mut(&city)
        .unwrap()
        .building_eras
        .insert(crate::name!("research_lab"), game.world_era);
    let before_einstein = game.city_yields(city).science;
    let boosts_before_einstein = game.players[0].boosted_techs.clone();

    skip_to_great_person(&mut game, "albert_einstein");
    assert_eq!(recruit_current_scientist(&mut game), "albert_einstein");
    assert!((game.city_yields(city).science - before_einstein - 4.0).abs() < 1e-9);
    let new_boosts: Vec<&Name> = game.players[0]
        .boosted_techs
        .difference(&boosts_before_einstein)
        .collect();
    assert_eq!(new_boosts.len(), 1);
    assert!((5..=6).contains(&game.rules.techs[new_boosts[0]].era));

    let active_science = game.city_yields(city).science;
    game.cities
        .get_mut(&city)
        .unwrap()
        .pillaged_buildings
        .insert(crate::name!("research_lab"));
    assert!((active_science - game.city_yields(city).science - 7.0).abs() < 1e-9);
    game.cities
        .get_mut(&city)
        .unwrap()
        .pillaged_buildings
        .remove(&Name::new("research_lab"));

    let restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    assert_eq!(restored.city_yields(city), game.city_yields(city));
    assert_eq!(
        restored.players[0]
            .counters
            .get("great_person:research_lab_science"),
        Some(&4)
    );
}

#[cfg(any())]
fn great_scientist_yield_bonuses_apply_to_unique_building_families() {
    let (mut game, city, _) = scientist_game(95_002);
    game.players[0].civ = "Arabia".to_string();
    game.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .extend([crate::name!("library"), crate::name!("madrasa")]);
    game.players[0]
        .counters
        .insert("great_person:library_science".to_string(), 1);
    game.players[0]
        .counters
        .insert("great_person:university_science".to_string(), 2);
    let with_bonuses = game.city_yields(city).science;

    game.players[0]
        .counters
        .remove("great_person:library_science");
    game.players[0]
        .counters
        .remove("great_person:university_science");
    assert!((with_bonuses - game.city_yields(city).science - 3.0).abs() < 1e-9);
}

#[cfg(any())]
fn named_engineers_apply_exact_charges_wonder_gates_and_workshop_culture() {
    let mut game = Game::new_full(1, 24, 16, 95_003, 300, 0, false);
    // Great Engineer behavior is civilization-independent. Pin the fixture so
    // map-generation additions cannot indirectly select a yield-changing
    // civilization and turn this into a unique-ability test.
    game.players[0].civ = "Rome".to_string();
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    let city = game.found_city_for(0, game.units[&settler].pos, None);
    install_test_district(&mut game, city, "industrial_zone");
    game.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("workshop"));
    let wonder_site = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .find(|position| *position != game.cities[&city].pos)
        .unwrap();

    game.players[0].gpp.insert("engineer".to_string(), 60.0);
    assert_eq!(game.current_great_person("engineer").unwrap().1.era, 2);
    assert!(game.claim_great_person(0, "engineer", None).is_err());
    assert!(!game.retired_great_people.contains("imhotep"));

    game.cities.get_mut(&city).unwrap().queue = vec![Item::Wonder {
        wonder: crate::name!("pyramids"),
        pos: wonder_site,
    }];
    skip_to_great_person(&mut game, "imhotep");
    assert_eq!(recruit_current_engineer(&mut game), "imhotep");
    assert_eq!(game.cities[&city].production, 700.0);

    game.cities.get_mut(&city).unwrap().queue.clear();
    let culture_before = game.city_yields(city).culture;
    let boosts_before = game.players[0].boosted_techs.clone();
    skip_to_great_person(&mut game, "leonardo_da_vinci");
    assert_eq!(recruit_current_engineer(&mut game), "leonardo_da_vinci");
    assert!((game.city_yields(city).culture - culture_before - 3.0).abs() < 1e-9);
    let new_boosts: Vec<&Name> = game.players[0]
        .boosted_techs
        .difference(&boosts_before)
        .collect();
    assert_eq!(new_boosts.len(), 1);
    assert_eq!(game.rules.techs[new_boosts[0]].era, 5);

    game.cities.get_mut(&city).unwrap().production = 0.0;
    game.cities.get_mut(&city).unwrap().queue = vec![Item::Wonder {
        wonder: crate::name!("eiffel_tower"),
        pos: wonder_site,
    }];
    // The last Renaissance Engineer; Eiffel is the next era's.
    assert_eq!(
        game.current_great_person("engineer").unwrap().0,
        "mimar_sinan"
    );
    skip_to_great_person(&mut game, "gustave_eiffel");
    assert_eq!(recruit_current_engineer(&mut game), "gustave_eiffel");
    assert_eq!(game.cities[&city].production, 960.0);

    let active_workshop_culture = game.city_yields(city).culture;
    game.cities
        .get_mut(&city)
        .unwrap()
        .pillaged_buildings
        .insert(crate::name!("workshop"));
    assert!(active_workshop_culture - game.city_yields(city).culture >= 3.0 - 1e-9);
}

#[cfg(any())]
fn immediate_great_people_require_stock_activation_sites_and_complete_work_capacity() {
    let mut game = Game::new_full(1, 24, 16, 95_008, 300, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    let city = game.found_city_for(0, game.units[&settler].pos, None);

    let scientist_cost = game.gp_cost(0, "scientist");
    game.players[0]
        .gpp
        .insert("scientist".to_string(), scientist_cost);
    let scientist = Action::RecruitGreatPerson {
        kind: "scientist".to_string(),
    };
    assert!(!game.can_activate_current_great_person(0, "scientist"));
    assert!(!game.legal_actions(0).contains(&scientist));
    assert!(game.claim_great_person(0, "scientist", None).is_err());
    let campus = install_test_district(&mut game, city, "campus");
    game.map.tiles.get_mut(&campus).unwrap().pillaged = true;
    assert!(!game.can_activate_current_great_person(0, "scientist"));
    game.map.tiles.get_mut(&campus).unwrap().pillaged = false;
    assert!(game.can_activate_current_great_person(0, "scientist"));
    assert!(game.legal_actions(0).contains(&scientist));
    game.claim_great_person(0, "scientist", None).unwrap();

    let wonder_site = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .find(|position| {
            *position != game.cities[&city].pos && game.map.tiles[position].district.is_none()
        })
        .unwrap();
    game.cities.get_mut(&city).unwrap().queue = vec![Item::Wonder {
        wonder: crate::name!("pyramids"),
        pos: wonder_site,
    }];
    let engineer_cost = game.gp_cost(0, "engineer");
    game.players[0]
        .gpp
        .insert("engineer".to_string(), engineer_cost);
    game.claim_great_person(0, "engineer", None).unwrap();
    game.cities.get_mut(&city).unwrap().queue.clear();
    // Isidore of Miletus and Filippo Brunelleschi are wonder-gated like
    // Imhotep. Leonardo is the first Engineer whose gate is the Industrial
    // Zone, which is the gate this block is about.
    skip_to_great_person(&mut game, "leonardo_da_vinci");
    let leonardo_cost = game.gp_cost(0, "engineer");
    game.players[0]
        .gpp
        .insert("engineer".to_string(), leonardo_cost);
    assert!(!game.can_activate_current_great_person(0, "engineer"));
    install_test_district(&mut game, city, "industrial_zone");
    assert!(game.can_activate_current_great_person(0, "engineer"));

    let mut culture = Game::new_full(1, 24, 16, 95_009, 300, 0, false);
    let settler = culture
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| culture.units[unit].kind == "settler")
        .unwrap();
    let city = culture.found_city_for(0, culture.units[&settler].pos, None);
    let writer_cost = culture.gp_cost(0, "writer");
    culture.players[0]
        .gpp
        .insert("writer".to_string(), writer_cost);
    let writer = Action::RecruitGreatPerson {
        kind: "writer".to_string(),
    };
    assert!(culture.can_house_additional_great_work(0, "writing"));
    assert!(!culture.can_house_great_works(0, "writing", 2));
    assert!(!culture.can_activate_current_great_person(0, "writer"));
    assert!(!culture.legal_actions(0).contains(&writer));
    assert!(culture.claim_great_person(0, "writer", None).is_err());
    install_test_district(&mut culture, city, "theater_square");
    culture
        .cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("amphitheater"));
    assert!(culture.can_house_great_works(0, "writing", 2));
    assert!(culture.can_activate_current_great_person(0, "writer"));
    assert!(culture.legal_actions(0).contains(&writer));
    culture.claim_great_person(0, "writer", None).unwrap();
    assert_eq!(culture.housed_great_work_count(0, "writing"), 2);

    let mut religion = Game::new_full(1, 24, 16, 95_010, 300, 0, false);
    let settler = religion
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| religion.units[unit].kind == "settler")
        .unwrap();
    let city = religion.found_city_for(0, religion.units[&settler].pos, None);
    let prophet_cost = religion.gp_cost(0, "prophet");
    religion.players[0]
        .gpp
        .insert("prophet".to_string(), prophet_cost);
    assert!(!religion.can_activate_current_great_person(0, "prophet"));
    let holy_site = install_test_district(&mut religion, city, "holy_site");
    religion.map.tiles.get_mut(&holy_site).unwrap().pillaged = true;
    assert!(!religion.can_activate_current_great_person(0, "prophet"));
    religion.map.tiles.get_mut(&holy_site).unwrap().pillaged = false;
    assert!(religion.can_activate_current_great_person(0, "prophet"));
    religion.claim_great_person(0, "prophet", None).unwrap();
    assert!(religion.players[0].prophet_pending);
    assert!(!religion.can_activate_current_great_person(0, "prophet"));
}

#[cfg(any())]
fn district_merchants_require_a_site_and_follow_the_owners_completed_districts() {
    for (id, family, unique) in [
        ("jamsetji_tata", "campus", "seowon"),
        ("jamsetji_tata", "campus", "observatory"),
        ("masaru_ibuka", "industrial_zone", "hansa"),
        ("masaru_ibuka", "industrial_zone", "oppidum"),
    ] {
        let mut game = Game::new_full(2, 28, 18, 95_004, 300, 0, false);
        let [home, foreign] = [0, 1].map(|pid| {
            let settler = game
                .player_unit_ids(pid)
                .into_iter()
                .find(|unit| game.units[unit].kind == "settler")
                .unwrap();
            game.found_city_for(pid, game.units[&settler].pos, None)
        });
        skip_to_great_person(&mut game, id);
        install_test_district(&mut game, foreign, family);
        install_test_district(&mut game, home, "commercial_hub");
        let price = game.gp_cost(0, "merchant");
        game.players[0].gpp.insert("merchant".into(), price);
        assert!(game.claim_great_person(0, "merchant", None).is_err());
        assert_close(game.players[0].gpp["merchant"], price);
        let site = install_test_district(&mut game, home, unique);
        game.map.tiles.get_mut(&site).unwrap().pillaged = true;
        assert!(game.great_person_blocker(0, "merchant").is_some());
        game.map.tiles.get_mut(&site).unwrap().pillaged = false;
        let before = game.tourism_per_turn_model(0);
        let other = game.tourism_per_turn_model(1);
        assert_eq!(recruit_current_merchant(&mut game), id);
        assert_close(game.tourism_per_turn_model(0) - before, 10.0);
        assert_close(game.tourism_per_turn_model(1), other);
        game.map.tiles.get_mut(&site).unwrap().pillaged = true;
        assert_close(game.tourism_by_tile(0)[&site], 10.0);
        game.cities
            .get_mut(&home)
            .unwrap()
            .districts
            .remove(Name::new(unique));
        assert_close(game.tourism_per_turn_model(0), before);
        let later = install_test_district(&mut game, home, family);
        game.players[0].techs.insert(crate::name!("computers"));
        game.players[0]
            .civics
            .insert(crate::name!("environmentalism"));
        let map = game.tourism_by_tile(0);
        assert_close(map[&later], 15.0);
        assert!(!map.contains_key(&site));
        assert_close(map.values().sum(), game.tourism_per_turn_model(0));
    }
}

#[cfg(any())]
fn both_district_merchants_follow_lauder_and_stack_on_their_own_tiles() {
    let (mut game, city, campus) = scientist_game(95_004);
    let zone = install_test_district(&mut game, city, "industrial_zone");
    install_test_district(&mut game, city, "commercial_hub");
    skip_to_great_person(&mut game, "estee_lauder");
    assert_eq!(recruit_current_merchant(&mut game), "estee_lauder");
    let before = game.tourism_per_turn_model(0);
    let mut remaining = [
        recruit_current_merchant(&mut game),
        recruit_current_merchant(&mut game),
    ];
    remaining.sort();
    assert_eq!(remaining, ["jamsetji_tata", "masaru_ibuka"]);
    assert!(game.current_great_person("merchant").is_none());
    let map = game.tourism_by_tile(0);
    assert_close(map[&campus], 10.0);
    assert_close(map[&zone], 10.0);
    assert_close(game.tourism_per_turn_model(0) - before, 20.0);
}

#[cfg(any())]
fn named_merchants_annex_tiles_and_apply_exact_trade_and_oil_effects() {
    let mut game = Game::new_full(2, 28, 18, 95_004, 300, 0, false);
    let mut cities = Vec::new();
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        cities.push(game.found_city_for(pid, game.units[&settler].pos, None));
    }
    let merchant_city = cities[0];
    let foreign_city = cities[1];
    install_test_district(&mut game, merchant_city, "commercial_hub");
    game.players[0].civics.insert(crate::name!("foreign_trade"));

    let gold_before_crassus = game.players[0].gold;
    let envoys_before_crassus = game.players[0].envoys_free;
    let tiles_before_crassus = game.cities[&merchant_city].owned_tiles.len();
    skip_to_great_person(&mut game, "marcus_licinius_crassus");
    assert_eq!(
        recruit_current_merchant(&mut game),
        "marcus_licinius_crassus"
    );
    assert_eq!(game.players[0].gold - gold_before_crassus, 180.0);
    assert_eq!(game.players[0].envoys_free, envoys_before_crassus);
    assert_eq!(
        game.cities[&merchant_city].owned_tiles.len() - tiles_before_crassus,
        3
    );

    game.routes.push(TradeRoute {
        origin: foreign_city,
        dest: merchant_city,
        owner: 1,
        ends: game.turn + 30,
    });
    let foreign_origin_gold = game.city_yields(foreign_city).gold;
    let merchant_destination_gold = game.city_yields(merchant_city).gold;
    let traders_before = game
        .units
        .values()
        .filter(|unit| unit.owner == 0 && unit.kind == "trader")
        .count();
    let capacity_before = game.trade_capacity(0);
    let gold_before_marco = game.players[0].gold;
    skip_to_great_person(&mut game, "marco_polo");
    assert_eq!(recruit_current_merchant(&mut game), "marco_polo");
    assert_eq!(game.trade_capacity(0) - capacity_before, 1);
    assert_eq!(game.players[0].gold, gold_before_marco);
    assert_eq!(
        game.units
            .values()
            .filter(|unit| unit.owner == 0 && unit.kind == "trader")
            .count()
            - traders_before,
        1
    );
    let free_trader = game
        .units
        .values()
        .find(|unit| unit.owner == 0 && unit.kind == "trader")
        .unwrap();
    assert_eq!(
        free_trader.pos, game.cities[&merchant_city].pos,
        "a Trader shares the city with whoever stands there"
    );
    assert!((game.city_yields(foreign_city).gold - foreign_origin_gold - 2.0).abs() < 1e-9);
    assert!((game.city_yields(merchant_city).gold - merchant_destination_gold - 2.0).abs() < 1e-9);

    for position in game.cities[&foreign_city].owned_tiles.clone() {
        let tile = game.map.tiles.get_mut(&position).unwrap();
        tile.resource = None;
        tile.improvement = None;
        tile.pillaged = false;
    }
    let resource_tiles: Vec<Pos> = game.cities[&foreign_city]
        .owned_tiles
        .iter()
        .copied()
        .filter(|position| *position != game.cities[&foreign_city].pos)
        .take(2)
        .collect();
    assert_eq!(resource_tiles.len(), 2);
    for (position, resource, improvement) in [
        (resource_tiles[0], "iron", "mine"),
        (resource_tiles[1], "horses", "pasture"),
    ] {
        let tile = game.map.tiles.get_mut(&position).unwrap();
        tile.resource = Some(Name::new(resource));
        tile.improvement = Some(Name::new(improvement));
        tile.pillaged = false;
    }
    game.routes.push(TradeRoute {
        origin: merchant_city,
        dest: foreign_city,
        owner: 0,
        ends: game.turn + 30,
    });
    game.players[0].techs.insert(crate::name!("refining"));
    // A route finds what the far city's owner can see.
    for tech in ["bronze_working", "animal_husbandry"] {
        game.players[1].techs.insert(Name::new(tech));
    }
    // The Renaissance and Industrial Merchants the roster had no entry for.
    // `gold` pays once per charge, as Crassus' 60 x 3 shows above, and these
    // two carry one charge each.
    let gold_before_fugger = game.players[0].gold;
    skip_to_great_person(&mut game, "jakob_fugger");
    assert_eq!(recruit_current_merchant(&mut game), "jakob_fugger");
    assert_eq!(game.players[0].gold - gold_before_fugger, 200.0);

    let gold_before_smith = game.players[0].gold;
    skip_to_great_person(&mut game, "adam_smith");
    assert_eq!(recruit_current_merchant(&mut game), "adam_smith");
    assert_eq!(game.players[0].gold - gold_before_smith, 500.0);

    let rockefeller_route_gold = game.city_yields(merchant_city).gold;
    let capacity_before_rockefeller = game.trade_capacity(0);
    let gold_before_rockefeller = game.players[0].gold;
    skip_to_great_person(&mut game, "john_rockefeller");
    assert_eq!(recruit_current_merchant(&mut game), "john_rockefeller");
    assert_eq!(game.trade_capacity(0), capacity_before_rockefeller);
    assert_eq!(game.players[0].gold, gold_before_rockefeller);
    assert!((game.city_yields(merchant_city).gold - rockefeller_route_gold - 4.0).abs() < 1e-9);
    assert_eq!(
        game.trade_route_yields(0, foreign_city).gold - game.route_yields(foreign_city, false).gold,
        4.0
    );
    // Improved or not, a source in reach counts.
    game.map.tiles.get_mut(&resource_tiles[0]).unwrap().pillaged = true;
    assert_eq!(
        game.trade_route_yields(0, foreign_city).gold - game.route_yields(foreign_city, false).gold,
        4.0
    );
    game.map.tiles.get_mut(&resource_tiles[0]).unwrap().pillaged = false;
    assert_eq!(game.strategic_resource_rate(0, "oil"), 3.0);
    game.process_strategic_resources(0);
    assert_eq!(game.strategic_stockpile(0, crate::name!("oil")), 3.0);

    let restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    assert_eq!(
        restored.city_yields(merchant_city),
        game.city_yields(merchant_city)
    );
    assert_eq!(restored.strategic_resource_rate(0, "oil"), 3.0);
}

#[cfg(any())]
fn named_generals_promote_or_form_exactly_one_land_unit() {
    let mut game = Game::new_full(1, 24, 16, 95_005, 300, 0, false);
    let position = game.player_unit_ids(0).into_iter().next().unwrap();
    let position = game.units[&position].pos;
    let target = game.spawn_unit("swordsman", 0, position);
    let untouched = game.spawn_unit("warrior", 0, position);

    skip_to_great_person(&mut game, "hannibal_barca");
    assert_eq!(
        recruit_current_military_person(&mut game, "general"),
        "hannibal_barca"
    );
    assert!(game.promotion_pending(target));
    assert_eq!(game.units[&untouched].xp, 0);

    skip_to_great_person(&mut game, "el_cid");
    assert_eq!(
        recruit_current_military_person(&mut game, "general"),
        "el_cid"
    );
    assert_eq!(game.units[&target].formation, 1);
    assert_eq!(game.units[&untouched].formation, 0);

    // Joan of Arc is the Renaissance General the roster had no entry for, so
    // the chain no longer jumps an era from Classical to Industrial. She
    // promotes rather than forms: `land_unit_formation` names the level to
    // reach, not a step, so a second level-one General is a no-op.
    // Her Relic wants a slot, which the Palace has.
    game.found_city_for(0, position, None);
    skip_to_great_person(&mut game, "joan_of_arc");
    assert_eq!(
        recruit_current_military_person(&mut game, "general"),
        "joan_of_arc"
    );
    assert!(game.promotion_pending(target));
    assert_eq!(game.units[&target].formation, 1);

    skip_to_great_person(&mut game, "napoleon_bonaparte");
    assert_eq!(
        recruit_current_military_person(&mut game, "general"),
        "napoleon_bonaparte"
    );
    // He wants a unit that is no Corps yet (`STANDARD_MILITARY_FORMATION`).
    assert_eq!(game.units[&target].formation, 1);
    let armies = game.units.values().filter(|unit| unit.formation == 2);
    assert_eq!(armies.count(), 1);
}

#[cfg(any())]
fn named_admirals_apply_exact_unit_trade_building_and_flanking_effects() {
    let mut game = Game::new_full(
        2,
        28,
        18,
        crate::rng::fixture_seed("ADMIRAL", 95_022),
        300,
        0,
        false,
    );
    let mut cities = Vec::new();
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        cities.push(game.found_city_for(pid, game.units[&settler].pos, None));
    }
    let admiral_city = cities[0];
    let foreign_city = cities[1];
    let harbor = install_test_district(&mut game, admiral_city, "harbor");
    game.map.tiles.get_mut(&harbor).unwrap().terrain = crate::name!("coast");
    game.players[0].civics.extend([
        crate::name!("foreign_trade"),
        crate::name!("military_tradition"),
    ]);

    let formation_ship = game.spawn_unit("galley", 0, harbor);
    skip_to_great_person(&mut game, "gaius_duilius");
    assert_eq!(
        recruit_current_military_person(&mut game, "admiral"),
        "gaius_duilius"
    );
    assert_eq!(game.units[&formation_ship].formation, 1);

    let quadrireme = Item::Unit {
        unit: crate::name!("quadrireme"),
    };
    let quadriremes = game
        .units
        .values()
        .filter(|unit| unit.owner == 0 && unit.kind == "quadrireme")
        .count();
    let naval_ranged_production = game.item_prod_mult(0, admiral_city, Some(&quadrireme));
    skip_to_great_person(&mut game, "themistocles");
    assert_eq!(
        recruit_current_military_person(&mut game, "admiral"),
        "themistocles"
    );
    assert_eq!(
        game.units
            .values()
            .filter(|unit| unit.owner == 0 && unit.kind == "quadrireme")
            .count()
            - quadriremes,
        1
    );
    assert!(
        (game.item_prod_mult(0, admiral_city, Some(&quadrireme)) - naval_ranged_production - 0.20)
            .abs()
            < 1e-9
    );

    game.routes.push(TradeRoute {
        origin: foreign_city,
        dest: admiral_city,
        owner: 1,
        ends: game.turn + 30,
    });
    let origin_gold = game.city_yields(foreign_city).gold;
    let destination_gold = game.city_yields(admiral_city).gold;
    let capacity = game.trade_capacity(0);
    let traders = game
        .units
        .values()
        .filter(|unit| unit.owner == 0 && unit.kind == "trader")
        .count();
    skip_to_great_person(&mut game, "zheng_he");
    assert_eq!(
        recruit_current_military_person(&mut game, "admiral"),
        "zheng_he"
    );
    assert_eq!(game.trade_capacity(0) - capacity, 1);
    assert_eq!(
        game.units
            .values()
            .filter(|unit| unit.owner == 0 && unit.kind == "trader")
            .count()
            - traders,
        1
    );
    assert!((game.city_yields(foreign_city).gold - origin_gold - 2.0).abs() < 1e-9);
    assert!((game.city_yields(admiral_city).gold - destination_gold - 2.0).abs() < 1e-9);

    skip_to_great_person(&mut game, "santa_cruz");
    assert_eq!(
        recruit_current_military_person(&mut game, "admiral"),
        "santa_cruz"
    );
    // An Armada of a single ship, and not of the Fleet.
    assert_eq!(game.units[&formation_ship].formation, 1);
    let armadas = game.units.values().filter(|unit| unit.formation == 2);
    assert_eq!(armadas.count(), 1);

    let target = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|position| game.nbrs(*position).len() == 6)
        .unwrap();
    let ring = game.nbrs(target);
    for position in std::iter::once(target).chain(ring.iter().copied()) {
        let tile = game.map.tiles.get_mut(&position).unwrap();
        tile.terrain = crate::name!("coast");
        tile.feature = None;
    }
    let attacker = game.spawn_unit("galley", 0, ring[0]);
    game.spawn_unit("galley", 0, ring[1]);
    game.spawn_unit("galley", 1, target);
    assert_eq!(game.flanking_bonus(attacker, target), 2.0);
    skip_to_great_person(&mut game, "horatio_nelson");
    assert_eq!(
        recruit_current_military_person(&mut game, "admiral"),
        "horatio_nelson"
    );
    assert!(game.cities[&admiral_city]
        .buildings
        .contains(&crate::name!("lighthouse")));
    assert!(game.cities[&admiral_city]
        .buildings
        .contains(&crate::name!("shipyard")));
    assert_eq!(game.flanking_bonus(attacker, target), 3.0);

    let restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    assert_eq!(restored.flanking_bonus(attacker, target), 3.0);
    assert!(
        (restored.item_prod_mult(0, admiral_city, Some(&quadrireme))
            - naval_ranged_production
            - 0.20)
            .abs()
            < 1e-9
    );
}

#[cfg(any())]
fn recruitment_spends_the_locked_cost_and_can_fund_another_claim() {
    let (mut game, _, _) = scientist_game(95_015);
    let first = game.gp_cost(0, "scientist");
    let banked = 422.734375;
    game.players[0]
        .gpp
        .insert("scientist".into(), first + banked);
    game.players[0].gpp.insert("engineer".into(), 9.25);
    game.claim_great_person(0, "scientist", None).unwrap();
    assert_close(game.players[0].gpp["scientist"], banked);

    let second = game.gp_cost(0, "scientist");
    assert!(second < banked);
    game.claim_great_person(0, "scientist", None).unwrap();
    assert_close(game.players[0].gpp["scientist"], banked - second);
    assert_close(game.players[0].gpp["engineer"], 9.25);
    assert_eq!(game.players[0].gp_claimed["scientist"], 2);
}

#[cfg(any())]
fn fractional_great_person_points_do_not_pay_for_a_whole_point() {
    let (mut g, _, _) = scientist_game(95_009);
    let cost = g.gp_cost(0, "scientist");
    for (short, gold, faith) in [
        (10.00390625, 365.0, 260.0),
        (10.0, 350.0, 250.0),
        (0.25, 215.0, 160.0),
    ] {
        g.players[0].gpp.insert("scientist".into(), cost - short);
        assert_eq!(
            g.great_person_patronage_price(0, "scientist", "gold"),
            Some(gold)
        );
        assert_eq!(
            g.great_person_patronage_price(0, "scientist", "faith"),
            Some(faith)
        );
    }
    g.players[0].gold = 214.0;
    assert!(g.claim_great_person(0, "scientist", Some("gold")).is_err());
    g.players[0].gpp.insert("scientist".into(), cost);
    assert_eq!(g.great_person_patronage_price(0, "scientist", "gold"), None);
}

#[cfg(any())]
fn patronage_spends_the_whole_points_and_leaves_the_fraction() {
    for currency in ["gold", "faith"] {
        let (mut game, _, _) = scientist_game(95_016);
        let points = game.gp_cost(0, "scientist") - 7.578125;
        game.players[0].gpp.insert("scientist".into(), points);
        game.players[0].gold = 0.0;
        game.players[0].faith = 0.0;
        assert!(game
            .claim_great_person(0, "scientist", Some(currency))
            .is_err());
        assert_close(game.players[0].gpp["scientist"], points);
        game.players[0].gold = 5_000.0;
        game.players[0].faith = 5_000.0;
        game.claim_great_person(0, "scientist", Some(currency))
            .unwrap();
        assert_close(game.players[0].gpp["scientist"], 0.421875);
    }
}

#[cfg(any())]
fn great_person_eras_offer_prices_and_patronage_follow_stock_rules() {
    let (mut game, _, _) = scientist_game(95_007);

    for (id, era, cost) in [
        ("donatello", 3, 240.0),
        ("rembrandt", 4, 420.0),
        ("claude_monet", 6, 960.0),
        ("antonio_vivaldi", 4, 420.0),
        ("ludwig_van_beethoven", 4, 420.0),
        ("liu_tianhua", 5, 660.0),
        ("leo_tolstoy", 5, 660.0),
    ] {
        let person = &game.rules.great_people[id];
        assert_eq!((person.era, person.cost), (era, cost));
    }

    // Nobody ahead of an Ancient world costs more for it.
    assert_eq!(game.gp_cost(0, "scientist"), 60.0);
    assert_eq!(game.gp_cost(0, "engineer"), 120.0);
    assert_eq!(game.gp_cost(0, "writer"), 60.0);
    assert_eq!(game.gp_cost(0, "artist"), 240.0);
    assert_eq!(game.gp_cost(0, "musician"), 420.0);
    assert_eq!(game.gp_cost(0, "prophet"), 60.0);

    // The first Engineer entering a Classical world is one era ahead of it: 120
    // x 1.3 is 156, down to 155. An offer keeps its price as the eras turn.
    let engineer = game.current_great_person("engineer").unwrap().0.to_string();
    assert!(game.great_person_offer_costs.remove(&engineer).is_some());
    game.world_era = 1;
    game.refresh_great_person_offers();
    let locked_engineer_cost = game.gp_cost(0, "engineer");
    assert_eq!(locked_engineer_cost, 155.0);
    game.world_era = 2;
    assert_eq!(game.gp_cost(0, "engineer"), locked_engineer_cost);
    let restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    assert_eq!(restored.gp_cost(0, "engineer"), locked_engineer_cost);

    // A newly exposed person is priced in the world era at reveal time. Retire
    // the rest of the Classical bench so the next reveal crosses into Medieval.
    game.world_era = 2;
    skip_to_great_person(&mut game, "hypatia");
    let classical_bench: Vec<String> = game
        .rules
        .great_people
        .iter()
        .filter(|(id, spec)| spec.kind == "scientist" && spec.era == 1 && id.as_str() != "hypatia")
        .map(|(id, _)| id.to_string())
        .collect();
    game.retired_great_people.extend(classical_bench);
    let hypatia_cost = game.gp_cost(0, "scientist");
    game.players[0]
        .gpp
        .insert("scientist".to_string(), hypatia_cost);
    game.claim_great_person(0, "scientist", None).unwrap();
    let (next_id, next_spec) = game.current_great_person("scientist").unwrap();
    assert_eq!(
        next_spec.era, 2,
        "a Medieval world must draw a Medieval Scientist, got {next_id}"
    );
    assert_eq!(game.gp_cost(0, "scientist"), 120.0);

    let (mut patronage, _, _) = scientist_game(95_008);
    assert_eq!(
        patronage.great_person_patronage_price(0, "scientist", "gold"),
        Some(1_100.0)
    );
    assert_eq!(
        patronage.great_person_patronage_price(0, "scientist", "faith"),
        Some(750.0)
    );
    patronage.players[0].gold = 1_099.0;
    assert!(patronage
        .claim_great_person(0, "scientist", Some("gold"))
        .is_err());
    patronage.players[0].gold = 1_100.0;
    patronage
        .claim_great_person(0, "scientist", Some("gold"))
        .unwrap();
    assert_eq!(patronage.players[0].gold, 0.0);
}

/// Every effect key the roster spells is one the engine actually reads.
///
/// ★★★★ A GREAT PERSON WHOSE EFFECT NEVER FIRES IS WORSE THAN AN ABSENT ONE.
/// `Game::current_great_person` offers one individual per class at a time, so a
/// name with a misspelt or unimplemented effect key does not merely grant
/// nothing — it *holds the class* until its price is paid, and the whole era's
/// Campus, Harbour and Theatre Square output goes through it. The roster is
/// hand-written JSON keyed by strings that `named_great_person_effect` reads by
/// string, and nothing else in the type system connects the two.
///
/// This is the guard for that: the union of every key in the shipped roster,
/// against the list this test states, which is the list the engine branches on.
/// Adding a person with a new key fails here until the branch exists.
#[cfg(any())]
fn every_effect_key_in_the_roster_is_read_by_the_engine() {
    // Read off `Game::named_great_person_effect`, `great_person_effect` and
    // `validate_great_person_activation` -- the three places a key is spent.
    const READ_BY_THE_ENGINE: &[&str] = &[
        "ancient_classical_wonder_multiplier",
        "annex_tile",
        "campus_tourism",
        "city_production",
        "coal_per_turn",
        "culture",
        "destination_foreign_trade_gold",
        "diplomatic_visibility",
        "envoys",
        "factories_production",
        "faith",
        "found_religion",
        "free_library",
        "free_lighthouse",
        "free_quadrireme",
        "free_shipyard",
        "free_technologies",
        "free_trader",
        "free_university",
        "gold",
        "governor_titles",
        "great_person_points",
        "great_work_art",
        "great_work_music",
        "great_work_writing",
        "industrial_zone_culture_bomb",
        "industrial_zone_tourism",
        "land_flanking_bonus_pct",
        "land_unit_formation",
        "land_unit_promotion_level",
        "libraries_science",
        "military_promotion",
        "modern_atomic_tech_boosts",
        "modern_tech_boosts",
        "naval_combat_strength",
        "naval_flanking_bonus_pct",
        "naval_ocean_access",
        "naval_promotion",
        "naval_raider_production_pct",
        "naval_ranged_production_pct",
        "naval_sight",
        "naval_trade_plunder_pct",
        "naval_unit_formation",
        "naval_unit_promotion_level",
        "oil_per_turn",
        "promoted_unit_xp_pct",
        "city_state_route_faith",
        "reveals_oil",
        "relics",
        "research_labs_science",
        "rocketry_boost",
        "science",
        "science_per_adjacent_mountain",
        "science_per_artifact",
        "science_per_natural_wonder",
        "science_per_rainforest",
        "space_race_production",
        "space_race_production_pct",
        "strategic_destination_trade_gold",
        "tech_boosts",
        "artifact_tourism_pct",
        "domestic_route_gold_per_specialty_pct",
        "land_unit_heal",
        "plot_luxury",
        "trade_capacity",
        "trade_partner_tourism_pct",
        "universities_science",
        "war_weariness_reduction_pct",
        "wonder_production",
        "wonder_purchase",
        "workshops_culture",
    ];
    let rules = crate::rules::Rules::shipped();
    for (id, spec) in rules.great_people.iter() {
        assert!(
            !spec.effects.is_empty() || spec.gifts.is_some(),
            "{id} would consume a recruitment slot and grant nothing"
        );
        // `ancient_classical_wonder_multiplier` only scales `wonder_production`.
        assert!(
            !spec
                .effects
                .contains_key("ancient_classical_wonder_multiplier")
                || spec.effects.contains_key("wonder_production"),
            "{id} scales a wonder grant it does not make"
        );
        for key in spec.effects.keys() {
            assert!(
                READ_BY_THE_ENGINE.contains(&key.as_str()),
                "{id} carries effect {key:?}, which no engine branch spends"
            );
        }
    }
}

/// Every Writer, Artist and Musician signs the number of works Firaxis ships.
///
/// The three great-work classes are complete against Gathering Storm -- 29, 23
/// and 18 individuals -- and their whole shipped effect is the works they
/// create, taken per individual from the `GreatWorks` table. Two Musicians
/// (Dimitrie Cantemir, Scott Joplin) leave three where the other sixteen leave
/// two, so a class-wide constant would be wrong.
#[cfg(any())]
fn every_great_work_person_signs_the_works_the_game_ships() {
    let mut game = Game::new_full(1, 24, 16, 95_011, 300, 0, false);
    let mut expected: std::collections::BTreeMap<&str, i64> = std::collections::BTreeMap::new();
    let people: Vec<(String, crate::rules::GreatPersonSpec)> = game
        .rules
        .great_people
        .iter()
        .map(|(id, spec)| (id.to_string(), spec.clone()))
        .collect();
    let mut seen = std::collections::BTreeMap::new();
    for (id, spec) in &people {
        for (effect, kind) in [
            ("great_work_writing", "writing"),
            ("great_work_art", "art"),
            ("great_work_music", "music"),
        ] {
            let Some(count) = spec.effects.get(effect).copied() else {
                continue;
            };
            assert!(count >= 1.0, "{id} creates {count} works of {kind}");
            *expected.entry(kind).or_default() += count as i64;
            *seen.entry(spec.kind.clone()).or_insert(0usize) += 1;
        }
        game.named_great_person_effect(0, spec);
    }
    for (kind, works) in &expected {
        assert_eq!(
            game.players[0]
                .counters
                .get(&format!("great_work:{kind}"))
                .copied()
                .unwrap_or(0),
            *works,
            "the roster's {kind} works did not all reach the player"
        );
        assert_eq!(
            game.players[0]
                .great_work_pieces
                .iter()
                .filter(|piece| piece.kind == *kind)
                .count() as i64,
            *works
        );
    }
    // Sun Tzu is a General who leaves one work of writing -- The Art of War --
    // which is why the sweep is over effects rather than over classes.
    assert_eq!(seen.get("writer").copied(), Some(29));
    assert_eq!(seen.get("artist").copied(), Some(23));
    assert_eq!(seen.get("musician").copied(), Some(18));
    assert_eq!(seen.get("general").copied(), Some(1));
    assert_eq!(
        game.rules.great_people["dimitrie_cantemir"]
            .effects
            .get("great_work_music"),
        Some(&3.0)
    );
    assert_eq!(
        game.rules.great_people["scott_joplin"]
            .effects
            .get("great_work_music"),
        Some(&3.0)
    );
}

/// The Scientists and Engineers added from the shipped roster fire.
#[cfg(any())]
fn added_scientists_and_engineers_grant_eurekas_and_wonder_production() {
    let (mut game, city, _) = scientist_game(95_012);

    // Aryabhata's three Eurekas, then Alfred Nobel's single Modern/Atomic one.
    skip_to_great_person(&mut game, "aryabhata");
    let before = game.players[0].boosted_techs.clone();
    assert_eq!(recruit_current_scientist(&mut game), "aryabhata");
    assert_eq!(
        game.players[0].boosted_techs.difference(&before).count(),
        3,
        "Aryabhata triggers three Eurekas"
    );

    skip_to_great_person(&mut game, "alfred_nobel");
    let before_nobel = game.players[0].boosted_techs.clone();
    let points = |game: &Game, kind: &str| game.players[0].gpp.get(kind).copied().unwrap_or(0.0);
    let (writer, prophet) = (points(&game, "writer"), points(&game, "prophet"));
    assert_eq!(recruit_current_scientist(&mut game), "alfred_nobel");
    let paid = game.one_time_yield(100.0);
    assert!(paid > 0.0);
    assert_eq!(points(&game, "writer"), writer + paid);
    assert_eq!(points(&game, "prophet"), prophet + paid);
    let nobel: Vec<&Name> = game.players[0]
        .boosted_techs
        .difference(&before_nobel)
        .collect();
    assert_eq!(nobel.len(), 1);
    assert!((5..=6).contains(&game.rules.techs[nobel[0]].era));

    // Isidore of Miletus pays 215 per charge into the wonder under
    // construction, twice, and is refused when nothing is being built.
    install_test_district(&mut game, city, "industrial_zone");
    let wonder_site = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .find(|position| {
            *position != game.cities[&city].pos && game.map.tiles[position].district.is_none()
        })
        .unwrap();
    skip_to_great_person(&mut game, "isidore_of_miletus");
    let engineer_cost = game.gp_cost(0, "engineer");
    game.players[0]
        .gpp
        .insert("engineer".to_string(), engineer_cost);
    assert!(game.claim_great_person(0, "engineer", None).is_err());
    game.cities.get_mut(&city).unwrap().production = 0.0;
    game.cities.get_mut(&city).unwrap().queue = vec![Item::Wonder {
        wonder: crate::name!("pyramids"),
        pos: wonder_site,
    }];
    assert_eq!(recruit_current_engineer(&mut game), "isidore_of_miletus");
    assert_eq!(game.cities[&city].production, 430.0);

    game.cities.get_mut(&city).unwrap().production = 0.0;
    skip_to_great_person(&mut game, "filippo_brunelleschi");
    assert_eq!(recruit_current_engineer(&mut game), "filippo_brunelleschi");
    assert_eq!(game.cities[&city].production, 630.0);
}

/// The Merchants, Generals and Admirals added from the shipped roster fire.
#[cfg(any())]
fn added_merchants_generals_and_admirals_fire_their_exact_effects() {
    let mut game = Game::new_full(2, 28, 18, 95_013, 300, 0, false);
    let mut cities = Vec::new();
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        cities.push(game.found_city_for(pid, game.units[&settler].pos, None));
    }
    let (home, foreign) = (cities[0], cities[1]);
    install_test_district(&mut game, home, "commercial_hub");
    let harbor = install_test_district(&mut game, home, "harbor");
    game.map.tiles.get_mut(&harbor).unwrap().terrain = crate::name!("coast");
    game.players[0].civics.insert(crate::name!("foreign_trade"));

    // Zhang Qian: +1 Trade Route capacity and +2 Gold on both ends of a
    // foreign route into the activation city.
    game.routes.push(TradeRoute {
        origin: foreign,
        dest: home,
        owner: 1,
        ends: game.turn + 30,
    });
    let origin_gold = game.city_yields(foreign).gold;
    let destination_gold = game.city_yields(home).gold;
    let capacity = game.trade_capacity(0);
    skip_to_great_person(&mut game, "zhang_qian");
    assert_eq!(recruit_current_merchant(&mut game), "zhang_qian");
    assert_eq!(game.trade_capacity(0) - capacity, 1);
    assert!((game.city_yields(foreign).gold - origin_gold - 2.0).abs() < 1e-9);
    assert!((game.city_yields(home).gold - destination_gold - 2.0).abs() < 1e-9);

    // Zhou Daguan: three envoys and no Gold.
    let gold = game.players[0].gold;
    let envoys = game.players[0].envoys_free;
    skip_to_great_person(&mut game, "zhou_daguan");
    assert_eq!(recruit_current_merchant(&mut game), "zhou_daguan");
    assert_eq!(game.players[0].envoys_free - envoys, 3);
    assert_eq!(game.players[0].gold, gold);

    // John Jacob Astor: 500 Gold and two envoys, both at once.
    let gold = game.players[0].gold;
    let envoys = game.players[0].envoys_free;
    skip_to_great_person(&mut game, "john_jacob_astor");
    assert_eq!(recruit_current_merchant(&mut game), "john_jacob_astor");
    assert_eq!(game.players[0].gold - gold, 500.0);
    assert_eq!(game.players[0].envoys_free - envoys, 2);

    // Sun Tzu is a General gated on a writing slot, not on a unit: the Art of
    // War is a Great Work.
    let works = game.players[0]
        .counters
        .get("great_work:writing")
        .copied()
        .unwrap_or(0);
    skip_to_great_person(&mut game, "sun_tzu");
    assert_eq!(
        recruit_current_military_person(&mut game, "general"),
        "sun_tzu"
    );
    assert_eq!(
        game.players[0]
            .counters
            .get("great_work:writing")
            .copied()
            .unwrap_or(0)
            - works,
        1
    );

    // Timur promotes exactly one land unit, the strongest.
    //
    // This exercised Genghis Khan until 2026-08-24. Civilization VI ships no
    // Great General of that name — he is Mongolia's *leader* — so the entry was
    // a CIVVIS invention and a duplicate of this one, which is the real
    // Classical-era `land_unit_promotion_level` general and carries the same
    // era, cost and effect. The coverage is unchanged; only the name is.
    let position = game.cities[&home].pos;
    let target = game.spawn_unit("swordsman", 0, position);
    let untouched = game.spawn_unit("warrior", 0, position);
    skip_to_great_person(&mut game, "timur");
    assert_eq!(
        recruit_current_military_person(&mut game, "general"),
        "timur"
    );
    assert!(game.promotion_pending(target));
    assert_eq!(game.units[&untouched].xp, 0);

    // Amina's single envoy, and Douglas MacArthur's Oil per turn.
    let envoys = game.players[0].envoys_free;
    skip_to_great_person(&mut game, "ana_nzinga");
    assert_eq!(
        recruit_current_military_person(&mut game, "general"),
        "ana_nzinga"
    );
    assert_eq!(game.players[0].envoys_free - envoys, 1);

    // Oil has to be visible before its rate is anything but zero.
    game.players[0].techs.insert(crate::name!("refining"));
    let oil = game.strategic_resource_rate(0, "oil");
    skip_to_great_person(&mut game, "douglas_macarthur");
    assert_eq!(
        recruit_current_military_person(&mut game, "general"),
        "douglas_macarthur"
    );
    assert_eq!(game.strategic_resource_rate(0, "oil") - oil, 1.0);

    // Ferdinand Magellan's 300 Gold, at a Harbor, and Ching Shih's 500.
    install_test_district(&mut game, home, "harbor");
    for (id, gold) in [("ferdinand_magellan", 300.0), ("ching_shih", 500.0)] {
        let before = game.players[0].gold;
        skip_to_great_person(&mut game, id);
        assert_eq!(recruit_current_military_person(&mut game, "admiral"), id);
        assert_eq!(game.players[0].gold - before, gold);
    }
}

/// The person each class opens with, pinned.
///
/// ⚠ `current_great_person` orders by era and then **alphabetically by id**,
/// which means a roster addition can take the opening pick. #2377 moved exactly
/// two of the nine: Aryabhata now opens the Scientist queue ahead of Hypatia
/// (all four Classical Scientists start with a letter below hers except Zhang
/// Heng), and Andrei Rublev opens the Artist queue ahead of Donatello. #8788
/// moved three more: Artemisia ahead of Gaius Duilius, Bi Sheng of Imhotep and
/// Colaeus of Crassus. #9409 put Boudica ahead of Hannibal. This test exists so the next roster change reports the
/// same thing rather than discovering it in a recorded game.
#[cfg(any())]
fn the_opening_offer_of_every_class_is_pinned() {
    let game = Game::new_full(1, 24, 16, 95_014, 300, 0, false);
    let same = Game::new_full(1, 24, 16, 95_014, 300, 0, false);
    for (kind, earliest_era) in [
        ("admiral", 1),
        ("artist", 3),
        ("engineer", 2),
        ("general", 1),
        ("merchant", 1),
        ("musician", 4),
        ("prophet", 1),
        ("scientist", 1),
        ("writer", 1),
    ] {
        let (id, spec) = game
            .current_great_person(kind)
            .expect("every class opens with somebody");
        assert_eq!(
            spec.era, earliest_era,
            "the {kind} queue opened in era {} ({id}) rather than {earliest_era}",
            spec.era
        );
        assert_eq!(
            same.current_great_person(kind).map(|(other, _)| other),
            Some(id),
            "the {kind} draw must be deterministic for a fixed seed"
        );
    }
}

/// The class lists name, at every step, the person the walk over the whole
/// ruleset names: for every class, retiring its people one at a time in the
/// order offered, and after the rules were edited.
#[cfg(any())]
fn great_people_listed_by_kind_offer_who_the_walk_offers() {
    let (mut game, _, _) = scientist_game(7);
    game.great_person_offer_costs.clear();
    let walk = |game: &Game, kind: &str| {
        game.rules
            .great_people
            .iter()
            .filter(|(id, spec)| {
                spec.kind == kind && !game.retired_great_people.contains(id.as_str())
            })
            .min_by_key(|(id, spec)| (spec.era, *id))
            .map(|(id, _)| id.as_str().to_string())
    };
    let kinds: std::collections::BTreeSet<String> = game
        .rules
        .great_people
        .values()
        .map(|spec| spec.kind.clone())
        .collect();
    assert!(kinds.len() >= 9, "{kinds:?}");
    let mut offered = 0;
    for kind in kinds.iter().map(String::as_str).chain(["no_such_class"]) {
        loop {
            let listed = game
                .current_great_person(kind)
                .map(|(id, _)| id.to_string());
            assert_eq!(listed, walk(&game, kind), "{kind}");
            let Some(id) = listed else { break };
            game.retired_great_people.insert(id);
            offered += 1;
        }
    }
    assert_eq!(offered, game.rules.great_people.len());

    // Edited rules list the people they have: trimmed, added to, and with one
    // person swapped for another.
    game.retired_great_people.clear();
    game.great_person_offer_costs.clear();
    let loaded = game.rules.clone();
    let first = |game: &Game, kind: &str| walk(game, kind).expect("the class has somebody");
    let scientist = first(&game, "scientist");
    let removed = scientist.clone();
    let swapped = scientist.clone();
    type Edit = Box<dyn Fn(&mut crate::rules::RuleSheet)>;
    let edits: Vec<Edit> = vec![
        Box::new(move |rules| rules.great_people.retain(|id, _| id != removed.as_str())),
        Box::new(|rules| {
            let mut early = rules.great_people.values().next().unwrap().clone();
            early.kind = "scientist".to_string();
            early.era = 0;
            rules
                .great_people
                .insert("aaa_first_scientist".to_string(), early);
        }),
        Box::new(move |rules| {
            let mut early = rules.great_people[swapped.as_str()].clone();
            early.era = 0;
            rules.great_people.remove(swapped.as_str());
            rules
                .great_people
                .insert("aaa_swapped_scientist".to_string(), early);
        }),
    ];
    for (index, edit) in edits.iter().enumerate() {
        game.rules = loaded.clone();
        edit(game.edit_rules());
        for kind in &kinds {
            let asked = game
                .current_great_person(kind)
                .map(|(id, _)| id.to_string());
            assert_eq!(asked, walk(&game, kind), "edit {index}, {kind}");
        }
    }
}

#[cfg(any())]
fn great_person_draws_vary_across_seeds_persist_in_saves_and_leave_game_rng_alone() {
    let mut opening_scientists = std::collections::BTreeSet::new();
    for seed in 1..33 {
        let game = Game::new_full(1, 24, 16, seed, 300, 0, false);
        let (id, spec) = game.current_great_person("scientist").unwrap();
        assert_eq!(spec.era, 1);
        opening_scientists.insert(id.to_string());
    }
    assert!(
        opening_scientists.len() >= 3,
        "opening Classical Scientist should vary across seeds: {opening_scientists:?}"
    );

    let (mut game, _, _) = scientist_game(95_099);
    let offered = game
        .current_great_person("scientist")
        .unwrap()
        .0
        .to_string();
    let restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    assert_eq!(
        restored.current_great_person("scientist").map(|(id, _)| id),
        Some(offered.as_str()),
        "the drawn offer survives save/load via great_person_offer_costs alone"
    );

    // Drawing a replacement uses its own stream and must not advance game.rng.
    let rng_before = game.rng.clone();
    game.retired_great_people.insert(offered);
    game.refresh_great_person_offers();
    assert_eq!(game.rng, rng_before);
}

#[cfg(any())]
fn passed_eras_and_future_era_never_draw_new_great_people() {
    let (mut game, _, _) = scientist_game(95_101);
    let opening = game
        .current_great_person("scientist")
        .unwrap()
        .0
        .to_string();
    assert_eq!(game.rules.great_people[opening.as_str()].era, 1);

    // Moving the world to the Renaissance (era 3) leaves whoever was already
    // drawn on offer until recruited, then skips the entire Medieval era (era 2).
    game.world_era = 3;
    assert_eq!(
        game.current_great_person("scientist").map(|(id, _)| id),
        Some(opening.as_str())
    );
    let cost = game.gp_cost(0, "scientist");
    game.players[0].gpp.insert("scientist".into(), cost);
    game.claim_great_person(0, "scientist", None).unwrap();
    let (renaissance_id, renaissance_spec) = game.current_great_person("scientist").unwrap();
    assert_eq!(
        renaissance_spec.era, 3,
        "Medieval Scientists must be skipped in a Renaissance world, got {renaissance_id}"
    );
    assert_eq!(game.gp_cost(0, "scientist"), 240.0);

    // Moving to the Future era (era 8) keeps the already-drawn Renaissance
    // offer until claimed, after which nobody new enters the class.
    let kept = renaissance_id.to_string();
    game.world_era = 8;
    assert_eq!(
        game.current_great_person("scientist").map(|(id, _)| id),
        Some(kept.as_str())
    );
    let kept_cost = game.gp_cost(0, "scientist");
    game.players[0].gpp.insert("scientist".into(), kept_cost);
    game.claim_great_person(0, "scientist", None).unwrap();
    assert!(game.current_great_person("scientist").is_none());
    assert!(!game.great_person_class_earnable(0, "scientist"));
}
