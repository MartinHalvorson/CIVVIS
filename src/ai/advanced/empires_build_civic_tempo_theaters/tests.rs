use super::*;
use crate::game::Game;

fn civic_empire_board() -> (Game, u32, Pos) {
    let mut g = Game::new_full(2, 32, 20, 7202, 200, 0, false);
    let settler = g
        .units
        .values()
        .find(|u| u.owner == 0 && u.kind == "settler")
        .map(|u| u.pos)
        .expect("player 0 starts with settler");
    let c0 = g.found_city_for(0, settler, None);
    let center = g.cities[&c0].pos;
    // Found 3 more cities so the empire has 4 cities total.
    let mut centers = vec![center];
    let candidates: Vec<Pos> = g
        .map
        .tiles
        .iter()
        .filter(|(_, t)| !g.rules.is_water(t) && t.terrain != "mountain")
        .map(|(&p, _)| p)
        .collect();
    for p in candidates {
        if centers.len() >= 4 {
            break;
        }
        if centers.iter().all(|&c| g.wdist(c, p) >= 4) {
            let _ = g.found_city_for(0, p, None);
            centers.push(p);
        }
    }
    g.cities.get_mut(&c0).unwrap().pop = 9;
    crate::game::install_test_district(&mut g, c0, "campus");
    let nbrs: Vec<Pos> = g.nbrs(center).into_iter().collect();
    let ec_pos = nbrs[0];
    let ts_pos = nbrs[1];
    // Entertainment Complex gives +2 adjacency to an adjacent Theater Square.
    if let Some(tile) = g.map.tiles.get_mut(&ec_pos) {
        tile.terrain = crate::name!("plains");
        tile.hills = false;
        tile.district = Some(crate::name!("entertainment_complex"));
    }
    if let Some(tile) = g.map.tiles.get_mut(&ts_pos) {
        tile.terrain = crate::name!("plains");
        tile.hills = false;
        tile.district = None;
        tile.wonder = None;
    }
    let city = g.cities.get_mut(&c0).unwrap();
    city.districts
        .insert(crate::name!("entertainment_complex"), ec_pos);
    if !city.owned_tiles.contains(&ts_pos) {
        city.owned_tiles.push(ts_pos);
    }
    (g, c0, ts_pos)
}

#[test]
fn off_by_default_and_frozen_parity() {
    let (g, cid, ts_pos) = civic_empire_board();
    let off = AdvancedAi::targeting(VictoryTarget::Science);
    assert!(!off.empires_build_civic_tempo_theaters);
    assert_eq!(
        off.civic_tempo_theater_district_bonus(
            &g,
            0,
            cid,
            crate::name!("theater_square"),
            ts_pos,
            GrandStrategy::Science,
        ),
        0.0
    );

    let mut frozen = AdvancedAi::targeting(VictoryTarget::Science);
    frozen.enable_empires_build_civic_tempo_theaters();
    frozen.rival_rules_frozen = true;
    assert_eq!(
        frozen.civic_tempo_theater_district_bonus(
            &g,
            0,
            cid,
            crate::name!("theater_square"),
            ts_pos,
            GrandStrategy::Science,
        ),
        0.0
    );
}

#[test]
fn prices_high_adjacency_theater_square_and_amphitheater_for_science_empire() {
    let (g, cid, ts_pos) = civic_empire_board();
    assert!(g.player_city_ids(0).len() >= 4);

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_empires_build_civic_tempo_theaters();

    let dist_bonus = ai.civic_tempo_theater_district_bonus(
        &g,
        0,
        cid,
        crate::name!("theater_square"),
        ts_pos,
        GrandStrategy::Science,
    );
    let bldg_bonus = ai.civic_tempo_theater_building_bonus(
        &g,
        0,
        crate::name!("amphitheater"),
        GrandStrategy::Science,
    );
    assert!(
        dist_bonus >= 280.0,
        "expected strong civic-tempo bonus for +2 Theater Square, got {dist_bonus}"
    );
    assert!(
        bldg_bonus >= 200.0,
        "expected Amphitheater bonus for lagging civic tree, got {bldg_bonus}"
    );
    assert_eq!(
        ai.civic_tempo_theater_district_bonus(
            &g,
            0,
            cid,
            crate::name!("theater_square"),
            ts_pos,
            GrandStrategy::Culture,
        ),
        0.0
    );
}
