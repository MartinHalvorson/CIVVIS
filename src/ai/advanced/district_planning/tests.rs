use super::*;
use crate::game::Game;

fn flat_board() -> Game {
    let mut g = Game::new_full(2, 24, 16, 8_149, 300, 0, false);
    g.players[0].civ = crate::name!("Rome");
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| g.units[uid].kind == "settler")
        .expect("major starts with settler");
    let center = g.units[&settler].pos;
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.river_edges = [false; 6];
    }
    g.found_city_for(0, center, None);
    g.remove_unit(settler);
    g.board_written();
    g
}

fn plan_for(strategy: GrandStrategy) -> StrategicPlan {
    StrategicPlan {
        strategy,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: 1,
    }
}

#[test]
fn compounding_industry_gene_ships_off_and_is_registered() {
    let ai = AdvancedAi::new();
    assert!(!ai.district_plan_prices_compounding_industry);
    assert!(super::super::GENES
        .iter()
        .any(|gene| gene.opt_in() && gene.field == "district_plan_prices_compounding_industry"));
    super::super::test_support::opt_in_off_in_both_controllers(
        "district-plan-prices-compounding-industry",
        |ai| ai.district_plan_prices_compounding_industry,
    );
}

#[test]
fn coastal_harbor_gets_shipyard_production_credit_and_menu_floor() {
    let mut g = flat_board();
    let cid = g.player_city_ids(0)[0];
    let center = g.cities[&cid].pos;
    g.players[0]
        .techs
        .insert(crate::name!("celestial_navigation"));

    // Build a coastal harbor pocket: one coast tile next to the City Center
    // flanked by two coast tiles with sea resources (+4 Gold Harbor -> +4
    // Production once Shipyard stands).
    let nbrs = g.nbrs(center).to_vec();
    let harbor_tile = nbrs[0];
    let sea_a = nbrs[1];
    let sea_b = g
        .nbrs(harbor_tile)
        .into_iter()
        .find(|pos| *pos != center && *pos != sea_a && g.wdist(*pos, center) <= 2)
        .expect("adjacent ring-2 sea tile");
    for pos in [harbor_tile, sea_a, sea_b] {
        let tile = g.map.tiles.get_mut(&pos).expect("tile exists");
        tile.terrain = crate::name!("coast");
        tile.feature = None;
        tile.hills = false;
    }
    g.map.tiles.get_mut(&sea_a).unwrap().resource = Some(crate::name!("fish"));
    g.map.tiles.get_mut(&sea_b).unwrap().resource = Some(crate::name!("crabs"));
    for pos in [harbor_tile, sea_a, sea_b] {
        if !g.cities[&cid].owned_tiles.contains(&pos) {
            g.cities.get_mut(&cid).unwrap().owned_tiles.push(pos);
            g.map.tiles.get_mut(&pos).unwrap().owner_city = Some(cid);
        }
    }
    g.board_written();

    let mut off = AdvancedAi::new();
    off.enable_district_planning();
    let mut on = off.clone();
    on.enable_district_plan_prices_compounding_industry();

    let yields_off = off.planned_district_yields(&g, crate::name!("harbor"), harbor_tile);
    let yields_on = on.planned_district_yields(&g, crate::name!("harbor"), harbor_tile);
    assert_eq!(yields_off.production, 0.0, "off prices only raw Gold");
    assert!(
        yields_on.production >= 2.5,
        "on credits Shipyard Production from +4 Harbor adjacency: {}",
        yields_on.production
    );

    let plan = plan_for(GrandStrategy::Science);
    let planned_on = on.city_district_plan(&g, 0, &plan, cid);
    let harbor_row = planned_on
        .iter()
        .find(|row| row.family == crate::name!("harbor"))
        .expect("coastal city plans its Harbor under the gene");
    assert_eq!(harbor_row.pos, harbor_tile);

    let items = vec![Item::District {
        district: harbor_row.district,
        pos: harbor_tile,
    }];
    let mut scores_off = vec![10.0];
    let mut scores_on = vec![10.0];
    off.district_plan_adjust_menu_scores(&g, &plan, cid, &planned_on, &items, &mut scores_off);
    on.district_plan_adjust_menu_scores(&g, &plan, cid, &planned_on, &items, &mut scores_on);
    assert!(
        scores_on[0] >= PLAN_INDUSTRIAL_ZONE_SCORE_FLOOR - 3.0 && scores_on[0] > scores_off[0],
        "high-adjacency Harbor lifts from core floor ({}) to industrial floor ({})",
        scores_off[0],
        scores_on[0]
    );
}

#[test]
fn cross_city_aqueduct_sees_neighboring_friendly_industrial_zone() {
    let mut g = flat_board();
    let city_a = g.player_city_ids(0)[0];
    let center_a = g.cities[&city_a].pos;
    g.players[0].techs.insert(crate::name!("engineering"));
    g.players[0].techs.insert(crate::name!("apprenticeship"));

    // Found City B four tiles away from City A; place City A's standing
    // Industrial Zone between them so City B's legal river Aqueduct sits
    // directly adjacent to City A's Industrial Zone.
    let center_b = g
        .wdisk(center_a, 4)
        .into_iter()
        .find(|pos| g.wdist(*pos, center_a) == 4)
        .expect("tile at distance 4");
    let city_b = g.found_city_for(0, center_b, None);

    // Pick a Ring-1 tile of City B on the side facing City A for B's Aqueduct,
    // and an adjacent tile owned by City A (dist <= 3 from A, dist 2 from B)
    // for City A's standing Industrial Zone.
    let aqueduct_b = g
        .nbrs(center_b)
        .into_iter()
        .min_by_key(|pos| g.wdist(*pos, center_a))
        .expect("ring-1 tile of B toward A");
    let iz_a = g
        .nbrs(aqueduct_b)
        .into_iter()
        .find(|pos| {
            *pos != center_b && g.wdist(*pos, center_a) <= 2 && g.wdist(*pos, center_b) == 2
        })
        .expect("tile between A and B's aqueduct");

    // Put a river edge on `aqueduct_b` not touching `center_b` (wait: make all
    // edges river on `aqueduct_b`? Only the non-city edge needs to be a river
    // so `aqueduct` placement is legal on `aqueduct_b`!).
    let mut edges = [true; 6];
    if let Some(dir) = g.nbrs(aqueduct_b).into_iter().position(|n| n == center_b) {
        edges[dir] = false;
    }
    g.map.tiles.get_mut(&aqueduct_b).unwrap().river_edges = edges;
    g.cities
        .get_mut(&city_a)
        .unwrap()
        .districts
        .insert(crate::name!("industrial_zone"), iz_a);
    g.map.tiles.get_mut(&iz_a).unwrap().district = Some(crate::name!("industrial_zone"));
    g.map.tiles.get_mut(&iz_a).unwrap().owner_city = Some(city_a);
    if !g.cities[&city_a].owned_tiles.contains(&iz_a) {
        g.cities.get_mut(&city_a).unwrap().owned_tiles.push(iz_a);
    }
    g.board_written();

    let iz_variant = crate::name!("industrial_zone");
    let off_positions =
        AdvancedAi::industrial_zone_positions(&g, 0, city_b, iz_variant, &[], false);
    let on_positions = AdvancedAi::industrial_zone_positions(&g, 0, city_b, iz_variant, &[], true);
    assert!(
        !off_positions.contains(&iz_a),
        "off scans only city B's own Industrial Zones"
    );
    assert!(
        on_positions.contains(&iz_a),
        "on includes neighboring city A's Industrial Zone for cross-city diamonds"
    );
}
