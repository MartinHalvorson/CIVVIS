//! Tests of `advanced/district_planning.rs`: each calls methods of that module and no
//! other domain module's.
//!
//! Moved verbatim out of `advanced/tests.rs` (2026-11-04); a `super::` path
//! there is `super::super::` here. Shared fixtures stay in `tests.rs` and
//! arrive through `use super::*`.

use super::*;

#[test]
fn coast_pairs_count_coast_and_lake_neighbours_in_twos() {
    let (mut game, _city, center) = planning_capital();
    let around = game.nbrs(center);
    for p in around.iter() {
        game.map.tiles.get_mut(p).unwrap().terrain = crate::name!("grassland");
    }
    assert_eq!(AdvancedAi::coast_pairs(&game, center), 0);
    game.map.tiles.get_mut(&around[0]).unwrap().terrain = crate::name!("coast");
    assert_eq!(
        AdvancedAi::coast_pairs(&game, center),
        0,
        "one tile is half a pair"
    );
    game.map.tiles.get_mut(&around[1]).unwrap().terrain = crate::name!("lake");
    game.map.tiles.get_mut(&around[2]).unwrap().terrain = crate::name!("coast");
    assert_eq!(AdvancedAi::coast_pairs(&game, center), 1);
    assert!(
        AdvancedAi::keeps_the_coast_credit(
            &game,
            0,
            crate::name!("commercial_hub"),
            center,
            around[3]
        ),
        "a district outside Great Nusantara always passes"
    );
}

#[test]
fn great_nusantara_guards_a_theater_square_like_the_other_three() {
    let (mut game, _city, center) = planning_capital();
    game.players[0].civ = "Indonesia".to_string();
    let around = game.nbrs(center);
    game.map.tiles.get_mut(&around[0]).unwrap().terrain = crate::name!("coast");
    game.map.tiles.get_mut(&around[1]).unwrap().terrain = crate::name!("coast");
    assert_eq!(AdvancedAi::coast_pairs(&game, center), 1);
    assert_eq!(AdvancedAi::coast_pairs(&game, around[3]), 0);
    for district in ["campus", "holy_site", "industrial_zone", "theater_square"] {
        assert!(
            !AdvancedAi::keeps_the_coast_credit(
                &game,
                0,
                crate::name::Name::new(district),
                center,
                around[3]
            ),
            "{district} must not trade a Coast pair away"
        );
    }
}

#[test]
fn resite_keeps_dry_ground_and_prefers_drier_clean_sites() {
    let (mut game, city, center) = planning_capital();
    let around = game.nbrs(center);
    for p in around.iter() {
        let tile = game.map.tiles.get_mut(p).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.coastal_lowland = 0;
        tile.flooded = false;
        tile.submerged = false;
    }
    let from = around[0];
    let lowland = around[1];
    let dry_clean = around[2];
    game.map.tiles.get_mut(&lowland).unwrap().coastal_lowland = 2;

    // Dry -> coastal lowland is refused without a Flood Barrier.
    assert!(!AdvancedAi::keeps_dry_ground(&game, city, from, lowland));
    // Dry -> dry is allowed.
    assert!(AdvancedAi::keeps_dry_ground(&game, city, from, dry_clean));
    // Lower flood band (3m = risk 1) -> worse flood band (1m = risk 3) is refused.
    game.map.tiles.get_mut(&dry_clean).unwrap().coastal_lowland = 3;
    game.map.tiles.get_mut(&lowland).unwrap().coastal_lowland = 1;
    assert!(!AdvancedAi::keeps_dry_ground(
        &game, city, dry_clean, lowland
    ));
    // Worse flood band (1m) -> safer flood band (3m) or dry is allowed.
    assert!(AdvancedAi::keeps_dry_ground(
        &game, city, lowland, dry_clean
    ));
    assert!(AdvancedAi::keeps_dry_ground(&game, city, lowland, from));

    // An unpillaged Flood Barrier lifts the guard; a pillaged one does not.
    let barrier = crate::name!("flood_barrier");
    game.cities.get_mut(&city).unwrap().buildings.push(barrier);
    assert!(AdvancedAi::keeps_dry_ground(&game, city, from, lowland));
    game.cities
        .get_mut(&city)
        .unwrap()
        .pillaged_buildings
        .insert(barrier);
    assert!(!AdvancedAi::keeps_dry_ground(&game, city, from, lowland));
}

#[test]
fn resite_bulldozing_spaceport_avoids_coastal_lowland_and_picks_dry_clean_plot() {
    let (mut game, city, center) = planning_capital();
    game.players[0].techs.insert(crate::name!("rocketry"));
    let owned: Vec<Pos> = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .filter(|pos| *pos != center)
        .collect();
    assert!(owned.len() >= 3);
    for &pos in &owned {
        let tile = game.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        tile.improvement = Some(crate::name!("farm"));
        tile.coastal_lowland = 0;
        tile.flooded = false;
        tile.submerged = false;
    }
    // Leave only two clean plots: an earlier-ordered 2m lowland plot and a
    // later-ordered dry plot, mirroring Tbilisi t140 in 231830Z.
    let mut sorted = owned.clone();
    sorted.sort();
    let lowland = sorted[0];
    let dry_clean = sorted[1];
    let from = sorted[2];
    game.map.tiles.get_mut(&lowland).unwrap().improvement = None;
    game.map.tiles.get_mut(&lowland).unwrap().coastal_lowland = 2;
    game.map.tiles.get_mut(&dry_clean).unwrap().improvement = None;

    let mut ai = AdvancedAi::new();
    ai.enable_districts_price_the_improvement();
    ai.snapshot_bulldoze_sites(&game, 0);

    let pad = crate::name!("spaceport");
    game.apply(
        0,
        &Action::Produce {
            city,
            item: Item::District {
                district: pad,
                pos: from,
            },
        },
    )
    .expect("place spaceport on dry improved plot");

    ai.resite_bulldozing_districts(&mut game, 0);
    assert_eq!(
        game.cities[&city].queue.first(),
        Some(&Item::District {
            district: pad,
            pos: dry_clean,
        }),
        "spaceport must move to the dry clean plot instead of coastal lowland"
    );

    // If the only clean plot is coastal lowland, keep the dry improved plot.
    let mut only_lowland = game.clone();
    only_lowland
        .map
        .tiles
        .get_mut(&dry_clean)
        .unwrap()
        .district_foundation = None;
    only_lowland
        .map
        .tiles
        .get_mut(&dry_clean)
        .unwrap()
        .improvement = Some(crate::name!("farm"));
    only_lowland.cities.get_mut(&city).unwrap().queue.clear();
    let mut ai2 = AdvancedAi::new();
    ai2.enable_districts_price_the_improvement();
    ai2.snapshot_bulldoze_sites(&only_lowland, 0);
    only_lowland
        .apply(
            0,
            &Action::Produce {
                city,
                item: Item::District {
                    district: pad,
                    pos: from,
                },
            },
        )
        .expect("place spaceport on dry improved plot");
    ai2.resite_bulldozing_districts(&mut only_lowland, 0);
    assert_eq!(
        only_lowland.cities[&city].queue.first(),
        Some(&Item::District {
            district: pad,
            pos: from,
        }),
        "spaceport must stay on dry ground when the only clean alternative is lowland"
    );
}

#[test]
fn a_tied_campus_spares_a_worked_forested_hill_before_the_mill() {
    // The first Campus in civvis-t12-20261220T105534Z was placed before
    // the worked hill had an improvement. The next citizen would have to
    // replace a 2 Food / 2 Production plot.
    for district in [crate::name!("campus"), crate::name!("industrial_zone")] {
        let (mut g, city, hill, spare) = native_worked_mill(district);
        g.map.tiles.get_mut(&hill).unwrap().improvement = None;
        let old = g.workable_tile_yields(hill);
        assert_eq!((old.food, old.production), (2.0, 2.0));
        let mut ai = AdvancedAi::new();
        let pick = |ai: &AdvancedAi, g: &Game| {
            ai.native_worked_improvement_site(g, 0, city, district, hill)
        };
        assert_eq!(pick(&ai, &g), None);
        ai.enable_districts_price_the_improvement();
        assert_eq!(pick(&ai, &g), (district == "campus").then_some(spare));
        assert!(g.cities[&city].queue.is_empty());
        assert_eq!(g.map.tiles[&hill].feature, Some(crate::name!("forest")));
        g.map.tiles.get_mut(&hill).unwrap().feature = None;
        assert_eq!(pick(&ai, &g), None, "a three-yield plot stays eligible");
    }
}

#[test]
fn a_worked_hill_never_costs_the_city_a_point_of_science() {
    let mut ai = AdvancedAi::new();
    ai.enable_districts_price_the_improvement();
    let campus = crate::name!("campus");
    let (mut g, city, hill, spare) = native_worked_mill(campus);
    g.map.tiles.get_mut(&hill).unwrap().improvement = None;
    let mountain = g
        .nbrs(hill)
        .into_iter()
        .find(|&p| g.map.get(p).is_some() && g.wdist(spare, p) > 1 && p != g.cities[&city].pos)
        .unwrap();
    g.map.tiles.get_mut(&mountain).unwrap().terrain = crate::name!("mountain");
    assert!(g.district_yields(campus, hill).science > g.district_yields(campus, spare).science);
    assert_eq!(
        ai.native_worked_improvement_site(&g, 0, city, campus, hill),
        None
    );

    // Equalize adjacency with a mountain beside the idle site. When
    // that mountain is a visible volcano the original site stays safer.
    let cone = g
        .nbrs(spare)
        .into_iter()
        .find(|&p| g.map.get(p).is_some() && g.wdist(hill, p) > 1 && p != g.cities[&city].pos)
        .unwrap();
    let site = |g: &Game| ai.native_worked_improvement_site(g, 0, city, campus, hill);
    g.map.tiles.get_mut(&cone).unwrap().terrain = crate::name!("mountain");
    g.disaster_intensity = 2;
    assert_eq!(site(&g), Some(spare));
    g.map.tiles.get_mut(&cone).unwrap().feature = Some(crate::name!("volcano"));
    assert_eq!(site(&g), Some(spare), "the cone is still hidden");
    std::sync::Arc::make_mut(&mut g.host_observed).insert(cone);
    assert_eq!(site(&g), None);
    // At the lowest setting cones still erupt, but not by the league's rules.
    g.disaster_intensity = 0;
    assert_eq!(site(&g), None);
    g.rules = crate::rules::Rules::better_balanced_game();
    assert_eq!(site(&g), Some(spare), "eruptions are off");
}

/// A bare tile at `exact_dist` from `center_a`, outside every city's range.
fn second_planning_site(game: &Game, center_a: Pos, exact_dist: i32) -> Option<Pos> {
    game.wdisk(center_a, exact_dist + 2)
        .into_iter()
        .find(|&pos| {
            game.wdist(center_a, pos) == exact_dist
                && game.map.get(pos).is_some_and(|tile| {
                    game.rules.is_passable(tile)
                        && !game.rules.is_water(tile)
                        && tile.owner_city.is_none()
                        && game.cities.values().all(|it| game.wdist(it.pos, pos) > 3)
                        && game.unit_ids_at(pos).is_empty()
                })
        })
}

fn found_second_planning_city(game: &mut Game, center_a: Pos, exact_dist: i32) -> (u32, Pos) {
    let center_b = second_planning_site(game, center_a, exact_dist)
        .expect("a bare plains tile at exact_dist from capital");
    for pos in game.wdisk(center_b, 4) {
        if game.city_at(pos).is_some() {
            continue;
        }
        if let Some(tile) = game.map.tiles.get_mut(&pos) {
            tile.terrain = crate::name!("plains");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
            if tile.owner_city.is_none() {
                tile.district = None;
                tile.wonder = None;
            }
            tile.river_edges = [false; 6];
        }
    }
    let settler = game.spawn_test_unit("settler", 0, center_b);
    game.current = 0;
    game.apply(0, &Action::FoundCity { unit: settler })
        .expect("found second planning city");
    let city_b = game.city_at(center_b).expect("second city stands");
    (city_b, center_b)
}

#[test]
fn sibling_standing_industrial_zone_pulls_neighbor_city_aqueduct_and_dam() {
    let (mut game, city_a, center_a) = planning_capital();
    let (city_b, center_b) = found_second_planning_city(&mut game, center_a, 4);
    game.cities.get_mut(&city_a).unwrap().pop = 10;
    game.cities.get_mut(&city_b).unwrap().pop = 10;
    game.players[0].techs.extend([
        crate::name!("writing"),
        crate::name!("apprenticeship"),
        crate::name!("engineering"),
        crate::name!("buttress"),
        crate::name!("currency"),
    ]);

    // Shared valley hex at distance 2 from both city centers holds city_a's
    // already-completed Industrial Zone.
    let iz_a = game
        .wdisk(center_a, 2)
        .into_iter()
        .find(|&pos| game.wdist(center_a, pos) == 2 && game.wdist(center_b, pos) == 2)
        .expect("shared midpoint between 4-tile cities");
    for pos in game.wdisk(center_a, 2) {
        if game.wdist(pos, center_b) > 1 && game.map.tiles[&pos].owner_city.is_none() {
            game.map.tiles.get_mut(&pos).unwrap().owner_city = Some(city_a);
            game.cities.get_mut(&city_a).unwrap().owned_tiles.push(pos);
        }
    }
    if !game.cities[&city_a].owned_tiles.contains(&iz_a) {
        game.map.tiles.get_mut(&iz_a).unwrap().owner_city = Some(city_a);
        game.cities.get_mut(&city_a).unwrap().owned_tiles.push(iz_a);
    }
    for pos in game.wdisk(center_b, 3) {
        if game.map.tiles[&pos].owner_city.is_none() {
            game.map.tiles.get_mut(&pos).unwrap().owner_city = Some(city_b);
            game.cities.get_mut(&city_b).unwrap().owned_tiles.push(pos);
        }
    }

    game.map.tiles.get_mut(&iz_a).unwrap().district = Some(crate::name!("industrial_zone"));
    game.cities
        .get_mut(&city_a)
        .unwrap()
        .districts
        .insert(crate::name!("industrial_zone"), iz_a);

    // City B already placed its own Industrial Zone on its far flank, so ONLY
    // City A's border Industrial Zone can justify City B's Aqueduct and Dam.
    let iz_b_far = game
        .wdisk(center_b, 2)
        .into_iter()
        .find(|&pos| {
            pos != center_b
                && game.map.tiles[&pos].owner_city == Some(city_b)
                && game.wdist(pos, iz_a) >= 3
        })
        .expect("far flank tile for city_b's existing IZ");
    game.map.tiles.get_mut(&iz_b_far).unwrap().district = Some(crate::name!("industrial_zone"));
    game.cities
        .get_mut(&city_b)
        .unwrap()
        .districts
        .insert(crate::name!("industrial_zone"), iz_b_far);

    let aqueduct_b = game
        .nbrs(center_b)
        .into_iter()
        .find(|&pos| game.map.tiles[&pos].owner_city == Some(city_b) && game.wdist(pos, iz_a) == 1)
        .expect("city_b ring-1 tile touching iz_a");
    let aq_river_src = game
        .nbrs(aqueduct_b)
        .into_iter()
        .find(|&pos| pos != center_b && pos != iz_a)
        .expect("non-city river edge for aqueduct_b");
    assert!(game.map.set_river_edge(aqueduct_b, aq_river_src, true));

    let dam_b = game
        .nbrs(iz_a)
        .into_iter()
        .find(|&pos| {
            pos != aqueduct_b
                && pos != center_b
                && game.map.tiles[&pos].owner_city == Some(city_b)
                && game.wdist(pos, center_b) <= 3
        })
        .expect("city_b tile touching iz_a for dam");
    let dam_nbrs = game.nbrs(dam_b);
    assert!(game.map.set_river_edge(dam_b, dam_nbrs[0], true));
    assert!(game.map.set_river_edge(dam_b, dam_nbrs[1], true));
    game.map.tiles.get_mut(&dam_b).unwrap().feature = Some(crate::name!("floodplains"));

    assert!(game
        .district_sites(city_b, crate::name!("aqueduct"))
        .contains(&aqueduct_b));
    assert!(game
        .district_sites(city_b, crate::name!("dam"))
        .contains(&dam_b));

    let ai = AdvancedAi::new();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Recovery,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: game.turn,
    };
    let rows_b = ai.city_district_plan(&game, 0, &plan, city_b);
    let planned_aq = rows_b
        .iter()
        .find(|r| r.family == crate::name!("aqueduct"))
        .expect("city_b stages its Aqueduct to boost sibling city_a's border IZ");
    let planned_dam = rows_b
        .iter()
        .find(|r| r.family == crate::name!("dam"))
        .expect("city_b stages its Dam to boost sibling city_a's border IZ");
    assert_eq!(planned_aq.pos, aqueduct_b);
    assert_eq!(planned_dam.pos, dam_b);
    assert!(planned_aq.support && planned_dam.support);
}

#[test]
fn two_cities_jointly_stage_shared_river_industrial_diamond_over_isolated_flanks() {
    let (mut game, city_a, center_a) = planning_capital();
    let (city_b, center_b) = found_second_planning_city(&mut game, center_a, 4);
    game.cities.get_mut(&city_a).unwrap().pop = 10;
    game.cities.get_mut(&city_b).unwrap().pop = 10;
    game.players[0].techs.extend([
        crate::name!("writing"),
        crate::name!("apprenticeship"),
        crate::name!("engineering"),
        crate::name!("buttress"),
        crate::name!("currency"),
    ]);

    // Partition ground cleanly so each city owns its half of the shared valley
    // as well as its outer flank.
    for pos in game.wdisk(center_a, 3) {
        if game.map.tiles[&pos].owner_city.is_none()
            && game.wdist(pos, center_a) <= game.wdist(pos, center_b)
        {
            game.map.tiles.get_mut(&pos).unwrap().owner_city = Some(city_a);
            game.cities.get_mut(&city_a).unwrap().owned_tiles.push(pos);
        }
    }
    for pos in game.wdisk(center_b, 3) {
        if game.map.tiles[&pos].owner_city.is_none() {
            game.map.tiles.get_mut(&pos).unwrap().owner_city = Some(city_b);
            game.cities.get_mut(&city_b).unwrap().owned_tiles.push(pos);
        }
    }

    let mid = game
        .wdisk(center_a, 2)
        .into_iter()
        .find(|&pos| {
            game.wdist(center_a, pos) == 2
                && game.wdist(center_b, pos) == 2
                && game.map.tiles[&pos].owner_city == Some(city_a)
        })
        .expect("valley midpoint owned by city_a");
    let aq_a_inner = game
        .nbrs(center_a)
        .into_iter()
        .find(|&pos| game.wdist(pos, mid) == 1)
        .expect("city_a inner Aqueduct tile");
    let aq_b_inner = game
        .nbrs(center_b)
        .into_iter()
        .find(|&pos| game.wdist(pos, mid) == 1)
        .expect("city_b inner Aqueduct tile");

    // Both cities also have legal outer-flank Aqueduct rivers pointing away
    // from each other, which an isolated tie-breaker could otherwise pick.
    let aq_a_outer = game
        .nbrs(center_a)
        .into_iter()
        .find(|&pos| game.wdist(pos, center_b) == 5)
        .expect("city_a outer Aqueduct tile");
    let aq_b_outer = game
        .nbrs(center_b)
        .into_iter()
        .find(|&pos| game.wdist(pos, center_a) == 5)
        .expect("city_b outer Aqueduct tile");

    for (aq, c_pos) in [
        (aq_a_inner, center_a),
        (aq_b_inner, center_b),
        (aq_a_outer, center_a),
        (aq_b_outer, center_b),
    ] {
        let src = game
            .nbrs(aq)
            .into_iter()
            .find(|&nbr| nbr != c_pos && nbr != mid)
            .expect("non-city river edge");
        assert!(game.map.set_river_edge(aq, src, true));
    }

    let plan = StrategicPlan {
        strategy: GrandStrategy::Recovery,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: game.turn,
    };
    let ai = AdvancedAi::new();
    let cluster = ai.cluster_district_plans(&game, 0, &plan, city_a);
    let rows_a = &cluster[&city_a];
    let rows_b = &cluster[&city_b];

    let iz_a = rows_a
        .iter()
        .find(|r| r.family == crate::name!("industrial_zone"))
        .expect("city_a plans Industrial Zone");
    let aq_a = rows_a
        .iter()
        .find(|r| r.family == crate::name!("aqueduct"))
        .expect("city_a plans Aqueduct");
    let iz_b = rows_b
        .iter()
        .find(|r| r.family == crate::name!("industrial_zone"))
        .expect("city_b plans Industrial Zone");
    let aq_b = rows_b
        .iter()
        .find(|r| r.family == crate::name!("aqueduct"))
        .expect("city_b plans Aqueduct");

    // Both cities converge into the shared valley instead of dispersing onto
    // isolated outer flanks, and the combined staged board gives >= +4..+5
    // Production on the shared valley Industrial cluster.
    assert!(
        game.wdist(iz_a.pos, center_b) <= 3 && game.wdist(iz_b.pos, center_a) <= 3,
        "both Industrial Zones converge into the inter-city valley: iz_a={:?}, iz_b={:?}",
        iz_a.pos,
        iz_b.pos
    );
    let mut staged = game.speculative_clone();
    for (cid, row) in [
        (city_a, aq_a),
        (city_a, iz_a),
        (city_b, aq_b),
        (city_b, iz_b),
    ] {
        staged.map.tiles.get_mut(&row.pos).unwrap().owner_city = Some(cid);
        staged
            .map
            .tiles
            .get_mut(&row.pos)
            .unwrap()
            .district_foundation = Some(crate::world::DistrictFoundation {
            district: row.district,
            cost: 0.0,
        });
    }
    let prod_a = AdvancedAi::projected_district_yields(&staged, iz_a.district, iz_a.pos).production;
    let prod_b = AdvancedAi::projected_district_yields(&staged, iz_b.district, iz_b.pos).production;
    assert!(
        prod_a + prod_b >= 7.0 - f64::EPSILON,
        "joint 2-city cluster must beat two isolated +2 zones (4.0 total): got {prod_a} + {prod_b}"
    );
}

#[test]
fn joint_cluster_never_double_claims_shared_unowned_border_purchase_plot() {
    let (mut game, city_a, center_a) = planning_capital();
    let (city_b, center_b) = found_second_planning_city(&mut game, center_a, 4);

    // One shared unowned ring-2 border plot between city_a and city_b with
    // three mountains beside it (+3 Campus), quoted by plot_purchase_cost for BOTH cities.
    let shared_nest = game
        .wdisk(center_a, 2)
        .into_iter()
        .find(|&pos| {
            game.wdist(center_a, pos) == 2
                && game.wdist(center_b, pos) == 2
                && game.map.tiles[&pos].owner_city.is_none()
                && game
                    .nbrs(pos)
                    .into_iter()
                    .filter(|&nbr| {
                        nbr != center_a
                            && nbr != center_b
                            && game.map.tiles[&nbr].owner_city.is_none()
                    })
                    .count()
                    >= 3
        })
        .expect("unowned shared ring-2 border nest");
    assert_eq!(
        raise_mountains_beside(&mut game, shared_nest, 3, |g, pos| {
            pos != center_a && pos != center_b && g.map.tiles[&pos].owner_city.is_none()
        }),
        3
    );
    game.players[0].explored.insert(shared_nest);
    let cost_a = game
        .plot_purchase_cost(0, city_a, shared_nest)
        .expect("city_a can buy shared_nest");
    let cost_b = game
        .plot_purchase_cost(0, city_b, shared_nest)
        .expect("city_b can also buy shared_nest");

    let mut ai = AdvancedAi::new();
    ai.enable_district_planning_3();
    let plan = district_planning_lane(game.turn);
    let counts = ai.counts(&game, 0);
    let mut cache = DistrictPlanCache::default();

    let score_a = ai.district_plan_plot_score(
        &game,
        0,
        &plan,
        &counts,
        city_a,
        shared_nest,
        cost_a,
        &mut cache,
    );
    assert!(
        cache.cities.contains_key(&city_a) && cache.cities.contains_key(&city_b),
        "cluster solve memoizes both connected cities into DistrictPlanCache at once"
    );
    let score_b = ai.district_plan_plot_score(
        &game,
        0,
        &plan,
        &counts,
        city_b,
        shared_nest,
        cost_b,
        &mut cache,
    );
    assert!(
        score_a.is_some() ^ score_b.is_some(),
        "exactly one city may claim the shared border purchase plot: a={score_a:?}, b={score_b:?}"
    );
    let campus_a = cache.cities[&city_a]
        .iter()
        .find(|r| r.family == crate::name!("campus"))
        .unwrap();
    let campus_b = cache.cities[&city_b]
        .iter()
        .find(|r| r.family == crate::name!("campus"))
        .unwrap();
    assert_ne!(
        campus_a.pos, campus_b.pos,
        "sibling cities must never double-claim the same Campus plot"
    );
}

/// A few cities side by side on ground drawn from `draw`, each with some of its
/// land, some districts and some foundations.
fn drawn_cluster(draw: &mut impl FnMut(u32) -> u32) -> (Game, Vec<u32>) {
    let (mut game, first, center) = planning_capital();
    let mut cities = vec![(first, center)];
    for distance in [4, 5, 7].into_iter().take(1 + draw(3) as usize) {
        let beside = cities[draw(cities.len() as u32) as usize].1;
        if second_planning_site(&game, beside, distance).is_some() {
            cities.push(found_second_planning_city(&mut game, beside, distance));
        }
    }
    let civs = [
        "America",
        "Korea",
        "Germany",
        "Vietnam",
        "Australia",
        "Gaul",
        "Japan",
        "Rome",
    ];
    game.players[0].civ = civs[draw(8) as usize].to_string();
    let techs: Vec<Name> = game.rules.techs.keys().copied().collect();
    let civics: Vec<Name> = game.rules.civics.keys().copied().collect();
    let learned = 30 + draw(71);
    (game.players[0].techs).extend(techs.into_iter().filter(|_| draw(100) < learned));
    (game.players[0].civics).extend(civics.into_iter().filter(|_| draw(100) < learned));

    let mut land: Vec<Pos> = (cities.iter())
        .flat_map(|(_, center)| game.wdisk(*center, 4))
        .collect();
    land.sort_unstable();
    land.dedup();
    let claimed = 30 + draw(71);
    for pos in land {
        game.players[0].explored.insert(pos);
        if game.city_at(pos).is_some() {
            continue;
        }
        let terrain = match draw(20) {
            0..=7 => crate::name!("plains"),
            8..=12 => crate::name!("grassland"),
            13 => crate::name!("desert"),
            14..=15 => crate::name!("mountain"),
            16 => crate::name!("lake"),
            _ => crate::name!("coast"),
        };
        let water = terrain == crate::name!("lake") || terrain == crate::name!("coast");
        let bare = water || terrain == crate::name!("mountain");
        let feature = (!bare).then(|| match draw(12) {
            0 | 1 => Some(crate::name!("forest")),
            2 => Some(crate::name!("jungle")),
            3 => Some(crate::name!("marsh")),
            4 | 5 => Some(crate::name!("floodplains")),
            6 => Some(crate::name!("oasis")),
            _ => None,
        });
        let improvement = (!bare).then(|| match draw(6) {
            0 => Some(crate::name!("farm")),
            1 => Some(crate::name!("mine")),
            _ => None,
        });
        let hills = !bare && draw(3) == 0;
        let near: Vec<u32> = (cities.iter())
            .filter(|(_, center)| game.wdist(pos, *center) <= 3)
            .map(|(city, _)| *city)
            .collect();
        let already = game.map.tiles[&pos].owner_city;
        let owner = already.or_else(|| {
            (!near.is_empty() && draw(100) < claimed)
                .then(|| near[draw(near.len() as u32) as usize])
        });
        if let Some(city) = owner.filter(|_| already.is_none()) {
            let city = game.cities.get_mut(&city).unwrap();
            city.owned_tiles.push(pos);
        }
        let tile = game.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = terrain;
        tile.feature = feature.flatten();
        tile.improvement = improvement.flatten();
        tile.hills = hills;
        tile.owner_city = owner;
        if !water && draw(3) == 0 {
            let around = game.nbrs(pos);
            let side = around[draw(around.len() as u32) as usize];
            game.map.set_river_edge(pos, side, true);
        }
    }

    let families = [
        "campus",
        "industrial_zone",
        "commercial_hub",
        "aqueduct",
        "dam",
        "canal",
        "government_plaza",
        "theater_square",
        "harbor",
    ];
    for (city, _) in &cities {
        game.cities.get_mut(city).unwrap().pop = 1 + draw(16) as i32;
        for _ in 0..draw(4) {
            let family = families[draw(families.len() as u32) as usize];
            let district = game.civ_district_variant(0, family);
            let sites = game.district_sites(*city, district);
            if sites.is_empty() {
                continue;
            }
            let pos = sites[draw(sites.len() as u32) as usize];
            let begun = draw(2) == 0;
            let tile = game.map.tiles.get_mut(&pos).unwrap();
            tile.feature = None;
            tile.improvement = None;
            if begun {
                let foundation = crate::world::DistrictFoundation {
                    district,
                    cost: 54.0,
                };
                tile.district_foundation = Some(foundation);
            } else {
                tile.district = Some(district);
                let city = game.cities.get_mut(city).unwrap();
                city.districts.insert(district, pos);
            }
        }
    }
    let cities = cities.into_iter().map(|(city, _)| city).collect();
    (game, cities)
}

/// What the planner keeps from one question to the next is what it would read
/// off the board again, whatever is pinned where; and a city that asks for its
/// own plan alone gets the one it has among its neighbours'.
#[test]
fn a_cluster_is_planned_as_by_reading_the_board_every_time() {
    const BOARDS: usize = 40;
    let mut state = 20_270_101_u64;
    let mut draw = |below: u32| {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut mixed = (state ^ (state >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((mixed ^ (mixed >> 31)) % u64::from(below)) as u32
    };
    let (mut rows, mut purchases, mut supports) = (0, 0, 0);
    for board in 0..BOARDS {
        let (game, cities) = drawn_cluster(&mut draw);
        let mut ai = AdvancedAi::new();
        ai.districts_protect_seowon_science = draw(2) == 0;
        ai.districts_price_the_improvement = draw(2) == 0;
        let mut plan = district_planning_lane(game.turn);
        plan.strategy = match draw(5) {
            0 => GrandStrategy::Expansion,
            1 => GrandStrategy::Science,
            2 => GrandStrategy::Culture,
            3 => GrandStrategy::Conquest,
            _ => GrandStrategy::Recovery,
        };
        for &city in &cities {
            let read = ai.cluster_district_plans_plainly(&game, 0, &plan, city);
            let kept = ai.cluster_district_plans(&game, 0, &plan, city);
            assert_eq!(format!("{kept:?}"), format!("{read:?}"), "board {board}");
            let own = ai.city_district_plan(&game, 0, &plan, city);
            assert_eq!(
                format!("{own:?}"),
                format!("{:?}", read[&city]),
                "board {board}, city {city} alone"
            );
            rows += own.len();
            purchases += own.iter().filter(|row| row.purchase.is_some()).count();
            supports += own.iter().filter(|row| row.support).count();
        }
    }
    assert!(
        rows > 100 && purchases > 10 && supports > 10,
        "{rows} rows, {purchases} purchases and {supports} supports try every path"
    );
}
