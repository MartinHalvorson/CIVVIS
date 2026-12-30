use super::*;
use crate::ai::advanced::{StrategicPlan, VictoryTarget};

/// One city of ours with a standing Government Plaza and `head` at the head of
/// its queue.
fn plaza_city(head: Item) -> (Game, u32) {
    let mut g = Game::new_full(1, 24, 16, 91_772, 120, 0, false);
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| g.units[unit].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let city = g.player_city_ids(0)[0];
    g.players[0].civics.insert(crate::name!("state_workforce"));
    // Its buildings wait for a government of their tier.
    g.players[0].government = Some("democracy".to_string());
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

#[test]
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

#[test]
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
    let domination = scientist(VictoryTarget::Domination);
    assert!(!domination.plaza_serves_science_on());
    domination.claim_queue_for_the_plaza_tier(&mut g, 0, &plan());
    assert_eq!(
        head(&g, city).as_deref(),
        Some("builder"),
        "Domination keeps its military queues alone"
    );
}

/// Live `civvis-20261113T164001Z`: Antium claimed its first Campus at t34 and
/// the Hall and the Agency went back over it every turn until t58.
#[test]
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
    let mut g = Game::new_full(1, 24, 16, 91_772, 120, 0, false);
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

#[test]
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
    let mut domination = AdvancedAi::targeting(VictoryTarget::Domination);
    domination.enable_plaza_serves_the_scientist_3();
    domination.claim_queue_for_the_plaza_district(&mut g, 0, &plan());
    assert_eq!(
        head_district(&g, city).as_deref(),
        Some("builder"),
        "Domination does not divert to a peaceful Plaza"
    );
}

#[test]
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

#[test]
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

#[test]
fn plaza_district_does_not_thrash_with_claimed_campus_buildings() {
    let library = Item::Building {
        building: crate::name!("library"),
    };
    let (mut g, city) = capital_without_a_plaza(library.clone(), true);
    g.players[0].techs.insert(crate::name!("writing"));
    g.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("granary"));
    let base_prod = g.city_yields(city).production;
    std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        city,
        crate::rules::Yields {
            production: 25.0 - base_prod,
            ..Default::default()
        },
    );

    let mut v3 = AdvancedAi::targeting(VictoryTarget::Science);
    v3.enable_plaza_serves_the_scientist_3();
    v3.enable_campus_building_claims_the_queue();
    assert!(
        v3.campus_building_claim_holds(&g, 0, city, &plan(), &library),
        "fixture: Library is held by campus_building_claim_holds"
    );

    v3.claim_queue_for_the_plaza_district(&mut g, 0, &plan());
    assert_eq!(
        head(&g, city).as_deref(),
        Some("library"),
        "claimed Library should not be displaced by the Government Plaza district claim"
    );
    assert_eq!(g.players[0].counters.get("plaza_district_claims"), None);
}

/// Live Deity `civvis-t11-20261222T211604Z`: the Plaza stood on the menu from
/// t24 to the win at t132 and a Diplomatic seat never built it.
#[test]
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
#[test]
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

/// Add `extra` peaceful cities to `g` for player 0 so the empire reaches the
/// 3-city floor required by non-Science/non-Diplomacy Plaza district claims.
fn add_cities(g: &mut Game, capital: u32, extra: usize) {
    let mut centers = vec![g.cities[&capital].pos];
    for _ in 0..extra {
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
                    && centers.iter().all(|c| g.wdist(*c, tile.pos) >= 4)
            })
            .map(|tile| tile.pos)
            .min()
            .expect("room for an extra city");
        g.found_city_for(0, pos, None);
        centers.push(pos);
    }
}

#[test]
fn culture_religion_and_score_lanes_build_plaza_with_guards_and_lane_tiers() {
    let builder = Item::Unit {
        unit: crate::name!("builder"),
    };

    // Culture: district waits for 3 cities, peace, and Theater/Campus in capital.
    let (mut g, cap) = capital_without_a_plaza(builder.clone(), true);
    let culture = scientist(VictoryTarget::Culture);
    culture.claim_queue_for_the_plaza_district(&mut g, 0, &plan());
    assert_eq!(
        head_district(&g, cap).as_deref(),
        Some("builder"),
        "1-city Culture waits for the 3-city floor"
    );
    add_cities(&mut g, cap, 2);
    assert_eq!(g.player_city_ids(0).len(), 3);
    // Peace-gate on district claim: at war with a major holds the district.
    let rival_id = g.players.len();
    let mut rival = g.players[0].clone();
    rival.id = rival_id;
    rival.civ = "Rome".to_string();
    rival.is_minor = false;
    rival.is_barbarian = false;
    rival.alive = true;
    g.players.push(rival);
    g.at_war.insert((0, rival_id));
    g.at_war.insert((rival_id, 0));
    culture.claim_queue_for_the_plaza_district(&mut g, 0, &plan());
    assert_eq!(
        head_district(&g, cap).as_deref(),
        Some("builder"),
        "wartime Culture skips starting a new Plaza district"
    );
    g.at_war.clear();
    culture.claim_queue_for_the_plaza_district(&mut g, 0, &plan());
    assert_eq!(
        head_district(&g, cap).as_deref(),
        Some("government_plaza"),
        "peaceful 3-city Culture starts the Government Plaza"
    );

    // Culture tiers: Ancestral Hall -> Grand Master's Chapel (even at war),
    // while keeping Theater Square buildings undisturbed.
    let (mut g, city) = plaza_city(Item::Building {
        building: crate::name!("amphitheater"),
    });
    culture.claim_queue_for_the_plaza_tier(&mut g, 0, &plan());
    assert_eq!(
        head(&g, city).as_deref(),
        Some("amphitheater"),
        "Culture protects its Theater Square building chain"
    );
    g.cities.get_mut(&city).unwrap().queue = vec![builder.clone()];
    let rival_id = g.players.len();
    let mut rival = g.players[0].clone();
    rival.id = rival_id;
    rival.civ = "Rome".to_string();
    rival.is_minor = false;
    rival.is_barbarian = false;
    rival.alive = true;
    g.players.push(rival);
    g.at_war.insert((0, rival_id));
    g.at_war.insert((rival_id, 0));
    culture.claim_queue_for_the_plaza_tier(&mut g, 0, &plan());
    assert_eq!(
        head(&g, city).as_deref(),
        Some("ancestral_hall"),
        "existing Plaza still builds Ancestral Hall during war"
    );
    g.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("ancestral_hall"));
    g.cities.get_mut(&city).unwrap().queue = vec![builder.clone()];
    culture.claim_queue_for_the_plaza_tier(&mut g, 0, &plan());
    assert_eq!(
        head(&g, city).as_deref(),
        Some("grand_masters_chapel"),
        "Culture takes Grand Master's Chapel as tier 2"
    );

    // Sweden hands off to Kristina's own Queen's Bibliotheque claim.
    let (mut g, city) = plaza_city(builder.clone());
    g.players[0].civ = "Sweden".to_string();
    let mut sweden = scientist(VictoryTarget::Culture);
    sweden.enable_kristina_builds_the_bibliotheque();
    sweden.claim_queue_for_the_plaza_tier(&mut g, 0, &plan());
    assert_eq!(
        head(&g, city).as_deref(),
        Some("builder"),
        "Sweden defers to kristina_builds_here"
    );

    // Religion: Ancestral Hall -> Grand Master's Chapel, protects Holy Site
    // buildings, and stands aside during an open Prophet race before founding.
    let (mut g, city) = plaza_city(Item::Building {
        building: crate::name!("shrine"),
    });
    g.players[0].religion = Some("Buddhism".to_string());
    let religion = scientist(VictoryTarget::Religion);
    religion.claim_queue_for_the_plaza_tier(&mut g, 0, &plan());
    assert_eq!(
        head(&g, city).as_deref(),
        Some("shrine"),
        "Religion protects its Holy Site building chain"
    );
    g.cities.get_mut(&city).unwrap().queue = vec![builder.clone()];
    g.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("ancestral_hall"));
    religion.claim_queue_for_the_plaza_tier(&mut g, 0, &plan());
    assert_eq!(
        head(&g, city).as_deref(),
        Some("grand_masters_chapel"),
        "Religion takes Grand Master's Chapel as tier 2"
    );

    // Score and Adaptive (None) lanes take Ancestral Hall -> Intelligence Agency.
    for ai in [scientist(VictoryTarget::Score), {
        let mut adaptive = AdvancedAi::new();
        adaptive.enable_plaza_serves_the_scientist_3();
        adaptive
    }] {
        let (mut g, city) = plaza_city(builder.clone());
        g.cities
            .get_mut(&city)
            .unwrap()
            .buildings
            .push(crate::name!("ancestral_hall"));
        ai.claim_queue_for_the_plaza_tier(&mut g, 0, &plan());
        assert_eq!(
            head(&g, city).as_deref(),
            Some("intelligence_agency"),
            "Score/Adaptive lanes take Intelligence Agency as tier 2"
        );
    }
}

#[test]
fn plaza_tier_spares_held_idle_route_trader_and_keeps_frozen_parity() {
    let trader = Item::Unit {
        unit: crate::name!("trader"),
    };
    let (mut g, city) = plaza_city(trader.clone());
    // Found a second city so an internal trade route is available and the
    // idle-route Trader claim holds the head.
    let home = g.cities[&city].pos;
    let sites: Vec<Pos> = g.map.tiles.keys().copied().collect();
    let mut founded = false;
    for site in sites {
        if g.wdist(site, home) < 4 {
            continue;
        }
        let settler = g.spawn_unit("settler", 0, site);
        if g.apply(0, &Action::FoundCity { unit: settler }).is_ok() {
            founded = true;
            break;
        }
        g.remove_unit(settler);
    }
    assert!(founded, "fixture: second city founds");
    g.players[0].civics.insert(crate::name!("foreign_trade"));
    std::sync::Arc::make_mut(&mut g.observed_trade_capacity).insert(0, 1);
    std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        city,
        crate::rules::Yields {
            production: 20.0,
            ..Default::default()
        },
    );

    let mut ai = scientist(VictoryTarget::Science);
    ai.enable_trader_fills_the_idle_route();
    assert!(
        ai.idle_route_trader_holds(&g, 0, city, &plan(), &trader),
        "fixture: Trader is held by trader-fills-the-idle-route"
    );

    let mut live_g = g.clone();
    ai.claim_queue_for_the_plaza_tier(&mut live_g, 0, &plan());
    assert_eq!(
        head(&live_g, city).as_deref(),
        Some("trader"),
        "held idle-route Trader should not be displaced by Plaza tier building"
    );

    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    frozen.claim_queue_for_the_plaza_tier(&mut g, 0, &plan());
    assert_eq!(
        head(&g, city).as_deref(),
        Some("ancestral_hall"),
        "frozen rival chair preserves pre-fix behavior"
    );
}

#[test]
fn plaza_tier_spares_held_stuck_trade_slot_market_and_keeps_frozen_parity() {
    let market = Item::Building {
        building: crate::name!("market"),
    };
    let (mut g, city) = plaza_city(market.clone());
    // Found two more cities so 3 cities require >= 2 trade slots.
    let mut founded_positions = vec![g.cities[&city].pos];
    let sites: Vec<Pos> = g.map.tiles.keys().copied().collect();
    for site in sites {
        if founded_positions.len() >= 3 {
            break;
        }
        if founded_positions.iter().any(|p| g.wdist(site, *p) < 4) {
            continue;
        }
        let settler = g.spawn_unit("settler", 0, site);
        if g.apply(0, &Action::FoundCity { unit: settler }).is_ok() {
            founded_positions.push(site);
        } else {
            g.remove_unit(settler);
        }
    }
    assert_eq!(founded_positions.len(), 3, "fixture: 3 cities");
    g.players[0].techs.insert(crate::name!("currency"));
    std::sync::Arc::make_mut(&mut g.observed_trade_capacity).insert(0, 1);
    crate::game::install_test_district(&mut g, city, "commercial_hub");
    std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        city,
        crate::rules::Yields {
            production: 20.0,
            ..Default::default()
        },
    );
    assert!(g.can_produce(0, city, &market));

    let mut ai = scientist(VictoryTarget::Science);
    ai.enable_stuck_trade_slot_reclaims_the_market();
    assert!(
        ai.stuck_trade_slot_market_holds(&g, 0, city, &plan(), &market),
        "fixture: Market is held by stuck-trade-slot-reclaims-the-market"
    );

    let mut live_g = g.clone();
    ai.claim_queue_for_the_plaza_tier(&mut live_g, 0, &plan());
    assert_eq!(
        head(&live_g, city).as_deref(),
        Some("market"),
        "held trade-slot Market should not be displaced by Plaza tier building"
    );

    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    frozen.claim_queue_for_the_plaza_tier(&mut g, 0, &plan());
    assert_eq!(
        head(&g, city).as_deref(),
        Some("ancestral_hall"),
        "frozen rival chair preserves pre-fix behavior"
    );
}

#[test]
fn plaza_tier_spares_paused_district_finish_and_keeps_frozen_parity() {
    let builder = Item::Unit {
        unit: crate::name!("builder"),
    };
    let (mut g, city) = plaza_city(builder);
    g.cities.get_mut(&city).unwrap().pop = 4;
    g.players[0].techs.insert(crate::name!("currency"));
    let site = g
        .district_sites(city, crate::name!("commercial_hub"))
        .into_iter()
        .next()
        .expect("fixture: a Commercial Hub site");
    let hub = Item::District {
        district: crate::name!("commercial_hub"),
        pos: site,
    };
    g.apply(
        0,
        &Action::Produce {
            city,
            item: hub.clone(),
        },
    )
    .expect("fixture: Commercial Hub foundation starts");
    let hall = Item::Building {
        building: crate::name!("ancestral_hall"),
    };
    let host_menu = std::sync::Arc::make_mut(&mut g.host_buildable)
        .entry(city)
        .or_default();
    host_menu.insert(
        Game::production_block_key(&hub),
        crate::game::HostMenuEntry {
            cost: Some(87.0),
            turns: Some(2.0),
        },
    );
    host_menu.insert(
        Game::production_block_key(&hall),
        crate::game::HostMenuEntry {
            cost: Some(150.0),
            turns: Some(6.0),
        },
    );
    assert!(g.can_produce(0, city, &hall));

    let mut ai = scientist(VictoryTarget::Science);
    ai.enable_paused_district_finishes();
    assert!(
        ai.paused_district_finish_item(&g, 0, city)
            .is_some_and(|(finish, _, _)| finish == hub),
        "fixture: Commercial Hub is held by paused-district-finishes"
    );

    let mut live_g = g.clone();
    ai.claim_queue_for_the_plaza_tier(&mut live_g, 0, &plan());
    assert_eq!(
        live_g.cities[&city].queue.first(),
        Some(&hub),
        "near-finished district foundation should not ping-pong with Plaza tier building"
    );

    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    frozen.claim_queue_for_the_plaza_tier(&mut g, 0, &plan());
    assert_eq!(
        head(&g, city).as_deref(),
        Some("ancestral_hall"),
        "frozen rival chair preserves pre-fix behavior"
    );
}

/// `every-plaza-seats-the-ministry`: the second tier is the Foreign Ministry
/// on every lane, and only while the Diplomatic victory is open.
#[test]
fn every_lane_seats_the_foreign_ministry_while_the_congress_can_be_won() {
    let builder = Item::Unit {
        unit: crate::name!("builder"),
    };
    let lanes = [
        VictoryTarget::Science,
        VictoryTarget::Culture,
        VictoryTarget::Religion,
        VictoryTarget::Diplomacy,
        VictoryTarget::Domination,
        VictoryTarget::Score,
    ];
    let second_tier = |target, on: bool, open: bool| {
        let (mut g, city) = plaza_city(builder.clone());
        g.victory_conditions.diplomatic = open;
        // The Religious lane stands aside while it still races for a Prophet.
        g.players[0].religion = Some("Test".to_string());
        add_cities(&mut g, city, 2);
        g.cities
            .get_mut(&city)
            .unwrap()
            .buildings
            .push(crate::name!("ancestral_hall"));
        let mut ai = scientist(target);
        if on {
            ai.enable_every_plaza_seats_the_ministry();
        }
        ai.claim_queue_for_the_plaza_tier(&mut g, 0, &plan());
        head(&g, city)
    };
    for target in lanes {
        assert_eq!(
            second_tier(target, true, true).as_deref(),
            Some("foreign_ministry"),
            "{target:?}"
        );
        for (on, open) in [(false, true), (true, false)] {
            // Without its victory a Diplomatic seat aims elsewhere.
            if target == VictoryTarget::Diplomacy && !open {
                continue;
            }
            let own = match target {
                VictoryTarget::Science | VictoryTarget::Score => "intelligence_agency",
                VictoryTarget::Culture | VictoryTarget::Religion => "grand_masters_chapel",
                VictoryTarget::Diplomacy => "foreign_ministry",
                VictoryTarget::Domination => "builder",
            };
            assert_eq!(
                second_tier(target, on, open).as_deref(),
                Some(own),
                "{target:?}: gene {on}, Diplomatic victory open {open}"
            );
        }
    }

    // A second tier that already stands is kept.
    let (mut g, city) = plaza_city(builder.clone());
    let standing = g.cities.get_mut(&city).unwrap();
    standing.buildings.push(crate::name!("ancestral_hall"));
    standing.buildings.push(crate::name!("intelligence_agency"));
    let mut ai = scientist(VictoryTarget::Science);
    ai.enable_every_plaza_seats_the_ministry();
    ai.claim_queue_for_the_plaza_tier(&mut g, 0, &plan());
    assert_eq!(head(&g, city).as_deref(), Some("builder"));
}

/// The same gene: a Domination seat claims a Plaza by the new lanes' rule,
/// from three cities and at peace.
#[test]
fn a_domination_seat_claims_a_plaza_for_its_ministry() {
    let builder = Item::Unit {
        unit: crate::name!("builder"),
    };
    let mut ai = scientist(VictoryTarget::Domination);
    ai.enable_every_plaza_seats_the_ministry();
    let (mut g, cap) = capital_without_a_plaza(builder, true);
    ai.claim_queue_for_the_plaza_district(&mut g, 0, &plan());
    assert_eq!(
        head_district(&g, cap).as_deref(),
        Some("builder"),
        "one city waits for the three-city floor"
    );
    add_cities(&mut g, cap, 2);
    ai.claim_queue_for_the_plaza_district(&mut g, 0, &plan());
    assert_eq!(head_district(&g, cap).as_deref(), Some("government_plaza"));
}

#[test]
fn plaza_tier_spares_bound_granary_and_near_done_head_with_frozen_parity() {
    // 1. Live Game 4 p2 Groningen (61x): bound-granary head vs Plaza tier building.
    let granary = Item::Building {
        building: crate::name!("granary"),
    };
    let (mut g, city) = plaza_city(granary.clone());
    g.players[0].techs.insert(crate::name!("pottery"));
    let housing = g.city_housing(&g.cities[&city]);
    g.cities.get_mut(&city).unwrap().pop = housing.floor().max(2.0) as i32;
    std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        city,
        crate::rules::Yields {
            production: 20.0,
            ..Default::default()
        },
    );
    assert!(g.can_produce(0, city, &granary));

    let mut ai = scientist(VictoryTarget::Science);
    ai.enable_granary_claims_the_bound_queue();
    assert!(
        ai.bound_granary_holds(&g, 0, city, &plan(), &granary),
        "fixture: Granary is held by granary-claims-the-bound-queue"
    );

    let mut live_g = g.clone();
    ai.claim_queue_for_the_plaza_tier(&mut live_g, 0, &plan());
    assert_eq!(
        head(&live_g, city).as_deref(),
        Some("granary"),
        "held bound Granary should not ping-pong with Plaza tier building"
    );

    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    frozen.claim_queue_for_the_plaza_tier(&mut g, 0, &plan());
    assert_eq!(
        head(&g, city).as_deref(),
        Some("ancestral_hall"),
        "frozen rival chair preserves pre-fix behavior"
    );

    // 2. Live Game 4 p2 Groningen t97: near-done invested Monument vs Plaza tier building.
    let monument = Item::Building {
        building: crate::name!("monument"),
    };
    let (mut g2, city2) = plaza_city(monument.clone());
    let cost = g2.item_cost_for_city(0, city2, &monument);
    g2.cities.get_mut(&city2).unwrap().production = (cost - 1.0).max(1.0);
    let mut ai2 = scientist(VictoryTarget::Science);
    ai2.enable_near_done_work_finishes();
    let mut live_g2 = g2.clone();
    ai2.claim_queue_for_the_plaza_tier(&mut live_g2, 0, &plan());
    assert_eq!(
        head(&live_g2, city2).as_deref(),
        Some("monument"),
        "near-done invested head should not ping-pong with Plaza tier building"
    );

    let mut frozen2 = ai2;
    frozen2.set_rival_rules_frozen();
    frozen2.claim_queue_for_the_plaza_tier(&mut g2, 0, &plan());
    assert_eq!(
        head(&g2, city2).as_deref(),
        Some("ancestral_hall"),
        "frozen rival chair preserves pre-fix behavior for near-done head"
    );
}

#[test]
fn plaza_claim_stands_down_in_recovery_and_holds_against_advanced_production() {
    // 1. Live Game 5 p3 Cenabum t143/t146: Recovery posture must not claim a
    // Plaza tier building only for `advanced_production` to immediately overwrite it.
    let monument = Item::Building {
        building: crate::name!("monument"),
    };
    let (mut g, city) = plaza_city(monument);
    let mut recovery_plan = plan();
    recovery_plan.strategy = GrandStrategy::Recovery;
    let ai = scientist(VictoryTarget::Science);

    let mut live_rec = g.clone();
    ai.claim_queue_for_the_plaza_tier(&mut live_rec, 0, &recovery_plan);
    assert_eq!(
        head(&live_rec, city).as_deref(),
        Some("monument"),
        "live seat stands down Plaza tier claim during Recovery"
    );

    let mut frozen_rec = ai.clone();
    frozen_rec.set_rival_rules_frozen();
    frozen_rec.claim_queue_for_the_plaza_tier(&mut g, 0, &recovery_plan);
    assert_eq!(
        head(&g, city).as_deref(),
        Some("ancestral_hall"),
        "frozen rival chair preserves pre-fix Recovery Plaza claim"
    );

    // 2. Outside Recovery, a claimed Plaza tier building is held by
    // `plaza_claim_holds` against routine `advanced_production` rescoring,
    // while frozen/legacy chairs keep pre-fix behavior.
    let hall = Item::Building {
        building: crate::name!("ancestral_hall"),
    };
    let (mut hold_g, hold_city) = plaza_city(hall.clone());
    let calm_plan = plan();
    let mut hold_ai = scientist(VictoryTarget::Science);
    assert!(hold_ai.plaza_claim_holds(&hold_g, 0, hold_city, &calm_plan, &hall));
    assert!(!hold_ai.plaza_claim_holds(&hold_g, 0, hold_city, &recovery_plan, &hall));
    assert!(!AdvancedAi::legacy().plaza_claim_holds(&hold_g, 0, hold_city, &calm_plan, &hall));
    let mut frozen_hold = hold_ai.clone();
    frozen_hold.set_rival_rules_frozen();
    assert!(!frozen_hold.plaza_claim_holds(&hold_g, 0, hold_city, &calm_plan, &hall));

    hold_ai.advanced_production(&mut hold_g, 0, &calm_plan);
    assert_eq!(
        head(&hold_g, hold_city).as_deref(),
        Some("ancestral_hall"),
        "claimed Ancestral Hall survives same-frame advanced_production rescoring"
    );
}

#[test]
fn large_no_barbarians_science_waits_for_three_cities_before_plaza_and_domination_claims_agency() {
    let make_board = |barb: bool, cities: usize| {
        let mut options = crate::game::GameOptions::new(6, 76, 48, 132_921, 250, 0);
        options.barbarians = barb;
        options.victory_conditions.diplomatic = false;
        let mut g = Game::new_with(options);
        for uid in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(uid);
        }
        for i in 0..cities {
            let cid = g.found_city_for(0, (10 + (i as i32) * 8, 10), None);
            if i == 0 {
                crate::game::install_test_district(&mut g, cid, "campus");
            }
        }
        g.players[0].civics.insert(crate::name!("state_workforce"));
        g.board_written();
        g
    };

    let mut sci = AdvancedAi::targeting(VictoryTarget::Science);
    sci.enable_plaza_serves_the_scientist_3();
    let mut frozen_sci = sci.clone();
    frozen_sci.set_rival_rules_frozen();

    // 1. At 2 cities on a large No-Barbarians board, Science defers the new
    //    Plaza district (matching adaptive `civvis`), while Barbarian-on and
    //    frozen boards keep claiming it at 2 cities.
    let g2 = make_board(false, 2);
    assert!(sci.plaza_lane_plan(&g2, 0, true).is_none());
    assert!(sci.plaza_lane_plan(&g2, 0, false).is_some());
    let g2_barbs = make_board(true, 2);
    assert!(sci.plaza_lane_plan(&g2_barbs, 0, true).is_some());
    assert!(frozen_sci.plaza_lane_plan(&g2, 0, true).is_some());

    // 2. At 3 cities at peace, Science resumes the Plaza claim AND Domination
    //    claims Ancestral Hall -> Intelligence Agency when Diplo is off.
    let g3 = make_board(false, 3);
    assert!(sci.plaza_lane_plan(&g3, 0, true).is_some());
    let mut dom = AdvancedAi::targeting(VictoryTarget::Domination);
    dom.enable_plaza_serves_the_scientist_3();
    let dom_plan = dom
        .plaza_lane_plan(&g3, 0, true)
        .expect("large No-Barbarians Domination with Diplo off claims Plaza + Intelligence Agency");
    assert_eq!(dom_plan.tiers, SCIENCE_PLAZA_TIERS);
    let g3_barbs = make_board(true, 3);
    assert!(dom.plaza_lane_plan(&g3_barbs, 0, true).is_none());
    let mut frozen_dom = dom.clone();
    frozen_dom.set_rival_rules_frozen();
    assert!(frozen_dom.plaza_lane_plan(&g3, 0, true).is_none());
}
