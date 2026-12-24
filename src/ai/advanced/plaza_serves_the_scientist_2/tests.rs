use super::*;
use crate::ai::advanced::{StrategicPlan, VictoryTarget};

/// One city of ours with a standing Government Plaza and `head` at the head of
/// its queue.
fn plaza_city(head: Item) -> (Game, u32) {
    let mut g = Game::new_full(1, 24, 16, 91_770, 120, 0, false);
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| g.units[unit].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let city = g.player_city_ids(0)[0];
    g.players[0].civics.insert(crate::name!("state_workforce"));
    // Its buildings wait for a government of their tier.
    g.players[0]
        .past_governments
        .insert("democracy".to_string());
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
    g.map.tiles.get_mut(&site).unwrap().district = Some(crate::name!("government_plaza"));
    g.cities
        .get_mut(&city)
        .unwrap()
        .districts
        .insert(crate::name!("government_plaza"), site);
    g.cities.get_mut(&city).unwrap().queue = vec![head];
    (g, city)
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

fn head(g: &Game, city: u32) -> Option<String> {
    match g.cities[&city].queue.first() {
        Some(Item::Building { building }) => Some(building.to_string()),
        Some(Item::Unit { unit }) => Some(unit.to_string()),
        _ => None,
    }
}

fn scientist(target: VictoryTarget) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(target);
    ai.enable_plaza_serves_the_scientist_3();
    ai
}

#[cfg(any())]
fn the_science_plaza_takes_its_tier_building_ahead_of_routine_work() {
    let builder = Item::Unit {
        unit: crate::name!("builder"),
    };
    let (mut g, city) = plaza_city(builder.clone());

    // Off: nothing changes.
    AdvancedAi::targeting(VictoryTarget::Science).claim_queue_for_the_plaza_tier(
        &mut g,
        0,
        &plan(),
    );
    assert_eq!(head(&g, city).as_deref(), Some("builder"));

    // On, on a Science aim: the Ancestral Hall goes ahead of the Builder.
    let ai = scientist(VictoryTarget::Science);
    assert!(ai.plaza_serves_science_on());
    ai.claim_queue_for_the_plaza_tier(&mut g, 0, &plan());
    assert_eq!(head(&g, city).as_deref(), Some("ancestral_hall"));
    assert_eq!(g.players[0].counters.get("plaza_tier_claims"), Some(&1));

    // Already queued: no second claim.
    ai.claim_queue_for_the_plaza_tier(&mut g, 0, &plan());
    assert_eq!(g.players[0].counters.get("plaza_tier_claims"), Some(&1));
}

#[cfg(any())]
fn the_science_plaza_leaves_settlers_threats_and_other_aims_alone() {
    let settler = Item::Unit {
        unit: crate::name!("settler"),
    };
    let (mut g, city) = plaza_city(settler);
    scientist(VictoryTarget::Science).claim_queue_for_the_plaza_tier(&mut g, 0, &plan());
    assert_eq!(
        head(&g, city).as_deref(),
        Some("settler"),
        "a Settler is never displaced"
    );

    let builder = Item::Unit {
        unit: crate::name!("builder"),
    };
    let (mut g, city) = plaza_city(builder.clone());
    let mut threatened = plan();
    threatened.threatened_city = Some(city);
    scientist(VictoryTarget::Science).claim_queue_for_the_plaza_tier(&mut g, 0, &threatened);
    assert_eq!(
        head(&g, city).as_deref(),
        Some("builder"),
        "the threatened city keeps its queue"
    );

    let (mut g, city) = plaza_city(builder);
    let culture = scientist(VictoryTarget::Culture);
    assert!(!culture.plaza_serves_science_on());
    culture.claim_queue_for_the_plaza_tier(&mut g, 0, &plan());
    assert_eq!(
        head(&g, city).as_deref(),
        Some("builder"),
        "off a Science aim"
    );
}

/// Live `civvis-20261113T164001Z`: Antium claimed its first Campus at t34 and
/// the Hall and the Agency went back over it every turn until t58.
#[cfg(any())]
fn the_tier_building_waits_for_its_citys_first_campus() {
    let builder = Item::Unit {
        unit: crate::name!("builder"),
    };
    let (mut g, city) = plaza_city(builder);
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
    let campus = Item::District {
        district: crate::name!("campus"),
        pos: site,
    };
    g.cities.get_mut(&city).unwrap().queue = vec![campus];
    let ai = scientist(VictoryTarget::Science);
    ai.claim_queue_for_the_plaza_tier(&mut g, 0, &plan());
    assert_eq!(
        head_district(&g, city).as_deref(),
        Some("campus"),
        "the first Campus keeps the head"
    );
    assert_eq!(g.players[0].counters.get("plaza_tier_claims"), None);

    // Once a Campus stands, a district at the head is routine work again.
    g.map.tiles.get_mut(&site).unwrap().district = Some(crate::name!("campus"));
    g.cities
        .get_mut(&city)
        .unwrap()
        .districts
        .insert(crate::name!("campus"), site);
    ai.claim_queue_for_the_plaza_tier(&mut g, 0, &plan());
    assert_eq!(head(&g, city).as_deref(), Some("ancestral_hall"));
    assert_eq!(g.players[0].counters.get("plaza_tier_claims"), Some(&1));
}

/// One capital of ours with Political Philosophy's state workforce, no Plaza,
/// `head` at the head of its queue, and a Campus when `campus`; population 7,
/// so a Campus leaves it a free district slot.
fn capital_without_a_plaza(head: Item, campus: bool) -> (Game, u32) {
    let mut g = Game::new_full(1, 24, 16, 91_770, 120, 0, false);
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| g.units[unit].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let city = g.player_city_ids(0)[0];
    g.players[0].civics.insert(crate::name!("state_workforce"));
    if campus {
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
        g.map.tiles.get_mut(&site).unwrap().district = Some(crate::name!("campus"));
        g.cities
            .get_mut(&city)
            .unwrap()
            .districts
            .insert(crate::name!("campus"), site);
    }
    let capital = g.cities.get_mut(&city).unwrap();
    capital.pop = 7;
    capital.queue = vec![head];
    (g, city)
}

fn head_district(g: &Game, city: u32) -> Option<String> {
    match g.cities[&city].queue.first() {
        Some(Item::District { district, .. }) => Some(g.district_family(*district).to_string()),
        Some(Item::Unit { unit }) => Some(unit.to_string()),
        _ => None,
    }
}

#[cfg(any())]
fn version_three_starts_the_plaza_once_the_capital_campus_stands() {
    let builder = Item::Unit {
        unit: crate::name!("builder"),
    };
    let mut v3 = AdvancedAi::targeting(VictoryTarget::Science);
    v3.enable_plaza_serves_the_scientist_3();
    assert!(
        v3.plaza_serves_science_on(),
        "v3 carries the Science tier list"
    );

    let (mut g, city) = capital_without_a_plaza(builder.clone(), true);
    AdvancedAi::targeting(VictoryTarget::Science).claim_queue_for_the_plaza_district(
        &mut g,
        0,
        &plan(),
    );
    assert_eq!(
        head_district(&g, city).as_deref(),
        Some("builder"),
        "off: nothing"
    );
    v3.claim_queue_for_the_plaza_district(&mut g, 0, &plan());
    assert_eq!(
        head_district(&g, city).as_deref(),
        Some("government_plaza"),
        "the Plaza goes ahead of the Builder"
    );
    assert_eq!(g.players[0].counters.get("plaza_district_claims"), Some(&1));
    v3.claim_queue_for_the_plaza_district(&mut g, 0, &plan());
    assert_eq!(
        g.players[0].counters.get("plaza_district_claims"),
        Some(&1),
        "a Plaza at a queue's head is not claimed twice"
    );

    let (mut g, city) = capital_without_a_plaza(builder.clone(), false);
    v3.claim_queue_for_the_plaza_district(&mut g, 0, &plan());
    assert_eq!(
        head_district(&g, city).as_deref(),
        Some("builder"),
        "the capital's Campus comes first"
    );

    let (mut g, city) = capital_without_a_plaza(builder, true);
    let mut culture = AdvancedAi::targeting(VictoryTarget::Culture);
    culture.enable_plaza_serves_the_scientist_3();
    culture.claim_queue_for_the_plaza_district(&mut g, 0, &plan());
    assert_eq!(
        head_district(&g, city).as_deref(),
        Some("builder"),
        "off a Science aim"
    );
}

#[cfg(any())]
fn version_three_leaves_a_citys_first_campus_at_its_head() {
    let builder = Item::Unit {
        unit: crate::name!("builder"),
    };
    // The capital has no Campus, so the Plaza looks for another city.
    let (mut g, capital) = capital_without_a_plaza(builder.clone(), false);
    let pos = g
        .map
        .tiles
        .values()
        .filter(|tile| {
            g.rules.is_passable(tile)
                && !g.rules.is_water(tile)
                && tile.owner_city.is_none()
                && tile.district.is_none()
                && tile.wonder.is_none()
                && (4..=6).contains(&g.wdist(g.cities[&capital].pos, tile.pos))
        })
        .map(|tile| tile.pos)
        .min()
        .expect("room for a second city");
    let second = g.found_city_for(0, pos, None);
    g.cities.get_mut(&second).unwrap().pop = 4;
    // Open ground around it: a fresh game knows no technology, so a forest,
    // jungle or marsh would take every district site.
    for position in g.cities[&second].owned_tiles.clone() {
        let tile = g.map.tiles.get_mut(&position).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
    }
    let site = g.cities[&second]
        .owned_tiles
        .iter()
        .copied()
        .find(|position| {
            let tile = &g.map.tiles[position];
            *position != g.cities[&second].pos
                && tile.district.is_none()
                && !g.rules.is_water(tile)
                && g.rules.is_passable(tile)
        })
        .unwrap();
    let campus = Item::District {
        district: crate::name!("campus"),
        pos: site,
    };
    let mut v3 = AdvancedAi::targeting(VictoryTarget::Science);
    v3.enable_plaza_serves_the_scientist_3();

    // A Builder at the second city's head: the Plaza goes there.
    let mut control = g.clone();
    control.cities.get_mut(&second).unwrap().queue = vec![builder];
    assert!(
        BasicAi::plaza_site_item(&control, 0, second).is_some(),
        "fixture: the second city has a Plaza site"
    );
    v3.claim_queue_for_the_plaza_district(&mut control, 0, &plan());
    assert_eq!(
        head_district(&control, second).as_deref(),
        Some("government_plaza")
    );

    // Its first Campus at the head: the Campus keeps it.
    g.cities.get_mut(&second).unwrap().queue = vec![campus];
    v3.claim_queue_for_the_plaza_district(&mut g, 0, &plan());
    assert_eq!(head_district(&g, second).as_deref(), Some("campus"));
    assert_eq!(head_district(&g, capital).as_deref(), Some("builder"));
    assert_eq!(g.players[0].counters.get("plaza_district_claims"), None);
}

#[cfg(any())]
fn plaza_tier_buildings_do_not_thrash_with_claimed_campus_buildings_or_aqueducts() {
    let university = Item::Building {
        building: crate::name!("university"),
    };
    let (mut g, city) = plaza_city(university.clone());
    // Add a standing Campus with Library and Education so University is claimed.
    let campus_site = g.cities[&city]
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
    g.map.tiles.get_mut(&campus_site).unwrap().district = Some(crate::name!("campus"));
    g.cities
        .get_mut(&city)
        .unwrap()
        .districts
        .insert(crate::name!("campus"), campus_site);
    g.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("granary"));
    g.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("library"));
    g.players[0].techs.insert(crate::name!("education"));
    g.cities.get_mut(&city).unwrap().pop = 4;
    let base_prod = g.city_yields(city).production;
    std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        city,
        crate::rules::Yields {
            production: 25.0 - base_prod,
            ..Default::default()
        },
    );

    let mut ai = scientist(VictoryTarget::Science);
    ai.enable_campus_building_claims_the_queue();
    assert!(
        ai.campus_building_claim_holds(&g, 0, city, &plan(), &university),
        "fixture: University is held by campus_building_claim_holds"
    );

    // A claimed University keeps its queue against the Plaza tier claim.
    ai.claim_queue_for_the_plaza_tier(&mut g, 0, &plan());
    assert_eq!(
        head(&g, city).as_deref(),
        Some("university"),
        "claimed University should not be displaced by Plaza tier building"
    );

    // Conversely, an active Plaza tier building is not deferred by capped_aqueduct_may_defer.
    let hall = Item::Building {
        building: crate::name!("ancestral_hall"),
    };
    g.cities.get_mut(&city).unwrap().queue = vec![hall.clone()];
    assert!(
        !AdvancedAi::capped_aqueduct_may_defer(&g, 0, city, &hall, false),
        "Government Plaza tier building should not be deferred by routine housing/campus claims"
    );
}

/// Live Deity `civvis-t11-20261222T211604Z`: the Plaza stood on the menu from
/// t24 to the win at t132 and a Diplomatic seat never built it.
#[cfg(any())]
fn a_diplomatic_seat_builds_the_plaza_the_hall_and_the_foreign_ministry() {
    let builder = Item::Unit {
        unit: crate::name!("builder"),
    };
    let ai = scientist(VictoryTarget::Diplomacy);
    assert!(ai.plaza_serves_the_diplomat_on());
    assert!(!ai.plaza_serves_science_on(), "its tiers are its own");

    // The district, once the capital's Campus stands. Off: nothing.
    let (mut g, city) = capital_without_a_plaza(builder.clone(), true);
    AdvancedAi::targeting(VictoryTarget::Diplomacy).claim_queue_for_the_plaza_district(
        &mut g,
        0,
        &plan(),
    );
    assert_eq!(head_district(&g, city).as_deref(), Some("builder"));
    ai.claim_queue_for_the_plaza_district(&mut g, 0, &plan());
    assert_eq!(head_district(&g, city).as_deref(), Some("government_plaza"));

    // The tiers: the Hall, then the Ministry, never the Agency.
    let (mut g, city) = plaza_city(builder.clone());
    ai.claim_queue_for_the_plaza_tier(&mut g, 0, &plan());
    assert_eq!(head(&g, city).as_deref(), Some("ancestral_hall"));
    let standing = g.cities.get_mut(&city).unwrap();
    standing.buildings.push(crate::name!("ancestral_hall"));
    standing.queue = vec![builder.clone()];
    let science = scientist(VictoryTarget::Science);
    let mut control = g.clone();
    science.claim_queue_for_the_plaza_tier(&mut control, 0, &plan());
    assert_eq!(
        head(&control, city).as_deref(),
        Some("intelligence_agency"),
        "a Science seat keeps its own second tier"
    );
    ai.claim_queue_for_the_plaza_tier(&mut g, 0, &plan());
    assert_eq!(head(&g, city).as_deref(), Some("foreign_ministry"));

    // A wonder at the head (the Statue of Liberty) is never displaced.
    let wonder = Item::Wonder {
        wonder: crate::name!("statue_of_liberty"),
        pos: g.cities[&city].pos,
    };
    g.cities.get_mut(&city).unwrap().queue = vec![wonder.clone()];
    ai.claim_queue_for_the_plaza_tier(&mut g, 0, &plan());
    assert_eq!(g.cities[&city].queue.first(), Some(&wonder));
}

/// Sweden's own Plaza claim ends in the Queen's Bibliotheque, which excludes
/// the Ministry: on a Diplomatic aim it leaves the slot to the claim above.
#[cfg(any())]
fn kristinas_claim_leaves_a_diplomatic_plaza_alone() {
    let builder = Item::Unit {
        unit: crate::name!("builder"),
    };
    let (mut g, city) = plaza_city(builder);
    g.players[0].civ = "Sweden".to_string();
    let kristina = |target| {
        let mut ai = scientist(target);
        ai.enable_kristina_builds_the_bibliotheque();
        ai
    };
    let mut control = g.clone();
    kristina(VictoryTarget::Culture).claim_queue_for_kristinas_plaza(&mut control, 0, &plan());
    assert_eq!(
        head(&control, city).as_deref(),
        Some("ancestral_hall"),
        "fixture: her claim runs on a Culture aim"
    );
    kristina(VictoryTarget::Diplomacy).claim_queue_for_kristinas_plaza(&mut g, 0, &plan());
    assert_eq!(head(&g, city).as_deref(), Some("builder"));
}
