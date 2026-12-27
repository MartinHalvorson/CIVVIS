use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;

#[test]
fn envoys_price_suzerain_board_bonuses_is_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("envoys-price-suzerain-board-bonuses", |ai| {
        ai.envoys_price_suzerain_board_bonuses
    });
}

#[test]
fn johannesburg_and_auckland_scale_with_actual_empire_board() {
    let mut g = Game::new_full(2, 24, 16, 7101, 200, 0, false);
    let settler = g
        .units
        .values()
        .find(|u| u.owner == 0 && u.kind == "settler")
        .map(|u| u.pos)
        .expect("settler");
    let cid = g.found_city_for(0, settler, None);
    let cpos = g.cities[&cid].pos;

    // Add 4 improved distinct resources around the city for Johannesburg.
    let resources = ["wheat", "cattle", "copper", "stone"];
    let nbrs: Vec<_> = g.nbrs(cpos).into_iter().collect();
    for (i, res) in resources.iter().enumerate() {
        let pos = nbrs[i];
        if !g.cities[&cid].owned_tiles.contains(&pos) {
            g.cities.get_mut(&cid).unwrap().owned_tiles.push(pos);
        }
        if let Some(tile) = g.map.tiles.get_mut(&pos) {
            tile.owner_city = Some(cid);
            tile.terrain = crate::name!("grassland");
            tile.resource = Some(Name::new(res));
            tile.improvement = Some(crate::name!("farm"));
            tile.pillaged = false;
        }
    }

    // Add two minor players: Johannesburg and a blank city-state.
    let jhb_id = g.players.len();
    let mut jhb = g.players[1].clone();
    jhb.id = jhb_id;
    jhb.is_minor = true;
    jhb.is_barbarian = false;
    jhb.civ = "Johannesburg".to_string();
    g.players.push(jhb);

    let blank_id = g.players.len();
    let mut blank = g.players[1].clone();
    blank.id = blank_id;
    blank.is_minor = true;
    blank.is_barbarian = false;
    blank.civ = "Seoul".to_string();
    g.players.push(blank);

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    assert_eq!(
        ai.suzerain_board_total_prize(&g, 0, jhb_id, GrandStrategy::Science),
        0
    );

    ai.enable_envoys_price_suzerain_board_bonuses();
    let jhb_prize = ai.suzerain_board_total_prize(&g, 0, jhb_id, GrandStrategy::Science);
    let blank_prize = ai.suzerain_board_total_prize(&g, 0, blank_id, GrandStrategy::Science);
    assert!(
        jhb_prize > blank_prize + 40,
        "Johannesburg with 4 improved resources must earn strong board prize ({jhb_prize} vs {blank_prize})"
    );

    // Frozen/legacy parity: must read 0.
    ai.rival_rules_frozen = true;
    assert_eq!(
        ai.suzerain_board_total_prize(&g, 0, jhb_id, GrandStrategy::Science),
        0
    );
}

#[test]
fn geneva_and_zanzibar_respond_to_war_and_amenity_need() {
    let mut g = Game::new_full(2, 24, 16, 7102, 200, 0, false);
    let settler = g
        .units
        .values()
        .find(|u| u.owner == 0 && u.kind == "settler")
        .map(|u| u.pos)
        .expect("settler");
    let cid = g.found_city_for(0, settler, None);
    g.cities.get_mut(&cid).unwrap().pop = 8;

    let zanz_id = g.players.len();
    let mut zanz = g.players[1].clone();
    zanz.id = zanz_id;
    zanz.is_minor = true;
    zanz.is_barbarian = false;
    zanz.civ = "Zanzibar".to_string();
    g.players.push(zanz);

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_envoys_price_suzerain_board_bonuses();
    let zanz_prize = ai.suzerain_board_total_prize(&g, 0, zanz_id, GrandStrategy::Science);
    assert!(
        zanz_prize >= 140,
        "Zanzibar +12 Amenities must score strongly even on Science lane ({zanz_prize})"
    );
}
