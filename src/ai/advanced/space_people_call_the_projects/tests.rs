use super::*;

const LOGISTICS: &str = "industrial_zone_logistics";

/// One city of ours with a standing Industrial Zone and `head` queued, Rocketry
/// known, and von Braun on the host's screen `missing` points away.
fn seat(head: Item, missing: f64) -> (Game, u32) {
    let mut g = Game::new_full(1, 24, 16, 91_771, 120, 0, false);
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| g.units[unit].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let city = g.player_city_ids(0)[0];
    g.players[0].techs.insert(crate::name!("rocketry"));
    g.players[0].techs.insert(crate::name!("apprenticeship"));
    let site = g.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .find(|position| {
            let tile = &g.map.tiles[position];
            *position != g.cities[&city].pos
                && tile.district.is_none()
                && !g.rules.is_water(tile)
                && g.rules.is_passable(tile)
        })
        .unwrap();
    g.map.tiles.get_mut(&site).unwrap().district = Some(crate::name!("industrial_zone"));
    let held = g.cities.get_mut(&city).unwrap();
    held.districts.insert(crate::name!("industrial_zone"), site);
    held.queue = vec![head];
    offer(&mut g, "engineer", "wernher_von_braun", missing);
    (g, city)
}

fn offer(g: &mut Game, kind: &str, individual: &str, missing: f64) {
    let player = &mut g.players[0];
    player
        .live_great_person_offers
        .get_or_insert_with(Default::default)
        .insert(kind.to_string());
    player
        .live_great_person_offer_individuals
        .insert(kind.to_string(), individual.to_string());
    let cost = g.gp_cost(0, kind);
    g.players[0].gpp.insert(kind.to_string(), cost - missing);
}

fn plan() -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: 0,
    }
}

fn seat_ai(gene: bool, target: VictoryTarget) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(target);
    if gene {
        ai.enable_space_people_call_the_projects();
    }
    ai
}

fn scientist() -> AdvancedAi {
    seat_ai(true, VictoryTarget::Science)
}

fn monument() -> Item {
    Item::Building {
        building: crate::name!("monument"),
    }
}

fn logistics() -> Item {
    Item::Project {
        project: Name::new(LOGISTICS),
    }
}

#[cfg(any())]
fn von_braun_on_offer_calls_logistics_on_active_controller_and_legacy_respects_gene() {
    let (mut g, city) = seat(monument(), 300.0);
    assert!(g.can_produce(0, city, &logistics()), "fixture: legal");

    let mut legacy = AdvancedAi::legacy();
    legacy.victory_target = Some(VictoryTarget::Science);
    legacy.claim_queues_for_the_space_people(&mut g, 0, &plan());
    assert_eq!(
        g.cities[&city].queue.first(),
        Some(&monument()),
        "legacy off"
    );
    assert!(!g.players[0]
        .counters
        .contains_key("space_person_project_claims"));

    seat_ai(false, VictoryTarget::Science).claim_queues_for_the_space_people(&mut g, 0, &plan());
    assert_eq!(
        g.cities[&city].queue.first(),
        Some(&logistics()),
        "victory_planning on"
    );
    assert_eq!(g.players[0].counters["space_person_project_claims"], 1);
}

#[cfg(any())]
fn native_offer_and_adaptive_science_seat_call_space_person_projects() {
    let (mut g, city) = seat(monument(), 300.0);
    // Clear live-host offer fields so native `current_great_person` matching is exercised.
    g.players[0].live_great_person_offers = None;
    g.players[0].live_great_person_offer_individuals.clear();
    let other_engineers: Vec<String> = g
        .rules
        .great_people
        .iter()
        .filter(|(id, spec)| spec.kind == "engineer" && id.as_str() != "wernher_von_braun")
        .map(|(id, _)| id.to_string())
        .collect();
    g.retired_great_people.extend(other_engineers);
    g.board_written();
    assert_eq!(
        g.current_great_person("engineer").map(|(id, _)| id),
        Some("wernher_von_braun")
    );
    let cost = g.gp_cost(0, "engineer");
    g.players[0]
        .gpp
        .insert("engineer".to_string(), cost - 240.0);

    let mut adaptive = AdvancedAi::new();
    adaptive.claim_queues_for_the_space_people(&mut g, 0, &plan());
    assert_eq!(
        g.cities[&city].queue.first(),
        Some(&logistics()),
        "adaptive Science seat reads native current_great_person and calls Logistics"
    );
    assert_eq!(g.players[0].counters["space_person_project_claims"], 1);
}

#[cfg(any())]
fn a_running_project_is_not_claimed_twice() {
    let (mut g, _) = seat(monument(), 300.0);
    let mut ai = scientist();
    ai.claim_queues_for_the_space_people(&mut g, 0, &plan());
    ai.claim_queues_for_the_space_people(&mut g, 0, &plan());
    assert_eq!(g.players[0].counters["space_person_project_claims"], 1);
}

#[cfg(any())]
fn only_a_science_aim_past_rocketry_answers() {
    let (mut g, city) = seat(monument(), 300.0);
    seat_ai(true, VictoryTarget::Culture).claim_queues_for_the_space_people(&mut g, 0, &plan());
    assert_eq!(g.cities[&city].queue.first(), Some(&monument()), "culture");

    g.players[0].techs.remove(&crate::name!("rocketry"));
    scientist().claim_queues_for_the_space_people(&mut g, 0, &plan());
    assert_eq!(g.cities[&city].queue.first(), Some(&monument()), "rocketry");
}

#[cfg(any())]
fn a_person_who_does_not_speed_the_race_calls_nothing() {
    let (mut g, city) = seat(monument(), 300.0);
    offer(&mut g, "engineer", "james_watt", 300.0);
    scientist().claim_queues_for_the_space_people(&mut g, 0, &plan());
    assert_eq!(g.cities[&city].queue.first(), Some(&monument()));
}

#[cfg(any())]
fn a_gap_out_of_reach_calls_nothing() {
    let (mut g, city) = seat(monument(), SPACE_PERSON_MAX_MISSING + 1.0);
    scientist().claim_queues_for_the_space_people(&mut g, 0, &plan());
    assert_eq!(g.cities[&city].queue.first(), Some(&monument()));
}

#[cfg(any())]
fn the_doubling_comes_before_the_lump_however_near_the_lump() {
    let (mut g, _) = seat(monument(), 500.0);
    offer(&mut g, "scientist", "carl_sagan", 50.0);
    let call = scientist().space_person_called(&g, 0, &plan()).unwrap();
    assert_eq!(call.individual, "wernher_von_braun");
}

#[cfg(any())]
fn a_threatened_city_keeps_its_queue() {
    let (mut g, city) = seat(monument(), 300.0);
    let mut threatened = plan();
    threatened.threatened_city = Some(city);
    scientist().claim_queues_for_the_space_people(&mut g, 0, &threatened);
    assert_eq!(g.cities[&city].queue.first(), Some(&monument()));
}

#[cfg(any())]
fn the_science_lanes_own_work_keeps_the_head() {
    for head in [
        Item::Building {
            building: crate::name!("research_lab"),
        },
        Item::Building {
            building: crate::name!("coal_power_plant"),
        },
        Item::Building {
            building: crate::name!("intelligence_agency"),
        },
        Item::Unit {
            unit: crate::name!("builder"),
        },
        Item::Unit {
            unit: crate::name!("warrior"),
        },
    ] {
        let (mut g, city) = seat(head.clone(), 300.0);
        scientist().claim_queues_for_the_space_people(&mut g, 0, &plan());
        assert_eq!(g.cities[&city].queue.first(), Some(&head));
    }
}

#[cfg(any())]
fn the_hold_stands_with_the_call_and_ends_with_it() {
    let (mut g, city) = seat(logistics(), 300.0);
    let ai = scientist();
    assert!(ai.space_person_project_holds(&g, 0, city, &plan(), &logistics()));
    assert!(!ai.space_person_project_holds(&g, 0, city, &plan(), &monument()));

    g.players[0].live_great_person_offer_individuals.clear();
    assert!(!ai.space_person_project_holds(&g, 0, city, &plan(), &logistics()));
}

#[cfg(any())]
fn a_city_that_took_the_project_back_is_left_alone_for_a_while() {
    let (mut g, city) = seat(monument(), 300.0);
    let mut ai = scientist();
    ai.claim_queues_for_the_space_people(&mut g, 0, &plan());
    assert_eq!(g.players[0].counters["space_person_project_claims"], 1);

    // Another claim retakes the head, as 015754Z's did every frame.
    g.cities.get_mut(&city).unwrap().queue = vec![monument()];
    ai.claim_queues_for_the_space_people(&mut g, 0, &plan());
    g.turn += 1;
    ai.claim_queues_for_the_space_people(&mut g, 0, &plan());
    assert_eq!(
        g.cities[&city].queue.first(),
        Some(&monument()),
        "stood off"
    );
    assert_eq!(g.players[0].counters["space_person_project_claims"], 1);

    g.turn += QUEUE_CLAIM_RETRY;
    ai.claim_queues_for_the_space_people(&mut g, 0, &plan());
    assert_eq!(g.cities[&city].queue.first(), Some(&logistics()), "retried");
}

#[cfg(any())]
fn a_finished_project_frees_the_city_at_once() {
    let (mut g, city) = seat(monument(), 300.0);
    let mut ai = scientist();
    ai.claim_queues_for_the_space_people(&mut g, 0, &plan());
    g.cities.get_mut(&city).unwrap().queue.clear();
    g.turn += 1;
    ai.claim_queues_for_the_space_people(&mut g, 0, &plan());
    assert_eq!(g.cities[&city].queue.first(), Some(&logistics()));
}

fn before_pad(kind: &str, person: &str, missing: f64) -> (Game, crate::mirror::StateSnapshot) {
    let (mut g, _) = seat(monument(), 300.0);
    offer(&mut g, kind, person, missing);
    g.players[0].techs.insert(crate::name!("flight"));
    g.players[0].techs.remove(&crate::name!("rocketry"));
    g.players[0]
        .live_great_person_offer_blockers
        .insert(kind.into(), "requires an active DISTRICT_SPACEPORT".into());
    let class = format!("GREAT_PERSON_CLASS_{}", kind.to_ascii_uppercase());
    let entry = crate::mirror::StateGreatPersonOffer {
        individual: Some(format!(
            "GREAT_PERSON_INDIVIDUAL_{}",
            person.to_ascii_uppercase()
        )),
        required_district: Some("DISTRICT_SPACEPORT".into()),
        ..Default::default()
    };
    let state = crate::mirror::StateSnapshot {
        turn: g.turn,
        great_person_costs: Some([(class.clone(), g.gp_cost(0, kind))].into()),
        great_person_offers: Some([(class, entry)].into()),
        ..Default::default()
    };
    (g, state)
}

#[cfg(any())]
fn earned_space_people_can_wait_for_the_pad_from_flight() {
    for &(kind, individual, _) in &SPACE_PEOPLE {
        let (observed, state) = before_pad(kind, individual, 0.0);
        let mut g = observed.clone();
        scientist().native_plan_for_space_people(&mut g, &state);
        let claim = Action::RecruitGreatPerson { kind: kind.into() };
        assert!(g.legal_great_person_recruit_actions(0).contains(&claim));
        g.apply(0, &claim).unwrap();
        assert!(!g.great_person_class_offered_now(0, kind));
        assert!(!observed
            .legal_great_person_recruit_actions(0)
            .contains(&claim));
    }
}

#[cfg(any())]
fn paid_bid_waits_for_rocketry_and_still_needs_the_money() {
    let (mut g, state) = before_pad("scientist", "carl_sagan", 1.0);
    let ai = scientist();
    ai.native_plan_for_space_people(&mut g, &state);
    assert!(g.live_great_person_offer_blocker(0, "scientist").is_some());
    g.players[0].techs.insert(crate::name!("rocketry"));
    g.players[0].faith = 0.0;
    ai.native_plan_for_space_people(&mut g, &state);
    assert!(g.live_great_person_offer_blocker(0, "scientist").is_none());
    assert!(g.legal_great_person_recruit_actions(0).is_empty());
    let bid = Action::PatronizeGreatPerson {
        kind: "scientist".into(),
        currency: "faith".into(),
    };
    assert!(g.apply(0, &bid).is_err());
    let price = g
        .great_person_patronage_price(0, "scientist", "faith")
        .unwrap();
    g.players[0].faith = price;
    g.apply(0, &bid).unwrap();
    assert_eq!(g.players[0].faith, 0.0);
}

#[cfg(any())]
fn banking_needs_an_armed_science_race_and_flight() {
    let (mut g, state) = before_pad("scientist", "stephanie_kwolek", 0.0);
    let held = |g: &Game| g.live_great_person_offer_blocker(0, "scientist").is_some();
    seat_ai(false, VictoryTarget::Science).native_plan_for_space_people(&mut g, &state);
    assert!(held(&g));
    seat_ai(true, VictoryTarget::Culture).native_plan_for_space_people(&mut g, &state);
    assert!(held(&g));
    g.victory_conditions.science = false;
    scientist().native_plan_for_space_people(&mut g, &state);
    assert!(held(&g));
    g.victory_conditions.science = true;
    g.players[0].techs.remove(&crate::name!("flight"));
    scientist().native_plan_for_space_people(&mut g, &state);
    assert!(held(&g));
}

#[cfg(any())]
fn leave_another_person_a_second_requirement_and_an_unnamed_offer_alone() {
    let (mut g, mut state) = before_pad("scientist", "isaac_newton", 0.0);
    let ai = scientist();
    ai.native_plan_for_space_people(&mut g, &state);
    assert!(g.live_great_person_offer_blocker(0, "scientist").is_some());
    offer(&mut g, "scientist", "carl_sagan", 0.0);
    ai.native_plan_for_space_people(&mut g, &state);
    assert!(g.live_great_person_offer_blocker(0, "scientist").is_some());
    let entry = state
        .great_person_offers
        .as_mut()
        .unwrap()
        .values_mut()
        .next()
        .unwrap();
    entry.individual = Some("GREAT_PERSON_INDIVIDUAL_CARL_SAGAN".into());
    entry.required_missing_building = Some("BUILDING_LIBRARY".into());
    ai.native_plan_for_space_people(&mut g, &state);
    assert!(g.live_great_person_offer_blocker(0, "scientist").is_some());
    state.great_person_offers = None;
    ai.native_plan_for_space_people(&mut g, &state);
    assert!(g.live_great_person_offer_blocker(0, "scientist").is_some());
}

#[cfg(any())]
fn robert_goddard_calls_logistics_at_industrialization_and_yields_to_higher_tiers() {
    let (mut g, city) = seat(monument(), 250.0);
    g.players[0].techs.remove(&crate::name!("rocketry"));
    g.players[0].techs.insert(crate::name!("industrialization"));
    offer(&mut g, "engineer", "robert_goddard", 250.0);

    let call = scientist().space_person_called(&g, 0, &plan()).unwrap();
    assert_eq!(call.individual, "robert_goddard");
    assert_eq!(call.project, LOGISTICS);

    scientist().claim_queues_for_the_space_people(&mut g, 0, &plan());
    assert_eq!(g.cities[&city].queue.first(), Some(&logistics()));

    // Once Rocketry is known and Carl Sagan is also offered, the higher-tier
    // lump grant outranks Goddard even if Goddard is closer.
    g.players[0].techs.insert(crate::name!("rocketry"));
    offer(&mut g, "scientist", "carl_sagan", 400.0);
    let call = scientist().space_person_called(&g, 0, &plan()).unwrap();
    assert_eq!(call.individual, "carl_sagan");
}

#[cfg(any())]
fn mature_science_idle_queues_run_campus_research_grants_and_dark_lab_logistics() {
    let (mut g, ranked) = crate::ai::industrial_zones::tests::producer_empire("SCIIDLE", 94_202, 1);
    let cid = ranked[0];
    g.turn = 115;
    g.players[0].techs.insert(crate::name!("industrialization"));
    g.players[0].techs.insert(crate::name!("education"));
    for &id in &ranked {
        g.cities.get_mut(&id).unwrap().queue.clear();
    }
    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(crate::name!("university"));
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_science_victory_drive();
    ai.maintain_science_drive(&g, 0);
    let p = plan();

    // While fewer than 3 core Industrial Zones stand and `cid` can place one,
    // keep the queue open for industry rather than jumping early into CRG.
    ai.claim_queues_for_the_space_people(&mut g, 0, &p);
    assert_eq!(
        g.cities[&cid].queue.first(),
        None,
        "core Industrial Zones come before Campus Research Grants"
    );

    // Once core Industrial Zones, Workshop and Factory are in place, a mature
    // idle Campus city runs Campus Research Grants instead of falling through
    // to filler.
    for &id in ranked.iter().take(3) {
        crate::game::install_test_district(&mut g, id, "industrial_zone");
        g.cities
            .get_mut(&id)
            .unwrap()
            .buildings
            .extend([crate::name!("workshop"), crate::name!("factory")]);
        g.cities.get_mut(&id).unwrap().queue.clear();
    }
    ai.claim_queues_for_the_space_people(&mut g, 0, &p);
    assert_eq!(
        g.cities[&cid].queue.first(),
        Some(&Item::Project {
            project: crate::name!("campus_research_grants")
        }),
        "mature idle Campus city past Industrialization runs Campus Research Grants"
    );

    // When a dark Research Lab stands in an IZ city without fuel for a plant,
    // Industrial Zone Logistics powers the Lab immediately for 0 Coal.
    g.players[0].techs.insert(crate::name!("chemistry"));
    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(crate::name!("research_lab"));
    g.cities.get_mut(&cid).unwrap().queue.clear();
    ai.claim_queues_for_the_space_people(&mut g, 0, &p);
    assert_eq!(
        g.cities[&cid].queue.first(),
        Some(&Item::Project {
            project: crate::name!("industrial_zone_logistics")
        }),
        "dark Research Lab with active IZ and no fuel runs Industrial Zone Logistics"
    );
}

#[cfg(any())]
fn mature_science_idle_queues_catch_up_culture_and_protect_pop10_amenities_before_crg() {
    let (mut g, ranked) = crate::ai::industrial_zones::tests::producer_empire("SCICAM", 94_209, 4);
    g.turn = 120;
    g.players[0].techs.insert(crate::name!("industrialization"));
    g.players[0].techs.insert(crate::name!("education"));
    g.players[0].civics.insert(crate::name!("drama_poetry"));
    g.players[0].civics.insert(crate::name!("games_recreation"));
    g.players[0].civics.insert(crate::name!("natural_history"));
    for &id in &ranked {
        if !g.city_has_district_family(&g.cities[&id], crate::name!("campus")) {
            crate::game::install_test_district(&mut g, id, "campus");
        }
        if !g.city_has_district_family(&g.cities[&id], crate::name!("industrial_zone")) {
            crate::game::install_test_district(&mut g, id, "industrial_zone");
        }
        let city = g.cities.get_mut(&id).unwrap();
        city.pop = 10;
        city.buildings.extend([
            crate::name!("monument"),
            crate::name!("library"),
            crate::name!("university"),
            crate::name!("workshop"),
            crate::name!("factory"),
        ]);
        city.queue.clear();
    }
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_science_victory_drive();
    ai.maintain_science_drive(&g, 0);
    let p = plan();

    // 1. Mid-game Culture catch-up: keep Amenities healthy (+2) so Culture
    // catch-up is tested in isolation; before Class Struggle, a calm non-launch
    // Campus city with lagging Culture builds its Amphitheater before looping
    // Campus Research Grants.
    let modeled: Vec<(u32, i64)> = g
        .player_city_ids(0)
        .into_iter()
        .map(|id| (id, g.city_amenity_surplus(&g.cities[&id])))
        .collect();
    for (id, surplus) in modeled {
        std::sync::Arc::make_mut(&mut g.observed_city_amenity_adjustments).insert(id, 4 - surplus);
    }
    assert!(g
        .player_city_ids(0)
        .into_iter()
        .all(|id| g.city_amenity_surplus(&g.cities[&id]) > 0));
    let target = ranked[1];
    crate::game::install_test_district(&mut g, target, "theater_square");
    g.cities.get_mut(&target).unwrap().queue.clear();
    // Keep other cities busy so we test `target` in isolation.
    for &id in &ranked {
        if id != target {
            g.cities.get_mut(&id).unwrap().queue.push(monument());
        }
    }
    ai.claim_queues_for_the_space_people(&mut g, 0, &p);
    assert_eq!(
        g.cities[&target].queue.first(),
        Some(&Item::Building {
            building: crate::name!("amphitheater")
        }),
        "mature Science city with Theater Square builds Amphitheater before CRG while Communism is locked"
    );

    // Once Class Struggle is owned, the same city returns to Campus Research Grants.
    g.players[0].civics.insert(crate::name!("class_struggle"));
    g.cities.get_mut(&target).unwrap().queue.clear();
    ai.claim_queues_for_the_space_people(&mut g, 0, &p);
    assert_eq!(
        g.cities[&target].queue.first(),
        Some(&Item::Project {
            project: crate::name!("campus_research_grants")
        }),
        "once Communism is unlocked, mature Campus city resumes CRG"
    );

    // 2. Mid-game Pop-10+ Amenity protection: when >= 2 cities dip negative,
    // an idle city with an Entertainment Complex + Arena builds its regional
    // Zoo before looping Campus Research Grants.
    crate::game::install_test_district(&mut g, target, "entertainment_complex");
    g.cities
        .get_mut(&target)
        .unwrap()
        .buildings
        .push(crate::name!("arena"));
    std::sync::Arc::make_mut(&mut g.observed_city_amenity_adjustments).clear();
    let modeled_short: Vec<(u32, i64)> = g
        .player_city_ids(0)
        .into_iter()
        .map(|id| (id, g.city_amenity_surplus(&g.cities[&id])))
        .collect();
    for (id, surplus) in modeled_short {
        std::sync::Arc::make_mut(&mut g.observed_city_amenity_adjustments).insert(id, -2 - surplus);
    }
    g.cities.get_mut(&target).unwrap().queue.clear();
    ai.claim_queues_for_the_space_people(&mut g, 0, &p);
    assert_eq!(
        g.cities[&target].queue.first(),
        Some(&Item::Building {
            building: crate::name!("zoo")
        }),
        "Pop-10+ Science empire with negative Amenities builds regional Zoo before CRG"
    );
}

#[cfg(any())]
fn space_people_skip_held_spaceport_city_and_preserve_frozen_parity() {
    let mut g = Game::new_full(1, 28, 18, 91_779, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.hills = true;
        tile.feature = None;
        tile.resource = None;
    }
    g.current = 0;
    g.players[0].techs.insert(crate::name!("rocketry"));
    g.players[0].techs.insert(crate::name!("apprenticeship"));
    g.players[0].techs.insert(crate::name!("satellites"));
    g.players[0]
        .science_projects
        .insert("launch_earth_satellite".into());

    let first_pad = g.found_city_for(0, (4, 6), None);
    let pad_city = g.found_city_for(0, (12, 6), None);
    let other_city = g.found_city_for(0, (20, 6), None);
    crate::game::install_test_district(&mut g, first_pad, "spaceport");
    crate::game::install_test_district(&mut g, pad_city, "industrial_zone");
    crate::game::install_test_district(&mut g, other_city, "industrial_zone");

    // `pad_city` has an unfinished second Spaceport foundation with 5 turns left
    // and an empty queue (Game 5 p5 t183 Angkor Thom).
    let pad_site = g.cities[&pad_city]
        .owned_tiles
        .iter()
        .copied()
        .find(|p| *p != g.cities[&pad_city].pos && g.map.tiles[p].district.is_none())
        .unwrap();
    g.map.tiles.get_mut(&pad_site).unwrap().hills = false;
    g.map.tiles.get_mut(&pad_site).unwrap().district_foundation =
        Some(crate::world::DistrictFoundation {
            district: crate::name!("spaceport"),
            cost: 900.0,
        });
    g.cities.get_mut(&pad_city).unwrap().pop = 12;
    g.cities.get_mut(&pad_city).unwrap().buildings.extend([
        crate::name!("workshop"),
        crate::name!("factory"),
        crate::name!("coal_power_plant"),
    ]);
    let pad_item = Item::District {
        district: crate::name!("spaceport"),
        pos: pad_site,
    };
    let pad_key = Game::item_progress_key(&pad_item);
    g.cities
        .get_mut(&pad_city)
        .unwrap()
        .production_progress
        .insert(pad_key, 800.0);
    g.cities.get_mut(&pad_city).unwrap().queue.clear();
    g.cities.get_mut(&other_city).unwrap().queue = vec![monument()];
    offer(&mut g, "engineer", "sergei_korolev", 50.0);
    g.board_written();

    let mut ai = scientist();
    ai.enable_launch_pad_holds_its_queue();
    ai.enable_every_pad_holds_its_queue();
    assert!(
        ai.every_pad_holds_city(&g, 0, pad_city) && ai.launch_pad_holds_city(&g, 0, pad_city),
        "fixture: second Spaceport city is held by every-pad-holds-its-queue"
    );

    // Planning seat skips the held Spaceport city and gives Logistics to `other_city`.
    let mut live = g.clone();
    ai.claim_queues_for_the_space_people(&mut live, 0, &plan());
    assert!(
        live.cities[&pad_city].queue.is_empty(),
        "planning seat does not overwrite held Spaceport city with Logistics"
    );
    assert_eq!(
        live.cities[&other_city].queue.first(),
        Some(&logistics()),
        "Logistics routes to the next productive non-pad city instead"
    );

    // Frozen rival chair preserves historical behavior (takes `pad_city`).
    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    let mut frozen_g = g;
    frozen.claim_queues_for_the_space_people(&mut frozen_g, 0, &plan());
    assert_eq!(
        frozen_g.cities[&pad_city].queue.first(),
        Some(&logistics()),
        "frozen rival chair preserves pre-fix Spaceport-city Logistics selection"
    );
}

#[cfg(any())]
fn planning_spares_industrial_buildings_from_space_person_logistics_and_runs_adaptive_mature_queues(
) {
    let mut g = Game::new_full(2, 32, 20, 42_019, 250, 0, false);
    for pid in 0..2 {
        for uid in g.player_unit_ids(pid) {
            g.remove_unit(uid);
        }
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.hills = true;
        tile.feature = None;
        tile.resource = None;
    }
    g.current = 0;
    g.victory_conditions.science = true;
    for tech in ["apprenticeship", "industrialization", "rocketry"] {
        g.players[0].techs.insert(Name::new(tech));
    }
    let factory_city = g.found_city_for(0, (4, 6), None);
    let other_city = g.found_city_for(0, (12, 6), None);
    let third_city = g.found_city_for(0, (20, 6), None);
    for cid in [factory_city, other_city, third_city] {
        crate::game::install_test_district(&mut g, cid, "industrial_zone");
        g.cities
            .get_mut(&cid)
            .unwrap()
            .buildings
            .push(crate::name!("workshop"));
    }
    let factory = Item::Building {
        building: crate::name!("factory"),
    };
    assert!(g.can_produce(0, factory_city, &factory));
    g.cities.get_mut(&factory_city).unwrap().queue = vec![factory.clone()];
    g.cities.get_mut(&other_city).unwrap().queue = vec![monument()];
    g.cities.get_mut(&third_city).unwrap().queue = vec![monument()];
    std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        factory_city,
        crate::rules::Yields {
            production: 40.0,
            ..Default::default()
        },
    );
    offer(&mut g, "engineer", "robert_goddard", 50.0);
    g.board_written();

    let mut ai = scientist();
    let mut live = g.clone();
    ai.claim_queues_for_the_space_people(&mut live, 0, &plan());
    assert_eq!(
        live.cities[&factory_city].queue.first(),
        Some(&factory),
        "planning spares a queued Factory from Robert Goddard Logistics displacement"
    );
    assert_eq!(
        live.cities[&other_city].queue.first(),
        Some(&logistics()),
        "Logistics routes to the next Industrial Zone city instead"
    );

    let mut frozen = scientist();
    frozen.set_rival_rules_frozen();
    let mut frozen_g = g.clone();
    frozen.claim_queues_for_the_space_people(&mut frozen_g, 0, &plan());
    assert_eq!(
        frozen_g.cities[&factory_city].queue.first(),
        Some(&logistics()),
        "frozen rival chair preserves pre-fix Factory displacement"
    );

    // Adaptive seat racing Science (`victory_target == None`,
    // `raced_target == Some(Science)`) receives mature idle queue
    // Factory/Campus claims under planning rules, while frozen stays unchanged.
    let mut idle_g = g;
    for cid in [factory_city, other_city, third_city] {
        idle_g.cities.get_mut(&cid).unwrap().queue.clear();
    }
    let mut adaptive = AdvancedAi::new();
    adaptive.enable_science_victory_drive();
    adaptive.science_drive = Some(ScienceDrive {
        since: 80,
        reviewed: 100,
        standing: crate::ai::advanced::science_victory_drive::ScienceStanding {
            own_science: 200.0,
            best_rival_science: 150.0,
            own_techs: 30,
            best_rival_techs: 28,
        },
        launch_city: Some(factory_city),
        assigned: false,
        answering: false,
    });
    assert_eq!(adaptive.victory_target, None);
    assert_eq!(adaptive.raced_target(), Some(VictoryTarget::Science));
    let mut live_idle = idle_g.clone();
    adaptive.claim_mature_science_idle_queues(&mut live_idle, 0, &plan());
    assert_eq!(
        live_idle.cities[&factory_city].queue.first(),
        Some(&factory),
        "adaptive Science seat claims Factory on idle mature queue"
    );
    let mut frozen_adaptive = adaptive;
    frozen_adaptive.set_rival_rules_frozen();
    frozen_adaptive.claim_mature_science_idle_queues(&mut idle_g, 0, &plan());
    assert!(
        idle_g.cities[&factory_city].queue.is_empty(),
        "frozen adaptive chair preserves pre-fix idle queue"
    );
}

#[cfg(any())]
fn pre_industrial_science_catches_up_monument_and_late_large_empire_builds_museum() {
    let (mut g, ranked) = crate::ai::industrial_zones::tests::producer_empire("SCICUL", 94_215, 6);
    g.turn = 85;
    g.players[0].techs.insert(crate::name!("education"));
    g.players[0].civics.insert(crate::name!("drama_poetry"));
    g.players[0].civics.insert(crate::name!("humanism"));
    for &id in &ranked {
        if !g.city_has_district_family(&g.cities[&id], crate::name!("campus")) {
            crate::game::install_test_district(&mut g, id, "campus");
        }
        let city = g.cities.get_mut(&id).unwrap();
        city.pop = 6;
        city.buildings
            .extend([crate::name!("library"), crate::name!("university")]);
        city.queue.clear();
    }
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_science_victory_drive();
    ai.maintain_science_drive(&g, 0);
    let p = plan();

    // Pre-Industrialization (`!crg_open`): idle queues stay free for BasicAi's
    // core Commercial Hubs, Industrial Zones, Workshops, and defense.
    let target = ranked[1];
    g.cities
        .get_mut(&target)
        .unwrap()
        .buildings
        .retain(|b| *b != "monument");
    for &id in &ranked {
        if id != target {
            g.cities.get_mut(&id).unwrap().queue.push(monument());
        }
    }
    ai.claim_queues_for_the_space_people(&mut g, 0, &p);
    assert!(
        g.cities[&target].queue.is_empty(),
        "pre-Industrialization Science idle queue must not be hijacked ahead of core districts: {:?}",
        g.cities[&target].queue.first()
    );

    // Post-Class Struggle + Cold War on a 6+ city empire still chasing Space Race /
    // Globalization: builds Art/Arch Museum before looping CRG.
    g.turn = 135;
    g.players[0].techs.insert(crate::name!("industrialization"));
    g.players[0].civics.insert(crate::name!("class_struggle"));
    g.players[0].civics.insert(crate::name!("cold_war"));
    crate::game::install_test_district(&mut g, target, "theater_square");
    {
        let city = g.cities.get_mut(&target).unwrap();
        city.buildings
            .extend([crate::name!("monument"), crate::name!("amphitheater")]);
        city.queue.clear();
    }
    let modeled: Vec<(u32, i64)> = g
        .player_city_ids(0)
        .into_iter()
        .map(|id| (id, g.city_amenity_surplus(&g.cities[&id])))
        .collect();
    for (id, surplus) in modeled {
        std::sync::Arc::make_mut(&mut g.observed_city_amenity_adjustments).insert(id, 4 - surplus);
    }
    ai.claim_queues_for_the_space_people(&mut g, 0, &p);
    assert!(
        matches!(
            g.cities[&target].queue.first(),
            Some(Item::Building { building })
                if *building == "art_museum" || *building == "archaeological_museum"
        ),
        "6+ city Science empire chasing Globalization builds Museum when Culture lags: {:?}",
        g.cities[&target].queue.first()
    );
}

#[cfg(any())]
fn large_no_barbarians_board_banks_space_people_before_pad_with_parity() {
    let (mut g, state) = before_pad("scientist", "carl_sagan", 0.0);
    // Expand the fixture board dimensions and major count to match a large
    // No-Barbarians planning table.
    let mut big = Game::new_full(6, 74, 46, 91_215, 250, 0, false);
    big.barb_pid = None;
    big.turn = g.turn;
    big.victory_conditions = g.victory_conditions;
    big.players[0] = g.players[0].clone();
    let big_state = crate::mirror::StateSnapshot {
        turn: big.turn,
        great_person_costs: state.great_person_costs.clone(),
        great_person_offers: state.great_person_offers.clone(),
        ..Default::default()
    };

    // Adaptive (`victory_target = None`) planning seat with
    // `space-people-call-the-projects` OFF still banks earned Sagan before pad.
    let adaptive = AdvancedAi {
        victory_planning: true,
        plan: Some(plan()),
        ..Default::default()
    };
    assert!(!adaptive.space_people_call_the_projects);
    let mut live = big.clone();
    adaptive.native_plan_for_space_people(&mut live, &big_state);
    assert!(
        live.live_great_person_offer_blocker(0, "scientist")
            .is_none(),
        "large No-Barbarians Adaptive Science seat lifts Spaceport blocker to bank earned Sagan"
    );

    // Parity: frozen rivals, barbarian-on boards, and small boards stay inert
    // when the opt-in gene is off.
    let mut frozen = adaptive.clone();
    frozen.set_rival_rules_frozen();
    let mut frozen_g = big.clone();
    frozen.native_plan_for_space_people(&mut frozen_g, &big_state);
    assert!(frozen_g
        .live_great_person_offer_blocker(0, "scientist")
        .is_some());

    let mut with_barbs = big.clone();
    with_barbs.barb_pid = Some(5);
    adaptive.native_plan_for_space_people(&mut with_barbs, &big_state);
    assert!(with_barbs
        .live_great_person_offer_blocker(0, "scientist")
        .is_some());

    let mut small_ai = AdvancedAi::targeting(VictoryTarget::Science);
    small_ai.disable_space_people_call_the_projects();
    small_ai.native_plan_for_space_people(&mut g, &state);
    assert!(g.live_great_person_offer_blocker(0, "scientist").is_some());
}
