use super::*;

/// Our one city on the first land tile with a legal Neighborhood site,
/// Urbanization adopted, its Aqueduct already standing (so the cheaper fix is
/// spent), every unit removed, the population at its housing, and Production
/// banked on every Neighborhood site so the claim finishes inside the cap.
/// Returns the game and our city.
fn capped_city() -> Option<(Game, u32)> {
    for seed in [936_231_u64, 424_243, 777_011, 31_339] {
        let mut base = Game::new_full(1, 32, 20, seed, 200, 0, false);
        for uid in base.player_unit_ids(0) {
            base.remove_unit(uid);
        }
        let mut sites: Vec<Pos> = base
            .map
            .tiles
            .iter()
            .filter(|(_, tile)| !base.rules.is_water(tile))
            .map(|(pos, _)| *pos)
            .collect();
        sites.sort();
        for site in sites {
            let mut game = base.clone();
            let ours = game.place_city(0, site, None);
            game.players[0].civics.insert(crate::name!("urbanization"));
            let neighborhood = BasicAi::civ_district(&game, 0, "neighborhood");
            let legal: Vec<Pos> = game
                .district_sites(ours, neighborhood)
                .into_iter()
                .filter(|pos| {
                    game.can_produce(
                        0,
                        ours,
                        &Item::District {
                            district: neighborhood,
                            pos: *pos,
                        },
                    )
                })
                .collect();
            if legal.is_empty() {
                continue;
            }
            game.turn = game.standard_duration(170);
            let aqueduct = BasicAi::civ_district(&game, 0, "aqueduct");
            let center = game.cities[&ours].pos;
            let city = game.cities.get_mut(&ours).unwrap();
            city.districts.insert(aqueduct, center);
            city.queue.clear();
            for pos in &legal {
                let item = Item::District {
                    district: neighborhood,
                    pos: *pos,
                };
                city.production_progress
                    .insert(Game::item_progress_key(&item), 50.0);
            }
            let housing = game.city_housing(&game.cities[&ours]);
            game.cities.get_mut(&ours).unwrap().pop =
                (housing.ceil() as i32).max(CAPPED_NEIGHBORHOOD_MIN_POP);
            return Some((game, ours));
        }
    }
    None
}

fn armed() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_neighborhood_houses_the_capped_city();
    ai
}

fn head(game: &Game, cid: u32) -> Option<Item> {
    game.cities[&cid].queue.first().cloned()
}

fn warrior() -> Item {
    Item::Unit {
        unit: crate::name!("warrior"),
    }
}

/// A fresh, one-turn site with exactly 36 food left in the growth bank,
/// neither a housing cushion nor an amenity penalty.
fn fresh_site(surplus: f64) -> (Game, u32) {
    use std::sync::Arc;
    let (mut g, cid) = capped_city().expect("a legal Neighborhood");
    let pop = g.cities[&cid].pop;
    let need = g.growth_cost(pop);
    let city = g.cities.get_mut(&cid).unwrap();
    city.production_progress.clear();
    city.food = need - 36.0;
    let housing = g.city_housing(&g.cities[&cid]);
    Arc::make_mut(&mut g.observed_city_housing_adjustments).insert(cid, pop as f64 - housing);
    let amenities = g.city_amenity_surplus(&g.cities[&cid]);
    Arc::make_mut(&mut g.observed_city_amenity_adjustments).insert(cid, -amenities);
    let yields = g.city_yields(cid);
    Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        cid,
        crate::rules::Yields {
            food: 2.0 * pop as f64 + surplus - yields.food,
            production: 1200.0 - yields.production,
            ..Default::default()
        },
    );
    (g, cid)
}

#[cfg(any())]
fn a_new_neighborhood_must_advance_growth_in_time() {
    let ai = armed();
    for (surplus, claimable) in [(-1.0, false), (0.0, false), (0.25, false), (6.0, true)] {
        let (mut g, cid) = fresh_site(surplus);
        let plan = ai.assess(&g, 0);
        g.cities.get_mut(&cid).unwrap().queue = vec![warrior()];
        // A current order that finishes this turn stays ahead of even a
        // useful Neighborhood. Give the same Warrior two turns for the
        // displacement check and use the actual district cost.
        ai.claim_capped_neighborhood(&mut g, 0, &plan);
        assert_eq!(head(&g, cid), Some(warrior()));
        let rate = 0.75 * g.item_cost_for_city(0, cid, &warrior());
        let delta = rate - g.city_yields(cid).production;
        std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments)
            .get_mut(&cid)
            .unwrap()
            .production += delta;
        assert!(AdvancedAi::capped_aqueduct_may_defer(
            &g,
            0,
            cid,
            &warrior(),
            false
        ));
        let claim = ai.capped_neighborhood_item(&g, 0, cid, &plan);
        assert_eq!(claim.is_some(), claimable, "food surplus {surplus}");
        ai.claim_capped_neighborhood(&mut g, 0, &plan);
        assert_eq!(
            head(&g, cid),
            Some(claim.map_or_else(warrior, |claim| claim.item)),
            "only timely growth displaces the current order"
        );
    }
}

#[cfg(any())]
fn public_transport_can_supply_the_missing_food() {
    let (mut g, cid) = fresh_site(0.0);
    let ai = armed();
    let plan = ai.assess(&g, 0);
    let district = crate::name!("neighborhood");
    for site in g.district_sites(cid, district) {
        std::sync::Arc::make_mut(&mut g.observed_appeal).insert(site, 4);
    }
    assert!(ai.capped_neighborhood_item(&g, 0, cid, &plan).is_none());
    g.players[0]
        .policies
        .insert(crate::name!("public_transport"));
    assert!(g.policy_effect(0, crate::name!("neighborhood_food")) > 0.0);
    assert!(ai.capped_neighborhood_item(&g, 0, cid, &plan).is_some());
}

#[cfg(any())]
fn kongo_keeps_the_mbanza_claim_without_a_food_surplus() {
    let (mut g, cid) = fresh_site(-10.0);
    let sites = g.district_sites(cid, crate::name!("neighborhood"));
    for site in sites {
        g.map.tiles.get_mut(&site).unwrap().feature = Some(crate::name!("forest"));
    }
    g.players[0].civ = "Kongo".to_string();
    g.players[0].civics.insert(crate::name!("guilds"));
    // A forest site also requires the feature removal technology.
    g.players[0].techs.insert(crate::name!("mining"));
    let ai = armed();
    let plan = ai.assess(&g, 0);
    let mbanza = BasicAi::civ_district(&g, 0, "neighborhood");
    assert_eq!(mbanza, crate::name!("mbanza"));
    assert!(g.rules.districts[mbanza].yields.food > 0.0);
    assert!(g.district_sites(cid, mbanza).into_iter().any(|pos| {
        g.can_produce(
            0,
            cid,
            &Item::District {
                district: mbanza,
                pos,
            },
        )
    }));
    assert!(g.city_yields(cid).food <= 2.0 * g.cities[&cid].pop as f64);
    let claim = ai
        .capped_neighborhood_item(&g, 0, cid, &plan)
        .expect("a legal Mbanza retains priority even without a food surplus");
    assert!(matches!(claim.item, Item::District { district, .. } if district == mbanza));
}

#[cfg(any())]
fn a_citizen_due_during_construction_or_at_the_deadline_cannot_repay_a_claim() {
    let ai = armed();
    let (mut g, cid) = fresh_site(6.0);
    let plan = ai.assess(&g, 0);
    let eligible = |g: &Game| ai.capped_neighborhood_item(g, 0, cid, &plan).is_some();
    assert!(eligible(&g));
    let old_food = g.cities[&cid].food;
    g.cities.get_mut(&cid).unwrap().food = old_food + 35.5;
    assert!(
        !eligible(&g),
        "the existing food bank grows before the site finishes"
    );
    g.cities.get_mut(&cid).unwrap().food = old_food;
    g.max_turns = g.turn + 2;
    assert!(!eligible(&g), "there is no time left to work the citizen");
    g.max_turns = 0;
    assert!(eligible(&g), "an unlimited game still admits useful growth");
    g.players[0]
        .science_projects
        .insert("exoplanet_expedition".into());
    g.players[0].exoplanet_distance = g.science_victory_points_needed(0) - 1.0;
    assert!(!eligible(&g), "the seat's own expedition arrives first");
    g.victory_conditions.science = false;
    assert!(eligible(&g), "a disabled result cannot end the game");
}

#[cfg(any())]
fn continuing_after_a_flight_keeps_the_growth_window_but_drops_expired_deadlines() {
    let (mut g, cid) = fresh_site(6.0);
    let ai = armed();
    let plan = ai.assess(&g, 0);
    let eligible = |g: &Game| ai.capped_neighborhood_item(g, 0, cid, &plan).is_some();
    assert!(eligible(&g));
    g.players[0]
        .science_projects
        .insert("exoplanet_expedition".into());
    g.players[0].exoplanet_distance = g.science_victory_points_needed(0);
    assert!(!eligible(&g));
    // Set only the continuation state, keeping the same yield snapshot.
    g.decided = Some(crate::game::Decided {
        winner: 0,
        victory_type: "science".to_string(),
        mercy_lanes: Vec::new(),
        turn: g.turn,
        mode: crate::game::PlayOnMode::Indefinite,
    });
    assert!(eligible(&g), "a completed flight is no longer a deadline");
    g.max_turns = g.turn;
    assert!(eligible(&g), "the original turn cap is also gone");
    std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments)
        .get_mut(&cid)
        .unwrap()
        .food -= 6.0;
    assert!(!eligible(&g), "housing still has to help growth");
}

#[cfg(any())]
fn an_investment_or_foundation_survives_a_change_in_food() {
    let ai = armed();
    let (mut g, cid) = fresh_site(6.0);
    let plan = ai.assess(&g, 0);
    let item = ai.capped_neighborhood_item(&g, 0, cid, &plan).unwrap().item;
    std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments)
        .get_mut(&cid)
        .unwrap()
        .food -= 6.0;
    assert!(ai.capped_neighborhood_item(&g, 0, cid, &plan).is_none());
    g.cities
        .get_mut(&cid)
        .unwrap()
        .production_progress
        .insert(Game::item_progress_key(&item), 1.0);
    assert!(ai.capped_neighborhood_item(&g, 0, cid, &plan).is_some());
    g.cities.get_mut(&cid).unwrap().production_progress.clear();
    g.apply(
        0,
        &Action::Produce {
            city: cid,
            item: item.clone(),
        },
    )
    .unwrap();
    let Item::District { pos, .. } = item else {
        unreachable!()
    };
    assert!(g.map.tiles[&pos].district_foundation.is_some());
    assert!(g.pause_city_production(cid));
    assert_eq!(g.item_invested_production(cid, &item), 0.0);
    assert!(ai.capped_neighborhood_item(&g, 0, cid, &plan).is_some());
}

#[cfg(any())]
fn a_capped_city_claims_its_best_housing_neighborhood() {
    let (game, city) = capped_city().expect("fixture: a legal Neighborhood site");
    let mut busy = game.clone();
    busy.cities.get_mut(&city).unwrap().queue = vec![warrior()];

    let stock = AdvancedAi::new();
    let mut off = busy.clone();
    let plan = stock.assess(&off, 0);
    assert!(stock
        .capped_neighborhood_item(&off, 0, city, &plan)
        .is_none());
    stock.claim_capped_neighborhood(&mut off, 0, &plan);
    assert_eq!(head(&off, city), Some(warrior()), "off: no claim");

    let ai = armed();
    let mut on = busy.clone();
    let plan = ai.assess(&on, 0);
    let claim = ai
        .capped_neighborhood_item(&on, 0, city, &plan)
        .expect("fixture: claimable");
    // The site that houses most.
    let neighborhood = BasicAi::civ_district(&on, 0, "neighborhood");
    let best = on
        .district_sites(city, neighborhood)
        .into_iter()
        .filter(|pos| {
            on.can_produce(
                0,
                city,
                &Item::District {
                    district: neighborhood,
                    pos: *pos,
                },
            )
        })
        .map(|pos| on.district_housing(neighborhood.as_str(), pos))
        .fold(f64::MIN, f64::max);
    assert_eq!(claim.housing, best);
    ai.claim_capped_neighborhood(&mut on, 0, &plan);
    assert_eq!(
        head(&on, city),
        Some(claim.item.clone()),
        "the Neighborhood goes first"
    );
    let plan = ai.assess(&on, 0);
    assert!(ai.capped_neighborhood_holds(&on, 0, city, &plan, &claim.item));
}

#[cfg(any())]
fn an_unbuilt_aqueduct_room_to_grow_or_a_fresh_attack_keeps_the_queue() {
    let (game, city) = capped_city().expect("fixture: a legal Neighborhood site");
    let ai = armed();

    let mut roomy = game.clone();
    let housing = roomy.city_housing(&roomy.cities[&city]);
    roomy.cities.get_mut(&city).unwrap().pop = (housing - 2.0).floor() as i32;
    let plan = ai.assess(&roomy, 0);
    assert!(
        ai.capped_neighborhood_item(&roomy, 0, city, &plan)
            .is_none(),
        "two housing to spare grows at full rate"
    );

    let mut attacked = game.clone();
    let turn = attacked.turn;
    attacked.cities.get_mut(&city).unwrap().last_attacked = turn;
    let plan = ai.assess(&attacked, 0);
    assert!(ai
        .capped_neighborhood_item(&attacked, 0, city, &plan)
        .is_none());

    let mut small = game.clone();
    small.cities.get_mut(&city).unwrap().pop = CAPPED_NEIGHBORHOOD_MIN_POP - 1;
    let plan = ai.assess(&small, 0);
    assert!(ai
        .capped_neighborhood_item(&small, 0, city, &plan)
        .is_none());

    let mut early = game.clone();
    early.players[0]
        .civics
        .retain(|civic| *civic != "urbanization");
    let plan = ai.assess(&early, 0);
    assert!(
        ai.capped_neighborhood_item(&early, 0, city, &plan)
            .is_none(),
        "no Neighborhood before Urbanization"
    );
}

#[cfg(any())]
fn one_neighborhood_in_flight_per_five_cities() {
    let (mut game, city) = capped_city().expect("fixture: a legal Neighborhood site");
    let ai = armed();
    let plan = ai.assess(&game, 0);
    let claim = ai
        .capped_neighborhood_item(&game, 0, city, &plan)
        .expect("fixture: claimable");
    // One city, one Neighborhood already queued behind the Warrior.
    game.cities.get_mut(&city).unwrap().queue = vec![warrior(), claim.item.clone()];
    ai.claim_capped_neighborhood(&mut game, 0, &plan);
    assert_eq!(
        head(&game, city),
        Some(warrior()),
        "the one in flight is the cap"
    );
}

#[cfg(any())]
fn a_new_plain_neighborhood_does_not_claim_into_negative_amenities() {
    let ai = armed();
    let (mut g, cid) = fresh_site(6.0);
    let plan = ai.assess(&g, 0);
    assert!(
        ai.capped_neighborhood_item(&g, 0, cid, &plan).is_some(),
        "neutral amenities still allow a fresh Neighborhood"
    );
    *std::sync::Arc::make_mut(&mut g.observed_city_amenity_adjustments)
        .entry(cid)
        .or_insert(0) -= 1;
    assert!(g.city_amenity_surplus(&g.cities[&cid]) < 0);
    assert!(
        ai.capped_neighborhood_item(&g, 0, cid, &plan).is_none(),
        "a fresh plain Neighborhood must not worsen an unhappy city"
    );
}
