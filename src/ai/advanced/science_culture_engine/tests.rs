use super::*;

/// Build a 3-city Science empire with `writing` + `drama_poetry`, pop 7 in
/// each city (2 specialty district slots), a standing unpillaged Campus and
/// Library in every city, and high production so Theater Squares and
/// Amphitheaters finish well inside `SCIENCE_CULTURE_MAX_STANDARD_TURNS`.
fn three_campus_science_empire() -> (Game, Vec<u32>) {
    let mut g = Game::new_full(2, 44, 28, 842_119, 250, 0, false);
    g.players[0].civ = "Gran Colombia".to_string();
    g.players[0].techs.insert(crate::name!("writing"));
    g.players[0].civics.insert(crate::name!("drama_poetry"));
    g.players[0].gold = 500.0;
    g.players[0].gold_per_turn = 40.0;
    g.turn = 95;

    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| g.units[uid].kind == "settler")
        .expect("fixture: a settler");
    g.apply(0, &Action::FoundCity { unit: settler })
        .expect("fixture: capital founds");
    for uid in g.player_unit_ids(0) {
        g.remove_unit(uid);
    }
    let home = g.cities[&g.player_city_ids(0)[0]].pos;
    let mut placed = vec![home];
    let mut candidates: Vec<Pos> = g
        .map
        .tiles
        .iter()
        .filter(|(_, tile)| !g.rules.is_water(tile) && tile.terrain != "mountain")
        .map(|(pos, _)| *pos)
        .collect();
    candidates.sort();
    for pos in candidates {
        if placed.len() >= 3 {
            break;
        }
        if placed.iter().all(|other| g.wdist(pos, *other) >= 5) && g.wdist(pos, home) <= 14 {
            g.place_city(0, pos, None);
            placed.push(pos);
        }
    }
    let cities = g.player_city_ids(0);
    assert_eq!(cities.len(), 3, "fixture: three cities");

    for &cid in &cities {
        // Ensure every city has pop 7 (2 specialty district slots), plenty of
        // owned passable land tiles, a standing Campus, and a standing Library.
        let center = g.cities[&cid].pos;
        let ring: Vec<Pos> = g.cities[&cid].owned_tiles.clone();
        for pos in &ring {
            if *pos != center {
                if let Some(tile) = g.map.tiles.get_mut(pos) {
                    tile.terrain = crate::name!("plains");
                    tile.hills = true;
                    tile.improvement = Some(crate::name!("mine"));
                    tile.feature = None;
                }
            }
        }
        let campus_pos = g
            .district_sites(cid, crate::name!("campus"))
            .into_iter()
            .next()
            .expect("fixture: campus site");
        let city = g.cities.get_mut(&cid).unwrap();
        city.pop = 7;
        city.queue.clear();
        city.districts.insert(crate::name!("campus"), campus_pos);
        city.buildings.push(crate::name!("library"));
        city.buildings.push(crate::name!("granary"));
        city.buildings.push(crate::name!("monument"));
        g.map.tiles.get_mut(&campus_pos).unwrap().district = Some(crate::name!("campus"));
    }
    (g, cities)
}

fn seat(target: VictoryTarget, on: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(target);
    if on {
        ai.enable_science_seat_builds_the_culture_engine();
    }
    ai
}

fn scout() -> Item {
    Item::Unit {
        unit: crate::name!("scout"),
    }
}

#[cfg(any())]
fn science_seat_builds_the_culture_engine_is_opt_in() {
    super::super::test_support::opt_in_off_in_both_controllers(
        "science-seat-builds-the-culture-engine",
        |ai| ai.science_seat_builds_the_culture_engine,
    );
}

#[cfg(any())]
fn claims_up_to_two_theater_squares_over_routine_work_and_holds_queue() {
    let (mut g, cities) = three_campus_science_empire();
    for &cid in &cities {
        g.cities.get_mut(&cid).unwrap().queue = vec![scout()];
    }

    // Off or non-Science target: exact no-op.
    for ai in [
        seat(VictoryTarget::Science, false),
        seat(VictoryTarget::Domination, true),
    ] {
        let mut copy = g.clone();
        let plan = ai.assess(&copy, 0);
        ai.claim_science_culture_engine(&mut copy, 0, &plan);
        for &cid in &cities {
            assert_eq!(copy.cities[&cid].queue.first(), Some(&scout()));
        }
    }

    // On for Science: claims one Theater Square per call up to cap 2, leaving
    // the third city alone.
    let ai = seat(VictoryTarget::Science, true);
    let plan = ai.assess(&g, 0);
    ai.claim_science_culture_engine(&mut g, 0, &plan);
    let queued_1: Vec<u32> = cities
        .iter()
        .copied()
        .filter(|cid| {
            matches!(
                g.cities[cid].queue.first(),
                Some(Item::District { district, .. }) if g.district_family(*district) == "theater_square"
            )
        })
        .collect();
    assert_eq!(queued_1.len(), 1, "first call claims one Theater Square");
    assert!(
        ai.science_culture_engine_holds(
            &g,
            0,
            queued_1[0],
            &plan,
            &g.cities[&queued_1[0]].queue[0]
        ),
        "claimed Theater Square holds against governor rescoring"
    );

    ai.claim_science_culture_engine(&mut g, 0, &plan);
    let queued_2: Vec<u32> = cities
        .iter()
        .copied()
        .filter(|cid| {
            matches!(
                g.cities[cid].queue.first(),
                Some(Item::District { district, .. }) if g.district_family(*district) == "theater_square"
            )
        })
        .collect();
    assert_eq!(
        queued_2.len(),
        2,
        "second call claims the second Theater Square"
    );

    ai.claim_science_culture_engine(&mut g, 0, &plan);
    let queued_3: Vec<u32> = cities
        .iter()
        .copied()
        .filter(|cid| {
            matches!(
                g.cities[cid].queue.first(),
                Some(Item::District { district, .. }) if g.district_family(*district) == "theater_square"
            )
        })
        .collect();
    assert_eq!(
        queued_3.len(),
        SCIENCE_CULTURE_TARGET,
        "third call respects the two-Theater cap"
    );
}

#[cfg(any())]
fn claims_amphitheater_and_spares_science_settlers_and_finished_civics() {
    let (mut g, cities) = three_campus_science_empire();
    // City 0 already holds a standing Theater Square lacking an Amphitheater.
    let c0 = cities[0];
    let theater_pos = g
        .district_sites(c0, crate::name!("theater_square"))
        .into_iter()
        .next()
        .expect("fixture: theater site");
    g.cities
        .get_mut(&c0)
        .unwrap()
        .districts
        .insert(crate::name!("theater_square"), theater_pos);
    g.map.tiles.get_mut(&theater_pos).unwrap().district = Some(crate::name!("theater_square"));
    g.cities.get_mut(&c0).unwrap().queue = vec![scout()];

    // City 1 is building a Settler; City 2 is building a University (after Education).
    g.players[0].techs.insert(crate::name!("education"));
    g.cities.get_mut(&cities[1]).unwrap().queue = vec![Item::Unit {
        unit: crate::name!("settler"),
    }];
    g.cities.get_mut(&cities[2]).unwrap().queue = vec![Item::Building {
        building: crate::name!("university"),
    }];
    // City 0 also has its University built so it has no owed Campus building.
    g.cities
        .get_mut(&c0)
        .unwrap()
        .buildings
        .push(crate::name!("university"));

    let ai = seat(VictoryTarget::Science, true);
    let plan = ai.assess(&g, 0);
    ai.claim_science_culture_engine(&mut g, 0, &plan);

    assert_eq!(
        g.cities[&c0].queue.first(),
        Some(&Item::Building {
            building: crate::name!("amphitheater")
        }),
        "standing Theater Square claims its Amphitheater over a Scout"
    );
    assert!(ai.science_culture_engine_holds(&g, 0, c0, &plan, &g.cities[&c0].queue[0]));
    assert_eq!(
        g.cities[&cities[1]].queue.first(),
        Some(&Item::Unit {
            unit: crate::name!("settler")
        }),
        "Settler keeps its queue"
    );
    assert_eq!(
        g.cities[&cities[2]].queue.first(),
        Some(&Item::Building {
            building: crate::name!("university")
        }),
        "University keeps its queue"
    );

    // Once Communism, Space Race, and Globalization are all adopted, the claim
    // stands down completely.
    g.players[0].civics.insert(crate::name!("class_struggle"));
    g.players[0].civics.insert(crate::name!("space_race"));
    g.players[0].civics.insert(crate::name!("globalization"));
    g.cities.get_mut(&c0).unwrap().queue = vec![scout()];
    let plan2 = ai.assess(&g, 0);
    ai.claim_science_culture_engine(&mut g, 0, &plan2);
    assert_eq!(
        g.cities[&c0].queue.first(),
        Some(&scout()),
        "stands down once all three target Science civics are adopted"
    );
}
