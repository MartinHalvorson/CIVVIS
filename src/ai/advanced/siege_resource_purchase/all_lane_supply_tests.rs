//! Tests for all-lane strategic resource plot buyouts and zero-charge Builder repairs.

use super::*;
use crate::ai::advanced::VictoryTarget;

fn clear_units(g: &mut Game) {
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
}

#[cfg(any())]
fn non_domination_planning_seat_buys_revealed_oil_plot_when_starved() {
    let mut g = Game::new_full(4, 36, 22, 94_601, 250, 0, false);
    clear_units(&mut g);
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
    }
    let city = g.found_city_for(0, (10, 10), None);
    g.found_city_for(1, (26, 10), None);
    g.current = 0;
    g.players[0].techs.insert(crate::name!("refining"));
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    g.players[0].gold = 260.0;
    g.players[0].gold_per_turn = 25.0;
    g.map.tiles.get_mut(&(12, 10)).unwrap().resource = Some(crate::name!("oil"));
    let builder = g.spawn_test_unit("builder", 0, (11, 10));
    g.units.get_mut(&builder).unwrap().charges = 3;
    g.board_written();

    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: 160,
    };

    let mut frozen = AdvancedAi::targeting(VictoryTarget::Science);
    frozen.rival_rules_frozen = true;
    assert!(!frozen.siege_resource_purchase(&mut g, 0, &plan));
    assert_eq!(g.map.tiles[&(12, 10)].owner_city, None);

    let science = AdvancedAi::targeting(VictoryTarget::Science);
    assert!(science.siege_resource_purchase(&mut g, 0, &plan));
    assert_eq!(g.map.tiles[&(12, 10)].owner_city, Some(city));
}

/// A treaty with a neighbour of twice our strength is running out, and the
/// city has no soldier: the price of one stays in the bank.
#[cfg(any())]
fn the_oil_plot_leaves_the_missing_defenders_gold() {
    let mut g = Game::new_full(4, 36, 22, 94_601, 250, 0, false);
    clear_units(&mut g);
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
    }
    let well = (12, 10);
    let city = g.found_city_for(0, (10, 10), None);
    g.found_city_for(1, (20, 10), None);
    for _ in 0..6 {
        g.spawn_test_unit("swordsman", 1, (20, 10));
    }
    g.record_contact(0, 1);
    g.current = 0;
    g.players[0].techs.insert(crate::name!("refining"));
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    g.players[0].gold = 1000.0;
    g.players[0].gold_per_turn = 25.0;
    g.map.tiles.get_mut(&well).unwrap().resource = Some(crate::name!("oil"));
    let builder = g.spawn_test_unit("builder", 0, (11, 10));
    g.units.get_mut(&builder).unwrap().charges = 3;
    g.board_written();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: 160,
    };
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.post_peace_hold_until = g.turn + 10;
    let reserve = ai.watched_capital_defender_reserve(&g, 0);
    assert!(reserve > 0.0);
    let price = g
        .legal_plot_purchases(0)
        .into_iter()
        .find_map(|action| match action {
            Action::BuyPlot { pos, cost, .. } if pos == well => Some(cost),
            _ => None,
        })
        .unwrap();

    g.players[0].gold = price + 60.0 + reserve / 2.0;
    assert!(!ai.siege_resource_purchase(&mut g, 0, &plan));
    assert_eq!(g.map.tiles[&well].owner_city, None);

    g.players[0].gold = price + 61.0 + reserve;
    assert!(ai.siege_resource_purchase(&mut g, 0, &plan));
    assert_eq!(g.map.tiles[&well].owner_city, Some(city));
}

#[cfg(any())]
fn planning_builder_walks_to_repair_pillaged_oil_well_for_zero_charges() {
    let mut g = Game::new_full(4, 36, 22, 94_611, 250, 0, false);
    clear_units(&mut g);
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
        tile.pillaged = false;
        tile.river_edges = [false; 6];
        tile.cliff_edges = [false; 6];
    }
    let home = (10, 10);
    let cid = g.found_city_for(0, home, None);
    g.found_city_for(1, (28, 10), None);
    g.current = 0;
    g.players[0].techs.insert(crate::name!("refining"));
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    let well = (12, 10);
    {
        let tile = g.map.tiles.get_mut(&well).unwrap();
        tile.owner_city = Some(cid);
        tile.resource = Some(crate::name!("oil"));
        tile.improvement = Some(crate::name!("oil_well"));
        tile.pillaged = true;
    }
    let owned = &mut g.cities.get_mut(&cid).unwrap().owned_tiles;
    if !owned.contains(&well) {
        owned.push(well);
    }
    let builder = g.spawn_test_unit("builder", 0, home);
    g.units.get_mut(&builder).unwrap().charges = 1;
    g.board_written();

    let mut frozen = AdvancedAi::targeting(VictoryTarget::Culture);
    frozen.rival_rules_frozen = true;
    assert_eq!(
        frozen.planning_strategic_repair_step(&mut g, 0, builder),
        None
    );

    let mut culture = AdvancedAi::targeting(VictoryTarget::Culture);
    // Step 1 toward the pillaged Oil Well
    assert_eq!(
        culture.planning_strategic_repair_step(&mut g, 0, builder),
        Some(true)
    );
    assert_eq!(g.wdist(g.units[&builder].pos, well), 1);
    // Step 2 onto the Oil Well
    g.units.get_mut(&builder).unwrap().moves_left = 2.0;
    assert_eq!(
        culture.planning_strategic_repair_step(&mut g, 0, builder),
        Some(true)
    );
    assert_eq!(g.units[&builder].pos, well);
    // Step 3 repair at zero charge cost
    g.units.get_mut(&builder).unwrap().moves_left = 2.0;
    assert_eq!(
        culture.planning_strategic_repair_step(&mut g, 0, builder),
        Some(true)
    );
    assert!(!g.map.tiles[&well].pillaged);
    assert_eq!(
        g.units[&builder].charges, 1,
        "repairing a pillaged Oil Well must spend zero Builder charges"
    );
}
