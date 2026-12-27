use super::*;

fn setup_discounted_iz_game() -> (Game, u32, Pos, StrategicPlan) {
    let mut g = Game::new_full(2, 24, 16, 910_202, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.cities.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.owner_city = None;
        tile.district = None;
        tile.improvement = None;
        tile.wonder = None;
    }
    g.players[0].techs.insert(crate::name!("apprenticeship"));
    let center = (6, 6);
    let cid = g.found_city_for(0, center, Some("Forge".to_string()));
    g.cities.get_mut(&cid).unwrap().pop = 4;
    g.cities.get_mut(&cid).unwrap().loyalty = 100.0;
    // Set underbuilt_districts AFTER founding the city so
    // `compare_district_families_for_a_new_city` does not recompute it to empty.
    g.players[0].underbuilt_districts = Some(vec![crate::name!("industrial_zone")]);
    std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        cid,
        crate::rules::Yields {
            production: 15.0,
            ..Default::default()
        },
    );
    let site = (7, 6);
    // Place two Mines adjacent to `site` so the Industrial Zone has +2 adjacency.
    let mut mines = 0;
    for n in g.nbrs(site) {
        if n == center {
            continue;
        }
        if let Some(tile) = g.map.tiles.get_mut(&n) {
            tile.hills = true;
            tile.improvement = Some(crate::name!("mine"));
            mines += 1;
            if mines == 2 {
                break;
            }
        }
    }
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: g.turn,
    };
    (g, cid, site, plan)
}

#[test]
fn off_by_default_and_frozen_parity() {
    let (g, cid, site, _) = setup_discounted_iz_game();
    let mut off = AdvancedAi::new();
    off.victory_planning = true;
    assert_eq!(
        off.discounted_district_production_bonus(
            &g,
            0,
            cid,
            crate::name!("industrial_zone"),
            site,
            false,
        ),
        0.0
    );

    let mut frozen = AdvancedAi::legacy();
    frozen.victory_planning = true;
    frozen.rival_rules_frozen = true;
    frozen.enable_discounted_districts_lock_the_bargain();
    assert_eq!(
        frozen.discounted_district_production_bonus(
            &g,
            0,
            cid,
            crate::name!("industrial_zone"),
            site,
            false,
        ),
        0.0
    );
}

#[test]
fn prices_and_claims_discounted_industrial_zone_safely() {
    let (mut g, cid, site, plan) = setup_discounted_iz_game();
    let mut ai = AdvancedAi::new();
    ai.victory_planning = true;
    ai.enable_discounted_districts_lock_the_bargain();
    let bonus = ai.discounted_district_production_bonus(
        &g,
        0,
        cid,
        crate::name!("industrial_zone"),
        site,
        false,
    );
    assert!(
        bonus >= 260.0,
        "expected strong discount bonus, got {bonus}"
    );
    assert_eq!(
        ai.discounted_district_production_bonus(
            &g,
            0,
            cid,
            crate::name!("industrial_zone"),
            site,
            true,
        ),
        0.0
    );

    // Must not displace a Settler in queue.
    g.cities.get_mut(&cid).unwrap().queue = vec![Item::Unit {
        unit: crate::name!("settler"),
    }];
    ai.claim_discounted_district(&mut g, 0, &plan);
    assert_eq!(
        g.cities[&cid].queue.first(),
        Some(&Item::Unit {
            unit: crate::name!("settler"),
        })
    );
}
