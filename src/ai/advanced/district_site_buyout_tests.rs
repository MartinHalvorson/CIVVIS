//! Unit tests for high-adjacency ring-2/3 district plot buyouts
//! (`district_site_buyout.rs`).

use super::*;

fn mountain_campus_board() -> (Game, u32, Pos, StrategicPlan) {
    let mut g = Game::new_full(2, 32, 20, 98_401, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    let home = (8, 8);
    let cap = g.found_city_for(0, home, None);
    g.found_city_for(1, (26, 8), None);
    g.current = 0;
    g.turn = 45;
    g.cities.get_mut(&cap).unwrap().pop = 4;
    g.players[0].techs.insert(crate::name!("writing"));
    g.players[0].gold = 300.0;
    g.players[0].gold_per_turn = 15.0;

    // Place a ring-2 tile flanked by 4 Mountains (giving +4 Campus adjacency)
    // while every ring-1 tile around `home` has 0 adjacency.
    let target = (10, 8);
    let mountains = [(11, 8), (11, 7), (10, 7), (10, 9)];
    for m in mountains {
        g.map.tiles.get_mut(&m).unwrap().terrain = crate::name!("mountain");
    }
    let all: Vec<Pos> = g.map.tiles.values().map(|tile| tile.pos).collect();
    g.players[0].explored.extend(all);
    g.board_written();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: g.turn,
    };
    (g, cap, target, plan)
}

#[test]
fn planning_seat_buys_ring2_plus4_campus_site_over_flat_ring1() {
    let (mut g, cap, target, plan) = mountain_campus_board();
    assert_eq!(g.map.tiles[&target].owner_city, None);
    assert!(g.district_yields(crate::name!("campus"), target).science >= 4.0);

    // Frozen legacy seat does not run the buyout.
    let mut legacy_board = g.clone();
    assert!(!AdvancedAi::legacy().planning_district_site_buyout(&mut legacy_board, 0, &plan));
    assert_eq!(legacy_board.map.tiles[&target].owner_city, None);

    let planning = AdvancedAi::targeting(VictoryTarget::Science);
    assert!(planning.planning_district_site_buyout(&mut g, 0, &plan));
    assert_eq!(
        g.map.tiles[&target].owner_city,
        Some(cap),
        "city should buy the +4 Mountain Campus plot in ring 2"
    );
}

#[test]
fn buyout_skips_tile_with_visible_luxury_resource_and_skips_major_war() {
    let (mut g, _cap, target, plan) = mountain_campus_board();
    let luxury = g
        .rules
        .resources
        .iter()
        .find(|(_, spec)| spec.class == "luxury")
        .map(|(&name, _)| name)
        .expect("fixture: luxury resource");
    g.map.tiles.get_mut(&target).unwrap().resource = Some(luxury);
    g.board_written();

    let planning = AdvancedAi::targeting(VictoryTarget::Science);
    assert!(
        !planning.planning_district_site_buyout(&mut g, 0, &plan),
        "must not buy an unremovable Luxury tile as a district plot"
    );
    assert_eq!(g.map.tiles[&target].owner_city, None);

    g.map.tiles.get_mut(&target).unwrap().resource = None;
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    g.board_written();
    assert!(
        !planning.planning_district_site_buyout(&mut g, 0, &plan),
        "must hold Gold during a major war"
    );
    assert_eq!(g.map.tiles[&target].owner_city, None);
}
