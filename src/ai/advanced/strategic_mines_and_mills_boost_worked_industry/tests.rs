use super::super::test_support::opt_in_off_in_both_controllers;
use super::*;
use crate::name;

#[test]
fn worked_mines_and_mills_is_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("strategic-mines-and-mills-boost-worked-industry", |ai| {
        ai.strategic_mines_and_mills_boost_worked_industry
    });
}

fn iz_builder_board() -> (Game, u32, Pos, Pos) {
    let mut g = Game::new_full(2, 24, 16, 79_404, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = name!("plains");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
    }
    g.board_written();
    let cid = g.found_city_for(0, (8, 8), None);
    let iz_pos = (9, 8);
    let iz_hill = (10, 8);
    let far_hill = (6, 8);
    for pos in [iz_pos, iz_hill, far_hill] {
        if let Some(t) = g.map.tiles.get_mut(&pos) {
            t.owner_city = Some(cid);
        }
        if !g.cities[&cid].owned_tiles.contains(&pos) {
            g.cities.get_mut(&cid).unwrap().owned_tiles.push(pos);
        }
    }
    g.map.tiles.get_mut(&iz_hill).unwrap().hills = true;
    g.map.tiles.get_mut(&far_hill).unwrap().hills = true;
    g.map.tiles.get_mut(&iz_pos).unwrap().district = Some(name!("industrial_zone"));
    g.cities
        .get_mut(&cid)
        .unwrap()
        .districts
        .insert(name!("industrial_zone"), iz_pos);
    g.cities.get_mut(&cid).unwrap().pop = 3;
    g.board_written();
    (g, cid, iz_hill, far_hill)
}

#[test]
fn iz_adjacent_and_worked_mine_outscores_far_hill_and_frozen_stays_unchanged() {
    let (g, _cid, iz_hill, far_hill) = iz_builder_board();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_strategic_mines_and_mills_boost_worked_industry();

    let stock = AdvancedAi::targeting(VictoryTarget::Science);
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();

    let stock_iz = stock.improvement_value(&g, 0, iz_hill, "mine", GrandStrategy::Science);
    let frozen_iz = frozen.improvement_value(&g, 0, iz_hill, "mine", GrandStrategy::Science);
    assert!((stock_iz - frozen_iz).abs() < 1e-9);

    let on_iz = ai.improvement_value(&g, 0, iz_hill, "mine", GrandStrategy::Science);
    let on_far = ai.improvement_value(&g, 0, far_hill, "mine", GrandStrategy::Science);
    assert!(
        on_iz >= stock_iz + 14.0,
        "IZ-adjacent Mine should earn the adjacency bonus ({on_iz} vs {stock_iz})"
    );
    assert!(
        on_iz > on_far + 10.0,
        "IZ-adjacent Mine should clearly outscore a non-IZ hill Mine ({on_iz} vs {on_far})"
    );
}
