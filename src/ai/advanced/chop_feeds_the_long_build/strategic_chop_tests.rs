//! Unit tests for all-lane strategic Builder chopping.

use super::super::{AdvancedAi, Game, GrandStrategy, Item, Pos};
use crate::ai::VictoryTarget;
use crate::name;

fn chop_board() -> (Game, u32, Pos) {
    let mut g = Game::new_full(2, 24, 16, 94_201, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.at_war.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.river_edges = [false; 6];
        tile.resource = None;
        tile.improvement = None;
        tile.owner_city = None;
    }
    g.current = 0;
    let founder = g.spawn_test_unit("settler", 0, (10, 8));
    g.apply(0, &crate::game::Action::FoundCity { unit: founder })
        .unwrap();
    let cid = g.player_city_ids(0)[0];
    g.cities.get_mut(&cid).unwrap().pop = 1;
    g.players[0].techs.insert(name!("mining"));
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    g.players[0]
        .turn_visible
        .extend(g.map.tiles.keys().copied());
    let at = g.cities[&cid].pos;
    (g, cid, at)
}

#[test]
fn chops_unworked_forest_into_settler_but_spares_worked_forest() {
    let (mut g, cid, at) = chop_board();
    // Claim an outer ring-2 tile and put an unworked forest there, plus a rich
    // worked inner forest tile that the pop-1 citizen picks.
    let worked_pos = (at.0 + 1, at.1);
    let unworked_pos = (at.0 + 2, at.1);
    g.cities
        .get_mut(&cid)
        .unwrap()
        .owned_tiles
        .push(unworked_pos);
    g.map.tiles.get_mut(&unworked_pos).unwrap().owner_city = Some(cid);
    g.map.tiles.get_mut(&worked_pos).unwrap().terrain = name!("grassland");
    g.map.tiles.get_mut(&worked_pos).unwrap().hills = true;
    g.map.tiles.get_mut(&worked_pos).unwrap().feature = Some(name!("forest"));
    g.map.tiles.get_mut(&unworked_pos).unwrap().feature = Some(name!("forest"));

    // Confirm the citizen works worked_pos and does NOT work unworked_pos.
    let plan = g.city_citizen_plan(cid);
    assert!(plan.worked_tiles.contains(&worked_pos));
    assert!(!plan.worked_tiles.contains(&unworked_pos));

    g.cities.get_mut(&cid).unwrap().queue = vec![Item::Unit {
        unit: name!("settler"),
    }];
    g.cities.get_mut(&cid).unwrap().production = 0.0;

    // Builder standing on the worked forest must NOT chop it for a Settler; it
    // should instead step toward the unworked forest.
    let builder = g.spawn_test_unit("builder", 0, worked_pos);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    let res = ai.strategic_chop_step(&mut g, 0, builder, GrandStrategy::Culture);
    assert_eq!(res, Some(true));
    assert_eq!(
        g.map.tiles[&worked_pos].feature,
        Some(name!("forest")),
        "worked forest must be spared for Settler production"
    );
    assert_eq!(
        g.units[&builder].pos, unworked_pos,
        "builder should walk to the unworked forest"
    );

    // Next turn standing on the unworked forest, it chops into the Settler.
    g.units.get_mut(&builder).unwrap().moves_left = 2.0;
    let res2 = ai.strategic_chop_step(&mut g, 0, builder, GrandStrategy::Culture);
    assert_eq!(res2, Some(true));
    assert_eq!(
        g.map.tiles[&unworked_pos].feature, None,
        "unworked forest should be chopped into the Settler"
    );
    assert!(g.cities[&cid].production > 0.0);
}

#[test]
fn chops_emergency_walls_under_siege_even_on_worked_tile() {
    let (mut g, cid, at) = chop_board();
    g.found_city_for(1, (18, 8), None);
    g.at_war.insert((0, 1));
    g.spawn_test_unit("knight", 1, (at.0 + 3, at.1));

    let wood = (at.0 + 1, at.1);
    g.map.tiles.get_mut(&wood).unwrap().hills = true;
    g.map.tiles.get_mut(&wood).unwrap().feature = Some(name!("forest"));
    g.players[0].techs.insert(name!("masonry"));
    g.cities.get_mut(&cid).unwrap().queue = vec![Item::Building {
        building: name!("walls"),
    }];
    g.cities.get_mut(&cid).unwrap().production = 0.0;

    let builder = g.spawn_test_unit("builder", 0, wood);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    let res = ai.strategic_chop_step(&mut g, 0, builder, GrandStrategy::Conquest);
    assert_eq!(res, Some(true));
    assert_eq!(
        g.map.tiles[&wood].feature, None,
        "emergency walls under active siege should chop immediately"
    );
    assert!(g.cities[&cid].production > 0.0);
}

#[test]
fn chops_space_project_on_non_science_lane_and_stays_inert_for_legacy_ai() {
    let (mut g, cid, at) = chop_board();
    let wood = (at.0 + 1, at.1);
    g.map.tiles.get_mut(&wood).unwrap().feature = Some(name!("forest"));
    g.cities.get_mut(&cid).unwrap().queue = vec![Item::Project {
        project: name!("launch_earth_satellite"),
    }];
    g.cities.get_mut(&cid).unwrap().production = 0.0;

    let builder = g.spawn_test_unit("builder", 0, wood);

    // Frozen rival chair (legacy rules) must stay inert.
    let mut frozen = AdvancedAi::targeting(VictoryTarget::Culture);
    frozen.rival_rules_frozen = true;
    assert_eq!(
        frozen.strategic_chop_step(&mut g, 0, builder, GrandStrategy::Culture),
        None
    );
    assert_eq!(g.map.tiles[&wood].feature, Some(name!("forest")));

    // Live planning AI on Culture lane (pivoting to space) chops immediately.
    let mut live = AdvancedAi::targeting(VictoryTarget::Culture);
    assert_eq!(
        live.strategic_chop_step(&mut g, 0, builder, GrandStrategy::Culture),
        Some(true)
    );
    assert_eq!(g.map.tiles[&wood].feature, None);
    assert!(g.cities[&cid].production > 0.0);
}
