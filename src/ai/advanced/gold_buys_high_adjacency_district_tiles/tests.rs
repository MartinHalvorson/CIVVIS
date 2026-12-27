use super::*;
use crate::game::Game;

fn test_plan(g: &Game, strategy: GrandStrategy) -> StrategicPlan {
    StrategicPlan {
        strategy,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
    }
}

fn district_plot_board() -> (Game, u32, Pos) {
    let mut g = Game::new_full(2, 24, 16, 7444, 200, 0, false);
    let settler = g
        .units
        .values()
        .find(|u| u.owner == 0 && u.kind == "settler")
        .map(|u| u.pos)
        .expect("player 0 starts with settler");
    let cid = g.found_city_for(0, settler, None);
    let center = g.cities[&cid].pos;
    g.players[0].techs.insert(crate::name!("writing"));
    g.players[0].gold = 600.0;
    g.players[0].gold_per_turn = 30.0;

    for pos in g.wdisk(center, 3) {
        if let Some(tile) = g.map.tiles.get_mut(&pos) {
            tile.terrain = crate::name!("plains");
            tile.feature = None;
            tile.resource = None;
            tile.hills = false;
            tile.district = None;
            tile.wonder = None;
        }
    }
    let target = g
        .wdisk(center, 2)
        .into_iter()
        .find(|&p| g.plot_purchase_cost(0, cid, p).is_some())
        .expect("buyable ring-2 plot");
    let ring_around: Vec<Pos> = g
        .nbrs(target)
        .into_iter()
        .filter(|&n| g.wdist(center, n) >= 2 && n != center)
        .collect();
    for (idx, &p) in ring_around.iter().enumerate() {
        if let Some(tile) = g.map.tiles.get_mut(&p) {
            if idx < 3 {
                tile.terrain = crate::name!("mountain");
                tile.feature = None;
            } else if idx == 3 {
                tile.terrain = crate::name!("plains");
                tile.feature = Some(crate::name!("geothermal_fissure"));
            }
        }
    }
    g.board_written();
    (g, cid, target)
}

#[test]
fn off_by_default_and_frozen_parity() {
    let (g, _, _) = district_plot_board();
    let plan = test_plan(&g, GrandStrategy::Science);

    let off = AdvancedAi::targeting(VictoryTarget::Science);
    assert!(!off.gold_buys_high_adjacency_district_tiles);
    assert_eq!(off.high_adjacency_district_tile_choice(&g, 0, &plan), None);

    let mut frozen = AdvancedAi::targeting(VictoryTarget::Science);
    frozen.enable_gold_buys_high_adjacency_district_tiles();
    frozen.rival_rules_frozen = true;
    assert_eq!(
        frozen.high_adjacency_district_tile_choice(&g, 0, &plan),
        None
    );
}

#[test]
fn buys_ring2_high_adjacency_campus_plot_with_surplus_gold() {
    let (mut g, cid, target) = district_plot_board();
    let plan = test_plan(&g, GrandStrategy::Science);
    assert!(
        g.district_yields(crate::name!("campus"), target).science >= 4.0,
        "fixture target should have >= +4 Campus adjacency"
    );

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_gold_buys_high_adjacency_district_tiles();
    let bought = ai.high_adjacency_district_tile_purchase(&mut g, 0, &plan);
    assert!(
        bought,
        "enabled gene must buy the high-adjacency Campus plot"
    );
    assert!(
        g.cities[&cid].owned_tiles.contains(&target),
        "city must now own the purchased +4/+5 Campus tile"
    );
}
